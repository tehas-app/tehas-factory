//! `tehas plugin take <name> <commit>`: the code of a pinned plugin from
//! standard input in place of the network (host/docs/contract.md, "Amended
//! for 2.3"). The pack is a stranger's: it is counted first (`pack.rs`), then
//! indexed by git in a repository of its own beside the plugin's store, and
//! moved into the store only when it holds the pinned commit whole and
//! nothing else.

use super::exec::{Cmd, Done, Exec, Git, Host};
use super::pack::{self, Limits, Stop};
use super::prepare;
use crate::update::lock::Held;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tehas_core::exit;
use tehas_core::plugin::{self, fetch};

/// How long the whole command may take.
pub const TIME: Duration = Duration::from_secs(120);

/// How a pack that was not refused ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Took {
    Taken,
    /// The store held the commit whole: nothing was read.
    There,
}

/// A reader that ends with [`ErrorKind::TimedOut`] at `until`, also when
/// nobody writes.
pub struct Timed {
    pub from: File,
    pub until: Instant,
}

impl Read for Timed {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left).map_err(|_| ErrorKind::InvalidInput)?;
        let mut fds = [PollFd::new(&self.from, PollFlags::IN)];
        if left == Timespec::default() || poll(&mut fds, Some(&left))? == 0 {
            return Err(ErrorKind::TimedOut.into());
        }
        self.from.read(out)
    }
}

/// The repository a pack is judged in, gone with this value.
struct Stage(PathBuf);

impl Drop for Stage {
    fn drop(&mut self) {
        // What is left is cleared by the next take or update.
        let _gone = prepare::gone(&self.0);
    }
}

fn stage(home: &Path, name: &str) -> PathBuf {
    prepare::dir(home, name).join("take.git")
}

/// The name of a taken pack in the store. git gives no other pack such a
/// name, and its clean-up packs it into one of its own.
fn kept(commit: &str) -> String {
    format!("{OURS}{commit}")
}

const OURS: &str = "pack-take-";

/// What a killed take left of the plugin `name`, removed: the repository it
/// judged in, a pack in the store whose index had not followed, and its locks.
/// With it, a copy that a killed update or review was fetching anew.
pub fn clear(home: &Path, name: &str) -> io::Result<()> {
    unless_gone(prepare::gone(&stage(home, name)))?;
    let repo = prepare::dir(home, name).join("repo.git");
    unlock(&repo)?;
    let lock = |path: &Path| path.extension().is_some_and(|e| e == "lock");
    old(&repo.join("refs/tehas"), Duration::from_secs(60), lock)?;
    // A review can be fetching into the store: its file is young.
    let unfinished = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("tmp_") || name.starts_with(".tmp-")
    };
    let day = Duration::from_secs(24 * 60 * 60);
    old(&repo.join(PACKS), day, unfinished)?;
    let anew = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(prepare::ANEW)
    };
    old(&prepare::dir(home, name), day, anew)?;
    let listed = match fs::read_dir(repo.join(PACKS)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        listed => listed?,
    };
    for entry in listed {
        let path = entry?.path();
        let ours = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(OURS));
        let bare =
            path.extension().is_some_and(|e| e == "pack") && !path.with_extension("idx").exists();
        if ours && bare {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

const PACKS: &str = "objects/pack";

fn host(what: &str, e: &io::Error) -> Stop {
    Stop::Host(format!("{what}: {e}"))
}

/// git on `repo` under the memory limit and the time left.
fn bounded(x: &mut dyn Exec, until: Instant, repo: &Path, args: &[&str]) -> Result<Done, Stop> {
    let left = until.saturating_duration_since(Instant::now()).as_secs();
    if left == 0 {
        return Err(Stop::Late);
    }
    let done = x.run(&Cmd {
        git: Git::Local,
        ..Cmd::new(
            "timeout",
            fetch::bounded(left, &repo.display().to_string(), args),
        )
    });
    // A program that could not start the next one names itself first, in its
    // one line. What git says of a pack can be cut to begin so, but it ends
    // with a line of its own.
    let before = ["timeout: ", "env: ", "prlimit: "];
    let alone = done.words().lines().count() == 1;
    if (alone && before.iter().any(|p| done.words().starts_with(p)))
        || matches!(done.exit, Some(125..=127))
    {
        return Err(Stop::Host(format!(
            "git could not be run: {}",
            super::quoted_to(&done.err, SAID)
        )));
    }
    if done.exit == Some(124) {
        return Err(Stop::Late);
    }
    // timeout ends by the signal that ended git. Those of a program that
    // breaks off are the pack's doing: its memory limit ends git so. Any
    // other came from the host, and the pack was not judged.
    if let Some(by) = done.signal.filter(|s| !BROKE.contains(s)) {
        return Err(Stop::Host(format!("git was ended by signal {by}")));
    }
    match failed(&done) {
        Some(why) => Err(Stop::Host(why)),
        None => Ok(done),
    }
}

/// SIGABRT, SIGBUS and SIGSEGV.
const BROKE: [i32; 3] = [6, 7, 11];

/// The room for what git says: a name of an object alone takes 40.
const SAID: usize = 200;

/// What git says when the host failed it, with LC_ALL=C.
const HOSTS: [&str; 4] = [
    "No space left on device",
    "Disk quota exceeded",
    "Read-only file system",
    "Input/output error",
];

/// How the host failed git, where git says so. Only its last line is git's
/// own: one before it can hold words of the pack.
fn failed(done: &Done) -> Option<String> {
    let last = done.words().lines().last().filter(|_| !done.ok)?;
    HOSTS
        .iter()
        .find(|h| last.starts_with("fatal: ") && last.ends_with(*h))
        .map(|h| format!("git could not work: {h}"))
}

/// Why git does not take the pack: the first whole thing it says of what is
/// kept, without the name of the object. git ended by its memory limit was
/// ended by the pack.
fn judged(done: &Done) -> Stop {
    let own = |l: &'_ str| ["error: ", "fatal: "].iter().any(|p| l.starts_with(p));
    let mut lines = done.err.lines();
    let first = lines.clone().find(|l| own(l)).or_else(|| lines.next());
    let first = first.unwrap_or("it was ended");
    let said = ["error: ", "fatal: "]
        .iter()
        .find_map(|p| first.strip_prefix(p))
        .unwrap_or(first);
    let said = match said
        .strip_prefix("object ")
        .and_then(|s| s.split_once(": "))
    {
        Some((_, why)) => why,
        None => said,
    };
    Stop::Refused(format!(
        "git does not take the pack: {}",
        super::quoted_to(said, SAID)
    ))
}

/// How many objects of `commit` the repository holds. None: not all of them,
/// or not the commit.
fn whole(x: &mut dyn Exec, until: Instant, repo: &Path, commit: &str) -> Result<Option<u32>, Stop> {
    let named = format!("{commit}^{{commit}}");
    if !bounded(x, until, repo, &["cat-file", "-e", &named])?.ok {
        return Ok(None);
    }
    // Their names alone: only their number is asked for.
    let args = [
        "rev-list",
        "--objects",
        "--no-object-names",
        "--missing=print",
        "--max-count=1",
        commit,
    ];
    let listed = bounded(x, until, repo, &args)?;
    if !listed.ok || listed.out.contains(&b'?') {
        return Ok(None);
    }
    let lines = listed.out.iter().filter(|b| **b == b'\n').count();
    Ok(u32::try_from(lines).ok())
}

fn synced(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

/// The file of ours that becomes `shallow.lock`, so that one a killed take
/// left is told from one that git holds.
const SHALLOW: &str = "take-shallow";

fn unless_gone(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

/// `shallow.lock` where a take holds it, then the name that says so.
fn unlock(repo: &Path) -> io::Result<()> {
    let (ours, lock) = (repo.join(SHALLOW), repo.join("shallow.lock"));
    let file = |path: &Path| fs::symlink_metadata(path).map(|m| (m.dev(), m.ino()));
    match (file(&ours), file(&lock)) {
        (Ok(a), Ok(b)) if a == b => unless_gone(fs::remove_file(&lock))?,
        _ => {}
    }
    unless_gone(fs::remove_file(&ours))
}

/// What a kill left in `dir`, removed: each file or folder that `is` there
/// for a while, once it is older than `most`.
fn old(dir: &Path, most: Duration, is: impl Fn(&Path) -> bool) -> io::Result<()> {
    let listed = match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        listed => listed?,
    };
    for entry in listed {
        let path = entry?.path();
        if !is(&path) {
            continue;
        }
        let age = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            m => m?.modified()?.elapsed().unwrap_or_default(),
        };
        if age > most {
            unless_gone(prepare::gone(&path))?;
        }
    }
    Ok(())
}

/// The commit in the list of those whose parents the repository lacks. The
/// list is written as git does it, under `shallow.lock`: a review can fetch
/// into the store at the same time.
fn shallow(repo: &Path, commit: &str, until: Instant) -> Result<(), Stop> {
    let done = listed(repo, commit, until);
    // After the rename the lock is gone, and only our name is left.
    let cleared = unlock(repo).map_err(|e| host(LIST, &e));
    done.and(cleared)
}

const LIST: &str = "the store's shallow file could not be written";

fn listed(repo: &Path, commit: &str, until: Instant) -> Result<(), Stop> {
    let wrote = |e: io::Error| host(LIST, &e);
    let path = repo.join("shallow");
    let (ours, lock) = (repo.join(SHALLOW), repo.join("shallow.lock"));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&ours)
        .map_err(wrote)?;
    while let Err(e) = fs::hard_link(&ours, &lock) {
        if e.kind() != ErrorKind::AlreadyExists {
            return Err(wrote(e));
        }
        if Instant::now() >= until {
            return Err(Stop::Late);
        }
        sleep(Duration::from_millis(50));
    }
    let mut text = match fs::read_to_string(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        text => text.map_err(wrote)?,
    };
    if !text.lines().any(|l| l == commit) {
        text.push_str(commit);
        text.push('\n');
    }
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&lock, &path))
        .map_err(wrote)
}

/// The pack read from `from`, judged in `stage`. Ok: it is the commit whole
/// and nothing else, and it lies there with its index.
fn judge(
    x: &mut dyn Exec,
    (stage, commit): (&Path, &str),
    from: &mut dyn Read,
    limits: &Limits,
    until: Instant,
) -> Result<PathBuf, Stop> {
    prepare::init(x, &stage.display().to_string()).map_err(Stop::Host)?;
    let path = stage.join(PACKS).join("pack-take.pack");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| host("the pack could not be written", &e))?;
    let objects = pack::copy(from, &mut file, limits)?;
    file.sync_all()
        .map_err(|e| host("the pack could not be written", &e))?;
    shallow(stage, commit, until)?;
    let indexed = bounded(
        x,
        until,
        stage,
        &[
            "index-pack",
            "--strict",
            "--threads=1",
            &path.display().to_string(),
        ],
    )?;
    if !indexed.ok {
        return Err(judged(&indexed));
    }
    match whole(x, until, stage, commit)? {
        Some(n) if n == objects => Ok(path),
        Some(_) => Err(Stop::Refused(format!(
            "the pack holds more than the commit {commit}"
        ))),
        None => Err(Stop::Refused(format!(
            "the pack does not hold the commit {commit} whole"
        ))),
    }
}

/// The judged pack in the store, and the ref that keeps its commit.
fn move_in(
    x: &mut dyn Exec,
    (repo, commit): (&Path, &str),
    pack: &Path,
    until: Instant,
) -> Result<(), Stop> {
    let packs = repo.join(PACKS);
    let moved = |end: &str| {
        let from = pack.with_extension(end);
        synced(&from)
            .and_then(|()| fs::rename(&from, packs.join(format!("{}.{end}", kept(commit)))))
            .and_then(|()| synced(&packs))
            .map_err(|e| host("the pack could not be moved into the store", &e))
    };
    // The index last: git reads no pack without one, so a take that is cut
    // off before it holds nothing.
    moved("pack")?;
    shallow(repo, commit, until)?;
    moved("idx")?;
    if whole(x, until, repo, commit)?.is_none() {
        return Err(Stop::Host(format!(
            "the store does not show the commit {commit} after it was moved in"
        )));
    }
    keep(x, (repo, commit), until)
}

/// The commit of the plugin `name` from the pack `from`, into its store.
pub fn take(
    x: &mut dyn Exec,
    home: &Path,
    (name, commit): (&str, &str),
    from: &mut dyn Read,
    limits: &Limits,
    until: Instant,
) -> Result<Took, Stop> {
    let dir = prepare::dir(home, name);
    let repo = dir.join("repo.git");
    clear(home, name).map_err(|e| host("what an earlier take left could not be removed", &e))?;
    let mut damaged = false;
    if fs::symlink_metadata(&repo).is_err() {
        prepare::init(x, &repo.display().to_string()).map_err(Stop::Host)?;
    } else if whole(x, until, &repo, commit)?.is_some() {
        keep(x, (&repo, commit), until)?;
        return Ok(Took::There);
    } else {
        damaged = prepare::damaged(x, &repo.display().to_string());
    }
    let stage = Stage(stage(home, name));
    let pack = judge(x, (&stage.0, commit), from, limits, until)?;
    if damaged {
        keep(x, (&stage.0, commit), until)?;
        prepare::replace(&stage.0, &repo)
            .map_err(|e| host("the damaged store could not be replaced", &e))?;
        return Ok(Took::Taken);
    }
    move_in(x, (&repo, commit), &pack, until).inspect_err(|_| {
        // Nothing is kept of a take that did not end well. The index first,
        // so that what a failure leaves here counts for nothing.
        let _gone = fs::remove_file(repo.join(fetch::keep_ref(commit)));
        for end in ["idx", "pack"] {
            let path = repo.join(PACKS).join(format!("{}.{end}", kept(commit)));
            let _gone = fs::remove_file(path);
        }
    })?;
    Ok(Took::Taken)
}

/// The ref that keeps `commit` through the clean-up.
fn keep(x: &mut dyn Exec, (repo, commit): (&Path, &str), until: Instant) -> Result<(), Stop> {
    let args = ["update-ref", &fetch::keep_ref(commit), commit];
    let done = bounded(x, until, repo, &args)?;
    if !done.ok {
        let why = super::quoted_to(&done.err, SAID);
        return Err(Stop::Host(format!("the commit could not be kept: {why}")));
    }
    Ok(())
}

/// `tehas plugin take <name> <commit>`, the pack on standard input.
pub fn main(home: &Path, get: &dyn Fn(&str) -> String, name: &str, commit: &str) -> u8 {
    let until = Instant::now() + TIME;
    let end = |rc: u8, why: &str| {
        eprintln!("tehas plugin take: {name}: {why}");
        rc
    };
    if let Err(why) = pinned(get, name, commit) {
        return end(exit::SETTINGS, &why);
    }
    // Held from the start, not for the move alone: whoever has the lock clears
    // what a killed take left, which would be the work of one that still
    // reads, and the contract holds what lies on disk to one pack's limits.
    let _held = match Held::free(home) {
        Ok(Some(held)) => held,
        Ok(None) => {
            return end(
                exit::take::LATER,
                "an update, another take or a change of a plugin is running; nothing was read",
            )
        }
        Err(e) => return end(exit::FAILED, &format!("the update lock: {e}")),
    };
    let from = match io::stdin().as_fd().try_clone_to_owned() {
        Ok(fd) => File::from(fd),
        Err(e) => return end(exit::FAILED, &format!("standard input: {e}")),
    };
    let mut from = Timed { from, until };
    let at = (name, commit);
    match take(&mut Host, home, at, &mut from, &pack::LIMITS, until) {
        Ok(Took::Taken | Took::There) => exit::OK,
        Err(Stop::Refused(why)) => end(exit::NO, &why),
        Err(Stop::Host(why)) => end(exit::FAILED, &why),
        Err(Stop::Late) => end(
            exit::take::LATER,
            &format!("not done in {} seconds; nothing was kept", TIME.as_secs()),
        ),
    }
}

/// Whether the settings run the plugin `name` at `commit`. Err: what they
/// say instead.
fn pinned(get: &dyn Fn(&str) -> String, name: &str, commit: &str) -> Result<(), String> {
    let pinned = plugin::pinned_of(get, super::allowed(get))?;
    let Some(of) = pinned.iter().find(|p| p.entry.name == name) else {
        return Err("TEHAS_PLUGINS names no such plugin".to_string());
    };
    match &of.pin {
        Some(pin) if pin.commit == commit => Ok(()),
        Some(pin) => Err(format!(
            "the settings run it at {}, not at {commit}",
            pin.commit
        )),
        None => Err(of.not_granted()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use tehas_core::testdir::TestDir;

    const NAME: &str = "floorplan";

    fn plenty() -> Instant {
        Instant::now() + TIME
    }

    /// git on `repo`, its answer trimmed. It has to succeed.
    fn git(repo: &Path, args: &[&str]) -> String {
        let who = [
            "-c",
            "user.name=test-t",
            "-c",
            "user.email=t@example.invalid",
        ];
        let at = ["-C".to_string(), repo.display().to_string()];
        let all = who.iter().chain(args).map(|a| a.to_string());
        let done = Host.run(&Cmd::git(Git::Local, at.into_iter().chain(all).collect()));
        assert!(done.ok, "{args:?}: {}", done.err);
        done.text()
    }

    /// The pack of what `asks` names, one name a line, as `flags` say.
    fn packed(repo: &Path, asks: &str, flags: &str) -> Vec<u8> {
        let line =
            format!("printf '%s\\n' {asks} | git -C \"$1\" pack-objects -q --stdout {flags}");
        let out = Command::new("sh")
            .args(["-c", &line, "sh"])
            .arg(repo)
            .stderr(Stdio::inherit())
            .output()
            .unwrap();
        assert!(out.status.success());
        out.stdout
    }

    /// A plugin's repository of two commits, and the newer one packed as
    /// industry packs it.
    struct World {
        home: TestDir,
        src: PathBuf,
        old: String,
        commit: String,
        pack: Vec<u8>,
    }

    fn world(name: &str) -> World {
        let home = TestDir::new(name);
        let src = home.join("src");
        fs::create_dir_all(src.join("dist")).unwrap();
        git(&src, &["init", "--quiet"]);
        let long: String = (0..3000).map(|n| format!("line {n}\n")).collect();
        let mut commits = ["1", "2"].map(|n| {
            fs::write(src.join("long"), format!("{long}{n}")).unwrap();
            fs::write(src.join("dist/a.js"), "export {};\n").unwrap();
            git(&src, &["add", "."]);
            // A submodule, whose commit no pack holds.
            let sub = format!("160000,{},sub", "1".repeat(40));
            git(&src, &["update-index", "--add", "--cacheinfo", &sub]);
            git(&src, &["commit", "--quiet", "-m", n]);
            git(&src, &["rev-parse", "HEAD"])
        });
        let commit = std::mem::take(&mut commits[1]);
        let old = std::mem::take(&mut commits[0]);
        fs::write(src.join(".git/shallow"), format!("{commit}\n")).unwrap();
        let pack = packed(&src, &commit, "--revs");
        fs::remove_file(src.join(".git/shallow")).unwrap();
        World {
            home,
            src,
            old,
            commit,
            pack,
        }
    }

    impl World {
        fn store(&self) -> PathBuf {
            prepare::dir(&self.home, NAME).join("repo.git")
        }

        fn take_with(&self, pack: &[u8], limits: &Limits, until: Instant) -> Result<Took, Stop> {
            let at = (NAME, self.commit.as_str());
            take(&mut Host, &self.home, at, &mut &pack[..], limits, until)
        }

        fn take(&self, pack: &[u8]) -> Result<Took, Stop> {
            self.take_with(pack, &pack::LIMITS, plenty())
        }

        /// The store holds no object, no pack git does not see, and nothing
        /// of a take is beside it.
        fn nothing_kept(&self) {
            let all = ["cat-file", "--batch-all-objects", "--batch-check"];
            assert_eq!(git(&self.store(), &all), "");
            assert_eq!(fs::read_dir(self.store().join(PACKS)).unwrap().count(), 0);
            assert!(!stage(&self.home, NAME).exists());
        }

        fn pin(&self) -> plugin::Pin {
            plugin::Pin {
                name: NAME.into(),
                url: "https://h.example/x".into(),
                commit: self.commit.clone(),
            }
        }

        /// The objects of the commit alone, one space apart.
        fn own(&self) -> String {
            let args = [
                "rev-list",
                "--objects",
                "--no-object-names",
                "--max-count=1",
            ];
            git(&self.src, &[&args[..], &[&self.commit]].concat()).replace('\n', " ")
        }

        fn refused(&self, pack: &[u8], says: &str) {
            match self.take(pack) {
                Err(Stop::Refused(why)) => assert!(why.contains(says), "{why}"),
                other => panic!("{says}: {other:?}"),
            }
            self.nothing_kept();
        }
    }

    struct Unread;
    impl Read for Unread {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("the pack was read")
        }
    }

    #[test]
    fn a_whole_commit_is_taken_and_stays_through_the_clean_up() {
        let w = world("take-whole");
        assert_eq!(w.take(&w.pack), Ok(Took::Taken));
        assert!(!stage(&w.home, NAME).exists());
        let pin = w.pin();
        prepare::prune(&mut Host, &w.home, &pin, 60).unwrap();
        let file = format!("{}:dist/a.js", w.commit);
        assert_eq!(git(&w.store(), &["cat-file", "blob", &file]), "export {};");
        // The update's own look finds it, so nothing is asked of h.example.
        prepare::fetched(&mut Host, &w.home, &pin, &w.commit).unwrap();
        // And a second take reads nothing.
        let at = (NAME, w.commit.as_str());
        let again = take(&mut Host, &w.home, at, &mut Unread, &pack::LIMITS, plenty());
        assert_eq!(again, Ok(Took::There));
    }

    #[test]
    fn a_commit_that_lacks_a_file_in_the_store_is_taken_again() {
        let w = world("take-mend");
        let blob = git(&w.src, &["rev-parse", &format!("{}:dist/a.js", w.commit)]);
        let lacks = packed(&w.src, &w.own().replace(&blob, ""), "");
        prepare::init(&mut Host, &w.store().display().to_string()).unwrap();
        fs::write(w.store().join("shallow"), format!("{}\n", w.commit)).unwrap();
        let at = w.store().join("objects/pack/pack-lacks.pack");
        fs::write(&at, lacks).unwrap();
        git(&w.store(), &["index-pack", &at.display().to_string()]);
        assert_eq!(w.take(&w.pack), Ok(Took::Taken));
        assert_eq!(w.take(&w.pack), Ok(Took::There));
    }

    /// A damaged store is replaced by the pack that was taken, and by no
    /// other, and git does not work in the repository around the home.
    #[test]
    fn a_damaged_store_is_replaced_by_the_commit_that_is_taken() {
        let harms: [fn(&Path); 3] = [
            |store| fs::write(store.join("HEAD"), "").unwrap(),
            |store| fs::remove_file(store.join("HEAD")).unwrap(),
            |store| {
                fs::remove_dir_all(store).unwrap();
                fs::create_dir(store).unwrap();
            },
        ];
        for harm in harms {
            let w = world("take-damaged");
            git(&w.home, &["init", "--quiet"]);
            assert_eq!(w.take(&w.pack), Ok(Took::Taken));
            harm(&w.store());
            let outer = w.home.join(".git").display().to_string();
            assert_eq!(git(&w.store(), &["rev-parse", "--absolute-git-dir"]), outer);
            assert!(matches!(w.take(b""), Err(Stop::Refused(_))));
            assert_eq!(git(&w.store(), &["rev-parse", "--absolute-git-dir"]), outer);
            assert_eq!(w.take(&w.pack), Ok(Took::Taken));
            assert_eq!(w.take(&w.pack), Ok(Took::There));
            let keep = fetch::keep_ref(&w.commit);
            assert_eq!(git(&w.store(), &["rev-parse", &keep]), w.commit);
            assert_eq!(
                fs::read_dir(prepare::dir(&w.home, NAME)).unwrap().count(),
                1
            );
            let all = ["cat-file", "--batch-all-objects", "--batch-check"];
            assert_eq!(git(&w.home, &all), "");
            assert_eq!(git(&w.home, &["for-each-ref"]), "");
        }
    }

    #[test]
    fn each_pack_that_is_not_the_commit_is_refused_for_its_own_reason() {
        let w = world("take-refused");
        let own = w.own();
        let lacks = "did not receive expected object";
        // Whole, with nothing missing, and another commit: git takes it.
        let tree = git(&w.src, &["rev-parse", &format!("{}:dist", w.commit)]);
        let other = git(&w.src, &["commit-tree", "-m", "x", &tree]);
        let not_whole = format!("does not hold the commit {} whole", w.commit);
        w.refused(&packed(&w.src, &other, "--revs"), &not_whole);
        // One object that is not the commit's own, then its history.
        let more = packed(&w.src, &format!("{own} {other}"), "");
        w.refused(&more, "holds more than the commit");
        let history = packed(&w.src, &w.commit, "--revs");
        w.refused(&history, "holds more than the commit");
        // A file left out, and one of other content in its place.
        let blob = git(&w.src, &["rev-parse", &format!("{}:dist/a.js", w.commit)]);
        w.refused(&packed(&w.src, &own.replace(&blob, ""), ""), lacks);
        fs::write(w.src.join("changed"), "export { x };\n").unwrap();
        let changed = git(&w.src, &["hash-object", "-w", "changed"]);
        w.refused(&packed(&w.src, &own.replace(&blob, &changed), ""), lacks);
        // One changed byte, in the pack's own sum.
        let mut bad = w.pack.clone();
        *bad.last_mut().unwrap() ^= 1;
        w.refused(&bad, "git does not take the pack");
        w.refused(b"", "the pack ends before");
    }

    /// Noise is longer packed than not, and an empty file is one block that
    /// holds nothing: neither is padding.
    #[test]
    fn a_pack_git_writes_is_taken_at_every_compression() {
        let mut w = world("take-levels");
        let mut n = 1_u32;
        let noise: Vec<u8> = (0..1_200_000)
            .map(|_| {
                n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (n >> 24) as u8
            })
            .collect();
        for size in [0, 1, 60, 5000, noise.len()] {
            fs::write(w.src.join(format!("noise{size}")), &noise[..size]).unwrap();
        }
        git(&w.src, &["add", "."]);
        let tree = git(&w.src, &["write-tree"]);
        for level in [0, 1, 6, 9] {
            // A commit of its own each, or the store holds it already.
            let text = level.to_string();
            w.commit = git(&w.src, &["commit-tree", "-m", &text, &tree]);
            let flags = format!("--revs --no-reuse-object --compression={level}");
            let pack = packed(&w.src, &w.commit, &flags);
            assert_eq!(w.take(&pack), Ok(Took::Taken), "{level}");
        }
    }

    /// The commit is the attacker's here: a word of it neither reaches the
    /// line as it is nor passes for the host's failure.
    #[test]
    fn a_text_of_the_pack_is_shown_escaped_and_decides_no_status() {
        let mut w = world("take-words");
        let trick =
            "[submodule \"x\"]\n\tpath = sub\n\turl = \"-\u{1b}[31m\u{9b}31mNo space left on device\"\n";
        fs::write(w.src.join(".gitmodules"), trick).unwrap();
        git(&w.src, &["add", ".gitmodules"]);
        let tree = git(&w.src, &["write-tree"]);
        w.commit = git(&w.src, &["commit-tree", "-m", "x", &tree]);
        let pack = packed(&w.src, &w.commit, "--revs");
        w.refused(&pack, "disallowed submodule url");
        // git itself shows the first control character as a question mark, and
        // the second as it is.
        w.refused(&pack, "?[31m\\u{9b}31mNo space");
    }

    /// git names each line of a file it refuses, a hundred bytes for six.
    #[test]
    fn a_pack_that_makes_git_say_much_is_refused_with_one_reason() {
        let mut w = world("take-much");
        let lines = format!("[submodule \"a\"]\n{}", "url=-\n".repeat(170_000));
        fs::write(w.src.join(".gitmodules"), lines).unwrap();
        git(&w.src, &["add", ".gitmodules"]);
        let tree = git(&w.src, &["write-tree"]);
        w.commit = git(&w.src, &["commit-tree", "-m", "x", &tree]);
        let pack = packed(&w.src, &w.commit, "--revs");
        w.refused(
            &pack,
            "git does not take the pack: \"gitmodulesUrl: disallowed submodule url: -\"",
        );
    }

    #[test]
    fn a_delta_whose_base_only_the_store_has_is_refused() {
        let w = world("take-thin");
        // The store holds the older commit whole, the base among it.
        fs::write(w.src.join(".git/shallow"), format!("{}\n", w.old)).unwrap();
        let old = packed(&w.src, &w.old, "--revs");
        fs::remove_file(w.src.join(".git/shallow")).unwrap();
        let at = (NAME, w.old.as_str());
        let took = take(
            &mut Host,
            &w.home,
            at,
            &mut &old[..],
            &pack::LIMITS,
            plenty(),
        );
        assert_eq!(took, Ok(Took::Taken));
        let thin = packed(&w.src, &format!("{} ^{}", w.commit, w.old), "--revs --thin");
        match w.take(&thin) {
            Err(Stop::Refused(why)) => assert!(why.contains("unresolved delta"), "{why}"),
            other => panic!("{other:?}"),
        }
        let asked = Host.run(&Cmd::git(
            Git::Local,
            fetch::git(
                &w.store().display().to_string(),
                &["cat-file", "-e", &w.commit],
            ),
        ));
        assert!(!asked.ok, "the refused commit is in the store");
    }

    /// The host's failures and the clock are not the pack's, whatever git's
    /// exit status; its memory limit is, and so is a git that broke off by
    /// itself.
    #[test]
    fn why_git_ended_decides_the_status() {
        struct Ends(Option<i32>, Option<i32>, &'static str);
        impl Exec for Ends {
            fn run(&mut self, _: &Cmd) -> Done {
                Done {
                    exit: self.0,
                    signal: self.1,
                    err: self.2.into(),
                    ..Done::default()
                }
            }
        }
        let ends = |mut e: Ends| bounded(&mut e, plenty(), Path::new("/x"), &["gc"]);
        let run = |exit, err| ends(Ends(exit, None, err));
        // The host's own: killed for its memory, and a service that stops.
        for by in [9, 15] {
            let got = ends(Ends(None, Some(by), ""));
            assert!(matches!(got, Err(Stop::Host(_))), "{by}: {got:?}");
        }
        for by in BROKE {
            let done = ends(Ends(None, Some(by), "")).unwrap();
            assert!(matches!(judged(&done), Stop::Refused(_)), "{by}");
        }
        assert_eq!(run(Some(124), "").err(), Some(Stop::Late));
        for (exit, err) in [
            (Some(127), "env: 'prlimit': No such file or directory"),
            (
                Some(1),
                "prlimit: failed to set the AS resource limit: Operation not permitted",
            ),
            (None, "timeout: No such file or directory (os error 2)"),
            (Some(128), "x\nfatal: write error: No space left on device"),
        ] {
            let got = run(exit, err);
            assert!(matches!(got, Err(Stop::Host(_))), "{err}: {got:?}");
        }
        for (exit, err) in [
            (
                Some(128),
                "fatal: Out of memory, malloc failed (tried to allocate 9 bytes)",
            ),
            (
                Some(128),
                "error: No space left on device\nfatal: fsck error in pack objects",
            ),
            (
                Some(128),
                "env: env: en\nfatal: fsck error in packed object",
            ),
        ] {
            let done = run(exit, err).unwrap();
            assert!(matches!(judged(&done), Stop::Refused(_)), "{err}");
        }
        // The host's fault is seen where the mask hides something in the words.
        let hidden = crate::plugin::exec::fake::hides(
            "error: robot@host.example\nfatal: write error: No space left on device",
        );
        assert!(failed(&hidden).is_some_and(|why| why.contains("No space left")));
        // So is a program that did not start.
        struct Hides;
        impl Exec for Hides {
            fn run(&mut self, _: &Cmd) -> Done {
                crate::plugin::exec::fake::hides("timeout: failed to run robot@host.example")
            }
        }
        let until = Instant::now() + std::time::Duration::from_secs(60);
        let got = bounded(&mut Hides, until, Path::new("/nonexistent"), &["gc"]);
        assert!(
            matches!(got, Err(Stop::Host(_))),
            "a program that did not start is taken for an answer: {got:?}"
        );
        let long = format!("error: object {}: badTree: why\nfatal: x", "a".repeat(40));
        let done = Done {
            err: long,
            ..Done::default()
        };
        let why = "git does not take the pack: \"badTree: why\"";
        assert_eq!(judged(&done), Stop::Refused(why.into()));
    }

    #[test]
    fn the_end_of_the_time_keeps_nothing_and_a_writer_that_waits_is_not_waited_for() {
        let w = world("take-late");
        assert_eq!(
            w.take_with(&w.pack, &pack::LIMITS, Instant::now()),
            Err(Stop::Late)
        );
        let (from, writer) = io::pipe().unwrap();
        let until = Instant::now() + Duration::from_millis(1500);
        let mut from = Timed {
            from: File::from(std::os::fd::OwnedFd::from(from)),
            until,
        };
        let at = (NAME, w.commit.as_str());
        let got = take(&mut Host, &w.home, at, &mut from, &pack::LIMITS, until);
        assert_eq!(got, Err(Stop::Late));
        assert!(Instant::now() < until + Duration::from_secs(20));
        drop(writer);
        w.nothing_kept();
    }

    /// Killed between the unpacking and the end, at each step. What a kill
    /// leaves is laid out here, as a test cannot kill itself.
    #[test]
    fn a_take_that_was_killed_holds_nothing_and_the_next_begins_anew() {
        let w = world("take-killed");
        let staged = stage(&w.home, NAME);
        let left = |also: bool| {
            prepare::init(&mut Host, &staged.display().to_string()).unwrap();
            fs::write(staged.join(PACKS).join("pack-take.pack"), &w.pack).unwrap();
            prepare::init(&mut Host, &w.store().display().to_string()).unwrap();
            if also {
                let half = format!("{}.pack", kept(&w.commit));
                fs::write(w.store().join(PACKS).join(half), &w.pack).unwrap();
            }
            assert_eq!(whole(&mut Host, plenty(), &w.store(), &w.commit), Ok(None));
        };
        for also in [false, true] {
            left(also);
            // An update clears it, for the case that no take comes.
            prepare::prune(&mut Host, &w.home, &w.pin(), 60).unwrap();
            w.nothing_kept();
        }
        left(true);
        assert_eq!(w.take(&w.pack), Ok(Took::Taken));
        assert!(!staged.exists());
        // Cut off before its ref: the update that finds the commit keeps it
        // through its own clean-up.
        fs::remove_file(w.store().join(fetch::keep_ref(&w.commit))).unwrap();
        prepare::fetched(&mut Host, &w.home, &w.pin(), &w.commit).unwrap();
        prepare::prune(&mut Host, &w.home, &w.pin(), 60).unwrap();
        let there = whole(&mut Host, plenty(), &w.store(), &w.commit);
        assert!(matches!(there, Ok(Some(_))), "{there:?}");
    }

    /// A failure after the pack was moved in takes it out again.
    #[test]
    fn a_take_that_fails_at_its_last_step_keeps_nothing() {
        struct Fails(&'static str, Option<i32>, u32);
        impl Exec for Fails {
            fn run(&mut self, cmd: &Cmd) -> Done {
                if cmd.line().contains(self.0) {
                    self.2 = self.2.saturating_sub(1);
                    if self.2 == 0 {
                        return Done {
                            exit: self.1,
                            ..Done::default()
                        };
                    }
                }
                Host.run(cmd)
            }
        }
        let w = world("take-last");
        let at = (NAME, w.commit.as_str());
        // The ref, then the last look, which is the second one.
        for (step, nth) in [("update-ref", 1), ("rev-list", 2)] {
            let mut x = Fails(step, Some(124), nth);
            let got = take(
                &mut x,
                &w.home,
                at,
                &mut &w.pack[..],
                &pack::LIMITS,
                plenty(),
            );
            assert_eq!(got, Err(Stop::Late), "{step}");
            w.nothing_kept();
        }
        let mut x = Fails("update-ref", Some(1), 1);
        let got = take(
            &mut x,
            &w.home,
            at,
            &mut &w.pack[..],
            &pack::LIMITS,
            plenty(),
        );
        assert!(matches!(got, Err(Stop::Host(_))), "{got:?}");
        w.nothing_kept();
    }

    /// A review that fetches holds the list while it does: neither loses a
    /// line, and a lock that a killed take left is told from one of git's.
    #[test]
    fn the_list_of_commits_without_parents_is_written_under_gits_own_lock() {
        let d = TestDir::new("take-shallow");
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let lock = d.join("shallow.lock");
        fs::write(&lock, format!("{a}\n")).unwrap();
        assert_eq!(shallow(&d, &b, Instant::now()), Err(Stop::Late));
        std::thread::scope(|s| {
            let ours = s.spawn(|| shallow(&d, &b, plenty()));
            fs::rename(&lock, d.join("shallow")).unwrap();
            assert_eq!(ours.join().unwrap(), Ok(()));
        });
        assert_eq!(shallow(&d, &a, plenty()), Ok(()));
        let text = fs::read_to_string(d.join("shallow")).unwrap();
        assert_eq!(text, format!("{a}\n{b}\n"));
        assert!(!lock.exists());
        assert!(!d.join(SHALLOW).exists());
    }

    #[test]
    fn a_lock_on_the_ref_stops_nobody_who_needs_no_write_and_an_old_one_is_cleared() {
        let w = world("take-ref-lock");
        assert_eq!(w.take(&w.pack), Ok(Took::Taken));
        let at = w.store().join(fetch::keep_ref(&w.commit));
        let lock = at.with_extension("lock");
        let held = File::create(&lock).unwrap();
        prepare::fetched(&mut Host, &w.home, &w.pin(), &w.commit).unwrap();
        // With no ref to find, the lock is in the way until it is old.
        fs::remove_file(&at).unwrap();
        clear(&w.home, NAME).unwrap();
        assert!(matches!(w.take(&w.pack), Err(Stop::Host(_))));
        let old = std::time::SystemTime::now() - Duration::from_secs(120);
        held.set_modified(old).unwrap();
        assert_eq!(w.take(&w.pack), Ok(Took::There));
        assert!(at.exists() && !lock.exists());
    }

    /// A clean-up ended while it wrote leaves half a pack, and one killed hard
    /// its note that it runs. The commit is read beside them, and the next
    /// clean-up runs through. git takes such a pack away only at the end of a
    /// clean-up, so one that never ends leaves them: they go after a day.
    #[test]
    fn what_a_killed_clean_up_left_goes_after_a_day_and_stops_no_other() {
        let w = world("take-gc-left");
        assert_eq!(w.take(&w.pack), Ok(Took::Taken));
        let store = w.store();
        let old = std::time::SystemTime::now() - Duration::from_secs(25 * 60 * 60);
        let left = |name: &str, is_old: bool| {
            let path = store.join(PACKS).join(name);
            fs::write(&path, &w.pack[..w.pack.len() / 2]).unwrap();
            if is_old {
                File::open(&path).unwrap().set_modified(old).unwrap();
            }
            path
        };
        let of_old = [
            left("tmp_pack_aB3xYz", true),
            left(".tmp-4711-pack-aB3xYz.pack", true),
        ];
        let young = left("tmp_pack_cD4wVu", false);
        // A copy that a killed update was fetching anew, and one that runs.
        let anew = ["anew-1.git", "anew-2.git"].map(|n| prepare::dir(&w.home, NAME).join(n));
        anew.iter().for_each(|d| fs::create_dir(d).unwrap());
        File::open(&anew[0]).unwrap().set_modified(old).unwrap();
        // The note of a clean-up that runs, of a program that is gone.
        let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap();
        let note = store.join("gc.pid");
        fs::write(&note, format!("999999999 {host}")).unwrap();
        let reads = || {
            prepare::fetched(&mut Host, &w.home, &w.pin(), &w.commit).unwrap();
            // It was listed and looked through: it is one with no manifest.
            let why = format!("the commit {} has no tehas-plugin.json", w.commit);
            let read = prepare::read(&mut Host, &w.home, NAME, &w.commit);
            assert_eq!(read.unwrap_err().to_string(), why);
            let file = format!("{}:dist/a.js", w.commit);
            assert_eq!(git(&store, &["cat-file", "blob", &file]), "export {};");
        };
        reads();
        clear(&w.home, NAME).unwrap();
        assert!(!of_old.iter().any(|p| p.exists()), "{of_old:?}");
        assert!(young.exists() && note.exists());
        assert!(!anew[0].exists() && anew[1].exists());
        prepare::prune(&mut Host, &w.home, &w.pin(), 60).unwrap();
        assert!(!young.exists() && !note.exists());
        let packs = fs::read_dir(store.join(PACKS)).unwrap().flatten();
        let packs = packs.filter(|e| e.path().extension().is_some_and(|e| e == "pack"));
        assert_eq!(packs.count(), 1);
        reads();
    }

    #[test]
    fn a_lock_a_killed_take_left_is_cleared_and_one_of_git_is_not() {
        let w = world("take-lock");
        prepare::init(&mut Host, &w.store().display().to_string()).unwrap();
        let (ours, lock) = (w.store().join(SHALLOW), w.store().join("shallow.lock"));
        // Killed with the lock held.
        fs::write(&ours, "").unwrap();
        fs::hard_link(&ours, &lock).unwrap();
        prepare::prune(&mut Host, &w.home, &w.pin(), 60).unwrap();
        assert!(!lock.exists() && !ours.exists());
        // Killed before it had the lock, and git holds it.
        fs::write(&ours, "").unwrap();
        fs::write(&lock, "").unwrap();
        clear(&w.home, NAME).unwrap();
        assert!(lock.exists() && !ours.exists());
        fs::remove_file(&lock).unwrap();
        assert_eq!(w.take(&w.pack), Ok(Took::Taken));
        // Killed after the lock became the list: the list stays.
        let list = w.store().join("shallow");
        fs::hard_link(&list, &ours).unwrap();
        clear(&w.home, NAME).unwrap();
        assert!(!ours.exists());
        assert_eq!(
            fs::read_to_string(&list).unwrap(),
            format!("{}\n", w.commit)
        );
    }

    /// The promise and the memory limit hold together: files of the largest
    /// size, as many as may be unpacked, and small ones up to the most
    /// objects, are taken under the limit git runs with.
    #[test]
    fn the_largest_pack_the_limits_allow_is_taken() {
        const LARGE: u32 = 7;
        let l = pack::LIMITS;
        let w = world("take-largest");
        let big = w.home.join("big");
        fs::create_dir_all(&big).unwrap();
        git(&big, &["init", "--quiet"]);
        let mut import = Command::new("sh")
            .args([
                "-c",
                "exec git -C \"$1\" fast-import --quiet --depth=50",
                "sh",
            ])
            .arg(&big)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut to = io::BufWriter::new(import.stdin.take().unwrap());
        to.write_all(b"commit refs/heads/x\ncommitter t <t@example.invalid> 1 +0000\ndata 1\nx\n")
            .unwrap();
        // Noise, so that the pack is near its own limit too.
        let mut bytes = vec![0; l.object as usize];
        let mut n = 1_u32;
        for b in bytes.iter_mut().take(8 << 20) {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *b = (n >> 24) as u8;
        }
        for i in 0..LARGE {
            bytes[0] = i as u8;
            writeln!(to, "M 100644 inline large{i}\ndata {}", bytes.len()).unwrap();
            to.write_all(&bytes).unwrap();
        }
        // The commit and its one folder are objects too.
        for i in 0..l.objects - LARGE - 2 {
            let text = i.to_string();
            writeln!(to, "M 100644 inline s{i}\ndata {}\n{text}", text.len()).unwrap();
        }
        to.write_all(b"done\n").unwrap();
        drop(to);
        assert!(import.wait().unwrap().success());
        let commit = git(&big, &["rev-parse", "refs/heads/x"]);
        let pack = packed(&big, &commit, "--revs --window=0");
        assert_eq!(pack[8..12], l.objects.to_be_bytes());
        // Its time is not what is asked here.
        let until = Instant::now() + 10 * TIME;
        let at = (NAME, commit.as_str());
        let got = take(&mut Host, &w.home, at, &mut &pack[..], &l, until);
        assert_eq!(got, Ok(Took::Taken));
    }

    #[test]
    fn only_the_commit_the_settings_run_is_taken() {
        let c = "a".repeat(40);
        let set = |at: &str| {
            let line = format!("{NAME}=https://h.example/x@{at}");
            let grants = format!("{c} product");
            move |name: &str| match name {
                "TEHAS_PLUGINS" => line.clone(),
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN" => grants.clone(),
                _ => String::new(),
            }
        };
        assert_eq!(pinned(&set(&c), NAME, &c), Ok(()));
        // A version's commit is the one of its grants line.
        assert_eq!(pinned(&set("v1.2.0"), NAME, &c), Ok(()));
        let other = "b".repeat(40);
        let why = pinned(&set(&c), NAME, &other).unwrap_err();
        assert!(why.starts_with("the settings run it at aaaa"), "{why}");
        let why = pinned(&set(&c), "guard", &c).unwrap_err();
        assert_eq!(why, "TEHAS_PLUGINS names no such plugin");
    }
}
