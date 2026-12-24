//! The laws of a dev session on a person's own token: the console's socket
//! and no other, one host connection and only while a call waits, the
//! person's token read anew for each call, and what the person writes read
//! back as that person's and never as the factory's.

use tehas_ports::{AccountKind, CodeHost, Site as _, Standing};

use super::*;
use crate::person::Own;

fn pat() -> Who {
    Who::Person(p::PersonKey::new("pat"))
}

/// The world of the laws below: pat, who may write, an issue and a change.
fn world() -> World {
    site_world()
        .with_account("pat", AccountKind::Person, Standing::Write)
        .person("pat", "pat")
}

fn served(world: &World) -> Served {
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(world));
    Served::temp(site).expect("served")
}

/// One answered ask, its answer read as `T`.
#[track_caller]
fn got<T: serde::de::DeserializeOwned>(
    c: &mut Container,
    port: Port,
    method: &str,
    args: Result<Item, String>,
) -> T {
    c.ask(port, method, args.expect("encodes"));
    let end = c.until_end();
    let last = end.last().expect("an end");
    let item = last.get("ok");
    let item = item.unwrap_or_else(|| panic!("{method}: {:?} {last:?}", last.text("outcome")));
    decode::<p::Got<T>>(&item)
        .expect("the port's type")
        .unwrap_or_else(|why| panic!("{method}: {why:?}"))
}

/// A person's session is served on the console's socket and on no other,
/// and its accept loop starts on no other.
#[test]
fn a_persons_session_rides_the_consoles_socket_and_no_other() {
    let world = world();
    let served = served(&world);
    let mut on = Container::on(edge(served.dir().to_path_buf(), pat()));
    on.ask(Port::Identity, "me", Item::Null);
    let end = on.until_end();
    assert!(is_ok(&end), "{end:?}");
    on.close();
    for socket in [
        Serve::Caller(Socket::Cycle),
        Serve::Caller(Socket::Dispatch),
        Serve::Caller(Socket::Mcp),
        Serve::Caller(Socket::PluginGate),
        Serve::Agent,
    ] {
        let mut off = edge(served.dir().to_path_buf(), pat());
        off.socket = socket;
        let off = Arc::new(off);
        let mut c = Container::of(off.clone());
        c.ask(Port::Identity, "me", Item::Null);
        assert!(is_unsent(&c.until_end()), "{}", socket.name());
        c.close();
        let dir = short_dir();
        let listener = UnixListener::bind(dir.join("forge.sock")).expect("binds");
        let stop = Arc::new(AtomicBool::new(true));
        let why = serve(&listener, &off, &stop).expect_err("the loop refuses to start");
        assert_eq!(why.kind(), std::io::ErrorKind::InvalidInput);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The supervisor's one host connection is gone when the container has its
/// answer, though the container's own connection stays open: every other
/// connection of the container is answered after it, and asks at once wait
/// for one another and are each answered.
#[test]
fn a_persons_session_holds_one_connection_and_only_while_a_call_waits() {
    let host = Host::start();
    let edge = Arc::new(edge(host.dir.clone(), pat()));
    let mut open = Vec::new();
    for _ in 0..5 {
        let mut c = Container::of(edge.clone());
        c.ask(Port::CodeHost, "facts", Item::Null);
        assert!(is_ok(&c.until_end()));
        assert_eq!(edge.held.now(), 0, "a connection was kept after its call");
        open.push(c);
    }
    let asked: Vec<_> = open
        .into_iter()
        .map(|mut c| {
            std::thread::spawn(move || {
                c.ask(Port::CodeHost, "facts", Item::Null);
                let end = c.until_end();
                c.close();
                end
            })
        })
        .collect();
    for one in asked {
        let end = one.join().expect("the container");
        assert!(is_ok(&end), "{end:?}");
    }
    assert_eq!(edge.held.now(), 0);
}

/// On a host counted as the adapter host counts its places, every place
/// that is shared taken by others, a person's session that asked and stays
/// open leaves the console's kept place free: a person's own command, as
/// `tehasbot status`, is still answered.
#[test]
fn a_busy_persons_session_leaves_the_console_its_kept_place() {
    let world = world();
    let served = served(&world);
    let host = Counted::before(served.dir());
    let others: Vec<UnixStream> = (0..MAX_SHARED + 1)
        .map(|_| UnixStream::connect(host.dir.join(Socket::Dispatch.name())).expect("connects"))
        .collect();
    host.places.settle(MAX_SHARED + 1);
    let edge = Arc::new(edge(host.dir.clone(), pat()));
    let by = p::Actor::Ours(p::Scope::Full);
    let status = || {
        let site = tehas_adapter_api::operator::site_at(&host.dir, Socket::Console, Ok(None));
        site.identity(&by, p::Caller::new("status"))
            .map(|mut h| h.me())
    };
    let mut containers = Vec::new();
    for _ in 0..4 {
        let mut c = Container::of(edge.clone());
        c.ask(Port::Identity, "me", Item::Null);
        let end = c.until_end();
        assert!(is_ok(&end), "{end:?}");
        containers.push(c);
        host.places.settle(MAX_SHARED + 1);
        let answered = status();
        assert!(matches!(answered, Ok(Ok(_))), "{answered:?}");
        host.places.settle(MAX_SHARED + 1);
    }
    drop(others);
}

/// A lender whose token the test changes, and the times it was asked.
struct Handed {
    now: Mutex<Option<&'static str>>,
    asked: AtomicUsize,
}

impl Lender for Handed {
    fn token(&self, from: Source) -> Option<Token> {
        panic!("a factory's token was asked for a person's call: {from:?}")
    }

    fn person(&self) -> Option<PersonToken> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let secret = (*self.now.lock().expect("one lock"))?;
        let token = Token::new(Secret::new(secret), later());
        Some(PersonToken::new(token, AccountId::new("7")))
    }
}

/// The token is asked of the lender for each call and none is kept: a new
/// one is carried by the next call, and once there is none the call ends
/// signed-out with nothing sent. Never a factory's token, a scope or a
/// renewal, and no secret in what the container hears.
#[test]
fn the_persons_token_is_read_at_each_call_and_kept_past_none() {
    let host = Host::start();
    let handed = Arc::new(Handed {
        now: Mutex::new(Some("secret-one")),
        asked: AtomicUsize::new(0),
    });
    let mut e = edge(host.dir.clone(), pat());
    e.lender = handed.clone();
    let mut c = Container::on(e);
    for secret in ["secret-one", "secret-two"] {
        *handed.now.lock().expect("one lock") = Some(secret);
        c.ask(Port::CodeHost, "facts", Item::Null);
        assert!(is_ok(&c.until_end()));
        for call in ["open", "facts"] {
            let sent = host.calls(call);
            let person = sent.last().and_then(|b| b.get("person")).expect("a person");
            assert_eq!(person.get("secret").and_then(Item::text), Some(secret));
        }
    }
    // A host that asks a renewal hears that there is none.
    let diff = encode(&(ch(4), 100u64)).expect("encodes");
    c.ask(Port::CodeHost, "diff", diff);
    assert!(is_ok(&c.until_end()));
    let seen = host.seen();
    for answer in seen.iter().filter(|f| f.kind == Kind::Callback) {
        assert!(!answer.body.has("secret"), "a person's token was renewed");
    }
    for call in seen.iter().filter(|f| f.kind == Kind::Call) {
        assert!(!call.body.has("token") && !call.body.has("scope"));
    }
    *handed.now.lock().expect("one lock") = None;
    let (before, asked) = (seen.len(), handed.asked.load(Ordering::SeqCst));
    c.ask(Port::CodeHost, "facts", Item::Null);
    let end = c.until_end();
    assert_eq!(end[0].text("outcome"), Some("signed-out"), "{end:?}");
    assert_eq!(handed.asked.load(Ordering::SeqCst), asked + 1);
    let calls = host.seen().split_off(before);
    assert!(calls.iter().all(|f| f.kind != Kind::Call), "{calls:?}");
    assert!(!String::from_utf8_lossy(&c.heard).contains("secret"));
    c.close();
}

/// The arguments of a page of `n` runs that `filter` takes.
fn page(filter: &p::RunFilter, n: u32) -> Result<Item, String> {
    let first = std::num::NonZeroU32::new(n).expect("one or more");
    encode(&(filter, first))
}

/// The workflow runs are read through the socket as the person: the page a
/// filter takes, with whether there are more, and one run by its number.
#[test]
fn the_runs_are_read_through_the_socket_as_the_person() {
    let id = |n| p::RunId::new(n).expect("a number");
    let run = |n: u64, branch: &str| {
        let commit = p::CommitId::new("c".repeat(40)).expect("a commit");
        let mut run = p::Run::new(id(n), p::CheckStatus::Queued, commit);
        run.branch = Some(p::Branch::new(branch).expect("a branch"));
        run
    };
    let world = world()
        .workflow_run(run(11, "main"))
        .workflow_run(run(12, "feat"))
        .workflow_run(run(13, "main"));
    let served = served(&world);
    let mut c = Container::on(edge(served.dir().to_path_buf(), pat()));
    let c = &mut c;
    let main = p::RunFilter {
        branch: p::Branch::new("main").ok(),
        ..p::RunFilter::default()
    };
    for (n, want, more) in [(1, vec![13], true), (5, vec![13, 11], false)] {
        let read: p::Took<p::Run> = got(c, Port::Runs, "list-runs", page(&main, n));
        let ids: Vec<u64> = read.items.iter().map(|r| r.id.get()).collect();
        assert_eq!((ids, read.more), (want, more));
    }
    let read: p::Run = got(c, Port::Runs, "run", encode(&(id(12),)));
    assert_eq!(read, run(12, "feat"));
    let by = p::Actor::Person(p::PersonKey::new("pat"));
    assert!(world.sent() > 0);
    assert_eq!(world.sent(), world.sent_by(&by), "all as the person");
}

/// An adapter that has no runs refuses their handle: the container hears
/// that they are not served, never a page of none, and the read itself is
/// not asked.
#[test]
fn the_runs_of_an_adapter_without_them_are_told_as_not_served() {
    let unsupported = p::Outcome::Refused(p::Refusal::Unsupported);
    let end = tehas_adapter_api::caller::end_of(&unsupported, None);
    let host = Host::ending(vec![("open", end)]);
    let mut c = Container::on(edge(host.dir.clone(), pat()));
    let one = encode(&(p::RunId::new(1).expect("a number"),)).expect("encodes");
    let list = page(&p::RunFilter::default(), 5).expect("encodes");
    for (method, args) in [("list-runs", list), ("run", one)] {
        c.ask(Port::Runs, method, args);
        let end = c.until_end();
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(end[0].text("outcome"), Some("refused"), "{end:?}");
        assert_eq!(end[0].text("why"), Some("unsupported"), "{end:?}");
        assert!(host.calls(method).is_empty(), "{method} was asked");
    }
    assert_eq!(host.calls("open").len(), 2);
    c.close();
}

/// A text that stands in a marker's form, the fake's and a comment tag's.
fn text() -> String {
    let marker = tehas_core::question::question_marker("plan", 7, 1);
    format!("Done.\n\nHoldCleared\n{marker}")
}

fn marks() -> Vec<p::Marker> {
    vec![p::Marker::HoldCleared]
}

/// `who` is pat, by name and id, and a person to every reader.
#[track_caller]
fn is_pat(world: &World, who: Option<&p::Account>) {
    let who = who.expect("an account");
    assert_eq!(who, &world.account("pat", p::Realm::CodeHost));
    assert_eq!(who.kind, AccountKind::Person, "read as {:?}", who.kind);
}

/// Every write a person's session has, through the socket to what the site
/// holds. Two forms of a marker are in them: a question's in each text, and
/// a cleared hold's beside it in the frame, where the method takes one. The
/// factory reads each back as the person's own, with no marker of ours
/// beside it and the text whole. A marker that counts from an allowed
/// account whoever wrote it, a `blocked` one, is refused before it is sent:
/// see `a_comment_that_starts_work_is_never_sent`.
#[test]
fn a_persons_own_write_is_never_marked_as_the_factorys() {
    let world = world();
    let feat = world.push("feat", "m", "pat");
    let base = world.head("main").expect("a head");
    let served = served(&world);
    let mut e = edge(served.dir().to_path_buf(), pat());
    e.bot = NonZeroU64::new(7);
    let mut c = Container::on(e);
    let c = &mut c;
    let set = || p::MarkerEdit {
        set: marks(),
        drop: vec![],
    };
    let text = text();
    let text = text.as_str();
    let body = || p::Body::Text(text.to_string());

    let new = p::NewBlueprint {
        title: "mine".to_string(),
        body: body(),
        markers: marks(),
    };
    let port = Port::BlueprintWrites;
    let opened: p::Posted<p::BlueprintNo> = got(c, port, "open-blueprint", encode(&(new,)));
    let issue = opened.id;
    let args = encode(&(issue, text, marks()));
    let _: p::Posted<p::CommentId> = got(c, port, "comment", args);

    let port = Port::TicketWrites;
    let name = p::MarkName::new("mine").expect("a name");
    let spec = p::MarkSpec {
        name: name.clone(),
        colour: None,
        about: Some(text.to_string()),
    };
    let () = got(c, port, "ensure-mark", encode(&(spec,)));
    let key = world.key(issue.get());
    let mark = p::Mark::Project(name);
    let () = got(c, port, "mark", encode(&(&key, &mark)));
    let () = got(c, port, "unmark", encode(&(&key, &mark)));

    let branch = |name: &str| p::Branch::new(name).expect("a branch");
    let new = |head: &str| p::NewChange {
        head: branch(head),
        base: branch("main"),
        title: "mine".to_string(),
        body: body(),
        draft: false,
        closes: vec![],
    };
    let port = Port::CodeHostWrites;
    let opened: p::Posted<p::ChangeNo> = got(c, port, "open-change", encode(&(new("feat"),)));
    let change = opened.id;
    let args = encode(&(change, text, marks()));
    let _: p::Posted<p::CommentId> = got(c, port, "comment-change", args);
    let args = encode(&(change, Some("again"), Some(text), set()));
    let _: p::WebLink = got(c, port, "edit-change", args);
    let () = got(c, port, "set-draft", encode(&(change, true)));
    let () = got(c, port, "set-draft", encode(&(change, false)));
    let proposal = p::Proposal {
        base,
        branch: branch("proposed"),
        files: vec![],
        message: text.to_string(),
        change: new("proposed"),
        takeover: p::Takeover::Never,
    };
    c.ask(port, "propose", encode(&(proposal,)).expect("encodes"));
    let end = c.until_end();
    let item = end.last().and_then(|b| b.get("ok")).expect("an answer");
    let made: Result<p::Proposed, p::Applied<p::ProposalPart>> = decode(&item).expect("reads");
    assert!(made.is_ok(), "{made:?}");
    // A subject is one line: the marker's.
    let subject = text.lines().last();
    let args = encode(&(change, &feat, "main", p::MergeHow::Squash, subject, false));
    let () = got(c, port, "merge-as", args);

    // Read back as the factory reads.
    let site = FakeSite::new(&world);
    let by = p::Actor::Ours(p::Scope::Full);
    let caller = p::Caller::new("law");
    let mut blueprints = site.blueprints(&by, caller).expect("a handle");
    let read = blueprints.blueprint(issue, p::Depth::All).expect("read");
    is_pat(&world, read.author.as_ref());
    assert_eq!((read.markers.len(), read.body.as_str()), (0, text));
    assert_eq!(read.comments.items.len(), 1);
    let mut comments = read.comments.items;
    let mut changes: Box<dyn CodeHost> = site.code_host(&by, caller).expect("a handle");
    let read = changes.change(change, bound(100)).expect("read");
    is_pat(&world, read.digest.author.as_ref());
    assert!(read.body.starts_with(text), "{:?}", read.body);
    assert_eq!(read.comments.len(), 1);
    comments.extend(read.comments);
    for comment in &comments {
        is_pat(&world, comment.author.as_ref());
        assert_eq!((comment.markers.len(), comment.body.as_str()), (0, text));
    }
    // Every write the site holds is pat's, and all of them are there.
    let wrote = world.wrote();
    for write in &wrote {
        is_pat(&world, Some(&write.by));
        let shown = format!("{write:?}");
        assert!(!shown.contains("[HoldCleared]"), "{shown}");
    }
    assert_eq!(wrote.len(), 12, "{wrote:?}");
    assert_eq!(world.sent_by(&p::Actor::Ours(p::Scope::Session)), 0);
}

/// A pull request is opened, read, listed, found with its reviews, its
/// conversation and its checks, all as the person, and so is an issue.
#[test]
fn a_pull_request_and_an_issue_are_read_through_the_socket_as_the_person() {
    let world = world();
    world.push("feat", "m", "pat");
    let served = served(&world);
    let mut c = Container::on(edge(served.dir().to_path_buf(), pat()));
    let c = &mut c;
    let branch = |name: &str| p::Branch::new(name).expect("a branch");
    let new = p::NewChange {
        head: branch("feat"),
        base: branch("main"),
        title: "mine".to_string(),
        body: p::Body::Text("why".to_string()),
        draft: false,
        closes: vec![],
    };
    let port = Port::CodeHostWrites;
    let opened: p::Posted<p::ChangeNo> = got(c, port, "open-change", encode(&(new,)));
    let no = opened.id;
    let port = Port::CodeHost;
    let read: p::Change = got(c, port, "change", encode(&(no, bound(100))));
    assert_eq!((read.digest.no, read.body.as_str()), (no, "why"));
    let args = encode(&(p::ChangeFilter::default(), bound(100)));
    let listed: p::Whole<p::ChangeDigest> = got(c, port, "changes", args);
    assert!(listed.items().iter().any(|d| d.no == no));
    let _: p::Whole<p::Review> = got(c, port, "reviews", encode(&(no, bound(100))));
    let _: p::Whole<p::Comment> = got(c, port, "conversation", encode(&(no, bound(100))));
    let args = encode(&(&read.digest.head_commit, None::<String>));
    c.ask(port, "checks", args.expect("encodes"));
    let end = c.until_end();
    assert!(is_ok(&end), "{end:?}");

    let port = Port::Blueprints;
    let args = encode(&(bp(1), p::Depth::Cut { notes: 0 }));
    let read: p::Blueprint = got(c, port, "blueprint", args);
    assert_eq!(read.title, "plan");
    let _: p::Whole<p::Comment> = got(c, port, "comments", encode(&(bp(1), bound(100))));
    let ten = std::num::NonZeroU32::new(10).expect("ten");
    let args = encode(&("plan", p::Within::Titles, Some(true), ten));
    let _: p::Took<p::BlueprintHit> = got(c, port, "search", args);
    let port = Port::Tickets;
    let args = encode(&(world.key(1), p::Depth::Cut { notes: 0 }, None::<p::Window>));
    let _: p::Ticket = got(c, port, "ticket", args);
    let args = encode(&(p::Filter::default(), ten));
    let _: p::Took<p::TicketDigest> = got(c, port, "recent", args);
    let _: p::Whole<p::MarkHeld> = got(c, port, "marks", encode(&(bound(100),)));

    let by = p::Actor::Person(p::PersonKey::new("pat"));
    assert_eq!(world.sent(), world.sent_by(&by), "all as the person");
}

/// A person's write is held to the project's id on record as a turn's is:
/// another id is refused with nothing written, and the site's own passes,
/// asked again on each connection.
#[test]
fn a_persons_write_is_held_to_the_project_pin() {
    let world = world();
    let served = served(&world);
    for (id, passes) in [
        (p::ProjectId::new("elsewhere"), false),
        (world.project_id(), true),
    ] {
        let mut e = edge(served.dir().to_path_buf(), pat());
        e.pin = Ok(Some(id));
        let mut c = Container::on(e);
        for n in 0..2 {
            let before = world.wrote().len();
            let args = encode(&(ch(50), "hi", Vec::<p::Marker>::new())).expect("encodes");
            c.ask(Port::CodeHostWrites, "comment-change", args);
            let end = c.until_end();
            assert_eq!(is_ok(&end), passes, "{n}: {end:?}");
            assert_eq!(world.wrote().len() - before, usize::from(passes));
        }
        c.close();
    }
}

/// On a read-only instance nothing a person's session writes is asked of
/// the host, though the person's token would write; its reads are answered.
#[test]
fn a_read_only_instance_sends_no_write_of_a_persons_session() {
    let host = Host::start();
    let mut held = edge(host.dir.clone(), pat());
    held.read_only = true;
    let mut c = Container::on(held);
    let no = p::ChangeNo::new(8).expect("no zero");
    c.ask(
        Port::CodeHostWrites,
        "comment-change",
        encode(&(no, "words", Vec::<p::Marker>::new())).expect("encodes"),
    );
    let end = c.until_end();
    let last = end.last().expect("an end");
    assert_eq!(last.text("outcome"), Some("refused"), "{last:?}");
    assert!(host.seen().is_empty(), "the host was asked");
    c.ask(Port::CodeHost, "facts", Item::Null);
    assert!(is_ok(&c.until_end()));
    c.close();
}

/// How an ask of a person's session on `edge` ended: its outcome's words,
/// or `ok`.
#[track_caller]
fn ended(c: &mut Container, port: Port, method: &str, args: Result<Item, String>) -> String {
    c.ask(port, method, args.expect("encodes"));
    let end = c.until_end();
    let last = end.last().expect("an end");
    let words = ["outcome", "why", wire::RULE].map(|key| last.text(key));
    let words: Vec<&str> = words.into_iter().flatten().collect();
    if words.is_empty() {
        "ok".to_string()
    } else {
        words.join(" ")
    }
}

/// An issue's edit is not served to a person, on a site that answers the
/// read before it and would take the edit: refused by its name, before the
/// site is asked anything.
#[test]
fn a_persons_edit_of_an_issue_is_refused_by_name_and_nothing_is_sent() {
    let world = world();
    let served = served(&world);
    let mut c = Container::on(edge(served.dir().to_path_buf(), pat()));
    let edit = || {
        let theirs = p::Revision::new("theirs");
        encode(&(
            bp(1),
            Some("again"),
            Some("new"),
            p::MarkerEdit::default(),
            theirs,
        ))
    };
    let end = ended(&mut c, Port::BlueprintWrites, "edit", edit());
    assert_eq!(end, "refused unsupported");
    assert_eq!((world.sent(), world.wrote().len()), (0, 0));
    c.close();
    // The read before it would have succeeded, as the person.
    let by = p::Actor::Person(p::PersonKey::new("pat"));
    let site = FakeSite::new(&world);
    let mut reads = site
        .blueprints(&by, p::Caller::new("law"))
        .expect("a handle");
    assert!(reads.blueprint(bp(1), p::Depth::Cut { notes: 0 }).is_ok());
}

/// Every mark of the factory's, by its variant and by the name the
/// instance gives it, in any case and with a space at its end: a person's
/// session sets, takes off and makes the two of `MAY` and no other, nor a
/// name that begins as ours do. A label of the project's own passes.
#[test]
fn a_persons_session_writes_no_mark_of_the_factorys_but_the_allowed() {
    let world = world();
    let site = FakeSite::new(&world);
    let served = served(&world);
    let mut c = Container::on(edge(served.dir().to_path_buf(), pat()));
    let c = &mut c;
    let key = world.key(1);
    let port = Port::TicketWrites;
    let name = |name: &str| p::MarkName::new(name).expect("a name");
    let mut asked: Vec<(p::Mark, bool)> = Vec::new();
    for mark in p::Mark::closed() {
        let may = [p::Mark::Act(p::Act::Refine), p::Mark::Act(p::Act::Finish)].contains(&mark);
        let word = site.mark_name(&mark);
        assert!(!word.is_empty(), "{mark:?}");
        asked.push((mark, may));
        asked.push((p::Mark::Project(name(&word)), may));
        let other = format!("{} ", word.to_uppercase());
        asked.push((p::Mark::Project(name(&other)), may));
    }
    for ours in ["ready", "p-phase", "not-known-yet"] {
        let word = format!("{}{ours}", tehas_core::label_pins::OURS);
        asked.push((p::Mark::Project(name(&word)), false));
        asked.push((p::Mark::Project(name(&word.to_uppercase())), false));
    }
    asked.push((p::Mark::Project(name("bug")), true));
    for (mark, may) in asked {
        let mut ways = vec![
            ("mark", encode(&(&key, &mark))),
            ("unmark", encode(&(&key, &mark))),
        ];
        if let p::Mark::Project(name) = &mark {
            let spec = p::MarkSpec {
                name: name.clone(),
                colour: None,
                about: None,
            };
            ways.push(("ensure-mark", encode(&(spec,))));
        }
        for (method, args) in ways {
            let (sent, wrote) = (world.sent(), world.wrote().len());
            let end = ended(c, port, method, args);
            if may {
                assert_eq!(end, "ok", "{method} {mark:?}");
                continue;
            }
            assert_eq!(end, "forbidden person-mark", "{method} {mark:?}");
            assert_eq!((world.sent(), world.wrote().len()), (sent, wrote));
        }
    }
}

/// A label is judged by the instance's names or not written: a host that
/// gives none, and one that cannot be asked, sends nothing.
#[test]
fn a_label_that_cannot_be_judged_is_not_sent() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), pat()));
    let key = p::TicketKey::Number(std::num::NonZeroU64::new(1).expect("one"));
    let mark = p::Mark::Project(p::MarkName::new("bug").expect("a name"));
    let args = || encode(&(&key, &mark));
    host.names(false);
    c.ask(Port::TicketWrites, "mark", args().expect("encodes"));
    assert!(is_unsent(&c.until_end()));
    assert!(host.calls("mark").is_empty() && host.calls("open").is_empty());
    host.names(true);
    c.ask(Port::TicketWrites, "mark", args().expect("encodes"));
    assert!(is_ok(&c.until_end()));
    assert!(!host.calls("mark-name").is_empty());
    // The names were asked with no credential.
    for asked in host.calls("mark-name") {
        assert!(!asked.has("person") && !asked.has("token"), "{asked:?}");
    }
    c.close();
}

/// No mark reaches the site by a write that opens or edits: a member the
/// container puts beside a new issue's or a new change's is dropped.
#[test]
fn a_mark_beside_a_new_issue_or_change_is_dropped() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), pat()));
    let branch = |name: &str| p::Branch::new(name).expect("a branch");
    let change = p::NewChange {
        head: branch("feat"),
        base: branch("main"),
        title: "t".to_string(),
        body: p::Body::Text("b".to_string()),
        draft: false,
        closes: vec![],
    };
    let blueprint = p::NewBlueprint {
        title: "t".to_string(),
        body: p::Body::Text("b".to_string()),
        markers: vec![],
    };
    let proposal = p::Proposal {
        base: p::CommitId::new("0".repeat(40)).expect("a commit"),
        branch: branch("feat"),
        files: vec![],
        message: "m".to_string(),
        change: change.clone(),
        takeover: p::Takeover::Never,
    };
    let word = "smuggled";
    for (port, method, new) in [
        (Port::BlueprintWrites, "open-blueprint", encode(&blueprint)),
        (Port::CodeHostWrites, "open-change", encode(&change)),
        (Port::CodeHostWrites, "propose", encode(&proposal)),
    ] {
        let Ok(Item::Map(mut entries)) = new else {
            panic!("a map");
        };
        for member in ["labels", "marks", "mark"] {
            let names = Item::List(vec![Item::Text(word.to_string())]);
            entries.push((member.to_string(), names));
        }
        c.ask(port, method, Item::List(vec![Item::Map(entries)]));
        assert!(is_ok(&c.until_end()), "{method}");
        let sent = host.calls(method);
        assert_eq!(sent.len(), 1, "{method}");
        assert!(!format!("{sent:?}").contains(word), "{method}: {sent:?}");
    }
    // An edit of a change takes a title, a text and markers, and nothing
    // that names a label is read as one of them.
    let edit = encode(&(ch(4), Some("t"), Some("b"), p::MarkerEdit::default()));
    let Ok(Item::List(mut parts)) = edit else {
        panic!("a list");
    };
    parts.push(Item::List(vec![Item::Text(word.to_string())]));
    c.ask(Port::CodeHostWrites, "edit-change", Item::List(parts));
    c.until_end();
    let sent = format!("{:?}", host.calls("edit-change"));
    assert!(!sent.contains(word), "{sent}");
    c.close();
}

/// A comment the dispatcher would act on is never sent, on both roads a
/// comment is posted by: the approval of a start, a `blocked` marker
/// anywhere in it, and a retry alone. Other words pass, on both.
#[test]
fn a_comment_that_starts_work_is_never_sent() {
    use tehas_core::label_pins::BLOCKED_BY;
    use tehas_core::question::RETRY_LABELS;
    let world = world();
    let served = served(&world);
    let mut c = Container::on(edge(served.dir().to_path_buf(), pat()));
    let c = &mut c;
    let start = "forbidden person-start";
    let retry = "forbidden person-retry";
    let mut texts = vec![
        (format!("Start #7 on {}.", "0".repeat(64)), start),
        (format!("Waiting.\n\n{BLOCKED_BY}3 -->"), start),
        ("retry".to_string(), retry),
        (" Retry-Text.\n".to_string(), retry),
        ("park".to_string(), "ok"),
        ("1".to_string(), "ok"),
        ("Please retry this.".to_string(), "ok"),
    ];
    texts.extend(RETRY_LABELS.map(|label| (label.to_string(), retry)));
    let none = Vec::<p::Marker>::new;
    for (text, want) in texts {
        for (port, method, args) in [
            (
                Port::BlueprintWrites,
                "comment",
                encode(&(bp(1), &text, none())),
            ),
            (
                Port::CodeHostWrites,
                "comment-change",
                encode(&(ch(50), &text, none())),
            ),
        ] {
            let (sent, wrote) = (world.sent(), world.wrote().len());
            assert_eq!(ended(c, port, method, args), want, "{method} {text:?}");
            if want != "ok" {
                assert_eq!((world.sent(), world.wrote().len()), (sent, wrote));
            }
        }
    }
}

/// The rules of a person's session are a person's alone: a turn's comment
/// goes out as before, and its label is refused by its scope as before.
#[test]
fn a_turns_writes_are_not_held_to_a_persons_rules() {
    let world = world();
    let served = served(&world);
    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::Turn));
    let args = encode(&(ch(50), "retry", Vec::<p::Marker>::new()));
    let end = ended(&mut c, Port::CodeHostWrites, "comment-change", args);
    assert_eq!((end.as_str(), world.wrote().len()), ("ok", 1));
    // Its scope opens no port that writes a label or an issue.
    let args = encode(&(world.key(1), p::Mark::Act(p::Act::Refine)));
    let end = ended(&mut c, Port::TicketWrites, "mark", args);
    assert_eq!(end, "forbidden");
    c.close();
}

fn logged(home: &std::path::Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(tehas_core::person_log::path(home)).unwrap_or_default();
    let words = |l: &str| l.split('\t').map(str::to_string).collect();
    text.lines().map(words).collect()
}

fn a_home(name: &str) -> tehas_core::testdir::TestDir {
    let d = tehas_core::testdir::TestDir::new(name);
    let log = tehas_core::person_log::path(d.path());
    std::fs::create_dir_all(log.parent().expect("a folder")).expect("made");
    d
}

/// One line for each write that was sent, with its time, login, method,
/// number and end, and none for a read, a refused comment, a write another
/// project's pin held or one that never left. No line holds a title, a
/// text or the token.
#[test]
fn each_write_that_was_sent_leaves_one_line_and_nothing_else_does() {
    use tehas_ports::fake::{CodeHostOp, Fault, Faulty, Op};
    let world = world();
    let feat = world.push("feat", "m", "pat");
    let op = Op::CodeHost(CodeHostOp::CommentChange);
    let site = Faulty::new(FakeSite::new(&world))
        .on(op, Fault::Forbidden)
        .times(1)
        .on(op, Fault::TimeoutMaybe { applied: false })
        .after(1)
        .times(1)
        .on(op, Fault::Timeout)
        .after(2)
        .times(1);
    let served = Served::temp(Arc::new(site)).expect("served");
    let home = a_home("person-lines");
    let edge = || {
        let mut e = edge(served.dir().to_path_buf(), pat());
        e.own = Arc::new(Own::new(home.path().to_path_buf()));
        e
    };
    let mut c = Container::on(edge());
    let none = Vec::<p::Marker>::new;
    let new = p::NewBlueprint {
        title: "a secret title".to_string(),
        body: p::Body::Text("a secret text".to_string()),
        markers: vec![],
    };
    let port = Port::BlueprintWrites;
    let opened: p::Posted<p::BlueprintNo> = got(&mut c, port, "open-blueprint", encode(&(new,)));
    let comment = |text: &str| encode(&(ch(50), text, none()));
    let port = Port::CodeHostWrites;
    for _ in 0..4 {
        ended(&mut c, port, "comment-change", comment("a secret text"));
    }
    ended(&mut c, port, "comment-change", comment("retry"));
    ended(&mut c, Port::CodeHost, "facts", encode(&()));
    let merge = encode(&(ch(50), &feat, p::MergeHow::Squash));
    ended(&mut c, port, "merge", merge);
    let mark = p::Mark::Act(p::Act::Finish);
    let args = encode(&(world.key(1), mark));
    ended(&mut c, Port::TicketWrites, "mark", args);
    c.close();
    let mut pinned = edge();
    pinned.pin = Ok(Some(p::ProjectId::new("elsewhere")));
    let mut c = Container::on(pinned);
    assert_ne!(
        ended(&mut c, port, "comment-change", comment("a secret text")),
        "ok"
    );
    c.close();
    let lines = logged(home.path());
    let said: Vec<String> = lines.iter().map(|l| l[1..].join(" ")).collect();
    let first = format!("pat open-blueprint #{} ok", opened.id.get());
    assert_eq!(said[0], first);
    assert_eq!(said[1], "pat comment-change #50 forbidden");
    assert_eq!(said[2], "pat comment-change #50 maybe-sent");
    // The third never left, and leaves no line.
    assert_eq!(said[3], "pat comment-change #50 ok");
    assert!(said[4].starts_with("pat merge #50 "), "{said:?}");
    assert_eq!(said[5], "pat mark #1 ok");
    assert_eq!(said.len(), 6, "{said:?}");
    assert!(lines.iter().all(|l| l[0].ends_with('Z') && l.len() == 5));
    let all = format!("{lines:?}");
    assert!(!all.contains("secret"), "{all}");
}

/// A log that cannot be written stops no write.
#[test]
fn a_log_that_cannot_be_written_stops_no_write() {
    let world = world();
    let served = served(&world);
    let home = a_home("person-unlogged");
    std::fs::create_dir_all(tehas_core::person_log::path(home.path())).expect("a folder");
    let own = Arc::new(Own::new(home.path().to_path_buf()));
    let mut e = edge(served.dir().to_path_buf(), pat());
    e.own = own.clone();
    let mut c = Container::on(e);
    assert!(!own.unkept(), "said before anything failed");
    for _ in 0..2 {
        let args = encode(&(ch(50), "hi", Vec::<p::Marker>::new()));
        let end = ended(&mut c, Port::CodeHostWrites, "comment-change", args);
        assert_eq!(end, "ok");
    }
    assert!(own.unkept(), "said, by the flag that says it once");
    assert_eq!(world.wrote().len(), 2);
    c.close();
}

/// A loop of writes on a read-only instance leaves one line for each
/// method in its log, and beside them what others wrote there stays.
#[test]
fn a_read_only_sessions_loop_leaves_one_line_for_each_method() {
    let host = Host::start();
    let home = a_home("person-held");
    tehas_core::read_only::keep(home.path(), "send Mark").expect("kept");
    let mut held = edge(host.dir.clone(), pat());
    held.read_only = true;
    held.own = Arc::new(Own::new(home.path().to_path_buf()));
    let held = Arc::new(held);
    let none = Vec::<p::Marker>::new;
    // The connections of one session share the count.
    for _ in 0..2 {
        let mut c = Container::of(held.clone());
        for _ in 0..5 {
            for (port, method, args) in [
                (
                    Port::CodeHostWrites,
                    "comment-change",
                    encode(&(ch(8), "a", none())),
                ),
                (
                    Port::BlueprintWrites,
                    "comment",
                    encode(&(bp(8), "a", none())),
                ),
            ] {
                assert_eq!(ended(&mut c, port, method, args), "refused read-only");
            }
        }
        c.close();
    }
    let log = std::fs::read_to_string(tehas_core::read_only::log_path(home.path())).expect("a log");
    let said: Vec<&str> = log
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|l| l.1)
        .collect();
    assert_eq!(
        said,
        [
            "read-only: would send Mark",
            "read-only: would send comment-change",
            "read-only: would send comment",
        ]
    );
    assert!(logged(home.path()).is_empty(), "held writes were not sent");
    assert!(host.seen().is_empty(), "the host was asked");
}

/// An edit whose read before it failed ends as the read did, never as an
/// issue that is not there (tehas-app/tehas-factory#5856). A read that was
/// not answered leaves the edit unsent, whether the read was sent or not.
#[test]
fn an_edit_ends_as_the_read_before_it_did() {
    use tehas_ports::fake::{BlueprintsOp, Fault, Faulty, Op};
    let world = world();
    let spent = Fault::Spent {
        pool: p::Pool::Calls,
        until: later(),
    };
    let same = |fault: Fault| (fault, fault.outcome());
    for (fault, want) in [
        same(Fault::Refused(p::Refusal::Invalid)),
        same(Fault::Forbidden),
        same(Fault::SignedOut),
        same(Fault::Malformed),
        same(spent),
        (Fault::Timeout, unsent(p::Passing::Timeout)),
        (
            Fault::TimeoutMaybe { applied: false },
            unsent(p::Passing::Timeout),
        ),
        (Fault::Server { applied: false }, unsent(p::Passing::Server)),
    ] {
        let op = Op::Blueprints(BlueprintsOp::Blueprint);
        let site = Faulty::new(FakeSite::new(&world)).on(op, fault);
        let served = Served::temp(Arc::new(site)).expect("served");
        let edge = edge(served.dir().to_path_buf(), pat());
        assert_eq!(edit_of(&edge, 1), Err(want), "{fault:?}");
    }
    // One that is not there is still told so, and one that is there is
    // edited at its revision.
    let served = served(&world);
    let edge = edge(served.dir().to_path_buf(), pat());
    assert_eq!(edit_of(&edge, 999), Err(p::Outcome::NotFound));
    assert!(edit_of(&edge, 1).is_ok());
    // A host that is not there leaves it unsent too.
    let gone = super::edge(PathBuf::from("/nowhere"), pat());
    assert_eq!(edit_of(&gone, 1), Err(unsent(p::Passing::Unreachable)));
}

/// The arguments of an edit of `no` as they would be sent, or why not.
fn edit_of(edge: &Edge, no: u64) -> Result<Item, p::Outcome> {
    let lent = choose(&edge.who, Port::BlueprintWrites);
    let mut up = Upstream::new(edge);
    up.edit_at(Port::BlueprintWrites, &lent, bp(no), Some("t"), None)
}

/// Every write a person's session is lent is judged by one of the three:
/// a write that joins the list later is not sent until it is.
#[test]
fn every_write_lent_to_a_person_is_judged() {
    use crate::person::{judged, Judged};
    let mut free = Vec::new();
    for row in crate::allow::ROWS {
        if !rules::writes_on(row.port) || decide(&pat(), row.port, row.method).is_err() {
            continue;
        }
        match judged(row.method, &Item::Null) {
            Some(Judged::Free) => free.push(row.method),
            // Its arguments do not read, so its mark or its text is read.
            None => {}
            Some(other) => panic!("{}: {other:?}", row.method),
        }
    }
    let carry_nothing = [
        "open-blueprint",
        "propose",
        "open-change",
        "edit-change",
        "set-draft",
        "merge",
        "merge-as",
    ];
    assert_eq!(free, carry_nothing);
}
