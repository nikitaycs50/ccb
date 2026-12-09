//! The single home for human formatting and parsing (bytes, durations, times).

use crate::{Error, Result};
use jiff::{civil::Date, tz::TimeZone, Timestamp, ZonedDateTime};
use std::time::{Duration, SystemTime};

/// Binary-unit byte formatting: `512 B`, `1.5 KB`, `12.3 MB`, `1.9 GB`.
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut v = n as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 100.0 {
        format!("{v:.0} {}", UNITS[i])
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// Parse `100`, `100b`, `10kb`, `5mb`, `1.5g`, `2GB`.
pub fn parse_size(s: &str) -> Result<u64> {
    let t = s.trim().to_ascii_lowercase();
    let idx = t.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(t.len());
    let (num, unit) = t.split_at(idx);
    let v: f64 = num.trim().parse().map_err(|_| Error::Usage(format!("invalid size {s:?} (e.g. 500mb, 2gb)")))?;
    let mul = match unit.trim() {
        "" | "b" => 1u64,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        "t" | "tb" | "tib" => 1 << 40,
        _ => return Err(Error::Usage(format!("invalid size unit in {s:?}"))),
    };
    Ok((v * mul as f64) as u64)
}

/// Parse durations: `Ns`, `Nmin`, `Nh`, `Nd` (or bare `N`), `Nw`, `Nm` (months
/// of 30 days, as in 1.x `--older-than 6m`), `Ny` (365 days).
pub fn parse_duration(s: &str) -> Result<Duration> {
    let t = s.trim().to_ascii_lowercase();
    let idx = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let (num, unit) = t.split_at(idx);
    let n: u64 = num.parse().map_err(|_| Error::Usage(format!("invalid duration {s:?}: use e.g. 12h, 30d, 2w, 6m, 1y")))?;
    let secs = match unit {
        "s" => n,
        "min" => n * 60,
        "h" => n * 3600,
        "d" | "" => n * 86400,
        "w" => n * 7 * 86400,
        "m" | "mo" => n * 30 * 86400,
        "y" => n * 365 * 86400,
        _ => return Err(Error::Usage(format!("invalid duration {s:?}: use e.g. 12h, 30d, 2w, 6m, 1y"))),
    };
    Ok(Duration::from_secs(secs))
}

/// `--since` accepts a duration (`7d`) or a date (`2026-12-01`, RFC 3339).
pub fn parse_since(s: &str) -> Result<SystemTime> {
    if let Ok(d) = parse_duration(s) {
        return Ok(SystemTime::now() - d);
    }
    if let Some(t) = parse_rfc3339(s) {
        return Ok(t);
    }
    if let Ok(d) = s.trim().parse::<Date>() {
        if let Some(t) = d.to_zoned_datetime(TimeZone::system()).ok().and_then(|z| SystemTime::try_from(z.timestamp()).ok()) {
            return Ok(t);
        }
    }
    Err(Error::Usage(format!("invalid --since {s:?}: use a duration (7d), a date (2026-12-01) or `last`")))
}

fn ts(t: SystemTime) -> Timestamp {
    Timestamp::try_from(t).unwrap_or(Timestamp::UNIX_EPOCH)
}

fn local(t: SystemTime) -> ZonedDateTime {
    ts(t).to_zoned_datetime(TimeZone::system())
}

/// `2026-12-09T10:15:00Z` (UTC, whole seconds, truncated).
pub fn rfc3339(t: SystemTime) -> String {
    Timestamp::from_second(ts(t).as_second()).unwrap_or(Timestamp::UNIX_EPOCH).strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `2026-12-09T10:15:00.123456789Z` (UTC, always 9 fractional digits).
pub fn rfc3339_nanos(t: SystemTime) -> String {
    ts(t).strftime("%Y-%m-%dT%H:%M:%S.%9fZ").to_string()
}

/// RFC 3339 with any offset (`Z`, `+02:00`).
pub fn parse_rfc3339(s: &str) -> Option<SystemTime> {
    s.trim().parse::<Timestamp>().ok().and_then(|t| SystemTime::try_from(t).ok())
}

/// Local timestamp used in archive names: `20261209-104455`.
pub fn stamp() -> String {
    if let Ok(fixed) = std::env::var("CCB_FIXED_STAMP") {
        return fixed;
    }
    local(SystemTime::now()).strftime("%Y%m%d-%H%M%S").to_string()
}

pub fn local_datetime(t: SystemTime) -> String {
    local(t).strftime("%Y-%m-%d %H:%M").to_string()
}

pub fn local_date(t: SystemTime) -> String {
    local(t).strftime("%Y-%m-%d").to_string()
}

/// Relative time: `just now`, `12m ago`, `3h ago`, `5d ago`, `4mo ago`, `2y ago`.
pub fn ago(t: SystemTime) -> String {
    let secs = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", secs / 60),
        3600..=86399 => format!("{}h ago", secs / 3600),
        86400..=2_591_999 => format!("{}d ago", secs / 86400),
        2_592_000..=31_535_999 => format!("{}mo ago", secs / 2_592_000),
        _ => format!("{}y ago", secs / 31_536_000),
    }
}

pub fn duration_short(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s < 1.0 {
        format!("{}ms", d.as_millis())
    } else if s < 60.0 {
        format!("{s:.1}s")
    } else {
        format!("{}m{:02}s", d.as_secs() / 60, d.as_secs() % 60)
    }
}

/// Shorten a path for display: `~` for home, middle ellipsis keeping the tail.
pub fn short_path(p: &str, max: usize) -> String {
    let home = crate::paths::home().display().to_string();
    let mut s = if !home.is_empty() && p.starts_with(&home) { format!("~{}", &p[home.len()..]) } else { p.to_string() };
    let chars: Vec<char> = s.chars().collect();
    if max > 4 && chars.len() > max {
        let keep_tail = max * 2 / 3;
        let keep_head = max - keep_tail - 1;
        let head: String = chars[..keep_head].iter().collect();
        let tail: String = chars[chars.len() - keep_tail..].iter().collect();
        s = format!("{head}…{tail}");
    }
    s
}

pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buffer is valid for its length.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if rc != 0 {
        return "host".into();
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let h = String::from_utf8_lossy(&buf[..end]).to_string();
    let h = h.split('.').next().unwrap_or("host").to_string();
    sanitize_name(&h)
}

/// Keep `[A-Za-z0-9-]`, replace the rest with `-`.
pub fn sanitize_name(s: &str) -> String {
    let out: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    if out.is_empty() {
        "host".into()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sizes() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1536), "1.5 KB");
        assert_eq!(parse_size("5mb").unwrap(), 5 << 20);
        assert_eq!(parse_size("1.5g").unwrap(), (1.5 * (1u64 << 30) as f64) as u64);
        assert!(parse_size("5zb").is_err());
    }
    #[test]
    fn durations() {
        assert_eq!(parse_duration("6m").unwrap().as_secs(), 6 * 30 * 86400);
        assert_eq!(parse_duration("180d").unwrap().as_secs(), 180 * 86400);
        assert_eq!(parse_duration("12h").unwrap().as_secs(), 12 * 3600);
        assert!(parse_duration("abc").is_err());
    }

    #[test]
    fn times() {
        let t = SystemTime::UNIX_EPOCH + Duration::new(1_765_275_300, 123_456_789);
        assert_eq!(rfc3339(t), "2025-12-09T10:15:00Z");
        assert_eq!(rfc3339_nanos(t), "2025-12-09T10:15:00.123456789Z");
        assert_eq!(rfc3339_nanos(SystemTime::UNIX_EPOCH), "1970-01-01T00:00:00.000000000Z");
        assert_eq!(parse_rfc3339(&rfc3339_nanos(t)), Some(t));
        assert_eq!(parse_rfc3339("2025-12-09T12:15:00+02:00"), Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_765_275_300)));
        assert!(parse_rfc3339("yesterday").is_none());
        assert!(parse_since("2026-12-01").is_ok());
        assert!(parse_since("7d").is_ok());
        assert!(parse_since("nope").is_err());
        assert_eq!(stamp().len(), 15);
    }
}
