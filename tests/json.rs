//! Global `--json` (SPEC 9.1, O2): every command prints exactly one valid JSON
//! value on standard output, and the exit codes of SPEC 9.2 still hold.

mod common;

use common::{json_is_valid, json_string, Project};

/// Runs `jalon --json <args>` and checks that it printed one valid JSON value.
fn assert_json(p: &Project, args: &[&str]) {
    let mut all: Vec<&str> = vec!["--json"];
    all.extend_from_slice(args);
    let output = p.output(&all);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "jalon {:?} failed: {}",
        all,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        json_is_valid(&stdout),
        "jalon {:?} printed invalid JSON: {stdout}",
        all
    );
}

#[test]
fn every_command_prints_one_valid_json_value() {
    let p = Project::new("json-all");
    let call = |args: &[&str]| assert_json(&p, args);

    call(&["init"]);
    call(&["info"]);
    call(&["doctor"]);
    call(&["brief"]);
    let start = p.ok(&["--json", "start", "--model", "m", "--agent", "a"]);
    assert!(json_is_valid(&start), "{start}");
    let session = start
        .split("\"session\":{\"id\":\"")
        .nth(1)
        .expect("session id in the start JSON")
        .split('"')
        .next()
        .expect("session id")
        .to_string();
    assert!(session.starts_with("s-"), "{session}");

    let added = p.ok(&["--json", "add", "task", "JSON task"]);
    assert!(json_is_valid(&added), "{added}");
    let task = json_string(&added, "ids");
    call(&["add", "task", "Second", "--files", "src/x.rs"]);
    let basis = p.ok(&["--json", "add", "decision", "JSON decision"]);
    let basis = json_string(&basis, "ids");
    call(&["take", &task]);
    assert_json(&p, &["set", &task, "--note", "n"]);
    call(&["release", &task]);
    call(&["done", &task]);
    call(&["reopen", &task]);
    call(&["cancel", &task, "--reason", "why"]);
    call(&["decide", &basis, "--reason", "yes"]);
    let other = p.ok(&["--json", "add", "decision", "Another"]);
    let other = json_string(&other, "ids");
    call(&["reject", &other, "--reason", "no"]);
    call(&["supersede", &basis, "New decision", "--reason", "better"]);
    call(&["link", &task, "BASED_ON", &other]);
    call(&["unlink", &task, "BASED_ON", &other]);
    call(&["archive", &task]);
    call(&["unarchive", &task]);
    call(&["archive", "--closed"]);
    call(&["show", &task]);
    call(&["show", &session]);
    call(&["list"]);
    call(&["list", "--type", "decision", "--all"]);
    call(&["impact", &other]);
    call(&["log", "--limit", "3"]);
    call(&["file", "src/x.rs"]);
    call(&["ping"]);
    call(&["reconcile"]);

    let run = p.ok(&["--json", "run", "--", "true"]);
    assert!(json_is_valid(&run), "{run}");
    call(&["completions", "bash"]);
    call(&["export", "copy.rl"]);
    call(&["end"]);
    call(&["restore"]);

    // `update --check` reads a fixture instead of the network.
    let fixture = p.dir.join("latest.json");
    std::fs::write(&fixture, "{\"tag_name\":\"v9.9.9\"}").expect("fixture");
    let url = format!("file://{}", fixture.display());
    let output = p.output_with_env(
        &["--json", "update", "--check"],
        &[("JALON_LATEST_URL", &url)],
    );
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(json_is_valid(&stdout), "{stdout}");
    assert!(stdout.contains("\"newer\":true"), "{stdout}");
}

#[test]
fn errors_are_json_with_the_spec_codes_and_exit_codes() {
    let p = Project::new("json-errors");
    let missing = p.output(&["--json", "info"]);
    assert_eq!(missing.status.code(), Some(3));
    let stdout = String::from_utf8_lossy(&missing.stdout);
    assert!(json_is_valid(&stdout), "{stdout}");
    assert!(stdout.contains("\"store_missing\""), "{stdout}");
    assert!(stdout.contains("\"retryable\":false"), "{stdout}");

    p.init();
    p.start();
    let unknown = p.output(&["--json", "show", "t-zzzz"]);
    assert_eq!(unknown.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&unknown.stdout);
    assert!(json_is_valid(&stdout), "{stdout}");
    assert!(stdout.contains("\"unknown_id\""), "{stdout}");

    // A usage error stays a clap error on standard error, exit code 2.
    assert_eq!(p.output(&["nonsense"]).status.code(), Some(2));
}
