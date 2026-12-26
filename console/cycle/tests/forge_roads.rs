//! The two roads of a cycle's issue writes, the relay's directory and
//! forge.sock, on the cycle's one state of the write rules: one count of
//! 50 across both, one dedupe of an open whose end is not known, and one
//! set of the issues the cycle created. And tehas-forge, the container's
//! client, on the second road: its words are the relay's where the relay has
//! words for the same end.

mod forge_client;

use std::io::Write;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use forge_client::{data, forge};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::{Port, Serve, Socket};
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::testdir::TestDir;
use tehas_cycle::relay;
use tehas_forge_supervise::edge::{Edge, Held};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_forge_supervise::rules::{Rules, MAX_WRITES};
use tehas_forge_supervise::start::{self, Running};
use tehas_forge_supervise::wire::{self, Ask, Reply};
use tehas_ports::fake::{BlueprintsOp, Clock, FakeSite, Fault, Faulty, Op, World};
use tehas_ports::{self as p, Actor, At, BlueprintWrites, Caller, Secret, Token};

const REPO: &str = "acme/widget";

/// A short folder of the test's own, 0700, not under `$TMPDIR`: the path
/// of forge.sock in it fits the 107 bytes a socket binds at whatever
/// `$TMPDIR` is.
fn short_dir() -> TestDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::short();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("0700");
    dir
}

struct Lends;

impl Lender for Lends {
    fn token(&self, _from: Source) -> Option<Token> {
        let until = At::new(tehas_core::time::now() + 900);
        Some(Token::new(Secret::new("lent".to_string()), until))
    }
}

/// A made-up secret of the environment. The mask reads that once for a process,
/// so it is set before a road of any case stands.
const SECRET: &str = "first-half-4417\nsecond-half-9026";

fn with_secret() {
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| std::env::set_var("MADEUP_SECRET", SECRET));
}

/// The world of the cycle of issue #3: its own issue, and #99 of another.
fn world() -> World {
    with_secret();
    World::new()
        .named(REPO)
        .ticket(3, |t| t.title("the cycle's issue"))
        .blueprint(99, |b| b.title("t").body("b").author("alice"))
}

/// One cycle's two roads on `site`, sharing one state of the rules.
struct Roads {
    relay: PathBuf,
    stop: Arc<AtomicBool>,
    relay_thread: Option<std::thread::JoinHandle<()>>,
    forge: Option<Running>,
    sock: PathBuf,
    _served: Option<Served>,
    _relay_host: Option<Served>,
    rules: Arc<Rules>,
    /// The folder of both roads, removed last.
    _dir: TestDir,
}

impl Roads {
    fn on(site: Arc<dyn p::Site>, relay_site: Arc<dyn p::Site>) -> Roads {
        Roads::held(site, relay_site, Ok(None))
    }

    /// Both roads over adapter hosts of `w`, held to the project pin
    /// `pin` as a cycle's are: the relay through the caller's site, as
    /// the cycle connects it, and forge.sock through its edge.
    fn pinned(w: &World, pin: Result<Option<p::ProjectId>, String>) -> Roads {
        let relay_host = Served::temp(site(w)).expect("served");
        let relay_site =
            tehas_adapter_api::operator::site_at(relay_host.dir(), Socket::Cycle, pin.clone());
        let mut roads = Roads::held(site(w), relay_site, pin);
        roads._relay_host = Some(relay_host);
        roads
    }

    fn held(
        site: Arc<dyn p::Site>,
        relay_site: Arc<dyn p::Site>,
        pin: Result<Option<p::ProjectId>, String>,
    ) -> Roads {
        let served = Served::temp(site).expect("served");
        let sock_dir = served.dir().to_path_buf();
        let mut roads = Roads::beside(sock_dir, relay_site, pin);
        roads._served = Some(served);
        roads
    }

    /// Both roads, forge.sock over the host whose sockets are in `sock_dir`.
    fn beside(
        sock_dir: PathBuf,
        relay_site: Arc<dyn p::Site>,
        pin: Result<Option<p::ProjectId>, String>,
    ) -> Roads {
        let rules = Arc::new(Rules::new(3, false));
        let dir = short_dir();
        let forge_dir = dir.join("forge");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&forge_dir)
            .expect("made");
        let edge = Edge {
            sock_dir,
            socket: Serve::Caller(Socket::Cycle),
            who: Who::Cycle,
            lender: Arc::new(Lends),
            caller: Caller::new("forge"),
            bot: None,
            bound: Duration::from_secs(30),
            held: Arc::new(Held::default()),
            rules: Some(rules.clone()),
            merges: None,
            pin,
            own: Arc::default(),
            read_only: false,
        };
        let listener = start::bind(&forge_dir).expect("binds");
        let sock = forge_dir.join(start::SOCKET);
        let forge = start::serve(listener, edge, sock.clone());
        let relay_dir = dir.join("relay");
        std::fs::create_dir(&relay_dir).expect("made");
        let writes: relay::Writes = Box::new(move |_| {
            relay_site
                .blueprint_writes(&Actor::Ours(p::Scope::Full), Caller::new("relay"))
                .map(|w| w as Box<dyn BlueprintWrites>)
        });
        let via = relay::Via::new(writes, rules.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let (r, s) = (relay_dir.clone(), stop.clone());
        let relay_thread = std::thread::spawn(move || relay::serve_via(&r, REPO, &s, &via));
        Roads {
            relay: relay_dir,
            stop,
            relay_thread: Some(relay_thread),
            forge: Some(forge),
            sock,
            _served: None,
            _relay_host: None,
            rules,
            _dir: dir,
        }
    }

    /// One request of the relay's files, answered: its out, err and rc.
    fn relay(&self, pid: &str, files: &[(&str, &str)]) -> (String, String, String) {
        let req = self.relay.join(format!("req.{pid}"));
        std::fs::create_dir(&req).expect("made");
        for (name, text) in files {
            std::fs::write(req.join(name), text).expect("written");
        }
        std::fs::write(req.join("ready"), "").expect("ready");
        let res = self.relay.join(format!("res.{pid}"));
        let until = Instant::now() + Duration::from_secs(60);
        while !res.join("done").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let read = |f: &str| std::fs::read_to_string(res.join(f)).unwrap_or_default();
        (read("out"), read("err"), read("rc"))
    }

    fn client(&self) -> Client {
        Client::connect(&self.sock)
    }
}

impl Drop for Roads {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(forge) = self.forge.take() {
            forge.end(Instant::now() + Duration::from_secs(5));
        }
        if let Some(t) = self.relay_thread.take() {
            let _ = t.join();
        }
    }
}

/// The stand-in of the container's client: frames of `wire::encode`.
struct Client(UnixStream);

impl Client {
    fn connect(path: &Path) -> Client {
        let stream = UnixStream::connect(path).expect("forge.sock answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .expect("a timeout");
        Client(stream)
    }

    fn ask(&mut self, method: &str, args: Item) -> Reply {
        self.ask_of(Port::BlueprintWrites, method, args)
    }

    fn ask_of(&mut self, port: Port, method: &str, args: Item) -> Reply {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        wire::read_reply(&mut self.0).expect("a reply")
    }

    fn open(&mut self, title: &str) -> Reply {
        let new = p::NewBlueprint {
            title: title.to_string(),
            body: p::Body::Text("b".to_string()),
            markers: vec![],
        };
        self.ask("open-blueprint", encode(&(new,)).expect("encodes"))
    }

    fn edit(&mut self, n: u64, title: &str) -> Reply {
        let args = encode(&(
            p::BlueprintNo::new(n).expect("no zero"),
            Some(title),
            None::<String>,
            p::MarkerEdit::default(),
            p::Revision::new("any"),
        ))
        .expect("encodes");
        self.ask("edit", args)
    }
}

fn opened(end: &Reply) -> Result<u64, String> {
    match end {
        Reply::Answer(item) => {
            let got: p::Got<p::Posted<p::BlueprintNo>> =
                decode(item).map_err(|e| format!("{e:?}"))?;
            got.map(|p| p.id.get()).map_err(|o| format!("{o:?}"))
        }
        other => Err(format!("{other:?}")),
    }
}

fn opens(w: &World) -> usize {
    w.wrote()
        .into_iter()
        .filter(|w| matches!(w.what, p::Write::OpenBlueprint(_)))
        .count()
}

fn site(w: &World) -> Arc<dyn p::Site> {
    Arc::new(FakeSite::new(w))
}

/// 30 opens through the relay and 30 through forge.sock make 50: the count
/// is one, and each road says its own words of the spent count.
#[test]
fn thirty_opens_on_each_road_make_fifty() {
    let w = world();
    let roads = Roads::on(site(&w), site(&w));
    for i in 0..30 {
        let (out, err, rc) = roads.relay(
            &format!("{}", i + 1),
            &[
                ("op", "open"),
                ("title", &format!("relay {i}")),
                ("body", "b"),
            ],
        );
        assert_eq!(rc, "0\n", "{i}: {out} {err}");
    }
    let mut c = roads.client();
    let mut made = 0;
    let mut spent = 0;
    for i in 0..30 {
        match opened(&c.open(&format!("forge {i}"))) {
            Ok(_) => made += 1,
            Err(why) => {
                assert_eq!(why, "Outcome(Forbidden, Some(Spent))");
                spent += 1;
            }
        }
    }
    assert_eq!((made, spent), (20, 10));
    assert_eq!(opens(&w), MAX_WRITES);
    assert_eq!(roads.rules.hold().expect("held").run, MAX_WRITES);
    let (_, err, rc) = roads.relay(
        "99",
        &[("op", "open"), ("title", "one more"), ("body", "b")],
    );
    assert_eq!(rc, "1\n");
    assert!(
        err.contains("has run 50 issue writes for this cycle, its limit"),
        "{err}"
    );
    assert_eq!(opens(&w), MAX_WRITES);
}

/// A host written by hand whose upstream does not know the word of any call:
/// an open of a handle is answered, every other call ends as the host ends it
/// there.
fn host_not_served(dir: &Path) {
    use std::io::Read;
    use tehas_adapter_api::frame::{self, Body, Frame, Kind};
    let cause = tehas_adapter_api::words::Cause::ScopeNotServed.to_string();
    let end = tehas_adapter_api::caller::end_of(&p::Outcome::Forbidden, Some(&cause));
    let path = dir.join("cycle.sock");
    let listener = std::os::unix::net::UnixListener::bind(path).expect("binds");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut seq = 0;
            loop {
                let mut bytes = vec![0u8; 4];
                if stream.read_exact(&mut bytes).is_err() {
                    break;
                }
                let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                bytes.resize(4 + len as usize, 0);
                stream.read_exact(&mut bytes[4..]).expect("a frame");
                let asked = frame::decode(&bytes).expect("decodes");
                let body = match asked.body.text("method") {
                    Some("open") => Body::map(vec![("ok".to_string(), Item::Int(7))]),
                    Some("drop") | None => continue,
                    Some(_) => end.clone(),
                };
                let frame = Frame {
                    v: frame::PROTOCOL_V,
                    seq,
                    call: asked.call,
                    kind: Kind::End,
                    body,
                };
                seq += 1;
                stream.write_all(&frame::encode(&frame)).expect("written");
            }
        }
    });
}

/// More than 50 writes through forge.sock that the upstream refuses for their
/// word are none of the cycle's count: the relay then writes its 50, and no
/// more.
#[test]
fn writes_the_upstream_does_not_serve_leave_the_relay_its_fifty() {
    let w = world();
    let host = short_dir();
    host_not_served(&host);
    let roads = Roads::beside(host.to_path_buf(), site(&w), Ok(None));
    let mut c = roads.client();
    for i in 0..MAX_WRITES + 5 {
        let why = opened(&c.open(&format!("forge {i}"))).expect_err("not served");
        assert_eq!(why, "Outcome(Forbidden, Some(NotServed))", "{i}");
    }
    assert_eq!(roads.rules.hold().expect("held").run, 0);
    for i in 0..=MAX_WRITES {
        let (out, err, rc) = roads.relay(
            &format!("{}", i + 1),
            &[
                ("op", "open"),
                ("title", &format!("relay {i}")),
                ("body", "b"),
            ],
        );
        let want = if i < MAX_WRITES { "0\n" } else { "1\n" };
        assert_eq!(rc, want, "{i}: {out} {err}");
    }
    assert_eq!(opens(&w), MAX_WRITES);
}

/// An open whose end is not known, through either road, holds a second
/// open of its title on the other.
#[test]
fn an_open_whose_end_is_not_known_on_one_road_is_held_on_the_other() {
    // Through the relay first: its open times out, maybe sent.
    let w = world();
    let faulty = Faulty::new(FakeSite::new(&w))
        .on(
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        )
        .times(1);
    let roads = Roads::on(site(&w), Arc::new(faulty));
    let (_, err, rc) = roads.relay(
        "1",
        &[("op", "open"), ("title", "A new issue"), ("body", "b")],
    );
    assert_eq!(rc, "1\n");
    assert!(err.contains("its end is not known"), "{err}");
    // The rules' answer of a write, as the host types it.
    let end = roads.client().open("A new issue");
    assert_eq!(opened(&end), Err("Refused(Exists)".to_string()), "{end:?}");
    assert_eq!(opens(&w), 0);
    drop(roads);

    // Through forge.sock first.
    let w = world();
    let faulty = Faulty::new(FakeSite::new(&w))
        .on(
            Op::Blueprints(BlueprintsOp::Open),
            Fault::TimeoutMaybe { applied: false },
        )
        .times(1);
    let roads = Roads::on(Arc::new(faulty), site(&w));
    let end = roads.client().open("A new issue");
    let why = opened(&end).expect_err("not known");
    assert!(
        why.contains("Unavailable") && why.contains("Maybe"),
        "{why}"
    );
    let (_, err, rc) = roads.relay(
        "1",
        &[("op", "open"), ("title", "A new issue"), ("body", "b")],
    );
    assert_eq!(rc, "1\n");
    assert!(
        err.contains("an earlier open of this title may have opened the issue"),
        "{err}"
    );
    assert_eq!(opens(&w), 0);
}

/// The secret in an agent's words: with each line end, and in pasted JSON.
fn words_with_secret() -> [String; 3] {
    ["\n", "\r\n", r"\n"].map(|end| format!("login {} refused", SECRET.replace('\n', end)))
}

/// What `w` was asked to write holds the masked words `times` times and
/// nothing of the secret.
fn wrote_masked(w: &World, times: usize) {
    let wrote = format!("{:?}", w.wrote());
    for piece in ["first-h", "4417", "second-h", "9026"] {
        assert!(!wrote.contains(piece), "{piece} is in {wrote}");
    }
    let masked = wrote.matches("login *** refused").count();
    assert_eq!(masked, times, "{wrote}");
}

/// Each text a cycle's agent sends through the relay.
#[test]
fn a_secret_of_two_lines_goes_out_masked_through_the_relay() {
    for words in words_with_secret() {
        let w = world();
        let roads = Roads::on(site(&w), site(&w));
        let ask = |pid: &str, files: &[(&str, &str)]| {
            let (out, err, rc) = roads.relay(pid, files);
            assert_eq!(rc, "0\n", "{out} {err}");
            out.trim()
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_string()
        };
        let no = ask("1", &[("op", "open"), ("title", &words), ("body", &words)]);
        ask(
            "2",
            &[
                ("op", "edit"),
                ("no", &no),
                ("title", &words),
                ("body", &words),
            ],
        );
        ask("3", &[("op", "comment"), ("no", "3"), ("body", &words)]);
        wrote_masked(&w, 5);
    }
}

/// And each text sent through forge.sock, a pull request's among them.
#[test]
fn a_secret_of_two_lines_goes_out_masked_through_forge_sock() {
    for words in words_with_secret() {
        let w = world().change(4, "old", |c| c).change(5, "work", |c| {
            c.state(p::ChangeState::Closed { at: p::At::new(5) })
        });
        let roads = Roads::on(site(&w), site(&w));
        let mut c = roads.client();
        let new = p::NewBlueprint {
            title: words.clone(),
            body: p::Body::Text(words.clone()),
            markers: vec![],
        };
        let end = c.ask("open-blueprint", encode(&(new,)).expect("encodes"));
        let no = p::BlueprintNo::new(opened(&end).expect("opened")).expect("no zero");
        let (text, none) = (Some(words.clone()), p::MarkerEdit::default());
        let edit = (
            no,
            text.clone(),
            text.clone(),
            none.clone(),
            p::Revision::new("any"),
        );
        let said = (no, words.clone(), Vec::<p::Marker>::new());
        let pull = p::NewChange {
            head: p::Branch::new("work").expect("a branch"),
            base: p::Branch::new("main").expect("a branch"),
            title: words.clone(),
            body: p::Body::Text(words.clone()),
            draft: true,
            closes: vec![],
        };
        let four = p::ChangeNo::new(4).expect("no zero");
        for (port, method, args) in [
            (Port::BlueprintWrites, "edit", encode(&edit)),
            (Port::BlueprintWrites, "comment", encode(&said)),
            (Port::CodeHostWrites, "open-change", encode(&(pull,))),
            (
                Port::CodeHostWrites,
                "edit-change",
                encode(&(four, text.clone(), text, none)),
            ),
            (
                Port::CodeHostWrites,
                "comment-change",
                encode(&(four, words.clone(), Vec::<p::Marker>::new())),
            ),
        ] {
            let end = c.ask_of(port, method, args.expect("encodes"));
            assert!(matches!(end, Reply::Answer(_)), "{method}: {end:?}");
        }
        wrote_masked(&w, 10);
    }
}

/// An open with a secret in it whose answer was lost is found again by its
/// posted title and body, through either road.
#[test]
fn a_masked_open_whose_answer_was_lost_is_found() {
    // The issue is made after the ask, as the host's clock has it.
    let clock = || Clock::following(|| p::At::new(tehas_core::time::now()));
    let lost = |w: &World| -> Arc<dyn p::Site> {
        let fault = Fault::TimeoutMaybe { applied: true };
        let site = Faulty::new(FakeSite::new(w));
        Arc::new(site.on(Op::Blueprints(BlueprintsOp::Open), fault).times(1))
    };
    for words in words_with_secret() {
        let w = world().on_clock(clock());
        let roads = Roads::on(site(&w), lost(&w));
        let (out, err, rc) =
            roads.relay("1", &[("op", "open"), ("title", &words), ("body", &words)]);
        assert_eq!(rc, "0\n", "{out} {err}");
        assert_eq!(opens(&w), 1);

        let w = world().on_clock(clock());
        let roads = Roads::on(lost(&w), site(&w));
        let end = roads.client().open(&words);
        assert!(opened(&end).is_ok(), "{end:?}");
        assert_eq!(opens(&w), 1);
    }
}

/// An issue one road created the other may edit and comment on.
#[test]
fn an_issue_one_road_created_the_other_may_edit() {
    let w = world();
    let roads = Roads::on(site(&w), site(&w));
    let mut c = roads.client();
    let n = opened(&c.open("Through forge.sock")).expect("opened");
    let no = n.to_string();
    let (out, err, rc) = roads.relay("1", &[("op", "edit"), ("no", &no), ("title", "edited")]);
    assert_eq!(rc, "0\n", "{out} {err}");
    let (out, err, rc) = roads.relay("2", &[("op", "comment"), ("no", &no), ("body", "hi")]);
    assert_eq!(rc, "0\n", "{out} {err}");

    let (out, err, rc) = roads.relay(
        "3",
        &[
            ("op", "open"),
            ("title", "Through the relay"),
            ("body", "b"),
        ],
    );
    assert_eq!(rc, "0\n", "{out} {err}");
    let m: u64 = out
        .trim()
        .rsplit('/')
        .next()
        .and_then(|n| n.parse().ok())
        .expect("the link names its number");
    let end = c.edit(m, "edited too");
    assert!(matches!(end, Reply::Answer(_)), "{end:?}");
    // Neither road may edit an issue the cycle did not create.
    let end = c.edit(99, "x");
    assert!(
        matches!(end, Reply::Outcome(p::Outcome::Forbidden, _)),
        "{end:?}"
    );
    let (_, err, rc) = roads.relay("4", &[("op", "edit"), ("no", "99"), ("title", "x")]);
    assert_eq!(rc, "1\n");
    assert!(
        err.contains("edits only issues this cycle created"),
        "{err}"
    );
    let edits: Vec<u64> = w
        .wrote()
        .into_iter()
        .filter_map(|w| match w.what {
            p::Write::EditBlueprint { no, .. } => Some(no.get()),
            _ => None,
        })
        .collect();
    assert_eq!(edits, [n, m]);
}

/// The project deleted and made again under its name: the relay's write
/// is refused by the pin, and so is forge.sock's, nothing opened.
#[test]
fn a_project_made_again_is_written_on_neither_road() {
    let w = world();
    let roads = Roads::pinned(&w, Ok(Some(w.project_id())));
    w.made_again();
    let (out, err, rc) = roads.relay(
        "1",
        &[("op", "open"), ("title", "via the relay"), ("body", "b")],
    );
    assert_eq!(rc, "1\n", "{out} {err}");
    assert_eq!(opens(&w), 0);
    let end = roads.client().open("via forge");
    assert_eq!(
        opened(&end),
        Err("Unread(Inconsistent)".to_string()),
        "forge.sock wrote to a project made again: {end:?}, opens {}",
        opens(&w)
    );
    assert!(w.wrote().is_empty(), "{:?}", w.wrote());
}

/// A project whose id is the one on record is written on both roads, a
/// second write on the same connection among them.
#[test]
fn the_project_on_record_is_written_on_both_roads() {
    let w = world();
    let roads = Roads::pinned(&w, Ok(Some(w.project_id())));
    let (out, err, rc) = roads.relay(
        "1",
        &[("op", "open"), ("title", "via the relay"), ("body", "b")],
    );
    assert_eq!(rc, "0\n", "{out} {err}");
    let mut c = roads.client();
    let n = opened(&c.open("via forge")).expect("opened");
    let end = c.edit(n, "edited");
    assert!(matches!(end, Reply::Answer(_)), "{end:?}");
    assert_eq!(opens(&w), 2);
}

/// A home with no id on record pins nothing on either road, a project
/// made again written on both; a record that cannot be read writes on
/// neither.
#[test]
fn with_no_id_on_record_both_roads_write_and_with_an_unread_record_neither() {
    let w = world();
    let roads = Roads::pinned(&w, Ok(None));
    w.made_again();
    let (out, err, rc) = roads.relay(
        "1",
        &[("op", "open"), ("title", "via the relay"), ("body", "b")],
    );
    assert_eq!(rc, "0\n", "{out} {err}");
    opened(&roads.client().open("via forge")).expect("opened");
    assert_eq!(opens(&w), 2);
    drop(roads);

    let w = world();
    let roads = Roads::pinned(&w, Err("the store did not answer".to_string()));
    let (out, err, rc) = roads.relay(
        "1",
        &[("op", "open"), ("title", "via the relay"), ("body", "b")],
    );
    assert_eq!(rc, "1\n", "{out} {err}");
    let end = roads.client().open("via forge");
    assert_eq!(
        opened(&end),
        Err("Unread(Inconsistent)".to_string()),
        "{end:?}"
    );
    assert!(w.wrote().is_empty(), "{:?}", w.wrote());
}

/// What a run of tehas-forge or the relay said after its own name, with its
/// status.
fn words(said: &str, before: &str) -> String {
    // The relay's file of a refusal has no line end of its own.
    let line = said.strip_suffix('\n').unwrap_or(said);
    assert_eq!(line.lines().count(), 1, "{said:?}");
    let words = line.strip_prefix(before);
    words
        .unwrap_or_else(|| panic!("{line:?} does not begin {before:?}"))
        .to_string()
}

const RELAY: &str = "tehas: the relay ";

/// The site whose first call of `op` runs out of time, maybe sent.
fn maybe(w: &World, op: BlueprintsOp) -> Arc<dyn p::Site> {
    let fault = Fault::TimeoutMaybe { applied: false };
    Arc::new(
        Faulty::new(FakeSite::new(w))
            .on(Op::Blueprints(op), fault)
            .times(1),
    )
}

const OPEN: &str = "blueprint create --title A --body-file -";

/// An open whose end is not known, and a second one held: tehas-forge's
/// status for each, and the relay's own words.
#[test]
fn tehas_forge_says_an_unknown_open_and_a_held_one_in_the_relays_words() {
    let w = world();
    let roads = Roads::on(maybe(&w, BlueprintsOp::Open), maybe(&w, BlueprintsOp::Open));
    let (status, out, err) = forge(&roads.sock, OPEN, &[], "b");
    assert_eq!((status, out.as_str()), (7, ""), "{err}");
    let unknown = words(
        &err,
        "tehas-forge: blueprint create: unavailable maybe-sent timeout: ",
    );
    let (status, out, err) = forge(&roads.sock, OPEN, &[], "b");
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
    let held = words(&err, "tehas-forge: blueprint create: refused exists: ");

    // The relay's, of another title on the same state and then of A.
    let open = |pid, title| {
        let (_, err, rc) = roads.relay(pid, &[("op", "open"), ("title", title), ("body", "b")]);
        assert_eq!(rc, "1\n");
        words(&err, RELAY)
    };
    assert_eq!(open("1", "B"), unknown);
    assert_eq!(open("2", "A"), held);
    assert_eq!(opens(&w), 0);
}

/// A comment and an edit whose ends are not known, and what the cycle's
/// scope refuses, in the relay's words. The relay names the cycle's issue,
/// which no reply on forge.sock carries.
#[test]
fn tehas_forge_says_an_unknown_comment_and_the_scope_in_the_relays_words() {
    let w = world();
    for (op, verb) in [
        (BlueprintsOp::Comment, "comment"),
        (BlueprintsOp::Edit, "edit"),
    ] {
        let roads = Roads::on(maybe(&w, op), maybe(&w, op));
        let made: p::Posted<p::BlueprintNo> = data(forge(&roads.sock, OPEN, &[], "b"));
        let n = made.id.get().to_string();
        let line = format!("blueprint {verb} {n} --body-file -");
        let (status, out, err) = forge(&roads.sock, &line, &[], "x");
        assert_eq!((status, out.as_str()), (7, ""), "{err}");
        let ours = words(
            &err,
            &format!("tehas-forge: blueprint {verb}: unavailable maybe-sent timeout: "),
        );
        let (_, err, rc) = roads.relay("1", &[("op", verb), ("no", &n), ("body", "x")]);
        assert_eq!(rc, "1\n");
        assert_eq!(ours, words(&err, RELAY));

        let line = format!("blueprint {verb} 99 --body-file -");
        let (status, _, err) = forge(&roads.sock, &line, &[], "x");
        assert_eq!(status, 9, "{err}");
        let ours = words(
            &err,
            &format!("tehas-forge: blueprint {verb}: forbidden {verb}-scope: "),
        );
        let (_, err, rc) = roads.relay("2", &[("op", verb), ("no", "99"), ("body", "x")]);
        assert_eq!(rc, "1\n");
        let relays = words(&err, RELAY).replace("issue #3", "own issue");
        assert_eq!(ours, relays);
    }
}

/// The rest of the relay's words: a write whose time went, which no test
/// can wait for, and a read-only run. The spent count's are ours: it counts
/// a change's writes on this road, where the relay's words name issues.
#[test]
fn tehas_forge_has_the_relays_words_for_a_late_and_a_read_only_write() {
    use tehas_forge::exit::{End, Form};
    use tehas_forge::words::{words, Call};
    use tehas_forge_supervise::rules::Why;
    let relay = include_str!("../src/relay.rs");
    for why in [Why::Late, Why::ReadOnly] {
        for method in ["open-blueprint", "edit", "comment"] {
            let call = Call {
                port: Port::BlueprintWrites,
                method,
                no: Some(3),
            };
            let end = End::Outcome {
                outcome: why.outcome(),
                cause: why.cause(),
                form: Form::Frame,
            };
            let ours = words(&call, &end);
            assert!(relay.contains(&format!("no(\"{ours}\")")), "{ours}");
        }
    }
    let w = world();
    let roads = Roads::on(site(&w), site(&w));
    roads.rules.hold().expect("held").run = MAX_WRITES;
    let (status, _, err) = forge(&roads.sock, OPEN, &[], "b");
    assert_eq!(status, 9);
    assert_eq!(
        err,
        "tehas-forge: blueprint create: forbidden spent: this cycle has made its 50 writes, its limit; nothing was written\n"
    );
    assert_eq!(opens(&w), 0);
}

/// The pin's refusal of a cycle's open comes typed in an answer, as an open
/// whose end is not known; a second one is held. Nothing is written.
#[test]
fn tehas_forge_opens_nothing_in_a_project_made_again() {
    let w = world();
    let roads = Roads::pinned(&w, Ok(Some(w.project_id())));
    w.made_again();
    let (status, out, err) = forge(&roads.sock, OPEN, &[], "b");
    assert_eq!((status, out.as_str()), (5, ""));
    assert_eq!(
        err,
        "tehas-forge: blueprint create: unread inconsistent: may have opened the issue, and its end is not known: the answer does not agree with itself. Look through the open issues for its title before you ask again\n"
    );
    let (status, _, err) = forge(&roads.sock, OPEN, &[], "b");
    assert_eq!(status, 1, "{err}");
    assert!(w.wrote().is_empty(), "{:?}", w.wrote());
}
