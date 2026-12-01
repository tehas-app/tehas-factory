//! The control issue is never work: what of it the poll does not read. The
//! rules are in tests/fixtures/control.json.

mod common;

use common::{count_lines, has, lacks, World};

#[test]
fn a_plan_on_the_control_issue_does_not_read_its_text() {
    let w = World::new("control");
    w.fx("ready.json", "[]");
    w.fx(
        "plans.json",
        r#"[{"number":1,"labels":[{"name":"tehas:plan"}]}]"#,
    );
    w.rm_fx("issue-1.json");
    let r = w.poll();
    assert_eq!(
        count_lines(&w.gh(), "issue view 1 --repo acme/widget --json title,body"),
        0,
        "{}",
        w.gh()
    );
    has(
        &r.out,
        "skip #1: the control issue is never worked on (`tehas:plan`)",
    );
}

#[test]
fn the_poll_fetches_nothing_of_the_control_issue() {
    let w = World::new("control");
    // The issue no list names, with a plan on it: the poll asks its number
    // of the queue and its changes, but reads no labels and no timeline of
    // it and never views it whole.
    w.fx(
        "plans.json",
        r#"[{"number":1,"labels":[{"name":"tehas:plan"}]}]"#,
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    let gh = w.gh();
    lacks(&gh, "issues/1");
    lacks(&gh, "issue view 1 ");
    has(
        &r.out,
        "skip #1: the control issue is never worked on (`tehas:plan`)",
    );
}
