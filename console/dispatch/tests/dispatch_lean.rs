//! The one driver through the real read of a poll: what starts lean, what is
//! refused and what is said of it. The rules are in tests/fixtures/lean.json;
//! the site answers from the ports' fake and no gh stands in for it.

mod common;

use common::{
    bot_by_login, credited_mark, has, lacks, no_gh_ran, park_body, pins_saved, ready_known,
    ready_mark, said_of, served_world, World, READY_MARK, READY_PIN, WORDS,
};
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::World as Site;
use tehas_ports::{At, Choice, Mark, State};

/// 2026-10-01T00:00:00Z, the time of the labels.
const AT: i64 = 1_790_812_800;

/// The site with #7 ready by alice, its text `text`, with the driver label of
/// `choice` from her too.
fn ready(text: &str, choice: Option<Choice>) -> Site {
    let site = Site::new().named("acme/widget");
    let mark = ready_mark(&site);
    let asked = credited_mark(&site, mark.clone(), "alice", AT, READY_PIN);
    let chosen = choice.map(|c| {
        let m = Mark::Choice(c);
        site.board_id(&m, &pin(c));
        let e = credited_mark(&site, m.clone(), "alice", AT - 60, &pin(c));
        (m, e)
    });
    site.ticket(7, |t| {
        let t = t.title("Seven").text(text).mark(mark).seeded(asked);
        match chosen {
            Some((m, e)) => t.mark(m).seeded(e),
            None => t,
        }
    })
}

fn pin(c: Choice) -> String {
    format!("LA_choice_{}", format!("{c:?}").to_lowercase())
}

/// The host of `site`, the marks' ids pinned.
fn host(site: &Site) -> (World, Served) {
    let (w, served) = served_world(site, "lean", 1);
    bot_by_login(&w);
    pins_saved(
        &w,
        &[
            (READY_MARK, READY_PIN),
            ("tehas:lean", &pin(Choice::Lean)),
            ("tehas:classic", &pin(Choice::Classic)),
        ],
    );
    (w, served)
}

/// Whether #7 still carries the mark of the ask.
fn still_asked(site: &Site) -> bool {
    let off = tehas_ports::Mark::Act(tehas_ports::Act::Approve);
    !site
        .wrote()
        .iter()
        .any(|x| matches!(&x.what, tehas_ports::Write::Unmark { mark, .. } if *mark == off))
}

#[test]
fn a_lean_default_no_longer_stops_the_poll() {
    let (w, _served) = host(&Site::new().named("acme/widget"));
    w.slots(1, &["TEHAS_DRIVER=lean"]);
    let r = w.poll();
    lacks(&r.out, "needs the feature lean");
    assert_ne!(r.rc, 78, "{}", r.out);
}

#[test]
fn tehas_lean_off_stops_the_poll_with_78_before_it_asks_the_site() {
    let site = ready(WORDS, None);
    let (w, _served) = host(&site);
    w.slots(1, &["TEHAS_LEAN=off"]);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_LEAN is off and lean has been the only driver since 2.4: take the line out or set it to on",
    );
    assert!(site.wrote().is_empty(), "{:?}", site.wrote());
    assert_eq!(w.started(), "");
    no_gh_ran(&w);
}

#[test]
fn an_unlabelled_start_runs_lean_and_its_record_says_the_default_chose() {
    let (w, _served) = host(&ready(WORDS, None));
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, "7 "), "{}", r.out);
    assert_eq!(
        w.approval("[.driver, .driver_by] | tostring", 7),
        r#"["lean","default"]"#
    );
}

#[test]
fn a_start_with_tehas_lean_runs_lean_and_its_record_names_no_default() {
    let (w, _served) = host(&ready(WORDS, Some(Choice::Lean)));
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, "7 "), "{}", r.out);
    assert_eq!(
        w.approval("[.driver, .driver_by] | tostring", 7),
        r#"["lean",null]"#
    );
}

#[test]
fn a_start_whose_text_holds_no_block_starts_nothing_and_says_why_once() {
    let site = ready("Make it fast, with no block.", None);
    let (w, _served) = host(&site);
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, ""), "{}", r.out);
    assert!(!still_asked(&site), "{:?}", site.wrote());
    let said = said_of(&site, 7);
    assert_eq!(said.len(), 1, "{said:?}");
    has(&said[0], "Tehas took `tehas:ready` off this issue and started nothing: its text holds no `pi-spec v1` block for the lean driver to read");
}

/// A block that asks for what lean cannot deliver starts as any other. The
/// comment of the start says so, and no later poll says it again.
#[test]
fn a_start_whose_block_asks_for_a_test_lean_takes_back_goes_on_and_says_so_once() {
    let site = ready(
        "```pi-spec v1\n{\"criteria\": [{\"id\": \"AC1\", \"text\": \"A test in a/tests/b.rs shows it to <!-- tehas:park --> @alice.\"}]}\n```",
        None,
    );
    let (w, _served) = host(&site);
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, "7 "), "{}", r.out);
    w.poll();
    let said = said_of(&site, 7);
    let of_it: Vec<&String> = said
        .iter()
        .filter(|s| s.contains("cannot deliver"))
        .collect();
    assert_eq!(of_it.len(), 1, "{said:?}");
    has(of_it[0], "Tehas cycle started on ");
    has(of_it[0], "\n\nThe lean driver cannot deliver all of the `pi-spec v1` block as it is written:\n\n- AC1 asks for a test at `a/tests/b.rs`.");
    has(of_it[0], "\n\nThe cycle starts all the same.");
    lacks(of_it[0], "tehas:park");
    lacks(of_it[0], "shows it to");
}

#[test]
fn a_start_whose_block_lean_can_deliver_says_nothing_of_it() {
    let site = ready(WORDS, None);
    let (w, _served) = host(&site);
    w.poll();
    let said = said_of(&site, 7).join("\n");
    has(&said, "Tehas cycle started on ");
    lacks(&said, "cannot deliver");
}

#[test]
fn a_standing_tehas_classic_starts_nothing_and_says_why() {
    let site = ready(WORDS, Some(Choice::Classic));
    let (w, _served) = host(&site);
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, ""), "{}", r.out);
    has(&r.out, "skip #7: tehas:classic asks for the classic driver, which has been refused since 2.4; nothing starts until it comes off");
    assert!(!still_asked(&site), "{:?}", site.wrote());
    let said = said_of(&site, 7);
    assert_eq!(said.len(), 1, "{said:?}");
    has(&said[0], "`tehas:classic` asks for the classic driver, and the lean driver is the only driver since 2.4");
}

/// #7, its tehas:lean from alice, parked on `reason` after a cycle whose record had the input `input`,
/// its Retry box ticked by alice.
fn retried(input: &str, reason: &str) -> (Site, World, Served) {
    retried_on(WORDS, true, input, reason)
}

/// [`retried`] on an issue whose text is `text`, without tehas:lean where it
/// is not `labelled`.
fn retried_on(text: &str, labelled: bool, input: &str, reason: &str) -> (Site, World, Served) {
    let site = Site::new().named("acme/widget");
    ready_mark(&site);
    ready_known(&site);
    let lean = Mark::Choice(Choice::Lean);
    site.board_id(&lean, &pin(Choice::Lean));
    let chosen = credited_mark(&site, lean.clone(), "alice", AT - 60, &pin(Choice::Lean));
    let site = site.ticket(7, |t| {
        let t = t.title("Seven").text(text);
        let t = match labelled {
            true => t.mark(lean).seeded(chosen),
            false => t,
        };
        t.mark(Mark::State(State::NeedsPerson))
            .mark(Mark::State(State::Question))
            .note(4001, "tehas-bot", At::new(AT), &park_body(&[" ", " "]))
            .note(4002, "alice", At::new(AT + 3600), "retry")
    });
    let (w, served) = host(&site);
    w.fs("lean-input.json", input);
    let file = w.t().join("lean-input.json");
    w.t_approve(
        7,
        "alice",
        "approved",
        1_700_000_000,
        &["--input-file", &file.to_string_lossy()],
    );
    w.t_started(7, None, &[]);
    let r = w.sh(
        r#"flock -w 5 "$T_CYCLES/7.lock" "$T/store-bin" cycle-end 7 --attempt 1 --status failed --parked >/dev/null"#,
    );
    assert_eq!(r.rc, 0, "the store refused the end of #7: {}", r.out);
    w.t_park(7, reason, "4001", &[]);
    (site, w, served)
}

#[test]
fn a_retry_of_a_record_that_names_lean_or_no_driver_runs_lean() {
    for input in [r#"{"links":[],"driver":"lean"}"#, r#"{"links":[]}"#] {
        let (_site, w, _served) = retried(input, "failed");
        let r = w.poll();
        assert_eq!(
            (r.rc, w.started().as_str()),
            (0, "7 "),
            "{input}: {}",
            r.out
        );
        assert_eq!(w.approval(".driver", 7), "lean", "{input}");
    }
}

/// An approval given before 2.4 names no driver, and its retry needs the block
/// a new start does. A record that names lean goes on as it says.
#[test]
fn a_retry_on_an_approval_that_names_no_driver_needs_the_block() {
    const LEAN: &str = r#"{"links":[],"driver":"lean"}"#;
    const NONE: &str = r#"{"links":[]}"#;
    let plain = "Make it fast, with no block.";
    for labelled in [true, false] {
        for (text, input, starts) in [
            (plain, NONE, false),
            (WORDS, NONE, true),
            (plain, LEAN, true),
        ] {
            let case = format!("{input} {labelled} {text}");
            let (site, w, _served) = retried_on(text, labelled, input, "failed");
            let r = w.poll();
            let want = if starts { "7 " } else { "" };
            assert_eq!((r.rc, w.started().as_str()), (0, want), "{case}: {}", r.out);
            let said = said_of(&site, 7);
            if starts {
                assert_eq!(w.approval(".driver", 7), "lean", "{case}");
                continue;
            }
            has(&r.out, "skip #7: the retry that alice answered is not started: its text holds no `pi-spec v1` block for the lean driver to read");
            assert_eq!(said.len(), 1, "{case}: {said:?}");
            has(&said[0], "Retry was asked for and nothing was started: its text holds no `pi-spec v1` block for the lean driver to read");
            has(
                &said[0],
                "A person writes that block, then answers retry again.",
            );
        }
    }
}

#[test]
fn a_retry_of_a_record_that_names_the_old_driver_starts_nothing_and_says_why() {
    let (site, w, _served) = retried(r#"{"links":[],"driver":"classic"}"#, "failed");
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, ""), "{}", r.out);
    has(&r.out, "skip #7: the approval on record names driver classic, which has been refused since 2.4; nothing starts until the approval is raised again");
    has(
        &said_of(&site, 7).join("\n"),
        "the approval on record for this issue names driver `classic`",
    );
}

#[test]
fn a_retry_on_the_park_of_a_refused_lean_start_waits() {
    let (site, w, _served) = retried(r#"{"links":[],"driver":"lean"}"#, "lean-refused");
    let r = w.poll();
    assert_eq!((r.rc, w.started().as_str()), (0, ""), "{}", r.out);
    has(&r.out, "wait #7: a retry was answered on the park of a lean start this tehas cannot run; the lean driver is the only driver since 2.4");
    assert!(said_of(&site, 7).is_empty(), "{:?}", said_of(&site, 7));
}
