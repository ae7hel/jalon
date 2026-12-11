//! Criteria S1 and S2 of SPEC 11.

mod common;

use common::Project;
use std::fs;

#[test]
fn s1_export_and_init_from_reproduce_the_graph() {
    let p = Project::new("s1");
    p.init();
    p.start();
    let a = p.task("A");
    let b = p.task("B");
    p.ok(&["link", &b, "DEPENDS_ON", &a]);
    let d = p.decision("Keep it", "decided", "because");
    p.ok(&["supersede", &d, "Keep it better", "--reason", "newer"]);
    p.ok(&["end"]);

    let exported = p.dir.join("exported.rl");
    p.ok(&["export", exported.to_str().expect("path")]);

    let clone = Project::new("s1-clone");
    clone.ok(&["init", "--from", exported.to_str().expect("path")]);
    let original_tasks = p.ok(&["list", "--limit", "100"]);
    let clone_tasks = clone.ok(&["list", "--limit", "100"]);
    assert_eq!(original_tasks, clone_tasks);
    let original_info = p.ok(&["info", "--json"]);
    let clone_info = clone.ok(&["info", "--json"]);
    let project_id = original_info
        .split("\"project_id\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .expect("project id");
    assert!(clone_info.contains(project_id), "project id not kept");

    // In the copy no session is active and no process is running.
    let sessions = clone.ok(&["list", "--type", "session"]);
    assert!(sessions.contains("ended"), "sessions: {sessions}");
    let processes = clone.ok(&["list", "--type", "process"]);
    assert!(!processes.contains("running"), "processes: {processes}");
}

#[test]
fn s2_a_newer_schema_version_is_refused_and_the_store_is_not_modified() {
    let p = Project::new("s2");
    p.init();
    p.start();
    p.task("kept across the refusal");

    // Version 1 is the only version the executable writes, so the test raises
    // the stored version with the embedded library, as a newer jalon would.
    let path = p.dir.join(".jalon").join("graph.rl");
    let name = path.to_string_lossy().to_string();
    let store = jalon::store::Store::discover(Some(name)).expect("discover");
    {
        let mut db = store.open().expect("open");
        let mut params = jalon::store::query::params();
        jalon::store::query::put_int(&mut params, "version", 2);
        db.conn
            .query_with_params("MATCH (m:Meta) SET m.schema_version = $version", params)
            .expect("raise the schema version");
    }

    let before = fs::read(&path).expect("read the store");
    let out = p.output(&["info", "--json"]);
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    // SPEC 9.3: with `--json` the whole error, `fix` included, is on stdout.
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("\"code\":\"schema_unsupported\""),
        "{stdout}"
    );
    assert!(stdout.contains("newer than"), "{stdout}");
    assert!(stdout.contains("use a newer jalon"), "{stdout}");
    let after = fs::read(&path).expect("read the store again");
    assert_eq!(
        before, after,
        "the refused command changed the bytes of the store"
    );
}

#[test]
fn s1_export_refuses_an_existing_file() {
    let p = Project::new("s1b");
    p.init();
    let target = p.dir.join("taken.rl");
    std::fs::write(&target, b"x").expect("write");
    let out = p.fail(&["export", target.to_str().expect("path")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
}
