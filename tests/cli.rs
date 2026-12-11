//! Every command of SPEC 9 runs at least once, in order, against a real store.
//! This is the regression net: a command that stops working fails here even
//! when no criterion of SPEC 11 mentions it.

mod common;

use common::{id_from, session_from, Project};

#[test]
fn every_command_runs() {
    let p = Project::new("cli-all");

    // Help, version and completions need no store.
    let version = p.ok(&["--version"]);
    assert!(version.contains("jalon"), "{version}");
    // SPEC 9.1: --version is an option of every command, including the ones
    // that live under `add`.
    for command in ["info", "add", "list"] {
        let version = p.ok(&[command, "--version"]);
        assert!(
            version.contains("jalon"),
            "jalon {command} --version: {version}"
        );
    }
    let version = p.ok(&["add", "task", "--version"]);
    assert!(
        version.contains("jalon"),
        "jalon add task --version: {version}"
    );
    let help = p.ok(&["--help"]);
    for command in [
        "init",
        "info",
        "doctor",
        "export",
        "restore",
        "start",
        "brief",
        "end",
        "ping",
        "add",
        "set",
        "take",
        "release",
        "done",
        "cancel",
        "reopen",
        "decide",
        "reject",
        "supersede",
        "link",
        "unlink",
        "archive",
        "unarchive",
        "run",
        "reconcile",
        "kill",
        "adopt",
        "show",
        "list",
        "impact",
        "log",
        "file",
        "completions",
        "update",
    ] {
        assert!(help.contains(command), "`jalon --help` misses {command}");
    }
    assert!(p.ok(&["help"]).contains("Commands:"));
    assert!(p.ok(&["help", "add"]).contains("task"));
    assert!(p.ok(&["help", "add", "task"]).contains("--depends-on"));
    assert!(p.ok(&["add", "task", "--help"]).contains("--priority"));
    // SPEC 9.1: --store and --json belong to `help` too, and need no store.
    assert!(p.ok(&["help", "--json"]).contains("Usage: jalon"));
    assert!(p
        .ok(&["help", "--store", "/nonexistent/graph.rl"])
        .contains("Usage: jalon"));
    assert_eq!(p.fail(&["help", "no-such-command"]).status.code(), Some(2));
    for shell in ["bash", "zsh", "fish"] {
        let script = p.ok(&["completions", shell]);
        assert!(script.contains("jalon"), "{shell} script is empty");
    }
    p.fail(&["completions", "tcsh"]);

    p.init();
    p.ok(&["info"]);
    p.ok(&["doctor"]);
    let s1 = session_from(&p.ok(&["start", "--model", "test", "--agent", "agent"]));

    // Tasks and their transitions.
    let a = p.task("Write the parser");
    let added = p.ok(&[
        "add",
        "task",
        "Write the printer",
        "--body",
        "text",
        "--priority",
        "1",
        "--depends-on",
        &a,
        "--files",
        "src/a.rs",
    ]);
    let blocked = id_from("added", &added);
    assert_eq!(p.list(&["--blocked"]).len(), 1);
    assert!(!p.list(&["--ready"]).is_empty());
    p.ok(&["take", &a]);
    p.ok(&[
        "set",
        &a,
        "--note",
        "half done",
        "--title",
        "Write the parser well",
    ]);
    p.ok(&["release", &a, "--note", "pause"]);
    p.ok(&["take", &a]);
    let next = p.task("Second");
    p.ok(&["done", &a, "--note", "green", "--next", &next]);
    p.ok(&["done", &next]);
    let c = p.task("Third");
    p.ok(&["cancel", &c, "--reason", "not needed"]);
    p.ok(&["reopen", &c, "--note", "needed after all"]);
    p.ok(&["list", "--status", "todo", "--limit", "5"]);

    // Decisions.
    let d1 = p.ok(&["add", "decision", "Use a graph"]);
    let d1 = id_from("added", &d1);
    p.ok(&["decide", &d1, "--reason", "fits the data"]);
    p.ok(&[
        "add",
        "decision",
        "Use a folder",
        "--status",
        "rejected",
        "--reason",
        "one file is simpler",
    ]);
    let d3 = p.ok(&["add", "decision", "Draft"]);
    let d3 = id_from("added", &d3);
    p.ok(&["reject", &d3, "--reason", "too slow"]);
    p.ok(&["supersede", &d1, "Use a graph file", "--reason", "sharper"]);
    let open = p.ok(&["add", "decision", "Still open"]);
    let open = id_from("added", &open);
    p.ok(&["set", &open, "--title", "Still open, renamed"]);

    // And a decision that stays rejected, so that a task rests on a doubt.
    let doubtful_basis = p.ok(&["add", "decision", "Doubtful basis"]);
    let doubtful_basis = id_from("added", &doubtful_basis);
    p.ok(&["reject", &doubtful_basis, "--reason", "no"]);
    let added = p.ok(&[
        "add",
        "task",
        "Rest on a doubt",
        "--based-on",
        &doubtful_basis,
        "--files",
        "src/b.rs",
    ]);
    let e = id_from("added", &added);
    p.ok(&["list", "--doubtful"]);
    assert!(!p.ok(&["brief"]).is_empty());

    // Relationships.
    p.ok(&["link", &e, "DEPENDS_ON", &c]);
    p.ok(&["unlink", &e, "DEPENDS_ON", &c]);
    p.ok(&["link", &e, "TOUCHES", "src/a.rs"]);
    p.ok(&["link", &e, "SUBTASK_OF", &a]);
    p.ok(&["unlink", &e, "SUBTASK_OF", &a]);
    p.ok(&["link", &e, "BASED_ON", &d1]);
    p.ok(&["file", "src/a.rs"]);
    p.ok(&["file", "src/b.rs", "--all"]);
    p.ok(&["impact", &doubtful_basis]);
    p.ok(&["impact", &a]);
    p.ok(&["list", "--type", "file"]);
    p.ok(&["list", "--type", "decision"]);
    p.ok(&["list", "--type", "session"]);
    p.ok(&["list", "--archived"]);
    p.ok(&["list", "--all", "--limit", "1000"]);

    // Reads of one node of each type.
    p.ok(&["show", &a]);
    p.ok(&["show", &d1]);
    p.ok(&["show", &s1]);
    p.ok(&["log", "--limit", "5"]);
    p.ok(&[
        "log",
        "--since",
        "1h",
        "--kind",
        "status",
        "--target",
        &a,
        "--session",
        &s1,
    ]);
    p.ok(&["ping"]);
    p.ok(&["reconcile"]);

    // Processes.
    let ran = p.ok(&["run", "--", "true"]);
    let p1 = id_from("ran", &ran);
    p.ok(&["show", &p1]);
    let started = p.ok(&["run", "--detach", "--", "sleep", "30"]);
    let p2 = id_from("started", &started);
    assert!(!p2.is_empty());
    p.ok(&["reconcile"]);

    // Archive and unarchive.
    p.ok(&["archive", &a]);
    p.ok(&["unarchive", &a]);
    p.ok(&["archive", "--closed"]);

    // Export, then restore from the backup written by `end`.
    p.ok(&["export", "copy.rl"]);
    assert!(std::path::Path::new(&p.dir).join("copy.rl").exists());

    // The detached process outlives its session; the next one adopts it.
    p.ok(&["end", "--detach"]);
    p.ok(&["start", "--model", "test", "--agent", "agent"]);
    p.ok(&["adopt", &p2]);
    p.ok(&["kill", &p2]);
    p.ok(&["end"]);
    assert!(std::path::Path::new(&p.dir)
        .join(".jalon/graph.rl.bak")
        .exists());
    p.ok(&["restore"]);
    p.ok(&["doctor"]);
    let _ = blocked;
}

#[test]
fn the_bash_completion_script_is_valid_and_completes() {
    let p = Project::new("cli-completion");
    if std::process::Command::new("bash")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let script = p.dir.join("jalon.bash");
    std::fs::write(&script, p.ok(&["completions", "bash"])).expect("write script");
    let probe = format!(
        "source '{}' && COMP_WORDS=(jalon in) && COMP_CWORD=1 && _jalon && printf '%s\\n' \"${{COMPREPLY[@]}}\"",
        script.display()
    );
    let output = std::process::Command::new("bash")
        .args(["-c", &probe])
        .output()
        .expect("run bash");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let completed = String::from_utf8_lossy(&output.stdout);
    assert!(completed.contains("init"), "{completed}");
}

#[test]
fn end_closes_an_interrupted_session() {
    let p = Project::new("cli-end-interrupted");
    p.init();
    let started = p.start();
    let session = session_from(&started);
    // A negative stale limit makes the session interrupted at once (SPEC 5.2), while it
    // stays `active` in the store; naming it is accepted (SPEC 6.2).
    let ended = p.output_with_env(
        &["end", "--session", &session],
        &[("JALON_STALE_MINUTES", "-1")],
    );
    assert!(
        ended.status.success(),
        "{}",
        String::from_utf8_lossy(&ended.stderr)
    );
    let stdout = String::from_utf8_lossy(&ended.stdout);
    assert!(stdout.contains(&format!("ok: ended {session}")), "{stdout}");
    let again = p.fail(&["end", "--session", &session]);
    let stderr = String::from_utf8_lossy(&again.stderr);
    assert!(stderr.contains("already ended"), "{stderr}");
}

#[test]
fn a_second_init_is_idempotent() {
    let p = Project::new("cli-init-twice");
    p.init();
    let again = p.ok(&["init"]);
    assert!(again.contains("ok:"), "{again}");
    p.ok(&["info"]);
}
