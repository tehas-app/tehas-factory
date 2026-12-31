//! What stands between an approved start and its container, in three steps of
//! `tehas-cycle work` (src/work.rs). It holds the issue's text, fetches its
//! attachments and says what a cycle was not given between them, and each
//! refusal keeps its place in that order.
//!
//!   check   the bot's identity, the variables of the container, what the image
//!           supports. Nothing is moved or fetched before it passes.
//!   tree    a fresh workspace, the product's gate, the push check, the
//!           product's install step, the code index and the container's mounts.
//!   record  the cycle's image and settings on its record, and the words of the
//!           docker run, which the watch is given.
//!
//! What one step works out for the next is in state/cycles/<issue>.prepared,
//! under the issue's lock. It holds names of variables, not their values.
//!
//! A stop does not end the step in hand. It goes on with the command it is in
//! and starts no other once a stop came ([`Stop`]), so a stop costs one command.
//!
//! The workspace is $TEHAS_HOME/work/<name>-<issue>, a fresh clone for every
//! cycle. One a stopped cycle left may hold the only copy of commits that were
//! never pushed: it is moved aside, not removed, no container is given it and
//! the host runs nothing in it. The host runs git only in a tree no container
//! has touched.

use crate::start::{self, is_record, record_value};
use crate::{caps, conflict, host, ran_with};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tehas_core::cycle_notes::Note;
use tehas_core::driver::Driver;
use tehas_core::exit::work::{NOT_STARTED, NO_PUSH};
use tehas_core::git_call;
use tehas_core::home::{Home, State};
use tehas_core::install::{self, Step};
use tehas_core::issue_folders::{self, Folders, Right, Wait};
use tehas_core::left_containers::{self, Whose};
use tehas_core::models;
use tehas_core::refresh::Request;
use tehas_core::sandbox::{self, Identity, Kind, Paths, DOCKER, HANDOFF_SECONDS};
use tehas_core::slice::{self, Load};
use tehas_core::verb::{End, Verb};
use tehas_core::{call, lock, opened_changes, time};
use tehas_forge_supervise::rules::{Merging, Why};

/// What of the protocol a killed cycle leaves as its evidence.
const EVIDENCE: [&str; 7] = ["cid", "oom", "forks", "stalled", "timed", "signal", "disk"];

const PROTOCOL: [&str; 15] = [
    "cid",
    "oom",
    "forks",
    "stalled",
    "timed",
    "signal",
    "disk",
    "result.json",
    "progress.json",
    "runner_exit",
    "status",
    "nostart",
    "nostart.new",
    "runner_exit.new",
    "status.new",
];

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// A word of one line a program printed, as `$(...)` gives it.
fn printed(mut cmd: Command) -> String {
    let out = cmd.stderr(Stdio::inherit()).stdin(Stdio::null()).output();
    out.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .trim_end_matches('\n')
            .to_string()
    })
    .unwrap_or_default()
}

fn git_identity(field: &str) -> String {
    git_call::global(field, Stdio::inherit())
}

/// The exit status of a start that was stopped: 128 plus TERM.
pub const STOPPED: i32 = 143;

/// A TERM, INT or HUP that came to tehas work, as its handlers set it, and
/// the number of the last one.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>, Arc<AtomicUsize>);

impl Stop {
    /// The flag the signal handlers set and the watch reads.
    pub fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }

    /// The number of the signal that came last, 0 before one.
    pub fn which(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.1)
    }

    /// Whether a stop came, said when it did.
    pub fn came(&self) -> bool {
        let came = self.0.load(Ordering::SeqCst);
        if came {
            eprintln!("tehas work: stopped, not going on with the start");
        }
        came
    }
}

/// The rule of AGENTS.md: a run with a bound, as timeout runs it.
fn bounded(grace: u64, wait: u64, words: &[String]) -> Command {
    let mut cmd = Command::new("timeout");
    cmd.args(["-k", &grace.to_string(), &wait.to_string()]);
    cmd.args(words);
    cmd.stdin(Stdio::null());
    cmd
}

/// The same for a call whose words are read: it comes back at its bound, also when
/// something that the program started still holds its output.
fn read(grace: u64, wait: u64, words: &[String]) -> call::Ran {
    let mut cmd = Command::new(&words[0]);
    cmd.args(&words[1..]);
    call::read_grace(cmd, Duration::from_secs(wait), Duration::from_secs(grace))
}

fn code(status: std::io::Result<std::process::ExitStatus>) -> i32 {
    status.ok().and_then(|s| s.code()).unwrap_or(127)
}

/// The path of the workspace on the host.
fn tree_of(issue: u64) -> String {
    format!("{}-{issue}", env("TEHAS_WORK_DIR"))
}

fn write_state(file: &Path, state: &Value) -> bool {
    let wrote = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(file)
        .and_then(|mut f| f.write_all(state.to_string().as_bytes()));
    wrote.is_ok()
}

fn read_state(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn list(state: &Value, key: &str) -> Vec<String> {
    let items = state.get(key).and_then(Value::as_array);
    items
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
        .collect()
}

/// pi-rukas ends a headless run after 6 hours by itself (its DEFAULT_WEDGE_MS), as
/// `driver-wedged` and without the run's own result, and no setting of it moves that.
const RUNNER_SECONDS: u64 = 21600;

/// The deadline of a cycle, in seconds since the epoch: the time after which it
/// starts no new step and parks. It counts from `limit`, and from the runner's own
/// end when that is sooner. None when the limit leaves no room for the handoff
/// before it.
pub fn deadline(now: i64, limit: u64) -> Option<i64> {
    let limit = limit.min(RUNNER_SECONDS);
    (HANDOFF_SECONDS < limit).then(|| now + limit as i64 - HANDOFF_SECONDS as i64)
}

/// The flags of the runner. A refresh passes --continue-pr: the cycle checks out
/// the issue's open pull request and pushes to the same branch. A restart passes
/// no --restart: every cycle is a fresh clone, so a lean run never finds the
/// finished record the flag supersedes, and the runner refuses it together
/// with --continue-pr. The dispatcher takes needs-human-attention off a lean
/// start itself. The never-takes check stays as the guard of a flag tehas
/// should never pass. `base` is the branch the cycle starts from, and its pull
/// request goes into: told none, the runner takes the default branch that the
/// code host names, which can be another. A refresh is told none: its pull
/// request is open and has its base.
fn run_flags(limit: u64, restart: bool, refresh: bool, driver: Driver, base: &str) -> Vec<String> {
    let mut flags = vec![
        "--timeout".to_string(),
        limit.div_ceil(60).to_string(),
        "--json".to_string(),
    ];
    if restart && !driver.never_takes().contains(&"--restart") {
        flags.push("--restart".to_string());
    }
    if refresh {
        flags.push("--continue-pr".to_string());
    } else {
        flags.extend(["--base".to_string(), base.to_string()]);
    }
    flags
}

/// What `prepare check` is given.
pub struct Check {
    pub issue: u64,
    pub file: PathBuf,
    pub record: String,
    pub restart: bool,
    pub driver: Driver,
    /// The branch the cycle starts from, where its pull request goes.
    pub base: String,
    /// state/cycles/<issue>.lean-refused: left when the image cannot run lean.
    pub lean_note: PathBuf,
    /// state/cycles/<issue>.refused: why the check refused the start, for the
    /// park (src/host.rs says its lines).
    pub refused_note: PathBuf,
    pub caps_wait: u64,
    pub console: String,
    /// The limits and the security options of the slice.
    pub words: Vec<String>,
    /// How long docker may take to end a container that outlived its cycle.
    pub stop_wait: u64,
    pub stop: Stop,
}

/// The cycle's scratch made empty and mounted at /tmp. Err is the path that
/// could not be made, or that the folder of the workspaces has already.
fn scratch(c: &Check, security: &mut Vec<String>) -> Result<(), String> {
    let dir = env("TEHAS_SCRATCH_DIR");
    if dir.is_empty() {
        return Ok(());
    }
    let name = crate::scratch::name(&env("TEHAS_WORK_DIR"), c.issue);
    let unmade = || format!("{}/{name}", dir.trim_end_matches('/'));
    if Folders::of(&env("TEHAS_WORK_DIR"), &dir, c.issue)
        .scratch()
        .is_none()
    {
        eprintln!("tehas work: the scratch {} is a workspace, or has them or the factory's home in it: give TEHAS_SCRATCH_DIR a folder of its own", unmade());
        return Err(unmade());
    }
    let out = Command::new(&c.console)
        .args(["clean", "scratch", &dir, &name])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|_| unmade())?;
    if !out.status.success() {
        return Err(unmade());
    }
    let path = String::from_utf8_lossy(&out.stdout);
    security.truncate(security.len().saturating_sub(2));
    security.extend([
        "-v".to_string(),
        format!("{}:/tmp", path.trim_end_matches('\n')),
    ]);
    Ok(())
}

/// A 78 of the check, with its cause left for the report: standard error goes
/// to the run log only.
fn refuse(c: &Check, cause: &str) -> i32 {
    let _ = fs::write(&c.refused_note, cause);
    78
}

/// The mark of a line of a `caps-lacking` note for a flag tehas passed that the
/// driver never takes ([`Driver::never_takes`]): a fault of tehas, not of the
/// image.
const NEVER_TAKEN: &str = "never-taken ";

/// The lines of an unsupported answer, each flag the driver never takes marked
/// with [`NEVER_TAKEN`].
fn mark_never_taken(lacking: &str, driver: Driver) -> String {
    lacking
        .lines()
        .map(|l| match l.strip_prefix("the flag ") {
            Some(f) if driver.never_takes().contains(&f) => format!("{NEVER_TAKEN}{l}\n"),
            _ => format!("{l}\n"),
        })
        .collect()
}

/// What a park says of the note [`refuse`] left.
#[derive(Debug, PartialEq, Eq)]
pub struct Refused {
    /// The sentences of the park.
    pub said: String,
    /// A few words of why, for the factory's line.
    pub short: String,
    /// Tehas passed what the driver never takes.
    pub fault: bool,
}

impl Refused {
    fn of(said: String, short: &str) -> Refused {
        Refused {
            said,
            short: short.to_string(),
            fault: false,
        }
    }
}

/// A path as TEHAS_SCRATCH_DIR and a scratch name make it: absolute, of
/// letters, digits and `/._-`, with no `..`.
fn scratch_path(p: &str) -> bool {
    p.starts_with('/')
        && p.len() <= 300
        && !p.contains("..")
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
}

/// The note of a start that stopped because `state/account-ids` is there and
/// cannot be read.
pub const IDS_UNREADABLE: &str = "account-ids-unreadable";

/// The note of a start that stopped because docker did not say that no container of
/// the issue is left.
const CONTAINER_LEFT: &str = "container-left";

/// The words a park says of the note [`refuse`] left, or None when the text is
/// not one. Only words the check wrote are said, each line checked again.
pub fn refused_said(text: &str) -> Option<Refused> {
    let mut lines = text.lines();
    let first = lines.next()?;
    if first == IDS_UNREADABLE {
        let file = tehas_core::accounts::FILE;
        return Some(Refused::of(
            format!("`{file}` on the host cannot be read, so tehas work read nothing of the issue. The run log on the host has the line that says what to repair."),
            &format!("{file} cannot be read"),
        ));
    }
    if first == CONTAINER_LEFT {
        return Some(Refused::of("Docker on the host did not say that every container of this issue is gone. One may still be at work in the workspace, so tehas work touched nothing of the issue. The run log on the host names the container, or says that docker did not answer. Once docker answers and none is left, the issue can start again.".into(), "docker did not say that every container of the issue is gone"));
    }
    if first == "tree-not-ours" {
        return Some(Refused::of("The directory that holds the workspaces exists and was not made by tehas, so tehas work did not touch it.".into(), "the directory of the workspaces is not tehas's"));
    }
    if let Some(path) = first.strip_prefix("scratch-unmade ") {
        // The path stays on the host: the issue can be read by everybody, and a path that
        // cannot be used can be an address or a secret that stands in the wrong setting.
        return scratch_path(path).then(|| {
            Refused::of(
                "The cycle's scratch below `TEHAS_SCRATCH_DIR` could not be emptied and made, so no container was started. A folder that is not there, or something in it that the factory's account cannot remove, such as a directory of another account, stops every start of this issue until it is put right on the host. The run log on the host names the folder, in the line `tehas clean: ... could not be made`.".into(),
                "the cycle's scratch could not be made",
            )
        });
    }
    if let Some(rc) = first.strip_prefix("caps-unreadable ") {
        let ok = !rc.is_empty() && rc.len() <= 3 && rc.bytes().all(|b| b.is_ascii_digit());
        return ok.then(|| {
            Refused::of(
                format!("The sandbox image gave no `--capabilities` answer that tehas could read (exit {rc})."),
                "the sandbox image gave no capabilities answer",
            )
        });
    }
    if let Some(rc) = first.strip_prefix("install-failed ") {
        return install_said(rc, lines.next());
    }
    if first == "install-lacks" {
        let tools: Vec<String> = lines
            .filter(|l| {
                !l.is_empty()
                    && l.len() <= 40
                    && l.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            })
            .take(10)
            .map(|l| format!("`{l}`"))
            .collect();
        if tools.is_empty() {
            return None;
        }
        let tools = tools.join(", ");
        return Some(Refused::of(
            "Rebuild the sandbox image with it, then retry.".into(),
            &format!("the product's install failed: the sandbox image has no {tools}"),
        ));
    }
    if first != "caps-lacking" {
        return None;
    }
    let (mut lacks, mut never) = (Vec::new(), Vec::new());
    for l in lines
        .filter(|l| {
            !l.is_empty()
                && l.len() <= 200
                && l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" ._,-".contains(&b))
        })
        .take(20)
    {
        match l.strip_prefix(NEVER_TAKEN) {
            Some(rest) if !rest.is_empty() => never.push(format!("`{rest}`")),
            Some(_) => {}
            None => lacks.push(format!("`{l}`")),
        }
    }
    let mut said = Vec::new();
    if !never.is_empty() {
        said.push(format!(
            "Tehas passed what this driver never takes: {}. That is a fault in tehas, not in the sandbox image or the issue.",
            never.join(", ")
        ));
    }
    if !lacks.is_empty() {
        said.push(format!(
            "The sandbox image does not support what this cycle is given: {}.",
            lacks.join(", ")
        ));
    }
    if said.is_empty() {
        return None;
    }
    let fault = !never.is_empty();
    Some(Refused {
        said: said.join(" "),
        short: if fault {
            "tehas passed a flag the driver never takes"
        } else {
            "the sandbox image lacks what it was given"
        }
        .to_string(),
        fault,
    })
}

/// The words of an `install-failed <rc>` note, with Docker's refusal of the
/// CPU quota when its second line is `docker-cpus <asked> <counted>`.
fn install_said(rc: &str, cpus: Option<&str>) -> Option<Refused> {
    let digits = |w: &str| !w.is_empty() && w.len() <= 3 && w.bytes().all(|b| b.is_ascii_digit());
    if !digits(rc) {
        return None;
    }
    let refused = cpus
        .and_then(|l| l.strip_prefix("docker-cpus "))
        .and_then(|l| l.split_once(' '))
        .filter(|(asked, counted)| {
            asked
                .split_once('.')
                .is_some_and(|(a, b)| digits(a) && b.len() == 2 && digits(b))
                && digits(counted)
        });
    Some(match refused {
        Some((asked, counted)) => Refused::of(
            "The Docker daemon counts the CPUs the host had when it started: restart it on the host, then retry.".into(),
            &format!("the product's install failed: docker refused --cpus {asked}, it counts {counted} CPUs"),
        ),
        None if matches!(rc, "124" | "137") => Refused::of(
            "The run log on the host holds what it printed.".into(),
            &format!("the product's install did not end within {}s", install::WAIT),
        ),
        None => Refused::of(
            "The run log on the host holds its last lines.".into(),
            &format!("the product's install failed (exit {rc})"),
        ),
    })
}

/// The CPUs Docker said it counts when it refused a container's `--cpus`:
/// "range of CPUs is from 0.01 to 16.00, as there are only 16 CPUs available".
fn docker_counted(said: &str) -> Option<u64> {
    said.lines().find_map(|l| {
        let (_, rest) = l.split_once("as there are only ")?;
        let n = rest.strip_prefix(char::is_whitespace).unwrap_or(rest);
        let (n, tail) = n.split_once(' ')?;
        tail.starts_with("CPUs available")
            .then(|| n.parse().ok())
            .flatten()
    })
}

/// The first step. Its exit status.
pub fn check(c: &Check) -> i32 {
    let (name, email) = (git_identity("user.name"), git_identity("user.email"));
    if name.is_empty() || email.is_empty() {
        let mut id = Command::new("id");
        id.arg("-un");
        eprintln!(
            "tehas work: git user.name and user.email are not set for {}",
            printed(id)
        );
        return 64;
    }
    let Some((limits, security)) = slice::split(&c.words) else {
        eprintln!("tehas work: the container limits could not be made, not starting");
        return 78;
    };
    let mut security = security.to_vec();
    let work = env("TEHAS_WORK_DIR");
    let who = Identity {
        tree: &work,
        name: &name,
        email: &email,
    };
    let kind = Kind::Cycle;
    let mut vars =
        match sandbox::env_options(kind, &who, &sandbox::ensemble(kind), &sandbox::tokens()) {
            Ok(vars) => vars,
            Err(why) => {
                eprintln!("tehas work: {why}, not starting a cycle");
                return 78;
            }
        };
    let hosts = match sandbox::network(&env("PI_ENSEMBLE_HOST_ALIASES")) {
        Ok(hosts) => hosts,
        Err(why) => {
            eprintln!("tehas work: {why}, not starting a cycle");
            return 78;
        }
    };
    // Before the first thing of the issue is touched: its scratch is the /tmp of a
    // container that may still be there.
    let works = Path::new(&work).parent().unwrap_or(Path::new(""));
    if let Err(why) = end_outlived(DOCKER, c.issue, works, c.stop_wait) {
        eprintln!(
            "tehas work: {why}, so nothing of #{} was touched, not starting a cycle",
            c.issue
        );
        return refuse(c, CONTAINER_LEFT);
    }
    if c.stop.came() {
        return STOPPED;
    }
    if let Err(path) = scratch(c, &mut security) {
        return refuse(c, &format!("scratch-unmade {path}\n"));
    }
    let Some(verify) = slice::verify(limits, &Load::from_env()) else {
        eprintln!("tehas work: the container limits could not be made, not starting");
        return 78;
    };
    let limit: u64 = env("TEHAS_WORK_TIMEOUT").parse().unwrap_or(0);
    let child: u64 = env("TEHAS_CHILD_TIMEOUT").parse().unwrap_or(0);
    let image = env("PI_ENSEMBLE_IMAGE");
    // What the image supports, asked before anything is moved or fetched, and
    // checked below, once everything the cycle is given is known.
    let asked = read(10, c.caps_wait, &sandbox::capabilities(&image));
    let (caps_rc, answer) = (asked.code(), asked.out);
    // No step starts after the deadline: the cycle parks with a handoff instead.
    // The one driver names its two features its own way.
    let (channel, by_deadline) = ("leanHandoffHost", " leanDeadline");
    let mut features = channel.to_string();
    let last = deadline(time::now(), limit);
    if limit > RUNNER_SECONDS {
        say(&format!(
            "tehas work: TEHAS_WORK_TIMEOUT is {limit}s, but pi-rukas ends a run after 6 hours by itself: the cycle's deadline counts from {RUNNER_SECONDS}s"
        ));
    }
    match last {
        Some(_) => features.push_str(by_deadline),
        None => say(&format!(
            "tehas work: the time limit of {limit}s leaves no room for a deadline before it, the cycle has none"
        )),
    }
    let last = last.map(|s| s * 1000);
    vars.extend(sandbox::cycle_variables(&verify.to_string(), child, last));
    // Whether the image's runner reads a retry's comments, for the boxes of a
    // park of this cycle; the polyfill's label is read with the record. The
    // polyfill does not reach the repeat-park guard, so a comments retry it
    // alone carries runs without the guard where the image takes that input.
    let native = caps_rc == 0 && caps::mode(&answer, "issueComments", None).0 == "native";
    let guard = "PI_ENSEMBLE_REPEAT_PARK";
    let unguard = !native
        && crate::gives::comments_retry(&c.record)
        && caps::unsupported(&answer, c.driver.verb(), "", guard, "").as_deref() == Some("");
    let tree = tree_of(c.issue);
    let works = Path::new(&tree).parent().unwrap_or(Path::new(""));
    if works.exists() && !works.join(".tehas-workspaces").is_file() {
        eprintln!(
            "tehas work: {} exists and was not made by tehas, not touching it",
            works.display()
        );
        return refuse(c, "tree-not-ours\n");
    }
    let rec = is_record(&c.record)
        .then(|| record_value(Path::new(&c.record)))
        .flatten();
    let how = rec.as_ref().and_then(|r| r.get("how"));
    let refresh = how.and_then(Value::as_str) == Some("refresh");
    // A refresh on an image that cannot verify its merge is first asked
    // whether it conflicts (src/conflict.rs).
    let judge = refresh && caps::mode(&answer, conflict::VERIFIES_MERGE, None).0 != "native";
    let refresh_of = rec
        .as_ref()
        .and_then(|r| r.get("refresh_of"))
        .filter(|_| judge)
        .map(|of| json!({"pr": of.get("pr"), "head": of.get("head_sha")}))
        .unwrap_or(Value::Null);
    // Every refresh works on its pull request's branch, which may have started
    // beyond the workspace's depth: the tree step deepens it to hold that start.
    let continues = rec
        .as_ref()
        .filter(|_| refresh)
        .and_then(|r| r.get("refresh_of"))
        .map(|of| {
            json!({"pr": of.get("pr"), "head": of.get("head_sha"), "base": of.get("base_sha")})
        })
        .unwrap_or(Value::Null);
    // A refresh is refused below unless the image lists --continue-pr for
    // work-lean. A restart passes no flag (run_flags).
    let flags = run_flags(limit, c.restart, refresh, c.driver, &c.base);
    let verb = c.driver.verb();
    let mut names = String::new();
    for word in vars.iter().filter(|w| w.starts_with("PI_ENSEMBLE_")) {
        names.push(' ');
        names.push_str(word.split('=').next().unwrap_or(word));
    }
    if env("TEHAS_WORK_IMAGES") == "1" || crate::gives::comments_given(&c.record) {
        names.push_str(" PI_ENSEMBLE_EXTRA_IMAGE_DIRS");
    }
    let mut lacking = (caps_rc == 0)
        .then(|| caps::unsupported(&answer, verb, &flags.join(" "), &names, &features))
        .flatten();
    // An input the runner does not list passes when a polyfill the image
    // carries declares it. The labels are asked only then.
    if lacking.as_deref().is_some_and(|l| l.contains("the input ")) {
        let declared = caps::polyfill_inputs(&answer, &crate::gives::image_labels(&image));
        let kept: Vec<&str> = names
            .split(' ')
            .filter(|n| match declared.iter().find(|(i, _)| i == n) {
                Some((i, p)) => {
                    eprintln!("tehas work: the input {i} is read by the polyfill {p} of {image}");
                    false
                }
                None => true,
            })
            .collect();
        lacking = caps::unsupported(&answer, verb, &flags.join(" "), &kept.join(" "), &features);
    }
    let Some(lacking) = lacking else {
        eprintln!(
            "tehas work: {image} gave no --capabilities answer (exit {caps_rc}), not starting a cycle"
        );
        return refuse(c, &format!("caps-unreadable {caps_rc}\n"));
    };
    if !lacking.trim_end_matches('\n').is_empty() {
        eprintln!(
            "tehas work: {image} does not support what this cycle is given, not starting a cycle:"
        );
        // tehasbot cycle parks a start that never ran.
        let _ = fs::File::create(&c.lean_note);
        eprintln!("    (driver lean, {verb})");
        let lacking = mark_never_taken(&lacking, c.driver);
        for line in lacking.lines() {
            match line.strip_prefix(NEVER_TAKEN) {
                Some(l) => eprintln!(
                    "    {l} (tehas passed it, and {verb} never takes it: a fault of tehas, not of the image)"
                ),
                None => eprintln!("    {line}"),
            }
        }
        return refuse(c, &format!("caps-lacking\n{lacking}"));
    }
    // A workaround the instance carries for a pi-rukas defect ends with the
    // release that fixes it.
    let expired = caps::expired(&answer, &env("TEHAS_RUKAS_WORKAROUNDS"));
    if !expired.is_empty() {
        eprintln!(
            "tehas work: TEHAS_RUKAS_WORKAROUNDS names a workaround this image no longer needs, not starting a cycle:"
        );
        for line in expired {
            eprintln!("    {line}");
        }
        eprintln!(
            "    Remove the setting and its entry from {}/instance.env.",
            env("TEHAS_INSTANCE_DIR")
        );
        return 78;
    }
    if c.stop.came() {
        return STOPPED;
    }
    let state = json!({"limits": limits, "security": security, "env": vars,
        "hosts": hosts, "flags": flags, "verb": verb,
        "comments": {"native": native, "unguard": unguard}, "refresh": refresh_of,
        "continues": continues});
    if !write_state(&c.file, &state) {
        eprintln!("tehas work: could not prepare the sandbox, not starting a cycle");
        return 78;
    }
    0
}

/// What `prepare tree` is given.
pub struct Tree {
    pub issue: u64,
    pub file: PathBuf,
    pub branch: String,
    pub log: PathBuf,
    pub push_wait: u64,
    pub console: String,
    pub stop: Stop,
    /// The handles the no cycle comment is a note through where the
    /// operator's adapter serves them; none says it by gh.
    pub notes: Option<crate::apply::HandlesOf>,
}

/// The file or directory of the protocol beside `path`, its name run on.
fn on(path: &Path, end: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(end);
    PathBuf::from(s)
}

/// The words of a `docker run` with the name of a container that works in the clone of a
/// start of `issue`.
fn named(issue: u64, mut words: Vec<String>) -> Vec<String> {
    let name = sandbox::helper_container(issue, std::process::id());
    let after = words.iter().position(|w| w == "--rm").map_or(0, |i| i + 1);
    words.splice(after..after, ["--name".to_string(), name]);
    words
}

/// How long docker may take to end a container that a start of this very process left.
const HELPER_ENDED: u64 = 30;

/// The clone of this start, under a name of its own until its container is about to
/// run: the last workspace stays at its place until then, so a start that is refused
/// or cut off has not touched it.
pub struct Starting {
    docker: String,
    issue: u64,
    folders: Folders,
    lock: PathBuf,
    clone: PathBuf,
    aside: PathBuf,
}

impl Starting {
    pub fn new(home: &Path, issue: u64) -> Starting {
        let folders = Folders::of(&env("TEHAS_WORK_DIR"), &env("TEHAS_SCRATCH_DIR"), issue);
        let now = u64::try_from(time::now()).unwrap_or(1);
        let (clone, aside) = folders.of_a_start(now);
        Starting {
            docker: DOCKER.to_string(),
            issue,
            folders,
            lock: Home::new(home).cycle_note(issue, Note::Lock),
            clone,
            aside,
        }
    }

    fn right(&self) -> Result<Right, String> {
        issue_folders::ask(&self.docker, &self.folders, &self.lock, Wait::USUAL)
            .map_err(|why| why.to_string())
    }

    /// Ends what a helper of a start left: a mount follows its folder through a rename, so
    /// one would go on in the workspace. Err: why it is not known that none is left.
    fn end_left(&self) -> Result<(), String> {
        let works = self.folders.workspace().parent().unwrap_or(Path::new(""));
        end_outlived(&self.docker, self.issue, works, HELPER_ENDED)
    }

    /// The clone at the tip the product checkout last fetched for the branch, and a
    /// state folder that is not there yet. pi-rukas writes the names into the clone, and
    /// a product needs no .gitignore lines for them.
    fn make(&self, branch: &str, depth: u32) -> Result<(), String> {
        let works = self.clone.parent().unwrap_or(Path::new(""));
        fs::create_dir_all(works)
            .and_then(|()| fs::File::create(works.join(".tehas-workspaces")))
            .map_err(|e| format!("{}: {e}", works.display()))?;
        // One that outlived its start may still write in its clone.
        self.end_left()?;
        self.folders
            .drop_starting(None)
            .map_err(|e| format!("the clone of an earlier start: {e}"))?;
        let state = self.folders.state();
        self.right()?
            .remove(&state)
            .map_err(|e| format!("{}: {e}", state.display()))?;
        let tree = self.clone.display().to_string();
        if !sandbox::clone(&env("TEHAS_WORK_REPO"), &tree, branch, depth) {
            return Err(format!("no clone at {tree}"));
        }
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.clone.join(".git/info/exclude"))
            .and_then(|mut f| {
                f.write_all(b"/.pi/work-state/\n/.pi/lean-state/\n/.pi/permissions.json\n/.pi/decisions.json\n")
            })
            .map_err(|e| format!("{tree}: {e}"))
    }

    /// The clone at the workspace's name, and what stood there set aside, right before
    /// the container runs. No container may run after an Err, which says where the trees
    /// of the issue are then.
    pub fn take_place(&self) -> Result<(), String> {
        self.taking_place(&mut |line| say(line))
    }

    /// [`Starting::take_place`], which tells a person through `tell` where the last
    /// workspace goes, before it goes there.
    fn taking_place(&self, tell: &mut dyn FnMut(&str)) -> Result<(), String> {
        self.placed(tell).map_err(|why| {
            let ws = self.folders.workspace();
            let stands = fs::symlink_metadata(ws).is_ok().then(|| ws.to_path_buf());
            let aside = self.folders.aside().unwrap_or_default();
            let all = stands.into_iter().chain(aside.into_iter().map(|a| a.path));
            let all: Vec<String> = all.map(|p| p.display().to_string()).collect();
            format!(
                "{why}. What cycles of this issue left is at: {}",
                all.join(", ")
            )
        })
    }

    fn placed(&self, tell: &mut dyn FnMut(&str)) -> Result<(), String> {
        let ws = self.folders.workspace();
        self.end_left()?;
        let right = self.right()?;
        // Those of an older version have no time in their names; the one that it was
        // about to replace is the older.
        let mut undated = self.folders.aside().map_err(|e| e.to_string())?;
        undated.retain(|a| a.at.is_none());
        undated.sort_by_key(|a| std::cmp::Reverse(a.path.as_os_str().len()));
        for old in undated {
            let (_, dated) = self.folders.of_a_start(1);
            right
                .date(&old.path, &dated)
                .map_err(|e| format!("could not move {}: {e}", old.path.display()))?;
            crate::cut::here();
        }
        crate::cut::here();
        if fs::symlink_metadata(ws).is_ok() {
            tell(&format!(
                "tehas work: what the last cycle left at {} goes to {}",
                ws.display(),
                self.aside.display()
            ));
            right
                .set_aside(&self.aside)
                .map_err(|e| format!("could not move {} aside: {e}", ws.display()))?;
        }
        crate::cut::here();
        right
            .bring(&self.clone)
            .map_err(|e| format!("could not bring the clone to {}: {e}", ws.display()))?;
        crate::cut::here();
        right
            .claim()
            .map_err(|e| format!("could not put {} on record: {e}", ws.display()))?;
        crate::cut::here();
        Ok(())
    }
}

/// The clone of a start that ended before its container. After [`Starting::take_place`]
/// nothing has its name. While a helper of the start may still write in it, it stays,
/// and the next start removes it.
impl Drop for Starting {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.clone).is_err() {
            return;
        }
        let ended = self.end_left();
        let gone = ended.and_then(|()| {
            let gone = self.folders.drop_starting(Some(&self.clone));
            gone.map_err(|e| e.to_string())
        });
        if let Err(why) = gone {
            say(&format!(
                "tehas work: could not remove the clone {}: {why}",
                self.clone.display()
            ));
        }
    }
}

/// The first line that is no comment and not empty: what a product names as its
/// gate in .pi/verify-cmd.
fn gate_line(text: &str) -> Option<&str> {
    text.lines()
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
}

/// Whether a product names a gate, or holds a stack pi-rukas can guess one of.
/// Only the commit the clone was made at is read, so nothing uncommitted can
/// park a cycle or start one. A start-cost guard, not proof a real gate exists.
fn has_gate(tree: &str, branch: &str) -> bool {
    let at = format!("origin/{branch}");
    let git = |args: &[&str]| git_out(tree, args);
    gate_line(&git(&["show", &format!("{at}:.pi/verify-cmd")])).is_some()
        || !git(&[
            "ls-tree",
            "--name-only",
            &at,
            "--",
            "package.json",
            "Cargo.toml",
        ])
        .is_empty()
}

/// What the cycle of `issue` prepared in `file` may merge, by what [`tree`]
/// settled there for the branch it starts from, and the pull requests that are
/// its own: the one it continues and those its earlier attempts opened. A file
/// that says nothing of it lets it merge none.
pub fn merging(home: &Path, issue: u64, file: &Path, branch: &str) -> (Merging, BTreeSet<u64>) {
    let state = read_state(file).unwrap_or_default();
    let says = |who: &str| state["merging"][who] == json!(true);
    let may = match tehas_ports::Branch::new(branch) {
        Ok(base) => Merging::of(says("setting"), says("file"), base),
        Err(_) => Merging::No(Why::MergeBoth),
    };
    let mut own = opened_changes::read(home, issue).unwrap_or_else(|why| {
        eprintln!("tehas work: the pull requests of earlier attempts are not known: {why}");
        BTreeSet::new()
    });
    own.extend(state["continues"]["pr"].as_u64());
    (may, own)
}

/// Whether the repository asks that lean may merge ([`sandbox::asks_for_merges`]),
/// at the base's commit the clone was made at. What the branch of a pull request
/// says there never counts, also when the cycle goes on with that branch.
fn asks_for_merges(tree: &str, branch: &str) -> bool {
    let file = format!("origin/{branch}:{}", sandbox::WORK_FILE);
    sandbox::asks_for_merges(&git_out(tree, &["show", &file]))
}

/// The container's -e options without the one that forbids lean to merge.
fn may_merge(mut env: Vec<String>) -> Vec<String> {
    if let Some(at) = env
        .windows(2)
        .position(|w| w[0] == "-e" && w[1] == sandbox::NO_MERGE)
    {
        env.drain(at..at + 2);
    }
    env
}

fn git_out(tree: &str, args: &[&str]) -> String {
    git_call::run(tree.as_ref(), args, Duration::from_secs(60)).out
}

/// The product's dependencies, installed in the workspace in the sandbox
/// before the cycle starts, so a worktree pi-rukas makes there finds them in
/// its main checkout. None when they were; else the status to exit with.
/// A failure leaves its cause in `note` for the park.
fn install(
    issue: u64,
    state: &Value,
    tree: &str,
    steps: &[Step],
    preflight: &Path,
    note: &Path,
) -> Option<i32> {
    let words = named(
        issue,
        sandbox::install_run(
            &[list(state, "limits"), list(state, "security")].concat(),
            &sandbox::user(),
            &list(state, "hosts"),
            &env("TEHAS_WORK_DIR"),
            tree,
            &env("PI_ENSEMBLE_IMAGE"),
            &install::script(steps),
        ),
    );
    // What the install says is read back from where it starts, so a failure is
    // told by its own lines and not the push check's before it.
    let start = fs::metadata(preflight).map_or(0, |m| m.len());
    let opened = open_log(preflight).and_then(|log| Ok((log.try_clone()?, log)));
    // A log that cannot be opened is said as that, with the fault of the
    // system on it: it is not the install's own failure, and the lines of the
    // step before it are not quoted as its output (#2227).
    let (err, log) = match opened {
        Ok(logs) => logs,
        Err(e) => {
            eprintln!(
                "tehas work: the preflight log {} could not be opened for the product's install ({}), not starting a cycle",
                preflight.display(),
                tehas_core::mask::mask(&e.to_string())
            );
            return Some(78);
        }
    };
    let rc = code(
        bounded(10, install::WAIT, &words)
            .stdout(log)
            .stderr(err)
            .status(),
    );
    if rc == 0 {
        return None;
    }
    let text = fs::read(preflight).unwrap_or_default();
    let own = usize::try_from(start).map_or(&[][..], |at| text.get(at..).unwrap_or(&[]));
    let text = String::from_utf8_lossy(own);
    let lacking = install::missing(&text);
    if rc == install::MISSING && !lacking.is_empty() {
        let _ = fs::write(note, format!("install-lacks\n{}\n", lacking.join("\n")));
        for tool in lacking {
            say(&format!(
                "tehas work: no {tool} in the sandbox image, which the product's install needs; not starting a cycle"
            ));
        }
        return Some(78);
    }
    if matches!(rc, 124 | 137) {
        let line = format!("the install did not end within {}s", install::WAIT);
        to_preflight(preflight, &line);
    }
    let mut cause = format!("install-failed {rc}\n");
    let limits = list(state, "limits");
    let asked = limits.windows(2).find(|w| w[0] == "--cpus").map(|w| &w[1]);
    if let (Some(asked), Some(counted)) = (asked, docker_counted(&text)) {
        cause.push_str(&format!("docker-cpus {asked} {counted}\n"));
    }
    let _ = fs::write(note, cause);
    say(&format!(
        "tehas work: the product's install failed (exit {rc}), not starting a cycle:"
    ));
    let text = tehas_core::text::masked(&text);
    let lines: Vec<&str> = text.lines().collect();
    for line in &lines[lines.len().saturating_sub(5)..] {
        say(&format!("    {line}"));
    }
    Some(78)
}

/// The fault of a sandbox that cannot push, one host fact with no issue in its
/// name. The poll holds starts on it and re-probes it; status and health say it.
pub const PUSH_FAULT: &str = tehas_core::sandbox::PUSH_FAULT;

/// Why the sandbox cannot push, as `git` said it: the first line of its log,
/// which is masked whole before the line is taken. An empty log says nothing.
fn fault_line(text: &[u8]) -> String {
    tehas_core::text::masked(&String::from_utf8_lossy(text))
        .lines()
        .find(|l| !l.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_default()
}

/// The record put on the file, or taken off it. A check that passed removes the
/// fault: the next start is judged on its own check, not on this one's.
fn record_fault(home: &Path, line: &str, at: i64) {
    let login = tehas_core::settings::bot_login(home).unwrap_or_default();
    tehas_core::sandbox::write_push_fault(home, line, at, &login);
}

/// Can the sandbox push at all? The client passes the timeout's TERM on to git
/// in the container. None only when the check ran and passed; else the status
/// to exit with. A check the host could not run is not a fault of the sandbox:
/// it records none.
fn push_check(t: &Tree, home: &Path, state: &Value, tree: &str, preflight: &Path) -> Option<i32> {
    let image = env("PI_ENSEMBLE_IMAGE");
    // Before the check can take an older image's silence for a refused
    // push: does the image carry the helper a container's git signs with?
    // An image of alpha.11 or of 2.1 lacks the file, its git then prints
    // not found and could not read Username, and a start that mistook
    // that for a refusal would write a push fault that holds every later
    // start, as
    // [`tehas_core::sandbox::image_holds_helper`] tells
    // (tehas-app/tehas-factory#5087). Without the file the start stops
    // with 78, says the image is older than the host, names the command
    // that builds the release's image and tells an image of the
    // operator's own to carry the helper itself, and records no push
    // fault; a docker that cannot ask is the check's own question to
    // answer, as ever.
    if tehas_core::sandbox::image_holds_helper(&image) == Ok(false) {
        eprintln!(
            "tehas work: the sandbox image {image} is older than this host: it carries no {}; build it with {} or, for an image of your own, put the helper into it, not starting a cycle",
            tehas_core::sandbox::CREDENTIAL_HELPER,
            home.join("sandbox/build.sh").display()
        );
        return Some(78);
    }
    let credentials = Home::new(home)
        .token_dir(tehas_core::home::TokenDir::Cycle)
        .to_string_lossy()
        .into_owned();
    let wd = env("TEHAS_WORK_DIR");
    let words = named(
        t.issue,
        sandbox::push_check(
            &list(state, "security"),
            &sandbox::user(),
            &list(state, "env"),
            &list(state, "hosts"),
            &sandbox::CheckMounts {
                tree: &wd,
                host: tree,
                credentials: &credentials,
            },
            &image,
        ),
    );
    // A name that cannot be opened for append is the host's fault, and no check
    // that wrote no words of its own records a push fault, so the line names the
    // file it was given: it is not the 3 of a sandbox that refused to push, and
    // it is not told as one (#2227). The name is opened for append, and not
    // made new: the lines the product's install wrote stand in the log of the
    // start that wrote them, and a start that ran before wrote none.
    let opened = open_log(preflight).and_then(|log| Ok((log.try_clone()?, log)));
    let (err, log) = match opened {
        Ok(logs) => logs,
        Err(e) => {
            eprintln!(
                "tehas work: the preflight log {} could not be opened for the push check of the sandbox ({}), not starting a cycle",
                preflight.display(),
                tehas_core::mask::mask(&e.to_string())
            );
            return Some(78);
        }
    };
    let rc = code(
        bounded(10, t.push_wait, &words)
            .stdout(log)
            .stderr(err)
            .status(),
    );
    if rc == 0 {
        return None;
    }
    if let Some(rc) = could_not_run(rc, &preflight_line(preflight)) {
        return Some(rc);
    }
    if matches!(rc, 124 | 137) {
        let line = format!("the push check did not end within {}s", t.push_wait);
        to_preflight(preflight, &line);
    } else if preflight_line(preflight).is_empty() {
        // A refusal with no word of its own is a refusal: the fault needs a line.
        let line = format!("the push check ended with exit {rc} and said nothing");
        to_preflight(preflight, &line);
    }
    say("tehas work: the sandbox cannot push to origin, not starting a cycle:");
    for line in last_lines(preflight, 3, &format!("the push check (exit {rc})")) {
        say(&format!("    {line}"));
    }
    Some(i32::from(NO_PUSH))
}

/// 78 when the host could not run the push check at all: docker could not
/// start its container, or `timeout` could not run docker. Those are the
/// host's words, not git's refusal, so the start records no push fault, as the
/// poll's probe does not ([`sandbox::host_words`]).
fn could_not_run(rc: i32, line: &str) -> Option<i32> {
    if !sandbox::host_words(line, rc) {
        return None;
    }
    eprintln!(
        "tehas work: the sandbox could not be asked whether it can push (exit {rc}), not starting a cycle: {line}"
    );
    Some(78)
}

/// The last `n` lines of the log, masked whole before they are taken, or a line that says it could not be read or
/// that `what` wrote nothing into it.
fn last_lines(log: &Path, n: usize, what: &str) -> Vec<String> {
    let text = match fs::read(log) {
        Ok(t) => t,
        Err(e) => return vec![format!("its log {} could not be read: {e}", log.display())],
    };
    let text = tehas_core::text::masked(&String::from_utf8_lossy(&text));
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.is_empty() {
        return vec![format!("{what} wrote nothing into {}", log.display())];
    }
    lines[lines.len().saturating_sub(n)..].to_vec()
}

/// A line of the preflight log; a line that cannot be written there is said.
fn to_preflight(preflight: &Path, line: &str) {
    if !append(preflight, line) {
        eprintln!(
            "tehas work: could not write to {}: {line}",
            preflight.display()
        );
    }
}

/// The first line of that log, which is what a fault names: git's own words,
/// masked. Empty when the log wrote nothing, which is the caller's word that no
/// check of the sandbox ran, as opposed to one that was refused.
pub fn preflight_line(preflight: &Path) -> String {
    fault_line(&fs::read(preflight).unwrap_or_default())
}

/// What a refresh continues, as its record names it.
#[derive(serde::Deserialize)]
struct Continues {
    pr: u64,
    head: String,
    base: String,
}

/// The request of the refresh this start was, to stand again when it runs
/// nothing: `of` is what the start continues, None for one that is no refresh.
/// Err: what the log says of a record that does not hold all of it, as one
/// that a tehas from before `base_sha` wrote.
fn asked_again(
    issue: u64,
    of: serde_json::Result<Option<Continues>>,
) -> Result<Option<Request>, String> {
    let sha = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
    match of {
        Ok(None) => Ok(None),
        Ok(Some(Continues { pr, head, base })) if sha(&head) && sha(&base) => {
            Ok(Some(Request { pr, head, base }))
        }
        _ => Err(format!(
            "tehas work: the refresh of #{issue} is not asked again, its record does not name the pull request, its head and its base: ask for it with tehas refresh --pr N"
        )),
    }
}

/// A sandbox that cannot push is the factory's fault, not the issue's: the host
/// says so in one file, and the start that found it ends its own record as
/// `push-fault`. A refresh's request stands again, after the fault, so that no
/// poll sees the request without what holds it; one written meanwhile is newer
/// and stays. Under tehasbot cycle the report tells the issue and sets its
/// labels; a run by hand has no report, so it says why it started nothing here.
/// A check the host could not run at all records no fault: that is no refusal
/// of a push, and its own words say what stopped it. The check ends 78 for one
/// docker or `timeout` could not start, and the empty line of a log that could
/// not be read records nothing here.
pub fn push_fault(
    home: &Path,
    issue: u64,
    line: &str,
    refresh: Option<&Request>,
    notes: Option<crate::apply::HandlesOf>,
) {
    if line.is_empty() {
        return;
    }
    record_fault(home, line, time::now());
    let attempt = env("TEHAS_CYCLE_ATTEMPT");
    let n = issue.to_string();
    let request = Home::new(home).refresh_request(issue);
    if let Some(r) = refresh.filter(|_| !request.exists()) {
        let dir = Home::new(home).state(State::Refreshes);
        let put = fs::create_dir_all(dir)
            .and_then(|()| tehas_core::refresh::put(&request, &r.text(&time::iso(time::now()))));
        if let Err(e) = put {
            eprintln!(
                "tehas work: the refresh of #{issue} is not asked again, {} could not be written: {e}",
                request.display()
            );
        }
    }
    if is_attempt(&attempt) {
        let end = Verb::CycleEnd {
            issue,
            attempt: attempt.clone(),
            end: End::Status("push-fault".into()),
        };
        if let Err(refused) = host::store_said(home, &end) {
            eprintln!(
                "tehas work: the push fault of #{issue} is not on its record ({}): cycle-end {n} --attempt {attempt} --status push-fault",
                refused.line
            );
        }
        return;
    }
    start::tell(
        home,
        notes,
        issue,
        &env("TEHAS_REPO"),
        // The wait of every comment a start posts, not the shorter one of the
        // report: the host is what is broken, so GitHub is worth asking again.
        60,
        "the sandbox cannot push to the repository, which is a fault of this host",
    );
}

/// The attempt of a start made by the supervisor: digits, no sign, no leading
/// zero, at most nine of them. Nothing else names a record this start owns, so
/// a start run by hand ends none.
fn is_attempt(s: &str) -> bool {
    tehas_core::grammar::count(s).is_some_and(|n| n > 0)
}

fn append(file: &Path, line: &str) -> bool {
    open_log(file)
        .and_then(|mut f| writeln!(f, "{line}"))
        .is_ok()
}

/// A log of a start, opened to be written on: it holds what other programs print as they
/// print it, so the factory's account alone reads it. One that an earlier release made for
/// others to read is closed to them here.
pub(crate) fn open_log(log: &Path) -> std::io::Result<fs::File> {
    let log = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(log)?;
    let mode = log.metadata()?.permissions().mode();
    if mode & 0o077 != 0 {
        log.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(log)
}

/// The mounts, with what they name made on the host, and the container's own
/// models.json on the endpoint picked now. None when it could not be done, said.
fn mounts(tree: &str, state_dir: &str, runs: &str) -> Option<Vec<String>> {
    let work = env("TEHAS_WORK_DIR");
    let paths = Paths {
        tree: &work,
        host: tree,
        state: state_dir,
        runs,
    };
    let words = match sandbox::prepared_mounts(Kind::Cycle, &paths) {
        Ok(w) => w,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("{why}");
            }
            return None;
        }
    };
    let state = Path::new(state_dir);
    models::write_for_container(&state.join("models.json"), &state.join("endpoints"))
        .map(|()| words)
}

/// The account the cycle's container runs as, its `--user`.
fn container_user() -> String {
    sandbox::user()
}

/// What to say of a refresh whose read of the conflict check cannot be judged:
/// a record that holds no pull request, a head that is no commit, or a read of
/// `merge-tree` that gave no answer. The words say which (#2227).
pub fn unjudged(head: &str, pr: u64, said: Option<&str>) -> Option<String> {
    if pr == 0 {
        return Some("its record holds no pull request".to_string());
    }
    if !is_commit(head) {
        return Some(format!(
            "the head of the request is no commit ({})",
            head.chars()
                .filter(|c| !c.is_control() && !c.is_whitespace())
                .take(20)
                .collect::<String>()
        ));
    }
    // The words of the read are the reason already: what it wrote of the sides
    // it could not merge, or the fault of the read itself.
    said.map(str::to_string)
}

/// Whether `head` is the 40 hexadecimal digits of a commit.
fn is_commit(head: &str) -> bool {
    tehas_core::grammar::commit_id(head)
}

/// A refresh the image cannot finish when it conflicts: Some(78) when it does,
/// with the files in state/cycles/<issue>.refresh-conflict, and Some(78) for a
/// record that holds no pull request, which starts no container
/// either. A merge git cannot judge for a reason it cannot name runs the
/// refresh, as before, with git's words in the log.
fn refresh_conflict(home: &Path, t: &Tree, state: &Value, tree: &str) -> Option<i32> {
    let of = state.get("refresh").filter(|v| v.is_object())?;
    let pr = of.get("pr").and_then(Value::as_u64).unwrap_or(0);
    let head = of.get("head").and_then(Value::as_str).unwrap_or("");
    // A record that holds no pull request is a record nobody read: an unjudged
    // refresh is the run the note exists to prevent, and no note is written for
    // a conflict nobody saw, so it starts no container. The head is left to
    // git: a head the checkout does not hold is no fault of the record.
    // A read that cannot be judged stops the start: an unjudged refresh is the
    // run the note exists to prevent, and no note is written for a conflict
    // nobody saw. The three ways a read judges nothing are named apart, so the
    // line says which of them the host is in (#2227).
    let judged = conflict::conflicts(tree, &t.branch, head);
    let paths = match judged.paths() {
        Some(paths) if !paths.is_empty() || judged.judged() => paths,
        _ => {
            let why = unjudged(head, pr, judged.said().as_deref()).unwrap_or_default();
            eprintln!(
                "tehas work: whether pull request #{pr} conflicts with origin/{} cannot be judged: {why}, not starting a cycle",
                t.branch
            );
            return Some(78);
        }
    };
    if paths.is_empty() {
        // A git with no such read of its own is the shape of the host and no
        // fault of the request: the refresh runs, as it did before a read that
        // judged nothing could be told from one, and the log says what git said.
        if let Some(why) = judged.said() {
            say(&format!(
                "tehas work: git has no conflict check of its own: {why}, the refresh runs",
            ));
        }
        return None;
    }
    let file = Home::new(home).cycle_note(t.issue, conflict::NOTE);
    if fs::write(&file, conflict::note(pr, &t.branch, &paths)).is_err() {
        eprintln!(
            "tehas work: could not write {}, not starting a cycle",
            file.display()
        );
        return Some(78);
    }
    eprintln!(
        "tehas work: pull request #{pr} conflicts with origin/{} in {} file(s), and the image's pi-rukas cannot finish such a refresh (no feature {}), not starting a cycle:",
        t.branch,
        paths.len(),
        conflict::VERIFIES_MERGE
    );
    for p in paths.iter().take(20) {
        eprintln!("    {}", p.escape_debug());
    }
    Some(78)
}

/// A refresh's workspace deepened to hold its pull request's head and the
/// commit its branch started from, the merge base with the branch, as the
/// product checkout has them (tehas_core::depth::reach). Some(78) when it
/// cannot, with the reason: a shallow tree without that start would answer
/// `merge-base --is-ancestor` with a wrong no. None for any other start.
fn continued(state: &Value, tree: &str, branch: &str, depth: u32) -> Option<i32> {
    let of = state.get("continues").filter(|v| v.is_object())?;
    let pr = of.get("pr").and_then(Value::as_u64).unwrap_or(0);
    let head = of.get("head").and_then(Value::as_str).unwrap_or("");
    let src = env("TEHAS_WORK_REPO");
    let tip = format!("refs/remotes/origin/{branch}");
    let held = if is_commit(head) {
        tehas_core::depth::merge_base(&src, &tip, head)
            .ok_or_else(|| format!("{src} holds no merge base of origin/{branch} and {head}"))
            .and_then(|base| tehas_core::depth::reach(&src, tree, &[&tip, head], &base, depth))
    } else {
        Err("the head of the request is no commit".to_string())
    };
    let why = held.err()?;
    eprintln!(
        "tehas work: the workspace of the refresh of pull request #{pr} cannot hold the commit its branch started from: {why}, not starting a cycle"
    );
    Some(78)
}

/// Ends the containers of the issue that outlived the client that started them, a cycle's,
/// a finish's and a helper's: this command holds the issue's lock, so no other owns one.
/// Such a container would work on in the folders that the start moves or empties, and
/// Docker would refuse a name that is taken. One that is not shown to be of this factory
/// is left alone. Err: why it is not known that none is left.
fn end_outlived(docker: &str, issue: u64, works: &Path, wait: u64) -> Result<(), String> {
    let there = || {
        sandbox::containers_of(docker, issue)
            .ok_or_else(|| format!("{docker} did not say whether a container of #{issue} is left"))
    };
    let outlived = there()?;
    if outlived.is_empty() {
        return Ok(());
    }
    let mut whose = Vec::new();
    for name in outlived {
        let is = match left_containers::ours(docker, &name, issue, works) {
            Ok(id) => {
                let words = [docker, "rm", "-f", &id].map(String::from);
                if let Some(line) = removed_said(&name, &read(10, wait, &words)) {
                    eprintln!("{line}");
                }
                Whose::Ours
            }
            Err(whose) => whose,
        };
        whose.push((name, is));
    }
    let now = there()?;
    let left = whose.iter().filter(|(name, _)| now.contains(name));
    let left: Vec<String> = left.map(|(n, w)| left_containers::why(n, w)).collect();
    match (left.is_empty(), now.is_empty()) {
        (true, true) => Ok(()),
        (true, false) => Err(format!("the container {} is there now", now.join(", "))),
        _ => Err(left.join("; ")),
    }
}

/// The second step. Its exit status. All of it is done in the clone of `set`.
pub fn tree(home: &Path, t: &Tree, set: &Starting) -> i32 {
    let Some(mut state) = read_state(&t.file) else {
        eprintln!("tehas work: could not prepare the sandbox, not starting a cycle");
        return 78;
    };
    let tree = set.clone.display().to_string();
    let state_dir = set.folders.state().display().to_string();
    if t.stop.came() {
        return STOPPED;
    }
    let depth = match tehas_core::depth::from_env() {
        Ok(depth) => depth,
        Err(line) => {
            eprintln!("{line}, not starting a cycle");
            return 78;
        }
    };
    if let Err(why) = set.make(&t.branch, depth) {
        eprintln!("tehas work: could not make the workspace: {why}, not starting a cycle");
        return 78;
    }
    if !has_gate(&tree, &t.branch) {
        eprintln!(
            "tehas work: {} has no .pi/verify-cmd and no package.json or Cargo.toml in origin/{}, so a cycle could verify nothing",
            env("TEHAS_REPO"),
            t.branch
        );
        return 78;
    }
    // Settled here and kept in the host's own file: nothing a container writes
    // is read for it, and a change during the run counts from the next start.
    let (setting, file) = (
        env(sandbox::CYCLE_MERGE) == "1",
        asks_for_merges(&tree, &t.branch),
    );
    state["merging"] = json!({"setting": setting, "file": file});
    if setting && file {
        state["env"] = json!(may_merge(list(&state, "env")));
    }
    if let Some(rc) = continued(&state, &tree, &t.branch, depth) {
        return rc;
    }
    if let Some(rc) = refresh_conflict(home, t, &state, &tree) {
        return rc;
    }
    if t.stop.came() {
        return STOPPED;
    }
    let preflight = on(&t.log, ".preflight");
    let Some(steps) = install::steps(&tree, "HEAD") else {
        eprintln!("tehas work: could not list the files of {tree}, not starting a cycle");
        return 78;
    };
    if let Some(rc) = push_check(t, home, &state, &tree, &preflight) {
        // A check the sandbox refused is the host's fault, not the issue's. One
        // that could not be run at all is not: it wrote no words of its own, and
        // the filesystem fault that stopped it is no refusal of a push.
        if rc == i32::from(NO_PUSH) {
            let line = preflight_line(&preflight);
            let again = asked_again(t.issue, serde_json::from_value(state["continues"].clone()))
                .unwrap_or_else(|why| {
                    eprintln!("{why}");
                    None
                });
            push_fault(home, t.issue, &line, again.as_ref(), t.notes);
        }
        return rc;
    }
    // The host can push: whatever an earlier start recorded of it is gone.
    record_fault(home, "", 0);
    if !steps.is_empty() {
        if t.stop.came() {
            return STOPPED;
        }
        for step in &steps {
            let line = format!("install {}", step.line());
            to_preflight(&preflight, &line);
            say(&format!("tehas work: {line}"));
        }
        let note = Home::new(home).cycle_note(t.issue, Note::Refused);
        if let Some(rc) = install(t.issue, &state, &tree, &steps, &preflight, &note) {
            return rc;
        }
    }
    if t.stop.came() {
        return STOPPED;
    }
    let retry = sandbox::retry_line(&tree);
    to_preflight(&preflight, &retry);
    say(&format!("tehas work: {retry}"));
    // Asked for only once this cycle can start: a cycle that never began leaves
    // no copy behind. A copy that fails is not worth stopping a cycle for.
    let index = Home::new(home).state(State::CodeIndex);
    if !sandbox::seed(&state_dir, &index.to_string_lossy()) {
        say(&format!(
            "tehas work: the code index could not be copied into {state_dir}/cache, this cycle searches without one"
        ));
    }
    if t.stop.came() {
        return STOPPED;
    }
    let runs = format!("{}/.pi/agent/ensemble-runs/issue-{}", env("HOME"), t.issue);
    let Some(words) = mounts(&tree_of(t.issue), &state_dir, &runs) else {
        eprintln!("tehas work: could not prepare the sandbox, not starting a cycle");
        return 78;
    };
    state["mounts"] = json!(words);
    let endpoints = fs::read_to_string(format!("{state_dir}/endpoints")).unwrap_or_default();
    for provider in endpoints
        .lines()
        .filter_map(|l| l.split_whitespace().next())
    {
        let line = format!("model endpoint: provider {provider} is on its backup");
        to_preflight(&preflight, &line);
        say(&format!("tehas work: {line}"));
    }
    if t.stop.came() {
        return STOPPED;
    }
    if !write_state(&t.file, &state) {
        eprintln!("tehas work: could not prepare the sandbox, not starting a cycle");
        return 78;
    }
    0
}

/// What `prepare record` is given.
pub struct Record {
    pub issue: u64,
    pub file: PathBuf,
    pub attempt: String,
    pub log: PathBuf,
    pub name: String,
    pub stop_wait: u64,
    pub text_wait: u64,
    pub gap: String,
    /// The issue's images, as -v and -e options.
    pub images: Vec<String>,
    pub stop: Stop,
    /// The handles the no cycle comment is a note through where the
    /// operator's adapter serves them; none says it by gh.
    pub notes: Option<crate::apply::HandlesOf>,
}

/// How many cycles hold their lock, this one with them.
fn running(home: &Path) -> usize {
    let held = host::store(home, &Verb::LocksHeld).ok();
    let held = held
        .as_ref()
        .and_then(|v| v.get("held")?.as_array().map(Vec::len));
    held.unwrap_or_else(|| lock::held_in(&Home::new(home).cycles_dir()).len())
}

/// The id of the image, and the pi-rukas commit of its label when it has one.
fn inspect(r: &Record) -> Option<(String, Option<String>)> {
    let words: Vec<String> = [
        "docker",
        "image",
        "inspect",
        "--format",
        "{{.Id}} {{index .Config.Labels \"tehas.rukas\"}}",
        &env("PI_ENSEMBLE_IMAGE"),
    ]
    .iter()
    .map(|w| w.to_string())
    .collect();
    image_of(&read(5, r.stop_wait, &words).answer()?)
}

/// The id and the commit in the line `inspect` printed. None for anything that
/// is not an image id.
fn image_of(text: &str) -> Option<(String, Option<String>)> {
    let mut fields = text.split_whitespace();
    let id = fields.next()?;
    let hex = |s: &str| s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let digest = id.strip_prefix("sha256:")?;
    if digest.len() != 64 || !hex(digest) {
        return None;
    }
    let commit = fields
        .next()
        .filter(|c| (7..=40).contains(&c.len()) && hex(c));
    Some((id.to_string(), commit.map(String::from)))
}

/// The image the cycle runs, as the container starts: a rebuild or a new pin
/// while the cycle runs does not change what it ran. On the cycle's record with
/// what the container is given of the settings, and how many cycles run now. A
/// record that is not this start's, or has ended, is no start to run. A busy
/// store is asked once more a second later; one still busy costs the record,
/// not the cycle. False stops the start.
fn on_record(home: &Path, r: &Record, state: &Value, seen: &Seen) -> bool {
    let Some((id, commit)) = seen else {
        return true;
    };
    let n = r.issue.to_string();
    let mut options = list(state, "env");
    options.extend_from_slice(&r.images);
    let text = ran_with::settings(&running(home).to_string(), &options);
    let settings = start::private_file(home, "settings", format!("{text}\n").as_bytes());
    let path = settings.as_ref().map(|p| p.to_string_lossy().into_owned());
    if path.is_none() {
        eprintln!("tehas work: the settings of this cycle could not be written for its record");
    }
    let call = Verb::CycleImage {
        issue: r.issue,
        attempt: r.attempt.clone(),
        image: id.clone(),
        rukas: commit.clone(),
        settings: path,
    };
    let done = host::store_try(home, 2, &call);
    if let Some(p) = &settings {
        let _ = fs::remove_file(p);
    }
    let Err(refused) = done else {
        return true;
    };
    // The record has moved on under a stop: nothing to tell the issue.
    if r.stop.came() {
        return false;
    }
    if matches!(refused.word.as_str(), "busy" | "timeout") {
        eprintln!(
            "tehas work: the image of #{n} is not on its record: the state store did not answer twice ({}), the container runs {id} all the same",
            refused.word
        );
        return true;
    }
    eprintln!(
        "tehas work: the state store did not take the image of this start ({}), not starting a cycle",
        refused.line
    );
    start::tell(
        home,
        r.notes,
        r.issue,
        &env("TEHAS_REPO"),
        r.text_wait,
        "its record on this host could not be updated as it started",
    );
    false
}

/// What `inspect` found of the image: its id and the commit of its label.
type Seen = Option<(String, Option<String>)>;

/// The image the container runs: the id the start inspected and put on its
/// record, so a rebuild after the inspect cannot start an image the record does
/// not name. The tag when nothing was inspected.
fn run_image(seen: &Seen, tag: &str) -> String {
    match seen {
        Some((id, _)) if id.starts_with("sha256:") => id.clone(),
        _ => tag.to_string(),
    }
}

/// The third step: the words of the docker run, or the exit status.
pub fn record(home: &Path, r: &Record) -> Result<Vec<String>, i32> {
    let Some(state) = read_state(&r.file) else {
        eprintln!("tehas work: could not prepare the sandbox, not starting a cycle");
        return Err(78);
    };
    let file = |name: &str| Home::new(home).cycle_note(r.issue, name);
    if r.stop.came() {
        return Err(STOPPED);
    }
    // Docker refuses a cid file that is already there. One is left only by a
    // cycle that was killed outright, and so is a count of kills: said before
    // it goes.
    for line in wipe_protocol(&file, r.issue) {
        eprintln!("{line}");
    }
    // Inspected once: the id the record gets is the one the container runs.
    let seen = (!r.attempt.is_empty()).then(|| inspect(r)).flatten();
    if !r.attempt.is_empty() && !on_record(home, r, &state, &seen) {
        return Err(i32::from(NOT_STARTED));
    }
    let image = run_image(&seen, &env("PI_ENSEMBLE_IMAGE"));
    let mut env_words = list(&state, "env");
    let mode = if state.pointer("/comments/native") == Some(&Value::Bool(true)) {
        "native"
    } else if crate::gives::polyfill_label(&image) {
        "polyfill"
    } else {
        "off"
    };
    if fs::write(file(Note::Comments.as_ref()), format!("{mode}\n")).is_err() {
        // What is left there is the word of a cycle before.
        let _ = fs::remove_file(file(Note::Comments.as_ref()));
        eprintln!("tehas work: could not write the image's word on comments, a park of this cycle offers no comments retry");
    }
    if mode == "polyfill" && state.pointer("/comments/unguard") == Some(&Value::Bool(true)) {
        env_words.extend(["-e".to_string(), "PI_ENSEMBLE_REPEAT_PARK=0".to_string()]);
    }
    // A log is named to the second, so a cycle of this issue can be given the
    // name one before it used: what err.txt of the record copies is only what
    // this cycle writes into it. The line of the attachments' gap is one of them.
    let err = on(&r.log, ".err");
    if let Err(e) = start_err(&err, &r.gap) {
        eprintln!(
            "tehas work: could not start {} afresh ({e}), what it holds may be a cycle's before",
            err.display()
        );
    }
    let cid = file(Note::Cid.as_ref()).to_string_lossy().into_owned();
    let Some(verb) = state.get("verb").and_then(Value::as_str) else {
        eprintln!("tehas work: could not prepare the sandbox, not starting a cycle");
        return Err(78);
    };
    Ok(run_words(r, &state, &env_words, &cid, &image, verb))
}

/// The stderr file of the cycle's log, holding `gap` alone. What was there
/// stays until the new text is written in full.
fn start_err(err: &Path, gap: &str) -> std::io::Result<()> {
    if gap.is_empty() {
        return match fs::remove_file(err) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let new = on(err, ".new");
    fs::write(&new, format!("{gap}\n"))
        .and_then(|()| fs::rename(&new, err))
        .inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
}

/// Removes what a cycle before left of the protocol. The lines name what a
/// killed cycle left, the counts in it, and what could not be removed.
fn wipe_protocol(file: &dyn Fn(&str) -> PathBuf, issue: u64) -> Vec<String> {
    let mut left = Vec::new();
    let mut lines = Vec::new();
    for name in PROTOCOL {
        let path = file(name);
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        if EVIDENCE.contains(&name) {
            let text = fs::read_to_string(&path).unwrap_or_default();
            let first: String = text
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .chars()
                .take(80)
                .collect();
            left.push(if first.is_empty() {
                name.to_string()
            } else {
                format!("{name} ({first})")
            });
        }
        if let Err(e) = fs::remove_file(&path) {
            lines.push(format!(
                "tehas work: could not remove {}: {e}",
                path.display()
            ));
        }
    }
    if !left.is_empty() {
        lines.insert(
            0,
            format!(
                "tehas work: the last cycle of #{issue} ended without reading what it left, removed now: {}",
                left.join(", ")
            ),
        );
    }
    lines
}

/// The line on `docker rm -f` of the cycle's name: a container that outlived
/// its cycle, or why it could not be removed. None when there was none: docker
/// names on its output each container it removed, and may end with 0 for one
/// that is not there.
fn removed_said(name: &str, ran: &call::Ran) -> Option<String> {
    if ran.not_started() {
        return Some(format!(
            "tehas work: could not run docker rm -f {name}: {}",
            ran.err
        ));
    }
    if ran.ok() {
        return (!ran.out.trim_ascii().is_empty()).then(|| {
            format!(
            "tehas work: removed the container {name}, which outlived the cycle that started it"
        )
        });
    }
    if ran.err.contains("No such container") {
        return None;
    }
    let why = ran.err.lines().next().unwrap_or("").trim();
    Some(format!(
        "tehas work: could not remove the container {name} (exit {}): {why}",
        ran.code()
    ))
}

/// The words of the cycle's docker run of `verb`, of `image`, with the
/// environment `env_words`.
fn run_words(
    r: &Record,
    state: &Value,
    env_words: &[String],
    cid: &str,
    image: &str,
    verb: &str,
) -> Vec<String> {
    sandbox::cycle_run(&sandbox::CycleRun {
        name: &r.name,
        limits: &list(state, "limits"),
        security: &list(state, "security"),
        user: &container_user(),
        cid_file: cid,
        tree: &env("TEHAS_WORK_DIR"),
        mounts: &list(state, "mounts"),
        images: &r.images,
        env: env_words,
        hosts: &list(state, "hosts"),
        image,
        verb,
        issue: r.issue,
        flags: &list(state, "flags"),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tehas_core::issue_folders::{Ground, Went};

    /// The tests that call `push_fault` read and set the process's
    /// `TEHAS_CYCLE_ATTEMPT`, `TEHAS_FAULT_CALLS` and `TEHAS_REPO`: one at a time,
    /// or a test that removes the attempt ends another's record for it.
    /// The lock is the one the whole crate holds its tests of the
    /// process environment against ([`crate::testenv`]), so a case of
    /// another file cannot move a name under this guard. One name of
    /// it, the one every helper of this module locks: the law compares
    /// handles, so a helper that drifted to a lock of its own would
    /// show.
    fn env_mutex() -> &'static std::sync::Mutex<()> {
        crate::testenv::handle()
    }

    fn fault_env() -> std::sync::MutexGuard<'static, ()> {
        env_mutex().lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The lock the fault cases hold the process environment against,
    /// for the law that names the one lock every case shares.
    pub(crate) fn fault_handle() -> &'static std::sync::Mutex<()> {
        env_mutex()
    }

    /// The lock the bot answer cases hold their two names against, for
    /// the same law.
    pub(crate) fn bot_handle() -> &'static std::sync::Mutex<()> {
        env_mutex()
    }

    /// A refresh that ran nothing is asked again whole, or the log names the
    /// issue; a start that is no refresh says nothing.
    #[test]
    fn a_refresh_that_cannot_be_asked_again_says_so() {
        let (head, base) = ("a".repeat(40), "b".repeat(40));
        assert_eq!(
            asked_again(7, serde_json::from_value(Value::Null)),
            Ok(None)
        );
        let whole = json!({"pr": 9, "head": head, "base": base});
        let asked = Request { pr: 9, head, base };
        assert_eq!(
            asked_again(7, serde_json::from_value(whole.clone())),
            Ok(Some(asked))
        );
        for (key, wrong) in [
            ("pr", Value::Null),
            ("head", Value::Null),
            ("base", Value::Null),
            ("base", json!("main")),
        ] {
            let mut of = whole.clone();
            of[key] = wrong;
            let why = asked_again(7, serde_json::from_value(of)).unwrap_err();
            assert!(
                why.contains("the refresh of #7 is not asked again"),
                "{key}: {why}"
            );
        }
    }

    #[test]
    fn what_a_killed_cycle_left_is_said_before_it_is_removed() {
        let d = tehas_core::testdir::TestDir::new("prepare-wipe");
        let file = |name: &str| d.join(format!("7.{name}"));
        assert!(wipe_protocol(&file, 7).is_empty());
        fs::write(file("cid"), "abc123\n").unwrap();
        fs::write(file("oom"), "2\n").unwrap();
        fs::write(file("signal"), "").unwrap();
        fs::write(file("status"), "running\n").unwrap();
        let lines = wipe_protocol(&file, 7);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("#7"), "{lines:?}");
        assert!(
            lines[0].ends_with("cid (abc123), oom (2), signal"),
            "{lines:?}"
        );
        for name in PROTOCOL {
            assert!(!file(name).exists(), "{name}");
        }
    }

    #[test]
    fn the_err_file_keeps_its_text_until_the_new_is_written() {
        let d = tehas_core::testdir::TestDir::new("prepare-err");
        let err = d.join("log.err");
        fs::write(&err, "old\n").unwrap();
        start_err(&err, "gap").unwrap();
        assert_eq!(fs::read_to_string(&err).unwrap(), "gap\n");
        start_err(&err, "").unwrap();
        assert!(!err.exists());
        start_err(&err, "").unwrap();
        // A directory in the way: the write fails and says so.
        fs::create_dir_all(&err).unwrap();
        fs::write(err.join("kept"), "x").unwrap();
        assert!(start_err(&err, "gap").is_err());
        assert!(err.join("kept").exists());
        assert!(!on(&err, ".new").exists());
    }

    #[test]
    fn docker_rm_of_the_cycle_name_is_said_unless_there_was_none() {
        let sh = |script: &str| read(1, 20, &["sh", "-c", script].map(String::from));
        assert!(removed_said("c", &sh("echo c"))
            .unwrap()
            .contains("removed the container c"));
        let none = sh("echo 'Error response from daemon: No such container: c' >&2; exit 1");
        assert_eq!(removed_said("c", &none), None);
        // Docker 29 ends with 0 for a container that is not there.
        let none = sh("echo 'Error response from daemon: No such container: c' >&2");
        assert_eq!(removed_said("c", &none), None);
        let refused = removed_said("c", &sh("echo 'daemon not running' >&2; exit 1")).unwrap();
        assert!(
            refused.ends_with("(exit 1): daemon not running"),
            "{refused}"
        );
        let gone = read(1, 20, &["/nonexistent/docker".to_string()]);
        assert!(removed_said("c", &gone).unwrap().contains("could not run"));
        let late = read(1, 1, &["sleep", "60"].map(String::from));
        let late = removed_said("c", &late).unwrap();
        assert!(late.contains("(exit 124)"), "{late}");
    }

    #[test]
    fn a_question_to_docker_does_not_wait_for_what_docker_left_running() {
        let began = std::time::Instant::now();
        let held = ["sh", "-c", "sleep 60 & echo '{}'"].map(String::from);
        let ran = read(1, 1, &held);
        assert!(began.elapsed() < Duration::from_secs(40));
        assert_eq!(ran.code(), 124, "it was not read to its end");
        assert_eq!(ran.answer(), None);
    }

    #[test]
    fn the_last_lines_of_a_log_say_when_it_is_empty_or_unreadable() {
        let d = tehas_core::testdir::TestDir::new("prepare-last");
        let log = d.join("p");
        assert!(last_lines(&log, 3, "it")[0].contains("could not be read"));
        fs::write(&log, "").unwrap();
        assert_eq!(
            last_lines(&log, 3, "it")[0],
            format!("it wrote nothing into {}", log.display())
        );
        fs::write(&log, "a\nb\nc\nd\n").unwrap();
        assert_eq!(last_lines(&log, 3, "it"), ["b", "c", "d"]);
    }

    /// A record that holds no pull request, a head that is no commit, and a
    /// `merge-tree` that said nothing are each named as unjudged; a read that
    /// judged a clean merge is not.
    #[test]
    fn a_refresh_whose_read_judged_nothing_is_named_by_what_it_lacked() {
        let head = "a".repeat(40);
        assert_eq!(
            unjudged("", 0, None).unwrap(),
            "its record holds no pull request",
            "the pull request is named first"
        );
        assert_eq!(
            unjudged("HEAD", 50, None).unwrap(),
            "the head of the request is no commit (HEAD)"
        );
        assert_eq!(
            unjudged(&head.to_uppercase(), 50, None).unwrap(),
            format!(
                "the head of the request is no commit ({})",
                head.to_uppercase().chars().take(20).collect::<String>()
            ),
            "a head of 40 capitals is named by the first 20 of them"
        );
        // A read that said a reason of its own names it, whatever the head.
        assert_eq!(
            unjudged(&head, 50, Some("git did not answer within 120s")).unwrap(),
            "git did not answer within 120s",
            "the words of the read are the reason, said as git said them"
        );
        // A head git could not hold at all, and the head of a read that judged a
        // clean merge, are both judged by the read: nothing to name of them.
        assert_eq!(unjudged(&head, 50, None), None);
        assert!(is_commit(&head));
        assert!(!is_commit(&"a".repeat(41)));
        assert!(!is_commit(&head[..39]));
        assert!(!is_commit(&head.to_uppercase()));
        assert!(!is_commit(""));
    }

    /// An install that cannot open its preflight log says that, with the path
    /// and the fault of the system, and stops the start with 78: it is not the
    /// exit 127 of a program that was not there, and the lines the step before
    /// it wrote are not quoted as the install's own output (#2227). The words
    /// of the message are read back by the case in tests/work_caps.rs.
    #[test]
    fn an_install_whose_log_cannot_be_opened_stops_the_start() {
        let d = tehas_core::testdir::TestDir::new("install-log");
        // The log of the case is a directory: nothing opens it for append.
        let preflight = d.join("work-7.jsonl.preflight");
        fs::create_dir_all(&preflight).unwrap();
        let step = Step {
            dir: "extension".into(),
            tool: "bun".into(),
            command: "bun install --frozen-lockfile".into(),
        };
        assert_eq!(
            install(
                7,
                &json!({}),
                "no-such-tree",
                &[step],
                &preflight,
                &d.join("7.refused")
            ),
            Some(78)
        );
    }

    /// Docker's refusal of a quota above the CPUs its daemon counts is read
    /// for that count, and nothing else is.
    #[test]
    fn the_cpus_docker_counts_are_read_off_its_refusal() {
        let said = "install extension/\ndocker: Error response from daemon: range of CPUs is from 0.01 to 16.00, as there are only 16 CPUs available\nRun 'docker run --help' for more information\n";
        assert_eq!(docker_counted(said), Some(16));
        for said in [
            "",
            "error: lockfile had changes",
            "as there are only many CPUs available",
            "as there are only 16 cores available",
        ] {
            assert_eq!(docker_counted(said), None, "{said:?}");
        }
    }

    #[test]
    fn an_install_note_is_said_in_a_few_words() {
        let r = refused_said("install-failed 125\ndocker-cpus 47.00 16\n").unwrap();
        assert_eq!(
            r.short,
            "the product's install failed: docker refused --cpus 47.00, it counts 16 CPUs"
        );
        assert!(r.said.contains("restart it on the host"), "{}", r.said);
        assert_eq!(
            refused_said("install-failed 1\n").unwrap().short,
            "the product's install failed (exit 1)"
        );
        assert_eq!(
            refused_said("install-lacks\nbun\nuv\n").unwrap().short,
            "the product's install failed: the sandbox image has no `bun`, `uv`"
        );
        for bad in [
            "install-failed \n",
            "install-failed 1234\n",
            "install-lacks\n\n",
        ] {
            assert_eq!(refused_said(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn an_account_ids_note_names_the_file_and_sends_the_reader_to_the_host() {
        let r = refused_said(&format!("{IDS_UNREADABLE}\n")).unwrap();
        let file = tehas_core::accounts::FILE;
        assert_eq!(r.short, format!("{file} cannot be read"));
        assert!(r.said.contains(&format!("`{file}`")), "{}", r.said);
        assert!(r.said.contains("run log on the host"), "{}", r.said);
        assert!(!r.fault);
    }

    #[test]
    fn a_refusal_note_is_said_only_in_the_words_the_check_wrote() {
        let said = |t: &str| refused_said(t).unwrap().said;
        assert_eq!(
            said("caps-unreadable 127\n"),
            "The sandbox image gave no `--capabilities` answer that tehas could read (exit 127)."
        );
        assert!(said("tree-not-ours\n").contains("was not made by tehas"));
        let r = refused_said("scratch-unmade /mnt/scratch/widget-7\n").unwrap();
        assert_eq!(r.short, "the cycle's scratch could not be made");
        assert!(
            r.said
                .contains("below `TEHAS_SCRATCH_DIR` could not be emptied"),
            "{}",
            r.said
        );
        // Harm: the comment of the park held the path, and so what stood in the setting.
        let r = refused_said("scratch-unmade /services/T0A/hunter2hunter/widget-7\n").unwrap();
        assert!(!format!("{} {}", r.said, r.short).contains("hunter2"));
        assert_eq!(
            said("caps-lacking\nthe flag --restart\nthe feature leanHandoffHost\n"),
            "The sandbox image does not support what this cycle is given: `the flag --restart`, `the feature leanHandoffHost`."
        );
        // The lean floor reaches the park.
        for l in [
            "pi-rukas 0.18.0, older than 2.2.0",
            "a pi-rukas version that cannot be read, not known to be 2.2.0 or later",
        ] {
            assert!(
                said(&format!("caps-lacking\n{l}\n")).contains(&format!("`{l}`")),
                "{l}"
            );
        }
        // A line the check did not write is left out, and a note with none
        // of its lines, or another first line, is no note.
        assert_eq!(
            said("caps-lacking\nthe input A\n`@x` <b>\n"),
            "The sandbox image does not support what this cycle is given: `the input A`."
        );
        for t in [
            "",
            "caps-lacking\n",
            "caps-lacking\n@x\n",
            "caps-lacking\nnever-taken \n",
            "caps-unreadable\n",
            "caps-unreadable 12a\n",
            "caps-unreadable 1000\n",
            "scratch-unmade \n",
            "scratch-unmade scratch/w-7\n",
            "scratch-unmade /a/../b\n",
            "scratch-unmade /a/`b`\n",
            "something else\n",
        ] {
            assert_eq!(refused_said(t), None, "{t:?}");
        }
    }

    /// A flag tehas passed that the driver never takes is tehas's fault, said
    /// apart from what the image lacks.
    #[test]
    fn a_flag_the_driver_never_takes_is_said_as_a_fault_of_tehas() {
        let note = mark_never_taken(
            "the flag --restart\nthe flag --continue-pr\nthe input A\n",
            Driver::Lean,
        );
        assert_eq!(
            note,
            "never-taken the flag --restart\nthe flag --continue-pr\nthe input A\n"
        );
        let r = refused_said(&format!("caps-lacking\n{note}")).unwrap();
        assert!(r.fault);
        assert_eq!(r.short, "tehas passed a flag the driver never takes");
        assert_eq!(
            r.said,
            "Tehas passed what this driver never takes: `the flag --restart`. That is a fault in tehas, not in the sandbox image or the issue. The sandbox image does not support what this cycle is given: `the flag --continue-pr`, `the input A`."
        );
        let r = refused_said("caps-lacking\nthe input A\n").unwrap();
        assert!(!r.fault);
        assert_eq!(r.short, "the sandbox image lacks what it was given");
    }

    #[test]
    fn each_name_of_protocol_is_a_cycle_note() {
        for name in EVIDENCE {
            assert!(PROTOCOL.contains(&name), "{name}");
        }
        for name in PROTOCOL {
            assert!(tehas_core::cycle_notes::is_note(name), "{name}");
        }
    }

    #[test]
    fn the_container_runs_the_image_its_record_got_and_the_tag_without_one() {
        let id = format!("sha256:{}", "e".repeat(64));
        let r = Record {
            issue: 7,
            file: PathBuf::new(),
            attempt: "1".into(),
            log: PathBuf::new(),
            name: "tehas-7".into(),
            stop_wait: 1,
            text_wait: 1,
            gap: String::new(),
            images: Vec::new(),
            stop: Stop(Arc::new(AtomicBool::new(false)), Arc::default()),
            notes: None,
        };
        let tag = "tehas-sandbox:latest";
        // The image is the word before the runner, as the table of runs reads it.
        let image = |seen: &Seen| {
            let words = run_words(
                &r,
                &json!({}),
                &[],
                "cid",
                &run_image(seen, tag),
                Driver::Lean.verb(),
            );
            let at = words.iter().position(|w| w == sandbox::RUNNER).unwrap();
            (words[at - 1].clone(), words)
        };
        let seen = image_of(&format!("{id} abcdef1\n"));
        assert_eq!(seen, Some((id.clone(), Some("abcdef1".into()))));
        let (ran, words) = image(&seen);
        assert_eq!(ran, id);
        assert!(!words.iter().any(|w| w == tag), "{words:?}");
        // An inspect that fails, or prints no id, leaves the tag.
        for text in [
            "",
            "Error: No such image: tehas-sandbox:latest",
            "sha256:abc",
        ] {
            assert_eq!(image(&image_of(text)).0, tag, "{text}");
        }
        assert_eq!(image(&None).0, tag);
    }

    /// A store that answers busy to the first `busy` calls of cycle-image, and
    /// writes the verb of every call to `calls`.
    fn busy_store(name: &str, busy: u32) -> tehas_core::testdir::TestDir {
        let h = tehas_core::testdir::TestDir::new(name);
        fs::create_dir_all(h.join("libexec")).unwrap();
        let script = format!(
            "#!/bin/sh\necho \"$1\" >> \"$TEHAS_HOME/calls\"\n\
             [ \"$1\" = cycle-image ] || exit 78\n\
             n=$(grep -c '^cycle-image$' \"$TEHAS_HOME/calls\")\n\
             if [ \"$n\" -le {busy} ]; then echo 'store: busy: the database is locked' >&2; exit 1; fi\n\
             printf '%s\\n' '{{\"api\":1,\"ok\":true,\"verb\":\"cycle-image\"}}'\n"
        );
        tehas_core::testing::write_exe(h.join("libexec/store"), script).unwrap();
        h
    }

    #[test]
    fn a_busy_store_is_asked_once_more_for_the_image_and_the_cycle_starts() {
        let r = Record {
            issue: 7,
            file: PathBuf::new(),
            attempt: "1".into(),
            log: PathBuf::new(),
            name: "tehas-7".into(),
            stop_wait: 1,
            text_wait: 1,
            gap: String::new(),
            images: Vec::new(),
            stop: Stop::default(),
            notes: None,
        };
        let seen: Seen = Some((format!("sha256:{}", "e".repeat(64)), None));
        // Busy once: the second ask puts the image on the record. Busy twice:
        // the record goes without it, and only the record pays.
        for busy in [1, 2] {
            let h = busy_store(&format!("prepare-busy-{busy}"), busy);
            assert!(on_record(h.path(), &r, &json!({}), &seen), "{busy}");
            let calls = fs::read_to_string(h.join("calls")).unwrap();
            let asked = calls.lines().filter(|l| *l == "cycle-image").count();
            assert_eq!(asked, 2, "{busy}: {calls}");
        }
    }

    #[test]
    fn the_deadline_keeps_the_handoff_clear_of_the_limit() {
        for (limit, want) in [
            (21600, Some(1000 + 21600 - 480)),
            // The runner ends a run after 6 hours by itself, whatever the limit.
            (21601, Some(1000 + 21600 - 480)),
            (25200, Some(1000 + 21600 - 480)),
            (21599, Some(1000 + 21599 - 480)),
            (481, Some(1001)),
            (480, None),
            (479, None),
            (1, None),
            (0, None),
        ] {
            assert_eq!(deadline(1000, limit), want, "{limit}");
        }
    }

    #[test]
    fn the_runner_is_given_whole_minutes_at_least_one() {
        assert_eq!(
            run_flags(21600, false, false, Driver::Lean, "main"),
            ["--timeout", "360", "--json", "--base", "main"]
        );
        assert_eq!(
            run_flags(21600, false, false, Driver::Lean, "v2"),
            ["--timeout", "360", "--json", "--base", "v2"]
        );
        assert_eq!(
            run_flags(60, false, true, Driver::Lean, "v2"),
            ["--timeout", "1", "--json", "--continue-pr"]
        );
        assert_eq!(run_flags(1, false, false, Driver::Lean, "main")[1], "1");
        assert_eq!(run_flags(61, false, false, Driver::Lean, "main")[1], "2");
        assert_eq!(
            run_flags(60, true, true, Driver::Lean, "main"),
            ["--timeout", "1", "--json", "--continue-pr"]
        );
    }

    #[test]
    fn a_restart_passes_no_restart_flag() {
        // Every cycle is a fresh clone, so a lean run has no finished record
        // for --restart to supersede.
        assert_eq!(
            run_flags(21600, true, false, Driver::Lean, "main"),
            ["--timeout", "360", "--json", "--base", "main"]
        );
        // A refresh still asks for --continue-pr, which the image's answer
        // then takes or refuses.
        assert_eq!(
            run_flags(60, true, true, Driver::Lean, "main"),
            ["--timeout", "1", "--json", "--continue-pr"]
        );
    }

    #[test]
    fn a_gate_is_the_first_line_that_says_something() {
        assert_eq!(
            gate_line("# a comment\n\n  \nmake gate\nother\n"),
            Some("make gate")
        );
        assert_eq!(gate_line("  # indented\n\t\n"), None);
        assert_eq!(gate_line(""), None);
    }

    /// The store refused a call whose arguments are these: a start of the
    /// supervisor ends its own record as `push-fault`. The word itself is kept
    /// by the store because `an_end` counts it an end; `console/store` has its
    /// own test of a word it does not name. With no attempt of a dispatch, no
    /// record is ended: a run by hand owns none.
    /// A served start's push fault is said by a note through the port of
    /// the start's handles.
    #[test]
    fn a_served_push_fault_is_a_note_through_the_port() {
        let _env = fault_env();
        let d = tehas_core::testdir::TestDir::new("push-fault-served");
        fs::create_dir_all(Home::new(d.path()).state_dir()).unwrap();
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
        crate::apply::world::set(&w);
        let g = crate::work::Given {
            issue: 7,
            restart: false,
            driver: None,
            console: String::new(),
            writes: |_, _, _| Err(tehas_ports::Outcome::NotFound),
            handles: crate::apply::world::handles,
            site: || Err(tehas_ports::Outcome::NotFound),
            served: true,
        };
        std::env::remove_var("TEHAS_CYCLE_ATTEMPT");
        push_fault(d.path(), 7, "remote: Permission denied.", None, g.notes());
        let notes = w
            .wrote()
            .into_iter()
            .filter(|x| matches!(x.what, tehas_ports::Write::TicketNote { .. }));
        assert_eq!(notes.count(), 1);
    }

    #[test]
    fn a_push_fault_ends_the_start_of_the_supervisor() {
        let _env = fault_env();
        let d = tehas_core::testdir::TestDir::new("push-fault-store");
        fs::create_dir_all(d.join("libexec")).unwrap();
        tehas_core::testing::write_exe(
            d.join("libexec/store"),
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$TEHAS_FAULT_CALLS\"\n".to_string()
                + "echo '{\"api\":1,\"verb\":\"cycle-end\",\"ok\":true}'\n",
        )
        .unwrap();
        let calls = d.join("calls");
        fs::write(&calls, "").unwrap();
        let git = "error: failed to push some refs\n";
        std::env::set_var("TEHAS_FAULT_CALLS", &calls);
        for attempt in ["", "3", "x"] {
            if attempt.is_empty() {
                std::env::remove_var("TEHAS_CYCLE_ATTEMPT");
            } else {
                std::env::set_var("TEHAS_CYCLE_ATTEMPT", attempt);
            }
            push_fault(d.path(), 7, git.trim_end(), None, None);
        }
        std::env::remove_var("TEHAS_CYCLE_ATTEMPT");
        std::env::remove_var("TEHAS_FAULT_CALLS");
        // Only the attempt of a dispatch reached the store, and once.
        assert_eq!(
            fs::read_to_string(&calls).unwrap().trim_end(),
            "cycle-end 7 --attempt 3 --status push-fault"
        );
        let v: Value =
            serde_json::from_str(fs::read_to_string(d.join(PUSH_FAULT)).unwrap().trim_end())
                .unwrap();
        assert_eq!(v["line"], "error: failed to push some refs");
        assert_eq!(v["login"], "");
        assert_eq!(v.as_object().unwrap().len(), 3);
        assert!(tehas_core::time::from_iso(v["at"].as_str().unwrap()).is_some());
    }

    #[test]
    fn a_push_log_that_cannot_be_made_is_no_pass() {
        let _env = fault_env();
        let t = Tree {
            issue: 7,
            file: PathBuf::new(),
            branch: "main".to_string(),
            log: PathBuf::new(),
            push_wait: 1,
            console: String::new(),
            stop: Stop::default(),
            notes: None,
        };
        let nowhere = Path::new("/nonexistent/tehas/work.jsonl.preflight");
        // A log that cannot be opened is the host's fault and said in its own
        // words, with 78 like every other fault of the host: it is not told as a
        // sandbox that refused to push, and it records no push fault (#2227).
        assert_eq!(
            push_check(
                &t,
                Path::new("/nonexistent"),
                &json!({}),
                "/nonexistent",
                nowhere
            ),
            Some(78)
        );
        // The log of a check the host could not run wrote no words of its own,
        // so it names no fault: a filesystem fault is no refusal of a push, and
        // no file is left to make the host look unable to push.
        assert_eq!(preflight_line(nowhere), "");
        let d = tehas_core::testdir::TestDir::new("push-fault-unmade");
        fs::create_dir_all(Home::new(d.path()).state_dir()).unwrap();
        fs::write(d.join(PUSH_FAULT), "a fault of an earlier start\n").unwrap();
        push_fault(d.path(), 7, &preflight_line(nowhere), None, None);
        assert_eq!(
            fs::read_to_string(d.join(PUSH_FAULT)).unwrap().trim_end(),
            "a fault of an earlier start"
        );
    }

    /// docker's own refusal to start the check is no refusal of a push: the
    /// start stops with 78 and records no fault, as the poll's probe does.
    /// git's refusal and a check that ran out of time are still the sandbox's.
    #[test]
    fn a_check_the_host_could_not_start_records_no_fault() {
        for (rc, line) in [
            (
                125,
                "docker: Error response from daemon: failed to create task",
            ),
            (125, ""),
            (126, ""),
            (127, ""),
            (1, "docker: Error response from daemon: No such image: img"),
            (1, "Unable to find image 'img' locally"),
            (
                1,
                "Cannot connect to the Docker daemon at unix:///var/run/docker.sock",
            ),
            (124, "timeout: failed to run command 'docker'"),
        ] {
            assert_eq!(could_not_run(rc, line), Some(78), "{rc} {line}");
        }
        for (rc, line) in [
            (128, "fatal: could not read from remote repository"),
            (
                1,
                "remote: Permission to acme/widget denied to acme-app[bot].",
            ),
            (124, ""),
            (137, ""),
            (3, ""),
        ] {
            assert_eq!(could_not_run(rc, line), None, "{rc} {line}");
        }
    }

    /// The three fields of the fault, its mode, and the word that ends the
    /// start that found it: the store keeps `push-fault` because
    /// `tehas_core::grammar::an_end` counts it an end.
    #[test]
    fn a_failed_push_check_records_the_fault_and_a_passing_one_removes_it() {
        let _env = fault_env();
        use std::os::unix::fs::PermissionsExt;
        let d = tehas_core::testdir::TestDir::new("push-fault");
        let preflight = d.join("logs/work-7.preflight");
        fs::create_dir_all(d.join("logs")).unwrap();
        fs::create_dir_all(Home::new(d.path()).token_dir(tehas_core::home::TokenDir::App)).unwrap();
        fs::write(
            Home::new(d.path()).state(State::BotLogin),
            "acme-app[bot]\n",
        )
        .unwrap();
        fs::write(
            &preflight,
            "\nremote: Permission to acme/widget denied to acme-app[bot].\n",
        )
        .unwrap();
        push_fault(d.path(), 7, &preflight_line(&preflight), None, None);
        let file = d.join(PUSH_FAULT);
        let v: Value = serde_json::from_str(fs::read_to_string(&file).unwrap().trim_end()).unwrap();
        assert_eq!(v["login"], "acme-app[bot]");
        assert_eq!(
            v["line"],
            "remote: Permission to acme/widget denied to acme-app[bot]."
        );
        let at = v["at"].as_str().unwrap();
        assert!(tehas_core::time::from_iso(at).is_some(), "{at}");
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(tehas_core::grammar::an_end("push-fault"));
        // A check that passed takes the fault away, so the next start is
        // judged on its own check and not on this one's.
        record_fault(d.path(), "", 0);
        assert!(!file.exists());
    }

    /// The fault is one fact of the host: its name holds no issue, and a start
    /// run by hand records it as much as a start of the dispatch does.
    #[test]
    fn the_fault_of_a_run_by_hand_names_the_host_and_no_attempt() {
        let _env = fault_env();
        std::env::set_var("TEHAS_REPO", "acme/widget");
        std::env::remove_var("TEHAS_CYCLE_ATTEMPT");
        let d = tehas_core::testdir::TestDir::new("push-fault-no-attempt");
        let preflight = d.join("work-7.preflight");
        fs::write(&preflight, "fatal: could not read from remote repository\n").unwrap();
        push_fault(d.path(), 7, &preflight_line(&preflight), None, None);
        let v: Value =
            serde_json::from_str(fs::read_to_string(d.join(PUSH_FAULT)).unwrap().trim_end())
                .unwrap();
        assert_eq!(v["line"], "fatal: could not read from remote repository");
        assert!(!Home::new(d.path()).cycles_dir().exists());
        std::env::remove_var("TEHAS_REPO");
    }

    #[test]
    fn the_fault_line_is_the_first_that_says_something_and_is_masked() {
        assert_eq!(fault_line(b"\n\n  \n"), "");
        assert_eq!(fault_line(b""), "");
        assert_eq!(fault_line(b"one\ntwo\n"), "one");
        // A token in git's words never reaches the host's file: its shape is
        // hidden, as the mask of the host hides it.
        assert_eq!(
            fault_line(b"ghp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"),
            "ghp_***"
        );
    }

    /// A made-up secret of two lines is hidden before the first line is taken.
    #[test]
    fn a_secret_of_two_lines_leaves_no_half_in_the_fault_line() {
        let name = "prepare::tests::a_secret_of_two_lines_leaves_no_half_in_the_fault_line";
        let secret = "first-half-4417\nsecond-half-9026";
        if !crate::testenv::has_secret(name, secret) {
            return;
        }
        let said = fault_line(format!("\nfatal: {secret} refused\nmore\n").as_bytes());
        assert_eq!(said, "fatal: *** refused");
    }

    /// The two environment names the bot answer reads, held against the
    /// other tests of this binary while a case sets them, and put back as
    /// they were.
    struct BotEnv {
        _lock: std::sync::MutexGuard<'static, ()>,
        kept: Vec<(&'static str, Option<std::ffi::OsString>)>,
    }

    fn bot_guard() -> std::sync::MutexGuard<'static, ()> {
        env_mutex().lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The bot cases' hold on the shared guard, for the law that
    /// proves it blocks behind the lock the other cases take.
    pub(crate) fn bot_take() -> std::sync::MutexGuard<'static, ()> {
        bot_guard()
    }

    impl BotEnv {
        fn set(upstream: Option<&str>, bot: Option<&str>) -> BotEnv {
            let lock = bot_guard();
            let names = ["TEHAS_ADAPTER_UPSTREAM", "TEHAS_BOT_LOGIN"];
            let kept = names
                .iter()
                .map(|n| (*n, std::env::var_os(n)))
                .collect::<Vec<_>>();
            for (name, value) in names.into_iter().zip([upstream, bot]) {
                match value {
                    Some(v) => std::env::set_var(name, v),
                    None => std::env::remove_var(name),
                }
            }
            BotEnv { _lock: lock, kept }
        }
    }

    impl Drop for BotEnv {
        fn drop(&mut self) {
            for (name, value) in &self.kept {
                match value {
                    Some(v) => std::env::set_var(name, v),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    /// The fault of an upstream run names the line the load exported, not
    /// the file of its own accord: with the file holding the App of an
    /// earlier era and the environment the upstream's login, the record
    /// reads the environment. With no line it names no login at all.
    #[test]
    fn the_fault_of_an_upstream_run_names_the_line_the_load_exported() {
        let _env = BotEnv::set(
            Some("https://adapter.example.org"),
            Some("acme-gateway[bot]"),
        );
        let d = tehas_core::testdir::TestDir::new("push-fault-upstream-bot");
        let kept = Home::new(d.path()).state(State::BotLogin);
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        fs::write(kept, "old-app[bot]\n").unwrap();
        record_fault(d.path(), "remote: Permission denied", 123);
        let v: Value =
            serde_json::from_str(fs::read_to_string(d.join(PUSH_FAULT)).unwrap().trim_end())
                .unwrap();
        assert_eq!(
            v["login"], "acme-gateway[bot]",
            "the record names the line the load exported, not the file"
        );
        // With no line, no login answers: not the file either.
        std::env::remove_var("TEHAS_BOT_LOGIN");
        record_fault(d.path(), "remote: Permission denied", 124);
        let v: Value =
            serde_json::from_str(fs::read_to_string(d.join(PUSH_FAULT)).unwrap().trim_end())
                .unwrap();
        assert_eq!(v["login"], "", "no line answers no bot");
    }

    #[test]
    fn only_a_start_of_the_supervisor_has_an_attempt_to_end() {
        for yes in ["1", "2", "999999999"] {
            assert!(is_attempt(yes), "{yes}");
        }
        for no in ["", "0", "01", "-1", "1 ", "x", "1.0", "10000000000"] {
            assert!(!is_attempt(no), "{no}");
        }
    }

    #[test]
    fn a_stop_is_the_flag_a_handler_sets() {
        let stop = Stop::default();
        assert!(!stop.came());
        stop.flag().store(true, Ordering::SeqCst);
        assert!(stop.came());
    }

    /// A host whose issue 7 has these trees, each with a file of its name in it, and a
    /// docker that names no container.
    fn with_trees(name: &str, trees: &[&str]) -> tehas_core::testdir::TestDir {
        let d = tehas_core::testdir::TestDir::new(name);
        fs::create_dir_all(Home::new(d.path()).cycles_dir()).unwrap();
        tehas_core::testing::write_exe(d.join(tehas_core::testing::DOCKER_BIN), "#!/bin/sh\n")
            .unwrap();
        fs::create_dir_all(d.join("work")).unwrap();
        for tree in trees {
            fs::create_dir_all(d.join("work").join(tree)).unwrap();
            fs::write(d.join("work").join(tree).join(format!("{tree}.txt")), "x").unwrap();
        }
        d
    }

    /// A start at `now` with its clone made.
    fn starting(d: &tehas_core::testdir::TestDir, now: u64) -> Starting {
        let work = d.join("work/w").display().to_string();
        let folders = Folders::of(&work, "", 7);
        let (clone, aside) = folders.of_a_start(now);
        fs::create_dir_all(&clone).unwrap();
        fs::write(clone.join(format!("clone-{now}")), "x").unwrap();
        Starting {
            docker: d
                .join(tehas_core::testing::DOCKER_BIN)
                .display()
                .to_string(),
            issue: 7,
            folders,
            lock: Home::new(d.path()).cycle_note(7, Note::Lock),
            clone,
            aside,
        }
    }

    /// The files of the works that stand, wherever.
    fn works(d: &tehas_core::testdir::TestDir) -> Vec<String> {
        let trees = fs::read_dir(d.join("work")).unwrap().flatten();
        let files = trees.flat_map(|t| fs::read_dir(t.path()).unwrap().flatten());
        let names = files.map(|f| f.file_name().into_string().unwrap());
        let mut all: Vec<String> = names.filter(|n| n.ends_with(".txt")).collect();
        all.sort();
        all
    }

    /// Cut off behind any of its steps, twice over, and then a start that gets through:
    /// every tree still stands, and the older of an older version has the lower time.
    #[test]
    fn a_start_that_is_cut_off_behind_any_step_loses_no_tree() {
        let older = ["w-7.before-retry", "w-7.before-retry.old"];
        for trees in [
            vec!["w-7"],
            vec!["w-7", older[0], older[1]],
            vec![older[0], older[1]],
            vec!["w-7", "w-7.before-retry.5"],
            vec![],
        ] {
            let mut cuts = 0;
            for first in 0.. {
                let mut second = 0;
                loop {
                    let d = with_trees("prepare-cut", &trees);
                    let lock = Home::new(d.path()).cycle_note(7, Note::Lock);
                    let _held = lock::try_lock(&lock).unwrap().unwrap();
                    let before = works(&d);
                    // At first the workspace is on record as that of the last cycle.
                    let ws = d.join("work/w-7");
                    if ws.exists() {
                        issue_folders::last_start_has(&lock, &ws);
                    }
                    let cut = |at, now| {
                        issue_folders::begin(&lock).unwrap();
                        let set = starting(&d, now);
                        let was = crate::cut::tests::off_at(at, || set.take_place().unwrap());
                        // A process that is killed drops nothing.
                        std::mem::forget(set);
                        assert_eq!(works(&d), before, "{trees:?}, cut at {at} of {now}");
                        was
                    };
                    let one = cut(first, 100);
                    let two = cut(second, 200);
                    cuts += usize::from(one) + usize::from(two);
                    // A person's stop right behind the cut finds whose the tree is.
                    if second % 2 == 1 {
                        let set = starting(&d, 250);
                        let right = set.right().unwrap();
                        let ws = set.folders.workspace();
                        right.remove_tree(ws, Ground::Stopped).unwrap();
                        assert!(!ws.exists());
                        assert_eq!(works(&d), before, "{trees:?}: a stop behind {second}");
                    }
                    starting(&d, 300).take_place().unwrap();
                    assert_eq!(works(&d), before, "{trees:?}");
                    assert!(d.join("work/w-7/clone-300").exists());
                    let all = Folders::of(&d.join("work/w").display().to_string(), "", 7);
                    let aside = all.aside().unwrap();
                    assert!(aside.iter().all(|a| a.at.is_some()), "{aside:?}");
                    let at = |file: &str| {
                        let held = aside.iter().find(|a| a.path.join(file).exists());
                        held.and_then(|a| a.at)
                    };
                    if trees.contains(&older[1]) {
                        let old = at("w-7.before-retry.old.txt").unwrap();
                        assert!(old < at("w-7.before-retry.txt").unwrap());
                    }
                    if !two {
                        break;
                    }
                    second += 1;
                }
                if !crate::cut::tests::off_at(first, || {
                    let d = with_trees("prepare-steps", &trees);
                    let _held = lock::try_lock(&Home::new(d.path()).cycle_note(7, Note::Lock));
                    starting(&d, 100).take_place().unwrap();
                }) {
                    break;
                }
            }
            assert!(cuts > 5, "{trees:?}: {cuts}");
        }
    }

    /// A person who reads the line can still stop the start and copy the work: it is said
    /// while the work stands where it was.
    #[test]
    fn a_start_says_where_the_last_workspace_goes_before_it_goes() {
        let d = with_trees("prepare-tells", &["w-7"]);
        let _held = lock::try_lock(&Home::new(d.path()).cycle_note(7, Note::Lock));
        let (ws, aside) = (d.join("work/w-7"), d.join("work/w-7.before-retry.100"));
        let mut told = Vec::new();
        let set = starting(&d, 100);
        set.taking_place(&mut |line| {
            assert!(ws.join("w-7.txt").exists() && !aside.exists(), "{line}");
            told.push(line.to_string());
        })
        .unwrap();
        let (from, to) = (ws.display(), aside.display());
        let line = format!("tehas work: what the last cycle left at {from} goes to {to}");
        assert_eq!(told, [line]);
        assert!(aside.join("w-7.txt").exists());
    }

    /// A move that fails: the words name where the work is then, and it is there.
    #[test]
    fn a_move_that_fails_says_where_the_work_is() {
        use std::os::unix::fs::PermissionsExt;
        let d = with_trees("prepare-move-fails", &["w-7"]);
        let _held = lock::try_lock(&Home::new(d.path()).cycle_note(7, Note::Lock));
        let work = d.join("work");
        let mode = |m| fs::set_permissions(&work, fs::Permissions::from_mode(m)).unwrap();
        let set = starting(&d, 100);
        mode(0o555);
        let root = fs::write(work.join("probe"), "").is_ok();
        if !root {
            let why = set.take_place().unwrap_err();
            assert!(
                why.ends_with("is at: ") || why.ends_with("/work/w-7"),
                "{why}"
            );
            assert!(work.join("w-7/w-7.txt").exists(), "{why}");
        }
        mode(0o755);
        // The clone is gone, so the second move cannot be made.
        fs::remove_dir_all(&set.clone).unwrap();
        let why = set.take_place().unwrap_err();
        assert!(why.ends_with("/work/w-7.before-retry.100"), "{why}");
        assert!(work.join("w-7.before-retry.100/w-7.txt").exists());
    }

    /// No container runs in a workspace that could not be put on record: a stop would
    /// take what it left for the work of a cycle before, and never the other way.
    #[test]
    fn a_workspace_that_cannot_be_put_on_record_is_an_error_and_is_kept() {
        let d = with_trees("prepare-no-record", &["w-7"]);
        let cycles = Home::new(d.path());
        let _held = lock::try_lock(&cycles.cycle_note(7, Note::Lock));
        fs::create_dir_all(cycles.cycle_note(7, Note::Tree).join("in")).unwrap();
        let set = starting(&d, 100);
        let why = set.take_place().unwrap_err();
        assert!(why.contains("on record"), "{why}");
        let went = set.right().unwrap();
        let went = went.remove_tree(set.folders.workspace(), Ground::Stopped);
        assert!(matches!(went, Ok(Went::Aside(_))), "{went:?}");
        assert_eq!(works(&d), ["w-7.txt"]);
    }

    /// The push check or the install of a start may outlive it and still write in the
    /// clone: it goes only when docker has no such container any more.
    #[test]
    fn a_clone_stays_while_a_helper_of_its_start_is_there() {
        let d = with_trees("prepare-helper", &[]);
        let docker = d.join(tehas_core::testing::DOCKER_BIN);
        let lists = |names: &str| {
            let shows = tehas_core::testing::docker_shows("$(dirname \"$0\")/work/w-7");
            let body = format!("#!/bin/sh\n{shows}[ \"$1\" != ps ] || echo '{names}'\n");
            tehas_core::testing::write_exe(&docker, body).unwrap();
        };
        lists("tehas-prepare-7-41");
        let set = starting(&d, 100);
        let clone = set.clone.clone();
        drop(set);
        assert!(clone.join("clone-100").exists());
        // That of another issue holds nothing.
        lists("tehas-prepare-71-41");
        drop(starting(&d, 200));
        assert!(!d.join("work/w-7.starting.200").exists());
    }

    /// A container of the push check or the install that outlived its start would go on
    /// in the workspace, so nothing is moved while docker names one.
    #[test]
    fn nothing_moves_while_a_helper_of_a_start_is_left() {
        let d = with_trees("prepare-helper", &["w-7"]);
        let _held = lock::try_lock(&Home::new(d.path()).cycle_note(7, Note::Lock));
        let set = starting(&d, 100);
        for (folder, says) in [
            (
                "$(dirname \"$0\")/work/w-7",
                "tehas-prepare-7-41 is still there",
            ),
            ("/other/work/w-7", "is not this factory's"),
        ] {
            let shows = tehas_core::testing::docker_shows(folder);
            let body = format!("#!/bin/sh\n{shows}[ $1 != ps ] || echo tehas-prepare-7-41\necho $* >>\"$0.calls\"\n");
            tehas_core::testing::write_exe(&set.docker, body).unwrap();
            let why = set.take_place().unwrap_err();
            assert!(why.contains(says), "{why}");
        }
        let calls = fs::read_to_string(format!("{}.calls", set.docker)).unwrap();
        // That of another factory is not ended.
        assert_eq!(calls.matches("rm -f").count(), 1, "{calls}");
        assert!(d.join("work/w-7/w-7.txt").exists());
        let says = "#!/bin/sh\n[ $1 != ps ] || echo tehas-prepare-71-41\n";
        tehas_core::testing::write_exe(&set.docker, says).unwrap();
        set.take_place().unwrap();
        assert!(d.join("work/w-7/clone-100").exists());
    }

    /// What a cycle may merge is what its start settled, never what a file
    /// that is missing or says something else would have it; and its own are
    /// the pull request it continues and those its earlier attempts opened.
    #[test]
    fn what_a_cycle_may_merge_is_what_its_start_settled() {
        let d = tehas_core::testdir::TestDir::new("prepare-merging");
        fs::create_dir_all(Home::new(d.path()).cycles_dir()).unwrap();
        let file = d.join("prepared");
        let at = |text: &str| {
            fs::write(&file, text).unwrap();
            merging(d.path(), 7, &file, "main")
        };
        let into = Merging::Into(tehas_ports::Branch::new("main").unwrap());
        let both = r#"{"merging": {"setting": true, "file": true}, "continues": {"pr": 40}}"#;
        assert_eq!(at(both), (into.clone(), BTreeSet::from([40])));

        opened_changes::add(d.path(), 7, 50).unwrap();
        opened_changes::add(d.path(), 8, 51).unwrap();
        assert_eq!(at(both), (into, BTreeSet::from([40, 50])));
        for (text, why) in [
            (
                r#"{"merging": {"setting": false, "file": true}}"#,
                Why::MergeSetting,
            ),
            (
                r#"{"merging": {"setting": true, "file": false}}"#,
                Why::MergeFile,
            ),
            (
                r#"{"merging": {"setting": "1", "file": "true"}}"#,
                Why::MergeBoth,
            ),
            ("{}", Why::MergeBoth),
            ("not json", Why::MergeBoth),
        ] {
            let got = at(text);
            assert_eq!(got, (Merging::No(why), BTreeSet::from([50])), "{text}");
        }

        fs::write(opened_changes::path(d.path(), 7), "[").unwrap();
        assert_eq!(at(both).1, BTreeSet::from([40]));
        fs::remove_file(&file).unwrap();
        let none = merging(d.path(), 7, &file, "main");
        assert_eq!(none, (Merging::No(Why::MergeBoth), BTreeSet::new()));
    }
}
