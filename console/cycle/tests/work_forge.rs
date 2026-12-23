//! A cycle's forge.sock on the served path: while the cycle's container
//! runs, a client of the test stands in for the container's own and writes
//! only the frames `wire::encode` makes, the bytes the container's client
//! writes. Each call rides the cycles' socket as the cycle, by the caller
//! name `forge`, and the cycle's tokens reach no argument, variable, file
//! or log.

mod work;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use tehas_adapter_api::frame::{Body, Item};
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::home::{Home, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_forge_supervise::start;
use tehas_forge_supervise::wire::{self, Ask};
use tehas_ports::fake::{BlueprintsOp, Op, World as FakeWorld};
use tehas_ports::{self as p, Actor, Scope};
use work::{Stand, World};

const TEXT: &str = "Fix it.";

/// The stand-in of the container's client: it writes a frame of
/// `wire::encode` and reads the replies to the call's end.
struct Client(UnixStream);

impl Client {
    fn connect(path: &Path) -> Client {
        let stream = UnixStream::connect(path).expect("forge.sock answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .expect("a timeout");
        Client(stream)
    }

    /// The end of one call: its `{ok}` or its outcome's words.
    fn ask(&mut self, port: Port, method: &str, args: Item) -> Body {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        loop {
            let mut head = [0u8; 4];
            self.0.read_exact(&mut head).expect("a reply");
            let mut bytes = vec![0u8; u32::from_be_bytes(head) as usize];
            self.0.read_exact(&mut bytes).expect("a whole reply");
            let (body, _) = Body::read(&bytes, 0, 0).expect("a body");
            if !body.has("chunk") {
                return body;
            }
        }
    }
}

/// The typed answer of an end, or its outcome word.
fn answered<T: serde::de::DeserializeOwned>(end: &Body) -> Result<T, String> {
    match end.get("ok") {
        Some(item) => {
            let got: p::Got<T> = decode(&item).map_err(|e| format!("{e:?}"))?;
            got.map_err(|o| format!("{o:?}"))
        }
        None => Err(end.text("outcome").unwrap_or("none").to_string()),
    }
}

fn bp(n: u64) -> p::BlueprintNo {
    p::BlueprintNo::new(n).expect("no zero")
}

/// A cycle of #7 started on the served path, its container's run held
/// until `forge.done`, and the socket of its supervisor once it stands.
/// The world stands in a short folder: under a long `$TMPDIR` the path of
/// forge.sock would pass the 107 bytes and the cycle would run without it.
fn running() -> (World, Stand, Child, PathBuf) {
    let w = World::short();
    w.images_off();
    w.app_world("tehas-bot");
    let stand = w.serve(
        FakeWorld::new()
            .named("acme/widget")
            .ticket(7, |t| t.text(TEXT).raw(TEXT)),
    );
    w.record_is("alice", TEXT, &[]);
    w.docker_runs_until(&w.path("forge.done"));
    let mut run = w.sh_spawn(&format!(
        "exec \"{}\" 7 >\"$T/work.out\" 2>&1",
        w.work_cmd().display()
    ));
    let sock = w.state.join("forge/forge.sock");
    let until = Instant::now() + Duration::from_secs(90);
    while UnixStream::connect(&sock).is_err() && Instant::now() < until {
        if run.try_wait().expect("waits").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        UnixStream::connect(&sock).is_ok(),
        "no supervisor listens at {}: {}",
        sock.display(),
        w.read("work.out")
    );
    (w, stand, run, sock)
}

/// The container's run let go, and the cycle waited for.
fn finish(w: &World, mut run: Child) {
    w.touch("forge.done");
    let until = Instant::now() + Duration::from_secs(120);
    while run.try_wait().expect("waits").is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    if run.try_wait().expect("waits").is_none() {
        let _ = run.kill();
        panic!("the cycle did not end: {}", w.read("work.out"));
    }
}

/// The calls the site was asked as forge.sock's caller.
fn forge_calls(stand: &Stand) -> Vec<tehas_ports::fake::Call> {
    stand
        .site
        .asked()
        .into_iter()
        .filter(|c| c.caller.as_str() == "forge")
        .collect()
}

/// A frame of the container is answered `{ok}`: the read went out on the
/// cycles' socket as the cycle, by the caller name `forge`, and the socket
/// is 0600 in a 0700 folder and gone once the cycle ends.
#[test]
fn a_cycles_container_is_answered_on_forge_sock_as_the_cycle() {
    use std::os::unix::fs::PermissionsExt;
    let (w, stand, run, sock) = running();
    let mode = |p: &Path| std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&sock), 0o600);
    assert_eq!(mode(sock.parent().unwrap()), 0o700);
    let mut c = Client::connect(&sock);
    let read = encode(&(bp(7), p::Depth::Cut { notes: 0 })).expect("encodes");
    let end = c.ask(Port::Blueprints, "blueprint", read);
    let got: p::Blueprint = answered(&end).expect("the issue");
    assert_eq!(got.body.trim_end(), TEXT);
    drop(c);
    finish(&w, run);
    let calls = forge_calls(&stand);
    assert!(
        calls
            .iter()
            .any(|c| c.op == Op::Blueprints(BlueprintsOp::Blueprint)),
        "{calls:?}"
    );
    for call in &calls {
        assert_eq!(call.by, Actor::Ours(Scope::Cycle), "{call:?}");
    }
    assert!(
        std::fs::symlink_metadata(&sock).is_err(),
        "the socket is gone"
    );
}

/// Open, edit at the revision the supervisor read, and comment, through
/// the stand-in client: each made on the site as the cycle, and the
/// cycle's tokens reach no argument, variable, file or log of the run.
#[test]
fn a_cycle_opens_edits_and_comments_through_forge_sock_and_its_tokens_stay_in_memory() {
    let (w, stand, run, sock) = running();
    let mut c = Client::connect(&sock);
    let new = p::NewBlueprint {
        title: "A follow-up".to_string(),
        body: p::Body::Text("The body.".to_string()),
        markers: vec![],
    };
    let end = c.ask(
        Port::BlueprintWrites,
        "open-blueprint",
        encode(&(new,)).expect("encodes"),
    );
    let opened: p::Posted<p::BlueprintNo> = answered(&end).expect("opened");
    let n = opened.id;
    let edit = encode(&(
        n,
        Some("A follow-up, renamed"),
        None::<String>,
        p::MarkerEdit::default(),
        p::Revision::new("any"),
    ))
    .expect("encodes");
    let _: p::WebLink = answered(&c.ask(Port::BlueprintWrites, "edit", edit)).expect("edited");
    let comment = encode(&(n, "Done.", Vec::<p::Marker>::new())).expect("encodes");
    let _: p::Posted<p::CommentId> =
        answered(&c.ask(Port::BlueprintWrites, "comment", comment)).expect("commented");
    // The cycle's own issue, which it did not create, it may not edit.
    let edit = encode(&(
        bp(7),
        Some("x"),
        None::<String>,
        p::MarkerEdit::default(),
        p::Revision::new("any"),
    ))
    .expect("encodes");
    let end = c.ask(Port::BlueprintWrites, "edit", edit);
    assert_eq!(end.text("outcome"), Some("forbidden"));
    drop(c);
    finish(&w, run);
    let wrote: Vec<String> = stand
        .world
        .wrote()
        .into_iter()
        .map(|w| match w.what {
            p::Write::OpenBlueprint(_) => "open".to_string(),
            p::Write::EditBlueprint { no, .. } => format!("edit {}", no.get()),
            p::Write::Comment { on, .. } => format!("comment {}", on.get()),
            other => format!("{other:?}"),
        })
        .collect();
    let n = n.get();
    for want in [
        "open".to_string(),
        format!("edit {n}"),
        format!("comment {n}"),
    ] {
        assert!(wrote.contains(&want), "{want} in {wrote:?}");
    }
    let calls = forge_calls(&stand);
    assert!(calls.iter().any(|c| c.write.is_some()), "{calls:?}");
    for call in &calls {
        assert_eq!(call.by, Actor::Ours(Scope::Cycle), "{call:?}");
    }
    // The writes above were lent the App's token (a call lent none is
    // answered signed-out, and none was): it, the cycle's and the lend's are in no
    // argument of docker, no file of the cycle's state and no log.
    let home = Home::new(&w.home);
    for dir in [TokenDir::App, TokenDir::Cycle, TokenDir::Lend] {
        let secret = std::fs::read_to_string(home.token_dir(dir).join("token")).expect("kept");
        let secret = secret.trim();
        assert!(secret.len() > 4, "{dir:?}");
        for (what, text) in [
            ("the recorded calls", all_files(&w.path("calls"))),
            ("state", all_files(&w.state)),
            ("logs", all_files(&w.home.join("logs"))),
            ("output", w.read("work.out")),
        ] {
            assert!(!text.contains(secret), "{dir:?} in {what}");
        }
    }
}

/// Every file under `dir`, at any depth, as text, one after another.
fn all_files(dir: &Path) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let meta = std::fs::symlink_metadata(&p).expect("there");
        if meta.is_dir() {
            out.push_str(&all_files(&p));
        } else if meta.is_file() {
            out.push_str(&String::from_utf8_lossy(
                &std::fs::read(&p).unwrap_or_default(),
            ));
        }
    }
    out
}

/// A cycle that takes no adapter host's ports binds no forge.sock: the
/// folder is mounted and empty, and the cycle runs as it did.
#[test]
fn a_cycle_off_the_served_path_binds_no_socket() {
    let w = World::new("forge-off");
    let r = w.work7();
    assert!(w.state.join("forge").is_dir(), "{}", r.out);
    assert_eq!(std::fs::read_dir(w.state.join("forge")).unwrap().count(), 0);
}

/// The world of the laws that serve forge.sock stands in a short folder:
/// the path the cycle binds forge.sock at fits the 107 bytes a socket
/// binds at.
#[test]
fn a_short_worlds_forge_sock_fits_the_bound() {
    let w = World::short();
    let sock = w.state.join("forge").join(start::SOCKET);
    assert!(
        sock.as_os_str().len() <= start::PATH_MAX,
        "{} is {} bytes, past {}",
        sock.display(),
        sock.as_os_str().len(),
        start::PATH_MAX
    );
}

/// The law above holds with a `$TMPDIR` of 80 bytes, under which a world
/// in `$TMPDIR` passes the bound: it runs again, alone, in a run of this
/// file's laws with that `$TMPDIR`.
#[test]
fn a_short_worlds_forge_sock_fits_the_bound_under_a_tmpdir_of_80_bytes() {
    let base = TestDir::new("tmp80");
    let at = base
        .path()
        .join("t")
        .into_os_string()
        .into_string()
        .unwrap();
    let long = format!("{at}{}", "x".repeat(80usize.saturating_sub(at.len())));
    std::fs::create_dir_all(&long).expect("a folder");
    assert!(long.len() >= 80, "{long}");
    let out = std::process::Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", "a_short_worlds_forge_sock_fits_the_bound"])
        .env("TMPDIR", &long)
        .output()
        .expect("runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(said.contains("1 passed"), "{said}");
}
