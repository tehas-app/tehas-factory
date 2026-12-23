//! Admission by the slice's room and pressure, as the poll reads them from the
//! cgroup tree, and the holds that leave planning and ticks alone. The pure
//! rules are in tests/fixtures/room.json. The disk, slice and pressure laws
//! are host-side and stay as they are; the answers of the site are the ports'
//! fake, served as the operator's site.

mod common;

use common::{
    bot_by_login, credited_mark, has, lacks, no_pinned_tool_ran, park_body, patched_of, pin_ready,
    pins_saved, plan_body, plan_mark, ready_mark, said_of, World, GIB, PLAN_PIN, READY_PIN,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use tehas_ports::{At, Mark, MarkName, State};

fn pressure(w: &World) -> String {
    w.t()
        .join("cgroup/tehas.slice/memory.pressure")
        .to_string_lossy()
        .into_owned()
}

fn rm_pressure(w: &World) {
    fs::remove_file(pressure(w)).unwrap();
}

/// The files under `dir`, at any depth, whose name starts with `start`.
fn found(dir: &Path, start: &str) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let p = e.path();
            let me = usize::from(e.file_name().to_string_lossy().starts_with(start));
            if p.is_dir() {
                me + found(&p, start)
            } else {
                me
            }
        })
        .sum()
}

/// The site of the plain reset(): #7 ready and labelled by alice.
fn ready_world() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    })
}

/// The site of to_plan(): #7 carries the plan mark alice applied, with no
/// session on record.
fn plan_world() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    })
}

/// The site of planning() with the question of one turn answered: `choice`
/// is the reply of alice that names the choice, as a tick of the box does.
fn planning_world(choice: &str) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .mark(Mark::State(State::Question))
            .note(
                4001,
                "tehas-bot",
                At::new(tehas_core::time::now() - 60),
                &plan_body(" ", " ", " ", 1, ""),
            )
            .note(4002, "alice", At::new(tehas_core::time::now() - 30), choice)
            .seeded(asked)
    })
}

/// The last poll's hold record is forgotten, as reset() did it: the next
/// poll prints its hold again even when it names the same one.
fn clear_hold(w: &World) {
    let _ = fs::remove_dir_all(tehas_core::home::Home::new(&w.home).live_dir());
}

/// #7's open planning session on record, as planning() leaves it.
fn plan_record(w: &World) {
    w.t_plan(
        7,
        json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
            "pending": false, "failed": false, "comment": 4001}),
    );
}

/// The site of parked(): #7 parked with its question asked by the bot, the
/// clean retry chosen by alice, and #8 ready and labelled by alice on top.
fn parked_world() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 120,
        READY_PIN,
    );
    site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(Mark::State(State::Question))
            .mark(Mark::Project(
                MarkName::new("needs-human-attention").unwrap(),
            ))
            .note(
                4001,
                "tehas-bot",
                At::new(tehas_core::time::now() - 60),
                &park_body(&[" ", " "]),
            )
            .note(
                4002,
                "alice",
                At::new(tehas_core::time::now() - 30),
                "retry",
            )
    })
    .ticket(8, |t| {
        t.title("Eight")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    })
}

#[test]
fn no_room_nothing_starts_no_label_is_edited_the_tick_stays_exit_0_the_dry_run_names_the_room() {
    let w = World::new("room");
    let s = w.serve(parked_world());
    bot_by_login(&w);
    pin_ready(&w);
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
    w.other(19 * GIB + GIB / 2);
    let hold = "holding: tehas.slice has no room for another cycle (19.5 GiB of 20.0 GiB promised, each cycle is given 2g)";
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.notes_any(), 0);
    assert!(patched_of(&s.world, 7).is_empty(), "the site was edited");
    assert!(patched_of(&s.world, 8).is_empty(), "the site was edited");
    assert_eq!(w.park_q(7), "4001");
    has(&r.out, hold);
    let r = w.dispatch(&["--dry-run"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, hold);
    // Nothing ran, and the held room left nothing on the site: no mark,
    // note or edit, and the park question still stands on the record.
    no_pinned_tool_ran(&w);
    assert_eq!(
        s.writes(),
        [],
        "the held poll wrote to the site: {:?}",
        s.asked()
    );
    drop(s);
}

#[test]
fn an_unreadable_probe_holds_and_names_the_file() {
    let w = World::new("room");
    let s = w.serve(ready_world());
    pin_ready(&w);
    rm_pressure(&w);
    let hold = format!(
        "holding: the slice's use could not be read: {} cannot be read",
        pressure(&w)
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    assert_eq!(w.marks(None), 0);
    assert!(patched_of(&s.world, 7).is_empty(), "the site was edited");
    has(&r.out, &hold);
    assert_eq!(w.dispatch_state()["hold"], json!(hold));

    // The pressure readable again, and a container whose memory.stat holds
    // no number for anon: the dry run names the file.
    w.slice_state("0.00", "");
    w.other(GIB);
    let stat = w.t().join(format!(
        "cgroup/tehas.slice/docker-{}.scope/memory.stat",
        common::slice_id('d')
    ));
    fs::write(&stat, "anon many\n").unwrap();
    let r = w.dispatch(&["--dry-run"]);
    has(
        &r.out,
        &format!(
            "holding: the slice's use could not be read: {} has no number for anon",
            stat.display()
        ),
    );
    lacks(&r.out, "would run a cycle");

    // A planning turn is held too: its container would start in a slice
    // nobody can see into, after its label and comment were spent.
    let site2 = plan_world();
    let served2 = common::re_serve(&w, &site2);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    rm_pressure(&w);
    clear_hold(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.notes_any(), 0);
    assert!(patched_of(&site2, 7).is_empty(), "the site was edited");
    has(&r.out, "holding: the slice's use could not be read");
    assert_eq!(w.dispatch_state()["why"], json!("unreadable"));

    // The answered turn of an open session is held the same way, and no
    // comment goes out for it.
    let site3 = planning_world("2");
    let served3 = common::re_serve(&w, &site3);
    bot_by_login(&w);
    plan_record(&w);
    // planning() reset the tree on the host; here it is made again, then
    // taken away so the probe cannot read it.
    w.slice_state("0.00", "");
    rm_pressure(&w);
    clear_hold(&w);
    w.poll();
    assert_eq!(w.plan_calls(), "");
    assert_eq!(w.notes_any(), 0);
    assert_eq!(
        said_of(&site3, 7),
        Vec::<String>::new(),
        "a comment went out"
    );
    no_pinned_tool_ran(&w);
    drop(s);
    drop(served2);
    drop(served3);
}

#[test]
fn no_slice_a_waiting_planning_answer_is_left_as_it_is_no_label_is_edited_no_comment() {
    let site = planning_world("2");
    let w = World::new("room");
    let s = w.serve(site);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    plan_record(&w);
    w.no_slice();
    let before = w.rec();
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.notes_any(), 0);
    assert!(patched_of(&s.world, 7).is_empty(), "the site was edited");
    assert_eq!(
        said_of(&s.world, 7),
        Vec::<String>::new(),
        "a comment went out"
    );
    assert_eq!(w.rec(), before);
    assert_eq!(found(&w.home.join("tmp"), "plan-answer."), 0);
    let r = w.dispatch(&["--dry-run"]);
    has(&r.out, "holding: no slice file on this host");
    lacks(&r.out, "would run a planning turn");
    // The same answer runs its turn once the slice is there.
    w.slice_show(&(20 * GIB).to_string(), "");
    w.poll();
    has(&w.plan_calls(), "--session abc-123");
    no_pinned_tool_ran(&w);
    drop(s);
}

#[test]
fn no_slice_the_way_out_of_a_planning_session_still_ends_it() {
    // The way out is the last box, named by the reply of alice that ends it.
    let site = planning_world("end");
    let w = World::new("room");
    let s = w.serve(site);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    plan_record(&w);
    w.no_slice();
    w.poll();
    assert_eq!(w.plan_calls(), "");
    assert!(
        said_of(&s.world, 7)
            .iter()
            .any(|b| b.contains("Planning session ended by alice.")),
        "{:?}",
        said_of(&s.world, 7)
    );
    assert_eq!(w.rec_open(), "none");
    no_pinned_tool_ran(&w);
    drop(s);
}

#[test]
fn no_slice_a_plan_label_starts_no_session_and_keeps_its_label() {
    let site = plan_world();
    let w = World::new("room");
    let s = w.serve(site);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    w.no_slice();
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.notes_any(), 0);
    assert!(patched_of(&s.world, 7).is_empty(), "the site was edited");
    assert_eq!(w.rec(), Value::Null);
    assert_eq!(found(&w.home.join("tmp"), "plan-7.brief."), 0);
    let r = w.dispatch(&["--dry-run"]);
    has(&r.out, "holding: no slice file on this host");
    lacks(&r.out, "would start a planning session");
    no_pinned_tool_ran(&w);
    drop(s);
}
