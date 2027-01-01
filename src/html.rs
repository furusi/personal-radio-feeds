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

/// URLが画像ファイルを指しているか（クエリ文字列は無視する）。
pub(crate) fn is_image_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".gif"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

/// 説明文（APIの自動抜粋）を整形する。
/// ダウンロード案内などの定型文、BOM、nbsp、末尾の「[…]」を取り除く。
/// 抜粋が定型文の途中で切れている場合（末尾が定型文の接頭辞）も落とす。
pub(crate) fn clean_description(raw: &str) -> String {
    const BOILERPLATE: &[&str] = &[
        "※ラジオ音声版ダウンロードはこちらから",
        "ラジオ音声版ダウンロードはこちらから",
        "※ダウンロードはこちらから",
        "※ダウンロードはこちら",
        "ダウンロードはこちらから",
        "ダウンロードはこちら",
        "音声だけ聴くときはこちらから",
        "※Youtube版では話題に合わせて画像が表示されることがあります。",
        "※YouTube版では話題に合わせて画像が表示されることがあります。",
        "Youtube版では話題に合わせて画像が表示されることがあります。",
        "YouTube版では話題に合わせて画像が表示されることがあります。",
    ];
    // BOMと、XMLに入れられない制御文字（\x08等）を落とす
    let mut text: String = raw
        .chars()
        .filter(|c| *c != '\u{feff}' && (!c.is_control() || matches!(c, '\n' | '\t')))
        .collect();
    text = text.replace('\u{a0}', " ");
    // 「音声だけ聴くときは↓のリンク①～⑦からどうぞ！」形式
    if let Some(start) = text.find("音声だけ聴く") {
        if let Some(end) = text[start..].find("どうぞ！") {
            let end = start + end + "どうぞ！".len();
            text.replace_range(start..end, " ");
        }
    }
    for phrase in BOILERPLATE {
        text = text.replace(phrase, " ");
    }
    text = text.replace("[…]", " ").replace("[...]", " ");
    // 空白を1つに潰す（全角スペースも含む）
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // 末尾で切れた定型文の断片（例: 「… ※ラ」）を落とす
    loop {
        let trimmed = text.trim_end_matches([' ', '&', '※', '↓']).to_string();
        let mut stripped = false;
        for phrase in BOILERPLATE.iter().filter(|p| p.starts_with('※')) {
            // 定型文の接頭辞で終わっていたら、その分を落とす
            // （「※ラ」のような2文字の断片も対象。※無しの定型文は
            // 「ラジオ」のような通常の語尾と区別できないため対象外）
            let chars: Vec<(usize, char)> = phrase.char_indices().collect();
            for (char_count, &(byte_pos, _)) in chars.iter().enumerate().skip(2).rev() {
                let prefix = &phrase[..byte_pos];
                // 英字だけの短い接頭辞（"You"等）で誤って落とさない
                if char_count < 3 && !prefix.starts_with('※') {
                    continue;
                }
                if !prefix.chars().any(|c| c as u32 > 0x2000) {
                    continue;
                }
                if trimmed.ends_with(prefix) {
                    text = trimmed[..trimmed.len() - prefix.len()].to_string();
                    stripped = true;
                    break;
                }
            }
            if stripped {
                break;
            }
        }
        if !stripped {
            text = trimmed;
            break;
        }
    }
    text.trim_start_matches([' ', '※', '↓', '&'])
        .trim_end_matches([' ', '&'])
        .to_string()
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
            && is_image_url(&url)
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
    fn test_clean_description() {
        // 定型文・BOM・nbsp・[…] の除去
        assert_eq!(
            clean_description(
                "\u{feff}\u{feff} ※ダウンロードはこちらから \u{a0} モンフィー本日のメニュー ★お題 […]"
            ),
            "モンフィー本日のメニュー ★お題"
        );
        assert_eq!(
            clean_description(
                "音声だけ聴くときはこちらから ※Youtube版では話題に合わせて画像が表示されることがあります。 \u{a0} 第548回はテストです。 […]"
            ),
            "第548回はテストです。"
        );
        // 文中・文末の定型文、途中で切れた定型文
        assert_eq!(
            clean_description(
                "第55回「草むしり」\u{a0} ※ダウンロードはこちらから \u{a0} ◆電子おはがき◆"
            ),
            "第55回「草むしり」 ◆電子おはがき◆"
        );
        assert_eq!(
            clean_description("雨、凄いです。 ※ラ […]"),
            "雨、凄いです。"
        );
        assert_eq!(
            clean_description("音声だけ聴くときは↓のリンク①～⑦からどうぞ！ 500分ラジオ […]"),
            "500分ラジオ"
        );
        // 通常の文はそのまま（冪等）
        let once = clean_description("  普通の　説明文です。  ");
        assert_eq!(once, "普通の 説明文です。");
        assert_eq!(clean_description(&once), once);
        assert_eq!(clean_description("※ダウンロードはこちらから […]"), "");
        // XMLに入れられない制御文字
        assert_eq!(
            clean_description("2021年10月8日\u{8}（金）"),
            "2021年10月8日（金）"
        );
    }

    #[test]
    fn test_is_image_url() {
        assert!(is_image_url("https://omocoro.jp/assets/uploads/a.jpg"));
        assert!(is_image_url("https://omocoro.jp/assets/uploads/a.PNG?v=1"));
        assert!(!is_image_url(
            "https://omocoro.heteml.net/radio/gohoukoku.mp3?_=69"
        ));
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
