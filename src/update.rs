//! `jalon update` (SPEC 9.11): the official install script does the download,
//! so the executable contains no HTTP client and no network code.

use std::process::Command;

use crate::error::AppError;
use crate::output;

const DEFAULT_REPO: &str = "ae7hel/jalon";
const DEFAULT_INSTALL_URL: &str = "https://raw.githubusercontent.com/ae7hel/jalon/main/install.sh";

fn install_url() -> String {
    std::env::var("JALON_INSTALL_URL").unwrap_or_else(|_| DEFAULT_INSTALL_URL.to_string())
}

fn latest_url() -> String {
    std::env::var("JALON_LATEST_URL").unwrap_or_else(|_| {
        let repo = std::env::var("JALON_REPO").unwrap_or_else(|_| DEFAULT_REPO.to_string());
        format!("https://api.github.com/repos/{repo}/releases/latest")
    })
}

fn failed(message: String, fix: &str) -> AppError {
    AppError::refused("update_failed", message, fix)
}

/// `1.2.3` against `1.10.0`: numbers compare as numbers, not as text.
fn newer(candidate: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0)
            })
            .collect()
    };
    let a = parse(candidate);
    let b = parse(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Reads the `tag_name` of the latest release through `curl`.
fn latest_tag() -> Result<String, AppError> {
    let url = latest_url();
    let fetched = Command::new("curl")
        .args(["-fsSL", "--max-time", "20", &url])
        .output()
        .map_err(|e| {
            failed(
                format!("curl could not run: {e}"),
                "install curl, or download the release by hand from the project page",
            )
        })?;
    if !fetched.status.success() {
        return Err(failed(
            format!("the latest release could not be read from {url}"),
            "check the network and that the project has a published release",
        ));
    }
    let text = String::from_utf8_lossy(&fetched.stdout);
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| {
        failed(
            "the answer of the release page is not JSON".to_string(),
            "retry in a moment; the GitHub API may be rate limited",
        )
    })?;
    value
        .get("tag_name")
        .and_then(|tag| tag.as_str())
        .map(|tag| tag.to_string())
        .ok_or_else(|| {
            failed(
                "the release page names no version".to_string(),
                "check that the project has a published release",
            )
        })
}

pub fn run(check: bool) -> Result<(), AppError> {
    let current = env!("CARGO_PKG_VERSION");
    if check {
        let tag = latest_tag()?;
        let latest = tag.trim_start_matches('v').to_string();
        let available = newer(&latest, current);
        if output::json_mode() {
            output::json_out(&serde_json::json!({
                "current": current,
                "latest": latest,
                "newer": available,
            }));
        } else if available {
            output::out(&format!(
                "jalon {current}: a newer release exists, {latest}; run `jalon update`"
            ));
        } else {
            output::out(&format!("jalon {current} is the latest release"));
        }
        return Ok(());
    }

    // The install script knows the asset names, verifies the checksum and
    // installs the completion; `jalon update` only passes it `--update`.
    // The script is downloaded to a file first: piping it into `sh` would hide
    // a failed download behind the exit status of the empty shell.
    let dir = std::env::temp_dir().join(format!("jalon-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| {
        failed(
            format!("the temporary directory could not be created: {e}"),
            "check that TMPDIR is writable, or run install.sh by hand",
        )
    })?;
    let script = dir.join("install.sh");
    let url = install_url();
    let fetched = Command::new("curl")
        .args(["-fsSL", "--max-time", "60", &url, "-o"])
        .arg(&script)
        .status()
        .map_err(|e| {
            let _ = std::fs::remove_dir_all(&dir);
            failed(
                format!("the installer could not be downloaded: {e}"),
                "install curl, or run install.sh by hand",
            )
        })?;
    if !fetched.success() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(failed(
            format!("the installer could not be read from {url}"),
            "check the network, or run install.sh by hand",
        ));
    }
    let status = Command::new("sh").arg(&script).arg("--update").status();
    let _ = std::fs::remove_dir_all(&dir);
    let status = status.map_err(|e| {
        failed(
            format!("the installer could not run: {e}"),
            "install a POSIX shell, or run install.sh by hand",
        )
    })?;
    if !status.success() {
        return Err(failed(
            "the install script failed".to_string(),
            "read its messages above; install.sh can be run again safely",
        ));
    }
    if output::json_mode() {
        output::json_out(&serde_json::json!({
            "current": current,
            "action": "update",
            "ok": true,
        }));
    } else {
        output::out(&format!("ok: update of jalon {current} finished"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn version_comparison_is_numeric() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("v1.0.0", "0.9.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
        assert!(!newer("v0.1.0", "0.1.0"));
    }
}
