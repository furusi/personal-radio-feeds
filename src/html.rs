//! 記事HTMLからの抽出処理（MP3リンク、画像、エンティティ）。

/// HTMLエンティティをデコードする（よくあるものと数値参照）。
pub(crate) fn decode_entities(text: &str) -> String {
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

pub(crate) fn strip_tags(html: &str) -> String {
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
pub(crate) fn extract_mp3s(content_html: &str) -> Vec<(String, String)> {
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

pub(crate) fn extract_mp3(content_html: &str) -> Option<String> {
    extract_mp3s(content_html)
        .into_iter()
        .next()
        .map(|(url, _)| url)
}

/// 分割エピソードのタイトル接尾辞。表記を揃えるため通常の数字を使う。
pub(crate) fn part_suffix(_anchor: &str, part: u32, _total: usize) -> String {
    format!(" （その{part}）")
}

/// 記事本文の最初の画像URLを取り出す（番組バナー／アイキャッチ相当）。
/// 追加リクエストなしで、取得済みの本文から抽出する。
pub(crate) fn extract_image(content_html: &str) -> Option<String> {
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

/// 記事ページHTMLからヘッダー画像URLを取り出す。
/// og:image / twitter:image メタタグを優先し、無ければ背景画像を探す。
pub(crate) fn parse_header_image(html: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
