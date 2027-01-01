//! The door every ask of a run passes (spec 10.5 and 10.10, parts 1.2
//! and 1.4): the peer check on the kernel's own credentials, the socket
//! and its directory, the cap that reuses the operator's slots, the
//! keyed ask that ties every answer to its ask, and the endings the
//! door produces for a run that never answered. A law drives the door
//! through a client of its own, on the door's socket or a pair of
//! connected ones, and reads the endings the way `crate::ask` reads
//! them: nothing that is no answer may read as one.

use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use tehas_core::plugin::channel::{read_frame, Answer, Call, ChatAnswer, Frame, Reply};
use tehas_core::plugin::door::{self, write_frame, Ended, Grant};
use tehas_core::plugin::gate::{Gated, NoAnswer};
use tehas_operator::ask::{ask, connect, gate_of};
use tehas_operator::rundirs::RunDirs;
use tehas_operator::service::{
    self, accepts, Answer as DoorAnswer, Ask, Code, CompileHold, Cred, Peer, Service, Stopped,
    DOOR_REFUSALS, REFUSALS,
};
use tehas_operator::Operator;

use crate::door_keeper;

/// The probe, committed compiled as the plugin's entry bytes stand in a
/// commit: it imports every port the door links, exports each again, and
/// its driver asks `git.head` before answering the gate allow, so a law
/// can hold a run inside that one host call. The door audits the bytes
/// of a component ask before it compiles them, so the asks carry the
/// binary and not the text; the source stands beside it at
/// `service_laws/probe.wat`, for the reader of the fixture alone.
const PROBE: &[u8] = include_bytes!("../service_laws/probe.wasm");

/// The gate's allow, as the probe's driver answers it.
const ALLOW: &[u8] = br#"{"api":1,"answer":"allow"}"#;

/// The sha the scripted core answers `git.head` with.
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// The run's ctx, a gate's own.
const CTX: &str = r#"{"trigger":"gate"}"#;

/// The repository of a plugin that keeps files.
const REPO: &str = "https://code.example.org/acme/law";

// The peer, as the kernel of this process holds it.

/// Our uid and gid, read as the door reads a peer's: the kernel's record
/// of the live process.
fn me() -> (u32, u32) {
    let (_ours, theirs) = UnixStream::pair().expect("a connection");
    let cred = service::cred_of(&theirs).expect("the kernel reads its peer");
    (cred.uid, cred.gid)
}

/// The peer the door of a law admits: this process, with its own group.
fn my_peer() -> Peer {
    let (uid, gid) = me();
    Peer::new(uid, "law".to_string(), "lawgrp".to_string(), gid)
}

/// A group id this process is not.
fn foreign_gid() -> u32 {
    let (_, gid) = me();
    let mut at = 400_000u32;
    while gid == at {
        at += 1;
    }
    at
}

// The scripted core side of a run's channel.

/// How one law's ask of the door came back.
type Asked = Result<Vec<u8>, Stopped>;

/// What the scripted core side of a run was sent.
type Seen = Arc<Mutex<Vec<Frame>>>;

/// What the scripted core does with the next call it is sent.
#[derive(Clone, Copy)]
enum Script {
    /// Answers it at once.
    Say,
    /// Takes it, holds it until the law releases, then answers it.
    Hold,
}

/// A door the law can release: every held call waits here.
#[derive(Clone)]
struct Release(Arc<(Mutex<bool>, Condvar)>);

impl Release {
    fn new() -> Release {
        Release(Arc::new((Mutex::new(false), Condvar::new())))
    }

    fn hold(&self) {
        let (lock, cv) = &*self.0;
        let mut held = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !*held {
            held = cv.wait(held).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn go(&self) {
        let (lock, cv) = &*self.0;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        cv.notify_all();
    }
}

/// The core's end of a run's channel: it answers every call with the
/// head sha and a chat with a short text, holds each scripted `Hold`
/// until the release, and records every frame it was sent.
fn core_side(
    scripts: Vec<Script>,
    release: Release,
    mut theirs: UnixStream,
    seen: Arc<Mutex<Vec<Frame>>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut scripts: VecDeque<Script> = scripts.into();
        while let Ok(frame) = read_frame(&mut theirs) {
            seen.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(frame.clone());
            if matches!(scripts.pop_front(), Some(Script::Hold)) {
                release.hold();
            }
            let said = match frame.call {
                Call::Chat => Answer::Chat(ChatAnswer {
                    text: "ok".to_string(),
                    tokens: 1,
                }),
                _ => Answer::Text(SHA.to_string()),
            };
            let body = Reply::Answer(said)
                .encode(frame.call)
                .expect("the script's reply");
            let answer = Frame {
                call: frame.call,
                id: frame.id,
                body,
            };
            let _ = theirs.write_all(&answer.encode().expect("a frame"));
        }
    })
}

// The door and its asks.

/// A door serving its own socket in a thread of its own, with the
/// operator's own directory ready under the keeper's place for it to
/// build runs in; the keeper holds both, and stands over the place
/// until the door's threads have ended their writing.
fn open_door(
    operator: Operator,
    peer: Peer,
    group_text: String,
) -> (Arc<Service>, PathBuf, door_keeper::Keeper) {
    open_door_at(operator, peer, group_text, door::COMPONENT_MAX)
}

/// The same door at the component cap its instance names, for the law
/// of the frame bound the setting gives.
fn open_door_at(
    operator: Operator,
    peer: Peer,
    group_text: String,
    component_max: usize,
) -> (Arc<Service>, PathBuf, door_keeper::Keeper) {
    open_door_that_looks(operator, peer, group_text, component_max, Box::new(|| {}))
}

/// The same door with its look before each run.
fn open_door_that_looks(
    operator: Operator,
    peer: Peer,
    group_text: String,
    component_max: usize,
    look: Box<dyn Fn() + Send + Sync>,
) -> (Arc<Service>, PathBuf, door_keeper::Keeper) {
    let keep = tempfile::tempdir().expect("the instance's place");
    let path = keep.path().join("op.sock");
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let op = op_dir(keep.path());
    let mut service = Service::new_at(operator, peer, group_text, op, component_max);
    service.set_before_run(look);
    let service = Arc::new(service);
    let door = service.clone();
    thread::spawn(move || {
        let _ = door.serve(&listener);
    });
    (
        service.clone(),
        path,
        door_keeper::Keeper::new(service, keep),
    )
}

/// One ask of the door: the probe's bytes, this plugin, these grants.
/// The asker's roots carry nothing the door does not overwrite: the run's
/// `/out` and `/work` are the door's to build.
fn law_ask(plugin: &str, key: u64) -> Ask {
    let mut a = Ask::new(
        plugin.to_string(),
        vec![Grant::Product, Grant::History, Grant::Model { tokens: 100 }],
        30_000,
        CTX.to_string(),
        PROBE.to_vec(),
    );
    a.key = key;
    a.id = 1;
    a
}

/// The operator's own directory for a law's door, standing under `keep`
/// at 0700 as the instance's bootstrap makes it.
fn op_dir(keep: &Path) -> PathBuf {
    let op = keep.join("var/op");
    fs::create_dir_all(&op).expect("the operator's directory");
    fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("the door's own 0700");
    op
}

/// One full ask of the door, on a connection of its own: the asker's
/// answer, and the frames its channel's core side was sent. The core
/// side answers as `scripts` says; a `Hold` stays held until `go`.
fn ask_the_door(
    path: &Path,
    a: &Ask,
    scripts: Vec<Script>,
    release: &Release,
    limit: Duration,
) -> (Asked, Seen) {
    let mut stream = UnixStream::connect(path).expect("the door's socket");
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    let seen = Arc::new(Mutex::new(Vec::new()));
    // The core side ends on its own once the door end of the channel
    // closes and its held calls are released; no law needs its joining.
    drop(core_side(scripts, release.clone(), theirs, seen.clone()));
    let answer = ask(&mut stream, a, &ours, limit);
    drop(ours);
    (answer, seen)
}

/// One full ask read the way an asker that keeps records reads it: the
/// receipt, whose `entry` is the door's report of a compile it newly
/// stored (H5). The law that carries a record on its second ask asks
/// through this.
fn ask_the_door_receipt(
    path: &Path,
    a: &Ask,
    scripts: Vec<Script>,
    release: &Release,
    limit: Duration,
) -> (Result<door::Receipt, Stopped>, Seen) {
    let mut stream = UnixStream::connect(path).expect("the door's socket");
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    let seen = Arc::new(Mutex::new(Vec::new()));
    drop(core_side(scripts, release.clone(), theirs, seen.clone()));
    let answer = door::ask_receipt_at(&mut stream, a, &ours, limit, door::COMPONENT_MAX);
    drop(ours);
    (answer, seen)
}

/// What one ask of `ask_the_door_report` came back with: the receipt
/// and, beside it, the entry the door reported when it stored one —
/// seen even when the run itself failed, passed its time or crashed.
struct Reported {
    receipt: Result<door::Receipt, Stopped>,
    reported: Option<door::CacheEntry>,
}

/// One full ask read the way the gate's asker reads it. `compile_bound`
/// is the door's compile given its own bound: with it, the run's
/// `limit` starts at the door's word that the component is ready, not
/// at the ask.
fn ask_the_door_report(
    path: &Path,
    a: &Ask,
    scripts: Vec<Script>,
    release: &Release,
    limit: Duration,
    compile_bound: Option<Duration>,
) -> Reported {
    let mut stream = UnixStream::connect(path).expect("the door's socket");
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    let seen = Arc::new(Mutex::new(Vec::new()));
    drop(core_side(scripts, release.clone(), theirs, seen.clone()));
    let answer = door::ask_report_at(
        &mut stream,
        a,
        &ours,
        limit,
        door::COMPONENT_MAX,
        compile_bound,
    );
    drop(ours);
    Reported {
        receipt: answer.0,
        reported: answer.1,
    }
}

/// Wait until `test` holds, or fail: a law never spins forever.
fn wait_until(label: &str, test: impl Fn() -> bool) {
    let start = Instant::now();
    while !test() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{label} never held"
        );
        thread::yield_now();
    }
}

/// Waits until one compile runs and the door has freed its plugin's
/// place, as it does at its own bound. Both a taken plugin's place and a
/// taken compile's place answer `Full`; from here only the second can.
fn place_freed_under_its_compile(service: &Service) {
    wait_until("the compile stands and its plugin's place is free", || {
        service.compiling() == 1 && service.plugins_held() == 0
    });
    // The asks that follow are answered from the caps, not at this bound,
    // however slow the machine is.
    service.set_compile_wait(Duration::from_secs(30));
}

/// `ask` is met busy at once while the compiles are held. It is asked five
/// times and the quickest answer counts: a busy machine may slow one, and a
/// door that waits before it answers slows them all. Each ask starts when
/// the one before has given its plugin's place back, or that taken place
/// would answer in the compile's stead.
fn met_busy(
    service: &Service,
    hold: &CompileHold,
    path: &Path,
    release: &Release,
    what: &str,
    ask: impl Fn(u64) -> Ask,
) {
    let places = service.plugins_held();
    let mut quickest = Duration::MAX;
    for n in 0..5 {
        wait_until("the place of the ask before is free", || {
            service.plugins_held() == places
        });
        let ask = ask(n);
        let at = Instant::now();
        let (answer, _seen) = ask_the_door(
            path,
            &ask,
            vec![Script::Say],
            release,
            Duration::from_secs(30),
        );
        let took = at.elapsed();
        assert!(
            matches!(answer, Err(Stopped::Ended(Ended::Full))),
            "{what} was not met busy: {answer:?}"
        );
        assert!(
            hold.stands(),
            "the hold on the compiles ran out, so the law read nothing: {took:?}"
        );
        assert!(
            took < Duration::from_secs(10),
            "a busy answer took {took:?}"
        );
        quickest = quickest.min(took);
    }
    assert!(
        quickest < Duration::from_millis(250),
        "no busy answer came at once, the quickest of five took {quickest:?}"
    );
}

// The peer: a wrong user and a peer without the group never start a run.

#[test]
fn a_wrong_user_is_refused_before_the_run() {
    let (uid, gid) = me();
    // The table of the check, on the kernel's numbers: any uid but the
    // instance's login user is refused, whoever its group is.
    for foreign in [0, uid.wrapping_add(1), uid.wrapping_add(100_000), u32::MAX] {
        let cred = Cred {
            uid: foreign,
            gid,
            pid: 4242,
        };
        assert_eq!(
            accepts(&cred, &my_peer(), ""),
            Err(REFUSALS[1]),
            "uid {foreign} passed the check"
        );
    }
    // The door itself: a peer of another uid gets the refusal, and no
    // run starts, thread or slot. The door closes on its refusal, which
    // can beat the asker's own writes: the ask ends refused all the same.
    let keep = tempfile::tempdir().expect("the instance's place");
    let service = Arc::new(Service::new(
        Operator::new(4).expect("an operator"),
        Peer::new(
            uid.wrapping_add(100_000),
            "law".to_string(),
            "lawgrp".to_string(),
            gid,
        ),
        String::new(),
        op_dir(keep.path()),
    ));
    let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
    let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
    let a = law_ask("law", 11);
    let door = service.clone();
    let handle = thread::spawn(move || door.handle(&mut door_end));
    let answer = ask(&mut asker, &a, &ours, Duration::from_secs(10));
    handle.join().expect("the door answered");
    let Err(Stopped::Peer(why)) = answer else {
        panic!("the wrong user got further: {answer:?}");
    };
    assert_eq!(why, REFUSALS[1], "{why}");
    let stopped = Stopped::Peer(why);
    assert_eq!(
        gate_of(Err(&stopped)),
        Gated::Unavailable(NoAnswer::Down),
        "a refused peer must hold the gate"
    );
    assert_eq!(service.started(), 0, "a refused peer started a run");
    assert_eq!(service.running(), 0, "the door holds a refused run");
}

#[test]
fn a_peer_without_the_instance_group_is_refused() {
    let (uid, gid) = me();
    let foreign = foreign_gid();
    let want = Peer::new(uid, "law".to_string(), "lawgrp".to_string(), foreign);
    // The table of the check, over the group: the instance's group as
    // the peer's own admits, the group file giving it to the login user
    // admits, and without either, nothing does. A peer with no process
    // behind it is refused first.
    assert_eq!(
        accepts(
            &Cred {
                uid,
                gid: foreign,
                pid: 7,
            },
            &want,
            ""
        ),
        Ok(()),
        "the group as the peer's own must admit"
    );
    assert_eq!(
        accepts(
            &Cred { uid, gid, pid: 7 },
            &want,
            &format!("lawgrp:x:{foreign}:law")
        ),
        Ok(()),
        "the group file must admit the login user it lists"
    );
    assert_eq!(
        accepts(&Cred { uid, gid, pid: 7 }, &want, ""),
        Err(REFUSALS[2]),
        "a peer without the group passed"
    );
    assert_eq!(
        accepts(
            &Cred {
                uid,
                gid: foreign,
                pid: 0,
            },
            &want,
            ""
        ),
        Err(REFUSALS[0]),
        "a peer with no process behind it passed"
    );
    // The credentials the door reads are the live ones: our own socket,
    // read back through the kernel, names this process.
    let (asker, door_end) = UnixStream::pair().expect("a connection");
    let cred = service::cred_of(&door_end).expect("the kernel reads its peer");
    assert_eq!(cred.uid, uid, "the kernel named another uid");
    assert_eq!(cred.gid, gid, "the kernel named another gid");
    assert_eq!(
        cred.pid,
        std::process::id(),
        "the kernel named another process"
    );
    drop(asker);
    drop(door_end);
    // The door itself. It closes on its refusal, which can beat the
    // asker's own writes: the ask ends refused all the same.
    let keep = tempfile::tempdir().expect("the instance's place");
    let service = Arc::new(Service::new(
        Operator::new(4).expect("an operator"),
        Peer::new(uid, "law".to_string(), "lawgrp".to_string(), foreign),
        String::new(),
        op_dir(keep.path()),
    ));
    let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
    let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
    let a = law_ask("law", 12);
    let door = service.clone();
    let handle = thread::spawn(move || door.handle(&mut door_end));
    let answer = ask(&mut asker, &a, &ours, Duration::from_secs(10));
    handle.join().expect("the door answered");
    let Err(Stopped::Peer(why)) = answer else {
        panic!("a peer without the group got further: {answer:?}");
    };
    assert_eq!(why, REFUSALS[2], "{why}");
    let stopped = Stopped::Peer(why);
    assert_eq!(
        gate_of(Err(&stopped)),
        Gated::Unavailable(NoAnswer::Down),
        "a peer without the group must hold the gate"
    );
    assert_eq!(service.started(), 0, "a refused peer started a run");
    assert_eq!(service.running(), 0, "the door holds a refused run");
}

/// The `/etc/group` table of the check, the adapter host's rule: only
/// the one row of the instance's group name, its id as given, and the
/// login user among its members, admits a peer that is not of the group
/// itself. A list that is missing, doubled, malformed or of another id,
/// and a member that is no exact name of the user, hold nobody.
#[test]
fn the_group_file_admits_only_the_login_user_of_the_one_right_row() {
    let (uid, gid) = me();
    let foreign = foreign_gid();
    let want = Peer::new(uid, "law".to_string(), "lawgrp".to_string(), foreign);
    // The peer is the login user but of no group the file need name.
    let cred = Cred { uid, gid, pid: 7 };
    for admits in [
        format!("lawgrp:x:{foreign}:law"),
        format!("lawgrp:x:{foreign}:other,law,other2"),
        format!("other:x:{}:nobody\nlawgrp:x:{foreign}:law", foreign + 1),
    ] {
        assert_eq!(
            accepts(&cred, &want, &admits),
            Ok(()),
            "{admits} must admit"
        );
    }
    for refuses in [
        String::new(),
        format!("lawgrp:x:{foreign}:other"),
        format!("lawgrp:x:{foreign}:other\nlawgrp2:x:{foreign}:law"),
        format!("lawgrp:x:{}:law", foreign + 1),
        format!("lawgrp:x:{foreign}:law\nlawgrp:x:{foreign}:other"),
        format!("lawgrp:x:{foreign}:"),
        format!("lawgrp:x:{foreign}:la"),
        format!("lawgrp:x:{foreign}:lawy"),
        "lawgrp:x:numbers:law".to_string(),
        format!("lawgrp:x:{foreign}: law"),
    ] {
        assert_eq!(
            accepts(&cred, &want, &refuses),
            Err(REFUSALS[2]),
            "{refuses} must refuse"
        );
    }
}

// The door's listener arrives on its own standard input, the way a
// systemd `StandardInput=socket` unit gives one: what is no listening
// socket stops the door before it listens, with a named reason and the
// exit no unit would restart on, and what is one serves.

/// The door's own program, started the way its command is started: on
/// the given standard input, with the login user named to it, its
/// answer going to a pipe the law reads. The folder it reads of itself is
/// the caller's to hold while the door runs.
fn door_on_stdin(stdin: Stdio) -> (Child, tempfile::TempDir) {
    let held = tempfile::tempdir().expect("the process's folder");
    tehas_core::testing::held_process(held.path());
    (door_as(stdin, Some(held.path())), held)
}

/// The same with the folder the door reads of itself, or None for the
/// kernel's own.
fn door_as(stdin: Stdio, process: Option<&Path>) -> Child {
    let mut door = Command::new(env!("CARGO_BIN_EXE_tehas-operator"));
    match process {
        Some(at) => door.env("TEHAS_TEST_OPERATOR_PROCESS", at),
        None => door.env_remove("TEHAS_TEST_OPERATOR_PROCESS"),
    };
    door.arg("service")
        .stdin(stdin)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env("TEHAS_OPERATOR_LOGIN_UID", me().0.to_string())
        .spawn()
        .expect("the door's program starts")
}

/// The door's program takes no job where its own protections are not in
/// force, or cannot be read: it ends with 77 before it looks at its socket,
/// and says why and the ways out. With the kernel's own folder too, as the
/// tests run in the host's network.
#[test]
fn a_door_without_its_protections_takes_no_job() {
    let keep = tempfile::tempdir().expect("the process's folder");
    let of = |file: &str, text: &str| {
        let at = keep.path().join(file.replace('/', "-"));
        tehas_core::testing::held_process(&at);
        fs::write(at.join(file), text).expect("the file is written");
        at
    };
    let shared = of(
        "net/fib_trie",
        "Main:\n  |-- 192.0.2.7\n     /32 host LOCAL\n",
    );
    let open = of("status", "Name:\ttehas-operator\nNoNewPrivs:\t0\n");
    for (process, said) in [
        (Some(shared.as_path()), "PrivateNetwork is not in force"),
        (Some(&open), "NoNewPrivileges is not in force"),
        (Some(&keep.path().join("none")), "cannot be seen"),
        (None, "in force on this process"),
    ] {
        let out = door_as(Stdio::null(), process)
            .wait_with_output()
            .expect("the door ended");
        assert_eq!(out.status.code(), Some(77), "{said}");
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(why.contains(said) && why.contains("takes no job"), "{why}");
    }
}

/// A script whose code nests too deep to be joined fails its own ask. The
/// program stands and runs the next one.
#[test]
fn a_script_that_nests_too_deep_ends_its_ask_and_not_the_door() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let path = keep.path().join("var/sock/op.sock");
    fs::create_dir_all(path.parent().expect("a sock directory")).expect("the sock directory");
    op_dir(keep.path());
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let (mut door, _held) = door_on_stdin(Stdio::from(OwnedFd::from(listener)));
    let job = |a: &Ask| {
        let bound = Duration::from_secs(120);
        ask_the_door(&path, a, vec![Script::Say], &Release::new(), bound).0
    };
    let entry = "dist/driver/main.js".to_string();
    let mut deep = law_ask("deep", 1);
    deep.code = Code::Script {
        files: vec![(entry.clone(), "[\n".repeat(100_000))],
        entry,
    };
    let first = job(&deep);
    let second = job(&law_ask("law", 2));
    let stands = door.try_wait().expect("the door is asked").is_none();
    let _ = door.kill();
    let out = door.wait_with_output().expect("the door ended");
    let said = String::from_utf8_lossy(&out.stderr);
    let Err(Stopped::Ended(Ended::Failed(why))) = first else {
        panic!("the deep script came to {first:?}: {said}");
    };
    assert!(why.contains("it ended the reader by signal "), "{why}");
    assert_eq!(second.expect("the next job runs"), ALLOW);
    assert!(stands, "the door ended: {said}");
}

/// The door's program looks at itself before each job, not at its start
/// alone. A container's network comes up beside it: the door that ran one
/// job runs no other once an interface is there, with no address yet, and
/// ends with 77.
#[test]
fn a_door_whose_network_changes_takes_no_further_job() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let path = keep.path().join("var/sock/op.sock");
    fs::create_dir_all(path.parent().expect("a sock directory")).expect("the sock directory");
    op_dir(keep.path());
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let process = keep.path().join("process");
    tehas_core::testing::held_process(&process);
    let mut door = door_as(Stdio::from(OwnedFd::from(listener)), Some(&process));
    let job = |key| {
        let bound = Duration::from_secs(120);
        ask_the_door(
            &path,
            &law_ask("law", key),
            vec![Script::Say],
            &Release::new(),
            bound,
        )
        .0
    };
    let first = job(1);
    let dev = process.join("net/dev");
    let before = fs::read_to_string(&dev).expect("the interfaces");
    fs::write(&dev, format!("{before}  eth0: 0\n")).expect("the network comes up");
    let second = job(2);
    // A door that took the job stands on, and would never end by itself.
    let ended = door.try_wait().expect("the door is asked").is_some() || second.is_err();
    if !ended {
        let _ = door.kill();
    }
    let out = door.wait_with_output().expect("the door ended");
    let why = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        first.expect("the first job runs"),
        ALLOW,
        "the first job: {why}"
    );
    assert!(
        second.is_err(),
        "a job ran in a network that is not its own"
    );
    assert_eq!(out.status.code(), Some(77), "{why}");
    assert!(why.contains("PrivateNetwork is not in force"), "{why}");
}

/// The look is taken once the compile is over, which may take minutes, and
/// not when the ask came: the network of that moment says nothing of the
/// run's.
#[test]
fn the_look_before_a_job_is_taken_after_its_compile() {
    let looks = Arc::new(AtomicUsize::new(0));
    let looked = looks.clone();
    let (service, path, _keep) = open_door_that_looks(
        Operator::new(1).expect("an operator"),
        my_peer(),
        String::new(),
        door::COMPONENT_MAX,
        Box::new(move || {
            looked.fetch_add(1, Ordering::SeqCst);
        }),
    );
    let hold = service.hold_compiles();
    let job = thread::spawn(move || {
        ask_the_door(
            &path,
            &law_ask("law", 1),
            vec![Script::Say],
            &Release::new(),
            Duration::from_secs(120),
        )
        .0
    });
    wait_until("the compile stands", || service.compiling() == 1);
    assert_eq!(looks.load(Ordering::SeqCst), 0, "it looked at the ask");
    drop(hold);
    let answer = job.join().expect("the job ends").expect("the job runs");
    assert_eq!(answer, ALLOW);
    assert_eq!(looks.load(Ordering::SeqCst), 1, "one look for one run");
}

/// The door's program on a regular file as its standard input: no
/// socket at all, so the door stops before it listens, saying so.
#[test]
fn a_regular_file_on_standard_input_stops_the_door() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let file = keep.path().join("not-a-socket");
    fs::write(&file, b"no socket here").expect("the file is there");
    let (door, _held) = door_on_stdin(Stdio::from(fs::File::open(&file).expect("the file opens")));
    let out = door.wait_with_output().expect("the door ended");
    assert_eq!(out.status.code(), Some(78), "the door started anyway");
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(why.contains("standard input"), "{why}");
    assert!(why.contains("no socket"), "{why}");
}

/// The door's program on a connected stream: a socket, but no one
/// listens on it, so the door stops as it does on no socket at all.
#[test]
fn a_connected_stream_on_standard_input_stops_the_door() {
    let (ours, _theirs) = UnixStream::pair().expect("a connection");
    let (door, _held) = door_on_stdin(Stdio::from(OwnedFd::from(ours)));
    let out = door.wait_with_output().expect("the door ended");
    assert_eq!(out.status.code(), Some(78), "the door started anyway");
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(why.contains("standard input"), "{why}");
    assert!(why.contains("listen"), "{why}");
}

/// The door's program on a listening socket handed on its standard
/// input, the way its command is started: the door listens on it, checks
/// the peer and answers what is no ask of its door, keyed at zero.
#[test]
fn a_listening_socket_on_standard_input_serves() {
    let keep = tempfile::tempdir().expect("the instance's place");
    // The socket stands where the door reads its instance from: the
    // operator's var has a `sock` directory with the door's socket and
    // an `op` directory beside it, the door's own at 0700.
    let path = keep.path().join("var/sock/op.sock");
    fs::create_dir_all(path.parent().expect("a sock directory")).expect("the sock directory");
    fs::create_dir_all(keep.path().join("var/op")).expect("the operator's directory");
    fs::set_permissions(
        keep.path().join("var/op"),
        fs::Permissions::from_mode(0o700),
    )
    .expect("the door's own 0700");
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let (mut door, _held) = door_on_stdin(Stdio::from(OwnedFd::from(
        listener.try_clone().expect("the door keeps its own end"),
    )));
    let asked = (|| -> Option<(u64, u32, DoorAnswer)> {
        let start = Instant::now();
        loop {
            match UnixStream::connect(&path) {
                Ok(mut asker) => {
                    let _ = asker.set_read_timeout(Some(Duration::from_secs(60)));
                    let _ = asker.write_all(b"these are no door frame at all");
                    return service::read_answer(&mut asker).ok();
                }
                Err(_) if start.elapsed() < Duration::from_secs(60) => {
                    thread::sleep(Duration::from_millis(100));
                }
                Err(_) => return None,
            }
        }
    })();
    let _ = door.kill();
    let _ = door.wait();
    let (key, id, answer) = asked.expect("the door answered on its own socket");
    assert_eq!(key, 0, "the refusal carries a key");
    assert_eq!(id, 0, "the refusal carries an id");
    assert!(
        matches!(answer, DoorAnswer::Peer(_) | DoorAnswer::Refused(_)),
        "the door answered an ask it never got: {answer:?}"
    );
}

// The instance's group is the group of the socket FILE: on a socket
// descriptor `fstat` answers the creating process's group, and the door
// must take the one the file was given. A socket with no path of its own
// is no door's socket at all.

/// The door's group read, on a listener whose file stands in a group the
/// process itself does not answer with: the door takes the file's group,
/// never the descriptor's.
#[test]
fn the_door_takes_the_group_of_the_socket_file_not_of_the_descriptor() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let path = keep.path().join("op.sock");
    let listener = UnixListener::bind(&path).expect("the door's socket");
    // A group this process holds other than its own primary one: the
    // file can stand in it and the descriptor cannot follow.
    let (_, own) = me();
    let other = rustix::process::getgroups()
        .expect("the live groups")
        .into_iter()
        .find(|g| g.as_raw() != own);
    let Some(file_gid) = other.map(|g| g.as_raw()) else {
        // With no second group held there is no group to stand the file
        // in, and the two reads cannot be shown to differ: the law says
        // so rather than pass without reading anything.
        eprintln!(
            "the law gives its reason: this process holds no group besides \
             its own to stand the socket file in"
        );
        return;
    };
    rustix::fs::chown(&path, None, Some(rustix::process::Gid::from_raw(file_gid)))
        .expect("the file takes the group");
    let fd_gid = rustix::fs::fstat(&listener)
        .expect("the socket reads")
        .st_gid;
    assert_ne!(
        file_gid, fd_gid,
        "the file and the descriptor answer the same group: the law shows nothing"
    );
    let taken = service::instance_group(&listener).expect("the door reads the socket file's group");
    assert_eq!(
        taken, file_gid,
        "the door took {taken}, not the socket file's {file_gid} (the descriptor answers {fd_gid})"
    );
}

/// A listener on an abstract address binds no file, so it is no door's
/// socket: the door refuses it with a named reason.
#[test]
fn a_listener_on_an_abstract_address_is_refused() {
    let name = format!("tehas-door-law-{}", std::process::id());
    let addr =
        rustix::net::SocketAddrUnix::new_abstract_name(name.as_bytes()).expect("an abstract name");
    let sock = rustix::net::socket_with(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )
    .expect("a socket");
    rustix::net::bind(&sock, &addr).expect("the abstract bind");
    rustix::net::listen(&sock, 128).expect("the listener listens");
    let listener = UnixListener::from(sock);
    let why = service::instance_group(&listener).expect_err("an abstract address stands no file");
    assert!(
        why.contains("path") || why.contains("abstract"),
        "the refusal names nothing: {why}"
    );
}

// The door's own refusals, and the endings of a run, are no answer.

/// One answer of the door written whole on a connection of its own and
/// read back as the asker reads: its key, its call id and the answer.
fn answer_of_the_wire(answer: DoorAnswer) -> (u64, u32, DoorAnswer) {
    let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
    let frame = answer.encode(7, 3).expect("a frame of the answer");
    door_end.write_all(&frame).expect("the answer went out");
    drop(door_end);
    service::read_answer(&mut asker).expect("the answer read")
}

#[test]
fn door_refusals_read_as_no_answer() {
    // Every reason the door answers, on the wire and back: the frame of
    // each reads whole, keyed as it came, and the ending it stands for is
    // no answer of the gate's, holding the act, never a refusal.
    for why in REFUSALS {
        let (key, id, read) = answer_of_the_wire(DoorAnswer::Peer(why));
        assert_eq!((key, id), (7, 3), "the refusal lost its key");
        let DoorAnswer::Peer(reason) = read else {
            panic!("a peer refusal read otherwise: {read:?}");
        };
        assert_eq!(reason, why, "the refusal read another reason");
        let stopped = Stopped::Peer(why);
        assert_eq!(stopped.no_answer(), NoAnswer::Down, "{why}");
        let gate = gate_of(Err(&stopped));
        assert_eq!(gate, Gated::Unavailable(NoAnswer::Down), "{why}");
        assert!(gate.holds() && !gate.refused(), "{why}");
    }
    for why in DOOR_REFUSALS {
        let (key, id, read) = answer_of_the_wire(DoorAnswer::Refused(why));
        assert_eq!((key, id), (7, 3), "the refusal lost its key");
        let DoorAnswer::Refused(reason) = read else {
            panic!("a door refusal read otherwise: {read:?}");
        };
        assert_eq!(reason, why, "the refusal read another reason");
        let stopped = Stopped::Refused(why);
        assert_eq!(stopped.no_answer(), NoAnswer::Down, "{why}");
        let gate = gate_of(Err(&stopped));
        assert_eq!(gate, Gated::Unavailable(NoAnswer::Down), "{why}");
        assert!(gate.holds() && !gate.refused(), "{why}");
    }
    // And live: bytes that are no ask of the door get the shape refusal,
    // keyed at zero so the asker can read it, and hold the gate.
    let keep = tempfile::tempdir().expect("the instance's place");
    let service = Service::new(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
        op_dir(keep.path()),
    );
    let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
    asker
        .write_all(b"these are no door frame at all")
        .expect("the bytes went out");
    let handle = thread::spawn(move || service.handle(&mut door_end));
    let answer = service::read_answer(&mut asker).expect("the door answered");
    handle.join().expect("the door finished");
    assert_eq!(answer.0, 0, "the refusal carries a key");
    assert_eq!(answer.1, 0, "the refusal carries an id");
    let DoorAnswer::Refused(why) = answer.2 else {
        panic!("the door answered otherwise: {:?}", answer.2);
    };
    assert_eq!(why, DOOR_REFUSALS[0]);
}

#[test]
fn a_down_operator_is_down() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let missing = keep.path().join("no-op.sock");
    let Err(stopped @ Stopped::Down) = connect(&missing) else {
        panic!("a door that is not there read otherwise");
    };
    let gate = gate_of(Err(&stopped));
    assert_eq!(gate, Gated::Unavailable(NoAnswer::Down));
    assert!(gate.holds() && !gate.refused());
}

/// The asker's channel gift, sent as the asker's `ask` sends it: one
/// `SCM_RIGHTS` hop of the run's channel behind the frame, with the
/// byte that carries the descriptor. The law writes a frame of its own,
/// so it sends the gift of its own.
fn gift(stream: &UnixStream, channel: &UnixStream) {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
    use std::os::fd::AsFd;
    let data = [0u8; 1];
    let iov = [std::io::IoSlice::new(&data)];
    let fds = [channel.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    assert!(
        control.push(SendAncillaryMessage::ScmRights(&fds)),
        "no room for the gift"
    );
    rustix::net::sendmsg(stream, &iov, &mut control, SendFlags::empty())
        .expect("the gift goes out");
}

/// A run ask with a grant the door cannot name comes back refused
/// (spec 10.5, floating part 1.2): the wire carries a `live` grant as
/// its index in the closed list, and an index beyond that list is no
/// grant of this operator — an ask the door does not carry. It comes
/// back as a refusal of the door's own, keyed with the ask's own key
/// and call id: the one deliberate drift of the wire's move to core.
/// The wire reads the grant whole and the door is the one who names it,
/// so the refusal knows its ask, and the asker's `ask` reads it as its
/// own answer's ending rather than dropping it: no answer still, and
/// the gate holds.
#[test]
fn a_grant_the_door_cannot_name_comes_back_refused_keyed_to_its_ask() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let service = Service::new(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
        op_dir(keep.path()),
    );
    let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
    let mut a = Ask::new(
        "law".to_string(),
        vec![Grant::Live(0)],
        30_000,
        CTX.to_string(),
        PROBE.to_vec(),
    );
    a.key = 43;
    a.id = 1;
    let mut frame = a.encode().expect("the ask frames");
    // The frame's fixed head is eighteen bytes; the body opens with the
    // plugin name and the grant count, and the one grant's live index
    // stands one byte past its kind word. Corrupt it past the closed
    // list, which is four deep.
    let at = 18 + 2 + a.plugin.len() + 2 + 1;
    assert_eq!(
        frame[at - 1],
        Grant::Live(0).to_word(),
        "the crafted frame lost its grant"
    );
    assert_eq!(frame[at], 0, "the crafted frame did not carry live zero");
    frame[at] = 255;
    write_frame(&mut asker, &frame).expect("the ask went out");
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    gift(&asker, &ours);
    drop(ours);
    let handle = thread::spawn(move || service.handle(&mut door_end));
    let (key, id, answer) = service::read_answer(&mut asker).expect("the door answered");
    handle.join().expect("the door finished");
    drop(theirs);
    assert_eq!((key, id), (43, 1), "the refusal did not echo its ask");
    let DoorAnswer::Refused(why) = answer else {
        panic!("the unnameable grant read otherwise: {answer:?}");
    };
    assert!(
        DOOR_REFUSALS.contains(&why),
        "not a refusal of the door: {why}"
    );
    // And it is no answer: the gate of this ending holds, whatever the
    // grant's policy.
    let stopped = Stopped::Refused(why);
    assert_eq!(gate_of(Err(&stopped)), Gated::Unavailable(NoAnswer::Down));
    assert_eq!(stopped.no_answer(), NoAnswer::Down);
}

// The key: an answer is read only when it carries its ask's own key and
// call id.

#[test]
fn a_reply_left_from_an_earlier_ask_never_reads_as_this_asks_answer() {
    let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
    // What a door that restarted may leave on the connection: a whole
    // answer of another ask, and one of this key with another call id,
    // and a returned answer keyed at zero, which is no answer of this
    // ask and must not read as one either.
    for (key, id, bytes) in [
        (99u64, 1u32, &b"stale key"[..]),
        (42u64, 8u32, &b"stale id"[..]),
        (0u64, 0u32, &b"zero trap"[..]),
    ] {
        let frame = DoorAnswer::Returned(bytes.to_vec())
            .encode(key, id)
            .expect("a frame");
        door_end
            .write_all(&frame)
            .expect("the stale answer went out");
    }
    let fresh = DoorAnswer::Returned(b"fresh".to_vec())
        .encode(42, 1)
        .expect("a frame");
    door_end.write_all(&fresh).expect("the answer went out");
    let a = law_ask("law", 42);
    let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
    let answer = ask(&mut asker, &a, &ours, Duration::from_secs(10));
    assert_eq!(answer.expect("the ask got its own answer"), b"fresh",);
}

#[test]
fn a_dying_core_mid_answer_is_crashed() {
    let a = law_ask("law", 7);
    let whole = DoorAnswer::Returned(b"the answer never arrived".to_vec())
        .encode(7, 1)
        .expect("a frame");
    // The connection ends: half a head, a head and half a body, or no
    // answer at all. None of them is an answer; each is a crash, and
    // each holds the gate.
    let cuttings: [&[u8]; 3] = [&whole[..8], &whole[..21], &[]];
    for cut in cuttings {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        door_end.write_all(cut).expect("the half answer went out");
        drop(door_end);
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let answer = ask(&mut asker, &a, &ours, Duration::from_secs(10));
        let Err(stopped @ Stopped::Crashed) = answer else {
            panic!("a cut answer read otherwise: {answer:?}");
        };
        let gate = gate_of(Err(&stopped));
        assert_eq!(gate, Gated::Unavailable(NoAnswer::Crashed));
        assert!(gate.holds() && !gate.refused());
    }
}

// The endings of a run, as the asker reads them.

#[test]
fn the_right_peer_gets_the_drivers_answer() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let a = law_ask("law", 5);
    let (answer, seen) = ask_the_door(
        &path,
        &a,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let bytes = answer.expect("the run answered");
    assert_eq!(bytes, ALLOW, "the driver did not answer the gate");
    assert_eq!(
        gate_of(Ok(&bytes)),
        Gated::Allow,
        "the driver's allow did not read as one"
    );
    let frames = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(frames.len(), 1, "the driver asked its head once");
    assert_eq!(frames[0].call, Call::Head);
    assert_eq!(service.started(), 1, "the run did not start once");
    wait_until("the door holds no finished run", || service.running() == 0);
}

/// Law: a run that holds a login keeps nothing and asks no model, whatever
/// its ask grants (floating 6.2). The door reads the ctx itself and narrows
/// the grants by it; the same ask of a press with no viewer keeps its file
/// and reaches the model.
#[test]
fn the_door_narrows_a_viewer_run() {
    let probe = wat::parse_str(include_str!("../service_laws/viewer_probe.wat"))
        .expect("the probe is a component");
    let (_service, path, keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let run = |plugin: &str, key: u64, ctx: &str| {
        let mut a = Ask::new(
            plugin.to_string(),
            vec![
                Grant::Product,
                Grant::History,
                Grant::Keep,
                Grant::Model { tokens: 100 },
            ],
            30_000,
            ctx.to_string(),
            probe.clone(),
        );
        a.key = key;
        a.id = 1;
        a.repo = Some(REPO.to_string());
        let (answer, seen) = ask_the_door(
            &path,
            &a,
            vec![Script::Say],
            &Release::new(),
            Duration::from_secs(30),
        );
        assert_eq!(answer.expect("the run answered"), ALLOW, "{plugin}");
        let state =
            RunDirs::plugin_state(&op_dir(keep.path()), plugin, REPO).expect("its kept files");
        let calls: Vec<Call> = seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|f| f.call)
            .collect();
        (fs::read(state.join("kept.txt")).ok(), calls)
    };
    assert_eq!(
        run("press", 1, r#"{"trigger":"press"}"#),
        (Some(b"first".to_vec()), vec![Call::Chat]),
        "a press with no viewer has what its ask grants"
    );
    assert_eq!(
        run(
            "viewer",
            2,
            r#"{"trigger":"press","viewer":{"login":"octocat"}}"#
        ),
        (None, vec![]),
        "a run with a login kept a file or reached the model"
    );
}

#[test]
fn a_run_past_its_deadline_is_late() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let a = law_ask("law", 6);
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let core = core_side(vec![Script::Hold], release.clone(), theirs, seen.clone());
    let mut stream = UnixStream::connect(&path).expect("the door's socket");
    // The asker's patience ends while the run is held inside its head
    // call: no answer came in its time, and that is `Late`, never one.
    let answer = ask(&mut stream, &a, &ours, Duration::from_millis(300));
    let Err(stopped @ Stopped::Late) = answer else {
        panic!("a held run read otherwise: {answer:?}");
    };
    let gate = gate_of(Err(&stopped));
    assert_eq!(gate, Gated::Unavailable(NoAnswer::Late));
    assert!(gate.holds() && !gate.refused());
    assert!(
        gate.text("guard")
            .expect("the held text")
            .contains(NoAnswer::Late.reason()),
        "the held text does not say why"
    );
    release.go();
    // The asker's end goes first: the core side reads on until every
    // writer of the channel is gone, and the door's run closes its dup.
    drop(ours);
    core.join().expect("the core side ended");
    wait_until("the held run ended", || service.running() == 0);
    assert_eq!(service.running(), 0, "the door holds a finished run");
}

// The cap and the place: the door refuses at the operator's slots, and
// never runs one plugin twice at once.

#[test]
fn the_cap_holds_under_a_storm() {
    const CAP: usize = 3;
    const STORM: usize = 64;
    let (service, path, _keep) = open_door(
        Operator::new(CAP).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    // The cache is warmed first: one ask stores the component, and
    // every storm ask carries its record, so the storm goes the
    // deserializing road. The compiles' own caps answer at most two
    // compiles of these bytes in all; the laws of those caps ask
    // elsewhere, and here the cap to prove is the runs' cap, filled by
    // runs and not starved by compiles.
    let (receipt, _seen) = ask_the_door_receipt(
        &path,
        &law_ask("law-warm", 0),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let record = receipt
        .expect("the warm ask answered")
        .entry
        .expect("the warm ask stored its compile");
    // The sampler watches the door while every ask is held inside its
    // head call: the runs at once never pass the operator's cap, which
    // the door shares and does not answer with a count of its own.
    let seen_max = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let service = service.clone();
        let seen_max = seen_max.clone();
        let stop = stop.clone();
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let at = service.running();
                assert!(at <= CAP, "the cap held {at} of {CAP} at the door");
                seen_max.fetch_max(at, Ordering::Relaxed);
                thread::yield_now();
            }
        })
    };
    let answers: Arc<Mutex<Vec<Asked>>> = Arc::new(Mutex::new(Vec::new()));
    let mut askers = Vec::new();
    for at in 0..STORM {
        let service = service.clone();
        let answers = answers.clone();
        let path = path.clone();
        let release = release.clone();
        let record = record.clone();
        askers.push(thread::spawn(move || {
            let mut a = law_ask(&format!("law-{at}"), at as u64 + 1);
            a.cache = vec![record.clone()];
            let result = ask_the_door(
                &path,
                &a,
                vec![Script::Hold],
                &release,
                Duration::from_secs(60),
            )
            .0;
            drop(service);
            answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(result);
        }));
    }
    // Every ask is in: the cap is full of held runs, and the door has
    // refused the rest at the slot it did not take.
    wait_until("the cap filled", || service.running() == CAP);
    thread::sleep(Duration::from_millis(200));
    release.go();
    for asker in askers {
        asker.join().expect("the asker ended");
    }
    stop.store(true, Ordering::Relaxed);
    sampler.join().expect("the sampler ended");
    let answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(answers.len(), STORM, "an ask went unanswered");
    let mut returned = 0;
    let mut full = 0;
    for answer in answers.iter() {
        match answer {
            Ok(bytes) => {
                assert_eq!(bytes, ALLOW, "a run answered something else");
                returned += 1;
            }
            Err(Stopped::Ended(Ended::Full)) => full += 1,
            Err(other) => panic!("the storm answered {other:?}, not a run or Full"),
        }
    }
    assert!(returned >= CAP, "the cap starved the storm: {returned}");
    assert!(full > 0, "64 asks all passed a cap of {CAP}");
    assert_eq!(
        seen_max.load(Ordering::Relaxed),
        CAP,
        "the door kept a cap of its own"
    );
    drop(answers);
    wait_until("the storm ended", || service.running() == 0);
}

#[test]
fn a_second_run_of_one_plugin_does_not_run_beside_the_first() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    // The first run, held inside its head call.
    let first = {
        let path = path.clone();
        let release = release.clone();
        thread::spawn(move || {
            ask_the_door(
                &path,
                &law_ask("law", 1),
                vec![Script::Hold],
                &release,
                Duration::from_secs(60),
            )
        })
    };
    wait_until("the first run runs", || service.running() == 1);
    // The second ask of the same plugin, while the first holds its
    // place: the door refuses it whole, and its core side was never
    // written to at all.
    let second = ask_the_door(
        &path,
        &law_ask("law", 2),
        Vec::new(),
        &release,
        Duration::from_secs(30),
    );
    match &second.0 {
        Err(stopped @ Stopped::Ended(Ended::Full)) => {
            let gate = gate_of(Err(stopped));
            assert_eq!(
                gate,
                Gated::Unavailable(NoAnswer::Busy),
                "a refused place must read as Busy"
            );
        }
        other => panic!("the second run ran beside the first: {other:?}"),
    }
    assert!(
        second
            .1
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty(),
        "the refused run reached its channel"
    );
    assert_eq!(service.running(), 1, "two runs of one plugin");
    release.go();
    let (answer, _) = first.join().expect("the first run ended");
    assert_eq!(answer.expect("the first run answered"), ALLOW);
    wait_until("the place went back", || service.running() == 0);
    // The same plugin is asked once more: its place stood free, and it
    // runs.
    let third = ask_the_door(
        &path,
        &law_ask("law", 3),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(third.0.expect("the plugin ran again after its turn"), ALLOW);
}

// A send that cannot go out and a place that is full: the asker waits
// for neither.

/// An ask that cannot be put on the wire at all (its ctx is past what
/// the door's frame carries) ends at once with the ending a stream that
/// cannot be read answers: nothing went out, so nothing waits.
#[test]
fn an_ask_that_cannot_be_encoded_ends_at_once() {
    let (mut asker, _door_end) = UnixStream::pair().expect("a connection");
    let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
    let mut a = Ask::new(
        "law".to_string(),
        vec![Grant::Product, Grant::History, Grant::Model { tokens: 100 }],
        30_000,
        "c".repeat(1 << 20),
        PROBE.to_vec(),
    );
    a.key = 40;
    a.id = 1;
    let start = Instant::now();
    let answer = ask(&mut asker, &a, &ours, Duration::from_secs(5));
    let elapsed = start.elapsed();
    let Err(stopped @ Stopped::Crashed) = answer else {
        panic!("an ask no frame can carry read otherwise: {answer:?}");
    };
    assert!(
        elapsed < Duration::from_secs(2),
        "the ask waited {elapsed:?} to send nothing"
    );
    let gate = gate_of(Err(&stopped));
    assert_eq!(gate, Gated::Unavailable(NoAnswer::Crashed));
    assert!(gate.holds() && !gate.refused());
}

/// An ask whose write is refused by a door that closed without reading
/// ends at once, not after the asker's patience: a send that fails is
/// the ending of a door that answers no more, reached without a wait.
#[test]
fn an_ask_whose_write_is_refused_ends_at_once() {
    let (mut asker, door_end) = UnixStream::pair().expect("a connection");
    // The door side closes without reading anything: the bytes queued
    // there are refused and the writer on them is turned away.
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        drop(door_end);
    });
    // An ask too big for the unread buffer: the write is still going
    // when the door goes.
    let mut a = Ask::new(
        "law".to_string(),
        vec![Grant::Product, Grant::History, Grant::Model { tokens: 100 }],
        30_000,
        CTX.to_string(),
        vec![0u8; 8 << 20],
    );
    a.key = 41;
    a.id = 1;
    let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
    let start = Instant::now();
    let answer = ask(&mut asker, &a, &ours, Duration::from_secs(30));
    let elapsed = start.elapsed();
    let Err(stopped @ Stopped::Crashed) = answer else {
        panic!("a refused write read otherwise: {answer:?}");
    };
    assert!(
        elapsed < Duration::from_secs(10),
        "the ask waited {elapsed:?} on a door that had closed"
    );
    let gate = gate_of(Err(&stopped));
    assert_eq!(gate, Gated::Unavailable(NoAnswer::Crashed));
    assert!(gate.holds() && !gate.refused());
}

/// An ask refused Full ends at once, not after the asker's wait: the
/// refusal answers the busy place as soon as the ask is read.
#[test]
fn an_over_cap_ask_ends_at_once_not_after_its_wait() {
    let (service, path, _keep) = open_door(
        Operator::new(1).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let held = {
        let path = path.clone();
        let release = release.clone();
        thread::spawn(move || {
            ask_the_door(
                &path,
                &law_ask("law", 41),
                vec![Script::Hold],
                &release,
                Duration::from_secs(30),
            )
        })
    };
    wait_until("the held run's place", || service.running() == 1);
    let start = Instant::now();
    let (answer, _seen) = ask_the_door(
        &path,
        &law_ask("law", 42),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let waited = start.elapsed();
    assert!(
        matches!(answer, Err(Stopped::Ended(Ended::Full))),
        "the ask past the cap: {answer:?}"
    );
    assert!(
        waited < Duration::from_secs(10),
        "the ask past the cap waited {waited:?} for its refusal"
    );
    release.go();
    let (first, _seen) = held.join().expect("the held ask ends");
    assert!(first.is_ok(), "the held run ended {first:?}");
}

/// Part 1.1's audit stands before the door compiles a component ask's
/// bytes, as it stands before every other compile of plugin bytes: the
/// door's loader is not one that merely tries what the wire carries. The
/// empty core module is the tell: wasmtime compiles it, and the run
/// could then fail only at the drive, so an ending that names the audit
/// proves the audit ran before the compile. And text is no exception:
/// wasmtime reads WAT too, which the header check of the one audit has
/// never allowed a plugin.
#[test]
fn the_door_audits_a_component_ask_before_it_compiles_the_bytes() {
    let (_service, path, _keep) = open_door(
        Operator::new(1).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let mut a = Ask::new(
        "law".to_string(),
        vec![Grant::Product],
        30_000,
        CTX.to_string(),
        b"\0asm\x01\0\0\0".to_vec(),
    );
    a.key = 11;
    a.id = 1;
    let (answer, _seen) = ask_the_door(&path, &a, vec![], &release, Duration::from_secs(30));
    let Err(Stopped::Ended(Ended::Failed(why))) = answer else {
        panic!("an unaudited module read otherwise: {answer:?}");
    };
    assert!(
        why.contains("the plugin's gate module is refused by the audit")
            && why.contains("a core module where the adapter's component stands"),
        "the door did not audit before it compiled: {why}"
    );
}

/// The component cap the instance names is the door's frame bound: the
/// head is read against the body bound of the cap and every length of
/// the body against the cap itself. An ask whose component passes the
/// asker's default and not the door's own cap is refused as no ask of
/// the door before anything compiles or runs; the same size at the
/// door's cap reaches the audit.
#[test]
fn the_door_reads_asks_at_the_cap_the_setting_names() {
    let cap = tehas_core::plugin::door::COMPONENT_MAX_MIN;
    let (service, path, _keeper) = open_door_at(
        Operator::new(2).expect("an operator"),
        my_peer(),
        String::new(),
        cap,
    );
    assert_eq!(service.component_max(), cap, "the door keeps its cap");
    let release = Release::new();
    let code = |len: usize| {
        let mut a = Ask::new(
            "law".to_string(),
            vec![],
            30_000,
            CTX.to_string(),
            Code::Component(vec![0u8; len]),
        );
        a.key = 21;
        a.id = 1;
        a
    };
    // One byte past the door's cap: no ask of this door, and the door
    // never compiled nor ran anything for it.
    let (answer, _seen) = ask_the_door(
        &path,
        &code(cap + 1),
        vec![],
        &release,
        Duration::from_secs(30),
    );
    let Err(Stopped::Refused(why)) = answer else {
        panic!("an ask past the door's cap read otherwise: {answer:?}");
    };
    assert_eq!(why, DOOR_REFUSALS[0], "the cap refusal names itself");
    assert_eq!(service.started(), 0, "the refused ask started no run");
    // At the cap the bytes pass the door's reading and reach the audit,
    // which refuses them for what they are: not a component.
    let (answer, _seen) =
        ask_the_door(&path, &code(cap), vec![], &release, Duration::from_secs(30));
    let Err(Stopped::Ended(Ended::Failed(why))) = answer else {
        panic!("the ask at the cap read otherwise: {answer:?}");
    };
    assert!(
        why.contains("refused by the audit"),
        "the ask at the cap never reached the audit: {why}"
    );
}

/// The compile cache in the operator's own directory answers the second
/// ask of one component without compiling it again, when that ask
/// carries the record the first ask reported (H5): the door's counter
/// of compiles stands at one after both asks, the cached run still
/// answers, and the entry that did it stands under the operator's own
/// directory, named by the sha256 of the audited bytes.
#[test]
fn the_second_ask_of_one_component_deserializes_and_does_not_compile_again() {
    let (service, path, keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let (receipt, _seen) = ask_the_door_receipt(
        &path,
        &law_ask("cache", 61),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let receipt = receipt.expect("the first ask answered");
    let record = receipt
        .entry
        .expect("the storing ask reported its entry to carry");
    assert_eq!(
        receipt.bytes, ALLOW,
        "the first ask lost the driver's answer"
    );
    assert_eq!(service.compiles(), 1, "the first ask did not compile");
    let mut second = law_ask("cache", 62);
    second.cache = vec![record];
    let (answer, _seen) = ask_the_door(
        &path,
        &second,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        answer.expect("the second ask answered"),
        ALLOW,
        "the cached run lost the driver's answer"
    );
    assert_eq!(service.compiles(), 1, "the second ask compiled again");
    let entries: Vec<String> = fs::read_dir(keep.path().join("var/op/cache"))
        .expect("the cache's directory")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        entries.len(),
        1,
        "the cache kept more than one entry: {entries:?}"
    );
    assert!(
        entries[0].starts_with(&tehas_core::sum::sha256_hex(PROBE))
            && entries[0].ends_with(".cwasm"),
        "the entry is not keyed by the sha256 of the audited bytes: {}",
        entries[0]
    );
}

/// The ask carries every record core holds for its bytes (H4), and
/// the door deserializes the one whose compatibility tag is its own
/// engine's: a record of a stale tag planted before the true one still
/// lets these bytes deserialize with no new compile. Before the set
/// rode, the record core carried was the smallest name under the key —
/// the stale tag's on half of engine rebuilds — and every ask of these
/// bytes compiled again.
#[test]
fn an_ask_carrying_two_records_of_one_sha_deserializes_on_its_own_tag() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let mut a = law_ask("two-tags", 66);
    let (receipt, _seen) = ask_the_door_receipt(
        &path,
        &a,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let record = receipt
        .expect("the first ask answered")
        .entry
        .expect("the storing ask reported its entry");
    assert_eq!(service.compiles(), 1, "the first ask did not compile");
    // The record of a build this door's engine is not: the key of
    // these bytes whole, a tag of another's, sorting first.
    let stale = door::CacheEntry {
        name: format!(
            "{}-0000000000000000.cwasm",
            tehas_core::sum::sha256_hex(PROBE)
        ),
        sha256: record.sha256.clone(),
    };
    a.cache = vec![stale, record];
    let (answer, _seen) = ask_the_door(
        &path,
        &a,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        answer.expect("the ask with two records answered"),
        ALLOW,
        "the ask with a record set lost the driver's answer"
    );
    assert_eq!(
        service.compiles(),
        1,
        "the door did not pick its own tag from the carried set"
    );
}

/// The compile is the door's own bound, not the run's: an ask whose
/// cold compile outlasts the run's timeout is answered, its entry
/// reported, and the next ask of the same bytes deserializes — the
/// compile counter stands at one across both asks. Without the door's
/// word that the component is ready the asker goes Late at the run's
/// limit, records nothing, and every later ask drops the entry and
/// compiles again, forever.
#[test]
fn a_cold_compile_longer_than_the_run_is_answered_and_the_next_ask_deserializes() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    service.set_compile_delay(Duration::from_millis(900));
    let release = Release::new();
    let mut a = law_ask("slow", 81);
    a.timeout_ms = 300;
    // The run's time is seconds, not the six hundred milliseconds the
    // point once stood on: instantiating the probe and driving it is
    // what has to fit there, and a loaded runner takes more than six
    // hundred ms of that. The stub's nine hundred ms still outruns the
    // ask's own three hundred ms timeout, which is the point.
    let Reported {
        receipt, reported, ..
    } = ask_the_door_report(
        &path,
        &a,
        vec![Script::Say],
        &release,
        Duration::from_secs(4),
        Some(Duration::from_secs(30)),
    );
    let receipt = receipt.expect("the run's timeout did not cut off the door's compile");
    assert_eq!(
        receipt.bytes, ALLOW,
        "the slow ask lost the driver's answer"
    );
    let record = receipt
        .entry
        .clone()
        .or(reported)
        .expect("the storing ask reported its entry");
    assert_eq!(service.compiles(), 1, "the first ask did not compile");
    // The second ask carries what the first reported: deserialized,
    // and no second compile.
    a.cache = vec![record];
    let (second, _seen) = ask_the_door_receipt(
        &path,
        &a,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        second.expect("the second ask answered").bytes,
        ALLOW,
        "the cached run lost the driver's answer"
    );
    assert_eq!(
        service.compiles(),
        1,
        "the second ask compiled the entry again"
    );
}

/// The stored entry is reported when the component is ready, before
/// the run goes on: a run that goes past its time — or fails, or
/// crashes — has still brought the record of its compile to the asker
/// with the door's word. The asker keeps the entry beside the failed
/// ending, and the next ask of these bytes deserializes instead of
/// compiling again.
#[test]
fn the_stored_entry_is_reported_even_when_the_run_goes_past_its_time() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    service.set_compile_delay(Duration::from_millis(100));
    let release = Release::new();
    let mut a = law_ask("timed-out", 85);
    // The core side takes the driver's head call and holds it: the run
    // goes past the time the asker gave the run after its word, and no
    // answer of the run ever comes.
    let Reported {
        receipt, reported, ..
    } = ask_the_door_report(
        &path,
        &a,
        vec![Script::Hold],
        &release,
        Duration::from_millis(300),
        Some(Duration::from_secs(30)),
    );
    let Err(stopped @ Stopped::Late) = receipt else {
        release.go();
        panic!("a held run read otherwise: {receipt:?}");
    };
    let entry = reported.expect("the entry rode the door's word, not the run's answer");
    assert_eq!(service.compiles(), 1, "the ask did not compile and store");
    release.go();
    wait_until("the held run ended", || service.running() == 0);
    // The next ask of these bytes carries the entry the held run
    // reported: deserialized, and no second compile. The held run's
    // plugin slot stands until the door's connection thread is done
    // with it, so the law waits it out before the second ask.
    a.cache = vec![entry];
    // Bounded: the place frees when the connection thread ends, which
    // the wait above already watched for the run; should it never
    // free, the law fails with a word rather than spinning.
    let mut second = None;
    for _ in 0..3_000 {
        let (got, _seen) = ask_the_door_receipt(
            &path,
            &a,
            vec![Script::Say],
            &release,
            Duration::from_secs(30),
        );
        if matches!(got, Err(Stopped::Ended(Ended::Full))) {
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        second = Some(got);
        break;
    }
    let second = second.expect("the held run's place at the door never freed");
    assert_eq!(
        second.expect("the second ask answered").bytes,
        ALLOW,
        "the entry the held run reported did not answer"
    );
    assert_eq!(
        service.compiles(),
        1,
        "the entry of the held run compiled again: {stopped:?}"
    );
}

/// A compile past the door's own bound is no reason to hold the
/// plugin's place at the door: at the bound the place frees and the
/// ask itself is answered as timed out on the compile, while the
/// compile runs out on its thread all the same. While it runs, it is
/// the compile's own marker that answers later asks of these bytes
/// busy at once (H2) — no place, no waiting, and no second compile of
/// bytes already compiling; the place stands free, and the ask that
/// follows the compile's end gets through. The word, said before the
/// timeout's answer, brings the record to the asker that is still
/// reading; the next ask of these bytes, carrying that record,
/// deserializes and compiles nothing new.
#[test]
fn a_compile_past_the_doors_bound_frees_the_place_and_lands_its_entry_later() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    // The compile runs until the law lets it go; the door waits three
    // hundred. The asker's compile bound is generous, so the asker is
    // still reading when the late word comes.
    let hold = service.hold_compiles();
    service.set_compile_wait(Duration::from_millis(300));
    let release = Release::new();
    let a = law_ask("slow-place", 95);
    let a2 = a.clone();
    let path2 = path.clone();
    let release2 = release.clone();
    // The first ask of the plugin, on a thread of the law's own: it
    // waits the door's compile out and takes the door's word with it.
    let first = thread::spawn(move || {
        ask_the_door_report(
            &path2,
            &a2,
            vec![Script::Say],
            &release2,
            Duration::from_secs(30),
            Some(Duration::from_secs(30)),
        )
    });
    // Past the door's bound and inside the compile: the plugin's
    // place at the door stands free, and the running compile answers
    // this ask busy at once. Before the compile caps stood, this ask
    // waited its own compile out — a second compile of the very same
    // bytes, standing beside the first.
    place_freed_under_its_compile(&service);
    let what = "an ask during the running compile of its bytes";
    met_busy(&service, &hold, &path, &release, what, |n| {
        law_ask("slow-place", 960 + n)
    });
    drop(hold);
    let Reported {
        receipt, reported, ..
    } = first.join().expect("the first ask ends");
    let Err(Stopped::Ended(Ended::Failed(why))) = receipt else {
        panic!("the compile that passed the door's bound read otherwise: {receipt:?}");
    };
    assert_eq!(
        why, "the door's compile passed its time",
        "the ask did not end timed out on the compile"
    );
    let entry = reported.expect("the late compile said its entry with the door's word");
    // The busy ask added no compile: one stands, the first ask's own.
    assert_eq!(
        service.compiles(),
        1,
        "an ask during the running compile started another"
    );
    // The next ask of these bytes carries the late compile's record:
    // deserialized, no new compile. (The plugin's place freed at the
    // bound: this ask reaches the door and the cache.)
    let mut third = law_ask("slow-place", 97);
    third.cache = vec![entry];
    let (third, _seen) = ask_the_door_receipt(
        &path,
        &third,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        third.expect("the recorded ask answered").bytes,
        ALLOW,
        "the late compile's entry did not answer"
    );
    assert_eq!(
        service.compiles(),
        1,
        "the late compile's entry compiled afresh"
    );
}

/// The probe's bytes with a custom section of their own: still the
/// probe, still audited, and another sha256 — so a law's several slow
/// components are several components to the compile cache.
fn probe_variant(tag: u8) -> Vec<u8> {
    let mut v = PROBE.to_vec();
    // A wasm custom section: id 0, a six-byte payload (the name `law`
    // with its length byte, then two bytes of data), whole at the tail
    // of the binary.
    v.extend_from_slice(&[0x00, 0x06, 0x03, b'l', b'a', b'w', tag, 0x00]);
    v
}

/// A component the audit keeps and the compile refuses: a gc core
/// module, a proposal this engine does not compile. The custom section
/// of the tag makes each a component of its own sha256, so a law's
/// several failing components are several to the failure memory.
fn refused_component(tag: u8) -> Vec<u8> {
    let mut v = wat::parse_str(
        "(component (core module $g (type $s (struct (field i32))) \
         (func (export \"f\") (result (ref $s)) (struct.new $s (i32.const 1)))))",
    )
    .expect("the failing component builds");
    v.extend_from_slice(&[0x00, 0x06, 0x03, b'l', b'a', b'w', tag, 0x00]);
    v
}

/// A burst of asks of one slow component starts one compile: the first
/// ask waits the compile out, and every ask that reaches the door
/// while the compile runs is met busy at once — no waiting to the
/// door's bound, no second compile, and no second copy of the bytes in
/// Cranelift's hands. The gate holds on the busy answer, fails closed,
/// and asks again next poll. Before the marker stood, each ask of the
/// burst started a compile of the same bytes beside the first.
#[test]
fn a_burst_of_asks_of_one_slow_component_starts_one_compile() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let hold = service.hold_compiles();
    service.set_compile_wait(Duration::from_millis(300));
    let release = Release::new();
    let a = law_ask("burst", 101);
    let path2 = path.clone();
    let release2 = release.clone();
    let first = thread::spawn(move || {
        ask_the_door_report(
            &path2,
            &a,
            vec![Script::Say],
            &release2,
            Duration::from_secs(30),
            Some(Duration::from_secs(30)),
        )
    });
    // Past the door's bound, where the plugin's place frees, and inside
    // the compile: the burst.
    place_freed_under_its_compile(&service);
    let what = "an ask of the burst";
    met_busy(&service, &hold, &path, &release, what, |n| {
        law_ask("burst", 102 + n)
    });
    drop(hold);
    let _reported = first.join().expect("the first ask ends");
    assert_eq!(
        service.compiles(),
        1,
        "a burst of asks of one slow component started more than one compile"
    );
}

/// The caps hold across components: while two slow components compile,
/// a third's first ask is answered busy at once and starts nothing,
/// and the compiles their askers abandoned — each gave up at its own
/// compile bound, as the gate's does, never waiting the door's — are
/// still held to the caps until they end. The operator of a crafted
/// slow component cannot stack compiles past the bounds.
#[test]
fn a_third_slow_component_while_two_compile_is_answered_busy() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    // The compiles run until the law lets them go. The door waits its
    // default fifteen minutes, so it never frees them, and the askers
    // give up at their own short bound: the compiles are abandoned too.
    let hold = service.hold_compiles();
    let release = Release::new();
    let abandoned = |plugin: &'static str, key: u64, code: Vec<u8>| {
        let path = path.clone();
        let release = release.clone();
        thread::spawn(move || {
            let mut a = law_ask(plugin, key);
            a.code = Code::Component(code);
            let reported = ask_the_door_report(
                &path,
                &a,
                vec![Script::Say],
                &release,
                Duration::from_secs(30),
                Some(Duration::from_millis(150)),
            );
            // The asker is gone at its own bound, long before the
            // compile ends: the compiles stand abandoned.
            assert!(
                matches!(reported.receipt, Err(Stopped::Late)),
                "{plugin}: the ask read otherwise: {:?}",
                reported.receipt
            );
        })
    };
    let one = abandoned("cap-a", 111, PROBE.to_vec());
    let two = abandoned("cap-b", 112, probe_variant(1));
    wait_until("the two compiles stand in flight", || {
        service.compiling() == 2
    });
    // The third slow component, while both compile: busy at once, and
    // no third compile starts anywhere.
    let what = "a third slow component while two compile";
    met_busy(&service, &hold, &path, &release, what, |n| {
        let mut third = law_ask("cap-c", 1130 + n);
        third.code = Code::Component(probe_variant(2));
        third
    });
    assert!(
        service.compiling() <= 2,
        "the caps let a third compile in flight"
    );
    one.join().expect("the first abandoned ask ends");
    two.join().expect("the second abandoned ask ends");
    drop(hold);
    wait_until("the two abandoned compiles end", || service.compiles() == 2);
    // The places free with the compiles, not with their asks: the set
    // empties with them, and a compile never holds a place past its
    // own end.
    wait_until("the places freed with the compiles", || {
        service.compiling() == 0
    });
}

/// A component the compile refused is answered from the failure memory
/// on every ask after the first: each failing component compiled once,
/// its later asks take no place and compile nothing, and the plugins
/// that only fail cannot hold the cache. Two such plugins have both
/// slow compiles run and land; on the next poll their asks answer the
/// same failure from the memory, and a third plugin's first ask compiles
/// and answers. Before the memory stood, each poll of the two failing
/// plugins started a slow compile again, and the third ask met a full
/// set of places and answered busy, poll after poll.
#[test]
fn two_failing_plugins_free_their_places_and_a_third_plugin_compiles() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    // The stub compile runs nine hundred, so the two slow refusals
    // stand in the caps while any ask of the moment would queue behind
    // them; the door waits its default, so each failing ask is answered
    // by the compile's own refusal.
    service.set_compile_delay(Duration::from_millis(900));
    let release = Release::new();
    let failing = |plugin: &str, key: u64, tag: u8| {
        let mut a = law_ask(plugin, key);
        a.code = Code::Component(refused_component(tag));
        a
    };
    // Poll one: both failing plugins' compiles run and are refused.
    for key in 0..2u64 {
        let (answer, _seen) = ask_the_door(
            &path,
            &failing(
                if key == 0 { "fail-a" } else { "fail-b" },
                131 + key,
                (key as u8) + 1,
            ),
            vec![Script::Say],
            &release,
            Duration::from_secs(30),
        );
        match answer {
            Err(Stopped::Ended(Ended::Failed(why))) => assert!(
                why.contains("does not compile"),
                "the failing ask lost the refusal: {why}"
            ),
            other => panic!("the failing ask read otherwise: {other:?}"),
        }
    }
    assert_eq!(service.attempts(), 2, "a failing component did not compile");
    assert_eq!(service.failures(), 2, "a refusal was not remembered");
    // Poll two: the same two asks answer the same failure at once,
    // with no place and no compile, and the third plugin gets through.
    let (answer, _seen) = ask_the_door(
        &path,
        &failing("fail-a", 133, 1),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    match answer {
        Err(Stopped::Ended(Ended::Failed(why))) => assert!(
            why.contains("does not compile"),
            "the remembered failure lost the words: {why}"
        ),
        other => panic!("the second ask of refused bytes read {other:?}"),
    }
    let (answer, _seen) = ask_the_door(
        &path,
        &failing("fail-b", 134, 2),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert!(
        matches!(answer, Err(Stopped::Ended(Ended::Failed(_)))),
        "the second ask of the other refused bytes read {answer:?}"
    );
    assert_eq!(
        service.attempts(),
        2,
        "an ask of remembered bytes started a compile"
    );
    let (third, _seen) = ask_the_door(
        &path,
        &law_ask("third", 135),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        third.expect("the third plugin's first ask answered on its next poll"),
        ALLOW,
        "the third plugin lost the driver's answer"
    );
    assert_eq!(service.compiles(), 1, "the third ask did not compile");
    assert_eq!(
        service.attempts(),
        3,
        "a failing component compiled more than once"
    );
}

/// One plugin holds one compile place beside the caps that stand: while
/// its first component compiles, an ask of the same plugin for another
/// component is met busy at once and starts nothing, and another
/// plugin takes the second of the two places. Before the per-plugin cap
/// stood, each plugin could stack its own slow compiles beside the
/// first, and two such plugins held every other plugin waiting.
#[test]
fn one_plugin_holds_one_compile_place_and_another_plugin_gets_the_second() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    // The compiles run until the law lets them go. The door frees the
    // plugin's place at two hundred, and the asker gives up at a hundred
    // and fifty: the compiles stand abandoned, each holding its place.
    let hold = service.hold_compiles();
    service.set_compile_wait(Duration::from_millis(200));
    let release = Release::new();
    let abandoned = |plugin: &'static str, key: u64, code: Vec<u8>| {
        let path = path.clone();
        let release = release.clone();
        thread::spawn(move || {
            let mut a = law_ask(plugin, key);
            a.code = Code::Component(code);
            let reported = ask_the_door_report(
                &path,
                &a,
                vec![Script::Say],
                &release,
                Duration::from_secs(30),
                Some(Duration::from_millis(150)),
            );
            assert!(
                matches!(reported.receipt, Err(Stopped::Late)),
                "{plugin}: the ask read otherwise: {:?}",
                reported.receipt
            );
        })
    };
    let one = abandoned("held", 141, PROBE.to_vec());
    // Past the door's bound, where the plugin's place frees, and inside
    // the compile.
    place_freed_under_its_compile(&service);
    let what = "a second component of a plugin with a compile standing";
    met_busy(&service, &hold, &path, &release, what, |n| {
        let mut second = law_ask("held", 1420 + n);
        second.code = Code::Component(probe_variant(1));
        second
    });
    assert_eq!(
        service.compiling(),
        1,
        "the second component of one plugin took a place"
    );
    // Another plugin: the second place is its, and its compile runs.
    let two = abandoned("other", 143, probe_variant(2));
    wait_until("the second place is taken", || service.compiling() == 2);
    one.join().expect("the first abandoned ask ends");
    two.join().expect("the second abandoned ask ends");
    drop(hold);
    wait_until("the two compiles end", || service.compiling() == 0);
    assert_eq!(
        service.compiles(),
        2,
        "the plugin's second component compiled beside its first"
    );
    assert_eq!(
        service.attempts(),
        2,
        "the busy ask of one plugin began a compile"
    );
}

/// A compile that failed after its ask had timed out is remembered
/// like any other: the ask that abandoned at its own bound never heard
/// of the failure, and the next ask of those bytes answers it at once,
/// with no place and no compile. A busy answer is no failure to
/// remember: the ask that was met busy entered nothing into the memory,
/// and the next ask of its bytes runs a compile of its own.
#[test]
fn a_failure_after_the_asks_bound_is_remembered_and_a_busy_answer_is_not() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    // Part one: the asker is gone at its own bound, a hundred, before
    // the stub's three hundred ends and the compile is refused: the
    // door's thread keeps the failure all the same.
    service.set_compile_delay(Duration::from_millis(300));
    let mut a = law_ask("late-fail", 151);
    a.code = Code::Component(refused_component(3));
    let reported = ask_the_door_report(
        &path,
        &a,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
        Some(Duration::from_millis(100)),
    );
    assert!(
        matches!(reported.receipt, Err(Stopped::Late)),
        "the ask read otherwise: {:?}",
        reported.receipt
    );
    wait_until("the late refusal ran", || service.attempts() == 1);
    wait_until("the late refusal was remembered", || {
        service.failures() == 1
    });
    // The next ask of those bytes answers the same failure at once.
    // Bounded: the refused compile's door thread frees the plugin's
    // place as it lands its word, and should it never free, the law
    // fails with a word rather than spinning.
    let mut a2 = law_ask("late-fail", 152);
    a2.code = Code::Component(refused_component(3));
    let mut answer = None;
    for _ in 0..5_000 {
        let (got, _seen) = ask_the_door(
            &path,
            &a2,
            vec![Script::Say],
            &release,
            Duration::from_secs(30),
        );
        if matches!(got, Err(Stopped::Ended(Ended::Full))) {
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        answer = Some(got);
        break;
    }
    let answer = answer.expect("the abandoned compile's place never freed");
    match answer {
        Err(Stopped::Ended(Ended::Failed(why))) => assert!(
            why.contains("does not compile"),
            "the remembered failure lost the words: {why}"
        ),
        other => panic!("the ask after the abandoned failure read {other:?}"),
    }
    assert_eq!(
        service.attempts(),
        1,
        "the abandoned compile's bytes compiled again"
    );
    assert_eq!(
        service.compiling(),
        0,
        "the answered failure took a compile place"
    );
    // Part two: two slow failing components hold both places; a third
    // ask of bytes the memory has never seen is met busy, and enters
    // nothing. When the two refusals land, only theirs stand; the
    // busy ask's next poll runs a compile of its own bytes.
    service.set_compile_delay(Duration::ZERO);
    let hold = service.hold_compiles();
    let abandons = |plugin: &'static str, key: u64, tag: u8| {
        let path = path.clone();
        let release = release.clone();
        thread::spawn(move || {
            let mut a = law_ask(plugin, key);
            a.code = Code::Component(refused_component(tag));
            let reported = ask_the_door_report(
                &path,
                &a,
                vec![Script::Say],
                &release,
                Duration::from_secs(30),
                Some(Duration::from_millis(150)),
            );
            assert!(
                matches!(reported.receipt, Err(Stopped::Late)),
                "{plugin}: the ask read otherwise: {:?}",
                reported.receipt
            );
        })
    };
    let one = abandons("busy-a", 161, 4);
    let two = abandons("busy-b", 162, 5);
    wait_until("both places are held", || service.compiling() == 2);
    let what = "the third component of a full set";
    met_busy(&service, &hold, &path, &release, what, |n| {
        let mut third = law_ask("busy-c", 1630 + n);
        third.code = Code::Component(refused_component(6));
        third
    });
    assert_eq!(
        service.failures(),
        1,
        "a busy answer entered the failure memory"
    );
    one.join().expect("the first abandoned ask ends");
    two.join().expect("the second abandoned ask ends");
    drop(hold);
    wait_until("both refusals landed", || {
        service.attempts() == 3 && service.failures() == 3
    });
    // The busy ask remembered nothing: its next ask compiles its own
    // bytes and is refused afresh.
    let mut fourth = law_ask("busy-c", 164);
    fourth.code = Code::Component(refused_component(6));
    let (answer, _seen) = ask_the_door(
        &path,
        &fourth,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    match answer {
        Err(Stopped::Ended(Ended::Failed(why))) => assert!(
            why.contains("does not compile"),
            "the busy ask's own bytes answered without a compile: {why}"
        ),
        other => panic!("the ask after the busy answer read {other:?}"),
    }
    assert_eq!(
        service.attempts(),
        4,
        "the busy ask's bytes were answered from a memory they never entered"
    );
    assert_eq!(
        service.failures(),
        4,
        "the fourth refusal was not remembered"
    );
}

/// The record of a compile that outlived its ask is not lost with the
/// timeout. In production the asker's compile bound never exceeds the
/// door's, so the asker of an overrun compile is gone before the door
/// speaks: it leaves with nothing, as it did before the late word. The
/// entry stands in the cache and on the list of entries stored and not
/// yet reported, and the next ask of those bytes is met with the
/// door's word naming it before anything else — the asker takes the
/// record of the compile, and core binds it to that ask's bytes as it
/// binds every report (G2). That ask deletes nothing and compiles
/// nothing (J2): it is answered busy, as one whose place is taken is
/// — the gate holds, fails closed, and asks again next poll — and the
/// entry it was told of stands for the ask that comes with the record.
/// Before the list stood, the record was heard by no asker at all and
/// every poll compiled the bytes again; before the busy answer stood,
/// the very ask that carried the word deleted the entry and started a
/// second over-bound compile of the same bytes.
#[test]
fn the_late_entry_of_an_abandoned_compile_reaches_the_next_ask() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    // The stub compile runs nine hundred; the door waits three
    // hundred; the asker's compile bound is a hundred and fifty — the
    // production shape, the asker never outlasting the door.
    service.set_compile_delay(Duration::from_millis(900));
    service.set_compile_wait(Duration::from_millis(300));
    let release = Release::new();
    let first = ask_the_door_report(
        &path,
        &law_ask("late-list", 121),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
        Some(Duration::from_millis(150)),
    );
    assert!(
        matches!(first.receipt, Err(Stopped::Late)),
        "the asker of the overrun compile read otherwise: {:?}",
        first.receipt
    );
    assert!(
        first.reported.is_none(),
        "the abandoned ask heard the word it could not have"
    );
    // The compile ends on its thread and remembers its entry,
    // unreported; its place in the caps frees with it. The law waits
    // the word onto the list before the next ask is sent, so no ask
    // races the late compile's last step.
    wait_until("the abandoned compile ended", || service.compiling() == 0);
    wait_until("the late entry landed unreported", || service.late() == 1);
    assert_eq!(service.compiles(), 1, "the abandoned compile did not land");
    // The next ask of these bytes, carrying no record: the door says
    // the late entry with its word before anything else, and the
    // asker keeps the record of the compile with it. The ask itself
    // deletes nothing and compiles nothing (J2): it ends busy, as one
    // whose place is taken does, and the entry it was told of stands
    // for the ask that comes with the record.
    let second = ask_the_door_report(
        &path,
        &law_ask("late-list", 122),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
        Some(Duration::from_secs(30)),
    );
    assert!(
        matches!(second.receipt, Err(Stopped::Ended(Ended::Full))),
        "the ask of the late entry it reported was not met busy: {:?}",
        second.receipt
    );
    assert_eq!(
        service.compiling(),
        0,
        "the busy ask of the late entry took a place"
    );
    let entry = second
        .reported
        .expect("the late entry reached the next ask of its bytes");
    assert!(
        entry.name.starts_with(&tehas_core::sum::sha256_hex(PROBE))
            && entry.name.ends_with(".cwasm"),
        "the word named another component's entry: {}",
        entry.name
    );
    // The record answers the ask after: deserialized, and the compile
    // count stands at one — the abandoned compile's own. The ask that
    // carried the word compiled nothing, and the entry it was told of
    // was not deleted to make room for a second compile.
    let mut third = law_ask("late-list", 123);
    third.cache = vec![entry];
    let (third, _seen) = ask_the_door_receipt(
        &path,
        &third,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        third.expect("the recorded ask answered").bytes,
        ALLOW,
        "the late entry the next ask carried did not answer"
    );
    assert_eq!(
        service.compiles(),
        1,
        "the late entry was dropped and compiled afresh: {} compiles",
        service.compiles()
    );
}

/// The door's record reports ride only an ask that showed the new
/// shape: an ask written before the record's tail stood decodes as one
/// that takes no reports, and its answer is the plain returned bytes
/// even when the door kept a new entry — the entry stands in the cache
/// all the same. An ask of the new shape is answered with the report
/// of its store.
#[test]
fn an_old_shape_ask_is_answered_the_way_it_was_before_the_reports() {
    let (service, path, _keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let mut old = law_ask("skew", 91);
    old.takes_reports = false;
    let (receipt, _seen) = ask_the_door_receipt(
        &path,
        &old,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let receipt = receipt.expect("the old-shape ask is answered");
    assert_eq!(receipt.bytes, ALLOW, "the old ask lost its answer");
    assert!(
        receipt.entry.is_none(),
        "the door sent a record report to an ask that takes none"
    );
    assert_eq!(
        service.compiles(),
        1,
        "the old ask's bytes did not compile and store"
    );
    // The same bytes, asked in the new shape: the unrecorded ask drops
    // the entry, compiles, and its answer reports the store.
    let (again, _seen) = ask_the_door_receipt(
        &path,
        &law_ask("skew", 92),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let again = again.expect("the new-shape ask is answered");
    assert!(
        again.entry.is_some(),
        "a new-shape ask got no report of its store"
    );
    assert_eq!(
        service.compiles(),
        2,
        "the new-shape ask did not compile to store"
    );
}

/// What an ask may deserialize is bounded by the record it carries
/// (H5), end to end through the door: the answer that stored an entry
/// reports its name and its bytes' sha256 truly; an ask of the same
/// bytes with no record compiles again instead of deserializing; and so
/// does an ask whose record does not match the entry's bytes.
#[test]
fn the_storing_answer_reports_its_entry_and_an_unrecorded_ask_never_deserializes() {
    let (service, path, keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let ask_again = |key: u64, records: Vec<door::CacheEntry>| {
        let mut a = law_ask("recorded", key);
        a.cache = records;
        let (receipt, _seen) = ask_the_door_receipt(
            &path,
            &a,
            vec![Script::Say],
            &release,
            Duration::from_secs(30),
        );
        receipt.expect("the ask answered")
    };
    let first = ask_again(71, Vec::new());
    assert_eq!(service.compiles(), 1, "the first ask did not compile");
    let entry = first.entry.expect("the storing ask reported its entry");
    // The report names the standing file truly: the name is the cache's
    // own, and the sha256 is the sha256 of the bytes that stand there.
    let file = fs::read(keep.path().join("var/op/cache").join(&entry.name))
        .expect("the reported entry stands");
    assert_eq!(
        entry.sha256,
        tehas_core::sum::sha256_hex(&file),
        "the answer's report lied about its entry"
    );
    // The same bytes with no record: the entry is deleted and the ask
    // is answered by a compile, never by the unvouched file.
    let unrecorded = ask_again(72, Vec::new());
    assert_eq!(service.compiles(), 2, "an unrecorded ask deserialized");
    assert!(
        unrecorded.entry.is_some(),
        "the recompile reported no entry to record afresh"
    );
    // A record that does not match the entry's bytes: same ending.
    let lie = door::CacheEntry {
        name: entry.name.clone(),
        sha256: "0".repeat(64),
    };
    let recorded_wrong = ask_again(73, vec![lie]);
    assert_eq!(
        service.compiles(),
        3,
        "a mismatching record fell through to a deserialization"
    );
    // With the record the recompile just reported, the ask deserializes.
    let right = recorded_wrong
        .entry
        .expect("the recompile reported its entry");
    let _ = ask_again(74, vec![right]);
    assert_eq!(service.compiles(), 3, "the recorded ask compiled again");
}

/// The door does not know where a package was built, so an external
/// module passes it as any other does (the decision of 2026-12-16): the
/// law of the second ask, given a vetted entry whose module is external.
/// Core reads the list through its own parse, holds the bytes it sends
/// to the door to the entry's hash of them through the one lookup that
/// covers the rebuilt and the external maps alike, and the door's audit,
/// caps and cache answer them the way they answer a rebuilt component:
/// the first ask compiles and answers, the second deserializes with no
/// new compile, and the entry the door stores is keyed by the very sha
/// the vetted entry names.
#[test]
fn an_external_component_deserializes_and_does_not_compile_again() {
    let probe_sha = tehas_core::sum::sha256_hex(PROBE);
    let list = tehas_core::plugin::vetted::parse(
        json!({
            "api": 1, "serial": 1, "expires": "2027-01-01T00:00:00Z",
            "plugins": [{
                "name": "whiteboard", "asks": [], "model": false,
                "needs": {"tehas": "2.3"}, "state": "vetted",
                "vetted": {
                    "repo": "example/tehas-plugin-whiteboard",
                    "commit": SHA, "version": "0.3.1",
                    "dist_sha256": "f".repeat(64),
                    "manifest_sha256": "c".repeat(64),
                    "vendor": {}, "wasm": {},
                    "external": {
                        "wasm": {"probe.wasm": {"sha256": probe_sha}},
                        "source": format!("example/tehas-plugin-whiteboard@{SHA}"),
                    },
                    // concat, as core's own policy worlds: the label
                    // words keep their one owner in the counts.
                    "grants": ["view"],
                    "policy": concat!("tehas", ":plugin@2.0.0"),
                    "tests": "passed", "blessed": false, "state": "vetted",
                    "at": "2026-12-16T00:00:00Z", "by": "vet.yml",
                },
            }],
        })
        .to_string()
        .as_bytes(),
    )
    .expect("a vetted list carrying an external entry parses and validates");
    let entry = list.plugins[0]
        .vetted
        .as_ref()
        .expect("the vetted row carries its entry");
    assert_eq!(
        entry.provenance(),
        tehas_core::plugin::vetted::Provenance::External
    );
    // The check core makes before it sends the bytes anywhere: the same
    // lookup for either provenance, and these bytes answer to its hash.
    assert_eq!(
        entry.module_sha256("probe.wasm"),
        Some(probe_sha.as_str()),
        "the entry does not hash the bytes the ask sends"
    );
    let (service, path, keep) = open_door(
        Operator::new(4).expect("an operator"),
        my_peer(),
        String::new(),
    );
    let release = Release::new();
    let (receipt, _seen) = ask_the_door_receipt(
        &path,
        &law_ask("external-whiteboard", 90),
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    let receipt = receipt.expect("the first ask of the external module answered");
    let record = receipt
        .entry
        .expect("the storing ask reported its entry to carry");
    assert_eq!(
        receipt.bytes, ALLOW,
        "the external run lost the driver's answer"
    );
    assert_eq!(service.compiles(), 1, "the first ask did not compile");
    let mut second = law_ask("external-whiteboard", 91);
    second.cache = vec![record];
    let (answer, _seen) = ask_the_door(
        &path,
        &second,
        vec![Script::Say],
        &release,
        Duration::from_secs(30),
    );
    assert_eq!(
        answer.expect("the second ask answered"),
        ALLOW,
        "the cached external run lost the driver's answer"
    );
    assert_eq!(service.compiles(), 1, "the second ask compiled again");
    let entries: Vec<String> = fs::read_dir(keep.path().join("var/op/cache"))
        .expect("the cache's directory")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        entries.len(),
        1,
        "the cache kept more than one entry: {entries:?}"
    );
    assert!(
        entries[0].starts_with(&probe_sha) && entries[0].ends_with(".cwasm"),
        "the stored entry is not keyed by the hash the vetted entry names: {}",
        entries[0]
    );
}
