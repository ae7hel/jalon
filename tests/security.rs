//! Security and input-hardening checks: no input can become query text, no
//! path can leave the project root, and no invalid value reaches the store.

mod common;

use common::Project;

#[test]
fn a_title_is_stored_verbatim_and_never_run_as_cypher() {
    let p = Project::new("sec-injection");
    p.init();
    p.start();
    let hostile = "Robert'); MATCH (n) DETACH DELETE n; // \"q\" `b` ${HOME} $param";
    let body = "UNWIND range(1, 1000) AS i CREATE (:Task {id: 'x'})";
    let added = p.ok(&["add", "task", hostile, "--body", body]);
    let id = common::id_from("added", &added);
    let shown = p.ok(&["show", &id]);
    assert!(shown.contains(hostile), "the title changed: {shown}");
    assert!(shown.contains(body), "the body changed: {shown}");
    // One task, and the store is still healthy.
    let tasks = p.list(&["--all"]);
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    p.ok(&["doctor"]);
    assert!(p.ok(&["info"]).contains("1 tasks"));
}

#[test]
fn paths_outside_the_project_root_are_refused() {
    let p = Project::new("sec-paths");
    p.init();
    p.start();
    let t = p.task("Path guard");
    for path in ["../../etc/passwd", "/etc/passwd", "..", "../outside.txt"] {
        let out = p.fail(&["add", "task", "Bad path", "--files", path]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("outside the project root"),
            "{path}: {stderr}"
        );
        assert_eq!(out.status.code(), Some(1));
    }
    for path in ["../../etc/passwd", "/etc/passwd"] {
        p.fail(&["link", &t, "TOUCHES", path]);
        p.fail(&["file", path]);
    }
    // A normalized path inside the root is accepted and stored relative.
    p.ok(&["add", "task", "Good path", "--files", "src/../src/a.rs"]);
    let listed = p.ok(&["file", "src/a.rs"]);
    assert!(listed.contains("Good path"), "{listed}");
}

#[test]
fn invalid_titles_and_limits_are_refused() {
    let p = Project::new("sec-values");
    p.init();
    p.start();
    p.fail(&["add", "task", ""]);
    p.fail(&["add", "task", &"x".repeat(121)]);
    p.fail(&["add", "task", "two\nlines"]);
    p.ok(&["add", "task", &"x".repeat(120)]);
    p.fail(&["list", "--limit", "0"]);
    p.fail(&["list", "--limit", "1001"]);
    p.ok(&["list", "--limit", "1"]);
    p.ok(&["list", "--limit", "1000"]);
    p.fail(&["add", "task", "Priority", "--priority", "4"]);
}

#[test]
fn an_unknown_id_does_not_change_the_store() {
    let p = Project::new("sec-unknown");
    p.init();
    p.start();
    for id in ["../../etc/passwd", "t-zzzz", "'; DROP", "s-0000"] {
        let out = p.fail(&["show", id]);
        assert_eq!(out.status.code(), Some(1));
    }
    p.ok(&["doctor"]);
}

#[test]
fn export_and_restore_refuse_what_does_not_exist_or_already_does() {
    let p = Project::new("sec-files");
    p.init();
    p.start();
    p.ok(&["export", "copy.rl"]);
    let again = p.fail(&["export", "copy.rl"]);
    let stderr = String::from_utf8_lossy(&again.stderr);
    assert!(stderr.contains("already exists"), "{stderr}");
    let json = p.output(&["--json", "export", "copy.rl"]);
    assert!(String::from_utf8_lossy(&json.stdout).contains("file_exists"));

    let fresh = Project::new("sec-restore");
    fresh.init();
    let out = fresh.fail(&["restore"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("backup"));
    let json = fresh.output(&["--json", "restore"]);
    assert!(String::from_utf8_lossy(&json.stdout).contains("backup_missing"));
}

#[test]
fn a_store_that_is_a_directory_is_a_store_problem() {
    let p = Project::new("sec-store");
    let dir = p.dir.join("not-a-file");
    std::fs::create_dir_all(&dir).expect("dir");
    let out = p.output(&["--store", dir.to_str().expect("path"), "info"]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn control_characters_are_refused_in_free_text() {
    let p = Project::new("sec-control");
    p.init();
    p.start();
    let hostile = "escape\u{1b}[31mred";
    let check = |args: &[&str]| {
        let mut full: Vec<&str> = args.to_vec();
        full.push("--json");
        let out = p.output(&full);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stdout}");
        assert!(stdout.contains("invalid_value"), "{args:?}: {stdout}");
    };
    check(&["add", "task", hostile]);
    check(&["add", "task", "Bell\u{7}"]);
    check(&["add", "task", "Body", "--body", hostile]);
    let t = p.task("Clean task");
    check(&["set", t.as_str(), "--note", "note\u{1b}"]);
    check(&["set", t.as_str(), "--body", "body\u{1b}"]);
    check(&["add", "decision", hostile]);
    check(&[
        "add",
        "decision",
        "Rejected",
        "--status",
        "rejected",
        "--reason",
        "why\u{1b}",
    ]);
}
