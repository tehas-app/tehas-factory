//! What holds a refresh, and the tehas:refreshing mark, where it takes more
//! than one poll or the calls the poll makes. The decisions alone are cases
//! of tests/fixtures/refresh.json.

mod common;

use common::*;

#[test]
fn a_host_that_never_refreshed_does_not_ask_for_the_mark() {
    let w = World::new("hold-never");
    w.poll();
    lacks(&w.gh(), "tehas:refreshing");
}
