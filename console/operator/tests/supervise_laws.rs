//! The supervision of the operator's unit (floating part 1.2): systemd
//! restarts the operator with `Restart=on-failure` and a start limit, and a
//! crash loop alerts the factory's owners and leaves core running. The
//! detection reads what systemd reports of the unit that
//! `host/plugins/tehas-op.service` makes: its `Result`, its `NRestarts`
//! and its `StartLimitBurst`, which the unit file is the source of truth
//! for. Nothing here keeps a book of the operator's ends of its own: a
//! crash loop is derived from what systemd already recorded.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tehas_core::plugin::supervise::{self, Report};
use tehas_core::testing::SYSTEMCTL_BIN;

/// The unit file of the repository, the source of truth for the start
/// limit pair.
const UNIT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../host/plugins/tehas-op.service"
);

/// The lines as `systemctl show` gives them, in their own order.
fn systemd_answer(result: &str, restarts: u64, burst: u64) -> String {
    format!("Result={result}\nNRestarts={restarts}\nStartLimitBurst={burst}\nActiveState=failed\n")
}

#[test]
fn the_report_reads_the_lines_systemd_shows() {
    let got = supervise::report_of(&systemd_answer("start-limit-hit", 7, 5)).expect("a report");
    assert_eq!(
        got,
        Report {
            failed: true,
            result: "start-limit-hit".to_string(),
            restarts: 7,
            burst: 5,
        }
    );
    // In another order, with the rest of the answer around it.
    let text = "Names=tehas-op-0a1b2c3d.service\nStartLimitBurst=5\nMainPID=0\nActiveState=active\nNRestarts=2\nResult=exit-code\n";
    let got = supervise::report_of(text).expect("the same lines, shuffled");
    assert_eq!(
        (got.result.as_str(), got.restarts, got.burst),
        ("exit-code", 2, 5)
    );
    assert!(!got.failed, "a unit that runs does not stand failed");
}

#[test]
fn an_answer_without_every_line_is_no_report() {
    for text in [
        "",
        "ActiveState=failed\nResult=exit-code\n",
        "ActiveState=failed\nNRestarts=7\nStartLimitBurst=5\n",
        "ActiveState=failed\nResult=exit-code\nNRestarts=seven\nStartLimitBurst=5\n",
        // A garbled empty end names no end: it is no report, and must
        // never read healthy and clear a standing alert.
        "ActiveState=failed\nResult=\nNRestarts=7\nStartLimitBurst=5\n",
        "ActiveState=failed\nResult=exit-code\nNRestarts=7\nStartLimitBurst=\n",
        "ActiveState=failed\nResult=exit-code\nNRestarts=7\nStartLimitBurst=-1\n",
        "ActiveState=failed\nResult=exit-code\nNRestarts=-3\nStartLimitBurst=5\n",
        "Result=exit-code\nNRestarts=7\nStartLimitBurst=5\n",
    ] {
        assert_eq!(supervise::report_of(text), None, "{text:?}");
    }
}

#[test]
fn the_start_limit_hit_and_the_units_own_count_are_the_crash_loop() {
    let hit = Report {
        failed: true,
        result: "start-limit-hit".to_string(),
        restarts: 0,
        burst: 5,
    };
    assert!(
        supervise::crash_loop_at(&hit),
        "systemd named the limit hit"
    );
    let at = Report {
        failed: true,
        result: "exit-code".to_string(),
        restarts: 5,
        burst: 5,
    };
    assert!(supervise::crash_loop_at(&at), "restarted to the limit");
    let under = Report {
        failed: true,
        result: "exit-code".to_string(),
        restarts: 4,
        burst: 5,
    };
    assert!(!supervise::crash_loop_at(&under), "one short of the limit");
    let running = Report {
        failed: false,
        result: "success".to_string(),
        restarts: 0,
        burst: 5,
    };
    assert!(
        !supervise::crash_loop_at(&running),
        "a unit that is running"
    );
    let no_limit = Report {
        failed: true,
        result: "exit-code".to_string(),
        restarts: 9,
        burst: 0,
    };
    assert!(
        !supervise::crash_loop_at(&no_limit),
        "no limit named, no count derived from it"
    );
    // The count of restarts stands from whenever the unit last failed
    // by itself, and only a manual restart of the unit clears it: a
    // unit that reached its limit long ago and runs quiet today is not
    // in a loop now. The count is read only of a unit whose last end
    // was a failure end.
    let old_latch = Report {
        failed: false,
        result: "success".to_string(),
        restarts: 9,
        burst: 5,
    };
    assert!(
        !supervise::crash_loop_at(&old_latch),
        "the count of a former run, of a unit that runs, is no crash loop"
    );
}

/// The start limit pair stands in the repository's own unit, and the
/// detection reads it from the systemd answer, so the file is the source
/// of truth for the number the boundary is drawn at.
#[test]
fn the_units_own_file_draws_the_boundary() {
    let text = fs::read_to_string(UNIT).expect("the repository's operator unit");
    let value = |key: &str| -> String {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .unwrap_or_else(|| panic!("the unit carries no {key} line"))
            .to_string()
    };
    assert_eq!(
        value("StartLimitIntervalSec="),
        "300",
        "the unit's interval"
    );
    let burst: u64 = value("StartLimitBurst=")
        .parse()
        .expect("the unit's burst is a number");
    assert!(burst > 0, "the unit gives a start limit to hold");
    let under = Report {
        failed: true,
        result: "exit-code".to_string(),
        restarts: burst - 1,
        burst,
    };
    assert!(
        !supervise::crash_loop_at(&under),
        "one restart short of the unit's own limit is no crash loop"
    );
    let at = Report {
        failed: true,
        result: "exit-code".to_string(),
        restarts: burst,
        burst,
    };
    assert!(
        supervise::crash_loop_at(&at),
        "the unit's own limit, reached, is the crash loop"
    );
}

/// An executable that says what it is handed, the way the host's
/// systemctl answers for a unit.
fn stub(dir: &Path, body: &str) -> PathBuf {
    let file = dir.join(SYSTEMCTL_BIN);
    fs::write(&file, format!("#!/bin/sh\n{body}\n")).expect("the stub stands");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("the stub runs");
    file
}

#[test]
fn the_status_asks_the_named_reader_about_the_unit() {
    let keep = tempfile::tempdir().expect("a place for the stub");
    let seen = keep.path().join("seen");
    let said = systemd_answer("start-limit-hit", 6, 5);
    let program = stub(
        keep.path(),
        &format!(
            "printf '%s\\n' \"$@\" > '{}'\nprintf '%s' '{said}'",
            seen.display()
        ),
    );
    let got = supervise::unit_status(&program, "tehas-op-0a1b2c3d.service").expect("an answer");
    assert_eq!(
        (got.result.as_str(), got.restarts, got.burst),
        ("start-limit-hit", 6, 5)
    );
    let asked = fs::read_to_string(&seen).expect("the stub saw its call");
    assert!(
        asked.contains("tehas-op-0a1b2c3d.service"),
        "the call names the unit and no other: {asked}"
    );
    assert!(
        asked.contains("StartLimitBurst"),
        "the call asks the unit its own limit of: {asked}"
    );
    // An answer that is no report of these three is no status.
    let junk = stub(keep.path(), "printf 'Names=nothing.service\\n'");
    assert_eq!(
        supervise::unit_status(&junk, "tehas-op-feddcba9.service"),
        None,
        "an answer of none of the three lines is no status"
    );
}

#[test]
fn a_reader_that_answers_nothing_is_no_status() {
    let keep = tempfile::tempdir().expect("a place for the stubs");
    let silent = stub(keep.path(), "exit 1");
    assert_eq!(
        supervise::unit_status(&silent, "tehas-op-0a1b2c3d.service"),
        None,
        "a reader that refused answers nothing"
    );
    let missing = keep.path().join("no-such-reader");
    assert_eq!(
        supervise::unit_status(&missing, "tehas-op-0a1b2c3d.service"),
        None,
        "a reader that is not there answers nothing"
    );
}

/// The instance records, as the bootstrap of an instance writes them:
/// one file an id, its text the instance directory.
fn records(dir: &Path, entries: &[(&str, &str)]) {
    fs::create_dir_all(dir).expect("the records directory");
    for (id, path) in entries {
        fs::write(dir.join(id), format!("{path}\n")).expect("a record stands");
    }
}

#[test]
fn the_operator_unit_names_the_record_of_the_instance() {
    let keep = tempfile::tempdir().expect("a place for the records");
    let recs = keep.path().join("instances");
    let first = keep.path().join("srv/first");
    let second = keep.path().join("srv/second");
    records(&recs, &[("0a1b2c3d", &first.display().to_string())]);
    assert_eq!(
        supervise::op_unit(&recs, &first).as_deref(),
        Some("tehas-op-0a1b2c3d.service"),
        "the record of the directory names its unit"
    );
    assert_eq!(
        supervise::op_unit(&recs, &second),
        None,
        "no record names it"
    );

    records(&recs, &[("deadbeef", &second.display().to_string())]);
    assert_eq!(
        supervise::op_unit(&recs, &second).as_deref(),
        Some("tehas-op-deadbeef.service"),
        "the record beside another still names its own"
    );
}

#[test]
fn a_record_of_no_eight_hex_digits_names_no_unit() {
    let keep = tempfile::tempdir().expect("a place for the records");
    let recs = keep.path().join("instances");
    let dir = keep.path().join("srv/a");
    for bad in ["zzzzzzzz", "0a1b2c3", "0a1b2c3d4", "0A1B2C3D"] {
        records(&recs, &[(bad, &dir.display().to_string())]);
        assert_eq!(
            supervise::op_unit(&recs, &dir).as_deref(),
            None,
            "a name of none of the ids the bootstrap makes names no unit: {bad}"
        );
        fs::remove_file(recs.join(bad)).expect("the record goes");
    }
    records(&recs, &[("0a1b2c3d", &dir.display().to_string())]);
    assert_eq!(
        supervise::op_unit(&recs, &dir).as_deref(),
        Some("tehas-op-0a1b2c3d.service"),
        "the record of an unreadable sibling does not blind the scan"
    );
    fs::write(recs.join("0a1b2c3d"), [0xffu8; 8]).expect("the record is no text");
    assert_eq!(
        supervise::op_unit(&recs, &dir),
        None,
        "a record that does not read names no unit"
    );
}

/// The door is found by the instance's record alone, at the place the
/// socket unit of the same instance listens on.
#[test]
fn the_doors_socket_is_where_the_instances_socket_unit_listens() {
    let keep = tempfile::tempdir().expect("a place for the records");
    let recs = keep.path().join("instances");
    let dir = keep.path().join("srv/a");
    let var = Path::new("/var/lib/tehas");
    assert_eq!(supervise::door_socket(&recs, var, &dir), None, "no record");
    records(&recs, &[("0a1b2c3d", &dir.display().to_string())]);
    let sock = supervise::door_socket(&recs, var, &dir).expect("the record names it");
    let unit = include_str!("../../../host/plugins/tehas-op.socket")
        .replace("@VAR@", "/var/lib/tehas/0a1b2c3d");
    assert!(
        unit.contains(&format!("\nListenStream={}\n", sock.display())),
        "the unit listens elsewhere than {}",
        sock.display()
    );
}
