//! Every line of text Jalon prints: relative ages, clock times, padded labels,
//! confirmation lines and JSON. No colors, no progress output (SPEC 9.1).

use std::process::exit;

use crate::error::AppError;
use crate::model::rules::{civil_from_days, is_interrupted};
use crate::model::SessionRec;

pub fn now_ms() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(_) => 0,
    }
}

/// `12m ago`, `3h ago`, `2d ago`, `just now` (SPEC 3.11).
pub fn age(at_ms: i64, now: i64) -> String {
    let delta = now - at_ms;
    if delta < 60_000 {
        return "just now".to_string();
    }
    if delta < 3_600_000 {
        return format!("{}m ago", delta / 60_000);
    }
    if delta < 86_400_000 {
        return format!("{}h ago", delta / 3_600_000);
    }
    format!("{}d ago", delta / 86_400_000)
}

/// `14:32Z` for a UTC time.
pub fn clock(at_ms: i64) -> String {
    let secs = at_ms.div_euclid(1000).rem_euclid(86_400);
    format!("{:02}:{:02}Z", secs / 3600, (secs % 3600) / 60)
}

/// `2026-12-10` for a UTC time.
pub fn date(at_ms: i64) -> String {
    let days = at_ms.div_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn stamp(at_ms: i64) -> String {
    format!("{} {}", date(at_ms), clock(at_ms))
}

/// A brief line: the label padded to 8 characters, two spaces, the content.
pub fn brief_line(label: &str, content: &str) -> String {
    format!("{label:<8}  {content}")
}

/// `ok: added t-4f2a`
pub fn ok_line(verb: &str, ids: &str) {
    println!("ok: {verb} {ids}");
}

pub fn out(line: &str) {
    println!("{line}");
}

pub fn failed(err: &AppError, json: bool) -> i32 {
    if json {
        let value = serde_json::json!({
            "error": {
                "code": err.code,
                "message": err.message,
                "fix": err.fix,
                "retryable": err.retryable,
            }
        });
        println!("{value}");
    } else {
        eprintln!("error: {}", err.message);
        eprintln!("fix: {}", err.fix);
    }
    err.exit
}

pub fn json_out(value: &serde_json::Value) {
    println!("{value}");
}

/// The state word a session gets in the brief: `ended`, `INTERRUPTED`, `active`.
pub fn session_state(s: &SessionRec, now: i64, stale_minutes: i64) -> &'static str {
    if s.status == "ended" {
        "ended"
    } else if is_interrupted(s, now, stale_minutes) {
        "INTERRUPTED"
    } else {
        "active"
    }
}

pub fn die(code: i32) -> ! {
    exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::rules::days_from_civil;

    #[test]
    fn relative_ages() {
        let now = 1_700_000_000_000;
        assert_eq!(age(now - 10_000, now), "just now");
        assert_eq!(age(now - 12 * 60_000, now), "12m ago");
        assert_eq!(age(now - 3 * 3_600_000, now), "3h ago");
        assert_eq!(age(now - 2 * 86_400_000, now), "2d ago");
    }

    #[test]
    fn clock_is_utc() {
        assert_eq!(clock(0), "00:00Z");
        assert_eq!(clock((14 * 60 + 32) * 60_000), "14:32Z");
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(
            date(days_from_civil(2026, 12, 10) * 86_400_000),
            "2026-12-10"
        );
    }

    #[test]
    fn brief_lines_are_padded_to_eight() {
        assert_eq!(brief_line("DOING", "x"), "DOING     x");
        assert_eq!(brief_line("REJECTED", "x"), "REJECTED  x");
    }
}
