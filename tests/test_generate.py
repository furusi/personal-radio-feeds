import sys
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from generate import SHOWS, build_feed, classify, extract_mp3, parse_post

POST = {
    "id": 604268,
    "date": "2026-12-31T00:00:40",
    "date_gmt": "2026-12-30T15:00:40",
    "link": "https://omocoro.jp/radio/604268/",
    "title": {"rendered": "【548】ARuFa・恐山の匿名ラジオ「テスト回」"},
    "excerpt": {"rendered": "<p>第548回はテストです。</p>"},
    "content": {
        "rendered": (
            '<p><a href="https://omocoro.heteml.net/radio/tokumei/old.mp3">前回の音声</a></p>'
            '<p><a href="https://omocoro.heteml.net/radio/tokumei/abc123.mp3?_=1">'
            "※ダウンロードはこちら</a></p>"
        )
    },
}


def test_classify():
    assert classify("【548】ARuFa・恐山の匿名ラジオ「x」") == "tokumei"
    assert classify("【359】マンスーン・ヤスミノの音声放送「x」") == "onsei-hoso"
    assert classify("【344】ラジオ・モンゴルナイトフィーバー 「x」") == "mongol-night-fever"
    assert classify("ニュース！オモコロウォッチ！201「x」") == "omocoro-watch"
    assert classify("ありっちゃありアワー122「x」") == "ariccha-ari"
    assert classify("ありっちゃありスパーク・梵108「x」") == "ariccha-ari"
    assert classify("【01】かまみく「x」") == "kamamiku"
    assert classify("【46】「くそラジオ」かまってみくのしんLove you") == "kamamiku"
    assert classify("【021】長島・加藤のイうてるマにイっちゃってる「x」") is None


def test_extract_mp3_prefers_download_link():
    assert (
        extract_mp3(POST["content"]["rendered"])
        == "https://omocoro.heteml.net/radio/tokumei/abc123.mp3"
    )
    assert extract_mp3("<p>音声なし</p>") is None
    # 公式以外のMP3は対象外
    assert extract_mp3('<a href="https://example.com/x.mp3">ダウンロード</a>') is None


def test_parse_post():
    ep = parse_post(POST)
    assert ep is not None
    assert ep["show"] == "tokumei"
    assert ep["mp3"].endswith("abc123.mp3")
    assert ep["published"] == "2026-12-30T15:00:40+00:00"
    assert ep["description"] == "第548回はテストです。"


def test_parse_post_without_audio_returns_none():
    post = dict(POST, content={"rendered": "<p>本文のみ</p>"})
    assert parse_post(post) is None


def test_build_feed_is_valid_xml_with_enclosure():
    show = SHOWS[0]
    episodes = [
        {
            "id": 604268,
            "show": "tokumei",
            "title": "【548】テスト & <回>",
            "link": "https://omocoro.jp/radio/604268/",
            "mp3": "https://omocoro.heteml.net/radio/tokumei/abc123.mp3",
            "published": "2026-12-30T15:00:40+00:00",
            "description": "説明",
            "image": None,
            "length": 12345678,
        },
        {
            "id": 1,
            "show": "kamamiku",
            "title": "別番組",
            "link": "https://omocoro.jp/radio/1/",
            "mp3": "https://omocoro.heteml.net/radio/kamamicu/1.mp3",
            "published": "2020-01-01T00:00:00+09:00",
            "description": "",
            "image": None,
            "length": None,
        },
    ]
    xml = build_feed(show, episodes, "https://user.github.io/repo")
    root = ET.fromstring(xml)
    items = root.findall("./channel/item")
    assert len(items) == 1
    enclosure = items[0].find("enclosure")
    assert enclosure.get("url").endswith(".mp3")
    assert enclosure.get("type") == "audio/mpeg"
    assert enclosure.get("length") == "12345678"
    ns = {"itunes": "http://www.itunes.com/dtds/podcast-1.0.dtd"}
    assert root.find("./channel/itunes:block", ns).text == "Yes"
