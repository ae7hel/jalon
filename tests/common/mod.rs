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

    /// Runs the executable with extra environment variables.
    pub fn output_with_env(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let mut command = self.command();
        for (key, value) in envs {
            command.env(key, value);
        }
        command.args(args).output().expect("run jalon")
    }

    /// Runs a command that must succeed and returns its standard output.
    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.output(args);
        assert!(
            output.status.success(),
            "jalon {:?} failed:\nstdout: {}\nstderr: {}",
            args,
            String::from_utf8_lossy(&output.stdout),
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

/// Reads the string value of the first `"key":"value"` of a JSON output.
pub fn json_string(output: &str, key: &str) -> String {
    let needle = format!("\"{key}\":\"");
    let rest = output
        .split_once(&needle)
        .unwrap_or_else(|| panic!("no {needle} in {output:?}"))
        .1;
    rest.split('"').next().unwrap_or("").to_string()
}

/// The session id of the `START` line printed by `jalon start`.
pub fn session_from(output: &str) -> String {
    let line = output
        .lines()
        .find(|l| l.starts_with("START"))
        .unwrap_or_else(|| panic!("no START line in {output:?}"));
    line.split_whitespace()
        .nth(1)
        .unwrap_or_else(|| panic!("no id on the START line: {line:?}"))
        .to_string()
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

/// Sends SIGKILL to a pid, for cleanup when the store no longer owns it.
pub fn hard_kill(pid: i64) {
    std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .expect("kill");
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

/// A small JSON validator: tests use only the standard library (H25), so they
/// cannot lean on `serde_json` to check that an output parses.
pub fn json_is_valid(text: &str) -> bool {
    let mut parser = JsonParser {
        bytes: text.trim().as_bytes(),
        pos: 0,
    };
    parser.value() && parser.pos == parser.bytes.len()
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl JsonParser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn value(&mut self) -> bool {
        self.skip_space();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string(),
            Some(b't') => self.literal("true"),
            Some(b'f') => self.literal("false"),
            Some(b'n') => self.literal("null"),
            Some(c) if c == b'-' || c.is_ascii_digit() => self.number(),
            _ => false,
        }
    }

    fn literal(&mut self, word: &str) -> bool {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            true
        } else {
            false
        }
    }

    fn number(&mut self) -> bool {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        self.pos > start
    }

    fn string(&mut self) -> bool {
        self.pos += 1;
        loop {
            match self.peek() {
                None => return false,
                Some(b'"') => {
                    self.pos += 1;
                    return true;
                }
                Some(b'\\') => {
                    self.pos += 1;
                    if self.peek().is_none() {
                        return false;
                    }
                    self.pos += 1;
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    fn array(&mut self) -> bool {
        self.pos += 1;
        self.skip_space();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return true;
        }
        loop {
            if !self.value() {
                return false;
            }
            self.skip_space();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return true;
                }
                _ => return false,
            }
        }
    }

    fn object(&mut self) -> bool {
        self.pos += 1;
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return true;
        }
        loop {
            self.skip_space();
            if self.peek() != Some(b'"') || !self.string() {
                return false;
            }
            self.skip_space();
            if self.peek() != Some(b':') {
                return false;
            }
            self.pos += 1;
            if !self.value() {
                return false;
            }
            self.skip_space();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return true;
                }
                _ => return false,
            }
        }
    }
}

/// Rewrites one integer property of a Process node through the embedded
/// library: no command edits a stored start time or boot time, and the
/// reconciliation rows of SPEC 7.2 need those values to be wrong.
fn set_process_int(p: &Project, id: &str, query: &str, value: i64) {
    let path = p.dir.join(".jalon").join("graph.rl");
    let store = jalon::store::Store::discover(Some(path.to_string_lossy().to_string()))
        .expect("discover the store");
    let mut db = store.open().expect("open the store");
    let mut params = jalon::store::query::params();
    jalon::store::query::put_str(&mut params, "id", id);
    jalon::store::query::put_int(&mut params, "value", value);
    db.conn
        .query_with_params(query, params)
        .expect("rewrite the property");
}

/// Pretends the machine restarted (SPEC 7.2 row 1).
pub fn set_boot_time(p: &Project, id: &str, value: i64) {
    set_process_int(
        p,
        id,
        "MATCH (n:Process {id: $id}) SET n.boot_time = $value",
        value,
    );
}

/// Pretends the PID was reused by another program (SPEC 7.2 row 3).
pub fn set_proc_start(p: &Project, id: &str, value: i64) {
    set_process_int(
        p,
        id,
        "MATCH (n:Process {id: $id}) SET n.proc_start = $value",
        value,
    );
}

pub fn uuid_free_name(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos}")
}
