//! What a snapshot reads of this host: the files under $TEHAS_HOME the poll
//! reads, and the locks its cycles and planning turns hold. A lock is asked
//! as the bash asks it, with a lock taken and let go at once.

use super::run::run;
use crate::snapshot::accounts_held;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tehas_core::cycle_notes::Note;
use tehas_core::file::{read_regular, ReadError, READ_BOUND};
use tehas_core::hold::{Held, KEY_HELD};
use tehas_core::home::{Home, Live, State};
use tehas_core::issue_folders::{self, Aside, Folders};
use tehas_core::tree_ages::Ages;

/// Whether a lock file is held by someone, or cannot be told apart from one
/// that is: anything but no lock and a lock the probe took counts as held, as
/// `flock -n` finds. The probe is core's, the one every reader of a lock asks.
///
/// A lock of a whole file is held by descriptor and one process holds only one
/// of those per file, so the probe's own open takes a lock the same process
/// already holds: a caller that holds the lock itself is told it is free. The
/// callers ask about a lock another process took.
pub fn held(path: &Path) -> bool {
    matches!(
        tehas_core::lock::probe(path),
        tehas_core::lock::Probe::Held | tehas_core::lock::Probe::Unknown(_)
    )
}

/// The issues whose cycle holds its lock, or None when `state/cycles` is there
/// but cannot be listed: then a cycle may be running. No directory is no cycle.
pub fn cycles(home: &Path) -> Option<Vec<u64>> {
    let dir = match fs::read_dir(Home::new(home).cycles_dir()) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut out = Vec::new();
    for e in dir {
        let e = e.ok()?;
        let Some(n) = e
            .file_name()
            .to_str()
            .and_then(|name| name.strip_suffix(".lock"))
            .and_then(|n| n.parse::<u64>().ok())
        else {
            continue;
        };
        if held(&e.path()) {
            out.push(n);
        }
    }
    out.sort_unstable();
    Some(out)
}

/// What a planning turn on record as running is: in flight (its lock held or
/// its unit active), and whether it left its exit status. A `systemctl` that
/// gives no answer leaves the turn in flight: a turn that cannot be seen is not
/// one that ended, and collecting it would cut off a turn still at work.
pub fn turn(home: &Path, n: u64, systemctl: &str) -> (bool, bool) {
    let st = Home::new(home).plan_file(n, "");
    let rc = st.with_extension("json.rc").is_file();
    if rc {
        return (false, true);
    }
    if held(&st.with_extension("json.lock")) {
        return (true, false);
    }
    let r = run(
        systemctl,
        &[
            "--user".into(),
            "show".into(),
            "-p".into(),
            "ActiveState".into(),
            "--value".into(),
            format!("tehas-plan-{n}.service"),
        ],
        Duration::from_secs(30),
    );
    let active = !r.whole()
        || matches!(
            r.out.trim(),
            "active" | "activating" | "deactivating" | "reloading"
        );
    (active, false)
}

/// Whether the session's own turn was refused its lock and waits.
pub fn refused(home: &Path, n: u64) -> bool {
    Home::new(home).plan_file(n, ".refused").exists()
}

/// The pause flag, as `tehas pause` and the health page read it: the one
/// reader in tehas_core. Null for none, "unreadable" for something at the name
/// that is no flag.
pub fn pause(home: &Path) -> Value {
    json!(tehas_core::pause::read(
        &Home::new(home).state(State::Pause)
    ))
}

/// How long a push fault stands before the poll starts a push probe.
pub const PUSH_FAULT_HOLD: i64 = 600;

/// The record of a sandbox that cannot push: `state/pause.json`'s neighbour,
/// written by a start or a push probe that was refused and taken off by one that
/// passed. Null for none, "unreadable" for
/// a file that is there and says nothing usable, and {at, login, line} for the
/// fault on record. Its `line` is what git said, masked by the writer; a file
/// that does not parse still counts as a fault, with the line left empty.
pub fn push_fault(home: &Path) -> Value {
    let p = Home::new(home).state(State::PushFault);
    let v: Value = match read_regular(&p, READ_BOUND) {
        Ok((bytes, _)) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Value::Null,
        Err(_) => Value::Null,
    };
    if v.get("at").is_some_and(Value::is_string)
        && v.get("login").is_some_and(Value::is_string)
        && v.get("line").is_some_and(Value::is_string)
    {
        v
    } else {
        json!("unreadable")
    }
}

pub use crate::snapshot::{push_fault_holds, push_fault_line};

/// Whether a fault has aged enough for the poll to ask again with a push probe:
/// a fault on record, dated, and at least [`PUSH_FAULT_HOLD`] old.
pub fn push_fault_aged_out(fault: &Value, now: i64) -> bool {
    matches!(fault, Value::Object(_))
        && fault
            .get("at")
            .and_then(Value::as_str)
            .and_then(tehas_core::time::from_iso)
            .is_some_and(|at| now - at >= PUSH_FAULT_HOLD)
}

/// The limit, as `flags limit read` reads it: the one reader in tehas_core.
pub fn limit(home: &Path, now: i64) -> Value {
    json!(tehas_core::limit::read(
        &Home::new(home).state(State::Limit),
        now
    ))
}

/// The first bytes of a file as text, empty when it cannot be read.
pub fn head(path: &Path, bytes: usize) -> String {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b[..b.len().min(bytes)]).into_owned())
        .unwrap_or_default()
}

/// The issues that were told what `tehas:refine` does. One whose notice is being
/// tried is not.
pub fn refine_told(home: &Path) -> Vec<u64> {
    let dir = Home::new(home).state(State::Approval);
    let told = fs::read_dir(dir).into_iter().flatten().flatten();
    told.filter_map(|e| {
        let n = e
            .file_name()
            .to_str()?
            .strip_suffix(".refine")?
            .parse()
            .ok()?;
        (head(&e.path(), crate::apply::SAID_MAX) == crate::apply::TOLD).then_some(n)
    })
    .collect()
}

/// What each `state/approval/<n>.said` holds, by the issue.
pub fn approval_said(home: &Path) -> std::collections::BTreeMap<String, String> {
    let dir = Home::new(home).state(State::Approval);
    let said = fs::read_dir(dir).into_iter().flatten().flatten();
    let said = said.filter_map(|e| {
        let n: u64 = e
            .file_name()
            .to_str()?
            .strip_suffix(".said")?
            .parse()
            .ok()?;
        let key = head(&e.path(), crate::apply::SAID_MAX);
        Some((n.to_string(), key))
    });
    said.collect()
}

/// Whether a retry of issue `n`'s last cycle is given the comments, by the
/// note the cycle left.
pub fn gives_comments(home: &Path, n: u64) -> bool {
    use tehas_core::cycle_notes;
    let note = Home::new(home).cycle_note(n, cycle_notes::Note::Comments);
    cycle_notes::gives_comments(&head(&note, 64))
}

/// The bound of a refresh request: one is a few hundred bytes.
pub const REQUEST_BOUND: u64 = 4096;

/// refresh_requests: the issues with a request, lowest first, with what each
/// file holds (null when it cannot be read as JSON), and a warning for each
/// file over the bound, which is not read, and for a directory that cannot be
/// listed. Only its absence is quiet.
pub fn requests(home: &Path) -> (Vec<(u64, Value)>, Vec<String>) {
    let dir = Home::new(home).state(State::Refreshes);
    let mut warn = Vec::new();
    // A directory that cannot be listed is a warning, not an empty list:
    // the poll would decide as though no request waited.
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => Some(entries),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            warn.push(format!("WARN: {} could not be listed: {e}", dir.display()));
            None
        }
    };
    let mut out: Vec<(u64, Value)> = entries
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let n = name.strip_suffix(".json")?;
            if n.is_empty()
                || n.len() > 10
                || n.starts_with('0')
                || !n.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let v = match read_regular(&e.path(), REQUEST_BOUND) {
                Ok((bytes, _)) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
                Err(ReadError::NotRegular) => return None,
                Err(ReadError::TooLarge) => {
                    warn.push(format!(
                        "WARN: {} is over {REQUEST_BOUND} bytes, not read",
                        e.path().display()
                    ));
                    Value::Null
                }
                Err(_) => Value::Null,
            };
            Some((n.parse().ok()?, v))
        })
        .collect();
    out.sort_by_key(|(n, _)| *n);
    warn.sort();
    (out, warn)
}

/// Where the record of a plan's start is kept. No container is given the state
/// directory, and only the dispatcher writes here.
pub fn plan_start_file(home: &Path, n: u64) -> PathBuf {
    Home::new(home).plan_start(n)
}

/// The record of a plan's start of an issue, None when it has none, and Null
/// when one is there and cannot be read: not a file, or not JSON.
pub fn plan_start(home: &Path, n: u64) -> Option<Value> {
    match read_regular(&plan_start_file(home, n), 4096) {
        Ok((bytes, _)) => Some(serde_json::from_slice(&bytes).unwrap_or(Value::Null)),
        Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(Value::Null),
    }
}

/// The why of the last live/dispatch.json, empty when it cannot be read. The
/// key is the core report's, as is the word: a reader that kept its own copy
/// of either would go on reading a field the poll no longer writes. It is read
/// as the store publishes it, a regular file under the shared bound, so a link
/// or a file that grew past it counts as no report.
pub fn last_why(home: &Path) -> String {
    last_report(home).0
}

/// The why of that report and its entries that name an account that does not
/// count.
fn last_report(home: &Path) -> (String, Vec<Held>) {
    let read = read_regular(&Home::new(home).live(Live::Dispatch), READ_BOUND).ok();
    let report: Value = read
        .and_then(|(bytes, _)| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let why = report
        .get(tehas_core::hold::KEY_WHY)
        .and_then(Value::as_str);
    let held = report.get(KEY_HELD).and_then(Value::as_array);
    (
        why.unwrap_or_default().to_string(),
        accounts_held(held.into_iter().flatten().filter_map(Held::parse)),
    )
}

/// The entries of the last live/dispatch.json that tell of a finish refused for
/// an account that does not count. Its label came off with the refusal, so no
/// later poll finds it out again.
pub fn finish_doubts(home: &Path) -> Vec<Held> {
    let mut held = last_report(home).1;
    held.retain(crate::finish::is_refusal);
    held
}

/// This host's name.
pub fn hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// What `console slice ok` and `slice room` read of the host, in the shape
/// the snapshot's slice takes: systemctl show, docker info, the cgroup
/// files, nproc and the running cycles' cid files.
pub fn slice(home: &Path, running: &[u64]) -> Value {
    let root = std::env::var("TEHAS_CGROUP_ROOT").unwrap_or_else(|_| "/sys/fs/cgroup".into());
    let mut v = json!({"root": root});
    // As `tehas_core::slice` reads it: with a time that is none nothing answers, and no
    // cycle is started that would end on the same setting.
    let Ok(wait) = tehas_core::slice::wait() else {
        return v;
    };
    let a = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let show = run(
        "systemctl",
        &a(&[
            "show",
            "tehas.slice",
            "-p",
            "FragmentPath",
            "-p",
            "ActiveState",
            "-p",
            "MemoryMax",
        ]),
        wait,
    );
    if show.whole() && !show.out.trim().is_empty() {
        let mut m = serde_json::Map::new();
        for line in show.out.lines() {
            if let Some((k, val)) = line.split_once('=') {
                if matches!(k, "FragmentPath" | "ActiveState" | "MemoryMax") {
                    m.insert(k.into(), json!(val));
                }
            }
        }
        v["show"] = Value::Object(m);
    }
    let docker = run(
        "docker",
        &a(&["info", "--format", "{{.CgroupDriver}} {{.CgroupVersion}}"]),
        wait,
    );
    if docker.whole() {
        v["docker"] = json!(docker.out.lines().next().unwrap_or(""));
    }
    let root = Path::new(&root);
    if let Ok(t) = fs::read_to_string(root.join("cgroup.controllers")) {
        v["controllers"] = json!(t.lines().next().unwrap_or(""));
    }
    let nproc = run("nproc", &[], wait);
    if nproc.whole() {
        v["cpus"] = json!(nproc.out.trim());
    }
    let dir = root.join("tehas.slice");
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut scopes = serde_json::Map::new();
        for e in entries.flatten() {
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            if !name.ends_with(".scope") {
                continue;
            }
            let read = |f: &str| fs::read_to_string(e.path().join(f)).ok();
            scopes.insert(
                name,
                json!({"stat": read("memory.stat"), "low": read("memory.low")}),
            );
        }
        v["scopes"] = Value::Object(scopes);
        if let Ok(p) = fs::read_to_string(dir.join("memory.pressure")) {
            v["pressure"] = json!(p);
        }
    }
    v["cids"] = Value::Array(
        running
            .iter()
            .filter_map(|n| fs::read_to_string(Home::new(home).cycle_note(*n, Note::Cid)).ok())
            .map(|t| json!(t.trim()))
            .collect(),
    );
    v
}

/// The free kilobytes of the disk of $TEHAS_HOME and of Docker's, the smaller;
/// null when either cannot be read.
pub fn disk(home: &Path) -> Value {
    let wait = tehas_core::disk::wait(std::env::var("TEHAS_DISK_WAIT").ok().as_deref());
    let wait = Duration::from_secs(wait);
    let kb = tehas_core::disk::free_kb(&home.to_string_lossy(), |program, args| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let r = run(program, &args, wait);
        r.answer()
    });
    kb.map_or(Value::Null, |kb| json!(kb))
}

/// What sweep_workspaces finds: each issue with something left on this host,
/// in the order the bash's globs find them, whether any of it (or its lock)
/// was used within <days> days or cannot be dated, and whether its lock is a
/// lock file.
pub fn leftovers(home: &Path, work_dir: &str, user_home: &Path, now: i64, days: u64) -> Value {
    let work = Path::new(work_dir);
    let (works, base) = (
        work.parent().unwrap_or(Path::new("/")),
        work.file_name().and_then(|b| b.to_str()).unwrap_or(""),
    );
    let marked = works.join(".tehas-workspaces").is_file();
    let number = |s: &str| -> Option<u64> {
        (!s.is_empty()
            && s.len() <= 10
            && !s.starts_with('0')
            && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
    };
    let names = |dir: &Path| -> Vec<String> {
        let mut n: Vec<String> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        n.sort();
        n
    };
    let mut list: Vec<u64> = Vec::new();
    if marked {
        for name in names(works) {
            list.extend(issue_folders::issue_of(&name, base));
        }
    }
    let runs = user_home.join(".pi/agent/ensemble-runs");
    for kind in ["issue-", "plan-"] {
        for name in names(&runs) {
            if let Some(n) = name.strip_prefix(kind).and_then(number) {
                list.push(n);
            }
        }
    }
    for name in names(&Home::new(home).live_dir()) {
        if let Some(n) = name
            .strip_prefix("console-")
            .and_then(|r| r.strip_suffix(".txt"))
            .and_then(number)
        {
            list.push(n);
        }
    }
    let ages = Ages::read(home);
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for n in list {
        if seen.contains(&n) {
            continue;
        }
        seen.push(n);
        let lock = Home::new(home).cycle_note(n, Note::Lock);
        // A lock that is not there (a dangling link
        // too) is free; one that is there is a plain file and no link.
        let lock_ok =
            !lock.exists() || fs::symlink_metadata(&lock).is_ok_and(|m| m.file_type().is_file());
        let mut files = vec![lock];
        let folders = Folders::of(work_dir, "", n);
        if marked {
            files.push(folders.workspace().to_path_buf());
            files.extend([folders.state(), folders.images()]);
        }
        files.push(runs.join(format!("issue-{n}")));
        files.push(runs.join(format!("plan-{n}")));
        files.push(Home::new(home).live_console(n));
        // A name used within <days> days keeps the issue, and so does one
        // that cannot be dated.
        let young = files.iter().any(|f| match fs::symlink_metadata(f) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(_) => true,
            Ok(m) => m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_none_or(|t| (t.as_secs() as i64) > now - days as i64 * 86_400),
        });
        // The workspace has a count of its own too, and so has each tree set aside.
        let ws = folders.workspace();
        let young = young || (marked && ws.is_dir() && !ages.is_old(ws, None, days, now));
        let rest = files[1..].iter().any(|f| fs::symlink_metadata(f).is_ok());
        let aside = folders.aside().unwrap_or_default();
        let old = |a: &Aside| ages.is_old(&a.path, a.at, days, now);
        let due = marked
            && (aside.iter().any(old) || folders.starting().is_ok_and(|all| !all.is_empty()));
        out.push(json!({"issue": n, "young": young, "rest": rest, "due": due, "lock_ok": lock_ok}));
    }
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use tehas_core::testdir::TestDir;
    use tehas_core::time::from_iso as epoch;

    /// A home of this case's own, with its `state`.
    fn home(name: &str) -> TestDir {
        let d = TestDir::new(&format!("dispatch-host-{name}"));
        fs::create_dir_all(Home::new(&*d).state_dir()).unwrap();
        d
    }

    #[test]
    fn a_pause_flag_is_read_as_the_console_reads_it() {
        let h = home("pause");
        let file = Home::new(&*h).state(State::Pause);
        assert_eq!(pause(&h), Value::Null, "no file");
        fs::write(
            &file,
            r#"{"by":"boss","at":"2026-10-15T10:00:00Z","reason":"r"}"#,
        )
        .unwrap();
        assert_eq!(pause(&h)["at"], json!("2026-10-15T10:00:00Z"));
        // A link whose target is gone is something at the name, so it holds.
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(h.join("gone.json"), &file).unwrap();
        assert_eq!(pause(&h), json!("unreadable"));
        assert_eq!(
            tehas_core::pause::read(&file).state,
            "unreadable",
            "the console's reading"
        );
    }

    #[test]
    fn a_push_fault_is_read_whole_and_one_that_says_nothing_counts_as_present() {
        let h = home("push-fault");
        let file = Home::new(&*h).state(State::PushFault);
        assert_eq!(push_fault(&h), Value::Null, "no file");
        fs::write(
            &file,
            r#"{"at":"2026-10-31T00:00:00Z","login":"tehas-bot","line":"remote: Permission to acme/widget denied to tehas-bot"}"#,
        )
        .unwrap();
        let f = push_fault(&h);
        assert_eq!(f["login"], json!("tehas-bot"));
        assert_eq!(
            push_fault_line(&f),
            "remote: Permission to acme/widget denied to tehas-bot"
        );
        // A fault of the poll's own shape but empty of words is still a fault.
        fs::write(
            &file,
            r#"{"at":"2026-10-31T00:00:00Z","login":"tehas-bot","line":""}"#,
        )
        .unwrap();
        assert_eq!(
            push_fault_line(&push_fault(&h)),
            "the sandbox cannot push to origin"
        );
        // Anything else the file holds is no fault the poll can name, and is
        // not taken for no fault.
        fs::write(&file, "not json").unwrap();
        assert_eq!(push_fault(&h), json!("unreadable"));
        fs::write(&file, r#"{"login":"tehas-bot"}"#).unwrap();
        assert_eq!(push_fault(&h), json!("unreadable"));
        // A link is no fault, and neither is a file that grew past the bound:
        // both are a fault the poll cannot read.
        fs::remove_file(&file).unwrap();
        let real = h.join("real.json");
        fs::write(
            &real,
            r#"{"at":"2026-10-31T00:00:00Z","login":"tehas-bot","line":"denied"}"#,
        )
        .unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        assert_eq!(push_fault(&h), json!("unreadable"));
        fs::remove_file(&file).unwrap();
        fs::write(
            &file,
            format!(r#"{{"line":"x"}}{}"#, " ".repeat(READ_BOUND as usize)),
        )
        .unwrap();
        assert_eq!(push_fault(&h), json!("unreadable"));
    }

    #[test]
    fn a_push_fault_holds_while_the_file_stands() {
        let fault =
            |line: &str| json!({"at": "2026-10-31T00:00:00Z", "login": "tehas-bot", "line": line});
        assert!(!push_fault_holds(&Value::Null), "no fault");
        assert!(
            push_fault_holds(&fault("denied")),
            "a fault of this instant"
        );
        assert!(
            push_fault_holds(&fault("denied")),
            "a fault still inside the wait"
        );
        // Past the wait the file is the poll's own record: it asked the sandbox
        // and the sandbox refused, so the hold stands until a check passes.
        assert!(
            push_fault_holds(&fault("denied")),
            "a fault of the wait's own age, renewed by the poll's probe"
        );
        assert!(push_fault_holds(&fault("denied")), "a fault of any age");
        assert!(
            push_fault_holds(&json!({"at": "nonsense", "login": "", "line": "x"})),
            "a fault whose age cannot be read holds"
        );
        assert!(
            push_fault_holds(&json!("unreadable")),
            "a fault that cannot be read"
        );
    }

    #[test]
    fn only_a_dated_fault_past_the_wait_owes_a_probe() {
        let at = "2026-10-31T00:00:00Z";
        let fault = |line: &str| json!({"at": at, "login": "tehas-bot", "line": line});
        let now = epoch(at).unwrap();
        assert!(
            !push_fault_aged_out(&Value::Null, now),
            "no fault, nothing to ask"
        );
        assert!(
            !push_fault_aged_out(&fault("denied"), now + PUSH_FAULT_HOLD - 1),
            "a fault still inside the wait"
        );
        assert!(
            push_fault_aged_out(&fault("denied"), now + PUSH_FAULT_HOLD),
            "a fault of the wait's own age is the poll's to end"
        );
        assert!(push_fault_aged_out(
            &fault("denied"),
            now + PUSH_FAULT_HOLD + 100
        ));
        // A fault the poll cannot date holds and is not aged out either: the
        // probe has no age to answer for, and the hold keeps the poll where it
        // was rather than asking every poll.
        assert!(!push_fault_aged_out(
            &json!({"at": "nonsense", "login": "", "line": "x"}),
            now
        ));
        assert!(!push_fault_aged_out(&json!("unreadable"), now));
    }

    #[test]
    fn the_last_why_is_read_only_from_a_regular_file_under_the_bound() {
        let h = home("last-why");
        assert_eq!(last_why(&h), "");
        fs::create_dir_all(Home::new(&*h).live_dir()).unwrap();
        let file = Home::new(&*h).live(Live::Dispatch);
        fs::write(&file, r#"{"why":"room"}"#).unwrap();
        assert_eq!(last_why(&h), "room");
        let pad = " ".repeat(READ_BOUND as usize);
        fs::write(&file, format!(r#"{{"why":"room"}}{pad}"#)).unwrap();
        assert_eq!(last_why(&h), "", "a report past the bound is none");
        let real = h.join("real.json");
        fs::write(&real, r#"{"why":"room"}"#).unwrap();
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        assert_eq!(last_why(&h), "", "a link is not the poll's report");
    }

    #[test]
    fn a_plans_record_is_there_or_not_and_what_cannot_be_read_counts_for_nothing() {
        let h = home("plan-start");
        assert_eq!(plan_start(&h, 7), None);
        fs::create_dir_all(Home::new(&*h).plan_starts()).unwrap();
        assert_eq!(plan_start(&h, 7), None);
        let file = plan_start_file(&h, 7);
        fs::write(&file, r#"{"by":"alice"}"#).unwrap();
        assert_eq!(plan_start(&h, 7), Some(json!({"by": "alice"})));
        assert_eq!(plan_start(&h, 8), None);
        fs::write(&file, "not json").unwrap();
        assert_eq!(plan_start(&h, 7), Some(Value::Null));
        // A link is no record, whatever it points at.
        fs::remove_file(&file).unwrap();
        let there = h.join("elsewhere.json");
        fs::write(&there, r#"{"by":"alice"}"#).unwrap();
        std::os::unix::fs::symlink(&there, &file).unwrap();
        assert_eq!(plan_start(&h, 7), Some(Value::Null));
    }

    #[test]
    fn a_refresh_request_over_the_bound_is_not_read_and_is_named() {
        let h = home("requests");
        let dir = Home::new(&*h).state(State::Refreshes);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("7.json"),
            r#"{"at":"2026-11-01T00:00:00Z","pr":9}"#,
        )
        .unwrap();
        fs::write(dir.join("8.json"), "not json").unwrap();
        let big = format!(r#"{{"at":"{}"}}"#, "x".repeat(REQUEST_BOUND as usize));
        fs::write(dir.join("9.json"), big).unwrap();
        std::os::unix::fs::symlink(dir.join("7.json"), dir.join("10.json")).unwrap();
        fs::write(dir.join("07.json"), "{}").unwrap();
        let (got, warn) = requests(&h);
        assert_eq!(
            got,
            vec![
                (7, json!({"at": "2026-11-01T00:00:00Z", "pr": 9})),
                (8, Value::Null),
                (9, Value::Null),
            ]
        );
        assert_eq!(
            warn,
            vec![format!(
                "WARN: {} is over {REQUEST_BOUND} bytes, not read",
                dir.join("9.json").display()
            )]
        );
        // A request at the bound is read as before.
        let fits = format!(r#"{{"at":"{}"}}"#, "x".repeat(REQUEST_BOUND as usize - 9));
        assert_eq!(fits.len() as u64, REQUEST_BOUND);
        fs::write(dir.join("9.json"), fits).unwrap();
        let (got, warn) = requests(&h);
        assert!(got[2].1["at"].is_string());
        assert!(warn.is_empty());
    }

    /// A refresh directory that cannot be listed is said, not read as
    /// empty: the poll would decide as though no request waited. Only its
    /// absence is quiet.
    #[test]
    fn a_refresh_directory_that_cannot_be_listed_is_warned() {
        use std::os::unix::fs::PermissionsExt;
        let h = home("requests-listing");
        let dir = Home::new(&*h).state(State::Refreshes);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("7.json"), "{}").unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).unwrap();
        let (got, warn) = requests(&h);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(got.is_empty(), "{got:?}");
        assert_eq!(warn.len(), 1, "{warn:?}");
        assert!(
            warn[0].starts_with(&format!("WARN: {} could not be listed: ", dir.display())),
            "{warn:?}"
        );
        // No directory at all is no requests and no word.
        fs::remove_dir_all(&dir).unwrap();
        let (got, warn) = requests(&h);
        assert!(got.is_empty() && warn.is_empty(), "{got:?} {warn:?}");
    }

    // The parser is core's; the row that matters here is one this reader used
    // to take: a second 60 read as a time rather than as none.
    #[test]
    fn times_read_as_fromdateiso8601_reads_them() {
        assert_eq!(epoch("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(epoch("2026-10-31T00:00:00Z"), Some(1_793_404_800));
        assert_eq!(epoch("2026-10-31 00:00:00"), None);
        assert_eq!(epoch("2026-10-31T00:00:60Z"), None);
    }

    #[test]
    fn no_lock_and_one_the_probe_took_are_not_held() {
        let h = home("free");
        let lock = Home::new(&*h).plan_file(7, ".lock");
        assert!(!held(&lock), "no lock file");
        fs::write(&lock, "").unwrap();
        assert!(!held(&lock), "a lock no one holds");
    }

    #[test]
    fn a_directory_at_a_planning_lock_path_is_held() {
        let h = home("directory");
        let lock = Home::new(&*h).plan_file(7, ".lock");
        fs::create_dir(&lock).unwrap();
        assert!(held(&lock), "a name that is no lock file");
    }

    #[test]
    fn a_link_at_a_planning_lock_path_is_held() {
        let h = home("link");
        let target = h.join("elsewhere.lock");
        fs::write(&target, "").unwrap();
        let lock = Home::new(&*h).plan_file(7, ".lock");
        std::os::unix::fs::symlink(&target, &lock).unwrap();
        assert!(held(&lock), "a lock asked by a name of its own");
    }

    #[test]
    fn a_lock_held_by_another_process_is_held() {
        let h = home("held");
        let lock = Home::new(&*h).plan_file(7, ".lock");
        fs::write(&lock, "").unwrap();
        // The holder is a process of its own, so the probe's open is not the one
        // that already holds the lock. It prints when it holds, waits for a line,
        // and gives the lock up when the pipe closes.
        let mut child = std::process::Command::new("flock")
            .arg("-x")
            .arg(&lock)
            .arg("-c")
            .arg("echo held; read _")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert_eq!(said.trim(), "held", "the holder never took the lock");
        assert!(held(&lock), "a lock another process holds");
        drop(child.stdin.take().unwrap());
        child.wait().unwrap();
        assert!(!held(&lock), "the lock was given back");
    }

    #[test]
    fn a_turn_whose_unit_cannot_be_asked_stays_in_flight() {
        let h = home("turn");
        let stub = h.join("systemctl");
        let answer = |body: &str| {
            fs::write(&stub, format!("#!/bin/sh\n{body}\n")).unwrap();
            let mut p = fs::metadata(&stub).unwrap().permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut p, 0o755);
            fs::set_permissions(&stub, p).unwrap();
            // Another test's fork can still hold the stub open for writing, and
            // then exec fails with ETXTBSY, which turn() reads as no answer.
            for _ in 0..500 {
                match std::process::Command::new(&stub)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                {
                    Err(e) if e.raw_os_error() == Some(26) => {
                        std::thread::sleep(std::time::Duration::from_millis(10))
                    }
                    _ => break,
                }
            }
            turn(&h, 7, stub.to_str().unwrap())
        };
        assert_eq!(answer("echo active"), (true, false));
        assert_eq!(answer("echo inactive"), (false, false), "a unit that ended");
        assert_eq!(answer("echo failed"), (false, false), "a unit that failed");
        assert_eq!(
            answer("echo refused >&2; exit 1"),
            (true, false),
            "no answer"
        );
        let gone = h.join("no-such-systemctl");
        assert_eq!(
            turn(&h, 7, gone.to_str().unwrap()),
            (true, false),
            "no program"
        );
        fs::write(Home::new(&*h).plan_file(7, ".rc"), "0").unwrap();
        assert_eq!(
            turn(&h, 7, gone.to_str().unwrap()),
            (false, true),
            "an exit status"
        );
    }

    #[test]
    fn the_container_of_a_running_cycle_is_read_from_its_cid_file() {
        let h = home("cids");
        let cycles = Home::new(&*h).cycles_dir();
        fs::create_dir(&cycles).unwrap();
        fs::write(cycles.join("7.cid"), "c0ffee\n").unwrap();
        assert_eq!(slice(&h, &[7, 8])["cids"], json!(["c0ffee"]));
    }

    #[test]
    fn the_sweep_finds_an_issue_by_its_console_and_asks_its_lock() {
        let h = home("leftovers");
        let live = Home::new(&*h).live_dir();
        fs::create_dir(&live).unwrap();
        fs::write(live.join("console-5.txt"), "").unwrap();
        fs::write(live.join("console-6.txt"), "").unwrap();
        // A directory at the name of #5's lock is no lock file.
        fs::create_dir_all(Home::new(&*h).cycle_note(5, "lock")).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let work = h.join("work/widget");
        let got = leftovers(&h, work.to_str().unwrap(), &h.join("user"), now, 1);
        assert_eq!(
            got,
            json!([
                {"issue": 5, "young": true, "rest": true, "due": false, "lock_ok": false},
                {"issue": 6, "young": true, "rest": true, "due": false, "lock_ok": true},
            ]),
            "#6 is young by its console alone"
        );
    }

    #[test]
    fn cycles_that_cannot_be_listed_are_not_none() {
        let h = home("cycles");
        assert_eq!(cycles(&h), Some(vec![]), "no directory is no cycle");
        fs::create_dir(Home::new(&*h).cycles_dir()).unwrap();
        fs::write(Home::new(&*h).cycle_note(7, "lock"), "").unwrap();
        fs::write(Home::new(&*h).cycles_dir().join("notes.txt"), "").unwrap();
        assert_eq!(cycles(&h), Some(vec![]), "a lock no one holds");
        fs::remove_dir_all(Home::new(&*h).cycles_dir()).unwrap();
        fs::write(Home::new(&*h).cycles_dir(), "").unwrap();
        assert_eq!(cycles(&h), None, "a directory that cannot be listed");
    }
}
