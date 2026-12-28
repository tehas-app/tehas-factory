//! What a cycle reports about its run, over many texts: a reason, why the
//! comments were not read, and the words of a result.

use serde::Serialize;
use serde_json::{json, Value};
use std::sync::LazyLock;
use tehas_core::{
    grammar::APPROVAL_HOWS,
    mask, outcome,
    question::{is_park_marker, park_sig, q_clean},
    testdir::TestDir,
    verb::Verb,
};
use tehas_cycle::report::{comments_said, report, Action, Given, Report};
use tehas_cycle::{progress, runner, Facts};

mod templates;
use templates::render;

const FILE: &str = "PLAINTOKENXK4417R9";
const ENVI: &str = "OTHERTOKENYJ5528Q3";
const MODEL: &str = "MODELTOKENZH6639P5";
const COLONS: &str = "colon55:colon66:colon77";
const LOWER: &str = "quietlanternmeadowriver";
const SHAPE: &str = "ghp_QUJDwxyzQUJDwxyzQUJDwxyzQUJD0123";
const ONE_WORD: [&str; 4] = [FILE, ENVI, MODEL, SHAPE];

/// The mask reads the files of a home once, so the home goes when it has.
static HOME: LazyLock<()> = LazyLock::new(|| {
    let home = TestDir::new("reason-wide");
    let kept = home.join(".config/tehas");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::create_dir_all(home.join(".pi/agent")).unwrap();
    let env = format!("A_TOKEN={FILE}\n");
    std::fs::write(kept.join("private.env"), env).unwrap();
    let models = json!({"providers": {"made-up": {"apiKey": MODEL}}});
    std::fs::write(home.join(".pi/agent/models.json"), models.to_string()).unwrap();
    std::env::set_var("HOME", home.path());
    // `develop` is also a word of the factory's.
    for (n, value) in [ENVI, "develop", COLONS, LOWER].iter().enumerate() {
        std::env::set_var(format!("MADEUP_{n}_SECRET"), value);
    }
    assert_eq!(mask::text(&format!("{FILE} {MODEL}"), 100), "*** ***");
});

fn result(entry: impl Serialize) -> String {
    let mut issue = json!({"issue": 7, "status": "failed"});
    for (key, value) in json!(entry).as_object().unwrap() {
        issue[key] = value.clone();
    }
    json!({"schemaVersion": runner::RESULT_SCHEMA, "issues": [issue]}).to_string()
}

fn summary(log: impl Serialize, entry: Option<impl Serialize>) -> String {
    let dir = TestDir::new("reason-wide-run");
    let (lines, file) = (dir.join("run.jsonl"), dir.join("result.json"));
    std::fs::write(&lines, format!("{}\n", json!(log))).unwrap();
    if let Some(entry) = entry {
        std::fs::write(&file, result(entry)).unwrap();
    }
    progress::summary(&lines, Some((&file, 7)))
}

fn comment(said: &str) -> String {
    q_clean(said, 60_000)
}

fn read(summary: &str) -> String {
    comment(&runner::progress_fields(Some(summary))[1])
}

/// The reason, by the result's message.
fn reason(raw: &str) -> String {
    let entry = json!({"failure": {"kind": "tool", "message": raw}});
    read(&summary(json!({}), Some(entry)))
}

/// The reason, by the message and by the lines of the log.
fn reasons(raw: &str) -> [String; 2] {
    let tail =
        json!({"v": 1, "unstable": true, "kind": "dispatch-failed", "event": {"errorTail": raw}});
    [reason(raw), read(&summary(tail, None::<()>))]
}

fn unread(raw: &str) -> String {
    let entry = json!({"comments": {"read": false, "reason": raw}});
    let facts = json!({"issue": 7, "repo": "acme/widget", "home": "/home/tehas", "rc": 10,
        "started": 1000, "now": 2000, "signalled": false, "start": {"attempt": 1},
        "files": {"comments": "native", "result.json": result(entry)},
        "approval": {"current": {"used_by": 1, "how": "reply",
            "input": {"retry_context": ["a comment"]}}}});
    let said = comments_said(&Facts::from_json(&facts).unwrap());
    let at = "did not read the comments it was given: ";
    let why = said.split_once(at).expect("the road is reached").1;
    comment(why.strip_suffix('.').unwrap())
}

fn in_unread(c: char) -> bool {
    c.is_ascii_alphanumeric() || " _.,:-".contains(c)
}

fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_.:/-".contains(c)
}

/// The characters that a reader of a word keeps.
type Keep = fn(char) -> bool;

/// The words of a result, each by its field.
fn words(raw: &str) -> Vec<(&'static str, String)> {
    let entry = json!({"status": raw, "cap": raw, "failedStep": raw, "parkReason": raw,
        "steps": [{"step": raw}], "usage": {"byRole": {raw: {"dispatches": 1}}},
        "failure": {"kind": raw, "role": raw, "cause": raw, "step": raw}});
    let o = runner::outcome(&result(&entry), 7).unwrap();
    let s = summary(json!({}), Some(entry));
    let f = runner::progress_fields(Some(&s));
    [
        ("status", o.status),
        ("cap", o.cap),
        ("failedStep", o.failed_step),
        ("parkReason", o.park_reason),
        ("step", o.last_step),
        ("kind", f[3].clone()),
        ("role", f[4].clone()),
        ("cause", f[5].clone()),
        ("usage", runner::usage(None, Some(&s)).0),
    ]
    .map(|(n, w)| (n, comment(&w)))
    .into()
}

/// The longest run of the letters and digits of `value` that `text` shows,
/// whatever stands between them; 0 when it is less than six.
fn shows(text: &str, value: &str) -> usize {
    let bare = |s: &str| -> String { s.chars().filter(char::is_ascii_alphanumeric).collect() };
    let (text, value) = (bare(text), bare(value));
    let mut most = 0;
    for from in 0..value.len() {
        while from + most < value.len() && text.contains(&value[from..=from + most]) {
            most += 1;
        }
    }
    if most < 6 {
        0
    } else {
        most
    }
}

fn none(raw: &str, value: &str) {
    for said in reasons(raw).iter().chain([&unread(raw)]) {
        assert_eq!(shows(said, value), 0, "{raw:?}: {said}");
    }
}

/// How a cycle ends: parked, or by one of the arms that post a plain comment.
const ENDS: [&str; 5] = ["park", "awaiting", "merged", "outside", "closed"];

/// Everything that is posted or recorded of a cycle whose result has `raw` in
/// `field`: its comments and their markers, the record of its end as the store
/// cuts it, and its `done` line. It ends by the arm `end`, as the cycle before
/// it did, and with starts of a process refused when `forks`.
fn posted_by(end: &str, field: &str, raw: &str, forks: bool, handoff: bool) -> String {
    let mut entry = json!({"failure": {"kind": "tool"}});
    match field {
        "kind" | "role" | "cause" => entry["failure"][field] = json!(raw),
        "step" => entry["steps"] = json!([{"step": raw}]),
        "usage" => {
            let row = json!({"dispatches": 1, "turns": 1, "input": 1, "output": 1, "cacheRead": 1});
            entry["usage"] = json!({"byRole": {raw: row}});
        }
        _ => entry[field] = json!(raw),
    }
    entry["branch"] = json!("feature/issue-7-page");
    if handoff {
        entry["handoff"] = json!({"body": "left as it is"});
    }
    let pr = |state: &str| -> Value {
        let list = render(
            include_str!("fixtures/templates/lean-pr.json"),
            &[
                ("@URL@", r#""https://fake.test/acme/widget/c/9""#),
                ("@NUMBER@", "9"),
                ("@STATE@", state),
                ("@DRAFT@", "false"),
            ],
        );
        serde_json::from_str(&list).unwrap()
    };
    let (mut rc, mut prs) = (10, json!([]));
    let mut done = json!(null);
    if end == "awaiting" && field != "cap" {
        entry["cap"] = json!("awaiting-human-merge");
    }
    if field != "status" {
        match end {
            "awaiting" => entry["status"] = json!("handoff"),
            "merged" => entry["status"] = json!("merged"),
            _ => {}
        }
    }
    match end {
        "awaiting" => prs = pr(r#""OPEN""#),
        "merged" => (rc, prs) = (0, pr(r#""MERGED""#)),
        "outside" => prs = pr(r#""MERGED""#),
        "closed" => done = json!("closed\n"),
        _ => {}
    }
    let mut summary: Value = serde_json::from_str(&summary(json!({}), Some(&entry))).unwrap();
    summary["reviewHeld"] = json!(false);
    let mut facts = json!({"issue": 7, "repo": "acme/widget", "signalled": false, "home": "/home/tehas",
        "rc": rc, "started": 1000, "now": 2000, "start": {"attempt": 1},
        "files": {"result.json": result(&entry), "progress.json": summary.to_string(),
            "runner_exit": format!("{rc}\n")},
        "record": {"cycle": {"attempt": 1}}, "approval": {}});
    if forks {
        facts["files"]["forks"] = json!("3\n");
    }
    if !done.is_null() {
        facts["files"]["done"] = done;
    }
    let told = |facts: &Value| {
        let mut asked = Given(json!({"prs": prs, "attention": false}));
        report(&Facts::from_json(facts).unwrap(), &mut asked)
    };
    facts["history"] = json!({"rows": [ended(&told(&facts))]});
    let said = told(&facts);
    let mut all = String::new();
    for action in &said.actions {
        match action {
            Action::Park(park) => {
                let marker = park.park.as_ref().expect("a park has its marker");
                all += &format!(
                    "{}\n{}\n{marker:?}\n",
                    park.question(7, false).1,
                    park.comment(false, true)
                );
            }
            Action::Comment { ok, stuck } => all += &format!("{ok}\n{stuck}\n"),
            Action::PrComment { body, .. } => all += &format!("{body}\n"),
            _ => {}
        }
    }
    assert!(!all.is_empty(), "{end} {field}: nothing is posted");
    if end == "park" {
        assert!(all.lines().any(|l| is_park_marker(l, 7)), "{all}");
    } else if ["step", "failedStep"].contains(&field) {
        let arm = ["awaiting-merge", "merged", "merged-outside", "issue-closed"];
        let at = ENDS.iter().position(|e| *e == end).unwrap() - 1;
        assert_eq!(said.arm, arm[at]);
    }
    format!("{all}{}\n{:?}\n", said.done, ended(&said))
}

/// The end's row in the history: its words filtered and cut as the store does.
#[derive(Debug, Serialize)]
struct Row {
    kind: &'static str,
    parked: bool,
    status: String,
    step: String,
    cap: Option<String>,
    park_reason: Option<String>,
    failure_kind: Option<String>,
    failure_cause: Option<String>,
}

fn ended(said: &Report) -> Row {
    let Some(Verb::CycleEndByReport(end)) = &said.end else {
        panic!("a cycle that ran has an end");
    };
    let cut = |s: &str, more: &str, most: usize| -> String {
        let keep = |c: &char| c.is_ascii_alphanumeric() || more.contains(*c);
        s.chars().filter(keep).take(most).collect()
    };
    let or = |s: &Option<String>, most| s.as_deref().map(|s| cut(s, "_.:-", most));
    Row {
        kind: "cycle",
        parked: true,
        status: cut(&end.status, "_.-", 40),
        step: cut(&end.step, "_.-", 40),
        cap: or(&end.cap, 80),
        park_reason: or(&end.park_reason, 40),
        failure_kind: or(&end.failure_kind, 40),
        failure_cause: or(&end.failure_cause, 60),
    }
}

/// [`posted_by`] of a park with a handoff.
fn posted(field: &str, raw: &str, forks: bool) -> String {
    posted_by("park", field, raw, forks, true)
}

/// What is hidden of a word is hidden whole in all that is posted and recorded.
#[test]
fn a_word_is_posted_whole_or_not_at_all() {
    LazyLock::force(&HOME);
    let tokens = [
        "ghp_QUJDwxyzQUJDwxyzQUJDwxyzQUJDwxyz0123",
        "sk-abcdefghijklmnopqrstuvwxyzyxwvutsrqpo",
        "ghs_123_eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiIxMjM0NTYifQ.c2lnbmF0dXJlLXZhbHVl",
        ENVI,
    ];
    let in_step: Keep = |c| c.is_ascii_alphanumeric() || "_.-".contains(c);
    let in_cap: Keep = |c| c.is_ascii_alphanumeric() || "_.:-".contains(c);
    let kebab: Keep = |c| c.is_ascii_lowercase() || c == '-';
    let fields: [(&str, Keep); 9] = [
        ("status", in_step),
        ("failedStep", in_step),
        ("step", in_step),
        ("role", in_step),
        ("usage", in_step),
        ("cap", in_cap),
        ("cause", in_cap),
        ("parkReason", kebab),
        ("kind", kebab),
    ];
    let of = |value: &'static str| {
        let (mut missed, mut hidden, mut repeated) = (Vec::new(), 0, 0);
        for sign in ["/", ":", ","] {
            for at in (4..value.len() - 6).step_by(5) {
                let (a, b) = value.split_at(at);
                let raw = format!("{a}{sign}{b}");
                let end = &b[b.len().saturating_sub(9)..];
                for (field, last) in fields {
                    let filtered: String = raw.chars().filter(|c| last(*c)).collect();
                    if comment(&filtered).contains(end) {
                        continue;
                    }
                    hidden += 1;
                    let step = ["step", "failedStep"].contains(&field);
                    let said = step || ["status", "cap"].contains(&field);
                    // Every end now and then, and else the park with the most in it.
                    let every = said && at % 15 == 4;
                    let ways = [(false, true), (false, false), (true, true)];
                    let ways: &[_] = if every {
                        &ways[..2 + usize::from(step)]
                    } else {
                        &[(step, true)]
                    };
                    for arm in ENDS.into_iter().take(if every { 5 } else { 1 }) {
                        for &(forks, handoff) in ways {
                            let all = posted_by(arm, field, &raw, forks, handoff);
                            repeated += usize::from(all.contains("repeats the one before it"));
                            if all.contains(end) {
                                missed.push(format!("{arm} {field} {raw} {forks} {handoff}"));
                            }
                        }
                    }
                }
            }
        }
        (missed, hidden, repeated)
    };
    let (mut missed, mut hidden, mut repeated) = (Vec::new(), 0, 0);
    std::thread::scope(|s| {
        for run in tokens.map(|value| s.spawn(move || of(value))) {
            let (m, h, r) = run.join().unwrap();
            missed.extend(m);
            hidden += h;
            repeated += r;
        }
    });
    assert!(hidden > 500 && repeated > 150, "{hidden} {repeated}");
    assert!(
        missed.is_empty(),
        "{} of {hidden}: {missed:#?}",
        missed.len()
    );
}

/// The same for a word that is longer than its reader keeps.
#[test]
fn a_word_cut_inside_a_value_shows_no_part_of_it() {
    LazyLock::force(&HOME);
    let tokens = [
        "ghp_QUJDwxyzQUJDwxyzQUJDwxyzQUJDwxyz0123",
        "sk-abcdefghijklmnopqrstuvwxyzyxwvutsrqpo",
        ENVI,
    ];
    let mut missed = Vec::new();
    for value in tokens {
        for sign in ["/", ":", ","] {
            for lead in (4..84).step_by(16).chain((164..200).step_by(8)) {
                let (a, b) = value.split_at(6);
                let raw = format!("{}/{a}{sign}{b}", "x".repeat(lead));
                for field in ["status", "failedStep", "step", "cap", "usage"] {
                    for forks in [false, true] {
                        let arms = ENDS.iter().take(if lead % 32 == 4 { 5 } else { 1 });
                        let said = arms.map(|end| posted_by(end, field, &raw, forks, forks));
                        let n = said.map(|s| shows(&s, value)).max().unwrap();
                        if n > 0 {
                            missed.push(format!("{field} {lead}{sign}{value} {forks}: {n}"));
                        }
                    }
                }
            }
        }
    }
    assert!(missed.is_empty(), "{}: {missed:#?}", missed.len());
}

/// The same for a word that is read twice.
#[test]
fn a_word_cut_for_one_reader_shows_no_part_to_the_next() {
    LazyLock::force(&HOME);
    let in_cap: Keep = |c| c.is_ascii_alphanumeric() || "_.:-".contains(c);
    let in_step: Keep = |c| c.is_ascii_alphanumeric() || "_.-".contains(c);
    let kebab: Keep = |c| c.is_ascii_lowercase() || c == '-';
    for (dropped, raw, keep, most) in [
        ("/", "colon55:colon66/:colon77", in_cap, 80),
        (":", "PLAINTO:KENXK4417R9", in_step, 40),
        ("X", "quietlantern_meadowriver", kebab, 40),
    ] {
        let raw = format!("{}{raw}", dropped.repeat(200 - 14));
        let once = runner::word(&raw, in_word, 200);
        let twice = runner::word(&once, keep, most);
        assert!(twice.is_empty() || twice == "withheld", "{raw}: {twice}");
    }
}

/// A long word with nothing to hide is cut, and not withheld.
#[test]
fn a_long_word_with_nothing_to_hide_is_cut() {
    LazyLock::force(&HOME);
    let long = "feature/issue-7-The_token.refresh:task-asks-the-site-for-a-new-key-";
    for raw in [long.repeat(4), "verify:".repeat(40), "x".repeat(300)] {
        for (field, said) in words(&raw).into_iter().take(5) {
            assert_eq!(said, raw[..200], "{field}");
        }
        let kept: String = raw.chars().filter(|c| !"/:".contains(*c)).collect();
        let shown = format!("last step `{}`", &kept[..40]);
        for end in ["park", "awaiting", "outside", "closed"] {
            assert!(
                posted_by(end, "step", &raw, false, true).contains(&shown),
                "{end}"
            );
        }
        let low: String = kept[..40]
            .chars()
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')
            .take(40)
            .collect();
        assert!(posted("step", &raw, false).contains(&format!(" step={low} ")));
    }
}

/// The steps of a stop and of a run's log, which a file beside the result names.
#[test]
fn a_step_that_a_note_or_a_log_names_shows_no_part_of_a_value() {
    LazyLock::force(&HOME);
    let mut missed = Vec::new();
    for value in ONE_WORD {
        for sign in [":", "/", ","] {
            for lead in ["", "develop-the-page-"] {
                let (a, b) = value.split_at(6);
                let step = format!("{lead}{a}{sign}{b}");
                let line = json!({"v": 1, "kind": "step-started", "event": {"step": step}});
                for (note, text) in [
                    ("signal", format!("TERM {step}\n")),
                    ("timed", format!("60 tehas {step}\n")),
                    ("stalled", format!("60\n{step}\n")),
                    ("disk", format!("cap 1 2\n{step}\n")),
                    ("log", String::new()),
                ] {
                    let mut facts = json!({"issue": 7, "repo": "acme/widget", "signalled": false,
                        "home": "/home/tehas", "rc": 2, "started": 1000, "now": 2000,
                        "start": {"attempt": 1}, "record": {"cycle": {"attempt": 1}},
                        "approval": {}, "files": {"runner_exit": "2\n", "done": "closed\n",
                        "progress.json": "{}"}});
                    if note == "log" {
                        facts["run_log"] =
                            json!({"name": "work-7-1-1.jsonl", "text": format!("{line}\n")});
                    } else {
                        facts["files"][note] = json!(text);
                    }
                    let mut asked = Given(json!({"prs": [], "attention": false}));
                    let said = report(&Facts::from_json(&facts).unwrap(), &mut asked);
                    let all = format!("{:?} {} {:?}", said.actions, said.done, ended(&said));
                    if shows(&all, value) > 0 {
                        missed.push(format!("{note} {step}: {}", said.done));
                    }
                }
            }
        }
    }
    assert!(missed.is_empty(), "{}: {missed:#?}", missed.len());
}

/// The words of the runner's own lists: posted, recorded and signed as they
/// are, and a cycle repeats one that was recorded with the word as it came.
#[test]
fn an_ordinary_word_keeps_its_record_its_signature_and_its_repeat() {
    LazyLock::force(&HOME);
    let steps = "develop refine specify explore build verify review commit-pr ready ci driver \
        setup handoff plan-review consolidated-verify verify_2 issue-7.fix";
    let caps =
        "round-cap process-limit wall-clock stall child-timeout:develop step-failed:commit-pr \
        ci-retry deadline branch-ahead:unknown branch-ahead:3 intent-park plan-spec-mismatch \
        awaiting-human-merge provider-outage consolidated-verify-conflict";
    for step in steps.split_whitespace() {
        for cap in caps.split_whitespace() {
            let entry = json!({"failedStep": step, "cap": cap, "parkReason": "intent-park",
                "failure": {"kind": "tool", "cause": "exit:1"}});
            let mut facts = json!({"issue": 7, "repo": "acme/widget", "signalled": false,
                "home": "/home/tehas", "rc": 10, "started": 1000, "now": 2000,
                "start": {"attempt": 1}, "record": {"cycle": {"attempt": 1}}, "approval": {},
                "files": {"result.json": result(&entry), "runner_exit": "10\n",
                    "progress.json": summary(json!({}), Some(&entry))}});
            facts["history"] = json!({"rows": [{"kind": "cycle", "parked": true, "step": step,
                "cap": cap, "park_reason": "intent-park", "failure_kind": "tool",
                "failure_cause": "exit:1"}]});
            let mut asked = Given(json!({"prs": [], "attention": false}));
            let said = report(&Facts::from_json(&facts).unwrap(), &mut asked);
            let Some(Action::Park(park)) =
                said.actions.iter().find(|a| matches!(a, Action::Park(_)))
            else {
                panic!("{step} {cap} is parked");
            };
            let all = park.comment(false, true);
            let sig = park_sig(step, cap, "intent-park", "tool", "exit:1");
            let repeat = repeat_said(step, cap);
            assert!(all.contains(&format!("sig={sig} -->")), "{all}");
            assert!(all.contains(&repeat), "{repeat}\n{all}");
            let row = ended(&said);
            assert_eq!((&*row.step, row.cap.as_deref()), (step, Some(cap)));
            assert_eq!(row.status, "failed");
        }
    }
}

/// The start of the line that says a repeat, with a step as its marker has it.
fn repeat_said(step: &str, cap: &str) -> String {
    let low = |c: &char| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-';
    let step: String = step.chars().filter(low).collect();
    format!("repeats the one before it: number 1 of the parks in a row that stopped at step `{step}` on the cap `{cap}`")
}

/// What is hidden in a long text does not bring in what stood behind its cut.
#[test]
fn a_long_text_is_cut_where_it_would_be_with_nothing_hidden() {
    LazyLock::force(&HOME);
    for value in [SHAPE, FILE, ENVI, MODEL] {
        for sign in [",", ":"] {
            let (a, b) = value.split_at(value.len() - 9);
            for (most, unread_too) in [(200, true), (2000, false)] {
                for back in 0..9 {
                    let lead = "x".repeat(most - value.len() - 7 + back);
                    let raw = format!("{lead} {value}{sign}{b}{a}");
                    let bare = &format!("{sign}{b}")[..];
                    let said = if unread_too {
                        unread(&raw)
                    } else {
                        reason(&raw)
                    };
                    assert!(!said.contains(bare), "{most} {back} {raw:?}: {said}");
                    assert!(said.starts_with(&lead), "{said}");
                }
            }
        }
    }
}

/// A progress file of a release that wrote the reason as it came.
#[test]
fn a_reason_that_was_written_as_it_came_is_judged_when_it_is_read() {
    LazyLock::force(&HOME);
    let old = |raw: &str| read(&json!({"reason": raw, "failure": null}).to_string());
    for value in ONE_WORD {
        for at in 1..value.len() {
            let (a, b) = value.split_at(at);
            let raw = format!("said {a}\"{b} here");
            assert_eq!(shows(&old(&raw), value), 0, "{raw:?}: {}", old(&raw));
        }
    }
    let Ordinary { page, named, .. } = ordinary();
    for raw in page.iter().chain(&named) {
        assert_eq!(old(raw), reason(raw), "{raw:?}");
    }
}

#[test]
fn why_the_comments_were_not_read_is_its_first_line() {
    LazyLock::force(&HOME);
    let long = "word ".repeat(60);
    for (raw, want) in [
        ("no such file\nat line 2", "no such file"),
        ("no such file \nat line 2", "no such file "),
        ("no such file\r\nat line 2", "no such file"),
        ("\nno such file", "no reason given"),
        (&*format!("{long}\nmore"), &long[..200]),
    ] {
        assert_eq!(unread(raw), want, "{raw:?}");
    }
}

/// Reasons as a person meets them: `page`; `named`, which name a token, a
/// password or a key, or are indented; and those of them that are withheld, as
/// a quote, a brace or an ampersand follows the name, or two lines read as one
/// word.
#[derive(serde::Deserialize)]
struct Ordinary {
    page: Vec<String>,
    named: Vec<String>,
    withheld: Vec<String>,
}

fn ordinary() -> Ordinary {
    serde_json::from_str(include_str!("reasons/ordinary.json")).unwrap()
}

/// The first line as the mask and the filter alone leave it.
fn first_line(raw: &str) -> String {
    let line = raw.lines().next().unwrap_or("");
    match mask::word(line, in_unread, 200) {
        Some(said) if !said.is_empty() => comment(&said),
        _ => "no reason given".to_string(),
    }
}

/// The reason as the mask and the filter alone leave it.
fn plainly(raw: &str) -> String {
    let line = runner::cut(&mask::one_line(raw, 4000), 4000);
    let said = mask::word(&line, runner::in_reason, usize::MAX).unwrap_or_default();
    comment(&runner::cut_reason(&said))
}

#[test]
fn an_ordinary_reason_reads_as_it_came() {
    LazyLock::force(&HOME);
    let page = ordinary().page;
    let long = page.join("\n");
    let twice = format!("{long}\n{long}");
    let mut missed = Vec::new();
    for raw in page.iter().chain([&long, &twice]) {
        let mut same = |road: &str, said: String, want: String| {
            if said != want {
                missed.push(format!("{road}: {raw:?}\n  {said}\n  {want}"));
            }
        };
        same("reason", reason(raw), plainly(raw));
        let word = |keep, most| comment(&mask::word(raw, keep, most).unwrap_or_default());
        same("unread", unread(raw), first_line(raw));
        for (field, said) in words(raw).into_iter().take(5) {
            same(field, said, word(in_word, 200));
        }
        let once = runner::line(raw, runner::in_reason, 4000);
        same("twice", runner::line(&once, runner::in_reason, 4000), once);
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
    assert!(reason(&twice).ends_with(" (cut)"));
}

#[test]
fn which_ordinary_reasons_that_name_a_token_are_withheld() {
    LazyLock::force(&HOME);
    let Ordinary {
        named,
        withheld: known,
        ..
    } = ordinary();
    let mut withheld = Vec::new();
    for raw in named.iter().chain(&known) {
        let said = reason(raw);
        tehas_core::outln!("NAMED {raw:?}\n  {said}");
        if said == "withheld" {
            withheld.push(raw);
        } else {
            assert_eq!(said, plainly(raw), "{raw:?}");
        }
    }
    tehas_core::outln!(
        "WITHHELD {} of {}",
        withheld.len(),
        named.len() + known.len()
    );
    assert_eq!(withheld, known.iter().collect::<Vec<_>>());
}

/// One whole value in the middle of a line goes, and the sentence stays.
#[test]
fn a_reason_with_a_whole_value_keeps_its_sentence() {
    LazyLock::force(&HOME);
    for value in ONE_WORD {
        for raw in [
            format!("one\ntwo\nlogin with {value} refused\nfour\nfive"),
            format!("login with \"{value}\" refused"),
            format!("login with '{value}': refused\nand more"),
            format!("login with\t{value} \trefused"),
        ] {
            let said = reason(&raw);
            assert_eq!(said, plainly(&raw), "{raw:?}");
            assert!(said.contains("login with") && said.contains("refused"));
            none(&raw, value);
        }
    }
}

/// The words that the factory's programs compare come out as they went in,
/// read once and read again.
#[test]
fn the_factorys_own_words_come_out_as_they_are() {
    LazyLock::force(&HOME);
    let others =
        "hand refine cap provider provider-outage verify-failed step-failed child-timeout \
        awaiting-human-merge lens-fix-reposition round-cap process-limit container-killed \
        wall-clock stall disk runner-never-started signal deadline turns quiet no-spec setup \
        red-test-gap specify explore develop build verify review commit-pr ready ci driver \
        withheld";
    let own: Vec<&str> = (outcome::STATUSES.iter().copied())
        .chain(APPROVAL_HOWS.iter().copied())
        .chain(others.split_whitespace())
        .collect();
    assert!(own.len() > 40);
    let kebab: Keep = |c| c.is_ascii_lowercase() || c == '-';
    let role: Keep = |c| c.is_ascii_alphanumeric() || "_.-".contains(c);
    let joined: [Keep; 3] = [in_word, in_unread, runner::in_reason];
    let twice = |w: &str, keep| runner::word(&runner::word(w, keep, 200), keep, 200);
    for a in &own {
        for keep in joined.into_iter().chain([kebab, role]) {
            assert_eq!(twice(a, keep), *a);
        }
        for b in &own {
            let cap = format!("{a}:{b}");
            for keep in joined {
                assert_eq!(twice(&cap, keep), cap);
            }
        }
        // As the result, the summary and its reader give them.
        for (field, said) in words(a) {
            assert!(said == *a || field == "usage", "{field} {a}: {said}");
        }
    }
}
