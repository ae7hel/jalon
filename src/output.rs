//! Every line of text Jalon prints: relative ages, clock times, padded labels,
//! confirmation lines and JSON. The color of SPEC 9.12 lives here too, so no
//! other module writes an escape sequence. No progress output (SPEC 9.1).

use std::cell::RefCell;
use std::io::IsTerminal;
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
    // Only the unit tests set this; a real run always reads the three rules.
    static COLOR_FORCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The escape sequence that ends every colored span.
const RESET: &str = "\u{1b}[0m";

#[derive(Clone, Copy)]
enum Style {
    Dim,
    Red,
    BoldRed,
    Yellow,
    Green,
    Cyan,
    Blue,
    Magenta,
    White,
}

impl Style {
    fn code(self) -> &'static str {
        match self {
            Style::Dim => "2",
            Style::Red => "31",
            Style::BoldRed => "1;31",
            Style::Yellow => "33",
            Style::Green => "32",
            Style::Cyan => "36",
            Style::Blue => "34",
            Style::Magenta => "35",
            Style::White => "37",
        }
    }
}

/// The three rules of SPEC 9.12, kept pure so the unit tests can try each one.
pub fn color_allowed(is_terminal: bool, json: bool, no_color: bool) -> bool {
    is_terminal && !json && !no_color
}

fn no_color_set() -> bool {
    std::env::var_os("NO_COLOR").is_some()
}

fn color_on(is_terminal: bool) -> bool {
    match COLOR_FORCED.with(|forced| forced.get()) {
        Some(value) => value,
        None => color_allowed(is_terminal, json_mode(), no_color_set()),
    }
}

fn stdout_color() -> bool {
    color_on(std::io::stdout().is_terminal())
}

fn stderr_color() -> bool {
    color_on(std::io::stderr().is_terminal())
}

fn paint(text: &str, style: Style, on: bool) -> String {
    if !on || text.is_empty() {
        return text.to_string();
    }
    format!("\u{1b}[{}m{text}{RESET}", style.code())
}

/// An id in cyan (SPEC 9.12). The callers pass only ids, never free text.
pub fn id(text: &str) -> String {
    paint(text, Style::Cyan, stdout_color())
}

/// A relative age in dim.
pub fn age_text(text: &str) -> String {
    paint(text, Style::Dim, stdout_color())
}

pub fn dim(text: &str) -> String {
    paint(text, Style::Dim, stdout_color())
}

/// `P1` in red, `P3` dim, `P2` unstyled.
pub fn priority(priority: i64) -> String {
    let text = format!("P{priority}");
    match priority {
        1 => paint(&text, Style::Red, stdout_color()),
        3 => paint(&text, Style::Dim, stdout_color()),
        _ => text,
    }
}

/// `(unblocks N)` in green.
pub fn unblocks(count: usize) -> String {
    paint(&format!("(unblocks {count})"), Style::Green, stdout_color())
}

/// `[doubtful: ...]` and `[dep cancelled ...]` in yellow.
pub fn marker(text: &str) -> String {
    paint(text, Style::Yellow, stdout_color())
}

/// `ORPHAN` in bold red, `LOST` in red.
pub fn process_state(word: &str) -> String {
    match word {
        "ORPHAN" => paint(word, Style::BoldRed, stdout_color()),
        "LOST" => paint(word, Style::Red, stdout_color()),
        _ => word.to_string(),
    }
}

/// The event kind of a `log` line (SPEC 9.12).
pub fn log_kind(kind: &str) -> String {
    let style = match kind {
        "created" => Style::Green,
        "status" => Style::Cyan,
        "edited" => Style::Yellow,
        "archived" => Style::Dim,
        _ => return kind.to_string(),
    };
    paint(kind, style, stdout_color())
}

/// The session of a `log` line: `system` is dim.
pub fn log_session(session: &str) -> String {
    if session == "system" {
        return dim(session);
    }
    session.to_string()
}

/// The event target of a `log` line, in cyan when it is a node id.
pub fn log_target(target: &str) -> String {
    let is_id = ["t-", "d-", "p-", "s-"]
        .iter()
        .any(|prefix| target.starts_with(prefix));
    if is_id {
        id(target)
    } else {
        target.to_string()
    }
}

fn label_style(label: &str) -> Option<Style> {
    match label {
        "SESSION" => Some(Style::Blue),
        "PROCESS" => Some(Style::Magenta),
        "DOING" => Some(Style::Green),
        "READY" => Some(Style::Cyan),
        "BLOCKED" => Some(Style::Yellow),
        "DECIDED" => Some(Style::Blue),
        "OPEN" => Some(Style::Cyan),
        "REJECTED" => Some(Style::Red),
        "FILES" => Some(Style::White),
        "START" => Some(Style::Green),
        _ => None,
    }
}

fn confirmation(text: &str) -> String {
    match text.strip_prefix("ok:") {
        Some(rest) => format!("{}{rest}", paint("ok:", Style::Green, stdout_color())),
        None => text.to_string(),
    }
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
/// The padding comes first, so a color never shifts the column (SPEC 9.12).
pub fn brief_line(label: &str, content: &str) -> String {
    let padded = format!("{label:<8}");
    let shown = match label_style(label) {
        Some(style) => paint(&padded, style, stdout_color()),
        None => padded,
    };
    format!("{shown}  {content}")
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
    print_line(&confirmation(&format!("ok: {verb} {ids}")));
}

/// A `hint:` line of text output (SPEC 9.6). It is never part of JSON.
pub fn hint(text: &str) {
    if json_mode() {
        return;
    }
    print_line(&format!("hint: {text}"));
}

/// Writes one line to stdout and ignores a closed pipe, so `jalon list | head`
/// ends quietly instead of panicking (SPEC 9.1).
fn print_line(text: &str) {
    use std::io::Write;
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{text}");
}

pub fn out(line: &str) {
    if json_mode() {
        PENDING.with(|pending| pending.borrow_mut().push(Pending::Text(line.to_string())));
        return;
    }
    print_line(&confirmation(line));
}

/// Prints a multi-line block as it is, without buffering (completion scripts).
pub fn raw(text: &str) {
    use std::io::Write;
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(text.as_bytes());
    if !text.ends_with('\n') {
        let _ = stdout.write_all(b"\n");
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
        print_line(&serde_json::json!({"ok": true}).to_string());
        return;
    }
    if let [Pending::Confirm { verb, ids }] = entries.as_slice() {
        print_line(&serde_json::json!({"ok": true, "action": verb, "ids": ids}).to_string());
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
    print_line(&serde_json::json!({"ok": true, "output": output}).to_string());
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
        print_line(&value.to_string());
    } else {
        let on = stderr_color();
        eprintln!("{} {}", paint("error:", Style::Red, on), err.message);
        eprintln!("{} {}", paint("fix:", Style::Yellow, on), err.fix);
    }
    err.exit
}

pub fn json_out(value: &serde_json::Value) {
    PRINTED_JSON.with(|flag| flag.set(true));
    print_line(&value.to_string());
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

    /// Removes the escape sequences, so a styled line can be compared with the
    /// plain one (SPEC 9.12: the color changes no word and no column).
    fn strip(text: &str) -> String {
        let mut plain = String::new();
        let mut rest = text;
        while let Some(start) = rest.find('\u{1b}') {
            plain.push_str(&rest[..start]);
            match rest[start..].find('m') {
                Some(end) => rest = &rest[start + end + 1..],
                None => return plain,
            }
        }
        plain.push_str(rest);
        plain
    }

    #[test]
    fn the_three_color_rules_are_a_conjunction() {
        assert!(color_allowed(true, false, false));
        assert!(!color_allowed(false, false, false));
        assert!(!color_allowed(true, true, false));
        assert!(!color_allowed(true, false, true));
        assert!(!color_allowed(false, true, true));
    }

    #[test]
    fn without_color_the_text_is_the_plain_form() {
        COLOR_FORCED.with(|forced| forced.set(Some(false)));
        let line = brief_line(
            "READY",
            &format!(
                "{} {} Write tests {}",
                id("t-81be"),
                priority(1),
                unblocks(3)
            ),
        );
        COLOR_FORCED.with(|forced| forced.set(None));
        assert_eq!(line, "READY     t-81be P1 Write tests (unblocks 3)");
    }

    #[test]
    fn with_color_only_the_style_changes() {
        COLOR_FORCED.with(|forced| forced.set(Some(true)));
        let line = brief_line(
            "READY",
            &format!(
                "{} {} Write tests {}{}",
                id("t-81be"),
                priority(1),
                unblocks(3),
                marker(" [doubtful: rests on d-6b02]")
            ),
        );
        let orphan = process_state("ORPHAN");
        let lost = process_state("LOST");
        let kinds: Vec<String> = ["created", "status", "edited", "archived"]
            .iter()
            .map(|kind| log_kind(kind))
            .collect();
        let system = log_session("system");
        let age = age_text("12m ago");
        COLOR_FORCED.with(|forced| forced.set(None));

        assert!(line.contains('\u{1b}'));
        assert_eq!(
            strip(&line),
            "READY     t-81be P1 Write tests (unblocks 3) [doubtful: rests on d-6b02]"
        );
        assert_eq!(strip(&orphan), "ORPHAN");
        assert_eq!(strip(&lost), "LOST");
        assert_eq!(strip(&age), "12m ago");
        assert_eq!(strip(&system), "system");
        let plain: Vec<String> = kinds.iter().map(|kind| strip(kind)).collect();
        assert_eq!(plain, vec!["created", "status", "edited", "archived"]);
        assert!(kinds[0].starts_with("\u{1b}["));
    }

    #[test]
    fn priorities_keep_their_letter_and_number() {
        COLOR_FORCED.with(|forced| forced.set(Some(true)));
        let one = priority(1);
        let two = priority(2);
        let three = priority(3);
        COLOR_FORCED.with(|forced| forced.set(None));
        assert_eq!(strip(&one), "P1");
        assert_eq!(two, "P2");
        assert_eq!(strip(&three), "P3");
        assert!(one.contains('\u{1b}'));
        assert!(three.contains('\u{1b}'));
    }

    #[test]
    fn labels_are_padded_before_the_color() {
        COLOR_FORCED.with(|forced| forced.set(Some(true)));
        let line = brief_line("REJECTED", "d-6b02");
        COLOR_FORCED.with(|forced| forced.set(None));
        // REJECTED fills the eight columns, so the two spaces after it stay
        // outside the escaped span; a shorter label is padded inside it.
        assert_eq!(strip(&line), "REJECTED  d-6b02");
        assert_eq!(line, "\u{1b}[31mREJECTED\u{1b}[0m  d-6b02");
    }
}
