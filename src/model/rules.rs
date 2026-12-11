//! Transitions, computed states, cycle checks, archiving rules and ranking,
//! all pure functions over a snapshot (SPEC 4.5, 5.2 to 5.6).

use crate::error::AppError;
use crate::model::{DecisionRec, ProcessRec, SessionRec, Snapshot, TaskRec};
use crate::store::schema;

pub const TODO: &str = "todo";
pub const IN_PROGRESS: &str = "in_progress";
pub const DONE: &str = "done";
pub const CANCELLED: &str = "cancelled";

pub fn task_is_open(t: &TaskRec) -> bool {
    t.status == TODO || t.status == IN_PROGRESS
}

pub fn task_is_closed(t: &TaskRec) -> bool {
    t.status == DONE || t.status == CANCELLED
}

pub fn process_is_finished(p: &ProcessRec) -> bool {
    p.status == "exited" || p.status == "killed" || p.status == "lost"
}

/// The first `DEPENDS_ON` target of the task that is not closed.
pub fn blocking_dependency(snap: &Snapshot, t: &TaskRec) -> Option<String> {
    for id in snap.out(&t.id, schema::DEPENDS_ON) {
        match snap.task(&id) {
            Some(dep) if task_is_closed(dep) => {}
            _ => return Some(id),
        }
    }
    None
}

pub fn is_blocked(snap: &Snapshot, t: &TaskRec) -> bool {
    task_is_open(t) && blocking_dependency(snap, t).is_some()
}

/// The first `DEPENDS_ON` target of the task that is `cancelled`. A cancelled
/// dependency does not block, but the brief marks the task with it so that the
/// agent reviews it (SPEC 5.2, 8.2).
pub fn cancelled_dependency(snap: &Snapshot, t: &TaskRec) -> Option<String> {
    for id in snap.out(&t.id, schema::DEPENDS_ON) {
        match snap.task(&id) {
            Some(dep) if dep.status == CANCELLED => return Some(id),
            _ => {}
        }
    }
    None
}

pub fn is_ready(snap: &Snapshot, t: &TaskRec) -> bool {
    t.status == TODO && !t.archived && !is_blocked(snap, t)
}

/// Children of a task through `SUBTASK_OF`, from the graph.
pub fn children(snap: &Snapshot, id: &str) -> Vec<String> {
    snap.sources(id, schema::SUBTASK_OF)
}

pub fn open_children(snap: &Snapshot, id: &str) -> Vec<String> {
    children(snap, id)
        .into_iter()
        .filter(|c| snap.task(c).map(task_is_open).unwrap_or(false))
        .collect()
}

/// The decision that supersedes this one, when it is `decided`.
pub fn superseded_by<'a>(snap: &'a Snapshot, id: &str) -> Option<&'a DecisionRec> {
    for src in snap.sources(id, schema::SUPERSEDES) {
        if let Some(d) = snap.decision(&src) {
            if d.status == "decided" {
                return Some(d);
            }
        }
    }
    None
}

pub fn is_superseded(snap: &Snapshot, id: &str) -> bool {
    superseded_by(snap, id).is_some()
}

/// A rejected or superseded decision reached through `BASED_ON`, any number of
/// times. Returns its id.
pub fn doubtful_on(snap: &Snapshot, id: &str) -> Option<String> {
    let mut visited: Vec<String> = Vec::new();
    let mut frontier: Vec<String> = snap.out(id, schema::BASED_ON);
    // A rejected decision appears in the brief, a superseded one does not, so it is
    // kept as a fallback and a rejected decision wins whenever one is reachable.
    let mut superseded: Option<String> = None;
    while let Some(next) = frontier.pop() {
        if visited.contains(&next) {
            continue;
        }
        visited.push(next.clone());
        if let Some(d) = snap.decision(&next) {
            if d.status == "rejected" {
                return Some(next);
            }
            if superseded.is_none() && is_superseded(snap, &next) {
                superseded = Some(next.clone());
            }
        }
        for parent in snap.out(&next, schema::BASED_ON) {
            if !visited.contains(&parent) {
                frontier.push(parent);
            }
        }
    }
    superseded
}

pub fn is_doubtful(snap: &Snapshot, id: &str) -> bool {
    doubtful_on(snap, id).is_some()
}

/// Number of distinct open tasks that depend on `id`, directly or through
/// other tasks, within 50 links (SPEC 5.6).
pub fn unblock_count(snap: &Snapshot, id: &str) -> usize {
    let reached = dependents(snap, id, 50);
    reached
        .iter()
        .filter(|(_, task_id)| snap.task(task_id).map(task_is_open).unwrap_or(false))
        .count()
}

/// All tasks that depend on `id` with their depth, closest first.
pub fn dependents(snap: &Snapshot, id: &str, max_depth: usize) -> Vec<(usize, String)> {
    let mut seen: Vec<String> = vec![id.to_string()];
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut frontier: Vec<String> = vec![id.to_string()];
    let mut depth = 0;
    while depth < max_depth && !frontier.is_empty() {
        depth += 1;
        let mut next: Vec<String> = Vec::new();
        for node in frontier {
            for src in snap.sources(&node, schema::DEPENDS_ON) {
                if seen.contains(&src) {
                    continue;
                }
                seen.push(src.clone());
                out.push((depth, src.clone()));
                next.push(src);
            }
        }
        frontier = next;
    }
    out
}

/// Ids that rest on `id` through `BASED_ON`, with their depth.
pub fn based_on_dependents(snap: &Snapshot, id: &str, max_depth: usize) -> Vec<(usize, String)> {
    let mut seen: Vec<String> = vec![id.to_string()];
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut frontier: Vec<String> = vec![id.to_string()];
    let mut depth = 0;
    while depth < max_depth && !frontier.is_empty() {
        depth += 1;
        let mut next: Vec<String> = Vec::new();
        for node in frontier {
            for src in snap.sources(&node, schema::BASED_ON) {
                if seen.contains(&src) {
                    continue;
                }
                seen.push(src.clone());
                out.push((depth, src.clone()));
                next.push(src);
            }
        }
        frontier = next;
    }
    out
}

/// A path from `to` to `from` along edges of `kind`, when adding `from -kind-> to`
/// would close a cycle. Returns the path, `from` last, or `None`.
pub fn cycle_path(snap: &Snapshot, from: &str, kind: &str, to: &str) -> Option<Vec<String>> {
    if from == to {
        return Some(vec![from.to_string(), from.to_string()]);
    }
    let mut queue: Vec<(String, Vec<String>)> = vec![(to.to_string(), vec![to.to_string()])];
    let mut seen: Vec<String> = vec![to.to_string()];
    while let Some((node, path)) = queue.pop() {
        if path.len() > 60 {
            continue;
        }
        for next in snap.out(&node, kind) {
            let mut p = path.clone();
            p.push(next.clone());
            if next == from {
                return Some(p);
            }
            if !seen.contains(&next) {
                seen.push(next.clone());
                queue.push((next, p));
            }
        }
    }
    None
}

pub fn cycle_error(path: &[String]) -> AppError {
    AppError::refused(
        "cycle",
        format!("the link would create a cycle: {}", path.join(" -> ")),
        "remove the dependency that closes the loop with `jalon unlink`",
    )
}

/// The state of a task or decision as a single word, for `list` (SPEC 9.10).
pub fn task_state(snap: &Snapshot, t: &TaskRec) -> String {
    if t.status == TODO && is_blocked(snap, t) {
        "blocked".to_string()
    } else if is_ready(snap, t) {
        "ready".to_string()
    } else {
        t.status.clone()
    }
}

pub fn decision_state(snap: &Snapshot, d: &DecisionRec) -> String {
    if is_superseded(snap, &d.id) {
        "superseded".to_string()
    } else {
        d.status.clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOp {
    Take,
    Release,
    Done,
    Cancel,
    Reopen,
}

pub fn check_task(snap: &Snapshot, t: &TaskRec, op: TaskOp) -> Result<(), AppError> {
    match op {
        TaskOp::Take => {
            if t.status != TODO {
                return Err(AppError::invalid_state(
                    &t.id,
                    format!(
                        "only a `todo` task can be taken, this one is `{}`",
                        t.status
                    ),
                ));
            }
            if let Some(dep) = blocking_dependency(snap, t) {
                return Err(AppError::refused(
                    "blocked",
                    format!("{} waits for {dep}, which is not closed", t.id),
                    format!(
                        "finish or cancel {dep} first, or `jalon unlink {} DEPENDS_ON {dep}`",
                        t.id
                    ),
                ));
            }
            Ok(())
        }
        TaskOp::Release => {
            if t.status != IN_PROGRESS {
                return Err(AppError::invalid_state(
                    &t.id,
                    format!(
                        "only an `in_progress` task can be released, this one is `{}`",
                        t.status
                    ),
                ));
            }
            Ok(())
        }
        TaskOp::Done => {
            if !task_is_open(t) {
                return Err(AppError::invalid_state(
                    &t.id,
                    format!("only an open task can be done, this one is `{}`", t.status),
                ));
            }
            if let Some(dep) = blocking_dependency(snap, t) {
                return Err(AppError::refused(
                    "blocked",
                    format!("{} waits for {dep}, which is not closed", t.id),
                    format!("finish or cancel {dep} first"),
                ));
            }
            let open = open_children(snap, &t.id);
            if !open.is_empty() {
                return Err(AppError::refused(
                    "open_child",
                    format!("{} still has the open subtask {}", t.id, open.join(", ")),
                    "finish or cancel the subtasks first",
                ));
            }
            Ok(())
        }
        TaskOp::Cancel => {
            if !task_is_open(t) {
                return Err(AppError::invalid_state(
                    &t.id,
                    format!(
                        "only an open task can be cancelled, this one is `{}`",
                        t.status
                    ),
                ));
            }
            let open = open_children(snap, &t.id);
            if !open.is_empty() {
                return Err(AppError::refused(
                    "open_child",
                    format!("{} still has the open subtask {}", t.id, open.join(", ")),
                    "finish or cancel the subtasks first",
                ));
            }
            Ok(())
        }
        TaskOp::Reopen => {
            if task_is_open(t) {
                return Err(AppError::invalid_state(
                    &t.id,
                    format!(
                        "only a `done` or `cancelled` task can be reopened, this one is `{}`",
                        t.status
                    ),
                ));
            }
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionOp {
    Decide,
    Reject,
}

pub fn check_decision(d: &DecisionRec, op: DecisionOp) -> Result<(), AppError> {
    if d.status != "open" {
        return Err(AppError::refused(
            "invalid_state",
            format!(
                "{} is `{}` and cannot change; replace it with `jalon supersede`",
                d.id, d.status
            ),
            format!("jalon supersede {} \"<new title>\" --reason \"...\"", d.id),
        ));
    }
    let _ = op;
    Ok(())
}

/// Archiving rules of SPEC 5.5. `None` when the item may be archived.
pub fn archive_refusal(snap: &Snapshot, id: &str) -> Option<AppError> {
    // Archiving an archived item would only add a second event and touch the
    // item again: SPEC 5.5 lets an item be archived once.
    let archived = snap
        .task(id)
        .map(|t| t.archived)
        .or_else(|| snap.decision(id).map(|d| d.archived))
        .or_else(|| snap.process(id).map(|p| p.archived))
        .unwrap_or(false);
    if archived {
        return Some(AppError::refused(
            "not_archivable",
            format!("{id} is already archived"),
            "run `jalon unarchive` first, or leave it out",
        ));
    }
    if let Some(t) = snap.task(id) {
        if !task_is_closed(t) {
            return Some(AppError::refused(
                "not_archivable",
                format!(
                    "{id} is `{}`; only a done or cancelled task can be archived",
                    t.status
                ),
                "finish or cancel the task first",
            ));
        }
        return None;
    }
    if let Some(d) = snap.decision(id) {
        let superseded = is_superseded(snap, id);
        if d.status == "rejected" || superseded {
            return None;
        }
        return Some(AppError::refused(
            "not_archivable",
            format!("{id} is `{}` and still in force", d.status),
            "a decision in force stays in the brief; supersede it before archiving it",
        ));
    }
    if let Some(p) = snap.process(id) {
        if process_is_finished(p) {
            return None;
        }
        return Some(AppError::refused(
            "not_archivable",
            format!(
                "{id} is `{}`; only a finished process can be archived",
                p.status
            ),
            "wait for the process to end, or run `jalon kill {id}`",
        ));
    }
    Some(AppError::unknown_id(id))
}

pub fn is_interrupted(s: &SessionRec, now: i64, stale_minutes: i64) -> bool {
    s.status == "active" && now - s.last_activity > stale_minutes * 60_000
}

/// The `WHEN` value of SPEC 9.1, relative to `now`. Returns an absolute time in
/// milliseconds, or `None` when the value is not a duration, date or timestamp.
pub fn parse_when(value: &str, now: i64) -> Option<i64> {
    let v = value.trim();
    let unit = v.chars().last()?;
    if let Ok(number) = v[..v.len() - 1].parse::<i64>() {
        let ms = match unit {
            's' => 1_000,
            'm' => 60_000,
            'h' => 3_600_000,
            'd' => 86_400_000,
            _ => 0,
        };
        if ms > 0 && number >= 0 {
            return Some(now - number * ms);
        }
    }
    if v.len() == 10 {
        let d = parse_date(v, 0)?;
        return Some(d);
    }
    if v.len() >= 20 && v.ends_with('Z') {
        let (date, clock) = v.split_at(10);
        let clock = clock.trim_start_matches('T').trim_end_matches('Z');
        let mut parts = clock.split(':');
        let h: i64 = parts.next()?.parse().ok()?;
        let m: i64 = parts.next()?.parse().ok()?;
        let s: i64 = parts.next().unwrap_or("0").parse().ok()?;
        let day = parse_date(date, 0)?;
        return Some(day + h * 3_600_000 + m * 60_000 + s * 1_000);
    }
    None
}

/// Days from the Unix epoch for a `YYYY-MM-DD` date, in milliseconds at 00:00Z.
fn parse_date(v: &str, _unused: i64) -> Option<i64> {
    let mut parts = v.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400_000)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Ordering of SPEC 5.6 for tasks that are in progress.
pub fn sort_doing(snap: &Snapshot, tasks: &mut [TaskRec]) {
    tasks.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then(a.created_at.cmp(&b.created_at))
            .then(a.id.cmp(&b.id))
    });
    let _ = snap;
}

pub fn sort_ready(snap: &Snapshot, tasks: &mut Vec<TaskRec>) {
    let counts: Vec<usize> = tasks.iter().map(|t| unblock_count(snap, &t.id)).collect();
    let mut paired: Vec<(usize, TaskRec)> = counts.into_iter().zip(tasks.drain(..)).collect();
    paired.sort_by(|(ca, a), (cb, b)| {
        a.priority
            .cmp(&b.priority)
            .then(cb.cmp(ca))
            .then(a.created_at.cmp(&b.created_at))
            .then(a.id.cmp(&b.id))
    });
    *tasks = paired.into_iter().map(|(_, t)| t).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Edge, Meta};

    fn task(id: &str, status: &str) -> TaskRec {
        TaskRec {
            id: id.to_string(),
            title: id.to_string(),
            body: String::new(),
            status: status.to_string(),
            priority: 2,
            progress_note: String::new(),
            claimed_by: String::new(),
            archived: false,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn decision(id: &str, status: &str) -> DecisionRec {
        DecisionRec {
            id: id.to_string(),
            title: id.to_string(),
            body: String::new(),
            status: status.to_string(),
            reason: String::new(),
            archived: false,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn snap(
        tasks: Vec<TaskRec>,
        decisions: Vec<DecisionRec>,
        edges: Vec<(&str, &str, &str)>,
    ) -> Snapshot {
        Snapshot {
            tasks,
            decisions,
            edges: edges
                .into_iter()
                .map(|(f, k, t)| Edge {
                    from: f.to_string(),
                    kind: k.to_string(),
                    to: t.to_string(),
                })
                .collect(),
            meta: Meta::default(),
            ..Snapshot::default()
        }
    }

    #[test]
    fn a_todo_task_with_a_closed_dependency_is_ready() {
        let s = snap(
            vec![task("t-a", TODO), task("t-b", DONE)],
            vec![],
            vec![("t-a", schema::DEPENDS_ON, "t-b")],
        );
        assert!(is_ready(&s, s.task("t-a").unwrap()));
        assert!(!is_blocked(&s, s.task("t-a").unwrap()));
    }

    #[test]
    fn an_in_progress_task_with_an_open_dependency_is_blocked() {
        let s = snap(
            vec![task("t-a", IN_PROGRESS), task("t-b", TODO)],
            vec![],
            vec![("t-a", schema::DEPENDS_ON, "t-b")],
        );
        assert!(is_blocked(&s, s.task("t-a").unwrap()));
        assert!(check_task(&s, s.task("t-a").unwrap(), TaskOp::Done).is_err());
    }

    #[test]
    fn a_cancelled_dependency_does_not_block() {
        let s = snap(
            vec![task("t-a", TODO), task("t-b", CANCELLED)],
            vec![],
            vec![("t-a", schema::DEPENDS_ON, "t-b")],
        );
        assert!(!is_blocked(&s, s.task("t-a").unwrap()));
        assert_eq!(
            cancelled_dependency(&s, s.task("t-a").unwrap()),
            Some("t-b".to_string())
        );
    }

    #[test]
    fn taking_a_blocked_task_is_refused_with_blocked() {
        let s = snap(
            vec![task("t-a", TODO), task("t-b", TODO)],
            vec![],
            vec![("t-a", schema::DEPENDS_ON, "t-b")],
        );
        let err = check_task(&s, s.task("t-a").unwrap(), TaskOp::Take).unwrap_err();
        assert_eq!(err.code, "blocked");
    }

    #[test]
    fn a_parent_with_an_open_child_cannot_be_done() {
        let s = snap(
            vec![task("t-a", IN_PROGRESS), task("t-b", TODO)],
            vec![],
            vec![("t-b", schema::SUBTASK_OF, "t-a")],
        );
        let err = check_task(&s, s.task("t-a").unwrap(), TaskOp::Done).unwrap_err();
        assert_eq!(err.code, "open_child");
    }

    #[test]
    fn archiving_an_archived_item_is_refused() {
        let mut archived = task("t-a", DONE);
        archived.archived = true;
        let s = snap(vec![archived, task("t-b", DONE)], vec![], vec![]);
        let err = archive_refusal(&s, "t-a").expect("a refusal");
        assert_eq!(err.code, "not_archivable");
        // A closed item that is not archived yet is still accepted.
        assert!(archive_refusal(&s, "t-b").is_none());
    }

    #[test]
    fn a_cycle_is_found_at_each_length() {
        for chain in [vec!["t-a"], vec!["t-a", "t-b"], vec!["t-a", "t-b", "t-c"]] {
            let mut tasks = vec![task("t-x", TODO)];
            let mut edges: Vec<(&str, &str, &str)> = Vec::new();
            for id in &chain {
                tasks.push(task(id, TODO));
            }
            for w in chain.windows(2) {
                edges.push((w[0], schema::DEPENDS_ON, w[1]));
            }
            let last = *chain.last().unwrap();
            let s = snap(tasks, vec![], edges);
            assert!(cycle_path(&s, last, schema::DEPENDS_ON, "t-x").is_none());
            let s2 = snap(
                s.tasks.clone(),
                vec![],
                vec![
                    (last, schema::DEPENDS_ON, "t-x"),
                    ("t-x", schema::DEPENDS_ON, "t-a"),
                ]
                .into_iter()
                .chain(s.edges.iter().map(|e| {
                    (
                        Box::leak(e.from.clone().into_boxed_str()) as &str,
                        Box::leak(e.kind.clone().into_boxed_str()) as &str,
                        Box::leak(e.to.clone().into_boxed_str()) as &str,
                    )
                }))
                .collect(),
            );
            assert!(cycle_path(&s2, "t-a", schema::DEPENDS_ON, last).is_some());
        }
    }

    #[test]
    fn unblock_count_follows_chains() {
        let s = snap(
            vec![
                task("t-root", TODO),
                task("t-a", TODO),
                task("t-b", TODO),
                task("t-c", DONE),
            ],
            vec![],
            vec![
                ("t-a", schema::DEPENDS_ON, "t-root"),
                ("t-b", schema::DEPENDS_ON, "t-a"),
                ("t-c", schema::DEPENDS_ON, "t-root"),
            ],
        );
        assert_eq!(unblock_count(&s, "t-root"), 2);
    }

    #[test]
    fn a_decision_based_on_a_rejected_one_is_doubtful() {
        let s = snap(
            vec![],
            vec![decision("d-a", "decided"), decision("d-b", "rejected")],
            vec![("d-a", schema::BASED_ON, "d-b")],
        );
        assert_eq!(doubtful_on(&s, "d-a").as_deref(), Some("d-b"));
    }

    #[test]
    fn a_rejected_decision_is_named_before_a_superseded_one() {
        let s = snap(
            vec![],
            vec![
                decision("d-a", "decided"),
                decision("d-old", "decided"),
                decision("d-new", "decided"),
                decision("d-bad", "rejected"),
            ],
            vec![
                ("d-a", schema::BASED_ON, "d-bad"),
                ("d-a", schema::BASED_ON, "d-old"),
                ("d-new", schema::SUPERSEDES, "d-old"),
            ],
        );
        // A rejected decision stays in the brief; a superseded one does not.
        assert_eq!(doubtful_on(&s, "d-a").as_deref(), Some("d-bad"));
    }

    #[test]
    fn when_values() {
        let now = 1_700_000_000_000;
        assert_eq!(parse_when("30m", now), Some(now - 1_800_000));
        assert_eq!(parse_when("2h", now), Some(now - 7_200_000));
        assert_eq!(
            parse_when("2025-01-31", now),
            Some(days_from_civil(2025, 1, 31) * 86_400_000)
        );
        assert_eq!(
            parse_when("2025-01-31T14:30:00Z", now),
            Some(days_from_civil(2025, 1, 31) * 86_400_000 + 14 * 3_600_000 + 30 * 60_000)
        );
        assert_eq!(parse_when("soon", now), None);
        assert_eq!(parse_when("3w", now), None);
    }

    #[test]
    fn civil_round_trip() {
        for day in [0, 1, 19_000, 20_000] {
            let (y, m, d) = civil_from_days(day);
            assert_eq!(days_from_civil(y, m, d), day);
        }
    }
}
