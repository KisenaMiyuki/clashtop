//! Time helpers without a calendar crate: RFC 3339 timestamps from mihomo,
//! local wall-clock time through libc.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn now_secs() -> i64 {
    now_ms() / 1000
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `2026-11-28T10:00:00.123+08:00` → unix milliseconds.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |a: usize, n: usize| -> Option<i64> { s.get(a..a + n)?.parse().ok() };
    let (y, mo, d, h, mi, se) = (
        num(0, 4)?,
        num(5, 2)?,
        num(8, 2)?,
        num(11, 2)?,
        num(14, 2)?,
        num(17, 2)?,
    );
    if y < 1971 {
        return None; // Go's zero time and similar placeholders
    }
    let mut i = 19;
    let mut ms = 0i64;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let frac = &s[start..i];
        let digits: String = frac.chars().chain("000".chars()).take(3).collect();
        ms = digits.parse().unwrap_or(0);
    }
    let off = match b.get(i) {
        Some(b'Z') | Some(b'z') | None => 0,
        Some(b'+') | Some(b'-') => {
            let sign = if b[i] == b'-' { -1 } else { 1 };
            let oh: i64 = s.get(i + 1..i + 3)?.parse().ok()?;
            let om: i64 = s.get(i + 4..i + 6)?.parse().ok()?;
            sign * (oh * 3600 + om * 60)
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se - off;
    Some(secs * 1000 + ms)
}

/// Local broken-down time: (year, month, day, hour, minute, second).
pub fn local(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    // SAFETY: localtime_r writes into the struct we pass and reads only `t`.
    unsafe {
        let t: libc::time_t = secs as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            let days = secs.div_euclid(86400);
            let (y, m, d) = civil_from_days(days);
            let r = secs.rem_euclid(86400);
            return (y, m, d, r / 3600, r % 3600 / 60, r % 60);
        }
        (
            tm.tm_year as i64 + 1900,
            tm.tm_mon as i64 + 1,
            tm.tm_mday as i64,
            tm.tm_hour as i64,
            tm.tm_min as i64,
            tm.tm_sec as i64,
        )
    }
}

pub fn hms(secs: i64) -> String {
    let (_, _, _, h, m, s) = local(secs);
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn hms_12(secs: i64) -> String {
    let (_, _, _, h, m, s) = local(secs);
    format!(
        "{}:{m:02}:{s:02} {}",
        if h % 12 == 0 { 12 } else { h % 12 },
        if h < 12 { "am" } else { "pm" }
    )
}

pub fn date(secs: i64) -> String {
    let (y, m, d, ..) = local(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn date_time(secs: i64) -> String {
    let (y, m, d, h, mi, _) = local(secs);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339() {
        assert_eq!(parse_rfc3339("1970-01-02T00:00:00Z"), None);
        assert_eq!(
            parse_rfc3339("2026-11-28T10:00:00.5+08:00"),
            Some(1_795_831_200_500)
        );
        assert_eq!(
            parse_rfc3339("2026-11-28T02:00:00Z"),
            Some(1_795_831_200_000)
        );
        assert_eq!(parse_rfc3339("0001-01-01T00:00:00Z"), None);
        assert_eq!(civil_from_days(days_from_civil(2027, 3, 14)), (2027, 3, 14));
    }
}
