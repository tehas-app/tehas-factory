//! An issue's text from an answer to the check at the start of its cycle. The
//! harness gives the answers through the ports' fake, served as the
//! operator's site: these test what tehas reads of an answer, and not what
//! the site sends.

mod common;

use common::{
    credited_mark, epoch, pin_ready, ready_known, ready_mark, served_world, uid, with_spec, World,
    READY_PIN,
};
use tehas_core::approval::{hold, LastEdit};
use tehas_core::question::question_marker;

const READ: &str = "Read the old export.";
const TITLE: &str = "Faster search";

/// The site with issue 7 as its only ticket, open, its text `text` and its
/// title `title`.
fn site7(title: &str, text: &str) -> tehas_ports::fake::World {
    tehas_ports::fake::World::new().ticket(7, |t| t.title(title).text(text))
}

/// The site with issue 7 open, its text `text`, ready and labelled by alice.
fn ready_site7(text: &str) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    site.ticket(7, |t| t.title(TITLE).text(text).mark(ready).seeded(asked))
}

/// Whether the cycle's check at its start takes `body` for the approved text.
fn taken(w: &World, body: &str) -> bool {
    let record = serde_json::from_str(&w.approval(".", 7)).ok();
    hold(record.as_ref(), Some(body), Some(TITLE)).is_ok()
}

/// A poll that starts the issue, then the check at the start.
fn starts_on(name: &str, text: &str) {
    let text = &with_spec(text);
    let world = ready_site7(text);
    let (w, served) = served_world(&world, name, 1);
    pin_ready(&w);
    let r = w.poll();
    drop(served);
    assert_eq!((r.rc, w.started().as_str()), (0, "7 "), "{}", r.out);
    assert!(taken(&w, text), "{}", w.approval(".", 7));
    assert!(!taken(&w, &format!("{text} More.")));
}

#[test]
fn start_takes_a_park_marker_text_as_approved() {
    let text = format!("{READ}\n\n{}", question_marker("park", 7, 1));
    starts_on("it-1", &text);
}

#[test]
fn start_takes_another_marker_text_as_approved() {
    let text = format!("{READ}\n\n{}", question_marker("other", 7, 1));
    starts_on("it-2", &text);
}

#[test]
fn start_takes_a_long_park_marker_text() {
    let long = "Read the old export line by line. ".repeat(10);
    starts_on(
        "it-3",
        &format!("{long}\n\n{}", question_marker("park", 7, 1)),
    );
}

#[test]
fn start_takes_a_plain_text() {
    starts_on("it-4", READ);
}

#[test]
fn start_records_the_lf_sum_of_a_crlf_body() {
    let two = tehas_core::sum::sha256_hex(
        with_spec(
            "Read the old export.
Write the new store.
",
        )
        .as_bytes(),
    );
    let none = tehas_core::sum::sha256_hex(with_spec("").as_bytes());
    for (name, text, sum) in [
        (
            "it-5",
            "Read the old export.\r\nWrite the new store.\r\n",
            &two,
        ),
        (
            "it-6",
            "Read the old export.
Write the new store.
",
            &two,
        ),
        ("it-7", "", &none),
    ] {
        starts_on(name, text);
        let world = ready_site7(&with_spec(text));
        let (w, served) = served_world(&world, name, 1);
        pin_ready(&w);
        w.poll();
        drop(served);
        assert_eq!(&w.approval(".body_sha256", 7), sum, "{name}");
    }
}

/// A poll after the host approved `approved`, with `now` as the text. The
/// issue sits open on the site with no mark, started by nothing but its
/// approval on record.
fn host(name: &str, approved: &str, now: &str) -> World {
    let world = site7(TITLE, now);
    ready_known(&world);
    let (w, served) = served_world(&world, name, 1);
    pin_ready(&w);
    let sum = tehas_core::sum::sha256_hex(approved.as_bytes());
    let at = epoch("2026-10-01T00:00:00Z");
    w.t_approve(7, "host", "host", at, &["--body-sha", &sum]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    w
}

fn host_goes(kind: &str) {
    let text = with_spec(&format!("{READ}\n\n{}", question_marker(kind, 7, 1)));
    let w = host(&format!("it-8-{kind}"), &text, &text);
    assert_eq!(w.started(), "7 ");
    assert!(taken(&w, &text));
}

#[test]
fn the_host_start_takes_a_park_marker_text() {
    host_goes("park");
}

#[test]
fn the_host_start_takes_another_marker_text() {
    host_goes("other");
}

fn host_holds(kind: &str) {
    let text = format!("{READ}\n\n{}", question_marker(kind, 7, 1));
    let w = host(&format!("it-9-{kind}"), READ, &text);
    assert!(!taken(&w, &text));
    assert_eq!(w.started(), "");
}

#[test]
fn the_host_start_holds_when_a_park_marker_came_after() {
    host_holds("park");
}

#[test]
fn the_host_start_holds_when_another_marker_came_after() {
    host_holds("other");
}

/// The park of issue 7 owes a refine, `who` started its cycle, and the issue
/// is in `state`. Two polls on one store, and what each one printed.
fn refine_polls(name: &str, who: &str, state: &str) -> (World, [String; 2]) {
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        let t = t.title(TITLE).text(READ);
        if state.eq_ignore_ascii_case("closed") {
            t.closed(tehas_ports::CloseReason::NotPlanned)
        } else {
            t
        }
    });
    let (w, served) = served_world(&world, name, 1);
    let sum = tehas_core::sum::sha256_hex(READ.as_bytes());
    w.t_approve(7, who, "approved", 1_700_000_001, &["--body-sha", &sum]);
    w.t_started(7, None, &[]);
    let r = w.sh(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status parked \
         --cap intent-park --park-reason underspecified --parked",
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    w.t_park(7, "intent-park", "4001", &[]);
    assert_eq!(retries(&w), 0);
    let polls = [0, 1].map(|_| {
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(w.plan_calls(), "");
        assert_eq!(w.notes_any(), 0);
        assert_eq!(retries(&w), 1);
        r.out
    });
    drop(served);
    (w, polls)
}

fn retries(w: &World) -> u64 {
    let row = w.row(&["park-show", "7"]);
    row["park"]["retries"].as_u64().unwrap()
}

/// The first poll logs `why` once, and the next one does not.
fn refine_is_spent(name: &str, who: &str, state: &str, why: &str) {
    let (_w, [one, two]) = refine_polls(name, who, state);
    let line = format!("skip #7: not refined: {why}");
    assert_eq!(one.matches("not refined").count(), 1, "{one}");
    assert!(one.contains(&line), "{one}");
    assert_eq!(two.matches("not refined").count(), 0, "{two}");
}

#[test]
fn refine_is_spent_once_for_a_closed_issue_after_alice() {
    refine_is_spent("it-10", "alice", "CLOSED", "it is closed");
}

#[test]
fn refine_is_spent_once_for_a_closed_issue_after_carol() {
    refine_is_spent("it-11", "carol", "CLOSED", "it is closed");
}

#[test]
fn refine_is_spent_once_when_the_starter_may_not_label() {
    let why = "its cycle was not started by an account that may label (carol)";
    refine_is_spent("it-12", "carol", "OPEN", why);
}

/// The approval of a start keeps the last edit that the poll read with the
/// text, and says so of a text nobody edited.
#[test]
fn a_start_keeps_the_last_edit_of_its_text() {
    let text = &with_spec(READ);
    let filter = "[.last_edit.at, .last_edit.by]";
    for (name, edited) in [("it-8", false), ("it-9", true)] {
        let world = ready_site7(text);
        let mut kept = "[null,null]".to_string();
        if edited {
            let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
            let at = tehas_core::time::iso(world.now().secs());
            world.edit_elsewhere(&key, text, "alice");
            kept = format!(r#"["{at}","alice"]"#);
        }
        let (w, served) = served_world(&world, name, 1);
        pin_ready(&w);
        let r = w.poll();
        drop(served);
        assert_eq!((r.rc, w.started().as_str()), (0, "7 "), "{}", r.out);
        assert_eq!(w.approval(filter, 7), kept, "{name}");
    }
}

/// The approval of a start keeps the id of the last editor too, and the start
/// is held to it: in the second judged, another account of the same login is
/// another editor.
#[test]
fn a_start_is_held_to_the_id_of_the_last_editor() {
    let text = &with_spec(READ);
    let world = ready_site7(text);
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    let at = Some(world.now());
    world.edit_elsewhere(&key, text, "alice");
    let (w, served) = served_world(&world, "it-13", 1);
    // The served site gives each account its number.
    let as_id = |id: u64| {
        let mut a = world.account("alice", tehas_ports::Realm::CodeHost);
        a.id = Some(tehas_ports::AccountId::new(id.to_string()));
        a
    };
    let (alice, other) = (uid("alice"), uid("alice") + 1);
    pin_ready(&w);
    let r = w.poll();
    drop(served);
    assert_eq!((r.rc, w.started().as_str()), (0, "7 "), "{}", r.out);
    let kept: LastEdit = serde_json::from_str(&w.approval(".last_edit", 7)).unwrap();
    assert_eq!(kept.id, Some(alice.to_string()));
    assert_eq!(kept.hold(at, Some(&as_id(alice))), Ok(()));
    assert!(kept.hold(at, Some(&as_id(other))).is_err(), "{kept:?}");
}
