//! TEHAS_READ_ONLY (#608): an instance that reads its product on GitHub and
//! writes nothing to it. Every write the host would make asks [`refuse`]
//! first: the gh shim's `console gh` for each gh call, and the host's own git
//! pushes. Under the setting the answer is yes, the write is not made, and one
//! line says what it would have been. Nothing else decides it. A write through
//! the ports is held by its handle: [`held_site`] gives every handle of a
//! read-only instance, and [`would`] is its answer, as it is the journal's.
//!
//! The labels that hold the queue on GitHub are never written, so a start
//! leaves a record of its own here, `state/read-only/<issue>.json`, and the
//! poll starts nothing more on an issue that has one.

use crate::home::{Home, State};
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use tehas_ports::{Outcome, Refusal, WriteKind};

mod site;
pub use site::{held_site, held_ticket_writes};

pub const NAME: &str = "TEHAS_READ_ONLY";

/// The setting as the environment holds it: on only at exactly 1, as the load
/// leaves a switch.
pub fn on() -> bool {
    on_in(&|name| std::env::var(name).ok())
}

/// [`on`], of the settings `lookup` answers.
pub fn on_in(lookup: &dyn Fn(&str) -> Option<String>) -> bool {
    lookup(NAME).is_some_and(|v| v == "1")
}

/// The words a refused write leaves, on standard error and in the log.
pub fn line(what: &str) -> String {
    format!("read-only: would {}", what.replace(['\t', '\n'], " "))
}

/// The log of the writes a read-only host did not make.
pub fn log_path(home: &Path) -> PathBuf {
    Home::new(home).state(State::ReadOnlyLog)
}

/// The directory of the local records of starts.
pub fn records(home: &Path) -> PathBuf {
    Home::new(home).state(State::ReadOnly)
}

#[cfg(test)]
thread_local! {
    /// A test's $TEHAS_HOME, so that a test changes no variable of the
    /// process the other tests share.
    pub(crate) static TEST_HOME: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

pub(crate) fn home() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(h) = TEST_HOME.with(|h| h.borrow().clone()) {
        return Some(h);
    }
    std::env::var_os("TEHAS_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// With the setting on: say that `what` is not done, keep the line in
/// `state/read-only.log` of $TEHAS_HOME, and answer true; the caller then
/// skips the write and goes on as if it was made. With it off, false and
/// nothing said. A log that cannot be written changes nothing of the answer.
pub fn refuse(what: &str) -> bool {
    if !on() {
        return false;
    }
    tell(what);
    true
}

/// Say that `what` is not done, and keep the line in `state/read-only.log`
/// of $TEHAS_HOME: what [`refuse`] does under the setting, for a writer
/// that is read-only by its own answer.
pub fn tell(what: &str) {
    tell_in(home().as_deref(), what);
}

/// A write of the ports that a read-only host does not send: said, kept in
/// the log of `home`, and its answer.
pub fn would(home: Option<&Path>, kind: WriteKind) -> Outcome {
    tell_in(home, &format!("send {kind:?}"));
    Outcome::Refused(Refusal::ReadOnly)
}

/// Whether `answer` is a write that a read-only host did not send, which is
/// no failure: its line is said already.
pub fn was_held<T>(answer: &Result<T, Outcome>) -> bool {
    matches!(answer, Err(Outcome::Refused(Refusal::ReadOnly)))
}

/// Keep the line of `what` in the log of `home` and say nothing: for a
/// writer whose answer already says that it is read-only.
pub fn keep(home: &Path, what: &str) -> io::Result<()> {
    append(
        &log_path(home),
        &format!("{}\t{}\n", crate::time::iso(crate::time::now()), line(what)),
    )
}

fn tell_in(home: Option<&Path>, what: &str) {
    let l = line(what);
    let mut err = io::stderr();
    let _ = writeln!(err, "{l}");
    if let Some(h) = home {
        if keep(h, what).is_err() {
            let _ = writeln!(
                err,
                "read-only: the log {} could not be written",
                log_path(h).display()
            );
        }
    }
}

fn append(log: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = log.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?
        .write_all(text.as_bytes())
}

/// The record of a start on `issue`: what started (`cycle`, `plan`, ...) and
/// when. Written once; a second start of the same issue keeps the first.
/// The poll writes it once the start is made, so a cycle may have asked for its
/// change by then: this leaves a cycle's change alone, which the cycle's own
/// start dropped ([`drop_change`]). A planning turn asks for none, so one that is
/// there is of an older start, and goes.
pub fn record(home: &Path, issue: u64, how: &str, at: &str) -> io::Result<()> {
    let dir = records(home);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{issue}.json"));
    if path.exists() {
        return Ok(());
    }
    if [HOW_PLAN, HOW_REFINE].contains(&how) {
        drop_change(home, issue)?;
    }
    let body = serde_json::json!({"issue": issue, "how": how, "at": at});
    fs::write(path, format!("{body}\n"))
}

/// The issues a start is on record for, in order. A file whose name is not a
/// number is not a record. A directory that is not there holds no record;
/// one that cannot be listed, or an entry that cannot be read, is the error,
/// so a reader stops or says so rather than read it as none.
pub fn recorded_checked(home: &Path) -> io::Result<Vec<u64>> {
    let rd = match fs::read_dir(records(home)) {
        Ok(rd) => rd,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut v = Vec::new();
    for e in rd {
        let name = e?.file_name().into_string().ok();
        if let Some(n) = name.and_then(|n| n.strip_suffix(".json")?.parse().ok()) {
            v.push(n);
        }
    }
    v.sort_unstable();
    Ok(v)
}

/// The records themselves, for the status: each file that reads as an object.
/// Err when the records cannot be listed, as [`recorded_checked`] says.
pub fn read_records(home: &Path) -> io::Result<Vec<serde_json::Value>> {
    Ok(recorded_checked(home)?
        .into_iter()
        .filter_map(|n| fs::read_to_string(records(home).join(format!("{n}.json"))).ok())
        .filter_map(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(serde_json::Value::is_object)
        .collect())
}

/// The file the gh of the plugin's kit leaves in a workspace's git directory
/// for the pull request a read-only cycle would have opened.
pub const PR_FILE: &str = "tehas-read-only-pr.md";

/// The most of a pull request's body the status carries.
pub const BODY_MAX: usize = 4000;

/// The word of `how` each kind of start records, and every one of them.
/// The manual's list of the starts' words is pinned to this array.
pub const HOW_CYCLE: &str = "cycle";
pub const HOW_REFRESH: &str = "refresh";
pub const HOW_PLAN: &str = "plan";
pub const HOW_REFINE: &str = "refine";
pub const HOWS: [&str; 4] = [HOW_CYCLE, HOW_REFRESH, HOW_PLAN, HOW_REFINE];

/// The pull request the cycle of `issue` would have opened, beside its record:
/// kept by the host where the cycle asked it through forge.sock, in the form of
/// [`PR_FILE`].
fn asked_change(home: &Path, issue: u64) -> PathBuf {
    records(home).join(format!("{issue}.pr.md"))
}

/// Keep the change a read-only cycle asked to open, over one kept before.
pub fn keep_change(home: &Path, issue: u64, ours: [&str; 3]) -> io::Result<()> {
    let [title, branch, body] = ours;
    let body: String = body.chars().take(BODY_MAX).collect();
    let text = format!(
        "# {}\n\nBranch: {branch}\n\n{body}\n",
        title.replace(['\r', '\n'], " ")
    );
    fs::create_dir_all(records(home))?;
    crate::file::write_atomic(
        &asked_change(home, issue),
        text.as_bytes(),
        0o600,
        &crate::file::Temp::Predictable,
    )
}

/// Drop the change that an earlier start on `issue` asked for. The cycle's own
/// start does so under the issue's lock and before its container runs, so what is
/// kept after it is its own, whenever the start is put on record.
pub fn drop_change(home: &Path, issue: u64) -> io::Result<()> {
    match fs::remove_file(asked_change(home, issue)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// What a read-only start left, for the status: each record, with the name
/// of the workspace its cycle got, `<name of work_dir>-<issue>`, and with
/// the title, branch and body of the change its cycle would have opened
/// when that workspace or this home holds one, under `change`. The branch itself is in
/// that workspace. The status names the workspace and does not give out the
/// host path. Err when the records cannot be listed.
pub fn results(home: &Path, work_dir: &str) -> io::Result<Vec<serde_json::Value>> {
    Ok(read_records(home)?
        .into_iter()
        .map(|mut r| {
            let n = r
                .get("issue")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            if !work_dir.is_empty() {
                let tree = format!("{work_dir}-{n}");
                let name = tree.rsplit('/').next().unwrap_or(tree.as_str());
                r["workspace"] = serde_json::json!(name);
                if let Some(text) = pr_file(Path::new(&tree)).or_else(|| kept_change(home, n)) {
                    let (title, branch, body) = pr_text(&text);
                    r["change"] =
                        serde_json::json!({"title": title, "branch": branch, "body": body});
                }
            }
            r
        })
        .collect())
}

/// The most of the file that is read.
const PR_FILE_MAX: u64 = 1 << 16;

/// The text of `<tree>/.git/<PR_FILE>`. A cycle's container wrote the tree and
/// the status is published, so neither `.git` nor the file is read through a
/// link: a link could name any file the host's user can read.
fn pr_file(tree: &Path) -> Option<String> {
    let git = tree.join(".git");
    if !fs::symlink_metadata(&git).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let (bytes, _) = crate::file::read_regular(&git.join(PR_FILE), PR_FILE_MAX).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn kept_change(home: &Path, issue: u64) -> Option<String> {
    let (bytes, _) = crate::file::read_regular(&asked_change(home, issue), PR_FILE_MAX).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The three parts of the file: `# <title>`, a `Branch: <name>` line, then the
/// body, cut to [`BODY_MAX`] characters.
pub fn pr_text(text: &str) -> (String, String, String) {
    let mut lines = text.lines();
    let title = lines
        .next()
        .map(|l| l.strip_prefix("# ").unwrap_or(l).to_string())
        .unwrap_or_default();
    let rest: Vec<&str> = lines.collect();
    let mut branch = String::new();
    let mut from = 0;
    for (i, l) in rest.iter().enumerate() {
        if let Some(b) = l.strip_prefix("Branch: ") {
            branch = b.trim().to_string();
            from = i + 1;
            break;
        }
        if !l.trim().is_empty() {
            break;
        }
    }
    let body = rest[from..].join("\n");
    let body: String = body.trim_matches('\n').chars().take(BODY_MAX).collect();
    (title, branch, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tehas-ro-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn results_say_records_that_cannot_be_read() {
        let h = dir("results-unread");
        assert!(results(&h, "").unwrap().is_empty());
        fs::create_dir_all(records(&h).parent().unwrap()).unwrap();
        fs::write(records(&h), "").unwrap();
        let e = results(&h, "").unwrap_err();
        assert_ne!(e.kind(), io::ErrorKind::NotFound, "{e}");
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn only_a_record_directory_that_is_not_there_is_no_record() {
        let h = dir("checked");
        assert_eq!(recorded_checked(&h).unwrap(), Vec::<u64>::new());
        record(&h, 12, "start", "now").unwrap();
        record(&h, 7, "start", "now").unwrap();
        fs::write(records(&h).join("notes.json"), "{}").unwrap();
        assert_eq!(recorded_checked(&h).unwrap(), vec![7, 12]);
        fs::remove_dir_all(records(&h)).unwrap();
        fs::write(records(&h), "").unwrap();
        let e = recorded_checked(&h).unwrap_err();
        assert_ne!(e.kind(), io::ErrorKind::NotFound, "{e}");
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn the_line_names_the_write_on_one_line() {
        assert_eq!(
            line("issue edit o/r#7"),
            "read-only: would issue edit o/r#7"
        );
        assert_eq!(line("a\tb\nc"), "read-only: would a b c");
    }

    #[test]
    fn a_told_write_is_kept_in_the_log() {
        let h = dir("tell");
        TEST_HOME.with(|t| *t.borrow_mut() = Some(h.clone()));
        tell("send Mark");
        TEST_HOME.with(|t| *t.borrow_mut() = None);
        let log = fs::read_to_string(log_path(&h)).unwrap();
        assert!(log.ends_with("\tread-only: would send Mark\n"), "{log}");
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn a_record_is_kept_once_and_listed_by_number() {
        let h = dir("rec");
        record(&h, 12, "cycle", "2026-11-06T10:00:00Z").unwrap();
        record(&h, 7, "plan", "2026-11-06T10:00:00Z").unwrap();
        record(&h, 12, "cycle", "2026-11-06T11:00:00Z").unwrap();
        fs::write(records(&h).join("notes.json"), "{}").unwrap();
        assert_eq!(recorded_checked(&h).unwrap(), vec![7, 12]);
        let r = read_records(&h).unwrap();
        assert_eq!(r[1]["at"], "2026-11-06T10:00:00Z");
        assert_eq!(r[0]["how"], "plan");
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn a_result_carries_the_pull_request_its_workspace_holds() {
        let h = dir("res");
        let work = h.join("work/widget");
        record(&h, 7, "cycle", "2026-11-06T10:00:00Z").unwrap();
        record(&h, 8, "cycle", "2026-11-06T10:00:00Z").unwrap();
        let git = h.join("work/widget-7/.git");
        fs::create_dir_all(&git).unwrap();
        fs::write(
            git.join(PR_FILE),
            "# Fix the thing\n\nBranch: feature/issue-7\n\nThe body.\nTwo lines.\n",
        )
        .unwrap();
        let r = results(&h, work.to_str().unwrap()).unwrap();
        assert_eq!(r[0]["change"]["title"], "Fix the thing");
        assert_eq!(r[0]["change"]["branch"], "feature/issue-7");
        assert_eq!(r[0]["change"]["body"], "The body.\nTwo lines.");
        assert_eq!(r[0]["workspace"], "widget-7");
        assert!(r[1].get("change").is_none());
        let _ = fs::remove_dir_all(&h);
    }

    /// The change a cycle asked the host to open is told as the one of the
    /// kit's gh is, and is no record of a start.
    #[test]
    fn a_result_carries_the_pull_request_the_host_was_asked_to_open() {
        let h = dir("asked");
        let work = h.join("work/widget");
        record(&h, 7, "cycle", "2026-11-06T10:00:00Z").unwrap();
        let long = "x".repeat(BODY_MAX + 10);
        keep_change(&h, 7, ["first", "b", &long]).unwrap();
        let ours = ["Fix the\nthing", "feature/issue-7", "The body.\nTwo lines."];
        keep_change(&h, 7, ours).unwrap();
        assert_eq!(recorded_checked(&h).unwrap(), vec![7]);
        let r = results(&h, work.to_str().unwrap()).unwrap();
        let want = serde_json::json!({
            "title": "Fix the thing",
            "branch": "feature/issue-7",
            "body": "The body.\nTwo lines.",
        });
        assert_eq!(r[0]["change"], want);
        let _ = fs::remove_dir_all(&h);
    }

    /// The record of a cycle's start is written while the cycle runs: it keeps
    /// what the cycle asked for. That of a planning turn drops an older one.
    #[test]
    fn a_new_record_drops_an_older_pull_request_and_never_the_cycles_own() {
        let h = dir("again");
        let work = h.join("work/widget");
        let title = || {
            let r = results(&h, work.to_str().unwrap()).unwrap();
            r[0]["change"]["title"].clone()
        };
        drop_change(&h, 7).unwrap();
        for how in HOWS {
            keep_change(&h, 7, ["Fix it", "b", ""]).unwrap();
            record(&h, 7, how, "2026-12-01T10:00:00Z").unwrap();
            let turn = how == HOW_PLAN || how == HOW_REFINE;
            let want = if turn { None } else { Some("Fix it") };
            assert_eq!(title(), serde_json::json!(want), "{how}");
            // A second start that is on record already changes nothing.
            keep_change(&h, 7, ["Fix it", "b", ""]).unwrap();
            record(&h, 7, HOW_PLAN, "2026-12-02T10:00:00Z").unwrap();
            assert_eq!(title(), "Fix it", "{how}");
            fs::remove_file(records(&h).join("7.json")).unwrap();
        }
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn a_pull_request_file_is_not_read_through_a_link() {
        let h = dir("link");
        let work = h.join("work/widget");
        record(&h, 7, "cycle", "2026-11-06T10:00:00Z").unwrap();
        record(&h, 8, "cycle", "2026-11-06T10:00:00Z").unwrap();
        let secret = h.join("secret");
        fs::write(&secret, "# GH_TOKEN=x\n\nBranch: b\n\nsecret\n").unwrap();
        // The file is a link to a file of the host's.
        let git7 = h.join("work/widget-7/.git");
        fs::create_dir_all(&git7).unwrap();
        std::os::unix::fs::symlink(&secret, git7.join(PR_FILE)).unwrap();
        // `.git` is a link to a directory holding such a file.
        let elsewhere = h.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::copy(&secret, elsewhere.join(PR_FILE)).unwrap();
        fs::create_dir_all(h.join("work/widget-8")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, h.join("work/widget-8/.git")).unwrap();
        let r = results(&h, work.to_str().unwrap()).unwrap();
        assert!(r[0].get("change").is_none(), "{}", r[0]);
        assert!(r[1].get("change").is_none(), "{}", r[1]);
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn a_long_body_is_cut() {
        let (_, _, body) = pr_text(&format!("# t\n\n{}", "x".repeat(BODY_MAX + 10)));
        assert_eq!(body.chars().count(), BODY_MAX);
    }

    #[test]
    fn no_directory_is_no_record() {
        assert!(recorded_checked(Path::new("/nonexistent/tehas"))
            .unwrap()
            .is_empty());
    }
}
