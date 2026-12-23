//! The two roads of a cycle's issue writes, the relay's directory and
//! forge.sock, on the cycle's one state of the write rules: one count of
//! 50 across both, one dedupe of an open whose end is not known, and one
//! set of the issues the cycle created.

use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_adapter_api::frame::{Body, Item};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::{Port, Serve, Socket};
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::testdir::TestDir;
use tehas_cycle::relay;
use tehas_forge_supervise::edge::{Edge, Held};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_forge_supervise::rules::{Rules, MAX_WRITES};
use tehas_forge_supervise::start::{self, Running};
use tehas_forge_supervise::wire::{self, Ask};
use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, World};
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

/// The world of the cycle of issue #3: its own issue, and #99 of another.
fn world() -> World {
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
    _served: Served,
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
        let rules = Arc::new(Rules::new(3, false));
        let served = Served::temp(site).expect("served");
        let dir = short_dir();
        let forge_dir = dir.join("forge");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&forge_dir)
            .expect("made");
        let edge = Edge {
            sock_dir: served.dir().to_path_buf(),
            socket: Serve::Caller(Socket::Cycle),
            who: Who::Cycle,
            lender: Arc::new(Lends),
            caller: Caller::new("forge"),
            bot: None,
            bound: Duration::from_secs(30),
            held: Arc::new(Held::default()),
            rules: Some(rules.clone()),
            pin,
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
            _served: served,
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

    fn ask(&mut self, method: &str, args: Item) -> Body {
        let ask = Ask {
            port: Port::BlueprintWrites,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        let mut head = [0u8; 4];
        self.0.read_exact(&mut head).expect("a reply");
        let mut bytes = vec![0u8; u32::from_be_bytes(head) as usize];
        self.0.read_exact(&mut bytes).expect("a whole reply");
        Body::read(&bytes, 0, 0).expect("a body").0
    }

    fn open(&mut self, title: &str) -> Body {
        let new = p::NewBlueprint {
            title: title.to_string(),
            body: p::Body::Text("b".to_string()),
            markers: vec![],
        };
        self.ask("open-blueprint", encode(&(new,)).expect("encodes"))
    }

    fn edit(&mut self, n: u64, title: &str) -> Body {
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

fn opened(end: &Body) -> Result<u64, String> {
    match end.get("ok") {
        Some(item) => {
            let got: p::Got<p::Posted<p::BlueprintNo>> =
                decode(&item).map_err(|e| format!("{e:?}"))?;
            got.map(|p| p.id.get()).map_err(|o| format!("{o:?}"))
        }
        None => Err(format!(
            "{} {}",
            end.text("outcome").unwrap_or("none"),
            end.text(wire::RULE).unwrap_or("")
        )),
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
                assert_eq!(why, "forbidden spent");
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
    assert!(end.get("ok").is_some(), "{end:?}");
    // Neither road may edit an issue the cycle did not create.
    let end = c.edit(99, "x");
    assert_eq!(end.text("outcome"), Some("forbidden"));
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
    assert!(end.get("ok").is_some(), "{end:?}");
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
