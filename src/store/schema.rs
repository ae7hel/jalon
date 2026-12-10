//! The fixed mapping of SPEC 4.7: labels, relationship types, property names,
//! constraints, indexes and initialization statements.
//!
//! These are the only places where a label, a relationship type or a property
//! name is written. Everything else uses these constants or a query constant.

pub const TASK: &str = "Task";
pub const DECISION: &str = "Decision";
pub const PROCESS: &str = "Process";
pub const SESSION: &str = "Session";
pub const FILE: &str = "File";
pub const EVENT: &str = "Event";
pub const META: &str = "Meta";

pub const DEPENDS_ON: &str = "DEPENDS_ON";
pub const SUBTASK_OF: &str = "SUBTASK_OF";
pub const BASED_ON: &str = "BASED_ON";
pub const SUPERSEDES: &str = "SUPERSEDES";
pub const SERVES: &str = "SERVES";
pub const TOUCHES: &str = "TOUCHES";
pub const CREATED: &str = "CREATED";

pub const RELATIONSHIPS: [&str; 7] = [
    DEPENDS_ON, SUBTASK_OF, BASED_ON, SUPERSEDES, SERVES, TOUCHES, CREATED,
];

pub const SCHEMA_VERSION: i64 = 1;

/// The `relate` release linked into this executable (SPEC 9.4, `info`).
pub const RELATE_VERSION: &str = "1.6";

/// Statements run by `jalon init`. Each is idempotent.
pub const INIT_STATEMENTS: [&str; 11] = [
    "CREATE CONSTRAINT task_id IF NOT EXISTS FOR (n:Task) REQUIRE n.id IS UNIQUE",
    "CREATE CONSTRAINT decision_id IF NOT EXISTS FOR (n:Decision) REQUIRE n.id IS UNIQUE",
    "CREATE CONSTRAINT process_id IF NOT EXISTS FOR (n:Process) REQUIRE n.id IS UNIQUE",
    "CREATE CONSTRAINT session_id IF NOT EXISTS FOR (n:Session) REQUIRE n.id IS UNIQUE",
    "CREATE CONSTRAINT file_path IF NOT EXISTS FOR (n:File) REQUIRE n.path IS UNIQUE",
    "CREATE CONSTRAINT event_seq IF NOT EXISTS FOR (n:Event) REQUIRE n.seq IS UNIQUE",
    "CREATE INDEX task_status IF NOT EXISTS FOR (n:Task) ON (n.status)",
    "CREATE INDEX decision_status IF NOT EXISTS FOR (n:Decision) ON (n.status)",
    "CREATE INDEX process_status IF NOT EXISTS FOR (n:Process) ON (n.status)",
    "CREATE INDEX event_target IF NOT EXISTS FOR (n:Event) ON (n.target)",
    "CREATE INDEX event_session IF NOT EXISTS FOR (n:Event) ON (n.session)",
];

/// The constraint names `jalon doctor` expects, with the label they guard.
pub const CONSTRAINTS: [(&str, &str); 6] = [
    ("task_id", TASK),
    ("decision_id", DECISION),
    ("process_id", PROCESS),
    ("session_id", SESSION),
    ("file_path", FILE),
    ("event_seq", EVENT),
];

/// The index names `jalon doctor` expects, with the label they cover.
pub const INDEXES: [(&str, &str); 5] = [
    ("task_status", TASK),
    ("decision_status", DECISION),
    ("process_status", PROCESS),
    ("event_target", EVENT),
    ("event_session", EVENT),
];
