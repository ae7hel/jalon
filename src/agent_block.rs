//! The text installed by `jalon init --agent-file` (SPEC 10.2).

use std::fs;
use std::path::Path;

use crate::error::AppError;
use crate::store::copy_error;

pub const BEGIN: &str = "<!-- jalon:begin -->";
pub const END: &str = "<!-- jalon:end -->";

pub const BLOCK: &str = "<!-- jalon:begin -->
## Project state (jalon)

This project keeps its working state in a local graph. Use the `jalon` command.

1. Before anything else, run `jalon start --model <your model> --agent <your agent name>` and read the brief. Do not ask the user what was going on: the brief says.
2. Record only milestones: beginning a task (`jalon add task ...`, then `jalon take <id>`), finishing a task, a decision, a rejected approach, a launched process. Every write costs tokens.
3. Prefer the combined forms: `jalon done <id> --note \"...\" --next <id>`, `jalon supersede`, and `jalon add` with `--depends-on` or `--files`.
4. Start every long-running command with `jalon run --task <id> -- <command>`. Never start background processes directly.
5. Never contradict a decision listed as DECIDED. To change it: `jalon supersede <id> \"<new title>\" --reason \"...\"`.
6. Do not retry an approach listed as REJECTED. Record each new failed approach as a rejected decision with its reason.
7. Nothing is ever deleted. Use `jalon archive` only when asked.
8. Keep titles to one line; put detail in `--body`.
9. Before a long operation and before you stop, record where you are: `jalon set <id> --note \"...\"`.
10. When you finish, run `jalon end --kill`, or `jalon end --detach` for processes that must keep running.
<!-- jalon:end -->";

/// Writes the block into `path`, creating the file when it is missing and
/// replacing a previous block without touching the rest of the file.
pub fn install(path: &Path) -> Result<(), AppError> {
    let existing = if path.exists() {
        fs::read_to_string(path).map_err(copy_error)?
    } else {
        String::new()
    };
    let content = match (existing.find(BEGIN), existing.find(END)) {
        (Some(begin), Some(end)) if end > begin => {
            let mut out = String::new();
            out.push_str(&existing[..begin]);
            out.push_str(BLOCK);
            out.push_str(&existing[end + END.len()..]);
            out
        }
        _ => {
            let mut out = existing;
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(BLOCK);
            out.push('\n');
            out
        }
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
    fn installing_twice_changes_nothing_the_second_time() {
        let dir = std::env::temp_dir().join(format!("jalon-agent-{}", std::process::id()));
        let path = dir.join("AGENTS.md");
        fs::create_dir_all(&dir).expect("dir");
        fs::write(&path, "# Rules\n").expect("write");
        install(&path).expect("first");
        let once = fs::read_to_string(&path).expect("read");
        install(&path).expect("second");
        let twice = fs::read_to_string(&path).expect("read");
        assert_eq!(once, twice);
        assert!(once.starts_with("# Rules\n"));
        fs::remove_dir_all(&dir).ok();
    }
}
