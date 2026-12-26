//! A plan whose write onto its issue failed is kept, and a later poll writes
//! it (#5968). Every poll here is the real one, on the real store; a tick's
//! document is made by the console's own `plan update`. The issue is of the
//! ports' fake, served as the operator's site.

mod common;

use common::{
    bot_by_login, credited_mark, has, no_pinned_tool_ran, patched_of, pins_saved, plan_body,
    re_serve, said_of, served_over, CleanIds, World, PLAN_PIN, READY_PIN,
};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::Home;
use tehas_dispatch::text::plan_sum_of;
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{Act, At, CloseReason, Mark, State, Write};

const TITLE: &str = "feat: search is fast";
const PLAN: &str = "## Outcome\n\nThe p95 is under 100 ms.\n\nThe gate is green.";
const BLOCK: &str = "```pi-spec v1\n{\"intent\":\"faster search\"}\n```";
/// The most characters of a plan an issue is given, and the note of a cut.
const MOST: usize = 40_000;
const NOTE: &str = "(cut: the plan is longer than a comment holds)";

/// How the plan came to its write.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Road {
    /// A person chose Update this issue.
    Tick,
    /// The plan has no open points.
    Clear,
}

struct Case {
    name: &'static str,
    road: Road,
    /// The title the draft names.
    title: &'static str,
    /// The text of the issue the plan is made from.
    was: String,
    spec: String,
    /// The text the issue holds once the plan is on it.
    then: String,
}

/// A plan of `chars` characters.
fn long(chars: usize) -> String {
    let mut s = String::from("## Outcome\n\n");
    for i in 0.. {
        s += &format!("Part {i} answers in under 100 ms.\n");
        if s.len() >= chars {
            break;
        }
    }
    s.truncate(chars);
    s.pop();
    s + "."
}

fn cases() -> Vec<Case> {
    let blocked = format!("{BLOCK}\n\nMake it fast.");
    // What the block leaves of the length, as `keep_spec` counts it.
    let room = MOST - (BLOCK.len() + 3 + 2 * NOTE.len());
    let (cut, under) = (long(MOST + 9_000), long(MOST - 10));
    let case = |name, road, was: &str, spec: &str, then: String| Case {
        name,
        road,
        title: TITLE,
        was: was.into(),
        spec: spec.into(),
        then,
    };
    let cut_there = format!("{}\n\n{NOTE}", &cut[..MOST]);
    let block_there = format!("{BLOCK}\n\n{PLAN}");
    let under_there = |s: &str| format!("{BLOCK}\n\n{}\n\n{NOTE}", &s[..room]);
    use Road::{Clear, Tick};
    vec![
        case("cut", Tick, "Make it fast.", &cut, cut_there),
        case("block", Tick, &blocked, PLAN, block_there.clone()),
        case("cut-block", Tick, &blocked, &cut, under_there(&cut)),
        case("block", Clear, &blocked, PLAN, block_there),
        // As long a plan as goes on with no tick, cut for the block alone.
        case("cut-block", Clear, &blocked, &under, under_there(&under)),
        // The title of a draft that names none is the issue's own.
        Case {
            title: "",
            ..case("no-title", Tick, "Make it fast.", PLAN, PLAN.into())
        },
    ]
}

/// The cases of one change to the draft each: the block or the cut alone.
fn one_change() -> Vec<Case> {
    let mut cases = cases();
    cases.retain(|c| ["cut", "block"].contains(&c.name));
    cases
}

/// Issue 7 with `mark`: asked its question, or planned on alice's word.
fn site(title: &str, text: &str, mark: Mark) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let now = tehas_core::time::now();
    // An old issue holds both granting marks, so the site knows them.
    let marks = [(Act::Approve, READY_PIN), (Act::Plan, PLAN_PIN)].map(|(act, pin)| {
        site.board_id(&Mark::Act(act), pin);
        Mark::Act(act)
    });
    let site = site.ticket(900, |t| {
        let t = marks.into_iter().fold(t.title("Old"), |t, m| t.mark(m));
        t.closed(CloseReason::NotPlanned)
    });
    let event = credited_mark(&site, Mark::Act(Act::Plan), "alice", now - 120, PLAN_PIN);
    site.ticket(7, |t| {
        let t = t.title(title).text(text).mark(mark.clone());
        match mark {
            Mark::State(State::Question) => {
                let asked = plan_body(" ", " ", " ", 1, "");
                t.note(4001, "tehas-bot", At::new(now - 60), &asked)
            }
            _ => t.seeded(event),
        }
    })
}

/// A planning turn: the first leaves the drafted plan and the outcome of the
/// case, a turn with an answer runs the console's own `plan update`.
const TURN: &str = r#"answer="" keep="" out=""
while [ "$#" -gt 0 ]; do
  [ "$1" = --out ] && out=${2-}
  [ "$1" = --keep ] && keep=${2-}
  [ "$1" = --answer ] && answer=1
  shift
done
if [ -n "$answer" ]; then
  exec "$T/front/libexec/console" plan update abc-123 "$keep" <"$T/fx/issue.json" >"$out"
fi
mkdir -p "$keep" && : >"${keep%/*}/.tehas-workspaces"
cp "$T/fx/draft.json" "$keep/draft.json"
cp "$T/fx/plan-result.json" "$out""#;

/// A host whose next poll makes the plan of `case` and writes it.
struct Host {
    w: World,
    site: tehas_ports::fake::World,
    _served: Served,
}

impl Host {
    /// `fault` is what the first write of the plan meets.
    fn new(case: &Case, fault: Fault) -> Host {
        let mark = match case.road {
            Road::Tick => Mark::State(State::Question),
            Road::Clear => Mark::Act(Act::Plan),
        };
        let site = site("Faster search", &case.was, mark);
        let faulty = Faulty::new(FakeSite::new(&site))
            .on(Op::Tickets(TicketsOp::Edit), fault)
            .times(1);
        let (w, served) = served_over(
            Arc::new(CleanIds::new(Arc::new(faulty))),
            &site,
            "plan-kept",
            1,
        );
        bot_by_login(&w);
        pins_saved(
            &w,
            &[
                (common::PLAN_MARK, PLAN_PIN),
                (common::READY_MARK, READY_PIN),
            ],
        );
        w.stub("fake-plan", TURN);
        let h = Host {
            w,
            site,
            _served: served,
        };
        let draft = json!({"title": case.title, "spec": case.spec});
        h.w.fx_json("draft.json", &draft);
        h.w.fx_json(
            "issue.json",
            &json!({"title": "Faster search", "body": case.was}),
        );
        h.w.fx_json(
            "plan-result.json",
            &json!({"session": "abc-123", "text": "Drafted.", "clear": true,
                "question": {"question": "Tick.", "options": [{"label": "Update this issue"}]}}),
        );
        if case.road == Road::Tick {
            h.w.t_plan(
                7,
                json!({"session": "abc-123", "turns": 1, "options": ["Update this issue"],
                    "pending": false, "failed": false, "comment": 4001}),
            );
            h.w.store_ok(&["answer-record", "7", "--by", "alice", "--choice", "update"]);
            fs::create_dir_all(h.keep()).unwrap();
            fs::write(h.keep().join("../.tehas-workspaces"), "").unwrap();
            fs::write(h.keep().join("draft.json"), draft.to_string()).unwrap();
            // The sum the first turn kept of the text it planned.
            let sum = format!("Faster search\n{}", case.was);
            let sum = tehas_core::sum::sha256_hex(sum.as_bytes());
            fs::write(Home::new(&h.w.home).plan_file(7, ".over"), sum).unwrap();
        }
        h
    }

    fn keep(&self) -> PathBuf {
        let project = self.site.project();
        let slug = project.as_str().rsplit('/').next().unwrap();
        self.w.home.join(format!("work/{slug}-plan-7.keep"))
    }

    fn poll(&self) -> String {
        let r = self.w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        r.out
    }

    /// The document kept for the next poll.
    fn doc(&self) -> PathBuf {
        Home::new(&self.w.home).plan_file(7, ".out")
    }

    fn kept(&self) -> Value {
        let text = fs::read_to_string(self.doc()).expect("a document is kept");
        serde_json::from_str(&text).unwrap()
    }

    /// The titles and texts written onto the issue.
    fn wrote(&self) -> Vec<(String, String)> {
        patched_of(&self.site, 7)
            .into_iter()
            .map(|p| (p.title.unwrap_or_default(), p.body.unwrap_or_default()))
            .collect()
    }

    /// Whether the bot put the mark on that starts a cycle.
    fn approved(&self) -> bool {
        let ready = Mark::Act(Act::Approve);
        let on = |w: &Write| matches!(w, Write::Mark { mark, .. } if *mark == ready);
        self.site.wrote().iter().any(|w| on(&w.what))
    }

    /// How often the person was told that the issue holds the plan.
    fn told(&self) -> usize {
        said_of(&self.site, 7)
            .iter()
            .filter(|b| b.starts_with("This issue now holds the plan"))
            .count()
    }

    /// The plan is on the issue once, as `case` says, and is told once.
    fn holds_the_plan(&self, case: &Case, log: &str) {
        let title = match case.title {
            "" => "Faster search",
            named => named,
        };
        let wrote = self.wrote();
        assert_eq!(wrote.len(), 1, "{} {:?}: {log}", case.name, case.road);
        assert_eq!(wrote[0].0, title);
        assert!(
            wrote[0].1 == case.then,
            "{} {:?}: {:.200} ... of {}",
            case.name,
            case.road,
            wrote[0].1,
            wrote[0].1.len()
        );
        assert_eq!(self.told(), 1, "{} {:?}: {log}", case.name, case.road);
        assert_eq!(self.w.rec_open(), "none", "{log}");
    }
}

/// A plan with nothing in its way is on the issue at the poll that ends its
/// turn: the form that a later write is held to.
#[test]
fn a_plan_is_written_by_the_poll_that_ends_its_turn() {
    for case in cases() {
        let h = Host::new(&case, Fault::Unreachable);
        // The fault is spent on nothing: the site is served without it.
        let _served = re_serve(&h.w, &h.site);
        let log = h.poll();
        h.holds_the_plan(&case, &log);
        no_pinned_tool_ran(&h.w);
    }
}

/// The first write fails: the next poll writes the plan as the first would
/// have, and the one after it writes nothing. Only the plan with no open
/// points is approved.
#[test]
fn a_plan_whose_first_write_failed_is_written_once_by_a_later_poll() {
    for case in cases() {
        let h = Host::new(&case, Fault::Unreachable);
        let log = h.poll();
        assert_eq!(h.wrote().len(), 0, "{log}");
        assert_eq!(h.told(), 0, "{log}");
        let log = h.poll();
        h.holds_the_plan(&case, &log);
        let log = h.poll();
        h.holds_the_plan(&case, &log);
        // The sum it starts on: the_record_of_a_start_is_of_the_text_that_was_written.
        assert_eq!(h.approved(), case.road == Road::Clear, "{log}");
        no_pinned_tool_ran(&h.w);
    }
}

/// The write landed and its answer was lost: no poll writes it again, and
/// the person is told that the issue holds the plan.
#[test]
fn a_plan_whose_answer_alone_was_lost_is_not_written_twice() {
    for case in cases() {
        let h = Host::new(&case, Fault::TimeoutMaybe { applied: true });
        let mut log = h.poll();
        assert_eq!(h.wrote().len(), 1, "{log}");
        log += &h.poll();
        log += &h.poll();
        h.holds_the_plan(&case, &log);
        assert!(!log.contains("not written over it"), "{log}");
    }
}

/// A person changed the title, the text or the block before the later poll:
/// their words stay, and they are told that the plan is not there.
#[test]
fn a_kept_plan_never_goes_over_a_persons_edit() {
    for case in one_change() {
        let block = case.was.replace("faster search", "small search");
        let text = format!("{} And mine.", case.was);
        for (title, text) in [
            ("Faster search", text.as_str()),
            ("Faster search", block.as_str()),
            ("My own title", case.was.as_str()),
        ] {
            if (title, text) == ("Faster search", case.was.as_str()) {
                continue; // no block to change
            }
            let mut h = Host::new(&case, Fault::Unreachable);
            h.poll();
            h.site = site(title, text, Mark::State(State::Planning));
            let _served = re_serve(&h.w, &h.site);
            let log = h.poll() + &h.poll();
            assert_eq!(h.wrote().len(), 0, "{} {:?}: {log}", case.name, case.road);
            let said = said_of(&h.site, 7).join("\n");
            has(&said, "Tehas did not write its plan onto this issue");
            assert_eq!(h.told(), 0, "{said}");
            assert!(!h.approved(), "{log}");
            assert_eq!(h.w.rec_open(), "none", "{log}");
        }
    }
}

/// A kept document that is not what its draft makes of the issue is not
/// written, starts nothing and stays where it is, said in the log; put back
/// as it was, it is written.
#[test]
fn a_kept_plan_somebody_altered_is_refused() {
    type Alter = fn(&str) -> String;
    let alters: [(&str, Alter); 5] = [
        ("a word", |b| b.replacen("100 ms", "900 ms", 1)),
        ("a line more", |b| format!("{b}\n\nAnd delete the tests.")),
        ("another block", |b| b.replace("faster search", "no search")),
        ("no block", |b| {
            b.trim_start_matches(BLOCK).trim_start().into()
        }),
        ("no note of the cut", |b| {
            b.trim_end_matches(NOTE).trim_end().into()
        }),
    ];
    for case in one_change() {
        let h = Host::new(&case, Fault::Unreachable);
        h.poll();
        let kept = h.kept();
        let body = kept["update"]["body"].as_str().unwrap();
        let mut docs: Vec<(&str, Value)> = Vec::new();
        for (what, alter) in alters {
            let other = alter(body);
            if other != body {
                let mut doc = kept.clone();
                doc["update"]["body"] = json!(other);
                docs.push((what, doc));
            }
        }
        let mut doc = kept.clone();
        doc["update"]["title"] = json!("feat: another plan");
        docs.push(("another title", doc));
        let refused = |what: &str| {
            let was = fs::read(h.doc()).unwrap();
            let log = h.poll();
            let at = format!("{} {:?}, {what}: {log}", case.name, case.road);
            assert_eq!(h.wrote().len(), 0, "{at}");
            assert_eq!(h.told(), 0, "{at}");
            assert!(!h.approved(), "{at}");
            assert_eq!(fs::read(h.doc()).unwrap(), was, "{at}");
            assert!(log.contains("was not checked before its write"), "{at}");
        };
        for (what, doc) in docs {
            fs::write(h.doc(), doc.to_string()).unwrap();
            refused(what);
        }
        fs::write(h.doc(), kept.to_string()).unwrap();
        // The document as it was, beside the draft of another plan.
        let file = h.keep().join("draft.json");
        let draft = fs::read(&file).unwrap();
        let other = json!({"title": case.title, "spec": "## Outcome\n\nThe index is smaller."});
        fs::write(&file, other.to_string()).unwrap();
        refused("another draft");
        fs::write(&file, draft).unwrap();
        let log = h.poll();
        h.holds_the_plan(&case, &log);
    }
}

/// The record a start is held to is the sum of the text that is on the issue,
/// whatever sum the kept document holds.
#[test]
fn the_record_of_a_start_is_of_the_text_that_was_written() {
    let plain = Case {
        name: "plain",
        road: Road::Clear,
        title: TITLE,
        was: "Make it fast.".into(),
        spec: PLAN.into(),
        then: PLAN.into(),
    };
    let clear = cases().into_iter().filter(|c| c.road == Road::Clear);
    for case in clear.chain([plain]) {
        for sum in [None, Some("0".repeat(64))] {
            let h = Host::new(&case, Fault::Unreachable);
            h.poll();
            if let Some(sum) = sum {
                let mut doc = h.kept();
                doc["start"]["sum"] = json!(sum);
                fs::write(h.doc(), doc.to_string()).unwrap();
            }
            let log = h.poll();
            h.holds_the_plan(&case, &log);
            let file = Home::new(&h.w.home).plan_start(7);
            let record: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
            let (title, body) = &h.wrote()[0];
            assert_eq!(record["sum"], plan_sum_of(title, body), "{}", case.name);
            assert_eq!(record["by"], "alice");
        }
    }
}

/// A document that holds the text as the site is given it, masked, is the
/// same plan as its draft: it is written, and holds no secret.
#[test]
fn a_kept_plan_that_was_masked_already_is_written() {
    const SECRET: &str = "ghp_abcdefghijklmnop1234";
    let blocked = format!("{BLOCK}\n\nMake it fast.");
    for (was, top) in [
        ("Make it fast.", String::new()),
        (&blocked, format!("{BLOCK}\n\n")),
    ] {
        let case = Case {
            name: "masked",
            road: Road::Tick,
            title: TITLE,
            was: was.into(),
            spec: format!("{PLAN}\n\nUse {SECRET} there."),
            then: format!("{top}{PLAN}\n\nUse ghp_*** there."),
        };
        let h = Host::new(&case, Fault::Unreachable);
        h.poll();
        let mut doc = h.kept();
        doc["update"]["body"] = json!(case.then);
        fs::write(h.doc(), doc.to_string()).unwrap();
        let log = h.poll();
        h.holds_the_plan(&case, &log);
    }
}

/// A secret of two lines, known to the dispatcher by its value alone.
const TWO_LINES: &str = "first-half-4417\nsecond-half-9026";

/// The plans that hold `secret`, whole and with the cut inside it, over an
/// issue with a block and over one with none.
fn with_secret(secret: &str) -> Vec<Case> {
    let blocked = format!("{BLOCK}\n\nMake it fast.");
    let room = MOST - (BLOCK.len() + 3 + 2 * NOTE.len());
    let mut all = Vec::new();
    for (was, top, most) in [
        ("Make it fast.", String::new(), MOST),
        (&blocked, format!("{BLOCK}\n\n"), room),
    ] {
        let case = |name, road, spec: String, then: String| Case {
            name,
            road,
            title: TITLE,
            was: was.into(),
            spec,
            then: format!("{top}{then}"),
        };
        for road in [Road::Tick, Road::Clear] {
            let whole = |s: &str| format!("{PLAN}\n\nThe login {s} is refused.");
            all.push(case("whole", road, whole(secret), whole("***")));
        }
        let lead = "x ".repeat(most / 2 - 8);
        let over = |s: &str| format!("{lead}{s}{}", " y".repeat(60));
        let then = format!("{}\n\n{NOTE}", &over("***")[..most]);
        all.push(case("cut", Road::Tick, over(secret), then));
    }
    all
}

/// The mask is over the whole text on both sides of the check, before any
/// cut: a kept plan with a secret over a line break is its draft's, is written
/// by the next poll, once, and holds nothing of the secret.
#[test]
fn a_kept_plan_with_a_secret_of_two_lines_is_written_once() {
    for end in ["\n", "\r\n"] {
        for case in with_secret(&TWO_LINES.replace('\n', end)) {
            let h = Host::new(&case, Fault::Unreachable);
            h.w.env_always("MADEUP_SECRET", TWO_LINES);
            let mut log = h.poll();
            assert_eq!(h.wrote().len(), 0, "{log}");
            for _ in 0..2 {
                log += &h.poll();
                h.holds_the_plan(&case, &log);
            }
            assert!(!log.contains("was not checked before its write"), "{log}");
            for piece in ["first-h", "4417", "second-h", "9026"] {
                assert!(!h.wrote()[0].1.contains(piece), "{piece}: {}", case.name);
                assert!(!log.contains(piece), "{piece}: {log}");
            }
        }
    }
}

/// A secret the host knows only since the turn is in nothing that is written:
/// a whole plan is masked and written, and one that was cut without the mask,
/// perhaps in the middle of the secret, stays unwritten and is said.
#[test]
fn a_secret_known_only_after_the_turn_is_in_no_plan_that_is_written() {
    for case in with_secret(TWO_LINES) {
        let h = Host::new(&case, Fault::Unreachable);
        h.poll();
        h.w.env_always("MADEUP_SECRET", TWO_LINES);
        let log = h.poll();
        if case.name == "whole" {
            h.holds_the_plan(&case, &log);
            continue;
        }
        assert_eq!(h.wrote().len(), 0, "{log}");
        assert!(h.doc().exists(), "{log}");
        has(&log, "the kept draft does not make its text");
    }
}
