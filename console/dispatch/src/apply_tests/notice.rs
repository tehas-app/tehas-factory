//! The notice that an issue wants `tehas:ready`, told once: a poll can die or
//! lose the answer at any point of it.

use super::*;

const SAY: &str = "This issue wants a label.";
const KEY: &str = "wants-ready";

/// The poll that tells issue 7.
fn tell(t: &mut World) -> Applied {
    t.apply(json!([{"issue": 7, "approval_said": KEY, "say": SAY}]))
}

/// What is on record of the notice, as the next poll reads it.
fn on_record(t: &World) -> Option<String> {
    let said = crate::read::host::approval_said(Path::new(&t.w.home));
    said.get("7").cloned()
}

/// The comments that went.
fn told(t: &World) -> usize {
    let w = t.writes();
    w.iter().filter(|c| noted(c, None)).count()
}

/// Issue 7, with the notice on it where `there`.
fn issue(there: bool) -> tehas_ports::fake::World {
    use tehas_ports::{fake::FACTORY, At};
    open_issues().ticket(7, |i| match there {
        true => i.note(4001, FACTORY, At::new(tehas_core::time::now()), SAY),
        false => i,
    })
}

/// A poll that dies before the comment, after it, or without its answer leaves
/// no record that the issue was told. The next one tells it, or finds that it was
/// told, and never tells it twice.
#[test]
fn a_poll_that_dies_around_a_notice_leaves_nobody_untold() {
    for (ends, there) in [
        ("stops-before", false),
        ("stops-after", true),
        ("maybe", true),
    ] {
        let mut t = world();
        t.fail("send", &format!(r#"{{"type":"TicketNote"|{ends}"#));
        let dead = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tell(&mut t)));
        assert_eq!(dead.is_err(), ends != "maybe", "{ends}");
        assert_ne!(on_record(&t).as_deref(), Some(KEY), "{ends}");
        fs::remove_file(t.dir.join("fail-send")).unwrap();
        reads_from(&mut t, &issue(there));
        let a = tell(&mut t);
        assert_eq!(told(&t), 1, "{ends}: {:?}", a.log);
        assert_eq!(on_record(&t).as_deref(), Some(KEY), "{ends}: {:?}", a.log);
    }
}

/// While the issue cannot be read, a notice that may be on it is not said again
/// and is not on record as told.
#[test]
fn a_notice_that_may_be_there_waits_for_the_read_of_the_issue() {
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
    let mut t = world();
    t.fail("send", r#"{"type":"TicketNote"|stops-after"#);
    let dead = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tell(&mut t)));
    assert!(dead.is_err());
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    let site = Faulty::new(FakeSite::new(&issue(true)));
    let site = site.on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable);
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..site_handles(&site)
    });
    let a = tell(&mut t);
    assert_eq!(told(&t), 1, "{:?}", a.log);
    assert_ne!(on_record(&t).as_deref(), Some(KEY));
    assert_eq!(a.log.len(), 1, "{:?}", a.log);
}

/// A notice that the site refused is told by the next poll.
#[test]
fn a_notice_that_did_not_go_is_told_by_the_next_poll() {
    let mut t = world();
    t.fail("send", "TicketNote");
    tell(&mut t);
    assert_ne!(on_record(&t).as_deref(), Some(KEY));
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    let before = told(&t);
    tell(&mut t);
    assert_eq!(told(&t), before + 1);
    assert_eq!(on_record(&t).as_deref(), Some(KEY));
}
