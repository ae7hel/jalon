//! Dispatch of every command, and the shared context every command writes in:
//! one lock, one store, one transaction (SPEC 3.6).

pub mod decision_cmds;
pub mod link_cmds;
pub mod process_cmds;
pub mod read_cmds;
pub mod session_cmds;
pub mod store_cmds;
pub mod task_cmds;

use relate::QueryResult;

use crate::cli::{AddKind, Cli, Command};
use crate::error::AppError;
use crate::model::{self, Snapshot};
use crate::output::now_ms;
use crate::store::lock::LockGuard;
use crate::store::query::Params;
use crate::store::{events, query, schema, Db, Store};

pub struct Ctx {
    pub store: Store,
    pub db: Db,
    pub snap: Snapshot,
    pub now: i64,
    pub next_seq: i64,
    pub session: Option<String>,
    pub json: bool,
    pub stale_minutes: i64,
    pub backup_after: bool,
    _lock: LockGuard,
}

impl Ctx {
    pub fn open(store: Store) -> Result<Ctx, AppError> {
        let timeout = lock_timeout_ms();
        let guard = store.lock(timeout)?;
        let mut db = store.open()?;
        let snap = store.load(&mut db)?;
        if snap.meta.schema_version > schema::SCHEMA_VERSION {
            return Err(AppError::store(
                "schema_unsupported",
                format!(
                    "the store has schema version {}, newer than {} supported by this jalon",
                    snap.meta.schema_version,
                    schema::SCHEMA_VERSION
                ),
                "use a newer jalon to open this store",
            ));
        }
        if snap.meta.schema_version < schema::SCHEMA_VERSION {
            let mut fresh = store.open()?;
            crate::store::migrate(&store.path, &mut fresh.conn)?;
            drop(fresh);
            let mut db = store.open()?;
            let snap = store.load(&mut db)?;
            return Ok(Ctx {
                store,
                db,
                next_seq: snap.meta.next_seq,
                snap,
                now: now_ms(),
                session: None,
                json: false,
                stale_minutes: stale_minutes(),
                backup_after: false,
                _lock: guard,
            });
        }
        let next_seq = snap.meta.next_seq;
        Ok(Ctx {
            store,
            db,
            snap,
            now: now_ms(),
            next_seq,
            session: None,
            json: false,
            stale_minutes: stale_minutes(),
            backup_after: false,
            _lock: guard,
        })
    }

    pub fn begin(&mut self) -> Result<(), AppError> {
        self.db.conn.begin()?;
        Ok(())
    }

    pub fn commit(&mut self) -> Result<(), AppError> {
        self.db.conn.commit()?;
        Ok(())
    }

    pub fn exec(&mut self, cypher: &str, params: Params) -> Result<QueryResult, AppError> {
        Ok(self.db.conn.query_with_params(cypher, params)?)
    }

    pub fn event(&mut self, kind: &str, target: &str, detail: &str) -> Result<(), AppError> {
        let session = self.session.clone().unwrap_or_else(|| "system".to_string());
        self.event_as(kind, target, &session, detail)
    }

    pub fn event_as(
        &mut self,
        kind: &str,
        target: &str,
        session: &str,
        detail: &str,
    ) -> Result<(), AppError> {
        let at = self.now;
        let mut next = self.next_seq;
        events::write(
            &mut self.db.conn,
            &mut next,
            kind,
            target,
            session,
            detail,
            at,
        )?;
        self.next_seq = next;
        Ok(())
    }

    /// Refreshes `last_activity` of the session that writes.
    pub fn touch(&mut self) -> Result<(), AppError> {
        let Some(id) = self.session.clone() else {
            return Ok(());
        };
        let mut p = query::params();
        query::put_int(&mut p, "now", self.now);
        query::put_str(&mut p, "id", &id);
        self.exec("MATCH (s:Session {id: $id}) SET s.last_activity = $now", p)?;
        Ok(())
    }

    pub fn require_session(&mut self, explicit: Option<&str>) -> Result<String, AppError> {
        let env = std::env::var("JALON_SESSION").ok();
        let id = crate::session::resolve(
            &self.snap,
            explicit,
            env.as_deref(),
            self.now,
            self.stale_minutes,
        )?;
        self.session = Some(id.clone());
        Ok(id)
    }
}

/// Prints the help of the command named by the path, or the general help
/// (SPEC 9.11). `--store` and `--json` are accepted and change nothing.
fn print_help(path: &[String]) -> Result<(), AppError> {
    use clap::CommandFactory;

    let mut target = Cli::command();
    for name in path {
        target = match target.find_subcommand(name) {
            Some(sub) => sub.clone(),
            None => {
                return Err(AppError::usage(
                    format!("no command named '{}'", path.join(" ")),
                    "run `jalon help` to list every command",
                ))
            }
        };
    }
    let mut bin = "jalon".to_string();
    for name in path {
        bin.push(' ');
        bin.push_str(name);
    }
    match target.bin_name(bin).print_help() {
        Ok(()) => Ok(()),
        // `jalon help | head` closes the pipe: that is not an error (SPEC 9.1).
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(_) => Err(AppError::usage(
            "the help could not be printed",
            "retry the command",
        )),
    }
}

pub fn lock_timeout_ms() -> u64 {
    std::env::var("JALON_LOCK_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10_000)
}

pub fn stale_minutes() -> i64 {
    std::env::var("JALON_STALE_MINUTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(15)
}

pub fn dispatch(cli: Cli) -> Result<(), AppError> {
    match &cli.command {
        Command::Init { from, agent_file } => {
            let store = Store::for_init(cli.store.clone());
            let _guard = store.lock(lock_timeout_ms())?;
            let line = store.init(from.as_ref().map(std::path::Path::new))?;
            crate::output::out(&line);
            if let Some(path) = agent_file {
                crate::agent_block::install(std::path::Path::new(path))?;
            } else {
                crate::output::out(
                    "hint: run `jalon init --agent-file AGENTS.md` to install the agent rules",
                );
            }
            return Ok(());
        }
        Command::Export { file } => {
            let store = Store::discover(cli.store.clone())?;
            let _guard = store.lock(lock_timeout_ms())?;
            if !store.exists() {
                return Err(AppError::store(
                    "store_missing",
                    format!("the store {} does not exist", store.display_path()),
                    "run `jalon init` to create it",
                ));
            }
            let path = std::path::PathBuf::from(file);
            store.export(&path, now_ms())?;
            crate::output::out(&format!("ok: exported {file}"));
            return Ok(());
        }
        Command::Restore => {
            let store = Store::discover(cli.store.clone())?;
            let _guard = store.lock(lock_timeout_ms())?;
            store.restore()?;
            crate::output::out(&format!("ok: restored {}", store.display_path()));
            return Ok(());
        }
        Command::Completions { shell } => {
            let script = crate::completions::render(shell)?;
            if cli.json {
                crate::output::json_out(&serde_json::json!({
                    "shell": shell,
                    "script": script,
                }));
            } else {
                crate::output::raw(&script);
            }
            return Ok(());
        }
        Command::Update { check } => {
            return crate::update::run(*check);
        }
        Command::Help { command } => {
            return print_help(command);
        }
        Command::Run {
            task,
            detach,
            session,
            command,
        } => {
            let request = crate::process::run::RunRequest {
                task: task.clone(),
                detach: *detach,
                session: session.clone(),
                command: command.clone(),
            };
            return crate::process::run::run_cli(cli.store.clone(), request);
        }
        _ => {}
    }
    let store = Store::discover(cli.store.clone())?;
    let mut ctx = Ctx::open(store)?;
    ctx.json = cli.json;
    let write = command_writes(&cli.command);
    if write {
        ctx.begin()?;
    }
    let result = run(&mut ctx, cli.command);
    match result {
        Ok(()) => {
            if write {
                ctx.commit()?;
            }
            let backup = ctx.backup_after;
            let store = ctx.store.clone();
            if backup {
                drop(ctx);
                store.backup()?;
            }
            Ok(())
        }
        Err(mut e) => {
            if e.code == "unknown_id" {
                if let Some(subject) = e.subject.clone() {
                    let suggestions = closest_ids(&ctx.snap, &subject);
                    if !suggestions.is_empty() {
                        e.message =
                            format!("{}; closest ids: {}", e.message, suggestions.join(", "));
                    }
                }
            }
            Err(e)
        }
    }
}

/// The closest ids with their titles, for an unknown id (SPEC 9.3).
pub fn closest_ids(snap: &Snapshot, id: &str) -> Vec<String> {
    let mut scored: Vec<(usize, String)> = Vec::new();
    for candidate in snap.all_ids() {
        let distance = edit_distance(id, &candidate);
        if distance <= 3 {
            let title = snap
                .task(&candidate)
                .map(|t| t.title.clone())
                .or_else(|| snap.decision(&candidate).map(|d| d.title.clone()))
                .or_else(|| snap.process(&candidate).map(|p| p.command.clone()))
                .or_else(|| snap.session(&candidate).map(|s| s.model.clone()))
                .unwrap_or_default();
            scored.push((distance, format!("{candidate} ({title})")));
        }
    }
    scored.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(3).map(|(_, s)| s).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            current[j + 1] = (previous[j] + cost)
                .min(previous[j + 1] + 1)
                .min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

fn run(ctx: &mut Ctx, command: Command) -> Result<(), AppError> {
    match command {
        Command::Init { .. } => Ok(()),
        Command::Info => store_cmds::info(ctx),
        Command::Doctor { agent_file } => store_cmds::doctor(ctx, agent_file.as_deref()),
        Command::Export { .. } => Ok(()),
        Command::Restore => Ok(()),
        Command::Completions { .. } => Ok(()),
        Command::Update { .. } => Ok(()),
        Command::Help { .. } => Ok(()),
        Command::Start(args) => session_cmds::start(ctx, args),
        Command::Brief {
            small,
            full,
            session,
        } => session_cmds::brief(ctx, small && !full, full, session.as_deref()),
        Command::End {
            kill,
            detach,
            session,
        } => session_cmds::end(ctx, kill, detach, session.as_deref()),
        Command::Ping { session } => session_cmds::ping(ctx, session.as_deref()),
        Command::Add { kind } => match kind {
            AddKind::Task { .. } => task_cmds::add(ctx, kind),
            AddKind::Decision { .. } => decision_cmds::add(ctx, kind),
        },
        Command::Set(args) => task_cmds::set(ctx, args),
        Command::Take { id, session } => task_cmds::take(ctx, &id, session.as_deref()),
        Command::Release { id, note, session } => {
            task_cmds::release(ctx, &id, note.as_deref(), session.as_deref())
        }
        Command::Done {
            id,
            note,
            next,
            session,
        } => task_cmds::done(
            ctx,
            &id,
            note.as_deref(),
            next.as_deref(),
            session.as_deref(),
        ),
        Command::Cancel {
            id,
            reason,
            session,
        } => task_cmds::cancel(ctx, &id, reason.as_deref(), session.as_deref()),
        Command::Reopen { id, note, session } => {
            task_cmds::reopen(ctx, &id, note.as_deref(), session.as_deref())
        }
        Command::Decide {
            id,
            reason,
            session,
        } => decision_cmds::decide(ctx, &id, &reason, session.as_deref()),
        Command::Reject {
            id,
            reason,
            session,
        } => decision_cmds::reject(ctx, &id, &reason, session.as_deref()),
        Command::Supersede {
            old,
            title,
            reason,
            body,
            no_inherit,
            session,
        } => decision_cmds::supersede(
            ctx,
            &old,
            &title,
            &reason,
            body.as_deref(),
            no_inherit,
            session.as_deref(),
        ),
        Command::Link {
            from,
            relationship,
            to,
            session,
        } => link_cmds::link(ctx, &from, &relationship, &to, session.as_deref()),
        Command::Unlink {
            from,
            relationship,
            to,
            session,
        } => link_cmds::unlink(ctx, &from, &relationship, &to, session.as_deref()),
        Command::Archive {
            ids,
            closed,
            before,
            session,
        } => link_cmds::archive(ctx, &ids, closed, before.as_deref(), session.as_deref()),
        Command::Unarchive { ids, session } => link_cmds::unarchive(ctx, &ids, session.as_deref()),
        // `run` is dispatched before the context opens (SPEC 7.1: the wrapper
        // never holds the lock while its command runs).
        Command::Run { .. } => Ok(()),
        Command::Reconcile => process_cmds::reconcile(ctx),
        Command::Kill { id, session } => process_cmds::kill(ctx, &id, session.as_deref()),
        Command::Adopt { id, session } => process_cmds::adopt(ctx, &id, session.as_deref()),
        Command::Show { id } => read_cmds::show(ctx, &id),
        Command::List {
            kind,
            status,
            ready,
            blocked,
            doubtful,
            archived,
            all,
            session,
            limit,
        } => read_cmds::list(
            ctx,
            kind.as_deref(),
            status.as_deref(),
            ready,
            blocked,
            doubtful,
            archived,
            all,
            session.as_deref(),
            limit,
        ),
        Command::Impact { id } => read_cmds::impact(ctx, &id),
        Command::Log {
            limit,
            since,
            session,
            target,
            kind,
        } => read_cmds::log(
            ctx,
            limit,
            since.as_deref(),
            session.as_deref(),
            target.as_deref(),
            kind.as_deref(),
        ),
        Command::File { path, all } => read_cmds::file(ctx, &path, all),
    }
}

fn command_writes(command: &Command) -> bool {
    !matches!(
        command,
        Command::Info
            | Command::Doctor { .. }
            | Command::Export { .. }
            | Command::Restore
            | Command::Brief { .. }
            | Command::Show { .. }
            | Command::List { .. }
            | Command::Impact { .. }
            | Command::Log { .. }
            | Command::File { .. }
            | Command::Completions { .. }
            | Command::Update { .. }
    )
}

/// Splits a comma-separated id list, trimming blanks.
pub fn id_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// Free text of SPEC 4.3 carries no control character, so no value can bring an
/// escape sequence into the output (SPEC 9.1, 9.12).
pub fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

pub fn validate_title(title: &str) -> Result<String, AppError> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 120 || has_control(title) {
        return Err(AppError::invalid_value(
            "a title is one line of 1 to 120 characters, with no control character".to_string(),
        ));
    }
    Ok(title.to_string())
}

pub fn validate_body(body: &str) -> Result<(), AppError> {
    if has_control(body) {
        return Err(AppError::invalid_value(
            "a body contains no control character".to_string(),
        ));
    }
    Ok(())
}

pub fn validate_priority(priority: Option<i64>) -> Result<i64, AppError> {
    let p = priority.unwrap_or(2);
    if !(1..=3).contains(&p) {
        return Err(AppError::invalid_value(
            "the priority is 1 (high), 2 (normal) or 3 (low)".to_string(),
        ));
    }
    Ok(p)
}

pub fn session_id(ctx: &mut Ctx, explicit: Option<&str>) -> Result<String, AppError> {
    ctx.require_session(explicit)
}

pub fn ensure_task<'a>(snap: &'a Snapshot, id: &str) -> Result<&'a model::TaskRec, AppError> {
    if let Some(t) = snap.task(id) {
        return Ok(t);
    }
    if snap.decision(id).is_some() || snap.process(id).is_some() || snap.session(id).is_some() {
        return Err(AppError::wrong_type(id, "task"));
    }
    Err(AppError::unknown_id(id))
}

pub fn ensure_decision<'a>(
    snap: &'a Snapshot,
    id: &str,
) -> Result<&'a model::DecisionRec, AppError> {
    if let Some(d) = snap.decision(id) {
        return Ok(d);
    }
    if snap.task(id).is_some() || snap.process(id).is_some() || snap.session(id).is_some() {
        return Err(AppError::wrong_type(id, "decision"));
    }
    Err(AppError::unknown_id(id))
}

/// `CREATE` a node and its `CREATED` link from the session.
pub fn create_node(ctx: &mut Ctx, cypher: &str, params: Params, id: &str) -> Result<(), AppError> {
    ctx.exec(cypher, params)?;
    if let Some(session) = ctx.session.clone() {
        link_created(ctx, &session, id)?;
    }
    Ok(())
}

pub fn link_created(ctx: &mut Ctx, session: &str, id: &str) -> Result<(), AppError> {
    if ctx.snap.has_edge(session, schema::CREATED, id) {
        return Ok(());
    }
    let mut p = query::params();
    query::put_str(&mut p, "from", session);
    query::put_str(&mut p, "to", id);
    ctx.exec(
        "MATCH (a:Session {id: $from}), (b {id: $to}) CREATE (a)-[:CREATED]->(b)",
        p,
    )?;
    ctx.snap.edges.push(model::Edge {
        from: session.to_string(),
        kind: schema::CREATED.to_string(),
        to: id.to_string(),
    });
    Ok(())
}

/// Adds one relationship with its `linked` event, or does nothing when it exists.
pub fn add_link(ctx: &mut Ctx, from: &str, kind: &str, to: &str) -> Result<(), AppError> {
    if ctx.snap.has_edge(from, kind, to) {
        return Ok(());
    }
    let mut p = query::params();
    query::put_str(&mut p, "from", from);
    query::put_str(&mut p, "to", to);
    let query = match kind {
        schema::DEPENDS_ON => "MATCH (a {id: $from}), (b {id: $to}) CREATE (a)-[:DEPENDS_ON]->(b)",
        schema::SUBTASK_OF => "MATCH (a {id: $from}), (b {id: $to}) CREATE (a)-[:SUBTASK_OF]->(b)",
        schema::BASED_ON => "MATCH (a {id: $from}), (b {id: $to}) CREATE (a)-[:BASED_ON]->(b)",
        schema::SUPERSEDES => "MATCH (a {id: $from}), (b {id: $to}) CREATE (a)-[:SUPERSEDES]->(b)",
        schema::SERVES => "MATCH (a {id: $from}), (b {id: $to}) CREATE (a)-[:SERVES]->(b)",
        _ => {
            return Err(AppError::refused(
                "invalid_value",
                format!("{kind} is not a relationship that can be added by hand"),
                "use one of DEPENDS_ON, SUBTASK_OF, BASED_ON, SERVES or TOUCHES",
            ))
        }
    };
    ctx.exec(query, p)?;
    ctx.event("linked", from, &format!("{kind} {to}"))?;
    ctx.snap.edges.push(model::Edge {
        from: from.to_string(),
        kind: kind.to_string(),
        to: to.to_string(),
    });
    Ok(())
}

/// Normalizes the comma-separated paths of `--files` (SPEC 4.4): relative to
/// the project root, forward slashes, no `.` or `..`, inside the root.
pub fn normalize_paths(root: &std::path::Path, value: &str) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        out.push(crate::commands::normalize_path(root, part)?);
    }
    Ok(out)
}

pub fn normalize_path(root: &std::path::Path, input: &str) -> Result<String, AppError> {
    let cwd =
        std::env::current_dir().map_err(|_| AppError::invalid_value("no current directory"))?;
    let raw = std::path::PathBuf::from(input);
    let absolute = if raw.is_absolute() {
        raw
    } else {
        cwd.join(raw)
    };
    let mut parts: Vec<String> = Vec::new();
    for component in absolute.components() {
        use std::path::Component::*;
        match component {
            RootDir | Prefix(_) => parts.clear(),
            CurDir => {}
            ParentDir => {
                if parts.pop().is_none() {
                    return Err(outside_root(input));
                }
            }
            Normal(part) => parts.push(part.to_string_lossy().to_string()),
        }
    }
    let root_abs = if root.is_absolute() {
        root.to_path_buf()
    } else {
        cwd.join(root)
    };
    let root_parts: Vec<String> = root_abs
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(p) => Some(p.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if parts.len() < root_parts.len() {
        return Err(outside_root(input));
    }
    for (a, b) in root_parts.iter().zip(parts.iter()) {
        if a != b {
            return Err(outside_root(input));
        }
    }
    let relative: Vec<String> = parts[root_parts.len()..].to_vec();
    if relative.is_empty() {
        return Err(AppError::invalid_value(
            "a file path cannot be the project root itself".to_string(),
        ));
    }
    Ok(relative.join("/"))
}

fn outside_root(input: &str) -> AppError {
    AppError::refused(
        "outside_root",
        format!("'{input}' is outside the project root"),
        "record only files of this project",
    )
}

pub fn touch_file(ctx: &mut Ctx, from: &str, path: &str) -> Result<(), AppError> {
    let mut p = query::params();
    query::put_str(&mut p, "path", path);
    ctx.exec("MERGE (f:File {path: $path})", p)?;
    if !ctx.snap.files.iter().any(|f| f == path) {
        ctx.snap.files.push(path.to_string());
    }
    if ctx.snap.has_edge(from, schema::TOUCHES, path) {
        return Ok(());
    }
    let mut p = query::params();
    query::put_str(&mut p, "from", from);
    query::put_str(&mut p, "path", path);
    ctx.exec(
        "MATCH (a {id: $from}), (f:File {path: $path}) CREATE (a)-[:TOUCHES]->(f)",
        p,
    )?;
    ctx.event("linked", from, &format!("TOUCHES {path}"))?;
    ctx.snap.edges.push(model::Edge {
        from: from.to_string(),
        kind: schema::TOUCHES.to_string(),
        to: path.to_string(),
    });
    Ok(())
}
