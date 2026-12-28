//! The supervision of the operator's unit (docs/specs/
//! 2026-11-25-plugins-operator-floating.md, part 1.2: systemd restarts the
//! operator with `Restart=on-failure` and a start limit, and a crash loop
//! alerts the factory's owners and leaves core running). The unit is
//! `host/plugins/tehas-op.service`: it keeps the start limit pair, and
//! systemd keeps the book of the unit's ends. A failure end is counted
//! there already (`NRestarts`), and once a start passes the limit systemd
//! names the limit hit (`Result`). The detection reads what systemd
//! reports of this unit and derives the crash loop from those two, so the
//! factory keeps no count of the operator's exits beside systemd's. The
//! alert of a crash loop is [`crate::plugin::gate::crash_loop`]; one
//! caller raises it.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::plugin::cache::OPERATOR_PROGRAM;
use crate::plugin::door::door_sock_path;

/// Where the instance records stand, as the instance's bootstrap writes
/// them: one file an id, its first line the instance directory.
pub const RECORDS: &str = "/etc/tehas/instances";

/// Where the instance's bootstrap makes each instance's own directories,
/// one `<id>` each.
pub const VAR: &str = "/var/lib/tehas";

/// The directory under an instance's own that the operator's socket stands
/// in: root's, as `host/plugins/tehas-op.socket` names it.
const DOOR_DIR: &str = "door";

/// The directory under an instance's own that is the operator's: it alone
/// writes there, and nobody else reads it.
const OP_DIR: &str = "op";

/// How long the ask of systemd may take before it is taken for no answer,
/// the bound the other host reads of this kind go by.
const ASK_WAIT: &str = "10";

/// What systemd reports of the unit's ends and of the start limit its own
/// file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// Whether the unit stands failed now, `ActiveState=failed`: systemd
    /// has given it up and starts it no more on its own.
    pub failed: bool,
    /// Why the unit last stopped, as `Result` gives it:
    /// `start-limit-hit` once a start is refused past the start limit.
    pub result: String,
    /// `NRestarts`: the times systemd has restarted the unit after its
    /// failure ends.
    pub restarts: u64,
    /// `StartLimitBurst` as systemd holds it for the unit: the starts its
    /// own file allows in the interval before systemd gives up.
    pub burst: u64,
}

/// The report of a `systemctl show` answer: the lines `ActiveState=`,
/// `Result=`, `NRestarts=` and `StartLimitBurst=`, in any order, the rest
/// ignored. An answer that lacks one of them, or carries a number that is no
/// number, is no report: the read fails closed, and nothing raises on it.
pub fn report_of(text: &str) -> Option<Report> {
    let (mut failed, mut result, mut restarts, mut burst) = (None, None, None, None);
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "ActiveState" if !value.is_empty() => failed = Some(value == "failed"),
            // A garbled empty `Result=` is no answer: a report read off it
            // would name no end, read healthy, and take away a standing
            // alert the unit still deserves.
            "Result" => {
                if value.is_empty() {
                    return None;
                }
                result = Some(value.to_string());
            }
            "NRestarts" => restarts = value.parse::<u64>().ok(),
            "StartLimitBurst" => burst = value.parse::<u64>().ok(),
            _ => {}
        }
    }
    Some(Report {
        failed: failed?,
        result: result?,
        restarts: restarts?,
        burst: burst?,
    })
}

/// Whether the report is a crash loop: systemd named the start limit hit, or
/// the unit stands failed and has been restarted as many times as its own
/// limit allows. The second is what a loop looks like on a host: systemd
/// keeps the reason of the last end in `Result` (`exit-code`, `signal`), and
/// names the limit there only where no end came before it. The limit comes
/// from the report, which systemd reads from the unit, so the unit file stays
/// the source of truth for the boundary. The count of restarts outlives the
/// loop, so it is read only of a unit that stands failed: the count of a
/// former run says nothing of a unit that runs today.
pub fn crash_loop_at(report: &Report) -> bool {
    report.result == "start-limit-hit"
        || (report.failed && report.burst > 0 && report.restarts >= report.burst)
}

/// The operator's socket of the instance directory, under `var`. It is found
/// by the instance's record and by no setting: an instance with no adapter
/// upstream is given no socket directory, and has an operator all the same.
/// None where no record names the directory.
pub fn door_socket(records: &Path, var: &Path, instance: &Path) -> Option<PathBuf> {
    let dir = var
        .join(crate::plugin::unit::instance_id(records, instance)?)
        .join(DOOR_DIR);
    Some(door_sock_path(&dir))
}

/// Whether an operator may ever have run for the instance directory, so that
/// it may have kept files of a plugin. A plugins run makes the units, the
/// record and the directories of each instance, also where no operator's
/// program ever comes, so none of them says it, and neither does a unit that
/// is stopped or a socket that does not answer.
///
/// No is said on two proofs: `libexec`, the folder the unit runs programs
/// from, has no such program, and nothing was ever put into the operator's
/// own directory, whose last change is then its making. The second holds when
/// the program was taken away again. What cannot be looked at proves nothing.
pub fn operator_was_here(records: &Path, var: &Path, libexec: &Path, instance: &Path) -> bool {
    let Some(id) = crate::plugin::unit::instance_id(records, instance) else {
        return false;
    };
    let gone = |e: &io::Error| e.kind() == io::ErrorKind::NotFound;
    let program = std::fs::symlink_metadata(libexec.join(OPERATOR_PROGRAM));
    if !program.is_err_and(|e| gone(&e)) {
        return true;
    }
    match std::fs::metadata(var.join(id).join(OP_DIR)) {
        Ok(dir) => !matches!((dir.created(), dir.modified()), (Ok(made), Ok(last)) if made == last),
        Err(e) => !gone(&e),
    }
}

/// What systemd reports of `unit` now, asked of the given reader under the
/// bound the other host reads of this kind go by. None when it answers
/// nothing, fails, or answers no report.
pub fn unit_status(program: &Path, unit: &str) -> Option<Report> {
    report_of(&shown(
        program,
        unit,
        &["ActiveState", "Result", "NRestarts", "StartLimitBurst"],
    )?)
}

/// The lines `<name>=<value>` systemd shows of `unit` for `names`, asked of
/// the given reader under the bound. None when it fails or does not answer.
pub(crate) fn shown(program: &Path, unit: &str, names: &[&str]) -> Option<String> {
    let out = Command::new("timeout")
        .arg(ASK_WAIT)
        .arg(program)
        .args(["show", unit])
        .args(names.iter().flat_map(|name| ["-p", *name]))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}
