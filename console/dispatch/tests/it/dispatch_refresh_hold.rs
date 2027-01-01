//! What holds a refresh, and the tehas:refreshing mark, where it takes more
//! than one poll or the calls the poll makes. The decisions alone are cases
//! of tests/fixtures/refresh.json. The answers of the site are the ports'
//! fake, served as the operator's site.

use crate::common;

use common::*;

#[test]
fn a_host_that_never_refreshed_does_not_ask_for_the_mark() {
    let w = World::new("hold-never");
    let s = w.serve(default_world());
    w.poll();
    // Nothing ran, and the site was asked for nothing: the mark the poll
    // would refresh is nowhere in what it did.
    no_gh_ran(&w);
    assert_eq!(s.writes(), [], "the site took a write: {:?}", s.asked());
}
