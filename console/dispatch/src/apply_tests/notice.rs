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

/// The file of the record of `notice` on issue 7.
fn record_of(t: &World, notice: &str) -> std::path::PathBuf {
    let home = Home::new(&t.w.home);
    match notice {
        "refine_said" => home.refine_said(7),
        _ => home.approval_said(7),
    }
}

/// What a write that was cut leaves reads as told nowhere: nothing in the record,
/// half of a try in it, or half of a file beside it. The next poll tells the issue.
#[test]
fn a_record_that_was_cut_tells_nobody_that_the_issue_was_told() {
    for notice in NOTICES {
        for (cut, beside) in [("", false), (r#"{"tried":17"#, false), ("wants", true)] {
            let case = format!("{notice}, {cut:?}, beside it {beside}");
            let mut t = world();
            let mut at = record_of(&t, notice).into_os_string();
            fs::create_dir_all(Path::new(&at).parent().unwrap()).unwrap();
            if beside {
                at.push(".new");
            }
            fs::write(&at, cut).unwrap();
            assert!(!on_record(&t, notice), "{case}");
            let a = tell(&mut t, notice);
            assert_eq!(told(&t), 1, "{case}: {:?}", a.log);
            assert!(on_record(&t, notice), "{case}");
        }
    }
}

/// While the try cannot be put on record no comment goes, and what was on record
/// stays as it was. The next poll tells the issue.
#[test]
fn a_try_that_cannot_be_kept_says_nothing() {
    for notice in NOTICES {
        let mut t = world();
        // A folder of the name that the record is written under first.
        let record = record_of(&t, notice);
        let mut first = record.clone().into_os_string();
        first.push(".new");
        fs::create_dir_all(Path::new(&first).join("full")).unwrap();
        let a = tell(&mut t, notice);
        assert_eq!(told(&t), 0, "{notice}");
        assert!(!record.exists() && !on_record(&t, notice), "{notice}");
        assert!(
            a.log[0].starts_with("WARN: could not write "),
            "{:?}",
            a.log
        );
        fs::remove_dir_all(&first).unwrap();
        tell(&mut t, notice);
        assert_eq!(told(&t), 1, "{notice}");
        assert!(on_record(&t, notice), "{notice}");
    }
}

/// The words of a notice read otherwise at the next poll. The comment that went is
/// found by the words it went with, and one that did not go is said with them.
#[test]
fn a_notice_whose_words_changed_is_told_once() {
    for notice in NOTICES {
        for (ends, there) in [("stops-after", true), ("stops-before", false)] {
            let case = format!("{notice}, {ends}");
            let mut t = world();
            t.fail("send", &format!(r#"{{"type":"TicketNote"|{ends}"#));
            let first = std::panic::AssertUnwindSafe(|| tell(&mut t, notice));
            assert!(std::panic::catch_unwind(first).is_err(), "{case}");
            fs::remove_file(t.dir.join("fail-send")).unwrap();
            reads_from(&mut t, &issue(there));
            let mut a = json!({"issue": 7, "say": "It wants a label, and a hold is on it."});
            a[notice] = json!(KEY);
            let a = t.apply(json!([a]));
            assert_eq!(told(&t), 1, "{case}: {:?}", a.log);
            assert!(on_record(&t, notice), "{case}");
            let w = t.writes();
            let said = w.iter().find(|c| noted(c, None)).unwrap();
            assert_eq!(note_text(said), SAY, "{case}");
        }
    }
}
