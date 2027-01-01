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

mod api;
mod date;
mod episode;
mod feed;
mod html;
mod shows;
mod validate;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use api::{
    agent, fetch_category_ids, fetch_header_image, fetch_light_page, fetch_modified_page,
    fetch_mp3_metadata, fetch_posts_page, is_http_status, parse_post_parts, post_published, Post,
};
use date::{format_iso_jst, now_unix};
use episode::Episode;
use feed::build_feed;
use html::{clean_description, extract_image, is_image_url, strip_tags};
use shows::{classify_episode, SHOWS};
use validate::validate;

pub(crate) const SITE: &str = "https://omocoro.jp";
/// WordPressカテゴリ「ラジオ」のID
pub(crate) const RADIO_CATEGORY_ID: u64 = 690;
/// WordPressカテゴリ「連載」のID。匿名ラジオ初期回など、
/// ラジオカテゴリができる前の回はこちらに属している。
pub(crate) const RENSAI_CATEGORY_ID: u64 = 4;
pub(crate) const USER_AGENT: &str =
    "personal-podcast-feed-generator/1.0 (private, non-commercial; links only to official audio)";

struct Args {
    pages: u32,
    delay: f64,
    base_url: String,
    skip_length: bool,
    max_new: usize,
    backfill: usize,
    modified_days: u32,
    light_scan: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        pages: 1,
        delay: 1.0,
        base_url: "https://example.github.io/REPO".to_string(),
        skip_length: false,
        max_new: 0,
        backfill: 100,
        modified_days: 14,
        light_scan: false,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--pages" => args.pages = iter.next().and_then(|v| v.parse().ok()).unwrap_or(1),
            "--delay" => args.delay = iter.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
            "--base-url" => args.base_url = iter.next().unwrap_or(args.base_url),
            "--skip-length" => args.skip_length = true,
            "--max-new" => args.max_new = iter.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--backfill" => args.backfill = iter.next().and_then(|v| v.parse().ok()).unwrap_or(100),
            "--modified-days" => {
                args.modified_days = iter.next().and_then(|v| v.parse().ok()).unwrap_or(14)
            }
            "--light-scan" => args.light_scan = true,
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

/// 取得済み記事を最新の投稿内容に同期する。
/// タイトル・説明文・番組判定・タグ・更新日時を更新し、音声リンクが
/// 差し替わっていれば置き換える（再生時間は補完し直す）。
/// 分割分が増えていれば追加し、無くなっていれば取り除く。
/// 戻り値は追加したエピソード数。
fn sync_existing_post(episodes: &mut Vec<Episode>, post: &Post) -> usize {
    let parts = parse_post_parts(post);
    if parts.is_empty() {
        // 音声リンクが無い（または消えた）記事。既存エピソードは残し、
        // メタデータだけ更新する。
        let title = strip_tags(&post.title.rendered);
        for ep in episodes.iter_mut().filter(|e| e.id == post.id) {
            if !title.is_empty() {
                ep.title = title.clone();
            }
            if let Some(show) = classify_episode(&post.tags, &ep.title) {
                ep.show = Some(show.to_string());
            }
            ep.tags = post.tags.clone();
            ep.modified_gmt = post.modified_gmt.clone();
            if ep.published.is_none() {
                ep.published = post_published(post);
            }
            if ep.image.is_none() {
                ep.image = extract_image(&post.content.rendered);
            }
        }
        return 0;
    }
    let mut added = 0;
    for part in &parts {
        // part番号が一致する既存（音声リンクなしマーカー含む）、
        // 無ければ同じMP3の既存を探す
        let index = episodes
            .iter()
            .position(|e| e.id == post.id && e.part == part.part)
            .or_else(|| {
                episodes
                    .iter()
                    .position(|e| e.id == post.id && e.mp3.is_some() && e.mp3 == part.mp3)
            });
        match index {
            Some(index) => {
                let ep = &mut episodes[index];
                if ep.mp3 != part.mp3 {
                    if ep.mp3.is_some() {
                        println!(
                            "  ~ [{}] {} (音声リンク更新)",
                            part.show.as_deref().unwrap_or("other"),
                            part.title
                        );
                    }
                    ep.mp3 = part.mp3.clone();
                    ep.length = None;
                    ep.duration_secs = None;
                    ep.backfill_attempts = 0;
                }
                ep.title = part.title.clone();
                ep.link = part.link.clone();
                ep.published = part.published.clone().or_else(|| ep.published.clone());
                ep.description = part.description.clone();
                if part.image.is_some() {
                    ep.image = part.image.clone();
                }
                if part.show.is_some() {
                    ep.show = part.show.clone();
                }
                ep.tags = part.tags.clone();
                ep.modified_gmt = part.modified_gmt.clone();
            }
            None => {
                println!(
                    "  + [{}] {} (分割分を追加)",
                    part.show.as_deref().unwrap_or("other"),
                    part.title
                );
                episodes.push(part.clone());
                added += 1;
            }
        }
    }
    // 記事から無くなった分割分を取り除く
    let part_numbers: HashSet<u32> = parts.iter().map(|p| p.part).collect();
    let part_mp3s: HashSet<&str> = parts.iter().filter_map(|p| p.mp3.as_deref()).collect();
    let before = episodes.len();
    episodes.retain(|e| {
        e.id != post.id
            || e.mp3.is_none()
            || part_numbers.contains(&e.part)
            || e.mp3.as_deref().is_some_and(|m| part_mp3s.contains(m))
    });
    if episodes.len() < before {
        println!(
            "  - id={} の分割分を{}件取り除きました",
            post.id,
            before - episodes.len()
        );
    }
    added
}

/// 未取得の記事をキャッシュに追加する。戻り値は (追加したエピソード数, 音声なし件数)。
fn add_new_post(
    agent: &ureq::Agent,
    args: &Args,
    post: &Post,
    episodes: &mut Vec<Episode>,
) -> (usize, usize) {
    let parts = parse_post_parts(post);
    if parts.is_empty() {
        // 音声リンクの無い記事は印を付けて保存し、後から追加されたら取り込む
        let title = strip_tags(&post.title.rendered);
        let show = classify_episode(&post.tags, &title);
        episodes.push(Episode {
            id: post.id,
            show: show.map(str::to_string),
            title,
            link: post
                .link
                .clone()
                .unwrap_or_else(|| format!("{SITE}/radio/{}/", post.id)),
            mp3: None,
            published: post_published(post),
            description: None,
            image: extract_image(&post.content.rendered),
            length: None,
            duration_secs: None,
            header_image: None,
            part: 1,
            backfill_attempts: 0,
            modified_gmt: post.modified_gmt.clone(),
            tags: post.tags.clone(),
        });
        return (0, 1);
    }
    let header_image = if args.skip_length {
        None
    } else {
        let image = fetch_header_image(agent, &parts[0].link);
        std::thread::sleep(Duration::from_secs_f64(args.delay));
        image
    };
    let mut fetched = 0;
    for mut ep in parts {
        if !args.skip_length {
            let (length, duration) = fetch_mp3_metadata(agent, ep.mp3.as_deref().unwrap_or(""));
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
    (fetched, 0)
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
                // 取得済み記事は最新の内容に同期する
                // （音声リンクの後付け・差し替え、タイトル修正など）
                new_on_page += sync_existing_post(episodes, post);
                continue;
            }
            let title = strip_tags(&post.title.rendered);
            let show = classify_episode(&post.tags, &title);
            if only_configured_shows && show.is_none() {
                continue;
            }
            new_on_page += 1;
            known.insert(post.id);
            let (f, sk) = add_new_post(agent, args, post, episodes);
            fetched += f;
            skipped += sk;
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

/// 直近 args.modified_days 日以内に更新された記事を同期する。
/// 直近100件の走査範囲外で音声リンクが追加・修正されても拾えるようにする。
/// modified_after はJSTローカル時刻として解釈されるため、指定もJSTで作る。
fn scan_modified(
    agent: &ureq::Agent,
    category_ids: &[u64],
    args: &Args,
    episodes: &mut Vec<Episode>,
    known: &mut HashSet<u64>,
    data_file: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    if args.modified_days == 0 {
        return Ok(());
    }
    let since = format_iso_jst(now_unix() - i64::from(args.modified_days) * 86400);
    let (mut synced, mut added) = (0usize, 0usize);
    // 大量編集があっても際限なく取得しないよう上限を付ける
    for page in 1..=3 {
        let (posts, total_pages) = match fetch_modified_page(agent, category_ids, &since, page) {
            Ok(result) => result,
            Err(err) if is_http_status(&*err, 400) => break,
            Err(err) => return Err(err),
        };
        if posts.is_empty() {
            break;
        }
        for post in &posts {
            if known.contains(&post.id) {
                // 更新日時が同じなら同期済み
                let already = episodes
                    .iter()
                    .filter(|e| e.id == post.id)
                    .all(|e| e.modified_gmt.is_some() && e.modified_gmt == post.modified_gmt);
                if !already {
                    added += sync_existing_post(episodes, post);
                    synced += 1;
                }
            } else {
                known.insert(post.id);
                let (f, _) = add_new_post(agent, args, post, episodes);
                added += f;
                synced += 1;
            }
        }
        save_state(data_file, episodes)?;
        if page >= total_pages {
            break;
        }
        std::thread::sleep(Duration::from_secs_f64(args.delay));
    }
    println!("modified scan (since {since} JST): {synced} posts synced, {added} episodes added");
    Ok(())
}

/// タグと更新日時だけを全件分取得してキャッシュに補完する（本文なし）。
/// タグ判定への移行時に1回実行する想定。
fn light_scan(
    agent: &ureq::Agent,
    category_ids: &[u64],
    args: &Args,
    episodes: &mut [Episode],
    data_file: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut updated = 0usize;
    for page in 1..=100 {
        let (posts, total_pages) = match fetch_light_page(agent, category_ids, page) {
            Ok(result) => result,
            Err(err) if is_http_status(&*err, 400) => break,
            Err(err) => return Err(err),
        };
        if posts.is_empty() {
            break;
        }
        for post in &posts {
            for ep in episodes.iter_mut().filter(|e| e.id == post.id) {
                if ep.tags != post.tags || ep.modified_gmt != post.modified_gmt {
                    ep.tags = post.tags.clone();
                    ep.modified_gmt = post.modified_gmt.clone();
                    updated += 1;
                }
                if let Some(show) = classify_episode(&ep.tags, &ep.title) {
                    ep.show = Some(show.to_string());
                }
            }
        }
        println!(
            "light scan page {page}/{total_pages}: {} posts",
            posts.len()
        );
        save_state(data_file, episodes)?;
        if page >= total_pages {
            break;
        }
        std::thread::sleep(Duration::from_secs_f64(args.delay));
    }
    println!("light scan: {updated} episodes updated");
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let data_file = root.join("data/episodes.json");
    let feeds_dir = root.join("docs/feeds");

    let mut episodes = load_state(&data_file);
    for ep in &mut episodes {
        if let Some(show) = classify_episode(&ep.tags, &ep.title) {
            ep.show = Some(show.to_string());
        } else if ep.mp3.is_some() {
            // 未分類のエピソード（新番組など）を静かに落とさず、
            // 「その他・単発」に入れる。警告としても報告される。
            ep.show = Some("sonota".to_string());
        }
        // 既存キャッシュの説明文も整形し、画像でないURLは捨てる
        if let Some(description) = &ep.description {
            let cleaned = clean_description(description);
            ep.description = if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            };
        }
        if ep.image.as_deref().is_some_and(|u| !is_image_url(u)) {
            ep.image = None;
        }
        if ep.header_image.as_deref().is_some_and(|u| !is_image_url(u)) {
            ep.header_image = None;
        }
    }
    let mut known: HashSet<u64> = episodes.iter().map(|e| e.id).collect();
    println!("cached episodes: {}", episodes.len());

    if args.light_scan {
        let agent = agent();
        let category_ids = fetch_category_ids(&agent)?;
        light_scan(&agent, &category_ids, &args, &mut episodes, &data_file)?;
    } else if args.pages > 0 {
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

        // 日次実行では、直近の更新分も同期する（全件取得時は不要）
        if args.pages < 10 {
            scan_modified(
                &agent,
                &category_ids,
                &args,
                &mut episodes,
                &mut known,
                &data_file,
            )?;
        }

        // 再生時間・ファイルサイズの漸進バックフィル。
        // 負荷をかけないよう、1回の実行で args.backfill 件まで。
        // 試行回数の少ない順（同数なら新しい順）に処理し、
        // 取得に失敗し続ける回が枠を占有しないようにする。
        if args.backfill > 0 {
            // 分割回は同じ記事なので、取得済みのヘッダー画像を共有する
            let headers: HashMap<u64, String> = episodes
                .iter()
                .filter_map(|e| e.header_image.clone().map(|h| (e.id, h)))
                .collect();
            for ep in &mut episodes {
                if ep.header_image.is_none() {
                    ep.header_image = headers.get(&ep.id).cloned();
                }
            }
            let mut targets: Vec<usize> = episodes
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.mp3.is_some() && (e.duration_secs.is_none() || e.header_image.is_none())
                })
                .map(|(i, _)| i)
                .collect();
            targets.sort_by(|&a, &b| {
                episodes[a]
                    .backfill_attempts
                    .cmp(&episodes[b].backfill_attempts)
                    .then_with(|| episodes[b].published.cmp(&episodes[a].published))
            });
            let remaining = targets.len();
            let mut done = 0usize;
            // 同じ記事のヘッダー画像を1回の実行で何度も取りに行かない
            let mut header_cache: HashMap<u64, Option<String>> = HashMap::new();
            for index in targets.into_iter().take(args.backfill) {
                episodes[index].backfill_attempts += 1;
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
                    let id = episodes[index].id;
                    let image = match header_cache.get(&id) {
                        Some(cached) => cached.clone(),
                        None => {
                            let link = episodes[index].link.clone();
                            let fetched =
                                fetch_header_image(&agent, &link).filter(|u| is_image_url(u));
                            std::thread::sleep(Duration::from_secs_f64(args.delay));
                            header_cache.insert(id, fetched.clone());
                            fetched
                        }
                    };
                    if let Some(image) = image {
                        episodes[index].header_image = Some(image);
                        progressed = true;
                    }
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

    // 検証: 警告を前回分と比較し、新しく増えたものだけ通知対象にする
    // （GitHub Actions が new_warnings.txt を見て Issue を作る）。
    let warnings = validate(&episodes, now_unix());
    let known_file = root.join("data/known_warnings.json");
    let known: Vec<String> = std::fs::read_to_string(&known_file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let new_warnings: Vec<&String> = warnings.iter().filter(|w| !known.contains(w)).collect();
    for warning in &warnings {
        let mark = if new_warnings.contains(&warning) {
            "NEW"
        } else {
            "known"
        };
        println!("warning [{mark}]: {warning}");
    }
    let missing_duration = playable
        .iter()
        .filter(|e| e.duration_secs.is_none())
        .count();
    println!(
        "validation: {} warnings ({} new), {missing_duration} episodes without duration yet",
        warnings.len(),
        new_warnings.len()
    );
    std::fs::write(
        &known_file,
        format!("{}\n", serde_json::to_string_pretty(&warnings)?),
    )?;
    let new_warnings_file = root.join("new_warnings.txt");
    if new_warnings.is_empty() {
        let _ = std::fs::remove_file(&new_warnings_file);
    } else {
        let body = new_warnings
            .iter()
            .map(|w| format!("- {w}"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(
            &new_warnings_file,
            format!("フィード生成で新しい警告が見つかりました。\n\n{body}\n"),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(sync_existing_post(&mut episodes, &post), 2);
        assert_eq!(episodes.len(), 3);
        // 再度呼んでも重複しない
        assert_eq!(sync_existing_post(&mut episodes, &post), 0);

        // 「音声リンクなし」マーカーは part1 に置き換わる
        let mut marker = parts[0].clone();
        marker.mp3 = None;
        marker.title = "【500】ARuFa・恐山の匿名ラジオ「祝500回記念！500分ラジオ」".to_string();
        let mut episodes = vec![marker];
        assert_eq!(sync_existing_post(&mut episodes, &post), 2);
        assert_eq!(episodes.len(), 3);
        assert!(episodes.iter().all(|e| e.mp3.is_some()));

        // 音声リンクが差し替わったら置き換わり、再生時間はリセットされる
        let mut episodes = parts.clone();
        episodes[0].duration_secs = Some(3600);
        episodes[0].length = Some(12345);
        let corrected: Post = serde_json::from_str(
            r#"{"id":558629,"date":"2026-01-29T00:00:05","date_gmt":"2026-01-28T15:00:05",
                "modified_gmt":"2026-01-30T00:00:00","tags":[462,472],
                "link":"https://omocoro.jp/radio/558629/",
                "title":{"rendered":"【500】ARuFa・恐山の匿名ラジオ「祝500回記念！500分ラジオ」"},
                "content":{"rendered":"<p><a href=\"https://omocoro.heteml.net/radio/tokumei/500no1-fixed.mp3\">その①</a><a href=\"https://omocoro.heteml.net/radio/tokumei/500no2.mp3\">その②</a><a href=\"https://omocoro.heteml.net/radio/tokumei/500no3.mp3\">その③</a></p>"}}"#,
        )
        .unwrap();
        assert_eq!(sync_existing_post(&mut episodes, &corrected), 0);
        assert_eq!(episodes.len(), 3);
        assert!(episodes[0]
            .mp3
            .as_deref()
            .unwrap()
            .ends_with("500no1-fixed.mp3"));
        assert_eq!(episodes[0].duration_secs, None);
        assert_eq!(
            episodes[0].modified_gmt.as_deref(),
            Some("2026-01-30T00:00:00")
        );
        assert_eq!(episodes[0].tags, vec![462, 472]);

        // フィードでは guid と pubDate が part ごとに分かれる
        let xml = build_feed(&SHOWS[0], &episodes, "https://user.github.io/repo");
        assert_eq!(xml.matches("<item>").count(), 3);
        assert!(xml.contains("omocoro-radio-558629-part2"));
    }
}
