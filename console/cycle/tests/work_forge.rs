//! A cycle's forge.sock on the served path: while the cycle's container
//! runs, a client of the test stands in for the container's own and writes
//! only the frames `wire::encode` makes, the bytes the container's client
//! writes. Each call rides the cycles' socket as the cycle, by the caller
//! name `forge`, and the cycle's tokens reach no argument, variable, file
//! or log.

mod forge_client;
mod work;

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Arc;
use std::time::{Duration, Instant};

use forge_client::{data, forge};
use tehas_adapter_api::credential::{end_app, Args, CredentialHost, Method};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::credit::GrantLabel;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::read_only;
use tehas_core::testdir::TestDir;
use tehas_forge_supervise::start;
use tehas_forge_supervise::wire::{self, Ask, Reply};
use tehas_ports::fake::{BlueprintsOp, CodeHostOp, Fault, Op, World as FakeWorld};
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

    /// The end of one call.
    fn ask(&mut self, port: Port, method: &str, args: Item) -> Reply {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        loop {
            match wire::read_reply(&mut self.0).expect("a reply") {
                Reply::Chunk(_) => {}
                end => return end,
            }
        }
    }
}

/// The typed answer of an end, or the end in words.
fn answered<T: serde::de::DeserializeOwned>(end: &Reply) -> Result<T, String> {
    match end {
        Reply::Answer(item) => {
            let got: p::Got<T> = decode(item).map_err(|e| format!("{e:?}"))?;
            got.map_err(|o| format!("{o:?}"))
        }
        other => Err(format!("{other:?}")),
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
    running_on(|_| {})
}

/// As [`running`], the world set by `set` before the cycle starts.
fn running_on(set: impl FnOnce(&World)) -> (World, Stand, Child, PathBuf) {
    running_beside(|w, _| set(w))
}

/// As [`running_on`], with the site the world serves.
fn running_beside(set: impl FnOnce(&World, &Stand)) -> (World, Stand, Child, PathBuf) {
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
    set(&w, &stand);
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

/// The image of `w` has the switch and its token command lends a container's
/// calls their token: nothing but the missing socket is against tehas-forge.
fn serves_tehas_forge(w: &World) {
    std::fs::write(w.path("image.gh"), "0").expect("written");
    let own = w.path("console-bin");
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *--lend) echo ghs_lend; exit 0 ;; esac\nexec '{}' \"$@\"\n",
        own.display()
    );
    tehas_core::testing::write_exe(w.path("lends"), text).expect("written");
    w.env_always("TEHAS_CONSOLE_CMD", &w.path("lends").to_string_lossy());
}

/// The instance set to read-only, its kept tokens marked as made for that.
fn read_only_instance(w: &World) {
    w.minimal(&["TEHAS_WORK_IMAGES=0", "TEHAS_READ_ONLY=1"]);
    for dir in [TokenDir::App, TokenDir::Cycle, TokenDir::Lend] {
        let mark = Home::new(&w.home).token_dir(dir).join("token.read-only");
        std::fs::write(mark, "").expect("written");
    }
}

/// The variable of `gh` a cycle's container was given, and the line kept for
/// the status, if any.
fn gh_given(w: &World) -> (Vec<String>, Option<String>) {
    assert!(!w.cycle_args().is_empty(), "no container ran");
    let mut given = w.after("-e");
    given.retain(|e| e.starts_with("TEHAS_GH"));
    let kept = std::fs::read_to_string(Home::new(&w.home).state(State::ContainerGh)).ok();
    (given, kept)
}

/// Where no forge.sock stands the container keeps the kit's `gh`, whatever its
/// image and the App would serve: tehas-forge has no other road. The image is
/// not even asked, and the log has no line of it. The status has one, in place
/// of what an older start found. Once on a cycle off the served path, and once
/// where the socket's path is past its bound.
#[test]
fn a_cycle_with_no_forge_sock_keeps_the_kits_gh() {
    for served in [false, true] {
        let w = match served {
            true => World::new(&"no-forge-sock-".repeat(8)),
            false => World::new("no-forge-sock"),
        };
        w.images_off();
        w.app_world("tehas-bot");
        let site = FakeWorld::new()
            .named("acme/widget")
            .ticket(7, |t| t.text(TEXT).raw(TEXT));
        let _stand = served.then(|| w.serve(site));
        if served {
            w.record_is("alice", TEXT, &[]);
        }
        serves_tehas_forge(&w);
        let status = Home::new(&w.home).state(State::ContainerGh);
        std::fs::create_dir_all(status.parent().expect("a folder")).expect("made");
        std::fs::write(&status, "{\"at\":\"then\",\"line\":\"an older one\"}\n").expect("kept");
        let r = w.work7();
        let said = r.out.contains("forge.sock is not served");
        assert_eq!(said, served, "{}", r.out);
        let (given, kept) = gh_given(&w);
        assert_eq!(given, [""; 0], "{}", r.out);
        let kept = kept.expect("kept for the status");
        assert!(kept.contains("forge.sock was not served"), "{kept}");
        assert!(!kept.contains("an older one"), "{kept}");
        assert!(!r.out.contains("gh in the container"), "{}", r.out);
        assert!(!all_files(&w.path("calls")).contains("cli-switch"));
    }
}

/// A start asks the adapter's component, as the cycle's own call and by the
/// caller name `forge`, for a read that came with the merge a cycle may ask. One
/// that does not serve it leaves the container the kit's `gh`, and so does one
/// that gives no answer.
#[test]
fn a_component_that_cannot_merge_for_a_cycle_keeps_the_kits_gh() {
    let ways = Op::CodeHost(CodeHostOp::MergeWays);
    for (fault, says) in [
        (None, None),
        (
            Some(Fault::Refused(p::Refusal::Unsupported)),
            Some("does not say how a cycle may merge, as one made for an older interface"),
        ),
        (Some(Fault::Timeout), Some("is not known (")),
    ] {
        let mut stand = None;
        let (w, _older, run, _) = running_on(|w| {
            serves_tehas_forge(w);
            let site = FakeWorld::new()
                .named("acme/widget")
                .ticket(7, |t| t.text(TEXT).raw(TEXT));
            stand = Some(w.serve_with(site, |f| match fault {
                Some(fault) => f.on(ways, fault),
                None => f,
            }));
        });
        finish(&w, run);
        let out = w.read("work.out");
        let (given, kept) = gh_given(&w);
        let asked = forge_calls(&stand.expect("served"));
        let asked: Vec<_> = asked.iter().filter(|c| c.op == ways).collect();
        assert!(!asked.is_empty(), "{out}");
        for call in asked {
            assert_eq!(call.by, Actor::Ours(Scope::Cycle), "{call:?}");
        }
        match says {
            None => assert_eq!(
                (given, kept),
                (vec!["TEHAS_GH=forge".into()], None),
                "{out}"
            ),
            Some(says) => {
                assert_eq!(given, [""; 0], "{out}");
                assert!(out.contains(says), "{out}");
                assert!(kept.expect("kept for the status").contains(says), "{says}");
            }
        }
    }
}

/// On a read-only instance no merge is served, so the start does not ask for one:
/// a component that would not say how leaves the container tehas-forge.
#[test]
fn a_read_only_start_asks_nothing_of_a_merge() {
    let ways = Op::CodeHost(CodeHostOp::MergeWays);
    let mut stand = None;
    let (w, _older, run, _) = running_on(|w| {
        read_only_instance(w);
        serves_tehas_forge(w);
        let site = FakeWorld::new()
            .named("acme/widget")
            .ticket(7, |t| t.text(TEXT).raw(TEXT));
        let fault = Fault::Refused(p::Refusal::Unsupported);
        stand = Some(w.serve_with(site, |f| f.on(ways, fault)));
    });
    finish(&w, run);
    let out = w.read("work.out");
    let asked = forge_calls(&stand.expect("served"));
    assert!(asked.iter().all(|c| c.op != ways), "{asked:?}");
    let told = w.after("-e");
    assert!(told.iter().any(|e| e == "TEHAS_READ_ONLY=1"), "{told:?}");
    assert_eq!(gh_given(&w), (vec!["TEHAS_GH=forge".into()], None), "{out}");
}

/// The host of an upstream, for what it answers of the App alone.
struct Gateway(p::AppFacts);

impl CredentialHost for Gateway {
    fn credential(
        &self,
        _: Socket,
        method: Method,
        _: &Args,
        _: Option<&str>,
        _: Option<p::At>,
        _: &Desk,
    ) -> Result<Item, p::Outcome> {
        match method {
            Method::App => Ok(end_app(&self.0)),
            _ => Err(p::Outcome::Forbidden),
        }
    }
}

/// A whole start behind an upstream asks the upstream's host of its App, on
/// the cycles' socket, and gives the container the `gh` that answer allows:
/// tehas-forge where the words are known and the App lacks nothing, and else
/// the kit's, with the reason in the log and kept for the status. No token is
/// asked for the answer.
#[test]
fn a_start_behind_an_upstream_takes_the_gh_its_app_allows() {
    let all = tehas_adapter_api::stamp::lent(false);
    for (words, lacks, says) in [
        (true, None, None),
        (
            true,
            Some("checks"),
            Some("lacks checks read; give the App"),
        ),
        (false, None, Some("does not know the words")),
    ] {
        let login = p::Login::new("tehas-bot[bot]");
        let mut bot = p::Account::new(p::Realm::CodeHost, login, p::AccountKind::Bot);
        bot.id = Some(p::AccountId::new("1"));
        let grants = all.iter().filter(|(name, _)| Some(*name) != lacks);
        let grants = grants.map(|(n, l)| (n.to_string(), l.to_string()));
        let mut facts = p::AppFacts::new(bot, grants.collect(), vec![]);
        facts.here = true;
        facts.container_words = words;

        let dir = TestDir::short();
        let own = std::os::unix::fs::PermissionsExt::from_mode(0o700);
        std::fs::set_permissions(&dir, own).expect("0700");
        let mut host = None;
        let (w, _stand, run, _) = running_beside(|w, stand| {
            behind_an_upstream(w);
            serves_tehas_forge(w);
            let site = stand.site.clone();
            let make = move |_: &Desk| site.clone() as Arc<dyn p::Site>;
            let served = Served::start_crediting(&dir, make, Arc::new(Gateway(facts)));
            let served = served.expect("the sockets bind");
            let (name, at) = served.env();
            w.env(name, &at.to_string_lossy());
            host = Some(served);
        });
        finish(&w, run);
        drop(host);
        let out = w.read("work.out");
        let (given, kept) = gh_given(&w);
        let warns = out.matches("tehas work: WARN: gh in the container").count();
        match says {
            None => {
                assert_eq!((given, warns), (vec!["TEHAS_GH=forge".into()], 0), "{out}");
                assert_eq!(kept, None);
            }
            Some(says) => {
                assert_eq!((given, warns), (vec![], 1), "{out}");
                assert!(out.contains(says), "{says}: {out}");
                assert!(kept.expect("kept for the status").contains(says));
            }
        }
        assert!(!all_files(&w.path("calls")).contains("--lend"), "{out}");
    }
}

/// On a read-only instance the pull request a cycle asked to open is written
/// nowhere but in the host's own home, where the status reads it: the start
/// gives its supervisor the home to keep it in. The one an earlier start asked
/// is gone before this one can ask, and its own stays whether the poll records
/// the start before the cycle asks or after.
#[test]
fn the_pull_request_a_read_only_cycle_asked_reaches_the_status() {
    let (w, stand, run, sock) = running_on(|w| {
        read_only_instance(w);
        read_only::keep_change(&w.home, 7, ["Of the start before", "b", ""]).expect("kept");
    });
    let work = w.ws.to_string_lossy().into_owned();
    let work = work.strip_suffix("-7").expect("the workspace of #7");
    let record = || read_only::record(&w.home, 7, "cycle", "2026-12-01T10:00:00Z").expect("kept");
    let change = || read_only::results(&w.home, work).expect("reads")[0]["change"].clone();
    record();
    assert_eq!(change(), serde_json::Value::Null, "of the start before");
    let branch = |name: &str| p::Branch::new(name).expect("a branch");
    let new = p::NewChange {
        head: branch("feature/issue-7"),
        base: branch("main"),
        title: "Fix it".to_string(),
        body: p::Body::Text("The body.".to_string()),
        draft: false,
        closes: vec![],
    };
    let args = encode(&(&new,)).expect("encodes");
    let end = Client::connect(&sock).ask(Port::CodeHostWrites, "open-change", args);
    let refused = p::Outcome::Refused(p::Refusal::ReadOnly);
    assert!(
        matches!(&end, Reply::Outcome(o, _) if *o == refused),
        "{end:?}"
    );
    finish(&w, run);
    let opened = |w: &p::fake::Wrote| matches!(w.what, p::Write::OpenChange(_));
    assert!(!stand.world.wrote().iter().any(opened));

    let own = change();
    assert_eq!(own["title"], "Fix it");
    assert_eq!(own["branch"], "feature/issue-7");
    // A poll that was slow writes the record only now.
    let kept = Home::new(&w.home).state(State::ReadOnly).join("7.json");
    std::fs::remove_file(kept).expect("the record");
    record();
    assert_eq!(change(), own);
}

/// The one variable a cycle's container has of its `gh`, where the image has
/// the switch; else none, and the log and the home say why once. An App that
/// lacks a read says so with the token command's status 4.
#[test]
fn a_cycles_gh_is_tehas_forge_where_the_image_and_the_app_serve_it() {
    let console = |own: &str, lend: &str| {
        format!("#!/bin/sh\ncase \"$*\" in *--lend) {lend} ;; esac\nexec '{own}' \"$@\"\n")
    };
    let lacks =
        "echo 'tehas: the installation lacks checks read, so no token with it is lent' >&2; exit 4";
    for (gh, lend, says) in [
        ("0", "echo ghs_lend; exit 0", None),
        ("3", "echo ghs_lend; exit 0", Some("has no switch for it")),
        (
            "4",
            "echo ghs_lend; exit 0",
            Some("has a gh of its own first"),
        ),
        (
            "125",
            "echo ghs_lend; exit 0",
            Some("could not be asked for its gh"),
        ),
        ("0", lacks, Some("lacks checks read")),
    ] {
        let (w, _stand, run, _) = running_on(|w| {
            std::fs::write(w.path("image.gh"), gh).expect("written");
            tehas_core::testing::write_exe(
                w.path("lends"),
                console(&w.path("console-bin").to_string_lossy(), lend),
            )
            .expect("written");
            w.env_always("TEHAS_CONSOLE_CMD", &w.path("lends").to_string_lossy());
        });
        finish(&w, run);
        let given = w.after("-e");
        let given = given.iter().filter(|e| e.contains("TEHAS_GH")).count();
        let out = w.read("work.out");
        let kept = std::fs::read_to_string(Home::new(&w.home).state(State::ContainerGh));
        let warns = out.lines().filter(|l| l.starts_with("tehas work: WARN: "));
        match says {
            None => {
                assert_eq!((given, warns.count()), (1, 0), "{gh}: {out}");
                assert!(w.after("-e").contains(&"TEHAS_GH=forge".to_string()));
                assert!(kept.is_err(), "nothing is kept for the status");
            }
            Some(says) => {
                assert_eq!((given, warns.count()), (0, 1), "{gh}: {out}");
                assert!(out.contains(says), "{gh}: {out}");
                assert!(kept.expect("kept for the status").contains(says));
            }
        }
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
    assert!(
        matches!(end, Reply::Outcome(p::Outcome::Forbidden, _)),
        "{end:?}"
    );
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

const NO_MERGE: &str = tehas_core::sandbox::NO_MERGE;

/// The approval `record_is` puts on record, as the site has it: alice's label
/// on issue 7, which the factory took off as it began.
fn approved_on_site(w: &World, stand: &Stand) {
    let ready = p::Mark::Act(p::Act::Approve);
    let given = work::epoch("2026-10-14T00:00:00Z");
    let event = |what: p::Happened, login: &str, kind: p::AccountKind, at: i64, id: &str| {
        let mut e = p::TicketEvent::new(what);
        let mut by = p::Account::new(p::Realm::CodeHost, p::Login::new(login), kind);
        by.id = Some(p::AccountId::new(work::uid(login).to_string()));
        e.by = Some(by);
        e.at = Some(p::At::new(at));
        e.mark_id = Some(p::MarkId::new("LA_act:approve"));
        e.event_id = Some(p::EventId::new(id));
        e
    };
    let (person, ours) = (p::AccountKind::Person, p::AccountKind::Ours);
    let on = p::Happened::Marked(ready.clone());
    let on = event(on, "alice", person, given, "LE_1");
    let off = p::Happened::Unmarked(ready.clone());
    let off = event(off, "tehas-bot", ours, given + 5, "LE_2");
    let world = stand.world.clone();
    let world = world.ticket(7, |t| t.seeded(on).seeded(off));
    // The site knows a label by an item that carries it.
    let _ = world.ticket(900, |t| t.title("Old").mark(ready));
    let pins = Home::new(&w.home).state(State::LabelPins);
    std::fs::write(
        pins,
        format!("{}\tLA_act:approve\n", GrantLabel::Ready.name()),
    )
    .expect("written");
}

/// A cycle opens its pull request and merges it where the product's commit and
/// the instance say so; where the instance does not, or a hold stands on the
/// issue by then, it opens it alone. Only with the instance's word is lean left
/// the merge.
#[test]
fn a_cycle_merges_what_it_opened_where_the_factory_and_the_repository_say_so() {
    for (setting, hold, ends) in [
        ("on", false, Ok(())),
        ("on", true, Err("MergeHeld")),
        ("off", false, Err("MergeSetting")),
    ] {
        let (w, stand, run, sock) = running_beside(|w, stand| {
            serves_tehas_forge(w);
            let asks = r#"{"version": 1, "autoMerge": true}"#;
            w.commit_upstream("it asks", Some((".pi/work.json", asks)));
            w.fetched();
            w.minimal(&[
                "TEHAS_WORK_IMAGES=0",
                &format!("TEHAS_CYCLE_MERGE={setting}"),
            ]);
            // A merge's row names the attempt the dispatcher started.
            w.store_home();
            w.record_is("alice", TEXT, &[]);
            w.env_always("TEHAS_CYCLE_ATTEMPT", "1");
            approved_on_site(w, stand);
        });
        let branch = |name: &str| p::Branch::new(name).expect("a branch");
        stand.world.push("lean/issue-7", "a commit", "alice");
        let head = stand.world.head("lean/issue-7").expect("a head");
        let new = p::NewChange {
            head: branch("lean/issue-7"),
            base: branch("main"),
            title: "A change".to_string(),
            body: p::Body::Text("The change.".to_string()),
            draft: false,
            closes: vec![],
        };
        let mut c = Client::connect(&sock);
        let open = encode(&(new,)).expect("encodes");
        let end = c.ask(Port::CodeHostWrites, "open-change", open);
        let no = answered::<p::Posted<p::ChangeNo>>(&end).expect("opened").id;
        if hold {
            let attention = p::Mark::State(p::State::NeedsPerson);
            let _ = stand.world.clone().ticket(7, |t| t.mark(attention));
        }
        let how = p::MergeHow::Squash;
        let ask = encode(&(no, &head, branch("main"), how, None::<String>, false));
        let end = c.ask(Port::CodeHostWrites, "merge-as", ask.expect("encodes"));
        let got = answered::<Option<p::Branch>>(&end);
        drop(c);
        finish(&w, run);
        let left = !w.after("-e").iter().any(|e| e == NO_MERGE);
        assert_eq!(left, setting == "on", "{setting}");
        match ends {
            Ok(()) => assert!(got.is_ok(), "{got:?}"),
            Err(why) => assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}"),
        }
        let merges = |w: &&tehas_ports::fake::Wrote| matches!(w.what, p::Write::MergeAs { .. });
        let wrote = stand.world.wrote();
        assert_eq!(
            wrote.iter().filter(merges).count(),
            usize::from(ends.is_ok())
        );
        // Kept for a later attempt on the issue, after the end of this one.
        let kept = tehas_core::opened_changes::read(&w.home, 7).expect("reads");
        assert_eq!(kept.into_iter().collect::<Vec<_>>(), [no.get()]);
    }
}

/// The instance names an upstream, this host's own name, so nothing asks a
/// network, and the kept tokens are the upstream's.
fn behind_an_upstream(w: &World) {
    let pin = "00112233445566778899aabbccddeeff".repeat(2);
    w.minimal(&[
        "TEHAS_WORK_IMAGES=0",
        "TEHAS_ADAPTER_UPSTREAM=https://localhost:9",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI={pin}"),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key",
    ]);
    for dir in [TokenDir::App, TokenDir::Cycle] {
        let mark = Home::new(&w.home).token_dir(dir).join("token.upstream");
        std::fs::write(mark, "1\n").expect("written");
    }
}

/// On a host that names an upstream the cycle has its forge.sock too: an
/// open and a comment are made as the cycle, with no word that the socket
/// is not served, and the token of the supervisor's lend is never asked.
#[test]
fn a_cycle_behind_an_upstream_writes_through_forge_sock_with_no_token_lent() {
    let (w, stand, run, sock) = running_on(behind_an_upstream);
    let mut c = Client::connect(&sock);
    let new = p::NewBlueprint {
        title: "A follow-up".to_string(),
        body: p::Body::Text("The body.".to_string()),
        markers: vec![],
    };
    let open = encode(&(new,)).expect("encodes");
    let end = c.ask(Port::BlueprintWrites, "open-blueprint", open);
    let opened: p::Posted<p::BlueprintNo> = answered(&end).expect("opened");
    let note = encode(&(opened.id, "Done.", Vec::<p::Marker>::new())).expect("encodes");
    let end = c.ask(Port::BlueprintWrites, "comment", note);
    let _: p::Posted<p::CommentId> = answered(&end).expect("commented");
    drop(c);
    finish(&w, run);
    let calls = forge_calls(&stand);
    assert_eq!(calls.iter().filter(|c| c.write.is_some()).count(), 2);
    for call in &calls {
        assert_eq!(call.by, Actor::Ours(Scope::Cycle), "{call:?}");
    }
    let out = w.read("work.out");
    assert!(!out.contains("forge.sock is not served"), "{out}");
    assert!(!all_files(&w.path("calls")).contains("--lend"), "{out}");
}

/// On a host that names an upstream a cycle's pull request goes through
/// forge.sock too: opened once, as the cycle, with no token of the
/// supervisor's lend asked. A second open of its branch is refused and
/// writes nothing. The word the call leaves under, and what the container
/// hears where the upstream does not know it, are the laws of
/// `console/adapter/tests/stamp_laws/forge.rs`.
#[test]
fn a_cycle_behind_an_upstream_opens_one_pull_request_through_forge_sock() {
    let (w, stand, run, sock) = running_on(behind_an_upstream);
    stand.world.push("follow-up", "a commit", "alice");
    let branch = |name: &str| p::Branch::new(name).expect("a branch");
    let new = p::NewChange {
        head: branch("follow-up"),
        base: branch("main"),
        title: "A change".to_string(),
        body: p::Body::Text("The change.".to_string()),
        draft: false,
        closes: vec![],
    };
    let mut c = Client::connect(&sock);
    let mut open = || {
        let args = encode(&(&new,)).expect("encodes");
        let end = c.ask(Port::CodeHostWrites, "open-change", args);
        answered::<p::Posted<p::ChangeNo>>(&end)
    };
    let opened = open().expect("opened");
    assert_eq!(open(), Err("Refused(Exists)".to_string()));
    drop(c);
    finish(&w, run);
    let wrote = stand.world.wrote();
    let changes: Vec<_> = wrote
        .iter()
        .filter(|w| matches!(w.what, p::Write::OpenChange(_)))
        .collect();
    assert_eq!(changes.len(), 1, "{changes:?} beside {opened:?}");
    let calls = forge_calls(&stand);
    assert!(calls.iter().any(|c| c.write.is_some()), "{calls:?}");
    for call in &calls {
        assert_eq!(call.by, Actor::Ours(Scope::Cycle), "{call:?}");
    }
    let out = w.read("work.out");
    assert!(!out.contains("forge.sock is not served"), "{out}");
    assert!(!all_files(&w.path("calls")).contains("--lend"), "{out}");
}

/// The same through tehas-forge, the client the container runs: a blueprint
/// opened, edited, commented on and read, each as the cycle; and an edit of
/// the cycle's own issue refused by its scope.
#[test]
fn a_cycles_container_asks_with_tehas_forge() {
    let (w, stand, run, sock) = running();
    let seen: p::Blueprint = data(forge(&sock, "blueprint view 7", &[], ""));
    assert_eq!(seen.body.trim_end(), TEXT);

    let body = w.path("body.md");
    std::fs::write(&body, "The body.").expect("written");
    let body = body.to_str().expect("UTF-8");
    let title = ["A follow-up"];
    let made: p::Posted<p::BlueprintNo> = data(forge(
        &sock,
        &format!("blueprint create --body-file {body} --title"),
        &title,
        "",
    ));
    let n = made.id.get();
    let edit = format!("blueprint edit {n} --body-file -");
    let link: p::WebLink = data(forge(&sock, &edit, &[], "The new body."));
    assert_eq!(link, made.link);
    let comment = format!("blueprint comment {n} --body-file -");
    let posted: p::Posted<p::CommentId> = data(forge(&sock, &comment, &[], "Done."));

    let seen: p::Blueprint = data(forge(&sock, &format!("blueprint view {n}"), &[], ""));
    assert_eq!(seen.title, "A follow-up");
    assert_eq!(seen.body, "The new body.");
    let found: p::Took<p::BlueprintHit> = data(forge(&sock, "blueprint search", &title, ""));
    assert_eq!(found.items[0].no, made.id);
    let mine = format!("blueprint comments {n} --mine");
    let mine: Vec<p::Comment> = data(forge(&sock, &mine, &[], ""));
    assert_eq!(mine.len(), 1, "{mine:?}");
    assert_eq!(mine[0].id, posted.id);

    // The cycle's own issue, which it did not create, it may not edit.
    let (status, out, err) = forge(&sock, "blueprint edit 7 --body-file -", &[], "x");
    assert_eq!((status, out.as_str()), (9, ""));
    assert_eq!(
        err,
        "tehas-forge: blueprint edit: forbidden edit-scope: edits only issues this cycle created, never its own or another\n"
    );
    finish(&w, run);
    assert_eq!(forge(&sock, "blueprint view 7", &[], "").0, 11, "no forge");

    let wrote: Vec<String> = stand
        .world
        .wrote()
        .into_iter()
        .filter_map(|w| match w.what {
            p::Write::OpenBlueprint(_) => Some("open".to_string()),
            p::Write::EditBlueprint { no, .. } => Some(format!("edit {}", no.get())),
            p::Write::Comment { on, .. } if on.get() == n => Some(format!("comment {n}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        wrote,
        [
            "open".to_string(),
            format!("edit {n}"),
            format!("comment {n}")
        ]
    );
    for call in &forge_calls(&stand) {
        assert_eq!(call.by, Actor::Ours(Scope::Cycle), "{call:?}");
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
