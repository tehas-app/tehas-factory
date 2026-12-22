use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tehas_adapter_api::frame::{self, Body, Frame, Item, Kind, PROTOCOL_V};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::{Port, Serve, Socket};
use tehas_adapter_api::typed::{decode, encode};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, AccountId, At, PersonToken, Secret, Token};

use super::*;
use crate::lend::{Lender, Source, Who};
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

fn edge(dir: PathBuf, who: Who) -> Edge {
    Edge {
        sock_dir: dir,
        socket: Serve::Caller(Socket::Cycle),
        who,
        lender: Keys::new(),
        caller: p::Caller::new("forge"),
        bot: None,
        bound: Duration::from_secs(30),
    }
}

/// A host written by hand on `cycle.sock`: every frame it reads is kept,
/// an `open` gets the next handle from 7, a `drop` nothing, a `diff` a
/// renewal question, two chunks and an end, and any other call an
/// answer.
struct Host {
    dir: PathBuf,
    seen: Arc<Mutex<Vec<Frame>>>,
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
        let dir = short_dir();
        let listener = UnixListener::bind(dir.join("cycle.sock")).expect("binds");
        let seen: Arc<Mutex<Vec<Frame>>> = Arc::default();
        let kept = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let kept = kept.clone();
                std::thread::spawn(move || answer(Line { stream, seq: 0 }, &kept));
            }
        });
        Host { dir, seen }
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

fn answer(mut line: Line, kept: &Mutex<Vec<Frame>>) {
    let keep = |f: &Frame| kept.lock().expect("one lock").push(f.clone());
    let mut next = 7;
    while let Some(f) = line.recv() {
        keep(&f);
        if f.kind != Kind::Call {
            continue;
        }
        match f.body.text("method").unwrap_or_default() {
            "open" => {
                line.send(Kind::End, f.call, ok(Item::Int(next)));
                next += 1;
            }
            "drop" => {}
            "diff" => {
                let id = f.body.get("token").and_then(|t| t.get("id").cloned());
                let question = Body::map(vec![
                    ("why".to_string(), Item::Text("token".to_string())),
                    ("id".to_string(), id.unwrap_or(Item::Int(-1))),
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
            _ => line.send(Kind::End, f.call, ok(Item::Text("answered".to_string()))),
        }
    }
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
    assert_eq!(
        end.last().and_then(|b| b.get("ok")),
        Some(Item::Text("answered".to_string()))
    );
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

/// An unlisted call, a merge without the grant and a person's method off
/// the seventeen are refused with nothing asked of the host.
#[test]
fn a_refused_call_asks_the_host_nothing() {
    let host = Host::start();
    let asks: [(Who, Port, &str); 5] = [
        (Who::Cycle, Port::Board, "work-item"),
        (Who::Cycle, Port::CodeHostWrites, "merge-as"),
        (Who::Cycle, Port::CodeHostWrites, "tag"),
        (Who::Turn, Port::BlueprintWrites, "comment"),
        (
            Who::Person(p::PersonKey::new("pat")),
            Port::CodeHost,
            "change",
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
/// merge grant still refuses a merge of a change the cycle did not open.
#[test]
fn through_the_host_an_edit_lands_and_the_hosts_own_merge_check_holds() {
    let world = World::new()
        .blueprint(1, |b| b.title("plan").body("old"))
        .change(50, "work", |c| c.title("work"))
        .change(51, "theirs", |c| c.title("theirs").author("alice"));
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(&world));
    let served = Served::temp(site).expect("served");
    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::Cycle));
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

    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::CycleMerge));
    let head = world.head("theirs").expect("a head");
    let merge =
        encode(&(ch(51), &head, p::MergeHow::Squash, None::<String>, false)).expect("encodes");
    c.ask(Port::CodeHostWrites, "merge-as", merge);
    let end = c.until_end();
    let forbidden = end
        .last()
        .and_then(|b| b.text("outcome").map(str::to_string));
    let answered = end.last().and_then(|b| b.get("ok"));
    let refused = forbidden.as_deref() == Some("forbidden")
        || answered
            .and_then(|a| decode::<p::Did>(&a).ok())
            .is_some_and(|g| g == Err(p::Outcome::Forbidden));
    assert!(refused, "{end:?}");
    c.close();
}
