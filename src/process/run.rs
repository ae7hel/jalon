//! The `run` wrapper of SPEC 7.1. The wrapper creates the node in one short
//! transaction, starts the command in its own session, waits, then records the
//! exit in a second short transaction. The lock is never held while the
//! command runs.

use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;

use crate::error::AppError;
use crate::model::ids;
use crate::output::{now_ms, out};
use crate::process::os;
use crate::session;
use crate::store::query;
use crate::store::{events, Store};

const Q_PROCESS: &str = "CREATE (:Process {id: $id, command: $command, cwd: $cwd, \
     status: 'running', pid: 0, proc_start: 0, boot_time: $boot, started_at: $now, \
     ended_at: null, exit_code: null, log_path: $log, detached: $detached, \
     archived: false, updated_at: $now})";

pub struct RunRequest {
    pub task: Option<String>,
    pub detach: bool,
    pub session: Option<String>,
    pub command: Vec<String>,
}

fn timeout() -> u64 {
    crate::commands::lock_timeout_ms()
}

/// Creates the Process node and its links, and returns the id, the owning
/// session and the log path.
fn create_node(
    store: &Store,
    request: &RunRequest,
    command: &str,
    _detached: bool,
) -> Result<(String, String, String), AppError> {
    let now = now_ms();
    let _lock = store.lock(timeout())?;
    let mut db = store.open()?;
    let snap_crate = &mut db;
    let snap = crate::model::load(&mut snap_crate.conn)?;
    let env_session = std::env::var("JALON_SESSION").ok();
    let writer = session::resolve(
        &snap,
        request.session.as_deref(),
        env_session.as_deref(),
        now,
        crate::commands::stale_minutes(),
    )?;
    if let Some(task_id) = &request.task {
        if !snap.tasks.iter().any(|t| &t.id == task_id) {
            return Err(AppError::unknown_id(task_id));
        }
    }
    let id = ids::process(&snap.all_ids());
    let log_path = store.log_path_of(&id);
    let cwd = std::env::current_dir()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_default();
    let relative_cwd = match std::path::Path::new(&cwd).strip_prefix(&store.root) {
        Ok(rel) => rel.to_string_lossy().to_string(),
        Err(_) => cwd.clone(),
    };
    let mut next_seq = snap.meta.next_seq;
    db.conn.begin()?;
    let mut p = query::params();
    query::put_str(&mut p, "id", &id);
    query::put_str(&mut p, "command", command);
    query::put_str(&mut p, "cwd", &relative_cwd);
    query::put_str(&mut p, "log", &log_path);
    query::put_int(&mut p, "boot", os::boot_time());
    query::put_int(&mut p, "now", now);
    query::put_bool(&mut p, "detached", false);
    db.conn.query_with_params(Q_PROCESS, p)?;
    events::write(
        &mut db.conn,
        &mut next_seq,
        "created",
        &id,
        &writer,
        command,
        now,
    )?;
    let mut link = query::params();
    query::put_str(&mut link, "from", &writer);
    query::put_str(&mut link, "to", &id);
    db.conn.query_with_params(
        "MATCH (a:Session {id: $from}), (b {id: $to}) CREATE (a)-[:CREATED]->(b)",
        link,
    )?;
    if let Some(task_id) = &request.task {
        let mut serve = query::params();
        query::put_str(&mut serve, "from", &id);
        query::put_str(&mut serve, "to", task_id);
        db.conn.query_with_params(
            "MATCH (a {id: $from}), (b {id: $to}) CREATE (a)-[:SERVES]->(b)",
            serve,
        )?;
    }
    db.conn.commit()?;
    Ok((id, writer, log_path))
}

fn record_start(store: &Store, id: &str, pid: i64, proc_start: i64) -> Result<(), AppError> {
    let _lock = store.lock(timeout())?;
    let mut db = store.open()?;
    let snap = crate::model::load(&mut db.conn)?;
    let mut next_seq = snap.meta.next_seq;
    db.conn.begin()?;
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_int(&mut p, "pid", pid);
    query::put_int(&mut p, "start", proc_start);
    query::put_int(&mut p, "boot", os::boot_time());
    query::put_int(&mut p, "now", now_ms());
    db.conn.query_with_params(
        "MATCH (p:Process {id: $id}) SET p.pid = $pid, p.proc_start = $start, \
         p.boot_time = $boot, p.updated_at = $now",
        p,
    )?;
    // The process status does not change here, only its recorded identity, so the
    // event is `edited` with the names of the properties (SPEC 4.6).
    events::write(
        &mut db.conn,
        &mut next_seq,
        "edited",
        id,
        "system",
        "pid, proc_start, boot_time",
        now_ms(),
    )?;
    db.conn.commit()?;
    Ok(())
}

fn record_end(
    store: &Store,
    id: &str,
    status: &str,
    exit_code: Option<i32>,
) -> Result<(), AppError> {
    let _lock = store.lock(timeout())?;
    let mut db = store.open()?;
    let snap = crate::model::load(&mut db.conn)?;
    let mut next_seq = snap.meta.next_seq;
    db.conn.begin()?;
    let now = now_ms();
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_str(&mut p, "status", status);
    query::put_int(&mut p, "now", now);
    db.conn.query_with_params(
        "MATCH (p:Process {id: $id}) SET p.status = $status, p.ended_at = $now, p.updated_at = $now",
        p,
    )?;
    if let Some(code) = exit_code {
        let mut c = query::params();
        query::put_str(&mut c, "id", id);
        query::put_int(&mut c, "code", code as i64);
        db.conn
            .query_with_params("MATCH (p:Process {id: $id}) SET p.exit_code = $code", c)?;
    }
    events::write(
        &mut db.conn,
        &mut next_seq,
        "status",
        id,
        "system",
        &format!("running -> {status}"),
        now,
    )?;
    db.conn.commit()?;
    Ok(())
}

pub fn run_cli(store_arg: Option<String>, request: RunRequest) -> Result<(), AppError> {
    if request.command.is_empty() {
        return Err(AppError::usage(
            "`run` needs a command",
            "run `jalon run -- <command> [args...]`",
        ));
    }
    let store = Store::discover(store_arg)?;
    let command = request.command.join(" ");
    if !request.detach {
        let (id, _writer, log_path) = create_node(&store, &request, &command, false)?;
        let code = match spawn_wait_record(
            &store,
            &request,
            &id,
            &log_path,
            command.as_str(),
            false,
            None,
        ) {
            Ok(code) => code,
            Err(error) => {
                // The node exists and nothing will record its end: a process
                // that never started is `lost`, not `running` forever.
                let _ = record_end(&store, &id, "lost", None);
                return Err(error);
            }
        };
        out(&format!("ok: ran {id}"));
        if code != 0 {
            crate::output::die(code);
        }
        return Ok(());
    }
    let (read_fd, write_fd) = os::pipe();
    if read_fd < 0 {
        return Err(AppError::store(
            "store_problem",
            "cannot create a pipe for the detached process",
            "retry, or run the command in the foreground",
        ));
    }
    let pid = os::fork();
    if pid < 0 {
        return Err(AppError::store(
            "store_problem",
            "cannot fork the detached supervisor",
            "retry, or run the command in the foreground",
        ));
    }
    if pid == 0 {
        os::close(read_fd);
        os::detach_from_terminal();
        os::detach_stdio();
        match create_node(&store, &request, &command, true) {
            Ok((id, _writer, log_path)) => {
                os::write_fd(write_fd, format!("{id}\n").as_bytes());
                // The pid goes down the same pipe once it is recorded, so that
                // the caller never returns before the store knows the pid
                // (otherwise an immediate `reconcile` would call the process
                // lost).
                let code = match spawn_wait_record(
                    &store,
                    &request,
                    &id,
                    &log_path,
                    command.as_str(),
                    true,
                    Some(write_fd),
                ) {
                    Ok(code) => code,
                    Err(error) => {
                        let _ = record_end(&store, &id, "lost", None);
                        os::write_fd(write_fd, format!("error:{}\n", error.message).as_bytes());
                        os::close(write_fd);
                        1
                    }
                };
                os::exit_now(code);
            }
            Err(error) => {
                os::write_fd(write_fd, format!("error:{}\n", error.message).as_bytes());
                os::close(write_fd);
                os::exit_now(1);
            }
        }
    }
    os::close(write_fd);
    let line = os::read_line(read_fd);
    if let Some(message) = line.strip_prefix("error:") {
        os::close(read_fd);
        return Err(AppError::store(
            "process_error",
            message.to_string(),
            "check the command and the project directory",
        ));
    }
    if line.is_empty() {
        os::close(read_fd);
        return Err(AppError::store(
            "process_error",
            "the detached supervisor stopped before it created the process",
            "retry, or run the command in the foreground",
        ));
    }
    let started = os::read_line(read_fd);
    os::close(read_fd);
    if let Some(message) = started.strip_prefix("error:") {
        return Err(AppError::store(
            "process_error",
            message.to_string(),
            "check the command and the project directory",
        ));
    }
    if started.is_empty() {
        return Err(AppError::store(
            "process_error",
            "the detached supervisor stopped before it started the command",
            "retry, or run the command in the foreground",
        ));
    }
    out(&format!("ok: started {line}"));
    Ok(())
}

fn spawn_wait_record(
    store: &Store,
    request: &RunRequest,
    id: &str,
    log_path: &str,
    command: &str,
    detached: bool,
    notify: Option<i32>,
) -> Result<i32, AppError> {
    let _ = command;
    let log = absolute(store, log_path);
    let cwd = store.root.clone();
    let program = request.command.first().cloned().ok_or_else(|| {
        AppError::usage(
            "`run` needs a command",
            "run `jalon run -- <command> [args...]`",
        )
    })?;
    let args = request.command[1..].to_vec();
    let mut child = os::spawn(&program, &args, &cwd, &log).map_err(process_error)?;
    let pid = child.id() as i64;
    let proc_start = os::process_info(pid)
        .map(|(s, _)| s)
        .unwrap_or_else(os::boot_time);
    record_start(store, id, pid, proc_start)?;
    if let Some(fd) = notify {
        // Only now is the pid in the store: tell the waiting caller.
        os::write_fd(fd, format!("{pid}\n").as_bytes());
        os::close(fd);
    }
    if !detached {
        os::forward_terminal_signals(pid);
    }
    let status = child.wait().map_err(process_error)?;
    let (state, code) = if let Some(signal) = status.signal() {
        ("killed", 128 + signal)
    } else {
        ("exited", status.code().unwrap_or(0))
    };
    record_end(
        store,
        id,
        state,
        if state == "exited" { Some(code) } else { None },
    )?;
    Ok(code)
}

fn absolute(store: &Store, relative: &str) -> PathBuf {
    if store.explicit {
        store.path.parent().unwrap_or(&store.root).join(relative)
    } else {
        store.root.join(relative)
    }
}

fn process_error(e: std::io::Error) -> AppError {
    AppError::store(
        "process_error",
        format!("the command could not be started: {e}"),
        "check the command and the project directory",
    )
}
