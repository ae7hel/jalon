//! `jalon update` (SPEC 9.11): no release channel is published yet, so the
//! command only prints how to update from source. It reaches no network and
//! changes nothing on disk.

use crate::error::AppError;
use crate::output;

pub fn run(check: bool) -> Result<(), AppError> {
    let current = env!("CARGO_PKG_VERSION");
    if output::json_mode() {
        output::json_out(&serde_json::json!({
            "current": current,
            "channel": "source",
            "check": check,
            "instructions": "git pull && ./install.sh",
        }));
        return Ok(());
    }
    if check {
        output::out(&format!(
            "jalon {current}: no release channel is published; update from source with `git pull` then `./install.sh`"
        ));
    } else {
        output::out(&format!(
            "jalon {current} is installed from source; to update it, run `git pull` then `./install.sh`"
        ));
    }
    Ok(())
}
