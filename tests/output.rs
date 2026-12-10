//! Criteria O1 and O2 of SPEC 11.

mod common;

use common::Project;

#[test]
fn o1_errors_print_error_and_fix_and_close_ids() {
    let p = Project::new("o1");
    p.init();
    p.start();
    let a = p.task("Known task");
    let prefix = &a[..3];
    let typo = format!("{prefix}zz");
    let out = p.fail(&["show", &typo]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("error: "), "{stderr}");
    assert!(stderr.contains("fix: "), "{stderr}");
    assert!(stderr.contains("closest ids"), "{stderr}");
    assert!(
        stderr.contains(&a),
        "the existing id is not suggested: {stderr}"
    );
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn o1_usage_errors_exit_two() {
    let p = Project::new("o1b");
    p.init();
    let out = p.output(&["nonsense"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn o1_missing_store_is_exit_three() {
    let p = Project::new("o1c");
    let out = p.output(&["info"]);
    assert_eq!(out.status.code(), Some(3));
    assert!(!out.stderr.is_empty());
    // The code of SPEC 9.3 is carried by the JSON form of the error.
    let json = p.output(&["info", "--json"]);
    assert_eq!(json.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&json.stdout).contains("store_missing"));
}

#[test]
fn o2_json_commands_print_json_and_exit_codes_match() {
    let p = Project::new("o2");
    p.init();
    p.start();
    let a = p.task("JSON");
    for args in [
        vec!["info", "--json"],
        vec!["doctor", "--json"],
        vec!["list", "--json"],
        vec!["show", &a, "--json"],
        vec!["brief", "--json"],
        vec!["log", "--json"],
        vec!["impact", &a, "--json"],
    ] {
        let out = p.ok(&args);
        let trimmed = out.trim();
        assert!(
            trimmed.starts_with('{') || trimmed.starts_with('['),
            "jalon {:?} printed non-JSON: {trimmed}",
            args
        );
    }
    let out = p.output(&["show", "t-zzzz", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"retryable\":false"));
}

#[test]
fn o3_piped_text_has_no_escape_byte() {
    let p = Project::new("o3");
    p.init();
    p.start();
    let a = p.task("Plain task");
    p.ok(&["log"]);
    let outputs = [
        ("brief", p.ok(&["brief"])),
        ("log", p.ok(&["log"])),
        ("list", p.ok(&["list"])),
        ("show", p.ok(&["show", &a])),
    ];
    for (name, text) in outputs {
        assert!(
            !text.as_bytes().contains(&0x1b),
            "{name} wrote an escape byte into a pipe: {text:?}"
        );
    }
    let out = p.fail(&["show", "t-zzzz"]);
    assert!(
        !out.stdout.contains(&0x1b) && !out.stderr.contains(&0x1b),
        "an error wrote an escape byte into a pipe"
    );
}

#[test]
fn o3_no_color_keeps_the_text_plain() {
    let p = Project::new("o3-nocolor");
    p.init();
    p.start();
    p.task("Plain task");
    let out = p.output_with_env(&["brief"], &[("NO_COLOR", "1")]);
    assert!(out.status.success());
    assert!(!out.stdout.contains(&0x1b));
    let out = p.output_with_env(&["list"], &[("NO_COLOR", "1")]);
    assert!(out.status.success());
    assert!(!out.stdout.contains(&0x1b));
}

#[test]
fn o3_json_is_never_colored() {
    let p = Project::new("o3-json");
    p.init();
    p.start();
    let a = p.task("Plain task");
    for args in [
        vec!["brief", "--json"],
        vec!["log", "--json"],
        vec!["list", "--json"],
        vec!["show", &a, "--json"],
    ] {
        let out = p.ok(&args);
        assert!(
            !out.contains('\u{1b}'),
            "jalon {args:?} colored its JSON: {out:?}"
        );
    }
    let out = p.output(&["show", "t-zzzz", "--json"]);
    assert!(!String::from_utf8_lossy(&out.stdout).contains('\u{1b}'));
    assert!(!String::from_utf8_lossy(&out.stderr).contains('\u{1b}'));
}
