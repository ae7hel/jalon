//! `start`, `brief`, `end`, `ping` (SPEC 6, 7.4, 9.5).

use crate::brief;
use crate::cli::StartArgs;
use crate::commands::{session_id, Ctx};
use crate::error::AppError;
use crate::model::ids;
use crate::model::{rules, ProcessRec, SessionRec, Snapshot};
use crate::output::{self, brief_line, clock};
use crate::store::query;

const Q_SESSION: &str = "CREATE (:Session {id: $id, model: $model, agent: $agent, \
     status: 'active', started_at: $now, last_activity: $now})";
const Q_END: &str = "MATCH (s:Session {id: $id}) SET s.status = 'ended', s.ended_at = $now, \
     s.last_activity = $now";
const Q_PING: &str = "MATCH (s:Session {id: $id}) SET s.last_activity = $now";
const Q_DETACH: &str = "MATCH (p:Process {id: $id}) SET p.detached = true, p.updated_at = $now";

pub fn start(ctx: &mut Ctx, args: StartArgs) -> Result<(), AppError> {
    let model = args.model.unwrap_or_else(|| "unknown".to_string());
    let agent = args.agent.unwrap_or_else(|| "unknown".to_string());
    let id = ids::session(&ctx.snap.all_ids());
    let mut p = query::params();
    query::put_str(&mut p, "id", &id);
    query::put_str(&mut p, "model", &model);
    query::put_str(&mut p, "agent", &agent);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_SESSION, p)?;
    ctx.session = Some(id.clone());
    ctx.event("created", &id, &model)?;
    ctx.snap.sessions.push(SessionRec {
        id: id.clone(),
        model: model.clone(),
        agent: agent.clone(),
        status: "active".to_string(),
        started_at: ctx.now,
        ended_at: None,
        last_activity: ctx.now,
    });
    crate::process::reconcile_ctx(ctx)?;

    let current = ctx.snap.session(&id).cloned();
    let built = brief::build(
        &ctx.snap,
        &ctx.store,
        ctx.now,
        ctx.stale_minutes,
        current.as_ref(),
    );
    let caps = if args.full { brief::FULL } else { brief::SMALL };
    if ctx.json {
        let mut value = brief::render_json(&built, caps, current.as_ref());
        if let Some(s) = current.as_ref() {
            value["session"] = serde_json::json!({
                "id": s.id, "model": s.model, "agent": s.agent,
            });
        }
        output::json_out(&value);
        return Ok(());
    }
    output::out(&brief_line(
        "START",
        &format!("{} model {model} agent {agent}", output::id(&id)),
    ));
    let rendered = brief::render_text(&built, caps);
    for line in rendered.lines {
        output::out(&line);
    }
    Ok(())
}

pub fn brief(
    ctx: &mut Ctx,
    _small: bool,
    full: bool,
    session: Option<&str>,
) -> Result<(), AppError> {
    let named = session
        .map(|s| s.to_string())
        .or_else(|| std::env::var("JALON_SESSION").ok());
    let current = match named {
        Some(id) => ctx.snap.session(&id).cloned(),
        None => None,
    };
    let built = brief::build(
        &ctx.snap,
        &ctx.store,
        ctx.now,
        ctx.stale_minutes,
        current.as_ref(),
    );
    let caps = if full { brief::FULL } else { brief::SMALL };
    if ctx.json {
        let value = brief::render_json(&built, caps, None);
        output::json_out(&value);
        return Ok(());
    }
    let rendered = brief::render_text(&built, caps);
    for line in rendered.lines {
        output::out(&line);
    }
    Ok(())
}

fn processes_of_session(snap: &Snapshot, session: &str) -> Vec<ProcessRec> {
    snap.edges
        .iter()
        .filter(|e| e.from == session && e.kind == crate::store::schema::CREATED)
        .filter_map(|e| snap.process(&e.to).cloned())
        .filter(|p| p.status == "running")
        .collect()
}

pub fn end(ctx: &mut Ctx, kill: bool, detach: bool, session: Option<&str>) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    if kill && detach {
        return Err(AppError::usage(
            "--kill and --detach cannot be given together",
            "choose how the running processes end",
        ));
    }
    let record = ctx
        .snap
        .session(&writer)
        .cloned()
        .ok_or_else(|| AppError::unknown_id(&writer))?;
    if record.status != "active" {
        return Err(AppError::invalid_state(
            &writer,
            "this session is already ended",
        ));
    }
    let running = processes_of_session(&ctx.snap, &writer);
    if !running.is_empty() && !kill && !detach {
        let list = running
            .iter()
            .map(|p| format!("{} \"{}\"", p.id, p.command))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(AppError::refused(
            "invalid_value",
            format!("the session still has running processes: {list}"),
            "run `jalon end --kill` to end them, or `jalon end --detach` to leave them",
        ));
    }
    if kill {
        for p in &running {
            crate::process::kill_process(ctx, p)?;
        }
    }
    if detach {
        for p in &running {
            let mut params = query::params();
            query::put_str(&mut params, "id", &p.id);
            query::put_int(&mut params, "now", ctx.now);
            ctx.exec(Q_DETACH, params)?;
            // `detached` is a property, not a status, so the event is `edited` (SPEC 4.6).
            ctx.event("edited", &p.id, "detached")?;
        }
    }
    let mut p = query::params();
    query::put_str(&mut p, "id", &writer);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_END, p)?;
    ctx.event("status", &writer, "active -> ended")?;
    ctx.backup_after = true;
    output::out(&format!("ok: ended {writer}"));
    Ok(())
}

pub fn ping(ctx: &mut Ctx, session: Option<&str>) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let mut p = query::params();
    query::put_str(&mut p, "id", &writer);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_PING, p)?;
    output::out(&format!("ok: pinged {writer} at {}", clock(ctx.now)));
    Ok(())
}

/// The session line of the brief, exposed for tests of SPEC 8.2.
pub fn session_line(s: &SessionRec, now: i64, stale_minutes: i64) -> String {
    let state = output::session_state(s, now, stale_minutes);
    brief_line(
        "SESSION",
        &format!(
            "previous {} {} {}/{}, last active {} ({})",
            output::id(&s.id),
            state,
            s.model,
            s.agent,
            clock(s.last_activity),
            output::age_text(&output::age(s.last_activity, now))
        ),
    )
}

/// Kept for the rules unit tests: the stale threshold is the same everywhere.
pub fn is_interrupted(s: &SessionRec, now: i64, stale: i64) -> bool {
    rules::is_interrupted(s, now, stale)
}
