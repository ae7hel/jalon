//! Every line of text Jalon prints: relative ages, clock times, padded labels,
//! confirmation lines and JSON. No colors, no progress output (SPEC 9.1).

use std::cell::RefCell;
use std::process::exit;

use crate::error::AppError;
use crate::model::rules::{civil_from_days, is_interrupted};
use crate::model::SessionRec;

/// One line of text, or one confirmation, held back while `--json` is on.
enum Pending {
    Text(String),
    Confirm { verb: String, ids: String },
}

thread_local! {
    static JSON_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
    static PRINTED_JSON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Chooses the output mode of the whole run (SPEC 9.1: `--json` is global).
pub fn set_json(on: bool) {
    JSON_MODE.with(|mode| mode.set(on));
}

pub fn json_mode() -> bool {
    JSON_MODE.with(|mode| mode.get())
}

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
    if json_mode() {
        PENDING.with(|pending| {
            pending.borrow_mut().push(Pending::Confirm {
                verb: verb.to_string(),
                ids: ids.to_string(),
            })
        });
        return;
    }
    println!("ok: {verb} {ids}");
}

pub fn out(line: &str) {
    if json_mode() {
        PENDING.with(|pending| pending.borrow_mut().push(Pending::Text(line.to_string())));
        return;
    }
    println!("{line}");
}

/// Prints a multi-line block as it is, without buffering (completion scripts).
pub fn raw(text: &str) {
    print!("{text}");
    if !text.ends_with('\n') {
        println!();
    }
}

/// Ends a successful run: emits the confirmations and lines held back by
/// `--json` as one object. In text mode this does nothing.
pub fn flush() {
    if !json_mode() {
        return;
    }
    let printed = PRINTED_JSON.with(|flag| flag.get());
    if printed {
        // The command already printed its own JSON object.
        PENDING.with(|pending| pending.borrow_mut().clear());
        return;
    }
    let entries = PENDING.with(|pending| pending.borrow_mut().drain(..).collect::<Vec<_>>());
    if entries.is_empty() {
        println!("{}", serde_json::json!({"ok": true}));
        return;
    }
    if let [Pending::Confirm { verb, ids }] = entries.as_slice() {
        println!(
            "{}",
            serde_json::json!({"ok": true, "action": verb, "ids": ids})
        );
        return;
    }
    let output: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| match entry {
            Pending::Text(line) => serde_json::Value::String(line.clone()),
            Pending::Confirm { verb, ids } => {
                serde_json::json!({"action": verb, "ids": ids})
            }
        })
        .collect();
    println!("{}", serde_json::json!({"ok": true, "output": output}));
}

pub fn failed(err: &AppError, json: bool) -> i32 {
    PENDING.with(|pending| pending.borrow_mut().clear());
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
    PRINTED_JSON.with(|flag| flag.set(true));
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
    flush();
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
