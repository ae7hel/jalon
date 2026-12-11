//! `install.sh` and `jalon update`, run with no network: the installer only
//! builds and copies a local checkout, and `jalon update` only prints.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::Project;

fn install_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")
}

/// A checkout with a fake `target/release/jalon` that answers `--version`.
fn checkout(p: &Project) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let source = p.dir.join("source");
    fs::create_dir_all(source.join("target/release")).expect("source tree");
    fs::write(source.join("Cargo.toml"), "[package]\nname = \"jalon\"\n").expect("manifest");
    let built = source.join("target/release/jalon");
    fs::write(
        &built,
        "#!/bin/sh\nif [ \"${1:-}\" = \"--version\" ]; then echo 'jalon 0.1.0-local'; fi\nexit 0\n",
    )
    .expect("fake build");
    fs::set_permissions(&built, fs::Permissions::from_mode(0o755)).expect("chmod");
    source
}

fn run(script: &Path, source: &Path, bin: &Path, rc: &Path, args: &[&str]) -> std::process::Output {
    Command::new("sh")
        .arg(script)
        .args(args)
        .args(["--install-dir", bin.to_str().expect("path")])
        .env("JALON_SOURCE_DIR", source)
        .env("JALON_SHELL", "bash")
        .env("JALON_RC_FILE", rc)
        .env("HOME", rc.parent().expect("home"))
        .output()
        .expect("run install.sh")
}

#[test]
fn install_sh_installs_the_clone_and_uninstall_removes_it() {
    let p = Project::new("install-local");
    let source = checkout(&p);
    let bin = p.dir.join("bin");
    let rc = p.dir.join("bashrc");
    fs::write(&rc, "# my bashrc\n").expect("rc");

    // An unknown option is a usage error.
    let unknown = run(
        &install_script(),
        &source,
        &bin,
        &rc,
        &["--local", "--no-build"],
    );
    assert_eq!(unknown.status.code(), Some(2));

    // The existing build installs with no network at all.
    let install = run(&install_script(), &source, &bin, &rc, &["--no-build"]);
    assert!(
        install.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&install.stdout),
        String::from_utf8_lossy(&install.stderr)
    );
    let installed = bin.join("jalon");
    assert!(installed.exists(), "no executable installed");
    assert!(
        String::from_utf8_lossy(&install.stdout).contains("jalon 0.1.0-local"),
        "{}",
        String::from_utf8_lossy(&install.stdout)
    );

    // The completion landed in the profile, once.
    let text = fs::read_to_string(&rc).expect("rc");
    assert_eq!(text.matches("# >>> jalon completion >>>").count(), 1);

    // The uninstall removes the executable and the block, and keeps the profile.
    let uninstall = run(&install_script(), &source, &bin, &rc, &["--uninstall"]);
    assert!(
        uninstall.status.success(),
        "{}",
        String::from_utf8_lossy(&uninstall.stderr)
    );
    assert!(!installed.exists(), "the executable was not removed");
    let text = fs::read_to_string(&rc).expect("rc");
    assert!(!text.contains("# >>> jalon completion >>>"), "{text}");
    assert!(
        text.contains("# my bashrc"),
        "the profile was truncated:\n{text}"
    );
    assert!(String::from_utf8_lossy(&uninstall.stdout).contains("uninstalled"));

    // A second uninstall is harmless.
    let again = run(&install_script(), &source, &bin, &rc, &["--uninstall"]);
    assert!(again.status.success());
    assert!(String::from_utf8_lossy(&again.stdout).contains("nothing installed"));
}

#[test]
fn install_sh_injects_one_completion_block() {
    let p = Project::new("install-completion");
    let source = checkout(&p);
    let bin = p.dir.join("bin");
    let rc = p.dir.join("bashrc");
    fs::write(&rc, "# my bashrc\n").expect("rc");

    for _ in 0..2 {
        let output = run(&install_script(), &source, &bin, &rc, &["--no-build"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let text = fs::read_to_string(&rc).expect("rc");
    assert_eq!(
        text.matches("# >>> jalon completion >>>").count(),
        1,
        "the completion block was duplicated:\n{text}"
    );
    assert!(text.contains("jalon completions bash"), "{text}");
    assert!(text.contains("# my bashrc"), "the profile was truncated");
}

#[test]
fn jalon_update_prints_only_and_touches_no_network() {
    let p = Project::new("update");
    let bin = p.dir.join("bin");
    fs::create_dir_all(&bin).expect("bin");
    // A curl that fails on use proves the command never reaches the network.
    let curl = bin.join("curl");
    fs::write(&curl, "#!/bin/sh\nexit 1\n").expect("curl stub");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let installed = env!("CARGO_BIN_EXE_jalon");

    for args in [vec!["update"], vec!["update", "--check"]] {
        let output = Command::new(installed)
            .args(&args)
            .env("PATH", &path)
            .output()
            .expect("update");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains(env!("CARGO_PKG_VERSION")), "{stdout}");
        assert!(stdout.contains("from source"), "{stdout}");
    }

    let json = Command::new(installed)
        .args(["--json", "update"])
        .env("PATH", &path)
        .output()
        .expect("update");
    assert!(json.status.success());
    let stdout = String::from_utf8_lossy(&json.stdout);
    assert!(stdout.contains("\"channel\":\"source\""), "{stdout}");
}
