//! The gate of a cycle start asks the door: the poll asks the door once
//! before a cycle of a gated plugin starts, and no answer in any way starts
//! nothing (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2).
//! The door here is a fake of frames only: it reads each ask as the wire
//! reads it and answers as the law scripts it.

use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use tehas_core::hold::{Held as ReportHeld, Report, HELD_GATE};
use tehas_core::home::Home;
use tehas_core::plugin::door::{
    door_sock_path, read_exact, read_head, write_frame, Answer, Ask, CacheEntry, Cause, Code,
    Grant, ModuleBytes, DOOR_SOCKET,
};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::exec::fake::{exited, fails, ok, Fake};
use tehas_core::plugin::exec::{Cmd, Done, Exec, Git, Host};
use tehas_core::plugin::fetch;
use tehas_core::plugin::gate::{self, Gated, NoAnswer};
use tehas_core::plugin::state::{State, Word};
use tehas_core::plugin::{grants_setting, MAX_DEFAULT};
use tehas_core::testdir::TestDir;
use tehas_dispatch::decide::{Action, CycleStart, Decision, StartExtra};
use tehas_dispatch::gatestep::{
    book_report, keep, poll_the_gate_with, said, spend, GateHold, GateStep,
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PLUGIN: &str = "guard";
const DRIVER: &str = "dist/driver/main.js";
const ENTRY: &str = "dist/wasm/before.wasm";
const COMPONENT: &[u8] = b"(component)";
const ALLOW: &[u8] = br#"{"api":1,"answer":"allow"}"#;
const REFUSE: &[u8] = br#"{"api":1,"answer":"refuse","why":"the disk is full"}"#;

/// The manifest of the pinned plugin: gated when it holds the hook at the
/// point, asked by the point's whole word as the manifest must.
fn manifest_of(gated: bool) -> String {
    manifest_timed(gated, 1)
}

/// The same manifest with the run's time the law gives it, in seconds.
/// A law that waits on an answering door gives the run thirty of them:
/// the door of such a law is a thread of the test's own process, and on
/// a runner where whole processes wait for a core an answer must be read
/// whenever its thread gets to speak, never at a patience the runner
/// outruns.
fn manifest_timed(gated: bool, timeout_secs: u64) -> String {
    let (asks, hooks) = if gated {
        (
            json!(["product", "hook:before:cycle.started"]),
            json!([{"at": "hook:before:cycle.started", "entry": ENTRY}]),
        )
    } else {
        (
            json!(["product", "hook:after:change.offered"]),
            json!([{"at": "hook:after:change.offered", "entry": "dist/hook/main.js"}]),
        )
    };
    let mut m = json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": PLUGIN, "label": "Guard",
        "asks": asks, "driver": DRIVER, "timeout": timeout_secs, "hooks": hooks,
    });
    if gated {
        // The gated hook's entry is a core module the manifest itself
        // lists: a compiled hook the gate may ask names a module under
        // `wasm`; JavaScript travels under `dist/` instead.
        m["wasm"] = json!({"gate": {"path": ENTRY}});
    }
    m.to_string()
}

/// The manifest of a gated plugin whose hook at the point is JavaScript:
/// the gate ask of such a hook carries a script, and the door has no
/// compile to word for it. The run's time is the law's, in seconds.
fn manifest_script_hooked(timeout_secs: u64) -> String {
    json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": PLUGIN, "label": "Guard",
        "asks": ["product", "hook:before:cycle.started"],
        "driver": DRIVER, "timeout": timeout_secs,
        "hooks": [{"at": "hook:before:cycle.started", "entry": "dist/hook/main.js"}],
    })
    .to_string()
}

/// The instance's record that the plugin stands served: the gate reads
/// nothing of a plugin it does not read as served, so the laws that speak
/// of gating stand it first.
fn served(home: &Path, name: &str) {
    let dir = home.join("plugins").join(name);
    fs::create_dir_all(&dir).expect("the plugin's place");
    // A plugin served here was fetched here: its `repo.git` stands, so
    // the gate's reading of the path finds a repository and asks the
    // fake what the check of the pinned commit answered. A law that
    // speaks of a never-fetched plugin leaves the path down and does not
    // use this helper.
    fs::create_dir_all(dir.join("repo.git")).expect("the repository place stands");
    fs::write(dir.join("enablement.json"), Enablement::on().json())
        .expect("the record of served stands");
    // The fetch's own state, ready at the pin: the gate reads the same
    // readiness every other run of the plugin's code requires, so the
    // laws that speak of gating stand it up too. A law that speaks of
    // another state overwrites the file itself.
    fs::write(
        dir.join("state.json"),
        State::new(Word::Ready, COMMIT).json(),
    )
    .expect("the record of ready stands");
}

/// The poll's own clock as the laws give it: a poll that has asked for no
/// time at all, so the bound never stands in a law's ask unless the law
/// says it should.
fn no_elapsed() -> Duration {
    Duration::ZERO
}

/// What the fake door does with the ask it read.
enum Script {
    /// Answers these bytes as the run's returned answer.
    Bytes(&'static [u8]),
    /// Answers this frame.
    Frame(Answer),
    /// Sends the door's word that the component is ready, its entry
    /// named, then answers this frame: the two-phase answer of a door
    /// that stored the compile and whose run then ended another way.
    Reported(CacheEntry, Answer),
    /// Takes the ask and answers nothing.
    Silent,
    /// Stops before it answers.
    Stopped,
    /// No door stands at the socket at all.
    None,
}

/// A fake door, or none: where it stands, how often it was connected, and
/// every ask it read.
struct Door {
    dir: PathBuf,
    connects: Arc<AtomicUsize>,
    asks: Arc<Mutex<Vec<Ask>>>,
    /// The law's own test directory, held for the door's whole life: when
    /// the law ends it takes the sock directory away with it, so a passed
    /// run leaves nothing behind.
    _keep: TestDir,
}

fn a_door(name: &str, script: Script) -> Door {
    // Under /tmp whatever TMPDIR names: a long one leaves no room for the
    // path of the socket.
    let keep = TestDir::new_under(Path::new("/tmp"), name);
    let dir = keep.path().join("socks");
    std::fs::create_dir_all(&dir).expect("the sock directory is there");
    let connects = Arc::new(AtomicUsize::new(0));
    let asks = Arc::new(Mutex::new(Vec::new()));
    if matches!(script, Script::None) {
        return Door {
            dir,
            connects,
            asks,
            _keep: keep,
        };
    }
    let (word, answer) = match &script {
        Script::Bytes(b) => (None, Some(Answer::Returned(b.to_vec()))),
        Script::Frame(a) => (None, Some(a.clone())),
        Script::Reported(entry, a) => (
            Some(Answer::Started {
                entry: Some(entry.clone()),
            }),
            Some(a.clone()),
        ),
        _ => (None, None),
    };
    let silent = matches!(script, Script::Silent);
    let listener = UnixListener::bind(dir.join(DOOR_SOCKET)).expect("the door stands");
    let thread_connects = Arc::clone(&connects);
    let thread_asks = Arc::clone(&asks);
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else { continue };
            thread_connects.fetch_add(1, Ordering::SeqCst);
            // The ask, read as the door's own wire reads it.
            let Ok((_kind, key, id, len)) = read_head(&mut stream) else {
                continue;
            };
            let mut body = vec![0u8; len];
            if read_exact(&mut stream, &mut body).is_err() {
                continue;
            }
            let Ok(a) = Ask::decode(&body) else { continue };
            thread_asks.lock().expect("the asks").push(a);
            // The ask's channel rides the same stream behind the frame as
            // an `SCM_RIGHTS` gift of one byte: the door waits for that
            // byte before it answers. A door that answered first could
            // end the connection while the asker's second write was still
            // on its way, and that write meeting a closed door is the
            // asker's crash, not the door's silence.
            let mut gift = [0u8; 1];
            let _ = stream.read(&mut gift);
            if silent {
                // The door keeps the ask: no answer comes.
                thread::sleep(Duration::from_secs(5));
                continue;
            }
            if let Some(word) = &word {
                let bytes = word.encode(key, id).expect("the word encodes");
                let _ = write_frame(&mut stream, &bytes);
            }
            if let Some(answer) = &answer {
                let bytes = answer.encode(key, id).expect("the answer encodes");
                let _ = write_frame(&mut stream, &bytes);
            }
            // `Stopped`: the answer is none and the connection ends.
            let _ = stream.shutdown(Shutdown::Both);
        }
    });
    Door {
        dir,
        connects,
        asks,
        _keep: keep,
    }
}

/// The host's environment as the laws give it: the switch and the pins.
fn vars(on: bool) -> HashMap<String, String> {
    let mut v = HashMap::new();
    v.insert(
        "TEHAS_PLUGIN".to_string(),
        if on {
            "on".to_string()
        } else {
            "off".to_string()
        },
    );
    v.insert(
        "TEHAS_PLUGINS".to_string(),
        format!("{PLUGIN}=https://law.example/guard@{COMMIT}"),
    );
    // The host's grants for the pin: the gate asks the door with these
    // words, never the manifest's own asks. A law that speaks of other
    // grants names them in its own additions.
    v.insert(grants_setting(PLUGIN), format!("{COMMIT} product"));
    v
}

/// git answering for the pinned commit as a fetched one does: the commit
/// itself, its manifest, its driver (the browser's JS) and the hook
/// entry's component the gate ask must carry. The checks of the commit
/// and of the kept ref answer with the code and the silence of objects
/// that stand; a law of the not-yet-fetched window answers both with the
/// code and the silence of a clean absence (and leaves the fetch's own
/// record away), a law of a damaged check with words or a code that is
/// neither, and a law of the kept ref lets it answer where the check of
/// the commit cannot.
fn a_fake(manifest: &str) -> Fake {
    let mut x = Fake::new();
    let driver = "export function run(ctx) { return ctx; }";
    let component = "(component)";
    x.on(&format!("cat-file -e {COMMIT}"), exited(0, "", ""));
    x.on(
        &format!("cat-file -s {COMMIT}:tehas-plugin.json"),
        ok(&manifest.len().to_string()),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        ok(manifest),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:{DRIVER}"),
        ok(&driver.len().to_string()),
    );
    x.on(&format!("cat-file blob {COMMIT}:{DRIVER}"), ok(driver));
    x.on(
        &format!("cat-file -s {COMMIT}:{ENTRY}"),
        ok(&component.len().to_string()),
    );
    x.on(&format!("cat-file blob {COMMIT}:{ENTRY}"), ok(component));
    // A gated hook whose entry is JavaScript: the gate ask of such a
    // hook is a script ask. Laws that ask with it stand no module set,
    // so only the script's own file is read.
    let hook = "export function run(ctx) { return ctx; }";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/main.js"),
        ok(&hook.len().to_string()),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/main.js"),
        ok(hook),
    );
    x
}

/// What `cat-file -s` answers for a blob: the count of its bytes. The
/// poll asks the size before it reads, so a law that lets a file be
/// read names both answers, and a law that holds the file as absent
/// refuses both.
fn size(text: &str) -> Done {
    ok(&text.len().to_string())
}

/// One more than the thirty-two MiB a gate ask may carry of code by
/// default, the cap of `TEHAS_PLUGIN_COMPONENT_MAX`.
const OVER: usize = (32 << 20) + 1;

fn start(issue: u64) -> Action {
    Action::Start(Box::new(CycleStart {
        issue,
        by: "law".to_string(),
        how: "plan".to_string(),
        at: String::new(),
        given: String::new(),
        remove: Vec::new(),
        verb: "start".to_string(),
        log: String::new(),
        text: false,
        body_sha256: String::new(),
        title_sha256: None,
        links: Vec::new(),
        last_edit: None,
        extra: StartExtra::default(),
    }))
}

/// The gate step of one poll's starts, with the host's environment and git
/// given by the law.
fn the_gate(actions: Vec<Action>, door: &Door, on: bool, x: &mut Fake) -> GateStep {
    let home = TestDir::new("gate-home");
    if on {
        served(home.path(), PLUGIN);
    }
    the_gate_in(home.path(), actions, door, on, x)
}

/// The gate step where the law gives the poll its own bound: the same
/// reading, with the law's additions to the environment and the poll's
/// own clock.
fn the_gate_clocked(
    actions: Vec<Action>,
    home: &Path,
    door: &Door,
    extra: &[(&str, &str)],
    x: &mut Fake,
    clock: &dyn Fn() -> Duration,
) -> GateStep {
    served(home, PLUGIN);
    the_gate_env(actions, home, door, true, extra, x, clock)
}

/// The gate step with the law's own additions to the host's environment:
/// the switch, the pins and the door's socket, plus what the law names.
fn the_gate_env(
    actions: Vec<Action>,
    home: &Path,
    door: &Door,
    on: bool,
    extra: &[(&str, &str)],
    x: &mut Fake,
    clock: &dyn Fn() -> Duration,
) -> GateStep {
    let d = Decision {
        actions,
        ..Default::default()
    };
    let mut v = vars(on);
    for (k, val) in extra {
        v.insert((*k).to_string(), (*val).to_string());
    }
    poll_the_gate_with(
        home,
        Some(&door_sock_path(&door.dir)),
        &d,
        1_700_000_000,
        &|k| v.get(k).cloned().unwrap_or_default(),
        x,
        clock,
    )
}

fn number(ctx: &str) -> u64 {
    serde_json::from_str::<Value>(ctx).expect("the ctx reads")["item"]["number"]
        .as_str()
        .expect("the ctx's number is text, as the run's schema holds it")
        .parse()
        .expect("the text is the issue's number")
}

/// The pins value the number-bound laws give the setting: the gated plugin
/// beside `fillers` others, one space apart as the setting gives them. The
/// fillers stand in no home and serve nothing, so they gate nothing of
/// their own.
fn pins_with_fillers(fillers: usize) -> String {
    let mut v = vec![format!("{PLUGIN}=https://law.example/guard@{COMMIT}")];
    for i in 0..fillers {
        v.push(format!("p{i}=https://law.example/p{i}@{COMMIT}"));
    }
    v.join(" ")
}

/// Every start the gate holds names one setting the poll could not read,
/// and holds it with the why that reading gave: an unreadable setting is
/// no answer that nothing stands gated or kept.
fn all_held_for(step: &GateStep, issues: &[u64], setting: &str, why: &str) {
    assert!(
        step.proceed.is_empty(),
        "an unreadable setting lets no start through"
    );
    assert!(
        step.refused.is_empty(),
        "an unreadable setting refuses nothing"
    );
    assert_eq!(
        step.held.len(),
        issues.len(),
        "every start stands held while the setting cannot be read"
    );
    for (h, issue) in step.held.iter().zip(issues) {
        assert_eq!(h.issue, *issue, "the hold names the issue");
        assert_eq!(
            h.plugin, setting,
            "the hold names the setting the gate cannot read"
        );
        assert!(
            h.text.starts_with(&format!("the gate cannot read {why}")),
            "the hold tells the why of the reading: {}",
            h.text
        );
        assert!(!h.text.contains("tehas plugin disable"), "{}", h.text);
    }
}

/// A hold for a plugin that cannot be asked names, once, the command that
/// ends it for every issue: a lift is of one alone.
fn names_the_way_out(text: &str) {
    let off = format!("tehas plugin disable {PLUGIN}");
    assert_eq!(text.matches(&off).count(), 1, "{text}");
}

/// A plugin that holds the point before a cycle starts is asked once, at
/// the door, before its start proceeds: the ask names the plugin, the
/// trigger, the item, the manifest's grants and time, and the component at
/// the pinned commit.
#[test]
fn a_cycle_start_of_a_plugin_holding_the_cycle_started_hook_asks_the_door_before_it_starts() {
    let door = a_door("gate-hook", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let step = the_gate(vec![start(40)], &door, true, &mut x);
    assert!(
        x.ran_any(&format!("cat-file blob {COMMIT}:tehas-plugin.json")),
        "the pinned commit's manifest is read"
    );
    assert_eq!(step.proceed, vec![0], "the allowed start proceeds");
    assert!(step.held.is_empty() && step.refused.is_empty());
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once before the start");
    let a = &asks[0];
    assert_eq!(a.plugin, PLUGIN, "the ask names the gated plugin");
    assert_eq!(
        a.ctx,
        json!({"trigger": "gate", "item": {"number": "40"}}).to_string(),
        "the ask says a gate ask of the item, its number text as the run's schema holds it"
    );
    assert_eq!(
        a.grants,
        vec![Grant::Product],
        "the ask carries the host's grant words for the pin, as far as the wire can carry them"
    );
    assert_eq!(
        a.timeout_ms, 30_000,
        "the manifest's seconds ride the ask as the run's milliseconds"
    );
    assert_eq!(
        a.code,
        Code::Component(COMPONENT.to_vec()),
        "the component is the pinned commit's"
    );
}

/// Part 1.2, the whole law of it: no answer, in any of its ways, starts a
/// cycle of a gated plugin — and none of them reads as a refusal.
#[test]
fn no_answer_in_any_way_starts_no_cycle_of_a_gated_plugin() {
    for no in NoAnswer::ALL {
        let (script, silent) = match no {
            NoAnswer::Down => (Script::None, false),
            NoAnswer::Crashed => (Script::Stopped, false),
            NoAnswer::Late => (Script::Silent, true),
            NoAnswer::Busy => (Script::Frame(Answer::Full), false),
            NoAnswer::Trapped => (Script::Frame(Answer::Trapped(Cause::Memory)), false),
            NoAnswer::Failed => (
                Script::Frame(Answer::Failed("the driver threw".to_string())),
                false,
            ),
            NoAnswer::Garbage => (Script::Bytes(b"not an answer"), false),
        };
        let door = a_door(&format!("gate-no-{no:?}"), script);
        // The doors that do answer answer on a thread of the test's own
        // process: the manifest's thirty seconds hold the ask open until
        // that thread speaks, on any runner. The door that answers none
        // needs no such grace — the read must give up on its own — and
        // it gives up on a script ask, whose run's time is a second and
        // its patience: the ask of a quiet door is a script ask, so the
        // compile's bound stands outside it and the wall can say the
        // read ended at the run's own time, not at the quarter of an
        // hour a component ask may wait for the door's word.
        let manifest = if silent {
            manifest_script_hooked(1)
        } else {
            manifest_timed(true, 30)
        };
        let mut x = a_fake(&manifest);
        let keep = TestDir::new(&format!("gate-no-{no:?}-home"));
        let at = Instant::now();
        let step = the_gate_clocked(
            vec![start(40)],
            keep.path(),
            &door,
            &[],
            &mut x,
            &no_elapsed,
        );
        assert!(
            !silent || at.elapsed() < Duration::from_secs(60),
            "a quiet door held the script ask past its own run time: {:?}",
            at.elapsed()
        );
        assert!(
            step.proceed.is_empty(),
            "{no:?}: the start proceeds although the door answered none"
        );
        assert!(step.refused.is_empty(), "{no:?}: no answer is no refusal");
        assert_eq!(
            step.held,
            vec![GateHold {
                action: 0,
                issue: 40,
                plugin: PLUGIN.to_string(),
                text: Gated::Unavailable(no).text(PLUGIN).expect("a held text"),
            }],
            "{no:?}: the held book says {no:?} of the plugin"
        );
        assert!(
            step.held[0]
                .text
                .starts_with(&format!("plugin {PLUGIN} unavailable: ")),
            "{no:?}: {}",
            step.held[0].text
        );
    }
}

/// The quiet door ends its component ask the same way, from the other
/// side of the two-phase path: the compile's fifteen minutes is a
/// ceiling that phase may never pass, and the ask's own remaining time
/// is the bound it actually stands under. A component ask of a door
/// that answers nothing gives up at the second the manifest gives the
/// run, is held as no answer, and starts no cycle — the poll never
/// waits a quarter of an hour on a silent socket.
#[test]
fn a_quiet_door_ends_a_component_ask_at_the_asks_own_time() {
    let door = a_door("gate-quiet-component", Script::Silent);
    let mut x = a_fake(&manifest_timed(true, 1));
    let keep = TestDir::new("gate-quiet-component-home");
    // The poll's clock, given one second short of its whole budget: the
    // ask's compile bound is what the poll has left, one second, never
    // the door's fifteen minutes.
    let almost = || Duration::from_secs(1_499);
    let at = Instant::now();
    let step = the_gate_clocked(vec![start(40)], keep.path(), &door, &[], &mut x, &almost);
    assert!(
        at.elapsed() < Duration::from_secs(60),
        "the quiet door held the component ask past its own time: {:?}",
        at.elapsed()
    );
    assert!(
        step.proceed.is_empty() && step.refused.is_empty(),
        "a silent door answered a component ask with a start or a refusal"
    );
    let no = NoAnswer::Late;
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 40,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(no).text(PLUGIN).expect("a held text"),
        }],
        "the component ask of a silent door is held as no answer"
    );
}

/// An allow lets the start through, and one issue meets the door once per
/// gated plugin per tick, however many of its starts the tick has. The
/// manifest gives the run its thirty seconds: the door of this law is a
/// thread of the test's own process, and on a runner where whole
/// processes wait for a core the answer of the last ask must be read
/// whenever its thread gets to speak, never at a patience the runner
/// outruns.
#[test]
fn a_gate_allow_lets_the_start_proceed_and_asks_once_per_issue() {
    let door = a_door("gate-once", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let step = the_gate(vec![start(40), start(40), start(41)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0, 1, 2], "every allowed start proceeds");
    assert!(step.held.is_empty() && step.refused.is_empty());
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 2, "one ask per issue, not one per action");
    let mut issues: Vec<u64> = asks.iter().map(|a| number(&a.ctx)).collect();
    issues.sort_unstable();
    assert_eq!(issues, vec![40, 41], "each issue met the door once");
}

/// The plugin's own answer refuses: the start is dropped as refused, per
/// the policy of the refusal, and the door's silence has nothing to do
/// with it.
#[test]
fn a_gate_refusal_refuses_the_start_per_policy() {
    let door = a_door("gate-refuse", Script::Bytes(REFUSE));
    let mut x = a_fake(&manifest_timed(true, 30));
    let step = the_gate(vec![start(40)], &door, true, &mut x);
    assert!(step.proceed.is_empty(), "a refused start starts nothing");
    assert!(
        step.held.is_empty(),
        "an answer that came back is not the door's absence"
    );
    assert_eq!(
        step.refused,
        vec![(0, "plugin guard refused: the disk is full".to_string())],
        "the refusal reads per its policy, with the plugin's why"
    );
}

/// A decision that ended on a retry the gate refused or held is taken again without it,
/// and only then. What the gate said of the first stands beside the second, and stops no
/// start of that one.
#[test]
fn a_stopped_retry_is_told_and_stops_no_start_of_the_next_decision() {
    let refused = |i: usize| GateStep {
        refused: vec![(i, "no".to_string())],
        skipped: vec!["other: kept off".to_string()],
        ..GateStep::default()
    };
    let held = GateStep {
        held: vec![GateHold {
            action: 0,
            issue: 40,
            plugin: PLUGIN.to_string(),
            text: "no answer".to_string(),
        }],
        ..GateStep::default()
    };
    let ended_on = |n: Option<u64>| Decision {
        actions: vec![start(40)],
        ends_on: n,
        ..Default::default()
    };
    for stops in [&refused(0), &held] {
        assert_eq!(stops.stopped_retry(&ended_on(Some(40))), Some(40));
        assert_eq!(stops.stopped_retry(&ended_on(None)), None);
    }
    let through = GateStep::default();
    assert_eq!(through.stopped_retry(&ended_on(Some(40))), None);
    let nothing = Decision {
        ends_on: Some(40),
        ..Default::default()
    };
    assert_eq!(refused(0).stopped_retry(&nothing), None);

    let both = refused(1).behind(refused(0)).behind(held);
    assert!(both.keeps(0) && !both.keeps(1));
    let told = [
        "held: no answer",
        "refused: no",
        "refused: no",
        "skipped: other: kept off",
    ];
    assert_eq!(said(&both), told);
}

/// The harm: a person's lift is spent for a start that the gate let go without it. What a
/// stopped decision had of lifts is none of the next one's, which has its own.
#[test]
fn a_stopped_retry_leaves_its_lift_to_no_start_of_the_next_decision() {
    let stopped = || GateStep {
        refused: vec![(0, "no".to_string())],
        lifted: vec![40],
        ..GateStep::default()
    };
    let next = |lifted: &[u64]| GateStep {
        proceed: vec![0],
        lifted: lifted.to_vec(),
        ..GateStep::default()
    };
    for own in [&[][..], &[41]] {
        let step = next(own).behind(stopped());
        assert!(step.keeps(0), "{own:?}");
        assert_eq!(step.lifted, own);
    }
}

/// The switch off is the gate away entirely: no manifest is read of any
/// pin, the door is connected no once, and every start stands where it
/// stood before the gate.
#[test]
fn the_switch_off_reads_no_manifest_and_connects_the_door_no_once() {
    let door = a_door("gate-off", Script::Bytes(REFUSE));
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate(vec![start(40)], &door, false, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "off, the start is not the gate's to hold"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert!(
        !x.ran_any("cat-file"),
        "off, no manifest of any pin is read: {:?}",
        x.ran
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "off, the door is connected no once"
    );
    assert!(door.asks.lock().expect("the asks").is_empty());
}

/// A pin whose manifest holds no hook at the point never meets the door:
/// its manifest is read, and nothing else is.
#[test]
fn a_pin_without_the_cycle_started_hook_never_meets_the_door() {
    let door = a_door("gate-nopoint", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(false));
    let step = the_gate(vec![start(40)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "a plugin without the point gates nothing"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert!(
        x.ran_any(&format!("cat-file blob {COMMIT}:tehas-plugin.json")),
        "the manifest is read: {:?}",
        x.ran
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{DRIVER}")),
        "an ungated pin never has its component read: {:?}",
        x.ran
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a pin without the point never connects the door"
    );
    assert!(door.asks.lock().expect("the asks").is_empty());
}

/// The held start enters the report's held book, where the parked holds
/// stand: its why is the gate's, its text the plugin's unavailability, and
/// its clear the person's lift word. And the kept book beside the gate
/// code keeps what the poll held, once, across ticks.
#[test]
fn the_poll_writes_a_gate_hold_into_the_held_book_of_the_report() {
    let door = a_door("gate-report", Script::None);
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("gate-report");
    served(home.path(), PLUGIN);
    let mut d = Decision {
        actions: vec![start(40)],
        report: Some(Report::default()),
        ..Default::default()
    };
    let v = vars(true);
    let step = poll_the_gate_with(
        home.path(),
        Some(&door_sock_path(&door.dir)),
        &d,
        1_700_000_000,
        &|k| v.get(k).cloned().unwrap_or_default(),
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.held.len(), 1, "the door is down: the start is held");
    book_report(&mut d, &step);
    let report = d.report.as_ref().expect("the poll's report");
    assert_eq!(
        report.held,
        vec![ReportHeld {
            issue: 40,
            why: HELD_GATE,
            text: format!("plugin {PLUGIN} unavailable: {}", NoAnswer::Down.reason()),
            clear: "`tehas phase lift 40`".to_string(),
        }],
        "the held book of the report names the gate's hold"
    );
    // The kept book beside the gate code keeps it too, and keeps it once.
    keep(home.path(), &step);
    let (held, entries) = gate::read_book_file(home.path());
    assert_eq!(held.issues(), &[40], "the kept book holds the issue");
    assert_eq!(entries.len(), 1, "one entry for one issue");
    assert_eq!(entries[0].plugin, PLUGIN);
    keep(home.path(), &step);
    let (again, entries) = gate::read_book_file(home.path());
    assert_eq!(
        again.issues(),
        &[40],
        "a tick that holds it again books nothing new"
    );
    assert_eq!(entries.len(), 1, "and no second entry");
}

/// The gate step of one poll's starts in a given home: the same reading of
/// the host's environment and git, with the kept book of the law standing
/// in that home.
fn the_gate_in(home: &Path, actions: Vec<Action>, door: &Door, on: bool, x: &mut Fake) -> GateStep {
    if on {
        served(home, PLUGIN);
    }
    the_gate_env(actions, home, door, on, &[], x, &no_elapsed)
}

/// The person's lift always works, with the operator down or not (part
/// 1.2): a lifted issue is not asked of the door again, its start
/// proceeds while the door stays down, and nothing books it anew that
/// tick.
#[test]
fn the_persons_lift_lets_the_start_proceed_with_the_door_down() {
    let home = TestDir::new("gate-lift-proceed");
    let (mut held, mut entries) = gate::read_book_file(home.path());
    gate::keep(
        &mut held,
        &mut entries,
        7,
        PLUGIN,
        "plugin guard unavailable: the plugin operator is not running",
    );
    assert!(
        gate::lift(&mut entries, 7),
        "the lift marks the standing hold"
    );
    gate::write_book(home.path(), &entries).expect("the book is written");
    let door = a_door("lift-down", Script::None);
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_in(home.path(), vec![start(7)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "the lift carries the start");
    assert!(step.held.is_empty(), "a lifted issue holds nothing");
    assert!(step.refused.is_empty());
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "the lift spares the door the ask altogether"
    );
    let (_, entries) = gate::read_book_file(home.path());
    assert_eq!(step.lifted, vec![7], "the start goes by on the lift");
    assert!(
        entries.iter().any(|e| e.issue == 7 && e.lifted),
        "the gate spends no lift: the start does, once it has the issue"
    );
}

/// The lift carries every tick's start until one has claimed the issue and
/// spent it: the next tick with the door still down asks again, and no
/// answer books the hold anew.
#[test]
fn a_lift_carries_the_start_once_and_the_next_tick_holds_again() {
    let home = TestDir::new("gate-lift-spent");
    let (mut held, mut entries) = gate::read_book_file(home.path());
    gate::keep(
        &mut held,
        &mut entries,
        7,
        PLUGIN,
        "plugin guard unavailable: the plugin operator is not running",
    );
    assert!(gate::lift(&mut entries, 7));
    gate::write_book(home.path(), &entries).expect("the book is written");
    let door = a_door("lift-next", Script::None);
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_in(home.path(), vec![start(7)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "the lift carries the first start");
    keep(home.path(), &step);
    let step = the_gate_in(home.path(), vec![start(7)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "and the next, for that one stopped");
    keep(home.path(), &step);
    spend(home.path(), 7).expect("the book is written");
    let (_, entries) = gate::read_book_file(home.path());
    assert!(
        entries.iter().all(|e| e.issue != 7),
        "the lift that carried its start is spent"
    );
    let step = the_gate_in(home.path(), vec![start(7)], &door, true, &mut x);
    assert_eq!(step.held.len(), 1, "the next tick holds again on no answer");
    assert_eq!(step.held[0].issue, 7, "and names the same issue");
    keep(home.path(), &step);
    let (held, entries) = gate::read_book_file(home.path());
    assert_eq!(held.issues(), &[7], "and books it for the health step");
    assert_eq!(entries.len(), 1, "once, as ever");
}

/// What the poll cannot read of the pinned commit is no answer that
/// nothing stands gated: an enabled pinned plugin whose manifest the poll
/// cannot read at a commit this host has fetched holds its starts, named
/// for the plugin and the why, until the manifest can be read again. It
/// is never read as an allow by the gate, the door is asked nothing, and
/// nothing of the plugin's code reaches anywhere.
#[test]
fn an_unreadable_manifest_at_a_fetched_pin_holds_the_start_and_never_reads_as_allow() {
    let door = a_door("manifest-blind", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    // The commit stands fetched: its manifest alone cannot be read.
    x.on(
        &format!("cat-file -s {COMMIT}:tehas-plugin.json"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        fails("fatal: not a valid object name"),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "an unreadable manifest lets no start through"
    );
    assert!(
        step.refused.is_empty(),
        "nothing was answered, so nothing was refused"
    );
    assert_eq!(step.held.len(), 1, "the unreadable manifest holds");
    assert_eq!(step.held[0].issue, 7, "the hold names the issue");
    assert_eq!(
        step.held[0].plugin, PLUGIN,
        "the hold names the plugin behind the read that failed"
    );
    assert!(
        step.held[0]
            .text
            .starts_with("the gate cannot read plugin guard"),
        "the hold says what the poll cannot read: {}",
        step.held[0].text
    );
    assert!(
        step.skipped.is_empty(),
        "a hold at a fetched pin is no skip: {:?}",
        step.skipped
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a manifest the poll cannot read asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{ENTRY}")),
        "the unreadable plugin's code is read nowhere: {:?}",
        x.ran
    );
}

/// The same hold when the manifest reads as bytes but is no manifest: the
/// reader's own refusals ride in the hold's text, and the door still
/// stands unasked.
#[test]
fn a_manifest_that_will_not_parse_holds_the_start_in_the_readers_words() {
    let door = a_door("manifest-unreadable", Script::Bytes(ALLOW));
    let mut x = a_fake("not a manifest at all");
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a manifest that will not parse lets no start through"
    );
    assert_eq!(step.held.len(), 1, "the unreadable manifest holds");
    assert!(
        step.held[0]
            .text
            .starts_with("the gate cannot read plugin guard"),
        "the hold carries the reader's refusals: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The one exception the rule allows: `tehas update` writes the
/// enablement record before it fetches, so a pin whose commit this host
/// has not fetched yet gates nothing and holds nothing: the plugin is
/// skipped, and the skip says its line in the poll's words.
#[test]
fn a_pin_the_host_has_not_fetched_yet_is_skipped_with_a_line_and_holds_nothing() {
    let door = a_door("pin-unfetched", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    // Nothing of the pin is in the repository yet: neither the commit nor
    // any file of it reads, the fetch wrote no record, and both checks
    // of the repository answer clean and silent that they hold no such
    // object or ref.
    x.on(&format!("cat-file -e {COMMIT}"), exited(1, "", ""));
    x.on(
        &format!("rev-parse --verify --quiet {}", fetch::keep_ref(COMMIT)),
        exited(1, "", ""),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:tehas-plugin.json"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        fails("fatal: not a valid object name"),
    );
    let home = TestDir::new("pin-unfetched");
    served(home.path(), PLUGIN);
    fs::remove_file(home.path().join("plugins").join(PLUGIN).join("state.json"))
        .expect("the update wrote no record yet");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "the window the update itself opens holds no start"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: its pinned commit is not fetched here")],
        "the skip says so, in the poll's words"
    );
    assert!(
        said(&step).contains(&format!(
            "skipped: {PLUGIN}: its pinned commit is not fetched here"
        )),
        "the poll's log carries the skip: {:?}",
        said(&step)
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "an unfetched pin asks the door nothing"
    );
}

/// The not-yet-fetched exception covers every unreadable readiness of the
/// pin, not the manifest alone: grants for another commit at a pin this
/// host has not fetched skip, they do not hold.
#[test]
fn readiness_that_cannot_be_read_at_an_unfetched_pin_skips_rather_than_holds() {
    let door = a_door("unfetched-grants", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    // Clean and silent answers of absence, as the repository itself
    // gives them, and no record of a fetch at all.
    x.on(&format!("cat-file -e {COMMIT}"), exited(1, "", ""));
    x.on(
        &format!("rev-parse --verify --quiet {}", fetch::keep_ref(COMMIT)),
        exited(1, "", ""),
    );
    let other = "0000000000000000000000000000000000000000";
    let home = TestDir::new("unfetched-grants-home");
    served(home.path(), PLUGIN);
    fs::remove_file(home.path().join("plugins").join(PLUGIN).join("state.json"))
        .expect("the update wrote no record yet");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{other} product");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[(gs.as_str(), gv.as_str())],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "a pin not fetched yet is the update's own window, whatever else cannot be read"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: its pinned commit is not fetched here")],
        "and the skip says its line"
    );
}

/// A hold answers nothing of the skips the loop already made: when a
/// later pin forces every start to hold, the skip lines already collected
/// for the earlier pins ride the hold and keep their lines in the poll's
/// log. No skip the poll made loses its line to a hold that came after.
#[test]
fn a_hold_after_earlier_skips_carries_their_lines_too() {
    let door = a_door("skips-ride-the-hold", Script::Bytes(ALLOW));
    let home = TestDir::new("skips-ride-home");
    served(home.path(), PLUGIN);
    let mut x = a_fake(&manifest_timed(true, 30));
    // The kept plugin is skipped by name before any read; the served
    // plugin's manifest then cannot be read at its fetched commit, and
    // the whole decision holds on it.
    x.on(
        &format!("cat-file -s {COMMIT}:tehas-plugin.json"),
        fails("fatal: cannot chdir to 'repo.git': No such file or directory"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        fails("fatal: cannot chdir to 'repo.git': No such file or directory"),
    );
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[
            (
                "TEHAS_PLUGINS",
                "alpha=https://law.example/alpha@0123456789abcdef0123456789abcdef01234567 guard=https://law.example/guard@0123456789abcdef0123456789abcdef01234567",
            ),
            ("TEHAS_PLUGINS_OFF", "alpha"),
        ],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "the unreadable pin lets nothing through"
    );
    assert_eq!(step.held.len(), 1, "and holds the start");
    assert_eq!(
        step.held[0].plugin, PLUGIN,
        "named for the unreadable plugin"
    );
    assert_eq!(
        step.skipped,
        vec!["alpha: kept off on TEHAS_PLUGINS_OFF".to_string()],
        "the skip the poll already made keeps its line through the hold: {:?}",
        step.skipped
    );
    assert!(
        said(&step).contains(&"skipped: alpha: kept off on TEHAS_PLUGINS_OFF".to_string()),
        "and the line rides the poll's log: {:?}",
        said(&step)
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a holding poll asks the door nothing"
    );
}

/// The not-yet-fetched window rests on one answer only: the repository
/// itself, clean, naming the object it does not have. When the check
/// itself cannot be made: git could not run, or could not read the
/// repository: no window opens. The start holds, and the hold says the
/// check's own reason, never a skip.
#[test]
fn a_fetched_check_that_cannot_be_made_holds_with_its_reason_and_never_skips() {
    let door = a_door("probe-blind", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    // Neither read lands: the manifest is unreadable, and the very check
    // of the pin fails for a reason that is not the clean absence of the
    // object: the repository itself cannot be read. The fetch's record
    // only refuses at the pin, so the window stands or falls on the
    // check of the repository alone, and a check that cannot answer
    // opens none.
    x.on(
        &format!("cat-file -s {COMMIT}:tehas-plugin.json"),
        fails("fatal: cannot chdir to 'repo.git': No such file or directory"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        fails("fatal: cannot chdir to 'repo.git': No such file or directory"),
    );
    x.on(
        &format!("cat-file -e {COMMIT}"),
        exited(
            128,
            "",
            "fatal: cannot chdir to 'repo.git': No such file or directory",
        ),
    );
    let home = TestDir::new("probe-blind");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::refused(COMMIT, "the fetch of the pinned commit failed").json(),
    )
    .expect("the refused record stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "a check that cannot be made opens no window"
    );
    assert!(
        step.refused.is_empty() && step.skipped.is_empty(),
        "a check that failed is no answer that the commit is absent: {:?}",
        step.skipped
    );
    assert_eq!(step.held.len(), 1, "the unreadable pin holds");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert!(
        step.held[0].text.contains("could not be made")
            && step.held[0]
                .text
                .contains("No such file or directory (rest hidden)"),
        "the hold says the check's own reason: {}",
        step.held[0].text
    );
    assert!(
        x.ran_any(&format!("cat-file -e {COMMIT}")),
        "and the check was indeed made once, and failed"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a blind check asks the door nothing"
    );
    names_the_way_out(&step.held[0].text);
}

/// The state file of the fetch is one of the two reads every other run of
/// the plugin's code requires: a plugin whose `state.json` is no state at
/// all holds its starts, with the update named, and asks the door nothing.
#[test]
fn a_state_that_is_no_state_holds_the_start_and_names_the_update() {
    let door = a_door("state-no-state", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-no-state");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        "not a state at all",
    )
    .expect("the unreadable state stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(step.proceed.is_empty(), "no state is no allow");
    assert_eq!(step.held.len(), 1, "the unreadable state holds");
    assert!(
        step.held[0]
            .text
            .contains("its state.json is no state: run tehas update"),
        "the hold says what to do: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The state must speak of the pin's own commit: a plugin whose state is
/// of another commit is not ready at this pin, holds, and is told to run
/// the update.
#[test]
fn a_state_of_another_commit_holds_the_start_and_names_the_update() {
    let door = a_door("state-other", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-other");
    served(home.path(), PLUGIN);
    let other = "0000000000000000000000000000000000000000";
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::new(Word::Ready, other).json(),
    )
    .expect("the stale state stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "a state of another commit is no allow"
    );
    assert_eq!(step.held.len(), 1, "the stale state holds");
    assert!(
        step.held[0]
            .text
            .contains("its state is of another commit: run tehas update"),
        "the hold says what to do: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// Ready means ready: a plugin still unbuilt at its pin holds its starts
/// with the word the state carries, and the door hears nothing.
#[test]
fn a_plugin_unbuilt_at_its_pin_holds_the_start() {
    let door = a_door("state-unbuilt", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-unbuilt");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::new(Word::Unbuilt, COMMIT).json(),
    )
    .expect("the unbuilt state stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(step.proceed.is_empty(), "unbuilt at the pin is no allow");
    assert_eq!(step.held.len(), 1, "the unbuilt state holds");
    assert!(
        step.held[0].text.contains("it is unbuilt"),
        "the hold carries the word of the state: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    names_the_way_out(&step.held[0].text);
}

/// A refused plugin says so at the pin: the hold carries the refusal the
/// state recorded, and no start of it goes.
#[test]
fn a_refused_plugin_names_its_refusal_in_the_hold() {
    // The hold masks the refusal it carries.
    let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
    let door = a_door("state-refused", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-refused");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        // As a tehas that masked no refusal left it.
        State::refused(COMMIT, "vetting refused the dist with WORD")
            .json()
            .replace("WORD", &token),
    )
    .expect("the refused state stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(step.proceed.is_empty(), "refused at the pin is no allow");
    assert_eq!(step.held.len(), 1, "the refused state holds");
    assert!(
        !step.held[0].text.contains(&token[4..20]),
        "{}",
        step.held[0].text
    );
    assert!(
        step.held[0]
            .text
            .contains("it is refused: ***; to end this hold"),
        "the hold says that it is refused: {}",
        step.held[0].text
    );
    names_the_way_out(&step.held[0].text);
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The refusal can hold a text of the plugin, and a hold is read by a person.
#[test]
fn a_refusal_that_hides_a_character_is_held_by_its_code() {
    let door = a_door("state-refused-unseen", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-refused-unseen");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::refused(COMMIT, "reach: a\u{1b}[2K\u{202e}b").json(),
    )
    .expect("the refused state stands");
    let starts = vec![start(7)];
    let step = the_gate_env(starts, home.path(), &door, true, &[], &mut x, &no_elapsed);
    let text = &step.held[0].text;
    assert!(
        text.contains(r"it is refused: reach: a\u{1b}[2K\u{202e}b"),
        "{text}"
    );
    // A manifest that the poll itself refuses.
    let reach = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "guard", "label": "Guard", "asks": [], "kind": "adapter", "adapter": {"reach": {"roots": [{"origin": "a\u001b[2K\u202eb", "path": "/v9/a", "barred": []}], "exact": [], "persisted": {"origin": "depot", "path": "/v9/ask"}, "search": {"scope": "shed", "plain": ["is"], "dated": ["closed"], "refused": ["org"], "key": "q"}, "answers": {"data": "note", "roots": {"note": "own"}, "identity": {"at": ["at"], "number": "no", "name": "who"}, "references": [], "accounts": [], "account_keys": [], "self_keys": [], "stub_keys": [], "bare_keys": [], "connection": [], "items": "nodes", "linked": []}}}}"#;
    let mut x = a_fake(reach);
    let starts = vec![start(7)];
    let step = the_gate_env(starts, home.path(), &door, true, &[], &mut x, &no_elapsed);
    let text = &step.held[0].text;
    assert!(
        text.contains(r"names no origin: a\u{1b}[2K\u{202e}b"),
        "{text}"
    );
}

/// The refusal of a plugin with a start hook has the command itself: the
/// hold does not say it twice.
#[test]
fn a_refusal_that_names_the_way_out_is_held_with_it_once() {
    let door = a_door("state-refused-hook", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-refused-hook");
    served(home.path(), PLUGIN);
    let why = format!("until it is turned off: tehas plugin disable {PLUGIN}");
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::refused(COMMIT, why).json(),
    )
    .expect("the refused state stands");
    let starts = vec![start(7)];
    let step = the_gate_env(starts, home.path(), &door, true, &[], &mut x, &no_elapsed);
    assert_eq!(step.held.len(), 1);
    names_the_way_out(&step.held[0].text);
}

/// The host's grants for the pin are the second of the two reads: grants
/// written for another commit grant nothing, hold every start, and are
/// never read as an answer that nothing stands gated.
#[test]
fn grants_for_another_commit_hold_the_start() {
    let door = a_door("grants-other", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let other = "0000000000000000000000000000000000000000";
    let home = TestDir::new("grants-other");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{other} product");
    let step = the_gate_clocked(
        vec![start(7)],
        home.path(),
        &door,
        &[(gs.as_str(), gv.as_str())],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "grants of another commit allow nothing"
    );
    assert_eq!(step.held.len(), 1, "the mismatching grants hold");
    assert!(
        step.held[0].text.contains("the grants are not for the pin"),
        "the hold says why: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// And grants the host cannot read hold too: an unreadable grants setting
/// is no answer that the plugin may run ungated, whatever the manifest
/// and the state say.
#[test]
fn grants_the_host_cannot_read_hold_the_start() {
    let door = a_door("grants-unreadable", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("grants-unreadable");
    let gs = grants_setting(PLUGIN);
    let step = the_gate_clocked(
        vec![start(7)],
        home.path(),
        &door,
        &[(gs.as_str(), "no commit, no grants")],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "grants the host cannot read allow nothing"
    );
    assert_eq!(step.held.len(), 1, "the unreadable grants hold");
    assert!(
        step.held[0]
            .text
            .starts_with("the gate cannot read plugin guard"),
        "the hold names the plugin and the reading's why: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// A plugin pinned at a version runs the commit its grants line names, so
/// it is asked at that commit as a commit pin is. With no commit granted,
/// or a grants line that does not read, one that ran here holds, and one
/// this host never made anything of is passed over with its cure.
#[test]
fn a_version_is_asked_at_its_granted_commit_and_holds_without_one() {
    let at = format!("{PLUGIN}=https://law.example/guard@v1.2.0");
    let gs = grants_setting(PLUGIN);
    let door = a_door("version-granted", Script::Bytes(ALLOW));
    let home = TestDir::new("version-granted");
    let mut x = a_fake(&manifest_timed(true, 30));
    let step = the_gate_clocked(
        vec![start(7)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS", &at)],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.proceed, vec![0]);
    assert_eq!(door.connects.load(Ordering::SeqCst), 1, "it is asked");
    let cure = format!("v1.2.0 is not granted yet: run tehas plugin review {PLUGIN}");
    for line in ["", "no commit, no grants"] {
        let settings = [("TEHAS_PLUGINS", at.as_str()), (gs.as_str(), line)];
        let door = a_door("version-ungranted", Script::Bytes(ALLOW));
        let home = TestDir::new("version-ungranted");
        served(home.path(), PLUGIN);
        let ask = |x: &mut Fake| {
            let starts = vec![start(7)];
            the_gate_env(starts, home.path(), &door, true, &settings, x, &no_elapsed)
        };
        let step = ask(&mut x);
        assert!(step.proceed.is_empty(), "{line:?}");
        let text = &step.held[0].text;
        assert!(text.contains(&cure), "{text}");
        names_the_way_out(text);
        fs::remove_file(home.path().join("plugins").join(PLUGIN).join("state.json"))
            .expect("nothing of it was made here");
        let step = ask(&mut x);
        assert_eq!(step.proceed, vec![0], "{line:?}");
        assert_eq!(step.skipped, vec![format!("{PLUGIN}: {cure}")]);
        assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    }
}

/// A version its tag refused before the fetch leaves its commit unfetched
/// until a person acts: where the plugin was here before that holds, with
/// the refusal, and a new plugin is passed over as an unfetched pin is.
#[test]
fn a_version_refused_before_its_fetch_holds_where_the_plugin_was_here() {
    let at = format!("{PLUGIN}=https://law.example/guard@v1.3.0");
    let mut x = a_fake(&manifest_timed(true, 30));
    x.on(&format!("cat-file -e {COMMIT}"), exited(1, "", ""));
    x.on(
        &format!("rev-parse --verify --quiet {}", fetch::keep_ref(COMMIT)),
        exited(1, "", ""),
    );
    for read in ["-s", "blob"] {
        x.on(
            &format!("cat-file {read} {COMMIT}:tehas-plugin.json"),
            fails("fatal: not a valid object name"),
        );
    }
    for was_here in [true, false] {
        let door = a_door("version-refused", Script::Bytes(ALLOW));
        let home = TestDir::new("version-refused");
        served(home.path(), PLUGIN);
        let dir = home.path().join("plugins").join(PLUGIN);
        let refused = State::refused(COMMIT, "the tag v1.3.0 is at another commit");
        fs::write(dir.join("state.json"), refused.json()).expect("the refusal stands");
        if !was_here {
            fs::remove_dir(dir.join("repo.git")).expect("nothing was fetched");
        }
        let step = the_gate_env(
            vec![start(7)],
            home.path(),
            &door,
            true,
            &[("TEHAS_PLUGINS", &at)],
            &mut x,
            &no_elapsed,
        );
        assert_eq!(step.proceed.is_empty(), was_here);
        if was_here {
            let text = &step.held[0].text;
            assert!(
                text.contains("the tag v1.3.0 is at another commit"),
                "{text}"
            );
            names_the_way_out(text);
        }
        assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    }
}

/// A lift carries a start only while the kept book can be written: the
/// start that goes by with the door never asked stands on the lift alone,
/// so a lift that could not be spent behind it is no lift. Its
/// start falls through to the door as if never lifted, a silent door holds
/// it, and the standing lift stays in the book for a later tick whose book
/// can be written.
#[test]
fn a_lift_whose_spend_cannot_be_written_holds_the_start() {
    let home = TestDir::new("gate-lift-unwritable");
    let (mut held, mut entries) = gate::read_book_file(home.path());
    gate::keep(
        &mut held,
        &mut entries,
        7,
        PLUGIN,
        "plugin guard unavailable: the plugin operator is not running",
    );
    assert!(gate::lift(&mut entries, 7), "the lift marks the hold");
    gate::write_book(home.path(), &entries).expect("the book stands while the place is free");
    // The kept place refuses every write: the spend cannot be persisted.
    // The place is named through the home itself, as the book names it.
    let kept = Home::new(home.path()).state_dir();
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o500))
        .expect("the kept place is sealed");
    let door = a_door("lift-unwritable", Script::Silent);
    let mut x = a_fake(&manifest_timed(true, 30));
    let step = the_gate_in(home.path(), vec![start(7)], &door, true, &mut x);
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o700))
        .expect("the kept place opens again");
    assert!(
        step.proceed.is_empty(),
        "a lift whose spend could not be written carries no start"
    );
    assert_eq!(step.held.len(), 1, "the unrecordable lift holds the start");
    assert_eq!(step.held[0].issue, 7, "and names the issue");
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        1,
        "the fallen-through start is asked of the door, as an unlifted one is"
    );
    let (_, entries) = gate::read_book_file(home.path());
    assert!(
        entries.iter().any(|e| e.issue == 7 && e.lifted),
        "the lift stands on for a freer tick"
    );
}

/// The gate ask carries the hook's own component: the file the hook at the
/// point names by its entry, read at the pinned commit. The manifest's
/// driver names what the browser runs, and the door drives only what the
/// ask hands it, so the driver is neither the ask's component nor even read
/// when a gate ask goes out.
#[test]
fn the_gate_ask_carries_the_hooks_entry_and_never_the_drivers_js() {
    let door = a_door("gate-entry", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let step = the_gate(vec![start(40)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "the allowed start proceeds");
    assert!(
        x.ran_any(&format!("cat-file blob {COMMIT}:{ENTRY}")),
        "the hook's entry is read at the pinned commit: {:?}",
        x.ran
    );
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert_eq!(
        asks[0].code,
        Code::Component(COMPONENT.to_vec()),
        "the ask carries the hook entry's bytes as its component"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{DRIVER}")),
        "the manifest's browser driver is not even read for a gate ask: {:?}",
        x.ran
    );
}

/// A gated plugin whose hook entry the pinned commit does not answer for
/// cannot answer the gate: no answer, of the failed kind, holds the start.
/// The door is connected no once, and the browser's driver is no
/// substitute — it is never read, let alone sent.
#[test]
fn a_gate_plugin_whose_entry_is_unreadable_is_held_and_nothing_else_is_sent() {
    let door = a_door("gate-entry-missing", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    x.on(
        &format!("cat-file -s {COMMIT}:{ENTRY}"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{ENTRY}"),
        fails("fatal: not a valid object name"),
    );
    let step = the_gate(vec![start(40)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a gate plugin with no hook code to ask with starts nothing"
    );
    assert!(step.refused.is_empty(), "no answer came to refuse anything");
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 40,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(NoAnswer::Failed)
                .text(PLUGIN)
                .expect("a held text"),
        }],
        "the unreadable entry holds as the failed no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "with no component to ask with, the door is connected no once"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{DRIVER}")),
        "the browser's driver is no substitute and is never read: {:?}",
        x.ran
    );
}

/// Pins the gate cannot read are no answer that nothing stands gated: the
/// load's own reading refuses the value, and every start the poll would
/// apply stands held, named for the pins and the why, until they can be
/// read again.
#[test]
fn pins_the_gate_cannot_read_hold_every_start_rather_than_gating_nothing() {
    let door = a_door("pins-unreadable", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("pins-unreadable");
    let step = the_gate_clocked(
        vec![start(40), start(41)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS", "guard=nonsense")],
        &mut x,
        &no_elapsed,
    );
    all_held_for(
        &step,
        &[40, 41],
        "TEHAS_PLUGINS",
        "the pins of TEHAS_PLUGINS:",
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "pins the poll cannot read ask the door nothing"
    );
    assert!(
        !x.ran_any("cat-file"),
        "while the pins cannot be read no manifest is read at all: {:?}",
        x.ran
    );
}

/// The number bound is the instance's own, read the way the plugins' load
/// reads it: one over the default the whole value refuses, and every start
/// stands held rather than the pins silently gating nothing.
#[test]
fn pins_one_over_the_default_bound_hold_every_start() {
    let door = a_door("pins-over", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("pins-over");
    let over = pins_with_fillers(MAX_DEFAULT);
    let step = the_gate_clocked(
        vec![start(40)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS", over.as_str())],
        &mut x,
        &no_elapsed,
    );
    all_held_for(
        &step,
        &[40],
        "TEHAS_PLUGINS",
        &format!("the pins of TEHAS_PLUGINS: at most {MAX_DEFAULT} plugins"),
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    assert!(
        !x.ran_any("cat-file"),
        "a value over the bound reads no manifest: {:?}",
        x.ran
    );
}

/// The instance may name its own bound: the same pins the default refuses
/// load at the bound the setting gives, and the served plugin gated among
/// them is asked of the door like any other.
#[test]
fn pins_over_the_default_load_at_the_bound_the_instance_names_and_are_asked() {
    let door = a_door("pins-max", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("pins-max");
    let bound = (MAX_DEFAULT + 1).to_string();
    let over = pins_with_fillers(MAX_DEFAULT);
    let step = the_gate_clocked(
        vec![start(40)],
        home.path(),
        &door,
        &[
            ("TEHAS_PLUGINS", over.as_str()),
            ("TEHAS_PLUGINS_MAX", bound.as_str()),
        ],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "at the instance's own bound the pins load and the allowed start proceeds"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        1,
        "the gated plugin among them is asked like any other"
    );
}

/// A plugin the host keeps on the off list serves nothing: its hook gates
/// nothing, its manifest and code are read nowhere, and the door is asked
/// nothing of it — even with the instance's own record of it standing on.
#[test]
fn a_plugin_on_the_off_list_gates_nothing_and_its_code_is_never_sent() {
    let door = a_door("off-list", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("off-list");
    let step = the_gate_clocked(
        vec![start(40)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS_OFF", PLUGIN)],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "an off plugin is not the gate's to hold"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "an off plugin asks the door nothing"
    );
    assert!(
        !x.ran_any("cat-file"),
        "the off plugin's manifest and code are read nowhere: {:?}",
        x.ran
    );
}

/// The off list holds only the names it gives: another plugin standing off
/// leaves the gated plugin gated, asked at the door as ever.
#[test]
fn an_off_list_naming_another_plugin_leaves_the_gated_plugin_gated() {
    let door = a_door("off-other", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("off-other");
    let step = the_gate_clocked(
        vec![start(40)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS_OFF", "warden")],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.proceed, vec![0], "the allowed start proceeds");
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        1,
        "the gated plugin is asked although another stands off"
    );
}

/// An off list the gate cannot read is no answer that nothing stands off:
/// what cannot be read as kept is kept by holding every start, never by
/// sending code the host may well have kept.
#[test]
fn an_off_list_the_gate_cannot_read_holds_every_start() {
    let door = a_door("off-unreadable", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("off-unreadable");
    let step = the_gate_clocked(
        vec![start(40), start(41)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS_OFF", "Guard!")],
        &mut x,
        &no_elapsed,
    );
    all_held_for(
        &step,
        &[40, 41],
        "TEHAS_PLUGINS_OFF",
        "the off list of TEHAS_PLUGINS_OFF:",
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    assert!(
        !x.ran_any("cat-file"),
        "while the off list cannot be read nothing is sent: {:?}",
        x.ran
    );
}

/// Served is the instance's own record: a pin with no enablement record
/// serves nothing, its hook runs nowhere, and the gate holds no start for
/// the want of an answer it would never ask. Its manifest is not even read.
#[test]
fn a_plugin_with_no_enablement_record_gates_nothing_and_is_never_read() {
    let door = a_door("no-record", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("no-record");
    let step = the_gate_env(
        vec![start(40)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "an unserved plugin is not the gate's"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "an unserved plugin asks the door nothing"
    );
    assert!(
        !x.ran_any("cat-file"),
        "an unserved plugin's manifest is not even read: {:?}",
        x.ran
    );
}

/// The record of off is as good as none for the gate: the plugin's files
/// may stand in its home, but what is recorded off serves nothing, gates
/// nothing, and reaches the door nowhere.
#[test]
fn a_plugin_recorded_off_gates_nothing_and_its_code_is_never_sent() {
    let door = a_door("record-off", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("record-off");
    let dir = home.path().join("plugins").join(PLUGIN);
    fs::create_dir_all(&dir).expect("the plugin's place");
    fs::write(
        dir.join("enablement.json"),
        Enablement::off("the host keeps it").json(),
    )
    .expect("the record of off stands");
    let step = the_gate_env(
        vec![start(40)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.proceed, vec![0], "an off record gates nothing");
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    assert!(
        !x.ran_any("cat-file"),
        "the off plugin's manifest and code are read nowhere: {:?}",
        x.ran
    );
}

/// The poll's own bound covers the whole step, the reading of the pins
/// first of all: a tick that arrives with its bound already spent reads
/// no pin, asks nothing of the door, and holds every start of the tick.
/// Nothing is let through on a reading the poll did not finish.
#[test]
fn past_the_polls_own_bound_the_unasked_hold_and_the_door_is_never_met() {
    let door = a_door("budget-over", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("budget-over");
    let step = the_gate_clocked(
        vec![start(40), start(41)],
        home.path(),
        &door,
        &[],
        &mut x,
        &|| Duration::from_secs(2_000),
    );
    assert!(
        step.proceed.is_empty(),
        "past the bound no ask went, so no start goes"
    );
    assert!(step.refused.is_empty());
    assert_eq!(step.held.len(), 2, "every start stands held");
    for h in &step.held {
        assert_eq!(
            h.text,
            "the gate cannot read the bound of the poll's own tick: \
             the tick spent its bound while the gated plugins were read",
            "the bound spent before the pins were read holds with the bound named"
        );
    }
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "an ask the bound forestalled never meets the door"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:tehas-plugin.json")),
        "a tick already past its bound reads no pin at all: {:?}",
        x.ran
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{ENTRY}")),
        "past the bound the component is not even read: {:?}",
        x.ran
    );
}

/// The bound spends as the asks run, not before them: the ask that still
/// had its time went and let its start, and the ask the bound ran out on
/// midway holds — one door, two fates.
#[test]
fn the_bound_running_out_midway_holds_only_the_asks_that_never_went() {
    let door = a_door("budget-midway", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("budget-midway");
    let calls = Cell::new(0u32);
    // The tick spends its bound as the asks run, not before them: the
    // bound is intact for the pins' reading and the first ask's own
    // reckoning, and spent from the second ask on.
    let clock = || {
        let n = calls.get();
        calls.set(n + 1);
        if n < 2 {
            Duration::ZERO
        } else {
            Duration::from_secs(2_000)
        }
    };
    let step = the_gate_clocked(
        vec![start(40), start(41)],
        home.path(),
        &door,
        &[],
        &mut x,
        &clock,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "the first issue met the door in time and was let"
    );
    assert_eq!(
        step.held.len(),
        1,
        "the issue whose ask never went stands held"
    );
    assert_eq!(step.held[0].issue, 41, "and it is the later one");
    assert_eq!(
        step.held[0].text,
        Gated::Unavailable(NoAnswer::Late)
            .text(PLUGIN)
            .expect("a held text"),
        "the forestalled ask ends as the Late no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        1,
        "the door met one ask, the one that ran"
    );
    assert_eq!(door.asks.lock().expect("the asks").len(), 1);
}

/// A gated manifest hooking the point at a given entry, with the module
/// list the manifest carries when the law names one. Laws that speak of
/// what the door can compile give the entry and the list they need.
fn manifest_hooking(entry: &str, modules: Option<&[(&str, &str)]>) -> String {
    let mut m = json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": PLUGIN, "label": "Guard",
        "asks": ["product", "hook:before:cycle.started"],
        "driver": DRIVER, "timeout": 30,
        "hooks": [{"at": "hook:before:cycle.started", "entry": entry}],
    });
    if let Some(mods) = modules {
        m["wasm"] = mods
            .iter()
            .map(|(name, path)| (name.to_string(), json!({ "path": *path })))
            .collect::<serde_json::Map<String, Value>>()
            .into();
    }
    m.to_string()
}

/// The door runs the plugin's own JavaScript too: a gated plugin whose
/// hook at the point names a file under `dist/` with the `.js`
/// extension is asked as itself. Its code travels as a script, not a
/// blob: the entry and the files it reaches through its imports, each
/// read at the pinned commit, the door's own joiner making one source
/// when it runs the ask.
#[test]
fn a_gated_hook_whose_entry_is_javascript_is_asked_with_its_own_script() {
    let door = a_door("hook-js-asked", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before =
        "import { hello } from \"./words.js\";\nexport function run(ctx) { return hello(ctx); }\n";
    let words = "export const hello = (ctx) => JSON.stringify(ctx);\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        size(words),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/words.js"),
        ok(words),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "the script hook answers its own gate"
    );
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert_eq!(
        asks[0].code,
        Code::Script {
            entry: "dist/hook/before.js".to_string(),
            files: vec![
                ("dist/hook/before.js".to_string(), before.to_string()),
                ("dist/hook/words.js".to_string(), words.to_string()),
            ],
        },
        "the ask carries the entry and the file it reaches, each text as the pin holds it"
    );
}

/// A hook whose code nests too deep to be parsed is held as the failed no
/// answer: the poll goes on, and the door is not asked. The plugin's record
/// says ready, as a release that vetted on a larger stack wrote it, and no
/// record says which release that was.
#[test]
fn a_gated_hook_whose_code_nests_too_deep_is_held() {
    let door = a_door("hook-js-deep", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before = "[\n".repeat(100_000);
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(&before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(&before),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(step.proceed.is_empty() && step.refused.is_empty());
    let texts: Vec<_> = step.held.iter().map(|h| h.text.clone()).collect();
    let failed = Gated::Unavailable(NoAnswer::Failed).text(PLUGIN);
    assert_eq!(texts, [failed.expect("a held text")]);
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The commit is pinned, so one walk of a hook's code answers for every
/// issue of a poll: code that is slow to read is read once.
#[test]
fn a_hook_s_code_is_walked_once_a_poll() {
    let door = a_door("hook-js-once", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    // The entry is there for one read alone, which the walk takes.
    let deep = "[\n".repeat(100_000);
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(&deep),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(&deep),
    );
    let step = the_gate(vec![start(7), start(8), start(9)], &door, true, &mut x);
    assert_eq!(step.held.len(), 3);
    let read = x
        .ran
        .iter()
        .filter(|l| l.contains("cat-file blob") && l.contains("before.js"));
    assert_eq!(read.count(), 1, "{:?}", x.ran);
}

/// The program itself is the reader it starts for a hook's code.
#[test]
fn the_dispatcher_s_program_reads_plugin_code_when_asked() {
    let program = Path::new(env!("CARGO_BIN_EXE_tehas-dispatch"));
    assert_eq!(tehas_core::plugin::apart::reads(program), Ok(()));
}

/// A file the plugin reaches but the pinned commit cannot answer for is
/// no gate: the script the door would run is incomplete, so the start
/// holds as the failed no answer and the door is connected no once. The
/// unreadable half of a script is never sent as if it were whole.
#[test]
fn a_gated_hook_that_imports_a_file_the_pin_does_not_answer_for_is_held() {
    let door = a_door("hook-js-missing", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before =
        "import { hello } from \"./words.js\";\nexport function run(ctx) { return hello(ctx); }\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/words.js"),
        fails("fatal: not a valid object name"),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a script with an unreadable import starts nothing"
    );
    assert!(step.refused.is_empty(), "no answer came to refuse anything");
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 7,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(NoAnswer::Failed)
                .text(PLUGIN)
                .expect("a held text"),
        }],
        "the unreadable import holds as the failed no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a script that cannot be completed asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/hook/words.js")),
        "the missing file is refused at its size, its bytes are never read: {:?}",
        x.ran
    );
}

/// Files that import each other in a ring reach no end and join to
/// nothing: as with an unreadable file, the script is no answer, the
/// start holds and the door hears nothing.
#[test]
fn a_gated_hook_whose_files_import_each_other_in_a_ring_is_held() {
    let door = a_door("hook-js-ring", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before =
        "import { other } from \"./around.js\";\nexport function run(ctx) { return other(ctx); }\n";
    let around = "import { run } from \"./before.js\";\nexport const other = (ctx) => run(ctx);\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/around.js"),
        size(around),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/around.js"),
        ok(around),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(step.proceed.is_empty(), "a ring of imports starts nothing");
    assert_eq!(step.held.len(), 1, "the ring holds as no answer");
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a script that reaches no end asks the door nothing"
    );
}

/// An object bigger than the component cap a gate ask may carry is
/// refused at its size, as the updater refuses it: the size is asked
/// before the bytes, and the oversized file is never read at all. The
/// start holds as the failed no answer and the door is connected no once.
#[test]
fn a_gated_hook_with_a_file_beyond_the_component_size_is_refused_at_its_size() {
    let door = a_door("hook-js-oversize", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before =
        "import { hello } from \"./words.js\";\nexport function run(ctx) { return hello(ctx); }\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        ok(&OVER.to_string()),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "an oversized file lets no start through"
    );
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 7,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(NoAnswer::Failed)
                .text(PLUGIN)
                .expect("a held text"),
        }],
        "the oversized file holds as the failed no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a file beyond the bound asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/hook/words.js")),
        "the oversized file is refused at its size, its bytes are never read: {:?}",
        x.ran
    );
}

/// What a script ask can carry is bounded whole, not file by file: two
/// files that each fit under the bound but do not fit together fail as
/// no answer, the second refused at its size against what the first
/// left of the bound, its bytes never read. The poll never allocates
/// past what the door could ever carry.
#[test]
fn a_gated_hook_whose_files_fit_each_alone_but_not_together_is_held() {
    let door = a_door("hook-js-total", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    // The entry stands at twenty-five MiB, the file it reaches at eight:
    // each fits the thirty-two the ask carries, and together they do not.
    let before = format!(
        "import {{ hello }} from \"./words.js\";\n{}",
        "a".repeat(25 << 20)
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(&before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(&before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        ok(&(8 << 20).to_string()),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "files that do not fit together let no start through"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a script beyond the total bound asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/hook/words.js")),
        "the file that does not fit what remains is refused at its size: {:?}",
        x.ran
    );
}

/// A JavaScript hook of a manifest that lists two modules is asked with
/// both (part 1.1, #3298): the operator reads no repository, so each
/// module the manifest names rides with the ask, read at the pin beside
/// the script's own files.
#[test]
fn a_gated_hook_of_a_manifest_listing_modules_is_asked_with_both() {
    let door = a_door("hook-modules-asked", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking(
        "dist/hook/before.js",
        Some(
            &[
                ("score", "dist/wasm/score.wasm"),
                ("map", "dist/wasm/map.wasm"),
            ][..],
        ),
    ));
    let before =
        "import { hello } from \"./words.js\";\nexport function run(ctx) { return hello(ctx); }\n";
    let words = "export const hello = (ctx) => JSON.stringify(ctx);\n";
    let score = "(module score)";
    let map = "(module map)";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        size(words),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/words.js"),
        ok(words),
    );
    // Each blob rule stands beside its size rule: the size is asked
    // before the bytes, as for every other blob of the pin.
    x.on(
        &format!("cat-file -s {COMMIT}:dist/wasm/score.wasm"),
        size(score),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/wasm/score.wasm"),
        ok(score),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/wasm/map.wasm"),
        size(map),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/wasm/map.wasm"),
        ok(map),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "the modules ride and the hook answers"
    );
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert!(
        matches!(asks[0].code, Code::Script { .. }),
        "the hook still rides as its own script"
    );
    assert_eq!(
        asks[0].modules,
        // The manifest's own order: its reader keeps the table by name.
        vec![
            ModuleBytes {
                name: "map".to_string(),
                bytes: map.as_bytes().to_vec(),
            },
            ModuleBytes {
                name: "score".to_string(),
                bytes: score.as_bytes().to_vec(),
            },
        ],
        "both modules ride, each at its name and its bytes as the pin holds them"
    );
}

/// A gate component past the 8 MiB of a core module is asked all the
/// same: its bytes ride as the ask's code, held to the component cap,
/// and the module set holds every other listed module — and not the
/// entry again, whose bytes would ride twice and pass no module's cap.
/// A script hook's set still carries every listed module, as the law
/// above holds.
#[test]
fn a_gate_component_past_a_module_s_cap_is_asked_without_the_entry_in_its_modules() {
    let door = a_door("gate-large-component", Script::Bytes(ALLOW));
    let big = vec![b'x'; (8 << 20) + 1];
    let score = "(module score)";
    let mut x = a_fake(&manifest_hooking(
        ENTRY,
        Some(&[("gate", ENTRY), ("score", "dist/wasm/score.wasm")][..]),
    ));
    x.on(
        &format!("cat-file -s {COMMIT}:{ENTRY}"),
        ok(&big.len().to_string()),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{ENTRY}"),
        Done {
            ok: true,
            exit: Some(0),
            signal: None,
            out: big.clone(),
            ..Done::default()
        },
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/wasm/score.wasm"),
        size(score),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/wasm/score.wasm"),
        ok(score),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "the component past a module's cap rides as the ask's code: {:?}",
        step.held
    );
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert!(
        matches!(&asks[0].code, Code::Component(bytes) if bytes == &big),
        "the entry rides whole as the ask's code"
    );
    assert_eq!(
        asks[0].modules,
        vec![ModuleBytes {
            name: "score".to_string(),
            bytes: score.as_bytes().to_vec(),
        }],
        "the set holds every other module, and the entry rides no second time"
    );
}

/// A manifest module the pin cannot answer for is no answer of the gate:
/// the run could load a half set, which is never sent. The start holds
/// as the failed no answer, the door is connected no once, and the
/// module is refused at its `cat-file -s` pre-check: its bytes are never
/// read.
#[test]
fn a_gated_hook_of_a_manifest_module_the_pin_cannot_answer_holds_the_start() {
    let door = a_door("hook-module-missing", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking(
        "dist/hook/before.js",
        Some(&[("score", "dist/wasm/score.wasm")][..]),
    ));
    let before =
        "import { hello } from \"./words.js\";\nexport function run(ctx) { return hello(ctx); }\n";
    let words = "export const hello = (ctx) => JSON.stringify(ctx);\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        size(words),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/words.js"),
        ok(words),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/wasm/score.wasm"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/wasm/score.wasm"),
        fails("fatal: not a valid object name"),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a manifest the run could only half-load starts nothing"
    );
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 7,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(NoAnswer::Failed)
                .text(PLUGIN)
                .expect("a held text"),
        }],
        "the unreadable module holds as the failed no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a set that cannot be completed asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/wasm/score.wasm")),
        "the missing module is refused at its size, its bytes are never read: {:?}",
        x.ran
    );
}

/// Files and modules that each fit their bounds but not within the one
/// shared budget hold as no answer: the module read draws from what the
/// script left, so it is refused at its size and its bytes never reach
/// the poll. The poll never allocates past what the door could carry.
#[test]
fn a_gated_hook_whose_files_and_modules_fit_each_alone_but_not_together_is_held() {
    let door = a_door("hook-modules-total", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking(
        "dist/hook/before.js",
        Some(&[("map", "dist/wasm/map.wasm")][..]),
    ));
    // The entry stands at nine MiB and its one import at eight: together
    // they spend the sixteen, and the module below has nothing left to
    // draw from.
    let before = format!(
        "import {{ hello }} from \"./words.js\";\n{}",
        "a".repeat(9 << 20)
    );
    let words = "a".repeat(8 << 20);
    let map = "m".repeat(1 << 10);
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(&before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(&before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        size(&words),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/words.js"),
        ok(&words),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/wasm/map.wasm"),
        size(&map),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/wasm/map.wasm"),
        ok(&map),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a set that does not fit together lets no start through"
    );
    assert_eq!(
        step.held.len(),
        1,
        "the set that does not fit holds as no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a set beyond the total bound asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/wasm/map.wasm")),
        "the module that does not fit what the script left is refused at its size: {:?}",
        x.ran
    );
}

/// A compiled component's ask carries the manifest's modules too: the
/// operator reads no repository, so its `wasm.load` and `run.module`
/// answer only what the ask carried. The entry is the one exception:
/// it rides as the component the door compiles and not again as a
/// module — `wasm.load` and `run.module` answer no component anyway.
#[test]
fn a_compiled_component_ask_carries_its_manifest_modules() {
    let door = a_door("compiled-modules-asked", Script::Bytes(ALLOW));
    // The gated manifest of `manifest_timed` lists its hook entry as a
    // module under `wasm` and hooks at it: the entry rides as the
    // component it is, and that module rides no second time.
    let mut x = a_fake(&manifest_timed(true, 1));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "the compiled hook answers its gate");
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert_eq!(
        asks[0].code,
        Code::Component(COMPONENT.to_vec()),
        "the entry rides as the component it is"
    );
    assert!(
        asks[0].modules.is_empty(),
        "the module whose path is the entry rides as the code, never as a module too: {:?}",
        asks[0].modules
    );
    let reads = x
        .ran
        .iter()
        .filter(|c| c.contains(&format!("cat-file blob {COMMIT}:{ENTRY}")))
        .count();
    assert_eq!(
        reads, 1,
        "the listed module path is read once, as the component, never again: {:?}",
        x.ran
    );
}

/// A manifest module the pin cannot answer for is no answer of the gate
/// beside a component hook either: the component itself is read, and the
/// missing module holds the start with the door hearing nothing, never
/// a half set.
#[test]
fn a_gated_component_hook_of_a_manifest_module_the_pin_cannot_answer_holds_the_start() {
    let door = a_door("compiled-module-missing", Script::Bytes(ALLOW));
    // The entry stands among the manifest's modules and one more rides
    // beside it, one no stub answers for: the pin holds no score.
    let mut x = a_fake(&manifest_hooking(
        ENTRY,
        Some(&[("gate", ENTRY), ("score", "dist/wasm/score.wasm")][..]),
    ));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "the component whose module is missing lets no start through"
    );
    assert_eq!(
        step.held.len(),
        1,
        "the missing module holds the start as no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "the door of a held start hears nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/wasm/score.wasm")),
        "the missing module is refused at its size, its bytes are never read: {:?}",
        x.ran
    );
}

/// A component and a module that each fit their bounds but not within
/// the one shared budget hold as no answer: the module read draws from
/// what the component left, so it is refused at its size and its bytes
/// never reach the poll. The poll never allocates past what the door
/// could carry.
#[test]
fn a_gated_hook_whose_component_and_module_fit_each_alone_but_not_together_is_held() {
    let door = a_door("compiled-modules-total", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking(
        ENTRY,
        Some(&[("map", "dist/wasm/map.wasm")][..]),
    ));
    // The entry stands a hair under the cap of its own reading and the
    // module asks two MiB beside it: what the component leaves cannot
    // hold the module, whatever the setting's cap turns out to be, and
    // the half set asks the door nothing.
    let component = "c".repeat((32 << 20) - (1 << 16));
    let map = "m".repeat(2 << 20);
    x.on(&format!("cat-file -s {COMMIT}:{ENTRY}"), size(&component));
    x.on(&format!("cat-file blob {COMMIT}:{ENTRY}"), ok(&component));
    x.on(
        &format!("cat-file -s {COMMIT}:dist/wasm/map.wasm"),
        size(&map),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/wasm/map.wasm"),
        ok(&map),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a set that does not fit together lets no start through"
    );
    assert_eq!(
        step.held.len(),
        1,
        "the set that does not fit holds as no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a set beyond the shared budget asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/wasm/map.wasm")),
        "the module that does not fit what the component left is refused at its size: {:?}",
        x.ran
    );
}

/// More modules than one run could ever load is no answer beside a
/// component hook either: the whole set is refused before any module
/// byte is read, and the door hears nothing.
#[test]
fn a_gated_component_hook_of_more_modules_than_one_run_could_load_holds_the_start() {
    let door = a_door("compiled-modules-many", Script::Bytes(ALLOW));
    // Sixteen of the manifest's names beside the entry's own: the list
    // stands past what one run could ever load.
    let many: Vec<(String, String)> = (0..=16u8)
        .map(|n| (format!("map{n}"), format!("dist/wasm/map{n}.wasm")))
        .collect();
    let mut mods: Vec<(&str, &str)> = vec![("gate", ENTRY)];
    mods.extend(many.iter().map(|(n, p)| (n.as_str(), p.as_str())));
    let mut x = a_fake(&manifest_hooking(ENTRY, Some(&mods[..])));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a manifest of too many modules lets no start through"
    );
    assert_eq!(step.held.len(), 1, "the too-many set holds as no answer");
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a set no run could load asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/wasm/map0.wasm")),
        "no module of the too-many set is read: {:?}",
        x.ran
    );
}

/// An entry that is neither JavaScript nor a named component is no
/// answer at all: it holds with the reason said, and is never read.
#[test]
fn a_gated_hook_entry_of_no_known_shape_holds_the_start() {
    let door = a_door("hook-shape", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.txt", None));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "an entry of no shape answers no gate"
    );
    assert_eq!(step.held.len(), 1, "the shapeless entry holds");
    assert!(
        step.held[0]
            .text
            .contains("dist/hook/before.txt names neither a listed module nor JavaScript"),
        "the hold says what the door cannot run: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/hook/before.txt")),
        "the unreadable shape is never even read: {:?}",
        x.ran
    );
    names_the_way_out(&step.held[0].text);
}

/// The words of a manifest are no refusal kept as a state, and the hold masks
/// them all the same.
#[test]
fn a_hold_masks_what_the_manifest_says() {
    let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
    let door = a_door("hook-masked", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking(&format!("dist/hook/{token}.txt"), None));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(step.held.len(), 1);
    let text = &step.held[0].text;
    let held = "the gate hook of plugin guard: ***; to end this hold";
    assert!(
        text.contains(held) && !text.contains(&token[4..20]),
        "{text}"
    );
}

/// Listing the extension is not enough: a `.wasm` entry the manifest does
/// not itself carry in its module list is no module the poll may send,
/// and holds exactly as a script does.
#[test]
fn a_gated_hook_entry_the_manifest_does_not_list_holds_the_start() {
    let door = a_door("hook-unlisted", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking(
        "dist/wasm/rogue.wasm",
        Some(&[("gate", "dist/wasm/kept.wasm")][..]),
    ));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "a module the manifest does not list gates nothing of its own"
    );
    assert_eq!(step.held.len(), 1, "the unlisted entry holds");
    assert!(
        step.held[0]
            .text
            .contains("dist/wasm/rogue.wasm is not a module the manifest lists under wasm"),
        "the hold names the entry and the missing list: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/wasm/rogue.wasm")),
        "the unlisted module is never read: {:?}",
        x.ran
    );
}

/// The ask of the door carries the host's grant words for the pin, never
/// the manifest's own asks: the manifest asks only `product` and its
/// hook word, while the host granted product and a model budget at the
/// pin, and the run the gate drives may reach exactly what the host
/// granted.
#[test]
fn the_gate_ask_carries_the_host_grants_and_not_the_manifests_asks() {
    let door = a_door("host-grants", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("host-grants");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{COMMIT} product model:5000");
    let step = the_gate_clocked(
        vec![start(7)],
        home.path(),
        &door,
        &[(gs.as_str(), gv.as_str())],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.proceed, vec![0], "the allowed start proceeds");
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert_eq!(
        asks[0].grants,
        vec![Grant::Product, Grant::Model { tokens: 5000 }],
        "the words that ride are the host's grants for the pin"
    );
    assert_eq!(
        asks[0].repo, None,
        "it keeps nothing, so it names no folder"
    );
}

/// A plugin the host keeps off is skipped, and the skip says its line:
/// the poll's log names the plugin and the list it stands off on.
#[test]
fn a_skip_of_an_off_plugin_says_its_line() {
    let door = a_door("skip-off", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("skip-off");
    let step = the_gate_clocked(
        vec![start(7)],
        home.path(),
        &door,
        &[("TEHAS_PLUGINS_OFF", PLUGIN)],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.proceed, vec![0], "an off plugin is not the gate's");
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: kept off on TEHAS_PLUGINS_OFF")],
        "the skip says the plugin stands off"
    );
    assert!(
        said(&step).contains(&format!("skipped: {PLUGIN}: kept off on TEHAS_PLUGINS_OFF")),
        "the poll's log carries the skip: {:?}",
        said(&step)
    );
}

/// A plugin the instance does not serve is skipped with a line of its
/// own: the poll read no manifest and asked nothing, and the log says the
/// instance serves it not.
#[test]
fn a_skip_of_an_unserved_plugin_says_its_line() {
    let door = a_door("skip-unserved", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("skip-unserved");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "an unserved plugin is not the gate's"
    );
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: the instance serves it not")],
        "the skip says the instance serves it not"
    );
    assert!(
        said(&step).contains(&format!("skipped: {PLUGIN}: the instance serves it not")),
        "the poll's log carries the skip: {:?}",
        said(&step)
    );
}

/// A served, ready plugin whose manifest holds no hook at the point is
/// skipped too, and its skip says so: gated nothing by its own words, it
/// meets the door no once.
#[test]
fn a_skip_of_a_plugin_without_the_hook_says_its_line() {
    let door = a_door("skip-nohook", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(false));
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "a plugin with no hook gates nothing");
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: no hook at the point")],
        "the skip says the plugin holds no hook at the point"
    );
    assert!(
        said(&step).contains(&format!("skipped: {PLUGIN}: no hook at the point")),
        "the poll's log carries the skip: {:?}",
        said(&step)
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The plugin's `repo.git` made by real git: a repository holding the
/// manifest and the hook module at one commit, built by the law with the
/// host's own git. The commit's word, as the law pins it.
fn real_repo(home: &Path, manifest: &str) -> String {
    let work = home.join("made");
    fs::create_dir_all(work.join("dist/wasm")).expect("the module's place");
    git_in(&work, &["init", "-q", "-b", "main"]);
    fs::write(work.join("tehas-plugin.json"), manifest).expect("the manifest stands");
    fs::write(work.join("dist/wasm/before.wasm"), COMPONENT).expect("the module stands");
    git_in(&work, &["add", "-A"]);
    git_in(
        &work,
        &[
            "-c",
            "user.name=Law",
            "-c",
            "user.email=law@example.invalid",
            "commit",
            "-q",
            "-m",
            "A commit",
        ],
    );
    let commit = git_in(&work, &["rev-parse", "HEAD"]);
    git_in(&work, &["config", "core.bare", "true"]);
    let repo = home.join("plugins").join(PLUGIN).join("repo.git");
    fs::create_dir_all(repo.parent().expect("a parent")).expect("the plugin's place");
    fs::rename(work.join(".git"), repo).expect("the repository stands");
    commit
}

/// One command of the law's own repository setup, run through the host's
/// seam, in a work tree or in a bare repository.
fn git_in(dir: &Path, args: &[&str]) -> String {
    let at = ["-C".to_string(), dir.display().to_string()];
    let words = at.into_iter().chain(args.iter().map(|a| a.to_string()));
    let cmd = Cmd::git(Git::Local, words.collect());
    let done = Host.run(&cmd);
    assert!(done.ok, "{args:?}: {}", done.words_as_said());
    String::from_utf8_lossy(&done.out).trim().to_string()
}

/// The instance's record that the plugin stands served, without the
/// fetch's state: the window laws ask nothing of readiness.
fn enablement_stands(home: &Path) {
    let dir = home.join("plugins").join(PLUGIN);
    fs::create_dir_all(&dir).expect("the plugin's place");
    fs::write(dir.join("enablement.json"), Enablement::on().json())
        .expect("the record of served stands");
}

/// The gate step of a real git: the same reading of the host's
/// environment, with the host's own git running the reads of the pinned
/// commit, so the law's answers come from the program and not from a
/// fake that could answer the words the law expects.
fn the_gate_real(
    home: &Path,
    actions: Vec<Action>,
    door: &Door,
    extra: &[(&str, &str)],
) -> GateStep {
    let d = Decision {
        actions,
        ..Default::default()
    };
    let mut v = vars(true);
    for (k, val) in extra {
        v.insert((*k).to_string(), (*val).to_string());
    }
    let mut host = Host;
    poll_the_gate_with(
        home,
        Some(&door_sock_path(&door.dir)),
        &d,
        1_700_000_000,
        &|k| v.get(k).cloned().unwrap_or_default(),
        &mut host,
        &no_elapsed,
    )
}

/// The window stands on the repository's own answer, and the laws of it
/// drive real git on a real repository. A commit that is in the
/// repository is read as fetched: the plugin gates its starts as any
/// other, manifest and component read from the repository itself, and the
/// allowed start proceeds.
#[test]
fn a_commit_that_is_in_a_real_repository_is_fetched_and_gated_as_any_other() {
    let home = TestDir::new("real-git-there");
    let door = a_door("real-git-there", Script::Bytes(ALLOW));
    let commit = real_repo(home.path(), &manifest_timed(true, 30));
    let dir = home.path().join("plugins").join(PLUGIN);
    fs::write(dir.join("enablement.json"), Enablement::on().json())
        .expect("the record of served stands");
    fs::write(
        dir.join("state.json"),
        State::new(Word::Ready, &commit).json(),
    )
    .expect("the record of ready stands");
    let pins = format!("{PLUGIN}=https://law.example/guard@{commit}");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{commit} product");
    let step = the_gate_real(
        home.path(),
        vec![start(40)],
        &door,
        &[("TEHAS_PLUGINS", pins.as_str()), (gs.as_str(), gv.as_str())],
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "the real repository answers that the commit is there: the start is asked and let"
    );
    assert!(step.held.is_empty() && step.refused.is_empty() && step.skipped.is_empty());
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door is asked once");
    assert_eq!(
        asks[0].code,
        Code::Component(COMPONENT.to_vec()),
        "the component came out of the real repository"
    );
}

/// A commit that is no object of a real repository is the window: git
/// itself answers, clean, that no such object is there, and the plugin is
/// passed over with its line. The start proceeds and the door is asked
/// nothing, whatever else of the pin cannot be read.
#[test]
fn a_commit_that_is_no_object_of_a_real_repository_opens_the_window() {
    let home = TestDir::new("real-git-absent");
    let door = a_door("real-git-absent", Script::Bytes(ALLOW));
    let commit = real_repo(home.path(), &manifest_timed(true, 30));
    assert_ne!(
        commit, COMMIT,
        "the law pins at a commit the repository has not"
    );
    enablement_stands(home.path());
    let step = the_gate_real(home.path(), vec![start(7)], &door, &[]);
    assert_eq!(
        step.proceed,
        vec![0],
        "the clean answer that no such object is there opens the window"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: its pinned commit is not fetched here")],
        "the pass-over says its line"
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// A plugin never fetched here has no `repo.git` at all: that is the
/// window too, read from a clean answer that the path is simply not
/// there. The start proceeds, the plugin is passed over with its line,
/// and the door is asked nothing.
#[test]
fn a_plugin_with_no_repo_git_at_all_opens_the_window() {
    let home = TestDir::new("real-git-none");
    let door = a_door("real-git-none", Script::Bytes(ALLOW));
    enablement_stands(home.path());
    let step = the_gate_real(home.path(), vec![start(7)], &door, &[]);
    assert_eq!(
        step.proceed,
        vec![0],
        "a repository that is not there at all is the window, not a hold"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: its pinned commit is not fetched here")]
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// A directory that is no repository answers nothing of the pin, clean
/// or otherwise: it is no absence, opens no window, and holds every
/// start with the reason its check gave.
#[test]
fn a_repo_git_directory_that_is_no_repository_holds_every_start() {
    let home = TestDir::new("real-git-notrepo");
    let door = a_door("real-git-notrepo", Script::Bytes(ALLOW));
    enablement_stands(home.path());
    fs::create_dir_all(home.path().join("plugins").join(PLUGIN).join("repo.git"))
        .expect("a directory that is no repository");
    let step = the_gate_real(home.path(), vec![start(7)], &door, &[]);
    assert!(
        step.proceed.is_empty(),
        "a directory that is no repository is no clean answer of absence"
    );
    assert!(
        step.skipped.is_empty(),
        "a check that cannot answer opens no window: {:?}",
        step.skipped
    );
    assert_eq!(step.held.len(), 1, "the unreadable check holds");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert!(
        step.held[0].text.contains("could not be made"),
        "the hold carries the check's own reason: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The record a succeeded fetch leaves of its pin, standing where the
/// law's repository does: ready at the pin's own commit, naming the
/// manifest it read there.
fn ready_record(home: &Path, commit: &str) {
    let dir = home.join("plugins").join(PLUGIN);
    let mut s = State::new(Word::Ready, commit);
    s.manifest_sha256 = Some("a".repeat(64));
    fs::write(dir.join("state.json"), s.json()).expect("the record of ready stands");
}

/// A plugin this host fetched can outlive the readability of its own
/// objects: with the pack's index file gone, real git fails the check of
/// the commit exactly as it fails a missing one, clean and silent. That
/// is no window: the fetch's record is ready at the pin, and the kept ref
/// of the fetch that succeeded stands. Every start holds, nothing is
/// skipped, and the door is asked nothing.
#[test]
fn a_fetched_plugin_with_a_missing_pack_index_holds_every_start() {
    let home = TestDir::new("real-git-idx-gone");
    let door = a_door("real-git-idx-gone", Script::Bytes(ALLOW));
    let commit = real_repo(home.path(), &manifest_timed(true, 30));
    let repo = home.path().join("plugins").join(PLUGIN).join("repo.git");
    // The fetch's own marks: the objects packed, and the commit kept
    // under the ref only a fetch that succeeded writes.
    git_in(&repo, &["repack", "-a", "-d"]);
    git_in(&repo, &["update-ref", &fetch::keep_ref(&commit), &commit]);
    let pack_dir = repo.join("objects").join("pack");
    let idx = fs::read_dir(&pack_dir)
        .expect("the pack directory stands")
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "idx"))
        .expect("a pack index stands");
    fs::remove_file(&idx).expect("the index is gone");
    enablement_stands(home.path());
    ready_record(home.path(), &commit);
    let pins = format!("{PLUGIN}=https://law.example/guard@{commit}");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{commit} product");
    let step = the_gate_real(
        home.path(),
        vec![start(7)],
        &door,
        &[("TEHAS_PLUGINS", pins.as_str()), (gs.as_str(), gv.as_str())],
    );
    assert!(
        step.proceed.is_empty(),
        "a damaged repository of a fetched plugin opens no window"
    );
    assert!(
        step.skipped.is_empty(),
        "the failure of a damaged check is no clean answer of absence: {:?}",
        step.skipped
    );
    assert_eq!(step.held.len(), 1, "the fetched pin holds");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The same damage read one level up: when the pack directory itself
/// cannot be opened, git fails the check of the commit too. No window
/// opens on it either: the plugin was fetched, its record says ready at
/// the pin, and every start holds until the repository reads again.
#[test]
fn a_fetched_plugin_with_an_unreadable_pack_directory_holds_every_start() {
    let home = TestDir::new("real-git-pack-dark");
    let door = a_door("real-git-pack-dark", Script::Bytes(ALLOW));
    let commit = real_repo(home.path(), &manifest_timed(true, 30));
    let repo = home.path().join("plugins").join(PLUGIN).join("repo.git");
    git_in(&repo, &["repack", "-a", "-d"]);
    git_in(&repo, &["update-ref", &fetch::keep_ref(&commit), &commit]);
    let pack_dir = repo.join("objects").join("pack");
    fs::set_permissions(&pack_dir, fs::Permissions::from_mode(0o000))
        .expect("the pack directory is unreadable");
    enablement_stands(home.path());
    ready_record(home.path(), &commit);
    let pins = format!("{PLUGIN}=https://law.example/guard@{commit}");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{commit} product");
    let step = the_gate_real(
        home.path(),
        vec![start(7)],
        &door,
        &[("TEHAS_PLUGINS", pins.as_str()), (gs.as_str(), gv.as_str())],
    );
    fs::set_permissions(&pack_dir, fs::Permissions::from_mode(0o755))
        .expect("the pack directory reads again");
    assert!(
        step.proceed.is_empty(),
        "an unreadable pack directory opens no window"
    );
    assert!(
        step.skipped.is_empty(),
        "the failure of a damaged check is no clean answer of absence: {:?}",
        step.skipped
    );
    assert_eq!(step.held.len(), 1, "the fetched pin holds");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The record of a fetch that succeeded outlives the repository it was
/// read from: with `repo.git` gone, its own clean absence is no answer
/// that the pin was never fetched. The record is ready at the pin, and
/// that alone holds every start; only the update can bring the plugin
/// back.
#[test]
fn a_fetched_ready_plugin_with_no_repo_git_holds_every_start() {
    let home = TestDir::new("real-git-repo-gone");
    let door = a_door("real-git-repo-gone", Script::Bytes(ALLOW));
    let commit = real_repo(home.path(), &manifest_timed(true, 30));
    let dir = home.path().join("plugins").join(PLUGIN);
    enablement_stands(home.path());
    ready_record(home.path(), &commit);
    fs::remove_dir_all(dir.join("repo.git")).expect("the repository is gone");
    let pins = format!("{PLUGIN}=https://law.example/guard@{commit}");
    let gs = grants_setting(PLUGIN);
    let gv = format!("{commit} product");
    let step = the_gate_real(
        home.path(),
        vec![start(7)],
        &door,
        &[("TEHAS_PLUGINS", pins.as_str()), (gs.as_str(), gv.as_str())],
    );
    assert!(
        step.proceed.is_empty(),
        "a ready record of the pin is evidence of a fetch, whatever the path says"
    );
    assert!(
        step.skipped.is_empty(),
        "a fetched plugin is no window, even with its repository gone: {:?}",
        step.skipped
    );
    assert_eq!(step.held.len(), 1, "the plugin holds its starts");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The other face of the record: a fetch that keeps failing writes its
/// refusal at the new commit and reads no manifest there, so its record
/// names the pin without evidence of a fetch. That is the window, not a
/// hold: while the update keeps failing its fetch, the unfetched pin
/// stays passed over with its line and the start goes by.
#[test]
fn a_fetch_that_keeps_failing_at_the_pin_is_the_window() {
    let home = TestDir::new("real-git-refused");
    let door = a_door("real-git-refused", Script::Bytes(ALLOW));
    // The law pins at a commit the repository has not: the fetch of it
    // has been refusing since the pin moved.
    real_repo(home.path(), &manifest_timed(true, 30));
    enablement_stands(home.path());
    let dir = home.path().join("plugins").join(PLUGIN);
    fs::write(
        dir.join("state.json"),
        State::refused(COMMIT, "the fetch of the pinned commit failed").json(),
    )
    .expect("the refused record stands");
    let step = the_gate_real(home.path(), vec![start(7)], &door, &[]);
    assert_eq!(
        step.proceed,
        vec![0],
        "a refused record of the pin is no evidence of a fetch: the window stands"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: its pinned commit is not fetched here")],
        "and the skip says its line"
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The kept ref is the second word of the repository's clean answer:
/// when the check of the commit fails clean and silent on a damaged
/// repository, the ref that only a succeeded fetch writes still answers.
/// With that ref standing, the pin is fetched, and the clean silence of
/// the damaged check opens no window.
#[test]
fn a_clean_absence_with_the_kept_ref_standing_is_fetched_not_the_window() {
    let door = a_door("kept-ref-standing", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    // The objects cannot be read: the check of the commit fails the very
    // way a missing object answers, clean and silent.
    x.on(&format!("cat-file -e {COMMIT}"), exited(1, "", ""));
    // The fetch that succeeded wrote its kept ref, and rev-parse answers
    // it without needing the object.
    x.on(
        &format!("rev-parse --verify --quiet {}", fetch::keep_ref(COMMIT)),
        exited(0, COMMIT, ""),
    );
    let home = TestDir::new("kept-ref-standing");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::refused(COMMIT, "the fetch of the pinned commit failed").json(),
    )
    .expect("the refused record stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "the kept ref says this pin was fetched: no window on a damaged check"
    );
    assert!(
        step.skipped.is_empty(),
        "a standing kept ref is no clean answer of absence: {:?}",
        step.skipped
    );
    assert_eq!(step.held.len(), 1, "the fetched pin holds");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert!(
        x.ran_any(&format!(
            "rev-parse --verify --quiet {}",
            fetch::keep_ref(COMMIT)
        )),
        "the kept ref was indeed asked: {:?}",
        x.ran
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// A lift that stands is honoured on every path that holds:
/// a start held because the poll cannot read its settings goes by on the
/// person's lift as any other does. Starts
/// no lift stands for keep holding; a lift no start stands under is left
/// standing; and on a path that proceeds no start goes by on a lift.
#[test]
fn a_standing_lift_is_honoured_on_a_path_that_holds_every_start() {
    let home = TestDir::new("lift-over-holds");
    let (mut held, mut entries) = gate::read_book_file(home.path());
    for issue in [7u64, 8, 11] {
        gate::keep(
            &mut held,
            &mut entries,
            issue,
            PLUGIN,
            "plugin guard unavailable: the plugin operator is not running",
        );
    }
    assert!(gate::lift(&mut entries, 7), "one lift stands");
    assert!(
        gate::lift(&mut entries, 11),
        "and one for an issue no start of this tick has"
    );
    gate::write_book(home.path(), &entries).expect("the book stands");
    let door = a_door("lift-over-holds", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_env(
        vec![start(7), start(8)],
        home.path(),
        &door,
        true,
        &[("TEHAS_PLUGINS", "guard=nonsense")],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "the lifted start goes by on the lift, unreadable pins or not"
    );
    assert_eq!(
        step.lifted,
        vec![7],
        "the start is told that it goes by on the lift"
    );
    assert_eq!(
        step.held.len(),
        1,
        "the start no lift stands for keeps holding"
    );
    assert_eq!(step.held[0].issue, 8);
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a holding poll asks the door nothing"
    );
    let (_, entries) = gate::read_book_file(home.path());
    let lifted: Vec<u64> = entries
        .iter()
        .filter(|e| e.lifted)
        .map(|e| e.issue)
        .collect();
    assert_eq!(lifted, vec![7, 11], "the gate spends no lift");
    // A path that proceeds needs no lift: the pins read, the one plugin
    // stands off, nothing is gated, and the standing lift keeps standing.
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_env(
        vec![start(11)],
        home.path(),
        &door,
        true,
        &[("TEHAS_PLUGINS_OFF", PLUGIN)],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(step.proceed, vec![0], "nothing gated: the start goes by");
    assert!(
        step.lifted.is_empty(),
        "a start that needed no lift goes by on none: {:?}",
        step.lifted
    );
    let (_, entries) = gate::read_book_file(home.path());
    assert!(
        entries.iter().any(|e| e.issue == 11 && e.lifted),
        "the standing lift is left for the tick that needs it"
    );
}

/// The manifest is read first: a served plugin whose readable manifest
/// names no start hook is passed over, with its line, before its
/// readiness is ever asked. Unbuilt at its pin and grants of another
/// commit hold nothing of a plugin that gates nothing.
#[test]
fn a_readable_manifest_naming_no_start_hook_passes_the_plugin_over_before_readiness() {
    let door = a_door("manifest-first", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(false));
    let home = TestDir::new("manifest-first");
    enablement_stands(home.path());
    let other = "0000000000000000000000000000000000000000";
    let gs = grants_setting(PLUGIN);
    let gv = format!("{other} product");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[(gs.as_str(), gv.as_str())],
        &mut x,
        &no_elapsed,
    );
    assert_eq!(
        step.proceed,
        vec![0],
        "a plugin that names no start hook gates nothing, ready or not"
    );
    assert!(
        step.held.is_empty(),
        "readiness that cannot be read holds nothing of a hookless plugin: {:?}",
        step.held
    );
    assert_eq!(
        step.skipped,
        vec![format!("{PLUGIN}: no hook at the point")]
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The other face of reading the manifest first: a readable manifest
/// that does name the hook still holds every start when the plugin is
/// not ready at its pin and the check answers that the commit is there.
#[test]
fn a_manifest_naming_the_hook_holds_every_start_when_the_plugin_is_not_ready() {
    let door = a_door("named-unready", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("named-unready");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        State::new(Word::Unbuilt, COMMIT).json(),
    )
    .expect("the unbuilt state stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "a plugin that names its gate and is not ready starts nothing"
    );
    assert_eq!(step.held.len(), 1, "not ready at the pin holds");
    assert_eq!(step.held[0].plugin, PLUGIN);
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// An empty JavaScript file is a legal module: the joiner reads a
/// zero-byte file as the empty program, so the gate carries it whole,
/// asks for no blob of it, and the start proceeds. Holding a plugin
/// because one of its imports is empty would hold every gated start
/// of that plugin forever over a harmless no-op.
#[test]
fn an_empty_javascript_import_is_carried_whole_without_its_bytes_being_read() {
    let door = a_door("hook-js-empty", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before = "import \"./empty.js\";\nexport function run(ctx) { return ctx; }\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/empty.js"),
        size(""),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "an empty import is a read of no bytes, not a missing file"
    );
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(
        asks[0].code,
        Code::Script {
            entry: "dist/hook/before.js".to_string(),
            files: vec![
                ("dist/hook/before.js".to_string(), before.to_string()),
                ("dist/hook/empty.js".to_string(), String::new()),
            ],
        },
        "the ask carries the empty file as the empty text"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:dist/hook/empty.js")),
        "a file known empty is never asked for bytes: {:?}",
        x.ran
    );
}

/// The fetch's own checks of a pin are gate git like every other read:
/// the object probe and the kept-ref probe run under `timeout` too, so
/// a repository wedged on a lock cannot stand in the way of every
/// gated start on the host. The wrapper is of the read path's own
/// shape: `timeout 30` before the git words.
#[test]
fn the_checks_of_the_fetch_run_under_the_time_bound() {
    let door = a_door("probe-timeout", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    x.on(&format!("cat-file -e {COMMIT}"), exited(1, "", ""));
    x.on(
        &format!("rev-parse --verify --quiet {}", fetch::keep_ref(COMMIT)),
        ok(""),
    );
    let home = TestDir::new("probe-timeout-home");
    served(home.path(), PLUGIN);
    fs::remove_file(home.path().join("plugins").join(PLUGIN).join("state.json"))
        .expect("no record of the fetch yet");
    let _step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(
        x.ran
            .iter()
            .any(|l| l.starts_with("timeout 30 git ")
                && l.contains(&format!("cat-file -e {COMMIT}"))),
        "the commit check runs under its timeout: {:?}",
        x.ran
    );
    assert!(
        x.ran.iter().any(|l| l.starts_with("timeout 30 git ")
            && l.contains(&format!(
                "rev-parse --verify --quiet {}",
                fetch::keep_ref(COMMIT)
            ))),
        "the kept-ref check runs under its timeout: {:?}",
        x.ran
    );
}

/// The fetch's record is read under a bound of its own: a `state.json`
/// grown past it is refused at its size, never buffered, and the start
/// holds with the bound named. The size rule of the git reads reaches
/// the host's own files too.
#[test]
fn a_state_over_its_bound_holds_the_start_and_names_the_bound() {
    let door = a_door("state-bound", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_timed(true, 30));
    let home = TestDir::new("state-bound-home");
    served(home.path(), PLUGIN);
    let fat = format!(
        "{}{}",
        State::new(Word::Ready, COMMIT).json(),
        " ".repeat(2 << 20)
    );
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("state.json"),
        fat,
    )
    .expect("the fat state stands");
    let step = the_gate_env(
        vec![start(7)],
        home.path(),
        &door,
        true,
        &[],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "a state past its bound is no answer"
    );
    assert_eq!(step.held.len(), 1, "the oversized state holds");
    assert!(
        step.held[0].text.contains("over its bound"),
        "the hold names the bound: {}",
        step.held[0].text
    );
    assert_eq!(door.connects.load(Ordering::SeqCst), 0);
}

/// The tick's bound covers the reading as it covers the ask: once the
/// poll has spent its bound, the walk of a script answers nothing, the
/// start holds as the failed no answer, and no further file is even
/// asked for its size. One gated plugin's many files cannot stretch
/// the tick past its bound for every other start on the host.
#[test]
fn the_reading_of_a_script_ends_when_the_tick_spent_its_bound() {
    use std::cell::Cell;
    use std::time::Duration;
    let door = a_door("hook-js-late", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_hooking("dist/hook/before.js", None));
    let before = "import \"./words.js\";\nimport \"./extra.js\";\nexport function run(ctx) { return ctx; }\n";
    let words = "export const a = 1;\n";
    let extra = "export const b = 2;\n";
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/before.js"),
        size(before),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/before.js"),
        ok(before),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/words.js"),
        size(words),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/words.js"),
        ok(words),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:dist/hook/extra.js"),
        size(extra),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:dist/hook/extra.js"),
        ok(extra),
    );
    let home = TestDir::new("hook-js-late-home");
    served(home.path(), PLUGIN);
    // The tick gives its first five clock readings to the pins' reading,
    // the ask's admission, the deadline and the first two files; the
    // third file's reading finds the bound spent.
    let calls = Cell::new(0usize);
    let step = the_gate_clocked(vec![start(7)], home.path(), &door, &[], &mut x, &|| {
        calls.set(calls.get() + 1);
        if calls.get() > 5 {
            Duration::from_secs(2000)
        } else {
            Duration::ZERO
        }
    });
    assert!(
        step.proceed.is_empty(),
        "a script cut by the bound starts nothing"
    );
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 7,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(NoAnswer::Failed)
                .text(PLUGIN)
                .expect("a held text"),
        }],
        "the cut script holds as the failed no answer"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a cut script asks the door nothing"
    );
    assert!(
        !x.ran_any(&format!("cat-file -s {COMMIT}:dist/hook/extra.js")),
        "the file past the bound is not even asked for its size: {:?}",
        x.ran
    );
}

/// The component cap is read as every other setting of the gate is: a
/// value the poll cannot read as a cap is no answer that any ask would
/// do. Every start of the tick stands held, named for the setting, and
/// the door is connected no once.
#[test]
fn an_unreadable_component_cap_holds_every_start() {
    let door = a_door("cap-unreadable", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let home = TestDir::new("cap-home");
    let step = the_gate_clocked(
        vec![start(9)],
        home.path(),
        &door,
        &[("TEHAS_PLUGIN_COMPONENT_MAX", "12mib")],
        &mut x,
        &no_elapsed,
    );
    assert!(
        step.proceed.is_empty(),
        "an unreadable cap lets no start through"
    );
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 9,
            plugin: "TEHAS_PLUGIN_COMPONENT_MAX".to_string(),
            text: "the gate cannot read the cap of TEHAS_PLUGIN_COMPONENT_MAX: \
                    it names no component cap the door could carry"
                .to_string(),
        }],
        "the unreadable cap holds every start, named for the setting"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a cap the poll cannot reads asks the door nothing"
    );
}

/// The record pair at the asker's end (H5): an answer that reported a
/// newly stored entry is noted under the plugin's own directory in the
/// instance's home, where the operator's user cannot write, and the
/// next tick's ask of the same component bytes carries it. The first
/// ask of a plugin carries nothing: there is nothing to carry yet.
#[test]
fn an_answer_that_stored_an_entry_is_recorded_and_the_next_ask_carries_it() {
    let home = TestDir::new("gate-record");
    served(home.path(), PLUGIN);
    let entry = CacheEntry {
        name: format!(
            "{}-0123456789abcdef.cwasm",
            tehas_core::sum::sha256_hex(COMPONENT)
        ),
        sha256: "ab".repeat(32),
    };
    let door = a_door(
        "gate-record",
        Script::Frame(Answer::Stored {
            returned: ALLOW.to_vec(),
            entry: entry.clone(),
        }),
    );
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_in(home.path(), vec![start(40)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "the storing answer allows as any other"
    );
    // The record stands in the plugin's own directory under the home.
    let record = home.path().join("plugins").join(PLUGIN).join("cache.json");
    let text = fs::read_to_string(&record).expect("the record of the entry stands");
    assert!(
        text.contains(&entry.name) && text.contains(&entry.sha256),
        "the record does not name the entry: {text}"
    );
    // The next tick's ask of the same bytes carries it.
    let step = the_gate_in(home.path(), vec![start(41)], &door, true, &mut x);
    assert_eq!(step.proceed, vec![0], "the recorded start proceeds");
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 2, "the door saw two asks");
    assert_eq!(
        asks[0].cache,
        Vec::new(),
        "the first ask carried a record of nothing"
    );
    assert_eq!(
        asks[1].cache,
        vec![entry.clone()],
        "the next ask carried no record"
    );
}

/// The record vouches for the compile, not the run: a door that sends
/// its word with the stored entry and then answers with a failed run
/// is still held as a run that gave no answer — and its entry still
/// reaches core's record, because the door kept the compile the word
/// named. The next tick's ask of these bytes carries it and never
/// waits on that compile again.
#[test]
fn the_entry_reported_before_a_failed_run_is_recorded_all_the_same() {
    let home = TestDir::new("gate-failed-record");
    served(home.path(), PLUGIN);
    let entry = CacheEntry {
        name: format!(
            "{}-fedcba9876543210.cwasm",
            tehas_core::sum::sha256_hex(COMPONENT)
        ),
        sha256: "cd".repeat(32),
    };
    let door = a_door(
        "gate-failed-record",
        Script::Reported(entry.clone(), Answer::Failed("the run failed".to_string())),
    );
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_in(home.path(), vec![start(40)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty() && step.held.len() == 1,
        "a failed run is held as no answer: {step:?}"
    );
    let record = home.path().join("plugins").join(PLUGIN).join("cache.json");
    let text = fs::read_to_string(&record).expect("the entry reached core despite the failed run");
    assert!(
        text.contains(&entry.name) && text.contains(&entry.sha256),
        "the record does not name the entry the door kept: {text}"
    );
    // The next tick carries it: the failed run cost the record nothing.
    let step = the_gate_in(home.path(), vec![start(41)], &door, true, &mut x);
    assert!(step.proceed.is_empty(), "the failed run still holds");
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 2, "the door saw two asks");
    assert_eq!(
        asks[1].cache,
        vec![entry.clone()],
        "the ask after the failed run carried no record"
    );
}

/// A record file that is no record is no record: the ask carries
/// nothing, and the gate still asks the door as it did before the
/// record was there. A plant of rubbish in the home costs a compile,
/// never a hold and never a deserialization.
#[test]
fn a_record_of_another_shape_is_carried_as_no_record() {
    let home = TestDir::new("gate-rubbish");
    served(home.path(), PLUGIN);
    fs::write(
        home.path().join("plugins").join(PLUGIN).join("cache.json"),
        "rubbish where a record stands",
    )
    .expect("the rubbish goes in");
    let door = a_door("gate-rubbish", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
    let step = the_gate_in(home.path(), vec![start(40)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "the unreadable record held the start"
    );
    let asks = door.asks.lock().expect("the asks");
    assert_eq!(asks.len(), 1, "the door was not asked");
    assert_eq!(
        asks[0].cache,
        Vec::new(),
        "a record that is no record was carried"
    );
}

/// A home can stand in a person's repository, which has no object and no
/// ref of the pin. A damaged `repo.git` is not asked there: that clean
/// answer would open the window for a plugin that was fetched.
#[test]
fn a_damaged_repo_git_in_a_repository_of_a_person_holds_every_start() {
    let harms: [fn(&Path); 3] = [
        |repo| fs::write(repo.join("HEAD"), "").expect("the head is empty"),
        |repo| fs::remove_file(repo.join("HEAD")).expect("the head is gone"),
        |repo| {
            fs::remove_dir_all(repo).expect("the repository is gone");
            fs::create_dir(repo).expect("an empty folder stands");
        },
    ];
    for (n, harm) in harms.into_iter().enumerate() {
        let home = TestDir::new("real-git-within");
        let door = a_door("real-git-within", Script::Bytes(ALLOW));
        let commit = real_repo(home.path(), &manifest_timed(true, 30));
        git_in(home.path(), &["init", "-q"]);
        let repo = home.path().join("plugins").join(PLUGIN).join("repo.git");
        git_in(&repo, &["update-ref", &fetch::keep_ref(&commit), &commit]);
        harm(&repo);
        let found = git_in(&repo, &["rev-parse", "--absolute-git-dir"]);
        assert_eq!(Path::new(&found), home.path().join(".git"));
        enablement_stands(home.path());
        let pins = format!("{PLUGIN}=https://law.example/guard@{commit}");
        let gs = grants_setting(PLUGIN);
        let gv = format!("{commit} product");
        let step = the_gate_real(
            home.path(),
            vec![start(7)],
            &door,
            &[("TEHAS_PLUGINS", pins.as_str()), (gs.as_str(), gv.as_str())],
        );
        assert!(step.proceed.is_empty(), "{n}: {:?}", step.skipped);
        assert_eq!(step.held.len(), 1, "{n}");
        assert!(
            step.held[0].text.contains("could not be made"),
            "{n}: {}",
            step.held[0].text
        );
    }
}
