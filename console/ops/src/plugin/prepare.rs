//! A plugin's commit fetched and read
//! (docs/specs/2026-11-21-plugins-security.md, "The build" and "Granting"):
//! the commit into `~/tehas/plugins/<name>/repo.git`, and the manifest, the
//! skill files and `dist/` read from it and held to their rules. `review`
//! reads; `update` keeps what it came to in `state.json`.

use super::exec::{Cmd, Done, Exec, Git, Over, Within};
use super::versions::{Settled, TIMED_OUT};
use rustix::fs::{renameat_with, RenameFlags, CWD};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tehas_core::file::{write_atomic, Temp};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::fetch::{self, MANIFEST};
use tehas_core::plugin::manifest::{self, Manifest};
use tehas_core::plugin::needs::Need;
use tehas_core::plugin::state::{State, Word};
use tehas_core::plugin::{apart, compare, dist, requires, skill, version_pin, Grants, Pin};
use tehas_core::text::unseen_in;

pub(super) use tehas_core::sum::sha256_hex as sha256;

/// `~/tehas/plugins`.
pub fn root(home: &Path) -> PathBuf {
    home.join("plugins")
}

/// The directory of one plugin.
pub fn dir(home: &Path, name: &str) -> PathBuf {
    root(home).join(name)
}

fn repo(home: &Path, name: &str) -> String {
    dir(home, name).join("repo.git").display().to_string()
}

const STATE: &str = "state.json";

/// What `state.json` of a plugin holds. None: no file, or none this writes.
pub fn read_state(home: &Path, name: &str) -> Option<State> {
    let text = fs::read_to_string(dir(home, name).join(STATE)).ok()?;
    State::read(&text)
}

/// `state.json` written whole, by rename.
pub fn write_state(home: &Path, name: &str, s: &State) -> std::io::Result<()> {
    let d = dir(home, name);
    fs::create_dir_all(&d)?;
    let text = format!("{}\n", s.json());
    write_atomic(&d.join(STATE), text.as_bytes(), 0o644, &Temp::Unique)
}

const ENABLEMENT: &str = "enablement.json";

/// What `enablement.json` of a plugin holds. None: no file, or none this
/// writes. The gate holds a plugin it cannot read, so a dropped file is not
/// taken for served.
pub fn read_enablement(home: &Path, name: &str) -> Option<Enablement> {
    let text = fs::read_to_string(dir(home, name).join(ENABLEMENT)).ok()?;
    Enablement::read(&text)
}

/// `enablement.json` written whole, by rename.
pub fn write_enablement(home: &Path, name: &str, e: &Enablement) -> std::io::Result<()> {
    let d = dir(home, name);
    fs::create_dir_all(&d)?;
    let text = format!("{}\n", e.json());
    write_atomic(&d.join(ENABLEMENT), text.as_bytes(), 0o644, &Temp::Unique)
}

fn git_local(repo: &str, args: &[&str]) -> Cmd {
    let args = [&fetch::CACHE[..], args].concat();
    Cmd::git(Git::Local, fetch::git(repo, &args))
}

/// The ref that keeps `commit` through the clean-up.
fn keep(x: &mut dyn Exec, repo: &str, commit: &str) -> Result<(), String> {
    let kept = x.run(&git_local(
        repo,
        &["update-ref", &fetch::keep_ref(commit), commit],
    ));
    if !kept.ok {
        let why = super::quoted(&kept.err);
        return Err(format!("the commit {commit} could not be kept: {why}"));
    }
    Ok(())
}

/// An empty repository at `repo`.
pub fn init(x: &mut dyn Exec, repo: &str) -> Result<(), String> {
    fs::create_dir_all(repo).map_err(|e| format!("cannot make {repo}: {e}"))?;
    let args = ["init", "--quiet", "--bare", repo].map(str::to_string);
    let init = x.run(&Cmd::git(Git::Local, args.to_vec()));
    if !init.ok {
        return Err(format!("git init of {repo} failed: {}", init.err));
    }
    Ok(())
}

/// Whether the repository at `repo` does not open.
pub(super) fn damaged(x: &mut dyn Exec, repo: &str) -> bool {
    x.run(&git_local(repo, &["rev-parse", "--git-dir"])).exit == Some(128)
}

/// `made` in the place of the damaged copy `repo`, and that one in its, in
/// one step: `repo` is never missing, which would read as never fetched.
pub(super) fn replace(made: &Path, repo: &Path) -> std::io::Result<()> {
    Ok(renameat_with(CWD, made, CWD, repo, RenameFlags::EXCHANGE)?)
}

/// What the folder of a copy that is fetched anew is called by.
pub(super) const ANEW: &str = "anew-";

/// That folder, gone with this value.
struct Anew(PathBuf);

impl Drop for Anew {
    fn drop(&mut self) {
        // What is left is cleared by a later update.
        let _gone = gone(&self.0);
    }
}

/// The damaged copy `repo` fetched anew at the pin. It stays until the new
/// one holds the pin's commit: an empty one would read as never fetched, and
/// cycle starts that the plugin holds would pass.
fn anew(x: &mut dyn Exec, repo: &str, pin: &Pin, time: Time) -> Result<(), Unread> {
    let side = format!("{ANEW}{}.git", std::process::id());
    let side = Anew(Path::new(repo).with_file_name(side));
    let at = side.0.display().to_string();
    init(x, &at).map_err(Unread::Damaged)?;
    brought(x, &at, pin, &pin.commit, time).map_err(|why| match why {
        Unread::No(why) => Unread::Damaged(why),
        late => late,
    })?;
    // A review may have replaced it in the meantime.
    if damaged(x, repo) {
        replace(&side.0, Path::new(repo))
            .map_err(|e| Unread::Damaged(format!("it could not be replaced: {e}")))?;
    }
    Ok(())
}

/// The commit in `repo.git`, fetched when it is not there yet. Err: why not.
pub fn fetched(x: &mut dyn Exec, home: &Path, pin: &Pin, commit: &str) -> Result<(), String> {
    fetched_in(x, home, pin, commit, Time::of_one()).map_err(String::from)
}

/// [`fetched`] in what is left of the time of an update.
pub fn fetched_in(
    x: &mut dyn Exec,
    home: &Path,
    pin: &Pin,
    commit: &str,
    time: Time,
) -> Result<(), Unread> {
    let repo = repo(home, &pin.name);
    let mut there = false;
    if fs::symlink_metadata(&repo).is_err() {
        init(x, &repo).map_err(Unread::No)?;
    } else {
        there = has(x, &repo, commit);
        if !there && damaged(x, &repo) {
            anew(x, &repo, pin, time)?;
            there = has(x, &repo, commit);
        }
    }
    if there {
        // A take that was cut off can have left it without its ref, and the
        // clean-up drops what no ref names. One that has it needs no write.
        let named = x.run(&git_local(
            &repo,
            &["rev-parse", "--verify", "--quiet", &fetch::keep_ref(commit)],
        ));
        if named.ok && named.text() == commit {
            return Ok(());
        }
        return keep(x, &repo, commit).map_err(Unread::No);
    }
    brought(x, &repo, pin, commit, time)
}

fn has(x: &mut dyn Exec, repo: &str, commit: &str) -> bool {
    let named = format!("{commit}^{{commit}}");
    x.run(&git_local(repo, &["cat-file", "-e", &named])).ok
}

/// `commit` fetched into the repository `repo`.
fn brought(
    x: &mut dyn Exec,
    repo: &str,
    pin: &Pin,
    commit: &str,
    time: Time,
) -> Result<(), Unread> {
    let left = time.left();
    let limit = left.unwrap_or(fetch::FETCH_LIMIT).min(fetch::FETCH_LIMIT);
    // `timeout` runs git, so the command is given git's environment.
    let f = x.run(&Cmd {
        git: Git::Fetch,
        asks: Some(pin.url.clone()),
        ..Cmd::new("timeout", fetch::fetch(repo, &pin.url, commit, limit))
    });
    if f.exit == Some(TIMED_OUT) {
        return Err(if left == Some(limit) {
            Unread::StepLate
        } else {
            Unread::FetchLate
        });
    }
    if !f.ok {
        let why = f.why.unwrap_or_else(|| super::quoted(&f.err));
        return Err(Unread::No(format!("the fetch of {commit} failed: {why}")));
    }
    if !has(x, repo, commit) {
        let why = format!("the fetch did not bring the commit {commit}");
        return Err(Unread::No(why));
    }
    Ok(())
}

/// The time one read of a commit has, all its files together.
const READ_TIME: Duration = Duration::from_secs(120);
/// The time all plugins of one update have together. Once it is over no
/// commit is read or fetched any more.
const STEP_TIME: Duration = Duration::from_secs(300);

/// The moment that the times below are counted by. A test moves it on
/// ([`LATER`]), so that none waits for minutes or hangs on a busy machine.
fn now() -> Instant {
    #[cfg(test)]
    return Instant::now() + LATER.get();
    #[cfg(not(test))]
    Instant::now()
}

#[cfg(test)]
thread_local! {
    /// How far the clock of this thread's test is ahead.
    pub(super) static LATER: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
}

/// The time that reads of commits have.
#[derive(Clone, Copy, Debug)]
pub struct Time {
    /// Each of them.
    pub read: Duration,
    /// All of them, where they are those of one update.
    pub until: Option<Instant>,
}

impl Time {
    /// Of a read on its own.
    pub fn of_one() -> Time {
        Time {
            read: READ_TIME,
            until: None,
        }
    }

    /// Of an update that begins now.
    pub fn of_step() -> Time {
        Time {
            until: Some(now() + STEP_TIME),
            ..Time::of_one()
        }
    }

    pub fn over(&self) -> bool {
        self.until.is_some_and(|end| now() >= end)
    }

    /// The seconds left of all, one at least.
    fn left(&self) -> Option<u32> {
        let left = self.until?.saturating_duration_since(now());
        Some(u32::try_from(left.as_secs()).unwrap_or(u32::MAX).max(1))
    }

    /// The seconds for the next of `many` that share what is left, none when it
    /// is over: one that takes long leaves the others their part. None has
    /// more than a read, so a store that never fits does not take it all.
    pub fn share(&self, many: usize) -> u32 {
        let left = self.left().unwrap_or(STEP_TIME.as_secs() as u32);
        match u32::try_from(many) {
            Ok(many) if !self.over() => {
                let most = self.read.as_secs() as u32;
                (left / many.max(1)).min(most).max(1)
            }
            _ => 0,
        }
    }

    /// The end of a read that begins now, and what is over then.
    fn end(&self) -> (Instant, Unread) {
        let own = now() + self.read;
        match self.until {
            Some(end) if end < own => (end, Unread::StepLate),
            _ => (own, Unread::Late),
        }
    }
}

/// The most bytes of names one commit is listed with. git can hold one
/// folder many times over, so the size of a commit bounds no listing.
const NAMES_MAX: usize = 16 << 20;
/// The most bytes git answers with for one path that is no file's text.
const ENTRY_MAX: usize = 64 << 10;
/// The most files of `dist/`, and the most bytes of them together.
const DIST_FILES_MAX: usize = 10_000;
const DIST_BYTES_MAX: u64 = 128 << 20;
/// The most refusals said of one commit.
const REFUSALS_MAX: usize = 100;
/// The most warnings of characters that do not show, of the manifest and of
/// the skills' files each.
const MARKS_MAX: usize = 100;

/// Why nothing is known of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// Its time was over, which says nothing against the commit: the host
    /// may be busy.
    Late,
    /// The fetch's time was over.
    FetchLate,
    /// The time of all plugins of the update was over.
    StepLate,
    /// It needs the plugin named, of which nothing is known now.
    Needs(String),
    /// This host could not read its code, with why.
    Host(String),
    /// Its copy here is damaged and was not fetched anew, with why.
    Damaged(String),
    /// The manifest could not be read at all.
    No(String),
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let busy = "this host may be busy, try again";
        match self {
            Unread::Late => write!(
                f,
                "the commit was not read in its time, {} seconds: {busy}",
                READ_TIME.as_secs()
            ),
            Unread::FetchLate => write!(
                f,
                "the commit was not fetched in its time, {} seconds: {busy}",
                fetch::FETCH_LIMIT
            ),
            Unread::StepLate => write!(
                f,
                "the time that one update has for all plugins, {} seconds, was over: {busy}",
                STEP_TIME.as_secs()
            ),
            Unread::Needs(name) => write!(f, "it needs {name}, which is not known now either"),
            Unread::Host(why) => write!(f, "this host could not read its code: {why}"),
            Unread::Damaged(why) => write!(
                f,
                "its copy repo.git is damaged and could not be fetched anew: {why}"
            ),
            Unread::No(why) => f.write_str(why),
        }
    }
}

impl From<Unread> for String {
    fn from(u: Unread) -> String {
        u.to_string()
    }
}

/// git's reads of one commit of a plugin's repository, held to one end.
struct Commit<'a> {
    x: &'a mut dyn Exec,
    repo: String,
    commit: &'a str,
    until: Instant,
    /// What is over at `until`.
    over: Unread,
    /// Whether it was over at one of them.
    late: bool,
}

impl<'a> Commit<'a> {
    fn new(
        x: &'a mut dyn Exec,
        home: &Path,
        (name, commit): (&str, &'a str),
        time: Time,
    ) -> Commit<'a> {
        let (until, over) = time.end();
        Commit {
            x,
            repo: repo(home, name),
            commit,
            until,
            over,
            late: false,
        }
    }

    /// The end of git with `args`, its answer at most `most` bytes. Err: it
    /// was ended at a bound, and `what` was asked for.
    fn git(&mut self, args: &[&str], most: usize, what: &str) -> Result<Done, String> {
        let until = self.until;
        let done = self.x.run(&Cmd {
            within: Some(Within { until, most }),
            ..git_local(&self.repo, args)
        });
        match done.over {
            None => Ok(done),
            Some(Over::Late) => {
                self.late = true;
                Err(self.over.to_string())
            }
            Some(Over::Long) => Err(format!("{what}: git answers with over {most} bytes")),
        }
    }

    /// A file of the commit, at most `max` bytes. Ok(None): no such file.
    /// Err: one larger, or a read that failed.
    fn blob(&mut self, path: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
        let at = super::quoted(path);
        // The entry's mode, not `cat-file -t`, which calls a link a blob too.
        let args = [
            "--literal-pathspecs",
            "ls-tree",
            "-z",
            self.commit,
            "--",
            path,
        ];
        let listed = self.git(&args, ENTRY_MAX, &at)?;
        if !listed.ok {
            return Err(format!(
                "{at} could not be listed: {}",
                super::quoted(&listed.err)
            ));
        }
        let entry = listed.out.split(|b| *b == 0).find_map(|e| {
            let (meta, at) = std::str::from_utf8(e).ok()?.split_once('\t')?;
            (at == path).then(|| meta.split(' ').next().unwrap_or("").to_string())
        });
        match entry.as_deref() {
            None => return Ok(None),
            Some("100644" | "100755") => {}
            Some(_) => return Err(format!("{at} is not a regular file")),
        }
        let spec = format!("{}:{path}", self.commit);
        let size = self.git(&["cat-file", "-s", &spec], ENTRY_MAX, &at)?;
        let n: u64 = size
            .text()
            .parse()
            .map_err(|_| format!("the size of {at} could not be read"))?;
        if n > max {
            return Err(format!("{at} is over {max} bytes"));
        }
        let most = usize::try_from(max).unwrap_or(usize::MAX);
        let got = self.git(&["cat-file", "blob", &spec], most, &at)?;
        if !got.ok {
            return Err(format!(
                "{at} could not be read: {}",
                super::quoted(&got.err)
            ));
        }
        Ok(Some(got.out))
    }
}

/// A skill's file of the fetched commit, read as [`read`] reads it and held
/// to the skill's rules: its frontmatter's about and chats, and its text.
/// With it, what a person who reads the file does not see.
pub fn skill_file(
    x: &mut dyn Exec,
    home: &Path,
    name: &str,
    commit: &str,
    path: &str,
) -> Result<(skill::File, Vec<String>), String> {
    let mut of = Commit::new(x, home, (name, commit), Time::of_one());
    let bytes = of
        .blob(path, skill::BYTES_MAX as u64)?
        .ok_or_else(|| format!("{}: not in the commit", super::quoted(path)))?;
    let file =
        skill::read(&bytes, path).map_err(|why| format!("{}: {why}", super::quoted(path)))?;
    let mut marks = Marks::default();
    marks.of_skill(path, &bytes);
    Ok((file, marks.told("the skill")))
}

/// How many more of a character there are after the first one.
fn more(many: usize) -> String {
    match many {
        1 => String::new(),
        n => format!(", and {} more of it", n - 1),
    }
}

/// What a warning says of a character: its code, its line, its place in the
/// line and how many there are of it.
type Found = (String, usize, usize, usize);

/// The warnings of characters that a person does not see.
#[derive(Default)]
struct Marks {
    lines: Vec<String>,
    /// Whether there are more than are kept.
    over: bool,
}

impl Marks {
    /// Those of `text`, each as `line` says it.
    fn of(&mut self, text: &str, line: impl Fn(Found) -> String) {
        let room = MARKS_MAX - self.lines.len();
        let mut found = unseen_in(text, room + 1);
        self.over |= found.len() > room;
        found.truncate(room);
        self.lines.extend(found.into_iter().map(line));
    }

    /// Those of the skill's file at `path`.
    fn of_skill(&mut self, path: &str, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        self.of(&text, |(code, line, at, many)| {
            format!(
                "skill {}: line {line}, character {at} is {code}, which does not show and a chat's model reads{}",
                super::quoted(path),
                more(many)
            )
        });
    }

    /// The lines, with a last one where there are more in `what`.
    fn told(mut self, what: &str) -> Vec<String> {
        if self.over {
            self.lines.push(format!(
                "{what}: more characters that do not show than are listed here"
            ));
        }
        self.lines
    }
}

/// One step into the manifest. The path of a field is text only where a
/// warning names it: a manifest can hold a long name over thousands of them.
#[derive(Clone, Copy)]
enum Step<'a> {
    Field(&'a str),
    Nth(usize),
}

fn placed(path: &[Step]) -> String {
    #[cfg(test)]
    tests::PLACED.with(|n| n.set(n.get() + 1));
    let mut at = String::new();
    for step in path {
        match step {
            Step::Nth(n) => at.push_str(&format!("[{n}]")),
            Step::Field(key) => {
                at.push_str(if at.is_empty() { "" } else { "." });
                at.push_str(key);
            }
        }
    }
    at
}

/// The fields a person decides by come first: the label, what the plugin may
/// reach, the labels of its actions, then every other.
fn rank(path: &[Step]) -> u8 {
    use Step::Field;
    match path {
        [Field("label"), ..] => 0,
        [Field("asks" | "origins"), ..] => 1,
        [Field("actions"), Field(_), Field("label"), ..] => 2,
        _ => RANKS - 1,
    }
}
const RANKS: u8 = 4;

/// A character of the text of the manifest's field `at`.
fn field_line(at: &str, (code, line, n, many): Found) -> String {
    let field = super::shown(at, at.bytes().all(|b| b.is_ascii_graphic()));
    let line = if line > 1 {
        format!("line {line}, ")
    } else {
        String::new()
    };
    let more = more(many);
    format!("{MANIFEST}: {field}: {line}character {n} is {code}, which does not show{more}")
}

/// A character of the name of a field that stands in the field `at`.
fn key_line(at: &str, (code, _, n, many): Found) -> String {
    let within = if at.is_empty() { "the manifest" } else { at };
    let within = super::shown(within, true);
    let more = more(many);
    format!(
        "{MANIFEST}: {within}: character {n} of the name of a field is {code}, which does not show{more}"
    )
}

/// A commit's manifest as read.
#[derive(Debug, Default)]
pub struct Reading {
    pub manifest: Option<Manifest>,
    /// The manifest as JSON, for what changed since another commit.
    pub raw: Value,
    /// The manifest as the plugin wrote it, for the process that vets.
    pub text: String,
    pub sha256: String,
    /// The hash of `dist/` (plugin spec 2.0.0, part 3), with a manifest
    /// that could be read.
    pub dist_sha256: Option<String>,
    /// The files of `dist/` that vetting read, by their path in the
    /// repository: what the operator's vetting is held to.
    pub dist_files: Vec<(String, Vec<u8>)>,
    /// Each rule the commit breaks.
    pub refusals: Vec<String>,
    /// What is said of a commit that is not refused, each a line to show: a
    /// skill with no name or that no chat shows, and a skill's chat that 2.1
    /// drops. The last is deprecated for removal in v3.0, when such a name
    /// is a refusal.
    pub notes: Vec<String>,
    /// Each character of the manifest and the skills that a person who reads
    /// them does not see, with its place. It refuses nothing.
    pub unseen: Vec<String>,
}

impl Reading {
    /// Notes each such character of the manifest, by the [`rank`] of its field.
    fn mark_manifest(&mut self) {
        let mut marks = Marks::default();
        for ranked in 0..RANKS {
            let mut path: Vec<Step> = Vec::new();
            // What is to be read yet, each with the steps that lead to it.
            let mut open = vec![(0, None, &self.raw)];
            while let Some((above, step, v)) = open.pop().filter(|_| !marks.over) {
                path.truncate(above);
                path.extend(step);
                let here = rank(&path) == ranked;
                if let (true, Some(Step::Field(key))) = (here, step) {
                    marks.of(key, |f| key_line(&placed(&path[..above]), f));
                }
                let below = path.len();
                match v {
                    Value::String(s) if here => marks.of(s, |f| field_line(&placed(&path), f)),
                    Value::Array(a) => {
                        let each = a.iter().enumerate().rev();
                        open.extend(each.map(|(n, v)| (below, Some(Step::Nth(n)), v)));
                    }
                    Value::Object(o) => {
                        let each = o.iter().rev();
                        open.extend(each.map(|(key, v)| (below, Some(Step::Field(key)), v)));
                    }
                    _ => {}
                }
            }
        }
        self.unseen = marks.told(MANIFEST);
    }

    /// Whether the manifest read now is not the one `kept` records.
    pub fn manifest_sha256_differs(&self, kept: Option<&str>) -> bool {
        kept != Some(self.sha256.as_str())
    }
}

/// The manifest, its skills and its `dist/`, read from the
/// fetched commit. Err: the manifest could not be read at all, or the time
/// was over, which leaves nothing known.
pub fn read(x: &mut dyn Exec, home: &Path, name: &str, commit: &str) -> Result<Reading, Unread> {
    read_in(x, home, (name, commit), Time::of_one())
}

/// The manifest alone, for a commit [`read`] once read whole: a caller
/// holds its sha256 to the one kept then.
pub fn read_manifest(
    x: &mut dyn Exec,
    home: &Path,
    name: &str,
    commit: &str,
) -> Result<Reading, Unread> {
    let mut of = Commit::new(x, home, (name, commit), Time::of_one());
    let mut file = |path: &str, max: u64| of.blob(path, max);
    let r = manifest_alone(&mut file, name, &format!("the commit {commit}"));
    if of.late {
        return Err(of.over);
    }
    r.map_err(Unread::No)
}

/// [`read`] with another time.
pub fn read_in(
    x: &mut dyn Exec,
    home: &Path,
    (name, commit): (&str, &str),
    time: Time,
) -> Result<Reading, Unread> {
    let mut of = Commit::new(x, home, (name, commit), time);
    let r = read_of(&mut of, name);
    // Whatever was made of the parts that were read.
    if of.late {
        return Err(of.over);
    }
    r
}

fn read_of(of: &mut Commit, name: &str) -> Result<Reading, Unread> {
    let commit = of.commit;
    let args = ["ls-tree", "-r", "-z", "--name-only", commit];
    let listed =
        of.git(&args, NAMES_MAX, "its files").and_then(
            |d| {
                if d.ok {
                    Ok(d.out)
                } else {
                    Err(d.err)
                }
            },
        );
    if of.late {
        return Err(of.over.clone());
    }
    let mut file = |path: &str, max: u64| of.blob(path, max);
    let mut r = reading(
        &mut file,
        name,
        &format!("the commit {commit}"),
        "the commit",
    )
    .map_err(Unread::No)?;
    match listed {
        Ok(names) => vet_names(&mut r, &mut file, &names)?,
        Err(why) => r
            .refusals
            .push(format!("the commit's files could not be listed: {why}")),
    }
    if r.refusals.len() > REFUSALS_MAX {
        r.refusals.truncate(REFUSALS_MAX);
        r.refusals.push(apart::MORE.to_string());
    }
    Ok(r)
}

/// What a commit's files, whose `names` git ended each by NUL, come to.
fn vet_names(r: &mut Reading, file: &mut File, names: &[u8]) -> Result<(), Unread> {
    let text = |p: &[u8]| String::from_utf8_lossy(p).into_owned();
    let names = || names.split(|b| *b == 0);
    let attributes = names().filter(|p| p.rsplit(|b| *b == b'/').next() == Some(b".gitattributes"));
    let attributes: Vec<String> = attributes.take(REFUSALS_MAX + 1).map(text).collect();
    r.refusals.extend(attributes_refusals(&attributes));
    let mut built: Vec<&[u8]> = names()
        .filter(|p| p.starts_with(dist::DIST.as_bytes()))
        .take(DIST_FILES_MAX + 1)
        .collect();
    built.sort_unstable();
    // git answers for the first of them alone.
    if let Some(two) = built.windows(2).find(|w| w[0] == w[1]) {
        r.refusals.push(format!(
            "the commit holds {} more than once",
            super::quoted(&text(two[0]))
        ));
        return Ok(());
    }
    let built: Vec<String> = built.into_iter().map(text).collect();
    vet_dist(r, file, &built)?;
    // The standard ships dist/ in the release package alone (#4206).
    if built.is_empty() && r.refusals.iter().any(|w| w.ends_with(", not in dist/")) {
        r.refusals.push(format!(
            "the commit has no dist/, which is no fault of the plugin: {NO_PACKAGE}"
        ));
    }
    Ok(())
}

/// Vet the files of `dist/` among `paths`, each read through `file` up to
/// its area's cap (the gate's one component at the door's component cap),
/// against the manifest `r` read (plugin spec 2.0.0,
/// part 3): their refusals join `r`'s, and their hash is kept. A file that
/// cannot be read, a link or one over its cap among them, is refused, and of
/// more files or bytes than a `dist/` may have none is vetted. A process
/// apart parses them (`tehas_core::plugin::apart`), of the bytes kept here.
/// Err: this host could not have them parsed, and nothing is known of them.
pub fn vet_dist<S: AsRef<str>>(
    r: &mut Reading,
    file: &mut File,
    paths: &[S],
) -> Result<(), Unread> {
    let Some(m) = &r.manifest else { return Ok(()) };
    let paths = paths.iter().map(AsRef::as_ref);
    let paths: Vec<&str> = paths.filter(|p| p.starts_with(dist::DIST)).collect();
    if paths.len() > DIST_FILES_MAX {
        r.refusals
            .push(format!("dist/ has over {DIST_FILES_MAX} files"));
        return Ok(());
    }
    let mut got = Vec::new();
    let mut held = 0;
    for p in paths {
        match file(p, dist::read_max_of(m, p)) {
            Ok(Some(bytes)) => {
                held += bytes.len() as u64;
                if held > DIST_BYTES_MAX {
                    r.refusals
                        .push(format!("dist/ has over {DIST_BYTES_MAX} bytes"));
                    return Ok(());
                }
                got.push((p.to_string(), bytes));
            }
            Ok(None) => {}
            Err(why) => r.refusals.push(why),
        }
    }
    let v = apart::vet(&m.name, &r.text, &got, apart::WITHIN).map_err(Unread::Host)?;
    r.refusals.extend(v.refusals);
    r.dist_sha256 = Some(v.sha256);
    r.dist_files = got;
    Ok(())
}

/// `git archive` applies the commit's own `.gitattributes` (export-subst,
/// export-ignore, eol), so the files given would not be the files checked.
/// A plugin holds none.
pub fn attributes_refusals<S: AsRef<str>>(paths: &[S]) -> Vec<String> {
    paths
        .iter()
        .map(AsRef::as_ref)
        .filter(|p| p.rsplit('/').next() == Some(ATTRIBUTES))
        .map(|p| {
            format!(
                "{}: a {ATTRIBUTES} file, which would change the files the build is given",
                super::quoted(p)
            )
        })
        .collect()
}

const ATTRIBUTES: &str = ".gitattributes";

pub const NO_PACKAGE: &str = "this tehas does not read release packages yet (tehas-app/tehas-factory#4206), and the plugin standard keeps built code out of a commit";

/// A file of a plugin by its path, at most `max` bytes: Ok(None) when it is
/// not there, Err when it is there and cannot be read or is too large.
pub type File<'a> = dyn FnMut(&str, u64) -> Result<Option<Vec<u8>>, String> + 'a;

/// The manifest and its skills, read through `file`, from a
/// fetched commit or a folder: `whole` names it where the manifest is
/// missing, `place` where another file is. Err: no manifest.
pub fn reading(file: &mut File, name: &str, whole: &str, place: &str) -> Result<Reading, String> {
    let mut r = manifest_alone(file, name, whole)?;
    let Some(m) = &r.manifest else {
        return Ok(r);
    };
    let mut marks = Marks::default();
    for path in &m.skills {
        let said = match file(path, skill::BYTES_MAX as u64) {
            Ok(Some(b)) => {
                marks.of_skill(path, &b);
                match skill::read(&b, path) {
                    Ok(f) => {
                        let of = |n| format!("skill {}: {n}", super::quoted(path));
                        r.notes.extend(f.notes().into_iter().map(of));
                        None
                    }
                    Err(why) => Some(why),
                }
            }
            Ok(None) => Some(format!("not in {place}")),
            Err(why) => Some(why),
        };
        if let Some(why) = said {
            r.refusals
                .push(format!("skill {}: {why}", super::quoted(path)));
        }
    }
    r.unseen.extend(marks.told("the skills' files"));
    Ok(r)
}

/// [`reading`] without the skills.
fn manifest_alone(file: &mut File, name: &str, whole: &str) -> Result<Reading, String> {
    let bytes = file(MANIFEST, manifest::BYTES_MAX as u64)?
        .ok_or_else(|| format!("{whole} has no {MANIFEST}"))?;
    let mut r = Reading {
        dist_files: Vec::new(),
        raw: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        text: String::from_utf8_lossy(&bytes).into_owned(),
        sha256: sha256(&bytes),
        ..Reading::default()
    };
    r.mark_manifest();
    match manifest::read(&bytes, name) {
        Ok(m) => r.manifest = Some(m),
        Err(why) => {
            r.refusals = why
                .into_iter()
                .map(|w| format!("{MANIFEST}: {w}"))
                .collect();
        }
    }
    Ok(r)
}

/// The pin fetched, read and held to its grants, as `tehas update` does it:
/// what it came to, also written to `state.json`. The update takes
/// [`prepare_view`]; this is the tests' way in.
#[cfg(test)]
pub fn prepare(x: &mut dyn Exec, home: &Path, pin: &Pin, grants: Option<&Grants>) -> State {
    let so_far = SoFar {
        time: Time::of_one(),
        read: None,
        unknown: &[],
    };
    prepare_view(x, home, pin, grants, None, so_far).state
}

/// What the dashboard may show of a ready plugin: its label, v1's view's
/// label when the manifest has `view`, and the views of `views`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub label: String,
    pub panel: Option<String>,
    pub views: Vec<tehas_core::plugin::manifest::View>,
}

/// What an update made of a plugin.
pub struct Prepared {
    /// Where nothing is known of the commit, the state it had there.
    pub state: State,
    /// Why nothing is known, where that is so.
    pub unknown: Option<Unread>,
    /// The needs of its manifest.
    pub needs: Vec<Need>,
    /// What the dashboard may show of it, when it is ready.
    pub view: Option<Shown>,
    /// What a person is told of its version's tag, refused or not.
    pub says: Vec<String>,
}

/// What an update has of a plugin before it prepares it.
pub struct SoFar<'a> {
    pub time: Time,
    /// Its commit, where it was there and is read already.
    pub read: Option<Reading>,
    /// The plugins of which nothing is known.
    pub unknown: &'a [String],
}

/// The pin fetched, read and held to its grants and, of a version, to what
/// its tag and its manifest say.
pub fn prepare_view(
    x: &mut dyn Exec,
    home: &Path,
    pin: &Pin,
    grants: Option<&Grants>,
    version: Option<&Settled>,
    so_far: SoFar,
) -> Prepared {
    let mut made = Prepared {
        state: State::new(Word::Unbuilt, &pin.commit),
        unknown: None,
        needs: Vec::new(),
        view: None,
        says: Vec::new(),
    };
    let state = match prepared(x, home, pin, grants, version, so_far, &mut made) {
        Ok(state) => state,
        Err(why) => return not_known(home, pin, why),
    };
    made.state = match write_state(home, &pin.name, &state) {
        Ok(()) => state,
        Err(e) => State::refused(&pin.commit, format!("state.json could not be written: {e}")),
    };
    if made.state.state != Word::Ready {
        made.view = None;
    }
    made
}

/// A plugin of which nothing is known, with the state it has at its pin.
/// Nothing of it is written.
pub fn not_known(home: &Path, pin: &Pin, why: Unread) -> Prepared {
    let had = read_state(home, &pin.name).filter(|s| s.commit == pin.commit);
    Prepared {
        state: had.unwrap_or_else(|| State::new(Word::Unbuilt, &pin.commit)),
        unknown: Some(why),
        needs: Vec::new(),
        view: None,
        says: Vec::new(),
    }
}

/// The state of the plugin at its pin. Err: nothing is known of it.
fn prepared(
    x: &mut dyn Exec,
    home: &Path,
    pin: &Pin,
    grants: Option<&Grants>,
    version: Option<&Settled>,
    so_far: SoFar,
    made: &mut Prepared,
) -> Result<State, Unread> {
    let c = &pin.commit;
    // Before the fetch: nothing of a version its tag refuses is brought.
    match version.map(|v| &v.tag) {
        Some(Err(why)) => return Ok(State::refused(c, why.clone())),
        Some(Ok(note)) => made.says.extend(note.clone()),
        None => {}
    }
    if so_far.read.is_none() && so_far.time.over() {
        return Err(Unread::StepLate);
    }
    match fetched_in(x, home, pin, c, so_far.time) {
        Err(Unread::No(why)) => return Ok(State::refused(c, why)),
        other => other?,
    }
    let r = so_far
        .read
        .map_or_else(|| read_in(x, home, (&pin.name, c), so_far.time), Ok);
    let r = match r {
        Ok(r) => r,
        Err(Unread::No(why)) => return Ok(State::refused(c, why)),
        Err(why) => return Err(why),
    };
    let mut refusals = r.refusals.clone();
    let Some(m) = &r.manifest else {
        return Ok(refused(c, &r, refusals));
    };
    made.needs = m.v1.needs.clone();
    // Neither met nor missing: it cannot be told.
    if let Some(n) = made.needs.iter().find(|n| so_far.unknown.contains(&n.name)) {
        return Err(Unread::Needs(n.name.clone()));
    }
    refusals.extend(tehas_unmet(home, m));
    if let Some(v) = version {
        let named = m.version.as_ref().map(ToString::to_string);
        match version_pin::fits((&pin.name, &pin.url, &v.version), c, named.as_deref()) {
            Ok(note) => made.says.extend(note),
            Err(why) => refusals.push(why),
        }
    }
    let compared = compare(&m.asks, grants, c);
    if !compared.granted() {
        refusals.extend(compared.refusals());
    }
    if !refusals.is_empty() {
        // The dispatcher asks a refused plugin's start hook too, and holds.
        if !manifest::cycle_started_hooks(m).is_empty() {
            refusals.push(format!(
                "its start hook holds each cycle start until it is turned off: tehas plugin disable {}",
                pin.name
            ));
        }
        return Ok(refused(c, &r, refusals));
    }
    let mut s = State::new(Word::Ready, c);
    made.view = Some(Shown {
        label: m.label.clone(),
        panel: m.v1.view.clone(),
        views: m.views.clone(),
    });
    s.manifest_sha256 = Some(r.sha256.clone());
    s.waits = waits(m);
    s.idle = s.waits.is_some() && m.skills.is_empty();
    Ok(s)
}

/// The parts of a plugin that only a run makes work: no tehas of this line
/// runs one yet. Its skills need none.
fn waits(m: &Manifest) -> Option<String> {
    let driver = m.driver.is_some().then_some("driver");
    let views = (!m.views.is_empty() || m.v1.view.is_some()).then_some("views");
    let hooks = (!m.hooks.is_empty()).then_some("hooks");
    let parts: Vec<&str> = [driver, views, hooks].into_iter().flatten().collect();
    let (last, before) = parts.split_last()?;
    Some(match before {
        [] => last.to_string(),
        _ => format!("{} and {last}", before.join(", ")),
    })
}

/// What does not work of the plugin `name`, as it is kept.
pub fn waiting(home: &Path, name: &str) -> String {
    read_state(home, name).map_or(String::new(), |s| s.waiting())
}

/// #4145: what the manifest requires of tehas, held to the release this
/// home runs, as `docs/version.txt` names it. Fails closed: no release
/// named leaves a plugin that requires tehas off.
pub fn tehas_unmet(home: &Path, m: &Manifest) -> Option<String> {
    let text = fs::read_to_string(home.join("docs/version.txt")).unwrap_or_default();
    requires::tehas_unmet(&m.requires, requires::line_of(&text))
}

fn refused(commit: &str, r: &Reading, why: Vec<String>) -> State {
    let mut s = State::refused(commit, why.join("; "));
    s.manifest_sha256 = (!r.sha256.is_empty()).then(|| r.sha256.clone());
    s
}

/// The refs of `repo.git` but the pin's taken out, so what a review fetched
/// goes, then `git gc` in `limit` seconds, and what a killed `tehas plugin
/// take` left. Nothing to do when there is no repository yet. Err: a line for
/// a person. It says nothing against the plugin, which is as it was.
pub fn prune(x: &mut dyn Exec, home: &Path, pin: &Pin, limit: u32) -> Result<(), String> {
    super::take::clear(home, &pin.name)
        .map_err(|e| format!("what a take left could not be removed: {e}"))?;
    let repo = repo(home, &pin.name);
    if !Path::new(&repo).join("HEAD").is_file() {
        return Ok(());
    }
    let listed = x.run(&git_local(
        &repo,
        &["for-each-ref", "--format=%(refname)", "refs/tehas/"],
    ));
    if !listed.ok {
        return Err(format!("the refs could not be listed: {}", listed.err));
    }
    let keep = fetch::keep_ref(&pin.commit);
    for r in listed.text().lines().filter(|r| *r != keep) {
        let d = x.run(&git_local(&repo, &["update-ref", "-d", r]));
        if !d.ok {
            return Err(format!("{r} could not be removed: {}", d.err));
        }
    }
    let stays = "The plugin stays as it is, and the next update tries again";
    if limit == 0 {
        return Err(format!(
            "its store was not cleaned up: the time of the update was over. {stays}"
        ));
    }
    let gc = x.run(&Cmd {
        git: Git::Local,
        ..Cmd::new("timeout", fetch::gc(&repo, limit))
    });
    if gc.exit == Some(TIMED_OUT) {
        return Err(format!(
            "its store was not cleaned up: that was ended after {limit} seconds. {stays}"
        ));
    }
    if !gc.ok {
        return Err(format!("git gc failed: {}", gc.err));
    }
    Ok(())
}

/// A plugin no longer in the settings: its directory.
/// Err: what could not be removed.
pub fn remove(home: &Path, name: &str) -> Result<(), String> {
    let d = dir(home, name);
    gone(&d).map_err(|e| format!("cannot remove {}: {e}", d.display()))
}

/// The folder or the file `path` removed.
pub(super) fn gone(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::exec::fake::{exited, fails, ok, Fake};
    use super::*;
    use tehas_core::testdir::TestDir;

    pub const C: &str = "0123456789abcdef0123456789abcdef01234567";
    pub const URL: &str = "https://github.com/tehas-app/tehas-plugin-floorplan";

    pub fn pin(commit: &str) -> Pin {
        Pin {
            name: "floorplan".into(),
            url: URL.into(),
            commit: commit.into(),
        }
    }

    /// A 2.2 manifest the reader reads.
    pub fn manifest(asks: &str) -> String {
        format!(
            r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": [{asks}]}}"#
        )
    }

    /// A skill file as a 2.2 plugin writes one: its frontmatter, then text.
    pub const GRILL: &str = "---\ndescription: Grill\nchats: [obeya]\n---\n### Grill\n";

    pub fn skills_manifest() -> String {
        r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
           "asks": ["skill:grill"], "skills": ["skills/grill/SKILL.md"]}"#
            .to_string()
    }

    /// A home whose repo.git is there, so the init is not run, and git
    /// answering as for a good commit: `files` are the commit's.
    pub fn good(name: &str, files: &[(&str, &str)]) -> (TestDir, Fake) {
        let home = TestDir::new(name);
        let repo = dir(&home, "floorplan").join("repo.git");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let mut x = Fake::new();
        x.on("cat-file -e", ok(""));
        x.on("update-ref refs/tehas/", ok(""));
        x.on("ls-tree", ok(""));
        commit_files(&mut x, C, files);
        (home, x)
    }

    /// git answering for `files` as the regular files of `commit`, and for
    /// the listing of its tree as those files.
    pub fn commit_files(x: &mut Fake, commit: &str, files: &[(&str, &str)]) {
        for (path, text) in files {
            x.on(
                &format!("ls-tree -z {commit} -- {path}"),
                ok(&format!("100644 blob {}\t{path}\0", "e".repeat(40))),
            );
            x.on(
                &format!("cat-file -s {commit}:{path}"),
                ok(&format!("{}\n", text.len())),
            );
            x.on(&format!("cat-file blob {commit}:{path}"), ok(text));
        }
        let names: String = files.iter().map(|(p, _)| format!("{p}\0")).collect();
        x.on(&format!("ls-tree -r -z --name-only {commit}"), ok(&names));
    }

    /// What this tehas does not run is named beside the state, and kept for
    /// the list.
    #[test]
    fn a_plugin_whose_code_does_not_run_is_not_told_as_ready_alone() {
        let driver = "\"driver\": \"dist/driver/main.js\", \"timeout\": 60, \"asks\"";
        let with = |m: &str| m.replace("\"asks\"", driver);
        let (bare, skills) = (manifest(""), skills_manifest());
        for (m, skill, starts) in [
            (&bare, false, "ready"),
            (&with(&bare), false, "on, but not working: "),
            (&skills, true, "ready"),
            (&with(&skills), true, "ready, except its driver: "),
        ] {
            let mut files = vec![("tehas-plugin.json", m.as_str())];
            if m.contains("driver") {
                files.push((
                    "dist/driver/main.js",
                    "export function run(c) { return c; }\n",
                ));
            }
            let mut grants = C.to_string();
            if skill {
                files.push(("skills/grill/SKILL.md", GRILL));
                grants.push_str(" skill:grill");
            }
            let grants = tehas_core::plugin::grants(&grants).unwrap();
            let (home, mut x) = good("plugin-waits", &files);
            let s = prepare(&mut x, &home, &pin(C), Some(&grants));
            assert_eq!(s.state, Word::Ready, "{s:?}");
            assert!(s.told().starts_with(starts), "{}", s.told());
            assert_eq!(starts == "ready", s.told() == "ready");
            assert_eq!(read_state(&home, "floorplan").unwrap().told(), s.told());
        }
    }

    /// A start hook cannot be granted, so its plugin is refused; one that the
    /// settings name all the same holds every start, and the refusal says it.
    #[test]
    fn a_refused_plugin_with_a_start_hook_is_told_to_hold_the_starts() {
        for (at, starts) in [
            ("hook:before:cycle.started", true),
            ("hook:after:change.offered", false),
        ] {
            let hooks =
                format!(r#""hooks": [{{"at": "{at}", "entry": "dist/hook/a.js"}}], "asks""#);
            let m = manifest(&format!("\"{at}\"")).replace("\"asks\"", &hooks);
            let files = [
                ("tehas-plugin.json", &*m),
                ("dist/hook/a.js", "export {};\n"),
            ];
            let (home, mut x) = good("plugin-hook", &files);
            let none = tehas_core::plugin::grants(C).unwrap();
            let s = prepare(&mut x, &home, &pin(C), Some(&none));
            assert_eq!(s.state, Word::Refused, "{s:?}");
            let why = s.refusal.unwrap();
            assert_eq!(
                why.contains("its start hook holds each cycle start"),
                starts,
                "{why}"
            );
            if !starts {
                let all = tehas_core::plugin::grants(&format!("{C} {at}")).unwrap();
                let s = prepare(&mut x, &home, &pin(C), Some(&all));
                assert!(
                    s.told().starts_with("on, but not working: "),
                    "{}",
                    s.told()
                );
            }
        }
    }

    fn granted(words: &str) -> Grants {
        tehas_core::plugin::grants(&format!("{C} {words}")).unwrap()
    }

    /// The one module a gate hook runs as a component is read up to the
    /// door's component cap, not a core module's: the file seam is
    /// asked at the larger bound for the hook entry's listed path, and
    /// the dist is kept. A core module beside it is still read at a
    /// module's bound and kept by its own cap.
    #[test]
    fn the_gate_component_of_a_dist_is_read_up_to_the_door_s_cap() {
        let text = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
                "asks": ["product", "hook:before:cycle.started"], "timeout": 60,
                "driver": "dist/driver/main.js",
                "hooks": [{"at": "hook:before:cycle.started",
                            "entry": "dist/wasm/gate.wasm"}],
                "wasm": {"gate": {"path": "dist/wasm/gate.wasm"},
                          "score": {"path": "dist/wasm/score.wasm"}}}"#;
        let m = manifest::read(text.as_bytes(), "floorplan").unwrap();
        let mut r = Reading {
            manifest: Some(m),
            text: text.to_string(),
            ..Reading::default()
        };
        let gate_len = (8usize << 20) + 1;
        let mut bounds: Vec<(String, u64)> = Vec::new();
        let mut file = |path: &str, max: u64| -> Result<Option<Vec<u8>>, String> {
            bounds.push((path.to_string(), max));
            let bytes: Vec<u8> = match path {
                "dist/driver/main.js" => b"export function run(c) { return c; }\n".to_vec(),
                "dist/wasm/gate.wasm" => vec![0u8; gate_len],
                "dist/wasm/score.wasm" => vec![0u8; 64],
                _ => return Ok(None),
            };
            if bytes.len() as u64 > max {
                return Err(format!("{path}: over {max} bytes"));
            }
            Ok(Some(bytes))
        };
        vet_dist(
            &mut r,
            &mut file,
            &[
                "dist/driver/main.js",
                "dist/wasm/gate.wasm",
                "dist/wasm/score.wasm",
            ],
        )
        .unwrap();
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
        assert_eq!(
            r.dist_files.len(),
            3,
            "the gate's component rides with the rest"
        );
        let bound = |p: &str| {
            bounds
                .iter()
                .find(|(b, _)| b == p)
                .map(|(_, m)| *m)
                .unwrap_or_else(|| panic!("{p} was never read"))
        };
        assert!(
            bound("dist/wasm/gate.wasm") > (8 << 20),
            "the gate's component is read past a module's bound: {}",
            bound("dist/wasm/gate.wasm")
        );
        assert_eq!(
            bound("dist/wasm/score.wasm"),
            8 << 20,
            "a core module keeps its own"
        );
    }

    #[test]
    fn a_good_pin_is_fetched_read_and_ready() {
        let m = manifest(r#""product""#);
        let (home, mut x) = good("plugin-good", &[("tehas-plugin.json", &m)]);
        x.times("cat-file -e", fails("missing"), 1);
        x.on("fetch --quiet", ok(""));
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        assert_eq!(s.manifest_sha256, Some(sha256(m.as_bytes())));
        assert_eq!(read_state(&home, "floorplan"), Some(s));
        assert!(x.ran_any("fetch --quiet"));
    }

    #[test]
    fn a_commit_the_fetch_did_not_bring_is_refused() {
        let (home, mut x) = good("plugin-nofetch", &[]);
        x.on("cat-file -e", fails("missing"));
        x.on("fetch --quiet", ok(""));
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(s.state, Word::Refused);
        assert_eq!(
            s.refusal.as_deref(),
            Some(format!("the fetch did not bring the commit {C}").as_str())
        );
        x.on("fetch --quiet", fails("fatal: unable to access"));
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(
            s.refusal.as_deref(),
            Some(format!("the fetch of {C} failed: \"fatal: unable to access\"").as_str())
        );
        let fetch = x.ran.iter().find(|l| l.contains("fetch --quiet")).unwrap();
        assert!(fetch.starts_with("timeout 600 git --git-dir="), "{fetch}");
        assert!(fetch.contains(
            "-c protocol.allow=never -c protocol.https.allow=always -c http.followRedirects=false"
        ));
        assert!(fetch.ends_with(&format!("{URL} +{C}:refs/tehas/{C}")));
    }

    /// A review of another commit brings the pin's too: a copy without it
    /// would read as one that never had it.
    #[test]
    fn a_damaged_copy_is_replaced_by_one_with_the_pins_commit() {
        let (home, mut x) = good("plugin-heal", &[]);
        let other = "f".repeat(40);
        x.on("rev-parse --git-dir", exited(128, "", "fatal: not a git"));
        x.times(&format!("cat-file -e {other}"), fails(""), 2);
        x.on("init --quiet --bare", ok(""));
        x.on("fetch --quiet", ok(""));
        let got = fetched(&mut x, &home, &pin(C), &other);
        let fetches: Vec<&String> = x.ran.iter().filter(|l| l.contains("fetch -")).collect();
        assert_eq!(fetches.len(), 2, "{fetches:?}");
        assert!(fetches[0].contains(ANEW) && fetches[0].ends_with(&keep_of(C)));
        assert!(!fetches[1].contains(ANEW) && fetches[1].ends_with(&keep_of(&other)));
        got.unwrap();
        // The new copy, which the fake left empty, stands in its place.
        let at = dir(&home, "floorplan");
        assert!(!at.join("repo.git/HEAD").exists());
        assert_eq!(fs::read_dir(at).unwrap().count(), 1);
    }

    fn keep_of(commit: &str) -> String {
        format!("+{commit}:{}", fetch::keep_ref(commit))
    }

    #[test]
    fn a_first_fetch_makes_the_bare_repository() {
        let home = TestDir::new("plugin-init");
        let mut x = Fake::new();
        x.on("init --quiet --bare", ok(""));
        x.on("fetch", fails("offline"));
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(s.state, Word::Refused);
        assert!(
            x.ran[0].starts_with("git init --quiet --bare "),
            "{:?}",
            x.ran
        );
        assert!(x.ran[0].ends_with("/plugins/floorplan/repo.git"));
        assert!(!x.ran_any("cat-file -e"), "{:?}", x.ran);
    }

    #[test]
    fn a_missing_manifest_is_a_read_that_failed() {
        let (home, mut x) = good("plugin-nomanifest", &[]);
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(
            s.refusal.as_deref(),
            Some(format!("the commit {C} has no tehas-plugin.json").as_str())
        );
    }

    #[test]
    fn a_manifest_that_breaks_a_rule_refuses_and_runs_nothing() {
        let m = manifest(r#""product", "weather""#);
        let (home, mut x) = good("plugin-rules", &[("tehas-plugin.json", &m)]);
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(s.state, Word::Refused);
        assert!(
            s.refusal
                .as_deref()
                .is_some_and(|w| w.contains("weather: is not a grant 2.0 knows")),
            "{:?}",
            s.refusal
        );
        let (home, mut x) = good(
            "plugin-rules-2",
            &[("tehas-plugin.json", r#"{"plugin": 2}"#)],
        );
        let s = prepare(&mut x, &home, &pin(C), None);
        assert!(s.refusal.unwrap().starts_with("tehas-plugin.json: "));
    }

    #[test]
    fn a_plugin_that_requires_a_tehas_this_is_not_is_left_off_with_why() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "requires": {"tehas": "2.1", "industry": "9.9"}, "asks": ["product"]}"#;
        let at = |case: &str, version: Option<&str>| {
            let (home, mut x) = good(case, &[("tehas-plugin.json", m)]);
            if let Some(v) = version {
                fs::create_dir_all(home.join("docs")).unwrap();
                fs::write(home.join("docs/version.txt"), v).unwrap();
            }
            prepare(&mut x, &home, &pin(C), Some(&granted("product")))
        };
        let s = at("plugin-requires-none", None);
        assert_eq!(s.state, Word::Refused);
        assert_eq!(
            s.refusal.as_deref(),
            Some("it requires tehas 2.1, and this tehas names no release in docs/version.txt")
        );
        let s = at("plugin-requires-old", Some("v2.0.1+abc1234\n"));
        assert_eq!(
            s.refusal.as_deref(),
            Some("it requires tehas 2.1, and this tehas is 2.0")
        );
        // Industry's need is industry's to check, so only tehas's is held.
        let s = at("plugin-requires-met", Some("v2.1.0-beta.1+abc1234\n"));
        assert_eq!(s.state, Word::Ready, "{:?}", s.refusal);
    }

    // git archive would expand `$Format:%B$` into the commit's message.
    #[test]
    fn a_commit_with_a_gitattributes_file_at_any_depth_is_refused() {
        let m = manifest(r#""product""#);
        for (case, at) in [("top", ".gitattributes"), ("deep", "src/a/.gitattributes")] {
            let (home, mut x) = good(
                &format!("plugin-attributes-{case}"),
                &[
                    ("tehas-plugin.json", &m),
                    (at, "dist/driver/main.js export-subst\n"),
                ],
            );
            let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
            assert_eq!(s.state, Word::Refused);
            assert_eq!(
                s.refusal.as_deref(),
                Some(&*format!(
                    "\"{at}\": a .gitattributes file, which would change the files the build is given"
                ))
            );
            assert!(!x.ran_any("archive"));
        }
        let (home, mut x) = good("plugin-attributes-unlisted", &[("tehas-plugin.json", &m)]);
        x.on("ls-tree -r", fails("fatal: bad tree"));
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(
            s.refusal.as_deref(),
            Some("the commit's files could not be listed: fatal: bad tree")
        );
        assert_eq!(
            attributes_refusals(&["x.gitattributes", ".gitattributes.d/a", "a/b"]),
            Vec::<String>::new()
        );
    }

    // `cat-file -t` calls a link a blob: its text is the link's target, so
    // the mode of the entry is what is checked before any text is read.
    #[test]
    fn a_skill_file_that_is_not_a_regular_file_is_refused() {
        let m = skills_manifest();
        for mode in ["120000", "160000", "040000"] {
            let (home, mut x) = good(
                &format!("plugin-link-{mode}"),
                &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", GRILL)],
            );
            x.on(
                &format!("ls-tree -z {C} -- skills/grill/SKILL.md"),
                ok(&format!(
                    "{mode} blob {}\tskills/grill/SKILL.md\0",
                    "e".repeat(40)
                )),
            );
            let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
            assert_eq!(
                s.refusal.as_deref(),
                Some("skill \"skills/grill/SKILL.md\": \"skills/grill/SKILL.md\" is not a regular file"),
                "{mode}"
            );
            assert!(
                !x.ran_any(&format!("cat-file blob {C}:skills/grill/SKILL.md")),
                "{mode}"
            );
        }
        let (home, mut x) = good(
            "plugin-exec",
            &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", GRILL)],
        );
        x.on(
            &format!("ls-tree -z {C} -- skills/grill/SKILL.md"),
            ok(&format!(
                "100755 blob {}\tskills/grill/SKILL.md\0",
                "e".repeat(40)
            )),
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        let (f, unseen) =
            skill_file(&mut x, &home, "floorplan", C, "skills/grill/SKILL.md").unwrap();
        assert_eq!(unseen, [""; 0]);
        assert_eq!(
            (f.about.as_str(), f.text.as_str()),
            ("Grill", "### Grill\n")
        );
    }

    #[test]
    fn an_ask_not_granted_refuses_the_plugin() {
        let m = manifest(r#""product", "view""#);
        let (home, mut x) = good("plugin-ungranted", &[("tehas-plugin.json", &m)]);
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(s.refusal.as_deref(), Some("view is asked and not granted"));
        let other =
            tehas_core::plugin::grants(&format!("{} product view", "f".repeat(40))).unwrap();
        let s = prepare(&mut x, &home, &pin(C), Some(&other));
        assert_eq!(
            s.refusal.as_deref(),
            Some("the grants are for another commit; product is asked and not granted; view is asked and not granted")
        );
    }

    /// A skills-only plugin reads its skill files and is ready; a file that
    /// breaks the skill rules, or is missing, refuses.
    #[test]
    fn a_plugin_of_skills_only_is_ready() {
        let m = skills_manifest();
        let (home, mut x) = good(
            "plugin-skills",
            &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", GRILL)],
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        let (home, mut x) = good(
            "plugin-skills-bad",
            &[
                ("tehas-plugin.json", &m),
                (
                    "skills/grill/SKILL.md",
                    "---\ndescription: Grill\nchats: [obeya]\n---\n<!-- hidden -->\n",
                ),
            ],
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(
            s.refusal.as_deref(),
            Some("skill \"skills/grill/SKILL.md\": a < before a letter, /, ! or ? may read as HTML: write it as &lt;, and a placeholder in braces, such as {name}")
        );
        // #3371's fallback: a skill with no chats is ready and shows in no
        // chat; ops/src/plugin/skills.rs holds the listing's test.
        let (home, mut x) = good(
            "plugin-skills-nochats",
            &[
                ("tehas-plugin.json", &m),
                (
                    "skills/grill/SKILL.md",
                    "---\ndescription: Grill\n---\n### Grill\n",
                ),
            ],
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        assert_eq!(s.refusal, None);
        // A skill's about is its frontmatter's: a file without one, or
        // with a chat the host has not, refuses, naming the field.
        for (name, text, why) in [
            (
                "plugin-skills-bare",
                "### Grill\n",
                "frontmatter is missing: the file opens with a --- line",
            ),
            (
                "plugin-skills-chat",
                "---\ndescription: Grill\nchats: [Slack]\n---\n### Grill\n",
                "frontmatter.chats: \"Slack\" is not a chat: one of assistant, plugin or an annex name",
            ),
        ] {
            let (home, mut x) = good(
                name,
                &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", text)],
            );
            let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
            let want = format!("skill \"skills/grill/SKILL.md\": {why}");
            assert_eq!(s.refusal.as_deref(), Some(want.as_str()), "{name}");
        }
        let (home, mut x) = good("plugin-skills-gone", &[("tehas-plugin.json", &m)]);
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(
            s.refusal.as_deref(),
            Some("skill \"skills/grill/SKILL.md\": not in the commit")
        );
    }

    #[test]
    fn the_refs_but_the_pins_are_pruned_then_the_repository_collected() {
        let (home, mut x) = good("plugin-prune", &[]);
        let other = "f".repeat(40);
        x.on(
            "for-each-ref",
            ok(&format!("refs/tehas/{C}\nrefs/tehas/{other}\n")),
        );
        x.on("update-ref -d", ok(""));
        x.on("gc --prune=now --quiet", ok(""));
        prune(&mut x, &home, &pin(C), 7).unwrap();
        assert!(x.ran_any(&format!("update-ref -d refs/tehas/{other}")));
        assert!(!x.ran_any(&format!("update-ref -d refs/tehas/{C}")));
        let gc = x.ran.last().unwrap();
        assert!(
            gc.starts_with("timeout 7 git --git-dir=") && gc.ends_with(" gc --prune=now --quiet"),
            "{gc}"
        );
        let fresh = TestDir::new("plugin-prune-none");
        let mut y = Fake::new();
        prune(&mut y, &fresh, &pin(C), 7).unwrap();
        assert!(y.ran.is_empty());
    }

    #[test]
    fn a_plugin_taken_out_loses_its_directory() {
        let (home, _) = good("plugin-remove", &[]);
        remove(&home, "floorplan").unwrap();
        assert!(!dir(&home, "floorplan").exists());
    }

    /// What a commit gives, a path of its tree and the fetch's words, shows
    /// quoted, escaped and cut in a refusal.
    #[test]
    fn what_a_commit_gives_is_shown_cut() {
        let long = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
        let mut got: Vec<String> = attributes_refusals(&[format!("{long}/.gitattributes")])
            .iter()
            .filter_map(|w| super::super::unruly(w))
            .collect();
        let (home, mut x) = good("plugin-long-fetch", &[]);
        x.on("cat-file -e", fails("missing"));
        x.on("fetch --quiet", fails(&long));
        let s = prepare(&mut x, &home, &pin(C), None);
        got.extend(super::super::unruly(s.refusal.as_deref().unwrap_or("")));
        let dist = format!("dist/driver/{long}.js");
        let m = manifest("");
        let (home, mut x) = good(
            "plugin-long-dist",
            &[("tehas-plugin.json", &m), (&dist, "1;\n")],
        );
        x.on(
            &format!("ls-tree -z {C} -- {dist}"),
            ok(&format!("120000 blob {}\t{dist}\0", "e".repeat(40))),
        );
        let s = prepare(&mut x, &home, &pin(C), None);
        got.extend(super::super::unruly(s.refusal.as_deref().unwrap_or("")));
        assert!(got.is_empty(), "{got:#?}");
    }

    /// The reach of an adapter whose origin hides characters, which its
    /// refusal copies.
    pub const HIDDEN_REACH: &str = r#"{
            "roots": [{"origin": "a\u001b[2K\u202eb", "path": "/v9/yards/{owner}/sheds/{name}", "barred": []}],
            "exact": [],
            "persisted": {"origin": "depot", "path": "/v9/ask"},
            "search": {"scope": "shed", "plain": ["is"], "dated": ["closed"], "refused": ["org"], "key": "q"},
            "answers": {"data": "note", "roots": {"note": "own"},
                "identity": {"at": ["at"], "number": "no", "name": "who"},
                "references": [], "accounts": [], "account_keys": [], "self_keys": [], "stub_keys": [],
                "bare_keys": [], "connection": [], "items": "nodes", "linked": []}
        }"#;

    thread_local! {
        /// How often [`placed`] made the text of a path.
        pub static PLACED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// `s` in characters that show nothing, one for each byte.
    pub fn hide(s: &str) -> String {
        let of = |b: u8| match b {
            0..16 => 0xfe00 + u32::from(b),
            _ => 0xe0100 + u32::from(b) - 16,
        };
        s.bytes().map(|b| char::from_u32(of(b)).unwrap()).collect()
    }

    /// The warnings of the manifest `m` and of its one skill's file.
    fn marks_of(m: &str, skill: &str) -> Vec<String> {
        let mut file = |p: &str, _: u64| {
            let text = if p == MANIFEST { m } else { skill };
            Ok(Some(text.as_bytes().to_vec()))
        };
        reading(&mut file, "floorplan", "it", "it").unwrap().unseen
    }

    const MORE: &str = "more characters that do not show than are listed here";

    /// The fields a person decides by have their warning, whatever stands in
    /// the others; one line says that there are more, and only where there
    /// are.
    #[test]
    fn the_warnings_have_a_bound_that_is_said_and_the_label_comes_first() {
        let of = |views: usize| {
            let title = "\u{200d}\u{ad}";
            let views = vec![serde_json::json!({ "group": title }); views];
            let m = serde_json::json!({
                "actions": {"go": {"about": title, "label": "\u{2066}"}},
                "asks": ["\u{200f}"],
                "label": "Flo\u{202e}or",
                "views": views,
            });
            marks_of(&m.to_string(), "")
        };
        let front = [
            r"tehas-plugin.json: label: character 4 is \u{202e}, which does not show",
            r"tehas-plugin.json: asks[0]: character 1 is \u{200f}, which does not show",
            r"tehas-plugin.json: actions.go.label: character 1 is \u{2066}, which does not show",
        ];
        let whole = of(10);
        assert_eq!(
            (&whole[..3], whole.len()),
            (&front.map(String::from)[..], 25)
        );
        assert!(!whole[24].contains(MORE), "{whole:?}");
        let past = of(300);
        assert_eq!(past[..3], front);
        assert_eq!(past.len(), 101);
        assert_eq!(past[100], format!("tehas-plugin.json: {MORE}"));
    }

    /// In one object, one list and one text alike. 100 are listed whole.
    #[test]
    fn the_warnings_of_one_object_one_list_and_one_skill_have_the_same_bound() {
        let code = |n: usize| char::from_u32(0xe0100 + n as u32).unwrap();
        let object = |many: usize| {
            let keys: Vec<String> = (0..many).map(|n| format!("\"\u{ad}{n:x}\":0")).collect();
            marks_of(&format!("{{{}}}", keys.join(",")), "")
        };
        let list = |many: usize| marks_of(&format!("[{}]", vec!["\"\u{ad}\""; many].join(",")), "");
        let skill = |many: usize| {
            let text: String = (0..many).map(code).collect();
            let text = format!("---\ndescription: Grill\nchats: [obeya]\n---\n{text}\n");
            marks_of(&skills_manifest(), &text)
        };
        for (what, of) in [
            (
                "tehas-plugin.json",
                &object as &dyn Fn(usize) -> Vec<String>,
            ),
            ("tehas-plugin.json", &list),
            ("the skills' files", &skill),
        ] {
            for many in [99, 100] {
                let got = of(many);
                assert_eq!(got.len(), many, "{what}");
                assert!(!got.iter().any(|l| l.contains(MORE)), "{what}: {got:?}");
            }
            for many in [101, 200] {
                let got = of(many);
                assert_eq!(got.len(), 101, "{what}");
                assert_eq!(got[100], format!("{what}: {MORE}"));
            }
        }
    }

    /// Both have more than are listed: neither uses up what the other has.
    #[test]
    fn a_full_manifest_and_a_full_skill_have_their_warnings_each() {
        let tags = |g: u32| -> String {
            let of = |n| char::from_u32(0xe0020 + g * 10 + n).unwrap();
            (0..24).map(of).collect()
        };
        let ids = ["a", "b", "c", "d"];
        let of = |f: &dyn Fn(usize, &str) -> Value| -> Vec<Value> {
            ids.iter().enumerate().map(|(n, id)| f(n, id)).collect()
        };
        let groups = of(
            &|n, id| serde_json::json!({"id": id, "title": tags(n as u32), "area": "top", "order": n}),
        );
        let views = of(&|_, id| {
            let entry = format!("dist/view/{id}.html");
            serde_json::json!({"id": id, "entry": entry, "open": "dock", "group": id})
        });
        let none =
            serde_json::json!({"type": "object", "properties": {}, "additionalProperties": false});
        let m = serde_json::json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floor",
            "asks": ["action:go", "menu", "skill:grill", "view:a", "view:b", "view:c", "view:d"],
            "driver": "dist/driver/main.js", "timeout": 60,
            "actions": {"go": {"label": tags(5), "args": none}},
            "groups": groups, "views": views, "skills": ["skills/grill/SKILL.md"],
        });
        let text = hide(
            &(0..=255)
                .map(char::from)
                .filter(char::is_ascii)
                .collect::<String>(),
        );
        let skill = format!("---\ndescription: Grill\nchats: [obeya]\n---\n{text}\n");
        let got = marks_of(&m.to_string(), &skill);
        assert_eq!(got.len(), 202, "{got:#?}");
        let (manifest, skills) = got.split_at(101);
        for (part, start, what) in [
            (manifest, "tehas-plugin.json: ", "tehas-plugin.json"),
            (
                skills,
                "skill \"skills/grill/SKILL.md\": ",
                "the skills' files",
            ),
        ] {
            assert!(
                part[..100].iter().all(|l| l.starts_with(start)),
                "{part:#?}"
            );
            assert_eq!(part[100], format!("{what}: {MORE}"));
        }
    }

    /// Counted, not measured: the text of a path is made for a warning alone,
    /// and 64 KiB of a long name over thousands of elements has none.
    #[test]
    fn the_path_of_a_field_is_made_only_for_a_warning() {
        let of = |last: &str| {
            let (key, zeros) = ("k".repeat(32_000), "0,".repeat(16_000));
            PLACED.with(|n| n.set(0));
            let got = marks_of(&format!("{{\"{key}\":[{zeros}\"{last}\"]}}"), "");
            (got.len(), PLACED.with(|n| n.get()))
        };
        assert_eq!(of("x"), (0, 0), "warnings, and paths made");
        assert_eq!(of("\u{ad}\u{200d}"), (2, 2), "warnings, and paths made");
    }

    /// A real repository of the plugin with one commit made of raw objects,
    /// so that it can hold what git itself would not write.
    pub struct Planted {
        pub home: TestDir,
        pub commit: String,
    }

    /// The entries of a tree: mode, name and object.
    type Tree<'a> = Vec<(&'a str, String, String)>;

    impl Planted {
        /// `root` gives the entries beside the manifest.
        pub fn new(name: &str, root: fn(&Path) -> Tree<'static>) -> Planted {
            Planted::of(name, &manifest(""), root)
        }

        pub fn of(name: &str, m: &str, root: fn(&Path) -> Tree<'static>) -> Planted {
            let home = TestDir::new(name);
            let repo = dir(&home, "floorplan").join("repo.git");
            init(&mut super::super::exec::Host, &repo.display().to_string()).unwrap();
            let mut all = root(&repo);
            all.push((
                "100644",
                MANIFEST.into(),
                object(&repo, "blob", m.as_bytes()),
            ));
            let who = "t <t@example.invalid> 1700000000 +0000";
            let text = format!(
                "tree {}\nauthor {who}\ncommitter {who}\n\nx\n",
                tree(&repo, all)
            );
            let commit = object(&repo, "commit", text.as_bytes());
            Planted { home, commit }
        }

        fn read(&self, x: &mut dyn Exec, time: Duration) -> Result<Reading, Unread> {
            let time = Time {
                read: time,
                until: None,
            };
            read_in(x, &self.home, ("floorplan", &self.commit), time)
        }
    }

    fn object(repo: &Path, kind: &str, bytes: &[u8]) -> String {
        use std::io::Write;
        use std::process::Stdio;
        let mut git = tehas_core::testing::git()
            .arg("-C")
            .arg(repo)
            .args(["hash-object", "-w", "--literally", "--stdin", "-t", kind])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        git.stdin.take().unwrap().write_all(bytes).unwrap();
        let out = git.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn tree(repo: &Path, mut entries: Tree) -> String {
        entries.sort_by(|a, b| a.1.cmp(&b.1));
        tree_as_given(repo, entries)
    }

    fn tree_as_given(repo: &Path, entries: Tree) -> String {
        let mut bytes = Vec::new();
        for (mode, name, of) in entries {
            bytes.extend_from_slice(format!("{mode} {name}\0").as_bytes());
            let hex = |n: usize| u8::from_str_radix(&of[n..n + 2], 16).unwrap();
            bytes.extend((0..of.len()).step_by(2).map(hex));
        }
        object(repo, "tree", &bytes)
    }

    /// `leaf` named 50 times in a folder, that one 50 times in the next, and
    /// so on: 50 to the 8th of them.
    fn nested(repo: &Path, leaf: (&'static str, String)) -> Tree<'static> {
        let (mut mode, mut of) = leaf;
        for _ in 0..8 {
            let entries = (0..50).map(|n| (mode, format!("folder-{n:02}"), of.clone()));
            of = tree(repo, entries.collect());
            mode = "40000";
        }
        vec![(mode, "a".into(), of)]
    }

    /// Names without end.
    pub fn many_named(repo: &Path) -> Tree<'static> {
        nested(repo, ("100644", object(repo, "blob", b"x")))
    }

    /// Folders without end, and not one name.
    fn many_walked(repo: &Path) -> Tree<'static> {
        nested(repo, ("40000", object(repo, "tree", b"")))
    }

    #[test]
    fn a_commit_whose_folders_are_walked_for_ever_ends_in_its_time() {
        let p = Planted::new("plugin-walked", many_walked);
        let objects = dir(&p.home, "floorplan").join("repo.git/objects");
        let sizes = fs::read_dir(objects).unwrap().flatten().filter_map(|d| {
            let files = fs::read_dir(d.path()).ok()?.flatten();
            Some(files.map(|f| f.metadata().unwrap().len()).sum::<u64>())
        });
        assert!(sizes.sum::<u64>() < 16 << 10, "it is small");
        let begun = Instant::now();
        let r = p.read(&mut super::super::exec::Host, Duration::from_secs(2));
        assert_eq!(r.unwrap_err(), Unread::Late);
        assert!(begun.elapsed() < Duration::from_secs(20));
    }

    /// git lists a tree in the order it was written in, and here another file
    /// stands between the two.
    #[test]
    fn two_files_of_one_path_are_found_with_another_between_them() {
        let p = Planted::new("plugin-twice-apart", |repo| {
            let file = object(repo, "blob", b"export {};\n");
            let of = |n: &str| ("100644", n.to_string(), file.clone());
            let same = tree_as_given(repo, ["a.js", "b.js", "a.js"].map(of).to_vec());
            vec![("40000", "dist".into(), same)]
        });
        let r = p.read(&mut super::super::exec::Host, READ_TIME).unwrap();
        assert_eq!(
            r.refusals,
            [r#"the commit holds "dist/a.js" more than once"#]
        );
    }

    /// Counts the texts git is asked for.
    struct Texts(usize);

    impl Exec for Texts {
        fn run(&mut self, cmd: &Cmd) -> Done {
            self.0 += usize::from(cmd.line().contains("cat-file blob"));
            super::super::exec::Host.run(cmd)
        }
    }

    #[test]
    fn a_path_that_a_commit_holds_many_times_over_is_not_read() {
        let p = Planted::new("plugin-twice", |repo| {
            let file = object(repo, "blob", b"export {};\n");
            let same = (0..500).map(|_| ("100644", "a.js".to_string(), file.clone()));
            let same = tree(repo, same.collect());
            vec![("40000", "dist".into(), same)]
        });
        let mut x = Texts(0);
        let r = p.read(&mut x, READ_TIME).unwrap();
        assert_eq!(
            r.refusals,
            [r#"the commit holds "dist/a.js" more than once"#]
        );
        assert_eq!((x.0, r.dist_files.len()), (1, 0), "the manifest alone");
    }

    #[test]
    fn a_dist_of_too_many_files_or_bytes_is_refused_and_not_all_read() {
        let names: Vec<String> = (0..=DIST_FILES_MAX)
            .map(|n| format!("dist/{n}.css"))
            .collect();
        let vetted = |names: &[String], each: usize| {
            let m = manifest::read(manifest("").as_bytes(), "floorplan").unwrap();
            let mut r = Reading {
                manifest: Some(m),
                text: manifest(""),
                ..Reading::default()
            };
            let mut read = 0;
            let mut file = |_: &str, _: u64| {
                read += 1;
                Ok(Some(vec![b' '; each]))
            };
            vet_dist(&mut r, &mut file, names).unwrap();
            (r.refusals.last().cloned().unwrap_or_default(), read)
        };
        assert_eq!(
            vetted(&names, 1),
            ("dist/ has over 10000 files".to_string(), 0)
        );
        let (why, read) = vetted(&names[..40], 8 << 20);
        assert_eq!((why.as_str(), read), ("dist/ has over 134217728 bytes", 17));
        assert!(!vetted(&names[1..], 1).0.starts_with("dist/ has over"));
    }

    #[test]
    fn the_refusals_said_of_a_commit_are_bounded() {
        let files: Vec<String> = (0..300).map(|n| format!("d{n}/.gitattributes")).collect();
        let m = manifest("");
        let mut all = vec![("tehas-plugin.json", m.as_str())];
        all.extend(files.iter().map(|f| (f.as_str(), "")));
        let (home, mut x) = good("plugin-many-refusals", &all);
        let r = read(&mut x, &home, "floorplan", C).unwrap();
        assert_eq!(r.refusals.len(), REFUSALS_MAX + 1);
        assert_eq!(
            r.refusals[REFUSALS_MAX],
            "it breaks more rules than are listed here"
        );
    }

    /// The shape of the adapter this release ships, and of a plugin with a
    /// view and a skill: read from a real commit, each file of `dist/` and
    /// what vetting makes of them are what they are without git.
    #[test]
    fn an_ordinary_plugin_reads_as_its_files_say() {
        const FILES: [(&str, &str); 4] = [
            ("adapter.wasm", "\0asm\u{d}\0\u{1}\0"),
            ("map.html", "<!doctype html><p>x</p>\n"),
            ("operations.json", "{}\n"),
            ("routes.json", "{}\n"),
        ];
        let root = |repo: &Path| {
            let of = |n: usize| {
                (
                    "100644",
                    FILES[n].0.to_string(),
                    object(repo, "blob", FILES[n].1.as_bytes()),
                )
            };
            let wasm = ("40000", "wasm".to_string(), tree(repo, vec![of(0)]));
            let view = ("40000", "view".to_string(), tree(repo, vec![of(1)]));
            let dist = tree(repo, vec![wasm, view, of(2), of(3)]);
            let skill = GRILL.replace("description", "name: grill\ndescription");
            let skill = object(repo, "blob", skill.as_bytes());
            let grill = tree(repo, vec![("100644", "SKILL.md".into(), skill)]);
            let skills = tree(repo, vec![("40000", "grill".into(), grill)]);
            vec![
                ("40000", "dist".into(), dist),
                ("40000", "skills".into(), skills),
            ]
        };
        let adapter = serde_json::json!({"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "GitHub",
            "kind": "adapter", "runtime": "component", "asks": [],
            "origins": {"api": {"url": "https://api.example.com", "credential": true, "methods": ["GET"], "body": "none"}},
            "adapter": {"world": manifest::adapter_world("2.0.0"), "component": "dist/wasm/adapter.wasm",
                "realms": ["code-host"], "ports": ["status"], "credential": "github"}});
        let mut viewed: Value = serde_json::from_str(&skills_manifest()).unwrap();
        viewed["asks"] = serde_json::json!(["skill:grill", "view:map"]);
        viewed["views"] =
            serde_json::json!([{"id": "map", "entry": "dist/view/map.html", "open": "dock"}]);
        for m in [adapter.to_string(), viewed.to_string()] {
            let p = Planted::of("plugin-ordinary", &m, root);
            let r = read(
                &mut super::super::exec::Host,
                &p.home,
                "floorplan",
                &p.commit,
            )
            .unwrap();
            let read = manifest::read(m.as_bytes(), "floorplan").unwrap();
            let files = [
                ("dist/operations.json", 2),
                ("dist/routes.json", 3),
                ("dist/view/map.html", 1),
                ("dist/wasm/adapter.wasm", 0),
            ];
            let files = files.map(|(p, n)| (p.to_string(), FILES[n].1.as_bytes().to_vec()));
            let vetted = dist::vet(&read, &files, tehas_core::plugin::hosts::shipped());
            assert_eq!(r.dist_files, files);
            assert_eq!(
                (r.dist_sha256, r.refusals),
                (Some(vetted.sha256), vetted.refusals)
            );
            assert_eq!(r.manifest, Some(read));
            assert_eq!(r.sha256, sha256(m.as_bytes()));
            assert_eq!((r.unseen, r.notes), (vec![], vec![]));
        }
    }
}
