//! 日付の変換（ISO形式 → RFC 2822）。

use std::time::{SystemTime, UNIX_EPOCH};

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
pub(crate) fn format_rfc2822(unix_secs: i64) -> String {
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
pub(crate) fn parse_iso_to_unix(iso: &str) -> Option<i64> {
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
pub(crate) fn pub_date_offset(
    published: Option<&str>,
    fallback_id: u64,
    offset_secs: i64,
) -> String {
    if let Some(unix) = published.and_then(parse_iso_to_unix) {
        return format_rfc2822(unix + offset_secs);
    }
    // 日付が取れない場合は記事IDから単調増加する仮日時を使う（並び順維持のため）
    format_rfc2822(1_400_000_000 + fallback_id as i64)
}

/// Unix時刻（秒, UTC）を日本時間のISO形式にする。例: "2027-01-01T21:00:00"
/// WordPress APIの modified_after はサイトのローカル時刻（JST）として
/// 解釈されるため、絞り込み指定にはこちらを使う。
pub(crate) fn format_iso_jst(unix_secs: i64) -> String {
    let jst = unix_secs + 9 * 3600;
    let days = jst.div_euclid(86400);
    let secs = jst.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        year,
        month,
        day,
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

pub(crate) fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // 2026-12-30T15:00:40Z は JST で 2026-12-31 00:00:40
        let unix = parse_iso_to_unix("2026-12-30T15:00:40+00:00").unwrap();
        assert_eq!(format_iso_jst(unix), "2026-12-31T00:00:40");
    }
}
