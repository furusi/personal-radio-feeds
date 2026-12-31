#!/usr/bin/env python3
"""オモコロの一般公開ラジオ記事から、個人利用のポッドキャストRSSを生成する。

方針（権利面への配慮）:
- 音声ファイルは一切コピー・再ホストしない。enclosure は公式MP3へのリンクのみ。
- フィードにはタイトル・日付・公式記事ページへのリンクだけを入れる。
- 有料会員限定コンテンツは対象にしない（一般公開の /radio/ 記事のみ）。
- 取得は公式のWordPress REST API（ラジオカテゴリ）から低頻度・逐次・ウェイト付きで
  行う。全件でも100件ずつ約31リクエスト。取得済みエピソードは
  data/episodes.json にキャッシュし、再取得しない。
- 公式RSSフィードの enclosure は前回分の音声を指す不整合が確認されたため使わず、
  記事本文中のMP3リンク（ダウンロードリンク）を使う。
- itunes:block を付けてポッドキャストディレクトリへの掲載を防ぐ。
"""

from __future__ import annotations

import argparse
import html
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timezone
from email.utils import format_datetime
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parent
DATA_FILE = ROOT / "data" / "episodes.json"
FEEDS_DIR = ROOT / "docs" / "feeds"
SITE = "https://omocoro.jp"
RADIO_CATEGORY_ID = 690  # WordPressカテゴリ「ラジオ」
USER_AGENT = (
    "personal-podcast-feed-generator/1.0 "
    "(private, non-commercial; links only to official audio)"
)

# 番組の定義。patterns はタイトルに対する正規表現で、上から順に判定する。
# 改名した番組は前身のタイトルも同じ番組として扱う。
SHOWS = [
    {
        "slug": "tokumei",
        "title": "ARuFa・恐山の匿名ラジオ",
        "author": "ARuFa / ダ・ヴィンチ・恐山",
        "description": "ARuFaとダ・ヴィンチ・恐山の匿名ラジオ。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        "patterns": [r"匿名ラジオ"],
    },
    {
        "slug": "onsei-hoso",
        "title": "マンスーン・ヤスミノの音声放送",
        "author": "マンスーン / ヤスミノ",
        "description": "マンスーンとヤスミノの音声放送。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        "patterns": [r"音声放送"],
    },
    {
        "slug": "mongol-night-fever",
        "title": "ラジオ・モンゴルナイトフィーバー",
        "author": "モンゴルナイフ / 山口むつお / ヤスミノ",
        "description": "ラジオ・モンゴルナイトフィーバー。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        "patterns": [r"モンゴルナイトフィーバー"],
    },
    {
        "slug": "omocoro-watch",
        "title": "ニュース！オモコロウォッチ！",
        "author": "永田 / 原宿 / ダ・ヴィンチ・恐山",
        "description": "ニュース！オモコロウォッチ！。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        "patterns": [r"オモコロウォッチ"],
    },
    {
        "slug": "ariccha-ari",
        "title": "ありっちゃありスパークYEAH！",
        "author": "原宿 / 室木おすし",
        "description": "原宿と室木おすしのありっちゃありシリーズ（アワー／スパーク／スパーク・梵／スパークYEAH！）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        "patterns": [r"ありっちゃあり"],
    },
    {
        "slug": "kamamiku",
        "title": "かまみく",
        "author": "かまど / みくのしん",
        "description": "かまどとみくのしんのかまみく（前身のかまってみくのしんを含む）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        "patterns": [r"かまみく", r"かまってみくのしん"],
    },
]


def classify(title: str) -> str | None:
    for show in SHOWS:
        for pattern in show["patterns"]:
            if re.search(pattern, title):
                return show["slug"]
    return None


# ---------------------------------------------------------------- fetch layer

def fetch(url: str, *, method: str = "GET", timeout: int = 30) -> tuple[bytes, dict]:
    req = urllib.request.Request(url, method=method, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        body = resp.read() if method == "GET" else b""
        return body, dict(resp.headers)


def extract_mp3(content_html: str) -> str | None:
    """記事本文から公式MP3へのリンクを取り出す。

    「ダウンロード」「音声」等の文言のアンカーを優先し、無ければ最初のMP3リンク。
    """
    candidates: list[tuple[int, str]] = []
    for m in re.finditer(
        r'<a[^>]+href="(https?://[^"]+\.mp3(?:\?[^"]*)?)"[^>]*>(.*?)</a>',
        content_html,
        re.S,
    ):
        url = html.unescape(m.group(1))
        if "omocoro.heteml.net" not in url and "omocoro.jp" not in url:
            continue
        anchor = re.sub(r"<[^>]+>", "", m.group(2))
        score = 0
        if "ダウンロード" in anchor:
            score += 3
        if "音声" in anchor:
            score += 2
        if "こちら" in anchor:
            score += 1
        if "前回" in anchor:
            score -= 5
        candidates.append((score, url.split("?")[0]))
    if candidates:
        candidates.sort(key=lambda c: -c[0])
        return candidates[0][1]
    # アンカーでない裸のURLにも対応
    m = re.search(r"https?://[^\s\"']+\.mp3", content_html)
    if m and ("omocoro.heteml.net" in m.group(0) or "omocoro.jp" in m.group(0)):
        return html.unescape(m.group(0)).split("?")[0]
    return None


def _strip_tags(text: str) -> str:
    return html.unescape(re.sub(r"<[^>]+>", "", text)).strip()


def parse_post(post: dict) -> dict | None:
    """WordPress REST APIの投稿オブジェクトからエピソード情報を取り出す。"""
    title = _strip_tags(post.get("title", {}).get("rendered", ""))
    content = post.get("content", {}).get("rendered", "")
    mp3 = extract_mp3(content)
    if not title or not mp3:
        return None
    published = post.get("date_gmt") or post.get("date")
    if published and not published.endswith(("Z", "+00:00")):
        # date_gmt はUTCの素朴なISO形式
        published = published + "+00:00" if post.get("date_gmt") else published + "+09:00"
    excerpt = _strip_tags(post.get("excerpt", {}).get("rendered", ""))
    return {
        "id": post["id"],
        "show": classify(title),
        "title": title,
        "link": post.get("link") or f"{SITE}/radio/{post['id']}/",
        "mp3": mp3,
        "published": published,
        "description": excerpt,
        "image": None,
        "length": None,
    }


def fetch_posts_page(page: int, per_page: int = 100) -> tuple[list[dict], int]:
    """ラジオカテゴリの投稿を1ページ分取得する。(投稿リスト, 総ページ数)"""
    query = urllib.parse.urlencode(
        {
            "categories": RADIO_CATEGORY_ID,
            "per_page": per_page,
            "page": page,
            "orderby": "date",
            "order": "desc",
            "_fields": "id,date,date_gmt,link,title,content,excerpt",
        }
    )
    body, headers = fetch(f"{SITE}/wp-json/wp/v2/posts?{query}")
    total_pages = int(headers.get("X-WP-TotalPages") or headers.get("x-wp-totalpages") or page)
    return json.loads(body.decode("utf-8")), total_pages


def fetch_length(mp3_url: str) -> int | None:
    try:
        _, headers = fetch(mp3_url, method="HEAD")
        length = headers.get("Content-Length") or headers.get("content-length")
        return int(length) if length else None
    except Exception:
        return None


# ------------------------------------------------------------------ feed build

def _pub_date(iso: str | None, fallback_id: int) -> str:
    if iso:
        try:
            dt = datetime.fromisoformat(iso.replace("Z", "+00:00"))
            if dt.tzinfo is None:
                dt = dt.replace(tzinfo=timezone.utc)
            return format_datetime(dt)
        except ValueError:
            pass
    # 日付が取れない場合は記事IDから単調増加する仮日時を使う（並び順維持のため）
    dt = datetime.fromtimestamp(1_400_000_000 + fallback_id, tz=timezone.utc)
    return format_datetime(dt)


def build_feed(show: dict, episodes: list[dict], base_url: str) -> str:
    eps = sorted(
        (e for e in episodes if e.get("show") == show["slug"]),
        key=lambda e: (e.get("published") or "", e["id"]),
        reverse=True,
    )
    feed_url = f"{base_url.rstrip('/')}/feeds/{show['slug']}.xml"
    artwork = f"{base_url.rstrip('/')}/feeds/{show['slug']}.png"
    now = format_datetime(datetime.now(timezone.utc))

    items = []
    for e in eps:
        desc = e.get("description") or ""
        desc = f"{desc}\n公式記事ページ: {e['link']}".strip()
        length = e.get("length") or 0
        image_tag = (
            f'\n      <itunes:image href="{escape(e["image"])}"/>'
            if e.get("image")
            else ""
        )
        items.append(
            f"""    <item>
      <title>{escape(e['title'])}</title>
      <link>{escape(e['link'])}</link>
      <guid isPermaLink="false">omocoro-radio-{e['id']}</guid>
      <pubDate>{_pub_date(e.get('published'), e['id'])}</pubDate>
      <description>{escape(desc)}</description>
      <enclosure url="{escape(e['mp3'])}" length="{length}" type="audio/mpeg"/>{image_tag}
    </item>"""
        )

    return f"""<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"
     xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"
     xmlns:atom="http://www.w3.org/2005/Atom">
  <channel>
    <title>{escape(show['title'])}（非公式・個人利用）</title>
    <link>{SITE}/radio/</link>
    <atom:link href="{escape(feed_url)}" rel="self" type="application/rss+xml"/>
    <description>{escape(show['description'])}</description>
    <language>ja</language>
    <lastBuildDate>{now}</lastBuildDate>
    <itunes:author>{escape(show['author'])}</itunes:author>
    <itunes:explicit>false</itunes:explicit>
    <itunes:block>Yes</itunes:block>
    <itunes:image href="{escape(artwork)}"/>
    <image>
      <url>{escape(artwork)}</url>
      <title>{escape(show['title'])}</title>
      <link>{SITE}/radio/</link>
    </image>
{chr(10).join(items)}
  </channel>
</rss>
"""


# ------------------------------------------------------------------------ main

def load_state() -> dict[int, dict]:
    if DATA_FILE.exists():
        data = json.loads(DATA_FILE.read_text(encoding="utf-8"))
        return {int(e["id"]): e for e in data}
    return {}


def save_state(state: dict[int, dict]) -> None:
    DATA_FILE.parent.mkdir(parents=True, exist_ok=True)
    episodes = sorted(state.values(), key=lambda e: e["id"])
    DATA_FILE.write_text(
        json.dumps(episodes, ensure_ascii=False, indent=1), encoding="utf-8"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--pages",
        type=int,
        default=1,
        help="APIを何ページまで遡るか（1ページ=100件。初回の全件取得では 40 程度）",
    )
    parser.add_argument(
        "--delay",
        type=float,
        default=1.0,
        help="リクエスト間のウェイト秒数（相手サーバーへの配慮）",
    )
    parser.add_argument(
        "--base-url",
        default="https://example.github.io/REPO",
        help="GitHub PagesのURL（フィード内の自己参照・画像URLに使用）",
    )
    parser.add_argument(
        "--skip-length",
        action="store_true",
        help="MP3のファイルサイズ取得(HEADリクエスト)を省略する",
    )
    parser.add_argument(
        "--max-new",
        type=int,
        default=0,
        help="1回の実行で新規取得する記事数の上限（0=無制限、再開可能）",
    )
    args = parser.parse_args(argv)

    state = load_state()
    known = set(state)
    print(f"cached episodes: {len(state)}")

    fetched = skipped = 0
    for page in range(1, args.pages + 1):
        try:
            posts, total_pages = fetch_posts_page(page)
        except urllib.error.HTTPError as exc:
            if exc.code == 400:
                print(f"page {page}: out of range (end of archive)")
                break
            raise
        if not posts:
            print(f"page {page}: empty (end of archive)")
            break
        new_on_page = 0
        for post in posts:
            if post["id"] in known:
                continue
            new_on_page += 1
            ep = parse_post(post)
            if ep is None:
                skipped += 1
                state[post["id"]] = {
                    "id": post["id"],
                    "show": None,
                    "title": _strip_tags(post.get("title", {}).get("rendered", "")),
                    "link": post.get("link") or f"{SITE}/radio/{post['id']}/",
                    "mp3": None,
                }
            else:
                if not args.skip_length:
                    ep["length"] = fetch_length(ep["mp3"])
                    time.sleep(args.delay)
                state[ep["id"]] = ep
                fetched += 1
                print(f"  + [{ep['show'] or 'other'}] {ep['title']}")
            known.add(post["id"])
            if args.max_new and fetched + skipped >= args.max_new:
                break
        print(f"page {page}/{total_pages}: {len(posts)} posts, {new_on_page} new")
        save_state(state)  # 中断しても再開できるようページごとに保存
        if page >= total_pages:
            break
        if args.max_new and fetched + skipped >= args.max_new:
            break
        # 日次実行では、既知の記事だけのページで打ち切る
        if args.pages <= 2 and new_on_page == 0:
            break
        time.sleep(args.delay)

    save_state(state)
    print(f"fetched: {fetched}, skipped(no audio): {skipped}, total cached: {len(state)}")

    episodes = [e for e in state.values() if e.get("mp3") and e.get("show")]
    FEEDS_DIR.mkdir(parents=True, exist_ok=True)
    for show in SHOWS:
        xml = build_feed(show, episodes, args.base_url)
        out = FEEDS_DIR / f"{show['slug']}.xml"
        out.write_text(xml, encoding="utf-8")
        count = sum(1 for e in episodes if e["show"] == show["slug"])
        print(f"feed: {out.name} ({count} episodes)")

    other = [e for e in state.values() if e.get("mp3") and not e.get("show")]
    if other:
        print(f"note: {len(other)} episodes did not match any configured show")
        for e in other[:20]:
            print(f"  ? {e['title']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
