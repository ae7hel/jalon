//! Criteria R1, R2, R3, R5 of SPEC 11.

mod common;

use common::Project;

#[test]
fn r1_a_cycle_is_refused() {
    let p = Project::new("r1");
    p.init();
    p.start();
    let a = p.task("A");
    let b = p.task("B");
    p.ok(&["link", &a, "DEPENDS_ON", &b]);
    let out = p.fail(&["link", &b, "DEPENDS_ON", &a]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("cycle"), "stderr: {stderr}");
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn r2_a_decided_decision_is_immutable() {
    let p = Project::new("r2");
    p.init();
    p.start();
    let d = p.decision("Old", "decided", "because");
    let out = p.fail(&["set", &d, "--title", "New"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("never changes"));
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn r3_blocked_take_and_atomic_done_next() {
    let p = Project::new("r3");
    p.init();
    p.start();
    let a = p.task("A");
    let b = p.task("B");
    let other = p.task("Other");
    p.ok(&["link", &b, "DEPENDS_ON", &a]);
    p.ok(&["link", &b, "DEPENDS_ON", &other]);
    let out = p.fail(&["take", &b]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("waits for"));

    // `done A --next B` must change nothing when B cannot be taken: B also
    // waits for `other`, which this command does not close, so the whole
    // command is refused and A stays `todo`.
    let out = p.fail(&["done", &a, "--next", &b]);
    assert_eq!(out.status.code(), Some(1));
    let shown = p.ok(&["show", &a]);
    assert!(shown.contains("status    todo"), "A changed: {shown}");
}

#[test]
fn r5_nothing_is_deleted_and_unlink_removes_only_listed_types() {
    let p = Project::new("r5");
    p.init();
    p.start();
    let a = p.task("A");
    let b = p.task("B");
    p.ok(&["link", &a, "DEPENDS_ON", &b]);
    p.ok(&["unlink", &a, "DEPENDS_ON", &b]);
    let out = p.fail(&["unlink", &a, "CREATED", &b]);
    assert_eq!(out.status.code(), Some(1));
    // The session that created the task still exists after the unlink.
    let shown = p.ok(&["show", &a]);
    assert!(shown.contains("<- CREATED"), "CREATED link lost: {shown}");
}

#[test]
fn r4_touches_paths_are_normalized_and_bounded() {
    let p = Project::new("r4");
    p.init();
    p.start();
    let t = p.task("Touches");

    // SPEC 4.4: a path outside the project root is refused.
    let out = p.fail(&["link", &t, "TOUCHES", "../../etc/passwd"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("outside the project root"));

    // A relative path with `.` and `..` is stored normalized.
    let out = p.ok(&["link", &t, "TOUCHES", "./src/../README.md"]);
    assert!(out.contains("README.md"), "{out}");
    let out = p.ok(&["list", "--type", "file"]);
    assert!(out.contains("README.md") && !out.contains(".."), "{out}");

    // `unlink` finds the edge through the same normalization.
    p.ok(&["unlink", &t, "TOUCHES", "README.md"]);
}
