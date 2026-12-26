//! forge.sock on a host that names an upstream, from a container's frame to
//! the upstream's wire: the supervisor's edge, the host's own sockets, its
//! gate and its upstream client, and the loopback upstream that reads the
//! scope word of each request. The component alone is stood in for: a hook on
//! each method of the fake site makes the one request the plugin would.

use tehas_adapter_api::frame::Item;
use tehas_forge_supervise::edge::{rides, serve_one, Edge, CALL_BOUND};
use tehas_forge_supervise::lend::{Upstream as Lends, Who};
use tehas_forge_supervise::merges::{Kept, Merges, Sending};
use tehas_forge_supervise::rules::{Merging, Rules};
use tehas_forge_supervise::wire::{self, Ask, Cause as Rule, Reply};
use tehas_ports::fake::{BlueprintsOp, CodeHostOp, Fault as Ends, Faulty, Op, RunsOp};

use super::*;

/// `n` requests of one call through a gate over `desk`, as the component's
/// would leave: in the person's class where the call lent the desk a person's
/// token, else in the factory's, by the host's own upstream client.
fn requested(desk: &Desk, up: Upstream, n: usize) {
    let origin = Origin::new("up", "https://upstream.test", true, &["GET"], Body::None)
        .expect("the origin is exact");
    let grant = Grant::new(vec![origin], &[], &[]).expect("the grant is kept");
    let mut gate = Gate::new("p", "i", None, grant, Limits::default(), up, desk.clone())
        .holding(Held::shared());
    let person = desk.person();
    let call = Call {
        method: "law.call".to_string(),
        credential: if person.is_some() {
            Credential::Person
        } else {
            Credential::Factory
        },
        routes: vec![Route {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            vars: Vec::new(),
            query: Vec::new(),
            body: None,
            write: false,
            idempotent: true,
            persisted: None,
        }],
        writes: 0,
    };
    gate.begin(call, Instant::now() + Duration::from_secs(30), person)
        .expect("the call begins");
    for _ in 0..n {
        let _ = gate.request(Outbound {
            origin: "up".to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        });
    }
    gate.end();
}

const OPEN: Op = Op::Blueprints(BlueprintsOp::Open);
const EDIT: Op = Op::Blueprints(BlueprintsOp::Edit);
const COMMENT: Op = Op::Blueprints(BlueprintsOp::Comment);
const CHANGE: Op = Op::CodeHost(CodeHostOp::OpenChange);
const RUNS: Op = Op::Runs(RunsOp::Recent);
const MERGE: Op = Op::CodeHost(CodeHostOp::MergeAs);

/// A host with an upstream, and the requests that upstream read.
struct Road {
    sock: common::Temp,
    seen: Arc<Mutex<Vec<String>>>,
    world: World,
}

/// A road whose upstream answers each request with `answers`, one request a
/// call. Where `refused`, the site's own methods end forbidden, as the plugin
/// ends the call of a denied request.
fn road(answers: &'static [&'static [u8]], refused: bool) -> Road {
    road_of(answers, 1, refused.then_some(Ends::Forbidden))
}

/// As [`road`], each call making `requests` and ending as `end` says.
fn road_of(answers: &'static [&'static [u8]], requests: usize, end: Option<Ends>) -> Road {
    let (up, seen) = loopback::pair_answering(answers);
    let sock = temp();
    let mut cfg = test_config("forge", &sock, sock.join("absent.wasm"));
    cfg.upstream = Some(up.clone());
    let world = World::same_item()
        .blueprint(9, |b| b.title("t").body("b").author("alice"))
        .change(50, "lean/issue-3", |c| c.title("work"))
        .with_account("pat", p::AccountKind::Person, p::Standing::Write)
        .person("pat", "pat");
    world.push("follow-up", "a commit", "alice");
    let fake = world.clone();
    let make = move |desk: &Desk| {
        let mut site = Faulty::new(FakeSite::new(&fake));
        for op in [OPEN, EDIT, COMMENT, CHANGE, RUNS, MERGE] {
            for n in 1..=4 {
                let (desk, up) = (desk.clone(), up.clone());
                site = site.when(op, n, move |_| requested(&desk, up.clone(), requests));
            }
            if let Some(end) = end {
                site = site.on(op, end);
            }
        }
        Arc::new(site) as Arc<dyn Site>
    };
    let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
    Road { sock, seen, world }
}

/// The road of `who`'s container, its upstream's name resolved to `to`.
fn edge(road: &Road, who: Who, read_only: bool, to: Vec<IpAddr>) -> Edge {
    Edge {
        sock_dir: road.sock.0.clone(),
        socket: rides(&who),
        who,
        lender: Arc::new(Lends {
            names: Arc::new(stamped(Socket::Cycle, "upstream.test", move |_| to.clone())),
            read_only,
        }),
        caller: p::Caller::new("forge"),
        bot: None,
        bound: CALL_BOUND,
        held: Arc::default(),
        rules: Some(Arc::new(Rules::new(3, false).merging(into_main(), [50]))),
        merges: Some(Arc::new(Sends)),
        pin: Ok(None),
        own: Arc::default(),
        read_only: false,
    }
}

/// The ends of `asks`, one connection of a container for them all.
fn asked(edge: Edge, asks: Vec<(Port, &str, Item)>) -> Vec<Reply> {
    let (mut mine, theirs) = std::os::unix::net::UnixStream::pair().expect("a pair");
    mine.set_read_timeout(Some(Duration::from_secs(60)))
        .expect("a timeout");
    let served = std::thread::spawn(move || {
        serve_one(theirs, &edge, &std::sync::atomic::AtomicBool::new(false));
    });
    let mut ends = Vec::new();
    for (port, method, args) in asks {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        mine.write_all(&wire::encode(&ask)).expect("written");
        ends.push(wire::read_reply(&mut mine).expect("a reply"));
    }
    drop(mine);
    served.join().expect("the edge ends");
    ends
}

fn issue() -> (Port, &'static str, Item) {
    let new = p::NewBlueprint {
        title: "A follow-up".to_string(),
        body: p::Body::Text("The body.".to_string()),
        markers: vec![],
    };
    let args = tehas_adapter_api::typed::encode(&(new,)).expect("encodes");
    (Port::BlueprintWrites, "open-blueprint", args)
}

fn comment() -> (Port, &'static str, Item) {
    let no = p::BlueprintNo::new(3).expect("a number");
    let args = tehas_adapter_api::typed::encode(&(no, "hello", Vec::<p::Marker>::new()));
    (Port::BlueprintWrites, "comment", args.expect("encodes"))
}

/// An edit of #9, which the cycle of [`edge_of_nine`] created.
fn edit() -> (Port, &'static str, Item) {
    let no = p::BlueprintNo::new(9).expect("a number");
    let (marks, any) = (p::MarkerEdit::default(), p::Revision::new("any"));
    let args = tehas_adapter_api::typed::encode(&(no, Some("edited"), None::<String>, marks, any));
    (Port::BlueprintWrites, "edit", args.expect("encodes"))
}

/// The edge of a cycle that created #9.
fn edge_of_nine(road: &Road) -> Edge {
    let edge = edge(road, Who::Cycle, false, here());
    let rules = edge.rules.clone().expect("rules");
    rules.hold().expect("the state").created.insert(9);
    edge
}

fn change() -> (Port, &'static str, Item) {
    let new = p::NewChange {
        head: p::Branch::new("follow-up").expect("a branch"),
        base: p::Branch::new("main").expect("a branch"),
        title: "A change".to_string(),
        body: p::Body::Text("The change.".to_string()),
        draft: false,
        closes: vec![],
    };
    let args = tehas_adapter_api::typed::encode(&(new,)).expect("encodes");
    (Port::CodeHostWrites, "open-change", args)
}

fn runs() -> (Port, &'static str, Item) {
    let one = std::num::NonZeroU32::new(1).expect("one");
    let args = tehas_adapter_api::typed::encode(&(p::RunFilter::default(), one)).expect("encodes");
    (Port::Runs, "recent", args)
}

/// A cycle that may merge into main.
fn into_main() -> Merging {
    Merging::Into(p::Branch::new("main").expect("a branch"))
}

fn merge() -> (Port, &'static str, Item) {
    let head = p::CommitId::new("0123456789abcdef0123456789abcdef01234567").expect("a commit");
    let no = p::ChangeNo::new(50).expect("a number");
    let how = p::MergeHow::Squash;
    let args = tehas_adapter_api::typed::encode(&(no, head, "main", how, None::<String>, false));
    (Port::CodeHostWrites, "merge-as", args.expect("encodes"))
}

fn merged(answer: &Item) -> bool {
    type Left = p::Got<Option<p::Branch>>;
    tehas_adapter_api::typed::decode::<Left>(answer).is_ok_and(|got| got.is_ok())
}

/// A journal that sends each merge.
struct Sends;

impl Merges for Sends {
    fn merge(&self, _: &p::Write, _: Instant, send: Sending<'_>) -> Kept {
        let _ = send();
        Kept::Asked
    }
}

/// The scope word of each request the upstream read, in order; no request
/// carries a token.
fn words(road: &Road) -> Vec<String> {
    let seen = road.seen.lock().expect("one lock").clone();
    seen.iter()
        .map(|saw| {
            assert!(!saw.contains("authorization"), "no token leaves: {saw}");
            let word = saw.split("\r\ntehas-scope: ").nth(1).expect("a scope word");
            word.split("\r\n").next().unwrap_or_default().to_string()
        })
        .collect()
}

fn here() -> Vec<IpAddr> {
    vec![IpAddr::from([127, 0, 0, 1])]
}

const FINE_ANSWER: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";
const SCOPE_ANSWER: &[u8] =
    b"HTTP/1.1 403 Forbidden\r\ntehas-upstream-error: scope\r\ncontent-length: 0\r\n\r\n";
const PERMISSIONS_ANSWER: &[u8] =
    b"HTTP/1.1 403 Forbidden\r\ntehas-upstream-error: permissions\r\ncontent-length: 0\r\n\r\n";

/// A cycle opens an issue and a pull request and lists the runs through the
/// socket: the issue leaves under `cycle-issues`, the other two under
/// `cycle-lend`, and no request carries a token.
#[test]
fn a_cycle_opens_an_issue_and_a_change_each_under_its_own_bound() {
    let road = road(&[FINE_ANSWER], false);
    let ends = asked(
        edge(&road, Who::Cycle, false, here()),
        vec![issue(), change(), runs()],
    );
    for end in &ends {
        assert!(matches!(end, Reply::Answer(_)), "{end:?}");
    }
    assert_eq!(words(&road), ["cycle-issues", "cycle-lend", "cycle-lend"]);
    let wrote: Vec<p::Write> = road.world.wrote().into_iter().map(|w| w.what).collect();
    assert!(
        matches!(
            wrote.as_slice(),
            [p::Write::OpenBlueprint(_), p::Write::OpenChange(_)]
        ),
        "{wrote:?}"
    );
}

/// A turn's change leaves under `cycle-lend`, and its issue write is refused
/// before anything is sent. A read-only instance's call names the reads.
#[test]
fn a_turns_change_has_the_lend_and_a_read_only_instance_the_reads() {
    let turn = road(&[FINE_ANSWER], false);
    let ends = asked(
        edge(&turn, Who::Turn, false, here()),
        vec![change(), issue()],
    );
    assert!(matches!(ends[0], Reply::Answer(_)), "{:?}", ends[0]);
    assert_eq!(ends[1], Reply::Outcome(p::Outcome::Forbidden, None));
    assert_eq!(words(&turn), ["cycle-lend"]);
    for who in [Who::Cycle, Who::Turn] {
        let reads = road(&[FINE_ANSWER], false);
        asked(edge(&reads, who, true, here()), vec![runs()]);
        assert_eq!(words(&reads), ["read"]);
    }
}

/// An upstream that answers `scope` to every word: the container is told that
/// the upstream does not serve the call yet. An issue write goes once, a call
/// of the lend once more as `session`, and the next as `session` alone.
#[test]
fn an_upstream_that_does_not_know_the_word_is_told() {
    let road = road(&[SCOPE_ANSWER], true);
    let ends = asked(
        edge(&road, Who::Cycle, false, here()),
        vec![issue(), change(), runs()],
    );
    for end in ends {
        assert_eq!(
            end,
            Reply::Outcome(p::Outcome::Forbidden, Some(Rule::NotServed))
        );
    }
    let want = ["cycle-issues", "cycle-lend", "session", "session"];
    assert_eq!(words(&road), want);
}

/// An upstream that refuses the lend alone, for its permissions or its word:
/// a cycle's and a turn's calls are answered under `session`, a write is made
/// and counted once, and the lend is asked once for them all.
#[test]
fn a_refused_lend_is_answered_as_the_session_and_counted_once() {
    for refusal in [
        &[PERMISSIONS_ANSWER, FINE_ANSWER] as &'static [&'static [u8]],
        &[SCOPE_ANSWER, FINE_ANSWER],
    ] {
        for who in [Who::Cycle, Who::Turn] {
            let cycle = who == Who::Cycle;
            let road = road(refusal, false);
            let edge = edge(&road, who, false, here());
            let rules = edge.rules.clone().expect("rules");
            for end in asked(edge, vec![change(), runs(), runs()]) {
                assert!(matches!(end, Reply::Answer(_)), "{end:?}");
            }
            let want = ["cycle-lend", "session", "session", "session"];
            assert_eq!(words(&road), want);
            assert_eq!(road.world.wrote().len(), 1);
            assert_eq!(rules.hold().expect("the state").run, usize::from(cycle));
        }
    }
}

/// A cycle's merge and its issue write go under no word but their own. The
/// reads of the same cycle still fall to `session` where the lend is refused.
#[test]
fn a_cycles_merge_and_its_issue_write_go_once() {
    for refusal in [
        &[PERMISSIONS_ANSWER, FINE_ANSWER] as &'static [&'static [u8]],
        &[SCOPE_ANSWER, FINE_ANSWER],
    ] {
        for (ask, word) in [(merge(), "cycle-lend"), (issue(), "cycle-issues")] {
            let road = road(refusal, true);
            let edge = edge(&road, Who::Cycle, false, here());
            let rules = edge.rules.clone().expect("rules");
            let ends = asked(edge, vec![ask]);
            assert!(!matches!(ends[0], Reply::Answer(ref a) if merged(a)));
            // One the upstream does not know costs no write, and says so.
            let unknown = refusal[0] == SCOPE_ANSWER;
            let not_served = Reply::Outcome(p::Outcome::Forbidden, Some(Rule::NotServed));
            assert_eq!(ends[0] == not_served, unknown, "{ends:?}");
            let counted = rules.hold().expect("the state").run;
            assert_eq!(counted, usize::from(!unknown));
            assert_eq!(words(&road), [word]);
        }
        let road = road(refusal, false);
        let ends = asked(
            edge(&road, Who::Cycle, false, here()),
            vec![runs(), merge()],
        );
        assert!(matches!(ends[0], Reply::Answer(_)), "{:?}", ends[0]);
        assert_eq!(words(&road)[..2], ["cycle-lend", "session"]);
        assert!(!words(&road)[2..].iter().any(|word| word == "session"));
    }
}

/// An upstream that refuses the permissions of every word: each call ends not
/// allowed, in the method's typed answer and with no cause of the
/// supervisor's.
#[test]
fn an_upstream_that_refuses_the_permissions_is_not_allowed() {
    let road = road(&[PERMISSIONS_ANSWER], true);
    let ends = asked(
        edge(&road, Who::Cycle, false, here()),
        vec![issue(), change()],
    );
    for end in ends {
        let Reply::Answer(item) = end else {
            panic!("{end:?}");
        };
        let want = tehas_adapter_api::typed::encode(&Err::<(), _>(p::Outcome::Forbidden));
        assert_eq!(item, want.expect("encodes"));
    }
    assert_eq!(words(&road), ["cycle-issues", "cycle-lend", "session"]);
    assert!(road.world.wrote().is_empty());
}

/// With no address for the upstream the host holds the call: nothing leaves,
/// by this path or the direct one.
#[test]
fn a_call_with_no_address_leaves_no_request() {
    let road = road(&[FINE_ANSWER], false);
    asked(
        edge(&road, Who::Cycle, false, Vec::new()),
        vec![issue(), change()],
    );
    assert!(road.seen.lock().expect("one lock").is_empty());
}

/// The typed answer of a method that ended with `why`.
fn typed(why: p::Outcome) -> Reply {
    Reply::Answer(tehas_adapter_api::typed::encode(&Err::<(), _>(why)).expect("encodes"))
}

/// A comment and an edit whose answer is lost, and whose reading again the
/// upstream refuses for the word: each may have been made, and the container
/// hears that, never that nothing was sent.
#[test]
fn a_write_that_may_have_been_made_is_never_told_as_not_served() {
    let lost = Ends::Server { applied: false };
    for ask in [comment(), edit()] {
        let method = ask.1;
        let road = road_of(&[b"", SCOPE_ANSWER], 2, Some(lost));
        let edge = edge_of_nine(&road);
        let rules = edge.rules.clone().expect("rules");
        let ends = asked(edge, vec![ask]);
        assert_eq!(ends, [typed(lost.outcome())], "{method}");
        assert_eq!(words(&road), ["cycle-issues"; 2], "{method}");
        assert_eq!(rules.hold().expect("the state").run, 1, "{method}");
    }
}

/// A call of two requests, one of them refused for the word and the other
/// taken, before it or after it: a part of the call may be done, so it ends
/// as the plugin ended it, and its count stays. Where both are refused for
/// the word nothing was done, and the container is told so. A call of the
/// lend is asked once more, as `session`, before any of it counts as refused.
#[test]
fn a_call_served_in_part_is_never_told_as_not_served() {
    let not_served = Reply::Outcome(p::Outcome::Forbidden, Some(Rule::NotServed));
    let plain = typed(p::Outcome::Forbidden);
    let issues = ["cycle-issues"; 2].as_slice();
    let first = ["cycle-lend", "session", "session"].as_slice();
    let second = ["cycle-lend", "cycle-lend", "session"].as_slice();
    type Row<'a> = (&'static [&'static [u8]], &'a Reply, usize, &'a [&'a str]);
    type Made = fn() -> (Port, &'static str, Item);
    let cases: [(Made, [Row; 4]); 2] = [
        (
            comment,
            [
                (&[FINE_ANSWER, SCOPE_ANSWER], &plain, 1, issues),
                (&[SCOPE_ANSWER, FINE_ANSWER], &plain, 1, issues),
                (&[b"", SCOPE_ANSWER], &plain, 1, issues),
                (&[SCOPE_ANSWER], &not_served, 0, issues),
            ],
        ),
        (
            change,
            [
                (&[FINE_ANSWER, SCOPE_ANSWER], &plain, 1, second),
                (&[SCOPE_ANSWER, SCOPE_ANSWER, FINE_ANSWER], &plain, 1, first),
                (&[b"", SCOPE_ANSWER], &plain, 1, second),
                (&[SCOPE_ANSWER], &not_served, 0, first),
            ],
        ),
    ];
    for (ask, rows) in cases {
        for (n, (answers, want, run, asks)) in rows.into_iter().enumerate() {
            let ask = ask();
            let method = ask.1;
            let road = road_of(answers, 2, Some(Ends::Forbidden));
            let edge = edge(&road, Who::Cycle, false, here());
            let rules = edge.rules.clone().expect("rules");
            assert_eq!(
                asked(edge, vec![ask]).as_slice(),
                std::slice::from_ref(want),
                "{n} {method}"
            );
            assert_eq!(words(&road), asks, "{n} {method}");
            assert_eq!(rules.hold().expect("the state").run, run, "{n} {method}");
        }
    }
}

/// What a made-up person's token reads as: no real one.
const PATS: &str = "pats-made-up-token";

/// The lender of a person's session with an upstream named, as `tehas dev`
/// builds it: the person's own token and the upstream's addresses.
struct Pats(Stamped);

impl tehas_forge_supervise::lend::Lender for Pats {
    fn token(&self, _from: tehas_forge_supervise::lend::Source) -> Option<p::Token> {
        panic!("a token of the factory's was asked for a person")
    }

    fn person(&self) -> Option<p::PersonToken> {
        let until = p::At::new(tehas_core::time::now() + 3600);
        let token = p::Token::new(p::Secret::new(PATS), until);
        Some(p::PersonToken::new(token, p::AccountId::new("pat")))
    }

    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        tehas_adapter_api::site::Lender::resolved(&self.0, None)
    }
}

/// The ends of `asks` by the session of pat on `road`.
fn pats(road: &Road, asks: Vec<(Port, &str, Item)>) -> Vec<Reply> {
    let who = Who::Person(p::PersonKey::new("pat"));
    let names = stamped(Socket::Console, "upstream.test", |_| here());
    let edge = Edge {
        lender: Arc::new(Pats(names)),
        rules: None,
        ..edge(road, who, false, here())
    };
    asked(edge, asks)
}

/// Every request the upstream read of pat's session carried pat's own token
/// and no scope word, `n` of them.
#[track_caller]
fn carried_pats(road: &Road, n: usize) {
    let seen = road.seen.lock().expect("one lock").clone();
    assert_eq!(seen.len(), n, "{seen:?}");
    for saw in &seen {
        assert!(saw.contains(PATS), "not the person's token: {saw}");
        assert!(!saw.contains("tehas-scope"), "a scope word left: {saw}");
    }
}

/// A person's session behind an upstream: its writes and its reads reach the
/// upstream with the person's own token and no scope word, and what it wrote
/// is the person's.
#[test]
fn a_persons_call_leaves_with_their_token_and_no_scope_word() {
    let road = road(&[FINE_ANSWER], false);
    let ends = pats(&road, vec![issue(), change(), runs()]);
    for end in &ends {
        assert!(matches!(end, Reply::Answer(_)), "{end:?}");
    }
    carried_pats(&road, 3);
    let wrote = road.world.wrote();
    assert_eq!(wrote.len(), 2);
    for w in &wrote {
        assert_eq!(w.by.login.as_str(), "pat", "{w:?}");
    }
}

/// An upstream that refuses a person's call, whatever word it refuses with:
/// the container hears that it is not allowed, never that the upstream does
/// not serve the call yet, since no scope word was sent. The call is asked
/// once and nothing is written.
#[test]
fn a_persons_call_an_upstream_refuses_is_never_told_as_not_served() {
    let plain = Reply::Outcome(p::Outcome::Forbidden, None);
    for answers in [
        &[SCOPE_ANSWER] as &'static [&'static [u8]],
        &[PERMISSIONS_ANSWER],
    ] {
        let road = road(answers, true);
        for end in pats(&road, vec![issue(), change(), runs()]) {
            assert!(
                end == plain || end == typed(p::Outcome::Forbidden),
                "{end:?}"
            );
        }
        carried_pats(&road, 3);
        assert!(road.world.wrote().is_empty());
    }
}
