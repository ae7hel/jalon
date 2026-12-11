//! The brief of SPEC 8: the resume sheet, its sections, caps, ordering,
//! markers, text format and JSON format.

use crate::model::rules::{
    cancelled_dependency, decision_state, is_blocked, is_doubtful, is_interrupted, is_ready,
    sort_ready, task_is_open, unblock_count,
};
use crate::model::{DecisionRec, ProcessRec, SessionRec, Snapshot, TaskRec};
use crate::output::{self, age, brief_line, clock};
use crate::store::Store;

#[derive(Debug, Clone, Copy)]
pub struct Caps {
    pub process: usize,
    pub doing: usize,
    pub ready: usize,
    pub blocked: usize,
    pub decided: usize,
    pub open: usize,
    pub rejected: usize,
    pub files: usize,
}

pub const SMALL: Caps = Caps {
    process: 5,
    doing: 3,
    ready: 5,
    blocked: 3,
    decided: 8,
    open: 3,
    rejected: 3,
    files: 5,
};

pub const FULL: Caps = Caps {
    process: 15,
    doing: 10,
    ready: 15,
    blocked: 10,
    decided: 25,
    open: 10,
    rejected: 10,
    files: 15,
};

pub struct Brief {
    pub previous: Option<(SessionRec, &'static str)>,
    pub processes: Vec<(String, ProcessRec, Option<String>)>,
    pub doing: Vec<(TaskRec, Option<String>, Option<String>)>,
    pub ready: Vec<(TaskRec, usize, Option<String>, Option<String>)>,
    pub blocked: Vec<(TaskRec, Vec<String>, Option<String>)>,
    pub decided: Vec<(DecisionRec, Option<String>)>,
    pub open: Vec<(DecisionRec, Option<String>)>,
    pub rejected: Vec<(DecisionRec, Option<String>)>,
    pub files: Vec<String>,
}

fn owning_session(snap: &Snapshot, process_id: &str) -> Option<String> {
    let mut best: Option<&SessionRec> = None;
    for id in snap.sources(process_id, crate::store::schema::CREATED) {
        if let Some(s) = snap.session(&id) {
            if best.map(|b| s.started_at > b.started_at).unwrap_or(true) {
                best = Some(s);
            }
        }
    }
    best.map(|s| s.id.clone())
}

pub fn build(
    snap: &Snapshot,
    store: &Store,
    now: i64,
    stale_minutes: i64,
    current: Option<&SessionRec>,
) -> Brief {
    let _ = store;
    let previous = crate::session::previous(snap, current).map(|s| {
        (
            s.clone(),
            crate::output::session_state(s, now, stale_minutes),
        )
    });

    let mut orphans: Vec<ProcessRec> = Vec::new();
    let mut lost: Vec<ProcessRec> = Vec::new();
    let mut running: Vec<ProcessRec> = Vec::new();
    for p in &snap.processes {
        if p.archived {
            continue;
        }
        if p.status == "running" {
            let owner = owning_session(snap, &p.id);
            let owner_interrupted = owner
                .as_deref()
                .and_then(|id| snap.session(id))
                .map(|s| is_interrupted(s, now, stale_minutes))
                .unwrap_or(false);
            if owner_interrupted && !p.detached {
                orphans.push(p.clone());
            } else {
                running.push(p.clone());
            }
        } else if p.status == "lost" && now - p.updated_at <= 86_400_000 {
            lost.push(p.clone());
        }
    }
    for group in [&mut orphans, &mut lost, &mut running] {
        group.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    }
    let owner_of = |p: &ProcessRec| owning_session(snap, &p.id);
    let mut processes: Vec<(String, ProcessRec, Option<String>)> = Vec::new();
    processes.extend(orphans.into_iter().map(|p| {
        let o = owner_of(&p);
        ("orphan".to_string(), p, o)
    }));
    processes.extend(lost.into_iter().map(|p| {
        let o = owner_of(&p);
        ("lost".to_string(), p, o)
    }));
    processes.extend(running.into_iter().map(|p| {
        let o = owner_of(&p);
        ("running".to_string(), p, o)
    }));

    let mut doing: Vec<TaskRec> = snap
        .tasks
        .iter()
        .filter(|t| !t.archived && t.status == "in_progress")
        .cloned()
        .collect();
    doing.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then(a.created_at.cmp(&b.created_at))
            .then(a.id.cmp(&b.id))
    });
    let doing: Vec<(TaskRec, Option<String>, Option<String>)> = doing
        .into_iter()
        .map(|t| {
            let mark = if is_doubtful(snap, &t.id) {
                crate::model::rules::doubtful_on(snap, &t.id)
            } else {
                None
            };
            let cancelled = cancelled_dependency(snap, &t);
            (t, mark, cancelled)
        })
        .collect();

    let mut ready: Vec<TaskRec> = snap
        .tasks
        .iter()
        .filter(|t| is_ready(snap, t))
        .cloned()
        .collect();
    sort_ready(snap, &mut ready);
    let ready: Vec<(TaskRec, usize, Option<String>, Option<String>)> = ready
        .into_iter()
        .map(|t| {
            let count = unblock_count(snap, &t.id);
            let mark = if is_doubtful(snap, &t.id) {
                crate::model::rules::doubtful_on(snap, &t.id)
            } else {
                None
            };
            let cancelled = cancelled_dependency(snap, &t);
            (t, count, mark, cancelled)
        })
        .collect();

    let mut blocked: Vec<TaskRec> = snap
        .tasks
        .iter()
        .filter(|t| !t.archived && is_blocked(snap, t))
        .cloned()
        .collect();
    blocked.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then(a.created_at.cmp(&b.created_at))
            .then(a.id.cmp(&b.id))
    });
    let blocked: Vec<(TaskRec, Vec<String>, Option<String>)> = blocked
        .into_iter()
        .map(|t| {
            let waits: Vec<String> = snap
                .out(&t.id, crate::store::schema::DEPENDS_ON)
                .into_iter()
                .filter(|d| {
                    snap.task(d)
                        .map(|x| !crate::model::rules::task_is_closed(x))
                        .unwrap_or(true)
                })
                .collect();
            let cancelled = cancelled_dependency(snap, &t);
            (t, waits, cancelled)
        })
        .collect();

    let decision_mark = |d: &DecisionRec| {
        if is_doubtful(snap, &d.id) {
            crate::model::rules::doubtful_on(snap, &d.id)
        } else {
            None
        }
    };
    let mut decided: Vec<DecisionRec> = snap
        .decisions
        .iter()
        .filter(|d| {
            !d.archived && d.status == "decided" && !crate::model::rules::is_superseded(snap, &d.id)
        })
        .cloned()
        .collect();
    decided.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    let decided: Vec<(DecisionRec, Option<String>)> = decided
        .into_iter()
        .map(|d| {
            let m = decision_mark(&d);
            (d, m)
        })
        .collect();

    let mut open: Vec<DecisionRec> = snap
        .decisions
        .iter()
        .filter(|d| !d.archived && d.status == "open")
        .cloned()
        .collect();
    open.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    let open: Vec<(DecisionRec, Option<String>)> = open
        .into_iter()
        .map(|d| {
            let m = decision_mark(&d);
            (d, m)
        })
        .collect();

    let mut rejected: Vec<DecisionRec> = snap
        .decisions
        .iter()
        .filter(|d| !d.archived && d.status == "rejected")
        .cloned()
        .collect();
    rejected.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.id.cmp(&a.id)));
    let rejected: Vec<(DecisionRec, Option<String>)> = rejected
        .into_iter()
        .map(|d| {
            let m = decision_mark(&d);
            (d, m)
        })
        .collect();

    let doing_ids: Vec<String> = doing.iter().map(|(t, _, _)| t.id.clone()).collect();
    let mut files: Vec<String> = Vec::new();
    for id in doing_ids {
        for path in snap.out(&id, crate::store::schema::TOUCHES) {
            if !files.contains(&path) {
                files.push(path);
            }
        }
    }
    files.sort();

    Brief {
        previous,
        processes,
        doing,
        ready,
        blocked,
        decided,
        open,
        rejected,
        files,
    }
}

fn marker(mark: &Option<String>) -> String {
    match mark {
        Some(id) => format!(" {}", output::marker(&format!("[doubtful: rests on {id}]"))),
        None => String::new(),
    }
}

fn dep_marker(dep: &Option<String>) -> String {
    match dep {
        Some(id) => format!(" {}", output::marker(&format!("[dep cancelled {id}]"))),
        None => String::new(),
    }
}

/// A task line carries one marker: doubtful wins over a cancelled dependency.
fn task_marker(mark: &Option<String>, dep: &Option<String>) -> String {
    if mark.is_some() {
        marker(mark)
    } else {
        dep_marker(dep)
    }
}

fn process_line(state: &str, p: &ProcessRec, owner: &Option<String>) -> String {
    match state {
        "orphan" => {
            let stats = crate::process::os::stats(p.pid, p.proc_start, p.boot_time);
            let mut figures = String::new();
            if let Some(rss) = stats.rss_mb {
                figures.push_str(&format!(" {rss} MB"));
            }
            if let Some(cpu) = stats.cpu_seconds {
                figures.push_str(&format!(" {cpu} s CPU"));
            }
            format!(
                "{} {} pid {} \"{}\"{} -> jalon kill {} | jalon adopt {}",
                output::id(&p.id),
                output::process_state("ORPHAN"),
                p.pid,
                p.command,
                figures,
                p.id,
                p.id
            )
        }
        "lost" => format!(
            "{} {} pid {} \"{}\" no exit record",
            output::id(&p.id),
            output::process_state("LOST"),
            p.pid,
            p.command
        ),
        _ => format!(
            "{} running pid {} \"{}\" session {}",
            output::id(&p.id),
            p.pid,
            p.command,
            output::id(&owner.clone().unwrap_or_default())
        ),
    }
}

pub struct Rendered {
    pub lines: Vec<String>,
    pub more: Vec<(String, usize)>,
}

pub fn render_text(brief: &Brief, caps: Caps) -> Rendered {
    let mut lines: Vec<String> = Vec::new();
    let mut more: Vec<(String, usize)> = Vec::new();

    match &brief.previous {
        Some((s, state)) => lines.push(brief_line(
            "SESSION",
            &format!(
                "previous {} {} {}/{}, last active {} ({})",
                output::id(&s.id),
                state,
                s.model,
                s.agent,
                clock(s.last_activity),
                output::age_text(&age(s.last_activity, crate::output::now_ms()))
            ),
        )),
        None => lines.push(brief_line("SESSION", "previous none")),
    }

    let shown = brief.processes.len().min(caps.process);
    for (state, p, owner) in brief.processes.iter().take(shown) {
        lines.push(brief_line("PROCESS", &process_line(state, p, owner)));
    }
    if brief.processes.len() > shown {
        more.push(("PROCESS".to_string(), brief.processes.len() - shown));
        lines.push(format!(
            "+{} more PROCESS: jalon list --type process",
            brief.processes.len() - shown
        ));
    }

    let shown = brief.doing.len().min(caps.doing);
    for (t, mark, dep) in brief.doing.iter().take(shown) {
        let note = if t.progress_note.is_empty() {
            String::new()
        } else {
            format!(" | note: {}", t.progress_note)
        };
        lines.push(brief_line(
            "DOING",
            &format!(
                "{} {} {}{}{}",
                output::id(&t.id),
                output::priority(t.priority),
                t.title,
                note,
                task_marker(mark, dep)
            ),
        ));
    }
    if brief.doing.len() > shown {
        more.push(("DOING".to_string(), brief.doing.len() - shown));
        lines.push(format!(
            "+{} more DOING: jalon list --status in_progress",
            brief.doing.len() - shown
        ));
    }

    let shown = brief.ready.len().min(caps.ready);
    for (t, count, mark, dep) in brief.ready.iter().take(shown) {
        let unblocks = if *count > 0 {
            format!(" {}", output::unblocks(*count))
        } else {
            String::new()
        };
        lines.push(brief_line(
            "READY",
            &format!(
                "{} {} {}{}{}",
                output::id(&t.id),
                output::priority(t.priority),
                t.title,
                unblocks,
                task_marker(mark, dep)
            ),
        ));
    }
    if brief.ready.len() > shown {
        more.push(("READY".to_string(), brief.ready.len() - shown));
        lines.push(format!(
            "+{} more READY: jalon list --ready",
            brief.ready.len() - shown
        ));
    }

    let shown = brief.blocked.len().min(caps.blocked);
    for (t, waits, dep) in brief.blocked.iter().take(shown) {
        lines.push(brief_line(
            "BLOCKED",
            &format!(
                "{} {} {} | waits for {}{}",
                output::id(&t.id),
                output::priority(t.priority),
                t.title,
                waits
                    .iter()
                    .map(|wait| output::id(wait))
                    .collect::<Vec<_>>()
                    .join(", "),
                dep_marker(dep)
            ),
        ));
    }
    if brief.blocked.len() > shown {
        more.push(("BLOCKED".to_string(), brief.blocked.len() - shown));
        lines.push(format!(
            "+{} more BLOCKED: jalon list --blocked",
            brief.blocked.len() - shown
        ));
    }

    let shown = brief.decided.len().min(caps.decided);
    for (d, mark) in brief.decided.iter().take(shown) {
        let reason = if d.reason.is_empty() {
            String::new()
        } else {
            format!(" | reason: {}", d.reason)
        };
        lines.push(brief_line(
            "DECIDED",
            &format!(
                "{} {}{}{}",
                output::id(&d.id),
                d.title,
                reason,
                marker(mark)
            ),
        ));
    }
    if brief.decided.len() > shown {
        more.push(("DECIDED".to_string(), brief.decided.len() - shown));
        lines.push(format!(
            "+{} more DECIDED: jalon list --type decision --status decided",
            brief.decided.len() - shown
        ));
    }

    let shown = brief.open.len().min(caps.open);
    for (d, mark) in brief.open.iter().take(shown) {
        lines.push(brief_line(
            "OPEN",
            &format!("{} {}{}", output::id(&d.id), d.title, marker(mark)),
        ));
    }
    if brief.open.len() > shown {
        more.push(("OPEN".to_string(), brief.open.len() - shown));
        lines.push(format!(
            "+{} more OPEN: jalon list --type decision --status open",
            brief.open.len() - shown
        ));
    }

    let shown = brief.rejected.len().min(caps.rejected);
    for (d, mark) in brief.rejected.iter().take(shown) {
        let reason = if d.reason.is_empty() {
            String::new()
        } else {
            format!(" | reason: {}", d.reason)
        };
        lines.push(brief_line(
            "REJECTED",
            &format!(
                "{} {}{}{}",
                output::id(&d.id),
                d.title,
                reason,
                marker(mark)
            ),
        ));
    }
    if brief.rejected.len() > shown {
        more.push(("REJECTED".to_string(), brief.rejected.len() - shown));
        lines.push(format!(
            "+{} more REJECTED: jalon list --type decision --status rejected",
            brief.rejected.len() - shown
        ));
    }

    if !brief.files.is_empty() {
        let shown = brief.files.len().min(caps.files);
        let mut content = brief
            .files
            .iter()
            .take(shown)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if brief.files.len() > shown {
            content.push_str(&format!(" +{} more", brief.files.len() - shown));
        }
        lines.push(brief_line("FILES", &content));
    }

    Rendered { lines, more }
}

pub fn render_json(brief: &Brief, caps: Caps, session: Option<&SessionRec>) -> serde_json::Value {
    let _ = caps;
    let processes: Vec<serde_json::Value> = brief
        .processes
        .iter()
        .map(|(state, p, owner)| {
            let stats = crate::process::os::stats(p.pid, p.proc_start, p.boot_time);
            serde_json::json!({
                "id": p.id,
                "state": state,
                "pid": p.pid,
                "command": p.command,
                "rss_mb": stats.rss_mb,
                "cpu_seconds": stats.cpu_seconds,
                "session": owner,
            })
        })
        .collect();
    let doing: Vec<serde_json::Value> = brief
        .doing
        .iter()
        .map(|(t, mark, _dep)| {
            serde_json::json!({
                "id": t.id, "priority": t.priority, "title": t.title,
                "progress_note": t.progress_note, "doubtful": mark,
            })
        })
        .collect();
    let ready: Vec<serde_json::Value> = brief
        .ready
        .iter()
        .map(|(t, count, mark, _dep)| {
            serde_json::json!({
                "id": t.id, "priority": t.priority, "title": t.title,
                "unblocks": count, "doubtful": mark,
            })
        })
        .collect();
    let blocked: Vec<serde_json::Value> = brief
        .blocked
        .iter()
        .map(|(t, waits, _dep)| {
            serde_json::json!({
                "id": t.id, "priority": t.priority, "title": t.title, "waits_for": waits,
            })
        })
        .collect();
    let decided: Vec<serde_json::Value> = brief
        .decided
        .iter()
        .map(|(d, mark)| decision_json(d, mark))
        .collect();
    let open: Vec<serde_json::Value> = brief
        .open
        .iter()
        .map(|(d, mark)| decision_json(d, mark))
        .collect();
    let rejected: Vec<serde_json::Value> = brief
        .rejected
        .iter()
        .map(|(d, mark)| decision_json(d, mark))
        .collect();

    let previous = brief.previous.as_ref().map(|(s, state)| {
        serde_json::json!({
            "id": s.id, "status": state.to_lowercase(), "model": s.model,
            "agent": s.agent, "last_activity": s.last_activity,
        })
    });
    let session_value =
        session.map(|s| serde_json::json!({"id": s.id, "model": s.model, "agent": s.agent}));
    let mut object = serde_json::Map::new();
    if let Some(s) = session_value {
        object.insert("session".to_string(), s);
    }
    object.insert(
        "previous_session".to_string(),
        previous.unwrap_or(serde_json::Value::Null),
    );
    object.insert("processes".to_string(), serde_json::Value::Array(processes));
    object.insert("doing".to_string(), serde_json::Value::Array(doing));
    object.insert("ready".to_string(), serde_json::Value::Array(ready));
    object.insert("blocked".to_string(), serde_json::Value::Array(blocked));
    object.insert("decided".to_string(), serde_json::Value::Array(decided));
    object.insert("open".to_string(), serde_json::Value::Array(open));
    object.insert("rejected".to_string(), serde_json::Value::Array(rejected));
    object.insert(
        "files".to_string(),
        serde_json::Value::Array(brief.files.iter().map(|p| serde_json::json!(p)).collect()),
    );
    serde_json::Value::Object(object)
}

fn decision_json(d: &DecisionRec, mark: &Option<String>) -> serde_json::Value {
    serde_json::json!({
        "id": d.id, "title": d.title, "reason": d.reason, "doubtful": mark,
    })
}

pub fn count_open_tasks(snap: &Snapshot) -> usize {
    snap.tasks.iter().filter(|t| task_is_open(t)).count()
}

pub fn decision_word(snap: &Snapshot, d: &DecisionRec) -> String {
    decision_state(snap, d)
}
