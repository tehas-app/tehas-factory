//! The exit statuses of the public commands, as host/docs/contract.md lists
//! them. One meaning per number in every command; a status only one command
//! uses is in that command's module below.

/// Done.
pub const OK: u8 = 0;
/// A call, a read or a write did not succeed.
pub const FAILED: u8 = 1;
/// The command worked and the answer is no, or not yet.
pub const NO: u8 = 3;
/// A bad argument.
pub const USAGE: u8 = 64;
/// Settings missing or malformed, or a feature that is off or still being
/// built.
pub const SETTINGS: u8 = 78;
/// Standard output closed before the command finished printing.
pub const CLOSED: u8 = 141;

/// Every status above with its line in the contract page's common table.
pub const COMMON: &[(u8, &str)] = &[
    (OK, "done"),
    (FAILED, "failed: a call, a read or a write did not succeed"),
    (NO, "the command worked and the answer is no, or not yet"),
    (USAGE, "a bad argument"),
    (
        SETTINGS,
        "settings missing or malformed, or a feature that is off",
    ),
    (
        CLOSED,
        "standard output closed before the command finished printing",
    ),
];

/// `tehas work`: tehas's own statuses beside the runner's.
pub mod work {
    /// The cycle was stopped as stalled or at its time limit, or the runner
    /// ended without a result.
    pub const STOPPED: u8 = 2;
    /// The sandbox cannot push to the repository; no cycle was started.
    pub const NO_PUSH: u8 = 3;
    /// No cycle was started: the approval, the issue's text or an attachment
    /// did not hold.
    pub const NOT_STARTED: u8 = 4;
    /// A cycle of the issue is running already.
    pub const BUSY: u8 = 5;
    /// The container was killed while the cycle ran.
    pub const KILLED: u8 = 137;
}

/// `tehas plan`.
pub mod plan {
    /// The runner failed, ran out of time, refused the turn or said nothing.
    pub const FAILED: u8 = 2;
    /// An image or file the issue links could not be fetched; nothing ran.
    pub const NOT_FETCHED: u8 = 4;
    /// The issue was closed or held, or its approval taken back, while the
    /// turn waited for its token; nothing ran.
    pub const WITHDRAWN: u8 = 6;
    /// Another planning turn of the issue is running, or the factory was
    /// held or the issue unread once the turn had waited for its token, or docker
    /// did not say whether the container of the turn before is gone;
    /// nothing ran, and the same command may pass later.
    pub const BUSY: u8 = 75;
}

/// `tehas config set`.
pub mod config {
    /// Nothing was written, and the same command may pass later: running
    /// cycles would meet a smaller container ceiling, or instance.env changed
    /// while the command ran.
    pub const LATER: u8 = 75;
}

/// `tehas plugin disable` and `tehas plugin remove`.
pub mod change {
    /// Nothing was written: nobody said yes, an update is running, or
    /// instance.env changed while the command ran. The same command may pass
    /// later.
    pub const NO_YES: u8 = 75;
}

/// `tehas plugin take`.
pub mod take {
    /// An update or another take is running, or the time was over: nothing
    /// was kept, and the same command may pass later.
    pub const LATER: u8 = 75;
}

/// `tehas read-key`, `tehas read-cert` and `tehas read confirm`.
pub mod read {
    /// Another command held the lock of the read interface's folder for too
    /// long: nothing was written, and the same command may pass later.
    pub const BUSY: u8 = 75;
}

/// `console ids record`.
pub mod ids {
    /// With an upstream named, no token could be minted through it: the
    /// same command may pass later, once the mint host answers. Every
    /// other failure of the record keeps the common 78.
    pub const NO_MINT: u8 = 75;
}

/// `tehas remote`, the runner commands of the feature `remote-runner`,
/// still being built: while it builds every command of it ends 78. 0, 3
/// (the attempt is not current: final, superseded or unknown), 64 and 78
/// keep their common meanings.
pub mod remote {
    /// `take`: nothing to take.
    pub const NOTHING: u8 = 4;
    /// `token`: too early for a renewal.
    pub const TOO_EARLY: u8 = 5;
    /// The input on standard input does not fit its schema.
    pub const INPUT: u8 = 65;
    /// A service the factory needs is unavailable: the code host, for a
    /// token.
    pub const UNAVAILABLE: u8 = 69;
    /// The attempt store is busy; the same command may pass later.
    pub const BUSY: u8 = 75;
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTRACT: &str = include_str!("../../../host/docs/contract.md");

    #[test]
    fn the_contract_page_lists_every_common_status_with_its_meaning() {
        for (code, meaning) in COMMON {
            let row = format!("| {code} | {meaning} |");
            assert!(CONTRACT.contains(&row), "contract.md has no row {row}");
        }
    }

    #[test]
    fn a_common_status_has_one_meaning() {
        let mut codes: Vec<u8> = COMMON.iter().map(|(c, _)| *c).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), COMMON.len());
    }
}
