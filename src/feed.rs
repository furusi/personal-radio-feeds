//! ポッドキャストRSSフィードの生成。

use crate::date::{format_rfc2822, parse_iso_to_unix, pub_date_offset};
use crate::episode::Episode;
use crate::html::clean_description;
use crate::shows::Show;
use crate::SITE;

fn escape_xml(text: &str) -> String {
    // XML 1.0 で使えない制御文字を落としてからエスケープする
    let text: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\r'))
        .collect();
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn build_feed(show: &Show, episodes: &[Episode], base_url: &str) -> String {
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
    for e in &eps {
        let cleaned = clean_description(e.description.as_deref().unwrap_or(""));
        let desc = if cleaned.is_empty() {
            format!("公式記事ページ: {}", e.link)
        } else {
            format!("{cleaned}\n公式記事ページ: {}", e.link)
        };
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

    // lastBuildDate は最新エピソードの公開日時に固定する。
    // 現在時刻にすると新着が無くても毎日フィードが変わり、
    // 無駄なコミットとアプリ側の再取得が発生するため。
    let last_build = eps
        .iter()
        .filter_map(|e| e.published.as_deref().and_then(parse_iso_to_unix))
        .max()
        .map(format_rfc2822)
        .unwrap_or_else(|| format_rfc2822(0));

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
        last_build,
        escape_xml(show.author),
        escape_xml(&artwork),
        escape_xml(&artwork),
        escape_xml(show.title),
        SITE,
        items,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shows::SHOWS;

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
                backfill_attempts: 0,
                modified_gmt: None,
                tags: Vec::new(),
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
                backfill_attempts: 0,
                modified_gmt: None,
                tags: Vec::new(),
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
                backfill_attempts: 0,
                modified_gmt: None,
                tags: Vec::new(),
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
