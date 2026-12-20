//! The laws of the agent's socket over the wire: which methods of the
//! ports it answers, which scope words, and the site a caller makes of
//! it. The methods are walked from `api/adapter/adapter.wit`, not listed
//! here, so one added to a port meets these laws with no line changed.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter_api::caller::{Connection, End};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::serve::{self, Served};
use tehas_adapter_api::site::{AdapterSite, Lender};
use tehas_adapter_api::sockets::{self, Port, Serve, Socket};
use tehas_adapter_api::typed::encode;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{laws, *};
use wit_parser::Resolve;

const C: Caller = Caller::new("test.agent");

/// The writes of the code host that this socket may serve, written here a
/// second time: a word more in the program's list breaks the law.
const MAY: [&str; 6] = [
    "open-change",
    "edit-change",
    "mark-change",
    "unmark-change",
    "comment-change",
    "close-change",
];

/// A fake site served on an agent's socket in a folder of its own.
struct Host(PathBuf, Arc<FakeSite>);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn host(w: &World) -> Host {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "agl-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let listener = sockets::bind_agent(&dir).expect("the socket binds");
    let site = Arc::new(FakeSite::new(w));
    let served = site.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let site = served.clone();
            std::thread::spawn(move || {
                let desk = Desk::new(Duration::from_secs(5));
                serve::answer_agent(stream, site.as_ref(), &desk);
            });
        }
    });
    Host(dir, site)
}

/// A lender of a scope word alone.
struct Word(Scope);

impl Lender for Word {
    fn lend(&self) -> Option<Token> {
        None
    }
    fn scope(&self) -> Option<Scope> {
        Some(self.0)
    }
}

fn site(host: &Host, w: &World, scope: Scope) -> AdapterSite {
    let pin = Ok(Some(w.project_id()));
    AdapterSite::connect_lending(&host.0, Serve::Agent, pin, Arc::new(Word(scope)))
        .expect("the site connects")
}

/// Every method the world exports, by the port that answers it.
fn methods() -> Vec<(Port, String)> {
    let mut resolve = Resolve::new();
    resolve
        .push_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/adapter"))
        .expect("api/adapter resolves");
    let (_, site) = resolve
        .interfaces
        .iter()
        .find(|(_, i)| i.name.as_deref() == Some("site"))
        .expect("the interface of the site");
    site.functions
        .keys()
        .map(|name| match name.split_once(']') {
            None => (Port::Site, name.clone()),
            Some((_, name)) => {
                let (port, method) = name.split_once('.').expect("a method of a port");
                let port = Port::parse(port).expect("a port of the table");
                (port, method.to_string())
            }
        })
        .collect()
}

/// The ports that open a handle.
const HANDLES: [Port; 8] = [
    Port::Tickets,
    Port::TicketWrites,
    Port::Blueprints,
    Port::BlueprintWrites,
    Port::CodeHost,
    Port::CodeHostWrites,
    Port::Identity,
    Port::Board,
];

/// One call with no arguments: what the host's frame answers.
fn ask(
    conn: &mut Connection,
    port: Port,
    method: &str,
    handle: Option<i64>,
    scope: Option<&str>,
) -> Result<Item, Outcome> {
    let mut args = Vec::new();
    if method == "open" {
        let word = scope.and_then(tehas_adapter_api::words::scope_of);
        let by = Actor::Ours(word.unwrap_or(Scope::Full));
        args.push(("by".to_string(), encode(&by).expect("an actor crosses")));
        args.push(("caller".to_string(), Item::Text("test.agent".to_string())));
    }
    args.extend(handle.map(|n| ("handle".to_string(), Item::Int(n))));
    args.extend(scope.map(|w| ("scope".to_string(), Item::Text(w.to_string()))));
    let end = conn.call(port, method, args, None, None, &mut |_| None);
    match end.expect("the host answers") {
        End::Answer(item) => Ok(item),
        End::Outcome(why, _) => Err(why),
    }
}

/// The handles of the ports that open on `conn` under `scope`.
fn open(conn: &mut Connection, scope: Option<&str>) -> Vec<(Port, i64)> {
    HANDLES
        .into_iter()
        .filter_map(|port| match ask(conn, port, "open", None, scope) {
            Ok(item) => Some((port, item.int().expect("a handle's number"))),
            Err(why) => {
                assert_eq!(why, Outcome::Forbidden, "{port:?} is not served");
                None
            }
        })
        .collect()
}

fn handle_of(open: &[(Port, i64)], port: Port) -> Option<i64> {
    open.iter().find(|(p, _)| *p == port).map(|(_, n)| *n)
}

/// Each method of each port is answered or ends `Forbidden` as the closed
/// list says: of the code host's writes the six alone, beside the reads
/// of the same handle, and every other word is refused, one that no port
/// has yet among them.
#[test]
fn the_agents_socket_answers_the_listed_writes_of_the_code_host_and_no_other() {
    let host = host(&World::same_item());
    let mut conn = Connection::connect(&host.0, Serve::Agent).expect("the host is up");
    let handles = open(&mut conn, Some("agent"));
    assert_eq!(handles.len(), HANDLES.len(), "each handle's port opens");
    let methods = methods();
    let mut refused = Vec::new();
    for (port, method) in methods.iter().filter(|(_, m)| m != "open") {
        let end = ask(
            &mut conn,
            *port,
            method,
            handle_of(&handles, *port),
            Some("agent"),
        );
        if end == Err(Outcome::Forbidden) {
            refused.push((*port, method.as_str()));
        }
    }
    let closed: Vec<(Port, &str)> = methods
        .iter()
        .filter(|(port, m)| {
            *port == Port::CodeHostWrites
                && !["open", "take-reports"].contains(&m.as_str())
                && !MAY.contains(&m.as_str())
        })
        .map(|(port, m)| (*port, m.as_str()))
        .collect();
    assert_eq!(refused, closed);
    for word in ["merge", "propose", "tag"] {
        assert!(closed.contains(&(Port::CodeHostWrites, word)), "{word}");
    }
    let writes = handle_of(&handles, Port::CodeHostWrites);
    for word in ["a-write-of-tomorrow", "Merge", "open_change", ""] {
        let end = ask(&mut conn, Port::CodeHostWrites, word, writes, Some("agent"));
        assert_eq!(end, Err(Outcome::Forbidden), "{word:?} is on no list");
    }
    for (_, read) in methods
        .iter()
        .filter(|(p, m)| *p == Port::CodeHost && m != "open")
    {
        let end = ask(&mut conn, Port::CodeHostWrites, read, writes, Some("agent"));
        assert_ne!(end, Err(Outcome::Forbidden), "{read} is a read");
    }
}

/// No scope word gives more than the socket does: under a word that is
/// not the agent's every method of every port ends `Forbidden`, with no
/// word all but the `realms` preflight do, and under `read` no port of
/// writes opens.
#[test]
fn no_scope_word_widens_the_agents_socket() {
    let host = host(&World::same_item());
    let mut conn = Connection::connect(&host.0, Serve::Agent).expect("the host is up");
    let handles = open(&mut conn, Some("agent"));
    let before = host.1.meter();
    let methods = methods();
    for scope in [
        Some("full"),
        Some("cycle"),
        Some("cycle-merge"),
        Some("session"),
        Some("files"),
        Some("no-such-word"),
        None,
    ] {
        for (port, method) in &methods {
            if scope.is_none() && method == "realms" {
                continue;
            }
            let end = ask(&mut conn, *port, method, handle_of(&handles, *port), scope);
            let what = format!("{port:?} {method} under {scope:?}");
            assert_eq!(end, Err(Outcome::Forbidden), "{what}");
        }
    }
    assert_eq!(host.1.meter(), before, "nothing of them ran");
    let read: Vec<Port> = open(&mut conn, Some("read"))
        .into_iter()
        .map(|(port, _)| port)
        .collect();
    let reads = [
        Port::Tickets,
        Port::Blueprints,
        Port::CodeHost,
        Port::Identity,
        Port::Board,
    ];
    assert_eq!(read, reads, "the reading word opens no writes");
}

/// No token is had on the agent's socket: the cycle's mint and the five
/// calls of the credential port end `Forbidden` under every word.
#[test]
fn no_token_is_had_on_the_agents_socket() {
    let host = host(&World::same_item());
    let mut conn = Connection::connect(&host.0, Serve::Agent).expect("the host is up");
    for scope in [
        Some("agent"),
        Some("read"),
        Some("full"),
        Some("cycle"),
        Some("files"),
        None,
    ] {
        for (port, method) in [
            (Port::Mint, "cycle"),
            (Port::Credential, "app"),
            (Port::Credential, "is-group"),
            (Port::Credential, "mint"),
            (Port::Credential, "signed-in"),
            (Port::Credential, "app-made"),
        ] {
            let end = ask(&mut conn, port, method, None, scope);
            assert_eq!(
                end,
                Err(Outcome::Forbidden),
                "{port:?} {method} under {scope:?}"
            );
        }
    }
}

/// The closed list is the agent's socket's alone: on each of the five a
/// method ends `Forbidden` only where the socket does not serve its port.
#[test]
fn the_five_sockets_serve_every_method_of_their_ports() {
    let w = World::same_item();
    let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
    for socket in sockets::NAMES.map(|name| Socket::parse(name).expect("one of the five")) {
        let mut conn = Connection::connect(served.dir(), socket).expect("the host is up");
        let handles = open(&mut conn, None);
        for (port, method) in methods().iter().filter(|(_, m)| m != "open") {
            let end = ask(&mut conn, *port, method, handle_of(&handles, *port), None);
            assert_eq!(
                end != Err(Outcome::Forbidden),
                sockets::serves(socket, *port),
                "{socket:?} {port:?} {method}"
            );
        }
    }
}

/// A caller's site over the agent's socket: the site's own questions are
/// answered, the six writes are made, and a merge, a tag and the cycle's
/// token are refused.
#[test]
fn a_callers_site_works_over_the_agents_socket() {
    let w = World::same_item().change(50, "work", |c| c.title("work"));
    let head = w.head("work").expect("the head of the change");
    let host = host(&w);
    let site = site(&host, &w, Scope::Agent);
    let mark = Mark::State(State::Running);
    assert_eq!(site.mark_name(&mark), host.1.mark_name(&mark));
    assert!(!site.mark_name(&mark).is_empty(), "the mark has a name");
    assert!(
        !site.holds_marker("plain words"),
        "the question is answered"
    );

    let by = Actor::Ours(Scope::Agent);
    let no = ChangeNo::new(50).expect("a number");
    let mut h = site.code_host_writes(&by, C).expect("the handle opens");
    h.mark_change(no, &mark).expect("a mark goes on");
    h.unmark_change(no, &mark).expect("and comes off");
    h.edit_change(no, Some("a new title"), None, &MarkerEdit::default())
        .expect("the title is edited");
    h.comment_change(no, "a note", &[])
        .expect("a comment is made");
    let tag = TagName::new("v2.0.0").expect("a tag's name");
    laws::scopes::an_agent_merges_and_tags_nothing(h.as_mut(), no, &head, &tag)
        .unwrap_or_else(|e| panic!("{}: {}", e.law, e.what));
    h.close_change(no).expect("the change is closed");
    let new = NewChange {
        head: Branch::new("work").expect("a branch"),
        base: Branch::new("main").expect("a branch"),
        title: "the work again".to_string(),
        body: Body::Text("what it does".to_string()),
        draft: false,
        closes: Vec::new(),
    };
    h.open_change(&new).expect("a change is opened");
    assert!(matches!(site.mint_cycle(false), Err(Outcome::Forbidden)));
}

/// A lender whose word is not the agent's opens nothing there.
#[test]
fn a_lenders_wider_word_opens_nothing_on_the_agents_socket() {
    let w = World::same_item();
    let host = host(&w);
    for scope in [Scope::Full, Scope::Cycle, Scope::Session, Scope::Files] {
        let site = site(&host, &w, scope);
        for by in [Actor::Ours(scope), Actor::Ours(Scope::Agent)] {
            let end = site.tickets(&by, C).map(|_| ());
            assert_eq!(end, Err(Outcome::Forbidden), "{scope:?} as {by:?}");
        }
    }
}
