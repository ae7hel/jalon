//! `run`, `reconcile`, `kill`, `adopt` (SPEC 7, 9.9). `run` is handled before
//! the context opens its store, in `commands::dispatch`.

use crate::commands::Ctx;
use crate::error::AppError;
use crate::model::rules::is_interrupted;
use crate::output;
use crate::process;
use crate::store::{query, schema};

pub fn reconcile(ctx: &mut Ctx, json: bool) -> Result<(), AppError> {
    let changes = process::reconcile_ctx(ctx)?;
    let mut orphans: Vec<String> = Vec::new();
    for p in ctx.snap.processes.iter().filter(|p| p.status == "running") {
        let owner = ctx
            .snap
            .sources(&p.id, schema::CREATED)
            .into_iter()
            .filter_map(|id| ctx.snap.session(&id))
            .max_by_key(|s| s.started_at)
            .map(|s| s.id.clone());
        let interrupted = owner
            .as_deref()
            .and_then(|id| ctx.snap.session(id))
            .map(|s| is_interrupted(s, ctx.now, ctx.stale_minutes))
            .unwrap_or(false);
        if interrupted && !p.detached {
            orphans.push(p.id.clone());
        }
    }
    if json {
        let changes_json: Vec<serde_json::Value> = changes
            .iter()
            .map(|c| serde_json::json!({"id": c.id, "from": c.from, "to": c.to}))
            .collect();
        output::json_out(&serde_json::json!({
            "changes": changes_json,
            "orphans": orphans,
        }));
        return Ok(());
    }
    for change in &changes {
        output::out(&format!("{} {} -> {}", change.id, change.from, change.to));
    }
    for id in &orphans {
        output::out(&format!("{id} orphan"));
    }
    if changes.is_empty() && orphans.is_empty() {
        output::out("ok: reconciled, nothing changed");
    }
    Ok(())
}

pub fn kill(ctx: &mut Ctx, id: &str, session: Option<&str>) -> Result<(), AppError> {
    crate::commands::session_id(ctx, session)?;
    let p = ctx.snap.process(id).cloned().ok_or_else(|| {
        if ctx.snap.task(id).is_some()
            || ctx.snap.decision(id).is_some()
            || ctx.snap.session(id).is_some()
        {
            AppError::wrong_type(id, "process")
        } else {
            AppError::unknown_id(id)
        }
    })?;
    process::kill_process(ctx, &p)?;
    ctx.touch()?;
    output::ok_line("killed", id);
    Ok(())
}

pub fn adopt(ctx: &mut Ctx, id: &str, session: Option<&str>) -> Result<(), AppError> {
    let writer = crate::commands::session_id(ctx, session)?;
    let p = ctx
        .snap
        .process(id)
        .cloned()
        .ok_or_else(|| AppError::unknown_id(id))?;
    if p.status != "running" || !process::alive(&p) {
        return Err(AppError::refused(
            "process_error",
            format!("{id} is not a live process this store recorded"),
            "run `jalon reconcile` to update its status",
        ));
    }
    if !ctx.snap.has_edge(&writer, schema::CREATED, id) {
        let mut params = query::params();
        query::put_str(&mut params, "from", &writer);
        query::put_str(&mut params, "to", id);
        ctx.exec(
            "MATCH (a:Session {id: $from}), (b {id: $to}) CREATE (a)-[:CREATED]->(b)",
            params,
        )?;
        ctx.snap.edges.push(crate::model::Edge {
            from: writer.clone(),
            kind: schema::CREATED.to_string(),
            to: id.to_string(),
        });
    }
    ctx.event("adopted", id, &writer)?;
    ctx.touch()?;
    output::ok_line("adopted", id);
    Ok(())
}
