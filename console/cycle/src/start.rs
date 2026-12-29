//! What a cycle's start is held to before anything of it is written, in two
//! steps of `tehas-cycle work` (src/work.rs), because it asks the image what it
//! supports between them and each refusal keeps its place in that order.
//!
//! [`record`] reads the approval of this start into a private file and gives
//! its path, why a start with no approval stops, if it does, and the driver
//! the start runs. A driver this tehas does not know is 78.
//!
//! [`text`] reads the issue once, through the ports, and holds its words to
//! the approval. It says why a start stopped on the issue and gives 4, or
//! gives a private file that holds what the attach program reads of that one
//! read, the read the images and files are fetched from too. By hand, with no record
//! on this host, the run is its own approval: GitHub is asked for nothing and
//! there is no file.
//!
//! Under tehasbot cycle only the approval the attempt used counts, and a store
//! that cannot be read is never taken for a run by hand. Run on its own the
//! approval of the issue's latest start counts, and none is a run by hand.

use crate::apply::{call_bound, Handles, HandlesOf};
use crate::host;
use serde::Deserialize;
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::num::NonZeroU64;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tehas_adapter_api::caller::{said, unknown_query};
use tehas_core::approval::{self, LastEdit, Refusal};
use tehas_core::driver::Driver;
use tehas_core::settings::load::names_upstream;
use tehas_core::text::disarm;
use tehas_core::verb::Verb;
use tehas_ports::{Blueprint, BlueprintNo, Depth, Item, Outcome, Passing, Relation, Sent};

/// What a start that could not read its issue says, before why.
const UNREAD: &str = "the issue could not be read for its text";
/// Why, where the call failed behind an industry.
const INDUSTRY: &str = "the call through the industry failed; if every issue ends like this, the industry may not know this version yet: upgrade the industry first";

/// `[1-9][0-9]{0,8}`: an attempt as the store gives it.
pub fn attempt_shaped(a: &str) -> bool {
    (1..=9).contains(&a.len()) && a.bytes().all(|b| b.is_ascii_digit()) && !a.starts_with('0')
}

/// A new file only this account reads under $TEHAS_HOME/tmp, holding `text`.
pub fn private_file(home: &Path, name: &str, text: &[u8]) -> Option<PathBuf> {
    let dir = home.join("tmp");
    if !dir.exists() {
        let _ = fs::DirBuilder::new().mode(0o700).create(&dir);
    }
    let m = fs::symlink_metadata(&dir).ok()?;
    if !m.is_dir() {
        return None;
    }
    let next = |i| {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| std::io::ErrorKind::Other)?
            .subsec_nanos();
        Ok(format!("{name}.{}{nanos}{i}", std::process::id()))
    };
    let mut opened = None;
    let file = tehas_core::file::fresh(&dir, 100, next, |p| {
        opened = Some(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(p)?,
        );
        Ok(())
    })
    .ok()?;
    if !matches!(opened.as_mut().map(|f| f.write_all(text)), Some(Ok(()))) {
        let _ = fs::remove_file(&file);
        return None;
    }
    Some(file)
}

/// What the store has of an approval.
pub enum View {
    File(PathBuf),
    None,
    Unread,
}

/// The store's approval-view.
fn view(home: &Path, issue: &str, attempt: Option<&str>) -> View {
    let Ok(n) = issue.parse::<u64>() else {
        return View::Unread;
    };
    let call = Verb::ApprovalView {
        issue: n,
        attempt: attempt.map(str::to_string),
    };
    let Ok(answer) = host::store_said(home, &call) else {
        return View::Unread;
    };
    match answer.get("view") {
        None => View::Unread,
        Some(Value::Null) => View::None,
        Some(v) => match private_file(home, "approval", format!("{v}\n").as_bytes()) {
            Some(f) => View::File(f),
            None => View::Unread,
        },
    }
}

/// The record of this start and why a start without one stops.
fn read_record(home: &Path, issue: &str, attempt: &str) -> (Option<PathBuf>, &'static str) {
    if attempt.is_empty() {
        return match view(home, issue, None) {
            View::File(f) => (Some(f), ""),
            View::None => (None, ""),
            View::Unread => (None, "the approval of this issue could not be read"),
        };
    }
    if !attempt_shaped(attempt) {
        return (None, "its start names no attempt this host can read");
    }
    match view(home, issue, Some(attempt)) {
        View::File(f) => (Some(f), ""),
        View::Unread => (None, "the approval of this start could not be read"),
        // None used by this start: one by hand, as the store has it, or one
        // whose approval is gone.
        View::None => match issue
            .parse::<u64>()
            .ok()
            .and_then(|n| host::store_said(home, &Verb::CycleShow { issue: n }).ok())
        {
            None => (None, "the approval of this start could not be read"),
            Some(shown) => {
                let cycle = shown.get("cycle").filter(|c| !c.is_null());
                let this = cycle.filter(|c| {
                    c.get("attempt").and_then(Value::as_f64) == attempt.parse::<f64>().ok()
                });
                let how = this.and_then(|c| c.get("how")).and_then(Value::as_str);
                if how == Some("hand") {
                    (None, "")
                } else {
                    (None, "no approval of this start is on record")
                }
            }
        },
    }
}

pub fn record_value(file: &Path) -> Option<Value> {
    let text = fs::read_to_string(file).ok()?;
    crate::loose::values::<Value>(&text)?.pop()
}

pub fn is_record(p: &str) -> bool {
    !p.is_empty() && fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

/// What the `record` step gives: the approval's private file, if any, why a
/// start with none stops, and the driver.
pub struct Recorded {
    pub file: Option<PathBuf>,
    pub why: &'static str,
    pub driver: Driver,
}

/// The `record` step, or the exit status. A driver `asked` for by hand wins
/// over the approval's; with neither, or with a record that names no driver,
/// the release's one driver answers: lean. A record that names no driver is
/// an old row, from before every start wrote its driver: those, and no record
/// at all, run lean. A record that names the old driver runs nothing: it is
/// refused with the line of the only driver, the way the settings line, the flag and the
/// label are.
pub fn record(
    home: &Path,
    issue: u64,
    attempt: &str,
    asked: Option<Driver>,
) -> Result<Recorded, i32> {
    let n = issue.to_string();
    let (file, why) = read_record(home, &n, attempt);
    let of_env = || Driver::default_of(&std::env::var("TEHAS_DRIVER").unwrap_or_default());
    let rec = file.as_deref().and_then(record_value);
    let classic = tehas_core::driver::CLASSIC_WORD;
    if rec
        .as_ref()
        .and_then(|r| r.get("driver"))
        .and_then(Value::as_str)
        == Some(classic)
    {
        if let Some(f) = &file {
            let _ = fs::remove_file(f);
        }
        eprintln!(
            "tehas work: the approval of #{n} names driver {classic} and lean has been the only driver since 2.4: raise the approval again, not starting a cycle"
        );
        return Err(78);
    }
    let bound = match &rec {
        Some(r) => match r.get("driver") {
            None | Some(Value::Null) | Some(Value::Bool(false)) => Some(of_env()),
            Some(Value::String(s)) if s.is_empty() => Some(of_env()),
            _ => Driver::of_record(r),
        },
        None => Some(of_env()),
    };
    let Some(driver) = asked.or(bound) else {
        if let Some(f) = &file {
            let _ = fs::remove_file(f);
        }
        eprintln!(
            "tehas work: the approval of #{n} names a driver this tehas does not know, not starting a cycle"
        );
        return Err(78);
    };
    // Lean while its feature is off is refused: there is no other driver.
    if driver == Driver::Lean {
        let what = if asked.is_some() {
            "--driver lean".to_string()
        } else {
            format!("the approval of #{n}, which names driver lean,")
        };
        if let Err(why) =
            tehas_core::features::needs("lean", &what, &|k| std::env::var(k).unwrap_or_default())
        {
            if let Some(f) = &file {
                let _ = fs::remove_file(f);
            }
            eprintln!("tehas work: {why}; not starting a cycle");
            return Err(78);
        }
    }
    Ok(Recorded { file, why, driver })
}

/// What the `text` step works with.
pub struct Text {
    pub issue: u64,
    pub repo: String,
    pub record: String,
    pub why: String,
    pub log: PathBuf,
    pub wait: u64,
    /// The operator's adapter serves the ports: the no cycle comment is a note.
    pub served: bool,
}

/// The issue read through the ports, or the words a start stops with. A
/// pull request's number is no blueprint: the ports are asked what the number
/// is, so a pull request is said as one and a number that names nothing as a
/// refused read. A failed read's outcome, in the ports' words, is kept beside
/// the cycle's log. Past that number, only a refusal is said as one.
fn read_issue(t: &Text, h: &mut Handles) -> Result<Blueprint, String> {
    let refused = refused();
    let no = BlueprintNo::new(t.issue).ok_or_else(|| refused.clone())?;
    let e = match h.blueprints.blueprint(no, Depth::Cut { notes: 0 }) {
        Ok(b) => return Ok(b),
        Err(e) => e,
    };
    keep_outcome(t, &e);
    Err(match e {
        Outcome::NotFound => match NonZeroU64::new(t.issue).map(|n| h.tickets.what_is(n)) {
            Some(Ok(Item::Change(_))) => not_open(t),
            _ => refused,
        },
        e => unread(t, &e),
    })
}

/// Why the read itself failed. Behind an upstream, a call that left and got no
/// answer of the site may be one that the upstream does not take.
fn unread(t: &Text, e: &Outcome) -> String {
    match e {
        e if unknown_query(e) => format!("{UNREAD}: {}", said(e)),
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => late(t),
        Outcome::Refused(_) | Outcome::Forbidden => refused(),
        Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::Maybe,
        } if names_upstream(&std::env::var("TEHAS_ADAPTER_UPSTREAM").unwrap_or_default()) => {
            format!("{UNREAD}: {INDUSTRY}")
        }
        _ => UNREAD.to_string(),
    }
}

fn refused() -> String {
    format!("{UNREAD}: the adapter refused the read")
}

/// A read that did not end within the wait it was given.
fn late(t: &Text) -> String {
    let held = call_bound(Duration::from_secs(t.wait));
    format!("{UNREAD}: no answer within {}s", held.as_secs())
}

/// The issue read through the handles `handles` makes for the read's
/// wait. What a first open pays once is paid before that wait begins.
fn read(home: &Path, t: &Text, handles: HandlesOf) -> Result<Blueprint, String> {
    let mut h = handles(home, &t.repo, Duration::from_secs(t.wait)).map_err(|e| {
        keep_outcome(t, &e);
        unmade(t, &e)
    })?;
    read_issue(t, &mut h)
}

/// Why the handles of the read could not be made, by the cause `e` names:
/// nothing was read, and a refusal is said only where the site refused.
fn unmade(t: &Text, e: &Outcome) -> String {
    match e {
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => late(t),
        Outcome::Unavailable {
            why: Passing::Unreachable | Passing::Broken,
            ..
        } => format!("{UNREAD}: the adapter host could not be reached"),
        Outcome::Refused(_) | Outcome::Forbidden => refused(),
        _ => UNREAD.to_string(),
    }
}

/// The outcome of a failed read, beside the cycle's log.
fn keep_outcome(t: &Text, e: &Outcome) {
    let to = side(&t.log, ".err");
    let kept = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&to)
        .and_then(|mut f| writeln!(f, "tehas work: the read of the issue: {}", said(e)));
    if let Err(err) = kept {
        eprintln!(
            "tehas work: could not write to {} ({err}), how the read of the issue failed is not kept",
            to.display()
        );
    }
}

fn not_open(t: &Text) -> String {
    format!(
        "#{} is not an open issue, as the adapter answers for it",
        t.issue
    )
}

/// How the author of an issue stands to the project, in GitHub's word, as
/// the attach program reads it: none of the three is NONE.
pub fn association(r: Option<Relation>) -> &'static str {
    match r {
        Some(Relation::Owner) => "OWNER",
        Some(Relation::Member) => "MEMBER",
        Some(Relation::Collaborator) => "COLLABORATOR",
        _ => "NONE",
    }
}

/// What the attach program is given of the issue a start read: its text as
/// the site holds it, and how its author stands to the project.
pub fn attach_input(b: &Blueprint) -> String {
    attach::take::issue_input(b.raw.as_deref(), association(b.author_relation))
}

/// `<file>` with `end` on its name.
fn side(file: &Path, end: &str) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(end);
    PathBuf::from(s)
}

/// What a start stops for, in the issue read: one that is not open is
/// refused before its text is hashed. The text is held as the site holds it,
/// our markers in it, as the approval summed it, and its last edit to the one
/// that was judged with it.
fn held(t: &Text, b: &Blueprint) -> Result<(), (String, bool)> {
    if !b.open {
        return Err((not_open(t), false));
    }
    let record = record_value(Path::new(&t.record));
    let kept = record.as_ref().and_then(|r| r.get(LastEdit::KEY));
    approval::hold(record.as_ref(), b.raw.as_deref(), Some(&b.title))
        .and_then(|()| match kept.map(LastEdit::deserialize) {
            Some(Ok(kept)) => kept.hold(b.edited, b.editor.as_ref()),
            Some(Err(_)) => Err(Refusal::Record),
            None => Ok(()),
        })
        .map_err(|r| (r.why().to_string(), r == Refusal::Record))
}

/// The words of that comment. `why` can quote an issue, a comment or a
/// record, so a marker in it is broken (tehas_core::text::disarm).
fn no_cycle_body(why: &str) -> String {
    format!(
        "Tehas started no cycle: {}. To retry, apply `tehas:ready`.",
        disarm(why)
    )
}

/// A comment that says why no cycle started: one note through `notes`, said on failure.
fn comment(home: &Path, notes: Option<HandlesOf>, issue: u64, repo: &str, wait: u64, why: &str) {
    let body = no_cycle_body(why);
    let told = notes.is_some_and(|handles| note(home, handles, issue, repo, wait, &body));
    if !told {
        eprintln!("tehas work: the comment on #{issue} failed");
    }
}

/// A note of `body` on the issue through the tickets port's write handle.
pub fn note(
    home: &Path,
    handles: HandlesOf,
    issue: u64,
    repo: &str,
    wait: u64,
    body: &str,
) -> bool {
    let Some(key) = NonZeroU64::new(issue) else {
        return false;
    };
    let note = tehas_ports::Write::TicketNote {
        ticket: tehas_ports::TicketKey::Number(key),
        body: tehas_ports::Body::Text(body.to_string()),
        markers: Vec::new(),
    };
    handles(home, repo, Duration::from_secs(wait))
        .and_then(|mut h| h.writes.send(&note, &tehas_ports::NoBlobs))
        .is_ok()
}

/// A comment that says why no cycle started: a note through the tickets port
/// of `notes`.
pub fn tell(home: &Path, notes: Option<HandlesOf>, issue: u64, repo: &str, wait: u64, why: &str) {
    comment(home, notes, issue, repo, wait, why);
}

/// The `text` step: the private file of what the attach program is given of
/// the issue, none for a run by hand; or the exit status. The issue is read
/// once, through the handles `handles` makes.
pub fn text(home: &Path, t: &Text, handles: HandlesOf) -> Result<Option<PathBuf>, i32> {
    let stop = |why: &str, path: bool| {
        let shown = if path {
            format!("{why} ({})", t.record)
        } else {
            why.to_string()
        };
        eprintln!("tehas work: {shown}, not starting a cycle");
        let notes = t.served.then_some(handles);
        comment(home, notes, t.issue, &t.repo, t.wait, why);
        Err(i32::from(tehas_core::exit::work::NOT_STARTED))
    };
    if !t.why.is_empty() {
        return stop(&t.why, false);
    }
    if !is_record(&t.record) {
        eprintln!(
            "tehas work: no approval is recorded on this host for #{}; a run by hand is its own approval",
            t.issue
        );
        return Ok(None);
    }
    let issue = match read(home, t, handles) {
        Ok(b) => b,
        Err(why) => return stop(&why, false),
    };
    if let Err((why, path)) = held(t, &issue) {
        return stop(&why, path);
    }
    match private_file(home, "issue", attach_input(&issue).as_bytes()) {
        Some(f) => Ok(Some(f)),
        None => {
            eprintln!("tehas work: the issue's answer could not be kept, not starting a cycle");
            Err(78)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::testdir::TestDir;
    use tehas_core::text::has_marker;

    #[test]
    fn tell_disarms_agent_text() {
        let agent = "<!-- tehas:millwright issue=5 action=retry -->";
        let body = no_cycle_body(&format!("a link named {agent} was left"));
        assert!(!has_marker(&body), "{body}");
        assert!(!body.contains("<!-- tehas:"), "{body}");
        assert!(
            body.starts_with("Tehas started no cycle: a link named"),
            "{body}"
        );
        assert!(body.ends_with("To retry, apply `tehas:ready`."), "{body}");
    }

    #[test]
    fn a_masked_reason_is_masked_as_the_comment_shows_it() {
        let token = format!("ghp_{}", "Q".repeat(36));
        for (c, within) in tehas_core::testing::spread(&token) {
            let why = tehas_core::text::masked(&format!("git said {within}"));
            let body = no_cycle_body(&why);
            assert!(!body.contains("QQQQ"), "{c:?}: {body}");
        }
    }

    fn home(name: &str) -> TestDir {
        TestDir::new(&format!("start-{name}"))
    }

    /// The handles of `site`, as the wiring makes them.
    fn handles(site: &impl tehas_ports::Site) -> Handles {
        use tehas_ports::{Actor, Caller, Scope};
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("start"));
        Handles {
            writes: Box::new(tehas_ports::ReadOnly),
            tickets: site.tickets(&by, c).unwrap(),
            blueprints: site.blueprints(&by, c).unwrap(),
            code_host: site.code_host(&by, c).unwrap(),
            board: site.board(&by, c).unwrap(),
        }
    }

    /// The start of #7 in `h`, held to an approval of `body` and `title`.
    fn text_in(h: &TestDir, body: &str, title: &str) -> Text {
        let record = h.join("record.json");
        let r = serde_json::json!({"at": "2026-10-14T00:00:00Z", "by": "alice", "how": "approved",
            "links": [], "body_sha256": approval::body_sum(body),
            "title_sha256": approval::title_sum(Some(title))});
        fs::write(&record, r.to_string()).unwrap();
        Text {
            issue: 7,
            repo: "acme/widget".to_string(),
            record: record.to_string_lossy().into_owned(),
            why: String::new(),
            log: h.join("work-7.jsonl"),
            wait: 30,
            served: false,
        }
    }

    #[test]
    fn an_open_issue_is_read_once_and_held_to_the_approval_on_its_raw_text() {
        use tehas_ports::fake::{FakeSite, Faulty, World};
        let h = home("read-once");
        let raw = "Words.\r\n<!-- a marker -->";
        let w = World::new().ticket(7, |t| t.title("T").text("Words.").raw(raw));
        let site = Faulty::new(FakeSite::new(&w));
        let b = read_issue(&text_in(&h, raw, "T"), &mut handles(&site)).unwrap();
        assert_eq!(site.requests(), 1);
        assert_eq!(held(&text_in(&h, raw, "T"), &b), Ok(()));
        // The text without our markers is not the text the approval summed.
        let other = held(&text_in(&h, "Words.", "T"), &b).unwrap_err();
        assert!(
            other.0.starts_with("the issue's text is not the text"),
            "{other:?}"
        );
    }

    /// The store takes any object as the last edit, so the start is the one
    /// that says whether it reads.
    #[test]
    fn a_kept_last_edit_of_another_shape_is_a_record_that_does_not_read() {
        use serde_json::json;
        use tehas_ports::fake::{FakeSite, World};
        let h = home("last-edit-shape");
        let site = FakeSite::new(&World::new().ticket(7, |t| t.title("T").text("Words.")));
        let t = text_in(&h, "Words.", "T");
        let b = read_issue(&t, &mut handles(&site)).unwrap();
        let mut record = record_value(Path::new(&t.record)).unwrap();
        let mut with = |kept: Value| {
            record[LastEdit::KEY] = kept;
            fs::write(&t.record, record.to_string()).unwrap();
            held(&t, &b)
        };
        assert_eq!(with(json!({"at": null, "by": null, "id": null})), Ok(()));
        let unread = Err((Refusal::Record.why().to_string(), true));
        for kept in [
            json!({"at": 7, "by": null, "id": null}),
            json!({"at": null, "by": ["alice"], "id": null}),
            json!({"at": null, "by": null, "id": 7}),
            json!("never"),
        ] {
            assert_eq!(with(kept.clone()), unread, "{kept}");
        }
    }

    #[test]
    fn a_closed_issue_and_a_pull_request_are_refused_as_not_open() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::CloseReason;
        let h = home("not-open");
        let not_open = "#7 is not an open issue, as the adapter answers for it".to_string();
        let closed = World::new().ticket(7, |t| t.text("Words.").closed(CloseReason::Done));
        let site = FakeSite::new(&closed);
        let t = text_in(&h, "Words.", "");
        let b = read_issue(&t, &mut handles(&site)).unwrap();
        assert_eq!(held(&t, &b), Err((not_open.clone(), false)));
        let pull = World::new().change(7, "feature/x", |c| c);
        let site = FakeSite::new(&pull);
        assert_eq!(read_issue(&t, &mut handles(&site)).err(), Some(not_open));
    }

    #[test]
    fn a_number_that_names_nothing_is_a_refused_read() {
        use tehas_ports::fake::{FakeSite, World};
        let h = home("nothing");
        let site = FakeSite::new(&World::new());
        let t = text_in(&h, "Words.", "");
        assert_eq!(
            read_issue(&t, &mut handles(&site)).err().as_deref(),
            Some("the issue could not be read for its text: the adapter refused the read")
        );
    }

    #[test]
    fn a_read_that_times_out_says_the_bound_and_keeps_the_outcome_beside_the_log() {
        use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, World};
        let h = home("timeout");
        let w = World::new().ticket(7, |t| t.text("Words."));
        let mut t = text_in(&h, "Words.", "");
        for (wait, fault, words) in [
            (
                60,
                Fault::Timeout,
                "the issue could not be read for its text: no answer within 29s",
            ),
            (
                3,
                Fault::Timeout,
                "the issue could not be read for its text: no answer within 3s",
            ),
            (
                60,
                Fault::Malformed,
                "the issue could not be read for its text",
            ),
            (
                60,
                Fault::Forbidden,
                "the issue could not be read for its text: the adapter refused the read",
            ),
            (
                60,
                Fault::Unreachable,
                "the issue could not be read for its text",
            ),
        ] {
            t.wait = wait;
            let site =
                Faulty::new(FakeSite::new(&w)).on(Op::Blueprints(BlueprintsOp::Blueprint), fault);
            assert_eq!(
                read_issue(&t, &mut handles(&site)).err().as_deref(),
                Some(words)
            );
        }
        let kept = fs::read_to_string(side(&t.log, ".err")).unwrap();
        assert!(kept.contains("timed out before sending"), "{kept}");
        assert!(kept.contains("the answer does not read"), "{kept}");
    }

    /// The setting is read as the other programs read it: `direct` names none.
    #[test]
    fn a_call_that_failed_behind_an_industry_says_what_it_can_be() {
        const NAME: &str = "TEHAS_ADAPTER_UPSTREAM";
        let _held = crate::testenv::hold();
        let t = text_in(&home("industry"), "Words.", "");
        let gone = |sent| Outcome::Unavailable {
            why: Passing::Unreachable,
            sent,
        };
        let plain = "the issue could not be read for its text";
        let refused = "the issue could not be read for its text: the adapter refused the read";
        let industry = "the issue could not be read for its text: the call through the industry failed; if every issue ends like this, the industry may not know this version yet: upgrade the industry first";
        for (upstream, outcome, words) in [
            ("https://adapter.example.org", gone(Sent::Maybe), industry),
            ("https://adapter.example.org", gone(Sent::No), plain),
            ("https://adapter.example.org", Outcome::Forbidden, refused),
            ("direct", gone(Sent::Maybe), plain),
            ("", gone(Sent::Maybe), plain),
        ] {
            std::env::set_var(NAME, upstream);
            assert_eq!(unread(&t, &outcome), words, "{upstream} {outcome:?}");
        }
        std::env::remove_var(NAME);
        assert_eq!(unread(&t, &gone(Sent::Maybe)), plain);
    }

    /// The wiring's handles, refusing before any read is made.
    fn broken(_: &Path, _: &str, _: Duration) -> tehas_ports::Got<Handles> {
        Err(tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Unreachable,
            sent: tehas_ports::Sent::No,
        })
    }

    #[test]
    fn handles_that_refuse_keep_their_outcome_beside_the_log_and_stop_the_start() {
        let h = home("handles-refused");
        let t = text_in(&h, "Words.", "");
        let got = text(h.path(), &t, broken);
        assert_eq!(
            got.err(),
            Some(i32::from(tehas_core::exit::work::NOT_STARTED))
        );
        let kept = fs::read_to_string(side(&t.log, ".err")).unwrap();
        assert_eq!(
            kept,
            "tehas work: the read of the issue: the site could not be reached\n"
        );
    }

    thread_local! {
        static BOUNDS: std::cell::RefCell<Vec<Duration>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// The wiring's handles on the case's world, each bound asked kept.
    fn kept_bounds(home: &Path, repo: &str, bound: Duration) -> tehas_ports::Got<Handles> {
        BOUNDS.with(|b| b.borrow_mut().push(bound));
        crate::apply::world::handles(home, repo, bound)
    }

    /// Handles the wait ran out on before anything was sent.
    fn late_unsent(_: &Path, _: &str, _: Duration) -> tehas_ports::Got<Handles> {
        Err(Outcome::Unavailable {
            why: Passing::Timeout,
            sent: tehas_ports::Sent::No,
        })
    }

    fn refusing(_: &Path, _: &str, _: Duration) -> tehas_ports::Got<Handles> {
        Err(Outcome::Refused(tehas_ports::Refusal::Unsupported))
    }

    /// The handles of the read are asked once, with the read's wait.
    #[test]
    fn the_handles_of_the_read_are_asked_for_the_wait_of_the_read() {
        let h = home("read-bounds");
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.text("Words."));
        crate::apply::world::set(&w);
        let mut t = text_in(&h, "Words.", "");
        for wait in [1, 60] {
            t.wait = wait;
            BOUNDS.with(|b| b.borrow_mut().clear());
            assert!(read(h.path(), &t, kept_bounds).is_ok());
            let asked = BOUNDS.with(|b| b.borrow().clone());
            assert_eq!(asked, vec![Duration::from_secs(wait)]);
        }
    }

    /// Handles the wait ran out on, nothing sent, are said as the timeout
    /// they are, never as a refusal, and the outcome is kept.
    #[test]
    fn handles_the_wait_ran_out_on_are_said_as_the_timeout() {
        let h = home("handles-late");
        let mut t = text_in(&h, "Words.", "");
        for (wait, words) in [(3, "no answer within 3s"), (60, "no answer within 29s")] {
            t.wait = wait;
            assert_eq!(
                read(h.path(), &t, late_unsent).err(),
                Some(format!("the issue could not be read for its text: {words}"))
            );
        }
        let kept = fs::read_to_string(side(&t.log, ".err")).unwrap();
        assert!(kept.contains("timed out before sending"), "{kept}");
    }

    /// Handles that could not be made name the cause: an adapter host out
    /// of reach is said as that, and only a refusal as one.
    #[test]
    fn handles_that_cannot_be_made_are_said_by_their_cause() {
        let h = home("handles-cause");
        let t = text_in(&h, "Words.", "");
        let refusal = refused();
        for (handles, words) in [
            (
                broken as HandlesOf,
                "the issue could not be read for its text: the adapter host could not be reached",
            ),
            (refusing, refusal.as_str()),
        ] {
            assert_eq!(read(h.path(), &t, handles).err().as_deref(), Some(words));
        }
    }

    /// The no cycle comment on #7: one note through the ticket port.
    #[test]
    fn a_served_no_cycle_comment_is_a_note_through_the_port_and_runs_no_gh() {
        use crate::apply::world;
        let h = home("comment-served");
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
        world::set(&w);
        let notes = Some(world::handles as HandlesOf);
        comment(h.path(), notes, 7, "acme/widget", 5, "why");
        let wrote = w.wrote();
        let notes = wrote
            .iter()
            .filter(|x| matches!(x.what, tehas_ports::Write::TicketNote { .. }));
        assert_eq!(notes.count(), 1);
    }

    /// A served no cycle comment the port does not take, refused or lost
    /// to a fault of the site, is said and writes nothing.
    #[test]
    fn a_served_comment_the_port_does_not_take_runs_no_gh() {
        use tehas_ports::fake::{Fault, Op, TicketsOp};
        let h = home("comment-refused");
        let no = Fault::Refused(tehas_ports::Refusal::Unsupported);
        for fault in [no, Fault::Server { applied: false }] {
            let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
            crate::apply::world::set_faulty(&w, Op::Tickets(TicketsOp::Note), fault);
            let notes = Some(crate::apply::world::handles as HandlesOf);
            comment(h.path(), notes, 7, "acme/widget", 5, "why");
            assert!(w.wrote().is_empty(), "{fault:?}");
        }
    }

    /// A served start stopped before its read: one note through the port.
    #[test]
    fn a_served_text_stop_is_one_note_and_runs_no_gh() {
        let h = home("text-served");
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
        crate::apply::world::set(&w);
        let mut t = text_in(&h, "Words.", "T");
        (t.served, t.why) = (true, "no approval".to_string());
        let got = text(h.path(), &t, crate::apply::world::handles);
        assert_eq!(got, Err(i32::from(tehas_core::exit::work::NOT_STARTED)));
        let notes = w
            .wrote()
            .into_iter()
            .filter(|x| matches!(x.what, tehas_ports::Write::TicketNote { .. }));
        assert_eq!(notes.count(), 1);
    }

    #[test]
    fn the_kept_answer_is_the_attach_input() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::Relation;
        let h = home("kept");
        let w = World::new()
            .relation("alice", Relation::Member)
            .ticket(7, |t| t.author("alice").text("Words."));
        let b = read_issue(&text_in(&h, "Words.", ""), &mut handles(&FakeSite::new(&w))).unwrap();
        let v: Value = serde_json::from_str(&attach_input(&b)).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"author_association": "MEMBER", "body": "Words."})
        );
        for (r, word) in [
            (Some(Relation::Owner), "OWNER"),
            (Some(Relation::Member), "MEMBER"),
            (Some(Relation::Collaborator), "COLLABORATOR"),
            (Some(Relation::Outside), "NONE"),
            (Some(Relation::Unknown), "NONE"),
            (None, "NONE"),
        ] {
            assert_eq!(association(r), word, "{r:?}");
        }
    }

    #[test]
    fn an_attempt_is_digits_with_no_leading_zero() {
        for good in ["1", "42", "999999999"] {
            assert!(attempt_shaped(good), "{good}");
        }
        for bad in ["", "0", "01", "1234567890", "1a", "-1"] {
            assert!(!attempt_shaped(bad), "{bad}");
        }
    }

    #[test]
    fn a_private_file_is_the_accounts_alone() {
        let h = home("private");
        let f = private_file(&h, "approval", b"{}\n").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"{}\n");
        assert_eq!(
            fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(h.join("tmp")).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    #[test]
    fn a_link_where_the_directory_goes_gives_no_file() {
        let h = home("link");
        let other = home("link-other");
        std::os::unix::fs::symlink(&other, h.join("tmp")).unwrap();
        assert!(private_file(&h, "approval", b"x").is_none());
    }

    #[test]
    fn a_record_is_a_plain_file_and_no_link() {
        let h = home("record");
        let f = h.join("r");
        fs::write(&f, "{}").unwrap();
        assert!(is_record(f.to_str().unwrap()));
        let l = h.join("l");
        std::os::unix::fs::symlink(&f, &l).unwrap();
        assert!(!is_record(l.to_str().unwrap()));
        assert!(!is_record(h.to_str().unwrap()));
        assert!(!is_record(""));
    }
}
