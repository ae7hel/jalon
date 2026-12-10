//! `info`, `doctor` (SPEC 9.4). `init`, `export` and `restore` run before a
//! context exists, in `commands::dispatch`.

use std::fs;

use crate::commands::{query, Ctx};
use crate::error::AppError;
use crate::model::rules::is_interrupted;
use crate::output;
use crate::store::schema;

pub fn info(ctx: &mut Ctx) -> Result<(), AppError> {
    let size = fs::metadata(&ctx.store.path).map(|m| m.len()).unwrap_or(0);
    let active = ctx
        .snap
        .sessions
        .iter()
        .filter(|s| s.status == "active" && !is_interrupted(s, ctx.now, ctx.stale_minutes))
        .count();
    let interrupted = ctx
        .snap
        .sessions
        .iter()
        .filter(|s| is_interrupted(s, ctx.now, ctx.stale_minutes))
        .count();
    let running = ctx
        .snap
        .processes
        .iter()
        .filter(|p| p.status == "running")
        .count();
    if ctx.json {
        let value = serde_json::json!({
            "path": ctx.store.display_path(),
            "size": size,
            "schema_version": ctx.snap.meta.schema_version,
            "project_id": ctx.snap.meta.project_id,
            "relate_version": schema::RELATE_VERSION,
            "nodes": {
                "task": ctx.snap.tasks.len(),
                "decision": ctx.snap.decisions.len(),
                "process": ctx.snap.processes.len(),
                "session": ctx.snap.sessions.len(),
                "file": ctx.snap.files.len(),
                "event": ctx.snap.meta.next_seq - 1,
            },
            "sessions": { "active": active, "interrupted": interrupted },
            "running_processes": running,
        });
        output::json_out(&value);
        return Ok(());
    }
    output::out(&format!("path       {}", ctx.store.display_path()));
    output::out(&format!("size       {size} bytes"));
    output::out(&format!("schema     {}", ctx.snap.meta.schema_version));
    output::out(&format!("project    {}", ctx.snap.meta.project_id));
    output::out(&format!("relate     {}", schema::RELATE_VERSION));
    output::out(&format!(
        "nodes      {} tasks, {} decisions, {} processes, {} sessions, {} files, {} events",
        ctx.snap.tasks.len(),
        ctx.snap.decisions.len(),
        ctx.snap.processes.len(),
        ctx.snap.sessions.len(),
        ctx.snap.files.len(),
        ctx.snap.meta.next_seq - 1
    ));
    output::out(&format!(
        "sessions   {active} active, {interrupted} interrupted"
    ));
    output::out(&format!("processes  {running} running"));
    Ok(())
}

struct Check {
    name: &'static str,
    ok: bool,
    detail: String,
}

pub fn doctor(ctx: &mut Ctx, agent_file: Option<&str>) -> Result<(), AppError> {
    let mut checks: Vec<Check> = Vec::new();

    checks.push(Check {
        name: "store opens",
        ok: true,
        detail: ctx.store.display_path(),
    });
    checks.push(Check {
        name: "schema version",
        ok: ctx.snap.meta.schema_version == schema::SCHEMA_VERSION,
        detail: format!("version {}", ctx.snap.meta.schema_version),
    });

    let meta_count = ctx
        .exec("MATCH (m:Meta) RETURN count(m) AS n", query::params())?
        .rows
        .first()
        .map(|r| query::int(&r[0]))
        .unwrap_or(0);
    checks.push(Check {
        name: "one Meta node",
        ok: meta_count == 1,
        detail: format!("{meta_count} found"),
    });

    let constraints = ctx.exec("SHOW CONSTRAINTS", query::params())?;
    let constraint_names: Vec<String> = constraints
        .rows
        .iter()
        .map(|r| query::text(&r[1]))
        .collect();
    let missing: Vec<&str> = schema::CONSTRAINTS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !constraint_names.iter().any(|n| n == name))
        .collect();
    checks.push(Check {
        name: "constraints",
        ok: missing.is_empty(),
        detail: if missing.is_empty() {
            format!("{} present", schema::CONSTRAINTS.len())
        } else {
            format!("missing {}", missing.join(", "))
        },
    });

    let indexes = ctx.exec("SHOW INDEXES", query::params())?;
    let index_names: Vec<String> = indexes.rows.iter().map(|r| query::text(&r[1])).collect();
    let missing: Vec<&str> = schema::INDEXES
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !index_names.iter().any(|n| n == name))
        .collect();
    checks.push(Check {
        name: "indexes",
        ok: missing.is_empty(),
        detail: if missing.is_empty() {
            format!("{} present", schema::INDEXES.len())
        } else {
            format!("missing {}", missing.join(", "))
        },
    });

    let cycle = find_cycle(ctx);
    checks.push(Check {
        name: "no cycle",
        ok: cycle.is_none(),
        detail: cycle.unwrap_or_else(|| "clean".to_string()),
    });

    let mut bad_claim: Vec<String> = Vec::new();
    for t in ctx.snap.tasks.iter().filter(|t| t.status == "in_progress") {
        let known = ctx.snap.session(&t.claimed_by).is_some();
        if t.claimed_by.is_empty() || !known {
            bad_claim.push(t.id.clone());
        }
    }
    checks.push(Check {
        name: "claimed_by",
        ok: bad_claim.is_empty(),
        detail: if bad_claim.is_empty() {
            "every in_progress task names a session".to_string()
        } else {
            format!("bad {}", bad_claim.join(", "))
        },
    });

    let mut bad_process: Vec<String> = Vec::new();
    for p in ctx.snap.processes.iter().filter(|p| p.status == "running") {
        if p.pid == 0 || p.proc_start == 0 || p.boot_time == 0 || p.log_path.is_empty() {
            bad_process.push(p.id.clone());
        }
    }
    checks.push(Check {
        name: "process fields",
        ok: bad_process.is_empty(),
        detail: if bad_process.is_empty() {
            "every running process is complete".to_string()
        } else {
            format!("incomplete {}", bad_process.join(", "))
        },
    });

    let mut bad_edge: Vec<String> = Vec::new();
    for edge in &ctx.snap.edges {
        let from_ok = known_node(ctx, &edge.from);
        let to_ok = if edge.kind == schema::TOUCHES {
            ctx.snap.files.iter().any(|f| f == &edge.to)
        } else {
            known_node(ctx, &edge.to)
        };
        let allowed = match edge.kind.as_str() {
            schema::DEPENDS_ON => {
                ctx.snap.task(&edge.from).is_some() && ctx.snap.task(&edge.to).is_some()
            }
            schema::SUBTASK_OF => {
                ctx.snap.task(&edge.from).is_some() && ctx.snap.task(&edge.to).is_some()
            }
            schema::BASED_ON => {
                (ctx.snap.task(&edge.from).is_some() || ctx.snap.decision(&edge.from).is_some())
                    && ctx.snap.decision(&edge.to).is_some()
            }
            schema::SUPERSEDES => {
                ctx.snap.decision(&edge.from).is_some() && ctx.snap.decision(&edge.to).is_some()
            }
            schema::SERVES => {
                ctx.snap.process(&edge.from).is_some() && ctx.snap.task(&edge.to).is_some()
            }
            schema::TOUCHES => {
                (ctx.snap.task(&edge.from).is_some() || ctx.snap.decision(&edge.from).is_some())
                    && to_ok
            }
            schema::CREATED => ctx.snap.session(&edge.from).is_some() && to_ok,
            _ => false,
        };
        if !from_ok || !to_ok || !allowed {
            bad_edge.push(format!("{} {} {}", edge.from, edge.kind, edge.to));
        }
    }
    checks.push(Check {
        name: "relationships",
        ok: bad_edge.is_empty(),
        detail: if bad_edge.is_empty() {
            format!("{} valid", ctx.snap.edges.len())
        } else {
            format!("bad {}", bad_edge.join("; "))
        },
    });

    // Agent rules (SPEC 10.2): detect whether the project's agent file carries
    // the jalon block, so an agent that forgets to read it is visible.
    let agent_path = agent_file.unwrap_or("AGENTS.md");
    let agent_check = if std::path::Path::new(agent_path).exists() {
        match std::fs::read_to_string(agent_path) {
            Ok(text) => {
                let has_begin = text.contains(crate::agent_block::BEGIN);
                let has_end = text.contains(crate::agent_block::END);
                Check {
                    name: "agent rules",
                    ok: has_begin && has_end,
                    detail: if has_begin && has_end {
                        format!("block present in {agent_path}")
                    } else {
                        format!("block missing in {agent_path}")
                    },
                }
            }
            Err(_) => Check {
                name: "agent rules",
                ok: false,
                detail: format!("could not read {agent_path}"),
            },
        }
    } else {
        Check {
            name: "agent rules",
            ok: true,
            detail: format!("no agent file (run jalon init --agent-file {agent_path})"),
        }
    };
    checks.push(agent_check);

    let failed = checks.iter().filter(|c| !c.ok).count();
    if ctx.json {
        let list: Vec<serde_json::Value> = checks
            .iter()
            .map(|c| serde_json::json!({"check": c.name, "ok": c.ok, "detail": c.detail}))
            .collect();
        output::json_out(&serde_json::json!({"checks": list, "failed": failed}));
    } else {
        for check in &checks {
            let word = if check.ok { "ok  " } else { "fail" };
            output::out(&format!("{word}  {:<16} {}", check.name, check.detail));
        }
        output::out(&format!("{} checks, {} failed", checks.len(), failed));
    }
    if failed > 0 {
        output::die(1);
    }
    Ok(())
}

fn known_node(ctx: &Ctx, id: &str) -> bool {
    ctx.snap.task(id).is_some()
        || ctx.snap.decision(id).is_some()
        || ctx.snap.process(id).is_some()
        || ctx.snap.session(id).is_some()
}

fn find_cycle(ctx: &Ctx) -> Option<String> {
    for kind in [
        schema::DEPENDS_ON,
        schema::SUBTASK_OF,
        schema::BASED_ON,
        schema::SUPERSEDES,
    ] {
        for edge in ctx.snap.edges.iter().filter(|e| e.kind == kind) {
            if let Some(path) = crate::model::rules::cycle_path(&ctx.snap, &edge.to, kind, &edge.to)
            {
                let _ = path;
            }
            if edge.from == edge.to {
                return Some(format!("{} on itself ({kind})", edge.from));
            }
        }
        // Depth-first search with a colour map over the edges of this type.
        let mut nodes: Vec<String> = Vec::new();
        for edge in ctx.snap.edges.iter().filter(|e| e.kind == kind) {
            if !nodes.contains(&edge.from) {
                nodes.push(edge.from.clone());
            }
            if !nodes.contains(&edge.to) {
                nodes.push(edge.to.clone());
            }
        }
        for node in nodes {
            if path_reaches(ctx, &node, &node, kind, &mut Vec::new()) {
                return Some(format!("{node} (on {kind})"));
            }
        }
    }
    None
}

fn path_reaches(ctx: &Ctx, start: &str, target: &str, kind: &str, stack: &mut Vec<String>) -> bool {
    if stack.contains(&start.to_string()) {
        return false;
    }
    stack.push(start.to_string());
    for next in ctx.snap.out(start, kind) {
        if next == target {
            stack.pop();
            return true;
        }
        if path_reaches(ctx, &next, target, kind, stack) {
            stack.pop();
            return true;
        }
    }
    stack.pop();
    false
}
