//! The lines the compatible face serves, on composed answers of the ports:
//! the calls each makes, the text each prints, and what is refused.

use serde::Serialize;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::encode;
use tehas_forge_supervise::args::{retyped, Call as Sent};
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::{
    self as p, Account, AccountId, AccountKind, At, BlueprintNo, Comment, CommentId, Depth, Login,
    Mark, MarkName, Outcome, Realm, Ref, Refusal, Revision, Sent as Went, TicketKey, Took, Unread,
    WebLink, Whole, Within,
};

use crate::asks::{asks, bare, good};
use crate::common::{run, run_gh};
use crate::listener::{listen, unasked, Then};

const ALL: &str = "number,title,body,state,url,author,labels,createdAt,updatedAt";
/// 2026-12-23T13:48:44Z, and a minute after.
pub fn made() -> At {
    At::new(1_798_033_724)
}

pub fn changed() -> At {
    At::new(1_798_033_784)
}

/// A run on a listener that gives `answers`: the port and method of each
/// call, the status and both texts.
pub fn told(args: &[&str], answers: Vec<Vec<u8>>) -> (Vec<String>, u8, String, String) {
    let at = listen(answers.into_iter().map(Then::Say).collect());
    let (status, out, err) = run_gh(&at.sock, args);
    let calls = asks(&at.came()).into_iter().map(|ask| {
        let sent = Sent::Args(ask.args.clone());
        assert_eq!(retyped(ask.port, &ask.method, &ask.args), Ok(sent));
        format!("{}.{}", ask.port.name(), ask.method)
    });
    (calls.collect(), status, out, err)
}

/// A line that is answered: the calls it makes and what it prints.
#[track_caller]
pub fn prints(line: &str, answers: Vec<Vec<u8>>, calls: &[&str], text: &str) {
    let args: Vec<&str> = line.split(' ').collect();
    let (asked, status, out, err) = told(&args, answers);
    assert_eq!((status, err.as_str()), (0, ""), "{line}");
    assert_eq!(out, text, "{line}");
    assert_eq!(asked, calls, "{line}");
}

/// A line whose answers do not hold what is to be printed: 1, nothing on
/// standard output, and one line with `why`.
#[track_caller]
pub fn stops(line: &str, answers: Vec<Vec<u8>>, why: &str) {
    let args: Vec<&str> = line.split(' ').collect();
    let (_, status, out, err) = told(&args, answers);
    assert_eq!((status, out.as_str()), (1, ""), "{line}");
    assert_eq!(err, format!("gh: {line}: {why} (tehas-forge)\n"));
}

fn bp(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).unwrap()
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
}

pub fn web(n: u64) -> WebLink {
    WebLink::new(format!("https://example.test/{n}")).unwrap()
}

pub fn account(login: &str, id: Option<&str>, kind: AccountKind) -> Account {
    let mut a = Account::new(Realm::CodeHost, Login::new(login), kind);
    a.id = id.map(AccountId::new);
    a
}

pub fn alice() -> Account {
    account("alice", Some("198965"), AccountKind::Person)
}

fn blueprint(n: u64) -> p::Blueprint {
    let mut b = p::Blueprint::new(bp(n), made(), Revision::new("r"), web(n));
    b.title = "A \"title\"".to_string();
    b.body = "Without the marker.\n".to_string();
    b.raw = Some("Line <1> & more\n".to_string());
    b.open = true;
    b.author = Some(alice());
    b
}

fn digest(key: TicketKey, n: u64) -> p::TicketDigest {
    let state = p::TicketState::Open;
    let mut d = p::TicketDigest::new(key, state, made(), changed(), Revision::new("r"), web(n));
    d.title = format!("Title {n}");
    d
}

fn ticket(n: u64) -> p::Ticket {
    let mut d = digest(key(n), n);
    d.labels = vec!["kind:feature".to_string(), "Bug".to_string()];
    p::Ticket::new(d)
}

fn comment(id: &str, by: Option<Account>, body: &str) -> Comment {
    let mut c = Comment::new(CommentId::new(id), made(), Revision::new("r"), web(9));
    c.author = by;
    c.body = body.to_string();
    c
}

pub fn facts() -> p::Facts {
    let mut f = p::Facts::new(
        p::ProjectName::new("Acme/widget"),
        p::Branch::new("main").unwrap(),
    );
    f.public = true;
    f
}

fn named(name: &str) -> Mark {
    Mark::Project(MarkName::new(name).unwrap())
}

fn took<T>(items: Vec<T>, more: bool) -> Took<T> {
    let mut took = Took::default();
    (took.items, took.more) = (items, more);
    took
}

const VIEW: &[&str] = &["blueprints.blueprint", "tickets.ticket"];

#[test]
fn a_view_prints_the_fields_in_the_order_of_their_names() {
    prints(
        &format!("issue view 7 --json {ALL}"),
        vec![good(blueprint(7)), good(ticket(7))],
        VIEW,
        concat!(
            r#"{"author":{"is_bot":false,"login":"alice"},"#,
            r#""body":"Line <1> & more\n","createdAt":"2026-12-23T13:48:44Z","#,
            r#""labels":[{"name":"kind:feature"},{"name":"Bug"}],"number":7,"state":"OPEN","#,
            r#""title":"A \"title\"","updatedAt":"2026-12-23T13:49:44Z","#,
            r#""url":"https://example.test/7"}"#,
            "\n"
        ),
    );
}

/// Only the calls the fields need are made.
#[test]
fn a_view_asks_for_what_its_fields_need() {
    let b = || good(blueprint(7));
    prints(
        "issue view 7 --json body",
        vec![b()],
        &VIEW[..1],
        "{\"body\":\"Line <1> & more\\n\"}\n",
    );
    prints(
        "issue view --json=state 7",
        vec![b()],
        &VIEW[..1],
        "{\"state\":\"OPEN\"}\n",
    );
    prints(
        "issue view 7 --json labels",
        vec![good(p::Ticket::new(digest(key(7), 7)))],
        &VIEW[1..],
        "{\"labels\":[]}\n",
    );
    let mut closed = blueprint(7);
    (closed.open, closed.raw, closed.body) = (false, None, String::new());
    prints(
        "issue view 7 --json state,body",
        vec![good(closed)],
        &VIEW[..1],
        "{\"body\":\"\",\"state\":\"CLOSED\"}\n",
    );
}

#[test]
fn an_author_is_a_person_a_program_or_not_said() {
    let id = Some("198965");
    for (by, said) in [
        (
            Some(account("fixer[bot]", id, AccountKind::Bot)),
            r#"{"is_bot":true,"login":"app/fixer"}"#,
        ),
        (
            Some(account("fixer", None, AccountKind::Bot)),
            r#"{"is_bot":true,"login":"app/fixer"}"#,
        ),
        (
            Some(account("bob", None, AccountKind::Person)),
            r#"{"is_bot":false,"login":"bob"}"#,
        ),
        (
            Some(account("ours[bot]", id, AccountKind::Ours)),
            r#"{"is_bot":true,"login":"app/ours"}"#,
        ),
        (
            Some(account("acme", id, AccountKind::Unknown)),
            r#"{"login":"acme"}"#,
        ),
        (None, r#"{"is_bot":true,"login":"app/"}"#),
    ] {
        let mut b = blueprint(7);
        b.author = by;
        prints(
            "issue view 7 --json author",
            vec![good(b)],
            &VIEW[..1],
            &format!("{{\"author\":{said}}}\n"),
        );
    }
}

#[test]
fn the_comments_are_all_of_them() {
    let mut first = comment("1", Some(alice()), "Without.");
    first.raw = Some("Raw.\n".to_string());
    let bot = account("fixer[bot]", None, AccountKind::Bot);
    let all = Whole::new(vec![
        first,
        comment("2", Some(bot), "Two"),
        comment("3", None, ""),
        comment(
            "4",
            Some(account("ours[bot]", Some("7"), AccountKind::Ours)),
            "Four",
        ),
    ]);
    let line = "issue view 7 --json comments";
    let calls = &["blueprints.comments"];
    let of = |login: &str, body: &str| {
        format!(
            "{{\"author\":{{\"login\":\"{login}\"}},\"body\":\"{body}\",\"createdAt\":\"2026-12-23T13:48:44Z\",\"url\":\"https://example.test/9\"}}"
        )
    };
    let text = format!(
        "{{\"comments\":[{},{},{},{}]}}\n",
        of("alice", "Raw.\\n"),
        of("fixer", "Two"),
        of("", ""),
        of("ours", "Four")
    );
    prints(line, vec![good(all)], calls, &text);
    let none = Whole::<Comment>::default();
    prints(line, vec![good(none)], calls, "{\"comments\":[]}\n");
    let cut = wire::reply(&Reply::Answer(
        encode(&p::Got::<()>::Err(Outcome::Unread(Unread::Cut))).unwrap(),
    ));
    stops(
        line,
        vec![cut],
        "unread cut: the answer is longer than its bound",
    );
}

/// A marker the port took out of a text that it does not give whole, labels
/// it gives no names of: printed they would say less than is there.
#[test]
fn a_text_and_labels_that_are_not_whole_are_not_printed() {
    let not = "unread inconsistent: the answer does not agree with itself";
    let mut b = blueprint(7);
    (b.raw, b.markers) = (None, vec![p::Marker::HoldCleared]);
    stops("issue view 7 --json body", vec![good(b.clone())], not);
    prints(
        "issue view 7 --json number",
        vec![good(b)],
        &VIEW[..1],
        "{\"number\":7}\n",
    );
    let mut c = comment("1", None, "x");
    c.markers = vec![p::Marker::HoldCleared];
    stops(
        "issue view 7 --json comments",
        vec![good(Whole::new(vec![c]))],
        not,
    );
    let mut marked = p::Ticket::new(digest(key(7), 7));
    marked.digest.marks = vec![named("bug")];
    stops(
        "issue view 7 --json labels",
        vec![good(marked.clone())],
        not,
    );
    stops("issue view 7", plain(blueprint(7), marked), not);
    let mut typed = ticket(7);
    typed.digest.kind = Some(p::Kind::Unknown);
    stops(
        "issue view 7",
        plain(blueprint(7), typed),
        "unread: the type of the issue is not known",
    );
}

/// The answers of a plain view with one comment.
fn plain(b: p::Blueprint, t: p::Ticket) -> Vec<Vec<u8>> {
    let comments = Whole::new(vec![comment("1", None, "x")]);
    vec![good(b), good(t), good(comments)]
}

const PLAIN: &[&str] = &[
    "blueprints.blueprint",
    "tickets.ticket",
    "blueprints.comments",
    "code-host.facts",
];

#[test]
fn a_plain_view_has_a_line_for_each_thing() {
    let mut t = ticket(7);
    t.digest.kind = Some(p::Kind::Other(MarkName::new("Spike").unwrap()));
    t.digest.target = Some(p::TargetName::new(p::TargetId::new("3"), "2.3".to_string()));
    t.digest.parent = Some(Ref::Here(key(5)));
    t.parts = vec![
        p::Part::new(Ref::Here(key(8)), false),
        p::Part::new(
            Ref::Elsewhere {
                project: p::ProjectName::new("acme/other"),
                item: p::ItemName::new("9"),
            },
            true,
        ),
    ];
    // gh names a closed one too.
    let change = Ref::Here(p::Item::Change(p::ChangeNo::new(10).unwrap()));
    let done = Ref::Here(p::Item::Ticket(key(11)));
    t.blockers = vec![
        p::Blocker::new(change, p::BlockerState::Open),
        p::Blocker::new(done, p::BlockerState::Closed),
    ];
    t.digest.labels.push("apple".to_string());
    t.assignees = vec![alice(), account("bob", None, AccountKind::Person)];
    let mut answers = plain(blueprint(7), t);
    answers.push(good(facts()));
    prints(
        "issue view 7",
        answers,
        PLAIN,
        "title:\tA \"title\"\n\
         state:\tOPEN\n\
         author:\talice\n\
         labels:\tapple, Bug, kind:feature\n\
         comments:\t1\n\
         assignees:\talice, bob\n\
         milestone:\t2.3\n\
         issue-type:\tSpike\n\
         parent:\tAcme/widget#5\n\
         sub-issues:\tAcme/widget#8, acme/other#9\n\
         sub-issues-completed:\t1/2\n\
         blocked-by:\tAcme/widget#10, Acme/widget#11\n\
         number:\t7\n\
         --\n\
         Line <1> & more\n\n",
    );
    // With nothing to name, the project's name is not asked for.
    let mut bare = blueprint(7);
    let ours = account("ours[bot]", Some("7"), AccountKind::Ours);
    (bare.author, bare.open) = (Some(ours), false);
    prints(
        "issue view 7",
        plain(bare, p::Ticket::new(digest(key(7), 7))),
        &PLAIN[..3],
        "title:\tA \"title\"\n\
         state:\tCLOSED\n\
         author:\tours\n\
         labels:\t\n\
         comments:\t1\n\
         assignees:\t\n\
         milestone:\t\n\
         issue-type:\t\n\
         parent:\t\n\
         sub-issues:\t\n\
         sub-issues-completed:\t\n\
         blocked-by:\t\n\
         number:\t7\n\
         --\n\
         Line <1> & more\n\n",
    );
}

/// Those that cannot be seen from here have no name: the line says how many.
#[test]
fn a_plain_view_counts_what_it_cannot_name() {
    fn unseen<T>() -> Ref<T> {
        Ref::Elsewhere {
            project: p::ProjectName::new("unknown/unknown"),
            item: p::ItemName::new("unknown"),
        }
    }
    let mut t = ticket(7);
    let one = p::Part::new(Ref::Here(key(8)), true);
    t.parts = vec![one, p::Part::new(unseen(), true)];
    t.blockers = vec![p::Blocker::new(unseen(), p::BlockerState::Open); 2];
    let mut answers = plain(blueprint(7), t);
    answers.push(good(facts()));
    let (_, status, out, err) = told(&["issue", "view", "7"], answers);
    assert_eq!(status, 0, "{err}");
    let want = "sub-issues:\tAcme/widget#8, 1 that cannot be seen here\n\
                sub-issues-completed:\t0/2\n\
                blocked-by:\t2 that cannot be seen here\n";
    assert!(out.contains(want), "{out}");
    assert!(!out.contains("unknown"), "{out}");
}

/// What another account wrote moves no terminal, adds no line above the body
/// and hides nothing; as JSON its value is the same.
#[test]
fn a_hostile_text_is_printed_harmless() {
    let mut b = blueprint(7);
    let title = "a\u{1b}[2J\nnumber:\t8\u{202e}";
    let body = "one\r\ntwo\rthree\t\u{1b}]0;x\u{7}\u{9b}\u{200b}\n";
    (b.title, b.raw) = (title.to_string(), Some(body.to_string()));
    let answers = plain(b.clone(), p::Ticket::new(digest(key(7), 7)));
    let (_, status, out, _) = told(&["issue", "view", "7"], answers);
    assert_eq!(status, 0);
    assert!(
        out.starts_with("title:\ta\\u{1b}[2J\\nnumber:\\t8\\u{202e}\nstate:\tOPEN\n"),
        "{out:?}"
    );
    let end = "--\none\r\ntwo\\rthree\t\\u{1b}]0;x\\u{7}\\u{9b}\\u{200b}\n\n";
    assert!(out.ends_with(end), "{out:?}");
    let args = ["issue", "view", "7", "--json", "title,body"];
    let (_, _, out, _) = told(&args, vec![good(b)]);
    assert!(out.bytes().all(|b| b == b'\n' || (0x20..0x7f).contains(&b)));
    assert_eq!(out.lines().count(), 1);
    let read: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(read, serde_json::json!({"title": title, "body": body}));
}

/// The one call of a line, its arguments among it.
pub fn first<A: Serialize>(line: &[&str], answer: Vec<u8>, (port, method, sent): (Port, &str, A)) {
    let at = listen(vec![Then::Say(answer)]);
    let (status, _, err) = run_gh(&at.sock, line);
    assert_eq!((status, err.as_str()), (0, ""), "{line:?}");
    let [ask] = &asks(&at.came())[..] else {
        panic!("not one call: {line:?}")
    };
    assert_eq!((ask.port, ask.method.as_str()), (port, method));
    assert_eq!(ask.args, encode(&sent).unwrap(), "{line:?}");
}

#[test]
fn a_line_sends_its_own_number_state_and_limit() {
    let n = |n| std::num::NonZeroU32::new(n).unwrap();
    let cut = Depth::Cut { notes: 0 };
    first(
        &["issue", "view", "7", "--json", "title"],
        good(blueprint(7)),
        (Port::Blueprints, "blueprint", (bp(7), cut)),
    );
    first(
        &["issue", "view", "7", "--json", "labels"],
        good(ticket(7)),
        (Port::Tickets, "ticket", (key(7), cut, None::<p::Window>)),
    );
    first(
        &["issue", "view", "7", "--json", "comments"],
        good(Whole::<Comment>::default()),
        (Port::Blueprints, "comments", (bp(7), p::ALL_MAX)),
    );
    for (state, open) in [
        (&[][..], Some(true)),
        (&["--state", "open"], Some(true)),
        (&["--state", "closed"], Some(false)),
        (&["--state", "all"], None),
    ] {
        let list = &["issue", "list", "--limit", "9", "--json", "number"];
        let filter = p::Filter {
            open,
            ..p::Filter::default()
        };
        first(
            &[list, state].concat(),
            good(Took::<p::TicketDigest>::default()),
            (Port::Tickets, "recent", (filter, n(9))),
        );
        let search = &["--search", "two words"];
        let sent = ("two words", Within::Everything, open, n(9));
        first(
            &[&list[..], state, search].concat(),
            good(Took::<p::BlueprintHit>::default()),
            (Port::Blueprints, "search", sent),
        );
    }
}

#[test]
fn a_list_is_the_first_rows_or_none() {
    let line = "issue list --state all --limit 2 --json number,title,state,url";
    let calls = &["tickets.recent"];
    let mut closed = digest(key(6), 6);
    closed.state = p::TicketState::Closed(p::CloseReason::Done);
    let rows = vec![digest(key(7), 7), closed];
    let text = concat!(
        r#"[{"number":7,"state":"OPEN","title":"Title 7","url":"https://example.test/7"},"#,
        r#"{"number":6,"state":"CLOSED","title":"Title 6","url":"https://example.test/6"}]"#,
        "\n"
    );
    // gh says nothing of the others past the limit.
    prints(line, vec![good(took(rows.clone(), true))], calls, text);
    prints(line, vec![good(took(rows.clone(), false))], calls, text);
    let none = || took(Vec::<p::TicketDigest>::new(), false);
    prints(line, vec![good(none())], calls, "[]\n");
    // Fewer rows than were asked, and more there.
    stops(
        line,
        vec![good(took(rows[..1].to_vec(), true))],
        "unread inconsistent: the answer does not agree with itself",
    );
    let word = TicketKey::Key(p::KeyText::new("PROJ-7").unwrap());
    stops(
        line,
        vec![good(took(vec![digest(word, 7)], false))],
        "unread: an issue has no number",
    );
}

#[test]
fn a_search_asks_for_the_address_of_each_hit_and_reads_none() {
    let hit = |n, open| {
        let mut hit = p::BlueprintHit::new(bp(n));
        (hit.title, hit.open) = (format!("Hit {n}"), open);
        hit
    };
    let hits = || good(took(vec![hit(7, true), hit(3, false)], true));
    let search = "blueprints.search";
    prints(
        "issue list --search words --state all --limit 2 --json number,title,state,url",
        vec![hits(), bare(Some(web(7))), bare(Some(web(3)))],
        &[search, "tickets.link", "tickets.link"],
        concat!(
            r#"[{"number":7,"state":"OPEN","title":"Hit 7","url":"https://example.test/7"},"#,
            r#"{"number":3,"state":"CLOSED","title":"Hit 3","url":"https://example.test/3"}]"#,
            "\n"
        ),
    );
    prints(
        "issue list --search words --limit 2 --json number",
        vec![hits()],
        &[search],
        "[{\"number\":7},{\"number\":3}]\n",
    );
    stops(
        "issue list --search words --limit 3 --json number",
        vec![hits()],
        "unread inconsistent: the answer does not agree with itself",
    );
    let no = wire::reply(&Reply::Outcome(Outcome::Forbidden, None));
    stops(
        "issue list --search words --limit 2 --json url",
        vec![hits(), no],
        "forbidden: this container may not ask this, or this actor may not do it",
    );
    // What is no address is no answer, and is not printed.
    let line = ["issue", "list", "--search", "words", "--limit", "2"];
    let line = [&line[..], &["--json", "url"]].concat();
    let (_, status, out, err) = told(&line, vec![hits(), bare("javascript:alert(1)")]);
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
}

/// The cite a search sends for a hit, and the page `repo view` asks for.
#[test]
fn an_address_is_asked_by_the_hits_own_number() {
    let hit = took(vec![p::BlueprintHit::new(bp(7))], false);
    let at = listen(vec![Then::Say(good(hit)), Then::Say(bare(Some(web(7))))]);
    let line = "issue list --search words --limit 2 --json url";
    let line: Vec<&str> = line.split(' ').collect();
    let (status, out, err) = run_gh(&at.sock, &line);
    let want = "[{\"url\":\"https://example.test/7\"}]\n";
    assert_eq!((status, out.as_str(), err.as_str()), (0, want, ""));
    let sent = &asks(&at.came())[1];
    let cite = (p::Cite::Blueprint(Ref::Here(bp(7))),);
    assert_eq!(sent.args, encode(&cite).unwrap());
    first(
        &["repo", "view", "--json", "url"],
        bare(Some(web(1))),
        (Port::Site, "read-page", (p::SitePage::Project,)),
    );
}

/// An adapter with no address for a thing: the field is left out and one
/// line says so, however many there are.
#[test]
fn an_address_that_is_not_given_is_left_out_and_said() {
    let none = || bare(None::<WebLink>);
    let said = |line: &str, answers, text: &str, why: &str| {
        let args: Vec<&str> = line.split(' ').collect();
        let (_, status, out, err) = told(&args, answers);
        assert_eq!((status, out.as_str()), (0, text), "{line}");
        assert_eq!(err, format!("gh: {line}: left out: {why} (tehas-forge)\n"));
    };
    let hits = [7, 3, 4].map(|n| p::BlueprintHit::new(bp(n))).to_vec();
    said(
        "issue list --search words --limit 3 --json number,url",
        vec![good(took(hits, false)), none(), bare(Some(web(3))), none()],
        "[{\"number\":7},{\"number\":3,\"url\":\"https://example.test/3\"},{\"number\":4}]\n",
        "url, where the adapter gives no address of an issue",
    );
    let why = "url, for the adapter gives no address of the project";
    said(
        "repo view --json url,nameWithOwner",
        vec![good(facts()), none()],
        "{\"nameWithOwner\":\"Acme/widget\"}\n",
        why,
    );
    said("repo view --json url", vec![none()], "{}\n", why);
}

/// The names `held`, read as an adapter reads its site's list.
fn names(held: &[&str]) -> Vec<u8> {
    good(p::LabelNames::read_list(held.iter().copied()))
}

/// Every name is asked for, whatever the line's limit: the port says of the
/// whole list alone what it leaves out.
#[test]
fn a_list_of_labels_is_their_own_names() {
    let line = "label list --limit 1000 --json name";
    let asked = &["tickets.label-names"];
    prints(
        line,
        vec![names(&["status:ready", "c++", "it's \"new\""])],
        asked,
        "[{\"name\":\"status:ready\"},{\"name\":\"c++\"},{\"name\":\"it's \\\"new\\\"\"}]\n",
    );
    prints(line, vec![names(&[])], asked, "[]\n");
    prints(
        "label list --limit 1 --json name",
        vec![names(&["a", "b"])],
        asked,
        "[{\"name\":\"a\"}]\n",
    );
    first(
        &["label", "list", "--limit", "1", "--json", "name"],
        names(&["a", "b"]),
        (Port::Tickets, "label-names", (p::ALL_MAX,)),
    );
    let cut = wire::reply(&Reply::Outcome(Outcome::Unread(Unread::Cut), None));
    let (_, status, out, err) = told(&line.split(' ').collect::<Vec<_>>(), vec![cut]);
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
}

/// A short list never looks whole: the names are printed, what is left out is
/// counted by reason, and the status is no other line's. It is said of a
/// list cut at its limit too.
#[test]
fn a_list_of_labels_says_what_it_leaves_out() {
    let long = "x".repeat(257);
    let held = ["a", "", &long, "b\nc", "", "d"];
    for (limit, text) in [
        ("1000", "[{\"name\":\"a\"},{\"name\":\"d\"}]\n"),
        ("1", "[{\"name\":\"a\"}]\n"),
    ] {
        let args = ["label", "list", "--limit", limit, "--json", "name"];
        let (_, status, out, err) = told(&args, vec![names(&held)]);
        assert_eq!((status, out.as_str()), (5, text));
        assert_eq!(
            err,
            format!("gh: label list --limit {limit} --json name: left out: 2 labels with no name, 1 label with a name that is too long, 1 label with a control character in the name (tehas-forge)\n")
        );
    }
}

#[test]
fn a_repo_view_asks_for_what_its_fields_need() {
    let mut ways = p::MergeWays::new();
    (ways.merge, ways.squash) = (true, true);
    let calls = &["code-host.facts", "code-host.merge-ways", "site.read-page"];
    let (facts, ways) = (|| good(facts()), || good(ways));
    let all = "nameWithOwner,url,defaultBranchRef,squashMergeAllowed,mergeCommitAllowed,rebaseMergeAllowed";
    prints(
        &format!("repo view --json {all}"),
        vec![facts(), ways(), bare(Some(web(1)))],
        calls,
        concat!(
            r#"{"defaultBranchRef":{"name":"main"},"mergeCommitAllowed":true,"#,
            r#""nameWithOwner":"Acme/widget","rebaseMergeAllowed":false,"#,
            r#""squashMergeAllowed":true,"url":"https://example.test/1"}"#,
            "\n"
        ),
    );
    prints(
        "repo view --json url",
        vec![bare(Some(web(1)))],
        &calls[2..],
        "{\"url\":\"https://example.test/1\"}\n",
    );
    prints(
        "repo view --json squashMergeAllowed,mergeCommitAllowed,rebaseMergeAllowed",
        vec![ways()],
        &calls[1..2],
        concat!(
            r#"{"mergeCommitAllowed":true,"rebaseMergeAllowed":false,"#,
            r#""squashMergeAllowed":true}"#,
            "\n"
        ),
    );
    prints(
        "repo view --json defaultBranchRef --jq .defaultBranchRef.name",
        vec![facts()],
        &calls[..1],
        "main\n",
    );
}

#[test]
fn a_project_is_private_or_not_and_no_other_is_told_of() {
    let calls = &["code-host.facts"];
    let line = "api repos/acme/widget --jq .private";
    prints(line, vec![good(facts())], calls, "false\n");
    let mut hidden = facts();
    hidden.public = false;
    prints(line, vec![good(hidden)], calls, "true\n");
    stops(
        "api repos/acme/other --jq .private",
        vec![good(facts())],
        "refused: it is not this container's project, and no other is served",
    );
}

/// Every way a call ends has this face's status and one line.
#[test]
fn an_end_that_is_no_answer_has_its_status() {
    let line = ["issue", "view", "7", "--json", "body"];
    for (outcome, status, said) in [
        (
            Outcome::NotFound,
            1,
            "not-found: not found, or not visible to this actor",
        ),
        (
            Outcome::SignedOut,
            4,
            "signed-out: the credential is no longer good",
        ),
        (
            Outcome::Refused(Refusal::Unsupported),
            10,
            "refused unsupported: not served by this host's adapter; nothing was changed, and asking again does not help",
        ),
        (
            Outcome::Unavailable {
                why: p::Passing::Timeout,
                sent: Went::No,
            },
            1,
            "unavailable not-sent timeout: no answer came in time. A read changes nothing: ask again",
        ),
    ] {
        let reply = wire::reply(&Reply::Outcome(outcome, None));
        let (_, got, out, err) = told(&line, vec![reply]);
        assert_eq!((got, out.as_str()), (status, ""), "{err}");
        let line = line.join(" ");
        assert_eq!(err, format!("gh: {line}: {said} (tehas-forge)\n"));
    }
    let mut args = vec!["gh"];
    args.extend(line);
    let (status, _, err) = run(&args);
    assert_eq!(status, 1);
    assert!(err.contains(": no-forge missing: "), "{err}");
}

/// Every line that is not served whole ends 64 with one line, and nothing is
/// asked: the subset's deferred rows, and lines beside the rows that are
/// served.
#[test]
fn a_line_that_no_row_takes_is_refused_and_asks_nothing() {
    let long = format!("issue view 7 --json {ALL},id");
    for line in [
        "help issue",
        "version",
        "--version x",
        "secret list",
        "issue",
        "issue view",
        "issue view 0",
        "issue view -1",
        "issue view #7",
        "issue view https://example.test/7",
        "issue view 7 8",
        "issue view 7 --comments",
        "issue view 7 --web",
        "issue view 7 -R acme/widget",
        "issue view 7 --json",
        "issue view 7 --json nosuch",
        "issue view 7 --json comments,title",
        "issue view 7 --json title --json body",
        "issue view 7 --json title --jq .title",
        &long,
        "issue list",
        "issue list --limit 5",
        "issue list --json number",
        "issue list --limit 0 --json number",
        "issue list --limit x --json number",
        "issue list --limit 5 --json number,labels",
        "issue list --limit 5 --json number --state merged",
        "issue list --limit 5 --json number --label",
        "issue list --limit 5 --json comments --label bug",
        "issue list --limit 5 --json number --label bug --search words",
        "issue list --limit 5 --json number --label bug --assignee bob",
        "issue list --json number --label bug",
        "issue list --limit 5 --json number --search",
        "issue list --limit 5 --json number --search is:pr",
        "issue list --limit 5 --json number --search=",
        "issue list -L 5 --json number",
        "issue list 7 --limit 5 --json number",
        "label list --json name",
        "label list --limit 5 --json name,color",
        "repo view",
        "repo view acme/widget --json url",
        "repo view --json id",
        "repo view --json defaultBranchRef --jq .",
        "repo view --json nameWithOwner --jq .defaultBranchRef.name",
        "api repos/acme/widget",
        "api repos/acme/widget --jq .id",
        "api /repos/acme/widget --jq .private",
        "api repos/acme/widget/issues --jq .private",
        "api repos/acme --jq .private",
        "api repos/acme/widget --jq .private --method DELETE",
        "issue create --title t",
        "issue create --body-file f",
        "issue create --title t --body b",
        "issue create --title t --body-file f --assignee bob",
        "issue create -t t -F f",
        "issue create 7 --title t --body-file f",
        "issue edit 7",
        "issue edit --body-file f",
        "issue edit 7 8 --add-label x",
        "issue edit 7 --title t",
        "issue edit 7 --body-file f --add-label x",
        "issue edit 7 --add-label x --add-label y",
        "issue edit 7 --add-label x --remove-label y",
        "issue edit #7 --body-file f",
        "issue comment 7",
        "issue comment 7 --body b",
        "issue comment 7 --body-file f --edit-last",
        "issue comment 0 --body-file f",
        "issue close 7",
        "issue delete 7 --yes",
        "label create --color ededed --force",
        "label create x --force",
        "label create x --color ededed --force=true",
        "label delete x --yes",
        "label edit x --color ededed",
        "pr create --title t",
        "pr create --body b",
        "pr create --title t --body b --body-file f",
        "pr create --title t --body b --fill",
        "pr create --title t --body b --label x",
        "pr edit 7",
        "pr edit 7 --title t",
        "pr edit 7 --body-file f --add-label x",
        "pr edit 7 --add-label x --remove-label y",
        "pr edit fix/x --body-file f",
        "pr ready",
        "pr ready fix/x",
        "pr ready 7 --undo=true",
        "pr merge 7 --squash --delete-branch --match-head-commit x",
        "pr close 7",
        "pr review 7 --approve",
        "pr comment 7",
        "pr comment 7 --body b",
        "pr comment 7 --body-file f --edit-last",
        "run view 7 --log-failed",
        "api graphql -f query=x",
        "api /repos/acme/widget/actions/runs/7",
        "api /repos/acme/widget/actions/runs/7/jobs --paginate",
        "api repos/{owner}/{repo}/branches/a/b",
        "api repos/{owner}/{repo}/branches/",
        "api repos/{owner}/{repo}/branches/main?per_page=100",
        "api repos/{owner}/{repo}/rules/branches/main",
        "api repos/{owner}/{repo}/rules/branches/?per_page=100",
        "api repos/acme/widget/branches/main",
        "api repos/{owner}/{repo}/branches/main -X DELETE",
        "api repos/{owner}/{repo}/branches/main --jq .private",
    ] {
        let args: Vec<&str> = line.split_whitespace().collect();
        unasked(|sock| {
            let (status, out, err) = run_gh(sock, &args);
            assert_eq!((status, out.as_str()), (64, ""), "{line}");
            let (begins, ends) = refusal(line);
            assert!(err.starts_with(&begins) && err.ends_with(ends), "{err}");
            assert_eq!(err.lines().count(), 1, "{err}");
        });
    }
}

/// How the refusal of `line` begins and ends, the next step between them.
fn refusal(line: &str) -> (String, &'static str) {
    (
        format!("gh: '{line}' is not in tehas-forge's gh subset, and nothing was asked."),
        " `gh help` lists the lines it takes\n",
    )
}

/// The help is what the program's own face prints for `help gh`, and is
/// printed where gh prints its own.
#[test]
fn gh_prints_its_help_and_asks_nothing() {
    let native = run(&["tehas-forge", "help", "gh"]);
    assert_eq!((native.0, native.2.as_str()), (0, ""));
    for line in [&[][..], &["help"], &["--help"], &["-h"]] {
        unasked(|sock| {
            let (status, out, err) = run_gh(sock, line);
            assert_eq!((status, err.as_str()), (0, ""), "{line:?}");
            assert_eq!(out, native.1, "{line:?}");
        });
    }
}

/// The `gh` lines that pi-rukas v1.0.0 teaches its roles in modules/ and the
/// prompts of its drivers and this face refuses, each with what its next step
/// says. The lines it teaches and this face takes are the rows' own laws.
const TAUGHT: &[(&str, &str)] = &[
    // modules/workflows/issue-workflow.md
    (
        "issue comment 7 --body text",
        "`gh issue comment N --body-file FILE`",
    ),
    ("issue create --title t --body text", "`gh issue create "),
    ("issue close 7", "A person does that"),
    ("issue reopen 7", "A person does that"),
    ("issue list --limit 15", "`gh issue list --limit 30 --json "),
    (
        "issue list --state closed --limit 5",
        "`gh issue list --limit 30 --json ",
    ),
    ("api repos/acme/widget/issues/7", "`gh issue view N --json "),
    (
        "api repos/acme/widget/issues -f state=open -f per_page=100",
        "`gh issue list ",
    ),
    // modules/workflows/ci-monitoring.md and modules/core/codemode.md, and the
    // line pi-rukas's own forge_read builds for the same log
    ("run view 7 --log-failed", "`gh pr checks N` names"),
    (
        "api /repos/acme/widget/actions/runs/7/jobs --paginate",
        "`gh pr checks N` names",
    ),
    ("run list", "`gh run list --branch BRANCH --limit 1 "),
    ("run watch 7", "`gh run view N --json status,conclusion`"),
    ("pr checks 7 --watch", "again after a pause"),
    // modules/workflows/git-workflow.md
    ("pr review --approve", "A person does that"),
];

/// Lines beside those, one for each other next step.
const OTHERS: &[(&str, &str)] = &[
    ("issue view 7 --comments", "`gh issue view N --json "),
    ("issue edit 7 --title t", "`gh issue edit N "),
    ("pr view 7", "`gh pr view N --json "),
    ("pr list", "`gh pr list --limit 30 "),
    ("pr create --fill", "`gh pr create "),
    ("pr comment 7 --body b", "`gh pr comment N "),
    ("pr edit 7 --title t", "`gh pr edit N "),
    ("pr merge 7 --squash", "--match-head-commit COMMIT`"),
    ("pr ready fix/x", "`gh pr ready N --undo`"),
    ("repo view", "`gh repo view --json "),
    ("run view 7", "`gh run view N --json "),
    ("label list", "`gh label list "),
    ("label delete x", "by a person or its host"),
    ("search issues words", "`gh issue list --search WORDS "),
    ("api repos/acme/widget", "`gh repo view --json "),
    (
        "api repos/acme/widget/issues/7/comments",
        "`gh issue view N --json comments`",
    ),
    ("api repos/acme/widget/pulls?state=open", "`gh pr list "),
    ("api repos/acme/widget/pulls/7", "`gh pr view N "),
    ("api repos/acme/widget/actions/runs/7", "`gh run view N "),
];

/// A refused line that a role is taught has a next step, and each line that a
/// next step names is one that this face takes.
#[test]
fn a_refused_line_names_a_line_that_is_taken() {
    let dir = tehas_core::testdir::TestDir::new("forge-gh-next");
    let file = dir.join("body.md");
    std::fs::write(&file, "text\n").unwrap();
    let file = file.to_str().unwrap();
    let commit = "a".repeat(40);
    for (line, says) in TAUGHT.iter().chain(OTHERS) {
        let args: Vec<&str> = line.split(' ').collect();
        let mut said = String::new();
        unasked(|sock| {
            let (status, _, err) = run_gh(sock, &args);
            assert_eq!(status, 64, "{line}");
            said = err;
        });
        let (begins, ends) = refusal(line);
        let next = said
            .strip_prefix(&begins)
            .and_then(|s| s.strip_suffix(ends));
        let next = next.unwrap_or_else(|| panic!("{line}: {said}"));
        assert!(next.contains(says), "{line}: {next}");
        for (n, named) in next.split('`').enumerate() {
            if n % 2 == 0 {
                continue;
            }
            let typed = named.strip_prefix("gh ").expect("a line of gh");
            let typed: Vec<&str> = typed
                .split(' ')
                .map(|w| match w {
                    "N" => "7",
                    "FILE" => file,
                    "COMMIT" => &commit,
                    w => w,
                })
                .collect();
            let (status, _, err) = run_gh(&dir.join("no.sock"), &typed);
            assert_ne!(status, 64, "{line}: {named}: {err}");
        }
    }
}
