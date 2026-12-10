//! Rust types for the nodes of SPEC 4, and the in-memory snapshot of the
//! graph that every command reads before it validates anything.

pub mod ids;
pub mod rules;

use relate::Connection;

use crate::error::AppError;
use crate::store::query::{boolean, int, opt_int, text};

#[derive(Debug, Clone)]
pub struct TaskRec {
    pub id: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub priority: i64,
    pub progress_note: String,
    pub claimed_by: String,
    pub archived: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct DecisionRec {
    pub id: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub reason: String,
    pub archived: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct ProcessRec {
    pub id: String,
    pub command: String,
    pub cwd: String,
    pub status: String,
    pub pid: i64,
    pub proc_start: i64,
    pub boot_time: i64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub exit_code: Option<i64>,
    pub log_path: String,
    pub detached: bool,
    pub archived: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct SessionRec {
    pub id: String,
    pub model: String,
    pub agent: String,
    pub status: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub last_activity: i64,
}

#[derive(Debug, Clone)]
pub struct Edge {
    pub from: String,
    pub kind: String,
    pub to: String,
}

#[derive(Debug, Clone)]
pub struct EventRec {
    pub seq: i64,
    pub at: i64,
    pub kind: String,
    pub target: String,
    pub session: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct Meta {
    pub schema_version: i64,
    pub project_id: String,
    pub created_at: i64,
    pub next_seq: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub tasks: Vec<TaskRec>,
    pub decisions: Vec<DecisionRec>,
    pub processes: Vec<ProcessRec>,
    pub sessions: Vec<SessionRec>,
    pub files: Vec<String>,
    pub edges: Vec<Edge>,
    pub meta: Meta,
    pub events: Vec<EventRec>,
}

impl Default for Meta {
    fn default() -> Self {
        Meta {
            schema_version: 0,
            project_id: String::new(),
            created_at: 0,
            next_seq: 1,
        }
    }
}

impl Snapshot {
    pub fn task(&self, id: &str) -> Option<&TaskRec> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn decision(&self, id: &str) -> Option<&DecisionRec> {
        self.decisions.iter().find(|d| d.id == id)
    }

    pub fn process(&self, id: &str) -> Option<&ProcessRec> {
        self.processes.iter().find(|p| p.id == id)
    }

    pub fn session(&self, id: &str) -> Option<&SessionRec> {
        self.sessions.iter().find(|s| s.id == id)
    }

    /// Targets of the outgoing edges of `from` whose type is `kind`.
    pub fn out(&self, from: &str, kind: &str) -> Vec<String> {
        self.edges
            .iter()
            .filter(|e| e.from == from && e.kind == kind)
            .map(|e| e.to.clone())
            .collect()
    }

    /// Sources of the incoming edges of `to` whose type is `kind`.
    pub fn sources(&self, to: &str, kind: &str) -> Vec<String> {
        self.edges
            .iter()
            .filter(|e| e.to == to && e.kind == kind)
            .map(|e| e.from.clone())
            .collect()
    }

    pub fn has_edge(&self, from: &str, kind: &str, to: &str) -> bool {
        self.edges
            .iter()
            .any(|e| e.from == from && e.kind == kind && e.to == to)
    }

    pub fn all_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        ids.extend(self.tasks.iter().map(|t| t.id.clone()));
        ids.extend(self.decisions.iter().map(|d| d.id.clone()));
        ids.extend(self.processes.iter().map(|p| p.id.clone()));
        ids.extend(self.sessions.iter().map(|s| s.id.clone()));
        ids
    }
}

fn row_task(r: &[relate::Value]) -> TaskRec {
    TaskRec {
        id: text(&r[0]),
        title: text(&r[1]),
        body: text(&r[2]),
        status: text(&r[3]),
        priority: int(&r[4]),
        progress_note: text(&r[5]),
        claimed_by: text(&r[6]),
        archived: boolean(&r[7]),
        created_at: int(&r[8]),
        updated_at: int(&r[9]),
    }
}

fn row_decision(r: &[relate::Value]) -> DecisionRec {
    DecisionRec {
        id: text(&r[0]),
        title: text(&r[1]),
        body: text(&r[2]),
        status: text(&r[3]),
        reason: text(&r[4]),
        archived: boolean(&r[5]),
        created_at: int(&r[6]),
        updated_at: int(&r[7]),
    }
}

fn row_process(r: &[relate::Value]) -> ProcessRec {
    ProcessRec {
        id: text(&r[0]),
        command: text(&r[1]),
        cwd: text(&r[2]),
        status: text(&r[3]),
        pid: int(&r[4]),
        proc_start: int(&r[5]),
        boot_time: int(&r[6]),
        started_at: int(&r[7]),
        ended_at: opt_int(&r[8]),
        exit_code: opt_int(&r[9]),
        log_path: text(&r[10]),
        detached: boolean(&r[11]),
        archived: boolean(&r[12]),
        updated_at: int(&r[13]),
    }
}

fn row_session(r: &[relate::Value]) -> SessionRec {
    SessionRec {
        id: text(&r[0]),
        model: text(&r[1]),
        agent: text(&r[2]),
        status: text(&r[3]),
        started_at: int(&r[4]),
        ended_at: opt_int(&r[5]),
        last_activity: int(&r[6]),
    }
}

const Q_TASKS: &str = "MATCH (t:Task) RETURN t.id, t.title, t.body, t.status, t.priority, \
     t.progress_note, t.claimed_by, t.archived, t.created_at, t.updated_at";
const Q_DECISIONS: &str = "MATCH (d:Decision) RETURN d.id, d.title, d.body, d.status, d.reason, \
     d.archived, d.created_at, d.updated_at";
const Q_PROCESSES: &str = "MATCH (p:Process) RETURN p.id, p.command, p.cwd, p.status, p.pid, \
     p.proc_start, p.boot_time, p.started_at, p.ended_at, p.exit_code, p.log_path, p.detached, \
     p.archived, p.updated_at";
const Q_SESSIONS: &str = "MATCH (s:Session) RETURN s.id, s.model, s.agent, s.status, \
     s.started_at, s.ended_at, s.last_activity";
const Q_FILES: &str = "MATCH (f:File) RETURN f.path";
const Q_META: &str =
    "MATCH (m:Meta) RETURN m.schema_version, m.project_id, m.created_at, m.next_seq";
// `File` nodes have a `path`, not an `id`: the first query must skip them,
// or every touched file also produced an edge with an empty target.
const Q_EDGE_NODES: &str = "MATCH (a)-[r]->(b) WHERE b.id IS NOT NULL RETURN a.id, type(r), b.id";
const Q_EDGE_TO_FILE: &str = "MATCH (a)-[r]->(b:File) RETURN a.id, type(r), b.path";
const Q_EVENTS: &str = "MATCH (e:Event) RETURN e.seq, e.at, e.kind, e.target, e.session, e.detail";

/// Loads the events, newest first. Only the commands that read the log need
/// them: the brief never touches the event log (SPEC 8.1 caps, SPEC 9.10).
pub fn load_events(conn: &mut Connection) -> Result<Vec<EventRec>, AppError> {
    let mut events = Vec::new();
    for row in conn.query(Q_EVENTS)?.rows {
        events.push(EventRec {
            seq: int(&row[0]),
            at: int(&row[1]),
            kind: text(&row[2]),
            target: text(&row[3]),
            session: text(&row[4]),
            detail: text(&row[5]),
        });
    }
    events.sort_by_key(|e| std::cmp::Reverse(e.seq));
    Ok(events)
}

pub fn load(conn: &mut Connection) -> Result<Snapshot, AppError> {
    let mut snap = Snapshot::default();
    for row in conn.query(Q_TASKS)?.rows {
        snap.tasks.push(row_task(&row));
    }
    for row in conn.query(Q_DECISIONS)?.rows {
        snap.decisions.push(row_decision(&row));
    }
    for row in conn.query(Q_PROCESSES)?.rows {
        snap.processes.push(row_process(&row));
    }
    for row in conn.query(Q_SESSIONS)?.rows {
        snap.sessions.push(row_session(&row));
    }
    for row in conn.query(Q_FILES)?.rows {
        snap.files.push(text(&row[0]));
    }
    for row in conn.query(Q_META)?.rows {
        snap.meta = Meta {
            schema_version: int(&row[0]),
            project_id: text(&row[1]),
            created_at: int(&row[2]),
            next_seq: int(&row[3]),
        };
    }
    for row in conn.query(Q_EDGE_NODES)?.rows {
        snap.edges.push(Edge {
            from: text(&row[0]),
            kind: text(&row[1]),
            to: text(&row[2]),
        });
    }
    for row in conn.query(Q_EDGE_TO_FILE)?.rows {
        snap.edges.push(Edge {
            from: text(&row[0]),
            kind: text(&row[1]),
            to: text(&row[2]),
        });
    }
    Ok(snap)
}
