//! tehas:lean through the real read of a poll. The rules are in
//! tests/fixtures/lean.json.

mod common;

use common::{has, World};

#[test]
fn with_lean_off_a_lean_default_stops_the_poll_with_78_before_it_calls_github() {
    let w = World::new("lean");
    w.slots(1, &["TEHAS_DRIVER=lean"]);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_DRIVER=lean needs the feature lean, and lean is still being built in this release",
    );
    assert_eq!(w.gh(), "");
}
