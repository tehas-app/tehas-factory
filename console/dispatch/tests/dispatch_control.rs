//! The old control number is an ordinary issue: the poll reads it, acts on
//! its labels and says nothing about an exemption. Pause is the host flag
//! alone.

mod common;

use common::{lacks, World};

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
