//! The command line of SPEC 9: every command, every option, and `--help`.

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "jalon",
    version,
    // SPEC 9.1: --version belongs to every command, not only the top level.
    propagate_version = true,
    // SPEC 9.1: --store, --json, --help and --version belong to `help` too, so
    // it is a command of our own instead of clap's built-in subcommand.
    disable_help_subcommand = true,
    about = "Keep the state of agent work in one graph file",
    after_help = "Run `jalon help <command>` or `jalon <command> --help` for the options of a command."
)]
pub struct Cli {
    /// Path of the store (same as JALON_STORE)
    #[arg(long, global = true, value_name = "PATH")]
    pub store: Option<String>,

    /// Print one JSON object instead of text (SPEC 9.1)
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create the store of this project
    Init {
        #[arg(long, value_name = "FILE")]
        from: Option<String>,
        #[arg(long = "agent-file", value_name = "PATH")]
        agent_file: Option<String>,
    },
    /// Print facts about the store
    Info,
    /// Check the store and report
    Doctor {
        #[arg(long = "agent-file", value_name = "PATH")]
        agent_file: Option<String>,
    },
    /// Write a clean copy of the store
    Export { file: String },
    /// Replace the store with its backup
    Restore,
    /// Start a session and print the brief
    Start(StartArgs),
    /// Print the brief without starting a session
    Brief {
        #[arg(long)]
        small: bool,
        #[arg(long)]
        full: bool,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// End the current session
    End {
        #[arg(long)]
        kill: bool,
        #[arg(long)]
        detach: bool,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Refresh the session's last activity
    Ping {
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Add a task or a decision
    Add {
        #[command(subcommand)]
        kind: AddKind,
    },
    /// Change the properties of a task or an open decision
    Set(SetArgs),
    /// Take a ready task
    Take {
        id: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Release a task in progress
    Release {
        id: String,
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Finish a task
    Done {
        id: String,
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        #[arg(long, value_name = "ID")]
        next: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Cancel a task
    Cancel {
        id: String,
        #[arg(long, value_name = "TEXT")]
        reason: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Reopen a closed task
    Reopen {
        id: String,
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Decide an open decision
    Decide {
        id: String,
        #[arg(long, value_name = "TEXT")]
        reason: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Reject an open decision
    Reject {
        id: String,
        #[arg(long, value_name = "TEXT")]
        reason: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Replace a decision with a new one
    Supersede {
        old: String,
        title: String,
        #[arg(long, value_name = "TEXT")]
        reason: String,
        #[arg(long, value_name = "TEXT")]
        body: Option<String>,
        #[arg(long = "no-inherit")]
        no_inherit: bool,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Add a relationship
    Link {
        from: String,
        relationship: String,
        to: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Remove a relationship
    Unlink {
        from: String,
        relationship: String,
        to: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Archive items
    Archive {
        ids: Vec<String>,
        #[arg(long)]
        closed: bool,
        #[arg(long, value_name = "WHEN")]
        before: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Restore archived items to view
    Unarchive {
        ids: Vec<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Run a command under the wrapper
    Run {
        #[arg(long, value_name = "ID")]
        task: Option<String>,
        #[arg(long)]
        detach: bool,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
        command: Vec<String>,
    },
    /// Check running processes against the operating system
    Reconcile,
    /// End a running process
    Kill {
        id: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Adopt an orphan process
    Adopt {
        id: String,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Print one node, its states and its events
    Show { id: String },
    /// List nodes
    List {
        #[arg(long = "type", value_name = "TYPE")]
        kind: Option<String>,
        #[arg(long, value_name = "STATUS")]
        status: Option<String>,
        #[arg(long)]
        ready: bool,
        #[arg(long)]
        blocked: bool,
        #[arg(long)]
        doubtful: bool,
        #[arg(long)]
        archived: bool,
        #[arg(long)]
        all: bool,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },
    /// What depends on this task or decision
    Impact { id: String },
    /// Print the event log
    Log {
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
        #[arg(long, value_name = "WHEN")]
        since: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
        #[arg(long, value_name = "ID")]
        target: Option<String>,
        #[arg(long, value_name = "KIND")]
        kind: Option<String>,
    },
    /// What touches this file
    File {
        path: String,
        #[arg(long)]
        all: bool,
    },
    /// Print a completion script for a shell (bash, zsh or fish)
    Completions {
        #[arg(value_name = "SHELL")]
        shell: String,
    },
    /// Print how to update jalon from source
    Update {
        /// Only report the installed version
        #[arg(long)]
        check: bool,
    },
    /// Print the help of a command
    Help {
        #[arg(value_name = "COMMAND")]
        command: Vec<String>,
    },
}

#[derive(Debug, Args)]
pub struct StartArgs {
    #[arg(long, value_name = "NAME")]
    pub model: Option<String>,
    #[arg(long, value_name = "NAME")]
    pub agent: Option<String>,
    #[arg(long)]
    pub small: bool,
    #[arg(long)]
    pub full: bool,
}

#[derive(Debug, Subcommand)]
pub enum AddKind {
    /// Add a task
    Task {
        title: String,
        #[arg(long, value_name = "TEXT")]
        body: Option<String>,
        #[arg(long, value_name = "1|2|3")]
        priority: Option<i64>,
        #[arg(long = "depends-on", value_name = "IDS")]
        depends_on: Option<String>,
        #[arg(long, value_name = "ID")]
        parent: Option<String>,
        #[arg(long = "based-on", value_name = "IDS")]
        based_on: Option<String>,
        #[arg(long = "files", value_name = "PATHS")]
        files: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
    /// Add a decision
    Decision {
        title: String,
        #[arg(long, value_name = "open|decided|rejected")]
        status: Option<String>,
        #[arg(long, value_name = "TEXT")]
        reason: Option<String>,
        #[arg(long, value_name = "TEXT")]
        body: Option<String>,
        #[arg(long = "based-on", value_name = "IDS")]
        based_on: Option<String>,
        #[arg(long, value_name = "ID")]
        supersedes: Option<String>,
        #[arg(long = "files", value_name = "PATHS")]
        files: Option<String>,
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct SetArgs {
    pub id: String,
    #[arg(long, value_name = "TEXT")]
    pub title: Option<String>,
    #[arg(long, value_name = "TEXT")]
    pub body: Option<String>,
    #[arg(long, value_name = "1|2|3")]
    pub priority: Option<i64>,
    #[arg(long, value_name = "TEXT")]
    pub note: Option<String>,
    #[arg(long = "files", value_name = "PATHS")]
    pub files: Option<String>,
    #[arg(long, value_name = "ID")]
    pub session: Option<String>,
}
