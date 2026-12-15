//! The gate of a cycle start asks the door: the poll asks the door once
//! before a cycle of a gated plugin starts, and no answer in any way starts
//! nothing (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2).
//! The door here is a fake of frames only: it reads each ask as the wire
//! reads it and answers as the law scripts it.

use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use tehas_core::hold::{Held as ReportHeld, Report, HELD_GATE};
use tehas_core::home::Home;
use tehas_core::plugin::door::{
    read_exact, read_head, write_frame, Answer, Ask, Cause, Grant, DOOR_SOCKET,
};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::exec::fake::{fails, ok, Fake};
use tehas_core::plugin::gate::{self, Gated, NoAnswer};
use tehas_core::plugin::MAX_DEFAULT;
use tehas_core::testdir::TestDir;
use tehas_dispatch::decide::{Action, CycleStart, Decision, StartExtra};
use tehas_dispatch::gatestep::{book_report, keep, poll_the_gate_with, GateHold, GateStep};
use tehas_dispatch::Settings;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PLUGIN: &str = "guard";
const DRIVER: &str = "dist/driver/main.js";
const ENTRY: &str = "dist/hook/before.js";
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
    json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": PLUGIN, "label": "Guard",
        "asks": asks, "driver": DRIVER, "timeout": timeout_secs, "hooks": hooks,
    })
    .to_string()
}

/// The instance's record that the plugin stands served: the gate reads
/// nothing of a plugin it does not read as served, so the laws that speak
/// of gating stand it first.
fn served(home: &Path, name: &str) {
    let dir = home.join("plugins").join(name);
    fs::create_dir_all(&dir).expect("the plugin's place");
    fs::write(dir.join("enablement.json"), Enablement::on().json())
        .expect("the record of served stands");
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
    /// run leaves nothing under the cargo tmp.
    _keep: TestDir,
}

fn a_door(name: &str, script: Script) -> Door {
    let keep = TestDir::new(name);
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
    let answer = match &script {
        Script::Bytes(b) => Some(Answer::Returned(b.to_vec())),
        Script::Frame(a) => Some(a.clone()),
        _ => None,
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
            // The run's channel follows the ask, and the real door takes it
            // before it answers. A door that ends the connection with it
            // unread breaks the asker's send, which reads as a crash.
            if read_exact(&mut stream, &mut [0u8; 1]).is_err() {
                continue;
            }
            if silent {
                // The door keeps the ask: no answer comes.
                thread::sleep(Duration::from_secs(5));
                continue;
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

/// The host's environment as the laws give it: the switch, the pins, the
/// door's socket.
fn vars(sock: &Path, on: bool) -> HashMap<String, String> {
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
    v.insert(
        "TEHAS_ADAPTER_SOCK_DIR".to_string(),
        sock.display().to_string(),
    );
    v
}

/// git answering for the pinned commit: its manifest, its driver (the
/// browser's JS) and the hook entry's component the gate ask must carry.
fn a_fake(manifest: &str) -> Fake {
    let mut x = Fake::new();
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        ok(manifest),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{DRIVER}"),
        ok("export function run(ctx) { return ctx; }"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{ENTRY}"),
        ok("(component)"),
    );
    x
}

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
    let settings = Settings::parse(&json!({}));
    let d = Decision {
        actions,
        ..Default::default()
    };
    let mut v = vars(&door.dir, on);
    for (k, val) in extra {
        v.insert((*k).to_string(), (*val).to_string());
    }
    poll_the_gate_with(
        home,
        &settings,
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
    }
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
        "the ask carries the manifest's grants the wire can carry"
    );
    assert_eq!(
        a.timeout_ms, 30_000,
        "the manifest's seconds ride the ask as the run's milliseconds"
    );
    assert_eq!(
        a.component, COMPONENT,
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
        // needs no such grace — the read must give up on its own — so the
        // law stands the poll's clock one second inside its bound: the
        // ask is not forestalled (the bound leaves it a second to live)
        // and its read ends at that second as the Late no answer, whether
        // or not the runner ever schedules the silent door again.
        let manifest = manifest_timed(true, 30);
        let mut x = a_fake(&manifest);
        let keep = TestDir::new(&format!("gate-no-{no:?}-home"));
        let step = if silent {
            the_gate_clocked(vec![start(40)], keep.path(), &door, &[], &mut x, &|| {
                Duration::from_secs(1_499)
            })
        } else {
            the_gate_clocked(
                vec![start(40)],
                keep.path(),
                &door,
                &[],
                &mut x,
                &no_elapsed,
            )
        };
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
    let settings = Settings::parse(&json!({}));
    let v = vars(&door.dir, true);
    let step = poll_the_gate_with(
        home.path(),
        &settings,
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
    assert!(
        entries.iter().all(|e| !(e.issue == 7 && e.lifted)),
        "the lift is spent in the book by the very poll that let its start \
         through, so no crash between the tick and the book can carry a \
         second start on the same lift"
    );
}

/// The lift is spent once it has carried a start: the next tick with the
/// door still down asks again, and no answer books the hold anew.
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

/// What the poll cannot read of the pinned commit gates nothing blind: a
/// pinned plugin whose manifest the poll cannot read at its pinned commit
/// starts as if it were not the gate's, since the poll cannot know whether
/// that manifest names the point before a cycle starts. It is never read
/// as an allow by the gate, and nothing of it reaches the door.
#[test]
fn an_unreadable_manifest_gates_nothing_and_never_reads_as_allow() {
    let door = a_door("manifest-blind", Script::Bytes(ALLOW));
    let mut x = Fake::new();
    // The pinned commit answers for the entry but not for the manifest:
    // git itself refuses the manifest blob.
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{ENTRY}"),
        ok("(component)"),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert_eq!(
        step.proceed,
        vec![0],
        "an unreadable manifest gates nothing"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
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

/// A lift carries a start only while its spend stands in the kept book:
/// the start that goes by with the door never asked stands on the lift
/// alone, so a lift whose spend the book could not record is no lift. Its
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
        "the unrecorded spend leaves the lift standing for a freer tick"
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
        asks[0].component, COMPONENT,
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

/// The asks run within the poll's own bound: past it, the ask that did not
/// run ends as the no answer it would have become — the Late one, holding —
/// and the door is never met with what could not be asked in time.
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
            Gated::Unavailable(NoAnswer::Late)
                .text(PLUGIN)
                .expect("a held text"),
            "the ask that did not run ends as the Late no answer it would have become"
        );
    }
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "an ask the bound forestalled never meets the door"
    );
    assert!(
        x.ran_any(&format!("cat-file blob {COMMIT}:tehas-plugin.json")),
        "the gating reads ran; it is the asking the bound stopped"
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
    let clock = || {
        let n = calls.get();
        calls.set(n + 1);
        if n == 0 {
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
