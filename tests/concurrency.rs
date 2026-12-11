//! Criteria C1, C2, C3, C4, C5 of SPEC 11.

mod common;

use common::Project;
use std::process::Stdio;
use std::time::Instant;

#[test]
fn c1_fifty_parallel_adds_all_succeed() {
    let p = Project::new("c1");
    p.init();
    p.start();
    let mut children = Vec::new();
    for i in 0..50 {
        let child = p
            .command()
            .args(["add", "task", &format!("task {i}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn");
        children.push(child);
    }
    let mut failures = 0;
    for mut child in children {
        if !child.wait().expect("wait").success() {
            failures += 1;
        }
    }
    assert_eq!(failures, 0);
    let tasks = p.list(&["--limit", "1000"]);
    assert_eq!(tasks.len(), 50);
    let mut ids: Vec<String> = tasks
        .iter()
        .map(|l| l.split(' ').next().unwrap_or("").to_string())
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 50);
}

#[test]
fn c2_two_takes_one_winner() {
    let p = Project::new("c2");
    p.init();
    p.start();
    let a = p.task("Contended");
    let first = p
        .command()
        .args(["take", &a])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let second = p
        .command()
        .args(["take", &a])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let statuses = [
        first.wait_with_output().unwrap(),
        second.wait_with_output().unwrap(),
    ];
    let winners = statuses.iter().filter(|o| o.status.success()).count();
    assert_eq!(winners, 1);
    let loser = statuses
        .iter()
        .find(|o| !o.status.success())
        .expect("loser");
    assert_eq!(loser.status.code(), Some(1));
    // `take` has no `--json` (SPEC 9.1), so the code of SPEC 9.3 is visible
    // through the message of the refused transition.
    assert!(
        String::from_utf8_lossy(&loser.stderr).contains("only a `todo` task can be taken"),
        "loser output: {}",
        String::from_utf8_lossy(&loser.stderr)
    );
}

#[test]
fn c3_lock_timeout_exits_four_and_is_retryable() {
    // The test takes the lock with the library's own lock, so no second
    // program is needed (SPEC 11).
    let p = Project::new("c3");
    p.init();
    let lock_path = p.dir.join(".jalon").join("lock");
    let _guard = jalon::store::lock::LockGuard::acquire(&lock_path, 1000).expect("hold the lock");
    let output = p
        .command()
        .env("JALON_LOCK_TIMEOUT_MS", "200")
        .args(["info", "--json"])
        .output()
        .expect("run info");
    assert_eq!(output.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&output.stdout).contains("\"retryable\":true"));
}

#[test]
fn c4_two_hundred_sigkills_leave_a_valid_store() {
    let p = Project::new("c4");
    p.init();
    p.start();
    let mut acknowledged: Vec<String> = Vec::new();
    for i in 0..200 {
        let title = format!("killed {i}");
        let mut child = p
            .command()
            .args(["add", "task", &title])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn");
        // A different delay in each iteration, so the kill lands in the
        // argument parsing, the transaction and the checkpoint in turn.
        std::thread::sleep(std::time::Duration::from_millis((i % 17) as u64));
        let _ = child.kill();
        let status = child.wait().expect("wait");
        if status.success() {
            acknowledged.push(title);
        }
        let output = p.output(&["info"]);
        assert!(
            output.status.success(),
            "iteration {i}: the store does not open: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    // All or none of the killed command, and every acknowledged change.
    let lines = p.list(&["--limit", "1000"]);
    assert!(lines.len() <= 200, "{} tasks", lines.len());
    for title in &acknowledged {
        assert!(
            lines.iter().any(|l| l.ends_with(title)),
            "the acknowledged task {title:?} is missing from the store"
        );
    }
}

#[test]
fn c5_other_commands_stay_fast_while_a_detached_process_runs() {
    let p = Project::new("c5");
    p.init();
    p.start();
    let out = p.ok(&["run", "--detach", "--", "sleep", "30"]);
    let id = common::id_from("started", &out);
    let start = Instant::now();
    p.ok(&["add", "task", "still fast"]);
    let elapsed = start.elapsed();
    assert!(elapsed.as_millis() < 1000, "took {elapsed:?}");
    p.ok(&["kill", &id]);
}
