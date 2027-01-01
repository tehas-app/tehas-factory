//! The old control number is an ordinary issue: the poll reads it, acts on
//! its labels and says nothing about an exemption. Pause is the host flag
//! alone. The issue answers from the ports' fake, served as the operator's
//! site.

use crate::common;

use common::{lacks, pins_saved, plan_mark, served_world, PLAN_PIN};

#[test]
fn the_poll_says_nothing_about_an_exemption_for_the_old_control_number() {
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let world = site.ticket(1, |t| t.title("Control").text(common::WORDS).mark(plan));
    let (w, served) = served_world(&world, "control", 1);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    let r = w.poll();
    drop(served);
    lacks(&r.out, "the control issue is never worked on");
    lacks(&r.out, "it is the control issue");
}
