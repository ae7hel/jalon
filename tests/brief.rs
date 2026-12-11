//! Criteria B1 and B2 of SPEC 11, and the caps of SPEC 8.1.

mod common;

use common::{id_from, Project};
use std::time::Instant;

/// Fills an initialized store with 1 000 tasks, 200 decisions and 10 000
/// events, directly through the embedded library: no CLI command can write
/// 10 000 events in a reasonable time.
fn seed_large_store(p: &Project, session: &str) {
    let path = p.dir.join(".jalon").join("graph.rl");
    let store = jalon::store::Store::discover(Some(path.to_string_lossy().to_string()))
        .expect("discover the store");
    let mut db = store.open().expect("open the store");
    db.conn
        .query(
            "UNWIND range(0, 999) AS i CREATE (:Task {id: 't-' + toString(i), \
             title: 'Task number ' + toString(i), body: '', status: 'todo', \
             priority: (i % 3) + 1, progress_note: '', claimed_by: '', \
             archived: false, created_at: 1700000000000 + i, \
             updated_at: 1700000000000 + i})",
        )
        .expect("create the tasks");
    for (from, to, status) in [
        (0, 120, "decided"),
        (120, 160, "open"),
        (160, 200, "rejected"),
    ] {
        let query = format!(
            "UNWIND range({from}, {}) AS i CREATE (:Decision {{id: 'd-' + toString(i), \
             title: 'Decision number ' + toString(i), body: '', status: '{status}', \
             reason: 'because it is measured', archived: false, \
             created_at: 1700000000000 + i, updated_at: 1700000000000 + i}})",
            to - 1
        );
        db.conn.query(&query).expect("create the decisions");
    }
    // `init` and `start` already wrote events: continue their sequence.
    let first = db
        .conn
        .query("MATCH (m:Meta) RETURN m.next_seq AS s")
        .expect("read next_seq")
        .rows
        .first()
        .map(|r| jalon::store::query::int(&r[0]))
        .unwrap_or(1);
    let mut params = jalon::store::query::params();
    jalon::store::query::put_int(&mut params, "first", first);
    jalon::store::query::put_str(&mut params, "session", session);
    db.conn
        .query_with_params(
            "UNWIND range(0, 9999) AS i CREATE (:Event {seq: $first + i, at: 1700000000000 + i, \
             kind: 'created', target: 't-' + toString(i % 1000), session: $session, detail: ''})",
            params,
        )
        .expect("create the events");
    let mut params = jalon::store::query::params();
    jalon::store::query::put_int(&mut params, "next", first + 10_000);
    db.conn
        .query_with_params("MATCH (m:Meta) SET m.next_seq = $next", params)
        .expect("set next_seq");
}

fn label_lines(text: &str, label: &str) -> usize {
    text.lines().filter(|l| l.starts_with(label)).count()
}

#[test]
fn b1_a_large_store_keeps_the_brief_small_and_fast() {
    let p = Project::new("b1");
    p.init();
    let started = p.start();
    let session = common::session_from(&started);
    seed_large_store(&p, &session);

    let started = Instant::now();
    let small = p.ok(&["brief"]);
    let elapsed = started.elapsed();
    // SPEC 11 measures the shipped build. Relate is not optimized in a debug
    // build and the same brief takes about seven times longer there, so the
    // 500 ms of the criterion is kept for an optimized binary:
    // `cargo test --release --test brief b1_`.
    let budget: u128 = if cfg!(debug_assertions) { 2000 } else { 500 };
    assert!(
        elapsed.as_millis() < budget,
        "the brief took {elapsed:?} for 1 000 tasks, 200 decisions and 10 000 events; budget {budget} ms"
    );
    // SPEC 8.1, `--small` caps: 5 READY, 8 DECIDED, 3 OPEN, 3 REJECTED.
    assert_eq!(label_lines(&small, "READY"), 5, "{small}");
    assert_eq!(label_lines(&small, "DECIDED"), 8, "{small}");
    assert_eq!(label_lines(&small, "OPEN"), 3, "{small}");
    assert_eq!(label_lines(&small, "REJECTED"), 3, "{small}");
    assert_eq!(label_lines(&small, "DOING"), 0, "{small}");
    assert!(
        small.contains("+995 more READY: jalon list --ready"),
        "{small}"
    );
    assert!(
        small.contains("+112 more DECIDED: jalon list --type decision --status decided"),
        "{small}"
    );
    assert!(
        small.contains("+37 more OPEN: jalon list --type decision --status open"),
        "{small}"
    );
    assert!(
        small.contains("+37 more REJECTED: jalon list --type decision --status rejected"),
        "{small}"
    );
    assert!(small.lines().count() <= 43, "{small}");

    let full = p.ok(&["brief", "--full"]);
    assert_eq!(label_lines(&full, "READY"), 15, "{full}");
    assert_eq!(label_lines(&full, "DECIDED"), 25, "{full}");
    assert_eq!(label_lines(&full, "OPEN"), 10, "{full}");
    assert_eq!(label_lines(&full, "REJECTED"), 10, "{full}");
    assert!(full.lines().count() <= 118, "{full}");
}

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
fn b2_task_with_a_cancelled_dependency_is_marked() {
    let p = Project::new("b2d");
    p.init();
    p.start();
    let dep = p.task("dropped");
    let out = p.ok(&["add", "task", "After it", "--depends-on", &dep]);
    let _ = id_from("added", &out);
    p.ok(&["cancel", &dep, "--reason", "not needed"]);
    let brief = p.ok(&["brief"]);
    assert!(brief.contains("[dep cancelled "), "{brief}");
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
