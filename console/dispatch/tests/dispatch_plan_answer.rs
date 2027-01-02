//! The answers to a planning session: the options a turn posts, what it
//! filed, ticks and replies, and how a session ends. The answers of the site
//! are the ports' fake, served as the operator's site.

mod common;

use common::planning::*;
use common::Part::{Off, On};
use common::*;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{Act, At, Mark, State};

/// The label of the old planning sessions.
const REFINED_BY: &str = "tehas:refine";

/// The lines of every note the served fake took on issue 7.
fn said_lines(site: &tehas_ports::fake::World) -> Vec<String> {
    said_of(site, 7)
        .iter()
        .flat_map(|b| b.lines().map(str::to_string))
        .collect()
}

/// How many notes holding `text` the site took from the `from`-th write on.
fn said_new(site: &tehas_ports::fake::World, text: &str, from: usize) -> usize {
    use tehas_ports::{Body, Write};
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    site.wrote()
        .into_iter()
        .skip(from)
        .filter(|entry| {
            matches!(&entry.what,
            Write::TicketNote { ticket, body, .. } if *ticket == key
                && match body {
                    Body::Text(t) => t.contains(text),
                    Body::Summed(_) => false,
                })
        })
        .count()
}

/// How many notes the site took from the `from`-th write on that carry the
/// plan question marker of issue 7 at turn `turn`. The gh body held the
/// marker inside the text; the ports' write carries it beside it.
fn asked_new(site: &tehas_ports::fake::World, turn: u64, from: usize) -> usize {
    use tehas_ports::{Marker, QuestionKind, Write};
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    site.wrote()
        .into_iter()
        .skip(from)
        .filter(|entry| {
            matches!(&entry.what,
                Write::TicketNote { ticket, markers, .. } if *ticket == key
                    && markers.iter().any(|m| matches!(m,
                        Marker::Question { kind, blueprint, turn: t }
                            if *kind == QuestionKind::Plan
                                && blueprint.get() == 7
                                && t.get() as u64 == turn)))
        })
        .count()
}

fn answer(w: &World) -> String {
    fs::read_to_string(w.keep().join("answer.md"))
        .unwrap_or_default()
        .trim_end_matches('\n')
        .to_string()
}

fn turn_line(w: &World) -> String {
    let record = w.record().display().to_string();
    let keep = w.keep().display().to_string();
    format!("7 --out {record}.out --keep {keep} --session abc-123 --answer {keep}/answer.md")
}

/// The files under `dir`, at any depth, whose names start with `start`.
fn found(dir: &Path, start: &str) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| {
            let p = e.path();
            usize::from(e.file_name().to_string_lossy().starts_with(start))
                + if p.is_dir() { found(&p, start) } else { 0 }
        })
        .sum()
}

const I41: &str = "https://fake.test/acme/widget/t/41";
const I42: &str = "https://fake.test/acme/widget/t/42";
const I43: &str = "https://fake.test/acme/widget/t/43";

/// A record's filed entry as a caller that has a site gives it to the
/// store: the ticket's number and its address.
const P41: &str = "41=https://fake.test/acme/widget/t/41";
const P42: &str = "42=https://fake.test/acme/widget/t/42";
const P43: &str = "43=https://fake.test/acme/widget/t/43";

/// `asking_world` served, with the bot known by its login, the planning pins
/// saved and each record of `records` put on the store in turn.
fn served_state(
    name: &str,
    notes: &[Note],
    records: &[Value],
) -> (World, Served, tehas_ports::fake::World) {
    let world = asking_world(notes);
    let (w, served) = served_world(&world, name, 1);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN), ("tehas:ready", READY_PIN)]);
    for r in records {
        w.t_plan(7, r.clone());
    }
    (w, served, world)
}

/// The whole planning state a later turn answers to.
fn planning(name: &str, notes: &[Note]) -> (World, Served, tehas_ports::fake::World) {
    served_state(name, notes, &[planning_record()])
}

/// The site's issue 7 with a plan mark alice was credited for: what starts a
/// new session.
fn planned(name: &str) -> (World, Served, tehas_ports::fake::World) {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    });
    let (w, served) = served_world(&world, name, 1);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN), ("tehas:ready", READY_PIN)]);
    (w, served, world)
}

/// `served_state` with the site refusing each named write after the first
/// `after` of its kind. A second served round over `common::re_serve`
/// answers with no fault.
fn served_faulty(
    name: &str,
    notes: &[Note],
    records: &[Value],
    faults: &[(Op, Fault, u32)],
) -> (World, Served, tehas_ports::fake::World) {
    let world = asking_world(notes);
    let mut site = Faulty::new(FakeSite::new(&world));
    for (op, fault, after) in faults {
        site = site.on(*op, *fault).after(*after);
    }
    let site = std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(site)));
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let w = World::new(name);
    w.home_file("libexec/tehas-adapter", "");
    let token = w.home.join("bin/tehasbot");
    fs::create_dir_all(token.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(
        &token,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
    )
    .unwrap();
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    w.env(tehas_core::features::TEST_VAR, "adapter");
    let repo = world.project().as_str().to_string();
    let origin = format!("https://example.test/{repo}.git");
    let config = w.checkout().join(".git/config");
    let text = fs::read_to_string(&config).unwrap();
    let upstream = w.upstream().display().to_string();
    assert!(text.contains(&upstream), "{text}");
    fs::write(&config, text.replace(&upstream, &origin)).unwrap();
    let lines = slot_lines(&world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(1, &words);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN), ("tehas:ready", READY_PIN)]);
    for r in records {
        w.t_plan(7, r.clone());
    }
    (w, served, world)
}

/// The instance with `slots` slots, the served repo and settings, and more.
fn slots_plus(w: &World, world: &tehas_ports::fake::World, slots: u32, more: &[&str]) {
    let mut lines: Vec<String> = MINIMAL
        .iter()
        .filter(|l| !l.starts_with("TEHAS_REPO="))
        .map(|l| l.to_string())
        .collect();
    lines.push(format!("TEHAS_MAX_CYCLES={slots}"));
    lines.extend(slot_lines(world, w));
    lines.extend(more.iter().map(|l| l.to_string()));
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.instance(&words);
}

#[test]
fn the_record_lists_the_options_that_were_posted_so_a_box_and_its_option_keep_the_same_place() {
    let (w, served, site) = planned("plan-answer");
    let options: Vec<Value> = (0..30)
        .map(|i| json!({"label": format!("Way {i}"), "description": ""}))
        .collect();
    w.fx_json(
        "plan-result.json",
        &json!({"session": "abc-123", "text": "Many ways.",
            "question": {"question": "Which?", "options": options}}),
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        rec_jq(&w, "[(.options | length), .options[0], .options[19]]"),
        json!([20, "Way 0", "Way 19"])
    );
    let numbered = said_lines(&site)
        .iter()
        .filter(|l| {
            l.split_once(". Way ")
                .is_some_and(|(k, _)| k.parse::<u32>().is_ok())
        })
        .count();
    assert_eq!(numbered, 20);
    has(&said_of(&site, 7).join("\n"), "Options left out: 10.");
    no_pinned_tool_ran(&w);
}

#[test]
fn questions_posted_as_one_have_no_option_boxes_so_a_tick_answers_none_of_them() {
    let (w, served, site) = planned("plan-answer");
    w.fx_json(
        "plan-result.json",
        &json!({"session": "abc-123", "text": "Two things.", "question": {
            "question": "The agent asked 2 questions. Answer each by its number in a reply.\n\n1. Which?\n   - A\n\n2. Where?\n   - B",
            "options": []}}),
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.rec()["options"], json!([]));
    let said = said_of(&site, 7).join("\n");
    has(&said, "1. Which?");
    has(&said, "2. Where?");
    assert_eq!(
        said_lines(&site)
            .iter()
            .filter(|l| l.starts_with("- [ ] "))
            .count(),
        0
    );
    has(&said, "1. End this planning session");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_turn_that_filed_issues_says_so_under_its_words_and_keeps_them_on_record() {
    let (w, served, site) = planned("plan-answer");
    w.plan_files(&[I42, I43]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(said(&site, &format!("Filed in this turn: {I42}, {I43}")), 1);
    assert_eq!(w.rec()["filed"], json!([I42, I43]));
    no_pinned_tool_ran(&w);
}

/// (F-C5b d) The poll reads the whole filed list back in one ask of the
/// site, not once per link.
#[test]
fn the_filed_list_of_a_turn_is_read_back_by_the_site_in_one_ask() {
    let (w, served, site) = planned("plan-answer");
    w.plan_files(&[I41, I42, I43]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.rec()["filed"], json!([I41, I42, I43]));
    assert_eq!(site.names_asks(), 1, "the site was asked per link");
    no_pinned_tool_ran(&w);
}

#[test]
fn the_next_turn_of_a_session_that_filed_is_told_not_to_file_them_again() {
    let (w, served, _site) = planning(
        "plan-answer",
        &asked(1, &format!("Filed in this turn: {I42}, {I43}"), &["2"]),
    );
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "comment": 4001,
            "filed": [P42, P43]}),
    );
    w.plan_files(&[]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls().trim_end(), turn_line(&w));
    assert_eq!(
        answer(&w),
        format!("Already filed in this session: {I42}, {I43}\n\nThe operator chose: Change some")
    );
    // The answer on record is the answer as it came; the turn was given it with
    // the line on top.
    let at = fs::read_to_string(w.t().join("calls/record.at-turn")).unwrap_or_default();
    assert_eq!(
        v(&at)["planning"]["answer"]
            .as_str()
            .map(|a| a.trim_end_matches('\n')),
        Some("The operator chose: Change some")
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn what_a_later_turn_files_is_added_to_what_the_session_filed_before() {
    let (w, served, site) = planning(
        "plan-answer",
        &asked(1, &format!("Filed in this turn: {I41}"), &["2"]),
    );
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "comment": 4001,
            "filed": [P41]}),
    );
    w.plan_files(&[I43, I42]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(rec_jq(&w, ".filed | sort"), json!([I41, I42, I43]));
    assert_eq!(said(&site, &format!("Filed in this turn: {I42}, {I43}")), 1);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_turn_that_filed_nothing_names_none_and_the_next_answer_says_nothing_of_filings() {
    let (w, served, site) = planning("plan-answer", &asked(1, "", &["2"]));
    w.plan_files(&[]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls().trim_end(), turn_line(&w));
    assert_eq!(answer(&w), "The operator chose: Change some");
    lacks(&said_of(&site, 7).join("\n"), "Filed in this turn");
    assert!(w.rec().get("filed").is_none(), "the record has a filed key");
    no_pinned_tool_ran(&w);
}

#[test]
fn of_what_a_turn_says_it_filed_only_github_issue_addresses_are_kept_each_once() {
    let (w, served, _site) = planned("plan-answer");
    w.plan_files(&[I42, "https://evil.example/acme/widget/issues/8", I42]);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.rec()["filed"], json!([I42]));
    drop(served);
    // The next round: the issue asks with that question and alice answers it.
    // The site of the round holds only the asking issue, its session on
    // record as the first turn left it.
    let now = tehas_core::time::now();
    let world2 = asking_world(&[
        (
            4002,
            "tehas-bot".to_string(),
            now - 60,
            plan_body(" ", " ", " ", 1, &format!("Filed in this turn: {I42}")),
        ),
        (4003, "alice".to_string(), now - 30, "2".to_string()),
    ]);
    let served = common::re_serve(&w, &world2);
    w.plan_files(&[]);
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "comment": 4002,
            "filed": [P42]}),
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        answer(&w).lines().next(),
        Some(format!("Already filed in this session: {I42}").as_str())
    );
    lacks(&answer(&w), "evil.example");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_reply_s_turn_is_given_the_reply_s_comment_id_so_its_attachments_go_with_it() {
    let now = tehas_core::time::now();
    let (w, served, _site) = planning(
        "plan-answer",
        &[
            (
                4001,
                "tehas-bot".to_string(),
                now - 60,
                plan_body(" ", " ", " ", 1, ""),
            ),
            (
                4003,
                "alice".to_string(),
                now - 30,
                "Adopt all, but keep `tagged-at` open.\nThen file 3 and 5.".to_string(),
            ),
        ],
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &w.plan_calls(),
        &format!("{} --comment 4003", turn_line(&w)),
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn the_turn_limit_ends_the_session_in_place_of_another_turn() {
    let (w, served, world) = planning("plan-answer", &asked(2, "", &["1"]));
    w.t_plan(
        7,
        json!({"turns": 2, "options": ["Adopt all", "Change some"], "comment": 4001}),
    );
    slots_plus(&w, &world, 1, &["TEHAS_PLAN_MAX_TURNS=2"]);
    // A dry poll before it says the end and no turn.
    let dry = w.dispatch(&["--dry-run"]).out;
    has(
        &dry,
        "would end the planning session of #7: it had its 2 turns",
    );
    has(
        &dry,
        "would say on #7: This planning session reached its limit of 2 turns",
    );
    assert!(!dry.contains("would run a planning turn"), "{dry}");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    has(
        &said_of(&world, 7).join("\n"),
        "reached its limit of 2 turns",
    );
    assert_eq!(w.rec_open(), "none");
    assert_eq!(found(&w.home.join("tmp"), "plan-answer."), 0);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_later_turn_that_fails_asks_again_and_keeps_the_session() {
    let (w, served, site) = planning("plan-answer", &asked(1, "", &["1"]));
    w.touch("plan-fails");
    w.poll();
    drop(served);
    has(
        &said_of(&site, 7).join("\n"),
        "This planning turn did not finish",
    );
    assert!(
        w.changes(
            7,
            &[
                On(Mark::State(State::Question)),
                On(Mark::State(State::NeedsPerson))
            ]
        ),
        "{:?}",
        w.writes_of(7)
    );
    assert_eq!(
        rec_jq(&w, "[.session, .turns, .failed]"),
        json!(["abc-123", 2, true])
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_later_turn_whose_session_pi_rukas_no_longer_has_ends_the_session_and_says_to_start_again() {
    let (w, served, site) = planning("plan-answer", &asked(1, "", &["1"]));
    // Made in tehas's own directory of workspaces, as an earlier turn leaves it.
    fs::create_dir_all(w.keep()).unwrap();
    fs::write(w.home.join("work/.tehas-workspaces"), "").unwrap();
    w.fx("plan-fails", "{\"session\":\"abc-123\",\"lost\":true}\n");
    let r = w.poll();
    drop(served);
    has(&w.plan_calls(), "--session abc-123");
    has(&r.out, "planning #7: Pi no longer has session abc-123");
    let said = said_of(&site, 7).join("\n");
    assert!(
        w.changes(
            7,
            &[
                Off(Mark::State(State::Question)),
                Off(Mark::State(State::Planning)),
                Off(Mark::Act(Act::Plan)),
                Off(Mark::State(State::NeedsPerson))
            ]
        ),
        "{:?}",
        w.writes_of(7)
    );
    has(&said, "pi-rukas has no record of it on");
    has(&said, "Apply `tehas:plan` again to start a new session.");
    lacks(&said, "This planning turn did not finish");
    lacks(&said, "tehas:question kind=plan issue=7 turn=2");
    assert_eq!(w.rec_open(), "none");
    assert!(!w.keep().exists());
    // It ended lost, and the turn's line says so.
    assert_eq!(
        row_jq(
            &w,
            &["plan-show", "7"],
            ".planning | [.lost, (.ended_at | type)]"
        ),
        json!([true, "number"])
    );
    assert_eq!(
        row_jq(
            &w,
            &["history-show", "7", "--kind", "plan"],
            ".rows[-1] | [.turn, .outcome]"
        ),
        json!([2, "lost"])
    );
    no_pinned_tool_ran(&w);
}

/// An open session of `tehas:refine` that waits for its answer, whatever the
/// answer is, or none yet. The first poll ends it with one comment and
/// hands the issue to a person. It is no session of `tehas:plan`, no turn runs,
/// and no cycle starts, then or later.
#[test]
fn an_open_session_of_tehas_refine_ends_at_the_first_poll_and_starts_nothing() {
    for auto in [false, true] {
        for reply in [
            &[][..],
            &["2"],
            &["1"],
            &["End this planning session"],
            &["Keep the old index."],
        ] {
            let case = format!("{auto} {reply:?}");
            let (w, served, world) = planning("plan-answer", &asked(1, "", reply));
            let ready = Mark::Act(Act::Approve);
            let at = tehas_core::time::now() - 20;
            let given = credited_mark(&world, ready.clone(), "alice", at, READY_PIN);
            world.board_id(&ready, READY_PIN);
            let world = world.ticket(7, |t| t.mark(ready).seeded(given));
            w.t_plan(
                7,
                json!({"turns": 1, "options": ["Update this issue", "File as a new issue"],
                    "comment": 4001, "label": REFINED_BY, "auto": auto}),
            );
            let mut out = String::new();
            for poll in 1..=3 {
                let r = w.poll();
                assert_eq!(r.rc, 0, "{case}, poll {poll}: {}", r.out);
                out += &r.out;
            }
            drop(served);
            assert_eq!(w.rec_open(), "none", "{case}: {out}");
            assert_eq!(w.plan_calls(), "", "{case}: {out}");
            assert_eq!(w.started(), "", "{case}: {out}");
            let said = said_of(&world, 7);
            let ended = "Tehas ended this planning session of `tehas:refine`";
            let new = said.iter().filter(|b| b.contains(ended)).count();
            assert_eq!(new, 1, "{case}: {said:?} {out}");
            let expect = [
                On(Mark::State(State::NeedsPerson)),
                Off(Mark::Act(Act::Approve)),
                Off(Mark::State(State::Question)),
            ];
            assert!(w.changes(7, &expect), "{case}: {:?}", w.writes_of(7));
            no_pinned_tool_ran(&w);
        }
    }
}

/// A choice to file the plan, given before the update as a reply or by `tehas
/// answer` and not carried out: the first poll ends the session. Nothing is
/// filed, closed or written on the issue, no turn and no cycle starts, and the
/// one comment says that the plan was not filed and where it is.
#[test]
fn a_choice_to_file_that_waited_files_and_closes_nothing_and_is_told_so() {
    use tehas_ports::Write;
    let options = [
        "Update this issue",
        "File as a new issue",
        "End this planning session",
        "File as a new issue and close this one",
    ];
    let listed: String = (options.iter().enumerate())
        .map(|(i, o)| format!("{}. {o}: what it leads to\n", i + 1))
        .collect();
    let body = format!("Which?\n\nReply in a comment with the number of one of these, or answer in your own words:\n\n{listed}\nOnly an answer from an account that may authorise work counts.\n\n{}", tehas_core::question::question_marker("plan", 7, 1));
    let label = table_mark_name(&Mark::Act(Act::Refine));
    for (reply, host) in [
        (Some("2"), None),
        (Some("4"), None),
        (Some(options[3]), None),
        (None, Some("2")),
        (None, Some("4")),
    ] {
        let case = format!("{reply:?} {host:?}");
        let now = tehas_core::time::now();
        let mut notes = vec![(4001, "tehas-bot".to_string(), now - 60, body.clone())];
        notes.extend(reply.map(|r| (4002, "alice".to_string(), now - 30, r.to_string())));
        let row = json!({"turns": 1, "options": options, "comment": 4001, "label": label});
        let (w, served, world) = served_state("plan-answer", &notes, &[row]);
        fs::create_dir_all(w.keep()).unwrap();
        let draft = json!({"title": "Faster search", "spec": "Do it."});
        fs::write(w.keep().join("draft.json"), draft.to_string()).unwrap();
        if let Some(k) = host {
            let given = ["answer-record", "7", "--by", "alice", "--choice", "option"];
            w.store_must(&[&given[..], &["--option", k]].concat(), None, None);
        }
        let out = w.poll().out + &w.poll().out;
        drop(served);
        assert_eq!(w.rec_open(), "none", "{case}: {out}");
        assert_eq!(w.plan_calls(), "", "{case}: {out}");
        assert_eq!(w.started(), "", "{case}: {out}");
        let changed = world.wrote().into_iter().filter(|e| {
            !matches!(
                e.what,
                Write::TicketNote { .. } | Write::Mark { .. } | Write::Unmark { .. }
            )
        });
        assert_eq!(changed.count(), 0, "{case}: {out}");
        let said = said_new(
            &world,
            "The plan it drafted is in an earlier comment on this issue and was not filed.",
            0,
        );
        assert_eq!(said, 1, "{case}: {:?} {out}", said_of(&world, 7));
    }
}

#[test]
fn a_lost_session_whose_labels_cannot_be_taken_off_is_ended_by_the_next_poll() {
    let (w, served, world) = served_faulty(
        "plan-answer",
        &asked(1, "", &["1"]),
        &[planning_record()],
        &[(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden, 4)],
    );
    w.fx("plan-fails", "{\"session\":\"abc-123\",\"lost\":true}\n");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(rec_jq(&w, "[.lost, .running]"), json!([true, true]));
    lacks(
        &said_of(&world, 7).join("\n"),
        "pi-rukas has no record of it on",
    );
    // The marks come off now: the second round's site answers with no fault.
    w.clear_calls();
    w.rm_fx("plan-fails");
    let before = writes(&world);
    let served = common::re_serve(&w, &world);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(
        said_new(&world, "pi-rukas has no record of it on", before),
        1
    );
    assert_eq!(w.rec_open(), "none");
    no_pinned_tool_ran(&w);
}

// The decisions of the next three are fixture cases too; these hold what the
// poll writes for them.
#[test]
fn a_ticked_option_goes_to_the_session_as_the_next_message() {
    let (w, served, site) = planning("plan-answer", &asked(1, "", &["2"]));
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&w.plan_calls(), &turn_line(&w));
    assert_eq!(answer(&w), "The operator chose: Change some");
    has(
        &said_of(&site, 7).join("\n"),
        "<!-- tehas:question kind=plan issue=7 turn=2 -->",
    );
    assert_eq!(w.rec()["turns"], json!(2));
    // The answer's text is on record with who gave it, and nothing is left in tmp.
    assert_eq!(
        row_jq(
            &w,
            &["history-show", "7", "--kind", "plan"],
            "[.rows[] | .turn]"
        ),
        json!([1, 2])
    );
    assert_eq!(found(&w.home.join("tmp"), "plan-answer."), 0);
    no_pinned_tool_ran(&w);
}

/// `question-answered --by` leaves an open session on its question, and no
/// program of the factory asks that of a planning question. The other two are
/// written by hand: no verb of the store makes them.
#[test]
fn a_session_whose_question_is_not_on_record_waits_and_no_answer_is_read() {
    let by_hand = |w: &World, sql: &str| {
        let db = tehas_core::home::Home::new(&w.home)
            .state_dir()
            .join("tehas.db");
        let rows = rusqlite::Connection::open(db).unwrap().execute(sql, []);
        assert_eq!(rows.unwrap(), 1, "one question is on record: {sql}");
    };
    for what in ["gone", "withdrawn", "answered"] {
        for says in ["2", "In my own words.", "3"] {
            let (w, served, site) = planning("plan-unknown", &asked(1, "", &[says]));
            match what {
                "gone" => by_hand(&w, "DELETE FROM questions"),
                "withdrawn" => by_hand(&w, "UPDATE questions SET withdrawn_at = posted_at"),
                _ => {
                    let args = ["question-answered", "7", "--id", "4001", "--by", "bob"];
                    w.store_must(&args, None, None);
                }
            }
            let r = w.poll();
            drop(served);
            let case = format!("{what}, {says}: {}", r.out);
            assert_eq!(r.rc, 0, "{case}");
            assert_eq!(w.plan_calls(), "", "a turn ran: {case}");
            assert_eq!(w.rec_open(), "open", "{case}");
            assert_eq!(said_of(&site, 7).len(), 0, "{case}");
            has(
                &r.out,
                "the question its planning session waits on is not on record",
            );
        }
    }
}

#[test]
fn the_way_out_ends_the_session_labels_off_record_gone_one_comment() {
    let (w, served, site) = planning("plan-answer", &asked(1, "", &["end"]));
    fs::create_dir_all(w.keep().join("images")).unwrap();
    fs::write(w.home.join("work/.tehas-workspaces"), "").unwrap();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert!(
        w.changes(7, &[Off(Mark::State(State::Question))]),
        "{:?}",
        w.writes_of(7)
    );
    has(
        &said_of(&site, 7).join("\n"),
        "Planning session ended by alice.",
    );
    assert_eq!(w.rec_open(), "none");
    assert!(!w.keep().exists());
    // The question it ended in is withdrawn with the session.
    let q = w.row(&["question-known", "7", "--id", "4001"]);
    assert_eq!(json!([q["known"], q["recorded"]]), json!([false, false]));
    no_pinned_tool_ran(&w);
}

#[test]
fn an_outcome_that_could_not_be_posted_is_posted_by_the_next_poll_before_anything_else() {
    let (w, served, site) = served_faulty(
        "plan-answer",
        &asked(1, "", &["1"]),
        &[planning_record()],
        &[(Op::Tickets(TicketsOp::Note), Fault::Unreachable, 0)],
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.rec()["pending"], json!(true));
    let mut out = w.record().into_os_string();
    out.push(".out");
    assert!(fs::metadata(&out).map(|m| m.len() > 0).unwrap_or(false));
    assert!(
        !w.changes(7, &[On(Mark::State(State::Question))]),
        "{:?}",
        w.writes_of(7)
    );
    // The next round: the note goes out, the marks with it. The issue no
    // longer asks of its own, as the failed post left it: its question
    // stands unmarked, the built-in's empty asking list served the same.
    w.clear_calls();
    let site2 = tehas_ports::fake::World::new().named("acme/widget");
    let notes2 = asked(1, "", &["1"]);
    let world2 = site2.ticket(7, |t| {
        let mut t = t.title("Faster search").text("Make it fast.");
        for (id, who, at, body) in &notes2 {
            t = t.note(*id, who, At::new(*at), body);
        }
        t
    });
    let before = writes(&world2);
    let served = common::re_serve(&w, &world2);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.plan_calls(), "");
    assert_eq!(asked_new(&world2, 2, before), 1, "poll out: {}", r.out);
    assert!(
        w.changes(
            7,
            &[
                Off(Mark::State(State::Planning)),
                On(Mark::State(State::Question))
            ]
        ),
        "{:?}",
        w.writes_of(7)
    );
    assert_eq!(w.rec()["pending"], json!(false));
    no_pinned_tool_ran(&w);
    let _ = site;
}

#[test]
fn a_ticked_option_passes_no_comment() {
    let (w, served, _site) = planning("plan-answer", &asked(1, "", &["2"]));
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&w.plan_calls(), &turn_line(&w));
    lacks(&w.plan_calls(), "--comment");
    no_pinned_tool_ran(&w);
}

#[test]
fn the_record_of_a_session_whose_issue_no_longer_asks_is_removed() {
    // The issue asks no more: its history says the question mark came off,
    // it carries no mark and holds no note. The built-in fixture wrote the
    // same as a labeled and an unlabeled event.
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let now = tehas_core::time::now();
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .event(
                tehas_ports::Happened::Marked(Mark::State(State::Question)),
                Some("alice"),
                Some(At::new(now - 120)),
            )
            .event(
                tehas_ports::Happened::Unmarked(Mark::State(State::Question)),
                Some("alice"),
                Some(At::new(now - 60)),
            )
    });
    let (w, served) = served_world(&world, "plan-answer", 1);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN), ("tehas:ready", READY_PIN)]);
    w.t_plan(7, planning_record());
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.rec_open(), "none", "{}", r.out);
    assert_eq!(w.notes_any(), 0);
    no_pinned_tool_ran(&w);
}

/// What industry's workshop writes for a person's press is no answer: the
/// question goes on waiting, and her words after it are the answer. The same
/// words with another's login, or with more to them, are words of her own.
#[test]
fn a_press_in_the_workshop_runs_no_turn_and_the_question_waits() {
    let hold = "<!-- industry:hold by=alice -->";
    for (said, press) in [
        (format!("{hold}\nHeld by alice: not yet."), true),
        (format!("> {hold}\nHeld by alice: not yet."), true),
        ("alice released the hold.".to_string(), true),
        (
            "alice moved this to the top of the queue.".to_string(),
            true,
        ),
        ("bob released the hold.".to_string(), false),
        ("bob moved this to the top of the queue.".to_string(), false),
        ("alice released the hold. Adopt all.".to_string(), false),
        (format!("Not yet.\n{hold}"), false),
        ("Held by alice: not yet.".to_string(), false),
    ] {
        let (w, served, site) = planning("press", &asked(1, "", &[&said]));
        let r = w.poll();
        assert_eq!(r.rc, 0, "{said}: {}", r.out);
        assert_eq!(w.plan_calls().is_empty(), press, "{said}: {}", r.out);
        if press {
            assert_eq!(w.rec()["comment"], 4001, "{said}: {}", w.rec());
            assert_eq!(writes(&site), 0, "{said}: {}", r.out);
            let at = At::new(tehas_core::time::now() - 5);
            site.ticket(7, |t| t.note(4009, "alice", at, "Adopt all, please."));
            let r = w.poll();
            has(&w.plan_calls(), "--comment 4009");
            assert_eq!(r.rc, 0, "{said}: {}", r.out);
        }
        drop(served);
    }
}

/// A turn that broke off asks a person with both marks on, and any words of
/// hers are the answer: a press is none there either.
#[test]
fn a_press_in_the_workshop_is_no_answer_to_a_turn_that_broke_off() {
    for (said, press) in [
        (
            "<!-- industry:hold by=alice -->\nHeld by alice: not yet.",
            true,
        ),
        ("alice released the hold.", true),
        ("alice moved this to the top of the queue.", true),
        ("Go on.", false),
    ] {
        let mut broke = planning_record();
        broke["failed"] = json!(true);
        let notes = asked(1, "", &[said]);
        let (w, served, site) = served_state("press-broke", &notes, &[broke]);
        site.ticket(7, |t| t.mark(Mark::State(State::NeedsPerson)));
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{said}: {}", r.out);
        assert_eq!(w.plan_calls().is_empty(), press, "{said}: {}", r.out);
        assert_eq!(w.rec_open(), "open", "{said}: {}", r.out);
    }
}

/// The answer to the first comment of an end was lost, and a person puts the
/// label on after that comment, by the site's clock: it stays, as it does
/// where the answer came.
#[test]
fn a_label_after_an_end_whose_comment_got_no_answer_stays() {
    for (case, op, fault) in [
        ("the labels failed", TicketsOp::Unmark, Fault::Forbidden),
        (
            "the answer was lost",
            TicketsOp::Note,
            Fault::TimeoutMaybe { applied: true },
        ),
    ] {
        let row = json!({"turns": 1, "options": ["Update this issue", "File as a new issue"],
            "comment": 4001, "label": REFINED_BY});
        let (w, served, world) = served_faulty(
            "plan-answer",
            &asked(1, "", &[]),
            &[row],
            &[(Op::Tickets(op), fault, 0)],
        );
        let now = tehas_core::time::now();
        world.set_now(At::new(now));
        let ready = Mark::Act(Act::Approve);
        let first = w.poll();
        drop(served);
        assert_eq!(said_of(&world, 7).len(), 1, "{case}: {}", first.out);
        let given = credited_mark(&world, ready.clone(), "alice", now + 30, READY_PIN);
        world.board_id(&ready, READY_PIN);
        let world = world.ticket(7, |t| {
            t.title("Faster search")
                .text("Make it fast.")
                .mark(ready.clone())
                .seeded(given)
        });
        world.set_now(At::new(now + 60));
        let before = writes(&world);
        let _served = common::re_serve(&w, &world);
        let next = w.poll();
        let off = world.wrote().into_iter().skip(before).any(|entry| {
            matches!(&entry.what, tehas_ports::Write::Unmark { mark, .. } if *mark == ready)
        });
        assert!(!off, "{case}: {}", next.out);
        assert_eq!(said_of(&world, 7).len(), 1, "{case}: {}", next.out);
    }
}
