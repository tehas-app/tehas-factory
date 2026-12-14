//! The gate of a cycle start asks the door: the poll asks the door once
//! before a cycle of a gated plugin starts, and no answer in any way starts
//! nothing (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2).
//! The door here is a fake of frames only: it reads each ask as the wire
//! reads it and answers as the law scripts it.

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
use tehas_core::plugin::exec::fake::{fails, ok, Fake};
use tehas_core::plugin::gate::{self, Gated, NoAnswer};
use tehas_core::testdir::TestDir;
use tehas_dispatch::decide::{Action, CycleStart, Decision, StartExtra};
use tehas_dispatch::gatestep::{book_report, keep, poll_the_gate_with, GateHold, GateStep};
use tehas_dispatch::Settings;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PLUGIN: &str = "guard";
const DRIVER: &str = "dist/driver/main.js";
const COMPONENT: &[u8] = b"(component)";
const ALLOW: &[u8] = br#"{"api":1,"answer":"allow"}"#;
const REFUSE: &[u8] = br#"{"api":1,"answer":"refuse","why":"the disk is full"}"#;

/// The manifest of the pinned plugin: gated when it holds the hook at the
/// point, asked by the point's whole word as the manifest must.
fn manifest_of(gated: bool) -> String {
    let (asks, hooks) = if gated {
        (
            json!(["product", "hook:before:cycle.started"]),
            json!([{"at": "hook:before:cycle.started", "entry": "dist/hook/before.js"}]),
        )
    } else {
        (
            json!(["product", "hook:after:change.offered"]),
            json!([{"at": "hook:after:change.offered", "entry": "dist/hook/main.js"}]),
        )
    };
    json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": PLUGIN, "label": "Guard",
        "asks": asks, "driver": DRIVER, "timeout": 1, "hooks": hooks,
    })
    .to_string()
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

/// git answering for the pinned commit: its manifest and its driver.
fn a_fake(manifest: &str) -> Fake {
    let mut x = Fake::new();
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        ok(manifest),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{DRIVER}"),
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
    let settings = Settings::parse(&json!({}));
    let d = Decision {
        actions,
        ..Default::default()
    };
    let v = vars(&door.dir, on);
    poll_the_gate_with(
        home.path(),
        &settings,
        &d,
        1_700_000_000,
        &|k| v.get(k).cloned().unwrap_or_default(),
        x,
    )
}

fn number(ctx: &str) -> u64 {
    serde_json::from_str::<Value>(ctx).expect("the ctx reads")["item"]["number"]
        .as_u64()
        .expect("the ctx names its item")
}

/// A plugin that holds the point before a cycle starts is asked once, at
/// the door, before its start proceeds: the ask names the plugin, the
/// trigger, the item, the manifest's grants and time, and the component at
/// the pinned commit.
#[test]
fn a_cycle_start_of_a_plugin_holding_the_cycle_started_hook_asks_the_door_before_it_starts() {
    let door = a_door("gate-hook", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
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
        json!({"trigger": "gate", "item": {"number": 40}}).to_string(),
        "the ask says a gate ask of the item"
    );
    assert_eq!(
        a.grants,
        vec![Grant::Product],
        "the ask carries the manifest's grants the wire can carry"
    );
    assert_eq!(
        a.timeout_ms, 1_000,
        "the manifest's second is the run's time"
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
        let script = match no {
            NoAnswer::Down => Script::None,
            NoAnswer::Crashed => Script::Stopped,
            NoAnswer::Late => Script::Silent,
            NoAnswer::Busy => Script::Frame(Answer::Full),
            NoAnswer::Trapped => Script::Frame(Answer::Trapped(Cause::Memory)),
            NoAnswer::Failed => Script::Frame(Answer::Failed("the driver threw".to_string())),
            NoAnswer::Garbage => Script::Bytes(b"not an answer"),
        };
        let door = a_door(&format!("gate-no-{no:?}"), script);
        let mut x = a_fake(&manifest_of(true));
        let step = the_gate(vec![start(40)], &door, true, &mut x);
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
/// gated plugin per tick, however many of its starts the tick has.
#[test]
fn a_gate_allow_lets_the_start_proceed_and_asks_once_per_issue() {
    let door = a_door("gate-once", Script::Bytes(ALLOW));
    let mut x = a_fake(&manifest_of(true));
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
    let mut x = a_fake(&manifest_of(true));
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
    let settings = Settings::parse(&json!({}));
    let d = Decision {
        actions,
        ..Default::default()
    };
    let v = vars(&door.dir, on);
    poll_the_gate_with(
        home,
        &settings,
        &d,
        1_700_000_000,
        &|k| v.get(k).cloned().unwrap_or_default(),
        x,
    )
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

/// An unreadable manifest is no answer and never an allow (part 1.2): a
/// pinned plugin whose manifest the poll cannot read at its pinned commit
/// is gated blind, since the poll cannot know whether that manifest names
/// the point before a cycle starts. The start holds for want of the answer
/// the manifest cannot give, and the door is asked nothing of it.
#[test]
fn an_unreadable_manifest_holds_the_start_and_never_reads_as_allow() {
    let door = a_door("manifest-blind", Script::Bytes(ALLOW));
    let mut x = Fake::new();
    // The pinned commit answers for the driver but not for the manifest:
    // git itself refuses the manifest blob.
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        fails("fatal: not a valid object name"),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:{DRIVER}"),
        ok("(component)"),
    );
    let step = the_gate(vec![start(7)], &door, true, &mut x);
    assert!(
        step.proceed.is_empty(),
        "an unreadable manifest never reads as allow"
    );
    assert_eq!(
        step.held.len(),
        1,
        "the unreadable manifest holds the start"
    );
    assert_eq!(step.held[0].issue, 7, "the hold names the issue");
    assert_eq!(
        step.held[0].plugin, PLUGIN,
        "and the plugin whose manifest cannot be read"
    );
    assert_eq!(
        door.connects.load(Ordering::SeqCst),
        0,
        "a manifest the poll cannot read asks the door nothing"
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
    let mut x = a_fake(&manifest_of(true));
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
