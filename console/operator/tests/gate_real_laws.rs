//! The gate's ask on the real component path (the start gate of
//! docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2): the
//! poll's gate step against a door that stands — the operator's own
//! service on its own socket, compiling and driving what the gate sends
//! it. The fake-door laws of the dispatch side read the ask as the wire
//! reads it; these read it as the door does: a component the door cannot
//! compile answers no gate, and only bytes the door can run and drive
//! answer one.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::json;

use tehas_core::features::ADAPTER_SOCK_VAR;
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::exec::fake::{exited, fails, ok, Fake};
use tehas_core::plugin::exec::Done;
use tehas_core::plugin::gate::{Gated, NoAnswer};
use tehas_core::testdir::TestDir;
use tehas_dispatch::decide::{Action, CycleStart, Decision, StartExtra};
use tehas_dispatch::gatestep::{poll_the_gate_with, GateHold, GateStep};
use tehas_dispatch::Settings;
use tehas_operator::service::{cred_of, Peer, Service};
use tehas_operator::Operator;

/// The gate probe: one component of the plugin world that compiles,
/// links every port the door links, and whose driver answers the one
/// gate allow this repository's schema gives, reading nothing of the ctx
/// and keeping no answer to its host calls. It is committed compiled,
/// the way the file at a plugin's hook entry stands in its commit, and
/// the law hands the door these very bytes: no law here compiles text at
/// test time, and nothing stands between these bytes and the shipped
/// door's own component loader. The text source sits beside it, at
/// `service_laws/probe.wat`, for the reader of the fixture alone.
const PROBE: &[u8] = include_bytes!("service_laws/probe.wasm");
/// The browser's script: what a manifest's driver names, and what no
/// door can compile.
const DRIVER_JS: &str = "export function run(ctx) { return ctx; }";

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PLUGIN: &str = "guard";
const DRIVER: &str = "dist/driver/main.js";
const ENTRY: &str = "dist/wasm/before.wasm";

/// The manifest of the pinned plugin: gated, holding the point, its hook
/// naming the entry the door must be able to run, and carrying that
/// entry as a module in its own list: the one dist file vetting admits
/// at an install, and the one kind the door compiles.
fn manifest_text() -> String {
    json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": PLUGIN, "label": "Guard",
        "asks": ["product", "hook:before:cycle.started"],
        "driver": DRIVER, "timeout": 30,
        "hooks": [{"at": "hook:before:cycle.started", "entry": ENTRY}],
        "wasm": {"gate": {"path": ENTRY}},
    })
    .to_string()
}

/// The instance's record that the plugin stands served: the enablement
/// of the instance and the fetch's own state, ready at the pin: the gate
/// reads the same readiness every other run of the plugin's code wants.
fn served(home: &Path, name: &str) {
    let dir = home.join("plugins").join(name);
    fs::create_dir_all(&dir).expect("the plugin's place");
    fs::write(dir.join("enablement.json"), Enablement::on().json())
        .expect("the record of served stands");
    fs::write(
        dir.join("state.json"),
        tehas_core::plugin::state::State::new(tehas_core::plugin::state::Word::Ready, COMMIT)
            .json(),
    )
    .expect("the record of ready stands");
}

/// A door that stands: the operator's own service, accepting on its own
/// socket in a thread of its own, under the keeper's place.
struct Door {
    service: Arc<Service>,
    sock_dir: PathBuf,
    _keep: tempfile::TempDir,
}

fn open_door() -> Door {
    let keep = tempfile::tempdir().expect("the instance's place");
    let path = keep.path().join("op.sock");
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let (uid, gid) = me();
    let op = keep.path().join("var/op");
    fs::create_dir_all(&op).expect("the operator's directory");
    fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("the door's own 0700");
    let service = Arc::new(Service::new(
        Operator::new(4).expect("an operator"),
        Peer::new(uid, "law".to_string(), "lawgrp".to_string(), gid),
        String::new(),
        op,
    ));
    let door = service.clone();
    thread::spawn(move || {
        let _ = door.serve(&listener);
    });
    Door {
        service,
        sock_dir: keep.path().to_path_buf(),
        _keep: keep,
    }
}

/// Our uid and gid, as the door reads a peer's: the kernel's record of
/// the live process.
fn me() -> (u32, u32) {
    let (_ours, theirs) = UnixStream::pair().expect("a connection");
    let cred = cred_of(&theirs).expect("the kernel reads its peer");
    (cred.uid, cred.gid)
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

/// git answering for the pinned commit as a fetched one does: the commit
/// itself, its manifest, its browser driver and the hook entry, standing
/// in for the compiled module at the path the hook names.
fn a_fake(entry: &[u8]) -> Fake {
    let mut x = Fake::new();
    x.on(&format!("cat-file -e {COMMIT}"), exited(0, "", ""));
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        ok(&manifest_text()),
    );
    x.on(&format!("cat-file blob {COMMIT}:{DRIVER}"), ok(DRIVER_JS));
    x.on(
        &format!("cat-file blob {COMMIT}:{ENTRY}"),
        Done {
            ok: true,
            exit: Some(0),
            out: entry.to_vec(),
            err: String::new(),
        },
    );
    x
}

/// One gate step of one start, of the law's home and the standing door,
/// with the poll's own clock given.
fn the_gate(home: &Path, door: &Door, x: &mut Fake, clock: &dyn Fn() -> Duration) -> GateStep {
    served(home, PLUGIN);
    let settings = Settings::parse(&json!({}));
    let d = Decision {
        actions: vec![start(40)],
        ..Default::default()
    };
    let mut v = HashMap::new();
    v.insert("TEHAS_PLUGIN".to_string(), "on".to_string());
    v.insert(
        "TEHAS_PLUGINS".to_string(),
        format!("{PLUGIN}=https://law.example/guard@{COMMIT}"),
    );
    v.insert(
        ADAPTER_SOCK_VAR.to_string(),
        door.sock_dir.display().to_string(),
    );
    // The host's grants for the pin: the gate reads them before it asks,
    // as every other run of the plugin's code does.
    v.insert(
        tehas_core::plugin::grants_setting(PLUGIN),
        format!("{COMMIT} product"),
    );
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

fn no_elapsed() -> Duration {
    Duration::ZERO
}

/// The whole path, run whole: the gate reads the hook's entry at the
/// pinned commit, sends its bytes as the ask's component, the door
/// compiles them, links the world and drives them, and the allow the
/// driver answers lets the start through. The run's channel, served the
/// refusal of every call, answers the probe's host call and the run ends
/// on its own — the gate run answers from its own code.
#[test]
fn the_gate_sends_the_hooks_component_the_door_compiles_drives_and_answers() {
    let door = open_door();
    let home = TestDir::new("gate-real-allow");
    let mut x = a_fake(PROBE);
    let step = the_gate(home.path(), &door, &mut x, &no_elapsed);
    assert_eq!(
        step.proceed,
        vec![0],
        "the door ran the sent component and its driver answered allow"
    );
    assert!(step.held.is_empty() && step.refused.is_empty());
    assert_eq!(
        door.service.started(),
        1,
        "the door compiled and drove the component the gate sent"
    );
    assert!(
        x.ran_any(&format!("cat-file blob {COMMIT}:{ENTRY}")),
        "the hook's entry was read at the pinned commit: {:?}",
        x.ran
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{DRIVER}")),
        "the browser's driver stayed on the page: {:?}",
        x.ran
    );
}

/// The contrast the finding names: the manifest's driver is the browser's
/// JS, and a door that is given JS has nothing to compile. Such an ask
/// ends as the failed no answer, the start holds, and the door starts no
/// run — the `started` counter that moves only past a compiled component
/// stays at none, so no browser script ever stands run.
#[test]
fn a_gate_ask_carrying_the_drivers_js_compiles_to_nothing_and_starts_no_run() {
    let door = open_door();
    let home = TestDir::new("gate-real-js");
    // The hook entry itself now holds the browser's script: the only way
    // JS can reach the door, and the way the gate must never send.
    let mut x = a_fake(DRIVER_JS.as_bytes());
    let step = the_gate(home.path(), &door, &mut x, &no_elapsed);
    assert!(
        step.proceed.is_empty(),
        "nothing that will not compile lets a start through"
    );
    assert!(
        step.refused.is_empty(),
        "a door that cannot compile refuses nothing"
    );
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
        "the component the door cannot compile holds as the failed no answer"
    );
    assert_eq!(
        door.service.started(),
        0,
        "no bytes that are no component ever start a run"
    );
}

/// An entry the pinned commit does not answer for never reaches the door
/// at all: the failed no answer holds the start, and the standing door
/// compiles and starts nothing of a plugin whose code it cannot be given.
#[test]
fn a_gate_ask_with_no_entry_to_send_leaves_the_standing_door_idle() {
    let door = open_door();
    let home = TestDir::new("gate-real-missing");
    let mut x = a_fake(PROBE);
    x.on(
        &format!("cat-file blob {COMMIT}:{ENTRY}"),
        fails("fatal: not a valid object name"),
    );
    let step = the_gate(home.path(), &door, &mut x, &no_elapsed);
    assert!(
        step.proceed.is_empty(),
        "no code to send lets no start through"
    );
    assert!(step.refused.is_empty());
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
        door.service.started(),
        0,
        "the door is never given a run for an entry that is not there"
    );
}

/// The poll's own bound stands before the real door too: past it, the
/// ask that did not run ends as the Late no answer, and the door that
/// stands ready on its socket is given nothing — a bound is only a bound
/// if it keeps even a willing door from being asked.
#[test]
fn past_the_polls_bound_the_standing_door_is_asked_nothing() {
    let door = open_door();
    let home = TestDir::new("gate-real-bound");
    let mut x = a_fake(PROBE);
    let step = the_gate(home.path(), &door, &mut x, &|| Duration::from_secs(2_000));
    assert!(
        step.proceed.is_empty(),
        "past the bound no ask went, so no start goes"
    );
    assert_eq!(
        step.held,
        vec![GateHold {
            action: 0,
            issue: 40,
            plugin: PLUGIN.to_string(),
            text: Gated::Unavailable(NoAnswer::Late)
                .text(PLUGIN)
                .expect("a held text"),
        }],
        "the ask the bound forestalled ends as the Late no answer"
    );
    assert_eq!(
        door.service.started(),
        0,
        "a bound poll leaves even a standing door unasked"
    );
    assert!(
        !x.ran_any(&format!("cat-file blob {COMMIT}:{ENTRY}")),
        "past the bound the component is not even read: {:?}",
        x.ran
    );
}
