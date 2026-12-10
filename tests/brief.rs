//! Criterion B2 of SPEC 11, and the caps of SPEC 8.1.

mod common;

use common::Project;

#[test]
fn b2_doubtful_marker_appears_after_a_supersede() {
    let p = Project::new("b2");
    p.init();
    p.start();
    let d = p.decision("Old", "decided", "first");
    p.ok(&["add", "task", "Rests on it", "--based-on", &d]);
    p.ok(&["supersede", &d, "New", "--reason", "second"]);
    let brief = p.ok(&["brief"]);
    assert!(brief.contains("[doubtful: rests on"), "{brief}");
}

#[test]
fn b2_doubtful_task_shows_in_json() {
    let p = Project::new("b2b");
    p.init();
    p.start();
    let d = p.decision("Old", "decided", "first");
    p.ok(&["add", "task", "Rests on it", "--based-on", &d]);
    p.ok(&["supersede", &d, "New", "--reason", "second"]);
    let json = p.ok(&["brief", "--json"]);
    assert!(json.contains("\"doubtful\":\""), "{json}");
}

#[test]
fn b2_small_caps_and_overflow_line() {
    let p = Project::new("b2c");
    p.init();
    p.start();
    for i in 0..8 {
        p.task(&format!("task {i}"));
    }
    let brief = p.ok(&["brief"]);
    let lines: Vec<&str> = brief.lines().collect();
    assert!(lines.len() <= 43, "{} lines", lines.len());
    assert!(brief.contains("more READY:"), "{brief}");
}
