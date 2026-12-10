//! `add decision`, `decide`, `reject`, `supersede` (SPEC 5.3, 5.4, 9.7).

use crate::cli::AddKind;
use crate::commands::{
    add_link, create_node, ensure_decision, has_control, id_list, session_id, touch_file,
    validate_body, validate_title, Ctx,
};
use crate::error::AppError;
use crate::model::rules::{check_decision, is_superseded, DecisionOp};
use crate::model::{ids, DecisionRec};
use crate::output::ok_line;
use crate::store::query;
use crate::store::schema;

const Q_DECISION: &str =
    "CREATE (:Decision {id: $id, title: $title, body: $body, status: $status, \
     reason: $reason, archived: false, created_at: $now, updated_at: $now})";
const Q_STATUS: &str = "MATCH (d:Decision {id: $id}) SET d.status = $status, d.reason = $reason, \
     d.updated_at = $now";
const Q_ARCHIVED: &str =
    "MATCH (d:Decision {id: $id}) SET d.archived = $archived, d.updated_at = $now";

fn validate_reason(reason: &str) -> Result<String, AppError> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 300 || has_control(reason) {
        return Err(AppError::invalid_value(
            "a reason is one line of 1 to 300 characters, with no control character".to_string(),
        ));
    }
    Ok(reason.to_string())
}

pub fn add(ctx: &mut Ctx, kind: AddKind) -> Result<(), AppError> {
    let AddKind::Decision {
        title,
        status,
        reason,
        body,
        based_on,
        supersedes,
        files,
        session,
    } = kind
    else {
        return Err(AppError::usage(
            "not a decision",
            "run `jalon add decision TITLE`",
        ));
    };
    let writer = session_id(ctx, session.as_deref())?;
    let title = validate_title(&title)?;
    let status = status.unwrap_or_else(|| "open".to_string());
    if !["open", "decided", "rejected"].contains(&status.as_str()) {
        return Err(AppError::invalid_value(
            "a decision is open, decided or rejected".to_string(),
        ));
    }
    let reason = match &reason {
        Some(r) => validate_reason(r)?,
        None => String::new(),
    };
    if status != "open" && reason.is_empty() {
        return Err(AppError::invalid_value(
            "a decided or rejected decision needs --reason".to_string(),
        ));
    }
    if supersedes.is_some() && status != "decided" {
        return Err(AppError::invalid_value(
            "--supersedes requires --status decided".to_string(),
        ));
    }
    if let Some(old_id) = &supersedes {
        let old = ensure_decision(&ctx.snap, old_id)?;
        if old.status != "decided" {
            return Err(AppError::invalid_state(
                old_id,
                "only a `decided` decision can be superseded",
            ));
        }
        if is_superseded(&ctx.snap, old_id) {
            return Err(AppError::invalid_state(
                old_id,
                "this decision is already superseded",
            ));
        }
    }
    let bases = based_on.map(|v| id_list(&v)).unwrap_or_default();
    for d in &bases {
        ensure_decision(&ctx.snap, d)?;
    }
    let paths = match files {
        Some(v) => crate::commands::normalize_paths(&ctx.store.root, &v)?,
        None => Vec::new(),
    };

    let body = body.as_deref().unwrap_or("");
    validate_body(body)?;
    let id = ids::decision(&ctx.snap.all_ids());
    let mut p = query::params();
    query::put_str(&mut p, "id", &id);
    query::put_str(&mut p, "title", &title);
    query::put_str(&mut p, "body", body);
    query::put_str(&mut p, "status", &status);
    query::put_str(&mut p, "reason", &reason);
    query::put_int(&mut p, "now", ctx.now);
    create_node(ctx, Q_DECISION, p, &id)?;
    ctx.event_as("created", &id, &writer, &title)?;
    ctx.snap.decisions.push(DecisionRec {
        id: id.clone(),
        title: title.clone(),
        body: body.to_string(),
        status: status.clone(),
        reason: reason.clone(),
        archived: false,
        created_at: ctx.now,
        updated_at: ctx.now,
    });
    for d in &bases {
        add_link(ctx, &id, schema::BASED_ON, d)?;
    }
    if let Some(old_id) = &supersedes {
        add_link(ctx, &id, schema::SUPERSEDES, old_id)?;
    }
    for path in &paths {
        touch_file(ctx, &id, path)?;
    }
    ctx.touch()?;
    ok_line("added", &id);
    Ok(())
}

fn set_status(
    ctx: &mut Ctx,
    d: &DecisionRec,
    status: &str,
    reason: &str,
    writer: &str,
) -> Result<(), AppError> {
    let mut p = query::params();
    query::put_str(&mut p, "id", &d.id);
    query::put_str(&mut p, "status", status);
    query::put_str(&mut p, "reason", reason);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_STATUS, p)?;
    ctx.event_as(
        "status",
        &d.id,
        writer,
        &format!("{} -> {status}", d.status),
    )?;
    ctx.touch()?;
    ok_line(status, &d.id);
    Ok(())
}

pub fn decide(
    ctx: &mut Ctx,
    id: &str,
    reason: &str,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let d = ensure_decision(&ctx.snap, id)?.clone();
    check_decision(&d, DecisionOp::Decide)?;
    let reason = validate_reason(reason)?;
    set_status(ctx, &d, "decided", &reason, &writer)
}

pub fn reject(
    ctx: &mut Ctx,
    id: &str,
    reason: &str,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let d = ensure_decision(&ctx.snap, id)?.clone();
    check_decision(&d, DecisionOp::Reject)?;
    let reason = validate_reason(reason)?;
    set_status(ctx, &d, "rejected", &reason, &writer)
}

pub fn supersede(
    ctx: &mut Ctx,
    old_id: &str,
    title: &str,
    reason: &str,
    body: Option<&str>,
    no_inherit: bool,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let old = ensure_decision(&ctx.snap, old_id)?.clone();
    if old.status != "decided" {
        return Err(AppError::invalid_state(
            old_id,
            "only a `decided` decision can be superseded",
        ));
    }
    if is_superseded(&ctx.snap, old_id) {
        return Err(AppError::invalid_state(
            old_id,
            "this decision is already superseded",
        ));
    }
    let title = validate_title(title)?;
    let reason = validate_reason(reason)?;
    validate_body(body.unwrap_or(""))?;
    let id = ids::decision(&ctx.snap.all_ids());
    let mut p = query::params();
    query::put_str(&mut p, "id", &id);
    query::put_str(&mut p, "title", &title);
    query::put_str(&mut p, "body", body.unwrap_or(""));
    query::put_str(&mut p, "status", "decided");
    query::put_str(&mut p, "reason", &reason);
    query::put_int(&mut p, "now", ctx.now);
    create_node(ctx, Q_DECISION, p, &id)?;
    ctx.event_as("created", &id, &writer, &title)?;
    ctx.snap.decisions.push(DecisionRec {
        id: id.clone(),
        title: title.clone(),
        body: body.unwrap_or("").to_string(),
        status: "decided".to_string(),
        reason,
        archived: false,
        created_at: ctx.now,
        updated_at: ctx.now,
    });
    add_link(ctx, &id, schema::SUPERSEDES, old_id)?;
    if !no_inherit {
        for d in ctx.snap.out(old_id, schema::BASED_ON) {
            add_link(ctx, &id, schema::BASED_ON, &d)?;
        }
        for path in ctx.snap.out(old_id, schema::TOUCHES) {
            touch_file(ctx, &id, &path)?;
        }
    }
    ctx.touch()?;
    ok_line("superseded", &format!("{old_id} by {id}"));
    Ok(())
}

pub fn archive_decision(ctx: &mut Ctx, id: &str, archived: bool) -> Result<(), AppError> {
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_bool(&mut p, "archived", archived);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_ARCHIVED, p)?;
    ctx.event(if archived { "archived" } else { "unarchived" }, id, "")?;
    Ok(())
}
