//! The way back to a version without the read interface.
//!
//! Such a version knows neither `tehas-read.service` nor its command, and does
//! not take the unit away: the server that runs would keep its port open with
//! nobody to look after it, and an enabled one would fail at each start. So its
//! unit is stopped and disabled before the older install.sh runs. When that
//! does not work, nothing is installed.

use super::steps::READ_UNIT;
use super::{say, tell, timed};
use crate::setup::SYSTEMCTL;
use std::path::Path;

/// How long systemd may take to stop the unit.
const STOP_LIMIT: u32 = 120;

/// Whether the unit was stopped and disabled for the version in `tree`. False
/// when that version has the unit, or this account, whose home is `account`,
/// has none.
pub(super) fn end_read_server(tree: &Path, account: &Path) -> Result<bool, ()> {
    let has_unit = |folder: &Path| folder.join(READ_UNIT).is_file();
    if has_unit(&tree.join("host/systemd")) || !has_unit(&account.join(".config/systemd/user")) {
        return Ok(false);
    }
    let done = timed(STOP_LIMIT, SYSTEMCTL)
        .args(["--user", "disable", "--now", READ_UNIT])
        .status()
        .is_ok_and(|status| status.success());
    if !done {
        tell(&format!(
            "tehas update: that version has no read interface and would leave its port open, and {READ_UNIT} could not be stopped; run {SYSTEMCTL} --user disable --now {READ_UNIT}, then this again; nothing was installed"
        ));
        return Err(());
    }
    say(&format!(
        "systemd: stopped and disabled {READ_UNIT}: the version to install has no read interface"
    ));
    Ok(true)
}

/// The older version was not installed, so the unit is the person's to start.
pub(super) fn say_it_stays_off() {
    tell(&format!(
        "tehas update: {READ_UNIT} was stopped for the older version; if it ran, start it again: {SYSTEMCTL} --user enable --now {READ_UNIT}"
    ));
}

#[cfg(test)]
mod tests {
    use super::super::testing::dir;
    use super::*;

    /// The harm: an ordinary update switches the read interface off, or one
    /// is refused on a host that never had it. The rest is in
    /// console/tests/update.rs, with a stub of systemd.
    #[test]
    fn a_version_with_the_unit_and_an_account_without_it_ask_systemd_nothing() {
        let d = dir("back");
        let (tree, account) = (d.0.join("tree"), d.0.join("home"));
        let unit = format!("home/.config/systemd/user/{READ_UNIT}");
        assert_eq!(end_read_server(&tree, &account), Ok(false));
        d.file(&unit, "");
        d.file(format!("tree/host/systemd/{READ_UNIT}"), "");
        assert_eq!(end_read_server(&tree, &account), Ok(false));
    }
}
