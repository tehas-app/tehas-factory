//! The old control number is an ordinary issue: the poll reads it, acts on
//! its labels and says nothing about an exemption. Pause is the host flag
//! alone.

mod common;

use common::{has, lacks, World};

#[test]
fn the_old_control_issue_is_worked_on_like_any_issue() {
    let w = World::new("control");
    // A tehas:plan of an account outside the list: the poll takes it off
    // the old control number and says so on the issue, as it does on any
    // other issue. The exemption took no label of it and never did this.
    w.fx("ready.json", "[]");
    w.fx(
        "plans.json",
        r#"[{"number":1,"labels":[{"name":"tehas:plan"}]}]"#,
    );
    let r = w.poll();
    let gh = w.gh();
    has(&gh, "issues/1");
    has(&gh, "-X DELETE repos/acme/widget/issues/1/labels");
    has(&gh, "Tehas took `tehas:plan` off this issue.");
    lacks(&r.out, "never worked on");
}

#[test]
fn the_poll_says_nothing_about_an_exemption_for_the_old_control_number() {
    let w = World::new("control");
    w.fx(
        "plans.json",
        r#"[{"number":1,"labels":[{"name":"tehas:plan"}]}]"#,
    );
    let r = w.poll();
    lacks(&r.out, "the control issue is never worked on");
    lacks(&r.out, "it is the control issue");
}
