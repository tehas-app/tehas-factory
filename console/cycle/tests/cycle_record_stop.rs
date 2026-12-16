//! A cycle stopped at a limit or by a person: the time limit, the stall, the
//! signal, the caps it parks under, and the notes it reads.

mod common;

use common::{has, twin, World};

/// Whether a note of the cycle's state is gone.
fn gone(w: &World, name: &str) -> bool {
    !w.state().join(name).exists()
}

fn now() -> i64 {
    tehas_core::time::now()
}

#[test]
fn a_runner_tehas_stopped_past_its_time_limit_is_reported_as_a_timeout_and_parked() {
    let (w, _, said) = twin("rs-past", |w| {
        w.ended("interrupted", "develop", "", "");
        w.work(r#"echo 21600 >"$T_CYCLES/7.timed"; exit 2"#);
    });
    has(&said, "status `timeout`, last step `develop`");
    has(
        &said,
        "It ran past its time limit of 360 min at step `develop`",
    );
    has(&said, "mark State(NeedsPerson)");
    assert!(gone(&w, "7.timed"));
}

#[test]
fn a_name_that_is_not_one_a_comment_can_carry_is_cut_and_the_stop_is_still_said() {
    let (w, _, said) = twin("rs-marker-noname", |w| {
        w.ended("interrupted", "develop", "", "");
        // A marker of one word: the cycle says the stop without a name rather
        // than saying none.
        w.fx("marker-line", &format!("{}\n", now()));
        w.work(r#"cat "$T/fx/marker-line" >"$T_CYCLES/7.stopped"; echo {} >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; exit 2"#);
    });
    has(
        &said,
        "A person stopped it with `tehas stop` (name not recorded, at ",
    );
    assert!(gone(&w, "7.stopped"));
}
