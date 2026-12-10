//! Repository check: `Cargo.toml` matches the "Accepted" table of
//! `DEPENDENCIES.md` (AGENTS.md section 8).

use std::fs;

fn manifest() -> String {
    fs::read_to_string("Cargo.toml").expect("Cargo.toml")
}

#[test]
fn dependencies_match_the_accepted_table() {
    let cargo = manifest();
    let register = fs::read_to_string("DEPENDENCIES.md").expect("DEPENDENCIES.md");
    let accepted = register
        .split("## 3. Accepted")
        .nth(1)
        .and_then(|s| s.split("## 4.").next())
        .expect("accepted section");
    let crates: Vec<String> = accepted
        .lines()
        .filter(|l| l.starts_with("| `"))
        .filter_map(|l| l.split('`').nth(1).map(|s| s.to_string()))
        .collect();
    assert!(!crates.is_empty(), "no crate in the accepted table");

    let section = cargo
        .split("[dependencies]")
        .nth(1)
        .expect("[dependencies] in Cargo.toml");
    let declared: Vec<String> = section
        .lines()
        .take_while(|l| !l.trim_start().starts_with('['))
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| l.split('=').next().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .collect();

    let mut a = crates.clone();
    a.sort();
    let mut b = declared.clone();
    b.sort();
    assert_eq!(a, b, "Cargo.toml and DEPENDENCIES.md disagree");

    assert!(!cargo.contains("[dev-dependencies]"), "no dev-dependencies");
    assert!(
        !cargo.contains("[build-dependencies]"),
        "no build-dependencies"
    );
}

#[test]
fn the_toolchain_is_stable() {
    let toolchain = fs::read_to_string("rust-toolchain.toml").expect("rust-toolchain.toml");
    assert!(toolchain.contains("channel = \"stable\""));
}
