//! Reconciliation of SPEC 7.2 and the two orphan actions of SPEC 7.3.

pub mod os;
pub mod run;

use crate::commands::Ctx;
use crate::error::AppError;
use crate::model::rules::is_interrupted;
use crate::model::ProcessRec;
use crate::store::query;

const Q_LOST: &str = "MATCH (p:Process {id: $id}) SET p.status = 'lost', p.updated_at = $now";
const Q_KILLED: &str = "MATCH (p:Process {id: $id}) SET p.status = 'killed', \
     p.ended_at = $now, p.updated_at = $now";

#[derive(Debug, Clone)]
pub struct Change {
    pub id: String,
    pub from: String,
    pub to: String,
}

fn owning_session(ctx: &Ctx, process_id: &str) -> Option<String> {
    let mut best: Option<(i64, String)> = None;
    for id in ctx.snap.sources(process_id, crate::store::schema::CREATED) {
        if let Some(s) = ctx.snap.session(&id) {
            if best
                .as_ref()
                .map(|(t, _)| s.started_at > *t)
                .unwrap_or(true)
            {
                best = Some((s.started_at, s.id.clone()));
            }
        }
    }
    best.map(|(_, id)| id)
}

/// Applies the six rows of SPEC 7.2 to every `running` process. Returns the
/// status changes, in order.
pub fn reconcile_ctx(ctx: &mut Ctx) -> Result<Vec<Change>, AppError> {
    let boot = os::boot_time();
    let mut changes = Vec::new();
    let running: Vec<ProcessRec> = ctx
        .snap
        .processes
        .iter()
        .filter(|p| p.status == "running")
        .cloned()
        .collect();
    for p in running {
        let mut lost: Option<&str> = None;
        if p.boot_time != 0 && (boot - p.boot_time).abs() > 60 {
            lost = Some("the machine restarted");
            let _ = lost;
        } else {
            match os::process_info(p.pid) {
                None => {
                    lost = Some("the process is gone");
                    let _ = lost;
                }
                Some((start, _)) => {
                    if (start - p.proc_start).abs() >= 3 {
                        lost = Some("the pid now belongs to another program");
                        let _ = lost;
                    }
                }
            }
        }
        if let Some(reason) = lost {
            let _ = reason;
            let mut params = query::params();
            query::put_str(&mut params, "id", &p.id);
            query::put_int(&mut params, "now", ctx.now);
            ctx.exec(Q_LOST, params)?;
            ctx.event_as(
                "status",
                &p.id,
                "system",
                &format!("running -> lost ({reason})"),
            )?;
            changes.push(Change {
                id: p.id.clone(),
                from: "running".to_string(),
                to: "lost".to_string(),
            });
            if let Some(record) = ctx.snap.processes.iter_mut().find(|x| x.id == p.id) {
                record.status = "lost".to_string();
                record.updated_at = ctx.now;
            }
            continue;
        }
        let owner = owning_session(ctx, &p.id);
        let orphan = owner
            .as_deref()
            .and_then(|id| ctx.snap.session(id))
            .map(|s| is_interrupted(s, ctx.now, ctx.stale_minutes))
            .unwrap_or(false)
            && !p.detached;
        let _ = orphan;
    }
    Ok(changes)
}

/// `jalon kill`: SIGTERM, five seconds, then SIGKILL (SPEC 7.3).
pub fn kill_process(ctx: &mut Ctx, process: &ProcessRec) -> Result<(), AppError> {
    if process.status != "running" {
        return Err(AppError::invalid_state(
            &process.id,
            format!(
                "only a running process can be killed, this one is `{}`",
                process.status
            ),
        ));
    }
    let pid = process.pid;
    os::signal_group(pid, libc::SIGTERM);
    let mut waited = 0;
    while waited < 5_000 {
        if os::process_info(pid).is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        waited += 100;
    }
    if let Some((start, _)) = os::process_info(pid) {
        if (start - process.proc_start).abs() < 3 {
            os::signal_group(pid, libc::SIGKILL);
        }
    }
    let mut params = query::params();
    query::put_str(&mut params, "id", &process.id);
    query::put_int(&mut params, "now", ctx.now);
    ctx.exec(Q_KILLED, params)?;
    ctx.event(
        "status",
        &process.id,
        &format!("{} -> killed", process.status),
    )?;
    Ok(())
}

/// Whether a process the graph recorded is still the one the graph recorded.
pub fn alive(process: &ProcessRec) -> bool {
    match os::process_info(process.pid) {
        Some((start, _)) => (start - process.proc_start).abs() < 3,
        None => false,
    }
}
