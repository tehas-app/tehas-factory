//! A cycle that holds its lock and has gone quiet, and what the poll asks of
//! its unit. The issue's read answers from the ports' fake, served as the
//! operator's site.

use crate::common;
use crate::quiet;

use common::*;
use quiet::*;

#[test]
fn a_cycle_heard_from_lately_or_one_that_took_its_lock_lately_is_left_alone() {
    // #9, the quiet cycle's issue, is open on the site as its own read
    // gives it. The poll reads the host and leaves the cycle alone.
    let world = default_world().ticket(9, |t| t.title("Nine").text(common::WORDS));
    let w = World::new("quiet-lately");
    let s = w.serve(world);
    stop_stub(&w, "");
    quiet_cycle(&w, 20, 3600);
    lacks(&w.poll().out, "holds its lock but");
    w.release();
    // A live file left by the issue's last cycle, and a new one still starting.
    quiet_cycle(&w, 86400, 60);
    lacks(&w.poll().out, "holds its lock but");
    assert_eq!(stops(&w), "");
    // Nothing ran, and the site took no write: left alone means the same
    // on the site as on the host.
    no_gh_ran(&w);
    assert_eq!(
        s.writes(),
        [],
        "the poll wrote to the site: {:?}",
        s.asked()
    );
}
