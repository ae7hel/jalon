//! Milestone M9: the block installed by `init --agent-file` (SPEC 10.2).

mod common;

use common::Project;

#[test]
fn m9_the_agent_block_is_written_once_and_replacing_is_stable() {
    let p = Project::new("agent");
    std::fs::write(p.dir.join("AGENTS.md"), "# House rules\n").expect("write");
    p.ok(&["init", "--agent-file", "AGENTS.md"]);
    let first = std::fs::read_to_string(p.dir.join("AGENTS.md")).expect("read");
    assert!(first.starts_with("<!-- jalon:begin -->"), "{first}");
    assert!(first.contains("<!-- jalon:end -->"));
    assert!(first.contains("# House rules\n"));
    assert!(first.contains("Core loop:"));
    assert!(
        first.contains("`jalon start`. It needs no option"),
        "{first}"
    );
    assert!(
        first.contains("Work the list one task at a time"),
        "{first}"
    );
    assert!(first.contains("--parent <id>"), "{first}");
    assert!(first.contains("`jalon set <id> --files <path>`"), "{first}");
    // The rules come before what the file already said.
    assert!(
        first.find("<!-- jalon:begin -->") < first.find("# House rules"),
        "{first}"
    );
    p.ok(&["init", "--agent-file", "AGENTS.md"]);
    let second = std::fs::read_to_string(p.dir.join("AGENTS.md")).expect("read");
    assert_eq!(first, second);
    assert_eq!(first.matches("<!-- jalon:begin -->").count(), 1);
}

#[test]
fn m9_the_file_is_created_when_missing() {
    let p = Project::new("agent2");
    p.ok(&["init", "--agent-file", "AGENT.md"]);
    let text = std::fs::read_to_string(p.dir.join("AGENT.md")).expect("read");
    assert!(text.contains("<!-- jalon:begin -->"));
}
