//! What `tehasbot clean` removes. `console run` (console/src/run.rs) loads the settings
//! and reads the free disk; this names the two images, takes the run's lock and
//! runs the nine steps.
//!
//!   console clean run <dry 0|1> <home> <work dir> <after hours>
//!     <min free MiB> <min free as set> <free KiB, or empty> <clean dirs>
//!     <sandbox image> <log file> <scratch dir>
//!     Exit 0 every step worked; 1 a step failed or the log could not be
//!     written; 3 another run holds the lock; 64 a usage error.
//!   console clean dated <image> <keep>
//!     The sandbox build's sweep: of the `<date>` and `<date>-product` tags of
//!     <image>, those of the newest <keep> builds stay, a date and its
//!     `-product` counted as one build, and an older one is removed unless a
//!     container or a uid tag holds its image. Exit 1, nothing removed, when
//!     docker would not list its images or containers.
//!   console clean bases <repo> <tag>
//!     The tags of the sandbox's base <repo> of <tag>'s uid other than <tag>
//!     are removed. Exit 1 when docker would not list them.
//!
//! Only what has not been used for <after> hours goes. When the free disk is
//! under the minimum, steps 1 and 2 take build output and the build cache
//! whatever their age; a workspace whose lock a cycle holds is still never
//! touched.
//!
//! A cycle's scratch on the host's scratch disk goes with its lock free.
//!
//! 1. Build output in kept workspaces: every directory under an issue's
//!    workspace, the tree a retry moved aside, and each git worktree at depth
//!    two of either, whose name is one of the clean dirs; and
//!    `<name>-<n>.state/cache`. A directory goes only when git ignores all that
//!    is in it: the project can have one of its own by that name
//!    (`own_files.rs`), which stays, with a line. Other dot-names are not entered,
//!    no symlink is followed, no other file system is walked, and each removal
//!    holds the issue's lock. The one git call in the tree's own repository,
//!    which names a worktree's gitdir for the age rule, runs bounded, by
//!    absolute path, under a cleared environment and no config, since a
//!    container can write the tree it reads.
//! 2. Docker's build cache: `docker builder prune` of that age.
//! 3. Host scratch: files of that age directly under tmp/dl and
//!    tmp/node-compile-cache, tmp/analytics-facts.* and tmp/health.* files of
//!    that age, the
//!    copy of the sandbox recipe (and its temporary) of that age a killed build
//!    left beside the build script, and tmp/tehas-test.* directories.
//! 4. Dated tags of the sandbox image past the newest two builds, whatever
//!    their age, except any a container or a uid tag holds.
//! 5. `sha-` tags of the base image's repository of that age, which no
//!    container was made from and no kept tag (uid, release-) stands on, each
//!    removed by its own name. Never `docker image prune`.
//! 6. `store upkeep`: old logs, a daily backup of the state store, prune.
//! 7. The build output of a manual session: `<name>.state/target` of every
//!    clone under `dev`, a plain directory of the run's own user and no link.
//!    Above the minimum free every clone keeps its build; under it a build of
//!    that age goes. Nothing else under `<name>.state` is
//!    named: the clone, its memory, sessions, runs, transcripts, author and
//!    images stay. The lock `tehas dev` holds for a session,
//!    `state/dev/<name>.lock` and no lock file of `state/cycles`, is what marks
//!    a session open, and this step holds it through the removal; one that is
//!    a link, a directory or a file no one can open is the same as held, and so
//!    is a docker that will not say whether the session's container stands.
//! 8. The folder of a finish that was killed, `<name>-<n>.finish.<pid>` beside
//!    the kept workspaces, whatever its age. A finish that works, or a git of it
//!    that still does, holds a lock in it, and the folder is left alone. So is
//!    one whose container docker does not say is gone.
//! 9. A caller's token no session holds: `state/adapter-logins/<login>`, the
//!    directory of a login whose session lock (`<login>.lock` beside it) no
//!    one holds, which a session killed before its end left (#3426). It goes
//!    under that lock, taken, and under the lock of the login's writes.
//!
//! One line per removal and a closing line with the bytes freed go to the log
//! and to standard output; a warning goes to the log and standard error. A dry
//! run names each path it would take with the bytes `bytes_of` counts for it,
//! and closes with `would free <n> bytes`; the figure leaves out what only
//! docker or the store can measure (the build cache, the image tags and the
//! store's upkeep), and says so. A dry run takes no issue's lock: it removes
//! nothing, so it holds nothing.

use crate::account;
use crate::own_files::{at_start, BuildOutput, OwnFiles};
use crate::store::{self, bounded, merged};
use serde_json::json;
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use tehas_core::call;
use tehas_core::cycle_notes::Note;
use tehas_core::file::Temp;
use tehas_core::git_call::{self, At};
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::issue_folders::{self, Folders, Right, Wait};
use tehas_core::lock::{Held, Probe};
use tehas_core::sandbox::{self, DOCKER};
use tehas_core::verb::Verb;
use tehas_core::{rukas, time};

/// Sandbox builds a host keeps: the current one and the one before it, for a
/// rollback.
const KEEP_BUILDS: usize = 2;

const USAGE: &str = "usage: console clean run <dry 0|1> <home> <work dir> <after hours> <min free MiB> <min free> <free KiB> <dirs> <sandbox image> <log file> <scratch dir>\n       console clean image <PI_ENSEMBLE_IMAGE>\n       console clean usage <arguments>\n       console clean dated <image> <keep>\n       console clean bases <repo> <tag>\n       console clean ended <workspace> <dirs> <log file> <scratch of the cycle>\n       console clean scratch <scratch dir> <name>";

/// What `tehasbot clean --help` prints.
const HELP: &str = r#"Remove what the host can make again: build output in kept workspaces,
Docker's build cache, old sandbox and base images, and old files under
~/tehas/tmp.

A full disk stops previews and fails clones. A kept workspace is never built
in again, since every cycle clones fresh. A cycle takes its build output as it
ends (console clean ended); this takes what a killed cycle left.

Only what has not been used for TEHAS_CLEAN_AFTER hours (24 by default)
goes. When the free disk is under TEHAS_CLEAN_MIN_FREE (30g by default),
steps 1 and 2 go whatever the age; a lock a cycle or a `tehas dev` holds is
still never touched.

  1. build output in kept workspaces   directories named in TEHAS_CLEAN_DIRS
                                       anywhere in an issue's workspace, the
                                       tree a retry moved aside and a
                                       cycle's worktrees, when git ignores
                                       all that is in it, and the cycle's
                                       copy of the code index, under the
                                       issue's lock. No other dot-name is
                                       entered and no symlink followed.
  2. Docker's build cache              `docker builder prune` of that age,
                                       the whole host daemon's
  3. host scratch                      under $TEHAS_HOME/tmp: dl, node-
                                       compile-cache, analytics-facts.*,
                                       tehas-test.* dirs, a staged recipe
                                       and the /tmp of a killed cycle on
                                       TEHAS_SCRATCH_DIR, under its lock
  4. old sandbox images                dated tags past the newest two
                                       builds, whatever their age, except
                                       any a container or a uid tag holds
  5. the old base images               `sha-` tags of the base's repository
                                       of that age that nothing on the host
                                       stands on, each by its own name
  6. logs and the state store          `store upkeep`: old logs, a daily
                                       backup, prune
  7. a manual session's build output   <name>.state/target under
                                       $TEHAS_HOME/dev, of that age, only
                                       under the minimum free and with no
                                       session open, under the clone's lock
  8. the folder of a killed finish     <name>-<n>.finish.<pid> beside the
                                       kept workspaces, whatever its age,
                                       once nothing works in it any more
  9. a caller's token left             the token directory of a login
                                       whose session lock no one holds,
                                       left by a session killed before
                                       its end, under that lock

The steps are the console's (console/ops/src/clean.rs); this checks the settings,
reads the free disk and names the two images.

Docker volumes are never touched, a person's call (see the host manual).

One line per removal, and a closing line with the bytes freed, go to
$TEHAS_HOME/logs/clean.log. A docker step that fails is logged as a warning
and the other steps still run. `tehasbot clean` runs it by hand;
tehas-clean.timer runs it every hour. The pause label does not stop it: it
starts no work.

Usage:
  tehasbot clean              one run
  tehasbot clean --dry-run    log what it would remove and remove nothing
  tehasbot clean -h|--help    print this text and exit 0

Exit: 0 the run finished with every step working; 1 a step failed, or the log
could not be written (what could be removed was removed); 3 another run holds
its lock, which changes nothing; 64 an argument this command does not know;
78 instance settings are missing or malformed, or no console is installed,
before any docker, find or rm call.
"#;

pub fn main(given: &[String]) -> u8 {
    if given.first().is_some_and(|v| v == "ended") {
        return ended(&given[1..]);
    }
    if given.first().is_some_and(|v| v == "scratch") {
        return scratch_made(&given[1..]);
    }
    if given.first().is_some_and(|v| v == "dated") {
        return sweep_dated(&given[1..]);
    }
    if given.first().is_some_and(|v| v == "bases") {
        return sweep_bases(&given[1..]);
    }
    let [verb, dry, home, work, after, min_mb, min_word, free_kb, dirs, sandbox, logfile, tmp_disk] =
        given
    else {
        eprintln!("{USAGE}");
        return 64;
    };
    let (Ok(after), Ok(min_mb)) = (after.parse::<u64>(), min_mb.parse::<u64>()) else {
        eprintln!("{USAGE}");
        return 64;
    };
    if verb != "run" || !(dry == "0" || dry == "1") {
        eprintln!("{USAGE}");
        return 64;
    }
    let pulled = pulled_base(Path::new(home)).unwrap_or_default();
    let (works, base) = match work.rsplit_once('/') {
        Some((w, b)) => (w.to_string(), b.to_string()),
        None => (work.clone(), work.clone()),
    };
    let mut run = Run {
        dry: dry == "1",
        home: PathBuf::from(home),
        works,
        base,
        after,
        build_after: after,
        low: false,
        dirs: dirs.split_whitespace().map(String::from).collect(),
        sandbox: sandbox.clone(),
        pulled,
        repo: given_path("TEHAS_WORK_REPO"),
        logfile: PathBuf::from(logfile),
        tmp_disk: tmp_disk.clone(),
        freed: Size::ZERO,
        rc: 0,
    };
    run.main(min_mb, min_word, free_kb)
}

/// The sandbox image's name for the run, or 78 and what is wrong with it.
/// The sandbox image without its tag. Err is 78, said on standard error.
pub fn sandbox_image(image: &str) -> Result<String, u8> {
    image_repo(image).ok_or_else(|| {
        let said = tehas_core::settings::named("PI_ENSEMBLE_IMAGE", image);
        eprintln!("tehas: {said} names no image docker can list");
        eprintln!("tehas clean: {said} is not an image name");
        78
    })
}

/// The arguments the command does not run with: the help text when that is
/// all that was asked, else the first word it does not know.
pub fn usage(given: &[String]) -> u8 {
    if let [help] = given {
        if help == "-h" || help == "--help" {
            tehas_core::out!("{HELP}");
            return 0;
        }
    }
    let word = match given.first().map(String::as_str) {
        Some("-h" | "--help" | "--dry-run" | "") => given.get(1),
        _ => given.first(),
    };
    let word = word.map_or("", String::as_str);
    eprint!("tehasbot clean: unknown argument: {word}\n{HELP}");
    64
}

/// The sandbox build's sweep of its dated tags. What is held is `images_held`,
/// the cleaner's own answer, so the two cannot drift apart on what is safe to
/// remove.
fn sweep_dated(given: &[String]) -> u8 {
    let [image, keep] = given else {
        eprintln!("{USAGE}");
        return 64;
    };
    let Ok(keep) = keep.parse::<usize>() else {
        eprintln!("{USAGE}");
        return 64;
    };
    let list = [
        "image",
        "ls",
        "--no-trunc",
        "--format",
        "{{.Tag}} {{.ID}}",
        image,
    ];
    let Some(tags) = docker_list(&list) else {
        return 1;
    };
    let Some(held) = images_held(&tags) else {
        return 1;
    };
    for (tag, id) in dated_past(&tags, keep) {
        let name = format!("{image}:{tag}");
        if held.iter().any(|h| h == id) {
            tehas_core::outln!("kept {name}: a container or a uid tag uses it");
            continue;
        }
        let gone = Command::new("docker")
            .args(["rmi", &name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if gone {
            tehas_core::outln!("removed {name}");
        } else {
            eprintln!("warning: could not remove {name}");
        }
    }
    0
}

/// The dated tags of <tags> ("<tag> <id>" per line) past the newest <keep>
/// builds, newest first, with their ids, as `LC_ALL=C sort -r` puts the lines: a
/// `-product` comes just before the date it stands on. A build is one date:
/// `<date>` and the `<date>-product` made on it count once.
fn dated_past(tags: &str, keep: usize) -> Vec<(&str, &str)> {
    let mut lines: Vec<&str> = tags.split('\n').filter(|l| dated(l)).collect();
    lines.sort_by(|a, b| b.as_bytes().cmp(a.as_bytes()));
    let mut builds: Vec<&str> = Vec::new();
    let mut past = Vec::new();
    for l in lines {
        let build = &l[..11];
        if !builds.contains(&build) {
            builds.push(build);
        }
        if builds.len() > keep {
            past.extend(l.split_once(' '));
        }
    }
    past
}

/// `console clean bases <repo> <tag>`: the tags of <repo> for the same uid as
/// <tag>, `sha-<12 hex>-uid<uid>`, other than <tag> itself, are removed. A
/// tag is a name: the layers of a base stay while an image stands on them.
fn sweep_bases(given: &[String]) -> u8 {
    let [repo, keep] = given else {
        eprintln!("{USAGE}");
        return 64;
    };
    let Some(tags) = docker_list(&["image", "ls", "--format", "{{.Tag}}", repo]) else {
        return 1;
    };
    for tag in bases_past(&tags, keep.rsplit_once(':').map_or("", |(_, t)| t)) {
        let name = format!("{repo}:{tag}");
        match Run::rmi(&name) {
            Ok(()) => tehas_core::outln!("removed {name}"),
            Err(why) => eprintln!("warning: could not remove {name}: {why}"),
        }
    }
    0
}

/// The base tags of <tags>, one per line, of the uid <keep> names, other than
/// <keep>. Nothing when <keep> is no base tag.
fn bases_past<'a>(tags: &'a str, keep: &str) -> Vec<&'a str> {
    fn uid_of(tag: &str) -> Option<&str> {
        let rest = tag.strip_prefix("sha-")?;
        let (sha, uid) = rest.split_once("-uid")?;
        let hex = sha.len() == 12 && sha.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
        let num = !uid.is_empty() && uid.bytes().all(|c| c.is_ascii_digit());
        (hex && num).then_some(uid)
    }
    let Some(uid) = uid_of(keep) else {
        return Vec::new();
    };
    tags.lines()
        .map(str::trim)
        .filter(|t| *t != keep && uid_of(t) == Some(uid))
        .collect()
}

/// The base image the host's pins name. The build pulls the same name, and
/// `home`'s versions.env is the one file read: an unreadable file names no base.
fn pulled_base(home: &Path) -> Option<String> {
    let versions = fs::read(home.join("versions.env")).ok()?;
    rukas::base_image(&String::from_utf8_lossy(&versions), crate::rukas::ls_remote)
}

/// The name the build tags and the dated tags are listed under: `image`
/// without its tag. An instance that points PI_ENSEMBLE_IMAGE at another
/// repository keeps the build's tag for itself, and the dated tags of the
/// build's name go uncleaned. Only the part after the last slash may hold a
/// tag, so a repository that carries a registry and its port keeps it.
fn image_repo(image: &str) -> Option<String> {
    fn word(s: &str) -> bool {
        let wordy = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-');
        s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric) && s.bytes().all(wordy)
    }
    let (prefix, tail) = image.rsplit_once('/').map_or(("", image), |(p, t)| (p, t));
    let (name, tag) = tail.split_once(':').unwrap_or((tail, "a"));
    if !word(name) || !word(tag) {
        return None;
    }
    if image.contains('/') {
        Some(format!("{prefix}/{name}"))
    } else {
        Some(name.to_string())
    }
}

/// What a cycle does as it ends, under the issue's lock it still holds. No
/// cycle builds in a kept workspace again, so its build output goes now and
/// not a day later. A workspace already gone leaves nothing to do.
fn ended(given: &[String]) -> u8 {
    let repo = given_path("TEHAS_WORK_REPO");
    ended_by(DOCKER, &own_home(), repo, given)
}

fn ended_by(docker: &str, home: &Path, repo: PathBuf, given: &[String]) -> u8 {
    let [workspace, dirs, logfile, tmp] = given else {
        eprintln!("{USAGE}");
        return 64;
    };
    let mut run = Run {
        dry: false,
        home: home.to_path_buf(),
        works: String::new(),
        base: String::new(),
        after: 0,
        build_after: 0,
        low: false,
        dirs: dirs.split_whitespace().map(String::from).collect(),
        sandbox: String::new(),
        pulled: String::new(),
        repo,
        logfile: PathBuf::from(logfile),
        tmp_disk: String::new(),
        freed: Size::ZERO,
        rc: 0,
    };
    let root = Path::new(tmp).parent().and_then(Path::to_str).unwrap_or("");
    let right = match right_of(docker, home, Path::new(workspace), |work, n| {
        Folders::of(work, root, n)
    }) {
        Ok(right) => right,
        Err(why) => {
            run.warn(&format!("nothing of {workspace} was removed: {why}"));
            return 1;
        }
    };
    run.ended(Path::new(workspace), &right);
    if !tmp.is_empty() && right.remove(Path::new(tmp)).is_err() {
        run.warn(&format!("could not remove {tmp}"));
        run.rc = 1;
    }
    run.rc
}

/// A cycle's own /tmp on the host's scratch disk, made empty and printed. A
/// directory that cannot be used is exit 78, before Docker is called.
fn scratch_made(given: &[String]) -> u8 {
    scratch_by(DOCKER, &own_home(), given)
}

fn scratch_by(docker: &str, home: &Path, given: &[String]) -> u8 {
    let [dir, name] = given else {
        eprintln!("{USAGE}");
        return 64;
    };
    let root = Path::new(dir);
    let p = root.join(name);
    let made = root.is_absolute()
        && root.is_dir()
        && !issue_folders::leads_to(&p, home)
        && right_of(docker, home, &p, |work, n| {
            Folders::with_scratch(work, dir, n)
        })
        .is_ok_and(|right| right.remove(&p).is_ok())
        && fs::create_dir(&p).is_ok()
        && fs::set_permissions(&p, fs::Permissions::from_mode(0o1777)).is_ok();
    if !made {
        eprintln!("tehas clean: {} could not be made", p.display());
        return 78;
    }
    out(&format!("{}\n", p.display()));
    0
}

/// The lock of a manual session, held. The cleaner's step for a clone's build
/// output waits behind `state/dev/<name>.lock` and no file of `state/cycles`, so
/// this makes the directory the session's cargo build output is mounted at - a
/// plain directory of the account the session runs as, never a link or a tree
/// another account left - makes the lock and takes it. The cleaner removes that
/// directory under the lock, so before the lock is held one gone since its
/// create is no refusal, and once it is held the directory is made and asked
/// again. `tehas dev` holds what it returns for the session's life. The words
/// go to standard error, and name who else holds the lock. `wait` is in
/// seconds; the wait asks `stop` at each of its turns and gives up when
/// stopped.
#[allow(clippy::result_unit_err)]
pub fn open_session(
    home: &str,
    name: &str,
    wait: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Held, ()> {
    let devs = Path::new(home).join("dev");
    let state = devs.join(format!("{name}.state"));
    let target = state.join("target");
    let lock = Home::new(home).dev_lock(name);
    let shown = lock.display().to_string();
    // Made apart, and the build output with a plain create: a create of one
    // path of a tree makes the directory beside it too, and then nothing left
    // at that path by a hand could be refused as the shape it is. The shape and
    // the owner are asked on their own, not taken on trust from the create,
    // because on a kept clone the directory is there already, which is the
    // normal path.
    let made = |p: &Path| match fs::create_dir(p) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::AlreadyExists,
    };
    let me = account::uid();
    let refused = || {
        eprintln!(
            "tehas clean: {} is not a directory of this account, or could not be made",
            target.display()
        );
        Err(())
    };
    let prepared = fs::create_dir_all(devs).is_ok()
        && fs::create_dir_all(lock.parent().unwrap_or(Path::new(home))).is_ok()
        && made(&state)
        && fs::symlink_metadata(&state).is_ok_and(|m| m.is_dir())
        && made(&target)
        && own_or_gone(&target, me);
    if !prepared {
        return refused();
    }
    let deadline = Instant::now() + Duration::from_secs(wait);
    let mut said = false;
    loop {
        match take_clone_lock(&lock) {
            Ok(locked) if made(&target) && own_dir(&target, me) => return Ok(locked),
            Ok(_) => return refused(),
            Err(why) => {
                // Said before the deadline is read: naming the holders can take
                // longer than a short wait.
                if !said && wait > 0 {
                    eprintln!("tehas clean: {shown} is held{why}, waiting {wait} seconds for it");
                    said = true;
                }
                if stop() {
                    eprintln!("tehas clean: {shown} is held{why}, and the wait for it was stopped");
                    return Err(());
                }
                if Instant::now() >= deadline {
                    eprintln!("tehas clean: {shown} is held{why}");
                    return Err(());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

/// The lock a session that acts as `login` holds for its life (#3426):
/// `state/adapter-logins/<login>.lock`. A write of the login's token is
/// taken only while a session holds it.
pub fn login_session_lock(home: &Home, login: &str) -> PathBuf {
    home.token_dir(TokenDir::Logins)
        .join(format!("{login}.lock"))
}

/// The lock a session that acts as `login` holds, taken now or not at all:
/// None when another holds it. Opened with O_NOFOLLOW, so a link at its name
/// is refused and nothing it names is made or taken, as is anything that is
/// not a plain file. Err is the line for standard error.
pub fn take_login_session_lock(home: &Home, login: &str) -> Result<Option<Held>, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = login_session_lock(home, login);
    let said = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let mut f = OpenOptions::new()
        .append(true)
        .create(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .map_err(|e| said(&e))?;
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err(said(&"not a plain file"));
    }
    // A lock just given back can still be held a moment by a child its
    // holder forked, until that child's exec closes it (tehas_core::lock).
    for _ in 0..10 {
        match Held::try_take(f) {
            Ok(held) => return Ok(Some(held)),
            Err((TryLockError::WouldBlock, back)) => {
                f = back;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err((TryLockError::Error(e), _)) => return Err(said(&e)),
        }
    }
    Ok(None)
}

/// The lock of the writes of `login`'s token and of its removal, waited for:
/// `state/adapter-logins/<login>.write.lock`. A write asks under it whether a
/// session of the login runs, and the removal holds it, so no write puts a
/// token back once the session's end removed it. A link or anything else
/// that is not a plain file at its name is refused.
pub fn login_write_lock(home: &Home, login: &str) -> io::Result<Held> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = home
        .token_dir(TokenDir::Logins)
        .join(format!("{login}.write.lock"));
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    if !plain_file(&path) {
        return Err(io::Error::other(format!(
            "{} is not a plain file",
            path.display()
        )));
    }
    Held::take(f)
}

/// What is kept for `login` removed under the lock of its writes: its
/// directory, token and all. True when nothing of it stays. A caller that
/// also holds the login's session lock uses [`remove_login_token_under`]
/// instead and keeps the lock of the writes until its session lock is
/// given back, so no write waiting on it finds the session held and
/// writes after the removal.
pub fn remove_login_token(home: &Home, login: &str) -> bool {
    let Ok(writes) = login_write_lock(home, login) else {
        let dir = home.login_token_dir(login);
        return fs::symlink_metadata(&dir).is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
    };
    remove_login_token_under(home, login, &writes)
}

/// [`remove_login_token`] with the lock of the writes already held by the
/// caller. The caller keeps that lock until its session lock is gone.
pub fn remove_login_token_under(home: &Home, login: &str, _writes: &Held) -> bool {
    let dir = home.login_token_dir(login);
    let gone = || fs::symlink_metadata(&dir).is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
    fs::remove_dir_all(&dir).is_ok() || gone()
}

/// The token directories of the logins whose session lock no one holds:
/// what a session killed before its end left (#3426). Each goes with the
/// session lock taken, so no session of the login starts meanwhile, and
/// under the lock of its writes. A link, a name that is no login, and a lock
/// that is held or cannot be read are left. Each path, with whether it went;
/// with `dry`, what would go, and nothing is taken or removed.
pub fn sweep_login_tokens(home: &Home, dry: bool) -> Vec<(String, bool)> {
    let Ok(entries) = fs::read_dir(home.token_dir(TokenDir::Logins)) else {
        return Vec::new();
    };
    let mut logins: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(String::from))
        .filter(|n| tehas_core::sandbox::caller_login_ok(n))
        .collect();
    logins.sort();
    let mut swept = Vec::new();
    for login in logins {
        let session = login_session_lock(home, &login);
        if !matches!(
            tehas_core::lock::probe(&session),
            Probe::Absent | Probe::Free
        ) {
            continue;
        }
        let shown = home.login_token_dir(&login).display().to_string();
        if dry {
            swept.push((shown, false));
            continue;
        }
        let Ok(Some(session)) = take_login_session_lock(home, &login) else {
            continue;
        };
        // The lock of the writes stays held until the session lock of
        // this sweep is gone: a write waiting on it then asks under it
        // and finds no session running, so nothing comes back after the
        // removal.
        let gone = match login_write_lock(home, &login) {
            Ok(writes) => {
                let gone = remove_login_token_under(home, &login, &writes);
                drop(session);
                drop(writes);
                gone
            }
            Err(_) => remove_login_token(home, &login),
        };
        swept.push((shown, gone));
    }
    swept
}

/// The lock of one clone, taken once: the file that holds it, or what to say
/// beside `is held`. A link, a directory or a file that cannot be opened is
/// never taken, since a lock is held by descriptor and a lock of a name that is
/// no file proves nothing either way.
fn take_clone_lock(path: &Path) -> Result<Held, String> {
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|e| format!(": it could not be opened ({e})"))?;
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(": its name is no regular file".to_string());
    }
    Held::try_take(f).map_err(|_| lock_holders(path))
}

/// Who holds a clone's lock, as the process table can say it: the login and the
/// command of each process with the file open. `fuser` answers the pids that
/// `ps` is asked about, and an answer of none is no word at all, which is what
/// the line beside it reads as "held, by nobody it could name".
fn lock_holders(path: &Path) -> String {
    let (Some(fuser), Some(ps)) = (which("fuser"), which("ps")) else {
        return String::new();
    };
    let pids = Command::new(fuser)
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    // The asker has the file open too, and it is no holder.
    let me = std::process::id().to_string();
    let pids: Vec<&str> = pids
        .split_whitespace()
        .filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && *p != me)
        .collect();
    if pids.is_empty() {
        return String::new();
    }
    let named = Command::new(ps)
        .args(["-o", "user=,comm="])
        .args(pids)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split('\n')
                .filter(|l| !l.trim().is_empty())
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default();
    if named.is_empty() {
        return String::new();
    }
    format!(" by {named}")
}

struct Run {
    dry: bool,
    home: PathBuf,
    works: String,
    base: String,
    after: u64,
    build_after: u64,
    /// The free disk was under TEHAS_CLEAN_MIN_FREE when the run read it.
    low: bool,
    dirs: Vec<String>,
    sandbox: String,
    pulled: String,
    /// The host's own checkout of the project (TEHAS_WORK_REPO).
    repo: PathBuf,
    logfile: PathBuf,
    tmp_disk: String,
    freed: Size,
    rc: u8,
}

fn stamp() -> String {
    time::iso(time::now())
}

fn out(line: &str) {
    let _ = io::stdout().write_all(line.as_bytes());
    let _ = io::stdout().flush();
}

/// Bytes as the dispatcher's hold prints them: one decimal, 1.5 GiB.
fn gib(b: u64) -> String {
    let g = 1_073_741_824;
    format!("{}.{} GiB", b / g, b % g * 10 / g)
}

/// The first line of what a command said, as `head -n 1 <<<"${out:-default}"`.
fn first_line(said: &str, default: &str) -> String {
    let said = said.trim_end_matches('\n');
    if said.is_empty() {
        return default.to_string();
    }
    said.split('\n').next().unwrap_or("").to_string()
}

/// What docker printed on standard output, its trailing newlines cut, when it
/// answered 0. Bounded as the shell bounded it, standard error dropped.
fn docker_list(args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("docker");
    cmd.args(args);
    let said = call::read_grace(cmd, Duration::from_secs(600), Duration::from_secs(30)).answer()?;
    Some(said.trim_end_matches('\n').to_string())
}

/// The tag and the id of a "<tag> <id>" line.
fn tag_and_id(line: &str) -> (&str, &str) {
    let (tag, id) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    (tag, id.trim())
}

/// The size and creation time docker gives each of <ids>, from one
/// `docker image inspect` for all of them. An id docker does not answer for is
/// absent: docker still prints the others when one is gone and ends with 1. One
/// that was cut off says nothing of any.
fn image_facts(ids: &[&str]) -> HashMap<String, (u64, String)> {
    if ids.is_empty() {
        return HashMap::new();
    }
    let mut cmd = Command::new("docker");
    cmd.args(["image", "inspect", "--format"])
        .arg("{{.Id}} {{.Size}} {{.Created}}")
        .args(ids);
    let (wait, grace) = (Duration::from_secs(600), Duration::from_secs(30));
    facts_said(&call::read_grace(cmd, wait, grace))
}

/// The facts in what docker `ran`.
fn facts_said(ran: &call::Ran) -> HashMap<String, (u64, String)> {
    let mut facts = HashMap::new();
    if ran.unread || !matches!(ran.status, Some(0 | 1)) {
        return facts;
    }
    for line in ran.out.lines() {
        let mut f = line.splitn(3, ' ');
        let (Some(id), Some(size)) = (f.next(), f.next()) else {
            continue;
        };
        let created = f.next().unwrap_or("").trim().to_string();
        facts.insert(id.to_string(), (size.parse().unwrap_or(0), created));
    }
    facts
}

/// The ids a container was made from, and those every uid tag of <lines>
/// ("<tag> <id>") names: what a sandbox build and this run must not remove.
/// None when docker would not say.
fn images_held(lines: &str) -> Option<Vec<String>> {
    let ids = docker_list(&["ps", "-aq", "--no-trunc"])?;
    let mut held = Vec::new();
    if !ids.trim().is_empty() {
        let mut args = vec!["inspect", "--format", "{{.Image}}"];
        args.extend(ids.split_whitespace());
        let text = docker_list(&args)?;
        if !text.is_empty() {
            held.extend(text.split('\n').map(String::from));
        }
    }
    for line in lines.lines() {
        let mut f = line.split_whitespace();
        if f.next().is_some_and(|t| t.starts_with("uid")) {
            held.push(f.next().unwrap_or("").to_string());
        }
    }
    Some(held)
}

/// A creation time of the shape docker answers, as the shell's regex took it.
fn stamp_shaped(t: &str) -> bool {
    let b = t.as_bytes();
    let digits = |r: std::ops::Range<usize>| {
        b.get(r.clone())
            .is_some_and(|s| s.iter().all(u8::is_ascii_digit))
    };
    if b.len() < 19
        || !digits(0..4)
        || b[4] != b'-'
        || !digits(5..7)
        || b[7] != b'-'
        || !digits(8..10)
        || b[10] != b'T'
        || !digits(11..13)
        || b[13] != b':'
        || !digits(14..16)
        || b[16] != b':'
        || !digits(17..19)
    {
        return false;
    }
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        let n = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if n == 0 {
            return false;
        }
        i += 1 + n;
    }
    match &b[i..] {
        [] | [b'Z'] => true,
        [b'+' | b'-', zone @ ..] => {
            let zone: Vec<u8> = zone.iter().copied().filter(|c| *c != b':').collect();
            let colons = b[i + 1..].iter().filter(|c| **c == b':').count();
            zone.len() == 4
                && zone.iter().all(u8::is_ascii_digit)
                && (colons == 0 || (colons == 1 && b.get(i + 3) == Some(&b':')))
        }
        _ => false,
    }
}

/// Whether a dated tag line of the sandbox image: `YYMMDD-HHMM[-product] `.
fn dated(line: &str) -> bool {
    let b = line.as_bytes();
    let digits = |s: &[u8]| s.iter().all(u8::is_ascii_digit);
    b.len() > 11
        && digits(&b[0..6])
        && b[6] == b'-'
        && digits(&b[7..11])
        && (b[11] == b' ' || line[11..].starts_with("-product "))
}

fn is_id(s: &str) -> bool {
    let hex = s.strip_prefix("sha256:").unwrap_or(s);
    hex.len() == 64 && hex.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// The issue whose folder has the name, for the project `base`.
fn issue_of(name: &str, base: &str) -> Option<String> {
    issue_folders::issue_of(name, base).map(|n| n.to_string())
}

/// The right to the folders of a cycle whose lock this process was handed, by the path
/// of its workspace or of its scratch: `clean ended` and `clean scratch` run under it.
fn right_of(
    docker: &str,
    home: &Path,
    own: &Path,
    folders: impl Fn(&str, u64) -> Folders,
) -> Result<Right, String> {
    let said = || format!("{} is no folder of an issue", own.display());
    let text = own.to_str().ok_or_else(said)?;
    let (work, n) = text.rsplit_once('-').ok_or_else(said)?;
    let issue = n.parse().map_err(|_| said())?;
    let lock = Home::new(home).cycle_note(issue, Note::Lock);
    issue_folders::ask(docker, &folders(work, issue), &lock, Wait::USUAL)
        .map_err(|why| why.to_string())
}

fn own_home() -> PathBuf {
    PathBuf::from(std::env::var("TEHAS_HOME").unwrap_or_default())
}

/// The repository of an image name: up to the @ of a digest, then up to the
/// last colon.
fn repo_of(pulled: &str) -> &str {
    let r = pulled.split('@').next().unwrap_or(pulled);
    r.rsplit_once(':').map_or(r, |(a, _)| a)
}

/// Whether a path holds a directory of <me>. A directory of another account,
/// or one whose uid is not known, is not this command's.
fn own_dir(p: &Path, me: Option<u32>) -> bool {
    me.is_some_and(|me| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && m.uid() == me))
}

/// A directory of <me>, or nothing at all: what a clone's build output may be
/// before its lock is held, since the cleaner removes it under that lock.
fn own_or_gone(p: &Path, me: Option<u32>) -> bool {
    match fs::symlink_metadata(p) {
        Ok(_) => own_dir(p, me),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

fn real_dir(p: &Path) -> bool {
    p.is_dir() && !is_link(p)
}

fn plain_file(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

/// Whether <t> is the name of a sandbox build's staged recipe: the name docker
/// is given, or the `mktemp` temporary it renames from. The temporary's suffix is
/// the six characters `mktemp XXXXXX` makes, each one of its alphabet, so a name
/// of six bytes that is no mktemp name is not taken for one. The same shape
/// the sandbox build sweeps (src/sandbox.rs) and `.gitignore` ignores.
fn staged_recipe_shaped(n: &str) -> bool {
    n == crate::sandbox::STAGED || crate::sandbox::temp_shaped(n)
}

/// Written within <hours>, as `find -newermt "-<hours> hours"` finds it; None
/// when it cannot be read.
fn newer(p: &Path, hours: u64) -> Option<bool> {
    let m = fs::symlink_metadata(p).ok()?.modified().ok()?;
    let since = SystemTime::now().checked_sub(Duration::from_secs(hours * 3600))?;
    Some(m > since)
}

/// What the walk of one path may look at: the cleaner walks a tree to report
/// its size, and a tree of millions of names must not hold up the rest of the
/// pass.
const WALK_ENTRIES: usize = 1_000_000;
const WALK_WAIT: Duration = Duration::from_secs(10);

/// A byte count, and whether the walk behind it reached the end of the tree.
/// A count cut short at the walk's bound shows as "at least <n>".
#[derive(Clone, Copy, Debug, PartialEq)]
struct Size {
    bytes: u64,
    whole: bool,
}

impl Size {
    const ZERO: Size = Size {
        bytes: 0,
        whole: true,
    };
}

impl std::fmt::Display for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.whole {
            f.write_str("at least ")?;
        }
        write!(f, "{}", self.bytes)
    }
}

impl std::ops::AddAssign for Size {
    fn add_assign(&mut self, other: Size) {
        self.bytes += other.bytes;
        self.whole &= other.whole;
    }
}

impl std::ops::AddAssign<u64> for Size {
    fn add_assign(&mut self, bytes: u64) {
        self.bytes += bytes;
    }
}

impl PartialEq<u64> for Size {
    fn eq(&self, bytes: &u64) -> bool {
        self.whole && self.bytes == *bytes
    }
}

/// The bytes a path holds, as `du -sb` counts a directory and `stat -c %s` a
/// file. No link is followed and a file of many names counts once. The walk
/// stops at WALK_ENTRIES names or after WALK_WAIT.
fn bytes_of(p: &Path) -> Size {
    bytes_within(p, WALK_ENTRIES, Instant::now() + WALK_WAIT)
}

fn bytes_within(p: &Path, max: usize, deadline: Instant) -> Size {
    if !p.is_dir() {
        let bytes = fs::symlink_metadata(p).map_or(0, |m| m.len());
        return Size { bytes, whole: true };
    }
    let mut total = 0;
    let mut seen = HashSet::new();
    let mut stack = vec![p.to_path_buf()];
    let mut looked = 0;
    while let Some(d) = stack.pop() {
        if looked >= max || Instant::now() >= deadline {
            return Size {
                bytes: total,
                whole: false,
            };
        }
        looked += 1;
        let Ok(m) = fs::symlink_metadata(&d) else {
            continue;
        };
        if m.nlink() > 1 && !m.is_dir() && !seen.insert((m.dev(), m.ino())) {
            continue;
        }
        total += m.len();
        if m.is_dir() {
            if let Ok(entries) = fs::read_dir(&d) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
        }
    }
    Size {
        bytes: total,
        whole: true,
    }
}

/// `rm -rf`: true when nothing is left at the path. A tree the walk cannot
/// enter or empty, such as a mode-0 directory a product's test left, is opened
/// up and tried once more.
pub fn remove(p: &Path) -> bool {
    let r = match fs::symlink_metadata(p) {
        Err(e) => return e.kind() == io::ErrorKind::NotFound,
        Ok(m) if m.is_dir() => fs::remove_dir_all(p).or_else(|_| {
            issue_folders::open_up(p);
            fs::remove_dir_all(p)
        }),
        Ok(_) => fs::remove_file(p),
    };
    r.is_ok() || !p.exists() && !is_link(p)
}

fn starts_dot(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| n.as_bytes().first() == Some(&b'.'))
}

/// Whether <dir> holds a CACHEDIR.TAG, a plain file that opens with the
/// signature of the Cache Directory Tagging spec: what cargo writes in every
/// target directory, whatever name an agent gave it.
fn cache_tagged(dir: &Path) -> bool {
    const SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
    let tag = dir.join("CACHEDIR.TAG");
    if !plain_file(&tag) {
        return false;
    }
    let mut head = [0u8; SIGNATURE.len()];
    File::open(&tag)
        .and_then(|mut f| io::Read::read_exact(&mut f, &mut head))
        .is_ok_and(|()| head == SIGNATURE)
}

/// The directories of one tree that have the name of build output or its tag.
#[derive(Default)]
struct Output {
    /// Known to be build output.
    goes: Vec<BuildOutput>,
    /// The project's own, or not to be told, each with why it stays.
    stays: Vec<(PathBuf, String)>,
}

/// The build output of one root: what `like_output` lists there and `OwnFiles` knows as
/// build output. `start` gives the files that its tree started with. What lies in another
/// one of `roots` is asked with that one alone. Nothing is removed here, so the dry run
/// and the run ask the same question.
fn build_output(
    at: &Root,
    roots: &[Root],
    names: &[String],
    start: impl Fn(&Path) -> Result<Vec<String>, String>,
) -> Output {
    let (root, mut output) = (&at.root, Output::default());
    let mut found = like_output(root, names);
    let inner = |of: &&Root| of.root != *root && of.root.starts_with(root);
    let inner: Vec<&Root> = roots.iter().filter(inner).collect();
    found.retain(|dir| !inner.iter().any(|of| dir.starts_with(&of.root)));
    if found.is_empty() {
        return output;
    }
    let own = start(&at.tree).and_then(|start| OwnFiles::of(root, &at.tree, start, bounded_git));
    for dir in found {
        // What lies in a directory that goes, goes with it.
        if output.goes.iter().any(|gone| dir.starts_with(gone.path())) {
            continue;
        }
        let known = match &own {
            Ok(own) => own.known(&dir),
            Err(why) => Err(format!("nobody can say whether it is the project's: {why}")),
        };
        // The one around it has the line for a directory that stays in one that does.
        let mut told = output.stays.iter().filter(|(kept, _)| kept != root);
        let is_told = told.any(|(kept, _)| dir.starts_with(kept));
        match known {
            Ok(known) => output.goes.push(known),
            Err(why) if !is_told => output.stays.push((dir, why)),
            Err(_) => {}
        }
    }
    output
}

/// git by its whole path, with an environment of its own and no settings of the host;
/// a program that is not there when there is none.
fn confined(git: &str) -> Command {
    confined_by(&[], git)
}

/// [`confined`], ended by a `timeout` of its own: when the cleaner is killed, nothing
/// else ends a git that hangs, and it can have the issue's lock.
fn bounded_git(git: &str) -> Command {
    confined_by(&["timeout", "-k", "5", "60"], git)
}

fn confined_by(before: &[&str], git: &str) -> Command {
    let whole = |name: &str| which(name).filter(|p| p.len() > 1 && p.starts_with('/'));
    let git = whole(git);
    let program = match before.first() {
        Some(first) => whole(first).filter(|_| git.is_some()),
        None => git.clone(),
    };
    let mut cmd = Command::new(program.as_deref().unwrap_or("/nonexistent"));
    if !before.is_empty() {
        cmd.args(&before[1..]).args(git);
    }
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", "/nonexistent")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_COUNT", "0");
    cmd
}

/// Every directory of one tree named one of <names> or tagged as a cache
/// (`cache_tagged`), the root included. No link is followed and no other file system
/// entered. A directory whose name begins with a dot is passed over with all that is in
/// it, but for one that <names> has.
fn like_output(root: &Path, names: &[String]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !root.is_dir() {
        return found;
    }
    let Ok(top) = fs::symlink_metadata(root) else {
        return found;
    };
    let dev = top.dev();
    let mut stack = vec![(root.to_path_buf(), top)];
    while let Some((p, m)) = stack.pop() {
        let named =
            (p.file_name()).is_some_and(|n| names.iter().any(|d| d.as_bytes() == n.as_bytes()));
        if !m.is_dir() || (starts_dot(&p) && !named) {
            continue;
        }
        if named || cache_tagged(&p) {
            found.push(p.clone());
        }
        if m.dev() != dev {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&p) {
            let mut below: Vec<_> = entries
                .flatten()
                .filter_map(|e| fs::symlink_metadata(e.path()).ok().map(|m| (e.path(), m)))
                .collect();
            below.reverse();
            stack.extend(below);
        }
    }
    found
}

/// Whether git may be asked of a directory: a real directory on the root's
/// device whose .git is a file with a gitdir line. The bytes are a
/// container's, so this only picks what git is asked about.
fn is_worktree(d: &Path, dev: u64) -> bool {
    if !real_dir(d) {
        return false;
    }
    let dotgit = d.join(".git");
    if !dotgit.is_file() {
        return false;
    }
    let Ok(text) = fs::read(&dotgit) else {
        return false;
    };
    text.split(|c| *c == b'\n')
        .any(|l| l.starts_with(b"gitdir:"))
        && fs::symlink_metadata(d).is_ok_and(|m| m.dev() == dev)
}

/// Where build output is looked for: `root`, which is `tree`, a tree of the issue, or a
/// worktree in it.
struct Root {
    root: PathBuf,
    tree: PathBuf,
}

/// The workspace, the trees that starts set aside, and each worktree two levels
/// under either: where the runner puts a cycle's worktrees, under a dot-name
/// the walk never enters.
fn roots_of(p: &Path) -> Vec<Root> {
    let mut roots = Vec::new();
    for t in std::iter::once(p.to_path_buf()).chain(aside_of(p)) {
        if !t.is_dir() {
            continue;
        }
        let root = |root: PathBuf| Root {
            root,
            tree: t.clone(),
        };
        roots.push(root(t.clone()));
        let Ok(m) = fs::symlink_metadata(&t) else {
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        let dev = m.dev();
        let Ok(level1) = fs::read_dir(&t) else {
            continue;
        };
        for e1 in level1.flatten() {
            let one = e1.path();
            if !fs::symlink_metadata(&one).is_ok_and(|m| m.is_dir() && m.dev() == dev) {
                continue;
            }
            let Ok(level2) = fs::read_dir(&one) else {
                continue;
            };
            for e2 in level2.flatten() {
                let w = e2.path();
                if fs::symlink_metadata(&w).is_ok_and(|m| m.is_dir()) && is_worktree(&w, dev) {
                    roots.push(root(w));
                }
            }
        }
    }
    roots
}

/// The trees that starts set aside beside the workspace `p`.
fn aside_of(p: &Path) -> Vec<PathBuf> {
    let text = p.to_str().unwrap_or("");
    let named = text.rsplit_once('-');
    let named = named.and_then(|(work, n)| Some((work, n.parse().ok()?)));
    let folders = named.map(|(work, n)| Folders::of(work, "", n));
    let all = folders.and_then(|f| f.aside().ok()).unwrap_or_default();
    all.into_iter().map(|a| a.path).collect()
}

/// The absolute path `command -v` would answer.
fn which(name: &str) -> Option<String> {
    let path = std::env::var("PATH").ok()?;
    path.split(':').find_map(|dir| {
        let p = Path::new(dir).join(name);
        tehas_core::file::runnable(&p).then(|| p.display().to_string())
    })
}

/// The number of the issue at the end of a workspace's name.
fn issue_at(workspace: &Path) -> Option<u64> {
    workspace.to_str()?.rsplit_once('-')?.1.parse().ok()
}

/// A path that the settings give this process, empty when they give none.
fn given_path(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_default().into()
}

impl Run {
    fn ended(&mut self, workspace: &Path, right: &Right) {
        let mut found = Vec::new();
        let issue = issue_at(workspace);
        let roots = roots_of(workspace);
        for root in &roots {
            let output = build_output(root, &roots, &self.dirs, |tree| self.at_start(issue, tree));
            self.kept(&root.root, &output);
            found.extend(output.goes);
        }
        for known in found {
            let dir = known.path();
            if !real_dir(dir) {
                continue;
            }
            let shown = dir.display().to_string();
            let size = bytes_of(dir);
            if known.remove(right).is_ok() {
                self.log(&format!(
                    "removed {shown}: build output of a cycle that ended, {size} bytes"
                ));
            } else {
                self.warn(&format!("could not remove {shown}"));
                self.rc = 1;
            }
        }
    }

    /// A line for each directory of `root` that has the name of build output and stays,
    /// when that is not what was said of the root last. A container gave the names: a
    /// line end in one makes no line of its own.
    fn kept(&mut self, root: &Path, output: &Output) {
        let safe = |c: char| if c.is_control() { '?' } else { c };
        let line = |(dir, why): &(PathBuf, String)| {
            let line = format!("kept {}: {why}", dir.display());
            line.chars().map(safe).collect::<String>()
        };
        let lines: Vec<String> = output.stays.iter().map(line).collect();
        let file = Home::new(&self.home).state(State::CleanKept);
        let text = fs::read_to_string(&file).unwrap_or_default();
        let said: BTreeMap<String, Vec<String>> = serde_json::from_str(&text).unwrap_or_default();
        let of = root.display().to_string();
        if said
            .get(&of)
            .map_or(lines.is_empty(), |said| *said == lines)
            && !self.dry
        {
            return;
        }
        lines.iter().for_each(|line| self.log(line));
        if self.dry {
            return;
        }
        let mut said = said;
        said.insert(of, lines);
        said.retain(|root, lines| !lines.is_empty() && Path::new(root).exists());
        // Without it the lines are said again.
        let text = serde_json::to_vec(&said).unwrap_or_default();
        let _ = tehas_core::file::write_atomic(&file, &text, 0o600, &Temp::Pid);
    }

    /// The files that `tree`, one of `issue`, started with (`own_files::at_start`).
    fn at_start(&self, issue: Option<u64>, tree: &Path) -> Result<Vec<String>, String> {
        let issue = issue.ok_or("the workspace's name has no number of an issue")?;
        at_start(&self.home, &self.repo, issue, tree, bounded_git)
    }

    fn log(&mut self, msg: &str) {
        let line = format!("{} clean: {msg}\n", stamp());
        let wrote = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.logfile)
            .and_then(|mut f| f.write_all(line.as_bytes()));
        if wrote.is_err() {
            eprintln!(
                "{} clean: the log {} could not be written",
                stamp(),
                self.logfile.display()
            );
            self.rc = 1;
        }
        out(&line);
    }

    fn warn(&self, msg: &str) {
        let line = format!("{} WARN: clean: {msg}\n", stamp());
        let _ = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.logfile)
            .and_then(|mut f| f.write_all(line.as_bytes()));
        let _ = io::stderr().write_all(line.as_bytes());
    }

    fn main(&mut self, min_mb: u64, min_word: &str, free_kb: &str) -> u8 {
        let state = Home::new(&self.home).state_dir();
        let logs = self.logfile.parent().map(Path::to_path_buf);
        if logs.is_some_and(|l| fs::create_dir_all(l).is_err())
            || fs::create_dir_all(&state).is_err()
        {
            eprintln!("tehas clean: {} could not be made", state.display());
            return 1;
        }
        // One run at a time. A run that found another working leaves it to that one.
        let lock = OpenOptions::new()
            .append(true)
            .create(true)
            .open(Home::new(&self.home).state(State::CleanLock));
        let held = lock.as_ref().map(File::try_lock);
        if !matches!(held, Ok(Ok(()))) {
            if let Ok(Err(TryLockError::WouldBlock)) = held {
                out(&format!(
                    "{} clean: another run holds the lock, nothing was removed\n",
                    stamp()
                ));
                return 3;
            }
            eprintln!(
                "tehas clean: {} could not be locked",
                Home::new(&self.home).state(State::CleanLock).display()
            );
            return 1;
        }
        // Read once, so steps 1 and 2 answer for one moment. A figure that
        // cannot be read changes nothing.
        if let Ok(kb) = free_kb.parse::<u64>() {
            if kb < min_mb * 1024 {
                self.build_after = 0;
                self.low = true;
                self.log(&format!("low on disk: {} free, under TEHAS_CLEAN_MIN_FREE={min_word}: build output and build cache go whatever their age", gib(kb * 1024)));
            }
        }
        // Every step runs, whatever the ones before it did.
        let steps = [
            self.workspaces(DOCKER),
            self.build_cache(),
            self.scratch(),
            self.cycle_scratch(DOCKER),
            self.sandbox_images(),
            self.base_images(),
            self.upkeep(),
            self.clone_targets(),
            self.killed_finishes(DOCKER),
            self.login_tokens(),
        ];
        if steps.contains(&false) {
            self.rc = 1;
        }
        let freed = self.freed;
        if self.dry {
            self.log(&format!(
                "would free {freed} bytes, which leaves out the build cache, the image tags and the store's upkeep, whose size is not known beforehand"
            ));
        } else {
            self.log(&format!("freed {freed} bytes"));
        }
        self.rc
    }

    /// Step 8: what a finish that was killed left beside the kept workspaces.
    fn killed_finishes(&mut self, docker: &str) -> bool {
        let mut ok = true;
        for run in tehas_core::finish_folder::left(Path::new(&self.works), &self.base) {
            let shown = run.path.display().to_string();
            let what = "the folder of a finish that was killed";
            let size = bytes_of(&run.path);
            if self.dry {
                self.log(&format!("would remove {shown}: {what}, {size} bytes"));
                self.freed += size;
                continue;
            }
            run.end_container(docker);
            let there = sandbox::containers(docker);
            if there.is_none_or(|all| all.contains(&run.container())) {
                self.warn(&format!(
                    "kept {shown}: docker does not say that its container {} is gone",
                    run.container()
                ));
                ok = false;
                continue;
            }
            if tehas_core::finish_folder::remove(&run.path) {
                self.log(&format!("removed {shown}: {what}, {size} bytes"));
                self.freed += size;
            } else {
                self.warn(&format!("could not remove {shown}"));
                ok = false;
            }
        }
        ok
    }

    /// Step 9: the token directories of logins no session holds.
    fn login_tokens(&mut self) -> bool {
        let mut ok = true;
        for (shown, gone) in sweep_login_tokens(&Home::new(&self.home), self.dry) {
            if self.dry {
                self.log(&format!(
                    "would remove {shown}: a caller's token no session of its login holds"
                ));
            } else if gone {
                self.log(&format!(
                    "removed {shown}: a caller's token no session of its login holds"
                ));
            } else {
                self.warn(&format!("could not remove {shown}"));
                ok = false;
            }
        }
        ok
    }

    /// The /tmp a cycle killed before its end left on the scratch disk. Under
    /// the issue's lock, and only where the lock is there to hold.
    fn cycle_scratch(&mut self, docker: &str) -> bool {
        if self.tmp_disk.is_empty() {
            return true;
        }
        let Ok(entries) = fs::read_dir(&self.tmp_disk) else {
            self.warn(&format!("could not read {}", self.tmp_disk));
            return false;
        };
        let mut ok = true;
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(n) = issue_of(&name, &self.base) else {
                continue;
            };
            if self.cycle_running(&n) || !self.cycle_lock(&n).exists() {
                continue;
            }
            let p = e.path();
            let shown = p.display().to_string();
            if self.folders(&n).is_none_or(|f| f.scratch().is_none()) {
                self.warn(&format!(
                    "kept {shown}: it is a workspace, or has them or the factory's home in it, and no scratch of a cycle: give TEHAS_SCRATCH_DIR a folder of its own"
                ));
                ok = false;
                continue;
            }
            let size = bytes_of(&p);
            if self.dry {
                self.log(&format!(
                    "would remove {shown}: a cycle's scratch, {size} bytes"
                ));
                self.freed += size;
                continue;
            }
            let held = self.hold(docker, &n);
            if held.is_some_and(|(_held, right)| right.remove(&p).is_ok()) {
                self.freed += size;
                self.log(&format!("removed {shown}: a cycle's scratch, {size} bytes"));
            } else if p.exists() {
                self.warn(&format!("could not remove {shown}"));
                ok = false;
            }
        }
        ok
    }

    /// `n` is a number `issue_of` read.
    fn cycle_lock(&self, n: &str) -> PathBuf {
        let n: u64 = n.parse().unwrap_or_default();
        Home::new(&self.home).cycle_note(n, Note::Lock)
    }

    /// A cycle holds the issue's lock, or the probe could not tell: the cases
    /// the cleaner reads as a cycle at work. Core answers for the probe.
    fn cycle_running(&self, n: &str) -> bool {
        matches!(
            tehas_core::lock::probe(&self.cycle_lock(n)),
            tehas_core::lock::Probe::Held | tehas_core::lock::Probe::Unknown(_)
        )
    }

    /// Only when the probe can tell the lock is free: no lock, or one it took.
    /// A link or a directory at the path, and a lock that cannot be opened, are
    /// not free: a lock is held by descriptor, so a name of its own proves
    /// nothing about the file the cycle locked.
    fn lock_free(&self, n: &str) -> bool {
        matches!(
            tehas_core::lock::probe(&self.cycle_lock(n)),
            tehas_core::lock::Probe::Absent | tehas_core::lock::Probe::Free
        )
    }

    /// The issue's lock, held for all that is asked and removed of it, as the sweep
    /// holds it, and the right to its folders. A lock that is not a plain file is never
    /// made by taking it.
    fn hold(&self, docker: &str, n: &str) -> Option<(Held, Right)> {
        let lock = self.cycle_lock(n);
        if !self.lock_free(n) || !plain_file(&lock) {
            return None;
        }
        let held = Held::try_take(File::open(&lock).ok()?).ok()?;
        // The lock says that the cycle is gone, and docker that its container is.
        Some((held, self.right(docker, n)?))
    }

    fn folders(&self, n: &str) -> Option<Folders> {
        let work = format!("{}/{}", self.works, self.base);
        Some(Folders::of(&work, &self.tmp_disk, n.parse().ok()?))
    }

    /// The right to the folders of issue `n`, whose lock is held here.
    fn right(&self, docker: &str, n: &str) -> Option<Right> {
        let folders = self.folders(n)?;
        issue_folders::ask(docker, &folders, &self.cycle_lock(n), Wait::USUAL).ok()
    }

    /// The gitdir of a worktree, asked of git: Err 1 when git answers nothing
    /// this may date, 2 when git gives no answer, 3 for a stale record of a
    /// cycle's worktree. A cycle makes worktrees in its container, where the
    /// workspace is mounted at the shared checkout's path, so such a gitdir is
    /// read under the tree's own workspace.
    fn gitdir_of(&self, p: &Path) -> Result<PathBuf, u8> {
        let dotgit = p.join(".git");
        if !dotgit.is_file() {
            return Err(2);
        }
        let works = &self.works;
        let found = Cell::new(true);
        let start = |git: &str| {
            let cmd = confined(git);
            found.set(cmd.get_program() != "/nonexistent");
            cmd
        };
        let mut ask = git_call::by(start, At::Checkout(p));
        if !found.get() {
            return Err(2);
        }
        ask.args(["rev-parse", "--absolute-git-dir"]);
        let asked = call::read(ask, Duration::from_secs(30));
        let mut gitdir = asked.out.trim_end_matches('\n').to_string();
        if !asked.ok() {
            let text = fs::read(&dotgit).unwrap_or_default();
            let first = text.split(|c| *c == b'\n').next().unwrap_or(b"");
            gitdir = String::from_utf8_lossy(first.strip_prefix(b"gitdir: ").unwrap_or(b""))
                .into_owned();
            let records = format!("{works}/{}/.git/worktrees/", self.base);
            if !(gitdir.len() > records.len()
                && gitdir.starts_with(&records)
                && !Path::new(&gitdir).exists())
            {
                return Err(2);
            }
            let tree = p.to_str().ok_or(2u8)?;
            let rel = tree.strip_prefix(&format!("{works}/")).unwrap_or(tree);
            let own = rel.split('/').next().unwrap_or(rel);
            let under = &gitdir[format!("{works}/{}/", self.base).len()..];
            gitdir = fs::canonicalize(format!("{works}/{own}/{under}"))
                .map_err(|_| 3u8)?
                .to_str()
                .ok_or(3u8)?
                .to_string();
        }
        if !gitdir.starts_with('/') || !gitdir.starts_with(&format!("{works}/")) {
            return Err(1);
        }
        let gitdir = PathBuf::from(gitdir);
        if !gitdir.is_dir() {
            return Err(1);
        }
        Ok(gitdir)
    }

    /// The age rule of an issue: 0 when nothing of these paths, their
    /// gitdirs, or the issue's lock was written within the age; 1 when one
    /// was or could not be read; 2 for a worktree git could not name a gitdir
    /// of, the only proof a cycle is at work in it.
    fn untouched(&self, n: &str, paths: &[PathBuf]) -> u8 {
        let lock = self.cycle_lock(n);
        for p in paths.iter().chain([&lock]) {
            if !p.exists() {
                continue;
            }
            if newer(p, self.build_after) != Some(false) {
                return 1;
            }
            if p.join(".git").is_file() {
                match self.gitdir_of(p) {
                    Err(3) => continue,
                    Err(rc) => return rc,
                    Ok(g) => {
                        if newer(&g, self.build_after) != Some(false) {
                            return 1;
                        }
                    }
                }
            }
        }
        0
    }

    // --- 1. build output in kept workspaces
    fn workspaces(&mut self, docker: &str) -> bool {
        let works = PathBuf::from(&self.works);
        if !works.is_dir() || self.dirs.is_empty() {
            return true;
        }
        let mut names: Vec<String> = fs::read_dir(&works)
            .map(|d| {
                d.flatten()
                    .filter_map(|e| e.file_name().to_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let mut seen = HashSet::new();
        let mut ok = true;
        for name in names {
            let Some(n) = issue_of(&name, &self.base) else {
                continue;
            };
            if !seen.insert(n.clone()) {
                continue;
            }
            let p = works.join(format!("{}-{n}", self.base));
            let state = PathBuf::from(format!("{}.state", p.display()));
            if self.cycle_running(&n) {
                self.log(&format!("kept the build output of #{n}: its lock is held"));
                continue;
            }
            let roots = roots_of(&p);
            let mut aged = vec![p.clone(), state.clone()];
            aged.extend(aside_of(&p));
            aged.extend(roots.iter().map(|r| r.root.clone()));
            match self.untouched(&n, &aged) {
                0 => {}
                rc => {
                    if !p.exists() {
                        continue;
                    }
                    let why = if rc == 2 {
                        "git could not name the gitdir of one of its worktrees".to_string()
                    } else {
                        format!("something of it is younger than {} hours", self.build_after)
                    };
                    self.log(&format!("kept the build output of #{n}: {why}"));
                    continue;
                }
            }
            // Asked of the file, not of a lock: taking a lock that is not
            // there makes one, and a removal under it would prove nothing.
            let lock_refusal = if !self.cycle_lock(&n).exists() {
                1
            } else if !self.lock_free(&n) {
                2
            } else {
                0
            };
            let cache = state.join("cache");
            let cache = (real_dir(&state) && real_dir(&cache)).then_some(cache);
            let like = |r: &Root| like_output(&r.root, &self.dirs);
            let mut like: Vec<PathBuf> = roots.iter().flat_map(like).collect();
            like.extend(cache.clone());
            if like.is_empty() {
                self.log(&format!("nothing to remove in #{n}"));
                continue;
            }
            if self.dry {
                self.would_remove(&n, &roots, cache.as_deref());
                continue;
            }
            // One that exists and could not be taken has its line above, or gets one of
            // the next run.
            if lock_refusal != 0 {
                if lock_refusal == 1 {
                    self.log(&format!("kept the build output of #{n}: no lock to hold, so nothing of it was removed"));
                }
                continue;
            }
            // From here to the last removal nothing of the issue starts.
            let Some((_held, right)) = self.hold(docker, &n) else {
                for dir in like {
                    self.warn(&format!("could not remove {}", dir.display()));
                }
                ok = false;
                continue;
            };
            if self.untouched(&n, &aged) != 0 {
                self.log(&format!(
                    "kept the build output of #{n}: something of it was written just now"
                ));
                continue;
            }
            for root in &roots {
                let output = build_output(root, &roots, &self.dirs, |t| {
                    self.at_start(n.parse().ok(), t)
                });
                self.kept(&root.root, &output);
                for known in output.goes {
                    let what = format!("build output of #{n}");
                    ok &= self.took(known.path(), &what, || known.remove(&right).is_ok());
                }
            }
            if let Some(cache) = cache {
                let what = format!("the code index copy of #{n}");
                ok &= self.took(&cache, &what, || right.remove(&cache).is_ok());
            }
        }
        ok
    }

    /// `dir` removed by `remove`, said and counted. Whether it went.
    fn took(&mut self, dir: &Path, what: &str, remove: impl Fn() -> bool) -> bool {
        let (shown, bytes) = (dir.display().to_string(), bytes_of(dir));
        let went = remove();
        if went {
            self.freed += bytes;
            self.log(&format!("removed {shown}: {what}, {bytes} bytes"));
        } else {
            self.warn(&format!("could not remove {shown}"));
        }
        went
    }

    /// What a run would remove of issue `n`, and what it would keep. The figure of the dry
    /// run is the sum of what it names.
    fn would_remove(&mut self, n: &str, roots: &[Root], cache: Option<&Path>) {
        let mut goes = Vec::new();
        for root in roots {
            let output = build_output(root, roots, &self.dirs, |t| {
                self.at_start(n.parse().ok(), t)
            });
            self.kept(&root.root, &output);
            let of = |known: BuildOutput| (known.path().to_path_buf(), "build output");
            goes.extend(output.goes.into_iter().map(of));
        }
        goes.extend(cache.map(|cache| (cache.to_path_buf(), "the code index copy")));
        for (dir, what) in goes {
            let (hours, bytes) = (self.build_after, bytes_of(&dir));
            let shown = dir.display();
            self.log(&format!(
                "would remove {shown}: {what} of #{n}, untouched for {hours} hours, {bytes} bytes"
            ));
            self.freed += bytes;
        }
    }

    // --- 2. Docker's build cache, the whole host's, by its age alone.
    fn build_cache(&mut self) -> bool {
        if self.dry {
            let hours = self.build_after;
            self.log(&format!(
                "would prune docker's build cache of {hours} hours and older, whose size is not known beforehand"
            ));
            return true;
        }
        let until = format!("until={}h", self.build_after);
        let (rc, said) = merged(
            bounded("30", "600", "docker")
                .args(["builder", "prune", "-f", "--filter", &until])
                .stdin(Stdio::null()),
        );
        match rc {
            0 => {
                self.log(&format!(
                    "docker builder prune: {}",
                    first_line(&said, "docker gave no answer")
                ));
                true
            }
            124 => {
                self.warn("docker builder prune did not finish in 600 seconds");
                false
            }
            _ => {
                self.warn(&format!(
                    "docker builder prune failed ({rc}): {}",
                    first_line(&said, "docker gave no reason")
                ));
                false
            }
        }
    }

    fn remove_scratch(&mut self, f: &Path, would: &str, what: &str) -> bool {
        let shown = f.display().to_string();
        let kb = bytes_of(f);
        if self.dry {
            self.log(&format!("would remove {shown}: {would}, {kb} bytes"));
            self.freed += kb;
            return true;
        }
        if remove(f) {
            self.freed += kb;
            self.log(&format!("removed {shown}: {what}, {kb} bytes"));
            true
        } else {
            self.warn(&format!("could not remove {shown}"));
            false
        }
    }

    /// The plain files directly under <dir> not written within the age whose
    /// names pass <pick>. A <dir> that is a link is not entered.
    fn old_files(&self, dir: &Path, pick: impl Fn(&str) -> bool) -> Vec<PathBuf> {
        if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
            return Vec::new();
        }
        fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name().and_then(|n| n.to_str()).is_some_and(&pick)
                            && plain_file(p)
                            && newer(p, self.after) == Some(false)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    // --- 3. host scratch: only these, and nothing elsewhere under the home.
    fn scratch(&mut self) -> bool {
        let tmp = self.home.join("tmp");
        let would = format!("host scratch untouched for {} hours", self.after);
        let mut ok = true;
        let mut files = self.old_files(&tmp.join("dl"), |_| true);
        files.extend(self.old_files(&tmp.join("node-compile-cache"), |_| true));
        if real_dir(&tmp) {
            files.extend(self.old_files(&tmp, |n| n.starts_with("analytics-facts.")));
            // The report a health run writes before its publish, and removes
            // when the publish answers. A run the poll's bound killed inside
            // the publish leaves it: the next clean takes it with the rest of
            // the scratch of that age.
            files.extend(self.old_files(&tmp, |n| n.starts_with("health.")));
        }
        // The copy of the recipe a sandbox build hands docker, and the temporary
        // it renames from, live beside the installed build script. A build takes
        // its own copy back when it ends and replaces a stale one when it starts,
        // so what stands here of an age belongs to a run a signal took off before
        // its trap ran: no other name of that directory is a build's to leave.
        // The shape is the one host/sandbox/build.sh stages with - mktemp's suffix
        // is six characters - and the same one .gitignore carries.
        files.extend(self.old_files(&self.home.join("sandbox"), staged_recipe_shaped));
        for f in files {
            ok &= self.remove_scratch(&f, &would, "host scratch");
        }
        let mut tests: Vec<PathBuf> = fs::read_dir(&tmp)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("tehas-test."))
                            && real_dir(p)
                    })
                    .collect()
            })
            .unwrap_or_default();
        tests.sort();
        for d in tests {
            ok &= self.remove_scratch(
                &d,
                "a test's scratch directory of that age",
                "a test's scratch directory",
            );
        }
        ok
    }

    /// Whether docker's creation time of an image is before the age. What
    /// does not read as one keeps the image.
    fn image_old_enough(&self, t: &str) -> bool {
        if !stamp_shaped(t) {
            return false;
        }
        let Ok(o) = Command::new("date").args(["-d", t, "+%s"]).output() else {
            return false;
        };
        let Ok(at) = String::from_utf8_lossy(&o.stdout).trim().parse::<i64>() else {
            return false;
        };
        o.status.success() && at < time::now() - self.after as i64 * 3600
    }

    /// `docker rmi` of one name: Ok, or docker's reason.
    fn rmi(name: &str) -> Result<(), String> {
        let (rc, said) = merged(
            bounded("30", "600", "docker")
                .args(["rmi", name])
                .stdin(Stdio::null()),
        );
        if rc == 0 {
            Ok(())
        } else {
            Err(first_line(&said, "docker gave no reason"))
        }
    }

    // --- 4. old sandbox images: the dated tags past the newest two builds,
    // whatever their age.
    fn sandbox_images(&mut self) -> bool {
        let s = self.sandbox.clone();
        let Some(tags) = docker_list(&[
            "image",
            "ls",
            "--no-trunc",
            "--format",
            "{{.Tag}} {{.ID}}",
            &s,
        ]) else {
            self.warn(&format!("docker gave no list of its {s} tags"));
            return false;
        };
        if tags.is_empty() {
            return true;
        }
        let Some(held) = images_held(&tags) else {
            self.warn("docker said nothing about the containers on the host");
            return false;
        };
        let past = dated_past(&tags, KEEP_BUILDS);
        let mut lines: Vec<&str> = tags.split('\n').filter(|l| dated(l)).collect();
        lines.sort_by(|a, b| b.as_bytes().cmp(a.as_bytes()));
        // The sizes of what this run removes, read before any removal, in one call.
        let doomed: Vec<&str> = if self.dry {
            Vec::new()
        } else {
            lines
                .iter()
                .map(|l| tag_and_id(l))
                .filter(|(tag, id)| {
                    past.iter().any(|(t, _)| t == tag) && !held.iter().any(|h| h == id)
                })
                .map(|(_, id)| id)
                .collect()
        };
        let facts = image_facts(&doomed);
        let mut ok = true;
        for line in lines {
            let (tag, id) = tag_and_id(line);
            if !past.iter().any(|(t, _)| *t == tag) {
                self.log(&format!(
                    "kept {s}:{tag}: one of the newest {KEEP_BUILDS} builds"
                ));
                continue;
            }
            if held.iter().any(|h| h == id) {
                self.log(&format!("kept {s}:{tag}: a container or a uid tag uses it"));
                continue;
            }
            if self.dry {
                // Docker's own figure, and one a dry run does not ask for: it
                // would be the size of the image, not of what the tag's removal
                // frees, since a layer a kept tag shares stays.
                self.log(&format!(
                    "would remove {s}:{tag}: a sandbox image older than the newest {KEEP_BUILDS} builds, whose size is not known beforehand"
                ));
                continue;
            }
            let kb = facts.get(id).map_or(0, |f| f.0);
            match Self::rmi(&format!("{s}:{tag}")) {
                Ok(()) => {
                    self.freed += kb;
                    self.log(&format!(
                        "removed {s}:{tag}: a sandbox image older than the newest {KEEP_BUILDS} builds, {kb} bytes"
                    ));
                }
                Err(why) => {
                    self.warn(&format!("could not remove {s}:{tag}: {why}"));
                    ok = false;
                }
            }
        }
        ok
    }

    // --- 5. the old base images: `sha-` tags of the base's repository alone.
    fn base_images(&mut self) -> bool {
        if self.pulled.is_empty() {
            self.warn(&format!("kept the base: the host's pins name no base to prune (PI_RUKAS_REPO, PI_RUKAS_FOLLOW or PI_RUKAS_IMAGE_DIGEST in {}/versions.env or the instance's instance.env)", self.home.display()));
            return true;
        }
        let repo = repo_of(&self.pulled).to_string();
        let s = self.sandbox.clone();
        let format = "{{.Repository}} {{.Tag}} {{.ID}}";
        let Some(listed) = docker_list(&["image", "ls", "--no-trunc", "--format", format, &repo])
        else {
            self.warn(&format!("docker gave no list of its base tags of {repo}"));
            return false;
        };
        let Some(sandbox_listed) =
            docker_list(&["image", "ls", "--no-trunc", "--format", format, &s])
        else {
            self.warn(&format!("docker gave no list of the tags of {s}"));
            return false;
        };
        // Each line says its repository: only the base's may be taken, and
        // the sandbox image's are the proof of what is kept.
        let (mut bases, mut kept_tags) = (Vec::new(), Vec::new());
        for line in listed.split('\n').chain(sandbox_listed.split('\n')) {
            let f: Vec<&str> = line.split_whitespace().collect();
            let field = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            if field(0) == repo {
                bases.push((field(1), field(2)));
            }
            if field(0) == s {
                kept_tags.push((field(1), field(2)));
            }
        }
        if bases.is_empty() {
            self.log(&format!("kept the base: no image of {repo} is on the host"));
            return true;
        }
        let held_lines: String = kept_tags
            .iter()
            .map(|(t, i)| format!("{t} {i}\n"))
            .collect();
        let Some(keep_ids) = images_held(&held_lines) else {
            self.warn("docker said nothing about the containers on the host");
            return false;
        };
        // The releases the host keeps are the `release-` tags it answered for.
        let mut kept = Vec::new();
        for (tag, rid) in &kept_tags {
            if !tag.starts_with("release-") || rid.is_empty() {
                continue;
            }
            if !is_id(rid) {
                self.warn(&format!(
                    "docker named {rid} as a release tag of {s}, which is not an id"
                ));
                return false;
            }
            kept.push(rid.clone());
        }
        kept.extend(keep_ids.iter().cloned());
        let facts = image_facts(
            &bases
                .iter()
                .map(|(_, id)| id.as_str())
                .filter(|id| is_id(id))
                .collect::<Vec<_>>(),
        );
        let mut cands = Vec::new();
        let mut ok = true;
        for (ltag, lid) in &bases {
            if !is_id(lid) {
                self.warn(&format!(
                    "docker named {lid} as an image of {repo}, which is not an id"
                ));
                ok = false;
                continue;
            }
            let sha = ltag.strip_prefix("sha-").is_some_and(|h| {
                h.len() == 12 && h.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
            });
            if !sha {
                self.log(&format!(
                    "kept {repo}:{ltag}: not a base tag of sha- and twelve characters"
                ));
                continue;
            }
            if keep_ids.contains(lid) {
                self.log(&format!("kept {repo}:{ltag}: a container was made from it"));
                continue;
            }
            if kept.contains(lid) {
                self.log(&format!(
                    "kept {repo}:{ltag}: a kept sandbox tag was built on it"
                ));
                continue;
            }
            let (kb, created) = facts.get(lid).map_or((0, ""), |(k, c)| (*k, c.as_str()));
            if !self.image_old_enough(created) {
                let after = self.after;
                self.log(&format!(
                    "kept {repo}:{ltag}: docker did not date its image past {after} hours"
                ));
                continue;
            }
            cands.push((format!("{repo}:{ltag}"), kb));
        }
        if !ok {
            return false;
        }
        for (name, kb) in cands {
            if self.dry {
                self.log(&format!(
                    "would remove {name}: a base image of that age, whose size is not known beforehand"
                ));
                continue;
            }
            match Self::rmi(&name) {
                Ok(()) => {
                    self.freed += kb;
                    self.log(&format!(
                        "removed {name}: a base image of that age, {kb} bytes"
                    ));
                }
                Err(why) => {
                    self.warn(&format!("could not remove {name}: {why}"));
                    ok = false;
                }
            }
        }
        ok
    }

    // --- 6. old logs and the state store's upkeep.
    fn upkeep(&mut self) -> bool {
        let bin = self.home.join("libexec").join("store");
        let db = Home::new(&self.home).state(State::StoreDb);
        if !tehas_core::file::runnable(&bin) || !plain_file(&db) {
            self.warn("the state store is not installed: no logs removed, no backup");
            self.upkept(Some(("absent", "the state store is not installed")));
            return false;
        }
        let upkeep = Verb::Upkeep { dry_run: self.dry };
        let v = match store::call(&self.home, &upkeep) {
            Ok(v) => v,
            Err(no) => {
                self.warn(&format!("store upkeep failed ({}): {}", no.word, no.line));
                self.upkept(Some((&no.word, &no.line)));
                return false;
            }
        };
        self.upkept(None);
        let act = if self.dry { "would remove" } else { "removed" };
        for n in v["logs"].as_array().into_iter().flatten() {
            let n = n.as_str().map_or_else(|| n.to_string(), String::from);
            // The store answers names, not sizes: a dry run's figure leaves them out.
            let size = if self.dry {
                ", whose size is not known beforehand"
            } else {
                ""
            };
            self.log(&format!("{act} logs/{n}: a log 7 days old{size}"));
        }
        if !self.dry {
            let kept = json!({"backup": v["backup"], "prune": v["prune"]});
            self.log(&format!("store upkeep: {kept}"));
        }
        true
    }

    /// `state/upkeep.json`: when the last upkeep ran and, when it failed, the
    /// store's word and line. Health reads it to say why there is no new
    /// backup. A dry run made no backup and records nothing.
    fn upkept(&mut self, failed: Option<(&str, &str)>) {
        if self.dry {
            return;
        }
        let mut v = json!({"at": time::now(), "ok": failed.is_none()});
        if let Some((word, line)) = failed {
            v["word"] = json!(word);
            v["line"] = json!(line);
        }
        let file = Home::new(&self.home).state(State::Upkeep);
        if let Err(e) = crate::edge::put(&file, format!("{v}\n").as_bytes()) {
            self.warn(&format!("could not write {}: {e}", file.display()));
        }
    }

    /// The lock of one clone's manual session, beside the tree of clones and
    /// nowhere among the locks of the cycles: `state/dev` holds what `tehas dev`
    /// takes, `state/cycles` what a cycle takes, so no reader of a cycle's lock
    /// ever asks about one of these. The path is the contract with
    /// `tehas dev`, which holds it for a session's life, so a test of the rule
    /// is a test of the path. A name of no plain word has no lock of its own and
    /// answers nothing.
    fn clone_lock(&self, name: &str) -> Option<PathBuf> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return None;
        }
        Some(Home::new(&self.home).dev_lock(name))
    }

    /// The clone's lock, held while the file lives. A lock not there yet is made:
    /// a session that starts during the removal must find it taken.
    fn hold_clone(&self, name: &str) -> Option<Held> {
        let lock = self.clone_lock(name)?;
        fs::create_dir_all(lock.parent()?).ok()?;
        take_clone_lock(&lock).ok()
    }

    /// The names of the host's containers, as docker lists them: one call for
    /// the whole step, as the image steps list the host's images once. The one
    /// form `--format` is asked with, so no step of the cleaner asks docker for
    /// a container in any other way. None when docker would not answer, which
    /// is no proof of no session: a clone whose session cannot be told keeps
    /// its build, as an image no container has been named for keeps itself.
    fn container_names(&self) -> Option<Vec<String>> {
        docker_list(&["ps", "--all", "--format", "{{.Names}}"])
            .map(|listed| listed.split('\n').map(String::from).collect())
    }

    /// The rule of a session: Some(false) only when the clone's lock answers no
    /// session and docker answers no container of the session's name. A lock
    /// that is a link, a directory or a file no one can open, and a docker that
    /// says nothing, all answer the same as a session at work: keep.
    fn session_open(&self, name: &str, containers: Option<&Vec<String>>) -> Option<bool> {
        if let Some(lock) = self.clone_lock(name) {
            match tehas_core::lock::probe(&lock) {
                tehas_core::lock::Probe::Absent | tehas_core::lock::Probe::Free => {}
                _ => return Some(true),
            }
        }
        // A session's container carries the clone's name, which docker knows
        // with or without the lock, so the listing answers a name of no plain
        // word as well as one of a lock that has gone with its session.
        let cname = format!("tehas-dev-{name}");
        containers.map(|listed| listed.contains(&cname))
    }

    // --- 7. the build output of a manual session: <name>.state/target, and
    // nothing else under <name>.state.
    fn clone_targets(&mut self) -> bool {
        // No directory of clones: no person has run `tehas dev` here.
        if !self.home.join("dev").is_dir() {
            return true;
        }
        // Listed once for the whole step: one docker that will not answer keeps
        // every clone's build, as it keeps an image no container has been
        // named for.
        let containers = self.container_names();
        self.clone_targets_among(containers.as_ref(), account::uid())
    }

    fn clone_targets_among(&mut self, containers: Option<&Vec<String>>, me: Option<u32>) -> bool {
        let devs = self.home.join("dev");
        let Ok(entries) = fs::read_dir(&devs) else {
            return true;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(String::from))
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        let mut ok = true;
        for name in names {
            let Some(shown_name) = name.strip_suffix(".state") else {
                // Only the tree of a clone's own state is asked about: a bare
                // clone, a `.author` or an `.images` file is no build output.
                continue;
            };
            // Only this run's own user's own plain directory: a target left by
            // hand, by root or by another account is not what this command made
            // and is not taken, and no link is walked, of the state or the target.
            let state = devs.join(&name);
            let target = state.join("target");
            let owned = own_dir(&target, me);
            if !real_dir(&state) || !real_dir(&target) || !owned {
                continue;
            }
            let shown = target.display().to_string();
            let bytes = bytes_of(&target);
            let session = match self.session_open(shown_name, containers) {
                Some(open) => open,
                None => {
                    self.warn(&format!(
                        "docker gave no answer for the session of clone {shown_name}, so its build output was kept, {bytes} bytes"
                    ));
                    continue;
                }
            };
            if session {
                self.log(&format!(
                    "kept the build output of clone {shown_name}: its session is open, {bytes} bytes"
                ));
                continue;
            }
            // Low on disk only, so a healthy host never loses a build, and
            // even then only a build of that age. <after>, not <build_after>:
            // the low disk that zeroes the second is the first rule here.
            if !self.low {
                self.log(&format!(
                    "kept the build output of clone {shown_name}: the disk is not low, {bytes} bytes"
                ));
                continue;
            }
            if newer(&target, self.after) != Some(false) {
                let hours = self.after;
                self.log(&format!(
                    "kept the build output of clone {shown_name}: its target was written within {hours} hours, {bytes} bytes"
                ));
                continue;
            }
            if self.dry {
                self.log(&format!(
                    "would remove {shown}: the build output of clone {shown_name}, {bytes} bytes"
                ));
                self.freed += bytes;
                continue;
            }
            // Held through the removal: a session that starts now waits behind
            // it, and one that started since the question above keeps its build.
            let Some(_held) = self.hold_clone(shown_name) else {
                self.log(&format!(
                    "kept the build output of clone {shown_name}: its session is open, {bytes} bytes"
                ));
                continue;
            };
            if remove(&target) {
                self.freed += bytes;
                self.log(&format!(
                    "removed {shown}: the build output of clone {shown_name}, {bytes} bytes"
                ));
            } else {
                self.warn(&format!("could not remove {shown}"));
                ok = false;
            }
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    /// An image that is gone takes the others' facts from nobody; an answer that was
    /// cut off, or that another program may go on with, has none.
    #[test]
    fn the_facts_of_images_are_whole_or_none() {
        let said = |script: &str, wait| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            let grace = Duration::from_millis(300);
            facts_said(&call::read_grace(cmd, Duration::from_millis(wait), grace))
        };
        let one = [("sha256:a".to_string(), (5, "2026-12-01".to_string()))];
        let line = "echo 'sha256:a 5 2026-12-01'";
        for whole in [line.to_string(), format!("{line}; exit 1")] {
            assert_eq!(said(&whole, 60_000), HashMap::from(one.clone()), "{whole}");
        }
        for cut in [
            format!("{line}; exec sleep 30"),
            format!("setsid sleep 3 & {line}"),
        ] {
            assert_eq!(said(&cut, 500), HashMap::new(), "{cut}");
        }
    }

    #[test]
    fn the_help_names_the_command_a_cycle_cleans_with() {
        assert!(!HELP.contains("libexec/cycle"), "no such program");
        assert!(HELP.contains("console clean ended"));
        assert!(USAGE.contains("console clean ended <workspace>"));
    }

    #[test]
    fn the_dated_tags_past_the_newest_builds_are_the_sweeps() {
        let tags = "uid1000 sha256:6\n261009-1000 sha256:1\n261012-1000 sha256:4\n\
            261010-1000 sha256:2\n261013-1000 sha256:5\n261011-1000 sha256:3\n\
            261014-1000 sha256:6\nlatest sha256:9\n<none> sha256:8";
        assert_eq!(
            dated_past(tags, 2),
            [
                ("261012-1000", "sha256:4"),
                ("261011-1000", "sha256:3"),
                ("261010-1000", "sha256:2"),
                ("261009-1000", "sha256:1"),
            ]
        );
        assert!(dated_past(tags, 6).is_empty());
    }

    #[test]
    fn an_instance_layer_counts_with_its_date_as_one_build() {
        let tags = "uid1000 sha256:1\n261009-1000 sha256:1\n261009-1000-product sha256:2\n\
            261010-1000 sha256:3\n261010-1000-product sha256:4\n261011-1000 sha256:5\n\
            261011-1000-product sha256:6";
        assert_eq!(
            dated_past(tags, 2),
            [
                ("261009-1000-product", "sha256:2"),
                ("261009-1000", "sha256:1")
            ]
        );
    }

    #[test]
    fn the_bases_of_the_same_uid_but_the_one_built_are_the_sweeps() {
        let a = format!("sha-{}", "a".repeat(12));
        let b = format!("sha-{}", "b".repeat(12));
        let tags =
            format!("{a}-uid1001\n{b}-uid1001\n{b}-uid1002\nlatest\nsha-short-uid1001\n{a}-uidx\n");
        assert_eq!(
            bases_past(&tags, &format!("{a}-uid1001")),
            [format!("{b}-uid1001")]
        );
        assert_eq!(
            bases_past(&tags, &format!("{b}-uid1002")),
            Vec::<&str>::new()
        );
        assert!(bases_past(&tags, "latest").is_empty());
    }

    #[test]
    fn a_directory_tagged_as_a_cache_is_build_output_whatever_its_name() {
        let root = TestDir::new("clean-cachedir");
        let tagged = root.join("tmp/issue-7/cargo-target");
        let forged = root.join("tmp/notes");
        let linked = root.join("tmp/linked");
        for d in [&tagged, &forged, &linked, &root.join("src")] {
            fs::create_dir_all(d.join("debug")).unwrap();
        }
        fs::write(
            tagged.join("CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55\n# cargo\n",
        )
        .unwrap();
        fs::write(forged.join("CACHEDIR.TAG"), "Signature: something else\n").unwrap();
        std::os::unix::fs::symlink(tagged.join("CACHEDIR.TAG"), linked.join("CACHEDIR.TAG"))
            .unwrap();
        assert_eq!(like_output(&root, &["target".to_string()]), [tagged]);
    }

    /// A docker with no container, and the lock of #7, as a cycle hands both down.
    fn handed(home: &TestDir) -> (String, Held) {
        let docker = home.join(tehas_core::testing::DOCKER_BIN);
        tehas_core::testing::write_exe(&docker, "#!/bin/sh\n").unwrap();
        fs::create_dir_all(Home::new(home.path()).cycles_dir()).unwrap();
        let lock = Home::new(home.path()).cycle_note(7, Note::Lock);
        let held = tehas_core::lock::try_lock(&lock).unwrap().unwrap();
        (docker.display().to_string(), held)
    }

    #[test]
    fn a_cycles_end_takes_the_build_output_and_no_tree() {
        let root = TestDir::new("clean-ended");
        let tree = root.join("widget-7");
        let retry = root.join("widget-7.before-retry.5");
        let worktree = tree.join(".runner/issue-7-default");
        for d in [
            tree.join("console/target/debug"),
            tree.join("web/node_modules/x"),
            tree.join("src"),
            retry.join("console/target"),
        ] {
            fs::create_dir_all(d).unwrap();
        }
        for of_a_cycle in [&tree, &retry] {
            fs::write(of_a_cycle.join(".gitignore"), "target/\nnode_modules/\n").unwrap();
            committed(of_a_cycle);
        }
        fs::create_dir_all(Home::new(root.path()).cycles_dir()).unwrap();
        // The one that is set aside started from its own commit, and says so itself.
        let its = root.join("its");
        started_at(root.path(), &retry, "widget", &its);
        let commit = git_in(&retry, &["rev-parse", "HEAD"]);
        started_at(root.path(), &tree, "widget", &root.join("repo"));
        git_in(
            &root.join("repo"),
            &["fetch", "-q", &its.display().to_string(), &commit],
        );
        let made = worktree.display().to_string();
        git_in(&tree, &["worktree", "add", "-q", "--detach", &made]);
        for d in ["console/target/debug", "src"] {
            fs::create_dir_all(worktree.join(d)).unwrap();
        }
        fs::write(tree.join("src/kept.rs"), "x").unwrap();
        fs::write(retry.join("kept.rs"), "x").unwrap();
        let log = root.join("clean.log");
        let args = [
            tree.display().to_string(),
            "target node_modules".to_string(),
            log.display().to_string(),
            root.join("scratch/widget-7").display().to_string(),
        ];
        fs::create_dir_all(root.join("scratch/widget-7/mt")).unwrap();
        let (docker, held) = handed(&root);
        // Without the lock of the issue nothing goes.
        drop(held);
        assert_eq!(ended_by(&docker, root.path(), root.join("repo"), &args), 1);
        assert!(tree.join("console/target").exists());
        let (docker, _held) = handed(&root);
        assert_eq!(ended_by(&docker, root.path(), root.join("repo"), &args), 0);
        assert!(!root.join("scratch/widget-7").exists());
        for gone in [
            tree.join("console/target"),
            tree.join("web/node_modules"),
            retry.join("console/target"),
            worktree.join("console/target"),
        ] {
            assert!(!gone.exists(), "{}", gone.display());
        }
        assert!(tree.join("src/kept.rs").exists() && retry.join("kept.rs").exists());
        assert!(worktree.join("src").exists());
        let said = fs::read_to_string(&log).unwrap();
        assert!(said.contains("build output of a cycle that ended"));
        assert_eq!(ended_by(&docker, root.path(), root.join("repo"), &args), 0);
        assert_eq!(ended(&args[..2]), 64);
    }

    /// The times of every file and directory under <root>, root included, set
    /// to some hours ago: the age rule reads the tree itself.
    fn age_tree(root: &Path, hours: u64) {
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3600);
        let times = fs::FileTimes::new().set_accessed(at).set_modified(at);
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            if let Ok(entries) = fs::read_dir(&d) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
            fs::File::open(&d).unwrap().set_times(times).unwrap();
        }
    }

    fn git_in(dir: &Path, words: &[&str]) -> String {
        let mut git = tehas_core::testing::git();
        git.arg("-C").arg(dir).args(words);
        git.env("EMAIL", tehas_core::testing::EMAIL);
        let out = git.output().unwrap();
        assert!(out.status.success(), "{words:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// `dir` as a repository whose one commit has all that is not ignored.
    fn committed(dir: &Path) {
        git_in(dir, &["init", "-q"]);
        git_in(dir, &["add", "."]);
        git_in(dir, &["-c", "user.name=t", "commit", "-qm", "one"]);
    }

    /// The record that the cycle of issue 7 started from the commit of `tree`, and the
    /// host's own checkout that has it.
    fn started_at(home: &Path, tree: &Path, base: &str, repo: &Path) {
        git_in(tree, &["clone", "-q", ".", &repo.display().to_string()]);
        let commit = git_in(tree, &["rev-parse", "HEAD"]);
        let work = tree.with_file_name(base).display().to_string();
        let folders = Folders::of(&work, "", 7);
        tehas_core::started_from::keep(home, &folders, tree, &[&commit]).unwrap();
    }

    /// A workspace of one issue whose build output is a tree of a size this
    /// test knows, with the steps beside it that need docker or the store
    /// absent: the empty names make those steps report and change nothing, as
    /// the whole of a clean run does. The bytes of a directory are what
    /// `bytes_of` counts, so the figure asserted is the sum of the tree named
    /// here.
    fn one_issue_tree(root: &Path) -> (Run, Size) {
        let _ = fs::remove_dir_all(root);
        let works = root.join("work");
        let home = root.join("home");
        let d = works.join("widget-7");
        fs::create_dir_all(Home::new(&home).cycles_dir()).unwrap();
        fs::create_dir_all(d.join("target")).unwrap();
        fs::create_dir_all(d.join("src")).unwrap();
        fs::write(d.join("src").join("main.rs"), "keep").unwrap();
        fs::write(d.join("target").join("console"), vec![b'x'; 4096]).unwrap();
        fs::write(d.join("target").join("build"), vec![b'y'; 3072]).unwrap();
        fs::write(d.join(".gitignore"), "target/\n").unwrap();
        committed(&d);
        started_at(&home, &d, "widget", &root.join("repo"));
        // The cycle's lock: a removal is tried only under one that is there.
        fs::write(Home::new(&home).cycle_note(7, "lock"), "").unwrap();
        // The age rule reads the workspace, its lock and each tree of the
        // issue: all of them are three days old, as the shell fixture dates
        // what it writes.
        age_tree(&works, 72);
        age_tree(&Home::new(&home).cycles_dir(), 72);
        // No scratch disk; the image names are empty, so neither image step is
        // asked of docker, and no store stands in this home, so step 6 fails
        // and reports itself. A dry run asks docker nothing; the real run below
        // calls only the workspaces' step, so no case prunes the host's docker.
        let run = Run {
            dry: true,
            home,
            works: works.display().to_string(),
            base: "widget".to_string(),
            after: 24,
            build_after: 24,
            low: false,
            dirs: vec!["target".to_string()],
            sandbox: String::new(),
            pulled: String::new(),
            repo: root.join("repo"),
            logfile: root.join("clean.log"),
            tmp_disk: String::new(),
            freed: Size::ZERO,
            rc: 0,
        };
        (run, bytes_of(&d.join("target")))
    }

    /// The folder names the container, by which alone it is found again.
    #[test]
    fn the_folder_of_a_killed_finish_stays_until_its_container_is_known_to_be_gone() {
        let tmp = TestDir::new("clean-container");
        let (mut run, _) = one_issue_tree(&tmp.join("root"));
        run.dry = false;
        let works = PathBuf::from(&run.works);
        let mut gone = Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        let folder = works.join(tehas_core::finish_folder::name("widget-7", gone.id()));
        fs::create_dir_all(folder.join("repo")).unwrap();
        fs::write(folder.join(tehas_core::finish_folder::LOCK), "").unwrap();
        let finish = tehas_core::finish_folder::container(7, gone.id());
        let docker = tmp.join("stand-in");
        let mut step = |says: &str| {
            let line = format!("#!/bin/sh\n[ \"$1\" = rm ] || {says}\n");
            tehas_core::testing::write_exe(&docker, line).unwrap();
            run.killed_finishes(&docker.display().to_string())
        };
        for says in ["exit 1", &format!("echo {finish}")] {
            assert!(!step(says), "{says}");
            assert!(folder.join("repo").exists(), "{says}");
        }
        // One of another run keeps nothing, however alike its name.
        assert!(step(&format!("echo {finish}1")));
        assert!(!folder.exists());
        let log = fs::read_to_string(&run.logfile).unwrap();
        let said = format!("docker does not say that its container {finish} is gone");
        assert_eq!(log.matches(&said).count(), 2, "{log}");
    }

    /// The scratch of #7 would be its workspace, or a folder on the way to all of them, or
    /// to the home alone, whose workspaces are on another disk.
    #[test]
    fn a_scratch_that_has_a_workspace_in_it_is_kept_and_said() {
        for layout in [
            "the workspaces",
            "above",
            "above, and the workspaces elsewhere",
        ] {
            let tmp = TestDir::new("clean-scratch-works");
            let root = tmp.join("srv/widget-7");
            let (mut run, _) = one_issue_tree(&root);
            if layout.ends_with("elsewhere") {
                fs::rename(root.join("work"), tmp.join("disk")).unwrap();
                std::os::unix::fs::symlink(tmp.join("disk"), root.join("work")).unwrap();
            }
            run.dry = false;
            run.tmp_disk = match layout {
                "the workspaces" => run.works.clone(),
                _ => tmp.join("srv").display().to_string(),
            };
            let docker = tmp.join("stand-in").display().to_string();
            tehas_core::testing::write_exe(&docker, "#!/bin/sh\n").unwrap();
            let (disk, home, log) = (run.tmp_disk.clone(), run.home.clone(), run.logfile.clone());
            let lock = Home::new(&home).cycle_note(7, Note::Lock);
            let stands = || {
                assert!(root.join("work/widget-7/src/main.rs").exists(), "{layout}");
                assert!(lock.exists(), "{layout}");
            };
            assert!(!run.cycle_scratch(&docker), "{layout}");
            stands();
            let said = fs::read_to_string(&log).unwrap();
            assert!(
                said.contains("give TEHAS_SCRATCH_DIR a folder of its own"),
                "{said}"
            );
            // The program that a start calls for its scratch, and the end of a cycle.
            let _held = tehas_core::lock::try_lock(&lock).unwrap().unwrap();
            if layout != "the workspaces" {
                let asked = [disk.clone(), "widget-7".to_string()];
                assert_eq!(scratch_by(&docker, &home, &asked), 78, "{layout}");
                stands();
            }
            let workspace = root.join("work/widget-7").display().to_string();
            let scratch = format!("{disk}/widget-7");
            let asked = [
                workspace,
                "target".into(),
                log.display().to_string(),
                scratch,
            ];
            assert_eq!(
                ended_by(&docker, &home, PathBuf::new(), &asked),
                1,
                "{layout}"
            );
            stands();
        }
    }

    #[test]
    fn what_a_killed_finish_left_goes_and_one_in_use_stays() {
        let tmp = TestDir::new("clean-finish");
        let (mut run, _) = one_issue_tree(&tmp.join("root"));
        // Docker writes down what it is asked, and that the folder still stands.
        let (docker, asked) = (tmp.join("stand-in"), tmp.join("asked"));
        let line = format!(
            "#!/bin/sh\necho \"$* $(ls '{}' | grep -c finish)\" >>'{}'\n{}",
            run.works,
            asked.display(),
            tehas_core::testing::docker_shows(&format!("{}/widget-7", run.works))
        );
        tehas_core::testing::write_exe(&docker, line).unwrap();
        let docker = docker.display().to_string();
        let works = PathBuf::from(&run.works);
        let mut gone = Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        let folder = |issue: u64| {
            let name = tehas_core::finish_folder::name(&format!("widget-{issue}"), gone.id());
            fs::create_dir_all(works.join(&name).join("repo")).unwrap();
            fs::write(works.join(&name).join("repo/big"), "x").unwrap();
            tehas_core::testing::deeper_than_open_files(&works.join(&name));
            let lock = works.join(&name).join(tehas_core::finish_folder::LOCK);
            fs::write(&lock, "").unwrap();
            (works.join(&name), File::open(lock).unwrap())
        };
        // The second is one whose run is gone and whose git still works.
        let ((killed, _), (used, lock)) = (folder(7), folder(8));
        lock.lock().unwrap();
        assert!(run.killed_finishes(&docker));
        assert!(killed.exists(), "a dry run removes nothing");
        assert!(!asked.exists(), "a dry run ends no container");
        run.dry = false;
        assert!(run.killed_finishes(&docker));
        assert!(!killed.exists());
        let name = tehas_core::finish_folder::container(7, gone.id());
        let said = fs::read_to_string(&asked).unwrap();
        // Whose it is, then its end, then whether it is gone.
        let (first, then) = said.split_once('\n').unwrap();
        assert!(first.starts_with("inspect ") && first.ends_with(&format!(" {name} 2")));
        let listed = "ps -a --format {{.Names}} 2\n";
        assert_eq!(then, format!("rm -f {name} 2\n{listed}"));
        assert!(used.join("repo/big").exists());
        assert!(works.join("widget-7/src/main.rs").exists());
        let log = fs::read_to_string(&run.logfile).unwrap();
        for word in ["would remove", "removed"] {
            let line = format!("{word} {}: the folder of a finish", killed.display());
            assert!(log.contains(&line), "{log}");
        }
        assert!(!log.contains("widget-8"), "{log}");
        lock.unlock().unwrap();
        assert!(run.killed_finishes(&docker));
        assert!(!used.exists());
    }

    #[test]
    fn the_last_upkeep_is_recorded_for_health_with_the_stores_word_when_it_failed() {
        let tmp = TestDir::new("clean-upkept");
        let root = tmp.join("root");
        let (mut run, _) = one_issue_tree(&root);
        let record = Home::new(&run.home).state(State::Upkeep);
        let said = || -> serde_json::Value {
            serde_json::from_str(&fs::read_to_string(&record).unwrap()).unwrap()
        };
        // A dry run made no backup, so it says nothing of the last upkeep.
        assert!(!run.upkeep());
        assert!(!record.exists());
        run.dry = false;
        // No store in this home.
        assert!(!run.upkeep());
        assert_eq!(said()["ok"], json!(false));
        assert_eq!(said()["word"], json!("absent"));
        fs::create_dir_all(run.home.join("libexec")).unwrap();
        tehas_core::testing::write_exe(store::program(&run.home), "#!/bin/sh\n").unwrap();
        fs::write(Home::new(&run.home).state(State::StoreDb), "").unwrap();
        let answers = run.home.join("answers");
        store::testing::plant(&run.home, &answers);
        let store = |line: &str| {
            let mut said = fs::read_to_string(&answers).unwrap_or_default();
            said.push_str(&format!("upkeep|{line}\n"));
            fs::write(&answers, said).unwrap();
        };
        store("1|store: busy: the lock is held");
        let before = time::now();
        assert!(!run.upkeep());
        let v = said();
        assert_eq!(v["ok"], json!(false));
        assert_eq!(v["word"], json!("busy"));
        assert_eq!(v["line"], json!("store: busy: the lock is held"));
        assert!(v["at"].as_i64().unwrap() >= before);
        store(r#"0|{"api":1,"ok":true,"verb":"upkeep","logs":[],"backup":null,"prune":null}"#);
        assert!(run.upkeep());
        let v = said();
        assert_eq!(v["ok"], json!(true));
        assert!(v.get("word").is_none());
    }

    #[test]
    fn a_dry_run_names_the_bytes_it_would_free_and_removes_nothing() {
        let tmp = TestDir::new("clean-dry");
        let root = tmp.join("root");
        let (mut run, known) = one_issue_tree(&root);
        let tree = root.join("work/widget-7");
        assert!(known.bytes > 0);
        // The closing line is the run's, so the dry figure is read after one.
        assert_eq!(
            run.main(30 * 1024, "30g", ""),
            1,
            "only the store's step failed"
        );
        let said = fs::read_to_string(&run.logfile).unwrap();
        // The bytes on the path it names, and in the closing word of the run.
        assert!(
            said.contains(&format!(
                "would remove {}/target: build output of #7, untouched for 24 hours, {known} bytes",
                tree.display()
            )),
            "{said}"
        );
        assert!(
            said.contains(&format!("would free {known} bytes")),
            "{said}"
        );
        assert!(!said.contains("freed 0 bytes"), "{said}");
        // The figure is not the whole of the run: docker's steps and the
        // store's upkeep are not known beforehand, and the line says so.
        assert!(
            said.contains(
                "which leaves out the build cache, the image tags and the store's upkeep"
            ),
            "{said}"
        );
        assert!(tree.join("target/console").exists(), "a dry run removed");
        // The same tree under a real run frees exactly its figure, measured
        // again: a directory's own size can change when it is written to.
        let (_, known) = one_issue_tree(&root);
        run.dry = false;
        run.freed = Size::ZERO;
        let docker = tmp.join(tehas_core::testing::DOCKER_BIN);
        tehas_core::testing::write_exe(&docker, "#!/bin/sh\n").unwrap();
        assert!(run.workspaces(&docker.display().to_string()));
        assert_eq!(
            run.freed,
            known,
            "{}",
            fs::read_to_string(&run.logfile).unwrap()
        );
        assert!(!tree.join("target").exists(), "a real run left it");
        assert!(tree.join("src/main.rs").exists());
    }

    #[test]
    fn a_cycles_scratch_is_made_empty_and_for_any_writer() {
        let tmp = TestDir::new("clean-scratch");
        let root = tmp.join("disk");
        let dir = root.display().to_string();
        let args = [dir.clone(), "widget-7".to_string()];
        let (docker, _held) = handed(&tmp);
        let made_by = |args: &[String]| scratch_by(&docker, tmp.path(), args);
        assert_eq!(made_by(&args), 78, "the disk is not there");
        fs::create_dir_all(root.join("widget-7/old")).unwrap();
        assert_eq!(made_by(&args), 0);
        let made = root.join("widget-7");
        assert!(!made.join("old").exists());
        let mode = fs::metadata(&made).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o1777);
        assert_eq!(made_by(&["scratch".to_string(), "w".to_string()]), 78);
    }

    /// A product's test can leave a directory its account owns but cannot
    /// enter or empty. It stops no later start.
    #[test]
    fn a_closed_directory_of_its_own_does_not_stop_the_scratch() {
        let tmp = TestDir::new("clean-scratch-closed");
        let root = tmp.join("disk");
        let made = root.join("widget-7");
        fs::create_dir_all(made.join("a/shut/inner")).unwrap();
        fs::write(made.join("a/shut/inner/f"), "x").unwrap();
        fs::create_dir_all(made.join("b/readonly/x")).unwrap();
        fs::set_permissions(made.join("a/shut/inner"), fs::Permissions::from_mode(0o000)).unwrap();
        fs::set_permissions(made.join("a/shut"), fs::Permissions::from_mode(0o000)).unwrap();
        fs::set_permissions(made.join("b/readonly"), fs::Permissions::from_mode(0o500)).unwrap();
        let args = [root.display().to_string(), "widget-7".to_string()];
        let (docker, _held) = handed(&tmp);
        assert_eq!(scratch_by(&docker, tmp.path(), &args), 0);
        assert!(!made.join("a").exists());
        assert!(!made.join("b").exists());
    }

    #[test]
    fn a_clone_keeps_its_build_output_till_the_disk_or_the_age_says_otherwise() {
        let root = TestDir::new("clean-clone");
        let home = root.join("home");
        let devs = home.join("dev");
        let clone = |name: &str, age: bool| {
            let target = devs.join(format!("{name}.state/target"));
            fs::create_dir_all(&target).unwrap();
            fs::write(target.join("console"), vec![b'x'; 2048]).unwrap();
            fs::create_dir_all(devs.join(format!("{name}.state/sessions"))).unwrap();
            if age {
                age_tree(&target, 72);
            }
            bytes_of(&target)
        };
        clone("alice", true);
        clone("bob", false);
        // What the run frees is read back of the tree before it goes: the
        // figure is bytes_of's own, not a count this case keeps by hand.
        let alice_bytes = bytes_of(&devs.join("alice.state/target"));
        let run = Run {
            dry: false,
            home: home.clone(),
            works: String::new(),
            base: "widget".to_string(),
            after: 24,
            build_after: 24,
            low: false,
            dirs: Vec::new(),
            sandbox: String::new(),
            pulled: String::new(),
            repo: root.join("repo"),
            logfile: root.join("clean.log"),
            tmp_disk: String::new(),
            freed: Size::ZERO,
            rc: 0,
        };
        let mut run = run;
        // No container of the host carries a session's name, so no case here
        // asks a docker.
        let none: Vec<String> = Vec::new();
        // Above the minimum nothing goes, of any age, and the size is logged.
        assert!(run.clone_targets_among(Some(&none), account::uid()));
        let said = fs::read_to_string(&run.logfile).unwrap();
        assert!(run.home.join("dev/alice.state/target").exists(), "{said}");
        assert!(
            said.contains(&format!(
                "kept the build output of clone alice: the disk is not low, {alice_bytes} bytes"
            )),
            "{said}"
        );
        assert_eq!(run.freed, 0, "{said}");
        // Under it, of an age, so it goes; young, so it stays; and the lines
        // name why. The bytes are what went, read back of the tree itself.
        run.low = true;
        run.build_after = 0;
        fs::remove_file(&run.logfile).unwrap();
        assert!(
            run.clone_targets_among(Some(&none), account::uid()),
            "{}",
            fs::read_to_string(&run.logfile).unwrap()
        );
        let said = fs::read_to_string(&run.logfile).unwrap();
        assert!(!run.home.join("dev/alice.state/target").exists(), "{said}");
        assert!(run.home.join("dev/alice.state/sessions").exists(), "{said}");
        assert!(run.home.join("dev/bob.state/target").exists(), "{said}");
        assert!(run.home.join("dev/bob.state/sessions").exists());
        assert!(said.contains("removed "), "{said}");
        let young = bytes_of(&devs.join("bob.state/target"));
        assert!(
            said.contains(&format!(
                "kept the build output of clone bob: its target was written within 24 hours, {young} bytes"
            )),
            "{said}"
        );
        assert_eq!(run.freed, alice_bytes, "{said}");
        // A target a hand or an earlier root mount left, and not of this run's
        // account, is nobody's build output to take: a link of that name is
        // left a link and what it points at is not walked.
        let aside = root.join("elsewhere");
        fs::create_dir_all(aside.join("target")).unwrap();
        fs::write(aside.join("target/lib"), vec![b'x'; 4096]).unwrap();
        age_tree(&aside, 72);
        std::os::unix::fs::symlink(&aside, devs.join("dave.state")).unwrap();
        let mut dry = Run {
            dry: true,
            freed: Size::ZERO,
            ..run
        };
        clone("carol", true);
        fs::remove_file(&dry.logfile).unwrap();
        assert!(dry.clone_targets_among(Some(&none), account::uid()));
        assert!(dry.home.join("dev/carol.state/target").exists());
        assert!(aside.join("target/lib").exists(), "a link was followed");
        let said = fs::read_to_string(&dry.logfile).unwrap();
        assert!(said.contains("would remove "), "{said}");
        assert!(!said.contains("dave"), "{said}: a link is no build output");
        // A dry run answers as the run would: the young build is not named.
        assert_eq!(
            dry.freed,
            bytes_of(&devs.join("carol.state/target")),
            "{said}"
        );
        // A docker that will not answer keeps every build.
        fs::remove_file(&dry.logfile).unwrap();
        dry.freed = Size::ZERO;
        assert!(dry.clone_targets_among(None, account::uid()));
        assert_eq!(dry.freed, 0);
    }

    #[test]
    fn a_walk_past_its_bound_says_its_count_is_short() {
        let t = TestDir::new("clean-walkbound");
        let tree = t.join("target");
        fs::create_dir_all(tree.join("a/b")).unwrap();
        for i in 0..6 {
            fs::write(tree.join(format!("a/b/f{i}")), vec![b'x'; 100]).unwrap();
        }
        let later = Instant::now() + Duration::from_secs(60);
        let whole = bytes_within(&tree, 100, later);
        assert!(whole.whole);
        assert!(whole.bytes >= 600);
        assert_eq!(whole.to_string(), whole.bytes.to_string());
        let cut = bytes_within(&tree, 4, later);
        assert!(!cut.whole);
        assert!(cut.bytes < whole.bytes);
        assert_eq!(cut.to_string(), format!("at least {}", cut.bytes));
        let late = bytes_within(&tree, 100, Instant::now());
        assert!(!late.whole);
        assert_eq!(late.bytes, 0);
        // A file is one name and is never cut short.
        let file = bytes_within(&tree.join("a/b/f0"), 0, Instant::now());
        assert_eq!(file, 100);
        // One short count makes the run's total short too.
        let mut freed = Size::ZERO;
        freed += whole;
        freed += cut;
        freed += 5;
        assert!(!freed.whole);
        assert_eq!(freed.bytes, whole.bytes + cut.bytes + 5);
        assert_eq!(freed.to_string(), format!("at least {}", freed.bytes));
    }

    #[test]
    fn a_run_without_its_uid_walks_into_no_clone_build_output() {
        // Step 7 asks who owns a state target before it counts or removes it.
        // A run whose `id` does not answer owns nothing, so an old build output
        // stays even with the disk low and no age kept.
        let root = TestDir::new("clean-clone-no-uid");
        let home = root.join("home");
        let target = home.join("dev/alice.state/target");
        fs::create_dir_all(target.join("console")).unwrap();
        fs::write(target.join("console/lib"), vec![b'x'; 4096]).unwrap();
        age_tree(&target, 72);
        let mut run = Run {
            dry: false,
            home,
            works: String::new(),
            base: "widget".to_string(),
            after: 24,
            build_after: 24,
            low: true,
            dirs: Vec::new(),
            sandbox: String::new(),
            pulled: String::new(),
            repo: root.join("repo"),
            logfile: root.join("clean.log"),
            tmp_disk: String::new(),
            freed: Size::ZERO,
            rc: 0,
        };
        let none: Vec<String> = Vec::new();
        assert!(run.clone_targets_among(Some(&none), None));
        assert!(target.join("console/lib").exists());
        assert_eq!(run.freed, 0);
    }

    #[test]
    fn an_open_session_holds_a_clones_build_output() {
        let root = TestDir::new("clean-clone-held");
        let home = root.join("home");
        for name in ["alice", "bob"] {
            let target = home.join("dev").join(format!("{name}.state/target"));
            fs::create_dir_all(&target).unwrap();
            fs::write(target.join("console"), vec![b'x'; 1024]).unwrap();
            age_tree(&target, 72);
        }
        // The rule of one clone, told by its lock alone: the container question
        // is docker's, and a docker that answers nothing is an open session.
        let run = Run {
            dry: false,
            home,
            works: String::new(),
            base: "widget".to_string(),
            after: 24,
            build_after: 24,
            low: false,
            dirs: Vec::new(),
            sandbox: String::new(),
            pulled: String::new(),
            repo: root.join("repo"),
            logfile: root.join("clean.log"),
            tmp_disk: String::new(),
            freed: Size::ZERO,
            rc: 0,
        };
        fs::create_dir_all(run.clone_lock("alice").unwrap().parent().unwrap()).unwrap();
        // No container of the host carries a session's name, and no lock stands:
        // the ordinary shape of a host whose sessions have all ended.
        let none: Vec<String> = Vec::new();
        assert_eq!(run.session_open("alice", Some(&none)), Some(false));
        fs::write(run.clone_lock("alice").unwrap(), "").unwrap();
        assert_eq!(run.session_open("alice", Some(&none)), Some(false));
        // The container of a session carries the clone's name, and answers with
        // or without the lock: it is the second of the two proofs, the one a
        // session whose lock went with its killed holder still gives.
        let session = vec!["tehas-work-7".to_string(), "tehas-dev-alice".to_string()];
        assert_eq!(run.session_open("alice", Some(&session)), Some(true));
        assert_eq!(run.session_open("carol", Some(&session)), Some(false));
        // A docker that answers nothing is not a host with no session.
        assert_eq!(run.session_open("alice", None), None);
        // A lock another process holds is a session: its target stays whatever
        // its age, and the line says why. The cleaner's step asks the lock
        // again at the instant of the removal, so this is the one rule that must
        // not read a held lock as free.
        let held = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(run.clone_lock("bob").unwrap())
            .unwrap();
        held.try_lock().unwrap();
        assert_eq!(run.session_open("bob", Some(&none)), Some(true));
        // A link, a directory and a lock no one can open are the same answer:
        // a lock is held by descriptor, so a name of its own proves nothing.
        let dir = run.clone_lock("carol").unwrap();
        fs::create_dir(&dir).unwrap();
        assert_eq!(run.session_open("carol", Some(&none)), Some(true));
        std::os::unix::fs::symlink(root.join("nope"), run.clone_lock("dave").unwrap()).unwrap();
        assert_eq!(run.session_open("dave", Some(&none)), Some(true));
        drop(held);
        // The removal's own hold: it makes a lock not there yet, and a session
        // finds it taken for as long as the hold lives.
        let eve = run.clone_lock("eve").unwrap();
        let hold = run.hold_clone("eve").unwrap();
        assert_eq!(tehas_core::lock::probe(&eve), tehas_core::lock::Probe::Held);
        assert!(run.hold_clone("eve").is_none());
        // Given back by its drop, which unlocks by name: a child another case
        // forks this instant shares the descriptor until it execs.
        drop(hold);
        assert_eq!(tehas_core::lock::probe(&eve), tehas_core::lock::Probe::Free);
        // A link is not taken, and a name of no plain word has no lock to hold.
        assert!(run.hold_clone("dave").is_none());
        assert!(run.hold_clone("a.b").is_none());
    }

    #[test]
    fn a_clones_build_output_may_be_gone_before_its_lock_but_not_another_shape() {
        let root = TestDir::new("clean-own-or-gone");
        let me = account::uid();
        let dir = root.join("target");
        assert!(own_or_gone(&dir, me));
        fs::create_dir(&dir).unwrap();
        assert!(own_or_gone(&dir, me));
        assert!(!own_or_gone(&dir, None));
        assert!(!own_or_gone(&dir, me.map(|u| u + 1)));
        let file = root.join("file");
        fs::write(&file, "").unwrap();
        assert!(!own_or_gone(&file, me));
        let link = root.join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(!own_or_gone(&link, me));
        let dangling = root.join("dangling");
        std::os::unix::fs::symlink(root.join("nothing"), &dangling).unwrap();
        assert!(!own_or_gone(&dangling, me));
    }

    #[test]
    fn a_session_makes_the_build_output_the_cleaner_took_during_its_wait() {
        let root = TestDir::new("clean-open-session-taken");
        let home = root.join("home");
        let target = home.join("dev/frank.state/target");
        let lock = Home::new(&home).dev_lock("frank");
        fs::create_dir_all(lock.parent().unwrap()).unwrap();
        // The cleaner's hold: a descriptor of its own, which the session's
        // try_lock meets as held though it is the same process.
        let cleaner = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&lock)
            .unwrap();
        cleaner.try_lock().unwrap();
        let shown = home.display().to_string();
        let session =
            std::thread::spawn(move || open_session(&shown, "frank", 30, &|| false).is_ok());
        let begun = Instant::now();
        while !target.is_dir() {
            assert!(begun.elapsed() < Duration::from_secs(30), "no target made");
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::remove_dir(&target).unwrap();
        cleaner.unlock().unwrap();
        assert!(session.join().unwrap());
        assert!(own_dir(&target, account::uid()));
    }

    #[test]
    fn a_session_refuses_a_link_left_at_the_build_output_during_its_wait() {
        let root = TestDir::new("clean-open-session-link");
        let home = root.join("home");
        let target = home.join("dev/frank.state/target");
        let lock = Home::new(&home).dev_lock("frank");
        fs::create_dir_all(lock.parent().unwrap()).unwrap();
        let cleaner = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&lock)
            .unwrap();
        cleaner.try_lock().unwrap();
        let shown = home.display().to_string();
        let session =
            std::thread::spawn(move || open_session(&shown, "frank", 30, &|| false).is_ok());
        let begun = Instant::now();
        while !target.is_dir() {
            assert!(begun.elapsed() < Duration::from_secs(30), "no target made");
            std::thread::sleep(Duration::from_millis(10));
        }
        // Most often the session is in its wait by now; a link that lands
        // before its first look is refused there, the same answer.
        fs::remove_dir(&target).unwrap();
        let elsewhere = root.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &target).unwrap();
        cleaner.unlock().unwrap();
        assert!(!session.join().unwrap());
        assert!(is_link(&target));
    }

    enum LockShape {
        None,
        File,
        Directory,
        Link,
        Dangling,
    }

    /// What the two lock rules of the run answer for one issue whose lock is
    /// <lock>: whether a cycle is taken as running, and whether the lock counts
    /// as free. The second is what a removal is tried under, so it is the rule
    /// that must not read a link, a directory or an unopenable lock as free.
    fn lock_rules(root: &Path, lock: LockShape) -> (bool, bool) {
        let _ = fs::remove_dir_all(root);
        let home = root.join("home");
        fs::create_dir_all(Home::new(&home).cycles_dir()).unwrap();
        let path = Home::new(&home).cycle_note(7, "lock");
        match lock {
            LockShape::None => {}
            LockShape::File => fs::write(&path, "").unwrap(),
            LockShape::Directory => fs::create_dir(&path).unwrap(),
            LockShape::Link => {
                let target = root.join("elsewhere.lock");
                fs::write(&target, "").unwrap();
                std::os::unix::fs::symlink(&target, &path).unwrap();
            }
            LockShape::Dangling => {
                std::os::unix::fs::symlink(root.join("nothing"), &path).unwrap();
            }
        }
        let run = Run {
            dry: false,
            home,
            works: String::new(),
            base: "tehas".to_string(),
            after: 24,
            build_after: 24,
            low: false,
            dirs: Vec::new(),
            sandbox: String::new(),
            pulled: String::new(),
            repo: root.join("repo"),
            logfile: root.join("clean.log"),
            tmp_disk: String::new(),
            freed: Size::ZERO,
            rc: 0,
        };
        (run.cycle_running("7"), run.lock_free("7"))
    }

    #[test]
    fn a_lock_that_is_a_link_is_not_free() {
        let tmp = TestDir::new("clean-link-lock");
        let root = tmp.join("root");
        // A lock is held by descriptor, so a link, a directory, or a lock no one
        // can open proves nothing about the file a cycle locked. Neither rule
        // may call such a lock free: the first keeps the issue's build output,
        // the second is the one a removal is tried under.
        for shape in [LockShape::Directory, LockShape::Link, LockShape::Dangling] {
            let (running, free) = lock_rules(&root, shape);
            assert!(running, "a lock that is no lock file read as no cycle");
            assert!(!free, "a lock that is no lock file read as free");
        }
        // A lock the probe took is free, and so is no lock at all: the second
        // is free of any lock. The run asks whether the lock is there before it
        // removes anything, since taking one that is not there would make it.
        let (running, free) = lock_rules(&root, LockShape::File);
        assert!(!running);
        assert!(free);
        let (running, free) = lock_rules(&root, LockShape::None);
        assert!(!running);
        assert!(free);
    }

    #[test]
    fn sizes_read_with_one_decimal() {
        assert_eq!(gib(1_610_612_736), "1.5 GiB");
        assert_eq!(gib(0), "0.0 GiB");
        assert_eq!(gib(31 * 1_073_741_824 - 1), "30.9 GiB");
    }

    #[test]
    fn the_first_line_or_the_default() {
        assert_eq!(first_line("", "none"), "none");
        assert_eq!(first_line("\n\n", "none"), "none");
        assert_eq!(first_line("a\nb\n", "none"), "a");
        assert_eq!(first_line("\nb", "none"), "");
    }

    #[test]
    fn docker_stamps_of_the_shapes_it_answers() {
        for t in [
            "2026-10-24T10:00:00Z",
            "2026-10-24T10:00:00.123456789Z",
            "2026-10-24T10:00:00+03:00",
            "2026-10-24T10:00:00-0300",
            "2026-10-24T10:00:00",
        ] {
            assert!(stamp_shaped(t), "{t}");
        }
        for t in [
            "",
            "yesterday",
            "2026-10-24 10:00:00Z",
            "2026-10-24T10:00:00.Z",
            "2026-10-24T10:00:00+3:00",
            "2026-10-24T10:00:00Zjunk",
            "2026-10-24T10:00:00+03:0:0",
        ] {
            assert!(!stamp_shaped(t), "{t}");
        }
    }

    #[test]
    fn an_image_loses_its_tag_and_keeps_a_registry_and_its_port() {
        for (image, repo) in [
            ("tehas/pi-rukas:uid1000", "tehas/pi-rukas"),
            ("tehas/pi-rukas", "tehas/pi-rukas"),
            ("pi-rukas:uid1000", "pi-rukas"),
            ("pi-rukas", "pi-rukas"),
            (
                "registry:5000/tehas/pi-rukas:uid1000",
                "registry:5000/tehas/pi-rukas",
            ),
            ("registry:5000/pi-rukas", "registry:5000/pi-rukas"),
        ] {
            assert_eq!(image_repo(image).as_deref(), Some(repo), "{image}");
        }
    }

    #[test]
    fn a_name_docker_cannot_list_is_refused() {
        for image in [
            "",
            "tehas/",
            "a:",
            ":tag",
            "a:b:c",
            "a b",
            "tehas/-x",
            "tehas/x:-y",
            "tehas/x@sha256:1",
        ] {
            assert_eq!(image_repo(image), None, "{image}");
        }
    }

    #[test]
    fn dated_tags_and_nothing_else() {
        assert!(dated("261009-1000 sha256:1"));
        assert!(dated("261009-1000-product sha256:1"));
        assert!(!dated("uid1000 sha256:1"));
        assert!(!dated("261009-1000-other sha256:1"));
        assert!(!dated("261009-1000"));
        assert!(!dated("release-v0.14.3 sha256:1"));
    }

    #[test]
    fn issue_names_under_the_work_dir() {
        assert_eq!(issue_of("widget-7", "widget").as_deref(), Some("7"));
        assert_eq!(
            issue_of("widget-7.before-retry", "widget").as_deref(),
            Some("7")
        );
        assert_eq!(issue_of("widget-07", "widget"), None);
        assert_eq!(issue_of("widget-7.state", "widget").as_deref(), Some("7"));
        assert_eq!(issue_of("widget-", "widget"), None);
        assert_eq!(issue_of("widget-12345678901", "widget"), None);
        assert_eq!(issue_of("other-7", "widget"), None);
    }

    #[test]
    fn the_two_names_of_a_sandbox_build_and_nothing_else() {
        // The names host/sandbox/build.sh stages, and the shape of its temporary:
        // six characters of mktemp's alphabet, as the build's sweep and .gitignore
        // both read it. A longer suffix, a shorter one, a name that only looks
        // like one, and a suffix of six bytes that is no mktemp name all stay.
        for n in [
            "sandbox-uid.Dockerfile",
            "sandbox-uid.Dockerfile.abcdef",
            "sandbox-uid.Dockerfile.A1b2C3",
        ] {
            assert!(staged_recipe_shaped(n), "{n}");
        }
        for n in [
            "sandbox-uid.Dockerfile.toolong",
            "sandbox-uid.Dockerfile.abcde",
            "sandbox-uid.Dockerfile.DIR",
            "sandbox-uid.Dockerfilex",
            "Dockerfile",
            "build.sh",
            "sandbox-uid.Dockerfile.",
            "sandbox-uid.Dockerfile.a-b_c",
            "sandbox-uid.Dockerfile.\u{e9}\u{e9}\u{e9}",
        ] {
            assert!(!staged_recipe_shaped(n), "{n}");
        }
    }

    #[test]
    fn the_repository_of_an_image_name() {
        assert_eq!(repo_of("ghcr.io/o/r:sha-aaaaaaaaaaaa"), "ghcr.io/o/r");
        assert_eq!(repo_of("ghcr.io/o/r@sha256:abc"), "ghcr.io/o/r");
        assert_eq!(repo_of("ghcr.io/o/r:tag@sha256:abc"), "ghcr.io/o/r");
    }

    #[test]
    fn ids_docker_answers() {
        assert!(is_id(&format!("sha256:{}", "a".repeat(64))));
        assert!(is_id(&"0".repeat(64)));
        assert!(!is_id("sha256:1"));
        assert!(!is_id(&"A".repeat(64)));
    }

    #[test]
    fn the_walk_takes_named_dirs_and_skips_links_and_other_dot_names() {
        let t = TestDir::new("clean-walk");
        for d in [
            "target/sub/target",
            ".git/target",
            "src",
            "node_modules",
            "a/.next/target",
            ".cache/target",
        ] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        std::os::unix::fs::symlink(t.join("src"), t.join("link-target")).unwrap();
        std::os::unix::fs::symlink(t.join("src"), t.join("a/target")).unwrap();
        let names = vec![
            "target".to_string(),
            "node_modules".to_string(),
            ".next".to_string(),
        ];
        let mut found: Vec<String> = like_output(&t, &names)
            .iter()
            .map(|p| p.strip_prefix(&t).unwrap().display().to_string())
            .collect();
        found.sort();
        let named = ["a/.next", "a/.next/target", "node_modules", "target"];
        assert_eq!(found, [&named[..], &["target/sub/target"]].concat());
        assert!(bytes_of(&t.join("target")).bytes > 0);
        assert!(remove(&t.join("target")));
        assert!(!t.join("target").exists());
        assert!(remove(&t.join("gone")));
    }
}
