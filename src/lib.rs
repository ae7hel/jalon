//! Jalon: keep the state of agent work in one graph file.
//!
//! The binary is thin: it parses the command line, dispatches, and maps the
//! result to an exit code of SPEC 9.2.

pub mod agent_block;
pub mod brief;
pub mod cli;
pub mod commands;
pub mod error;
pub mod model;
pub mod output;
pub mod process;
pub mod session;
pub mod store;

pub fn run() -> i32 {
    let parsed = cli::Cli::try_parse();
    let parsed = match parsed {
        Ok(cli) => cli,
        Err(error) => {
            let _ = error.print();
            return error.exit_code();
        }
    };
    let json = commands::is_json(&parsed.command);
    match commands::dispatch(parsed) {
        Ok(()) => 0,
        Err(error) => output::failed(&error, json),
    }
}

use clap::Parser;
