//! `show`, `list`, `impact`, `log`, `file` (SPEC 5.6, 9.10).

use crate::commands::{normalize_path, Ctx};
use crate::error::AppError;
use crate::model::rules::{
    based_on_dependents, decision_state, dependents, doubtful_on, is_blocked, is_doubtful,
    is_ready, is_superseded, parse_when, sort_ready, task_state,
};
use crate::model::{self, DecisionRec, EventRec, ProcessRec, TaskRec};
use crate::output::{self, age, clock, date};
use crate::store::schema;

pub fn show(ctx: &mut Ctx, id: &str) -> Result<(), AppError> {
    let events = model::load_events(&mut ctx.db.conn)?;
    let events: Vec<&EventRec> = events.iter().filter(|e| e.target == id).take(10).collect();

    if let Some(t) = ctx.snap.task(id).cloned() {
        let state = task_state(&ctx.snap, &t);
        let doubtful = doubtful_on(&ctx.snap, id);
        let mut rels: Vec<serde_json::Value> = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        for (kind, target) in outgoing(&ctx.snap, id) {
            lines.push(format!(
                "{kind} -> {}{}",
                output::id(&target),
                title_of(&ctx.snap, &target)
            ));
            rels.push(serde_json::json!({"direction": "out", "type": kind, "node": target}));
        }
        for (kind, source) in incoming(&ctx.snap, id) {
            lines.push(format!(
                "<- {kind} {}{}",
                output::id(&source),
                title_of(&ctx.snap, &source)
            ));
            rels.push(serde_json::json!({"direction": "in", "type": kind, "node": source}));
        }
        if ctx.json {
            let event_values: Vec<serde_json::Value> = events
                .iter()
                .map(|e| {
                    serde_json::json!({
                        "seq": e.seq, "at": e.at, "kind": e.kind, "session": e.session,
                        "target": e.target, "detail": e.detail,
                    })
                })
                .collect();
            output::json_out(&serde_json::json!({
                "id": t.id, "type": "task", "title": t.title, "body": t.body,
                "status": t.status, "priority": t.priority,
                "progress_note": t.progress_note, "claimed_by": t.claimed_by,
                "archived": t.archived, "created_at": t.created_at, "updated_at": t.updated_at,
                "state": state, "doubtful": doubtful,
                "relationships": rels, "events": event_values,
            }));
            return Ok(());
        }
        output::out(&format!("id        {}", output::id(&t.id)));
        output::out("type      task");
        output::out(&format!("title     {}", t.title));
        if !t.body.is_empty() {
            output::out(&format!("body      {}", t.body));
        }
        output::out(&format!("status    {}", t.status));
        output::out(&format!("state     {state}"));
        output::out(&format!("priority  {}", t.priority));
        if !t.progress_note.is_empty() {
            output::out(&format!("note      {}", t.progress_note));
        }
        if !t.claimed_by.is_empty() {
            output::out(&format!("claimed   {}", output::id(&t.claimed_by)));
        }
        if t.archived {
            output::out("archived  yes");
        }
        if let Some(d) = doubtful {
            output::out(&format!("doubtful  rests on {}", output::id(&d)));
        }
        output::out(&format!(
            "created   {} ({})",
            date(t.created_at),
            output::age_text(&age(t.created_at, ctx.now))
        ));
        for line in lines {
            output::out(&line);
        }
        output::out("events");
        for e in events {
            output::out(&format!(
                "  {} {} {} {} {}",
                date(e.at),
                clock(e.at),
                e.session,
                e.kind,
                e.detail
            ));
        }
        return Ok(());
    }

    if let Some(d) = ctx.snap.decision(id).cloned() {
        let state = decision_state(&ctx.snap, &d);
        let doubtful = doubtful_on(&ctx.snap, id);
        let mut rels: Vec<serde_json::Value> = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        for (kind, target) in outgoing(&ctx.snap, id) {
            lines.push(format!(
                "{kind} -> {target}{}",
                title_of(&ctx.snap, &target)
            ));
            rels.push(serde_json::json!({"direction": "out", "type": kind, "node": target}));
        }
        for (kind, source) in incoming(&ctx.snap, id) {
            lines.push(format!(
                "<- {kind} {source}{}",
                title_of(&ctx.snap, &source)
            ));
            rels.push(serde_json::json!({"direction": "in", "type": kind, "node": source}));
        }
        if ctx.json {
            let event_values: Vec<serde_json::Value> = events
                .iter()
                .map(|e| {
                    serde_json::json!({
                        "seq": e.seq, "at": e.at, "kind": e.kind, "session": e.session,
                        "target": e.target, "detail": e.detail,
                    })
                })
                .collect();
            output::json_out(&serde_json::json!({
                "id": d.id, "type": "decision", "title": d.title, "body": d.body,
                "status": d.status, "reason": d.reason, "archived": d.archived,
                "created_at": d.created_at, "updated_at": d.updated_at,
                "state": state, "doubtful": doubtful,
                "relationships": rels, "events": event_values,
            }));
            return Ok(());
        }
        output::out(&format!("id        {}", output::id(&d.id)));
        output::out("type      decision");
        output::out(&format!("title     {}", d.title));
        if !d.body.is_empty() {
            output::out(&format!("body      {}", d.body));
        }
        output::out(&format!("status    {}", d.status));
        output::out(&format!("state     {state}"));
        if !d.reason.is_empty() {
            output::out(&format!("reason    {}", d.reason));
        }
        if d.archived {
            output::out("archived  yes");
        }
        if let Some(m) = doubtful {
            output::out(&format!("doubtful  rests on {}", output::id(&m)));
        }
        for line in lines {
            output::out(&line);
        }
        output::out("events");
        for e in events {
            output::out(&format!(
                "  {} {} {} {} {}",
                date(e.at),
                clock(e.at),
                e.session,
                e.kind,
                e.detail
            ));
        }
        return Ok(());
    }

    if let Some(p) = ctx.snap.process(id).cloned() {
        if ctx.json {
            output::json_out(&serde_json::json!({
                "id": p.id, "type": "process", "command": p.command, "cwd": p.cwd,
                "status": p.status, "pid": p.pid, "proc_start": p.proc_start,
                "boot_time": p.boot_time, "started_at": p.started_at, "ended_at": p.ended_at,
                "exit_code": p.exit_code, "log_path": p.log_path, "detached": p.detached,
                "archived": p.archived, "updated_at": p.updated_at,
            }));
            return Ok(());
        }
        output::out(&format!("id        {}", output::id(&p.id)));
        output::out("type      process");
        output::out(&format!("command   {}", p.command));
        output::out(&format!("status    {}", p.status));
        output::out(&format!("pid       {}", p.pid));
        output::out(&format!("started   {}", date(p.started_at)));
        output::out(&format!("log       {}", p.log_path));
        if let Some(code) = p.exit_code {
            output::out(&format!("exit      {code}"));
        }
        if p.detached {
            output::out("detached  yes");
        }
        return Ok(());
    }

    if let Some(s) = ctx.snap.session(id).cloned() {
        if ctx.json {
            output::json_out(&serde_json::json!({
                "id": s.id, "type": "session", "model": s.model, "agent": s.agent,
                "status": s.status, "started_at": s.started_at, "ended_at": s.ended_at,
                "last_activity": s.last_activity,
            }));
            return Ok(());
        }
        output::out(&format!("id        {}", output::id(&s.id)));
        output::out("type      session");
        output::out(&format!("model     {}", s.model));
        output::out(&format!("agent     {}", s.agent));
        output::out(&format!("status    {}", s.status));
        output::out(&format!("started   {}", date(s.started_at)));
        output::out(&format!(
            "active    {} ({})",
            clock(s.last_activity),
            output::age_text(&age(s.last_activity, ctx.now))
        ));
        return Ok(());
    }

    Err(AppError::unknown_id(id))
}

fn outgoing(snap: &model::Snapshot, id: &str) -> Vec<(String, String)> {
    snap.edges
        .iter()
        .filter(|e| e.from == id)
        .map(|e| (e.kind.clone(), e.to.clone()))
        .collect()
}

fn incoming(snap: &model::Snapshot, id: &str) -> Vec<(String, String)> {
    snap.edges
        .iter()
        .filter(|e| e.to == id)
        .map(|e| (e.kind.clone(), e.from.clone()))
        .collect()
}

fn title_of(snap: &model::Snapshot, id: &str) -> String {
    if let Some(t) = snap.task(id) {
        return format!(" \"{}\"", t.title);
    }
    if let Some(d) = snap.decision(id) {
        return format!(" \"{}\"", d.title);
    }
    if let Some(p) = snap.process(id) {
        return format!(" \"{}\"", p.command);
    }
    String::new()
}

fn task_line(snap: &model::Snapshot, t: &TaskRec) -> String {
    format!(
        "{} {} {} {}",
        output::id(&t.id),
        task_state(snap, t),
        output::priority(t.priority),
        t.title
    )
}

fn decision_line(snap: &model::Snapshot, d: &DecisionRec) -> String {
    format!(
        "{} {} {}",
        output::id(&d.id),
        decision_state(snap, d),
        d.title
    )
}

fn process_line(p: &ProcessRec) -> String {
    format!(
        "{} {} pid {} \"{}\"",
        output::id(&p.id),
        p.status,
        p.pid,
        p.command
    )
}

#[allow(clippy::too_many_arguments)]
pub fn list(
    ctx: &mut Ctx,
    kind: Option<&str>,
    status: Option<&str>,
    ready: bool,
    blocked: bool,
    doubtful: bool,
    archived: bool,
    all: bool,
    session: Option<&str>,
    limit: Option<usize>,
) -> Result<(), AppError> {
    let limit = limit.unwrap_or(50);
    if limit == 0 || limit > 1000 {
        return Err(AppError::invalid_value(
            "--limit is between 1 and 1000".to_string(),
        ));
    }
    let kind = kind.unwrap_or("task");
    if !["task", "decision", "process", "session", "file"].contains(&kind) {
        return Err(AppError::invalid_value(format!(
            "'{kind}' is not a node type"
        )));
    }
    let created_by: Option<Vec<String>> = match session {
        Some(id) => {
            if ctx.snap.session(id).is_none() {
                return Err(AppError::unknown_id(id));
            }
            Some(
                ctx.snap
                    .edges
                    .iter()
                    .filter(|e| e.from == id && e.kind == schema::CREATED)
                    .map(|e| e.to.clone())
                    .collect(),
            )
        }
        None => None,
    };

    let mut lines: Vec<String> = Vec::new();
    let mut values: Vec<serde_json::Value> = Vec::new();

    match kind {
        "task" => {
            let mut tasks: Vec<TaskRec> = ctx
                .snap
                .tasks
                .iter()
                .filter(|t| archived || all || !t.archived)
                .filter(|t| !archived || t.archived)
                .filter(|t| match status {
                    Some(s) => t.status == s,
                    None => true,
                })
                .filter(|t| !ready || is_ready(&ctx.snap, t))
                .filter(|t| !blocked || is_blocked(&ctx.snap, t))
                .filter(|t| !doubtful || is_doubtful(&ctx.snap, &t.id))
                .filter(|t| match &created_by {
                    Some(ids) => ids.contains(&t.id),
                    None => true,
                })
                .cloned()
                .collect();
            if ready {
                sort_ready(&ctx.snap, &mut tasks);
            } else {
                tasks.sort_by(|a, b| {
                    a.priority
                        .cmp(&b.priority)
                        .then(a.created_at.cmp(&b.created_at))
                        .then(a.id.cmp(&b.id))
                });
            }
            for t in tasks.into_iter().take(limit) {
                lines.push(task_line(&ctx.snap, &t));
                values.push(serde_json::json!({
                    "id": t.id, "type": "task", "title": t.title, "status": t.status,
                    "state": task_state(&ctx.snap, &t), "priority": t.priority,
                    "progress_note": t.progress_note, "claimed_by": t.claimed_by,
                    "archived": t.archived, "created_at": t.created_at, "updated_at": t.updated_at,
                }));
            }
        }
        "decision" => {
            let mut decisions: Vec<DecisionRec> = ctx
                .snap
                .decisions
                .iter()
                .filter(|d| archived || all || !d.archived)
                .filter(|d| !archived || d.archived)
                .filter(|d| match status {
                    Some(s) => {
                        d.status == s || (s == "superseded" && is_superseded(&ctx.snap, &d.id))
                    }
                    None => true,
                })
                .filter(|d| !doubtful || is_doubtful(&ctx.snap, &d.id))
                .filter(|_d| !ready && !blocked)
                .filter(|d| match &created_by {
                    Some(ids) => ids.contains(&d.id),
                    None => true,
                })
                .cloned()
                .collect();
            decisions.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
            for d in decisions.into_iter().take(limit) {
                lines.push(decision_line(&ctx.snap, &d));
                values.push(serde_json::json!({
                    "id": d.id, "type": "decision", "title": d.title, "status": d.status,
                    "state": decision_state(&ctx.snap, &d), "reason": d.reason,
                    "archived": d.archived, "created_at": d.created_at, "updated_at": d.updated_at,
                }));
            }
        }
        "process" => {
            let mut processes: Vec<ProcessRec> = ctx
                .snap
                .processes
                .iter()
                .filter(|p| archived || all || !p.archived)
                .filter(|p| !archived || p.archived)
                .filter(|p| match status {
                    Some(s) => p.status == s,
                    None => true,
                })
                .filter(|_p| !ready && !blocked && !doubtful)
                .filter(|p| match &created_by {
                    Some(ids) => ids.contains(&p.id),
                    None => true,
                })
                .cloned()
                .collect();
            processes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
            for p in processes.into_iter().take(limit) {
                lines.push(process_line(&p));
                values.push(serde_json::json!({
                    "id": p.id, "type": "process", "command": p.command, "status": p.status,
                    "pid": p.pid, "archived": p.archived, "updated_at": p.updated_at,
                }));
            }
        }
        "session" => {
            let mut sessions = ctx.snap.sessions.clone();
            sessions.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.id.cmp(&a.id)));
            for s in sessions.into_iter().take(limit) {
                if status.map(|v| v != s.status).unwrap_or(false) {
                    continue;
                }
                lines.push(format!(
                    "{} {} {}/{} {}",
                    output::id(&s.id),
                    s.status,
                    s.model,
                    s.agent,
                    output::age_text(&age(s.last_activity, ctx.now))
                ));
                values.push(serde_json::json!({
                    "id": s.id, "type": "session", "model": s.model, "agent": s.agent,
                    "status": s.status, "started_at": s.started_at,
                    "ended_at": s.ended_at, "last_activity": s.last_activity,
                }));
            }
        }
        _ => {
            let mut files = ctx.snap.files.clone();
            files.sort();
            for path in files.into_iter().take(limit) {
                lines.push(path.clone());
                values.push(serde_json::json!({"path": path, "type": "file"}));
            }
        }
    }

    if ctx.json {
        output::json_out(&serde_json::Value::Array(values));
    } else {
        for line in lines {
            output::out(&line);
        }
    }
    Ok(())
}

pub fn impact(ctx: &mut Ctx, id: &str) -> Result<(), AppError> {
    let (kind, results) = if ctx.snap.task(id).is_some() {
        ("task", dependents(&ctx.snap, id, 50))
    } else if ctx.snap.decision(id).is_some() {
        ("decision", based_on_dependents(&ctx.snap, id, 50))
    } else if ctx.snap.process(id).is_some() || ctx.snap.session(id).is_some() {
        return Err(AppError::wrong_type(id, "task or decision"));
    } else {
        return Err(AppError::unknown_id(id));
    };
    if ctx.json {
        let list: Vec<serde_json::Value> = results
            .iter()
            .map(|(depth, node)| {
                serde_json::json!({
                    "id": node, "depth": depth, "title": title_of(&ctx.snap, node).trim().trim_matches('"'),
                })
            })
            .collect();
        output::json_out(&serde_json::json!({"id": id, "type": kind, "items": list}));
        return Ok(());
    }
    for (depth, node) in &results {
        let head = if let Some(t) = ctx.snap.task(node) {
            format!(
                "{} {} {}",
                output::id(&t.id),
                output::priority(t.priority),
                t.title
            )
        } else if let Some(d) = ctx.snap.decision(node) {
            format!("{} {}", output::id(&d.id), d.title)
        } else {
            node.clone()
        };
        output::out(&format!("{depth}  {head}"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn log(
    ctx: &mut Ctx,
    limit: Option<usize>,
    since: Option<&str>,
    session: Option<&str>,
    target: Option<&str>,
    kind: Option<&str>,
) -> Result<(), AppError> {
    let limit = limit.unwrap_or(20);
    if limit == 0 || limit > 1000 {
        return Err(AppError::invalid_value(
            "--limit is between 1 and 1000".to_string(),
        ));
    }
    let since_ms = match since {
        Some(value) => Some(
            parse_when(value, ctx.now)
                .ok_or_else(|| AppError::invalid_value(format!("'{value}' is not a WHEN value")))?,
        ),
        None => None,
    };
    let events = model::load_events(&mut ctx.db.conn)?;
    let mut selected: Vec<&EventRec> = events
        .iter()
        .filter(|e| since_ms.map(|s| e.at >= s).unwrap_or(true))
        .filter(|e| session.map(|s| e.session == s).unwrap_or(true))
        .filter(|e| target.map(|t| e.target == t).unwrap_or(true))
        .filter(|e| kind.map(|k| e.kind == k).unwrap_or(true))
        .take(limit)
        .collect();
    selected.sort_by_key(|e| std::cmp::Reverse(e.seq));
    if ctx.json {
        let list: Vec<serde_json::Value> = selected
            .iter()
            .map(|e| {
                serde_json::json!({
                    "seq": e.seq, "at": e.at, "kind": e.kind, "target": e.target,
                    "session": e.session, "detail": e.detail,
                })
            })
            .collect();
        output::json_out(&serde_json::Value::Array(list));
        return Ok(());
    }
    for e in selected {
        output::out(&format!(
            "{} {} {} {} {} {}",
            date(e.at),
            clock(e.at),
            output::log_session(&e.session),
            output::log_kind(&e.kind),
            output::log_target(&e.target),
            e.detail
        ));
    }
    Ok(())
}

pub fn file(ctx: &mut Ctx, path: &str, all: bool) -> Result<(), AppError> {
    let normalized = normalize_path(&ctx.store.root, path)?;
    let mut lines: Vec<String> = Vec::new();
    let mut values: Vec<serde_json::Value> = Vec::new();
    for edge in ctx
        .snap
        .edges
        .iter()
        .filter(|e| e.kind == schema::TOUCHES && e.to == normalized)
    {
        if let Some(t) = ctx.snap.task(&edge.from) {
            if t.archived && !all {
                continue;
            }
            lines.push(task_line(&ctx.snap, t));
            values.push(serde_json::json!({"id": t.id, "type": "task", "title": t.title}));
        } else if let Some(d) = ctx.snap.decision(&edge.from) {
            if d.archived && !all {
                continue;
            }
            lines.push(decision_line(&ctx.snap, d));
            values.push(serde_json::json!({"id": d.id, "type": "decision", "title": d.title}));
        }
    }
    if ctx.json {
        output::json_out(&serde_json::json!({"path": normalized, "items": values}));
    } else {
        for line in lines {
            output::out(&line);
        }
    }
    Ok(())
}
