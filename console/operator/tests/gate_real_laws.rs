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
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use tehas_core::plugin::door::door_sock_path;
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::exec::fake::{exited, fails, ok, Fake};
use tehas_core::plugin::exec::Done;
use tehas_core::plugin::gate::{Gated, NoAnswer};
use tehas_core::plugin::supervise;
use tehas_core::testdir::TestDir;
use tehas_core::testing::SYSTEMCTL_BIN;
use tehas_dispatch::decide::{Action, CycleStart, Decision, StartExtra};
use tehas_dispatch::gatestep::{poll_the_gate_with, GateHold, GateStep};
use tehas_operator::service::{cred_of, Peer, Service};
use tehas_operator::Operator;

mod door_keeper;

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
/// socket in a thread of its own, under the keeper's place. The keeper
/// stands over the place until the door's threads have ended their
/// writing: see `door_keeper`.
struct Door {
    service: Arc<Service>,
    keeper: door_keeper::Keeper,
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
        keeper: door_keeper::Keeper::new(service.clone(), keep),
        service,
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
    let manifest = manifest_text();
    x.on(&format!("cat-file -e {COMMIT}"), exited(0, "", ""));
    // The poll asks the size of each file before its bytes, as the
    // updater reads a file: a law that lets a file be read names both
    // answers.
    x.on(
        &format!("cat-file -s {COMMIT}:tehas-plugin.json"),
        ok(&manifest.len().to_string()),
    );
    x.on(
        &format!("cat-file blob {COMMIT}:tehas-plugin.json"),
        ok(&manifest),
    );
    x.on(
        &format!("cat-file -s {COMMIT}:{DRIVER}"),
        ok(&DRIVER_JS.len().to_string()),
    );
    x.on(&format!("cat-file blob {COMMIT}:{DRIVER}"), ok(DRIVER_JS));
    x.on(
        &format!("cat-file -s {COMMIT}:{ENTRY}"),
        ok(&entry.len().to_string()),
    );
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
    the_gate_at(home, &door_sock_path(door.keeper.path()), x, clock)
}

/// The same step against the door whose socket is `sock`.
fn the_gate_at(home: &Path, sock: &Path, x: &mut Fake, clock: &dyn Fn() -> Duration) -> GateStep {
    served(home, PLUGIN);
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
    // The host's grants for the pin: the gate reads them before it asks,
    // as every other run of the plugin's code does.
    v.insert(
        tehas_core::plugin::grants_setting(PLUGIN),
        format!("{COMMIT} product"),
    );
    poll_the_gate_with(
        home,
        Some(sock),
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

/// Pad `b` to `len` bytes with a component custom section: id 0, its
/// size in LEB128, a short name, then zeros. The bytes stay the very
/// component the door compiles; only the pad is added.
fn pad(b: &mut Vec<u8>, len: usize) {
    const NAME: &[u8] = b"vet-pad";
    fn leb(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let mut byte = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if n == 0 {
                return out;
            }
        }
    }
    let name = leb(NAME.len() as u64);
    for size_len in 1..=5 {
        // The size covers the name's length, the name and the zeros:
        // the section content whole, not the zeros alone.
        let Some(content) = len.checked_sub(b.len() + 1 + size_len) else {
            continue;
        };
        if content < name.len() + NAME.len() {
            continue;
        }
        if leb(content as u64).len() != size_len {
            continue;
        }
        b.push(0);
        b.extend(leb(content as u64));
        b.extend(name.clone());
        b.resize(len, 0);
        return;
    }
    unreachable!("no custom section reaches {len}");
}

/// The whole road for a componentize-js hook: the probe padded just past
/// the 8 MiB of a core module, listed and standing at the hook's entry,
/// is kept by the operator's vetting, then asked through the gate and
/// answered with its allow. Before the fix the road refused it three
/// times over: the vetting read, the audit's cap and the ask's module
/// set each held that one module to a core module's 8 MiB.
#[test]
fn an_enlarged_gate_component_is_vetted_asked_and_answers_allow() {
    let mut probe = PROBE.to_vec();
    pad(&mut probe, (8 << 20) + 4096);
    assert!(probe.len() > (8 << 20));
    // Vetting: the folder of the manifest's own words, the component at
    // the entry and nothing else the audit must keep.
    let d = TestDir::new("gate-real-enlarged-vet");
    fs::create_dir_all(d.path().join("dist/driver")).expect("the driver's place");
    fs::create_dir_all(d.path().join("dist/wasm")).expect("the wasm place");
    fs::write(d.path().join("tehas-plugin.json"), manifest_text()).expect("the manifest stands");
    fs::write(d.path().join(DRIVER), DRIVER_JS).expect("the driver stands");
    fs::write(d.path().join(ENTRY), &probe).expect("the component stands at the entry");
    let (_, failed) = tehas_operator::vet::folder(d.path())
        .expect("the folder reads")
        .json();
    assert_eq!(
        failed, 0,
        "vetting keeps the gate's component past a module's cap"
    );
    // The gate: the same bytes at the pinned commit, asked of the door
    // that stands, and its allow lets the start through.
    let door = open_door();
    let home = TestDir::new("gate-real-enlarged-ask");
    let mut x = a_fake(&probe);
    let step = the_gate(home.path(), &door, &mut x, &no_elapsed);
    assert_eq!(
        step.proceed,
        vec![0],
        "the door ran the component the size a componentize-js hook stands at: {:?}",
        step.held
    );
    assert_eq!(
        door.service.started(),
        1,
        "the door compiled and drove it, not a refusal by size"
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
    // The tick spends its bound after the pins are read and before the
    // ask: a clock already past the bound at the pins is the tick's own
    // bound spent while reading (a law of the dispatch side), not the
    // bound that forestalls the ask. The poll reads the clock at the
    // pins and again before each ask: the first reading is whole, the
    // second is past.
    let readings = std::cell::Cell::new(0u32);
    let step = the_gate(home.path(), &door, &mut x, &|| {
        readings.set(readings.get() + 1);
        if readings.get() <= 1 {
            Duration::ZERO
        } else {
            Duration::from_secs(2_000)
        }
    });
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

/// The lines of the two shipped units a user's own service manager cannot
/// honour: they name accounts, and a user manager runs every unit as its
/// own. Every other line stays as shipped, the whole sandbox with it. A
/// name here that no longer names a line of a shipped unit fails the load.
const DROPPED: [(&str, &str); 4] = [
    ("User", "a user manager starts a service as its own account"),
    ("Group", "and with that account's own group"),
    (
        "SocketUser",
        "a user manager makes the socket file as itself",
    ),
    (
        "SocketGroup",
        "nor can it hand the file to another account's group",
    ),
];

/// Every dropped name must still name a `key=` line of a shipped unit,
/// or the list above has quietly gone stale. Its own test runs the check
/// where no service manager stands: the four laws below skip where the
/// sandbox hides their place, and the guard must not skip with them.
fn check_dropped_name_keys() {
    let shipped = [
        include_str!("../../../host/plugins/tehas-op.socket"),
        include_str!("../../../host/plugins/tehas-op.service"),
    ];
    for (key, why) in DROPPED {
        assert!(
            shipped.iter().any(|t| t.lines().any(|l| l
                .trim_start()
                .split_once('=')
                .is_some_and(|(k, _)| k.trim_end() == key))),
            "{key} ({why}) names no line of the shipped units any more"
        );
    }
}

#[test]
fn the_dropped_lines_still_name_shipped_lines() {
    check_dropped_name_keys();
}

fn unit(words: &[&str]) -> bool {
    Command::new(SYSTEMCTL_BIN)
        .arg("--user")
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The operator's two units as `host/plugins` holds them, loaded in this
/// user's service manager under an id of this process, and gone with it.
struct Units {
    files: Vec<PathBuf>,
    socket: String,
    service: String,
    sock: PathBuf,
    keep: tempfile::TempDir,
}

impl Units {
    /// None where this host gives the test no service manager of its own,
    /// or no place the sandbox leaves in sight. `cap` is the text of the
    /// instance's `TEHAS_PLUGIN_COMPONENT_MAX`; None gives the default.
    fn load(nth: u8, cap: Option<&str>) -> Option<Units> {
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else {
            eprintln!("skipped: this session gives no runtime directory to the manager");
            return None;
        };
        let run = PathBuf::from(runtime);
        if !unit(&["show-environment"]) {
            eprintln!("skipped: no service manager of this user's answers here");
            return None;
        }
        let id = format!("{:07x}{nth:x}", std::process::id());
        let keep = tempfile::tempdir().expect("the instance's place");
        // The sandbox hides /tmp, /var/tmp, the homes and /run/user from
        // its units: a law whose place stood there would test the hiding,
        // not the units. Skip there, as a missing manager is skipped.
        if ["/tmp", "/var/tmp", "/home", "/root", "/run/user"]
            .iter()
            .any(|m| keep.path().starts_with(m))
        {
            eprintln!("skipped: the sandbox hides the law's place; run with TMPDIR elsewhere");
            return None;
        }
        let home = keep.path().join("home");
        let var = keep.path().join("var");
        let inst = keep.path().join("instance");
        let libexec = home.join("tehas/libexec");
        for dir in [&var.join("door"), &var.join("op"), &libexec, &inst] {
            fs::create_dir_all(dir).expect("a directory of the instance");
        }
        fs::set_permissions(var.join("op"), fs::Permissions::from_mode(0o700)).expect("0700");
        // A copy, not a symlink: a program reached through a link out of
        // the folders the sandbox leaves in sight ends 203/EXEC.
        let program = libexec.join("tehas-operator");
        fs::copy(env!("CARGO_BIN_EXE_tehas-operator"), &program)
            .expect("the program is in its place");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("the copy runs");
        let dir = run.join("systemd/user");
        fs::create_dir_all(&dir).expect("the manager's runtime units");
        let cap = cap
            .map(str::to_string)
            .unwrap_or_else(|| tehas_core::plugin::door::COMPONENT_MAX.to_string());
        // plugin_unit_text gives a tmpfs to a home outside the places
        // ProtectHome empties: the same case it uses, /home/* | /root |
        // /root/*, so the two renderers cannot drift.
        let tmpfs = match home.to_str() {
            Some(h) if !(h.starts_with("/home/") || h == "/root" || h.starts_with("/root/")) => {
                format!("TemporaryFileSystem={h}:ro")
            }
            _ => String::new(),
        };
        check_dropped_name_keys();
        let shipped = [
            (
                "socket",
                include_str!("../../../host/plugins/tehas-op.socket"),
            ),
            (
                "service",
                include_str!("../../../host/plugins/tehas-op.service"),
            ),
        ];
        let mut files = Vec::new();
        for (kind, text) in shipped {
            let text: String = text
                .lines()
                .filter(|l| {
                    !l.trim_start()
                        .split_once('=')
                        .is_some_and(|(k, _)| DROPPED.iter().any(|(key, _)| *key == k.trim_end()))
                })
                .map(|l| format!("{l}\n"))
                .collect::<String>()
                .replace("@ID@", &id)
                .replace("@UID@", &me().0.to_string())
                .replace("@HOME@", &home.display().to_string())
                .replace("@VAR@", &var.display().to_string())
                .replace("@INSTANCE@", &inst.display().to_string())
                .replace("@HOMETMPFS@", &tmpfs)
                .replace("@COMPONENT_MAX@", &cap);
            assert!(!text.contains('@'), "a placeholder is left: {text}");
            let file = dir.join(format!("tehas-op-{id}.{kind}"));
            fs::write(&file, text).expect("the unit is written");
            files.push(file);
        }
        let units = Units {
            files,
            socket: format!("tehas-op-{id}.socket"),
            service: format!("tehas-op-{id}.service"),
            sock: door_sock_path(&var.join("door")),
            keep,
        };
        assert!(unit(&["daemon-reload"]), "the units are read");
        Some(units)
    }
}

impl Drop for Units {
    fn drop(&mut self) {
        unit(&["stop", &self.socket, &self.service]);
        for f in &self.files {
            let _ = fs::remove_file(f);
        }
        unit(&["daemon-reload"]);
        unit(&["reset-failed", &self.service]);
        unit(&["reset-failed", &self.socket]);
    }
}

/// The whole path on a real service manager: it listens, the gate's ask
/// starts the operator, and the plugin's allow lets the start through. A
/// restart of the service alone, which is all the login user's rule and
/// install.sh do, brings the socket back after both were stopped.
#[test]
fn a_service_manager_hands_the_door_its_socket_and_the_gate_gets_its_answer() {
    let Some(units) = Units::load(1, None) else {
        return;
    };
    let allowed = |name: &str| {
        let home = TestDir::new(name);
        let step = the_gate_at(home.path(), &units.sock, &mut a_fake(PROBE), &no_elapsed);
        assert_eq!(step.proceed, vec![0], "held: {:?}", step.held);
    };
    assert!(unit(&["start", &units.socket]), "the socket starts");
    assert!(
        !unit(&["is-active", "--quiet", &units.service]),
        "nothing runs before the first ask"
    );
    allowed("gate-unit-first");
    assert!(
        unit(&["is-active", "--quiet", &units.service]),
        "the door stays up for the next ask"
    );

    assert!(unit(&["stop", &units.service, &units.socket]));
    let home = TestDir::new("gate-unit-down");
    let step = the_gate_at(home.path(), &units.sock, &mut a_fake(PROBE), &no_elapsed);
    assert!(
        step.proceed.is_empty(),
        "with both stopped the start is held"
    );

    assert!(unit(&["restart", &units.service]));
    allowed("gate-unit-restarted");
}

/// A crash loop as a service manager reports it, not as a stub words it: the
/// program dies at each start, systemd gives it up, and the detection that
/// raises the owners' alert says so. The gate holds meanwhile, and a program
/// that works again ends both, once the unit's start limit lets it start.
#[test]
fn a_crash_loop_on_a_service_manager_is_detected_and_holds_the_gate() {
    let Some(units) = Units::load(3, None) else {
        return;
    };
    let program = units.keep.path().join("home/tehas/libexec/tehas-operator");
    let ask = units.keep.path().join(SYSTEMCTL_BIN);
    script(&ask, &format!("exec {SYSTEMCTL_BIN} --user \"$@\""));
    let looping = || {
        let report = supervise::unit_status(&ask, &units.service).expect("systemd reports");
        supervise::crash_loop_at(&report)
    };
    fs::remove_file(&program).expect("the program goes");
    script(&program, "exit 1");
    assert!(unit(&["start", &units.socket]), "the socket starts");
    assert!(!looping(), "a unit no one asked is in no loop");
    let home = TestDir::new("gate-unit-loop");
    let step = the_gate_at(home.path(), &units.sock, &mut a_fake(PROBE), &no_elapsed);
    assert!(
        step.proceed.is_empty(),
        "a door that crashes lets nothing by"
    );
    let until = Instant::now() + Duration::from_secs(20);
    while !looping() {
        assert!(Instant::now() < until, "the loop is never detected");
        thread::sleep(Duration::from_millis(50));
    }

    fs::remove_file(&program).expect("the broken program goes");
    fs::copy(env!("CARGO_BIN_EXE_tehas-operator"), &program).expect("a good one");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).expect("it runs");
    assert!(
        !unit(&["restart", &units.service]),
        "inside the unit's interval systemd starts it no more"
    );
    // What the end of the interval does too.
    assert!(unit(&["reset-failed", &units.service, &units.socket]));
    assert!(unit(&["restart", &units.service]), "a start mends it");
    assert!(!looping(), "a unit that runs is in no loop");
    let home = TestDir::new("gate-unit-mended");
    let step = the_gate_at(home.path(), &units.sock, &mut a_fake(PROBE), &no_elapsed);
    assert_eq!(step.proceed, vec![0], "held: {:?}", step.held);
}

/// A shell script at `file` that runs `body`.
fn script(file: &Path, body: &str) {
    fs::write(file, format!("#!/bin/sh\n{body}\n")).expect("the script stands");
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("the script runs");
}

/// Before install.sh puts the program in place the socket unit is skipped,
/// so nothing listens and the gate is told at once that no door is there.
#[test]
fn with_no_program_installed_nothing_listens() {
    let Some(units) = Units::load(2, None) else {
        return;
    };
    fs::remove_file(units.keep.path().join("home/tehas/libexec/tehas-operator")).expect("it goes");
    unit(&["start", &units.socket]);
    assert!(!units.sock.exists(), "a door with no program listens");
}

/// A setting the door cannot read stops it before it listens, and the
/// unit's `RestartPreventExitStatus=78` keeps it stopped: the unit ends
/// `failed` with the settings exit still on it, no restart stands named,
/// and the gate lets nothing through meanwhile. Only a person with the
/// setting right starts it again. Take that line out of
/// `host/plugins/tehas-op.service` and this law is red: the unit then
/// restarts on its own until its start limit gives up.
#[test]
fn an_unreadable_component_cap_ends_the_door_failed_and_unrestarted() {
    let Some(units) = Units::load(4, Some("nonsense")) else {
        return;
    };
    assert!(unit(&["start", &units.service]), "the door starts");
    let ask = units.keep.path().join(SYSTEMCTL_BIN);
    script(&ask, &format!("exec {SYSTEMCTL_BIN} --user \"$@\""));
    let report = || supervise::unit_status(&ask, &units.service).expect("systemd reports");
    let until = Instant::now() + Duration::from_secs(20);
    while !report().failed {
        assert!(
            Instant::now() < until,
            "the failed door is never found failed"
        );
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        report().restarts,
        0,
        "78 prevents a restart, so none is named"
    );
    let main = Command::new(SYSTEMCTL_BIN)
        .args(["--user", "show", &units.service, "-p", "ExecMainStatus"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .expect("systemd answers");
    assert_eq!(
        String::from_utf8_lossy(&main.stdout).trim(),
        "ExecMainStatus=78",
        "the door ended on the exit for a setting it cannot read"
    );
    let home = TestDir::new("gate-unit-badcap");
    let step = the_gate_at(home.path(), &units.sock, &mut a_fake(PROBE), &no_elapsed);
    assert!(
        step.proceed.is_empty(),
        "a door stopped on its settings lets nothing by"
    );
}
