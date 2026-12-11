//! The error codes of SPEC 9.3 that no other integration test reaches
//! directly. Every case checks the code, the exit code and the `fix` line.

mod common;

use common::{json_string, Project};
use std::process::Output;

fn assert_error(p: &Project, args: &[&str], code: &str, exit: i32) -> String {
    let output: Output = p.output(args);
    assert_eq!(
        output.status.code(),
        Some(exit),
        "jalon {args:?}: stdout: {} stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    // SPEC 9.3: with `--json` the error object, `fix` included, is on stdout.
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert_eq!(json_string(&stdout, "code"), code, "{stdout}");
    assert!(stdout.contains("\"fix\":\""), "{stdout}");
    assert!(stdout.contains("\"retryable\":false"), "{stdout}");
    stdout
}

#[test]
fn no_session_is_raised_when_no_session_resolves() {
    let p = Project::new("err-nosession");
    p.init();
    let out = assert_error(&p, &["add", "task", "no one", "--json"], "no_session", 1);
    assert!(out.contains("jalon start"), "{out}");
}

#[test]
fn several_sessions_lists_the_active_ones() {
    let p = Project::new("err-several");
    p.init();
    let first = common::session_from(&p.start());
    let second = common::session_from(&p.start());
    let out = assert_error(
        &p,
        &["add", "task", "which one", "--json"],
        "several_sessions",
        1,
    );
    assert!(out.contains(&first), "{out}");
    assert!(out.contains(&second), "{out}");
}

#[test]
fn wrong_type_is_raised_on_an_id_of_another_kind() {
    let p = Project::new("err-type");
    p.init();
    p.start();
    let decision = p.decision("A decision", "open", "why not");
    let out = assert_error(&p, &["take", &decision, "--json"], "wrong_type", 1);
    assert!(out.contains("is not a task"), "{out}");
}

#[test]
fn open_child_keeps_a_parent_from_being_done() {
    let p = Project::new("err-child");
    p.init();
    p.start();
    let parent = p.task("Parent");
    let child = p.task("Child");
    p.ok(&["link", &child, "SUBTASK_OF", &parent]);
    let out = assert_error(&p, &["done", &parent, "--json"], "open_child", 1);
    assert!(out.contains(&child), "{out}");
}

#[test]
fn not_archivable_is_raised_on_a_started_task() {
    let p = Project::new("err-archive");
    p.init();
    p.start();
    let task = p.task("Started");
    p.ok(&["take", &task]);
    let out = assert_error(&p, &["archive", &task, "--json"], "not_archivable", 1);
    assert!(out.contains("in_progress"), "{out}");
}

#[test]
fn outside_root_is_raised_on_a_path_outside_the_project() {
    let p = Project::new("err-path");
    p.init();
    p.start();
    let task = p.task("Touches nothing");
    let out = assert_error(
        &p,
        &["set", &task, "--files", "/etc/passwd", "--json"],
        "outside_root",
        1,
    );
    assert!(out.contains("/etc/passwd"), "{out}");
}

#[test]
fn process_error_is_raised_when_a_process_cannot_be_adopted() {
    let p = Project::new("err-process");
    p.init();
    p.start();
    p.fail(&["run", "--detach", "--", "no-such-program-anywhere"]);
    let listed = p.ok(&["list", "--type", "process"]);
    let id = listed
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("")
        .to_string();
    assert!(listed.contains("lost"), "{listed}");
    let out = assert_error(&p, &["adopt", &id, "--json"], "process_error", 1);
    assert!(out.contains(&id), "{out}");
}
