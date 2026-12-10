//! `install.sh` and `jalon update`, run against local release assets served
//! through `file://` URLs: no network, no release needed, reproducible.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::Project;

fn target() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        (os, arch) => panic!("no release target for {os} {arch}"),
    }
}

fn install_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")
}

fn sha256(path: &Path) -> String {
    for (program, args) in [
        ("sha256sum", Vec::<&str>::new()),
        ("shasum", vec!["-a", "256"]),
    ] {
        let mut command = Command::new(program);
        command.args(&args).arg(path);
        if let Ok(output) = command.output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                return text.split_whitespace().next().unwrap_or("").to_string();
            }
        }
    }
    panic!("no sha256 tool (sha256sum or shasum)");
}

fn curl_available() -> bool {
    Command::new("curl")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A directory of fake release assets. The asset is a small shell script that
/// answers `--version`, which is all that `install.sh` runs: copying the real
/// 600 MB debug executable once per test would fill the temporary directory.
fn assets(p: &Project) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = p.dir.join("assets");
    fs::create_dir_all(&dir).expect("assets dir");
    let name = format!("jalon-{}", target());
    let binary = dir.join(&name);
    fs::write(
        &binary,
        "#!/bin/sh\nif [ \"${1:-}\" = \"--version\" ]; then echo 'jalon 0.1.0'; fi\nexit 0\n",
    )
    .expect("fake asset");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).expect("chmod");
    let checksum = sha256(&binary);
    fs::write(
        dir.join(format!("{name}.sha256")),
        format!("{checksum}  {name}\n"),
    )
    .expect("checksum file");
    dir
}

fn latest_fixture(p: &Project, tag: &str) -> PathBuf {
    let path = p.dir.join("latest.json");
    fs::write(&path, format!("{{\"tag_name\":\"{tag}\"}}")).expect("latest fixture");
    path
}

fn file_url(path: &Path) -> String {
    format!("file://{}", path.display())
}

#[test]
fn install_sh_local_uses_the_clone_and_uninstall_removes_it() {
    let p = Project::new("install-local");
    let source = p.dir.join("source");
    let bin = p.dir.join("bin");
    let rc = p.dir.join("bashrc");
    fs::create_dir_all(source.join("target/release")).expect("source tree");
    fs::write(source.join("Cargo.toml"), "[package]\nname = \"jalon\"\n").expect("manifest");
    let built = source.join("target/release/jalon");
    fs::write(
        &built,
        "#!/bin/sh\nif [ \"${1:-}\" = \"--version\" ]; then echo 'jalon 0.1.0-local'; fi\nexit 0\n",
    )
    .expect("fake build");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&built, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    fs::write(&rc, "# my bashrc\n").expect("rc");

    let run = |args: &[&str]| {
        Command::new("sh")
            .arg(install_script())
            .args(args)
            .args(["--install-dir", bin.to_str().expect("path")])
            .env("JALON_SOURCE_DIR", &source)
            .env("JALON_LATEST_URL", "file:///nonexistent/latest.json")
            .env("JALON_DOWNLOAD_BASE", "file:///nonexistent")
            .env("JALON_SHELL", "bash")
            .env("JALON_RC_FILE", &rc)
            .env("HOME", p.dir.join("home"))
            .output()
            .expect("run install.sh")
    };

    // --no-build needs --local.
    let alone = run(&["--no-build"]);
    assert_eq!(alone.status.code(), Some(2));

    // The local build installs with no network at all.
    let install = run(&["--local", "--no-build"]);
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
    let uninstall = run(&["--uninstall"]);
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
    let again = run(&["--uninstall"]);
    assert!(again.status.success());
    assert!(String::from_utf8_lossy(&again.stdout).contains("nothing installed"));
}

#[test]
fn install_sh_downloads_verifies_and_installs() {
    if !curl_available() {
        eprintln!("curl is not installed: install.sh cannot be tested here");
        return;
    }
    let p = Project::new("install");
    let assets = assets(&p);
    let latest = latest_fixture(&p, "v0.1.0");
    let bin = p.dir.join("bin");

    let output = Command::new("sh")
        .arg(install_script())
        .args([
            "--install-dir",
            bin.to_str().expect("path"),
            "--no-completion",
        ])
        .env("JALON_DOWNLOAD_BASE", file_url(&assets))
        .env("JALON_LATEST_URL", file_url(&latest))
        .env("HOME", p.dir.join("home"))
        .output()
        .expect("run install.sh");
    assert!(
        output.status.success(),
        "install.sh failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let installed = bin.join("jalon");
    assert!(installed.exists(), "no executable installed");
    let version = Command::new(&installed)
        .arg("--version")
        .output()
        .expect("run");
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("jalon 0.1.0"));

    // A corrupt checksum must stop the installation.
    let name = format!("jalon-{}", target());
    fs::write(assets.join(format!("{name}.sha256")), "00").expect("tamper");
    fs::remove_file(&installed).expect("remove");
    let bad = Command::new("sh")
        .arg(install_script())
        .args([
            "--install-dir",
            bin.to_str().expect("path"),
            "--no-completion",
        ])
        .env("JALON_DOWNLOAD_BASE", file_url(&assets))
        .env("JALON_LATEST_URL", file_url(&latest))
        .env("HOME", p.dir.join("home"))
        .output()
        .expect("run install.sh");
    assert!(!bad.status.success(), "a bad checksum was accepted");
    assert!(!installed.exists(), "a bad binary was installed");
}

#[test]
fn install_sh_injects_one_completion_block() {
    if !curl_available() {
        return;
    }
    let p = Project::new("install-completion");
    let assets = assets(&p);
    let latest = latest_fixture(&p, "v0.1.0");
    let bin = p.dir.join("bin");
    let rc = p.dir.join("bashrc");
    fs::write(&rc, "# my bashrc\n").expect("rc");

    for _ in 0..2 {
        let output = Command::new("sh")
            .arg(install_script())
            .args(["--install-dir", bin.to_str().expect("path")])
            .env("JALON_DOWNLOAD_BASE", file_url(&assets))
            .env("JALON_LATEST_URL", file_url(&latest))
            .env("JALON_SHELL", "bash")
            .env("JALON_RC_FILE", &rc)
            .env("HOME", p.dir.join("home"))
            .output()
            .expect("run install.sh");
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
fn jalon_update_uses_the_installer_and_reports_newer_releases() {
    if !curl_available() {
        return;
    }
    let p = Project::new("update");
    let assets = assets(&p);
    let latest = latest_fixture(&p, "v0.1.0");
    let bin = p.dir.join("bin");
    let rc = p.dir.join("bashrc");
    let envs = [
        ("JALON_DOWNLOAD_BASE", file_url(&assets)),
        ("JALON_LATEST_URL", file_url(&latest)),
        ("JALON_INSTALL_DIR", bin.display().to_string()),
        ("JALON_SHELL", "bash".to_string()),
        ("JALON_RC_FILE", rc.display().to_string()),
    ];

    // The installer itself, first.
    let install = Command::new("sh")
        .arg(install_script())
        .args([
            "--install-dir",
            bin.to_str().expect("path"),
            "--no-completion",
        ])
        .envs(envs.iter().cloned())
        .env("HOME", p.dir.join("home"))
        .output()
        .expect("install");
    assert!(install.status.success());

    // `jalon update` with the same release: up to date, exit 0.
    let installed = env!("CARGO_BIN_EXE_jalon");
    let up_to_date = Command::new(installed)
        .arg("update")
        .envs(envs.iter().cloned())
        .env("JALON_INSTALL_URL", file_url(&install_script()))
        .output()
        .expect("update");
    assert!(
        up_to_date.status.success(),
        "{}",
        String::from_utf8_lossy(&up_to_date.stderr)
    );
    assert!(
        String::from_utf8_lossy(&up_to_date.stdout).contains("up to date"),
        "{}",
        String::from_utf8_lossy(&up_to_date.stdout)
    );

    // `update --check` reads the fixture and reports the newer tag.
    latest_fixture(&p, "v9.9.9");
    let check = Command::new(installed)
        .args(["update", "--check"])
        .envs(envs.iter().cloned())
        .output()
        .expect("check");
    assert!(check.status.success());
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(stdout.contains("9.9.9"), "{stdout}");

    // A missing installer is an `update_failed` refusal, exit code 1.
    let missing = Command::new(installed)
        .args(["--json", "update"])
        .env("JALON_INSTALL_URL", "file:///nonexistent/install.sh")
        .output()
        .expect("update");
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stdout).contains("update_failed"));
}
