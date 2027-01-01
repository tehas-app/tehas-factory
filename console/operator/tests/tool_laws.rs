//! The tool-call proof (tehas-app/tehas-factory#3298): the plugin's
//! call answered through `model.chat` on the real operator door. The
//! door's run links the model port to the asker's channel: the gifted
//! socketpair, read by a scripted core that records every frame and
//! answers the chat as the law asks, and the run's answer is the
//! model's own text, held by the door's probe component
//! (`tests/tool_laws/probe.wat`) out of the chat's place. What the
//! model answered must ride the door's frames to the asker byte for
//! byte.
//!
//! These laws replace the container-stdout proofs of
//! tehas-app/tehas-factory#2763, whose trio stood in the world before
//! the door (the operator runs plugins on wasmtime; there are no
//! containers): a granted call that answers one JSON object answers the
//! run through, one over the cap of one output field is cut, and the
//! run leaves nothing standing. Here the run's slot and the operator's
//! directories stand where the container stood, and the call answers
//! through `model.chat`.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tehas_core::plugin::channel::{read_frame, Answer, ChatAnswer, Frame, Reply, Request};
use tehas_core::plugin::door::{Ended, Grant};
use tehas_operator::ask::ask;
use tehas_operator::service::{Ask, Peer, Service, Stopped};
use tehas_operator::{Operator, LINE_MAX};

mod door_keeper;

/// The probe: it calls `model.chat` once through the canonical ABI and
/// answers the run with the model's own text.
const PROBE: &str = include_str!("tool_laws/probe.wat");

/// The run's ctx, a gate's own.
const CTX: &str = r#"{"trigger":"gate"}"#;

/// The token ask the probe's request carries; the law reads it back off
/// the frame the channel carried.
const ASKED_TOKENS: u32 = 50;

/// The prompt the probe's request carries: three bytes, one token, so a
/// grant of 100 holds every call a law scripts.
const PROMPT: &str = "law";

/// The tokens a scripted core says its answer used.
const USED_TOKENS: u32 = 9;

/// One JSON object, small: the answer a granted call deserves whole.
fn one_object() -> String {
    r#"{"verdict":"allow","note":"the model's whole object","items":[1,2,3]}"#.to_string()
}

// The peer, the door and its asks.

/// The peer the door of a law admits: this process, with its own group,
/// as the kernel of a live connection names it.
fn my_peer() -> Peer {
    let (ours, theirs) = UnixStream::pair().expect("a connection");
    let cred = tehas_operator::service::cred_of(&theirs).expect("the kernel reads its peer");
    drop(ours);
    Peer::new(cred.uid, "law".to_string(), "lawgrp".to_string(), cred.gid)
}

/// The operator's own directory for a law's door, standing under `keep`
/// at 0700 as the instance's bootstrap makes it.
fn op_dir(keep: &Path) -> PathBuf {
    let op = keep.join("var/op");
    fs::create_dir_all(&op).expect("the operator's directory");
    fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("the door's own 0700");
    op
}

/// A door serving its own socket in a thread of its own, with the
/// operator's own directory ready under the keeper's place for it to
/// build runs in; the keeper holds both, and stands over the place
/// until the door's threads have ended their writing: see
/// `door_keeper`.
fn open_door(cap: usize) -> (Arc<Service>, PathBuf, PathBuf, door_keeper::Keeper) {
    let keep = tempfile::tempdir().expect("the instance's place");
    let path = keep.path().join("op.sock");
    let listener = UnixListener::bind(&path).expect("the door's socket");
    let service = Arc::new(Service::new(
        Operator::new(cap).expect("an operator"),
        my_peer(),
        String::new(),
        op_dir(keep.path()),
    ));
    let door = service.clone();
    thread::spawn(move || {
        let _ = door.serve(&listener);
    });
    let keeper = door_keeper::Keeper::new(service.clone(), keep);
    (service, path, op_dir(keeper.path()), keeper)
}

/// The probe's bytes: the audit reads binary and the door compiles
/// binary, so the law's text becomes a binary component here, before
/// the ask is built, the way the module laws parse their text.
fn probe_bytes() -> Vec<u8> {
    wat::parse_str(PROBE).expect("the probe is a component")
}

/// One ask of the door: the probe's bytes, this plugin, the model
/// grant. The run's out, work and state are the door's own and are not
/// sent on the ask: the door builds them for the run.
fn law_ask(plugin: &str, key: u64) -> Ask {
    let mut a = Ask::new(
        plugin.to_string(),
        vec![Grant::Model { tokens: 100 }],
        30_000,
        CTX.to_string(),
        probe_bytes(),
    );
    a.key = key;
    a.id = 1;
    a
}

/// The core's end of a run's channel: it answers every chat it is sent
/// with the law's text and token figure, and records every frame.
fn core_side(
    text: String,
    tokens: u32,
    mut theirs: UnixStream,
    seen: Arc<Mutex<Vec<Frame>>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while let Ok(frame) = read_frame(&mut theirs) {
            seen.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(frame.clone());
            let body = Reply::Answer(Answer::Chat(ChatAnswer {
                text: text.clone(),
                tokens,
            }))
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

/// One full ask of the door, on a connection of its own: the asker's
/// answer, and the frames its channel's core side was sent.
fn ask_the_door(
    path: &Path,
    a: &Ask,
    answer: &str,
    limit: Duration,
) -> (Result<Vec<u8>, Stopped>, Vec<Frame>) {
    let mut stream = UnixStream::connect(path).expect("the door's socket");
    let (ours, theirs) = UnixStream::pair().expect("the run's channel");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let core = core_side(answer.to_string(), USED_TOKENS, theirs, seen.clone());
    let asked = ask(&mut stream, a, &ours, limit);
    drop(ours);
    let _ = core.join();
    let frames = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    (asked, frames)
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

/// Law: a run whose component calls `model.chat` and is answered one
/// JSON object gets that answer whole through the door frames to the
/// caller. The bytes the core answered with are the bytes the asker
/// reads back, byte for byte, with nothing added and nothing cut, and
/// the answer came through the channel: the core side was sent exactly
/// one chat, the probe's request whole.
#[test]
fn the_models_answer_rides_the_doors_frames_whole() {
    let (service, path, _op, _keep) = open_door(4);
    let answer = one_object();
    let (asked, frames) = ask_the_door(
        &path,
        &law_ask("tool-law", 1),
        &answer,
        Duration::from_secs(30),
    );
    let bytes = asked.expect("the run answered");
    assert_eq!(bytes, answer.as_bytes(), "the answer did not arrive whole");
    assert_eq!(frames.len(), 1, "the probe did not call its model once");
    match Request::decode(frames[0].call, &frames[0].body).expect("a request of the channel") {
        Request::Chat(chat) => {
            assert_eq!(chat.messages.len(), 1, "the probe asked no message");
            assert_eq!(chat.messages[0].content, PROMPT, "the prompt was cut");
            assert_eq!(chat.max_tokens, ASKED_TOKENS, "the ask was cut");
        }
        other => panic!("the door sent {other:?}, not the probe's chat"),
    }
    assert_eq!(service.started(), 1, "the run did not start once");
    wait_until("the door holds no finished run", || service.running() == 0);
}

/// Law: a finished run leaves nothing standing. The door's slot is free
/// again — with a door that holds one run at a time, the next run of
/// the very same plugin takes the slot and answers — and the run's
/// directories are gone from the operator's runs set, with nothing of
/// the run left in the plugin's own state directory, where the service
/// keeps files between its runs.
#[test]
fn the_run_leaves_nothing_standing_after_its_answer() {
    let (service, path, op, _keep) = open_door(1);
    let answer = one_object();
    let (asked, _frames) = ask_the_door(
        &path,
        &law_ask("tool-law", 1),
        &answer,
        Duration::from_secs(30),
    );
    let bytes = asked.expect("the first run answered");
    assert_eq!(
        bytes,
        answer.as_bytes(),
        "the first answer did not arrive whole"
    );
    wait_until("the door holds no finished run", || service.running() == 0);
    // The runs directory is made when the door opens, so it must be
    // seen standing: an absent directory would let a law that never
    // watched the directory at all count as empty.
    wait_until(
        "the runs directory stands and holds nothing",
        || match fs::read_dir(op.join("runs")) {
            Ok(entries) => entries.count() == 0,
            Err(_) => false,
        },
    );
    let runs = fs::read_dir(op.join("runs"))
        .expect("the runs directory stands: the door makes it when it opens");
    assert_eq!(
        runs.count(),
        0,
        "a finished run left its set in the runs directory"
    );
    // The plugin's own directory stands between its runs by the
    // operator's design, named by the operator itself; the run's own
    // files port opens it, so the law holds it already standing and
    // reads it without making it: a helper that made the directory
    // would carry the law's own premise.
    let state = op.join("state").join("tool-law");
    let left = fs::read_dir(&state)
        .expect("the plugin's state directory already stands from the run's own files port");
    assert_eq!(
        left.count(),
        0,
        "a finished run left files in the plugin's state directory"
    );
    // The slot and the plugin's place are free again: with a door that
    // holds one run at a time, the next run of the very same plugin
    // takes them.
    let (asked, _frames) = ask_the_door(
        &path,
        &law_ask("tool-law", 2),
        &answer,
        Duration::from_secs(30),
    );
    let bytes = asked.expect("the next run took the freed slot");
    assert_eq!(
        bytes,
        answer.as_bytes(),
        "the second answer did not arrive whole"
    );
    wait_until("the door holds no finished run", || service.running() == 0);
    assert_eq!(service.started(), 2, "the door did not start both runs");
}

/// Law: the answer caps are the ones the door truly keeps, and they
/// refuse, never cut. The 16 KiB `LINE_MAX` of one output field is the
/// cap of the door's log lines alone: a model answer past it, yet short
/// of the door's own answer bytes, stands whole before the asker, with
/// no cut on it. Past the door's answer bytes, 64 KiB, the door fails
/// the run outright and names the failure. This is the honest door
/// shape of the cut leg of the replaced container proof of
/// tehas-app/tehas-factory#2763: there a tool's answer rode the log
/// lines and was cut there; here the call's answer rides the channel,
/// where the caps refuse whole runs rather than cut bytes in place.
#[test]
fn the_answer_caps_refuse_and_never_cut() {
    let (service, path, _op, _keep) = open_door(4);
    // Past the cap of one output field, short of the door's answer
    // bytes: no cut stands here, and none may.
    let whole = format!(
        r#"{{"verdict":"allow","filler":"{}"}}"#,
        "x".repeat(LINE_MAX)
    );
    assert!(
        whole.len() > LINE_MAX,
        "the script is not past the line cap"
    );
    let (asked, _frames) = ask_the_door(
        &path,
        &law_ask("tool-law", 1),
        &whole,
        Duration::from_secs(30),
    );
    let bytes = asked.expect("the line cap refused an answer it does not govern");
    assert_eq!(
        bytes,
        whole.as_bytes(),
        "a cap cut an answer it does not govern",
    );
    // Past the door's answer bytes, 64 KiB: the whole run fails, and
    // the failure is named, not answered with cut bytes.
    let past = format!(
        r#"{{"verdict":"allow","filler":"{}"}}"#,
        "x".repeat(64 * 1024 + 8)
    );
    let (asked, _frames) = ask_the_door(
        &path,
        &law_ask("tool-law", 2),
        &past,
        Duration::from_secs(30),
    );
    match asked {
        Err(Stopped::Ended(Ended::Failed(e))) => assert!(
            e.to_string().contains("the run's answer is past its bytes"),
            "the door named another failure: {e}",
        ),
        other => panic!("a past-its-bytes answer came back {other:?}, not a named failed run",),
    }
    wait_until("the door holds no finished run", || service.running() == 0);
}
