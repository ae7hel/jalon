//! Session resolution (SPEC 6.2) and the previous session (SPEC 6.3).

use crate::error::AppError;
use crate::model::rules::is_interrupted;
use crate::model::{SessionRec, Snapshot};

pub fn resolve(
    snap: &Snapshot,
    explicit: Option<&str>,
    env: Option<&str>,
    now: i64,
    stale_minutes: i64,
) -> Result<String, AppError> {
    let named = explicit.or(env);
    if let Some(id) = named {
        if snap.session(id).is_some() {
            return Ok(id.to_string());
        }
        return Err(AppError::unknown_id(id));
    }
    let usable: Vec<&SessionRec> = snap
        .sessions
        .iter()
        .filter(|s| s.status == "active" && !is_interrupted(s, now, stale_minutes))
        .collect();
    match usable.len() {
        1 => Ok(usable[0].id.clone()),
        0 => Err(AppError::refused(
            "no_session",
            "no session is active, so this command has no session to write with",
            "run `jalon start --model <model> --agent <agent>` first",
        )),
        _ => {
            let list = usable
                .iter()
                .map(|s| format!("{} ({}/{})", s.id, s.model, s.agent))
                .collect::<Vec<_>>()
                .join(", ");
            Err(AppError::refused(
                "several_sessions",
                format!("several sessions are active: {list}"),
                "name one with --session ID or the JALON_SESSION variable",
            ))
        }
    }
}

/// The session that started most recently before `current` (SPEC 6.3).
pub fn previous<'a>(snap: &'a Snapshot, current: Option<&SessionRec>) -> Option<&'a SessionRec> {
    let start = current.map(|s| s.started_at);
    let mut best: Option<&SessionRec> = None;
    for s in &snap.sessions {
        if let Some(id) = current {
            if s.id == id.id {
                continue;
            }
        }
        if let Some(limit) = start {
            if s.started_at >= limit {
                continue;
            }
        }
        match best {
            None => best = Some(s),
            Some(b) if s.started_at > b.started_at => best = Some(s),
            _ => {}
        }
    }
    best
}
