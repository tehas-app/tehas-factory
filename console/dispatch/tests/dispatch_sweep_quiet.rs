//! A cycle that holds its lock and has gone quiet, and what the poll asks of
//! its unit.

mod common;
mod quiet;

use common::*;
use quiet::*;

#[test]
fn a_cycle_heard_from_lately_or_one_that_took_its_lock_lately_is_left_alone() {
    let w = World::new("quiet-lately");
    stop_stub(&w, "");
    quiet_cycle(&w, 20, 3600);
    lacks(&w.poll().out, "holds its lock but");
    w.release();
    // A live file left by the issue's last cycle, and a new one still starting.
    quiet_cycle(&w, 86400, 60);
    lacks(&w.poll().out, "holds its lock but");
    assert_eq!(stops(&w), "");
}
