//! Repository check: the README follows the hackathon template (AGENTS.md 9.2).

use std::fs;

#[test]
fn readme_has_the_five_headings_in_order() {
    let readme = fs::read_to_string("README.md").expect("README.md");
    let headings = [
        "# Jalon",
        "## Use case",
        "## How it uses Relate",
        "## Setup and run",
        "## Where the data lives",
    ];
    let mut position = 0;
    for heading in headings {
        let found = readme[position..]
            .find(heading)
            .unwrap_or_else(|| panic!("missing heading {heading:?} after byte {position}"));
        position += found + heading.len();
    }
}

#[test]
fn readme_answers_the_mode_question() {
    let readme = fs::read_to_string("README.md").expect("README.md");
    assert!(readme.contains("- Mode: single file"));
    assert!(!readme.contains("demo/graph.rl"));
    assert!(readme.contains(".jalon/graph.rl"));
}
