//! What the runs of the sandbox image share: a planning turn
//! (src/plan/start.rs) asks the image's runner what it can do; tehas export
//! reads git's global name. These were the review loop's, which left core in
//! 2.0. The module keeps its name until src/export.rs takes `git_global` from
//! another path; T6's regroup renames it after what it holds.

use std::process::{Command, Stdio};
use tehas_core::sandbox;

pub fn git_global(key: &str) -> String {
    Command::new("git")
        .args(["config", "--global", key])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim_end_matches('\n')
                .to_string()
        })
        .unwrap_or_default()
}

// What the image's runner says it can do, by the sandbox's own check; empty
// when docker does not answer in time. The seconds to wait come from the
// caller, which read them at `sandbox::caps_wait`.
pub(crate) fn capabilities(image: &str, wait: u64) -> String {
    Command::new("timeout")
        .args(["-k", "10", &wait.to_string()])
        .args(sandbox::capabilities(image))
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}
