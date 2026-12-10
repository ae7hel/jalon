//! `link`, `unlink`, `archive`, `unarchive` (SPEC 4.5, 5.5, 9.8).

use crate::commands::{add_link, ensure_decision, ensure_task, session_id, Ctx};
use crate::error::AppError;
use crate::model::rules::{
    archive_refusal, cycle_error, cycle_path, is_superseded, parse_when, process_is_finished,
};
use crate::model::Snapshot;
use crate::output::ok_line;
use crate::store::query;
use crate::store::schema;

const Q_ARCHIVED: &str = "MATCH (n {id: $id}) SET n.archived = $archived, n.updated_at = $now";

pub fn link(
    ctx: &mut Ctx,
    from: &str,
    relationship: &str,
    to: &str,
    session: Option<&str>,
) -> Result<(), AppError> {
    session_id(ctx, session)?;
    let kind = relationship.to_uppercase();
    // SPEC 4.4: a file path is stored relative to the project root, with no
    // `.` or `..` segment, and a path outside the root is refused. Every
    // command that takes a path normalizes it the same way.
    let target = match kind.as_str() {
        schema::TOUCHES => crate::commands::normalize_path(&ctx.store.root, to)?,
        _ => to.to_string(),
    };
    validate_link(&ctx.snap, from, &kind, to)?;
    if kind == schema::TOUCHES {
        crate::commands::touch_file(ctx, from, &target)?;
    } else {
        add_link(ctx, from, &kind, to)?;
    }
    ctx.touch()?;
    ok_line("linked", &format!("{from} {kind} {target}"));
    Ok(())
}

// The type guards read better as two early returns than as nested matches.
#[allow(clippy::collapsible_match)]
pub fn validate_link(snap: &Snapshot, from: &str, kind: &str, to: &str) -> Result<(), AppError> {
    if kind == schema::CREATED || kind == schema::SUPERSEDES {
        return Err(AppError::refused(
            "invalid_value",
            format!("{kind} is written by other commands, not by `link`"),
            "use `jalon add`, `jalon run`, `jalon adopt` or `jalon supersede`",
        ));
    }
    if ![
        schema::DEPENDS_ON,
        schema::SUBTASK_OF,
        schema::BASED_ON,
        schema::SERVES,
        schema::TOUCHES,
    ]
    .contains(&kind)
    {
        return Err(AppError::invalid_value(format!(
            "'{kind}' is not a relationship of this store"
        )));
    }
    let from_task = snap.task(from);
    let from_decision = snap.decision(from);
    let from_process = snap.process(from);

    match kind {
        schema::DEPENDS_ON => {
            ensure_task(snap, from)?;
            ensure_task(snap, to)?;
        }
        schema::SUBTASK_OF => {
            ensure_task(snap, from)?;
            ensure_task(snap, to)?;
            if !snap.out(from, schema::SUBTASK_OF).is_empty() {
                return Err(AppError::refused(
                    "invalid_value",
                    format!("{from} already has a parent; a task has at most one"),
                    "unlink the current parent first",
                ));
            }
        }
        schema::BASED_ON => match (from_task, from_decision) {
            (None, None) => return Err(AppError::wrong_type(from, "task or decision")),
            _ => {
                ensure_decision(snap, to)?;
            }
        },
        schema::SERVES => {
            if from_process.is_none() {
                return Err(AppError::wrong_type(from, "process"));
            }
            ensure_task(snap, to)?;
            if !snap.out(from, schema::SERVES).is_empty() {
                return Err(AppError::refused(
                    "invalid_value",
                    format!("{from} already serves a task; a process serves at most one"),
                    "unlink the current task first",
                ));
            }
        }
        schema::TOUCHES => {
            if from_task.is_none() && from_decision.is_none() {
                return Err(AppError::wrong_type(from, "task or decision"));
            }
        }
        _ => {}
    }
    if [schema::DEPENDS_ON, schema::SUBTASK_OF, schema::BASED_ON].contains(&kind) {
        if let Some(path) = cycle_path(snap, from, kind, to) {
            return Err(cycle_error(&path));
        }
    }
    let _ = from_decision;
    Ok(())
}

pub fn unlink(
    ctx: &mut Ctx,
    from: &str,
    relationship: &str,
    to: &str,
    session: Option<&str>,
) -> Result<(), AppError> {
    session_id(ctx, session)?;
    let kind = relationship.to_uppercase();
    if ![
        schema::DEPENDS_ON,
        schema::SUBTASK_OF,
        schema::BASED_ON,
        schema::SERVES,
        schema::TOUCHES,
    ]
    .contains(&kind.as_str())
    {
        return Err(AppError::refused(
            "invalid_value",
            format!("{kind} cannot be removed; only DEPENDS_ON, SUBTASK_OF, BASED_ON, SERVES and TOUCHES can"),
            "CREATED and SUPERSEDES are never removed",
        ));
    }
    // SPEC 4.4 again: the stored path is the normalized one, so `unlink`
    // normalizes before it looks the edge up.
    let target = match kind.as_str() {
        schema::TOUCHES => crate::commands::normalize_path(&ctx.store.root, to)?,
        _ => to.to_string(),
    };
    if !ctx.snap.has_edge(from, &kind, &target) {
        return Err(AppError::invalid_value(format!(
            "{from} has no {kind} link to {target}"
        )));
    }
    let mut p = query::params();
    query::put_str(&mut p, "from", from);
    query::put_str(&mut p, "to", &target);
    let query = match kind.as_str() {
        schema::DEPENDS_ON => "MATCH (a {id: $from})-[r:DEPENDS_ON]->(b {id: $to}) DELETE r",
        schema::SUBTASK_OF => "MATCH (a {id: $from})-[r:SUBTASK_OF]->(b {id: $to}) DELETE r",
        schema::BASED_ON => "MATCH (a {id: $from})-[r:BASED_ON]->(b {id: $to}) DELETE r",
        schema::SERVES => "MATCH (a {id: $from})-[r:SERVES]->(b {id: $to}) DELETE r",
        _ => "MATCH (a {id: $from})-[r:TOUCHES]->(b:File {path: $to}) DELETE r",
    };
    ctx.exec(query, p)?;
    ctx.snap
        .edges
        .retain(|e| !(e.from == from && e.kind == kind && e.to == target));
    ctx.event("unlinked", from, &format!("{kind} {target}"))?;
    ctx.touch()?;
    ok_line("unlinked", &format!("{from} {kind} {target}"));
    Ok(())
}

fn archive_one(ctx: &mut Ctx, id: &str) -> Result<(), AppError> {
    if let Some(error) = archive_refusal(&ctx.snap, id) {
        return Err(error);
    }
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_bool(&mut p, "archived", true);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_ARCHIVED, p)?;
    ctx.event("archived", id, "")?;
    Ok(())
}

pub fn archive(
    ctx: &mut Ctx,
    ids: &[String],
    closed: bool,
    before: Option<&str>,
    session: Option<&str>,
) -> Result<(), AppError> {
    session_id(ctx, session)?;
    if ids.is_empty() && !closed {
        return Err(AppError::usage(
            "`archive` needs one or more ids, or --closed",
            "run `jalon archive t-4f2a` or `jalon archive --closed`",
        ));
    }
    if before.is_some() && !closed {
        return Err(AppError::usage(
            "--before only makes sense with --closed",
            "add --closed to the command",
        ));
    }
    if !ids.is_empty() && closed {
        return Err(AppError::usage(
            "give either ids or --closed, not both",
            "run one of the two forms",
        ));
    }
    let limit = match before {
        Some(value) => Some(
            parse_when(value, ctx.now)
                .ok_or_else(|| AppError::invalid_value(format!("'{value}' is not a WHEN value")))?,
        ),
        None => None,
    };
    let mut done: Vec<String> = Vec::new();
    if closed {
        let mut candidates: Vec<String> = Vec::new();
        for t in &ctx.snap.tasks {
            if crate::model::rules::task_is_closed(t) && !t.archived {
                candidates.push(t.id.clone());
            }
        }
        for d in &ctx.snap.decisions {
            if d.status == "decided" && is_superseded(&ctx.snap, &d.id) && !d.archived {
                candidates.push(d.id.clone());
            }
        }
        for p in &ctx.snap.processes {
            if process_is_finished(p) && !p.archived {
                candidates.push(p.id.clone());
            }
        }
        for id in candidates {
            if let Some(before_ms) = limit {
                let updated = ctx
                    .snap
                    .task(&id)
                    .map(|t| t.updated_at)
                    .or_else(|| ctx.snap.decision(&id).map(|d| d.updated_at))
                    .or_else(|| ctx.snap.process(&id).map(|p| p.updated_at))
                    .unwrap_or(0);
                if updated >= before_ms {
                    continue;
                }
            }
            archive_one(ctx, &id)?;
            done.push(id);
        }
    } else {
        for id in ids {
            archive_one(ctx, id)?;
            done.push(id.clone());
        }
    }
    ctx.touch()?;
    ok_line("archived", &done.join(","));
    Ok(())
}

pub fn unarchive(ctx: &mut Ctx, ids: &[String], session: Option<&str>) -> Result<(), AppError> {
    session_id(ctx, session)?;
    if ids.is_empty() {
        return Err(AppError::usage(
            "`unarchive` needs at least one id",
            "run `jalon unarchive t-4f2a`",
        ));
    }
    for id in ids {
        let known = ctx.snap.task(id).is_some()
            || ctx.snap.decision(id).is_some()
            || ctx.snap.process(id).is_some();
        if !known {
            return Err(AppError::unknown_id(id));
        }
        let mut p = query::params();
        query::put_str(&mut p, "id", id);
        query::put_bool(&mut p, "archived", false);
        query::put_int(&mut p, "now", ctx.now);
        ctx.exec(Q_ARCHIVED, p)?;
        ctx.event("unarchived", id, "")?;
    }
    ctx.touch()?;
    ok_line("unarchived", &ids.join(","));
    Ok(())
}
