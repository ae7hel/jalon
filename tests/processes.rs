//! Criteria P2 and P3 of SPEC 11, with real processes.

mod common;

use common::{wait_until, Project};

fn running_line(p: &Project) -> String {
    p.ok(&["list", "--type", "process", "--status", "running"])
        .lines()
        .next()
        .unwrap_or("")
        .to_string()
}

fn wait_for_pid(p: &Project) -> i64 {
    let found = wait_until(3000, || common::live_pid(p).is_some());
    assert!(found, "no process with a recorded pid: {}", running_line(p));
    common::live_pid(p).expect("pid")
}

#[test]
fn p2_kill_ends_the_process_and_its_descendants() {
    let p = Project::new("p2");
    p.init();
    p.start();
    let out = p.ok(&["run", "--detach", "--", "sh", "-c", "sleep 30 & sleep 30"]);
    let id = common::id_from("started", &out);
    let pid = wait_for_pid(&p);
    p.ok(&["kill", &id]);
    assert!(
        wait_until(8000, || !std::path::Path::new(&format!("/proc/{pid}"))
            .exists()),
        "the process {pid} survived the kill"
    );
}

#[test]
fn p3_end_requires_a_choice_then_kills_or_detaches() {
    let p = Project::new("p3");
    p.init();
    p.start();
    p.ok(&["run", "--detach", "--", "sleep", "30"]);
    let out = p.fail(&["end"]);
    assert_eq!(out.status.code(), Some(1));
    // 9.3: the code is not printed on the text line; the message carries it.
    assert!(String::from_utf8_lossy(&out.stderr).contains("still has running processes"));
    // The session stays active, so `end --detach` can still be given.
    p.ok(&["end", "--detach"]);
    let shown = p.ok(&["list", "--type", "process"]);
    assert!(shown.contains("running"), "{shown}");
}

#[test]
fn p2_process_events_are_edited_and_name_the_properties() {
    let p = Project::new("p2-events");
    p.init();
    p.start();
    let out = p.ok(&["run", "--detach", "--", "sleep", "30"]);
    let id = common::id_from("started", &out);
    wait_for_pid(&p);
    p.ok(&["end", "--detach"]);
    let log = p.ok(&["log", "--limit", "20"]);
    // SPEC 4.6: `pid` and `detached` are properties, not states.
    assert!(
        log.contains(&format!("edited {id} pid, proc_start, boot_time")),
        "{log}"
    );
    assert!(log.contains(&format!("edited {id} detached")), "{log}");
    assert!(!log.contains(&format!("status {id} detached")), "{log}");
    assert!(!log.contains(&format!("status {id} pid")), "{log}");
}

#[test]
fn p3_end_kill_ends_every_process_of_the_session() {
    let p = Project::new("p3b");
    p.init();
    p.start();
    p.ok(&["run", "--detach", "--", "sleep", "30"]);
    let pid = wait_for_pid(&p);
    p.ok(&["end", "--kill"]);
    assert!(
        wait_until(8000, || !std::path::Path::new(&format!("/proc/{pid}"))
            .exists()),
        "the process {pid} survived `end --kill`"
    );
}

/// Starts `sleep 30` detached and returns its id and pid once the pid is
/// recorded (a `run --detach` returns only then, SPEC 7.1).
fn detached_sleep(p: &Project) -> (String, i64) {
    let out = p.ok(&["run", "--detach", "--", "sleep", "30"]);
    let id = common::id_from("started", &out);
    let pid = wait_for_pid(p);
    (id, pid)
}

/// SPEC 7.2 row 1: the stored boot time is older than the current one by more
/// than 60 seconds, so the machine restarted and the process is `lost`.
#[test]
fn p1_row1_a_machine_restart_makes_the_process_lost() {
    let p = Project::new("p1r1");
    p.init();
    p.start();
    let (id, pid) = detached_sleep(&p);
    common::set_boot_time(&p, &id, 1);
    let out = p.ok(&["reconcile"]);
    assert!(out.contains(&format!("{id} running -> lost")), "{out}");
    assert!(p.ok(&["list", "--type", "process"]).contains("lost"));
    common::hard_kill(pid);
}

/// SPEC 7.2 row 2: the PID does not exist, the signature of a cut.
#[test]
fn p1_row2_a_dead_pid_becomes_lost() {
    let p = Project::new("p1r2");
    p.init();
    p.start();
    let (id, pid) = detached_sleep(&p);
    // Kill the supervisor first, then the command: nothing records an exit.
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    let rest = stat.rsplit(')').next().expect("fields");
    let ppid: i64 = rest
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("ppid");
    for target in [ppid, pid] {
        if target > 1 {
            common::hard_kill(target);
        }
    }
    assert!(wait_until(3000, || p.ok(&["reconcile"]).contains("lost")));
    let listed = p.ok(&["list", "--type", "process"]);
    assert!(listed.contains(&format!("{id} lost")), "{listed}");
}

/// SPEC 7.2 row 3: the PID exists but its start time moved by 3 seconds or
/// more, so another program now owns the pid.
#[test]
fn p1_row3_a_reused_pid_becomes_lost() {
    let p = Project::new("p1r3");
    p.init();
    p.start();
    let (id, pid) = detached_sleep(&p);
    common::set_proc_start(&p, &id, 1);
    let out = p.ok(&["reconcile"]);
    assert!(out.contains(&format!("{id} running -> lost")), "{out}");
    common::hard_kill(pid);
}

/// SPEC 7.2 row 4: alive and matching, the owning session is `active`.
#[test]
fn p1_row4_a_live_process_with_an_active_session_is_kept() {
    let p = Project::new("p1r4");
    p.init();
    p.start();
    let (id, _pid) = detached_sleep(&p);
    let out = p.ok(&["reconcile"]);
    assert!(!out.contains("lost"), "{out}");
    let listed = p.ok(&["list", "--type", "process"]);
    assert!(listed.contains(&format!("{id} running")), "{listed}");
    p.ok(&["kill", &id]);
}

/// SPEC 7.2 row 5: alive and matching, `detached` is true.
#[test]
fn p1_row5_a_detached_live_process_is_kept() {
    let p = Project::new("p1r5");
    p.init();
    p.start();
    let (id, _pid) = detached_sleep(&p);
    p.ok(&["end", "--detach"]);
    let out = p.ok(&["reconcile"]);
    assert!(!out.contains("lost"), "{out}");
    let listed = p.ok(&["list", "--type", "process"]);
    assert!(listed.contains(&format!("{id} running")), "{listed}");
    p.start();
    p.ok(&["kill", &id]);
}

/// SPEC 7.2 row 6: alive, matching, not detached, and the owning session is
/// `interrupted`: the store keeps `running` and the brief calls it an orphan.
#[test]
fn p1_row6_an_interrupted_session_leaves_a_live_process_an_orphan() {
    let p = Project::new("p1r6");
    p.init();
    p.start();
    let (id, _pid) = detached_sleep(&p);
    // A staleness of 0 minutes makes the just-started session interrupted.
    let stale: [(&str, &str); 1] = [("JALON_STALE_MINUTES", "0")];
    let out = p.output_with_env(&["reconcile"], &stale);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(text.contains(&format!("{id} orphan")), "{text}");
    let listed = p.ok(&["list", "--type", "process"]);
    assert!(listed.contains(&format!("{id} running")), "{listed}");
    let brief = p.output_with_env(&["brief"], &stale);
    assert!(brief.status.success(), "{brief:?}");
    let brief = String::from_utf8_lossy(&brief.stdout).to_string();
    assert!(brief.contains("ORPHAN"), "{brief}");
    p.ok(&["kill", &id]);
}

#[test]
fn p2_detach_returns_only_once_the_pid_is_recorded() {
    let p = Project::new("p2pid");
    p.init();
    p.start();
    // No sleep here: the command must not return before the pid is stored,
    // otherwise an immediate reconcile calls a live process lost.
    p.ok(&["run", "--detach", "--", "sleep", "30"]);
    p.ok(&["end", "--detach"]);
    let listed = p.ok(&["list", "--type", "process"]);
    assert!(listed.contains("running"), "{listed}");
    assert!(!listed.contains("pid 0"), "{listed}");
    let after = p.ok(&["reconcile"]);
    assert!(!after.contains("lost"), "{after}");
    assert!(p.ok(&["list", "--type", "process"]).contains("running"));
    let id = listed.split_whitespace().next().expect("id").to_string();
    p.start();
    p.ok(&["kill", &id]);
}

#[test]
fn p2_a_command_that_cannot_start_becomes_lost() {
    let p = Project::new("p2bad");
    p.init();
    p.start();
    let out = p.fail(&["run", "--", "no-such-program-anywhere"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("could not be started"));
    let listed = p.ok(&["list", "--type", "process"]);
    assert!(listed.contains("lost"), "{listed}");
    let out = p.fail(&["run", "--detach", "--", "no-such-program-anywhere"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("could not be started"));
    let listed = p.ok(&["list", "--type", "process"]);
    assert_eq!(listed.matches("lost").count(), 2, "{listed}");
    assert!(!listed.contains("running"), "{listed}");
}
