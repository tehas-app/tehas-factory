//! The facts of an ended cycle read from the host for its report: the files
//! of the protocol, the newest run log, the cycle's record and its approval on
//! the state store, the workspace, and when docker says the image on the record
//! was built. The last two only when the cycle ran on this host.

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tehas_core::call;
use tehas_core::driver::Driver;
use tehas_core::home::Home;
use tehas_core::issue_folders::Folders;
use tehas_core::verb::Verb;

use crate::facts::{answer, Facts, File, RunLog};
use crate::last_attempt::WorkState;
use crate::loose::Node;
use crate::runner;

/// The files of the protocol a report reads, state/cycles/<issue>.<name>.
/// tehas work writes them and tehasbot cycle reads and removes them; a cycle
/// killed outright leaves them for the next cycle of the issue, and both clear
/// them before they start. What each is proof of:
///
///   runner_exit   0 when tehas work watched the container to its end, and the
///                 runner's own exit status for the comment. Its existence, not
///                 its content, is the proof: an empty file still says the run
///                 was watched.
///   status        the one word `killed`, only when tehas work saw the
///                 container end with 137. The only account of the end when the
///                 runner wrote no result: a payload read for its word.
///   progress.json the summary tehas work made of the run's NDJSON. It says the
///                 run log of the issue is this cycle's: tehas work writes no
///                 other file after the container ended, so one no older than
///                 the cycle's start was written by this cycle. An older one is
///                 a cycle that never reported, and its log is read for nothing.
///   nostart       one line: the container's exit status, 1 to 999, plain
///                 digits. Other text, or a link, is no note, and tehasbot
///                 cycle says so; a file that could not be read is the note
///                 with its status not known. Left only when the
///                 container was watched to its end, wrote neither a result nor
///                 a line of its stream, and nobody stopped it. It says no runner
///                 started, as opposed to one that died part way; tehasbot cycle
///                 makes the cap runner-never-started of it. Memory kills are
///                 counted in `oom`, as for every other end.
///   lean-refused  tehas work's 78 was for driver lean, not another 78.
///   refused       why tehas work's check refused the start with 78: a first
///                 line `caps-unreadable <exit>`, `caps-lacking`,
///                 `tree-not-ours` or `scratch-unmade <path>`, then for
///                 `caps-lacking` one line for each
///                 thing the image lacks (src/prepare.rs).
///   plugin-files-changed  tehas work's 4 was for a plugin's filed files
///                 that are not the ones its record pins (src/gives.rs).
///   refresh-conflict  tehas work's 78 was for a refresh whose pull request
///                 conflicts, on an image that cannot finish one: JSON naming
///                 the pull request, the branch and the files (src/conflict.rs).
///   comments      one word: how the image gives a retry's comments, `native`,
///                 `polyfill` or `off` (gives::comments_mode). Only with
///                 `native` or `polyfill` does a park offer the comments retry.
///   signal        one line: the signal that came to tehas work (TERM, INT, HUP,
///                 or - when not known) and the step in flight, or -. Left only
///                 when it stopped the container on that signal; tehasbot
///                 cycle makes the cap `signal` of it.
///   disk          `cap <held> <max>` or `floor <held> <free> <floor>`, in
///                 bytes, then the step in flight: tehas work stopped the
///                 cycle for its scratch's disk (src/scratch.rs).
pub const FILES: [&str; 19] = [
    "result.json",
    "progress.json",
    "runner_exit",
    "status",
    "nostart",
    "lean-refused",
    "refused",
    "plugin-files-changed",
    "refresh-conflict",
    "opens-unknown.json",
    "comments",
    "oom",
    "forks",
    "stalled",
    "timed",
    "signal",
    "disk",
    "stopped",
    "done",
];

/// What the start of the cycle put on record, as tehas-cycle holds it.
pub struct Start {
    pub issue: u64,
    pub attempt: u64,
    pub rc: i64,
    pub started: i64,
    pub signalled: bool,
    pub by: String,
    pub how: String,
    pub approval_at: String,
    pub requeued: bool,
    /// The issue carried `needs-human-attention` when it was started.
    pub attention: bool,
    /// When the report began, as tehas-cycle read it; None reads the clock.
    pub now: Option<i64>,
    /// The cycle's console and status programs, for the report.
    pub console: String,
    pub status_cmd: String,
    pub status_args: Vec<String>,
    /// Set by a stop that comes while the report runs.
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

/// A file of the protocol as the host saw it: [`File`]'s text, link or
/// unreadable, or nothing for a file that is not there. The facts hold it as
/// it is; its shape on the wire of the report CLI is the facts' own.
///
/// A protocol file is read whole, and its size decides nothing. A file is
/// seen or not seen, as `[ -f ]` sees it: the result of a multi-issue run, with
/// the handoff bodies of each issue, is the cycle's own account of its end, and
/// reading it as absent would report a handoff as a cycle that wrote nothing.
/// The one file of a cycle with no ceiling is its run log, and that is read at
/// `runner::LOG_TAIL`.
fn file(p: &Path) -> Option<File> {
    let m = fs::symlink_metadata(p).ok()?;
    if m.file_type().is_symlink() {
        return Some(File::Link);
    }
    if !m.is_file() {
        return None;
    }
    match fs::read(p) {
        Ok(b) => Some(File::Text(String::from_utf8_lossy(&b).into_owned())),
        Err(_) => Some(File::Unreadable),
    }
}

/// A failed call of the store: its word, its line for a log, and the status
/// it came with: 1 refused, busy or timeout, 64 usage, 78 unusable.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub word: String,
    pub line: String,
    pub rc: i32,
}

/// The most one store call takes, and how long after it one that is told to
/// end may still run.
pub const STORE_BOUND: Duration = Duration::from_secs(20);
pub const STORE_GRACE: Duration = Duration::from_secs(2);

/// One verb of the state store in its words, held to `bound` and with its failure as
/// tehas_core::call keeps it. The typed entry points are [`store`],
/// [`store_said`] and [`store_try`]; this one is the journal's seam, which
/// takes the words `tehas_core::journal` builds (T5 types that seam there).
pub fn store_value(home: &Path, args: &[&str], bound: Duration) -> Result<Value, Value> {
    let program = home.join("libexec/store");
    let program = program.to_string_lossy();
    if !call::store_executable(&program) {
        let line = format!("store: absent: {program} is not an executable file");
        return Err(call::store_failed(78, "absent", &line));
    }
    let extra = [("TEHAS_HOME", home.to_str().unwrap_or(""))];
    call::store(&program, args, bound, STORE_GRACE, &extra)
}

fn refused(f: Value) -> Refused {
    let word = |k: &str| f.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Refused {
        word: word("word"),
        line: word("line"),
        rc: f.get("rc").and_then(Value::as_i64).unwrap_or(78) as i32,
    }
}

/// A typed call as the store's words, given to `f` as [`store_value`] takes
/// them.
fn with_words<T>(call: &Verb, f: impl FnOnce(&[&str]) -> T) -> T {
    let words = call.args();
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    f(&args)
}

/// One verb of the state store, its JSON answer or the word of its failure.
pub fn store(home: &Path, call: &Verb) -> Result<Value, String> {
    with_words(call, |a| store_value(home, a, STORE_BOUND)).map_err(|f| refused(f).word)
}

/// One verb of the state store, the word, line and status of its failure.
pub fn store_said(home: &Path, call: &Verb) -> Result<Value, Refused> {
    with_words(call, |a| store_value(home, a, STORE_BOUND)).map_err(refused)
}

/// tehas_store_try: asked again, a second apart, while the store is busy or
/// did not answer in time.
pub fn store_try(home: &Path, tries: u32, call: &Verb) -> Result<Value, Refused> {
    call::store_try(tries, Duration::from_secs(1), || {
        with_words(call, |a| store_value(home, a, STORE_BOUND))
    })
    .map_err(refused)
}

/// The facts of the cycle `s`, read from the host under `home`, with the
/// settings it reads given by `env`: this process's environment, or a test's
/// own, so a test reads a home's facts in process, beside others. They are
/// built whole and not yet checked: the caller asks [`Facts::checked`] when
/// it needs facts fit for a report.
pub fn facts_with(home: &Path, s: &Start, env: &dyn Fn(&str) -> String) -> Facts {
    let at = Home::new(home);
    let issue = s.issue;
    let mut files = HashMap::new();
    for name in FILES {
        match file(&at.cycle_note(issue, name)) {
            None | Some(File::Absent) => {}
            Some(f) => {
                files.insert(name.to_string(), f);
            }
        }
    }
    let workdir = workdir_with(s, env);
    let parent = Path::new(&workdir)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let is_dir = |p: &str| fs::metadata(p).is_ok_and(|m| m.is_dir());
    let hostname = fs::read_to_string("/proc/sys/kernel/hostname")
        .unwrap_or_default()
        .trim()
        .to_string();
    let run_log = newest_log(&home.join("logs"), issue).map(|p| run_log(&p));
    // The store's answers, or the words of their failures. The image is read
    // off the record as the store gave it.
    let record = store(home, &Verb::CycleShow { issue });
    let answered = |call: &Verb| store(home, call).and_then(|v| answer(Some(&v)));
    let approval = answered(&Verb::ApprovalCurrent { issue });
    let history = answered(&Verb::HistoryShow { issue: Some(issue) });
    // A work state of null says nothing; one that is no object is the empty
    // state.
    let work_state = work_state(&workdir, issue)
        .filter(|v| !v.is_null())
        .map(|v| {
            serde_json::from_value::<Node<WorkState>>(v)
                .ok()
                .and_then(Node::into_object)
                .unwrap_or_default()
        });
    let image = record
        .as_ref()
        .map(|r| crate::report::record_image(r, s.attempt).0)
        .unwrap_or_default();
    let image_built = if image.is_empty() {
        String::new()
    } else {
        built(&image)
    };
    Facts {
        issue,
        site: crate::facts::ReportSite::default(),
        repo: env("TEHAS_REPO"),
        home: env("HOME"),
        hostname,
        workspaces_marked: parent.join(".tehas-workspaces").is_file(),
        workdir_dir: is_dir(&workdir),
        aside: aside(&workdir, s.issue),
        rc: s.rc,
        signalled: s.signalled,
        started: s.started,
        now: s.now.unwrap_or_else(tehas_core::time::now),
        attempt: s.attempt,
        start_by: s.by.clone(),
        start_how: s.how.clone(),
        // The approval time as a number prints: "0900" is 900, and what is no
        // number is the empty word.
        approval_at: s
            .approval_at
            .parse::<i64>()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        requeued: s.requeued,
        attention: s.attention,
        driver_default: Driver::default_of(&env("TEHAS_DRIVER")),
        files,
        run_log,
        record: record.and_then(|v| answer(Some(&v))),
        approval,
        image_built,
        history,
        work_state,
        workdir,
    }
}

/// The trees beside `workdir` that starts of the issue set aside.
fn aside(workdir: &str, issue: u64) -> Vec<String> {
    let base = workdir.strip_suffix(&format!("-{issue}")).unwrap_or("");
    let all = Folders::of(base, "", issue).aside().unwrap_or_default();
    all.iter().map(|a| a.path.display().to_string()).collect()
}

/// The cycle's workspace, $TEHAS_WORK_DIR-<issue>.
pub fn workdir(s: &Start) -> String {
    workdir_with(s, &|k: &str| std::env::var(k).unwrap_or_default())
}

/// [`workdir`] with the settings it reads given by `env`.
pub fn workdir_with(s: &Start, env: &dyn Fn(&str) -> String) -> String {
    format!("{}-{}", env("TEHAS_WORK_DIR"), s.issue)
}

/// The work state of the issue in the workspace `workdir`, read only when it
/// is an absolute path: a relative one, as an unset TEHAS_WORK_DIR leaves,
/// would read the current directory as if it were the workspace.
fn work_state(workdir: &str, issue: u64) -> Option<Value> {
    let w = Path::new(workdir);
    if !w.is_absolute() {
        return None;
    }
    crate::last_attempt::state::<Value>(w, issue)
}

/// The newest run log as the host read it: its name and its text, of a log
/// longer than `LOG_TAIL` only its last `LOG_TAIL` bytes with `truncated`, or
/// the name alone for one that cannot be read. The facts hold it as it is;
/// its shape on the wire of the report CLI is [`RunLog`]'s own.
fn run_log(p: &Path) -> RunLog {
    let name = p.to_string_lossy().into_owned();
    match runner::log_tail(p) {
        Some((bytes, whole)) => RunLog {
            name,
            text: Some(String::from_utf8_lossy(&bytes).into_owned()),
            truncated: !whole,
        },
        None => RunLog {
            name,
            text: None,
            truncated: false,
        },
    }
}

/// Seconds docker may take to say when an image was built, and between the TERM
/// and the KILL of that call. Short: a stopped cycle has TimeoutStopSec for its
/// whole report, and the answer is for the analytics alone.
const BUILT_WAIT: [u64; 2] = [5, 1];

/// The most the call takes.
#[cfg(test)]
pub(crate) const BUILT_WORST: Duration = Duration::from_secs(BUILT_WAIT[0] + BUILT_WAIT[1]);

/// When the image `id` was built, as docker prints .Created, or nothing.
fn built(id: &str) -> String {
    let [wait, kill] = BUILT_WAIT.map(Duration::from_secs);
    let mut cmd = Command::new("docker");
    cmd.args(["image", "inspect", "--format", "{{.Created}}", id]);
    let said = call::read_grace(cmd, wait, kill).answer();
    said.map_or(String::new(), |said| crate::facts::line(&said))
}

/// The newest logs/work-<issue>-*.jsonl by its name, a regular file and no
/// link: tehas work names a log for the UTC time of its start.
fn newest_log(logs: &Path, issue: u64) -> Option<PathBuf> {
    let prefix = format!("work-{issue}-");
    fs::read_dir(logs)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with(&prefix)
                && name.ends_with(".jsonl")
                && fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::LOG_TAIL;
    use serde_json::json;
    use tehas_core::testdir::TestDir;

    #[test]
    fn the_work_state_is_read_only_from_an_absolute_workspace() {
        let d = TestDir::new("host-work-state");
        let ws = d.join("w-7");
        fs::create_dir_all(ws.join(".pi/work-state")).unwrap();
        fs::write(ws.join(".pi/work-state/7.json"), "{\"step\":\"ci\"}").unwrap();
        let abs = ws.to_str().unwrap();
        assert_eq!(work_state(abs, 7), Some(serde_json::json!({"step": "ci"})));
        // The same tree named relative to the current directory, as an
        // unset TEHAS_WORK_DIR gives "-7": refused, not read from the cwd.
        let cwd = std::env::current_dir().unwrap();
        let rel = pathdiff(&ws, &cwd);
        assert!(Path::new(&cwd)
            .join(&rel)
            .join(".pi/work-state/7.json")
            .is_file());
        assert_eq!(work_state(&rel, 7), None);
        assert_eq!(work_state("", 7), None);
        assert_eq!(work_state("-7", 7), None);
    }

    /// `p` relative to `base`, by as many `..` as `base` is deep.
    fn pathdiff(p: &Path, base: &Path) -> String {
        let ups = base.components().count() - 1;
        let back = "../".repeat(ups);
        format!("{back}{}", p.strip_prefix("/").unwrap().display())
    }

    #[test]
    fn each_name_of_files_is_a_cycle_note() {
        for name in FILES {
            assert!(tehas_core::cycle_notes::is_note(name), "{name}");
        }
    }

    /// At least `n` bytes of what a runner writes between its steps: one line,
    /// so the steps after it are still whole lines.
    fn written(n: usize) -> String {
        "y".repeat(n) + "\n"
    }

    #[test]
    fn a_protocol_file_is_held_whole_and_its_size_decides_nothing() {
        let d = TestDir::new("host-file-whole");
        let small = d.join("7.progress.json");
        fs::write(&small, "{\"roles\":[]}\n").unwrap();
        assert_eq!(file(&small), Some(File::Text("{\"roles\":[]}\n".into())));
        // The result of a multi-issue run with a long handoff body: bigger than
        // the run log tehas reads only its end of. It is the cycle's own
        // account of its end, not a file that is not there.
        let body = "y".repeat(1 << 20);
        let big = d.join("7.result.json");
        fs::write(&big, format!("{{\"handoffBody\":\"{body}\"}}\n")).unwrap();
        assert!(fs::metadata(&big).unwrap().len() > LOG_TAIL);
        let held = file(&big).expect("a big result is not held as an absent one");
        assert_eq!(
            held,
            File::Text(format!("{{\"handoffBody\":\"{body}\"}}\n"))
        );
        assert_eq!(file(&d.join("7.stopped")), None);
    }

    #[test]
    fn a_protocol_file_that_cannot_be_read_says_unreadable_not_absent() {
        use std::os::unix::fs::PermissionsExt;
        let d = TestDir::new("host-file-unreadable");
        let p = d.join("7.stalled");
        fs::write(&p, "600\ndevelop\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it anyway; there is nothing to see then.
        if fs::read(&p).is_err() {
            assert_eq!(file(&p), Some(File::Unreadable));
        }
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
    }

    #[test]
    fn a_run_log_past_the_bound_is_held_as_its_end_and_says_truncated() {
        let d = TestDir::new("host-run-log-tail");
        let p = d.join("work-7-261101-093921.jsonl");
        // explore is past the end the facts hold; commit-pr and the branch of
        // the push are in it.
        fs::write(
            &p,
            format!(
                "{{\"v\":1,\"kind\":\"step-started\",\"event\":{{\"step\":\"explore\"}}}}\n{}{{\"v\":1,\"kind\":\"step-started\",\"event\":{{\"step\":\"commit-pr\"}}}}\n",
                written(LOG_TAIL as usize)
            ),
        )
        .unwrap();
        let l = run_log(&p);
        let held = l.text.clone().expect("the end is held");
        assert_eq!(l.name, p.to_string_lossy());
        assert!(l.truncated);
        assert_eq!(held.len(), LOG_TAIL as usize);
        assert!(!held.contains("explore"), "the head was held");
        assert!(held.ends_with("\"step\":\"commit-pr\"}}\n"));
        // The wire the facts' reader and the report CLI are given.
        let v = json!(l);
        assert_eq!(v["name"], p.to_string_lossy().as_ref());
        assert_eq!(v["text"], held);
        assert_eq!(v["truncated"], true);
    }

    #[test]
    fn a_run_log_within_the_bound_is_held_whole_and_a_missing_one_says_unreadable() {
        let d = TestDir::new("host-run-log-whole");
        let p = d.join("work-7-261101-093921.jsonl");
        fs::write(&p, "{\"v\":1,\"kind\":\"log\",\"message\":\"a\"}\n").unwrap();
        let l = run_log(&p);
        assert_eq!(
            l.text.as_deref(),
            Some("{\"v\":1,\"kind\":\"log\",\"message\":\"a\"}\n")
        );
        assert!(!l.truncated);
        assert!(json!(l).get("truncated").is_none());
        let gone = run_log(&d.join("work-7-261101-094123.jsonl"));
        assert_eq!(gone.text, None);
        let v = json!(gone);
        assert_eq!(v["unreadable"], true);
        assert!(v.get("text").is_none());
    }

    #[test]
    fn facts_with_builds_what_the_wire_reader_would_have_read() {
        let d = TestDir::new("host-facts-with");
        let at = Home::new(d.path());
        fs::create_dir_all(at.cycle_note(7, "result.json").parent().unwrap()).unwrap();
        fs::write(at.cycle_note(7, "result.json"), "{\"schemaVersion\":5}\n").unwrap();
        fs::write(at.cycle_note(7, "runner_exit"), "10\n").unwrap();
        std::os::unix::fs::symlink("/etc/hostname", at.cycle_note(7, "status")).unwrap();
        fs::create_dir_all(d.join("logs")).unwrap();
        let log = d.join("logs/work-7-261101-093921.jsonl");
        fs::write(&log, "{\"v\":1,\"kind\":\"log\",\"message\":\"a\"}\n").unwrap();
        let ws = d.join("w-7");
        fs::create_dir_all(ws.join(".pi/work-state")).unwrap();
        fs::write(ws.join(".pi/work-state/7.json"), "{\"step\":\"ci\"}").unwrap();
        let home = d.path().to_string_lossy().into_owned();
        let work = d.join("w").to_string_lossy().into_owned();
        let env = |repo: &'static str| {
            let (home, work) = (home.clone(), work.clone());
            move |k: &str| match k {
                "TEHAS_REPO" => repo.to_string(),
                "HOME" => home.clone(),
                "TEHAS_WORK_DIR" => work.clone(),
                "TEHAS_DRIVER" => "lean".to_string(),
                _ => String::new(),
            }
        };
        let s = Start {
            issue: 7,
            attempt: 2,
            rc: 10,
            started: 1000,
            signalled: false,
            by: "a".into(),
            how: "b".into(),
            approval_at: "0900".into(),
            requeued: true,
            attention: false,
            now: Some(1600),
            console: String::new(),
            status_cmd: String::new(),
            status_args: vec![],
            stop: None,
        };
        let f = facts_with(d.path(), &s, &env("acme/widget"));
        assert_eq!(
            (f.repo.as_str(), f.home.as_str(), f.workdir.clone()),
            ("acme/widget", home.as_str(), format!("{work}-7"))
        );
        assert_eq!((f.rc, f.now, f.attempt, f.requeued), (10, 1600, 2, true));
        assert_eq!((f.start_by.as_str(), f.start_how.as_str()), ("a", "b"));
        // The approval time as the wire read its number.
        assert_eq!(f.approval_at, "900");
        assert_eq!(
            f.driver_default,
            tehas_core::driver::Driver::default_of("lean")
        );
        assert!(f.workdir_dir && f.aside.is_empty() && !f.workspaces_marked);
        assert_eq!(
            f.file("result.json"),
            &File::Text("{\"schemaVersion\":5}\n".into())
        );
        assert_eq!(f.file("status"), &File::Link);
        assert_eq!(f.file("stopped"), &File::Absent);
        let l = f.run_log.as_ref().expect("the run log is read");
        assert!(l.name.ends_with("work-7-261101-093921.jsonl"), "{}", l.name);
        assert_eq!(
            l.text.as_deref(),
            Some("{\"v\":1,\"kind\":\"log\",\"message\":\"a\"}\n")
        );
        // No store on this host: each answer is the word of its failure.
        for a in [&f.record, &f.approval, &f.history] {
            assert_eq!(a, &Err("absent".to_string()));
        }
        assert_eq!(f.image_built, "");
        assert!(f.work_state.is_some());
        assert!(f.clone().checked().is_ok());
        // A work state of null says nothing, as the wire's null did.
        fs::write(ws.join(".pi/work-state/7.json"), "null").unwrap();
        assert!(facts_with(d.path(), &s, &env("acme/widget"))
            .work_state
            .is_none());
        // The facts are built whole and refused only when checked.
        let f = facts_with(d.path(), &s, &env(""));
        assert_eq!(f.checked().unwrap_err(), "the facts name no repo");
    }
}
