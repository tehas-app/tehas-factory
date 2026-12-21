//! The check of an issue's text as its cycle starts, on the served path: the
//! fake world answers the read of the issue.

mod work;

use serde_json::json;
use tehas_core::question::question_marker;
use tehas_ports::fake::{BlueprintsOp, Op, World as FakeWorld};
use work::World;

const READ: &str = "Read the old export.";

/// The exit of a start where the site holds `text`, with `approved` on record: 2 from the stub runner when it starts, 4 when the texts differ.
fn start(name: &str, approved: &str, text: &str) -> i32 {
    let w = World::new(name);
    w.images_off();
    w.serve(
        FakeWorld::new()
            .named("acme/widget")
            .ticket(7, |t| t.text(text).raw(text)),
    );
    w.record_is("alice", approved, &[]);
    let r = w.work7();
    // Either way it was the read that decided: the site was asked for it.
    assert_eq!(w.port_calls(Op::Blueprints(BlueprintsOp::Blueprint)), 1);
    assert_eq!(w.cycle_args().is_empty(), r.rc == 4, "{}", r.out);
    r.rc
}

#[test]
fn start_runs_on_the_marked_text_and_refuses_a_changed_one() {
    for kind in ["park", "other"] {
        let text = format!("{READ}\n\n{}", question_marker(kind, 7, 1));
        let other = format!("{READ}\n\n{}", question_marker(kind, 7, 2));
        assert_eq!(start("it-1", &text, &text), 2, "{kind}");
        assert_eq!(start("it-2", READ, &text), 4, "{kind}");
        assert_eq!(start("it-3", &text, READ), 4, "{kind}");
        assert_eq!(start("it-4", &text, &other), 4, "{kind}");
    }
    assert_eq!(start("it-5", READ, READ), 2);
}

/// The site holds an empty text, or gives none at all. Each has the sum
/// `printf '' | sha256sum` gives, and other line ends change no sum.
#[test]
fn start_sums_an_absent_text_empty_and_ignores_line_ends() {
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    for given in [true, false] {
        let w = World::new("it-6");
        w.images_off();
        w.serve(FakeWorld::new().named("acme/widget").blueprint(7, |b| {
            if given {
                b.raw("")
            } else {
                b.no_raw()
            }
        }));
        w.record_is("alice", "Words.", &[]);
        w.record_edit(|r| r["body_sha256"] = json!(empty));
        let r = w.work7();
        assert_eq!(r.rc, 2, "a text given {given}: {}", r.out);
    }
    assert_eq!(start("it-7", "One.\nTwo.\n", "One.\r\nTwo.\r\n"), 2);
}
