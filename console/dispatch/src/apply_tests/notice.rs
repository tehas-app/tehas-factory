//! The two notices that an issue is told once, that it wants `tehas:ready` and
//! what `tehas:refine` does: a poll can die or lose the answer at any point of one.

use super::*;

const SAY: &str = "This issue wants a label.";
const KEY: &str = "wants-ready";

/// The notices, by what tells each.
const NOTICES: [&str; 2] = ["approval_said", "refine_said"];

/// The poll that tells issue 7 of `notice`.
fn tell(t: &mut World, notice: &str) -> Applied {
    let mut a = json!({"issue": 7, "say": SAY});
    a[notice] = json!(KEY);
    t.apply(json!([a]))
}

/// Whether the next poll reads that issue 7 was told of `notice`.
fn on_record(t: &World, notice: &str) -> bool {
    use crate::read::host::{approval_said, refine_told};
    let home = Path::new(&t.w.home);
    match notice {
        "refine_said" => refine_told(home) == [7],
        _ => approval_said(home).get("7").map(String::as_str) == Some(KEY),
    }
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
    let mut untold = Vec::new();
    for notice in NOTICES {
        for (ends, there) in [
            ("stops-before", false),
            ("stops-after", true),
            ("maybe", true),
        ] {
            let case = format!("{notice}, {ends}");
            let mut t = world();
            t.fail("send", &format!(r#"{{"type":"TicketNote"|{ends}"#));
            let first = std::panic::AssertUnwindSafe(|| tell(&mut t, notice));
            let dead = std::panic::catch_unwind(first);
            assert_eq!(dead.is_err(), ends != "maybe", "{case}");
            if on_record(&t, notice) {
                untold.push(case);
                continue;
            }
            fs::remove_file(t.dir.join("fail-send")).unwrap();
            reads_from(&mut t, &issue(there));
            let a = tell(&mut t, notice);
            assert_eq!(told(&t), 1, "{case}: {:?}", a.log);
            assert!(on_record(&t, notice), "{case}: {:?}", a.log);
        }
    }
    assert!(untold.is_empty(), "on record as told: {untold:?}");
}

/// While the issue cannot be read, a notice that may be on it is not said again
/// and is not on record as told.
#[test]
fn a_notice_that_may_be_there_waits_for_the_read_of_the_issue() {
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
    for notice in NOTICES {
        let mut t = world();
        t.fail("send", r#"{"type":"TicketNote"|stops-after"#);
        let first = std::panic::AssertUnwindSafe(|| tell(&mut t, notice));
        assert!(std::panic::catch_unwind(first).is_err());
        fs::remove_file(t.dir.join("fail-send")).unwrap();
        let site = Faulty::new(FakeSite::new(&issue(true)));
        let site = site.on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable);
        let writes = t.w.ports.take().unwrap().writes;
        t.w.ports = Some(Handles {
            writes,
            ..site_handles(&site)
        });
        let a = tell(&mut t, notice);
        assert_eq!(told(&t), 1, "{notice}: {:?}", a.log);
        assert!(!on_record(&t, notice), "{notice}");
        assert_eq!(a.log.len(), 1, "{notice}: {:?}", a.log);
    }
}

/// A notice that the site refused is told by the next poll, and one that was told
/// is not told again.
#[test]
fn a_notice_that_did_not_go_is_told_by_the_next_poll_and_once() {
    for notice in NOTICES {
        let mut t = world();
        t.fail("send", "TicketNote");
        tell(&mut t, notice);
        assert!(!on_record(&t, notice), "{notice}");
        fs::remove_file(t.dir.join("fail-send")).unwrap();
        let before = told(&t);
        for _ in 0..2 {
            tell(&mut t, notice);
            assert_eq!(told(&t), before + 1, "{notice}");
            assert!(on_record(&t, notice), "{notice}");
        }
    }
}
