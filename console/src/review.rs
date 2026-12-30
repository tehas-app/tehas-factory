//! What the runs of the sandbox image share: a planning turn
//! (src/plan/start.rs) asks the image's runner what it can do; tehas export
//! reads git's global name. These were the review loop's, which left core in
//! 2.0. The module keeps its name until src/export.rs takes `git_global` from
//! another path; T6's regroup renames it after what it holds.

use std::process::{Command, Stdio};
use tehas_core::sandbox;

pub fn git_global(key: &str) -> String {
    tehas_core::git_call::global(key, Stdio::null())
}

// What the image's runner says it can do, by the sandbox's own check; empty
// when docker does not answer in time. The seconds to wait come from the
// caller, which read them at `sandbox::caps_wait`.
pub(crate) fn capabilities(image: &str, wait: u64) -> String {
    let words = sandbox::capabilities(image);
    let Some((program, args)) = words.split_first() else {
        return String::new();
    };
    let mut cmd = Command::new(program);
    cmd.args(args);
    let ran = tehas_core::call::read(cmd, std::time::Duration::from_secs(wait));
    ran.answer().unwrap_or_default()
}
