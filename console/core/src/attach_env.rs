//! The environment the attachment checker's children are given: the names
//! this program and its socket client really read, measured, and nothing
//! else. The checker asks the console's socket as its own caller, or the
//! cycles' where a cycle started it and set the cycle's mark on the start
//! (`tehas_adapter_api::sockets::CYCLE_MARK`), which is no name of
//! [`NAMES`]: [`close`] drops it, so a checker the console starts never
//! carries it. The dispatcher's mark
//! (`tehas_adapter_api::sockets::DISPATCH_MARK`) is no name of [`NAMES`]
//! either, and [`close`] drops it on every start, a cycle's too: the
//! checker is never the dispatcher's work. No token or key of the caller
//! rides the start, whatever stands in the parent's environment when it
//! begins.

use std::process::Command;

/// The names the attachment checker's child and the socket client it drives
/// read, each with its reason in one line. No name of a token or a key
/// stands here: the child carries none, and every name was read at the
/// reader itself before it joined the list.
pub const NAMES: &[(&str, &str)] = &[
    ("PATH", "the child starts timeout by name"),
    ("HOME", "the socket directory falls back to the unit drop-in under the person's home"),
    ("TEHAS_HOME", "the instance's home: the next attachment checker, the bot's own account record and the adapter's program"),
    ("TEHAS_INSTANCE_DIR", "the instance's folder: the home's token command, which the checker starts, loads the settings there, and with no name it would take the folder a file under the person's home names"),
    ("TEHAS_ADAPTER_SOCK_DIR", "the directory the operator's site answers the console socket at"),
    ("TEHAS_LEAN", "the feature setting the adapter's install reads with every other feature"),
    ("TEHAS_PLUGIN", "the feature setting the adapter's install reads with every other feature"),
    ("TEHAS_ADAPTER", "the feature setting that turns the adapter host on"),
    ("TEHAS_ADAPTER_UPSTREAM", "the adapter upstream: the feature's setting, and the socket client's stamped road reads the same name"),
    ("TEHAS_WORK_ORDERS", "the feature setting the adapter's install reads with every other feature"),
    ("TEHAS_REMOTE_RUNNER", "the feature setting the adapter's install reads with every other feature"),
    ("TEHAS_ADAPTER_EGRESS", "the feature setting the adapter's install reads with every other feature"),
    ("TEHAS_TEST_FEATURES", "the names of held features, which a test build reads"),
    ("TEHAS_TEST_RESOLVER", "the tests' resolver of the direct path's names (adapter-api/src/names.rs), which only a build with debug assertions reads"),
    ("TEHAS_BOT_LOGIN", "the bot's login, which the accounts read when an upstream is named"),
    ("TEHAS_ALLOWED_LABELERS", "the accounts allowed to label, read behind an upstream with the bot's name"),
    ("TEHAS_MILLWRIGHT_LOGIN", "the millwright's account, read behind an upstream beside the allowed names"),
];

/// Clear `cmd`'s environment and pass only the standing names of [`NAMES`]:
/// nothing else of the parent reaches the child.
pub fn close(cmd: &mut Command) {
    cmd.env_clear();
    for (name, _) in NAMES {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
}

/// Start the attachment checker: `program` with a cleared environment
/// holding only the names of [`NAMES`] that stand.
pub fn start(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    close(&mut cmd);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two marks, by the names adapter-api gives them.
    const MARKS: [&str; 2] = ["TEHAS_CYCLE_MARK", "TEHAS_DISPATCH_MARK"];

    /// Neither mark is a name the closed start passes, and one set on the
    /// start before it closes is gone after: the dispatcher's mark never
    /// reaches a checker, and the cycle's only where the cycle sets it again
    /// after the close.
    #[test]
    fn the_closed_start_drops_both_marks() {
        for mark in MARKS {
            assert!(
                NAMES.iter().all(|(name, _)| *name != mark),
                "{mark} is passed"
            );
            let mut cmd = Command::new("true");
            cmd.env(mark, "dispatch.sock");
            close(&mut cmd);
            assert!(
                cmd.get_envs().all(|(name, _)| name != mark),
                "{mark} rode the closed start"
            );
        }
    }
}
