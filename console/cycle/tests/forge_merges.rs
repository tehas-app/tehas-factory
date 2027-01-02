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
use tehas_core::credit::GrantLabel;
use tehas_core::journal::{settle, Found, Handles};
use tehas_core::testdir::TestDir;
use tehas_cycle::forge::{self, Supervisor};
use tehas_cycle::merge_hold::{self, Work};
use tehas_cycle::merges::{journal, By, Look};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_forge_supervise::merges::Kept;
use tehas_forge_supervise::rules::{Merging, Rules};
use tehas_forge_supervise::start::SOCKET;
use tehas_forge_supervise::wire::{self, Ask, Cause, Reply};
use tehas_ports::fake::{
    BlueprintsOp, ChangeSpec, CodeHostOp, FakeSite, Fault, Faulty, Op, TicketSpec, TicketsOp,
    World as Site,
};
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

/// The branch of the cycle of issue 7.
const OWN: &str = "lean/issue-7";

/// The site with change 9 open, and pat, who may merge it.
fn site() -> Site {
    Site::new()
        .named(REPO)
        .with_account("pat", p::AccountKind::Person, p::Standing::Write)
        .person("pat", "pat")
        .change(9, OWN, |c| c.title("work"))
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

/// A look that found no hold.
fn nothing_holds() -> Look {
    Arc::new(|_, _| Ok(()))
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
        Stand::looking(w, site, by, Some(nothing_holds()))
    }

    /// The same, with this look before a cycle's merge.
    fn looking(w: &World, site: Arc<dyn p::Site>, by: By, look: Option<Look>) -> Stand {
        let served = Served::temp(site).expect("served");
        let dir = TestDir::short();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("0700");
        let at = dir.join("forge");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&at)
            .expect("made");
        let (who, rules) = match &by {
            By::Cycle { issue, .. } => {
                let main = p::Branch::new("main").expect("a branch");
                let rules = Rules::new(*issue, false).merging(Merging::Into(main), [9]);
                (Who::Cycle, Some(Arc::new(rules)))
            }
            By::Person(login) => (Who::Person(p::PersonKey::new(login.clone())), None),
        };
        let merges = journal("test", &w.home, REPO, by, look);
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
    let head = site.head(OWN).expect("a head");
    let how = p::MergeHow::Squash;
    let args = encode(&(nine(), head, "main", how, None::<String>, false));
    ("merge-as", args.expect("encodes"))
}

fn nine() -> p::ChangeNo {
    p::ChangeNo::new(9).expect("no zero")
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
        let (op, kind) = (CodeHostOp::MergeAs, "change-merge-as");
        let w = home("merge-row");
        let world = site();
        let during = Arc::new(Mutex::new(Vec::new()));
        let (kept, at) = (during.clone(), w.home.clone());
        let faulty = Faulty::new(FakeSite::new(&world)).when(Op::CodeHost(op), 1, move |_| {
            *kept.lock().expect("one lock") = open_at(&at);
        });
        let stand = Stand::on(&w, Arc::new(faulty), by.clone());
        let end = stand.asks(merge_as(&world));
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

/// A store that fails before the row stands: nothing is sent, and the
/// container is told so, never that it may be.
#[test]
fn a_merge_the_store_does_not_record_is_not_sent() {
    for verb in ["poll-begin", "journal-record", "journal-attempt"] {
        for by in [cycle(), person()] {
            let w = home("merge-unrecorded");
            store_does(&w, verb, "fails");
            let world = site();
            let stand = Stand::on(&w, Arc::new(FakeSite::new(&world)), by);
            assert_eq!(stand.asks(merge_as(&world)), not_recorded(), "{verb}");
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
        ("journal-record", "hangs"),
        ("journal-attempt", "keeps-and-hangs"),
    ] {
        let w = home("merge-hangs");
        store_does(&w, verb, how);
        let world = site();
        let head = world.head(OWN).expect("a head");
        let how = p::MergeHow::Squash;
        let write = Write::Merge {
            no: nine(),
            head,
            how,
        };
        let rows =
            journal("test", &w.home, REPO, cycle(), Some(nothing_holds())).expect("a journal");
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
/// with the end of its call. No second one goes until a poll has
/// settled that row; then the next asking goes through.
#[test]
fn a_merge_after_a_lost_one_waits_until_its_row_is_settled() {
    for by in [cycle(), person()] {
        for applied in [true, false] {
            let w = home("merge-lost");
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

/// A `merge` on record whose end is not known, which no container asks but a
/// row may hold, holds a `merge-as` as well.
#[test]
fn a_lost_merge_holds_a_merge_as() {
    let w = home("merge-lost-plain");
    let world = site();
    let write = Write::Merge {
        no: nine(),
        head: world.head(OWN).expect("a head"),
        how: p::MergeHow::Squash,
    };
    let rows = journal("test", &w.home, REPO, person(), None).expect("a journal");
    let lost = || {
        Err(Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::Maybe,
        })
    };
    let by = Instant::now() + Duration::from_secs(20);
    assert_eq!(rows.merge(&write, by, Box::new(lost)), Kept::Asked);
    let open = open_at(&w.home);
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].kind, "change-merge");
    let stand = Stand::on(&w, Arc::new(FakeSite::new(&world)), person());
    assert_eq!(stand.asks(merge_as(&world)), earlier());
    assert_eq!(merges(&world), 0);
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

/// How long ago the approval was given that the cycle rests on.
const GIVEN: i64 = 600;

/// A comment that holds what it is on.
const HOLD: &str = "<!-- industry:hold by=alice -->\nNot yet.";

fn ago(seconds: i64) -> At {
    At::new(tehas_core::time::now() - seconds)
}

/// The ready label put on or taken off, by an account as the home's ids
/// record it.
fn ready_event(what: p::Happened, by: (&str, p::AccountKind), at: At, id: &str) -> p::TicketEvent {
    let mut e = p::TicketEvent::new(what);
    let (login, kind) = by;
    let mut account = p::Account::new(p::Realm::CodeHost, p::Login::new(login), kind);
    account.id = Some(p::AccountId::new(common::uid(login).to_string()));
    e.by = Some(account);
    e.at = Some(at);
    e.mark_id = Some(p::MarkId::new("LA_act:approve"));
    e.event_id = Some(p::EventId::new(id));
    e
}

/// What a case adds to the site: to issue 7, to its epic 5 and to change 9.
struct Added {
    issue: fn(TicketSpec) -> TicketSpec,
    epic: fn(TicketSpec) -> TicketSpec,
    change: fn(ChangeSpec) -> ChangeSpec,
}

const NOTHING: Added = Added {
    issue: |t| t,
    epic: |t| t,
    change: |c| c,
};

/// Issue 7, which alice approved and the factory began, a part of epic 5, with
/// change 9 of its cycle, and what the case adds.
fn begun(added: &Added) -> Site {
    let ready = p::Mark::Act(p::Act::Approve);
    let on = p::Happened::Marked(ready.clone());
    let off = p::Happened::Unmarked(ready.clone());
    let alice = ("alice", p::AccountKind::Person);
    let bot = ("tehas-bot", p::AccountKind::Ours);
    Site::new()
        .named(REPO)
        .user_ids(common::uid)
        .with_account("alice", p::AccountKind::Person, p::Standing::Write)
        .with_account("mallory", p::AccountKind::Person, p::Standing::Read)
        .ticket(7, |t| {
            let t = t
                .title("Work")
                .seeded(ready_event(on, alice, ago(GIVEN), "LE_two"))
                .seeded(ready_event(off, bot, ago(GIVEN - 5), "LE_off"));
            (added.issue)(t)
        })
        .ticket(5, |t| {
            let part = p::TicketKey::Number(std::num::NonZeroU64::new(7).expect("no zero"));
            (added.epic)(t.title("Epic").part(part))
        })
        // The site knows a label by an item that carries it.
        .ticket(900, |t| {
            t.title("Old")
                .mark(ready)
                .closed(p::CloseReason::NotPlanned)
        })
        .change(9, OWN, |c| (added.change)(c.title("work")))
}

/// The home of the second attempt on issue 7, on an approval of its own.
fn begun_home(name: &str) -> World {
    let w = home(name);
    let pins = tehas_core::home::Home::new(&w.home).state(tehas_core::home::State::LabelPins);
    std::fs::write(
        pins,
        format!("{}\tLA_act:approve\n", GrantLabel::Ready.name()),
    )
    .expect("written");
    let given = u64::try_from(ago(GIVEN).secs()).expect("after 1970");
    let ids = |id| ["--event-id", id, "--label-id", "LA_ready"];
    w.approve("alice", "approved", given - 600, &ids("LE_one"));
    w.store_locked(&["cycle-start", "7"]);
    w.store_locked(&["cycle-end", "7", "--attempt", "1", "--status", "failed"]);
    w.approve("alice", "approved", given, &ids("LE_two"));
    w.store_locked(&["cycle-start", "7"]);
    assert_eq!(w.attempt(), 2);
    w
}

/// The record of `State::CommentsEnded` of `w` holds `text`, or is not there.
fn comments_ended(w: &World, text: Option<&str>) {
    use tehas_core::home::{Home, State};
    let record = Home::new(&w.home).state(State::CommentsEnded);
    match text {
        Some(text) => std::fs::write(record, text).expect("written"),
        None => std::fs::remove_file(record).expect("removed"),
    }
}

/// The look a cycle has, on `site`.
fn real_look(w: &World, site: Arc<dyn p::Site>, managed: bool) -> Look {
    merge_hold::look(Work {
        issue: 7,
        attempt: 2,
        home: w.home.clone(),
        site: Arc::new(move || Ok(site.clone())),
        who: merge_hold::Who {
            allowed: "alice".to_string(),
            bot: "tehas-bot[bot]".to_string(),
            millwright: String::new(),
            managed,
        },
    })
}

/// One merge the cycle asks, on `world` through `site`, with the real look.
fn cycle_asks(w: &World, world: &Site, site: Arc<dyn p::Site>, managed: bool) -> Reply {
    let look = real_look(w, site.clone(), managed);
    let stand = Stand::looking(w, site, cycle(), Some(look));
    stand.asks(merge_as(world))
}

fn held() -> Reply {
    Reply::Outcome(Outcome::Forbidden, Some(Cause::MergeHeld))
}

/// Refused, with nothing sent, no row left, and the pull request open.
#[track_caller]
fn stays_open(case: &str, w: &World, world: &Site, end: &Reply) {
    assert_eq!(*end, held(), "{case}");
    assert_eq!(merges(world), 0, "{case}");
    assert!(
        !asked(w).iter().any(|v| v == "journal-attempt"),
        "{case}: a row was attempted"
    );
}

#[test]
fn a_cycle_merges_its_pull_request_where_no_hold_stands() {
    let told: Added = Added {
        issue: |t| t.note(70, "alice", ago(60), "Looks good."),
        epic: |t| t.note(50, "alice", ago(GIVEN + 60), HOLD),
        change: |c| c.talk(90, "mallory", ago(60), HOLD),
    };
    // A comment that holds nothing, a hold older than the approval, and one
    // by an account whose word does not count.
    for (case, added) in [("nothing", &NOTHING), ("others", &told)] {
        for managed in [true, false] {
            let w = begun_home("merge-unheld");
            let world = begun(added);
            let end = cycle_asks(&w, &world, Arc::new(FakeSite::new(&world)), managed);
            assert!(made(&end), "{case} {managed}: {end:?}");
            assert_eq!(merges(&world), 1, "{case} {managed}");
        }
    }
}

#[test]
fn a_label_that_holds_the_work_leaves_the_pull_request_open() {
    let cases = [
        (
            "attention on the issue",
            Added {
                issue: |t| t.mark(p::Mark::State(p::State::NeedsPerson)),
                ..NOTHING
            },
        ),
        (
            "blocked on the issue",
            Added {
                issue: |t| t.mark(p::Mark::Act(p::Act::Block)),
                ..NOTHING
            },
        ),
        (
            "attention on the epic",
            Added {
                epic: |t| t.mark(p::Mark::State(p::State::NeedsPerson)),
                ..NOTHING
            },
        ),
        (
            "blocked on the epic",
            Added {
                epic: |t| t.mark(p::Mark::Act(p::Act::Block)),
                ..NOTHING
            },
        ),
        (
            "attention on the pull request",
            Added {
                change: |c| c.mark(p::Mark::State(p::State::NeedsPerson)),
                ..NOTHING
            },
        ),
        (
            "blocked on the pull request",
            Added {
                change: |c| c.mark(p::Mark::Act(p::Act::Block)),
                ..NOTHING
            },
        ),
    ];
    for (case, added) in &cases {
        // A label holds on every host.
        for managed in [true, false] {
            let w = begun_home("merge-label");
            let world = begun(added);
            let end = cycle_asks(&w, &world, Arc::new(FakeSite::new(&world)), managed);
            stays_open(case, &w, &world, &end);
        }
    }
}

#[test]
fn a_hold_comment_leaves_the_pull_request_open() {
    let cases = [
        (
            "the issue",
            Added {
                issue: |t| t.note(70, "alice", ago(60), HOLD),
                ..NOTHING
            },
        ),
        (
            "the epic",
            Added {
                epic: |t| t.note(50, "alice", ago(60), HOLD),
                ..NOTHING
            },
        ),
        (
            "the pull request",
            Added {
                change: |c| c.talk(90, "alice", ago(60), HOLD),
                ..NOTHING
            },
        ),
    ];
    for (case, added) in &cases {
        let w = begun_home("merge-comment");
        let world = begun(added);
        let end = cycle_asks(&w, &world, Arc::new(FakeSite::new(&world)), true);
        stays_open(case, &w, &world, &end);
    }
}

/// On a host that no program manages, a comment holds the issue it is on, as at
/// a start, unless the host's record says that no comment ever approved one: a
/// record that is missing or does not read holds. A cycle that began on a comment merges as any other.
#[test]
fn a_hold_comment_leaves_the_pull_request_open_on_a_host_whose_record_says_so() {
    let on_issue = Added {
        issue: |t| t.note(70, "alice", ago(60), HOLD),
        ..NOTHING
    };
    let elsewhere = Added {
        epic: |t| t.note(50, "alice", ago(60), HOLD),
        change: |c| c.talk(90, "alice", ago(60), HOLD),
        ..NOTHING
    };
    let held_by = "a comment by alice holds #7";
    let time = Some("1793000000\n");
    // [the case, what is on the site, the record, why it is not merged]
    let cases = [
        ("held", &on_issue, time, Some(held_by)),
        ("record unread", &on_issue, Some("17930x\n"), Some(held_by)),
        ("record empty", &on_issue, Some(""), Some(held_by)),
        ("no hold", &NOTHING, time, None),
        ("on the epic and the pull request", &elsewhere, time, None),
        ("never on", &on_issue, Some("none\n"), None),
        ("no record", &on_issue, None, Some(held_by)),
    ];
    for (case, added, record, why) in cases {
        for by_comment in [true, false] {
            let case = format!("{case}, started by a comment: {by_comment}");
            let w = begun_home("merge-by-comment");
            if by_comment {
                w.by_comment();
            }
            comments_ended(&w, record);
            let world = begun(added);
            let site = Arc::new(FakeSite::new(&world));
            let look = real_look(&w, site.clone(), false);
            let said = look(nine(), Instant::now() + Duration::from_secs(30));
            assert_eq!(said.err().as_deref(), why, "{case}");
            let stand = Stand::looking(&w, site, cycle(), Some(look));
            let end = stand.asks(merge_as(&world));
            if why.is_some() {
                stays_open(&case, &w, &world, &end);
            } else {
                assert!(made(&end), "{case}: {end:?}");
                assert_eq!(merges(&world), 1, "{case}");
            }
        }
    }
}

#[test]
fn unread_comments_leave_the_pull_request_open_on_a_host_whose_record_says_so() {
    let w = begun_home("merge-comments-unread");
    w.by_comment();
    comments_ended(&w, Some("1793000000\n"));
    let world = begun(&NOTHING);
    let comments = Op::Blueprints(BlueprintsOp::Comments);
    let look = Faulty::new(FakeSite::new(&world)).on(comments, Fault::Timeout);
    let look = real_look(&w, Arc::new(look), false);
    let site = Arc::new(FakeSite::new(&world));
    let stand = Stand::looking(&w, site, cycle(), Some(look));
    let end = stand.asks(merge_as(&world));
    stays_open("unread", &w, &world, &end);
}

#[test]
fn an_approval_a_person_took_back_leaves_the_pull_request_open() {
    let added = Added {
        issue: |t| {
            let off = p::Happened::Unmarked(p::Mark::Act(p::Act::Approve));
            let alice = ("alice", p::AccountKind::Person);
            t.seeded(ready_event(off, alice, ago(60), "LE_back"))
        },
        ..NOTHING
    };
    let w = begun_home("merge-taken-back");
    let world = begun(&added);
    let end = cycle_asks(&w, &world, Arc::new(FakeSite::new(&world)), true);
    stays_open("taken back", &w, &world, &end);
}

/// Each read of the look failing alone, of the site and of the store.
#[test]
fn an_answer_that_cannot_be_read_leaves_the_pull_request_open() {
    for op in [
        Op::Tickets(TicketsOp::Several),
        Op::Tickets(TicketsOp::History),
        Op::CodeHost(CodeHostOp::Changes),
        Op::CodeHost(CodeHostOp::Conversation),
        Op::Blueprints(BlueprintsOp::Comments),
    ] {
        let w = begun_home("merge-unread");
        let world = begun(&NOTHING);
        let look = Faulty::new(FakeSite::new(&world)).on(op, Fault::Timeout);
        let look = real_look(&w, Arc::new(look), true);
        let site = Arc::new(FakeSite::new(&world));
        let stand = Stand::looking(&w, site, cycle(), Some(look));
        let end = stand.asks(merge_as(&world));
        stays_open(&format!("{op:?}"), &w, &world, &end);
    }
    for verb in ["cycle-show", "approval-current"] {
        let w = begun_home("merge-unread-store");
        store_does(&w, verb, "fails");
        let world = begun(&NOTHING);
        let end = cycle_asks(&w, &world, Arc::new(FakeSite::new(&world)), true);
        stays_open(verb, &w, &world, &end);
    }
    // A cycle that was given no look at all.
    let w = begun_home("merge-no-look");
    let world = begun(&NOTHING);
    let site = Arc::new(FakeSite::new(&world));
    let stand = Stand::looking(&w, site, cycle(), None);
    stays_open("no look", &w, &world, &stand.asks(merge_as(&world)));
}

/// A site that answers for change 8 when it is asked for another one.
struct Misread(Arc<dyn p::Site>);

struct MisreadCode(Box<dyn p::CodeHost + Send>);

/// What the look does not ask of the site.
fn unasked<T>() -> p::Got<T> {
    Err(Outcome::Refused(p::Refusal::Unsupported))
}

impl p::Site for Misread {
    fn realms(&self) -> &[p::Realm] {
        self.0.realms()
    }
    fn tickets(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Tickets + Send>> {
        self.0.tickets(by, c)
    }
    fn ticket_writes(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::TicketWrites + Send>> {
        unasked()
    }
    fn blueprints(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Blueprints + Send>> {
        self.0.blueprints(by, c)
    }
    fn blueprint_writes(
        &self,
        _: &p::Actor,
        _: p::Caller,
    ) -> p::Got<Box<dyn p::BlueprintWrites + Send>> {
        unasked()
    }
    fn code_host(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::CodeHost + Send>> {
        Ok(Box::new(MisreadCode(self.0.code_host(by, c)?)))
    }
    fn code_host_writes(
        &self,
        _: &p::Actor,
        _: p::Caller,
    ) -> p::Got<Box<dyn p::CodeHostWrites + Send>> {
        unasked()
    }
    fn identity(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Identity + Send>> {
        self.0.identity(by, c)
    }
    fn board(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::Board + Send>> {
        unasked()
    }
    fn meter(&self) -> Vec<p::MeterRow> {
        self.0.meter()
    }
    fn mark_name(&self, mark: &p::Mark) -> String {
        self.0.mark_name(mark)
    }
    fn read_names(&self, text: &str) -> p::Got<Vec<p::Named>> {
        self.0.read_names(text)
    }
    fn read_page(&self, page: &p::SitePage) -> p::Got<Option<p::WebLink>> {
        self.0.read_page(page)
    }
    fn until(&self, until: At) -> Arc<dyn p::Site> {
        Arc::new(Misread(self.0.until(until)))
    }
}

impl p::Reports for MisreadCode {
    fn take_reports(&mut self) -> p::Got<Vec<p::Report>> {
        self.0.take_reports()
    }
}

impl p::Cites for MisreadCode {
    fn cite(&self, what: &p::Cite) -> String {
        self.0.cite(what)
    }
    fn link(&self, what: &p::Cite) -> Option<p::WebLink> {
        self.0.link(what)
    }
}

impl p::CodeHost for MisreadCode {
    fn changes(
        &mut self,
        filter: &p::ChangeFilter,
        bound: p::Bound,
    ) -> p::Got<p::Whole<p::ChangeDigest>> {
        let other = p::ChangeFilter {
            numbers: vec![p::ChangeNo::new(8).expect("no zero")],
            ..filter.clone()
        };
        self.0.changes(&other, bound)
    }
    fn conversation(&mut self, no: p::ChangeNo, bound: p::Bound) -> p::Got<p::Whole<p::Comment>> {
        self.0.conversation(no, bound)
    }
    fn facts(&mut self) -> p::Got<p::Facts> {
        unasked()
    }
    fn branch(&mut self, _: &p::Branch) -> p::Got<Option<p::CommitId>> {
        unasked()
    }
    fn file(&mut self, _: &p::RepoPath, _: &p::Rev, _: u64) -> p::Got<Vec<u8>> {
        unasked()
    }
    fn change(&mut self, _: p::ChangeNo, _: p::Bound) -> p::Got<p::Change> {
        unasked()
    }
    fn changed_files(&mut self, _: p::ChangeNo, _: p::Bound) -> p::Got<p::Whole<p::ChangedFile>> {
        unasked()
    }
    fn activity(&mut self, _: p::ChangeNo, _: p::Window) -> p::Got<p::Took<p::ChangeEvent>> {
        unasked()
    }
    fn checks(&mut self, _: &p::CommitId, _: Option<&str>) -> p::Got<p::Checks> {
        unasked()
    }
    fn tags(&mut self, _: p::Bound) -> p::Got<p::Whole<p::Tag>> {
        unasked()
    }
    fn recent_tags(&mut self, _: std::num::NonZeroU32) -> p::Got<p::Took<p::Tag>> {
        unasked()
    }
    fn resolve_tag(&mut self, _: &p::TagName) -> p::Got<p::CommitId> {
        unasked()
    }
    fn releases(&mut self, _: p::Bound) -> p::Got<p::Whole<p::Release>> {
        unasked()
    }
    fn recent_releases(&mut self, _: std::num::NonZeroU32) -> p::Got<p::Took<p::Release>> {
        unasked()
    }
    fn latest_release(&mut self) -> p::Got<Option<p::Release>> {
        unasked()
    }
    fn release(&mut self, _: &p::TagName) -> p::Got<p::Release> {
        unasked()
    }
    fn download(
        &mut self,
        _: &p::TagName,
        _: &p::FileName,
        _: u64,
        _: &mut dyn std::io::Write,
    ) -> p::Did {
        unasked()
    }
    fn archive(&mut self, _: &p::CommitId, _: u64, _: &mut dyn std::io::Write) -> p::Did {
        unasked()
    }
    fn delta(&mut self, _: Option<&p::Cursor>, _: p::Bound) -> p::Got<p::ChangeDelta> {
        unasked()
    }
    fn remote(&mut self, _: p::Access) -> p::Got<p::Remote> {
        unasked()
    }
}

#[test]
fn an_answer_about_another_pull_request_leaves_this_one_open() {
    let w = begun_home("merge-other-number");
    let world = begun(&NOTHING).change(8, "feature/other", |c| c.title("other"));
    let fake: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let look = real_look(&w, Arc::new(Misread(fake.clone())), false);
    let said = look(nine(), Instant::now() + Duration::from_secs(30));
    assert_eq!(said, Err("what #9 carries could not be read".to_string()));
    let stand = Stand::looking(&w, fake, cycle(), Some(look));
    let end = stand.asks(merge_as(&world));
    stays_open("another number", &w, &world, &end);
}

/// The look is made anew for each merge asked: once the hold is lifted, the
/// next merge asked goes through.
#[test]
fn each_merge_asked_reads_the_hold_anew() {
    let w = begun_home("merge-anew");
    let world = begun(&NOTHING);
    let stands = Arc::new(Mutex::new(true));
    let now = stands.clone();
    let look: Look = Arc::new(move |_, _| match *now.lock().expect("one lock") {
        true => Err("a label holds it".to_string()),
        false => Ok(()),
    });
    let site = Arc::new(FakeSite::new(&world));
    let stand = Stand::looking(&w, site, cycle(), Some(look));
    let end = stand.asks(merge_as(&world));
    stays_open("held", &w, &world, &end);
    *stands.lock().expect("one lock") = false;
    let end = stand.asks(merge_as(&world));
    assert!(made(&end), "{end:?}");
    assert_eq!(merges(&world), 1);
}

/// A person's own session merges as that person: no look is asked.
#[test]
fn a_persons_own_merge_asks_no_look() {
    let w = home("merge-person");
    let world = site();
    let look: Look = Arc::new(|_, _| Err("held".to_string()));
    let stand = Stand::looking(&w, Arc::new(FakeSite::new(&world)), person(), Some(look));
    let end = stand.asks(merge_as(&world));
    assert!(made(&end), "{end:?}");
}
