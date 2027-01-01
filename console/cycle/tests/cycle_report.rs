//! What a report goes by: the settings its cycle started with, and the issue
//! when the store is gone. What it says for each end is the other cycle_*
//! tests; the console in front of it is console/tests/it/cycle_front.rs.

mod common;

use common::{has, lacks, World};
use std::fs;
use tehas_core::testing::write_exe;

/// What the site took, one write a line as `said` says it.
fn writes(world: &tehas_ports::fake::World) -> String {
    let all: Vec<_> = world.wrote().into_iter().map(|x| x.what).collect();
    common::said(&all)
}

/// The store of the runs, each call of it kept in `calls/store`.
fn store_told(w: &World) {
    let path = w.home.join("libexec/store");
    fs::remove_file(&path).unwrap();
    let text = "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>\"$T/calls/store\"\nexec \"$T/store-bin\" \"$@\"\n";
    write_exe(path, text).unwrap();
}

#[test]
fn a_report_goes_by_the_settings_the_cycle_started_with_whatever_instance_env_says_by_then() {
    for change in [
        r#"echo TEHAS_SITE_CONSOLE=yes >>"$TEHAS_INSTANCE_DIR/instance.env""#,
        r#"echo "this is ( not shell" >>"$TEHAS_INSTANCE_DIR/instance.env""#,
        r#"echo TEHAS_REPO=other/place >>"$TEHAS_INSTANCE_DIR/instance.env""#,
        r#"echo TEHAS_CYCLE_REPORT=bash >>"$TEHAS_INSTANCE_DIR/instance.env""#,
        r#"rm "$TEHAS_INSTANCE_DIR/instance.env""#,
    ] {
        let mut w = World::new("report-settings");
        w.ended("aborted", "develop", "", "");
        w.work(change);
        store_told(&w);
        let world = common::site_of(&w);
        let _served = w.serves(&world);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{change}: {}", r.out);
        has(&r.out, "done #7 rc=20 status=aborted step=develop");
        let said = writes(&world);
        has(&said, "note: Tehas cycle stopped without a pull request");
        has(&said, "unmark State(Running)");
        // Each write is on record for the project the cycle started with.
        let calls = w.calls("store");
        let rows: Vec<&str> = calls
            .lines()
            .filter(|l| l.starts_with("journal-record "))
            .collect();
        assert!(rows.len() >= 3, "{change}: {calls}");
        for row in rows {
            has(row, r#""repo":"acme/widget""#);
        }
        lacks(&calls, "other/place");
        assert!(!w.row(&["cycle-show", "7"])["cycle"]["ended_at"].is_null());
    }
}

#[test]
fn a_store_gone_by_the_end_still_gets_the_issue_its_comment_and_no_label_changes() {
    let mut w = World::new("report-store-gone");
    w.ended("aborted", "develop", "", "");
    w.work(r#"rm "$TEHAS_HOME/libexec/store""#);
    let world = common::site_of(&w);
    let _served = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 70, "{}", r.out);
    assert!(!w.home.join("libexec/store").exists());
    let said = writes(&world);
    has(&said, "note: Tehas cycle stopped without a pull request");
    lacks(&said, "mark State(");
    has(&r.out, "its labels and its edit of the issue are not made");
    has(&r.out, "ERROR: the end of #7 is not on record (absent: ");
}
