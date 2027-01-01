//! オモコロ公式API・記事ページ・MP3ファイルからの取得処理。

use std::time::Duration;

use serde::Deserialize;

use crate::episode::Episode;
use crate::html::{
    clean_description, extract_image, extract_mp3, extract_mp3s, parse_header_image, part_suffix,
    strip_tags,
};
use crate::shows::classify_episode;
use crate::{RADIO_CATEGORY_ID, SITE, USER_AGENT};

#[derive(Debug, Deserialize)]
pub(crate) struct Rendered {
    pub(crate) rendered: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Post {
    pub(crate) id: u64,
    pub(crate) date: Option<String>,
    pub(crate) date_gmt: Option<String>,
    pub(crate) link: Option<String>,
    pub(crate) title: Rendered,
    pub(crate) content: Rendered,
    pub(crate) excerpt: Option<Rendered>,
    #[serde(default)]
    pub(crate) modified_gmt: Option<String>,
    #[serde(default)]
    pub(crate) tags: Vec<u64>,
}

/// 軽量走査用（タグ・更新日時の補完のみ。本文は取得しない）。
#[derive(Debug, Deserialize)]
pub(crate) struct LightPost {
    pub(crate) id: u64,
    #[serde(default)]
    pub(crate) modified_gmt: Option<String>,
    #[serde(default)]
    pub(crate) tags: Vec<u64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Category {
    pub(crate) id: u64,
    #[allow(dead_code)]
    pub(crate) name: String,
}

pub(crate) fn post_published(post: &Post) -> Option<String> {
    match (&post.date_gmt, &post.date) {
        (Some(gmt), _) => Some(format!("{gmt}+00:00")),
        (None, Some(local)) => Some(format!("{local}+09:00")),
        (None, None) => None,
    }
}

pub(crate) fn parse_post(post: &Post) -> Option<Episode> {
    let title = strip_tags(&post.title.rendered);
    let mp3 = extract_mp3(&post.content.rendered)?;
    if title.is_empty() {
        return None;
    }
    let published = post_published(post);
    Some(Episode {
        id: post.id,
        show: classify_episode(&post.tags, &title).map(str::to_string),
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
            .map(|e| clean_description(&strip_tags(&e.rendered)))
            .filter(|s| !s.is_empty()),
        image: extract_image(&post.content.rendered),
        length: None,
        duration_secs: None,
        header_image: None,
        part: 1,
        backfill_attempts: 0,
        modified_gmt: post.modified_gmt.clone(),
        tags: post.tags.clone(),
    })
}

/// 記事をエピソードに変換する。音声ファイルが複数あれば分割する。
pub(crate) fn parse_post_parts(post: &Post) -> Vec<Episode> {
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

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// カテゴリ「ラジオ」と、その子カテゴリすべてのIDを取得する。
pub(crate) fn fetch_category_ids(
    agent: &ureq::Agent,
) -> Result<Vec<u64>, Box<dyn std::error::Error>> {
    let url = format!(
        "{SITE}/wp-json/wp/v2/categories?parent={RADIO_CATEGORY_ID}&per_page=100&_fields=id,name"
    );
    let children: Vec<Category> = agent.get(&url).call()?.body_mut().read_json()?;
    let mut ids = vec![RADIO_CATEGORY_ID];
    ids.extend(children.iter().map(|c| c.id));
    Ok(ids)
}

fn categories_param(category_ids: &[u64]) -> String {
    category_ids
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn fetch_page<T: serde::de::DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    page: u32,
) -> Result<(Vec<T>, u32), Box<dyn std::error::Error>> {
    let mut response = agent.get(url).call()?;
    let total_pages = response
        .headers()
        .get("x-wp-totalpages")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(page);
    let posts: Vec<T> = response.body_mut().read_json()?;
    Ok((posts, total_pages))
}

const POST_FIELDS: &str = "id,date,date_gmt,modified_gmt,link,title,content,excerpt,tags";

/// ラジオ記事を1ページ分（100件）取得する。戻り値は (投稿リスト, 総ページ数)。
pub(crate) fn fetch_posts_page(
    agent: &ureq::Agent,
    category_ids: &[u64],
    page: u32,
) -> Result<(Vec<Post>, u32), Box<dyn std::error::Error>> {
    let url = format!(
        "{SITE}/wp-json/wp/v2/posts?categories={}&per_page=100&page={page}\
         &orderby=date&order=desc&_fields={POST_FIELDS}",
        categories_param(category_ids)
    );
    fetch_page(agent, &url, page)
}

/// 指定日時（JSTローカル時刻のISO形式）以降に更新された記事を1ページ分取得する。
/// modified_after はサイトのローカル時刻として解釈される。
pub(crate) fn fetch_modified_page(
    agent: &ureq::Agent,
    category_ids: &[u64],
    since_jst: &str,
    page: u32,
) -> Result<(Vec<Post>, u32), Box<dyn std::error::Error>> {
    let url = format!(
        "{SITE}/wp-json/wp/v2/posts?categories={}&modified_after={since_jst}\
         &per_page=100&page={page}&orderby=modified&order=desc&_fields={POST_FIELDS}",
        categories_param(category_ids)
    );
    fetch_page(agent, &url, page)
}

/// タグと更新日時だけを1ページ分取得する（本文なしの軽量走査用）。
pub(crate) fn fetch_light_page(
    agent: &ureq::Agent,
    category_ids: &[u64],
    page: u32,
) -> Result<(Vec<LightPost>, u32), Box<dyn std::error::Error>> {
    let url = format!(
        "{SITE}/wp-json/wp/v2/posts?categories={}&per_page=100&page={page}\
         &orderby=date&order=desc&_fields=id,modified_gmt,tags",
        categories_param(category_ids)
    );
    fetch_page(agent, &url, page)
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

/// 記事ページを取得してヘッダー画像URLを求める。
/// APIにはヘッダー画像が含まれないため、記事HTMLのhead部分を読む。
pub(crate) fn fetch_header_image(agent: &ureq::Agent, link: &str) -> Option<String> {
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
pub(crate) fn fetch_mp3_metadata(agent: &ureq::Agent, mp3_url: &str) -> (Option<u64>, Option<u64>) {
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

pub(crate) fn is_http_status(err: &(dyn std::error::Error + 'static), status: u16) -> bool {
    matches!(
        err.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::StatusCode(code)) if *code == status
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
