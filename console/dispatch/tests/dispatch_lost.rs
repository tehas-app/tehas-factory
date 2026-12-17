//! A cycle that died without a word: its record is open and no process holds
//! its lock. The poll asks the store to end it as lost, which writes its line
//! of history (T11.3), once it has been quiet as long as publish takes to
//! show it lost.

mod common;

use common::*;
use serde_json::json;

#[test]
fn an_open_record_heard_from_just_now_is_left_alone() {
    let w = World::new("lost-heard");
    w.t_started(8, None, &["--by-hand"]);
    let attempt = w.attempt(8);
    let r = w.poll();
    assert!(!r.out.contains("lost #8"), "{}", r.out);
    assert!(!r.out.contains("WARN: the lost cycle"), "{}", r.out);
    assert_eq!(w.row(&["history-show", "8"])["rows"], json!([]));
    assert_eq!(w.attempt(8), attempt);
}
