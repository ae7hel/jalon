//! Criteria E1, E2, E3 of SPEC 11.

mod common;

use common::Project;

#[test]
fn e1_works_without_the_relate_program_or_network() {
    let p = Project::new("e1");
    p.init();
    p.start();
    let output = p
        .command()
        .env("PATH", "/nonexistent")
        .args(["add", "task", "no relate binary"])
        .output()
        .expect("run");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn e3_the_store_is_one_regular_file() {
    let p = Project::new("e3");
    p.init();
    p.start();
    p.task("survives a reopen");
    let store = p.dir.join(".jalon").join("graph.rl");
    let metadata = std::fs::metadata(&store).expect("store metadata");
    assert!(metadata.is_file());
    assert!(metadata.len() > 0);
    let entries: Vec<String> = std::fs::read_dir(p.dir.join(".jalon"))
        .expect("read .jalon")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(entries.contains(&"graph.rl".to_string()));
    assert!(
        !entries.contains(&"nodes".to_string()),
        "directory store found"
    );
    // A later command reopens the same file and finds the change.
    let listed = p.ok(&["list", "--limit", "100"]);
    assert!(listed.contains("survives a reopen"));
}

#[test]
fn e2_the_binary_lists_only_the_c_library() {
    let bin = env!("CARGO_BIN_EXE_jalon");
    let output = std::process::Command::new("ldd").arg(bin).output();
    let Ok(output) = output else {
        // `ldd` is a Linux tool; on macOS the criterion is checked by CI.
        return;
    };
    if !output.status.success() {
        return;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let name = line.trim().split(' ').next().unwrap_or("");
        assert!(
            name.starts_with("linux-vdso")
                || name.starts_with("/lib")
                || name.starts_with("libc.so")
                || name.starts_with("ld-linux")
                || name.starts_with("libgcc_s")
                || name.starts_with("libm.so")
                || name.contains("not found"),
            "unexpected dynamic dependency: {line}"
        );
    }
}
