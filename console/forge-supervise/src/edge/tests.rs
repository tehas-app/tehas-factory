use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tehas_adapter_api::frame::{self, Body, Frame, Item, Kind, PROTOCOL_V};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::{
    Port, Serve, Socket, KEEPERS, KEPT_EACH, MAX_CYCLE, MAX_LIVE, MAX_SHARED,
};
use tehas_adapter_api::typed::{decode, encode};
use tehas_ports::fake::{CodeHostOp, FakeSite, Faulty, Op, World};
use tehas_ports::{self as p, AccountId, At, PersonToken, Secret, Token};

use super::*;
use crate::lend::{Lender, Source, Who};
use crate::rules::{Merging, Rules};
use crate::wire::{self, Ask};

/// A lender whose secrets name their source and their number.
struct Keys {
    n: AtomicU64,
}

impl Keys {
    fn new() -> Arc<Keys> {
        Arc::new(Keys {
            n: AtomicU64::new(0),
        })
    }
}

fn later() -> At {
    At::new(now_secs() + 600)
}

impl Lender for Keys {
    fn token(&self, from: Source) -> Option<Token> {
        let n = self.n.fetch_add(1, Ordering::SeqCst);
        let secret = format!("secret-{from:?}-{n}");
        Some(Token::new(Secret::new(secret), later()))
    }

    fn person(&self) -> Option<PersonToken> {
        let token = Token::new(Secret::new("secret-person"), later());
        Some(PersonToken::new(token, AccountId::new("pat")))
    }
}

/// The branch of the cycle of issue 3, which change 50 merges from.
const OWN: &str = "lean/issue-3";

/// The listing of one change, `no` from the branch `head`.
fn listed(no: u64, head: &str, from_fork: bool) -> Item {
    let world = World::new().change(no, head, |c| c.title("work"));
    let by = p::Actor::Ours(p::Scope::Full);
    let site = p::Site::code_host(&FakeSite::new(&world), &by, p::Caller::new("test"));
    let bound = p::Bound::new(10).expect("a bound");
    let mut one = site
        .and_then(|mut h| h.changes(&p::ChangeFilter::default(), bound))
        .expect("listed")
        .into_items()
        .remove(0);
    one.from_fork = from_fork;
    let got: p::Got<p::Whole<p::ChangeDigest>> = Ok(p::Whole::new(vec![one]));
    encode(&got).expect("encodes")
}

/// The rules of the cycle of issue 3, which may merge its own change 50 into
/// main.
fn may_merge() -> Rules {
    may_merge_into("main", [50])
}

/// The rules of the same cycle for the base `into` and its changes `own`.
fn may_merge_into<const N: usize>(into: &str, own: [u64; N]) -> Rules {
    let into = p::Branch::new(into).expect("a branch");
    Rules::new(3, false).merging(Merging::Into(into), own)
}

fn edge(dir: PathBuf, who: Who) -> Edge {
    Edge {
        sock_dir: dir,
        socket: Serve::Caller(match who {
            Who::Person(_) => Socket::Console,
            _ => Socket::Cycle,
        }),
        who,
        lender: Keys::new(),
        caller: p::Caller::new("forge"),
        bot: None,
        bound: Duration::from_secs(30),
        held: Arc::default(),
        rules: Some(Arc::new(may_merge())),
        merges: Some(Book::new(Kept::Asked)),
        pin: Ok(None),
        own: Arc::default(),
        read_only: false,
    }
}

/// A journal of the tests: it keeps each merge it was asked and what its send
/// answered, sends where it is `Asked`, and says what it is set to say.
struct Book {
    does: Kept,
    says: Kept,
    /// How long it takes before the send.
    slow: Duration,
    seen: Mutex<Vec<(p::Write, Option<p::Got<p::Receipt>>)>>,
}

impl Book {
    fn new(does: Kept) -> Arc<Book> {
        Book::saying(does, does, Duration::ZERO)
    }

    fn saying(does: Kept, says: Kept, slow: Duration) -> Arc<Book> {
        Arc::new(Book {
            does,
            says,
            slow,
            seen: Mutex::default(),
        })
    }

    fn seen(&self) -> Vec<(p::Write, Option<p::Got<p::Receipt>>)> {
        self.seen.lock().expect("one lock").clone()
    }
}

impl Merges for Book {
    fn merge(&self, write: &p::Write, _: Instant, send: merges::Sending<'_>) -> Kept {
        std::thread::sleep(self.slow);
        // Kept before the send, as a row is.
        self.seen
            .lock()
            .expect("one lock")
            .push((write.clone(), None));
        if self.does == Kept::Asked {
            let got = send();
            let mut seen = self.seen.lock().expect("one lock");
            seen.last_mut().expect("its own").1 = Some(got);
        }
        self.says
    }
}

/// A host written by hand on `cycle.sock` and `console.sock`: every frame it reads is kept,
/// an `open` gets the next handle from 7, a `drop` nothing, a `diff` a
/// renewal question, two chunks and an end, and any other call an
/// answer.
struct Host {
    dir: PathBuf,
    seen: Arc<Mutex<Vec<Frame>>>,
    /// Whether it has a name for the factory's marks.
    named: Arc<AtomicBool>,
}

static NEXT: AtomicU32 = AtomicU32::new(0);

fn short_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fs-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

struct Line {
    stream: UnixStream,
    seq: u64,
}

impl Line {
    fn recv(&mut self) -> Option<Frame> {
        let mut head = [0u8; 4];
        self.stream.read_exact(&mut head).ok()?;
        let len = u32::from_be_bytes(head) as usize;
        let mut bytes = vec![0u8; 4 + len];
        bytes[..4].copy_from_slice(&head);
        self.stream.read_exact(&mut bytes[4..]).ok()?;
        frame::decode(&bytes).ok()
    }

    fn send(&mut self, kind: Kind, call: u64, body: Body) {
        let frame = Frame {
            v: PROTOCOL_V,
            seq: self.seq,
            call,
            kind,
            body,
        };
        self.seq += 1;
        let _ = self.stream.write_all(&frame::encode(&frame));
    }
}

fn ok(item: Item) -> Body {
    Body::map(vec![("ok".to_string(), item)])
}

impl Host {
    fn start() -> Host {
        Host::ending(Vec::new())
    }

    /// As [`Host::start`], a call of a method `ends` names ended as it says,
    /// an open by its name alone and `*` any other method but a drop.
    fn ending(ends: Vec<(&'static str, Body)>) -> Host {
        let dir = short_dir();
        let seen: Arc<Mutex<Vec<Frame>>> = Arc::default();
        let named = Arc::new(AtomicBool::new(true));
        for socket in [Socket::Cycle, Socket::Console] {
            let listener = UnixListener::bind(dir.join(socket.name())).expect("binds");
            let (kept, names, ends) = (seen.clone(), named.clone(), ends.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { return };
                    let (kept, names, ends) = (kept.clone(), names.clone(), ends.clone());
                    let line = Line { stream, seq: 0 };
                    std::thread::spawn(move || answer(line, &kept, &names, &ends));
                }
            });
        }
        Host { dir, seen, named }
    }

    /// Whether it names the factory's marks from now on.
    fn names(&self, named: bool) {
        self.named.store(named, Ordering::SeqCst);
    }

    fn seen(&self) -> Vec<Frame> {
        self.seen.lock().expect("one lock").clone()
    }

    fn calls(&self, method: &str) -> Vec<Body> {
        self.seen()
            .into_iter()
            .filter(|f| f.kind == Kind::Call && f.body.text("method") == Some(method))
            .map(|f| f.body)
            .collect()
    }

    /// Wait until `n` frames of `method` came, or five seconds passed.
    fn wait_for(&self, method: &str, n: usize) -> Vec<Body> {
        let by = Instant::now() + Duration::from_secs(5);
        while self.calls(method).len() < n && Instant::now() < by {
            std::thread::sleep(Duration::from_millis(20));
        }
        self.calls(method)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn answer(mut line: Line, kept: &Mutex<Vec<Frame>>, named: &AtomicBool, ends: &[(&str, Body)]) {
    let keep = |f: &Frame| kept.lock().expect("one lock").push(f.clone());
    let mut next = 7;
    while let Some(f) = line.recv() {
        keep(&f);
        if f.kind != Kind::Call {
            continue;
        }
        let method = f.body.text("method").unwrap_or_default();
        let told = ends.iter().find(|(m, _)| *m == method || *m == "*");
        match (method, told) {
            ("open", Some(("open", end))) => line.send(Kind::End, f.call, end.clone()),
            ("open", _) => {
                line.send(Kind::End, f.call, ok(Item::Int(next)));
                next += 1;
            }
            ("drop", _) => {}
            (_, Some((_, end))) => line.send(Kind::End, f.call, end.clone()),
            ("diff", None) => {
                let lent = f.body.get("token").or_else(|| f.body.get("person"));
                let id = lent.and_then(|t| t.get("id").cloned());
                let question = Body::map(vec![
                    ("why".to_string(), Item::Text("token".to_string())),
                    ("id".to_string(), id.unwrap_or(Item::Int(0))),
                ]);
                line.send(Kind::Callback, f.call, question);
                if let Some(a) = line.recv() {
                    keep(&a);
                }
                for piece in [&b"one"[..], &b"two"[..]] {
                    line.send(Kind::Chunk, f.call, Body::bytes(piece.to_vec()));
                    if let Some(a) = line.recv() {
                        keep(&a);
                    }
                }
                line.send(Kind::End, f.call, ok(Item::Null));
            }
            // A blueprint comment's answer as the host types it: a cycle's
            // blueprint write is read by the rules on its way back.
            ("comment", None) => line.send(Kind::End, f.call, ok(commented())),
            ("changes", None) => line.send(Kind::End, f.call, ok(listed(50, OWN, false))),
            // A merge that may be done, its answer unread.
            ("merge-as", None) => {
                let unread = p::Outcome::Unread(p::Unread::Inconsistent);
                let end = tehas_adapter_api::caller::end_of(&unread, None);
                line.send(Kind::End, f.call, end);
            }
            // A refusal with the host's own diagnostic beside it.
            ("merge-ways", None) => {
                let end =
                    tehas_adapter_api::caller::end_of(&p::Outcome::Forbidden, Some(DIAGNOSTIC));
                line.send(Kind::End, f.call, end);
            }
            ("mark-name", None) => {
                let name = if named.load(Ordering::SeqCst) {
                    "a-name"
                } else {
                    ""
                };
                line.send(Kind::End, f.call, ok(Item::Text(name.to_string())));
            }
            _ => line.send(Kind::End, f.call, ok(Item::Text("answered".to_string()))),
        }
    }
}

/// The host's diagnostic of a refusal, which no container is given.
const DIAGNOSTIC: &str = "the host's own words of /srv/a-path";

/// The host's refusal reaches the container as its outcome alone: neither
/// the host's diagnostic nor a cause of the supervisor's rides with it.
#[test]
fn a_hosts_diagnostic_never_rides_to_the_container() {
    let host = Host::start();
    for who in [Who::Cycle, Who::Turn] {
        let mut c = Container::on(edge(host.dir.clone(), who.clone()));
        c.ask(Port::CodeHost, "merge-ways", Item::Null);
        let end = c.until_end();
        let last = end.last().expect("an end");
        assert_eq!(last.text("outcome"), Some("forbidden"), "{who:?}");
        assert_eq!(last.get("cause"), None, "{who:?}");
        assert_eq!(last.get(wire::RULE), None, "{who:?}");
        let Item::Map(entries) = last.item_of() else {
            panic!("a map");
        };
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert!(!format!("{end:?}").contains("/srv/a-path"));
        c.close();
    }
    assert_eq!(host.calls("merge-ways").len(), 2);
}

/// The answer the hand-written host gives a blueprint comment.
fn commented() -> Item {
    let link = p::WebLink::new("https://fake.test/3#c1").expect("a link");
    let got: p::Got<p::Posted<p::CommentId>> =
        Ok(p::Posted::new(p::CommentId::new("c1".to_string()), link));
    encode(&got).expect("encodes")
}

/// A container's end of forge.sock, served by `edge` on a thread.
struct Container {
    stream: UnixStream,
    heard: Vec<u8>,
    stop: Arc<AtomicBool>,
    served: Option<std::thread::JoinHandle<()>>,
}

impl Container {
    fn on(edge: Edge) -> Container {
        Container::of(Arc::new(edge))
    }

    /// A container connection of the supervisor whose edge is `edge`,
    /// beside its others.
    fn of(edge: Arc<Edge>) -> Container {
        let (stream, theirs) = UnixStream::pair().expect("a pair");
        let stop = Arc::new(AtomicBool::new(false));
        let halt = stop.clone();
        let served = std::thread::spawn(move || serve_one(theirs, &edge, &halt));
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a timeout");
        Container {
            stream,
            heard: Vec::new(),
            stop,
            served: Some(served),
        }
    }

    fn ask(&mut self, port: Port, method: &str, args: Item) {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.stream.write_all(&wire::encode(&ask)).expect("writes");
    }

    /// The next reply, None at the end of the connection.
    fn reply(&mut self) -> Option<Body> {
        let mut head = [0u8; 4];
        self.stream.read_exact(&mut head).ok()?;
        let len = u32::from_be_bytes(head) as usize;
        let mut bytes = vec![0u8; len];
        self.stream.read_exact(&mut bytes).ok()?;
        self.heard.extend_from_slice(&head);
        self.heard.extend_from_slice(&bytes);
        let (body, _) = Body::read(&bytes, 0, 0).ok()?;
        Some(body)
    }

    /// Every reply up to and with the call's end.
    fn until_end(&mut self) -> Vec<Body> {
        let mut got = Vec::new();
        while let Some(body) = self.reply() {
            let end = !body.has("chunk");
            got.push(body);
            if end {
                break;
            }
        }
        got
    }

    /// Close the container's end and wait for the supervisor to finish.
    fn close(mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        if let Some(served) = self.served.take() {
            let _ = served.join();
        }
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn ch(n: u64) -> p::ChangeNo {
    p::ChangeNo::new(n).expect("a number")
}

fn bp(n: u64) -> p::BlueprintNo {
    p::BlueprintNo::new(n).expect("a number")
}

fn bound(n: u32) -> p::Bound {
    p::Bound::new(n).expect("a bound")
}

fn keys(body: &Body) -> Vec<String> {
    match body.item_of() {
        Item::Map(entries) => entries.into_iter().map(|(k, _)| k).collect(),
        _ => Vec::new(),
    }
}

/// 6. A host that asks a renewal and streams: the container is given the
///    two chunks and the end, never the question, its answer or a secret;
///    the renewal is answered upstream from the call's own source.
#[test]
fn the_container_hears_the_stream_and_the_end_and_never_a_callback_or_a_secret() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    c.ask(
        Port::CodeHost,
        "diff",
        encode(&(ch(4), 100u64)).expect("encodes"),
    );
    let got = c.until_end();
    let chunks: Vec<Item> = got.iter().filter_map(|b| b.get("chunk")).collect();
    assert_eq!(
        chunks,
        vec![Item::Bytes(b"one".to_vec()), Item::Bytes(b"two".to_vec())]
    );
    assert_eq!(got.last().and_then(|b| b.get("ok")), Some(Item::Null));
    assert_eq!(got.len(), 3);
    let heard = String::from_utf8_lossy(&c.heard).to_string();
    assert!(!heard.contains("secret"), "a secret reached the container");
    assert!(!heard.contains("why"), "a question reached the container");
    // The renewal was answered upstream, with a fresh token of the same
    // source: the lender's, for a read of the code host.
    let answers: Vec<Frame> = host
        .seen()
        .into_iter()
        .filter(|f| f.kind == Kind::Callback)
        .collect();
    assert_eq!(answers.len(), 1);
    let secret = answers[0].body.text("secret").expect("a renewed token");
    assert!(secret.starts_with("secret-Lender-"), "{secret}");
    c.close();
}

/// 5. The frame upstream is the supervisor's own members, the port, the
///    method and the arguments written again: the container's markers
///    are gone, and every other member is the supervisor's.
#[test]
fn the_frame_upstream_is_the_supervisors_own_members_and_the_typed_arguments() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    let asked = encode(&(bp(3), "hello", vec![p::Marker::HoldCleared])).expect("encodes");
    c.ask(Port::BlueprintWrites, "comment", asked);
    let end = c.until_end();
    assert_eq!(end.last().and_then(|b| b.get("ok")), Some(commented()));
    let opens = host.calls("open");
    assert_eq!(opens.len(), 1);
    let by: p::Actor = decode(&opens[0].get("by").expect("by")).expect("an actor");
    assert_eq!(by, p::Actor::Ours(p::Scope::Cycle));
    let calls = host.calls("comment");
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    let own = [
        "port", "method", "args", "handle", "token", "scope", "request", "resolved", "deadline",
    ];
    for key in keys(call) {
        assert!(own.contains(&key.as_str()), "{key} rode upstream");
    }
    for key in [
        "port", "method", "args", "handle", "token", "scope", "deadline",
    ] {
        assert!(call.has(key), "{key} is missing");
    }
    assert_eq!(call.text("port"), Some("blueprint-writes"));
    assert_eq!(call.int("handle"), Some(7));
    assert_eq!(call.text("scope"), Some("cycle"));
    let token = call.get("token").expect("a token");
    let secret = token.get("secret").and_then(Item::text).expect("a secret");
    assert!(secret.starts_with("secret-App-"), "{secret}");
    let sent = call.get("args").expect("args");
    let want = encode(&(bp(3), "hello", Vec::<p::Marker>::new())).expect("encodes");
    assert_eq!(sent, want);
    c.close();
}

/// 677.3: the handles are the supervisor's: one open per port on a
/// connection, none named by the container, every one let go when the
/// container goes.
#[test]
fn the_handles_are_the_supervisors_and_go_with_the_container() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    let change = encode(&(ch(4), bound(5))).expect("encodes");
    for _ in 0..3 {
        c.ask(Port::CodeHost, "change", change.clone());
        c.until_end();
    }
    c.ask(
        Port::Runs,
        "run",
        encode(&(p::RunId::new(9).expect("an id"),)).expect("encodes"),
    );
    c.until_end();
    assert_eq!(host.calls("open").len(), 2);
    let handles: Vec<i64> = host
        .calls("change")
        .iter()
        .filter_map(|b| b.int("handle"))
        .collect();
    assert_eq!(handles, vec![7, 7, 7]);
    assert_eq!(host.calls("run")[0].int("handle"), Some(8));
    // A handle named in the arguments is no member of the method's types
    // and is not sent.
    let with_handle = Item::List(vec![
        encode(&ch(4)).expect("encodes"),
        encode(&bound(5)).expect("encodes"),
        Item::Int(99),
    ]);
    c.ask(Port::CodeHost, "change", with_handle);
    let end = c.until_end();
    assert_eq!(end.last().and_then(|b| b.text("outcome")), Some("refused"));
    assert_eq!(host.calls("change").len(), 3);
    c.close();
    let drops = host.wait_for("drop", 2);
    let mut dropped: Vec<(String, i64)> = drops
        .iter()
        .map(|b| {
            (
                b.text("port").unwrap_or_default().to_string(),
                b.int("handle").unwrap_or(-1),
            )
        })
        .collect();
    dropped.sort();
    assert_eq!(
        dropped,
        vec![("code-host".to_string(), 7), ("runs".to_string(), 8)]
    );
}

/// A frame with a handle of the container's at its top is refused before
/// anything is asked of the host, and the connection closes.
#[test]
fn a_frame_naming_a_handle_or_a_token_is_refused_and_nothing_is_sent() {
    for extra in ["handle", "token", "scope", "person"] {
        let host = Host::start();
        let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
        let body = Body::map(vec![
            ("port".to_string(), Item::Text("code-host".to_string())),
            ("method".to_string(), Item::Text("facts".to_string())),
            ("args".to_string(), Item::Null),
            (extra.to_string(), Item::Int(1)),
        ])
        .encoded();
        let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
        bytes.extend(body);
        c.stream.write_all(&bytes).expect("writes");
        let end = c.reply().expect("a refusal");
        assert_eq!(end.text("outcome"), Some("refused"), "{extra}");
        assert!(c.reply().is_none(), "the connection stayed open");
        c.close();
        assert!(host.seen().is_empty(), "{extra}: the host was asked");
    }
}

/// An unlisted call, a merge without the grant and a write off a person's
/// list are refused with nothing asked of the host.
#[test]
fn a_refused_call_asks_the_host_nothing() {
    let host = Host::start();
    let asks: [(Who, Port, &str); 5] = [
        (Who::Cycle, Port::Board, "work-item"),
        (Who::Turn, Port::CodeHostWrites, "merge-as"),
        (Who::Cycle, Port::CodeHostWrites, "tag"),
        (Who::Turn, Port::BlueprintWrites, "comment"),
        (
            Who::Person(p::PersonKey::new("pat")),
            Port::CodeHostWrites,
            "close-change",
        ),
    ];
    for (who, port, method) in asks {
        let mut c = Container::on(edge(host.dir.clone(), who));
        c.ask(port, method, Item::Null);
        let end = c.until_end();
        assert_eq!(end.len(), 1);
        assert_eq!(end[0].text("outcome"), Some("forbidden"), "{method}");
        c.close();
    }
    assert!(host.seen().is_empty(), "the host was asked");
}

/// A length past the bound is refused and closes the connection.
#[test]
fn a_length_past_the_bound_closes_the_connection() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    let len = (wire::FORGE_MAX as u32 + 1).to_be_bytes();
    c.stream.write_all(&len).expect("writes");
    let end = c.reply().expect("a refusal");
    assert_eq!(end.text("outcome"), Some("refused"));
    assert!(c.reply().is_none());
    c.close();
    assert!(host.seen().is_empty());
}

/// A person's session carries the person's credential and no token, and
/// a planning turn's the turn's own token, stamped as the session.
#[test]
fn a_person_and_a_turn_lend_their_own() {
    let host = Host::start();
    let mut c = Container::on(edge(
        host.dir.clone(),
        Who::Person(p::PersonKey::new("pat")),
    ));
    c.ask(Port::CodeHost, "facts", Item::Null);
    c.until_end();
    c.close();
    let facts = host.calls("facts");
    assert_eq!(facts.len(), 1);
    assert!(!facts[0].has("token"));
    assert!(!facts[0].has("scope"));
    let person = facts[0].get("person").expect("the person's credential");
    assert_eq!(person.get("who").and_then(Item::text), Some("pat"));

    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Turn));
    c.ask(Port::CodeHost, "facts", Item::Null);
    c.until_end();
    c.close();
    let facts = host.calls("facts");
    assert_eq!(facts[0].text("scope"), Some("session"));
    let token = facts[0].get("token").expect("a token");
    let secret = token.get("secret").and_then(Item::text).expect("a secret");
    assert!(secret.starts_with("secret-Turn-"), "{secret}");
}

/// Through the host's own socket over the ports' fake: an edit is made at
/// the revision the supervisor read, and the host's own check of the
/// merge grant refuses a merge of a change the cycle did not open. The same
/// cycle's own change is merged just before, so a supervisor that refused
/// every merge fails here; and the refusal is the host's: the merge was sent
/// to it, it read who opened the change, and it ended the call itself, with
/// no word of the supervisor's rules and before the site was asked to merge.
#[test]
fn through_the_host_an_edit_lands_and_the_hosts_own_merge_check_holds() {
    let world = World::new()
        .blueprint(1, |b| b.title("plan").body("old"))
        .change(50, OWN, |c| c.title("work"))
        .change(51, "feature/issue-3", |c| c.title("theirs").author("alice"));
    let site = Arc::new(Faulty::new(FakeSite::new(&world)));
    let served = Served::temp(site.clone()).expect("served");
    // A cycle edits only what it created: #1 stands as one it did.
    let cycle = edge(served.dir().to_path_buf(), Who::Cycle);
    if let Some(rules) = &cycle.rules {
        rules.hold().expect("the state").created.insert(1);
    }
    let mut c = Container::on(cycle);
    let theirs = p::Revision::new("theirs");
    let asked = encode(&(
        bp(1),
        None::<String>,
        Some("new"),
        p::MarkerEdit::default(),
        theirs,
    ))
    .expect("encodes");
    c.ask(Port::BlueprintWrites, "edit", asked);
    let end = c.until_end();
    let answer = end.last().and_then(|b| b.get("ok")).expect("an answer");
    let edited: p::Got<p::WebLink> = decode(&answer).expect("reads");
    assert!(edited.is_ok(), "{edited:?}");
    c.close();

    let book = Book::new(Kept::Asked);
    let mut c = Container::on(Edge {
        merges: Some(book.clone()),
        rules: Some(Arc::new(may_merge_into("main", [50, 51]))),
        ..edge(served.dir().to_path_buf(), Who::Cycle)
    });
    let grant = p::Actor::Ours(p::Scope::CycleMerge);
    let asked = |site: &Faulty<FakeSite>| -> Vec<Op> {
        let calls = site.asked().into_iter();
        calls.filter(|c| c.by == grant).map(|c| c.op).collect()
    };
    let read = Op::CodeHost(CodeHostOp::Change);
    let sent = Op::CodeHost(CodeHostOp::MergeAs);

    let own = world.head(OWN).expect("a head");
    c.ask(
        Port::CodeHostWrites,
        "merge-as",
        merged::squash(50, &own, "main"),
    );
    assert_eq!(merged::answer(&c.until_end()), Ok(None));
    assert_eq!(merged::of(&world), [50]);
    assert_eq!(asked(&site), [read, sent]);

    let head = world.head("feature/issue-3").expect("a head");
    c.ask(
        Port::CodeHostWrites,
        "merge-as",
        merged::squash(51, &head, "main"),
    );
    let end = c.until_end();
    assert_eq!(end.len(), 1, "{end:?}");
    assert_eq!(end[0].text("outcome"), Some("forbidden"), "{end:?}");
    assert!(!end[0].has("ok"), "the site's answer: {end:?}");
    assert_eq!(end[0].text(wire::RULE), None);
    assert_eq!(asked(&site), [read, sent, read]);
    assert_eq!(merged::of(&world), [50]);
    let settled = book.seen()[1].1.clone();
    assert!(
        matches!(settled, Some(Err(p::Outcome::Forbidden))),
        "it was sent: {settled:?}"
    );
    c.close();
}

/// A `merge-as` whose arguments are not the six of the interface is
/// refused with nothing sent, not even an open: the five of the shape
/// before it, which name no base, one too many, and a base that is no
/// branch's name. The six are sent.
#[test]
fn a_merge_as_of_other_arguments_is_refused_and_nothing_is_sent() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    let head = p::CommitId::new("a".repeat(40)).expect("a commit");
    let (no, how, line) = (ch(50), p::MergeHow::Squash, None::<String>);
    let five = encode(&(no, &head, how, &line, true));
    let seven = encode(&(no, &head, "main", how, &line, true, true));
    let unnamed = encode(&(no, &head, "a branch", how, &line, true));
    for (args, what) in [
        (five, "no base"),
        (seven, "one too many"),
        (unnamed, "no branch's name"),
    ] {
        c.ask(Port::CodeHostWrites, "merge-as", args.expect("encodes"));
        let end = c.until_end();
        assert_eq!(end.len(), 1, "{what}: {end:?}");
        assert_eq!(end[0].text("outcome"), Some("refused"), "{what}: {end:?}");
        assert_eq!(host.seen().len(), 0, "{what}: the host was sent a frame");
    }
    let six = encode(&(no, &head, "main", how, &line, true));
    c.ask(Port::CodeHostWrites, "merge-as", six.expect("encodes"));
    c.until_end();
    assert_eq!(host.calls("merge-as").len(), 1, "the six are sent");
    c.close();
}

/// A merge whose answer did not read may be done. The container hears it
/// as unread, neither done nor refused, and the supervisor sends the merge
/// no second time on it: what is asked next is the container's, and a read
/// of the change is served on the same socket.
#[test]
fn an_unread_merge_as_is_sent_once_and_told_as_unread() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    let head = p::CommitId::new("a".repeat(40)).expect("a commit");
    let args = encode(&(
        ch(50),
        head,
        "main",
        p::MergeHow::Squash,
        None::<String>,
        true,
    ));
    c.ask(Port::CodeHostWrites, "merge-as", args.expect("encodes"));
    let end = c.until_end();
    assert_eq!(end.len(), 1, "{end:?}");
    assert_eq!(end[0].text("outcome"), Some("unread"), "{end:?}");
    assert_eq!(end[0].get("ok"), None, "{end:?}");
    let read = encode(&(ch(50), p::Bound::new(10).expect("a bound"))).expect("encodes");
    c.ask(Port::CodeHost, "change", read);
    assert!(is_ok(&c.until_end()), "the read of the change is served");
    assert_eq!(host.calls("merge-as").len(), 1, "the merge is sent once");
    c.close();
}

/// Through the host's own socket over the ports' fake: a merge that names
/// the change's branch, still standing, reaches the container as the
/// host's answer, the branch with it, on the first ask and on the next. So
/// does the conflict of a merge held to another base, with its kind.
#[test]
fn the_changes_branch_a_merge_as_names_reaches_the_container() {
    let world = World::new().change(50, OWN, |c| c.title("work"));
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let head = world.head(OWN).expect("a head");
    let asked = |base: &str, drop_head: bool| {
        let mut c = Container::on(Edge {
            rules: Some(Arc::new(may_merge_into(base, [50]))),
            ..edge(served.dir().to_path_buf(), Who::Cycle)
        });
        let args = encode(&(
            ch(50),
            &head,
            base,
            p::MergeHow::Squash,
            None::<String>,
            drop_head,
        ))
        .expect("encodes");
        c.ask(Port::CodeHostWrites, "merge-as", args);
        let end = c.until_end();
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(keys(&end[0]), ["ok"], "{end:?}");
        c.close();
        end[0].get("ok").expect("an answer")
    };
    type Left = p::Got<Option<p::Branch>>;
    let changed: Left = Err(p::Outcome::Conflict(p::Lost::Changed));
    assert_eq!(decode::<Left>(&asked("next", true)), Ok(changed.clone()));
    assert_eq!(world.head(OWN), Some(head.clone()), "nothing is deleted");
    assert_eq!(decode::<Left>(&asked("main", false)), Ok(Ok(None)));
    assert_eq!(decode::<Left>(&asked("next", true)), Ok(changed));
    world.push(OWN, "more work", tehas_ports::fake::OPERATOR);
    let work: Left = Ok(Some(p::Branch::new(OWN).expect("a branch")));
    let whole = encode(&work).expect("encodes");
    for _ in 0..2 {
        assert_eq!(asked("main", true), whole, "the host's answer, unchanged");
    }
}

/// The sockets of the adapter host the model below stands in front of:
/// the cycles' and the three that keep a place of their own.
const MODELLED: [Socket; 4] = [
    Socket::Cycle,
    Socket::Dispatch,
    Socket::Console,
    Socket::Mcp,
];

/// One count of the host a connection takes a place of.
#[derive(Clone, Copy)]
enum Count {
    /// The host's whole ([`MAX_LIVE`]).
    Live,
    /// The places every socket may take ([`MAX_SHARED`]).
    Shared,
    /// The kept place of the socket of [`KEEPERS`] at this index
    /// ([`KEPT_EACH`]).
    Kept(usize),
    /// The cycles' bound ([`MAX_CYCLE`]).
    Cycle,
}

/// The counts of the modelled host, and the most each of the whole and
/// the cycles' socket held at once.
#[derive(Default)]
struct Places {
    live: AtomicUsize,
    shared: AtomicUsize,
    kept: [AtomicUsize; KEEPERS.len()],
    cycle: AtomicUsize,
    most_live: AtomicUsize,
    most_cycle: AtomicUsize,
}

impl Places {
    fn count(&self, count: Count) -> (&AtomicUsize, usize) {
        match count {
            Count::Live => (&self.live, MAX_LIVE),
            Count::Shared => (&self.shared, MAX_SHARED),
            Count::Kept(at) => (&self.kept[at], KEPT_EACH),
            Count::Cycle => (&self.cycle, MAX_CYCLE),
        }
    }

    /// One place of each of `counts`, or none.
    fn take_each(&self, counts: &[Count]) -> Option<Vec<Count>> {
        let mut taken = Vec::with_capacity(counts.len());
        for &count in counts {
            let (held, most) = self.count(count);
            if held.fetch_add(1, Ordering::SeqCst) >= most {
                held.fetch_sub(1, Ordering::SeqCst);
                self.give(&taken);
                return None;
            }
            taken.push(count);
        }
        Some(taken)
    }

    /// The places a connection on `socket` takes, as the host takes them:
    /// a socket of [`KEEPERS`] its own kept place first, and past it, as
    /// every other socket, a shared one, the cycles' socket under its own
    /// bound as well.
    fn take(&self, socket: Socket) -> Option<Vec<Count>> {
        if let Some(at) = KEEPERS.iter().position(|keeper| *keeper == socket) {
            if let Some(taken) = self.take_each(&[Count::Kept(at), Count::Live]) {
                return Some(taken);
            }
        }
        let taken = if socket == Socket::Cycle {
            self.take_each(&[Count::Cycle, Count::Shared, Count::Live])
        } else {
            self.take_each(&[Count::Shared, Count::Live])
        }?;
        self.most_live
            .fetch_max(self.live.load(Ordering::SeqCst), Ordering::SeqCst);
        self.most_cycle
            .fetch_max(self.cycle.load(Ordering::SeqCst), Ordering::SeqCst);
        Some(taken)
    }

    fn give(&self, taken: &[Count]) {
        for &count in taken {
            self.count(count).0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// Wait until the host holds `live` connections in all, so a caller
    /// that closed has given its place back before the next is counted.
    fn settle(&self, live: usize) {
        let by = Instant::now() + Duration::from_secs(10);
        while self.live.load(Ordering::SeqCst) != live {
            assert!(Instant::now() < by, "the host did not settle at {live}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The adapter host's places, modelled in front of a served folder as
/// the host counts them ([`MAX_LIVE`], [`MAX_SHARED`], the kept place of
/// each socket of [`KEEPERS`], [`MAX_CYCLE`]): each socket of
/// [`MODELLED`] in a folder of its own passes each connection on to the
/// same socket of `to`, and closes one on sight past its places, as the
/// host does.
struct Counted {
    dir: PathBuf,
    places: Arc<Places>,
}

impl Counted {
    fn before(to: &std::path::Path) -> Counted {
        let dir = short_dir();
        let places = Arc::new(Places::default());
        for socket in MODELLED {
            let listener = UnixListener::bind(dir.join(socket.name())).expect("binds");
            let to = to.join(socket.name());
            let places = places.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(theirs) = stream else { return };
                    let Some(taken) = places.take(socket) else {
                        continue;
                    };
                    let Ok(ours) = UnixStream::connect(&to) else {
                        places.give(&taken);
                        continue;
                    };
                    let places = places.clone();
                    std::thread::spawn(move || {
                        let pass = |mut from: UnixStream, mut into: UnixStream| {
                            let _ = std::io::copy(&mut from, &mut into);
                            let _ = from.shutdown(std::net::Shutdown::Both);
                            let _ = into.shutdown(std::net::Shutdown::Both);
                        };
                        let (a, b) = (theirs.try_clone(), ours.try_clone());
                        if let (Ok(a), Ok(b)) = (a, b) {
                            let back = std::thread::spawn(move || pass(b, a));
                            pass(theirs, ours);
                            let _ = back.join();
                        }
                        places.give(&taken);
                    });
                }
            });
        }
        Counted { dir, places }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn site_world() -> World {
    World::new()
        .blueprint(1, |b| b.title("plan").body("old"))
        .change(50, OWN, |c| c.title("work"))
}

fn is_ok(end: &[Body]) -> bool {
    end.last().and_then(|b| b.get("ok")).is_some()
}

fn is_unsent(end: &[Body]) -> bool {
    end.len() == 1
        && end[0].text("outcome") == Some("unavailable")
        && end[0].text("sent") == Some("no")
}

/// The containers of one supervisor hold at most [`MAX_UPSTREAM`] host
/// connections, however many of them ask and stay open: an ask past the
/// bound is answered unsent at once, and a direct caller of `cycle.sock`
/// is answered beside them, on the served socket's own bound.
#[test]
fn container_connections_never_fill_the_hosts_socket() {
    // On the host the cycles' socket holds MAX_CYCLE places: one
    // supervisor's leave its cycle's own caller one.
    const { assert!(MAX_UPSTREAM < MAX_CYCLE) };
    let world = site_world();
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let by = p::Actor::Ours(p::Scope::Full);
    let caller = p::Caller::new("cycle");
    let direct = served.site(Socket::Cycle);
    let before = direct.identity(&by, caller).map(|mut h| h.me());
    assert!(matches!(before, Ok(Ok(_))), "{before:?}");
    drop(direct);
    let edge = Arc::new(edge(served.dir().to_path_buf(), Who::Cycle));
    let mut containers = Vec::new();
    let (mut answered, mut unsent) = (0, 0);
    for _ in 0..MAX_CONNECTIONS {
        let mut c = Container::of(edge.clone());
        c.ask(Port::Identity, "me", Item::Null);
        let end = c.until_end();
        if is_ok(&end) {
            answered += 1;
        } else {
            assert!(is_unsent(&end), "{end:?}");
            unsent += 1;
        }
        containers.push(c);
    }
    assert_eq!(answered, MAX_UPSTREAM);
    assert_eq!(unsent, MAX_CONNECTIONS - MAX_UPSTREAM);
    assert_eq!(edge.held.now(), MAX_UPSTREAM);
    let direct = served.site(Socket::Cycle);
    let during = direct.identity(&by, caller).map(|mut h| h.me());
    assert!(matches!(during, Ok(Ok(_))), "{during:?}");
    for c in containers {
        c.close();
    }
    assert_eq!(edge.held.now(), 0);
}

/// On a host bounded as the adapter host is, the cycles' socket under
/// [`MAX_CYCLE`] and a kept place for each socket of [`KEEPERS`], the
/// hostile containers of one supervisor never stop a direct caller of
/// `cycle.sock`: its cycle's own call is served. Those of two supervisors
/// fill the cycles' bound and never pass it: a further call of a cycle is
/// refused unsent at once, never left to hang, and a caller of each kept
/// socket, the dispatcher's, the console's and MCP's, is still served.
#[test]
fn hostile_containers_leave_the_host_room_for_a_direct_caller() {
    const { assert!(MAX_UPSTREAM < MAX_CYCLE) };
    let world = site_world();
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let host = Counted::before(served.dir());
    let by = p::Actor::Ours(p::Scope::Full);
    let direct = |socket: Socket, name: &'static str| {
        let site = tehas_adapter_api::operator::site_at(&host.dir, socket, Ok(None));
        let asked = Instant::now();
        let got = site.identity(&by, p::Caller::new(name)).map(|mut h| h.me());
        (got, asked.elapsed())
    };
    let mut containers = Vec::new();
    let busy = |containers: &mut Vec<Container>| {
        let edge = Arc::new(edge(host.dir.clone(), Who::Cycle));
        for _ in 0..MAX_CONNECTIONS {
            let mut c = Container::of(edge.clone());
            c.ask(Port::Identity, "me", Item::Null);
            c.until_end();
            containers.push(c);
        }
        assert_eq!(edge.held.now(), MAX_UPSTREAM);
    };
    busy(&mut containers);
    host.places.settle(MAX_UPSTREAM);
    let (during, _) = direct(Socket::Cycle, "cycle");
    assert!(matches!(during, Ok(Ok(_))), "{during:?}");
    host.places.settle(MAX_UPSTREAM);
    busy(&mut containers);
    host.places.settle(2 * MAX_UPSTREAM);
    let held = host.places.cycle.load(Ordering::SeqCst);
    assert_eq!(
        held, MAX_CYCLE,
        "two busy supervisors fill the cycles' bound"
    );
    let (further, took) = direct(Socket::Cycle, "cycle");
    let unsent = matches!(
        further,
        Err(p::Outcome::Unavailable {
            sent: p::Sent::No,
            ..
        })
    );
    assert!(unsent, "{further:?}");
    assert!(took < QUIET + FRAME_WAIT, "the refusal took {took:?}");
    for (socket, name) in [
        (Socket::Dispatch, "dispatch"),
        (Socket::Console, "console"),
        (Socket::Mcp, "mcp"),
    ] {
        let (kept, _) = direct(socket, name);
        assert!(matches!(kept, Ok(Ok(_))), "{}: {kept:?}", socket.name());
        host.places.settle(2 * MAX_UPSTREAM);
    }
    let most = host.places.most_cycle.load(Ordering::SeqCst);
    assert!(most <= MAX_CYCLE, "the cycles' socket held {most}");
    assert!(
        most <= 2 * MAX_UPSTREAM + 1,
        "the cycles' socket held {most}"
    );
    let most = host.places.most_live.load(Ordering::SeqCst);
    assert!(most <= 2 * MAX_UPSTREAM + 1, "the host held {most}");
    for c in containers {
        c.close();
    }
}

/// On a host whose places for the cycles are all taken, a call of one more
/// cycle hears that nothing was sent and that the host was not reached, by
/// which a client may ask a read again. A write that hears so was not counted,
/// had no row and was lent nothing; and once a place is free both are served.
#[test]
fn a_full_host_is_told_as_not_sent_and_a_write_there_is_not_counted() {
    let world = site_world();
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let host = Counted::before(served.dir());
    let holds: Vec<UnixStream> = (0..MAX_CYCLE)
        .map(|_| UnixStream::connect(host.dir.join(Socket::Cycle.name())).expect("answers"))
        .collect();
    host.places.settle(MAX_CYCLE);

    let (rules, book) = (Arc::new(may_merge()), Book::new(Kept::Asked));
    let mut c = Container::on(Edge {
        rules: Some(rules.clone()),
        merges: Some(book.clone()),
        ..edge(host.dir.clone(), Who::Cycle)
    });
    let page = encode(&(p::SitePage::Project,)).expect("encodes");
    let (_, merge, _) = merged::merge_as();
    let asks = [
        (Port::CodeHost, "facts", Item::Null),
        (Port::Site, "read-page", page),
        (
            Port::BlueprintWrites,
            "comment",
            ruled::comment_args(3, "x"),
        ),
        (Port::CodeHostWrites, "merge-as", merge),
    ];
    for (port, method, args) in asks {
        c.ask(port, method, args);
        let end = c.until_end();
        assert!(is_unsent(&end), "{method}: {end:?}");
        assert_eq!(end[0].text("why"), Some("unreachable"), "{method}");
    }
    assert_eq!(rules.hold().expect("the state").run, 0);
    assert_eq!(book.seen().len(), 0);
    assert_eq!(world.wrote().len(), 0);

    drop(holds);
    host.places.settle(0);
    c.ask(Port::CodeHost, "facts", Item::Null);
    assert!(is_ok(&c.until_end()));
    c.close();
}

/// A container connection that says nothing gives its host connection
/// up once it was quiet for [`HOLD`], and its place with it: a container
/// refused for the bound before is answered after.
#[test]
fn an_idle_container_connection_gives_its_place_back() {
    let host = Host::start();
    let edge = Arc::new(edge(host.dir.clone(), Who::Cycle));
    let mut held = Vec::new();
    for _ in 0..MAX_UPSTREAM {
        let mut c = Container::of(edge.clone());
        c.ask(Port::CodeHost, "facts", Item::Null);
        assert!(is_ok(&c.until_end()));
        held.push(c);
    }
    let mut late = Container::of(edge.clone());
    late.ask(Port::CodeHost, "facts", Item::Null);
    assert!(is_unsent(&late.until_end()));
    std::thread::sleep(HOLD + Duration::from_millis(500));
    assert_eq!(edge.held.now(), 0);
    late.ask(Port::CodeHost, "facts", Item::Null);
    assert!(is_ok(&late.until_end()));
    late.close();
    for c in held {
        c.close();
    }
}

/// A frame begun inside the container's idle bound and finished inside
/// its own bound, past the host's close of a quiet connection, is
/// answered on a connection made anew, never reported maybe sent.
#[test]
fn a_frame_inside_both_bounds_is_asked_on_a_fresh_host_connection() {
    let world = site_world();
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::Cycle));
    c.ask(Port::Identity, "me", Item::Null);
    let end = c.until_end();
    assert!(is_ok(&end), "{end:?}");
    std::thread::sleep(Duration::from_millis(18_500));
    let frame = wire::encode(&Ask {
        port: Port::CodeHostWrites,
        method: "set-draft".into(),
        args: encode(&(ch(50), true)).expect("encodes"),
    });
    c.stream.write_all(&frame[..1]).expect("writes");
    std::thread::sleep(Duration::from_millis(3_000));
    c.stream.write_all(&frame[1..]).expect("writes");
    let end = c.until_end();
    assert!(is_ok(&end), "{end:?}");
    c.close();
}

/// An answer longer than a reply may be is cut by the host, as the
/// container reads one frame and no longer; its connection stays, and the
/// call after it is answered.
#[test]
fn an_answer_past_one_frame_is_cut_and_the_containers_connection_stays() {
    let long = "x".repeat(frame::MAX_FRAME + 1);
    let world = site_world()
        .blueprint(2, |b| b.title("long").body(&long))
        .with_account("pat", p::AccountKind::Person, p::Standing::Write)
        .person("pat", "pat");
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    for who in [Who::Cycle, Who::Person(p::PersonKey::new("pat"))] {
        let mut c = Container::on(edge(served.dir().to_path_buf(), who.clone()));
        let read = |n| encode(&(bp(n), p::Depth::Cut { notes: 0 })).expect("encodes");
        c.ask(Port::Blueprints, "blueprint", read(2));
        let end = c.until_end();
        let cut = Reply::Outcome(Outcome::Unread(p::Unread::Cut), None);
        let got = wire::read_reply(&mut c.heard.as_slice());
        assert_eq!(got, Ok(cut), "{who:?}: {} replies", end.len());
        c.ask(Port::Blueprints, "blueprint", read(1));
        assert!(is_ok(&c.until_end()), "{who:?}");
        c.close();
    }
}

/// A frame whose first byte came while the host connection was still
/// fresh, and whose last came when it was quiet past [`HOLD`], is asked
/// on a new connection, its handle opened again there first.
#[test]
fn a_host_connection_quiet_past_the_hold_carries_no_call() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    c.ask(Port::CodeHost, "facts", Item::Null);
    assert!(is_ok(&c.until_end()));
    std::thread::sleep(HOLD - Duration::from_secs(1));
    let frame = wire::encode(&Ask {
        port: Port::CodeHost,
        method: "facts".into(),
        args: Item::Null,
    });
    c.stream.write_all(&frame[..1]).expect("writes");
    std::thread::sleep(Duration::from_secs(2));
    c.stream.write_all(&frame[1..]).expect("writes");
    assert!(is_ok(&c.until_end()));
    assert_eq!(host.calls("open").len(), 2);
    let handles: Vec<i64> = host
        .calls("facts")
        .iter()
        .filter_map(|b| b.int("handle"))
        .collect();
    assert_eq!(handles, vec![7, 7]);
    c.close();
}

/// Two forge sockets of one supervisor, their edges given one count,
/// hold [`MAX_UPSTREAM`] host connections between them.
#[test]
fn the_edges_of_one_supervisor_share_one_bound() {
    let host = Host::start();
    let held: Arc<Held> = Arc::default();
    let edges: Vec<Arc<Edge>> = (0..2)
        .map(|_| {
            let mut e = edge(host.dir.clone(), Who::Cycle);
            e.held = held.clone();
            Arc::new(e)
        })
        .collect();
    let mut containers = Vec::new();
    let mut answered = 0;
    for n in 0..2 * MAX_UPSTREAM {
        let mut c = Container::of(edges[n % 2].clone());
        c.ask(Port::CodeHost, "facts", Item::Null);
        let end = c.until_end();
        if is_ok(&end) {
            answered += 1;
        } else {
            assert!(is_unsent(&end), "{end:?}");
        }
        containers.push(c);
    }
    assert_eq!(answered, MAX_UPSTREAM);
    assert_eq!(held.now(), MAX_UPSTREAM);
    for c in containers {
        c.close();
    }
    assert_eq!(held.now(), 0);
}

/// A cycle's supervisor rides the cycles' socket alone: an edge set on any
/// other socket of the host, the console's and the others that keep the
/// host's places among them, asks the host nothing, its containers are
/// answered unsent, and its accept loop refuses to start.
#[test]
fn an_edge_rides_the_cycles_socket_and_no_other() {
    let world = site_world();
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let mut on_cycle = Container::on(edge(served.dir().to_path_buf(), Who::Cycle));
    on_cycle.ask(Port::Identity, "me", Item::Null);
    assert!(is_ok(&on_cycle.until_end()), "the cycles' socket answers");
    on_cycle.close();
    let others = [
        Serve::Caller(Socket::Dispatch),
        Serve::Caller(Socket::Console),
        Serve::Caller(Socket::Mcp),
        Serve::Caller(Socket::PluginGate),
        Serve::Agent,
    ];
    for socket in others {
        let mut off = edge(served.dir().to_path_buf(), Who::Cycle);
        off.socket = socket;
        let off = Arc::new(off);
        let mut c = Container::of(off.clone());
        c.ask(Port::Identity, "me", Item::Null);
        let end = c.until_end();
        assert!(is_unsent(&end), "{}: {end:?}", socket.name());
        c.close();
        assert_eq!(off.held.now(), 0, "{}", socket.name());
        let dir = short_dir();
        let listener = UnixListener::bind(dir.join("forge.sock")).expect("binds");
        let stop = Arc::new(AtomicBool::new(true));
        let why = serve(&listener, &off, &stop).expect_err("the loop refuses to start");
        assert_eq!(
            why.kind(),
            std::io::ErrorKind::InvalidInput,
            "{}",
            socket.name()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod lent;
mod links;
mod masked;
mod merged;
mod person;
mod ruled;
mod upstream;
