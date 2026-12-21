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

use std::path::Path;
use std::process::{Command, Stdio};

/// How long the ask of systemd may take before it is taken for no answer,
/// the bound the other host reads of this kind go by.
const ASK_WAIT: &str = "10";

/// What systemd reports of the unit's ends and of the start limit its own
/// file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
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

/// The report of a `systemctl show` answer: the lines `Result=`,
/// `NRestarts=` and `StartLimitBurst=`, in any order, the rest ignored.
/// An answer that carries none of the three, or a number that is no
/// number, is no report: the read fails closed, and nothing raises on it.
pub fn report_of(text: &str) -> Option<Report> {
    let (mut result, mut restarts, mut burst) = (None, None, None);
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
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
        result: result?,
        restarts: restarts?,
        burst: burst?,
    })
}

/// Whether the report is a crash loop: systemd named the start limit hit,
/// or the unit's last end was a failure and it has been restarted as many
/// times as the unit's own limit allows. The limit comes from the report,
/// which systemd reads from the unit, so the unit file stays the source of
/// truth for the boundary. The count of restarts stands from whenever the
/// unit last failed by itself until a hand restarts the unit, so it is read
/// only of a unit whose last end was a failure: the latch of a former run
/// says nothing of a unit that runs quiet today.
pub fn crash_loop_at(report: &Report) -> bool {
    report.result == "start-limit-hit"
        || (report.result == "failed" && report.burst > 0 && report.restarts >= report.burst)
}

/// What systemd reports of `unit` now, asked of the given reader under the
/// bound the other host reads of this kind go by. None when it answers
/// nothing, fails, or answers no report of the three lines.
pub fn unit_status(program: &Path, unit: &str) -> Option<Report> {
    let out = Command::new("timeout")
        .arg(ASK_WAIT)
        .arg(program)
        .args([
            "show",
            unit,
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
