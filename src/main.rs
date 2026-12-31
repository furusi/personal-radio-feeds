//! オモコロの一般公開ラジオ記事から、個人利用のポッドキャストRSSを生成する。
//!
//! 方針（権利面への配慮）:
//! - 音声ファイルは一切コピー・再ホストしない。enclosure は公式MP3へのリンクのみ。
//! - フィードにはタイトル・日付・公式記事ページへのリンクだけを入れる。
//! - 有料会員限定コンテンツは対象にしない（一般公開のラジオ記事のみ）。
//! - 取得は公式のWordPress REST APIから低頻度・逐次・ウェイト付きで行う。
//!   全件取得時はカテゴリ「連載」も走査する
//!   （匿名ラジオ初期回など、ラジオカテゴリができる前の回はこちらにあるため）。
//! - 公式RSSフィードの enclosure は前回分の音声を指す不整合があったため使わず、
//!   記事本文中のMP3リンク（ダウンロードリンク）を使う。
//! - 取得済みエピソードは data/episodes.json にキャッシュし、再取得しない。
//! - itunes:block を付けてポッドキャストディレクトリへの掲載を防ぐ。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const SITE: &str = "https://omocoro.jp";
/// WordPressカテゴリ「ラジオ」のID
const RADIO_CATEGORY_ID: u64 = 690;
/// WordPressカテゴリ「連載」のID。匿名ラジオ初期回など、
/// ラジオカテゴリができる前の回はこちらに属している。
const RENSAI_CATEGORY_ID: u64 = 4;
const USER_AGENT: &str =
    "personal-podcast-feed-generator/1.0 (private, non-commercial; links only to official audio)";

struct Show {
    slug: &'static str,
    title: &'static str,
    author: &'static str,
    description: &'static str,
    /// タイトルに含まれるキーワードで判定する。改名した番組は前身も同じ番組として扱う。
    keywords: &'static [&'static str],
}

const SHOWS: &[Show] = &[
    Show {
        slug: "tokumei",
        title: "ARuFa・恐山の匿名ラジオ",
        author: "ARuFa / ダ・ヴィンチ・恐山",
        description: "ARuFaとダ・ヴィンチ・恐山の匿名ラジオ。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["匿名ラジオ"],
    },
    Show {
        slug: "onsei-hoso",
        title: "マンスーン・ヤスミノの音声放送",
        author: "マンスーン / ヤスミノ",
        description: "マンスーンとヤスミノの音声放送。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["音声放送"],
    },
    Show {
        slug: "mongol-night-fever",
        title: "ラジオ・モンゴルナイトフィーバー",
        author: "モンゴルナイフ / 山口むつお / ヤスミノ",
        description: "ラジオ・モンゴルナイトフィーバー。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["モンゴルナイトフィーバー"],
    },
    Show {
        slug: "omocoro-watch",
        title: "ニュース！オモコロウォッチ！",
        author: "永田 / 原宿 / ダ・ヴィンチ・恐山",
        description: "ニュース！オモコロウォッチ！。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["オモコロウォッチ"],
    },
    Show {
        slug: "ariccha-ari",
        title: "ありっちゃありスパークYEAH！",
        author: "原宿 / 室木おすし",
        description: "原宿と室木おすしのありっちゃありシリーズ（アワー／スパーク／スパーク・梵／スパークYEAH！）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ありっちゃあり"],
    },
    Show {
        slug: "kamamiku",
        title: "かまみく",
        author: "かまど / みくのしん",
        description: "かまどとみくのしんのかまみく（前身のかまってみくのしん、ながみくを含む）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["かまみく", "かまってみくのしん", "ながみく"],
    },
    // ---- 終了した番組 ----
    Show {
        slug: "iuteruma",
        title: "長島・加藤のイうてるマにイっちゃってる",
        author: "長島 / 加藤",
        description: "長島と加藤のイうてるマにイっちゃってる（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["イうてるマにイっちゃってる"],
    },
    Show {
        slug: "radio-mangaken",
        title: "ラジオ漫画犬",
        author: "オモコロ",
        description: "ラジオ漫画犬（漂流編／血道編／咆哮編、終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ラジオ漫画犬"],
    },
    Show {
        slug: "furakoto",
        title: "店長・リックェのフラコト",
        author: "店長 / リックェ",
        description: "店長とリックェのフラコト（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["店長・リックェ"],
    },
    Show {
        slug: "pakupaku",
        title: "たかや・マンスーンのパクパクラジオ",
        author: "たかや / マンスーン",
        description: "たかやとマンスーンのパクパクラジオ（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["パクパクラジオ", "パクｐ"],
    },
    Show {
        slug: "radio-kgb",
        title: "加藤・ギャラクシーのラジオKGB",
        author: "加藤 / ギャラクシー",
        description: "加藤とギャラクシーのラジオKGB（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ラジオKGB"],
    },
    Show {
        slug: "shimoda-tetsuya",
        title: "シモダテツヤと私",
        author: "シモダテツヤ / ヨッピー / 地獄のミサワ",
        description: "シモダテツヤと私（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["シモダテツヤと私"],
    },
    Show {
        slug: "soldier-radio",
        title: "ソルジャーラジオ",
        author: "オモコロ",
        description: "ソルジャーラジオ（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ソルジャーラジオ"],
    },
    Show {
        slug: "noda-ramu",
        title: "野田せいぞとらむ屋敷のラジオ",
        author: "野田せいぞ / らむ屋敷",
        description: "野田せいぞとらむ屋敷のラジオ（一般公開された記念回など）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["野田せいぞとらむ屋敷のラジオ"],
    },
    Show {
        slug: "sonota",
        title: "オモコロ その他・単発ラジオ",
        author: "オモコロ",
        description: "シャッフルコンビや感想ラジオなど、単発・特別回のまとめ。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &[
            "シャッフルコンビ",
            "ペポペポラジオ",
            "結婚報告ラジオ",
            "感想ラジオ",
            "振り返りラジオ",
            "逆襲とアマゾネス",
            "彩雲の怒髪天",
            "ご報告",
            "スーちゃんミーちゃんシーちゃん",
        ],
    },
];

fn classify(title: &str) -> Option<&'static str> {
    SHOWS
        .iter()
        .find(|show| show.keywords.iter().any(|kw| title.contains(kw)))
        .map(|show| show.slug)
}

/// キャッシュ（data/episodes.json）の1件。Python版と互換の形式。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Episode {
    id: u64,
    show: Option<String>,
    title: String,
    link: String,
    mp3: Option<String>,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    length: Option<u64>,
    #[serde(default)]
    duration_secs: Option<u64>,
    /// 記事ページのヘッダー画像（og:image等）。APIには無いため記事HTMLから取得する。
    #[serde(default)]
    header_image: Option<String>,
    /// 1記事に複数音声がある場合の分割番号（1始まり）
    #[serde(default = "default_part")]
    part: u32,
}

fn default_part() -> u32 {
    1
}

// ------------------------------------------------------------------ HTML処理

/// HTMLエンティティをデコードする（よくあるものと数値参照）。
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find(';').filter(|&i| i <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#')?.parse::<u32>().ok())
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out).trim().to_string()
}

fn is_official_mp3(url: &str) -> bool {
    url.contains("omocoro.heteml.net") || url.contains("omocoro.jp")
}

/// 記事本文から公式MP3へのリンクを取り出す。
/// 「ダウンロード」「音声」等の文言のアンカーを優先し、無ければ最初のMP3リンク。
/// 記事本文から公式MP3リンクをすべて取り出す（文書順、重複除去）。
/// 戻り値は (URL, アンカーテキスト) のリスト。
/// 「前回」へのリンクは除外し、音声リンクらしいアンカーを優先する。
fn extract_mp3s(content_html: &str) -> Vec<(String, String)> {
    let mut candidates: Vec<(i32, String, String)> = Vec::new();
    let mut rest = content_html;
    while let Some(pos) = rest.find("href=\"") {
        let after = &rest[pos + 6..];
        let Some(end) = after.find('"') else { break };
        let url = decode_entities(&after[..end]);
        let after_tag = &after[end..];
        let anchor = after_tag
            .find('>')
            .and_then(|gt| {
                let text_start = &after_tag[gt + 1..];
                text_start
                    .find("</a>")
                    .map(|close| strip_tags(&text_start[..close]))
            })
            .unwrap_or_default();
        if url.contains(".mp3") && is_official_mp3(&url) && !anchor.contains("前回") {
            let mut score = 0;
            if anchor.contains("ダウンロード") {
                score += 3;
            }
            if anchor.contains("音声") {
                score += 2;
            }
            if anchor.contains("こちら") {
                score += 1;
            }
            // 分割ファイルのアンカー（その①、前編、パート1 など）
            if anchor.contains("その")
                || anchor.contains("前編")
                || anchor.contains("後編")
                || anchor.contains("パート")
                || anchor.to_lowercase().contains("part")
            {
                score += 2;
            }
            let clean = url.split('?').next().unwrap_or(&url).to_string();
            if !candidates.iter().any(|(_, u, _)| *u == clean) {
                candidates.push((score, clean, anchor));
            }
        }
        rest = &after[end..];
    }
    // 音声リンクらしいものが複数あればそれら全部（分割ファイル）、
    // 1つだけならそれ、無ければ最初のMP3リンクを単独で使う
    let scored: Vec<(String, String)> = candidates
        .iter()
        .filter(|(score, _, _)| *score > 0)
        .map(|(_, url, anchor)| (url.clone(), anchor.clone()))
        .collect();
    if !scored.is_empty() {
        return scored;
    }
    if let Some((_, url, anchor)) = candidates.into_iter().next() {
        return vec![(url, anchor)];
    }
    // アンカーでない裸のURLにも対応
    for token in content_html.split(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        if token.starts_with("http") && token.contains(".mp3") && is_official_mp3(token) {
            let clean = decode_entities(token);
            return vec![(
                clean.split('?').next().unwrap_or(&clean).to_string(),
                String::new(),
            )];
        }
    }
    Vec::new()
}

fn extract_mp3(content_html: &str) -> Option<String> {
    extract_mp3s(content_html)
        .into_iter()
        .next()
        .map(|(url, _)| url)
}

/// 分割エピソードのタイトル接尾辞。表記を揃えるため通常の数字を使う。
fn part_suffix(_anchor: &str, part: u32, _total: usize) -> String {
    format!(" （その{part}）")
}

/// 記事本文の最初の画像URLを取り出す（番組バナー／アイキャッチ相当）。
/// 追加リクエストなしで、取得済みの本文から抽出する。
fn extract_image(content_html: &str) -> Option<String> {
    let mut rest = content_html;
    while let Some(pos) = rest.find("<img") {
        let tag = &rest[pos..];
        let Some(src_pos) = tag.find("src=\"") else {
            rest = &tag[4..];
            continue;
        };
        let after = &tag[src_pos + 5..];
        let Some(end) = after.find('"') else { break };
        let url = decode_entities(&after[..end]);
        if (url.contains("omocoro.jp") || url.contains("omocoro.heteml.net"))
            && !url.contains("emoji")
            && !url.contains("gravatar")
        {
            return Some(url);
        }
        rest = &after[end..];
    }
    None
}

// ------------------------------------------------------------------ 日付処理

/// (年, 月, 日) から 1970-01-01 からの日数を求める（Howard Hinnantのアルゴリズム）。
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// 1970-01-01 からの日数から (年, 月, 日) を求める。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Unix時刻（秒, UTC）を RFC 2822 形式にする。例: "Wed, 30 Dec 2026 15:00:40 +0000"
fn format_rfc2822(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86400);
    let secs = unix_secs.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    let weekday = WEEKDAYS[days.rem_euclid(7) as usize];
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} +0000",
        weekday,
        day,
        MONTHS[(month - 1) as usize],
        year,
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// ISO形式の日時文字列を Unix時刻（秒, UTC）に変換する。
/// "2026-12-30T15:00:40+00:00" / "2026-12-31T00:00:40+09:00" / 末尾Z に対応。
fn parse_iso_to_unix(iso: &str) -> Option<i64> {
    let (date, rest) = iso.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;

    let (time, offset_secs) = if let Some(t) = rest.strip_suffix('Z') {
        (t, 0i64)
    } else if let Some(pos) = rest.rfind(['+', '-']) {
        let (t, offset) = rest.split_at(pos);
        let sign = if offset.starts_with('-') { -1 } else { 1 };
        let mut parts = offset[1..].split(':');
        let oh: i64 = parts.next()?.parse().ok()?;
        let om: i64 = parts.next().unwrap_or("0").parse().ok()?;
        (t, sign * (oh * 3600 + om * 60))
    } else {
        (rest, 0)
    };
    let mut time_parts = time.split(':');
    let hour: i64 = time_parts.next()?.parse().ok()?;
    let minute: i64 = time_parts.next().unwrap_or("0").parse().ok()?;
    let second: i64 = time_parts
        .next()
        .unwrap_or("0")
        .split('.')
        .next()?
        .parse()
        .ok()?;

    Some(
        days_from_civil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second
            - offset_secs,
    )
}

/// 分割エピソードの並び順を保つため、partごとに1分ずらす。
fn pub_date_offset(published: Option<&str>, fallback_id: u64, offset_secs: i64) -> String {
    if let Some(unix) = published.and_then(parse_iso_to_unix) {
        return format_rfc2822(unix + offset_secs);
    }
    // 日付が取れない場合は記事IDから単調増加する仮日時を使う（並び順維持のため）
    format_rfc2822(1_400_000_000 + fallback_id as i64)
}

fn now_rfc2822() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_rfc2822(secs)
}

// ------------------------------------------------------------------ フィード生成

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn build_feed(show: &Show, episodes: &[Episode], base_url: &str) -> String {
    let mut eps: Vec<&Episode> = episodes
        .iter()
        .filter(|e| e.show.as_deref() == Some(show.slug))
        .collect();
    eps.sort_by(|a, b| {
        (b.published.as_deref().unwrap_or(""), b.id, b.part).cmp(&(
            a.published.as_deref().unwrap_or(""),
            a.id,
            a.part,
        ))
    });

    let base = base_url.trim_end_matches('/');
    let feed_url = format!("{base}/feeds/{}.xml", show.slug);
    // チャンネル画像は最新エピソードの記事ヘッダー画像を使う。
    // 最新回に画像が無ければ、直近で画像のある回のもの、それも無ければ自作画像。
    let artwork = eps
        .iter()
        .find_map(|e| e.header_image.clone().or_else(|| e.image.clone()))
        .unwrap_or_else(|| format!("{base}/feeds/{}.png", show.slug));

    let mut items = String::new();
    for e in eps {
        let desc = format!(
            "{}\n公式記事ページ: {}",
            e.description.as_deref().unwrap_or(""),
            e.link
        )
        .trim()
        .to_string();
        let duration_tag = match e.duration_secs {
            Some(secs) => format!(
                "\n      <itunes:duration>{}:{:02}:{:02}</itunes:duration>",
                secs / 3600,
                (secs % 3600) / 60,
                secs % 60
            ),
            None => String::new(),
        };
        let image_tag = match e.header_image.as_ref().or(e.image.as_ref()) {
            Some(image) => format!("\n      <itunes:image href=\"{}\"/>", escape_xml(image)),
            None => String::new(),
        };
        items.push_str(&format!(
            "    <item>\n      <title>{}</title>\n      <link>{}</link>\n      <guid isPermaLink=\"false\">{}</guid>\n      <pubDate>{}</pubDate>\n      <description>{}</description>\n      <enclosure url=\"{}\" length=\"{}\" type=\"audio/mpeg\"/>{}{}\n    </item>\n",
            escape_xml(&e.title),
            escape_xml(&e.link),
            if e.part > 1 {
                format!("omocoro-radio-{}-part{}", e.id, e.part)
            } else {
                format!("omocoro-radio-{}", e.id)
            },
            pub_date_offset(e.published.as_deref(), e.id, (e.part as i64 - 1) * 60),
            escape_xml(&desc),
            escape_xml(e.mp3.as_deref().unwrap_or("")),
            e.length.unwrap_or(0),
            duration_tag,
            image_tag,
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"
     xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"
     xmlns:atom="http://www.w3.org/2005/Atom">
  <channel>
    <title>{}（非公式・個人利用）</title>
    <link>{}/radio/</link>
    <atom:link href="{}" rel="self" type="application/rss+xml"/>
    <description>{}</description>
    <language>ja</language>
    <lastBuildDate>{}</lastBuildDate>
    <itunes:author>{}</itunes:author>
    <itunes:explicit>false</itunes:explicit>
    <itunes:block>Yes</itunes:block>
    <itunes:image href="{}"/>
    <image>
      <url>{}</url>
      <title>{}</title>
      <link>{}/radio/</link>
    </image>
{}  </channel>
</rss>
"#,
        escape_xml(show.title),
        SITE,
        escape_xml(&feed_url),
        escape_xml(show.description),
        now_rfc2822(),
        escape_xml(show.author),
        escape_xml(&artwork),
        escape_xml(&artwork),
        escape_xml(show.title),
        SITE,
        items,
    )
}

// ------------------------------------------------------------------ API取得

#[derive(Debug, Deserialize)]
struct Rendered {
    rendered: String,
}

#[derive(Debug, Deserialize)]
struct Post {
    id: u64,
    date: Option<String>,
    date_gmt: Option<String>,
    link: Option<String>,
    title: Rendered,
    content: Rendered,
    excerpt: Option<Rendered>,
}

#[derive(Debug, Deserialize)]
struct Category {
    id: u64,
    #[allow(dead_code)]
    name: String,
}

fn parse_post(post: &Post) -> Option<Episode> {
    let title = strip_tags(&post.title.rendered);
    let mp3 = extract_mp3(&post.content.rendered)?;
    if title.is_empty() {
        return None;
    }
    let published = match (&post.date_gmt, &post.date) {
        (Some(gmt), _) => Some(format!("{gmt}+00:00")),
        (None, Some(local)) => Some(format!("{local}+09:00")),
        (None, None) => None,
    };
    Some(Episode {
        id: post.id,
        show: classify(&title).map(str::to_string),
        title,
        link: post
            .link
            .clone()
            .unwrap_or_else(|| format!("{SITE}/radio/{}/", post.id)),
        mp3: Some(mp3),
        published,
        description: post
            .excerpt
            .as_ref()
            .map(|e| strip_tags(&e.rendered))
            .filter(|s| !s.is_empty()),
        image: extract_image(&post.content.rendered),
        length: None,
        duration_secs: None,
        header_image: None,
        part: 1,
    })
}

/// 記事をエピソードに変換する。音声ファイルが複数あれば分割する。
fn parse_post_parts(post: &Post) -> Vec<Episode> {
    let Some(base) = parse_post(post) else {
        return Vec::new();
    };
    let mp3s = extract_mp3s(&post.content.rendered);
    if mp3s.len() <= 1 {
        return vec![base];
    }
    let total = mp3s.len();
    mp3s.into_iter()
        .enumerate()
        .map(|(i, (mp3, anchor))| {
            let part = (i + 1) as u32;
            let mut ep = base.clone();
            ep.part = part;
            ep.mp3 = Some(mp3);
            ep.title = format!("{}{}", base.title, part_suffix(&anchor, part, total));
            let _ = anchor;
            ep
        })
        .collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// カテゴリ「ラジオ」と、その子カテゴリすべてのIDを取得する。
fn fetch_category_ids(agent: &ureq::Agent) -> Result<Vec<u64>, Box<dyn std::error::Error>> {
    let url = format!(
        "{SITE}/wp-json/wp/v2/categories?parent={RADIO_CATEGORY_ID}&per_page=100&_fields=id,name"
    );
    let children: Vec<Category> = agent.get(&url).call()?.body_mut().read_json()?;
    let mut ids = vec![RADIO_CATEGORY_ID];
    ids.extend(children.iter().map(|c| c.id));
    Ok(ids)
}

/// ラジオ記事を1ページ分（100件）取得する。戻り値は (投稿リスト, 総ページ数)。
fn fetch_posts_page(
    agent: &ureq::Agent,
    category_ids: &[u64],
    page: u32,
) -> Result<(Vec<Post>, u32), Box<dyn std::error::Error>> {
    let categories = category_ids
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let url = format!(
        "{SITE}/wp-json/wp/v2/posts?categories={categories}&per_page=100&page={page}\
         &orderby=date&order=desc&_fields=id,date,date_gmt,link,title,content,excerpt"
    );
    let mut response = agent.get(&url).call()?;
    let total_pages = response
        .headers()
        .get("x-wp-totalpages")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(page);
    let posts: Vec<Post> = response.body_mut().read_json()?;
    Ok((posts, total_pages))
}

/// MP3の先頭部分（ID3タグ＋最初のフレーム）から再生時間を求める。
/// Xing/Infoヘッダに総フレーム数があれば正確に、無ければ
/// ファイルサイズとビットレートから推定する。
fn parse_mp3_duration(head: &[u8], total_length: u64) -> Option<u64> {
    // ID3v2タグをスキップ
    let mut offset = 0usize;
    if head.len() > 10 && &head[0..3] == b"ID3" {
        let size = ((head[6] as usize & 0x7f) << 21)
            | ((head[7] as usize & 0x7f) << 14)
            | ((head[8] as usize & 0x7f) << 7)
            | (head[9] as usize & 0x7f);
        offset = 10 + size;
    }
    // フレーム同期を探す
    let mut i = offset;
    while i + 4 <= head.len() {
        if head[i] == 0xff && head[i + 1] & 0xe0 == 0xe0 {
            break;
        }
        i += 1;
    }
    if i + 4 > head.len() {
        return None;
    }
    let b1 = head[i + 1];
    let b2 = head[i + 2];
    let version = (b1 >> 3) & 0x03; // 3=MPEG1, 2=MPEG2, 0=MPEG2.5
    let layer = (b1 >> 1) & 0x03; // 1=Layer III
    if version == 1 || layer != 1 {
        return None;
    }
    let bitrate_index = (b2 >> 4) & 0x0f;
    let sample_rate_index = (b2 >> 2) & 0x03;
    if bitrate_index == 0 || bitrate_index == 15 || sample_rate_index == 3 {
        return None;
    }
    let bitrate_kbps: u64 = if version == 3 {
        [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ][bitrate_index as usize]
    } else {
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bitrate_index as usize]
    };
    let sample_rate: u64 = match (version, sample_rate_index) {
        (3, 0) => 44100,
        (3, 1) => 48000,
        (3, 2) => 32000,
        (2, 0) => 22050,
        (2, 1) => 24000,
        (2, 2) => 16000,
        (0, 0) => 11025,
        (0, 1) => 12000,
        (0, 2) => 8000,
        _ => return None,
    };
    // Xing/Infoヘッダ（総フレーム数）を探す
    let frame_area = &head[i..head.len().min(i + 1024)];
    for tag in [b"Xing".as_slice(), b"Info".as_slice()] {
        if let Some(pos) = frame_area.windows(4).position(|w| w == tag) {
            let p = pos + 4;
            if p + 8 <= frame_area.len() {
                let flags = u32::from_be_bytes([
                    frame_area[p],
                    frame_area[p + 1],
                    frame_area[p + 2],
                    frame_area[p + 3],
                ]);
                if flags & 0x01 != 0 {
                    let frames = u32::from_be_bytes([
                        frame_area[p + 4],
                        frame_area[p + 5],
                        frame_area[p + 6],
                        frame_area[p + 7],
                    ]) as u64;
                    let samples_per_frame = if version == 3 { 1152 } else { 576 };
                    if frames > 0 {
                        return Some(frames * samples_per_frame / sample_rate);
                    }
                }
            }
        }
    }
    // 推定: (ファイルサイズ - ID3タグ) / ビットレート
    let audio_bytes = total_length.saturating_sub(offset as u64);
    Some(audio_bytes * 8 / (bitrate_kbps * 1000))
}

/// 記事ページHTMLからヘッダー画像URLを取り出す。
/// og:image / twitter:image メタタグを優先し、無ければ背景画像を探す。
fn parse_header_image(html: &str) -> Option<String> {
    for marker in ["og:image", "twitter:image"] {
        let mut rest = html;
        while let Some(pos) = rest.find(marker) {
            let tag_start = rest[..pos].rfind('<').unwrap_or(pos);
            let tag = &rest[tag_start..];
            let tag_end = tag.find('>').unwrap_or(tag.len());
            let tag = &tag[..tag_end];
            if let Some(content_pos) = tag.find("content=\"") {
                let after = &tag[content_pos + 9..];
                if let Some(end) = after.find('"') {
                    let url = decode_entities(&after[..end]);
                    if url.starts_with("http") {
                        return Some(url);
                    }
                }
            }
            rest = &rest[pos + marker.len()..];
        }
    }
    // 背景画像（background-image:url(...)）から公式アップロード画像を探す
    let mut rest = html;
    while let Some(pos) = rest.find("background-image") {
        let after = &rest[pos..];
        if let Some(url_pos) = after.find("url(") {
            let url_start = &after[url_pos + 4..];
            let url_start = url_start.trim_start_matches(['"', '\'']);
            if let Some(end) = url_start.find(['"', '\'', ')']) {
                let url = decode_entities(&url_start[..end]);
                if url.contains("omocoro.jp") && url.contains("/uploads/") {
                    return Some(url);
                }
            }
        }
        rest = &rest[pos + 16..];
    }
    None
}

/// 記事ページを取得してヘッダー画像URLを求める。
/// APIにはヘッダー画像が含まれないため、記事HTMLのhead部分を読む。
fn fetch_header_image(agent: &ureq::Agent, link: &str) -> Option<String> {
    let mut response = agent.get(link).call().ok()?;
    let body = response
        .body_mut()
        .with_config()
        .limit(512 * 1024)
        .read_to_vec()
        .ok()?;
    parse_header_image(&String::from_utf8_lossy(&body))
}

/// MP3の先頭64KBだけをRangeリクエストで取得し、
/// ファイルサイズと再生時間を求める（全ダウンロードはしない）。
fn fetch_mp3_metadata(agent: &ureq::Agent, mp3_url: &str) -> (Option<u64>, Option<u64>) {
    let Ok(mut response) = agent.get(mp3_url).header("Range", "bytes=0-65535").call() else {
        return (None, None);
    };
    let total_length = response
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.parse::<u64>().ok())
        .or_else(|| {
            response
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
        });
    let Ok(head) = response
        .body_mut()
        .with_config()
        .limit(128 * 1024)
        .read_to_vec()
    else {
        return (total_length, None);
    };
    let duration = total_length.and_then(|total| parse_mp3_duration(&head, total));
    (total_length, duration)
}

fn is_http_status(err: &(dyn std::error::Error + 'static), status: u16) -> bool {
    matches!(
        err.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::StatusCode(code)) if *code == status
    )
}

// ------------------------------------------------------------------ メイン

struct Args {
    pages: u32,
    delay: f64,
    base_url: String,
    skip_length: bool,
    max_new: usize,
    backfill: usize,
}

fn parse_args() -> Args {
    let mut args = Args {
        pages: 1,
        delay: 1.0,
        base_url: "https://example.github.io/REPO".to_string(),
        skip_length: false,
        max_new: 0,
        backfill: 20,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--pages" => args.pages = iter.next().and_then(|v| v.parse().ok()).unwrap_or(1),
            "--delay" => args.delay = iter.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
            "--base-url" => args.base_url = iter.next().unwrap_or(args.base_url),
            "--skip-length" => args.skip_length = true,
            "--max-new" => args.max_new = iter.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--backfill" => args.backfill = iter.next().and_then(|v| v.parse().ok()).unwrap_or(20),
            "--help" | "-h" => {
                println!(
                    "使い方: personal-radio-feeds [--pages N] [--delay 秒] \
                     [--base-url URL] [--skip-length] [--max-new N] [--backfill N]\n\
                     --pages 0 で取得せず、キャッシュからフィードだけ再生成します。"
                );
                std::process::exit(0);
            }
            other => eprintln!("不明な引数: {other}"),
        }
    }
    args
}

fn load_state(path: &Path) -> Vec<Episode> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, episodes: &[Episode]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut sorted: Vec<&Episode> = episodes.iter().collect();
    sorted.sort_by_key(|e| e.id);
    let text = serde_json::to_string_pretty(&sorted).expect("serialize episodes");
    std::fs::write(path, text)
}

/// 取得済み記事について、分割分のエピソードが不足していれば追加する。
/// 戻り値は追加した件数。
fn sync_missing_parts(episodes: &mut Vec<Episode>, post: &Post) -> usize {
    let parts = parse_post_parts(post);
    if parts.is_empty() {
        return 0;
    }
    let existing_mp3s: HashSet<String> = episodes
        .iter()
        .filter(|e| e.id == post.id)
        .filter_map(|e| e.mp3.clone())
        .collect();
    // 「音声リンクなし」マーカーがあれば part1 で置き換える
    if existing_mp3s.is_empty() {
        if let Some(marker) = episodes
            .iter_mut()
            .find(|e| e.id == post.id && e.mp3.is_none())
        {
            let header_image = marker.header_image.clone();
            *marker = parts[0].clone();
            marker.header_image = header_image;
        }
    }
    // 既存の part1 に接尾辞が無ければ付ける（分割表記の統一）
    if parts.len() > 1 {
        for ep in episodes
            .iter_mut()
            .filter(|e| e.id == post.id && e.part == 1)
        {
            if ep.title == parts[0].title.replace(&part_suffix("", 1, parts.len()), "") {
                ep.title = parts[0].title.clone();
            }
        }
    }
    let mut added = 0;
    for mut part in parts {
        // part番号が既存エピソードと衝突する場合は末尾に振り直す
        if episodes
            .iter()
            .any(|e| e.id == post.id && e.part == part.part && e.mp3 != part.mp3)
        {
            let next = episodes
                .iter()
                .filter(|e| e.id == post.id)
                .map(|e| e.part)
                .max()
                .unwrap_or(0)
                + 1;
            part.title = format!(
                "{}{}",
                part.title
                    .trim_end_matches(&part_suffix("", part.part, 0))
                    .to_string(),
                part_suffix("", next, 0)
            );
            part.part = next;
        }
        if let Some(mp3) = &part.mp3 {
            if !existing_mp3s.contains(mp3)
                && !episodes
                    .iter()
                    .any(|e| e.id == post.id && e.mp3.as_ref() == Some(mp3))
            {
                println!(
                    "  + [{}] {} (分割分を追加)",
                    part.show.as_deref().unwrap_or("other"),
                    part.title
                );
                episodes.push(part);
                added += 1;
            }
        }
    }
    added
}

/// カテゴリを新しい順に走査し、未取得の記事をキャッシュに追加する。
/// `only_configured_shows` が true の場合は、対象番組のタイトルに一致する記事だけを取り込む
/// （「連載」カテゴリにはラジオ以外の記事も多いため）。
#[allow(clippy::too_many_arguments)]
fn scan_category(
    agent: &ureq::Agent,
    category_ids: &[u64],
    max_pages: u32,
    only_configured_shows: bool,
    label: &str,
    args: &Args,
    episodes: &mut Vec<Episode>,
    known: &mut HashSet<u64>,
    data_file: &Path,
) -> Result<(usize, usize), Box<dyn std::error::Error>> {
    let (mut fetched, mut skipped) = (0usize, 0usize);
    for page in 1..=max_pages {
        let (posts, total_pages) = match fetch_posts_page(agent, category_ids, page) {
            Ok(result) => result,
            Err(err) if is_http_status(&*err, 400) => {
                println!("{label} page {page}: out of range (end of archive)");
                break;
            }
            Err(err) => return Err(err),
        };
        if posts.is_empty() {
            println!("{label} page {page}: empty (end of archive)");
            break;
        }
        let mut new_on_page = 0usize;
        for post in &posts {
            if known.contains(&post.id) {
                // 取得済みでも画像が無ければ本文から補完する（追加リクエストなし）
                for ep in episodes.iter_mut().filter(|e| e.id == post.id) {
                    if ep.image.is_none() {
                        ep.image = extract_image(&post.content.rendered);
                    }
                }
                // 「音声リンクなし」記録の再チェックと、分割分の不足追加
                new_on_page += sync_missing_parts(episodes, post);
                continue;
            }
            let title = strip_tags(&post.title.rendered);
            let show = classify(&title);
            if only_configured_shows && show.is_none() {
                continue;
            }
            new_on_page += 1;
            known.insert(post.id);
            let parts = parse_post_parts(post);
            if !parts.is_empty() {
                let header_image = if args.skip_length {
                    None
                } else {
                    let image = fetch_header_image(agent, &parts[0].link);
                    std::thread::sleep(Duration::from_secs_f64(args.delay));
                    image
                };
                for mut ep in parts {
                    if !args.skip_length {
                        let (length, duration) =
                            fetch_mp3_metadata(agent, ep.mp3.as_deref().unwrap_or(""));
                        ep.length = length;
                        ep.duration_secs = duration;
                        std::thread::sleep(Duration::from_secs_f64(args.delay));
                    }
                    ep.header_image = header_image.clone();
                    println!(
                        "  + [{}] {}",
                        ep.show.as_deref().unwrap_or("other"),
                        ep.title
                    );
                    episodes.push(ep);
                    fetched += 1;
                }
            } else {
                // 音声リンクの無い記事は再取得しないよう印を付けて保存する
                skipped += 1;
                episodes.push(Episode {
                    id: post.id,
                    show: show.map(str::to_string),
                    title,
                    link: post
                        .link
                        .clone()
                        .unwrap_or_else(|| format!("{SITE}/radio/{}/", post.id)),
                    mp3: None,
                    published: post.date_gmt.as_ref().map(|gmt| format!("{gmt}+00:00")),
                    description: None,
                    image: None,
                    length: None,
                    duration_secs: None,
                    header_image: None,
                    part: 1,
                });
            }
            if args.max_new > 0 && fetched + skipped >= args.max_new {
                break;
            }
        }
        println!(
            "{label} page {page}/{total_pages}: {} posts, {new_on_page} new",
            posts.len()
        );
        // 中断しても再開できるようページごとに保存
        save_state(data_file, episodes)?;
        if page >= total_pages {
            break;
        }
        if args.max_new > 0 && fetched + skipped >= args.max_new {
            break;
        }
        // 日次実行では、既知の記事だけのページで打ち切る
        if max_pages <= 2 && new_on_page == 0 {
            break;
        }
        std::thread::sleep(Duration::from_secs_f64(args.delay));
    }
    Ok((fetched, skipped))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let data_file = root.join("data/episodes.json");
    let feeds_dir = root.join("docs/feeds");

    let mut episodes = load_state(&data_file);
    for ep in &mut episodes {
        if let Some(show) = classify(&ep.title) {
            ep.show = Some(show.to_string());
        }
    }
    let mut known: HashSet<u64> = episodes.iter().map(|e| e.id).collect();
    println!("cached episodes: {}", episodes.len());

    if args.pages > 0 {
        let agent = agent();
        let category_ids = fetch_category_ids(&agent)?;
        println!(
            "radio categories: {} (parent + children)",
            category_ids.len()
        );
        let (mut fetched, mut skipped) = scan_category(
            &agent,
            &category_ids,
            args.pages,
            false,
            "radio",
            &args,
            &mut episodes,
            &mut known,
            &data_file,
        )?;

        // 全件取得時は「連載」カテゴリも走査する。
        // 匿名ラジオ第1〜51回など、ラジオカテゴリができる前の回はこちらにある。
        if args.pages >= 10 {
            println!("also scanning rensai category for early episodes");
            let (f, sk) = scan_category(
                &agent,
                &[RENSAI_CATEGORY_ID],
                20,
                true,
                "rensai",
                &args,
                &mut episodes,
                &mut known,
                &data_file,
            )?;
            fetched += f;
            skipped += sk;
        }
        println!(
            "fetched: {fetched}, skipped(no audio): {skipped}, total cached: {}",
            episodes.len()
        );

        // 再生時間・ファイルサイズの漸進バックフィル。
        // 負荷をかけないよう、1回の実行で args.backfill 件まで（新しい順）。
        if args.backfill > 0 {
            let mut targets: Vec<usize> = episodes
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.mp3.is_some() && (e.duration_secs.is_none() || e.header_image.is_none())
                })
                .map(|(i, _)| i)
                .collect();
            targets.sort_by(|&a, &b| episodes[b].published.cmp(&episodes[a].published));
            let remaining = targets.len();
            let mut done = 0usize;
            for index in targets.into_iter().take(args.backfill) {
                let mut progressed = false;
                if episodes[index].duration_secs.is_none() {
                    let mp3 = episodes[index].mp3.clone().unwrap_or_default();
                    let (length, duration) = fetch_mp3_metadata(&agent, &mp3);
                    if duration.is_some() {
                        episodes[index].length = length;
                        episodes[index].duration_secs = duration;
                        progressed = true;
                    }
                    std::thread::sleep(Duration::from_secs_f64(args.delay));
                }
                if episodes[index].header_image.is_none() {
                    let link = episodes[index].link.clone();
                    if let Some(image) = fetch_header_image(&agent, &link) {
                        episodes[index].header_image = Some(image);
                        progressed = true;
                    }
                    std::thread::sleep(Duration::from_secs_f64(args.delay));
                }
                if progressed {
                    done += 1;
                }
            }
            if remaining > 0 {
                println!(
                    "metadata backfill: {done} done, {} remaining",
                    remaining - done
                );
                save_state(&data_file, &episodes)?;
            }
        }
    }

    save_state(&data_file, &episodes)?;

    let playable: Vec<Episode> = episodes
        .iter()
        .filter(|e| e.mp3.is_some() && e.show.is_some())
        .cloned()
        .collect();
    std::fs::create_dir_all(&feeds_dir)?;
    for show in SHOWS {
        let xml = build_feed(show, &playable, &args.base_url);
        let out = feeds_dir.join(format!("{}.xml", show.slug));
        std::fs::write(&out, xml)?;
        let count = playable
            .iter()
            .filter(|e| e.show.as_deref() == Some(show.slug))
            .count();
        println!("feed: {}.xml ({count} episodes)", show.slug);
    }

    let other: Vec<&Episode> = episodes
        .iter()
        .filter(|e| e.mp3.is_some() && e.show.is_none())
        .collect();
    if !other.is_empty() {
        println!(
            "note: {} episodes did not match any configured show",
            other.len()
        );
        for e in other.iter().take(20) {
            println!("  ? {}", e.title);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ テスト

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify() {
        assert_eq!(
            classify("【548】ARuFa・恐山の匿名ラジオ「x」"),
            Some("tokumei")
        );
        assert_eq!(
            classify("【359】マンスーン・ヤスミノの音声放送「x」"),
            Some("onsei-hoso")
        );
        assert_eq!(
            classify("【344】ラジオ・モンゴルナイトフィーバー 「x」"),
            Some("mongol-night-fever")
        );
        assert_eq!(
            classify("ニュース！オモコロウォッチ！201「x」"),
            Some("omocoro-watch")
        );
        assert_eq!(
            classify("ありっちゃありアワー122「x」"),
            Some("ariccha-ari")
        );
        assert_eq!(
            classify("ありっちゃありスパーク・梵108「x」"),
            Some("ariccha-ari")
        );
        assert_eq!(classify("【01】かまみく「x」"), Some("kamamiku"));
        assert_eq!(
            classify("【46】「くそラジオ」かまってみくのしんLove you"),
            Some("kamamiku")
        );
        assert_eq!(
            classify("【021】長島・加藤のイうてるマにイっちゃってる「x」"),
            Some("iuteruma")
        );
        assert_eq!(
            classify("ラジオ漫画犬漂流編24「x」"),
            Some("radio-mangaken")
        );
        assert_eq!(classify("【01】ながみく∞「x」"), Some("kamamiku"));
        assert_eq!(
            classify("【スペシャルウィーク】凸ノ・セブ山のシャッフルコンビラジオ"),
            Some("sonota")
        );
    }

    #[test]
    fn test_extract_mp3_prefers_download_link() {
        let content = r#"<p><a href="https://omocoro.heteml.net/radio/tokumei/old.mp3">前回の音声</a></p>
            <p><a href="https://omocoro.heteml.net/radio/tokumei/abc123.mp3?_=1">※ダウンロードはこちら</a></p>"#;
        assert_eq!(
            extract_mp3(content).as_deref(),
            Some("https://omocoro.heteml.net/radio/tokumei/abc123.mp3")
        );
        assert_eq!(extract_mp3("<p>音声なし</p>"), None);
        // 公式以外のMP3は対象外
        assert_eq!(
            extract_mp3(r#"<a href="https://example.com/x.mp3">ダウンロード</a>"#),
            None
        );
    }

    #[test]
    fn test_parse_post() {
        let post: Post = serde_json::from_str(
            r#"{
                "id": 604268,
                "date": "2026-12-31T00:00:40",
                "date_gmt": "2026-12-30T15:00:40",
                "link": "https://omocoro.jp/radio/604268/",
                "title": {"rendered": "【548】ARuFa・恐山の匿名ラジオ「テスト回」"},
                "excerpt": {"rendered": "<p>第548回はテストです。</p>"},
                "content": {"rendered": "<p><a href=\"https://omocoro.heteml.net/radio/tokumei/abc123.mp3\">※ダウンロードはこちら</a></p>"}
            }"#,
        )
        .unwrap();
        let ep = parse_post(&post).unwrap();
        assert_eq!(ep.show.as_deref(), Some("tokumei"));
        assert!(ep.mp3.unwrap().ends_with("abc123.mp3"));
        assert_eq!(ep.published.as_deref(), Some("2026-12-30T15:00:40+00:00"));
        assert_eq!(ep.description.as_deref(), Some("第548回はテストです。"));
    }

    #[test]
    fn test_dates() {
        // 2026-12-30 は水曜日、2026-12-31 は木曜日
        assert_eq!(
            pub_date_offset(Some("2026-12-30T15:00:40+00:00"), 1, 0),
            "Wed, 30 Dec 2026 15:00:40 +0000"
        );
        assert_eq!(
            pub_date_offset(Some("2026-12-31T00:00:40+09:00"), 1, 0),
            "Wed, 30 Dec 2026 15:00:40 +0000"
        );
        assert_eq!(format_rfc2822(0), "Thu, 01 Jan 1970 00:00:00 +0000");
    }

    #[test]
    fn test_parse_mp3_duration() {
        // MPEG1 Layer III, 128kbps, 44.1kHz のフレームヘッダ
        let mut head = vec![0xff, 0xfb, 0x90, 0x00];
        head.resize(1024, 0);
        // 128kbps で 3600秒分 = 57,600,000 バイト
        assert_eq!(parse_mp3_duration(&head, 57_600_000), Some(3600));
        // ID3v2タグ付き
        let mut tagged = b"ID3\x03\x00\x00\x00\x00\x00\x21".to_vec(); // サイズ33
        tagged.resize(10 + 33, 0);
        tagged.extend_from_slice(&head);
        assert_eq!(parse_mp3_duration(&tagged, 57_600_000 + 43), Some(3600));
        // Xingヘッダ（総フレーム数）優先
        let mut xing = head.clone();
        xing[36..40].copy_from_slice(b"Xing");
        xing[40..44].copy_from_slice(&1u32.to_be_bytes()); // flags: framesあり
        xing[44..48].copy_from_slice(&44100u32.to_be_bytes()); // 44100フレーム
                                                               // 44100 * 1152 / 44100 = 1152秒
        assert_eq!(parse_mp3_duration(&xing, 57_600_000), Some(1152));
        assert_eq!(parse_mp3_duration(b"not mp3", 1000), None);
    }

    #[test]
    fn test_extract_image() {
        let content =
            r#"<p><img src="https://omocoro.jp/assets/uploads/banner.png" alt="タイトル"></p>"#;
        assert_eq!(
            extract_image(content).as_deref(),
            Some("https://omocoro.jp/assets/uploads/banner.png")
        );
        assert_eq!(extract_image("<p>画像なし</p>"), None);
    }

    #[test]
    fn test_channel_artwork() {
        let make_ep =
            |id: u64, published: &str, header: Option<&str>, image: Option<&str>| Episode {
                id,
                show: Some("tokumei".to_string()),
                title: format!("回{id}"),
                link: format!("https://omocoro.jp/radio/{id}/"),
                mp3: Some("https://omocoro.heteml.net/radio/tokumei/x.mp3".to_string()),
                published: Some(published.to_string()),
                description: None,
                image: image.map(str::to_string),
                length: None,
                duration_secs: None,
                header_image: header.map(str::to_string),
                part: 1,
            };
        // チャンネル画像は最新エピソードのヘッダー画像
        let eps = vec![
            make_ep(
                1,
                "2026-01-01T00:00:00+09:00",
                Some("https://omocoro.jp/assets/uploads/old.png"),
                None,
            ),
            make_ep(
                2,
                "2026-01-08T00:00:00+09:00",
                Some("https://omocoro.jp/assets/uploads/new.png"),
                None,
            ),
        ];
        let xml = build_feed(&SHOWS[0], &eps, "https://user.github.io/repo");
        assert!(xml.contains("<itunes:image href=\"https://omocoro.jp/assets/uploads/new.png\"/>"));
        // 最新回に画像が無ければ直近で画像のある回、それも無ければ自作画像
        let eps = vec![make_ep(1, "2026-01-01T00:00:00+09:00", None, None)];
        let xml = build_feed(&SHOWS[0], &eps, "https://user.github.io/repo");
        assert!(
            xml.contains("<itunes:image href=\"https://user.github.io/repo/feeds/tokumei.png\"/>")
        );
    }

    #[test]
    fn test_parse_header_image() {
        let html = r#"<head><meta property="og:image" content="https://omocoro.jp/assets/uploads/header.jpg"></head>"#;
        assert_eq!(
            parse_header_image(html).as_deref(),
            Some("https://omocoro.jp/assets/uploads/header.jpg")
        );
        let html = r#"<div style="background-image:url('https://omocoro.jp/assets/uploads/bg.jpg')"></div>"#;
        assert_eq!(
            parse_header_image(html).as_deref(),
            Some("https://omocoro.jp/assets/uploads/bg.jpg")
        );
        assert_eq!(parse_header_image("<html>no image</html>"), None);
    }

    #[test]
    fn test_multi_part_episodes() {
        let post: Post = serde_json::from_str(
            r#"{"id":558629,"date":"2026-01-29T00:00:05","date_gmt":"2026-01-28T15:00:05",
                "link":"https://omocoro.jp/radio/558629/",
                "title":{"rendered":"【500】ARuFa・恐山の匿名ラジオ「祝500回記念！500分ラジオ」"},
                "content":{"rendered":"<p>音声だけ聴くときは↓のリンク①～⑦からどうぞ！</p><p><a href=\"https://omocoro.heteml.net/radio/tokumei/500no1.mp3\">500分ラジオその①（01:27:35）</a><a href=\"https://omocoro.heteml.net/radio/tokumei/500no2.mp3\">500分ラジオその②（01:00:19）</a><a href=\"https://omocoro.heteml.net/radio/tokumei/500no3.mp3\">500分ラジオその③（01:03:04）</a></p>"}}"#,
        )
        .unwrap();
        let parts = parse_post_parts(&post);
        assert_eq!(parts.len(), 3);
        assert!(parts[0].title.ends_with("（その1）"));
        assert!(parts[1].title.ends_with("（その2）"));
        assert_eq!(parts[2].part, 3);
        assert!(parts[2].mp3.as_deref().unwrap().ends_with("500no3.mp3"));

        // 既存キャッシュに part1 だけある場合、不足分が追加される
        let mut episodes = vec![parts[0].clone()];
        assert_eq!(sync_missing_parts(&mut episodes, &post), 2);
        assert_eq!(episodes.len(), 3);
        // 再度呼んでも重複しない
        assert_eq!(sync_missing_parts(&mut episodes, &post), 0);

        // 「音声リンクなし」マーカーは part1 に置き換わる
        let mut marker = parts[0].clone();
        marker.mp3 = None;
        marker.title = "【500】ARuFa・恐山の匿名ラジオ「祝500回記念！500分ラジオ」".to_string();
        let mut episodes = vec![marker];
        assert_eq!(sync_missing_parts(&mut episodes, &post), 2);
        assert_eq!(episodes.len(), 3);
        assert!(episodes.iter().all(|e| e.mp3.is_some()));

        // フィードでは guid と pubDate が part ごとに分かれる
        let xml = build_feed(&SHOWS[0], &episodes, "https://user.github.io/repo");
        assert_eq!(xml.matches("<item>").count(), 3);
        assert!(xml.contains("omocoro-radio-558629-part2"));
    }

    #[test]
    fn test_build_feed() {
        let episodes = vec![
            Episode {
                id: 604268,
                show: Some("tokumei".to_string()),
                title: "【548】テスト & <回>".to_string(),
                link: "https://omocoro.jp/radio/604268/".to_string(),
                mp3: Some("https://omocoro.heteml.net/radio/tokumei/abc123.mp3".to_string()),
                published: Some("2026-12-30T15:00:40+00:00".to_string()),
                description: Some("説明".to_string()),
                image: None,
                length: Some(12345678),
                duration_secs: Some(3723),
                header_image: None,
                part: 1,
            },
            Episode {
                id: 1,
                show: Some("kamamiku".to_string()),
                title: "別番組".to_string(),
                link: "https://omocoro.jp/radio/1/".to_string(),
                mp3: Some("https://omocoro.heteml.net/radio/kamamicu/1.mp3".to_string()),
                published: Some("2020-01-01T00:00:00+09:00".to_string()),
                description: None,
                image: None,
                length: None,
                duration_secs: None,
                header_image: None,
                part: 1,
            },
        ];
        let xml = build_feed(&SHOWS[0], &episodes, "https://user.github.io/repo");
        assert_eq!(xml.matches("<item>").count(), 1);
        assert!(xml.contains(r#"length="12345678" type="audio/mpeg""#));
        assert!(xml.contains("<itunes:block>Yes</itunes:block>"));
        assert!(xml.contains("【548】テスト &amp; &lt;回&gt;"));
        assert!(xml.contains("Wed, 30 Dec 2026 15:00:40 +0000"));
        assert!(xml.contains("<itunes:duration>1:02:03</itunes:duration>"));
    }
}
