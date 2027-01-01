//! 生成前データの検証。問題は警告として返し、生成自体は止めない。
//! 警告は前回分（data/known_warnings.json）と比較され、
//! 新しく増えたものだけが通知対象になる。

use std::collections::{HashMap, HashSet};

use crate::date::parse_iso_to_unix;
use crate::episode::Episode;
use crate::html::is_image_url;
use crate::shows::classify_episode;

/// タイトルに回数らしい表記があるか（【548】、第548回、ウォッチ！201「…」など）。
/// イベント告知など、音声が無くて当然の記事と区別するために使う。
fn has_episode_number(title: &str) -> bool {
    // 【548】形式（中身が数字だけ）
    if let Some(start) = title.find('【') {
        if let Some(end) = title[start..].find('】') {
            let inner = &title[start + '【'.len_utf8()..start + end];
            if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    // 第548回 形式
    if let Some(pos) = title.find('第') {
        let rest = &title[pos + '第'.len_utf8()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with('回') {
            return true;
        }
    }
    // 番組名の直後に数字が続いて「が来る形式（例: オモコロウォッチ！201「…」）
    if let Some(pos) = title.find('「') {
        let before = &title[..pos];
        if before.chars().last().is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    false
}

pub(crate) fn validate(episodes: &[Episode], now_unix: i64) -> Vec<String> {
    let mut warnings: Vec<String> = Vec::new();

    // 同じMP3を複数の記事（または分割回）が指している
    // （公式側のリンク貼り間違いで、別回が再生されてしまう）
    let mut by_mp3: HashMap<&str, Vec<&Episode>> = HashMap::new();
    for ep in episodes.iter().filter(|e| e.mp3.is_some()) {
        by_mp3
            .entry(ep.mp3.as_deref().unwrap())
            .or_default()
            .push(ep);
    }
    for (mp3, eps) in &by_mp3 {
        let ids: HashSet<u64> = eps.iter().map(|e| e.id).collect();
        if ids.len() > 1 || eps.len() > 1 {
            let titles: Vec<String> = eps
                .iter()
                .map(|e| format!("「{}」(id={})", e.title, e.id))
                .collect();
            warnings.push(format!(
                "同じMP3を複数のエピソードが指しています: {} -> {mp3}",
                titles.join(" / ")
            ));
        }
    }

    // guid（記事ID+分割番号）の重複
    let mut seen: HashSet<(u64, u32)> = HashSet::new();
    for ep in episodes {
        if !seen.insert((ep.id, ep.part)) {
            warnings.push(format!(
                "guidが重複しています: id={} part={}「{}」",
                ep.id, ep.part, ep.title
            ));
        }
    }

    for ep in episodes {
        // 画像URLが画像を指していない
        for (label, url) in [("image", &ep.image), ("header_image", &ep.header_image)] {
            if let Some(url) = url {
                if !is_image_url(url) {
                    warnings.push(format!(
                        "{label}が画像URLではありません: 「{}」(id={}) {url}",
                        ep.title, ep.id
                    ));
                }
            }
        }
        // 番組判定に一致しない（sonotaフィードへフォールバックする）
        if ep.mp3.is_some() && classify_episode(&ep.tags, &ep.title).is_none() {
            warnings.push(format!(
                "番組判定に一致しないため「その他・単発」に入れました: 「{}」{}",
                ep.title, ep.link
            ));
        }
        // 公開日時が未来
        if let Some(published) = ep.published.as_deref().and_then(parse_iso_to_unix) {
            if published > now_unix + 86400 {
                warnings.push(format!(
                    "公開日時が未来です: 「{}」(id={}) {}",
                    ep.title,
                    ep.id,
                    ep.published.as_deref().unwrap_or("")
                ));
            }
            // 直近の回なのに音声リンクが無い（後から追加される可能性）
            if ep.mp3.is_none()
                && has_episode_number(&ep.title)
                && published > now_unix - 45 * 86400
                && published <= now_unix + 86400
            {
                warnings.push(format!(
                    "直近の回に音声リンクがありません: 「{}」{}",
                    ep.title, ep.link
                ));
            }
        }
        // 再生時間が極端
        if let Some(secs) = ep.duration_secs {
            if !(60..=6 * 3600).contains(&secs) {
                warnings.push(format!(
                    "再生時間が極端です（{secs}秒）: 「{}」(id={})",
                    ep.title, ep.id
                ));
            }
        }
    }

    warnings.sort();
    warnings.dedup();
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(id: u64, title: &str, mp3: Option<&str>) -> Episode {
        Episode {
            id,
            show: Some("tokumei".to_string()),
            title: title.to_string(),
            link: format!("https://omocoro.jp/radio/{id}/"),
            mp3: mp3.map(str::to_string),
            published: Some("2026-12-30T15:00:40+00:00".to_string()),
            description: None,
            image: None,
            length: None,
            duration_secs: None,
            header_image: None,
            part: 1,
            backfill_attempts: 0,
            modified_gmt: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn test_validate() {
        let now = parse_iso_to_unix("2027-01-01T00:00:00+00:00").unwrap();
        let eps = vec![
            ep(
                1,
                "【270】ラジオ・モンゴルナイトフィーバー「a」",
                Some("https://omocoro.heteml.net/x.mp3"),
            ),
            ep(
                2,
                "【271】ラジオ・モンゴルナイトフィーバー「b」",
                Some("https://omocoro.heteml.net/x.mp3"),
            ),
            ep(3, "【359】マンスーン・ヤスミノの音声放送「c」", None),
            ep(4, "【イベント】告知", None),
            ep(
                5,
                "知らない新番組「d」",
                Some("https://omocoro.heteml.net/y.mp3"),
            ),
        ];
        let warnings = validate(&eps, now);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.contains("同じMP3")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("音声リンクがありません")));
        assert!(warnings.iter().any(|w| w.contains("番組判定に一致しない")));
    }

    #[test]
    fn test_has_episode_number() {
        assert!(has_episode_number("【548】ARuFa・恐山の匿名ラジオ「x」"));
        assert!(has_episode_number("ニュース！オモコロウォッチ！201「x」"));
        assert!(!has_episode_number(
            "【イベント】オモコロウォッチ単独イベント"
        ));
        assert!(!has_episode_number("【2026年7月30日発売】グッズのお知らせ"));
    }
}
