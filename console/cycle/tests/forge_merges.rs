//! A merge a container asks through forge.sock, with the factory's journal
//! around it: a real supervisor, an adapter host over the ports' fake, and
//! the real store behind a script that fails, or hangs, where a test says.

mod common;

use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::World;
use serde::Deserialize;
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::journal::{settle, Found, Handles};
use tehas_core::testdir::TestDir;
use tehas_cycle::forge::{self, Supervisor};
use tehas_cycle::merges::{journal, By};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_forge_supervise::merges::Kept;
use tehas_forge_supervise::rules::Rules;
use tehas_forge_supervise::start::SOCKET;
use tehas_forge_supervise::wire::{self, Ask, Cause, Reply};
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, World as Site};
use tehas_ports::{self as p, At, Outcome, Passing, Secret, Sent, Site as _, Token, Write};

const REPO: &str = "acme/widget";

/// The store of the home: each verb is written down, then the word of a file
/// named after the verb says what becomes of it.
const STORE: &str = r#"#!/bin/sh
echo "$1" >>"$TEHAS_HOME/asked"
case "$(cat "$TEHAS_HOME/does.$1" 2>/dev/null)" in
  fails) echo "store: unusable: no" >&2; exit 78 ;;
  hangs) exec sleep 60 ;;
  keeps-and-hangs) "$0.real" "$@" >/dev/null; exec sleep 60 ;;
esac
exec "$0.real" "$@"
"#;

struct Lends;

fn token(secret: &str) -> Token {
    let until = At::new(tehas_core::time::now() + 900);
    Token::new(Secret::new(secret.to_string()), until)
}

impl Lender for Lends {
    fn token(&self, _from: Source) -> Option<Token> {
        Some(token("lent"))
    }

    fn person(&self) -> Option<p::PersonToken> {
        Some(p::PersonToken::new(token("pats"), p::AccountId::new("pat")))
    }
}

/// The site with change 9 open, and pat, who may merge it.
fn site() -> Site {
    Site::new()
        .named(REPO)
        .with_account("pat", p::AccountKind::Person, p::Standing::Write)
        .person("pat", "pat")
        .change(9, "work", |c| c.title("work"))
}

fn cycle() -> By {
    By::Cycle {
        issue: 7,
        attempt: 2,
    }
}

fn person() -> By {
    By::Person("pat".to_string())
}

/// A host's home with the store above, and nothing served.
fn home(name: &str) -> World {
    let w = World::new(name);
    let store = w.home.join("libexec/store");
    std::fs::rename(&store, w.home.join("libexec/store.real")).expect("moved");
    tehas_core::testing::write_exe(&store, STORE).expect("written");
    w
}

/// What becomes of the store's `verb` from now on: `fails`, `hangs`,
/// `keeps-and-hangs`, or nothing.
fn store_does(w: &World, verb: &str, what: &str) {
    std::fs::write(w.home.join(format!("does.{verb}")), what).expect("written");
}

/// The store's list of the open rows.
#[derive(Deserialize)]
struct Open {
    actions: Vec<Row>,
}

/// An open row, as far as these tests read it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Row {
    id: i64,
    kind: String,
    state: String,
    issue: Option<u64>,
    args: Asked,
    evidence: Option<Evidence>,
}

/// What a row says was asked, and for whom. A member more is a failure.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    write: Write,
    repo: String,
    cycle: Option<Cycle>,
    person: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Cycle {
    issue: u64,
    attempt: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Evidence {
    ended: Option<i64>,
}

const SEVEN: Option<Cycle> = Some(Cycle {
    issue: 7,
    attempt: 2,
});

/// The rows the journal of `home` holds open.
fn open_at(home: &Path) -> Vec<Row> {
    let out = std::process::Command::new(home.join("libexec/store.real"))
        .arg("journal-open")
        .env("TEHAS_HOME", home)
        .output()
        .expect("runs");
    let open: Open = serde_json::from_slice(&out.stdout).expect("an answer");
    open.actions
}

/// The verbs the store was asked so far, those of the journal alone.
fn asked(w: &World) -> Vec<String> {
    let said = std::fs::read_to_string(w.home.join("asked")).unwrap_or_default();
    said.lines()
        .filter(|l| l.starts_with("journal-"))
        .map(str::to_string)
        .collect()
}

/// A poll's settle of row `id`.
fn settled(w: &World, id: i64, how: &[&str]) {
    let id = id.to_string();
    let args = [&["journal-settle", "--action", &id][..], how].concat();
    let out = std::process::Command::new(w.home.join("libexec/store.real"))
        .args(&args)
        .env("TEHAS_HOME", &w.home)
        .status()
        .expect("runs");
    assert!(out.success(), "{args:?}");
}

/// forge.sock of one session over `site`.
struct Stand {
    sock: PathBuf,
    supervisor: Option<Supervisor>,
    _served: Served,
    _dir: TestDir,
}

impl Stand {
    fn on(w: &World, site: Arc<dyn p::Site>, by: By) -> Stand {
        let served = Served::temp(site).expect("served");
        let dir = TestDir::short();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("0700");
        let at = dir.join("forge");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&at)
            .expect("made");
        let (who, rules) = match &by {
            By::Cycle { issue, .. } => (Who::Cycle, Some(Arc::new(Rules::new(*issue, false)))),
            By::Person(login) => (Who::Person(p::PersonKey::new(login.clone())), None),
        };
        let merges = journal("test", &w.home, REPO, by);
        let sock_dir = served.dir().to_path_buf();
        let supervisor = forge::serve(&dir, sock_dir, &w.home, who, rules, merges, Arc::new(Lends))
            .expect("served");
        Stand {
            sock: at.join(SOCKET),
            supervisor: Some(supervisor),
            _served: served,
            _dir: dir,
        }
    }

    /// The end of one merge, asked on a connection of its own.
    fn asks(&self, (method, args): (&str, Item)) -> Reply {
        ask(&self.sock, method, args)
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        if let Some(s) = self.supervisor.take() {
            s.end(Instant::now() + Duration::from_secs(5));
        }
    }
}

fn ask(sock: &Path, method: &str, args: Item) -> Reply {
    let mut stream = UnixStream::connect(sock).expect("answers");
    let wait = Duration::from_secs(120);
    stream.set_read_timeout(Some(wait)).expect("a timeout");
    let ask = Ask {
        port: Port::CodeHostWrites,
        method: method.to_string(),
        args,
    };
    stream.write_all(&wire::encode(&ask)).expect("written");
    wire::read_reply(&mut stream).expect("a reply")
}

fn merge_as(site: &Site) -> (&'static str, Item) {
    let head = site.head("work").expect("a head");
    let how = p::MergeHow::Squash;
    let args = encode(&(nine(), head, "main", how, None::<String>, false));
    ("merge-as", args.expect("encodes"))
}

fn merge(site: &Site) -> (&'static str, Item) {
    let head = site.head("work").expect("a head");
    let args = encode(&(nine(), head, p::MergeHow::Squash));
    ("merge", args.expect("encodes"))
}

fn nine() -> p::ChangeNo {
    p::ChangeNo::new(9).expect("no zero")
}

fn is_person(by: &By) -> bool {
    matches!(by, By::Person(_))
}

/// The merges the site took.
fn merges(site: &Site) -> usize {
    let is = |w: &Write| matches!(w, Write::Merge { .. } | Write::MergeAs { .. });
    site.wrote().iter().filter(|w| is(&w.what)).count()
}

fn made(end: &Reply) -> bool {
    match end {
        Reply::Answer(item) => {
            decode::<p::Got<Option<p::Branch>>>(item).is_ok_and(|got| got.is_ok())
                || decode::<p::Got<()>>(item).is_ok_and(|got| got.is_ok())
        }
        _ => false,
    }
}

fn unavailable(sent: Sent, cause: Cause) -> Reply {
    let why = Passing::Timeout;
    Reply::Outcome(Outcome::Unavailable { why, sent }, Some(cause))
}

fn not_recorded() -> Reply {
    unavailable(Sent::No, Cause::NotRecorded)
}

fn earlier() -> Reply {
    unavailable(Sent::Maybe, Cause::EarlierMerge)
}

/// How far the end of a call the site was asked says it went.
fn sent(end: &Reply) -> Option<Sent> {
    let outcome = match end {
        Reply::Outcome(outcome, None) => outcome.clone(),
        Reply::Answer(item) => decode::<p::Got<Option<p::Branch>>>(item).ok()?.err()?,
        _ => return None,
    };
    match outcome {
        Outcome::Unavailable { sent, .. } => Some(sent),
        _ => None,
    }
}

/// The handles a poll settles by, on `site`.
fn reads(site: &Site) -> Handles {
    let site = FakeSite::new(site);
    let by = p::Actor::Operator;
    let c = || p::Caller::new("poll");
    Handles {
        writes: Box::new(p::ReadOnly),
        tickets: site.tickets(&by, c()).expect("a handle"),
        blueprints: site.blueprints(&by, c()).expect("a handle"),
        code_host: site.code_host(&by, c()).expect("a handle"),
        board: site.board(&by, c()).expect("a handle"),
    }
}

/// What a poll's read finds of the open row `row`.
fn found(site: &Site, row: &Row) -> Option<Found> {
    let bound = p::Bound::new(50).expect("a bound");
    settle::read(&row.args.write, &mut reads(site), At::new(0), bound)
}

/// The row stands while the site is asked: attempted, on the change, with
/// the cycle that asked, or the person and no cycle. The answer closes it.
#[test]
fn a_merges_row_stands_before_the_site_is_asked() {
    for (by, says) in [(cycle(), (SEVEN, None)), (person(), (None, Some("pat")))] {
        for (op, of, kind) in [
            (
                CodeHostOp::MergeAs,
                merge_as as fn(&Site) -> _,
                "change-merge-as",
            ),
            (CodeHostOp::Merge, merge, "change-merge"),
        ] {
            // A cycle's merge is the one that names its base.
            if kind == "change-merge" && !is_person(&by) {
                continue;
            }
            let w = home("merge-row");
            let world = site();
            let during = Arc::new(Mutex::new(Vec::new()));
            let (kept, at) = (during.clone(), w.home.clone());
            let faulty = Faulty::new(FakeSite::new(&world)).when(Op::CodeHost(op), 1, move |_| {
                *kept.lock().expect("one lock") = open_at(&at);
            });
            let stand = Stand::on(&w, Arc::new(faulty), by.clone());
            let end = stand.asks(of(&world));
            assert!(made(&end), "{end:?}");
            assert_eq!(merges(&world), 1);
            let rows = during.lock().expect("one lock").clone();
            assert_eq!(rows.len(), 1, "{kind}: {rows:?}");
            let row = rows[0].clone();
            assert_eq!(
                (row.state.as_str(), row.kind.as_str(), row.issue),
                ("attempted", kind, Some(9))
            );
            assert_eq!(row.args.repo, REPO);
            assert_eq!((row.args.cycle, row.args.person.as_deref()), says);
            assert_eq!(open_at(&w.home), [], "closed");
        }
    }
}

/// A store that fails before the row stands: nothing is sent, and the
/// container is told so, never that it may be.
#[test]
fn a_merge_the_store_does_not_record_is_not_sent() {
    for verb in [
        "poll-begin",
        "journal-open",
        "journal-record",
        "journal-attempt",
    ] {
        for by in [cycle(), person()] {
            let (w, person) = (home("merge-unrecorded"), is_person(&by));
            store_does(&w, verb, "fails");
            let world = site();
            let stand = Stand::on(&w, Arc::new(FakeSite::new(&world)), by);
            assert_eq!(stand.asks(merge_as(&world)), not_recorded(), "{verb}");
            if person {
                assert_eq!(stand.asks(merge(&world)), not_recorded(), "{verb}");
            }
            assert_eq!(merges(&world), 0, "{verb}");
            // No attempted row is left to hold a merge.
            let attempted = |r: &Row| r.state != "intended";
            assert!(!open_at(&w.home).iter().any(attempted), "{verb}");
        }
    }
}

/// A store that hangs before the row stands is ended in the row's time, and
/// the merge is not sent: also where the row was kept and the answer hung.
#[test]
fn a_store_that_hangs_before_the_send_sends_nothing_and_ends_in_time() {
    for (verb, how) in [
        ("journal-open", "hangs"),
        ("journal-record", "hangs"),
        ("journal-attempt", "keeps-and-hangs"),
    ] {
        let w = home("merge-hangs");
        store_does(&w, verb, how);
        let world = site();
        let head = world.head("work").expect("a head");
        let how = p::MergeHow::Squash;
        let write = Write::Merge {
            no: nine(),
            head,
            how,
        };
        let rows = journal("test", &w.home, REPO, cycle()).expect("a journal");
        let asked = std::cell::Cell::new(false);
        let began = Instant::now();
        let by = began + Duration::from_secs(5);
        let send = Box::new(|| {
            asked.set(true);
            Ok(p::Receipt::Done)
        });
        assert_eq!(rows.merge(&write, by, send), Kept::Unrecorded, "{verb}");
        assert!(!asked.get(), "{verb}: sent");
        let took = began.elapsed();
        assert!(took < Duration::from_secs(10), "{verb}: {took:?}");
    }
}

/// The settle does not reach the store, which refuses or hangs: the answer
/// is the site's, the bytes of a store that takes it, and in time. The row
/// stays open, and a poll's read settles it.
#[test]
fn a_settle_that_fails_or_hangs_changes_no_answer_and_leaves_the_row() {
    let of = |what: &str| {
        let w = home("merge-settle");
        store_does(&w, "journal-settle", what);
        let world = site();
        let stand = Stand::on(&w, Arc::new(FakeSite::new(&world)), cycle());
        let began = Instant::now();
        let end = stand.asks(merge_as(&world));
        let took = began.elapsed();
        assert_eq!(merges(&world), 1, "{what}");
        (wire::reply(&end), open_at(&w.home), took, world, end)
    };
    let (want, none, _, _, end) = of("");
    assert!(made(&end), "{end:?}");
    assert!(none.is_empty());
    for what in ["fails", "hangs"] {
        let (bytes, open, took, world, _) = of(what);
        assert_eq!(bytes, want, "{what}");
        assert!(took < Duration::from_secs(20), "{what}: {took:?}");
        assert_eq!(open.len(), 1, "{what}");
        assert_eq!(open[0].state, "attempted");
        assert_eq!(found(&world, &open[0]), Some(Found::Landed));
    }
}

/// A merge whose answer was lost, made or not: maybe, and its row unknown
/// with the end of its call. No second one goes, in either form, until a
/// poll has settled that row; then the next asking goes through.
#[test]
fn a_merge_after_a_lost_one_waits_until_its_row_is_settled() {
    for by in [cycle(), person()] {
        for applied in [true, false] {
            let (w, person) = (home("merge-lost"), is_person(&by));
            let world = site();
            let asks = Op::CodeHost(CodeHostOp::MergeAs);
            let faulty = Faulty::new(FakeSite::new(&world))
                .on(asks, Fault::TimeoutMaybe { applied })
                .times(1);
            let stand = Stand::on(&w, Arc::new(faulty), by.clone());
            let end = stand.asks(merge_as(&world));
            assert_eq!(sent(&end), Some(Sent::Maybe), "{end:?}");
            let open = open_at(&w.home);
            assert_eq!(open.len(), 1, "{open:?}");
            assert_eq!(open[0].state, "unknown");
            assert!(
                open[0].evidence.as_ref().is_some_and(|e| e.ended.is_some()),
                "{open:?}"
            );
            let had = merges(&world);
            assert_eq!(had, usize::from(applied));
            assert_eq!(stand.asks(merge_as(&world)), earlier());
            if person {
                assert_eq!(stand.asks(merge(&world)), earlier());
            }
            assert_eq!(merges(&world), had, "sent again blind");
            assert_eq!(open_at(&w.home).len(), 1, "a held one leaves no row");

            let (want, how) = match applied {
                true => (Found::Landed, &["--result", "ok"][..]),
                false => (Found::NotSent, &["--abandoned"][..]),
            };
            assert_eq!(found(&world, &open[0]), Some(want));
            settled(&w, open[0].id, how);
            let end = stand.asks(merge_as(&world));
            assert!(made(&end), "{end:?}");
            assert_eq!(open_at(&w.home), []);
        }
    }
}

/// A lost `merge` holds a `merge-as` as well.
#[test]
fn a_lost_merge_holds_a_merge_as() {
    let w = home("merge-lost-plain");
    let world = site();
    let faulty = Faulty::new(FakeSite::new(&world))
        .on(
            Op::CodeHost(CodeHostOp::Merge),
            Fault::TimeoutMaybe { applied: true },
        )
        .times(1);
    let stand = Stand::on(&w, Arc::new(faulty), person());
    let end = stand.asks(merge(&world));
    assert!(!made(&end), "{end:?}");
    assert_eq!(stand.asks(merge_as(&world)), earlier());
    assert_eq!(merges(&world), 1);
    let open = open_at(&w.home);
    assert_eq!(found(&world, &open[0]), Some(Found::Landed));
}

/// Two merges of one change at once, on two connections of one container,
/// the first one's answer lost: one is sent.
#[test]
fn of_two_merges_at_once_a_lost_first_holds_the_second() {
    for by in [cycle(), person()] {
        let w = home("merge-twice");
        let world = site();
        let faulty = Faulty::new(FakeSite::new(&world)).on(
            Op::CodeHost(CodeHostOp::MergeAs),
            Fault::TimeoutMaybe { applied: true },
        );
        let stand = Stand::on(&w, Arc::new(faulty), by);
        let runs: Vec<_> = (0..2)
            .map(|_| {
                let (sock, (method, args)) = (stand.sock.clone(), merge_as(&world));
                std::thread::spawn(move || ask(&sock, method, args))
            })
            .collect();
        let ends: Vec<Reply> = runs.into_iter().map(|r| r.join().expect("ends")).collect();
        assert_eq!(merges(&world), 1, "{ends:?}");
        let held = ends.iter().filter(|e| sent(e) != Some(Sent::Maybe)).count();
        assert_eq!(held, 1, "{ends:?}");
        let tries = asked(&w).iter().filter(|v| *v == "journal-attempt").count();
        assert_eq!(tries, 1);
    }
}

/// The supervisor ends while the site has a merge: its row is open with the
/// cycle's name on it, and once the site made the merge a poll's read finds
/// it. Nothing is asked again.
#[test]
fn a_supervisor_that_ends_in_a_merge_leaves_its_row_to_the_poll() {
    let w = home("merge-ended");
    // The settle of the call that runs on is lost too, as with its process.
    store_does(&w, "journal-settle", "fails");
    let world = site();
    let (began, begun) = std::sync::mpsc::channel();
    let began = Mutex::new(began);
    let faulty =
        Faulty::new(FakeSite::new(&world)).when(Op::CodeHost(CodeHostOp::MergeAs), 1, move |_| {
            let _ = began.lock().expect("one lock").send(());
            std::thread::sleep(Duration::from_secs(4));
        });
    let mut stand = Stand::on(&w, Arc::new(faulty), cycle());
    let (sock, (method, args)) = (stand.sock.clone(), merge_as(&world));
    let run = std::thread::spawn(move || ask(&sock, method, args));
    begun
        .recv_timeout(Duration::from_secs(60))
        .expect("the site is asked");
    let supervisor = stand.supervisor.take().expect("served");
    assert!(supervisor.end(Instant::now() + Duration::from_secs(2)));
    let open = open_at(&w.home);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].state, "attempted");
    assert_eq!(open[0].args.cycle, SEVEN);
    assert_eq!(found(&world, &open[0]), Some(Found::NotSent), "not yet");
    run.join().expect("ends");
    let open = open_at(&w.home);
    assert_eq!(open.len(), 1, "the poll's");
    assert_eq!(found(&world, &open[0]), Some(Found::Landed));
    assert_eq!(merges(&world), 1);
}
