//! The fuzz surface (#3352): the bodies the cargo-fuzz targets of the
//! workspace in ../../fuzz drive and the fixed-corpus tests at the foot of
//! this module run, one per reader of the operator this build reaches: the
//! door's ask reader, the no-follow opens of the run's files, the
//! cleaning of a run's directories, and the log lines of the run. Each
//! body holds the property of its
//! reader, so the target, the corpus and the law have one owner. The
//! default-off `fuzzing` feature names this module for the fuzz workspace,
//! and `test` for the corpora: a build for shipping leaves it out.
//!
//! The two file bodies build their trees under a fresh directory of
//! `std::env::temp_dir`, named for the process, a counter and the clock,
//! and take it away when the body ends: a fuzz body makes and unmakes a
//! small world, and keeps no state between calls.

use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::{self as rfs, AtFlags, Mode, OFlags};

use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grants, RunPath};
use tehas_plugin_api::port::{Fs, Log};

use crate::files::{Files, Roots};
use crate::lines::{Lines, LINE_MAX, TOTAL_MAX};
use crate::rundirs;
use crate::service;
use crate::service::{COMPONENT_MAX, CTX_MAX, GRANTS_MAX, NAME_MAX, PATH_MAX};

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

/// The body of the `door_ask` target: the door's ask reader over arbitrary
/// bytes, fed through the socketpair the door reads on. No bytes make it
/// panic, and every ask it accepts rides back out through its own writer
/// and reads again as the same ask: the reader and the writer of the door
/// agree, and nothing past the ask's limits is ever accepted.
pub fn door_ask(data: &[u8]) {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    theirs
        .set_write_timeout(Some(WAIT))
        .expect("a bounded writer");
    let mut ours = ours;
    ours.set_read_timeout(Some(WAIT)).expect("a bounded reader");
    // The whole input goes out before the reader starts and the writer
    // closes after it: a short or malformed frame ends at its end of the
    // stream, as a peer that stopped talking would.
    let _ = theirs.write_all(data);
    drop(theirs);
    let first = match service::read_ask(&mut ours) {
        Ok(ask) => ask,
        Err(_) => return,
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
        first.component.len() <= COMPONENT_MAX,
        "a component past its cap"
    );
    let bounded = std::iter::once(&first.roots.out)
        .chain(first.roots.product.as_ref())
        .chain(first.roots.state.as_ref())
        .chain(first.roots.feed.as_ref())
        .chain(first.roots.live.as_ref())
        .chain(first.roots.given.as_ref());
    for path in bounded {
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
                std::os::unix::net::UnixListener::bind(run.join(format!("s{n}")))
                    .expect("a socket");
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

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every file
    //! under `fuzz/corpora/<target>/` goes through the same fuzz body the
    //! cargo-fuzz target of the fuzz workspace drives, so a crash, an ask
    //! the door should refuse, an open that follows a link out, or a
    //! cleaning that loops fails the gate without a campaign. The long
    //! nightly runs are the fuzz workspace's; this is the floor.

    use super::{door_ask, fs_open, log_lines, run_clean};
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

    #[test]
    fn the_door_ask_corpus_reads_and_writes_the_same_asks() {
        run("door_ask", door_ask);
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
}
