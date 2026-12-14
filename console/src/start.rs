//! `tehas start <issue>`: approve an issue for a start from the host (#1967).
//! console/src/usage/start.txt is the text a person reads.
//!
//!   tehas start <issue> [--json]
//!   tehas start <issue> --clear [--json]
//!
//! The approval is a row of the state store of its own kind, `host`, given by
//! no GitHub account. It binds the title and the text GitHub answers now. The
//! next poll starts the issue under the rules every start passes, and nothing
//! starts here. `--clear` takes back an approval no cycle has used.
//!
//! The issue is read on the tickets port with the handle the command's
//! opener hands it: the opener answers a handle or the reason it had none,
//! the command runs no gh of its own, and where no site serves the port it
//! says the opener's reason and records nothing instead of asking GitHub
//! some other way.
//!
//! The clock is the host's. A debug build takes `TEHAS_STORE_TEST_NOW` when it
//! is set, the store's own test clock; a release build never reads it.
//!
//! Exit: 0 approved, withdrawn, or nothing to withdraw; 1 GitHub did not
//! answer, no site served the read, or the store refused or could not be
//! read; 3 GitHub has no open issue of that number; 64 a bad argument, or a
//! test clock that is not a Unix time, which writes nothing.

use crate::store;
use serde_json::{json, Value};
use std::env;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tehas_core::approval::{body_sum, title_sum};
use tehas_core::verb::Verb;
use tehas_core::{exit, time};
use tehas_ports::{Depth, Item, Outcome, TicketState, Tickets, Unread};

const USAGE: &str = "usage: tehas start <issue> [--clear] [--json]";

/// The bound of one call of the issue read, the poll's model: a read is a
/// few calls, each held to twenty seconds. The `timeout 20 gh` run this
/// read replaced gave its one call the same bound. The laws of the opener
/// name this bound; the read's own law holds its value at twenty seconds.
pub(crate) const READ_BOUND: Duration = Duration::from_secs(20);

/// The account and the how of the row: no GitHub login gave it.
const HOST: &str = "host";

#[derive(Debug, PartialEq, Eq)]
pub struct Asked {
    issue: u64,
    clear: bool,
    json: bool,
}

/// A positive number of at most ten digits, with no leading zero.
fn is_issue(word: &str) -> bool {
    let b = word.as_bytes();
    (1..=10).contains(&b.len()) && (b'1'..=b'9').contains(&b[0]) && b.iter().all(u8::is_ascii_digit)
}

fn bad(why: &str) -> u8 {
    eprintln!("tehas start: {why}");
    eprintln!("{USAGE}");
    64
}

/// The arguments, or 64 with the usage.
pub fn words(given: &[String]) -> Result<Asked, u8> {
    let (mut issue, mut clear, mut json) = (None, false, false);
    for w in given {
        match w.as_str() {
            "--clear" if !clear => clear = true,
            "--json" if !json => json = true,
            w if w.starts_with('-') => return Err(bad(&format!("unknown argument: {w}"))),
            w if issue.is_some() => return Err(bad(&format!("one issue number at most: {w}"))),
            w if is_issue(w) => issue = w.parse().ok(),
            w => return Err(bad(&format!("not an issue number: {w}"))),
        }
    }
    let Some(issue) = issue else {
        return Err(bad("it needs an issue number"));
    };
    Ok(Asked { issue, clear, json })
}

/// The host's clock. A debug build -- the tests' -- takes the store's test
/// clock when it is set, read as the store reads it; a release build never
/// reads the variable. A value that is not a Unix time is the line that says
/// so, and the command stops with 64 rather than fall back to the real clock.
fn now() -> Result<i64, String> {
    #[cfg(debug_assertions)]
    let given = env::var_os(::store::TEST_NOW);
    #[cfg(not(debug_assertions))]
    let given: Option<std::ffi::OsString> = None;
    clock(given.as_deref())
}

/// The time `given` names, or the host's when it names none.
fn clock(given: Option<&std::ffi::OsStr>) -> Result<i64, String> {
    #[cfg(debug_assertions)]
    if let Some(t) = ::store::test_clock(given)? {
        return Ok(t);
    }
    #[cfg(not(debug_assertions))]
    let _ = given;
    Ok(time::now())
}

fn home() -> Option<PathBuf> {
    let from = |name: &str| match env::var_os(name) {
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => None,
    };
    from("TEHAS_HOME").or_else(|| from("HOME"))
}

/// The depth of the approval's read. The port answers `raw` whole at every
/// depth and the row's sums are taken from it, so the depth that asks no
/// history window gives the same base the approval binds: the read wants a
/// title and the text, and the approval reads no note and no event.
fn whole_read() -> Depth {
    Depth::Cut { notes: 0 }
}

/// The issue as the tickets port answers it: the sums of the text and title
/// to bind, or the status and the line that say why it is not one this may
/// approve: no for a number the site says is no ticket, not open, or a
/// change, failed for a read that did not answer or could not be read.
fn issue_of(
    tickets: &mut dyn Tickets,
    repo: &str,
    n: u64,
) -> Result<(String, Option<String>), (u8, String)> {
    let Some(number) = NonZeroU64::new(n) else {
        return Err(not_read(repo, n, &Outcome::NotFound));
    };
    let key = match tickets.what_is(number) {
        Ok(Item::Ticket(key)) => key,
        Ok(Item::Change(_)) => {
            return Err((
                exit::NO,
                format!("#{n} is a pull request, not an issue the factory works on"),
            ));
        }
        Err(why) => return Err(not_read(repo, n, &why)),
    };
    let issue = match tickets.ticket(&key, whole_read(), None) {
        Ok(issue) => issue,
        Err(why) => return Err(not_read(repo, n, &why)),
    };
    if issue.digest.state != TicketState::Open {
        return Err((
            exit::NO,
            format!("#{n} is closed, and a closed issue is never started"),
        ));
    }
    // The text as the site holds it, our markers in it: the sum a start is
    // held to is of that text. A site that gives no raw text gives none to
    // sum, and the reader's text is no substitute: at this depth it is cut
    // to 200 characters, so the answer does not read.
    let Some(body) = issue.raw.as_deref() else {
        return Err(not_read(repo, n, &Outcome::Unread(Unread::Malformed)));
    };
    Ok((body_sum(body), title_sum(Some(issue.digest.title.as_str()))))
}

/// Why the issue could not be read, from the port's outcome: its status and
/// a line in our words, never the site's (Decided 69). A read changes
/// nothing, so its words say no more than the caller can know: only a read
/// known not to have gone out is said as not sent, a timeout whose call
/// may have gone out says only that it timed out, and every other failure
/// keeps the plain site words. The shared adapter classifies a call that
/// failed after it went out as maybe-sent, which is true of a write and
/// more than this read can say; the choosing happens here, at the read.
fn not_read(repo: &str, n: u64, why: &Outcome) -> (u8, String) {
    match why {
        Outcome::NotFound => (exit::NO, format!("{repo} has no issue #{n}")),
        Outcome::Unavailable { why, sent } => {
            let said = if *why == tehas_ports::Passing::Timeout && *sent == tehas_ports::Sent::Maybe
            {
                "timed out".to_string()
            } else {
                Outcome::Unavailable {
                    why: *why,
                    sent: tehas_ports::Sent::No,
                }
                .line()
                .to_string()
            };
            (
                exit::FAILED,
                format!("GitHub did not answer for #{n}: {said}"),
            )
        }
        why => (
            exit::FAILED,
            format!("GitHub did not answer for #{n}: {}", why.line()),
        ),
    }
}

/// The handle of the issue read, and the repository it reads, or the status
/// and the line that say why there is none: the opener answers a handle or
/// the reason it had none, and the line names the repository and the reason
/// as the opener said them. Nothing falls back to a gh run here: a start
/// either asks the site or refuses.
fn read_site(
    repo: Option<String>,
    open: impl FnOnce(&str, Duration) -> Result<Box<dyn Tickets>, String>,
) -> Result<(String, Box<dyn Tickets>), (u8, String)> {
    let Some(repo) = repo else {
        return Err((
            exit::FAILED,
            "TEHAS_REPO names no repository to read an issue from".to_string(),
        ));
    };
    match open(&repo, READ_BOUND) {
        Ok(tickets) => Ok((repo, tickets)),
        Err(why) => Err((exit::FAILED, format!("{repo}: {why}"))),
    }
}

/// An approval row of the store, as this command answers it.
fn shown(a: &Value) -> Value {
    json!({
        "at": a.get("at").and_then(Value::as_i64).map(time::iso),
        "by": a.get("by"),
        "how": a.get("how"),
        "bodySha256": a.get("body_sha256"),
        "titleSha256": a.get("title_sha256"),
    })
}

/// The host's approval of issue `n` at `at` as the store records it, with
/// the sums of the text and title as the site holds them.
fn record_of(n: u64, at: &str, body_sha: String, title_sha: Option<String>) -> Verb {
    Verb::ApprovalRecord {
        issue: n,
        at: at.to_string(),
        by: HOST.into(),
        how: HOST.into(),
        body_sha,
        title_sha,
        raw_form: true,
    }
}

fn approve(here: &Path, tickets: &mut dyn Tickets, repo: &str, a: &Asked) -> u8 {
    let n = a.issue;
    let at = match now() {
        Ok(t) => t.to_string(),
        Err(why) => {
            eprintln!("tehas start: {why}; nothing was recorded");
            return 64;
        }
    };
    let (body_sha, title_sha) = match issue_of(tickets, repo, n) {
        Ok(sums) => sums,
        Err((rc, why)) => {
            eprintln!("tehas start: {why}; nothing was recorded");
            return rc;
        }
    };
    let record = record_of(n, &at, body_sha, title_sha);
    match store::call(here, &record) {
        Ok(v) => {
            let approval = shown(&v["approval"]);
            if a.json {
                tehas_core::outln!(
                    "{}",
                    json!({"api": 1, "issue": n, "approval": approval, "cleared": false})
                );
            } else {
                tehas_core::outln!(
                    "approved #{n} from the host at {}: the next poll starts it when there is room and nothing holds it",
                    approval["at"].as_str().unwrap_or("?")
                );
            }
            0
        }
        Err(refused) => {
            eprintln!("tehas start: the store said: {}", refused.line);
            1
        }
    }
}

fn clear(here: &Path, a: &Asked) -> u8 {
    let n = a.issue;
    let waiting = match store::call(here, &Verb::ApprovalCurrent { issue: n }) {
        Ok(v) => v["approval"].clone(),
        Err(refused) => {
            eprintln!("tehas start: the store said: {}", refused.line);
            return 1;
        }
    };
    let ours = waiting["how"] == HOST;
    if ours {
        let at = waiting["at"].as_i64().unwrap_or(0).to_string();
        if let Err(refused) = store::call(
            here,
            &Verb::ApprovalUndo {
                issue: n,
                at,
                keep_mark: false,
            },
        ) {
            eprintln!("tehas start: the store said: {}", refused.line);
            return 1;
        }
    }
    let approval = if ours { shown(&waiting) } else { Value::Null };
    if a.json {
        tehas_core::outln!(
            "{}",
            json!({"api": 1, "issue": n, "approval": approval, "cleared": ours})
        );
    } else if ours {
        tehas_core::outln!(
            "withdrew the host's approval of #{n} of {}",
            approval["at"].as_str().unwrap_or("?")
        );
    } else {
        tehas_core::outln!("#{n} has no approval from the host waiting: nothing to withdraw");
    }
    0
}

pub fn main(
    given: &[String],
    open: impl FnOnce(&str, Duration) -> Result<Box<dyn Tickets>, String>,
) -> u8 {
    let asked = match words(given) {
        Ok(a) => a,
        Err(rc) => return rc,
    };
    let Some(here) = home() else {
        eprintln!("tehas start: neither TEHAS_HOME nor HOME is set");
        return 64;
    };
    if !store::ready(&here) {
        eprintln!(
            "tehas start: no state store in {}: run install.sh",
            here.display()
        );
        return 1;
    }
    if asked.clear {
        return clear(&here, &asked);
    }
    let (repo, mut tickets) = match read_site(tehas_ops::forge::repo(), open) {
        Ok(site) => site,
        Err((rc, why)) => {
            eprintln!("tehas start: {why}; nothing was recorded");
            return rc;
        }
    };
    approve(&here, tickets.as_mut(), &repo, &asked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tehas_core::home::{Home, State};
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{Actor, Caller, CloseReason, Passing, Realm, Scope, Sent, Unread};

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    const REPO: &str = "acme/widget";

    /// The store's answer to recording an approval: one line of the shape
    /// the store call reads, with the row it makes among its fields.
    const RECORDED: &str = r#"{"api":1,"ok":true,"verb":"approval-record","approval":{"at":1765000000,"by":"host","how":"host"}}"#;

    fn asked(json: bool) -> Asked {
        Asked {
            issue: 12,
            clear: false,
            json,
        }
    }

    /// A test's home: the store program where install.sh puts it and a
    /// database file, the two the command reads as a store that is ready.
    fn host(name: &str) -> TestDir {
        let dir = TestDir::new(&format!("start-{name}"));
        fs::create_dir_all(dir.join("libexec")).unwrap();
        fs::create_dir_all(Home::new(dir.path()).state_dir()).unwrap();
        tehas_core::testing::write_exe(store::program(dir.path()), "#!/bin/sh\nexit 1\n").unwrap();
        fs::write(Home::new(dir.path()).state(State::StoreDb), "").unwrap();
        dir
    }

    /// The store of `home` answers each call that begins with `args` with
    /// `rc` and `line` (store/src/call.rs).
    fn store_says(home: &Path, args: &str, rc: u8, line: &str) {
        let file = home.join("answers");
        let mut said = fs::read_to_string(&file).unwrap_or_default();
        said.push_str(&format!("{args}|{rc}|{line}\n"));
        fs::write(&file, said).unwrap();
        store::testing::plant(home, &file);
    }

    /// The factory's handle of the ports' fake, as the wiring hands one to
    /// the command: the same reason an opener gives when its site serves no
    /// tickets port, the site's own line beside the fixed sentence.
    fn tickets_of(site: &dyn tehas_ports::Site) -> Result<Box<dyn Tickets>, String> {
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .map(|h| h as Box<dyn Tickets>)
            .map_err(|outcome| {
                format!("no site serves the tickets port: {}", outcome.line())
            })
    }

    /// The fake's read handle with the site's raw text taken away: a site
    /// that answers none, which the approval must refuse instead of
    /// binding a reader's text. The approval read asks the kind and the
    /// ticket; nothing else is asked of it, and nothing else answers.
    struct NoRaw(Box<dyn Tickets>);

    impl Tickets for NoRaw {
        fn ticket(
            &mut self,
            key: &tehas_ports::TicketKey,
            depth: Depth,
            history: Option<tehas_ports::Window>,
        ) -> tehas_ports::Got<tehas_ports::Ticket> {
            self.0.ticket(key, depth, history).map(|mut t| {
                t.raw = None;
                t
            })
        }
        fn what_is(&mut self, number: std::num::NonZeroU64) -> tehas_ports::Got<Item> {
            self.0.what_is(number)
        }
        fn what_are(
            &mut self,
            _numbers: &[std::num::NonZeroU64],
        ) -> Vec<(std::num::NonZeroU64, tehas_ports::Got<Item>)> {
            panic!("the approval read asks the kind of one number")
        }
        fn list(
            &mut self,
            _filter: &tehas_ports::Filter,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketDigest>> {
            panic!("the approval read lists nothing")
        }
        fn recent(
            &mut self,
            _filter: &tehas_ports::Filter,
            _first: std::num::NonZeroU32,
        ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
            panic!("the approval read takes no recent page")
        }
        fn recently_closed(
            &mut self,
            _first: std::num::NonZeroU32,
        ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::ClosedTicket>> {
            panic!("the approval read takes no closed page")
        }
        fn count(&mut self, _filter: &tehas_ports::Filter) -> tehas_ports::Got<u64> {
            panic!("the approval read counts nothing")
        }
        fn several(
            &mut self,
            _keys: &[tehas_ports::TicketKey],
        ) -> Vec<(
            tehas_ports::TicketKey,
            tehas_ports::Got<tehas_ports::TicketDigest>,
        )> {
            panic!("the approval read asks one ticket")
        }
        fn several_with_closers(
            &mut self,
            _keys: &[tehas_ports::TicketKey],
        ) -> Vec<(
            tehas_ports::TicketKey,
            tehas_ports::Got<tehas_ports::WithCloser>,
        )> {
            panic!("the approval read asks one ticket")
        }
        fn history(
            &mut self,
            _key: &tehas_ports::TicketKey,
            _window: tehas_ports::Window,
            _only: Option<&[tehas_ports::HappenedKind]>,
        ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketEvent>> {
            panic!("the approval read reads no history")
        }
        fn notes(
            &mut self,
            _key: &tehas_ports::TicketKey,
            _window: tehas_ports::Window,
        ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::Comment>> {
            panic!("the approval read reads no notes")
        }
        fn note_edits(
            &mut self,
            _id: &tehas_ports::CommentId,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Edit>> {
            panic!("the approval read reads no note edits")
        }
        fn blockers(
            &mut self,
            _key: &tehas_ports::TicketKey,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Blocker>> {
            panic!("the approval read asks no blockers")
        }
        fn parts(
            &mut self,
            _key: &tehas_ports::TicketKey,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Part>> {
            panic!("the approval read asks no parts")
        }
        fn closed_since(
            &mut self,
            _filter: &tehas_ports::Filter,
            _since: tehas_ports::At,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::ClosedTicket>> {
            panic!("the approval read lists no closes")
        }
        fn search(
            &mut self,
            _words: &str,
            _within: tehas_ports::Within,
            _open: Option<bool>,
            _first: std::num::NonZeroU32,
        ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
            panic!("the approval read searches nothing")
        }
        fn filed_by(
            &mut self,
            _by: &tehas_ports::AccountId,
            _since: tehas_ports::At,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Filed>> {
            panic!("the approval read asks no filings")
        }
        fn find_marked(
            &mut self,
            _mark: &tehas_ports::Mark,
            _kind: &tehas_ports::MarkerKind,
            _key: &tehas_ports::MarkerKey,
            _open: Option<bool>,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketKey>> {
            panic!("the approval read finds no marker")
        }
        fn kinds(&mut self) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Kind>> {
            panic!("the approval read asks no types")
        }
        fn marks(
            &mut self,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::MarkHeld>> {
            panic!("the approval read asks no marks")
        }
        fn targets(
            &mut self,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Target>> {
            panic!("the approval read asks no targets")
        }
        fn members(
            &mut self,
            _target: &tehas_ports::TargetId,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketDigest>> {
            panic!("the approval read asks no target")
        }
        fn changed(
            &mut self,
            _since: Option<&tehas_ports::ChangeToken>,
        ) -> tehas_ports::Got<(bool, tehas_ports::ChangeToken)> {
            panic!("the approval read does not ask what changed")
        }
        fn delta(
            &mut self,
            _from: Option<&tehas_ports::Cursor>,
            _bound: tehas_ports::Bound,
        ) -> tehas_ports::Got<tehas_ports::TicketDelta> {
            panic!("the approval read takes no delta")
        }
        fn new_ticket_link(&self, _title: &str, _text: &str) -> tehas_ports::WebLink {
            panic!("the approval writes no ticket")
        }
    }

    impl tehas_ports::Reports for NoRaw {
        fn take_reports(&mut self) -> Vec<tehas_ports::Report> {
            panic!("the approval read reports nothing")
        }
    }

    impl tehas_ports::Cites for NoRaw {
        fn cite(&self, _what: &tehas_ports::Cite) -> String {
            panic!("the approval writes no body")
        }
        fn link(&self, _what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
            panic!("the approval writes no body")
        }
    }

    /// The site gives no raw text: the sum a start is held to is of the
    /// text as the site holds it, and a reader's text is no base for it,
    /// so the read refuses as unread instead of binding a sum of a cut.
    #[test]
    fn a_site_that_gives_no_raw_text_is_unread_not_a_cut_sum() {
        let long = (0..60)
            .map(|i| format!("line {i} of the text"))
            .collect::<Vec<String>>()
            .join("\n");
        let world = World::new().ticket(12, |t| t.title("A title").text(&long));
        let mut tickets =
            NoRaw(opener(&world)(REPO, READ_BOUND).expect("the site serves the port"));
        let (rc, line) = issue_of(&mut tickets, REPO, 12).unwrap_err();
        assert_eq!(rc, exit::FAILED);
        assert_eq!(
            line,
            "GitHub did not answer for #12: the answer does not read"
        );
    }

    /// An opener over the ports' fake.
    fn opener(world: &World) -> impl Fn(&str, Duration) -> Result<Box<dyn Tickets>, String> {
        let site = FakeSite::new(world);
        move |_repo, _bound| tickets_of(&site)
    }

    /// The same, with one read of the site answered by `fault`.
    fn faulty(
        world: &World,
        op: TicketsOp,
        fault: Fault,
    ) -> impl Fn(&str, Duration) -> Result<Box<dyn Tickets>, String> {
        let site = Faulty::new(FakeSite::new(world)).on(Op::Tickets(op), fault);
        move |_repo, _bound| tickets_of(&site)
    }

    #[test]
    fn the_words_are_one_issue_and_two_switches() {
        assert_eq!(
            words(&w(&["12"])),
            Ok(Asked {
                issue: 12,
                clear: false,
                json: false
            })
        );
        assert_eq!(
            words(&w(&["--json", "12", "--clear"])),
            Ok(Asked {
                issue: 12,
                clear: true,
                json: true
            })
        );
        for bad in [
            &[][..],
            &["0"],
            &["012"],
            &["x"],
            &["12", "13"],
            &["12", "--clear", "--clear"],
            &["12", "--now"],
        ] {
            assert_eq!(words(&w(bad)), Err(64), "{bad:?}");
        }
    }

    /// The approval is of the REST answer's text as the site holds it, and
    /// says so.
    #[test]
    fn the_host_s_approval_records_the_form_of_its_sum() {
        let Verb::ApprovalRecord { raw_form, .. } = record_of(12, "1700000000", "s".into(), None)
        else {
            panic!("an approval record");
        };
        assert!(raw_form);
    }

    /// The answers a start of the site is not given, said in our words:
    /// the port's outcome decides the status and the line, and the site's
    /// own text never reaches the caller (Decided 69).
    #[test]
    fn an_issue_not_read_is_said_in_our_words() {
        assert_eq!(
            not_read("acme/widget", 12, &Outcome::NotFound),
            (exit::NO, "acme/widget has no issue #12".to_string())
        );
        let (rc, line) = not_read(
            "acme/widget",
            12,
            &Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::No,
            },
        );
        assert_eq!(rc, exit::FAILED);
        assert_eq!(line, "GitHub did not answer for #12: the site failed");
        let (rc, line) = not_read(
            "acme/widget",
            12,
            &Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
        );
        assert_eq!(rc, exit::FAILED);
        assert_eq!(
            line,
            "GitHub did not answer for #12: the site could not be reached"
        );
        for why in [
            Outcome::Unread(Unread::Malformed),
            Outcome::SignedOut,
            Outcome::Forbidden,
        ] {
            let (rc, line) = not_read("acme/widget", 12, &why);
            assert_eq!(rc, exit::FAILED, "{why:?}");
            assert!(
                line.starts_with("GitHub did not answer for #12: "),
                "{line}"
            );
        }
    }

    /// The two words of a read that ran out of time, pinned whole: a call
    /// that may have gone out says only that it timed out, never that it
    /// was or was not sent, for what a send could do of a read it cannot
    /// undo and this read does not depend on; only a call known not to
    /// have gone out is said as not sent, in the words before sending.
    /// Both lines stand pinned here and in test/start_test.sh.
    #[test]
    fn a_timeout_says_only_that_it_timed_out_unless_not_sending_is_known() {
        let (rc, line) = not_read(
            "acme/widget",
            12,
            &Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            },
        );
        assert_eq!(rc, exit::FAILED);
        assert_eq!(line, "GitHub did not answer for #12: timed out");
        let (rc, line) = not_read(
            "acme/widget",
            12,
            &Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::No,
            },
        );
        assert_eq!(rc, exit::FAILED);
        assert_eq!(
            line,
            "GitHub did not answer for #12: timed out before sending"
        );
    }

    /// The site serves the port: an open issue is approved, and the row
    /// binds the sums of its text and title as the site holds them.
    #[test]
    fn an_open_issue_on_the_port_is_approved_and_its_sums_are_recorded() {
        let world = World::new().ticket(12, |t| t.title("A title").text("Why."));
        let h = host("approved");
        store_says(h.path(), "approval-record", 0, RECORDED);
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        let rc = approve(&h, tickets.as_mut(), REPO, &asked(false));
        assert_eq!(rc, 0);
        let calls = store::testing::calls(h.path());
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(
            calls[0].starts_with("approval-record 12 --at "),
            "{}",
            calls[0]
        );
        assert!(
            calls[0].contains(&format!("--body-sha {}", body_sum("Why."))),
            "{}",
            calls[0]
        );
        assert!(
            calls[0].contains(&format!(
                "--title-sha {}",
                title_sum(Some("A title")).unwrap()
            )),
            "{}",
            calls[0]
        );
    }

    /// The approval binds the text as the site holds it: the whole text
    /// with our markers in it, what a later start reads back, not the
    /// reader's text with them stripped.
    #[test]
    fn the_approval_binds_the_text_as_the_site_holds_it() {
        let held = "Why.\n\n<!-- a marker -->";
        let world = World::new().ticket(12, |t| t.title("A title").text("Why.").raw(held));
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        let (body, title) = issue_of(tickets.as_mut(), REPO, 12).unwrap();
        assert_eq!(body, body_sum(held));
        assert_eq!(title, title_sum(Some("A title")));
    }

    /// The read hands its opener the bound of one call, twenty seconds:
    /// the poll's model, a read being a few calls each held to the bound.
    #[test]
    fn the_opener_is_handed_the_twenty_second_bound() {
        let seen = std::cell::Cell::new(Duration::from_secs(0));
        let (rc, line) = read_site(Some(REPO.to_string()), |_repo, bound| {
            seen.set(bound);
            Err("no site serves the tickets port".to_string())
        })
        .err()
        .expect("no opener answers a handle");
        assert_eq!(rc, exit::FAILED);
        assert!(line.contains("no site serves the tickets port"), "{line}");
        assert_eq!(
            seen.get(),
            Duration::from_secs(20),
            "the bound of one call of the read"
        );
    }

    /// The approval's read asks no history window: it binds the sums of the
    /// raw text, which the port answers whole at every depth.
    #[test]
    fn the_approval_read_asks_no_history_window() {
        assert_eq!(whole_read(), Depth::Cut { notes: 0 });
    }

    /// The base the row binds is the raw text whole, past any cut a depth
    /// gives the reader's text: a text longer than the cut answers its own
    /// sum, not the sum of its first two hundred characters.
    #[test]
    fn the_row_base_is_the_raw_whole_past_any_depth_cut() {
        let long = (0..60)
            .map(|i| format!("line {i} of the text"))
            .collect::<Vec<String>>()
            .join("\n");
        let world = World::new().ticket(12, |t| t.title("A title").text("Words.").raw(&long));
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        let (body, _) = issue_of(tickets.as_mut(), REPO, 12).unwrap();
        assert_eq!(body, body_sum(&long));
    }

    /// The site has no ticket of that number: not read, with the reason.
    #[test]
    fn an_issue_the_site_has_no_ticket_for_is_no_issue_of_ours() {
        let world = World::new();
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        assert_eq!(
            issue_of(tickets.as_mut(), REPO, 12),
            Err((exit::NO, format!("{REPO} has no issue #12")))
        );
    }

    /// A closed issue starts nothing, in the words it always said.
    #[test]
    fn a_closed_issue_starts_nothing() {
        let world = World::new().ticket(12, |t| {
            t.title("A title").text("Why.").closed(CloseReason::Done)
        });
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        assert_eq!(
            issue_of(tickets.as_mut(), REPO, 12),
            Err((
                exit::NO,
                "#12 is closed, and a closed issue is never started".to_string()
            ))
        );
    }

    /// A number naming a change is no issue the factory works on, said as
    /// the read of the site said it.
    #[test]
    fn a_number_that_names_a_change_is_no_issue_the_factory_works_on() {
        let world = World::new().change(12, "main", |c| c);
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        assert_eq!(
            issue_of(tickets.as_mut(), REPO, 12),
            Err((
                exit::NO,
                "#12 is a pull request, not an issue the factory works on".to_string()
            ))
        );
    }

    /// A port error says the read did not answer, in our words, with the
    /// status a start gives up on. A read changes nothing, so a failure of
    /// it says no more than the caller can know: the words are the plain
    /// "the site failed", with no may-have-been-sent, whatever the site's
    /// own reading of a failed answer. The full 502 line the command truly
    /// prints stands pinned by test/start_test.sh.
    #[test]
    fn a_site_that_fails_the_read_is_said_as_no_answer() {
        let world = World::new().ticket(12, |t| t.title("A title").text("Why."));
        let mut tickets =
            faulty(&world, TicketsOp::WhatIs, Fault::Server { applied: true })(REPO, READ_BOUND)
                .expect("the site serves the port");
        let (rc, line) = issue_of(tickets.as_mut(), REPO, 12).unwrap_err();
        assert_eq!(rc, exit::FAILED);
        assert_eq!(
            line, "GitHub did not answer for #12: the site failed",
            "the read's failure is not sent: the plain site failure"
        );

        let mut tickets = faulty(&world, TicketsOp::Ticket, Fault::Malformed)(REPO, READ_BOUND)
            .expect("the site serves the port");
        let (rc, line) = issue_of(tickets.as_mut(), REPO, 12).unwrap_err();
        assert_eq!(rc, exit::FAILED);
        assert_eq!(
            line,
            "GitHub did not answer for #12: the answer does not read"
        );
    }

    /// An issue that was not read records nothing: the store is asked no
    /// row of any kind.
    #[test]
    fn nothing_is_recorded_when_the_issue_is_not_read() {
        let world = World::new();
        let h = host("not-read");
        store_says(h.path(), "approval-record", 0, RECORDED);
        let mut tickets = opener(&world)(REPO, READ_BOUND).expect("the site serves the port");
        assert_eq!(approve(&h, tickets.as_mut(), REPO, &asked(false)), exit::NO);
        assert!(store::testing::calls(h.path()).is_empty());
    }

    /// A site that serves no tickets port stops the start by name: the
    /// command says what has no site, keeps the site's own line beside the
    /// sentence it says, and keeps its hands off everything.
    #[test]
    fn no_site_serving_the_tickets_port_refuses_by_name() {
        let world = World::new().ticket(12, |t| t.title("A title").text("Why."));
        let site = FakeSite::realm(&world, Realm::CodeHost);
        let open = |_repo: &str, _bound| tickets_of(&site);
        let (rc, line) = read_site(Some(REPO.to_string()), open)
            .err()
            .expect("a site with no tickets port answers no handle");
        assert_eq!(rc, exit::FAILED);
        assert!(line.contains("no site serves the tickets port"), "{line}");
        assert!(
            line.contains("refused: not supported here"),
            "the site's own line stands beside the sentence: {line}"
        );
    }

    /// No repository named is refused before the site is asked at all.
    #[test]
    fn no_repository_named_refuses_before_the_site_is_asked() {
        let asked_site = std::cell::Cell::new(false);
        let (rc, line) = read_site(None, |_repo, _bound| {
            asked_site.set(true);
            Err("the opener was asked without a repository".to_string())
        })
        .err()
        .expect("no repository named answers no handle");
        assert_eq!(rc, exit::FAILED);
        assert!(line.contains("no repository"), "{line}");
        assert!(!asked_site.get(), "the site was asked without a repository");
    }

    /// The whole command on the ports' fake, with the first gh on the PATH
    /// one that records every run and fails: it is never run. The child
    /// carries the PATH, the repository and the log name in its own
    /// environment, as the wiring's child tests do.
    #[test]
    fn an_issue_read_through_the_port_runs_no_gh() {
        let dir = TestDir::new("start-no-gh");
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let log = dir.join("gh-ran");
        let stub = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 9\n",
            log.display()
        );
        let gh = bin.join("gh");
        fs::write(&gh, stub).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "start::tests::the_child_reads_the_issue_with_no_gh_on_the_path",
            ])
            .env("TEHAS_START_NO_GH_CHILD", "1")
            .env("TEHAS_REPO", REPO)
            .env("TEHAS_START_GH_LOG", &log)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    bin.display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env_remove("TEHAS_HOME")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && out.contains("1 passed"),
            "the child did not pass: {out}{}",
            String::from_utf8_lossy(&ran.stderr)
        );
        assert!(
            !log.exists(),
            "gh was run: {}",
            fs::read_to_string(&log).unwrap_or_default()
        );
    }

    #[test]
    fn the_child_reads_the_issue_with_no_gh_on_the_path() {
        // Only the parent above runs it with the marker; alone it is nothing.
        if std::env::var("TEHAS_START_NO_GH_CHILD").is_err() {
            return;
        }
        assert!(
            std::env::var_os("TEHAS_REPO").is_some_and(|r| r == REPO),
            "the parent must name the repository"
        );
        let log = std::env::var("TEHAS_START_GH_LOG").expect("the parent names the gh log");
        let world = World::new().ticket(12, |t| t.title("A title").text("Why."));
        let h = host("no-gh-child");
        std::env::set_var("TEHAS_HOME", h.path());
        store_says(h.path(), "approval-record", 0, RECORDED);
        let rc = main(&w(&["12"]), opener(&world));
        assert_eq!(rc, 0, "the start did not approve through the port");
        assert!(
            !std::path::Path::new(&log).exists(),
            "gh was run: {}",
            fs::read_to_string(&log).unwrap_or_default()
        );
    }

    /// A test clock that is not a Unix time is a line to say, never a panic,
    /// and with none set the clock is the host's. A release build reads none.
    #[cfg(debug_assertions)]
    #[test]
    fn a_bad_test_clock_is_a_line_and_not_a_panic() {
        use std::ffi::OsStr;
        assert_eq!(clock(Some(OsStr::new("1793404800"))), Ok(1_793_404_800));
        assert!(clock(None).is_ok_and(|t| t > 1_793_404_800));
        let why = clock(Some(OsStr::new("soon"))).unwrap_err();
        assert!(why.contains("TEHAS_STORE_TEST_NOW"), "{why}");
    }
}
