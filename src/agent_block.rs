//! The text installed by `jalon init --agent-file` (SPEC 10.2).

use std::fs;
use std::path::Path;

use crate::error::AppError;
use crate::store::copy_error;

pub const BEGIN: &str = "<!-- jalon:begin -->";
pub const END: &str = "<!-- jalon:end -->";

// A raw string keeps the commands of the block readable: it carries quotes but
// no `"#`, so the delimiter is unambiguous.
pub const BLOCK: &str = r#"<!-- jalon:begin -->
## Project state (jalon)

This project keeps its working state in a local graph. `jalon help` lists every command.

Core loop:
1. Open: `jalon start`. It needs no option: add `--model <model> --agent <agent>` only when you know them. Read the brief it prints; do not ask the user what was going on.
2. Plan: if the work is not in the brief yet, add one task per step: `jalon add task "<title>" --files <paths> --depends-on <ids> --parent <id>`. One task is one outcome and a few files; when a task is too large, make it a parent and add the parts with `--parent`. Then `jalon brief` again.
3. Work the list one task at a time: take the first `READY` line of the brief, `jalon take <id>`, do it, `jalon done <id> --note "<where it stands>"`, and start the next `READY`. `done --next <id>` takes the next task in the same call.
4. Before editing a file: `jalon file <path>` shows the tasks and decisions that concern it; add a file found later with `jalon set <id> --files <path>`.
5. Long command: `jalon run --task <id> -- <command>`. Never start a background process directly.
6. Commit, then keep the hash with the task: `jalon set <id> --note "commit <sha>"`.
7. Stop: always `jalon end --kill`, or `jalon end --detach` to keep processes running.

Decisions: `jalon add decision "<title>" --status decided --reason "..."`; a failed approach with `--status rejected --reason "..."`. Never contradict a DECIDED item: `jalon supersede <id> "<new title>" --reason "..."`. Do not retry a REJECTED approach.

Habits: one-line titles, detail in `--body`. Before a long operation and before stopping: `jalon set <id> --note "..."`. Nothing is deleted; archive only when asked.
<!-- jalon:end -->"#;

/// Removes the block, wherever it stands, and returns what surrounded it.
fn without_block(text: &str) -> String {
    match (text.find(BEGIN), text.find(END)) {
        (Some(begin), Some(end)) if end > begin => {
            let before = text[..begin].trim_end();
            let after = text[end + END.len()..].trim_start();
            match (before.is_empty(), after.is_empty()) {
                (true, _) => after.to_string(),
                (false, true) => format!("{before}\n"),
                (false, false) => format!("{before}\n\n{after}"),
            }
        }
        _ => text.to_string(),
    }
}

/// Writes the block at the top of `path`, creating the file when it is missing
/// and moving a previous block there without touching the rest of the file
/// (SPEC 10.2: the rules come before anything the file already says).
pub fn install(path: &Path) -> Result<(), AppError> {
    let existing = if path.exists() {
        fs::read_to_string(path).map_err(copy_error)?
    } else {
        String::new()
    };
    let rest = without_block(&existing);
    let content = if rest.is_empty() {
        format!("{BLOCK}\n")
    } else {
        format!("{BLOCK}\n\n{rest}")
    };
    fs::write(path, content).map_err(copy_error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_has_the_markers() {
        assert!(BLOCK.starts_with(BEGIN));
        assert!(BLOCK.ends_with(END));
    }

    #[test]
    fn the_block_is_installed_at_the_top() {
        let dir = std::env::temp_dir().join(format!("jalon-agent-{}", std::process::id()));
        let path = dir.join("AGENTS.md");
        fs::create_dir_all(&dir).expect("dir");
        fs::write(&path, "# Rules\n").expect("write");
        install(&path).expect("install");
        let once = fs::read_to_string(&path).expect("read");
        assert!(once.starts_with(BEGIN));
        assert!(once.ends_with("# Rules\n"));
        install(&path).expect("second");
        let twice = fs::read_to_string(&path).expect("read");
        assert_eq!(once, twice);
        assert_eq!(once.matches(BEGIN).count(), 1);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_block_left_at_the_bottom_moves_to_the_top() {
        let text = format!("# Rules\n\ntext\n\n{BLOCK}\n");
        let moved = without_block(&text);
        assert_eq!(moved, "# Rules\n\ntext\n");
        assert!(!moved.contains(BEGIN));
    }
}
