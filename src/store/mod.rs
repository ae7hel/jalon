//! Discovery, open and close of the store, initialization, backup, restore,
//! export and the schema version check (SPEC 3).

pub mod events;
pub mod lock;
pub mod query;
pub mod schema;

use std::fs;
use std::path::{Path, PathBuf};

use relate::{Connection, Database, DurabilityMode, OpenOptions};

use crate::error::AppError;
use crate::model::{self, Snapshot};
use crate::store::lock::LockGuard;

pub const STORE_DIR: &str = ".jalon";
pub const STORE_FILE: &str = "graph.rl";

#[derive(Debug, Clone)]
pub struct Store {
    pub root: PathBuf,
    pub path: PathBuf,
    pub lock_path: PathBuf,
    pub explicit: bool,
}

impl Store {
    /// SPEC 3.5: `--store` or `JALON_STORE` names the store, otherwise walk up
    /// from the current directory to the `.jalon/` directory.
    pub fn discover(explicit: Option<String>) -> Result<Store, AppError> {
        let cwd = std::env::current_dir().map_err(|e| {
            AppError::store(
                "store_missing",
                format!("cannot read the current directory: {e}"),
                "run jalon from a project directory",
            )
        })?;
        if let Some(name) = explicit {
            let path = PathBuf::from(&name);
            let path = if path.is_absolute() {
                path
            } else {
                cwd.join(path)
            };
            let lock_path = PathBuf::from(format!("{}.lock", path.to_string_lossy()));
            return Ok(Store {
                root: cwd,
                path,
                lock_path,
                explicit: true,
            });
        }
        let mut dir = cwd.clone();
        loop {
            let candidate = dir.join(STORE_DIR);
            if candidate.is_dir() {
                let path = candidate.join(STORE_FILE);
                let lock_path = candidate.join("lock");
                return Ok(Store {
                    root: dir,
                    path,
                    lock_path,
                    explicit: false,
                });
            }
            if !dir.pop() {
                break;
            }
        }
        Err(AppError::store(
            "store_missing",
            "no .jalon/ directory was found from the current directory upward",
            "run `jalon init` to create a store in this directory",
        ))
    }

    /// The store of a new project: the current directory, even before `.jalon/`
    /// exists (SPEC 3.5, `jalon init`).
    pub fn for_init(explicit: Option<String>) -> Store {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        if let Some(name) = explicit {
            let path = PathBuf::from(&name);
            let path = if path.is_absolute() {
                path
            } else {
                cwd.join(path)
            };
            let lock_path = PathBuf::from(format!("{}.lock", path.to_string_lossy()));
            return Store {
                root: cwd,
                path,
                lock_path,
                explicit: true,
            };
        }
        Store {
            path: cwd.join(STORE_DIR).join(STORE_FILE),
            lock_path: cwd.join(STORE_DIR).join("lock"),
            root: cwd,
            explicit: false,
        }
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// The `.bak`, `.corrupt` and `.premigrate` siblings of the store.
    pub fn sibling(&self, suffix: &str) -> PathBuf {
        PathBuf::from(format!("{}.{suffix}", self.path.to_string_lossy()))
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.path
            .parent()
            .map(|p| p.join("logs"))
            .unwrap_or_else(|| PathBuf::from("logs"))
    }

    /// The path written into a Process node's `log_path`.
    pub fn log_path_of(&self, process_id: &str) -> String {
        if self.explicit {
            format!("logs/{process_id}.log")
        } else {
            format!("{STORE_DIR}/logs/{process_id}.log")
        }
    }

    pub fn display_path(&self) -> String {
        match self.path.strip_prefix(&self.root) {
            Ok(rel) => rel.to_string_lossy().to_string(),
            Err(_) => self.path.to_string_lossy().to_string(),
        }
    }

    pub fn lock(&self, timeout_ms: u64) -> Result<LockGuard, AppError> {
        LockGuard::acquire(&self.lock_path, timeout_ms)
    }

    /// Opens the store, in `full` durability mode (SPEC 3.7).
    pub fn open(&self) -> Result<Db, AppError> {
        if !self.exists() {
            return Err(AppError::store(
                "store_missing",
                format!("the store {} does not exist", self.display_path()),
                "run `jalon init` to create it",
            ));
        }
        let uri = self.path.to_string_lossy().to_string();
        let options = OpenOptions {
            durability_mode: Some(DurabilityMode::Full),
            ..OpenOptions::default()
        };
        let database = Database::open_with(&uri, options)?;
        let conn = database.connect()?;
        Ok(Db { database, conn })
    }

    pub fn load(&self, db: &mut Db) -> Result<Snapshot, AppError> {
        model::load(&mut db.conn)
    }

    /// `jalon init`: creates the store, the constraints, the indexes and the
    /// Meta node. Idempotent (SPEC 4.7, 9.4).
    pub fn init(&self, from: Option<&Path>) -> Result<String, AppError> {
        if self.exists() {
            if from.is_some() {
                return Err(AppError::refused(
                    "file_exists",
                    format!("{} already exists", self.display_path()),
                    "`--from` only creates a new store; remove the store or use another directory",
                ));
            }
            let mut db = self.open()?;
            ensure_meta(&mut db.conn)?;
            self.ensure_gitignore()?;
            return Ok(format!("ok: verified {}", self.display_path()));
        }
        if let Some(source) = from {
            if !source.is_file() {
                return Err(AppError::store(
                    "store_missing",
                    format!("{} does not exist", source.display()),
                    "check the path given to `--from`",
                ));
            }
            if let Some(parent) = self.path.parent() {
                fs::create_dir_all(parent).map_err(copy_error)?;
            }
            fs::copy(source, &self.path).map_err(copy_error)?;
            let mut db = self.open()?;
            migrate(&self.path, &mut db.conn)?;
            self.ensure_gitignore()?;
            return Ok(format!(
                "ok: initialized {} from {}",
                self.display_path(),
                source.display()
            ));
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(copy_error)?;
        }
        let mut db = self.open_or_create()?;
        ensure_meta(&mut db.conn)?;
        self.ensure_gitignore()?;
        Ok(format!("ok: initialized {}", self.display_path()))
    }

    fn open_or_create(&self) -> Result<Db, AppError> {
        let uri = self.path.to_string_lossy().to_string();
        let options = OpenOptions {
            durability_mode: Some(DurabilityMode::Full),
            ..OpenOptions::default()
        };
        let database = Database::open_with(&uri, options)?;
        let conn = database.connect()?;
        Ok(Db { database, conn })
    }

    fn ensure_gitignore(&self) -> Result<(), AppError> {
        let file = self.root.join(".gitignore");
        if !file.is_file() {
            return Ok(());
        }
        let text = fs::read_to_string(&file).unwrap_or_default();
        let mut missing: Vec<&str> = Vec::new();
        for line in [".jalon/*", "!.jalon/graph.rl"] {
            if !text.lines().any(|l| l.trim_end() == line) {
                missing.push(line);
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let mut add = String::new();
        if !text.is_empty() && !text.ends_with('\n') {
            add.push('\n');
        }
        for line in missing {
            add.push_str(line);
            add.push('\n');
        }
        let mut content = text;
        content.push_str(&add);
        fs::write(&file, content).map_err(copy_error)?;
        Ok(())
    }

    /// Copies the closed store to `.jalon/graph.rl.bak` (SPEC 3.7).
    pub fn backup(&self) -> Result<(), AppError> {
        let target = self.sibling("bak");
        fs::copy(&self.path, &target).map_err(copy_error)?;
        Ok(())
    }

    /// Replaces the store with the backup, keeping the replaced one as
    /// `.corrupt` (SPEC 3.7).
    pub fn restore(&self) -> Result<(), AppError> {
        let backup = self.sibling("bak");
        if !backup.is_file() {
            return Err(AppError::refused(
                "backup_missing",
                format!("{} does not exist", backup.display()),
                "a backup is written by `jalon end`; there is none to restore",
            ));
        }
        if self.exists() {
            fs::copy(&self.path, self.sibling("corrupt")).map_err(copy_error)?;
        }
        fs::copy(&backup, &self.path).map_err(copy_error)?;
        Ok(())
    }

    /// `jalon export FILE`: a copy with the changes of SPEC 3.8, each with its
    /// `status` event (session `system`).
    pub fn export(&self, target: &Path, now: i64) -> Result<(), AppError> {
        if target.extension().and_then(|e| e.to_str()) != Some("rl") {
            return Err(AppError::invalid_value(
                "the export path must end in .rl".to_string(),
            ));
        }
        if target.exists() {
            return Err(AppError::refused(
                "file_exists",
                format!("{} already exists", target.display()),
                "choose a path that does not exist yet",
            ));
        }
        fs::copy(&self.path, target).map_err(copy_error)?;
        let uri = target.to_string_lossy().to_string();
        let mut db = Db::open_new(&uri)?;
        let snap = model::load(&mut db.conn)?;
        let mut next_seq = snap.meta.next_seq;
        db.conn.begin()?;
        for p in snap.processes.iter().filter(|p| p.status == "running") {
            set_status(&mut db.conn, "Process", &p.id, "lost", now)?;
            events::write(
                &mut db.conn,
                &mut next_seq,
                "status",
                &p.id,
                "system",
                "running -> lost",
                now,
            )?;
        }
        for s in snap.sessions.iter().filter(|s| s.status == "active") {
            set_status(&mut db.conn, "Session", &s.id, "ended", now)?;
            let mut p = query::params();
            query::put_int(&mut p, "now", now);
            query::put_str(&mut p, "id", &s.id);
            db.conn
                .query_with_params("MATCH (s:Session {id: $id}) SET s.ended_at = $now", p)?;
            events::write(
                &mut db.conn,
                &mut next_seq,
                "status",
                &s.id,
                "system",
                "active -> ended",
                now,
            )?;
        }
        db.conn.commit()?;
        Ok(())
    }
}

const Q_SET_STATUS: &str = "MATCH (n) WHERE n.id = $id SET n.status = $status, n.updated_at = $now";

fn set_status(
    conn: &mut Connection,
    _label: &str,
    id: &str,
    status: &str,
    now: i64,
) -> Result<(), AppError> {
    let mut p = query::params();
    query::put_str(&mut p, "id", id);
    query::put_str(&mut p, "status", status);
    query::put_int(&mut p, "now", now);
    conn.query_with_params(Q_SET_STATUS, p)?;
    Ok(())
}

pub struct Db {
    pub database: Database,
    pub conn: Connection,
}

impl Db {
    fn open_new(uri: &str) -> Result<Db, AppError> {
        let options = OpenOptions {
            durability_mode: Some(DurabilityMode::Full),
            ..OpenOptions::default()
        };
        let database = Database::open_with(uri, options)?;
        let conn = database.connect()?;
        Ok(Db { database, conn })
    }
}

pub fn copy_error(e: std::io::Error) -> AppError {
    AppError::store(
        "store_problem",
        format!("file operation failed: {e}"),
        "check that the project directory is readable and writable",
    )
}

fn ensure_meta(conn: &mut Connection) -> Result<(), AppError> {
    for statement in schema::INIT_STATEMENTS {
        conn.query(statement)?;
    }
    let existing = conn.query("MATCH (m:Meta) RETURN count(m) AS n")?;
    let count = existing
        .rows
        .first()
        .map(|r| query::int(&r[0]))
        .unwrap_or(0);
    if count == 0 {
        let now = crate::output::now_ms();
        let mut p = query::params();
        query::put_int(&mut p, "version", schema::SCHEMA_VERSION);
        query::put_str(&mut p, "pid", &model::ids::project_id());
        query::put_int(&mut p, "now", now);
        query::put_int(&mut p, "seq", 1);
        conn.query_with_params(
            "CREATE (:Meta {schema_version: $version, project_id: $pid, created_at: $now, next_seq: $seq})",
            p,
        )?;
    }
    Ok(())
}

/// Refuses a store with a newer schema version (SPEC 3.9). Version 1 is the
/// only version that exists, so there is nothing to migrate yet.
pub fn migrate(path: &Path, conn: &mut Connection) -> Result<(), AppError> {
    let result = conn.query("MATCH (m:Meta) RETURN m.schema_version AS v")?;
    let version = result.rows.first().map(|r| query::int(&r[0])).unwrap_or(0);
    if version > schema::SCHEMA_VERSION {
        return Err(AppError::store(
            "schema_unsupported",
            format!(
                "{} has schema version {version}, newer than {} supported by this jalon",
                path.display(),
                schema::SCHEMA_VERSION
            ),
            "use a newer jalon to open this store",
        ));
    }
    if version < schema::SCHEMA_VERSION {
        let now = crate::output::now_ms();
        let mut p = query::params();
        query::put_int(&mut p, "version", schema::SCHEMA_VERSION);
        conn.query_with_params("MATCH (m:Meta) SET m.schema_version = $version", p)?;
        let mut next = conn
            .query("MATCH (m:Meta) RETURN m.next_seq AS s")?
            .rows
            .first()
            .map(|r| query::int(&r[0]))
            .unwrap_or(1);
        let target = "Meta".to_string();
        events::write(
            conn,
            &mut next,
            "migrated",
            &target,
            "system",
            &format!("{version} -> {}", schema::SCHEMA_VERSION),
            now,
        )?;
    }
    Ok(())
}
