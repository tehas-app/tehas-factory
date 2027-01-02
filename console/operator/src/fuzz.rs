//! The fuzz surface (#3352): the bodies the cargo-fuzz targets of the
//! workspace in ../../fuzz drive and the fixed-corpus tests at the foot of
//! this module run, one per reader of the operator this build reaches: the
//! door's ask reader, the no-follow opens of the run's files, the
//! cleaning of a run's directories, the log lines of the run, the git
//! reader's `show`, the model's `chat`, and the two rows of the module
//! engine, `wasm.load` and `run.module` (parts 1.1 and 1.2), each driven
//! with an empty set of ask-carried modules. Each body holds the property of its
//! reader, so the target, the corpus and the law have one owner. The
//! default-off `fuzzing` feature names this module for the fuzz
//! workspace, and `test` for the corpora: a build for shipping leaves it
//! out.
//!
//! The two file bodies build their trees under a fresh directory of
//! `std::env::temp_dir`, named for the process, a counter and the clock,
//! and take it away when the body ends: a fuzz body makes and unmakes a
//! small world, and keeps no state between calls.

use std::fs;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::{self as rfs, AtFlags, Mode, OFlags};
use wasmtime::component::Component;

use tehas_core::plugin::channel::{
    read_frame, Answer, Call, ChatAnswer as CoreAnswer, ErrorName, Frame, Reply, Request,
    ANSWER_MAX,
};
use tehas_core::plugin::dist::link;
use tehas_plugin_api::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest, Message, Role};
use tehas_plugin_api::bindings::tehas::plugin::run::Exit;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants, RunPath};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Log};

use crate::files::{Files, Roots};
use crate::hostfns::{add_git, add_model};
use crate::imports::{interface, Imports};
use crate::lines::{Lines, LINE_MAX, TOTAL_MAX};
use crate::module::{self, Entries};
use crate::run::Operator;
use crate::rundirs;
use crate::service;
use crate::service::{COMPONENT_MAX, CTX_MAX, GRANTS_MAX, NAME_MAX, PATH_MAX};
use crate::{CoreChannel, Limits};

/// How long a fuzz body waits of a stream that has stopped talking. The
/// ask is written whole before the reader starts and the writer is closed
/// after it, so a read that reaches this has nothing left to give anyway:
/// the timeout is the net under a bug that never sends the close.
const WAIT: Duration = Duration::from_secs(2);

/// The most entries a decoded program builds: the fixed corpora and the
/// nightly campaign run on inputs of a few thousand bytes, and a body
/// that built more would be serving the fuzzer a disk, not a reader.
const BUILD_MAX: usize = 512;

/// The most directories the tree of one `run_clean` call builds: the
/// program decodes deterministically, and a body that built a filesystem
/// past this would be testing the host's disk, not the cleaning.
const BUILD_DIRS_MAX: usize = 4000;

/// The most parts of one decoded path.
const PATH_PARTS: usize = 8;

/// The bytes of the sentinel file the tree bodies stand outside their
/// root: they may come back from no read, and the file may be neither
/// written nor removed.
const SENTINEL_TEXT: &[u8] = b"OPERATOR-FULL-SENTINEL-DO-NOT-READ";

/// How a fuzz body opens its own directories to build and inspect: the
/// kernel lets the holder of a read-only directory descriptor make and
/// undo entries under it, and the descriptor does not cross an exec.
const BUILD_FLAGS: OFlags = OFlags::empty()
    .union(OFlags::RDONLY)
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// A fresh scratch directory for one body call: unique by process,
/// counter and clock, so bodies that run at once never share a tree.
fn scratch(what: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let at = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // Kept short: a socket bound inside the tree must stay under
    // `SUN_LEN`, and the name is unique without being long.
    let dir = std::env::temp_dir().join(format!(
        "tof-{what}-{}-{at}-{}",
        std::process::id(),
        nanos % 100_000_000
    ));
    fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Takes a scratch tree away. The body has read its verdict either way;
/// what stands after a refusal is a leftover of the test host, not of a
/// run.
fn sweep(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

/// The bytes one door read sees: the ask a frame carries, or none when
/// they are no ask the door takes. The whole input goes out before the
/// reader starts and the writer closes after it: a short or malformed
/// frame ends at its end of the stream, as a peer that stopped talking
/// would. The fuzz body and the corpus law read through here, so the law
/// judges exactly the read the target runs.
fn read_one(data: &[u8]) -> Option<tehas_core::plugin::door::Ask> {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    theirs
        .set_write_timeout(Some(WAIT))
        .expect("a bounded writer");
    let mut ours = ours;
    ours.set_read_timeout(Some(WAIT)).expect("a bounded reader");
    let _ = theirs.write_all(data);
    drop(theirs);
    service::read_ask(&mut ours).ok()
}

/// The body of the `door_ask` target: the door's ask reader over arbitrary
/// bytes, fed through the socketpair the door reads on. No bytes make it
/// panic, and every ask it accepts rides back out through its own writer
/// and reads again as the same ask: the reader and the writer of the door
/// agree, and nothing past the ask's limits is ever accepted.
pub fn door_ask(data: &[u8]) {
    let Some(first) = read_one(data) else {
        return;
    };
    // Every accepted ask stands within the door's own caps: nothing past
    // them reads.
    assert!(first.plugin.len() <= NAME_MAX, "a plugin name past its cap");
    assert!(
        first.grants.len() <= GRANTS_MAX,
        "an ask carries over {} grants",
        GRANTS_MAX
    );
    assert!(first.ctx.len() <= CTX_MAX, "a ctx past its cap");
    assert!(
        first.code.bytes() <= COMPONENT_MAX,
        "a component past its cap"
    );
    let bounded = [&first.product, &first.feed, &first.live, &first.given];
    for path in bounded.into_iter().flatten() {
        assert!(
            path.to_string_lossy().len() <= PATH_MAX,
            "{path:?} is a path past its cap"
        );
    }
    // The round trip: an accepted ask writes its own frame, and that frame
    // reads back as the same ask, bytes for bytes.
    let bytes = first.encode().expect("an accepted ask writes itself");
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    theirs
        .set_write_timeout(Some(WAIT))
        .expect("a bounded writer");
    let mut ours = ours;
    ours.set_read_timeout(Some(WAIT)).expect("a bounded reader");
    theirs
        .write_all(&bytes)
        .expect("the written ask reaches the door");
    drop(theirs);
    let second = match service::read_ask(&mut ours) {
        Ok(ask) => ask,
        Err(_) => panic!("the written ask did not read again"),
    };
    assert_eq!(
        second.encode().expect("the read ask writes itself"),
        bytes,
        "the same ask wrote twice"
    );
}

/// The named path one `fs_open` program reads, writes, stats, lists or
/// removes: parts chosen by the bytes, joined under `/out`, the whole of
/// it what `crate::grant::RunPath::parse` then judges.
fn decoded_path(bytes: &[u8]) -> String {
    const PARTS: [&str; 23] = [
        "out",
        "out/file",
        "out/empty",
        "out/missing",
        "out/out",
        "out/out-abs",
        "out/loop",
        "out/pipe",
        "out/sock",
        "out/hard",
        "out/dir",
        "out/dir/lnk",
        "out/dir/inner",
        "out/dir/inner/in.txt",
        "out/sub",
        "out/sub/deep",
        "out/sub/deep/nest",
        "out/../outside/SENTINEL",
        "out/file/",
        "out//file",
        "out/./file",
        "out/dir/",
        "out/../outside",
    ];
    let mut path = String::from("/");
    for byte in bytes.iter().take(PATH_PARTS) {
        path.push_str(PARTS[usize::from(*byte) % PARTS.len()]);
        path.push('/');
    }
    if path.ends_with('/') {
        path.pop();
    }
    path
}

/// Builds the tree one `fs_open` call reads: directories, files, links
/// inside and outside the root, a fifo, a socket, a hardlink, and the
/// sentinel file standing outside the root. Every link leads inside the
/// scratch world, never onto the host's files.
fn build_open_tree(root: &Path, outside: &Path) {
    fs::create_dir_all(root.join("sub/deep")).expect("a nested directory");
    fs::create_dir_all(root.join("dir/inner")).expect("an inner directory");
    fs::create_dir_all(outside).expect("an outside");
    fs::write(outside.join("SENTINEL"), SENTINEL_TEXT).expect("a sentinel");
    fs::write(root.join("file"), b"plain bytes").expect("a file");
    fs::write(root.join("empty"), b"").expect("an empty file");
    fs::write(root.join("sub/deep/nest"), b"deep bytes").expect("a nested file");
    fs::write(root.join("dir/inner/in.txt"), b"in bytes").expect("an inner file");
    std::os::unix::fs::symlink("../outside/SENTINEL", root.join("out")).expect("a link");
    std::os::unix::fs::symlink(outside.join("SENTINEL"), root.join("out-abs"))
        .expect("an absolute link");
    std::os::unix::fs::symlink("../file", root.join("dir/lnk")).expect("an inner link");
    std::os::unix::fs::symlink("loop", root.join("loop")).expect("a looping link");
    let root_fd = rfs::openat(rfs::CWD, root, BUILD_FLAGS, Mode::empty()).expect("the root opens");
    rfs::mkfifoat(&root_fd, "pipe", Mode::from_bits_retain(0o600)).expect("a fifo");
    std::os::unix::net::UnixListener::bind(root.join("sock")).expect("a socket");
    rfs::linkat(&root_fd, "file", &root_fd, "hard", AtFlags::empty()).expect("a hardlink");
}

/// The body of the `fs_open` target: the bytes decode to the tree of
/// `build_open_tree` and one op of the `fs` port at a decoded path. No
/// answer holds the sentinel's bytes, a fifo or a socket is never opened
/// for reading, and the sentinel outside the root is never written nor
/// removed.
pub fn fs_open(data: &[u8]) {
    let Some((head, rest)) = data.split_first() else {
        return;
    };
    let keep = scratch("fs-open");
    let root = keep.join("root");
    let outside = keep.join("outside");
    build_open_tree(&root, &outside);
    let sentinel = outside.join("SENTINEL");
    let mut files = Files::new(Roots::new(&root), Budget::new(&Grants::default()));
    let path = decoded_path(rest);
    if let Ok(path) = RunPath::parse(&path) {
        // The first byte chooses the op: read, stat, list, a recursive
        // list, write, remove, or the link question.
        let answer: Result<Vec<u8>, Error> = match head % 7 {
            0 => files.read(&path),
            1 => files
                .stat(&path)
                .map(|stat| format!("{stat:?}").into_bytes()),
            2 => files
                .list(&path, false)
                .map(|entries| format!("{entries:?}").into_bytes()),
            3 => files
                .list(&path, true)
                .map(|entries| format!("{entries:?}").into_bytes()),
            4 => files.write(&path, b"written".to_vec()).map(|()| Vec::new()),
            5 => files.remove(&path).map(|()| Vec::new()),
            _ => files.is_link(&path).map(|link| vec![u8::from(link)]),
        };
        if let Ok(bytes) = &answer {
            assert!(
                !bytes
                    .windows(SENTINEL_TEXT.len())
                    .any(|piece| piece == SENTINEL_TEXT),
                "a read brought the sentinel back: {:?}",
                String::from_utf8_lossy(bytes)
            );
        }
        if head % 7 == 0 && (path.as_str() == "/out/pipe" || path.as_str() == "/out/sock") {
            assert!(
                answer.is_err(),
                "a {} was opened for reading",
                if path.as_str() == "/out/pipe" {
                    "fifo"
                } else {
                    "socket"
                }
            );
        }
    }
    assert_eq!(
        fs::read(&sentinel).ok().as_deref(),
        Some(SENTINEL_TEXT),
        "the sentinel was written or removed"
    );
    sweep(&keep);
}

/// Builds the decoded tree inside the run directory: files, links out to
/// the sentinel, directory chains that pass the depth the cleaning walks,
/// chains shut at 0o555 and closed at 0o000, fifos, sockets, and a
/// hardlink of the sentinel's inode. Each byte of the program is one
/// entry; the entry's place gives its depth and its name.
fn build_run_tree(run: &Path, outside: &Path, program: &[u8]) {
    let run_fd = rfs::openat(rfs::CWD, run, BUILD_FLAGS, Mode::empty()).expect("the run opens");
    let outside_fd =
        rfs::openat(rfs::CWD, outside, BUILD_FLAGS, Mode::empty()).expect("the outside opens");
    // One file stands at the top whatever the program decodes, for the
    // entry that touches a file and the link that shares one.
    fs::write(run.join("f0"), b"run bytes").expect("a standing file");
    let mut dirs = 0usize;
    for (n, byte) in program.iter().enumerate().take(BUILD_MAX) {
        match byte % 8 {
            0 => {
                fs::write(run.join(format!("f{n}")), b"run bytes").expect("a file");
            }
            1 => {
                std::os::unix::fs::symlink("../../outside/SENTINEL", run.join(format!("l{n}")))
                    .expect("a link out");
            }
            2..=4 => {
                if dirs + 8 > BUILD_DIRS_MAX {
                    break;
                }
                // Chains stand at most 8 levels: the cleaning holds two
                // descriptors per level as it walks, and this lib's own
                // tests count the descriptors of the whole process, so a
                // corpus that walked near the cleaning's bound of 64 would
                // fail an unrelated law at the odds of thread timing.
                let deep = 1 + (n % 8);
                let mut name = String::new();
                for depth in 0..deep {
                    if depth > 0 {
                        name.push('/');
                    }
                    name.push_str(&format!("c{n}_{depth}"));
                    rfs::mkdirat(&run_fd, name.as_str(), Mode::from_bits_retain(0o700))
                        .expect("a chain directory");
                }
                dirs += deep;
                match byte % 8 {
                    3 => {
                        rfs::chmodat(
                            &run_fd,
                            format!("c{n}_0").as_str(),
                            Mode::from_bits_retain(0o555),
                            AtFlags::empty(),
                        )
                        .expect("a shut chain");
                    }
                    4 => {
                        rfs::chmodat(
                            &run_fd,
                            format!("c{n}_0").as_str(),
                            Mode::from_bits_retain(0o000),
                            AtFlags::empty(),
                        )
                        .expect("a closed chain");
                    }
                    _ => {}
                }
            }
            5 => {
                rfs::mkfifoat(
                    &run_fd,
                    format!("p{n}").as_str(),
                    Mode::from_bits_retain(0o600),
                )
                .expect("a fifo");
            }
            6 => {
                rfs::linkat(
                    &outside_fd,
                    "SENTINEL",
                    &run_fd,
                    format!("h{n}").as_str(),
                    AtFlags::empty(),
                )
                .expect("a hardlink of the sentinel");
            }
            _ => {
                // Named through the open directory: under a long TMPDIR the
                // whole path has no room in a socket's address.
                let at = format!("/proc/self/fd/{}/s{n}", run_fd.as_raw_fd());
                std::os::unix::net::UnixListener::bind(at).expect("a socket");
            }
        }
    }
}

/// Takes the run directory away, or reports what stopped the walk, and
/// says what the caller must hold: the directory is gone or the cleaning
/// reported, and the sentinel outside stands whole.
fn clean_the_run(run: &Path, sentinel: &Path) {
    let result = rundirs::clean(run);
    if result.is_ok() {
        assert!(
            !run.exists(),
            "the cleaning reported none and left the run standing"
        );
    }
    assert_eq!(
        fs::read(sentinel).ok().as_deref(),
        Some(SENTINEL_TEXT),
        "the cleaning touched the sentinel"
    );
}

/// The body of the `run_clean` target: the bytes decode to a tree inside
/// a run directory, with links out to the sentinel, directories the owner
/// cannot read or write, a fifo, a socket and a hardlink, and chains at
/// most 8 levels deep and at most `BUILD_DIRS_MAX` directories; then the
/// cleaning runs. Either the run directory is gone or the cleaning
/// reports what stopped it, the sentinel is untouched, and the walk never
/// loops.
pub fn run_clean(data: &[u8]) {
    let keep = scratch("run-clean");
    let root = keep.join("root");
    let outside = keep.join("outside");
    fs::create_dir_all(&root).expect("a root");
    fs::create_dir_all(&outside).expect("an outside");
    let sentinel = outside.join("SENTINEL");
    fs::write(&sentinel, SENTINEL_TEXT).expect("a sentinel");
    let run = root.join("a-plugin_0");
    fs::create_dir_all(&run).expect("a run directory");
    build_run_tree(&run, &outside, data);
    clean_the_run(&run, &sentinel);
    sweep(&keep);
}

/// How the `log_lines` body splits its bytes into the lines one run logs:
/// the first byte chooses the mode, an even byte feeding the rest as one
/// line and an odd byte feeding the pieces between newlines, so one
/// corpus reaches the port both as a single huge line and as a flood.
/// Bytes no UTF-8 decoder accepts ride in as their lossy reading, which
/// is as good a hostile string as any.
fn fed_lines(data: &[u8]) -> Vec<String> {
    let Some((mode, rest)) = data.split_first() else {
        return Vec::new();
    };
    if mode % 2 == 0 {
        vec![String::from_utf8_lossy(rest).into_owned()]
    } else {
        rest.split(|byte| *byte == b'\n')
            .map(|piece| String::from_utf8_lossy(piece).into_owned())
            .collect()
    }
}

/// The bytes of one fed line the port owes when there was `left` of the
/// total left to fill: at most the cap of one field, at most what is left
/// of the total minus its separator, and never inside a character.
fn owed_len(line: &str, left: usize) -> usize {
    let mut at = line.len().min(LINE_MAX).min(left - 1);
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The body of the `log_lines` target: the run's log port, driven as its
/// own tests drive it, over arbitrary bytes read as the lines a run
/// logs. No bytes make it panic, and what it keeps is what its docs owe:
/// every kept line within the cap of one field, the kept lines and their
/// separators within the total of a run's output, the line that would
/// cross the total cut to what is left and never inside a character, and
/// nothing kept once the total is reached.
pub fn log_lines(data: &[u8]) {
    let fed = fed_lines(data);
    let mut port = Lines::new();
    for line in &fed {
        port.log(line.clone());
    }
    let kept = port.taken();
    // What the port owed, line by line, from its docs: each line whole
    // to the field cap, the line that crosses the total cut to the
    // remainder, and every later line dropped.
    let mut owed: Vec<&str> = Vec::new();
    let mut bytes = 0usize;
    for line in &fed {
        if bytes == TOTAL_MAX {
            break;
        }
        let left = TOTAL_MAX - bytes;
        owed.push(&line[..owed_len(line, left)]);
        bytes = if line.len().min(LINE_MAX) >= left {
            TOTAL_MAX
        } else {
            bytes + owed[owed.len() - 1].len() + 1
        };
    }
    assert_eq!(
        kept.len(),
        owed.len(),
        "the port kept {} lines where its docs owe {}",
        kept.len(),
        owed.len()
    );
    for (n, (got, want)) in kept.iter().zip(owed.iter()).enumerate() {
        assert_eq!(got, want, "line {n} is not what the log port owes");
    }
    // The caps read straight off the kept lines, not only off the model:
    // no field past its cap, and no total past the whole of them.
    for line in &kept {
        assert!(
            line.len() <= LINE_MAX,
            "a kept line of {} bytes passes the cap of one field",
            line.len()
        );
    }
    let cost: usize = kept.iter().map(|line| line.len() + 1).sum();
    assert!(
        cost <= TOTAL_MAX,
        "the kept lines and their separators cost {cost}, past the total"
    );
}

/// The core's end of a run's channel for the two host-call bodies: it
/// records every frame it is sent and answers every one with `reply`,
/// as the scripted side of the operator's own laws does. The record is
/// the body's evidence: a call the host's rules stopped never appears
/// in it, and a call let through appears exactly once, carrying exactly
/// what the plugin asked.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Frame>>>);

impl Seen {
    fn count(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// The one frame the run sent, with the law beside it that says
    /// exactly one call reached the channel.
    fn only(&self) -> Frame {
        let frames = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(
            frames.len(),
            1,
            "the channel was sent {} frames, not the one call",
            frames.len()
        );
        frames[0].clone()
    }
}

/// A channel whose core answers every call with `reply` and records
/// every frame it is sent.
fn scripted(reply: Reply) -> (CoreChannel, Seen) {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    theirs
        .set_write_timeout(Some(WAIT))
        .expect("a bounded writer");
    let seen = Seen::default();
    let record = seen.clone();
    thread::spawn(move || {
        while let Ok(frame) = read_frame(&mut theirs) {
            record
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(frame.clone());
            let body = reply
                .encode(frame.call)
                .expect("the script's reply encodes for its call");
            let answer = Frame {
                call: frame.call,
                id: frame.id,
                body,
            };
            let _ = theirs.write_all(&answer.encode().expect("a frame"));
        }
    });
    (CoreChannel::new(ours), seen)
}

/// The revision and path one `git_show` program asks to see: the bytes
/// to the first newline are the revision, the rest the path. Newlines
/// inside either are the point of the corpus: the git rules judge the
/// whole text, and nothing that looks like an option or a step out of
/// the repository may reach the core.
fn git_pair(data: &[u8]) -> (String, String) {
    let text = String::from_utf8_lossy(data);
    let (rev, path) = match text.split_once('\n') {
        Some((rev, path)) => (rev, path),
        None => (text.as_ref(), ""),
    };
    (rev.to_string(), path.to_string())
}

/// The body of the `git_show` target: the bytes name a revision and a
/// path, and the run's `git.show` goes through the canonical ABI onto
/// the scripted channel, which fails every call it is sent. A revision
/// or path the git rules stop spends no call and writes nothing to the
/// channel; every other answer rides exactly one `show` frame that
/// carries exactly the pair the plugin asked. Nothing ever answers Ok:
/// the scripted core fails every call, so an Ok would be the host
/// making an answer up.
pub fn git_show(data: &[u8]) {
    let (rev, path) = git_pair(data);
    let (channel, seen) = scripted(Reply::Failure(
        ErrorName::Unavailable,
        "the script stands in for the core".to_string(),
    ));
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(
        operator.engine(),
        include_str!("../tests/git_laws/probe.wat"),
    )
    .expect("the git probe compiles");
    let mut imports = Imports::new(&operator);
    add_git(&mut imports).expect("the git functions link");
    let grants = Grants::new(vec![Grant::History]);
    let budget = Budget::new(&grants);
    let answer = operator
        .run(
            &component,
            &imports,
            Limits::for_timeout(Duration::from_secs(30)),
            Host::with_budget(grants, channel, budget),
            |exports| {
                exports
                    .call::<_, (Result<Vec<u8>, Error>,)>("git-show", (rev.clone(), path.clone()))
            },
        )
        .expect("the run ends well: no revision or path ends a run")
        .0;
    match answer {
        Err(Error::NotGranted(_)) | Err(Error::Refused(_)) => {
            assert_eq!(
                seen.count(),
                0,
                "a call the rules stopped still reached the channel: {rev:?} {path:?}"
            );
        }
        Err(Error::Unavailable(_)) => {
            let frame = seen.only();
            assert_eq!(frame.call, Call::Show, "the frame is no show call");
            match Request::decode(frame.call, &frame.body).expect("the frame carries its request") {
                Request::Show {
                    rev: sent_rev,
                    path: sent_path,
                } => {
                    assert_eq!(sent_rev, rev, "the frame carried another revision");
                    assert_eq!(sent_path, path, "the frame carried another path");
                }
                other => panic!("a show frame carried {other:?}"),
            }
        }
        Err(other) => panic!("git.show answered {other:?} for {rev:?} {path:?}"),
        Ok(_) => panic!("the scripted core failed every call, and git.show answered Ok"),
    }
}

/// The request one `model_chat` program asks: a leading zero byte makes
/// one message of the rest and an ask of one token; a leading one byte
/// makes the next four the token ask, little endian, and the rest the
/// messages split at newlines, the role cycling system, user, assistant
/// as the operator's own laws cycle it. Any other leading byte joins
/// the message the rest makes. Empty bytes make the empty request.
fn model_request(data: &[u8]) -> ChatRequest {
    match data.first() {
        None => ChatRequest {
            messages: Vec::new(),
            max_tokens: 1,
        },
        Some(1) => {
            let take = (data.len() - 1).min(4);
            let mut word = [0u8; 4];
            word[..take].copy_from_slice(&data[1..1 + take]);
            let messages: Vec<Message> = std::string::String::from_utf8_lossy(&data[1 + take..])
                .split('\n')
                .enumerate()
                .map(|(at, content)| Message {
                    role: [Role::System, Role::User, Role::Assistant][at % 3],
                    content: content.to_string(),
                })
                .collect();
            ChatRequest {
                messages,
                max_tokens: u32::from_le_bytes(word),
            }
        }
        Some(_) => ChatRequest {
            messages: vec![Message {
                role: Role::User,
                content: std::string::String::from_utf8_lossy(&data[1..]).into_owned(),
            }],
            max_tokens: 1,
        },
    }
}

/// The body of the `model_chat` target: the bytes decode to a chat
/// request, and the run's `model.chat` goes through the canonical ABI
/// onto the scripted channel, which answers every call it is sent with
/// one short answer. A request the chat rules stop: no grant, an empty
/// request, an ask past the token cap, a prompt past the message or
/// byte caps, a hold past the pool: spends no call and writes nothing
/// to the channel. A request let through rides exactly one `chat` frame
/// carrying exactly the messages and ask it made, and comes back with
/// the answer the core gave, its text within the answer cap. The
/// credential, the endpoint and the model name have no place on a
/// frame, and the frame carries no more than the request made.
pub fn model_chat(data: &[u8]) {
    let request = model_request(data);
    let (channel, seen) = scripted(Reply::Answer(Answer::Chat(CoreAnswer {
        text: "the script answers".to_string(),
        tokens: 1,
    })));
    let want: Vec<(&'static str, String)> = request
        .messages
        .iter()
        .map(|m| (bindgen_role(&m.role), m.content.clone()))
        .collect();
    let want_tokens = request.max_tokens;
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(
        operator.engine(),
        include_str!("../tests/model_laws/probe.wat"),
    )
    .expect("the model probe compiles");
    let mut imports = Imports::new(&operator);
    add_model(&mut imports).expect("the model function links");
    let answer = operator
        .run(
            &component,
            &imports,
            Limits::for_timeout(Duration::from_secs(30)),
            Host::new(Grants::new(vec![Grant::Model { tokens: 100_000 }]), channel),
            |exports| exports.call::<_, (Result<ChatAnswer, Error>,)>("model-chat", (request,)),
        )
        .expect("the run ends well: no request ends a run")
        .0;
    match answer {
        Ok(answer) => {
            assert!(
                answer.text.len() <= ANSWER_MAX,
                "an answer past the cap came back: {} bytes",
                answer.text.len()
            );
            let frame = seen.only();
            assert_eq!(frame.call, Call::Chat, "the frame is no chat call");
            match Request::decode(frame.call, &frame.body).expect("the frame carries its request") {
                Request::Chat(sent) => {
                    assert_eq!(sent.max_tokens, want_tokens, "another ask rode");
                    assert_eq!(sent.messages.len(), want.len(), "another count rode");
                    for (got, (role, content)) in sent.messages.iter().zip(&want) {
                        assert_eq!(&got.content, content, "another text rode");
                        assert_eq!(core_role(&got.role), *role, "another role rode");
                    }
                }
                other => panic!("a chat frame carried {other:?}"),
            }
        }
        Err(Error::NotGranted(_))
        | Err(Error::Refused(_))
        | Err(Error::TooLarge(_))
        | Err(Error::Budget(_)) => {
            assert_eq!(
                seen.count(),
                0,
                "a request the chat rules stopped still reached the channel"
            );
        }
        Err(other) => panic!("model.chat answered {other:?}"),
    }
}

/// The core's role, named.
fn core_role(role: &tehas_core::plugin::channel::Role) -> &'static str {
    match role {
        tehas_core::plugin::channel::Role::System => "system",
        tehas_core::plugin::channel::Role::User => "user",
        tehas_core::plugin::channel::Role::Assistant => "assistant",
    }
}

/// The world's role, named, so the two roles compare without their
/// types meeting.
fn bindgen_role(role: &Role) -> &'static str {
    match role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

/// The entry, arguments and environment one `run_module` program runs:
/// the first byte's low two bits name them, bit 0 puts the entry in as
/// the one argument and bit 1 names one variable whose key and value
/// are the entry's own bytes; the rest of the bytes are the entry.
fn run_program(data: &[u8]) -> (String, Vec<String>, Vec<(String, String)>) {
    let (flags, entry) = match data.split_first() {
        Some((head, rest)) => (
            *head & 3,
            std::string::String::from_utf8_lossy(rest).into_owned(),
        ),
        None => (0, String::new()),
    };
    let argv: Vec<String> = if flags & 1 != 0 {
        vec![entry.clone()]
    } else {
        Vec::new()
    };
    let env: Vec<(String, String)> = if flags & 2 != 0 {
        vec![(entry.clone(), entry.clone())]
    } else {
        Vec::new()
    };
    (entry, argv, env)
}

/// A log port that keeps nothing: these bodies hold no channel to answer.
struct NoLog;

impl Log for NoLog {
    fn log(&mut self, _line: String) {}
}

/// The body of the `wasm_load` target: the bytes name a module, and the
/// run's `wasm.load` asks the door for its handle. The run carries no
/// modules: no name of any shape, empty, dashed, dotted, overlong or
/// unprintable, ever answers a handle, and every answer is a named
/// refusal. The run goes on after the call, whatever the name was.
pub fn wasm_load(data: &[u8]) {
    let name = std::string::String::from_utf8_lossy(data).into_owned();
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("fuzz_probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    module::add_wasm(&mut imports, Entries::default()).expect("the row links");
    module::add_run(&mut imports, Entries::default()).expect("the row links");
    let (answer, went_on) = operator
        .run(
            &component,
            &imports,
            Limits::for_timeout(Duration::from_secs(30)),
            Host::new(Grants::new(Vec::new()), NoLog),
            |exports| {
                let answer = exports
                    .call::<_, (Result<u32, Error>,)>("wasm-load", (name,))?
                    .0;
                let after = exports.call::<(), (i32,)>("after", ())?.0;
                Ok((answer, after))
            },
        )
        .expect("the run ends well: no name ends a run");
    match answer {
        Err(_) => {}
        Ok(handle) => panic!(
            "wasm.load handed out handle {handle} for a name of {} bytes",
            data.len()
        ),
    }
    assert_eq!(went_on, 7, "the run did not go on after its load");
}

/// The body of the `run_module` target: the bytes decode to an entry
/// with arguments and environment, and the run's `run.module` asks the
/// door to run them. The run carries no modules: no entry of any shape,
/// with or without arguments and environment, ever answers an exit, and
/// every answer is a named refusal. The run goes on after the call,
/// whatever the program was.
pub fn run_module(data: &[u8]) {
    let (entry, argv, env) = run_program(data);
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("fuzz_probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    module::add_wasm(&mut imports, Entries::default()).expect("the row links");
    module::add_run(&mut imports, Entries::default()).expect("the row links");
    let (answer, went_on) = operator
        .run(
            &component,
            &imports,
            Limits::for_timeout(Duration::from_secs(30)),
            Host::new(Grants::new(Vec::new()), NoLog),
            |exports| {
                let answer = exports
                    .call::<_, (Result<Exit, Error>,)>("run-module", (entry, argv, env))?
                    .0;
                let after = exports.call::<(), (i32,)>("after", ())?.0;
                Ok((answer, after))
            },
        )
        .expect("the run ends well: no program ends a run");
    match answer {
        Err(_) => {}
        Ok(exit) => panic!(
            "run.module answered an exit, code {}, for {} bytes of program",
            exit.code,
            data.len()
        ),
    }
    assert_eq!(went_on, 7, "the run did not go on after its module call");
}

/// The body of the `link_join` target: the door's joiner of part 1 over
/// a small file set, reached with its own reader. The bytes split on
/// 0xFF: the first part is the text of the entry `dist/driver/main.js`,
/// each later part the text of one further file, `dist/driver/a1.js`
/// on. The entry imports every further file and each of them imports
/// the next, so three parts already ask the joiner about a ring. The
/// property: the joiner never panics, what it accepts ends with the
/// driver it adds itself, what it refuses says why, and its own walk
/// answers the same yes or no. It runs on a stack the deepest code of
/// this length fits: the joiner is a pure function that parses where it
/// is called, and here that is the fuzzer's own process.
pub fn link_join(bytes: &[u8]) {
    let stack = tehas_core::stack::of_code(bytes.len());
    tehas_core::stack::on(stack, || link_join_here(bytes)).expect("the joiner ends well");
}

fn link_join_here(bytes: &[u8]) {
    const ENTRY: &str = "dist/driver/main.js";
    let parts: Vec<&[u8]> = bytes.split(|b| *b == 0xFF).collect();
    let last = parts.len() - 1;
    let text = |i: usize| -> String {
        let mut t = String::from_utf8_lossy(parts[i]).into_owned();
        if i == 0 {
            for k in 1..parts.len() {
                t.push_str(&format!("import \"./a{k}.js\";\n"));
            }
        } else if last > 1 {
            t.push_str(&format!("import \"./a{}.js\";\n", i % last + 1));
        }
        t
    };
    let file = |path: &str| -> Option<String> {
        if path == ENTRY {
            return Some(text(0));
        }
        let i = path
            .strip_prefix("dist/driver/a")?
            .strip_suffix(".js")?
            .parse::<usize>()
            .ok()?;
        (i >= 1 && i <= last).then(|| text(i))
    };
    let Some(driver) = interface("driver") else {
        return;
    };
    let Some((package, version)) = driver.split_once("/driver@") else {
        return;
    };
    let joined = link::link(ENTRY, package, version, &file);
    match &joined {
        Ok(joined) => assert!(
            joined.ends_with("export { tehas$driver as driver };\n"),
            "an accepted join ends with no driver"
        ),
        Err(why) => assert!(!why.is_empty(), "a refusal says nothing at all"),
    }
    // The walk and the join agree: what the walk refuses the join cannot
    // have joined. The join may refuse more: an entry that exports no run
    // walks and joins no.
    if joined.is_ok() {
        assert!(
            link::reaches(ENTRY, &file).is_ok(),
            "the join joined what its own walk refused"
        );
    }
}

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every file
    //! under `fuzz/corpora/<target>/` goes through the same fuzz body the
    //! cargo-fuzz target of the fuzz workspace drives, so a crash, an ask
    //! the door should refuse, an open that follows a link out, or a
    //! cleaning that loops fails the gate without a campaign. The long
    //! nightly runs are the fuzz workspace's; this is the floor.

    use super::{
        door_ask, fs_open, git_show, link_join, log_lines, model_chat, run_clean, run_module,
        wasm_load,
    };
    use std::path::PathBuf;

    /// The files of one corpus, in name order.
    fn corpus(target: &str) -> Vec<PathBuf> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join(target);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus of {target} must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "the corpus of {target} holds nothing to run"
        );
        files
    }

    fn run(target: &str, body: impl Fn(&[u8])) {
        for file in corpus(target) {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            body(&bytes);
        }
    }

    /// The door's corpus, run as the fuzz body runs it, with the laws a
    /// corpus of frames the reader refuses would leave untested: a
    /// majority of the seeds must read as asks (an accepted seed writes
    /// back as the same bytes, which `door_ask` holds for every seed it
    /// takes), one accepted seed must carry the script form of the code
    /// with two files, one must carry modules, and the seed claiming more
    /// modules than a run could load must be refused. The seeds are
    /// written by `fuzz/make_corpora.py`.
    #[test]
    fn the_door_ask_corpus_reads_and_writes_the_same_asks() {
        use tehas_core::plugin::door::{Code, MODULES_MAX};
        let files = corpus("door_ask");
        let mut accepted = Vec::new();
        for file in &files {
            let bytes = std::fs::read(file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            door_ask(&bytes);
            if let Some(ask) = super::read_one(&bytes) {
                accepted.push(ask);
            }
        }
        assert!(
            accepted.len() * 2 > files.len(),
            "the door_ask corpus holds {} accepted seeds of {}: a majority must read as an ask, or the reader is never shown one",
            accepted.len(),
            files.len(),
        );
        assert!(
            accepted.iter().any(|ask| matches!(
                &ask.code,
                Code::Script { files, .. } if files.len() >= 2
            )),
            "no accepted seed carries a script of two files: Code::decode would read no script form",
        );
        assert!(
            accepted.iter().any(|ask| !ask.modules.is_empty()),
            "no accepted seed carries a module: the ask's modules field would read nowhere",
        );
        assert!(
            accepted.iter().any(|ask| ask.repo.is_some()),
            "no accepted seed names its plugin's repository",
        );
        let over = files
            .iter()
            .find(|file| {
                file.file_name()
                    .is_some_and(|name| name == "modules-over-cap.bin")
            })
            .expect("the door_ask corpus must hold modules-over-cap.bin");
        let bytes = std::fs::read(over)
            .unwrap_or_else(|why| panic!("{} does not read: {why}", over.display()));
        assert!(
            super::read_one(&bytes).is_none(),
            "an ask claiming {} modules was accepted",
            MODULES_MAX + 1,
        );
    }

    /// The joiner's corpus: the body already holds that an accepted join
    /// ends with the driver and that the walk answers the same yes or no
    /// as the join. The seeds reach every refusal shape of the joiner
    /// and the file-count rule at its boundary; `fuzz/make_corpora.py`
    /// writes them.
    #[test]
    fn the_link_join_corpus_joins_or_refuses_with_words() {
        run("link_join", link_join);
        // The law the seeds are written against: which side of the joiner
        // each stands on, and the words it must say when it refuses. The
        // file map mirrors the target's own, so this judges the same join
        // `link_join` runs.
        use tehas_core::plugin::dist::link;
        const ENTRY: &str = "dist/driver/main.js";
        let seed = |name: &str| -> Vec<u8> {
            let path = corpus("link_join")
                .into_iter()
                .find(|file| file.file_name().is_some_and(|n| n == name))
                .unwrap_or_else(|| panic!("the link_join corpus must hold {name}"));
            std::fs::read(&path)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()))
        };
        let join = |bytes: &[u8]| -> Result<String, String> {
            let parts: Vec<&[u8]> = bytes.split(|b| *b == 0xFF).collect();
            let last = parts.len() - 1;
            let text = |i: usize| -> String {
                let mut t = String::from_utf8_lossy(parts[i]).into_owned();
                if i == 0 {
                    for k in 1..parts.len() {
                        t.push_str(&format!("import \"./a{k}.js\";\n"));
                    }
                } else if last > 1 {
                    t.push_str(&format!("import \"./a{}.js\";\n", i % last + 1));
                }
                t
            };
            let file = |path: &str| -> Option<String> {
                if path == ENTRY {
                    return Some(text(0));
                }
                let i = path
                    .strip_prefix("dist/driver/a")?
                    .strip_suffix(".js")?
                    .parse::<usize>()
                    .ok()?;
                (i >= 1 && i <= last).then(|| text(i))
            };
            link::link(ENTRY, "tehas:plugin", "2.0.0", &file)
        };
        for name in [
            "unicode-ident.bin",
            "namespace-world.bin",
            "chain-256.bin",
            "deep-array.bin",
        ] {
            let bytes = seed(name);
            let joined = tehas_core::stack::on(tehas_core::stack::of_code(bytes.len()), || {
                join(&bytes).is_ok()
            });
            assert_eq!(joined, Some(true), "{name} must join");
        }
        for (name, why) in [
            ("own-dollar.bin", "tehas$"),
            ("own-colon-import.bin", "neither tehas nor a file"),
            ("import-call.bin", "an import()"),
            ("import-meta.bin", "import.meta"),
            ("top-await.bin", "an await at the file's top"),
            ("parse-fail.bin", "does not parse"),
            ("export-mutation.bin", "assigns again"),
            ("missing-import.bin", "not in dist/"),
            ("no-run.bin", "it exports no run"),
            ("tehas-types.bin", "tehas has no types at run time"),
            ("chain-257-over.bin", "over 256 files to join"),
        ] {
            let got = join(&seed(name)).expect_err(&format!("{name} must be refused"));
            assert!(
                got.contains(why),
                "{name} refused with {got:?}, not naming {why:?}"
            );
        }
    }

    #[test]
    fn the_fs_open_corpus_opens_nothing_the_root_does_not_hold() {
        run("fs_open", fs_open);
    }

    #[test]
    fn the_run_clean_corpus_leaves_the_sentinel_whole() {
        run("run_clean", run_clean);
    }

    #[test]
    fn the_log_lines_corpus_keeps_only_what_the_caps_allow() {
        run("log_lines", log_lines);
    }

    #[test]
    fn the_git_show_corpus_sends_only_the_calls_its_rules_let_through() {
        run("git_show", git_show);
    }

    #[test]
    fn the_model_chat_corpus_sends_and_keeps_only_what_the_caps_allow() {
        run("model_chat", model_chat);
    }

    #[test]
    fn the_wasm_load_corpus_never_gets_a_module_handle() {
        run("wasm_load", wasm_load);
    }

    #[test]
    fn the_run_module_corpus_never_gets_an_exit() {
        run("run_module", run_module);
    }
}
