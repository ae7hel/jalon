//! `add task`, `set`, `take`, `release`, `done`, `cancel`, `reopen`
//! (SPEC 5.3, 9.6).

use crate::cli::{AddKind, SetArgs};
use crate::commands::{
    add_link, create_node, ensure_decision, ensure_task, has_control, id_list, session_id,
    touch_file, validate_body, validate_priority, validate_title, Ctx,
};
use crate::error::AppError;
use crate::model::rules::{check_task, task_is_closed, TaskOp};
use crate::model::{ids, TaskRec};
use crate::output::{self, ok_line};
use crate::store::query;
use crate::store::schema;

const Q_TASK: &str = "CREATE (:Task {id: $id, title: $title, body: $body, status: 'todo', \
     priority: $priority, progress_note: '', claimed_by: '', archived: false, \
     created_at: $now, updated_at: $now})";
const Q_STATUS: &str = "MATCH (t:Task {id: $id}) SET t.status = $status, t.claimed_by = '', \
     t.updated_at = $now";
const Q_NOTE: &str = "MATCH (t:Task {id: $id}) SET t.progress_note = $note, t.updated_at = $now";
const Q_CLAIM: &str = "MATCH (t:Task {id: $id}) SET t.claimed_by = $session, t.updated_at = $now";
const Q_RELEASE: &str = "MATCH (t:Task {id: $id}) SET t.claimed_by = '', t.updated_at = $now";
const Q_REOPEN: &str = "MATCH (t:Task {id: $id}) SET t.status = 'todo', t.claimed_by = '', \
     t.archived = false, t.updated_at = $now";
const Q_TITLE: &str = "MATCH (t:Task {id: $id}) SET t.title = $value, t.updated_at = $now";
const Q_BODY: &str = "MATCH (t:Task {id: $id}) SET t.body = $value, t.updated_at = $now";
const Q_PRIORITY: &str = "MATCH (t:Task {id: $id}) SET t.priority = $value, t.updated_at = $now";
const Q_D_TITLE: &str = "MATCH (d:Decision {id: $id}) SET d.title = $value, d.updated_at = $now";
const Q_D_BODY: &str = "MATCH (d:Decision {id: $id}) SET d.body = $value, d.updated_at = $now";

pub fn add(ctx: &mut Ctx, kind: AddKind) -> Result<(), AppError> {
    let AddKind::Task {
        title,
        body,
        priority,
        depends_on,
        parent,
        based_on,
        files,
        session,
    } = kind
    else {
        return Err(AppError::usage("not a task", "run `jalon add task TITLE`"));
    };
    let writer = session_id(ctx, session.as_deref())?;
    let title = validate_title(&title)?;
    let priority = validate_priority(priority)?;
    let body = body.unwrap_or_default();
    validate_body(&body)?;

    let deps = depends_on.map(|v| id_list(&v)).unwrap_or_default();
    for dep in &deps {
        ensure_task(&ctx.snap, dep)?;
    }
    if let Some(parent_id) = &parent {
        let p = ensure_task(&ctx.snap, parent_id)?;
        if task_is_closed(p) {
            return Err(AppError::invalid_state(
                parent_id,
                "a closed task cannot receive a new subtask",
            ));
        }
    }
    let decisions = based_on.map(|v| id_list(&v)).unwrap_or_default();
    for d in &decisions {
        ensure_decision(&ctx.snap, d)?;
    }
    let paths = match files {
        Some(v) => crate::commands::normalize_paths(&ctx.store.root, &v)?,
        None => Vec::new(),
    };

    let id = ids::task(&ctx.snap.all_ids());
    let mut p = query::params();
    query::put_str(&mut p, "id", &id);
    query::put_str(&mut p, "title", &title);
    query::put_str(&mut p, "body", &body);
    query::put_int(&mut p, "priority", priority);
    query::put_int(&mut p, "now", ctx.now);
    create_node(ctx, Q_TASK, p, &id)?;
    ctx.event_as("created", &id, &writer, &title)?;
    ctx.snap.tasks.push(TaskRec {
        id: id.clone(),
        title: title.clone(),
        body,
        status: "todo".to_string(),
        priority,
        progress_note: String::new(),
        claimed_by: String::new(),
        archived: false,
        created_at: ctx.now,
        updated_at: ctx.now,
    });
    for dep in &deps {
        add_link(ctx, &id, schema::DEPENDS_ON, dep)?;
    }
    if let Some(parent_id) = &parent {
        add_link(ctx, &id, schema::SUBTASK_OF, parent_id)?;
    }
    for d in &decisions {
        add_link(ctx, &id, schema::BASED_ON, d)?;
    }
    for path in &paths {
        touch_file(ctx, &id, path)?;
    }
    ctx.touch()?;
    ok_line("added", &id);
    if paths.is_empty() && deps.is_empty() {
        output::hint(&format!("no files linked; jalon set {id} --files <path>"));
    }
    Ok(())
}

pub fn set(ctx: &mut Ctx, args: SetArgs) -> Result<(), AppError> {
    let writer = session_id(ctx, args.session.as_deref())?;
    if args.title.is_none()
        && args.body.is_none()
        && args.priority.is_none()
        && args.note.is_none()
        && args.files.is_none()
    {
        return Err(AppError::usage(
            "`set` needs at least one of --title, --body, --priority, --note, --files",
            "run `jalon set ID --files src/a.rs,src/b.rs`",
        ));
    }
    if let Some(t) = ctx.snap.task(&args.id).cloned() {
        let mut changed: Vec<&str> = Vec::new();
        if let Some(title) = &args.title {
            let title = validate_title(title)?;
            let mut p = query::params();
            query::put_str(&mut p, "id", &t.id);
            query::put_str(&mut p, "value", &title);
            query::put_int(&mut p, "now", ctx.now);
            ctx.exec(Q_TITLE, p)?;
            changed.push("title");
        }
        if let Some(body) = &args.body {
            validate_body(body)?;
            let mut p = query::params();
            query::put_str(&mut p, "id", &t.id);
            query::put_str(&mut p, "value", body);
            query::put_int(&mut p, "now", ctx.now);
            ctx.exec(Q_BODY, p)?;
            changed.push("body");
        }
        if let Some(priority) = args.priority {
            let priority = validate_priority(Some(priority))?;
            let mut p = query::params();
            query::put_str(&mut p, "id", &t.id);
            query::put_int(&mut p, "value", priority);
            query::put_int(&mut p, "now", ctx.now);
            ctx.exec(Q_PRIORITY, p)?;
            changed.push("priority");
        }
        if let Some(note) = &args.note {
            if has_control(note) || note.chars().count() > 200 {
                return Err(AppError::invalid_value(
                    "a progress note is one line of up to 200 characters, with no control character"
                        .to_string(),
                ));
            }
            let mut p = query::params();
            query::put_str(&mut p, "id", &t.id);
            query::put_str(&mut p, "note", note);
            query::put_int(&mut p, "now", ctx.now);
            ctx.exec(Q_NOTE, p)?;
            changed.push("progress_note");
        }
        if let Some(files) = &args.files {
            let paths = crate::commands::normalize_paths(&ctx.store.root, files)?;
            for path in &paths {
                touch_file(ctx, &t.id, path)?;
            }
            changed.push("files");
        }
        if changed.is_empty() {
            return Err(AppError::usage(
                "no option to change was given",
                "use --title, --body, --priority, --note or --files",
            ));
        }
        ctx.event_as("edited", &t.id, &writer, &changed.join(", "))?;
        ctx.touch()?;
        ok_line("updated", &t.id);
        return Ok(());
    }
    if let Some(d) = ctx.snap.decision(&args.id).cloned() {
        if d.status != "open" {
            return Err(AppError::refused(
                "immutable",
                format!(
                    "{} is `{}`; a decided or rejected decision never changes",
                    d.id, d.status
                ),
                format!("jalon supersede {} \"<new title>\" --reason \"...\"", d.id),
            ));
        }
        if args.priority.is_some() || args.note.is_some() || args.files.is_some() {
            return Err(AppError::refused(
                "wrong_type",
                "a decision has no priority, progress note or files",
                "use --title and --body on a decision",
            ));
        }
        let mut changed: Vec<&str> = Vec::new();
        if let Some(title) = &args.title {
            let title = validate_title(title)?;
            let mut p = query::params();
            query::put_str(&mut p, "id", &d.id);
            query::put_str(&mut p, "value", &title);
            query::put_int(&mut p, "now", ctx.now);
            ctx.exec(Q_D_TITLE, p)?;
            changed.push("title");
        }
        if let Some(body) = &args.body {
            validate_body(body)?;
            let mut p = query::params();
            query::put_str(&mut p, "id", &d.id);
            query::put_str(&mut p, "value", body);
            query::put_int(&mut p, "now", ctx.now);
            ctx.exec(Q_D_BODY, p)?;
            changed.push("body");
        }
        ctx.event_as("edited", &d.id, &writer, &changed.join(", "))?;
        ctx.touch()?;
        ok_line("updated", &d.id);
        return Ok(());
    }
    if ctx.snap.process(&args.id).is_some() || ctx.snap.session(&args.id).is_some() {
        return Err(AppError::wrong_type(&args.id, "task or open decision"));
    }
    Err(AppError::unknown_id(&args.id))
}

fn transition(ctx: &mut Ctx, id: &str, status: &str) -> Result<(), AppError> {
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_str(&mut p, "status", status);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_STATUS, p)?;
    Ok(())
}

fn note(ctx: &mut Ctx, id: &str, value: &str) -> Result<(), AppError> {
    if has_control(value) || value.chars().count() > 200 {
        return Err(AppError::invalid_value(
            "a progress note is one line of up to 200 characters".to_string(),
        ));
    }
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_str(&mut p, "note", value);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_NOTE, p)?;
    Ok(())
}

pub fn take(ctx: &mut Ctx, id: &str, session: Option<&str>) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let task = ensure_task(&ctx.snap, id)?.clone();
    check_task(&ctx.snap, &task, TaskOp::Take)?;
    transition(ctx, id, "in_progress")?;
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_str(&mut p, "session", &writer);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_CLAIM, p)?;
    ctx.event_as(
        "status",
        id,
        &writer,
        &format!("{} -> in_progress", task.status),
    )?;
    ctx.touch()?;
    ok_line("took", id);
    Ok(())
}

pub fn release(
    ctx: &mut Ctx,
    id: &str,
    note_text: Option<&str>,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let task = ensure_task(&ctx.snap, id)?.clone();
    check_task(&ctx.snap, &task, TaskOp::Release)?;
    transition(ctx, id, "todo")?;
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_RELEASE, p)?;
    if let Some(n) = note_text {
        note(ctx, id, n)?;
        ctx.event_as("edited", id, &writer, "progress_note")?;
    }
    ctx.event_as("status", id, &writer, "in_progress -> todo")?;
    ctx.touch()?;
    ok_line("released", id);
    Ok(())
}

pub fn done(
    ctx: &mut Ctx,
    id: &str,
    note_text: Option<&str>,
    next: Option<&str>,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let task = ensure_task(&ctx.snap, id)?.clone();
    check_task(&ctx.snap, &task, TaskOp::Done)?;
    if let Some(next_id) = next {
        let next_task = ensure_task(&ctx.snap, next_id)?.clone();
        if next_task.id == task.id {
            return Err(AppError::invalid_value(
                "--next cannot name the task being done".to_string(),
            ));
        }
        if next_task.status != "todo" || next_task.archived {
            return Err(AppError::invalid_state(
                next_id,
                format!(
                    "only a ready task can be taken, this one is `{}`",
                    next_task.status
                ),
            ));
        }
        // The two writes share one transaction (SPEC 9.6): the task being done
        // counts as closed when the next task is checked, otherwise
        // `done --next` could never move along a chain of dependencies.
        for dep in ctx.snap.out(next_id, schema::DEPENDS_ON) {
            if dep == id {
                continue;
            }
            let closed = ctx
                .snap
                .task(&dep)
                .map(crate::model::rules::task_is_closed)
                .unwrap_or(false);
            if !closed {
                return Err(AppError::refused(
                    "blocked",
                    format!("{next_id} waits for {dep}, which is not closed"),
                    format!("finish or cancel {dep} first"),
                ));
            }
        }
    }
    transition(ctx, id, "done")?;
    if let Some(n) = note_text {
        note(ctx, id, n)?;
        ctx.event_as("edited", id, &writer, "progress_note")?;
    }
    ctx.event_as("status", id, &writer, &format!("{} -> done", task.status))?;
    if let Some(next_id) = next {
        transition(ctx, next_id, "in_progress")?;
        let mut p = query::params();
        query::put_str(&mut p, "id", next_id);
        query::put_str(&mut p, "session", &writer);
        query::put_int(&mut p, "now", ctx.now);
        ctx.exec(Q_CLAIM, p)?;
        ctx.event_as("status", next_id, &writer, "todo -> in_progress")?;
    }
    ctx.touch()?;
    match next {
        Some(next_id) => ok_line("done", &format!("{id}, took {next_id}")),
        None => ok_line("done", id),
    }
    Ok(())
}

pub fn cancel(
    ctx: &mut Ctx,
    id: &str,
    reason: Option<&str>,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let task = ensure_task(&ctx.snap, id)?.clone();
    check_task(&ctx.snap, &task, TaskOp::Cancel)?;
    transition(ctx, id, "cancelled")?;
    let detail = match reason {
        Some(r) => format!("{} -> cancelled: {r}", task.status),
        None => format!("{} -> cancelled", task.status),
    };
    ctx.event_as("status", id, &writer, &detail)?;
    ctx.touch()?;
    ok_line("cancelled", id);
    Ok(())
}

pub fn reopen(
    ctx: &mut Ctx,
    id: &str,
    note_text: Option<&str>,
    session: Option<&str>,
) -> Result<(), AppError> {
    let writer = session_id(ctx, session)?;
    let task = ensure_task(&ctx.snap, id)?.clone();
    check_task(&ctx.snap, &task, TaskOp::Reopen)?;
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_int(&mut p, "now", ctx.now);
    ctx.exec(Q_REOPEN, p)?;
    if let Some(n) = note_text {
        note(ctx, id, n)?;
        ctx.event_as("edited", id, &writer, "progress_note")?;
    }
    ctx.event_as("status", id, &writer, &format!("{} -> todo", task.status))?;
    ctx.touch()?;
    ok_line("reopened", id);
    Ok(())
}
