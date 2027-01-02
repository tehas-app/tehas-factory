//! `tehas-dispatch poll`: one poll of the queue, as tehasbot dispatch runs it
//! once its settings are loaded. The dispatcher's lock, the checks before any
//! call, the snapshot and its decision, what the poll publishes, the actions
//! in the order of the lines between them, and the end every poll that held
//! the lock has: tidy, its cost and the analytics.
//!
//! The rules of a poll, its settings, its seams for tests and its exit statuses
//! are console/src/usage/dispatch.txt, which `tehas help dispatch` prints.
//! `console run` (console/src/run.rs) loads the settings and starts this.
//!
//! The gates of a start (systemd's answer, the code index, the checkout), the
//! journal settled first and the setting that chooses this poll are the next
//! parts of #254: nothing runs this yet.
//!
//! The bash poll's end is an EXIT trap, which a SIGTERM runs too. This one
//! runs when the poll returns: a poll systemd stops records no cost and runs
//! no tidy, and the next poll's tidy does that one's.

use crate::apply::start::Host;
use crate::apply::Writer;
use crate::clock::iso_now;
use crate::decide::{decide_held, iso, root_goes, Action, Halt, HeldIssue, LabelChange, PlanStep};
use crate::read::build::{fill, may_start, snapshot, Sources};
use crate::read::host::{hostname, push_fault_aged_out};
use crate::read::run::Calls;
use crate::snapshot::{Base, Issue, Labels, PlanRow, Work};
use crate::{Settings, Snapshot};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};
use tehas_core::credit::Credits;
use tehas_core::hold::{Held, Report, HELD_TEXT_MAX};
use tehas_core::hold_reads::{HoldAsk, HoldPorts, Holds};
use tehas_core::home::{Home, Live, State};
use tehas_core::left_containers;
use tehas_core::poll_cost::{read_tally, Writes};
use tehas_core::verb::Verb;

/// How long a held dispatcher lock may last before it is said to hang.
const HANG: u64 = 1800;

/// How old `live/status.json` may be before a poll refreshes it at its start:
/// five minutes, a timer's stretch of polls. Below it the file is the reading
/// of a poll that just ran, and the snapshot of a poll that starts nothing
/// would not change it.
const STATUS_AGE: i64 = 300;

/// Whether this poll runs the status at its start: yes when
/// `live/status.json` under `home` is missing, cannot be read, or was written
/// `STATUS_AGE` seconds ago or longer ago. `now` is the poll's second, so a
/// test asks the question of any age without sleeping. A file whose time the
/// host would not answer is treated as one too old: the status is then the way
/// to find out what it holds.
pub fn status_due(home: &Path, now: i64) -> bool {
    let made = std::fs::metadata(Home::new(home).live(Live::Status))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    made.is_none_or(|made| now.saturating_sub(made) >= STATUS_AGE)
}

/// An adapter read the poll could not make: its line in the log, and on the
/// host's record of failed calls that health counts (tehas_core::adapter_fails)
/// as the answer that could not be read. A read that cannot be typed has no
/// class to name: the record holds the one fixed line for what could not be
/// read, so health keeps its window; the words of the log line name no class.
fn failed_read(home: &Path, dry: bool, line: &str) {
    say(line);
    if !dry {
        tehas_core::adapter_fails::note_label(
            home,
            tehas_core::time::now(),
            "the adapter's answer could not be read",
        );
    }
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

fn secs(k: &str, default: u64) -> Duration {
    Duration::from_secs(env(k).parse().unwrap_or(default))
}

/// The directory of this program, libexec: where the bash poll's `$here`
/// finds health, status, the console and plan.
pub fn here(home: &Path) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| home.join("libexec"))
}

/// A line of the poll's log, as log() prints it.
fn say(line: &str) {
    debug_assert!(tehas_core::log_line::is_formed(line), "{line}");
    tehas_core::outln!("{} {line}", iso_now());
}

/// The warnings of the snapshot's read of state/refresh.
fn refresh_warn(snap: &Value) -> impl Iterator<Item = &str> {
    snap["refresh_warn"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// What a command printed, as the bash poll lets it through.
fn pass(lines: &[String]) {
    for l in lines {
        tehas_core::outln!("{l}");
    }
}

/// A step of the poll beside its decision that writes or starts something. The one
/// place that asks for such a step whether the poll is dry: both ways are named,
/// `act`, and the lines that a dry poll says in its place.
fn beside(
    dry: bool,
    w: &mut Writer,
    would: impl FnOnce(&mut Writer) -> Vec<String>,
    act: impl FnOnce(&mut Writer, &mut Vec<String>),
) {
    let mut lines = Vec::new();
    match dry {
        true => lines = would(w),
        false => act(w, &mut lines),
    }
    for l in &lines {
        say(l);
    }
}

/// The status command, what it printed, and a WARN when it did not end 0.
fn refresh_status(w: &mut Writer) {
    let mut printed = Vec::new();
    let mut log = Vec::new();
    w.status(&mut printed, &mut log);
    pass(&printed);
    for l in &log {
        say(l);
    }
}

/// The kernel's clock ticks per second, AT_CLKTCK of a process's auxiliary
/// vector (/proc/<pid>/auxv): what sysconf(_SC_CLK_TCK) answers, read without
/// libc. None when the vector does not hold it.
fn clock_ticks_of(auxv: &[u8]) -> Option<u64> {
    const AT_CLKTCK: u64 = 17;
    const WORD: usize = std::mem::size_of::<usize>();
    let word = |c: &[u8]| c.try_into().map(usize::from_ne_bytes).unwrap_or(0) as u64;
    auxv.as_chunks::<{ 2 * WORD }>()
        .0
        .iter()
        .map(|pair| (word(&pair[..WORD]), word(&pair[WORD..])))
        .find(|&(key, _)| key == AT_CLKTCK)
        .map(|(_, v)| v)
        .filter(|&v| v > 0)
}

/// This process's clock ticks per second; 100, Linux's USER_HZ, when its
/// auxiliary vector cannot be read.
fn clock_ticks() -> u64 {
    clock_ticks_of(&std::fs::read("/proc/self/auxv").unwrap_or_default()).unwrap_or(100)
}

/// The CPU time in milliseconds of a process and of the children it waited
/// for, from its /proc/<pid>/stat: utime, stime, cutime and cstime, fields 14
/// to 17. 0 for a stat it cannot read.
fn cpu_ms(stat: &str, ticks: u64) -> i64 {
    let rest: Vec<&str> = stat
        .rsplit_once(')')
        .map(|(_, r)| r.split_whitespace().collect())
        .unwrap_or_default();
    let sum: u64 = (11..15)
        .filter_map(|i| rest.get(i)?.parse::<u64>().ok())
        .sum();
    (sum.saturating_mul(1000) / ticks.max(1)) as i64
}

/// The records of a tehas older than v0.30, which a v0.30 install imported:
/// one still here means the store has no row for it, and no row is not "none".
/// This release imports none, so the poll stops and says what to do.
fn old_record(home: &Path) -> Option<String> {
    let named = |dir: &str, ok: &dyn Fn(&str) -> bool| -> Option<String> {
        let mut names: Vec<String> = std::fs::read_dir(home.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| ok(n))
            .collect();
        names.sort();
        names.first().map(|n| format!("{dir}/{n}"))
    };
    let starts = |n: &str, p: &str| {
        n.strip_prefix(p)
            .and_then(|r| r.chars().next())
            .is_some_and(|c| ('1'..='9').contains(&c))
    };
    let cycle_ends = [
        ".approved.json",
        ".park",
        ".by",
        ".requeued",
        ".taken",
        ".rukas",
        ".quiet",
        ".image",
        ".settings",
        ".branch",
        ".history.jsonl",
    ];
    named("state/cycles", &|n| {
        starts(n, "") && cycle_ends.iter().any(|e| n.ends_with(e))
    })
    .or_else(|| {
        named("state", &|n| {
            starts(n, "park-") && (n.ends_with(".id") || n.ends_with(".json"))
        })
    })
    .or_else(|| named("state", &|n| starts(n, "plan-") && n.ends_with(".json")))
    .or_else(|| {
        named("state", &|n| {
            starts(n, "plan-")
                && [".json.brief", ".json.answer", ".json.turn", ".json.keep"]
                    .iter()
                    .any(|e| n.ends_with(e))
        })
    })
    .or_else(|| {
        named("state/cycles", &|n| {
            starts(n, "plan-") && n.ends_with(".history.jsonl")
        })
    })
    .or_else(|| {
        named("state", &|n| {
            starts(n, "plan-") && n.ends_with(".history.jsonl")
        })
    })
}

/// tehas_store_ready: the store installed and its file a plain one.
/// The words a poll says before anything else when the install or its
/// records are not this release's: the two guards `run_poll` runs behind the
/// lock, said on the site-less road before the site's refusal, so a host
/// holding records of an older tehas is never answered with a word about the
/// adapter. None when both guards hold.
pub fn guard_words(home: &Path) -> Option<String> {
    if !store_ready(home) {
        return Some("ERROR: the state store is not installed (run install.sh)".to_string());
    }
    old_record(home).map(|old| {
        format!(
            "ERROR: records of an older tehas at {}/{old}; this release does not import them: move them out of state/",
            home.display()
        )
    })
}

fn store_ready(home: &Path) -> bool {
    let bin = tehas_core::file::runnable(&home.join("libexec/store"));
    let db = std::fs::symlink_metadata(Home::new(home).state(State::StoreDb))
        .is_ok_and(|m| m.file_type().is_file());
    bin && db
}

/// A verb of tehasbot and its arguments: the command a test named, or
/// `tehasbot <verb>` of the install this program is in.
fn tehasbot_command(named: Option<String>, here: &Path, verb: &str) -> (String, Vec<String>) {
    match named {
        Some(cmd) => (cmd, Vec::new()),
        None => (
            here.join("../bin/tehasbot").to_string_lossy().into_owned(),
            vec![verb.to_string()],
        ),
    }
}

/// The writes of a poll, with the host's commands as the settings name them.
/// The console takes a verb; a stand-in named by TEHAS_TIDY_CMD takes none.
fn tidy_args(hook: bool) -> Vec<String> {
    own_words(hook, &["tidy", "run"])
}

/// The words of the install's own command, none for a test's hook.
fn own_words(hook: bool, words: &[&str]) -> Vec<String> {
    if hook {
        Vec::new()
    } else {
        words.iter().map(|w| w.to_string()).collect()
    }
}

/// The poll's own defaults for the two bounds of a planning turn: seconds a
/// turn may run, and turns a session may take.
const PLAN_DEFAULTS: (u64, u64) = (3600, crate::settings::PLAN_MAX_TURNS);

/// One bound of a planning turn as the poll was given it, read by the rule
/// the settings load reads it with, so the poll refuses what the load
/// refuses. Unset or empty is the poll's default. A value whose bytes are no
/// text is refused, not taken as unset.
fn plan_bound(
    name: &str,
    given: Option<std::ffi::OsString>,
    default: u64,
    max: Option<u64>,
) -> Result<u64, String> {
    let invalid = |why: &str| tehas_core::settings::invalid(name, why);
    let Some(given) = given else {
        return Ok(default);
    };
    let text = given
        .to_str()
        .ok_or_else(|| invalid("expected a positive whole number"))?;
    if text.is_empty() {
        return Ok(default);
    }
    tehas_core::settings::rules::check(name, text).map_err(|why| invalid(&why))?;
    let n: u64 = text
        .parse()
        .map_err(|_| invalid("expected a positive whole number"))?;
    match max {
        Some(max) if n > max => Err(format!(
            "{name} ({n}) is more than {max}: a planning turn may take at most two hours"
        )),
        _ => Ok(n),
    }
}

/// The timeout and the turns of a planning turn, from these two values of
/// TEHAS_PLAN_TIMEOUT and TEHAS_PLAN_MAX_TURNS.
fn plan_bounds(
    timeout: Option<std::ffi::OsString>,
    turns: Option<std::ffi::OsString>,
) -> Result<(u64, u64), String> {
    Ok((
        plan_bound(
            "TEHAS_PLAN_TIMEOUT",
            timeout,
            PLAN_DEFAULTS.0,
            Some(tehas_core::settings::rules::PLAN_TIMEOUT_MAX),
        )?,
        plan_bound("TEHAS_PLAN_MAX_TURNS", turns, PLAN_DEFAULTS.1, None)?,
    ))
}

fn plan_bounds_of_env() -> Result<(u64, u64), String> {
    plan_bounds(
        std::env::var_os("TEHAS_PLAN_TIMEOUT"),
        std::env::var_os("TEHAS_PLAN_MAX_TURNS"),
    )
}

/// The seconds of the snapshot's caps probe, by the core's one reading; the
/// words of a refusal name the setting and the shape it accepts.
fn caps_wait_of_env() -> Result<u64, String> {
    tehas_core::sandbox::caps_wait().map_err(|shape| format!("TEHAS_CAPS_WAIT must be {shape}"))
}

fn writer(
    home: &Path,
    settings: &Settings,
    poll_at: i64,
    before: i64,
    events: tehas_ports::events::Dispatcher,
) -> Writer {
    // run_poll refused a bound that does not read before it built this.
    let plan = plan_bounds_of_env().unwrap_or(PLAN_DEFAULTS);
    let libexec = home.join("libexec");
    let opt = |k: &str| Some(env(k)).filter(|v| !v.is_empty());
    let here = here(home);
    let or =
        |k: &str, d: &str| opt(k).unwrap_or_else(|| here.join(d).to_string_lossy().into_owned());
    let health_cmd = tehasbot_command(opt("TEHAS_HEALTH_CMD"), &here, "health");
    let status_cmd = tehasbot_command(opt("TEHAS_STATUS_CMD"), &here, "status");
    let analytics = libexec.join("analytics");
    let analytics = (env("TEHAS_ANALYTICS") == "on" && analytics.is_file())
        .then(|| analytics.to_string_lossy().into_owned());
    Writer {
        repo: settings.repo.clone(),
        home: home.to_path_buf(),
        // The poll has no gh side: the Writer carries none, and its calls
        // run none. GitHub is reached through the ports alone.
        docker: "docker".into(),
        calls: Calls::for_poll(
            secs("tehas_store_bound", 20),
            home.join("libexec/store").to_string_lossy().into_owned(),
        ),
        poll_at,
        // The poll asked for its row, and said nothing of it: both are the
        // state of one poll, made here and not by its parts.
        row_not_begun: false,
        before,
        // The fixed retry and poll steps of apply, at the values the bash
        // dispatcher used: not settings of the instance.
        store_retry: Duration::from_secs(1),
        host: Host {
            name: hostname(),
            allowed: env("TEHAS_ALLOWED_LABELERS")
                .split_whitespace()
                .map(str::to_string)
                .collect(),
            millwright: crate::settings::account(&env("TEHAS_MILLWRIGHT_LOGIN")).to_string(),
            refused_labels: Vec::new(),
            bot: env("TEHAS_BOT_LOGIN"),
            owner: env("TEHAS_ASSIGNEE"),
            systemctl: "systemctl".into(),
            start_cmd: opt("TEHAS_CYCLE_START_CMD"),
            stop_cmd: opt("TEHAS_CYCLE_STOP_CMD"),
            start_wait: secs("TEHAS_CYCLE_START_WAIT", 30),
            status_cmd: status_cmd.0,
            status_args: status_cmd.1,
            health_cmd: health_cmd.0,
            health_args: health_cmd.1,
            tidy_cmd: or("TEHAS_TIDY_CMD", "console"),
            tidy_args: tidy_args(opt("TEHAS_TIDY_CMD").is_some()),
            analytics,
            // tehas_analytics_wait: 1 to 999 seconds, else 5.
            analytics_wait: Duration::from_secs(
                Some(env("TEHAS_ANALYTICS_WAIT"))
                    .filter(|v| {
                        (1..=3).contains(&v.len())
                            && !v.starts_with('0')
                            && v.bytes().all(|b| b.is_ascii_digit())
                    })
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(5),
            ),
            work_dir: env("TEHAS_WORK_DIR"),
            user_home: env("HOME"),
            done_wait: secs("TEHAS_CYCLE_DONE_WAIT", 330),
            image: env("PI_ENSEMBLE_IMAGE"),
            container_mb: 0,
            plan_cmd: match opt("TEHAS_PLAN_CMD") {
                Some(cmd) => vec![cmd],
                None => vec![
                    here.join("../bin/tehas").to_string_lossy().into_owned(),
                    "plan".into(),
                ],
            },
            plan_start_cmd: opt("TEHAS_PLAN_START_CMD"),
            pin_cmd: Some(here.join("tehas-cycle"))
                .filter(|p| opt("TEHAS_PLAN_CMD").is_none() && p.is_file())
                .map(|p| p.to_string_lossy().into_owned()),
            plan_timeout: plan.0,
            plan_max_turns: plan.1,
            systemd_run: "systemd-run".into(),
            lock_poll: Duration::from_millis(500),
            launch_poll: Duration::from_millis(500),
            read_only: env("TEHAS_READ_ONLY") == "1",
            checkout: env("TEHAS_WORK_REPO"),
            branch: settings.branch.clone(),
            git: "git".into(),
            // The unit has none of the poll's settings: bin/tehas loads them.
            index_cmd: or("TEHAS_INDEX_CMD", "../bin/tehas"),
            index_args: own_words(opt("TEHAS_INDEX_CMD").is_some(), &["index"]),
            index_start_cmd: opt("TEHAS_INDEX_START_CMD"),
            // timeout's 0 is no bound.
            fetch_wait: match env("TEHAS_FETCH_WAIT").parse::<u64>() {
                Ok(0) => Duration::from_secs(u64::from(u32::MAX)),
                Ok(n) => Duration::from_secs(n),
                Err(_) => Duration::from_secs(120),
            },
        },
        ended: None,
        status_due: false,
        changed: false,
        port_calls: Default::default(),
        wrote: Default::default(),
        unposted: 0,
        starts: 0,
        fetched: false,
        looked: HashMap::new(),
        unclosed: Default::default(),
        turned_down: false,
        settle_seconds: tehas_core::sandbox::settle_seconds(),
        open_unread: false,
        waited: String::new(),
        waits: String::new(),
        was_held: false,
        say_now: Some(say),
        plans_ended: Vec::new(),
        asked_again: false,
        events,
        // Made once the poll's wiring opens the site: run_poll.
        ports: None,
        // The wiring's, set with the handles: run_poll.
        let_go: Arc::new(|| {}),
        // The wiring's, set with the handles: run_poll.
        mark_of: Arc::new(|_| None),
        named_link: Arc::new(|urls| {
            urls.iter()
                .map(|_| crate::apply::LinkRead::NoItem)
                .collect()
        }),
        assignee: None,
        credits: None,
        ready_off: Vec::new(),
        lifted: Vec::new(),
    }
}

/// What a poll's actions could change: the reason its end runs the status
/// again and takes a sample. A poll that starts, stops, writes or turns
/// nothing leaves both to the next poll that does, and idle polls are the
/// common ones.
#[derive(Debug, Default)]
struct Changed {
    /// A write to GitHub, a start, a stop, or a poll that ended inside a step
    /// it could not finish: the queue itself changed, so the status's files
    /// are out of date.
    queue: bool,
}

/// The poll's end, run however it ended once it held the lock: tidy once
/// past the bot's checks, then, unless dry, its cost and the analytics.
pub struct End {
    dry: bool,
    tidy: bool,
    started: f64,
    calls: u32,
    /// The calls the poll made through the adapter; `calls` holds them too.
    adapter: u32,
    /// The writes of the poll that the site took, by kind.
    wrote: Writes,
    starts: u32,
    changed: Changed,
}

impl End {
    /// tidy, as this end sends it: with `--dry-run` only of a dry poll, which
    /// is how the bash's trap sends it too.
    /// Its answer is what tidy asked of the site: it is a program of its own,
    /// with handles of its own, so it says its count in a tally. A stand-in
    /// named by TEHAS_TIDY_CMD is asked for none, and a dry poll has no cost.
    fn runs_tidy(&self, w: &mut Writer, printed: &mut Vec<String>) -> (u32, Writes) {
        let mut args = w.host.tidy_args.clone();
        let mut tally = None;
        if self.dry {
            args.push("--dry-run".into());
        } else if !args.is_empty() {
            tally = w.scratch("tally");
        }
        if let Some(file) = &tally {
            args.extend(["--tally".into(), file.to_string_lossy().into_owned()]);
        }
        w.status_of(&w.host.tidy_cmd.clone(), &args, printed);
        let Some(file) = tally else {
            return Default::default();
        };
        // No file is a tidy that stopped before its first call.
        let said = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        read_tally(&said)
    }

    /// An end of a poll that got past the bot's login, for a test of the host
    /// commands below: `dry` is all any of them reads, so the rest are an idle
    /// poll's, and a test of these three runs neither the cost nor the status
    /// of a real end, which need the home and the tally.
    #[cfg(test)]
    pub fn host_of(dry: bool) -> End {
        End {
            dry,
            tidy: true,
            started: 0.0,
            calls: 0,
            adapter: 0,
            wrote: Writes::default(),
            starts: 0,
            changed: Changed::default(),
        }
    }

    /// The three host commands of a poll, each the way the poll sends it: tidy
    /// as this end sends it, the status, and health as `run_health` sends
    /// it. Reached through `End`, so the arguments are the ones a poll gives.
    #[cfg(test)]
    pub fn runs_host_commands(&self, w: &mut Writer, printed: &mut Vec<String>) {
        self.runs_tidy(w, printed);
        w.status(printed, &mut Vec::new());
        w.health(printed, &mut Vec::new());
    }

    fn run(&mut self, w: &mut Writer) {
        if self.tidy {
            let mut printed = Vec::new();
            let (calls, wrote) = self.runs_tidy(w, &mut printed);
            self.calls += calls;
            self.adapter += calls;
            self.wrote += wrote;
            pass(&printed);
        }
        if self.dry {
            return;
        }
        // The status and the sample below follow work, not the clock, and keep
        // their order: the sample reads the status's files. A poll that
        // started, stopped, wrote or turned nothing leaves both to the next
        // poll that does - the poll's cost is still recorded, as health and
        // status read it whatever the last poll did.
        if self.changed.queue {
            refresh_status(w);
        }
        let started = format!("{:.6}", self.started);
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
        let cpu = cpu_ms(&stat, clock_ticks()).to_string();
        let calls = self.calls.to_string();
        let adapter = self.adapter.to_string();
        if let Err(f) = w.calls.store(&Verb::PollRecord {
            started,
            cpu_ms: cpu,
            calls,
            adapter,
            writes: self.wrote.to_string(),
            starts: self.starts.to_string(),
        }) {
            say(&format!(
                "WARN: the cost of the poll was not recorded ({})",
                f.get("word").and_then(Value::as_str).unwrap_or("")
            ));
        }
        let mut log = Vec::new();
        // The sample of the queue as the status above wrote it; the rule is
        // stated at the status. Nothing else of the end reads the analytics
        // database: the prune of the old poll asked the same question the
        // writes answer for themselves, since `run`, `plan`, `event` and
        // `sample` each prune after they write (#1769).
        if self.changed.queue {
            w.analytics(&["sample".into()], &mut log);
        }
        for l in &log {
            say(l);
        }
    }
}

/// The settings with the app's login in them when the poll started without
/// one: a mint of this poll wrote state/github/login after the load. The
/// bot and the millwright are that login, in the environment too, for what the
/// poll starts. None when the settings already name a bot or no login is kept.
fn adopt_login(home: &Path, settings: &Settings) -> Option<Settings> {
    if !settings.bot_login.is_empty() {
        return None;
    }
    let login = tehas_core::settings::adoptable_login(home)?;
    let mut now = settings.clone();
    now.bot_login = login.clone();
    if now.millwright.is_empty() {
        now.millwright = crate::settings::account(&login).to_string();
    }
    for name in ["TEHAS_BOT_LOGIN", "TEHAS_MILLWRIGHT_LOGIN"] {
        if std::env::var_os(name).is_none_or(|v| v.is_empty()) {
            std::env::set_var(name, &login);
        }
    }
    Some(now)
}

/// The poll's lock: `state/dispatch.lock` opened and its flock taken as a
/// `Held`, so the drop unlocks before the close: a child another thread
/// forked while the lock was taken would keep it held until its exec, and
/// the next poll would skip on a lock that is gone. Err is that the file
/// could not be opened, None that another poll holds it.
fn take_poll_lock(layout: &Home) -> Result<Option<tehas_core::lock::Held>, ()> {
    let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(layout.state(State::DispatchLock))
    else {
        return Err(());
    };
    match tehas_core::lock::Held::try_take(file) {
        Ok(held) => Ok(Some(held)),
        Err((_, _)) => Ok(None),
    }
}

/// One poll. The exit status the bash poll would end with.
pub fn run_poll(
    home: &Path,
    settings: &Settings,
    dry: bool,
    events: tehas_ports::events::Dispatcher,
    wiring: crate::apply::Wiring,
) -> i32 {
    // The poll hands both bounds to the unit of a turn, so a value it cannot
    // read stops it before the lock, a write or any call.
    if let Err(why) = plan_bounds_of_env() {
        say(&format!("ERROR: {why}"));
        return 78;
    }
    // The snapshot's caps probe waits by this setting, so a value the poll
    // cannot read stops it before the lock, a write or any call.
    if let Err(why) = caps_wait_of_env() {
        say(&format!("ERROR: {why}"));
        return 78;
    }
    let layout = Home::new(home);
    for d in [layout.cycles_dir(), home.join("logs"), layout.live_dir()] {
        let _ = std::fs::create_dir_all(d);
    }
    let (taken, stuck) = (
        layout.state(State::DispatchTaken),
        layout.state(State::DispatchStuck),
    );
    let lock = match take_poll_lock(&layout) {
        Err(()) => {
            say("ERROR: could not open the dispatcher's lock");
            return 1;
        }
        Ok(None) => {
            // A poll that is not dry says it on stderr: a person who typed it
            // sees why it did nothing.
            const HELD: &str = "another poll holds the dispatcher's lock";
            if dry {
                say(HELD);
            } else {
                eprintln!("{} {HELD}", iso_now());
            }
            let first = |p: &PathBuf| {
                std::fs::read(p)
                    .map(|b| {
                        String::from_utf8_lossy(&b[..b.len().min(16)])
                            .lines()
                            .next()
                            .unwrap_or("")
                            .to_string()
                    })
                    .unwrap_or_default()
            };
            let at = first(&taken);
            let digits = !at.is_empty() && at.bytes().all(|b| b.is_ascii_digit());
            if let Some(t) = at.parse::<u64>().ok().filter(|_| digits) {
                if at.len() <= 12
                    && tehas_core::time::now().saturating_sub(t as i64) > HANG as i64
                    && (dry || first(&stuck) != at)
                {
                    say(&format!("WARN: the dispatcher's lock has been held since {}, more than {HANG}s: a poll hangs, and no poll runs until it ends", iso(t)));
                    if !dry && std::fs::write(&stuck, format!("{at}\n")).is_err() {
                        say(&format!("WARN: could not write {}", stuck.display()));
                    }
                }
            }
            return 0;
        }
        Ok(Some(lock)) => lock,
    };
    // A cycle that ended asked for a poll, and this is it: taken only now,
    // once the lock is ours. A poll that found it held would drop the ask of
    // the running one, and the freed slot would wait for the timer.
    if !dry {
        let _ = std::fs::remove_file(layout.state(State::DispatchAgain));
    }
    if std::fs::write(&taken, format!("{}\n", tehas_core::time::now())).is_err() {
        say(&format!("WARN: could not write {}", taken.display()));
    }
    if !store_ready(home) {
        say("ERROR: the state store is not installed (run install.sh)");
        return 78;
    }
    if let Some(old) = old_record(home) {
        say(&format!(
            "ERROR: records of an older tehas at {}/{old}; this release does not import them: move them out of state/",
            home.display()
        ));
        return 78;
    }
    let work_dir = PathBuf::from(std::env::var("TEHAS_WORK_DIR").unwrap_or_default());
    let works = work_dir.parent().unwrap_or(Path::new("/"));
    if !dry {
        let secs = std::env::var("TEHAS_POLL_SECS").ok();
        let secs: u64 = secs.and_then(|s| s.parse().ok()).unwrap_or(120);
        if let Err(e) = tehas_core::tree_ages::count(home, works, 2 * secs) {
            say(&format!("WARN: the age of the workspaces could not be counted ({e}), so none gets older by this poll"));
        }
    }
    let started = tehas_core::time::now_f64();
    let adopted = adopt_login(home, settings);
    let settings = adopted.as_ref().unwrap_or(settings);
    let mut w = writer(home, settings, 0, tehas_core::time::now(), events);
    // Before the decision, so that an issue whose container stays takes no place.
    let docker = tehas_core::sandbox::DOCKER;
    beside(
        dry,
        &mut w,
        |_| left_containers::would_end(home, docker, works),
        |_, lines| lines.extend(left_containers::end(home, docker, works)),
    );
    w.assignee = match wiring.assignee {
        Some(Ok(id)) => Some(id),
        Some(Err(why)) => {
            say(&format!(
                "WARN: the assignee could not be resolved ({why}), so this poll's claims go without one"
            ));
            None
        }
        None => None,
    };
    // The poll has no gh side and takes no token of its own: the ports'
    // handles are opened on the program's kept site alone. A wiring that
    // cannot make them leaves the rows of the ports open: the settle says so
    // of each.
    w.ports = (wiring.handles)(home, &w.repo, w.port_calls.clone()).ok();
    // The runs the poll starts ride the dispatcher's socket on a link of
    // their own: the poll lets go of its site's link before each of them.
    w.let_go = wiring.let_go.clone();
    // The word to mark map of the poll, made at the same open: the host
    // inverts the site's `mark-name` over the closed mark list once, and
    // every ask's label word is resolved through it (#3325).
    w.mark_of = (wiring.mark_of)(home, &w.repo, w.port_calls.clone());
    // The site's reading of a whole address, made at the open the poll
    // keeps: the plan's end names what its turn filed through it.
    w.named_link = wiring.named_link;
    let mut end = End {
        dry,
        tidy: false,
        started,
        calls: 0,
        adapter: 0,
        wrote: Writes::default(),
        starts: 0,
        changed: Changed::default(),
    };
    let rc = body(
        home,
        settings,
        dry,
        &mut w,
        &mut end,
        wiring.handles,
        wiring.board,
        wiring.identity,
        wiring.mark_name,
        wiring.marker_text,
    );
    // Once for the poll: health counts it, and shows it with its cure.
    if let Some(words) = tehas_adapter_api::caller::query_refused() {
        say(&format!("WARN: {words}"));
        if !dry {
            tehas_core::adapter_fails::note_label(home, tehas_core::time::now(), &words);
        }
    }
    let ports = w.port_calls.load(std::sync::atomic::Ordering::Relaxed) as u32;
    // The calls figure holds the site calls whichever way they went; the
    // adapter figure says how many of them went through the adapter.
    end.calls = ports;
    end.adapter = ports;
    end.wrote = w.wrote;
    end.starts = w.starts;
    end.changed.queue = w.changed;
    end.run(&mut w);
    drop(lock);
    rc
}

/// The board the poll reads its blockers through. One the wiring could not
/// make leaves every blocker unreadable, so its issue stays held, and the
/// poll says why.
fn board_or_said(
    made: tehas_ports::Got<Box<dyn tehas_ports::Board + Send>>,
    said: &mut Vec<String>,
) -> Option<Box<dyn tehas_ports::Board>> {
    made.map(|b| b as Box<dyn tehas_ports::Board>)
        .map_err(|o| {
        said.push(format!(
            "the board could not be made ({}), so no blocker's state is read and every blocked issue stays held",
            tehas_adapter_api::caller::said_briefly(&o)
        ))
    })
    .ok()
}

// The poll's own parts, each made once by `run_poll`.
#[allow(clippy::too_many_arguments)]
fn body(
    home: &Path,
    settings: &Settings,
    dry: bool,
    w: &mut Writer,
    end: &mut End,
    handles: crate::apply::HandlesOf,
    board: crate::apply::BoardOf,
    identity: crate::apply::IdentityOf,
    mark_name: crate::apply::MarkName,
    marker_text: crate::apply::MarkerText,
) -> i32 {
    // The journal first, before GitHub is read for the queue: what a poll
    // that died between two writes left is settled from fresh reads. One that
    // holds nothing open has nothing to settle, which is the case of every
    // poll that did not die: the read is the poll's first call, and an idle
    // poll pays it for no reason. A journal the store would not answer is not
    // an empty one, so its WARN is said and the settling waits for the next
    // poll.
    beside(dry, w, Writer::would_settle, |w, lines| {
        let open = w.journal_open(lines);
        if let Some(open) = open.filter(|open| !open.is_empty()) {
            w.settle_actions(w.before, open, lines);
        }
    });
    beside(dry, w, Writer::would_send_owed, Writer::owed_notes);
    if status_due(home, w.before) {
        let would = "would run the status, which gives the shipped label to each closed issue that a merged pull request closed and that lacks it";
        beside(dry, w, |_| vec![would.into()], |w, _| refresh_status(w));
    }
    let now = w.before;
    let mut src = Sources {
        home,
        calls: Calls::for_poll(
            secs("tehas_store_bound", 20),
            home.join("libexec/store").to_string_lossy().into_owned(),
        ),
        systemctl: "systemctl".into(),
        now,
        models: crate::read::models::Models::read(),
        endpoint: (String::new(), String::new()),
        code_host: None,
        blueprints: None,
        board: None,
        tickets: None,
        mark_name,
        marker_text,
        said: Vec::new(),
        credit: None,
        faults: Vec::new(),
        titles_read: None,
    };
    // The queue read goes through the ports: the board's open work, the
    // tickets' marks, types and closed running issues, and the code host's
    // open pull requests, which the branch's check also reads. The bodies'
    // edit histories read through the blueprints port. The handles come from
    // the same wiring as the writes', and their calls are counted with theirs
    // in the poll's cost. Wiring that cannot make
    // them leaves the board unread, and the poll fails closed on the queue
    // read rather than decide from an empty one.
    {
        let calls = w.port_calls.clone();
        if let Ok(h) = handles(home, &w.repo, calls) {
            src.code_host = Some(h.code_host);
            src.board = Some(h.board);
            src.tickets = Some(h.tickets);
            src.blueprints = Some(h.blueprints);
        }
    }
    // The blockers' states are read through the board, made by the same
    // wiring and counted with the writes' calls.
    let calls = w.port_calls.clone();
    let made = board(home, &w.repo, calls);
    src.board = board_or_said(made, &mut src.said);
    let snap = snapshot(&mut src, settings);
    // What the reads met that their outcome alone does not say, once each:
    // a board that could not be made, a code host that refused the branch's
    // checks, and where the setup page says what its account needs.
    for line in std::mem::take(&mut src.said) {
        say(&format!("WARN: {line}"));
    }
    let mut snap = match snap {
        Ok(s) => s,
        Err(f) => {
            if let Some(kind) = src.faults.last() {
                // The queue's own read failed: the ports know the kind of
                // the failure, so the record holds it rather than a class
                // read out of the line's words.
                say(&f.line);
                // A question the industry does not know is kept once for
                // the poll, at its end.
                if !dry && *kind != tehas_ports::UNKNOWN_QUERY {
                    tehas_core::adapter_fails::note_label(home, tehas_core::time::now(), kind);
                }
            } else {
                failed_read(home, dry, &f.line);
            }
            return 1;
        }
    };
    for l in refresh_warn(&snap) {
        say(l);
    }
    if let Some(next) = src.titles_read.take().filter(|_| !dry) {
        if let Err(e) = crate::read::titles::keep(home, &next) {
            say(&format!("WARN: up to where the titles were read could not be kept, so the next poll reads them again: {e}"));
        }
    }
    // What this poll read of the branch's check, before it decides: a word
    // that no longer stands is gone whatever the poll then does.
    if !dry {
        let check = Snapshot::parse(&snap).checks;
        if let Err(l) = crate::branch_red::keep(home, settings, check.as_ref(), now) {
            say(&l);
        }
    }
    // While a push fault stands nothing starts that could find out that the push
    // works again. Past its wait the poll starts a check that belongs to no
    // issue, when something waits for it. The fault on record still holds this
    // poll. A dry poll says so and starts none.
    if let Some(line) = (!dry).then_some(&*w).and_then(Writer::push_probe_said) {
        say(&line);
    }
    if push_fault_aged_out(snap.get("push_fault").unwrap_or(&Value::Null), w.before)
        && may_start(&snap)
    {
        let would = |_: &mut Writer| vec!["would ask the sandbox whether it can push".to_string()];
        beside(dry, w, would, |w, lines| lines.push(w.push_probe()));
    }
    // Before its first start, and
    // only when one stands ready to be made, the poll asks the image once
    // whether it carries the credential helper a container's git signs with
    // (tehas-app/tehas-factory#5087). An image older than the host carries
    // none; a start that signs with it takes the missing file for a refused
    // push, so without this question every ready issue the poll tried would
    // lose tehas:running and gain needs-human-attention in turn, for a fault
    // of the host that builds itself well. None asks nothing yet; the answer,
    // once taken, stands for the whole poll, and the next poll asks again, so
    // the starts go on by themselves the moment the image is built. A docker
    // that cannot answer is no answer and holds nothing, as ever: the
    // question inside the cycle is the second wall. A dry poll asks nothing.
    let mut helper_ok: Option<bool> = None;
    let mut said_helper = false;
    let (said, refused, pins) = crate::pins::settle(home, &snap);
    for l in &said {
        say(l);
    }
    w.host.refused_labels = refused;
    // Who credits each approval is judged on the pins as the poll settled
    // them, and the poll says which issues wait on their label history.
    let mut credits = credits(home, settings, &mut src, &pins, &Snapshot::parse(&snap));
    // An issue a read of which fails during the decision is held, and the
    // rest decided again (`decide_held`). Whether a comment holds work is
    // read last, once the decision would begin it.
    let mut held = Vec::new();
    let mut holds = Holds::new(now);
    // The issues whose retry the gate stopped: the decision ended on each before it came to
    // the others, so the rest is decided again without it.
    let mut stopped = BTreeSet::new();
    let mut gate = crate::gatestep::GateStep::default();
    let mut gate_begun = None;
    let mut d = loop {
        let mut d = decide_without(
            Snapshot::parse(&snap),
            &stopped,
            settings,
            &credits,
            dry,
            &mut held,
        );
        loop {
            if !fill(&src, &mut snap, &d.needs) {
                if d.hold_asks.is_empty() {
                    break;
                }
                read_holds(
                    &mut src,
                    &d.hold_asks,
                    &d.hold_order,
                    &mut holds,
                    &mut credits,
                    || identity(w.port_calls.clone()),
                );
            }
            d = decide_without(
                Snapshot::parse(&snap),
                &stopped,
                settings,
                &credits,
                dry,
                &mut held,
            );
        }
        // The gate of a cycle start (part 1.2): before any start is applied, a
        // plugin holding the point `hook:before:cycle.started` is asked once at
        // the door for each issue it gates, and a start with no answer starts
        // nothing. A dry poll applies nothing, so it asks nothing either: the
        // door would run the plugin's code for a poll that decides no write.
        if dry {
            break d;
        }
        let begun = *gate_begun.get_or_insert_with(Instant::now);
        let step = crate::gatestep::poll_the_gate(home, settings, &d, now, begun);
        let again = step.stopped_retry(&d);
        gate = step.behind(gate);
        if !again.is_some_and(|n| stopped.insert(n)) {
            break d;
        }
    };
    w.credits = Some(credits.clone());
    for l in crate::gatestep::said(&gate) {
        say(&l);
    }
    // What the gate holds is booked twice over: in the kept book beside
    // the gate code, which the health step reads for the crash loop alert,
    // and in the report's held book, beside the parked holds, where the
    // person reads the lift word. A dry poll writes neither.
    if !dry {
        crate::gatestep::keep(home, &gate);
        crate::gatestep::book_report(&mut d, &gate);
    }
    w.lifted = gate.lifted.clone();
    end.tidy = d.tidy;
    w.host.bot = d.bot.clone();
    write_demand_file(home, &d);
    // Health copies the slice line of live/dispatch.json: with a report in
    // the plan it runs once that report is published, so `tehas status` is
    // not one poll behind it (tehas-app/tehas-factory#5735).
    let mut health_owed = d.demand.is_some();
    if !d.plan.contains(&PlanStep::Report) {
        run_health(w, &mut health_owed);
    }
    // While an update still owes the building of its sandbox image, a cycle
    // would run the new programs on the old image and park the issue it was
    // started for: the poll reads `state/update-pending` once, and while it
    // names sandbox no cycle starts, so the starts wait for the next poll
    // (tehas-app/tehas-factory#5115). The step stays named after a build
    // that failed or one a person ran by hand, until `tehas update
    // --pending` ends well: the line names that command, and each issue held
    // so carries it as its reason in state/starts.json (#5125).
    let sandbox_owed = std::fs::read_to_string(Home::new(home).state(State::UpdatePending))
        .is_ok_and(|b| b.lines().any(|l| l.trim() == "sandbox"));
    let mut said_sandbox = false;
    let mut owed_held: Vec<u64> = Vec::new();
    // The decision's plan: its lines, its actions and the two steps the bash
    // takes where they fall. A poll an action ends logs nothing after it, as
    // the bash exits there.
    // apply reads each action as JSON.
    let actions: Vec<Value> = d.actions.iter().map(Value::from).collect();
    let starts = |a: usize| d.actions[a].is_start();
    let mut k = 0;
    while k < d.plan.len() {
        let step = d.plan[k];
        k += 1;
        let a = match step {
            PlanStep::Say(l) => {
                say(&d.log[l]);
                continue;
            }
            PlanStep::Would(l, a) => {
                match would_step(&d, &gate, a, sandbox_owed) {
                    WouldStep::Say => say(&d.log[l]),
                    WouldStep::Skip => {}
                    WouldStep::Sandbox => {
                        if !said_sandbox {
                            said_sandbox = true;
                            say(SANDBOX_OWED_LINE);
                        }
                    }
                }
                continue;
            }
            PlanStep::SweepLocks => {
                sweep_locks(w, dry);
                continue;
            }
            PlanStep::Report => {
                report(home, w, &d, &snap);
                run_health(w, &mut health_owed);
                continue;
            }
            PlanStep::Act(a) if d.may_apply(a) => a,
            PlanStep::Act(_) => continue,
        };
        // A run of starts is applied as one call; the lines between them are
        // logged after its output.
        let mut end = a + 1;
        let mut held = Vec::new();
        if starts(a) {
            while let Some(&next) = d.plan.get(k) {
                match next {
                    PlanStep::Say(l) => held.push(l),
                    PlanStep::Act(b) if b == end && starts(b) => end += 1,
                    _ => break,
                }
                k += 1;
            }
        }
        // A start the gate held or refused drops out of the run before it
        // reaches the writer: no answer of the door starts no cycle.
        let keep: Vec<Value> = (a..end)
            .filter(|i| gate.keeps(*i))
            .map(|i| actions[i].clone())
            .collect();
        // And a run of starts drops out whole while the update owes its
        // sandbox image: one line each poll says why and what to run.
        let keep = if starts(a) && sandbox_owed && !keep.is_empty() {
            if !said_sandbox {
                said_sandbox = true;
                say(SANDBOX_OWED_LINE);
            }
            owed_held.extend(
                (a..end)
                    .filter(|i| gate.keeps(*i))
                    .filter_map(|i| d.actions[i].issue()),
            );
            Vec::new()
        } else {
            keep
        };
        // And a run of starts drops out whole when the image carries no
        // helper: asked once here, before the first start is applied, the
        // poll then marks no label and spends no approval, and one line
        // each poll names the host's cure (tehas-app/tehas-factory#5087).
        let keep = if starts(a) && !keep.is_empty() && !dry && !settings.image.is_empty() {
            let holds = *helper_ok.get_or_insert_with(|| {
                tehas_core::sandbox::image_holds_helper(&settings.image).unwrap_or(true)
            });
            if !holds {
                if !said_helper {
                    said_helper = true;
                    say(&format!(
                        "holding: the sandbox image {} carries no {}: build it with {} or, for an image of your own, put the helper into it: the starts wait for the next poll",
                        settings.image,
                        tehas_core::sandbox::CREDENTIAL_HELPER,
                        home.join("sandbox/build.sh").display()
                    ));
                }
                Vec::new()
            } else {
                keep
            }
        } else {
            keep
        };
        let done = if keep.is_empty() {
            crate::apply::Applied::default()
        } else {
            w.apply(&keep)
        };
        for l in &done.log {
            say(l);
        }
        pass(&done.printed);
        for a in &done.left {
            say(&format!("WARN: no part of the poll applies the action {a}"));
        }
        if let Some(rc) = done.exit {
            run_health(w, &mut health_owed);
            demand_again(home, w, &d);
            return rc;
        }
        for l in held {
            say(&d.log[l]);
        }
    }
    run_health(w, &mut health_owed);
    demand_again(home, w, &d);
    sandbox_owed_reasons(&mut d.starts, &owed_held);
    if d.exit == 0 && d.tidy && !dry {
        write_starts(home, &d);
    }
    // A dry poll goes through the same steps, whose hands say what they would do.
    if d.exit == 0 && d.tidy && !d.paused {
        let mut root = RootCheck {
            snap: Snapshot::parse(&snap),
            settings,
            credits: &mut credits,
            holds: &mut holds,
            src: &mut src,
            identity,
        };
        let doubts = finish_step(home, root.again(), w, &snap, &d, dry);
        report_again(home, w, &mut d, doubts);
        auto_finish_step(home, root, w, &snap, &d, dry);
    }
    // A poll that held an issue for a read it could not make still says so
    // in its status, having decided the rest.
    if d.exit == 0 && !held.is_empty() {
        return 1;
    }
    d.exit
}

/// [`decide_held`] on `s`, where the retries of `stopped` wait for the gate.
fn decide_without(
    mut s: Snapshot,
    stopped: &BTreeSet<u64>,
    settings: &Settings,
    credits: &Credits,
    dry: bool,
    held: &mut Vec<HeldIssue>,
) -> crate::Decision {
    s.gate_stopped.clone_from(stopped);
    decide_held(&s, settings, credits, dry, held)
}

/// Read what `asks` need for a hold into `credits`, within what the poll's
/// `holds` have left. After it none of them is open.
fn read_holds(
    src: &mut Sources,
    asks: &[HoldAsk],
    order: &[u64],
    holds: &mut Holds,
    credits: &mut Credits,
    identity: impl Fn() -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>>,
) {
    // With no handle nothing was judged, and nothing begins.
    let Some(tickets) = src.tickets.as_mut() else {
        for ask in asks {
            credits.read_holds(ask.issue, None);
        }
        return;
    };
    let ports = HoldPorts {
        blueprints: match src.blueprints.as_mut() {
            Some(b) => Some(&mut **b),
            None => None,
        },
        tickets: &mut **tickets,
        mark_name: &src.mark_name,
        identity,
    };
    for line in holds.read(asks, order, ports, credits) {
        say(&line);
    }
}

/// The epics outside the open work that an approval may come from: those of
/// `finishes` and of the issues owed a retry or a refresh, and of
/// those with a planning session that waits for the answer to its question or
/// for its own turn. A session whose record names what it was opened on asks
/// that epic alone.
fn epics_of(
    snap: &Snapshot,
    work: &tehas_ports::OpenWork,
    finishes: BTreeSet<u64>,
) -> BTreeSet<u64> {
    let parks = snap.owed.iter().flatten().flatten();
    let mut asked = finishes;
    asked.extend(parks.filter_map(|p| p.issue));
    asked.extend(&snap.refresh_requests);
    let asking = (snap.issues.iter()).filter_map(|(n, i)| match &i.question {
        Some(Ok(q)) => match &q.plan {
            PlanRow::Open(p) => Some((*n, &p.view.opened)),
            _ => None,
        },
        _ => None,
    });
    let waiting = (snap.sessions.iter()).filter(|s| s.refused);
    let mut epics = BTreeSet::new();
    for (n, on) in asking.chain(waiting.map(|s| (s.issue, &s.opened))) {
        match on.event {
            Some(_) => epics.extend(on.epic),
            None => {
                asked.insert(n);
            }
        }
    }
    epics.extend(
        asked
            .iter()
            .filter_map(|n| match snap.issues.get(n)?.work.as_ref()? {
                Work::Issue(w) => w.parent,
                Work::Unreadable => None,
            }),
    );
    for (key, item) in work.items.items() {
        if let (tehas_ports::TicketKey::Number(n), Ok(_)) = (key, item) {
            epics.remove(&n.get());
        }
    }
    epics
}

/// The issues of which a finish that no person asks for may begin in this poll:
/// those where the millwright's label asks, and those whose failed end is due
/// and that carry no such label. No other ask needs what the epic says.
fn finishes(home: &Path, settings: &Settings, snap: &Snapshot) -> BTreeSet<u64> {
    use crate::finish::LABEL;
    use tehas_core::events::Events;
    let now = tehas_core::time::now();
    let due = tehas_core::end_fault::all(home).into_iter();
    let due = due.filter(|r| r.due(now) == tehas_core::end_fault::Due::Now);
    let asked = |i: &Issue| match &i.work {
        Some(Work::Issue(w)) => match &w.labels {
            Labels::Names(l) => l.iter().any(|l| l == LABEL),
            _ => false,
        },
        _ => false,
    };
    let bot = crate::settings::account(&settings.bot_login);
    let by_app = |i: &Issue| match &i.events {
        Events::Read(ev) => {
            let state = tehas_core::events::label_state(ev, LABEL);
            let who = crate::settings::account(state.actor());
            !who.is_empty() && (settings.is_millwright(who) || who == bot)
        }
        _ => false,
    };
    let due = due.map(|r| r.issue);
    let due = due.filter(|n| !snap.issues.get(n).is_some_and(asked));
    let asks = snap.issues.iter().filter(|(_, i)| asked(i) && by_app(i));
    due.chain(asks.map(|(n, _)| *n)).collect()
}

/// Who credits each approval: the snapshot's reads judged on `pins`, with
/// the lines of the issues that wait said. A poll that read nothing to
/// judge credits nothing.
fn credits(
    home: &Path,
    settings: &Settings,
    src: &mut Sources,
    pins: &tehas_core::credit::PinState,
    snap: &Snapshot,
) -> tehas_core::credit::Credits {
    use crate::read::credit;
    let approvers = credit::approvers(home, settings);
    let (Some(inputs), Some(_)) = (src.credit.take(), src.tickets.as_ref()) else {
        return credit::nothing(pins, &approvers);
    };
    // What a start used up stays used up: with no mark read, no label
    // starts anything this poll.
    let consumed = crate::read::store::consumed(&mut src.calls);
    if consumed.is_none() {
        say("tehas: the state store's marks of what each start used up could not be read, so no label starts work this poll");
    }
    let Some(tickets) = src.tickets.as_mut() else {
        return credit::nothing(pins, &approvers);
    };
    let j = credit::judge(
        &mut **tickets,
        &inputs.work,
        &inputs.cut,
        &epics_of(snap, &inputs.work, finishes(home, settings, snap)),
        &inputs.answers,
        &inputs.marks_before,
        pins,
        &approvers,
        &src.mark_name,
        consumed.as_ref(),
    );
    for line in &j.lines {
        say(line);
    }
    j.credits
}

/// How long one `tehas-cycle finish` may take: a fetch, a rebase, a push and
/// a pull request.
const FINISH_BOUND: u64 = 600;

/// What a finish that no person asked for asks last: the poll's reads, and
/// what is left of its reads for a hold.
struct RootCheck<'a, 's> {
    snap: Snapshot,
    settings: &'a Settings,
    credits: &'a mut Credits,
    holds: &'a mut Holds,
    src: &'a mut Sources<'s>,
    identity: crate::apply::IdentityOf,
}

impl<'s> RootCheck<'_, 's> {
    /// The same for a step before another one.
    fn again(&mut self) -> RootCheck<'_, 's> {
        RootCheck {
            snap: self.snap.clone(),
            settings: self.settings,
            credits: self.credits,
            holds: self.holds,
            src: self.src,
            identity: self.identity,
        }
    }

    fn stands(&mut self, n: u64, root: &Base, w: &Writer) -> Result<(), Halt> {
        loop {
            let asks = root_goes(&self.snap, self.settings, self.credits, n, root)?;
            if asks.is_empty() {
                return Ok(());
            }
            let site = || (self.identity)(w.port_calls.clone());
            read_holds(self.src, &asks, &[], self.holds, self.credits, site);
        }
    }
}

/// The poll's hands for the finish step: its writes and the host's
/// `tehas-cycle finish`, or the command `TEHAS_FINISH_CMD` names for a test.
struct FinishHands<'a, 's> {
    /// The hands of a dry poll do nothing and say what they would do.
    dry: bool,
    root: RootCheck<'a, 's>,
    w: &'a mut Writer,
    cmd: String,
    home: String,
    repo: String,
    branch: String,
    /// The asks that came to nothing for an account that does not count.
    held: Vec<Held>,
}

impl crate::finish::Hands for FinishHands<'_, '_> {
    fn stands(&mut self, n: u64, root: &Base) -> Result<(), Halt> {
        self.root.stands(n, root, self.w)
    }

    fn goes(&mut self, would: String) -> bool {
        self.goes_on(&would)
    }

    fn unlabel(&mut self, n: u64) -> bool {
        let label = crate::finish::LABEL;
        if !self.goes_on(&format!("would take {label} off #{n}")) {
            return true;
        }
        let done = format!("finish #{n}: {label} off");
        let fail = format!("WARN: label change on #{n} failed: --remove-label {label}");
        let off = LabelChange::new(n, &[label], fail)
            .reread(label, None)
            .log(done);
        let done = self.w.apply(&[Value::from(&Action::Label(off))]);
        let off = done
            .log
            .iter()
            .any(|l| l.starts_with(&format!("finish #{n}: ")));
        for l in done
            .log
            .iter()
            .filter(|l| !l.starts_with(&format!("finish #{n}: ")))
        {
            say(l);
        }
        off && done.exit.is_none()
    }

    fn acted(&mut self, n: u64, by: &str, at: &str) {
        if self.dry {
            return;
        }
        // `ticket.acted` of the ask the step took, keyed on the moment the
        // asker's label event says (T11.9).
        let mut log = Vec::new();
        if let Some(t) = tehas_core::time::from_iso_jq(at) {
            self.w.raise_finish(n, by, t, &mut log);
        }
        for l in log {
            say(&l);
        }
    }

    fn finish(&mut self, n: u64, reason: &str) -> Result<String, String> {
        // The ask takes over a failed end the poll would finish (#1726): a
        // finish is run once.
        let _ = tehas_core::end_fault::remove(Path::new(&self.home), n);
        self.run(n, reason)
    }

    fn say(&mut self, n: u64, reply: crate::finish::Reply) {
        self.post(n, reply);
    }

    fn log(&mut self, line: String) {
        say(&line);
    }

    fn held(&mut self, held: Held) {
        self.held.push(held);
    }
}

impl crate::auto_finish::Hands for FinishHands<'_, '_> {
    fn stands(&mut self, n: u64, root: &Base) -> Result<(), Halt> {
        self.root.stands(n, root, self.w)
    }

    fn goes(&mut self, would: String) -> bool {
        self.goes_on(&would)
    }

    fn finish(&mut self, n: u64, reason: &str) -> Result<String, String> {
        self.run(n, reason)
    }

    fn say(&mut self, n: u64, reply: crate::finish::Reply) {
        self.post(n, reply);
    }

    fn log(&mut self, line: String) {
        say(&line);
    }

    fn keep(&mut self, r: &tehas_core::end_fault::EndFault) -> bool {
        if self.dry {
            return true;
        }
        match tehas_core::end_fault::write(Path::new(&self.home), r) {
            Ok(()) => true,
            Err(why) => {
                say(&format!("WARN: the failed end of #{}: {why}", r.issue));
                false
            }
        }
    }

    fn drop(&mut self, n: u64) {
        if self.dry {
            return;
        }
        if let Err(why) = tehas_core::end_fault::remove(Path::new(&self.home), n) {
            say(&format!(
                "WARN: the failed end of #{n} could not be removed: {why}"
            ));
        }
    }
}

impl FinishHands<'_, '_> {
    /// Whether these hands do what comes next: those of a dry poll say `would`
    /// in its place.
    fn goes_on(&self, would: &str) -> bool {
        if self.dry {
            say(would);
        }
        !self.dry
    }

    /// `tehas-cycle finish` for `n`.
    fn run(&mut self, n: u64, reason: &str) -> Result<String, String> {
        // The step asks `goes` first. This is the wall behind it.
        if self.dry {
            return Err("a dry poll finishes nothing".into());
        }
        let args: Vec<String> = [
            "finish",
            &n.to_string(),
            "--home",
            &self.home,
            "--repo",
            &self.repo,
            "--default",
            &self.branch,
            "--reason",
            reason,
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        let ran = tehas_core::call::run_input_env(
            &self.cmd,
            &args,
            None,
            Duration::from_secs(FINISH_BOUND),
            &[],
        );
        self.w.changed = true;
        if let Some(line) = crate::finish::said(n, &ran) {
            say(&line);
        }
        crate::finish::outcome(n, &ran, FINISH_BOUND)
    }

    /// A finish's reply, its marker typed beside its text.
    fn post(&mut self, n: u64, reply: crate::finish::Reply) {
        let post = Action::Say {
            issue: n,
            say: reply.text,
            markers: reply.markers,
        };
        if self.dry {
            post.would().iter().for_each(|line| say(line));
            return;
        }
        let done = self.w.apply(&[Value::from(&post)]);
        for l in &done.log {
            say(l);
        }
    }
}

/// The finish step (src/finish.rs): the issues that carry `tehas:finish`,
/// what the rules read of each, and the step over them. No slot, no agent and
/// no cycle: a poll that holds, pauses or failed runs none. What it holds for
/// an account comes back, for the report.
fn finish_step(
    home: &Path,
    root: RootCheck,
    w: &mut Writer,
    snap: &Value,
    d: &crate::Decision,
    dry: bool,
) -> Vec<Held> {
    use crate::finish::{by_person, counted, step, turns, Ask};
    use tehas_core::events::Events;
    let settings = root.settings;
    let (numbers, ignored) = counted(root.credits, snap);
    for line in ignored {
        say(&line);
    }
    if numbers.is_empty() {
        return Vec::new();
    }
    let who = crate::read::who::Who::of(home, settings);
    let running: Vec<u64> = snap["running"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["issue"].as_u64())
        .collect();
    let typed = Snapshot::parse(snap);
    let mut asks = Vec::new();
    let numbers = numbers.into_iter().filter(|n| !d.unread.contains(n));
    let (persons, others) = numbers.partition(|n| by_person(root.credits, *n));
    for n in turns(persons, others, tehas_core::time::now()) {
        let issue = &snap["issues"][n.to_string()];
        let labels = issue["work"]["labels"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let marked = labels
            .iter()
            .any(|l| l["name"] == crate::read::queue_shapes::RUNNING);
        // The finish asks judge no comment's edits, so no history is read.
        let words = crate::read::comments::Words {
            marker: &root.src.marker_text,
            who: &who,
        };
        let comments = crate::read::comments::unjudged(
            root.src.tickets.as_deref_mut(),
            root.src.blueprints.as_deref_mut(),
            &words,
            n,
        );
        let approval = match root.src.calls.store(&Verb::ApprovalCurrent { issue: n }) {
            Ok(v) => match crate::read::store::approval_shape(&v) {
                Some(Value::Null) => Ok(None),
                Some(a) => Ok(Some(a)),
                None => Err(()),
            },
            Err(_) => Err(()),
        };
        asks.push(Ask {
            n,
            events: Events::parse(&issue["events"]),
            comments: (*comments).clone(),
            edit: issue["edit"].clone(),
            doubted: typed
                .issues
                .get(&n)
                .map(|i| i.doubted.clone())
                .unwrap_or_default(),
            approval,
            running: marked || running.contains(&n) || d.picked.contains(&n),
        });
    }
    let credits = root.credits.clone();
    let mut hands = finish_hands(home, root, w, dry);
    step(settings, &credits, &asks, &mut hands);
    hands.held
}

fn finish_hands<'a, 's>(
    home: &Path,
    root: RootCheck<'a, 's>,
    w: &'a mut Writer,
    dry: bool,
) -> FinishHands<'a, 's> {
    FinishHands {
        dry,
        cmd: std::env::var("TEHAS_FINISH_CMD")
            .ok()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| {
                here(home)
                    .join("tehas-cycle")
                    .to_string_lossy()
                    .into_owned()
            }),
        home: home.to_string_lossy().into_owned(),
        repo: root.settings.repo.clone(),
        branch: root.settings.branch.clone(),
        root,
        w,
        held: Vec::new(),
    }
}

/// The step that finishes a cycle whose push or pull request failed on
/// GitHub's side (src/auto_finish.rs): the records the cycles left, the issue
/// of each that is due, and the step over them. An issue whose `tehas:finish`
/// the finish step does not ignore is the ask's, and one that runs or starts
/// now waits.
fn auto_finish_step(
    home: &Path,
    root: RootCheck,
    w: &mut Writer,
    snap: &Value,
    d: &crate::Decision,
    dry: bool,
) {
    use crate::auto_finish::{order, step, wants, Case, PER_POLL};
    let records = tehas_core::end_fault::all(home);
    if records.is_empty() {
        return;
    }
    let settings = root.settings;
    let (asked, _) = crate::finish::counted(root.credits, snap);
    let locks = crate::read::host::cycles(home);
    let running: Vec<u64> = snap["running"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["issue"].as_u64())
        .chain(locks.clone().unwrap_or_default())
        .collect();
    // A cycle that cannot be seen may be running: every record is held.
    let unseen = locks.is_none();
    let now = tehas_core::time::now();
    let mut cases = Vec::new();
    for rec in records {
        let n = rec.issue;
        let held = unseen
            || asked.contains(&n)
            || running.contains(&n)
            || d.picked.contains(&n)
            || d.unread.contains(&n);
        cases.push(Case {
            rec,
            held,
            issue: None,
            approval: Ok(None),
        });
    }
    // The step takes the first of those that want a try, in this order.
    let (mut cases, rest): (Vec<_>, Vec<_>) = cases.into_iter().partition(|c| wants(c, now));
    order(&mut cases, now);
    for c in cases.iter_mut().take(PER_POLL) {
        let n = c.rec.issue;
        c.issue = auto_finish_issue(root.src, n).map(|f| {
            let state = if f.closed { "closed" } else { "open" };
            let labels: Vec<Value> = f.marks.iter().map(|w| json!({"name": w})).collect();
            json!({"state": state, "labels": labels})
        });
        c.approval = match root.src.calls.store(&Verb::ApprovalCurrent { issue: n }) {
            Ok(v) => match crate::read::store::approval_shape(&v) {
                Some(Value::Null) => Ok(None),
                Some(a) => Ok(Some(crate::snapshot::Approval::of(&a))),
                None => Err(()),
            },
            Err(_) => Err(()),
        };
    }
    cases.extend(rest);
    let mut hands = finish_hands(home, root, w, dry);
    step(cases, now, &mut hands, settings);
}

/// What the auto finish needs to know of one issue: whether it is closed,
/// and its marks spelled as label words.
struct IssueFacts {
    closed: bool,
    marks: Vec<String>,
}

/// The auto finish's read of one issue, on the tickets port as the start
/// reads its approval (console/src/start.rs). None where the number names no
/// ticket, the site does not answer, or the poll holds no handle: the step
/// then says the issue could not be read, as a failed read did before.
fn auto_finish_issue(src: &mut Sources, n: u64) -> Option<IssueFacts> {
    let mark_name = src.mark_name;
    let number = std::num::NonZeroU64::new(n)?;
    let key = match src.tickets.as_mut()?.what_is(number).ok()? {
        tehas_ports::Item::Ticket(key) => key,
        tehas_ports::Item::Change(_) => return None,
    };
    let depth = tehas_ports::Depth::Cut { notes: 0 };
    let issue = src.tickets.as_mut()?.ticket(&key, depth, None).ok()?;
    Some(IssueFacts {
        closed: issue.digest.state != tehas_ports::TicketState::Open,
        marks: issue.digest.marks.iter().map(mark_name).collect(),
    })
}

/// live/demand.json, as the poll's start writes it. A dry run writes none.
fn write_demand_file(home: &Path, d: &crate::Decision) {
    if let Some(demand) = &d.demand {
        let file = Home::new(home).live(Live::Demand);
        match demand {
            crate::decide::Demand::Unread => {
                let _ = std::fs::remove_file(&file);
            }
            crate::decide::Demand::Counted(_) => write_demand(&file, demand),
        }
    }
}

/// Health, once a poll, while `owed`: a poll that wrote its demand owes it,
/// and a dry run writes neither.
fn run_health(w: &mut Writer, owed: &mut bool) {
    if !std::mem::take(owed) {
        return;
    }
    // TEHAS_HEALTH_CMD is a test's name for it, as TEHAS_STATUS_CMD is;
    // health asks nothing of a code host, the ports answer the reads.
    let mut printed = Vec::new();
    let mut log = Vec::new();
    let rc = w.health(&mut printed, &mut log);
    pass(&printed);
    for l in &log {
        say(l);
    }
    if let Some(how) = crate::apply::start::ended_badly(rc) {
        say(&format!(
            "WARN: the health file could not be written: {} {how}",
            crate::apply::start::named(&w.host.health_cmd, &w.host.health_args)
        ));
    }
}

fn write_demand(file: &Path, demand: &crate::decide::Demand) {
    let mut v = Value::from(demand);
    v["time"] = json!(iso_now());
    // A unique name, not the fixed `demand.json.new` two polls can
    // share: each writer holds its own file until its rename.
    if tehas_core::file::write_atomic(
        file,
        format!("{v}\n").as_bytes(),
        0o644,
        &tehas_core::file::Temp::Unique,
    )
    .is_err()
    {
        say(&format!("WARN: could not write {}", file.display()));
    }
}

/// live/demand.json again, once the poll's actions are done, when they ended
/// a planning session the demand left an issue out for: industry reads the
/// file between polls, and the start of this one counted that issue as
/// held. Health is left to the poll the session's end asked for.
fn demand_again(home: &Path, w: &Writer, d: &crate::Decision) {
    let Some(demand) = &d.demand else { return };
    if let Some(v) = crate::decide::demand_after(demand, &d.demand_planning, &w.plans_ended) {
        write_demand(&Home::new(home).live(Live::Demand), &v);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WouldStep {
    Say,
    Skip,
    Sandbox,
}

fn would_step(
    d: &crate::Decision,
    gate: &crate::gatestep::GateStep,
    a: usize,
    sandbox_owed: bool,
) -> WouldStep {
    let start = d.would.get(a).is_some_and(Action::is_start);
    if start && !gate.keeps(a) {
        return WouldStep::Skip;
    }
    if start && sandbox_owed {
        return WouldStep::Sandbox;
    }
    if !d.may_say(a) {
        return WouldStep::Skip;
    }
    WouldStep::Say
}

/// The line of a poll whose starts wait for the sandbox image an update
/// still owes.
const SANDBOX_OWED_LINE: &str = "wait: an update still owes the sandbox image: no cycle starts until tehas update --pending has ended well";

/// The issues the poll chose and held for the owed sandbox image, in the
/// record as held with that reason: they did not start.
fn sandbox_owed_reasons(record: &mut tehas_core::starts::Record, held: &[u64]) {
    use tehas_core::starts::{code, Reason};
    for (n, reason) in &mut record.issues {
        if reason.is_none() && held.contains(n) {
            *reason = Some(Reason::new(
                code::UPDATE_PENDING,
                "an update still owes the sandbox image: it starts once tehas update --pending has ended well",
            ));
        }
    }
}

/// state/starts.json, what the poll decided of each issue it could start,
/// for `tehas order --json` and `tehas blockers`. A poll that failed leaves
/// the last one.
fn write_starts(home: &Path, d: &crate::Decision) {
    let file = tehas_core::starts::path(home);
    let v = json!(d.starts.written(&iso_now()));
    if tehas_core::file::write_atomic(
        &file,
        format!("{v}\n").as_bytes(),
        0o600,
        &tehas_core::file::Temp::Unique,
    )
    .is_err()
    {
        say(&format!("WARN: could not write {}", file.display()));
    }
}

/// live/dispatch.json through the store, with its time, and the status when
/// its reason changed. A dry run has no report.
fn report(home: &Path, w: &mut Writer, d: &crate::Decision, snap: &Value) {
    let Some(report) = &d.report else {
        return;
    };
    publish_report(home, w, report);
    let before = snap.get("last_why").and_then(Value::as_str).unwrap_or("");
    if report.why.map_or("", |w| w.as_str()) != before {
        refresh_status(w);
    }
}

/// live/dispatch.json again with what the finish step holds for an account:
/// the step runs once the report is written.
fn report_again(home: &Path, w: &mut Writer, d: &mut crate::Decision, doubts: Vec<Held>) {
    let Some(report) = d.report.as_mut().filter(|_| !doubts.is_empty()) else {
        return;
    };
    for h in doubts {
        report.held.retain(|x| x.issue != h.issue);
        report.held.push(Held {
            text: h.text.chars().take(HELD_TEXT_MAX).collect(),
            ..h
        });
    }
    publish_report(home, w, report);
}

fn publish_report(home: &Path, w: &mut Writer, report: &Report) {
    let now = iso_now();
    let v = json!(report.written(Some(&now)));
    let file = Home::new(home).live(Live::Dispatch);
    let made = w.scratch("dispatch").and_then(|p| {
        let mut f: File = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
            .ok()?;
        f.write_all(format!("{v}\n").as_bytes()).ok().map(|()| p)
    });
    match made {
        None => say(&format!("WARN: could not write {}", file.display())),
        Some(tmp) => {
            let t = tmp.to_string_lossy().into_owned();
            if let Err(f) = w.store_try(3, &Verb::PublishDispatch { dispatch: t }) {
                say(&format!(
                    "WARN: could not write {} ({}: {})",
                    file.display(),
                    f.get("word").and_then(Value::as_str).unwrap_or(""),
                    f.get("line").and_then(Value::as_str).unwrap_or("")
                ));
            }
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// The lock files of issues nothing has used for 30 days go, three a poll.
fn sweep_locks(w: &mut Writer, dry: bool) {
    let did = if dry { "would remove" } else { "removed" };
    match w.calls.store(&Verb::SweepLocks { dry_run: dry }) {
        Ok(v) => {
            for n in v
                .get("removed")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                say(&format!("{did} the lock of #{n}: unused for 30 days"));
            }
        }
        Err(f) => say(&format!(
            "WARN: the unused cycle locks were not swept ({}): {}",
            f.get("word").and_then(Value::as_str).unwrap_or(""),
            f.get("line").and_then(Value::as_str).unwrap_or("")
        )),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_error_does_not_hide_an_owed_sandbox_from_a_queued_start() {
        let start = crate::Action::Start(Box::new(crate::decide::CycleStart {
            issue: 7,
            by: "alice".into(),
            how: String::new(),
            at: String::new(),
            given: "approved".into(),
            remove: Vec::new(),
            verb: String::new(),
            log: String::new(),
            text: false,
            body_sha256: String::new(),
            title_sha256: None,
            links: Vec::new(),
            last_edit: None,
            extra: crate::decide::StartExtra::default(),
        }));
        let mut d = crate::Decision {
            would: vec![start],
            ..crate::Decision::default()
        };
        let gate = crate::gatestep::GateStep::default();
        assert_eq!(
            super::would_step(&d, &gate, 0, false),
            super::WouldStep::Say
        );
        d.exit = 1;
        assert_eq!(
            super::would_step(&d, &gate, 0, false),
            super::WouldStep::Skip
        );
        assert_eq!(
            super::would_step(&d, &gate, 0, true),
            super::WouldStep::Sandbox
        );
    }

    #[test]
    fn the_cpu_is_the_four_times_of_the_stat_in_milliseconds() {
        // A command name with a space and a parenthesis, as comm may hold.
        let stat = "42 (a (b) c) S 1 42 42 0 -1 4194560 100 0 0 0 12 3 120 15 20 0 1 0";
        assert_eq!(super::cpu_ms(stat, 100), 1500);
        assert_eq!(super::cpu_ms(stat, 1000), 150);
        assert_eq!(super::cpu_ms("", 100), 0);
        let own = std::fs::read_to_string("/proc/self/stat").unwrap();
        assert!(super::cpu_ms(&own, super::clock_ticks()) >= 0);
    }

    #[test]
    fn the_clock_ticks_are_at_clktck_of_the_auxiliary_vector() {
        let auxv: Vec<u8> = [6usize, 4096, 17, 250, 0, 0]
            .iter()
            .flat_map(|w| w.to_ne_bytes())
            .collect();
        assert_eq!(super::clock_ticks_of(&auxv), Some(250));
        assert_eq!(super::clock_ticks_of(&auxv[..16]), None);
        assert_eq!(super::clock_ticks_of(&[]), None);
        // The kernel gives every process USER_HZ, 100 where tehas runs.
        let own = std::fs::read("/proc/self/auxv").unwrap();
        assert_eq!(super::clock_ticks_of(&own), Some(100));
    }

    #[test]
    fn the_poll_says_each_warning_of_the_refresh_read() {
        let snap = serde_json::json!({"refresh_warn": ["WARN: a", "WARN: b"]});
        assert_eq!(
            super::refresh_warn(&snap).collect::<Vec<_>>(),
            ["WARN: a", "WARN: b"]
        );
        assert_eq!(super::refresh_warn(&serde_json::json!({})).count(), 0);
    }

    #[test]
    fn status_runs_through_tehasbot_unless_a_test_names_a_command() {
        let (cmd, args) =
            super::tehasbot_command(None, std::path::Path::new("/h/libexec"), "status");
        assert_eq!(cmd, "/h/libexec/../bin/tehasbot");
        assert_eq!(args, ["status"]);
    }

    #[test]
    fn health_runs_through_tehasbot_unless_a_test_names_a_command() {
        let (cmd, args) =
            super::tehasbot_command(None, std::path::Path::new("/h/libexec"), "health");
        assert_eq!(cmd, "/h/libexec/../bin/tehasbot");
        assert_eq!(args, ["health"]);
        let named = Some("fake-health".to_string());
        let (cmd, args) =
            super::tehasbot_command(named, std::path::Path::new("/h/libexec"), "health");
        assert_eq!(cmd, "fake-health");
        assert!(args.is_empty());
    }

    use super::*;
    use std::sync::Mutex;

    #[test]
    fn a_planning_bound_is_read_by_the_rule_the_load_reads_it_with() {
        let os = |v: &str| Some(std::ffi::OsString::from(v));
        assert_eq!(plan_bounds(None, None), Ok((3600, 20)));
        assert_eq!(plan_bounds(os(""), os("")), Ok((3600, 20)));
        assert_eq!(plan_bounds(os("7200"), os("5")), Ok((7200, 5)));
        assert_eq!(plan_bounds(os("1"), os("999999999")), Ok((1, 999_999_999)));
        for bad in ["1h", "0", "07200", "-1", " 60", "1e3"] {
            assert_eq!(
                plan_bounds(os(bad), None),
                Err("TEHAS_PLAN_TIMEOUT is not valid: expected a positive whole number".into()),
                "{bad}"
            );
        }
        assert_eq!(
            plan_bounds(os("7201"), None),
            Err("TEHAS_PLAN_TIMEOUT (7201) is more than 7200: a planning turn may take at most two hours".into())
        );
        for bad in ["two", "0", "+3"] {
            assert_eq!(
                plan_bounds(None, os(bad)),
                Err("TEHAS_PLAN_MAX_TURNS is not valid: expected a positive whole number".into()),
                "{bad}"
            );
        }
        assert_eq!(
            plan_bounds(None, os("1000000000")),
            Err("TEHAS_PLAN_MAX_TURNS is not valid: expected at most 9 digits".into())
        );
        use std::os::unix::ffi::OsStringExt;
        assert!(plan_bounds(None, Some(std::ffi::OsString::from_vec(vec![0xff]))).is_err());
    }

    #[test]
    fn the_console_is_told_the_verb_and_a_stand_in_is_told_nothing() {
        assert_eq!(tidy_args(false), ["tidy", "run"]);
        assert!(tidy_args(true).is_empty());
        assert_eq!(own_words(false, &["index"]), ["index"]);
        assert!(own_words(true, &["index"]).is_empty());
    }

    /// The two login variables of this process, put back as they were when the
    /// guard goes, a panic included; held under a lock, since the process's
    /// environment is shared by every test.
    #[allow(dead_code)] // the lock is held, never read
    struct Logins(
        std::sync::MutexGuard<'static, ()>,
        [(&'static str, Option<std::ffi::OsString>); 2],
    );

    impl Logins {
        fn take() -> Logins {
            static LOCK: Mutex<()> = Mutex::new(());
            let held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let names = ["TEHAS_BOT_LOGIN", "TEHAS_MILLWRIGHT_LOGIN"];
            let kept = names.map(|n| (n, std::env::var_os(n)));
            for n in names {
                std::env::remove_var(n);
            }
            Logins(held, kept)
        }
    }

    impl Drop for Logins {
        fn drop(&mut self) {
            for (name, value) in &self.1 {
                match value {
                    Some(v) => std::env::set_var(name, v),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    /// The process's `TEHAS_CAPS_WAIT`, taken off and put back as it was
    /// when the guard goes, a panic included; held under a lock, since every
    /// poll reads it and the tests share the process's environment.
    #[allow(dead_code)] // the lock is held, never read
    struct CapsWait(
        std::sync::MutexGuard<'static, ()>,
        Option<std::ffi::OsString>,
    );

    impl CapsWait {
        fn take() -> CapsWait {
            static LOCK: Mutex<()> = Mutex::new(());
            let held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let kept = std::env::var_os("TEHAS_CAPS_WAIT");
            std::env::remove_var("TEHAS_CAPS_WAIT");
            CapsWait(held, kept)
        }
    }

    impl Drop for CapsWait {
        fn drop(&mut self) {
            match &self.1 {
                Some(v) => std::env::set_var("TEHAS_CAPS_WAIT", v),
                None => std::env::remove_var("TEHAS_CAPS_WAIT"),
            }
        }
    }

    #[test]
    fn a_login_the_first_mint_wrote_is_the_bot_and_the_millwright_of_the_poll() {
        let _env = Logins::take();
        let home = home_of("adopt");
        let none = Settings::parse(&json!({}));
        assert!(adopt_login(&home, &none).is_none(), "no login is kept yet");
        std::fs::create_dir_all(Home::new(&*home).token_dir(tehas_core::home::TokenDir::App))
            .unwrap();
        std::fs::write(Home::new(&*home).state(State::BotLogin), "acme-app[bot]\n").unwrap();
        let got = adopt_login(&home, &none).expect("the kept login is adopted");
        assert_eq!(got.bot_login, "acme-app[bot]");
        assert!(got.is_millwright("acme-app[bot]"));
        assert_eq!(std::env::var("TEHAS_BOT_LOGIN").unwrap(), "acme-app[bot]");
        let named = Settings::parse(&json!({"TEHAS_BOT_LOGIN": "set[bot]"}));
        assert!(adopt_login(&home, &named).is_none(), "a named bot stays");
    }

    /// With an upstream named the load is the one answer for who the bot
    /// is, and it keeps the file's login to the shape of an App: a login
    /// the load refused is adopted by no poll either, so the poll's
    /// settings and the environment of what it starts hold no login the
    /// load would refuse. A login of the App's shape is still adopted,
    /// as the one a mint wrote after the load.
    #[test]
    fn the_poll_adopts_no_login_the_load_refused_by_shape() {
        struct Upstream(Option<std::ffi::OsString>);
        impl Upstream {
            fn name(it: &str) -> Upstream {
                let kept = std::env::var_os("TEHAS_ADAPTER_UPSTREAM");
                std::env::set_var("TEHAS_ADAPTER_UPSTREAM", it);
                Upstream(kept)
            }
        }
        impl Drop for Upstream {
            fn drop(&mut self) {
                match &self.0 {
                    Some(v) => std::env::set_var("TEHAS_ADAPTER_UPSTREAM", v),
                    None => std::env::remove_var("TEHAS_ADAPTER_UPSTREAM"),
                }
            }
        }
        let _env = Logins::take();
        let _up = Upstream::name("https://adapter.example.org");
        let home = home_of("adopt-shape");
        let none = Settings::parse(&json!({}));
        std::fs::create_dir_all(Home::new(&*home).token_dir(tehas_core::home::TokenDir::App))
            .unwrap();
        // A login login_of accepts and the load's App shape refuses: no
        // poll takes it as its bot.
        std::fs::write(Home::new(&*home).state(State::BotLogin), "a--b[bot]\n").unwrap();
        assert!(
            adopt_login(&home, &none).is_none(),
            "a login the load refused by shape is not adopted"
        );
        // The login of a mint that wrote the file after the load, of the
        // App's shape, stands as the poll's bot.
        std::fs::write(Home::new(&*home).state(State::BotLogin), "acme-app[bot]\n").unwrap();
        let got =
            adopt_login(&home, &none).expect("a login of the adapter's app's shape is adopted");
        assert_eq!(got.bot_login, "acme-app[bot]");
    }

    /// A scratch home of this test, with `live/` in it.
    fn home_of(name: &str) -> tehas_core::testdir::TestDir {
        let dir = tehas_core::testdir::TestDir::new(&format!("poll-{name}"));
        std::fs::create_dir_all(Home::new(&*dir).live_dir()).unwrap();
        dir
    }

    /// The status file of `home`, written now and then given the time of
    /// `made`: no sleeping, and the age a test asks for.
    fn status_at(home: &Path, made: i64) {
        let file = Home::new(home).live(Live::Status);
        std::fs::write(&file, b"{}").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(made.max(0) as u64))
            .unwrap();
    }

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_poll_with_no_status_file_runs_the_status() {
        let home = home_of("missing");
        assert!(!Home::new(&*home).live(Live::Status).exists());
        assert!(status_due(&home, NOW));
    }

    #[test]
    fn a_poll_whose_status_file_is_fresh_runs_none() {
        let home = home_of("fresh");
        // The file of the poll that just ran: the queue of an idle poll is the
        // same one it wrote, so a second reading is the same file.
        status_at(&home, NOW - STATUS_AGE + 1);
        assert!(!status_due(&home, NOW));
        status_at(&home, NOW);
        assert!(!status_due(&home, NOW));
        // A file of the future is a fresh one whatever the clock of the host.
        status_at(&home, NOW + 10);
        assert!(!status_due(&home, NOW));
    }

    #[test]
    fn a_poll_whose_status_file_is_old_runs_the_status() {
        let home = home_of("old");
        status_at(&home, NOW - STATUS_AGE);
        assert!(status_due(&home, NOW));
        status_at(&home, NOW - STATUS_AGE - 3600);
        assert!(status_due(&home, NOW));
    }

    #[test]
    fn a_status_file_that_cannot_be_read_is_an_old_one() {
        let dir = home_of("unreadable");
        // Not a file at all: the time of it cannot be had, and the poll asks
        // the status what it holds rather than trusting a file it cannot read.
        std::fs::create_dir_all(Home::new(&*dir).live(Live::Status)).unwrap();
        assert!(status_due(&dir, NOW));
        let dir = home_of("epoch");
        status_at(&dir, 0);
        assert!(status_due(&dir, NOW));
    }

    /// A home that a poll of a test can run to its end: the store of the
    /// install is there and its file is a plain one, so `store_ready` passes
    /// and the poll reaches the reads that a case of the lock does not make.
    fn poll_home(name: &str) -> tehas_core::testdir::TestDir {
        let home = home_of(name);
        std::fs::create_dir_all(home.join("libexec")).unwrap();
        std::fs::create_dir_all(Home::new(&*home).state_dir()).unwrap();
        let store = home.join("libexec/store");
        tehas_core::testing::write_exe(&store, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::write(Home::new(&*home).state(State::StoreDb), "").unwrap();
        home
    }

    /// A second open file of the dispatcher's lock, held: what `flock -n 7`
    /// of the shell test does, so a poll of the test finds it held.
    fn held_lock(home: &Path) -> File {
        let held = OpenOptions::new()
            .create(true)
            .append(true)
            .open(Home::new(home).state(State::DispatchLock))
            .unwrap();
        held.try_lock()
            .expect("nothing else holds this home's lock");
        held
    }

    /// A wiring with no code host and no marks: these polls write nothing of
    /// the ports.
    fn no_wiring() -> crate::apply::Wiring {
        crate::apply::Wiring {
            handles: no_handles,
            board: no_board,
            identity: |_| {
                Err(tehas_ports::Outcome::Refused(
                    tehas_ports::Refusal::Unsupported,
                ))
            },
            mark_of: |_, _, _| Arc::new(|_| None),
            mark_name: |_| String::new(),
            marker_text: |_| String::new(),
            named_link: Arc::new(|urls| {
                urls.iter()
                    .map(|_| crate::apply::LinkRead::NoItem)
                    .collect()
            }),
            assignee: None,
            let_go: Arc::new(|| {}),
        }
    }

    /// A wiring with no code host: these polls write nothing of the ports.
    fn no_handles(
        _: &Path,
        _: &str,
        _: std::sync::Arc<std::sync::atomic::AtomicU64>,
    ) -> tehas_ports::Got<crate::apply::Handles> {
        Err(tehas_ports::Outcome::Refused(
            tehas_ports::Refusal::Unsupported,
        ))
    }

    /// A wiring with no board: these polls read no blocker's state.
    fn no_board(
        _: &Path,
        _: &str,
        _: std::sync::Arc<std::sync::atomic::AtomicU64>,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
        Err(tehas_ports::Outcome::Refused(
            tehas_ports::Refusal::Unsupported,
        ))
    }

    #[test]
    fn a_board_not_made_is_said_and_reads_nothing() {
        let mut said = Vec::new();
        let made = no_board(Path::new("/"), "", Default::default());
        assert!(super::board_or_said(made, &mut said).is_none());
        assert_eq!(
            said,
            ["the board could not be made (refused: not supported here), so no blocker's state is read and every blocked issue stays held"]
        );
    }

    #[test]
    fn a_poll_that_finds_the_lock_held_leaves_the_ask_for_the_next_poll() {
        let _env = CapsWait::take();
        let home = poll_home("again-held");
        let again = Home::new(&*home).state(State::DispatchAgain);
        std::fs::write(&again, "").unwrap();
        let held = held_lock(&home);
        let events = crate::events::wiring();
        assert_eq!(
            run_poll(
                &home,
                &Settings::parse(&json!({})),
                false,
                events,
                no_wiring()
            ),
            0
        );
        // A cycle ended while a poll ran and asked for another: the ask is
        // the running poll's to take, and one that found the lock held must
        // leave it for `tehas-dispatch.path` to start a poll when it ends.
        assert!(again.exists(), "a busy poll dropped the ask");
        drop(held);
    }

    #[test]
    fn a_poll_that_takes_the_lock_takes_the_ask_with_it() {
        let _env = CapsWait::take();
        let home = poll_home("again-taken");
        let again = Home::new(&*home).state(State::DispatchAgain);
        std::fs::write(&again, "").unwrap();
        let _ = run_poll(
            &home,
            &Settings::parse(&json!({})),
            false,
            crate::events::wiring(),
            no_wiring(),
        );
        // This poll is the one that was asked for, so the ask is gone.
        assert!(!again.exists(), "the poll that ran left the ask");
    }

    /// A caps wait the poll cannot read stops it with 78, before the lock,
    /// a write or any call: the refused poll takes nothing of the home.
    #[test]
    fn an_unreadable_caps_wait_refuses_the_poll_before_the_lock() {
        let _env = CapsWait::take();
        std::env::set_var("TEHAS_CAPS_WAIT", "1.5");
        let home = poll_home("caps-wait-unreadable");
        let taken = Home::new(&*home).state(State::DispatchTaken);
        let rc = run_poll(
            &home,
            &Settings::parse(&json!({})),
            false,
            crate::events::wiring(),
            no_wiring(),
        );
        assert_eq!(rc, 78, "a wait it cannot read is no wait");
        assert!(
            !taken.exists(),
            "the refused poll took the dispatcher's lock"
        );
        assert!(
            !home.join("logs").exists(),
            "the refused poll wrote to the home"
        );
    }

    /// The poll's lock gives the flock back by unlocking, not by the close
    /// alone: a child another thread forked while it was taken would keep the
    /// gone lock held until its exec, and the next poll would skip with
    /// "another poll holds the dispatcher's lock" with no poll running.
    #[test]
    fn the_poll_lock_gives_itself_back_by_unlocking() {
        let d = tehas_core::testdir::TestDir::new("poll-lock-unlock");
        let home = Home::new(d.join("home"));
        std::fs::create_dir_all(home.state_dir()).unwrap();
        // Children started all the while: each holds a copy of every open
        // descriptor of this process until its exec.
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let spawners: Vec<_> = (0..4)
            .map(|_| {
                let stop = std::sync::Arc::clone(&stop);
                std::thread::spawn(move || {
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").status();
                    }
                })
            })
            .collect();
        let mut refused = 0;
        for _ in 0..200 {
            // No other poll runs here, so a take refused is the child's
            // doing: it inherited the fd and still holds the gone lock.
            match take_poll_lock(&home).unwrap() {
                Some(held) => drop(held),
                None => refused += 1,
            }
            let path = home.state(State::DispatchLock);
            match tehas_core::lock::Held::try_take(File::create(&path).unwrap()) {
                Ok(held) => drop(held),
                Err(_) => refused += 1,
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for s in spawners {
            s.join().unwrap();
        }
        assert_eq!(refused, 0, "a dropped poll lock was still held");
    }

    /// The poll's own `Writer`.
    fn writer_of(home: &Path) -> Writer {
        super::writer(
            home,
            &Settings::parse(&json!({})),
            0,
            tehas_core::time::now(),
            crate::events::wiring(),
        )
    }

    /// The auto finish reads the issue on the tickets port or the record
    /// waits: with no handle to ask, the step says the issue could not be
    /// read and leaves the end fault for the next poll. There is no other
    /// road for it to take, the poll's calls run no program of GitHub.
    #[test]
    fn the_auto_finish_reads_the_issue_on_the_ports_or_the_record_waits() {
        let home = poll_home("auto-finish-waits");
        // A GitHub-side failure the host saw, untried and inside its hour:
        // the step wants this issue.
        let at = tehas_core::time::now() - 60;
        let site_failed = tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Server,
            sent: tehas_ports::Sent::Maybe,
        };
        let rec = tehas_core::end_fault::EndFault {
            host: true,
            ..tehas_core::end_fault::EndFault::of_outcome(7, 1, "push", &site_failed, at)
        };
        tehas_core::end_fault::write(&home, &rec).unwrap();
        let settings = Settings::parse(&json!({}));
        let mut w = writer_of(&home);
        let calls = Calls::for_poll(
            Duration::from_secs(1),
            home.join("libexec/store").to_string_lossy().into_owned(),
        );
        let mut src = Sources {
            home: &home,
            calls,
            systemctl: "true".into(),
            now: tehas_core::time::now(),
            models: crate::read::models::Models::read(),
            endpoint: (String::new(), String::new()),
            code_host: None,
            blueprints: None,
            board: None,
            tickets: None,
            mark_name: |_| String::new(),
            marker_text: |_| String::new(),
            said: Vec::new(),
            credit: None,
            faults: Vec::new(),
            titles_read: None,
        };
        let pins = tehas_core::credit::PinState::of(&Ok(tehas_core::label_pins::Record::Absent));
        let approvers = crate::read::credit::approvers(&home, &settings);
        let snap = json!({});
        let d = crate::Decision::default();
        let root = super::RootCheck {
            snap: Snapshot::parse(&snap),
            settings: &settings,
            credits: &mut crate::read::credit::nothing(&pins, &approvers),
            holds: &mut super::Holds::new(0),
            src: &mut src,
            identity: |_| Err(tehas_ports::Outcome::NotFound),
        };
        super::auto_finish_step(&home, root, &mut w, &snap, &d, false);
        // No port answered, so nothing was decided of the record: it stands
        // for the next poll, which reads the issue on the ports or waits
        // again. Nothing ran, and the step's own line says why.
        assert!(
            !tehas_core::end_fault::all(&home).is_empty(),
            "an unread issue dropped the end fault"
        );
    }
}
