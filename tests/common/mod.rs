// Shared helpers are compiled into each test binary, so some are unused there.
#![allow(dead_code)]

//! Temporary projects and running the real executable (AGENTS.md H25).

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

pub struct Project {
    pub dir: PathBuf,
}

impl Project {
    pub fn new(tag: &str) -> Project {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("jalon-test-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir");
        Project { dir }
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_jalon"));
        command
            .current_dir(&self.dir)
            .env_remove("JALON_STORE")
            .env_remove("JALON_SESSION")
            .env_remove("JALON_STALE_MINUTES")
            .env_remove("JALON_LOCK_TIMEOUT_MS");
        command
    }

    pub fn output(&self, args: &[&str]) -> Output {
        self.command().args(args).output().expect("run jalon")
    }

    /// Runs a command that must succeed and returns its standard output.
    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.output(args);
        assert!(
            output.status.success(),
            "jalon {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).to_string()
    }

    pub fn fail(&self, args: &[&str]) -> Output {
        let output = self.output(args);
        assert!(
            !output.status.success(),
            "jalon {:?} unexpectedly succeeded: {}",
            args,
            String::from_utf8_lossy(&output.stdout)
        );
        output
    }

    pub fn init(&self) {
        self.ok(&["init"]);
    }

    pub fn start(&self) -> String {
        self.ok(&["start", "--model", "test", "--agent", "agent"])
    }

    /// Adds a task and returns its id.
    pub fn task(&self, title: &str) -> String {
        let out = self.ok(&["add", "task", title]);
        id_from("added", &out)
    }

    pub fn decision(&self, title: &str, status: &str, reason: &str) -> String {
        let out = self.ok(&[
            "add", "decision", title, "--status", status, "--reason", reason,
        ]);
        id_from("added", &out)
    }

    pub fn list(&self, args: &[&str]) -> Vec<String> {
        let mut all = vec!["list"];
        all.extend_from_slice(args);
        self.ok(&all)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.to_string())
            .collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub fn id_from(verb: &str, output: &str) -> String {
    let line = output
        .lines()
        .find(|l| l.starts_with(&format!("ok: {verb} ")))
        .unwrap_or_else(|| panic!("no `ok: {verb}` line in {output:?}"));
    let rest = line.trim_start_matches(&format!("ok: {verb} "));
    rest.split([',', ' ']).next().unwrap_or("").to_string()
}

pub fn wait_until<F: Fn() -> bool>(timeout_ms: u64, check: F) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// The pid of a `list --type process` line. A process whose pid is not
/// recorded yet has `pid 0`, which must never reach `kill` (pid 0 addresses
/// the caller's own process group).
pub fn pid_of(line: &str) -> i64 {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let index = parts.iter().position(|p| *p == "pid").expect("pid in line");
    parts[index + 1].parse().expect("numeric pid")
}

pub fn live_pid(p: &Project) -> Option<i64> {
    let line = p
        .ok(&["list", "--type", "process", "--status", "running"])
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    if line.is_empty() {
        return None;
    }
    let pid = pid_of(&line);
    if pid > 1 {
        Some(pid)
    } else {
        None
    }
}

pub fn uuid_free_name(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos}")
}
