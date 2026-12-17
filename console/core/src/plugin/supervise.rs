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

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::plugin::door::door_sock_path;

/// The prefix of the operator's unit name, as the instance's bootstrap
/// installs it: `tehas-op-<id>.service`, the id the record under the
/// instance records names it by.
const UNIT_PREFIX: &str = "tehas-op-";

/// Where the instance records stand, as the instance's bootstrap writes
/// them: one file an id, its first line the instance directory.
pub const RECORDS: &str = "/etc/tehas/instances";

/// Where the instance's bootstrap makes each instance's own directories,
/// one `<id>` each.
pub const VAR: &str = "/var/lib/tehas";

/// The directory under an instance's own that the operator's socket stands
/// in: root's, as `host/plugins/tehas-op.socket` names it.
const DOOR_DIR: &str = "door";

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

/// Whether a record's name is an instance id: the eight lower case hex
/// digits of the sha256 of the instance directory's path, as the
/// instance's bootstrap cut them.
fn is_id(name: &str) -> bool {
    name.len() == 8
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The operator's unit of the instance directory: the record under
/// `records` whose first line is that path carries the instance's id in
/// its name, and the unit is `tehas-op-<id>.service`. None where no
/// record names the directory, or where a name is none of the ids the
/// bootstrap makes: a unit name read wrong would ask systemd about
/// another unit. A record that does not read is passed over, not fatal.
pub fn op_unit(records: &Path, instance: &Path) -> Option<String> {
    Some(format!(
        "{UNIT_PREFIX}{}.service",
        id_of(records, instance)?
    ))
}

/// The operator's socket of the instance directory, under `var`. It is found
/// by the instance's record and by no setting: an instance with no adapter
/// upstream is given no socket directory, and has an operator all the same.
/// None where no record names the directory.
pub fn door_socket(records: &Path, var: &Path, instance: &Path) -> Option<PathBuf> {
    let dir = var.join(id_of(records, instance)?).join(DOOR_DIR);
    Some(door_sock_path(&dir))
}

/// The id of the instance directory: the name of the record under `records`
/// whose first line is that path.
fn id_of(records: &Path, instance: &Path) -> Option<String> {
    for entry in std::fs::read_dir(records).ok()? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !is_id(name) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let path = text.lines().next().unwrap_or("").trim();
        if Path::new(path) == instance {
            return Some(name.to_string());
        }
    }
    None
}

/// What systemd reports of `unit` now, asked of the given reader under the
/// bound the other host reads of this kind go by. None when it answers
/// nothing, fails, or answers no report.
pub fn unit_status(program: &Path, unit: &str) -> Option<Report> {
    let out = Command::new("timeout")
        .arg(ASK_WAIT)
        .arg(program)
        .args([
            "show",
            unit,
            "-p",
            "ActiveState",
            "-p",
            "Result",
            "-p",
            "NRestarts",
            "-p",
            "StartLimitBurst",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    report_of(&String::from_utf8_lossy(&out.stdout))
}
