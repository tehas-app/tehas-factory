//! tehas:lean through the real read of a poll. The site answers from the
//! ports' fake: with the feature off the guard stops the poll before it asks
//! the site anything, and no gh stands in for the site either.

mod common;

use common::{has, no_gh_ran, served_world};

#[test]
fn with_lean_off_a_lean_default_stops_the_poll_with_78_before_it_calls_github() {
    let world = tehas_ports::fake::World::new().named("acme/widget");
    let (w, served) = served_world(&world, "lean", 1);
    w.slots(1, &["TEHAS_DRIVER=lean"]);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_DRIVER=lean needs the feature lean, and lean is still being built in this release",
    );
    no_gh_ran(&w);
    drop(served);
}
