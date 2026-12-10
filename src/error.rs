//! Error codes, messages and exit codes of SPEC 9.2 and 9.3.
//!
//! Every failure of Jalon is one `AppError`: a stable code, a message, a fix
//! line and the exit code. Nothing is printed here; `src/output.rs` does.

use std::fmt;

#[derive(Debug, Clone)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
    pub fix: String,
    pub exit: i32,
    pub retryable: bool,
    /// The id the error is about, when there is one: it lets the dispatcher
    /// add the closest ids to the message (SPEC 9.3).
    pub subject: Option<String>,
}

impl AppError {
    /// Exit code 1: a rule of the specification forbids the command.
    pub fn refused(code: &'static str, message: impl Into<String>, fix: impl Into<String>) -> Self {
        AppError {
            code,
            message: message.into(),
            fix: fix.into(),
            exit: 1,
            retryable: false,
            subject: None,
        }
    }

    /// Exit code 2: unknown command or option, or missing argument.
    pub fn usage(message: impl Into<String>, fix: impl Into<String>) -> Self {
        AppError {
            code: "usage",
            message: message.into(),
            fix: fix.into(),
            exit: 2,
            retryable: false,
            subject: None,
        }
    }

    /// Exit code 3: no store, unreadable store, unsupported schema version.
    pub fn store(code: &'static str, message: impl Into<String>, fix: impl Into<String>) -> Self {
        AppError {
            code,
            message: message.into(),
            fix: fix.into(),
            exit: 3,
            retryable: false,
            subject: None,
        }
    }

    /// Exit code 4: the lock was not obtained in time.
    pub fn busy(timeout_ms: u64) -> Self {
        AppError {
            code: "store_busy",
            message: format!("the store stayed locked for {timeout_ms} ms"),
            fix: "retry in a moment; another jalon command is writing".to_string(),
            exit: 4,
            retryable: true,
            subject: None,
        }
    }

    pub fn unknown_id(id: &str) -> Self {
        let mut error = AppError::refused(
            "unknown_id",
            format!("no node has the id '{id}'"),
            "run `jalon list` or `jalon show <id>` to find the right id",
        );
        error.subject = Some(id.to_string());
        error
    }

    pub fn wrong_type(id: &str, expected: &str) -> Self {
        AppError::refused(
            "wrong_type",
            format!("'{id}' is not a {expected}"),
            format!("give the id of a {expected}"),
        )
    }

    pub fn invalid_state(id: &str, message: impl AsRef<str>) -> Self {
        AppError::refused(
            "invalid_state",
            format!("{id}: {}", message.as_ref()),
            "run `jalon show <id>` to see the current state",
        )
    }

    pub fn invalid_value(message: impl Into<String>) -> Self {
        AppError::refused(
            "invalid_value",
            message,
            "check `jalon <command> --help` for the accepted values",
        )
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AppError {}

impl From<relate::Error> for AppError {
    fn from(e: relate::Error) -> Self {
        AppError::store(
            "store_problem",
            format!("the store could not be read or written: {e}"),
            "check that .jalon/graph.rl exists and is readable, or run `jalon doctor`",
        )
    }
}
