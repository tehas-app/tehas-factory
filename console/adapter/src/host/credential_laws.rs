//! The desk's own laws of the credential port's socket rule
//! (tehas-app/tehas-factory#5179): the gate's socket holds the port for
//! the person's sign-in alone and refuses the other four, and the
//! cycle's socket holds no refusal for any of the five. The runtime is
//! the loaded laws' one, held with nothing installed beside the
//! component, so the only ends a call can reach are the guard's refusal
//! and the held adapter's unsent end: an end other than Forbidden is
//! the desk's own witness that the guard let the call through.

use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tehas_adapter_api::caller::{Connection, End};
use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::site::Lender;
use tehas_adapter_api::sockets::Socket;
use tehas_adapter_api::words::Stamp;
use tehas_adapter_api::{serve, sockets};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{
    At, CredentialHolder, Credentials, Outcome, Passing, Refusal, Scope, Secret, Sent, SignInCode,
    WebLink,
};

use crate::egress::config::tests::{
    answer_bytes, fake, today, upstream_on, Act, Fake, A, HERE, NAME, UNSERVED,
};
use crate::egress::Way;

use super::pinworld_laws::{
    held_over, rig, rig_at, serve_holder, staged, tree_reach, Script, BOT, CODE, ORG,
    REPO as RIG_REPO,
};

use super::live_calls_lock::{self, Reading};
use super::sent_tests::common::{component, temp, Kind, Temp};
use super::table_tests::{comments, corpus_reach, given, load, rest, rest_table, rest_vars, REPO};
use super::{limits, CredentialDesk, Held, Runtime};

/// The five calls, in the order the laws walk them.
const FIVE: [Method; 5] = [
    Method::App,
    Method::IsGroup,
    Method::Mint,
    Method::SignedIn,
    Method::AppMade,
];

/// The calls the gate's socket refuses: all but the sign-in.
const REFUSED: [Method; 4] = [Method::App, Method::IsGroup, Method::Mint, Method::AppMade];

/// The desk of a law, over the held adapter: the component of the
/// asking laws with no routes file beside it, the way out none and no
/// settings row, so the guard is all the desk brings to these ends.
fn held_desk() -> CredentialDesk {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let rt =
        Runtime::open_for(&wasm, "i", &[], Some(REPO), &corpus_reach()).expect("the engine starts");
    CredentialDesk::new(Arc::new(rt), None, false)
}

/// Serve `d`'s credential port over the five sockets of `dir`: each
/// connection answered on a thread of its own, at the desk's renew
/// bound, with no minter and a fake site (this port reaches none): as
/// the adapter host answers its own callers, through the one public
/// answer (tehas-app/tehas-industry#3100). The folder's guard is the
/// caller's, and so is the share of the record's word it hands back:
/// held while the caller connects, no law sets the word a connection
/// reads.
pub(super) fn serve_credentials(dir: &Path, d: &Arc<CredentialDesk>) -> Reading {
    let share = live_calls_lock::reading();
    for (socket, listener) in sockets::bind(dir).expect("the sockets bind").into_bound() {
        let d = d.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let d = d.clone();
                std::thread::spawn(move || {
                    let world = World::same_item();
                    let site = FakeSite::new(&world);
                    serve::answer_credentials(
                        stream,
                        socket,
                        &site,
                        &Desk::new(limits().renew),
                        None,
                        Some(d.as_ref()),
                    );
                });
            }
        });
    }
    share
}

/// One call of the desk, asked with the arguments of no method's own:
/// the guard runs before any argument is read, so the refused calls
/// need none and the answered ones end on what follows the guard.
fn ask(d: &CredentialDesk, socket: Socket, method: Method) -> Result<Item, Outcome> {
    let args = Args {
        scope: None,
        name: None,
        code: None,
        back: None,
    };
    let desk = Desk::new(limits().renew);
    d.credential(socket, method, &args, None, None, &desk)
}

#[test]
fn the_gate_socket_refuses_the_four_credential_calls() {
    let d = held_desk();
    for method in REFUSED {
        assert_eq!(
            ask(&d, Socket::PluginGate, method),
            Err(Outcome::Forbidden),
            "the gate's socket holds the credential port for the sign-in alone, and {} is not it",
            method.word()
        );
    }
}

/// The token the host's supervisor lends its own calls is had on no socket
/// a container's program or a plugin stands behind: the agent's, the MCP
/// server's and the plugin gate's each refuse the mint of its scope, over
/// the wire and before any row is read. The cycle's socket lets the same
/// frame past the guard, so the refusals are the sockets' own.
#[test]
fn the_agent_the_mcp_server_and_the_plugin_gate_are_refused_the_lend() {
    use tehas_adapter_api::sockets::Serve;
    let held = Arc::new(held_desk());
    let (five, agents) = (temp(), temp());
    let _reading = serve_credentials(&five.0, &held);
    let listener = sockets::bind_agent(&agents.0).expect("the agent's socket binds");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let site = FakeSite::new(&World::same_item());
            serve::answer_agent(stream, &site, &Desk::new(limits().renew));
        }
    });
    let mint = Args {
        scope: Some(Scope::CycleMerge),
        name: None,
        code: None,
        back: None,
    };
    let asked = |dir: &Path, socket: Serve| match raw_end(dir, socket, Method::Mint, &mint) {
        End::Outcome(why, _) => why,
        End::Answer(_) => panic!("{socket:?} answered a token"),
    };
    for (dir, socket) in [
        (&agents.0, Serve::Agent),
        (&five.0, Serve::Caller(Socket::Mcp)),
        (&five.0, Serve::Caller(Socket::PluginGate)),
    ] {
        assert_eq!(asked(dir, socket), Outcome::Forbidden, "{socket:?}");
    }
    assert_ne!(
        asked(&five.0, Serve::Caller(Socket::Cycle)),
        Outcome::Forbidden
    );
}

#[test]
fn the_gate_socket_lets_the_sign_in_through() {
    let d = held_desk();
    // With no way out the body can only end the held adapter's unsent
    // end: that end, and not the guard's Forbidden, proves the sign-in
    // was let through the rule's gate.
    assert_eq!(
        ask(&d, Socket::PluginGate, Method::SignedIn),
        Err(Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        }),
        "the sign-in is the host's own answer on the gate's socket"
    );
}

#[test]
fn the_cycle_socket_holds_no_forbidden_for_any_of_the_five() {
    let d = held_desk();
    for method in FIVE {
        let ended = ask(&d, Socket::Cycle, method);
        assert!(
            !matches!(ended, Err(Outcome::Forbidden)),
            "the cycle's socket serves the credential port whole: {} ended {ended:?}",
            method.word()
        );
    }
}

/// The rows of the five calls, read from the vetted entry that stands
/// in the tree beside the crate: no row of the five is written by hand
/// here any more, so the installation row reads the figure of the
/// grant and the permissions, the token row takes its project out of
/// the list of repositories the answer gives, and the entry alone says
/// what each row reads, as the releases carry it
/// (tehas-app/tehas-factory#5533). With `group` false the row of the
/// group question goes missing: the entry then answers four of the
/// five and none the fifth.
fn five_rows(group: bool) -> Vec<tehas_ports::Exact> {
    let mut wanted: Vec<(&str, &str)> = vec![
        ("GET", "/app"),
        ("GET", "/repos/{owner}/{name}/installation"),
        ("POST", "/app/installations/{grant}/access_tokens"),
        ("GET", "/user"),
        ("POST", "/app-manifests/{code}/conversions"),
    ];
    if group {
        wanted.push(("GET", "/users/{group}"));
    }
    let rows: Vec<tehas_ports::Exact> = tree_reach()
        .exact
        .into_iter()
        .filter(|r| {
            // The person's own read of `GET /user` stands in the entry
            // too and is no row of the credential calls.
            r.methods.iter().all(|m| m.starts_with("credentials."))
                && wanted
                    .iter()
                    .any(|(verb, path)| *verb == r.method.as_str() && *path == r.path)
        })
        .collect();
    assert_eq!(
        rows.len(),
        wanted.len(),
        "every row of the five stands in the vetted entry: {rows:?}",
    );
    rows
}

/// The reach the plan's laws hold: the laws' provider and the rows of
/// the five, whole or with the group question's row gone.
fn five_reach(group: bool) -> tehas_ports::Reach {
    let mut reach = corpus_reach();
    reach.exact.extend(five_rows(group));
    reach
}

/// The five calls go under the rows of the vetted entry alone, over the
/// rig: no route of the release's table names them, the plan is the
/// entry's rows, and each call runs to the component and ends at its
/// answer — the App's facts, the group bool, the mint's token, the
/// person behind the exchange, the made App's figure. An unread end
/// fails these laws: the export the call reaches must be found, read and
/// answered, never asked of nothing (tehas-app/tehas-factory#5533).
///
/// Each of the five has a rig and a line of its own because the desk
/// lends a credential once along a line, not once along a call: the
/// assertion behind an App-credential row is carried out of the line on
/// the first such row and no second row of the same line can be proved
/// by it (the assertion of the host's `lend`), so five calls walking one
/// rig would leave four of them asking of nothing.
///
/// The App call over the rig: the component answers its facts.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_app_call_ends_at_its_facts_over_the_rig() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(Method::App, None, None, None, None)
        .expect("the App ends at its facts, not unread");
    cred::of_app(&got).expect("the App's end is facts");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The group question over the rig: the component answers its bool.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_group_call_ends_at_its_bool_over_the_rig() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(Method::IsGroup, None, Some(ORG.to_string()), None, None)
        .expect("the group question ends at the component's bool, not unread");
    assert_eq!(got, Item::Bool(true), "the organisation answers true");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The mint over the rig: the component answers the minted token.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_mint_call_ends_at_its_token_over_the_rig() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(Method::Mint, Some(Scope::Files), None, None, None)
        .expect("the mint ends at its token, not unread");
    cred::of_mint(&got).expect("the mint's end is the minted token");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The sign-in over the rig: the component answers the person behind
/// the exchange.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_sign_in_call_ends_at_its_person_over_the_rig() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(
            Method::SignedIn,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            Some("https://tehas.app/back".to_string()),
        )
        .expect("the sign-in ends at the person, not unread");
    cred::of_signed_in(&got).expect("the sign-in's end is the person");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The made App over the rig: the component answers its figure.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_made_app_call_ends_at_its_figure_over_the_rig() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(
            Method::AppMade,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            None,
        )
        .expect("the made App ends at its figure, not unread");
    cred::of_app_made(&got).expect("the made App's end is the made record");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The installation row of the shipped entry takes the repository of the
/// instance by its own bytes: a name with a dot, `my.app`, and an owner that
/// begins with a digit. The host refuses a row that types a word otherwise
/// than its route, so the row and the route run as the release has them
/// (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_installation_row_names_a_repository_whose_name_holds_a_dot() {
    let dir = staged();
    let repo = "8am/my.app";
    let rig = rig_at(&dir, Script::whole_at(repo), tree_reach(), repo);
    let got = rig
        .call(Method::Mint, Some(Scope::Files), None, None, None)
        .expect("the instance's owner and name fill the row's places by their own bytes");
    let minted = cred::of_mint(&got).expect("the mint's end is the minted token");
    assert_eq!(
        minted.project.as_str(),
        repo,
        "the project proved out of the answer is the instance's own, dot and all"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// An entry that lacks the row of one call, walked over the rig of the
/// pinned release: this is not a refusal of that one call. The table
/// the release carries holds the route of the group question beside the
/// missing row, the host pairs the table with the entry at its opening,
/// and the whole adapter is held before any call at all. The copy that
/// lets the route leave with the row cannot walk the rig: the vetted
/// entry pins the table by its sha256 and a written table is refused
/// before the component starts. Where the table names no route either,
/// the plan of the entry keeps the per-call rule: a call no row of the
/// entry names is refused at the entry and sends nothing, held by the
/// plan law beside this one (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_entry_that_lacks_the_row_of_one_call_holds_the_adapter() {
    let dir = staged();
    let mut reach = tree_reach();
    reach.exact.retain(|r| r.path != "/users/{group}");
    let why = held_over(&dir, reach, RIG_REPO)
        .expect("with the row of the group question gone the host is held");
    assert!(
        why.contains("route"),
        "the hold names the pairing of the route and its missing row: {why}"
    );
}

/// A component that asks by a credentials word begins no route, whatever
/// its own table names: the methods of the table stay closed over the
/// five, so the request its entry then makes is refused as one off any
/// route and nothing reaches the wire (tehas-app/tehas-factory#5533).
#[test]
fn a_component_that_asks_by_a_credentials_word_begins_no_route() {
    use super::loaded_tests::{data, Seen};
    use super::now_secs;
    use tehas_adapter_api::bindings::tehas::adapter::http as wh;
    let seen = Seen::default();
    let routes = [
        rest("things.read", "GET", comments(), &[]),
        rest("things.write", "POST", comments(), &[]),
    ];
    let methods = |name: &str, writes: u32, ops: &[&str]| {
        let ops: Vec<String> = ops.iter().map(|o| format!("\"{o}\"")).collect();
        format!(
            "\"{name}\": {{\"credential\": \"none\", \"writes\": {writes}, \"operations\": [{}]}}",
            ops.join(", ")
        )
    };
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        [
            methods("credentials.mint", 0, &["things.read"]),
            methods("ticket-writes.things_write", 1, &["things.write"]),
        ]
        .join(", ")
    );
    let t = load(&table, None, &five_reach(true), Some(REPO))
        .expect("the table of the credential word loads");
    let mut d = data(Some(t), &seen);
    let no = given(&[]);
    d.enter(
        Some((
            "credentials.mint",
            &no as &dyn Fn(&str) -> Option<Vec<String>>,
        )),
        At::new(now_secs() + 30),
    );
    let got = wh::Host::request(
        &mut d,
        wh::Outbound {
            origin: "api".to_string(),
            method: "GET".to_string(),
            path: "/repos/acme/widgets/issues/7/comments".to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        },
    );
    assert_eq!(
        got,
        Err(wh::Error::Refused(wh::Rule::Route)),
        "a credentials word begins no route of the table"
    );
    assert!(
        seen.all().is_empty(),
        "a credentials word sends nothing to the wire"
    );
}

/// The headers of an answer that says a limit is used up until `reset`,
/// or that `left` questions are still to be asked.
fn limit_headers(left: &str, reset: i64) -> Vec<(String, String)> {
    vec![
        ("X-RateLimit-Remaining".to_string(), left.to_string()),
        ("X-RateLimit-Reset".to_string(), reset.to_string()),
    ]
}

/// The laws' provider and rows, reading the headers the shipped entry
/// reads.
fn limited_reach() -> tehas_ports::Reach {
    let mut reach = five_reach(true);
    reach.headers = tree_reach().headers;
    reach
}

/// A mint by a component that asks the installation row, whatever comes
/// back, and says a limit is used up until the second 7. The wire answers
/// `status` under `headers`.
fn mint_told_spent(status: u16, headers: Vec<(String, String)>) -> Result<Item, Outcome> {
    use super::sent_tests::common::SPENT_UNTIL;
    use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
    struct One(u16, Vec<(String, String)>, Arc<AtomicU32>);
    impl Wire for One {
        fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
            self.2.fetch_add(1, Ordering::SeqCst);
            Ok(Incoming {
                status: self.0,
                headers: self.1.clone(),
                body: br#"{"message":"made up"}"#.to_vec(),
                peer: None,
            })
        }
        fn upstream(&self) -> bool {
            false
        }
    }
    assert_eq!(SPENT_UNTIL, 7);
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    let rows = five_rows(true);
    let row = rows
        .iter()
        .find(|r| r.method == "GET" && r.methods.iter().any(|m| m == "credentials.mint"))
        .expect("the mint's first row");
    fs::write(&wasm, component(Kind::Spent(row.path.clone()))).expect("the component is written");
    let mut rt = Runtime::open_plain(&wasm, "i", &[], Some(REPO)).expect("the engine starts");
    let table = rest_table(&[rest("things.read", "GET", comments(), &[])]);
    rt.table = Some(Arc::new(
        load(&table, None, &limited_reach(), Some(REPO)).expect("the table loads"),
    ));
    let sent = Arc::new(AtomicU32::new(0));
    let count = sent.clone();
    let d = CredentialDesk::new_with_wire(Arc::new(rt), false, move || {
        Box::new(One(status, headers.clone(), count.clone()))
    });
    let desk = Desk::new(limits().renew);
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().expect("the line is paired");
    desk.attach(ours);
    desk.open(1, None, None, None, Stamp::default(), None);
    let caller = std::thread::spawn(|| serve_holder(theirs, "law-assertion", "id", "secret"));
    let args = Args {
        scope: Some(Scope::Files),
        name: None,
        code: None,
        back: None,
    };
    let end = d.credential(Socket::Cycle, Method::Mint, &args, None, None, &desk);
    assert_eq!(
        sent.load(Ordering::SeqCst),
        1,
        "the row was asked: {}",
        d.witness()
    );
    drop(d);
    drop(desk);
    let _ = caller.join();
    end
}

/// A used-up limit reaches the caller of a mint as one, with the time the
/// site gave: the component says the limit, the host reads it in the answer
/// too, and the time is the answer's, not the component's.
#[test]
fn a_mint_that_meets_a_used_up_limit_ends_with_the_time_the_site_gave() {
    let reset = super::now_secs() + 900;
    for status in [403, 429] {
        let end = mint_told_spent(status, limit_headers("0", reset));
        let Err(Outcome::Spent { until, .. }) = end else {
            panic!("{status} ends as the limit it is: {end:?}");
        };
        assert_eq!(until, At::new(reset), "{status}");
    }
}

/// The time a site gives is held to an hour, and one that is past to a
/// minute, at the end of the call itself.
#[test]
fn a_mint_that_meets_a_limit_with_a_wild_time_ends_with_a_near_one() {
    for (reset, after) in [(i64::MAX, 3_600), (-1, 60)] {
        let from = super::now_secs();
        let end = mint_told_spent(403, limit_headers("0", reset));
        let to = super::now_secs();
        let Err(Outcome::Spent { until, .. }) = end else {
            panic!("{reset} ends as the limit it is: {end:?}");
        };
        assert!(
            (from + after..=to + after).contains(&until.secs()),
            "{reset}: {until:?} between {from} and {to}"
        );
    }
}

/// A component that says "limit" of an answer that is none gains nothing by
/// it: the call ends as the disagreement it is, on a success, on a refused
/// credential, on a plain denial with questions left, and on a denial that
/// says nothing of a limit or of its time.
#[test]
fn a_component_that_makes_up_a_limit_gains_nothing_by_it() {
    let used_up = || limit_headers("0", 1_797_786_000);
    for (status, headers) in [
        (200, used_up()),
        (401, used_up()),
        (404, used_up()),
        (500, used_up()),
        (403, limit_headers("41", 1_797_786_000)),
        (403, Vec::new()),
        (429, Vec::new()),
        (429, limit_headers("0", 0)[..1].to_vec()),
    ] {
        assert_eq!(
            mint_told_spent(status, headers.clone()),
            Err(Outcome::Unread(tehas_ports::Unread::Inconsistent)),
            "{status} {headers:?}"
        );
    }
}

/// The host's reading of a limit is of the last answer alone: a limit that
/// an earlier request met is gone with the next request, answered or
/// refused.
#[test]
fn a_limit_is_read_of_the_last_answer_alone() {
    use super::{limit_end, wh};
    let answer = |status, headers: &[(&str, &str)]| wh::Answer {
        status,
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        body: Vec::new(),
    };
    let left = ("x-ratelimit-remaining", "0");
    let reset = ("x-ratelimit-reset", "900");
    for (status, headers, want) in [
        (403, vec![left, reset], Some(900)),
        (429, vec![left, reset], Some(900)),
        (403, vec![("Retry-After", " 30 ")], Some(130)),
        (
            403,
            vec![("x-ratelimit-remaining", "9"), reset, ("retry-after", "30")],
            Some(130),
        ),
        (403, vec![("retry-after", "soon")], None),
        (403, vec![reset], None),
        (200, vec![left, reset], None),
        (401, vec![left, reset], None),
    ] {
        assert_eq!(
            limit_end(&answer(status, &headers), 100),
            want.map(At::new),
            "{status} {headers:?}"
        );
    }
    // Asked of the host itself, over a wire that answers 200: a limit of the
    // request before is gone with an answer, with a request the gate refuses,
    // and with one that comes too late to be asked at all, a file's too.
    let table = rest_table(&[rest("things.read", "GET", comments(), &[])]);
    let things = comments();
    let asked = |path: &str| wh::Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: path.to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    };
    for (path, late, sent) in [(things, false, 1), ("/x", false, 0), (things, true, 0)] {
        let seen = super::loaded_tests::Seen::default();
        let table = load(&table, None, &five_reach(true), Some(REPO)).expect("the table loads");
        let mut d = super::loaded_tests::data(Some(table), &seen);
        let args = given(&[]);
        d.enter(
            Some(("tickets.things_read", &args)),
            At::new(super::now_secs() + 30),
        );
        d.late = late;
        d.limit = Some(At::new(900));
        let got = wh::Host::request(&mut d, asked(path));
        assert_eq!(got.is_ok(), sent == 1, "{path} late {late}: {got:?}");
        assert_eq!(seen.all().len(), sent, "{path} late {late}");
        assert_eq!(d.limit, None, "{path} late {late}");
        d.limit = Some(At::new(900));
        let file = super::shim::Sinks::request_sink(&mut d, asked(path), 1, &mut Vec::new());
        assert!(file.is_err(), "no row of a file: {file:?}");
        assert_eq!(d.limit, None, "a file, {path} late {late}");
    }
}

/// The host's own wall of the five, held through the host and not the
/// gate alone: on a stranger's handle and on a pass that carries a
/// person's credential, an entry that names a credentials word begins no
/// route and sends nothing, whatever the component's own table names.
/// The stranger's mark rides the entry beside the stranger arm of
/// `Data::enter`; the person's token is lent to no credential call, for
/// the host's credential desk lends none. The plugin's arm is the gate's
/// socket, held by the laws at the head of this file: it refuses the
/// four and answers the sign-in as the host's own (tehas-app/
/// tehas-factory#5533).
#[test]
fn a_stranger_and_a_person_enter_no_credential_call() {
    use super::loaded_tests::{data, Seen};
    use super::now_secs;
    use tehas_adapter_api::bindings::tehas::adapter::http as wh;
    use tehas_adapter_api::blobs::Given;
    let routes = [
        rest("things.read", "GET", comments(), &[]),
        rest("things.write", "POST", comments(), &[]),
    ];
    let methods = |name: &str, writes: u32, ops: &[&str]| {
        let ops: Vec<String> = ops.iter().map(|o| format!("\"{o}\"")).collect();
        format!(
            "\"{name}\": {{\"credential\": \"none\", \"writes\": {writes}, \"operations\": [{}]}}",
            ops.join(", ")
        )
    };
    let table = format!(
        "{{\"mapping\": 1, \"origins\": [{{\"id\": \"api\", \"host\": \"api.example.com\", \"credential\": \"none\"}}], \"routes\": [{}], \"methods\": {{{}}}}}",
        routes.join(", "),
        [
            methods("credentials.mint", 0, &["things.read"]),
            methods("ticket-writes.things_write", 1, &["things.write"]),
        ]
        .join(", ")
    );
    let t = load(&table, None, &five_reach(true), Some(REPO))
        .expect("the table of the credential word loads");
    let no = given(&[]);
    let ask = || wh::Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: "/repos/acme/widgets/issues/7/comments".to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    };
    // The stranger's handle, the mark beside the stranger arm.
    let seen = Seen::default();
    let mut d = data(Some(t.clone()), &seen);
    d.stranger(true);
    d.enter(
        Some((
            "credentials.mint",
            &no as &dyn Fn(&str) -> Option<Vec<String>>,
        )),
        At::new(now_secs() + 30),
    );
    assert_eq!(
        wh::Host::request(&mut d, ask()),
        Err(wh::Error::Refused(wh::Rule::Route)),
        "a stranger begins no route of a credentials word"
    );
    // The pass that carries a person's credential: the token is lent to
    // a person's call alone, and a credentials word is no call's own.
    let seen2 = Seen::default();
    let mut p = data(Some(t), &seen2);
    p.test_person = Some(tehas_ports::Token::new(
        tehas_ports::Secret::new("law-person-token"),
        At::new(now_secs() + 3600),
    ));
    p.enter(
        Some((
            "credentials.mint",
            &no as &dyn Fn(&str) -> Option<Vec<String>>,
        )),
        At::new(now_secs() + 30),
    );
    assert_eq!(
        wh::Host::request(&mut p, ask()),
        Err(wh::Error::Refused(wh::Rule::Route)),
        "a person's pass begins no route of a credentials word"
    );
    assert!(
        seen.all().is_empty() && seen2.all().is_empty(),
        "neither the stranger nor the person sends anything to the wire"
    );
}

/// A template a component speaks keeps the narrow names of today: the
/// shared rules are not widened for the rows of the credential ports,
/// whose names the entry's own grammar may spell with a hyphen. A route
/// of the component's own table whose path names a hyphenated part is
/// no path template, and the table that names one is refused at the
/// load; the very same row with a name of the narrow rules loads whole
/// (tehas-app/tehas-factory#5533).
#[test]
fn a_component_template_with_a_hyphen_in_a_part_is_refused() {
    let row = |name: &str| {
        rest_vars(
            "things.read",
            "GET",
            &format!("/repos/{{owner}}/{{repo}}/issues/{{{name}}}/comments"),
            &[],
            &[(name, "number", "adapter")],
        )
    };
    let table = |name: &str| rest_table(&[row(name)]);
    let why = load(&table("issue-id"), None, &corpus_reach(), Some(REPO))
        .expect_err("a hyphen is no name of the narrow reader of a spoken template");
    assert!(
        why.contains("issue-id"),
        "the refusal names the row that breaks the template rules: {why}"
    );
    load(&table("issue_id"), None, &corpus_reach(), Some(REPO))
        .expect("the same row with a name of the narrow rules loads");
}

/// The shipped entry speaks no argument word the fill does not know:
/// the argument arm of the fill holds a closed list, code, back, group
/// and the bigid id, and a row of the shipped entry that spoke another
/// word would sit unfilled on the published entry forever, refused only
/// when a call walked it. The law reads the shipped file whole and holds
/// every argument word of its rows to that list, so the next word
/// shows itself at the load of this test, and it holds that the group
/// word stands there, for the group question reads the name through
/// it (tehas-app/tehas-factory#5533).
#[test]
fn the_shipped_entry_speaks_only_words_the_fill_knows() {
    let text = std::fs::read_to_string("../../api/plugins-default")
        .expect("the shipped entry stands beside the laws");
    let root: serde_json::Value = serde_json::from_str(&text).expect("the shipped entry reads");
    let known = ["code", "back", "group", "id"];
    let mut spoken: Vec<String> = Vec::new();
    for entry in root["entries"]
        .as_array()
        .expect("the list of entries of the shipped file")
    {
        for row in entry["entry"]["reach"]["exact"]
            .as_array()
            .expect("every entry carries its rows")
        {
            if let Some(vars) = row["vars"].as_object() {
                for (word, var) in vars {
                    if var["source"].as_str() == Some("argument") {
                        assert!(
                            known.contains(&word.as_str()),
                            "the shipped entry speaks the argument word {word}, which the fill does not know"
                        );
                        spoken.push(word.clone());
                    }
                }
            }
        }
    }
    assert!(
        spoken.iter().any(|w| w == "group"),
        "the group question of the shipped entry speaks the word the fill reads the name of: {spoken:?}"
    );
}

/// The upstream rig of the App laws, built as `held_desk` builds its
/// desk: the laws of the upstream row enter no component and need no
/// staged release. The fake answers each connection with the next of
/// `acts`, the desk goes out through it, and the call's stamp carries
/// the request id and its addresses (tehas-app/tehas-industry#3100).
struct UpstreamRig {
    d: Arc<CredentialDesk>,
    desk: Desk,
    fake: Fake,
    lines: Arc<Mutex<Vec<String>>>,
    _dir: Temp,
}

fn upstream_rig(acts: Vec<Act>, repo: &str, settings_row: bool) -> UpstreamRig {
    upstream_rig_asks(acts, repo, settings_row, vec![IpAddr::V4(HERE)])
}

/// The same rig whose stamp resolved `addresses`: with none the desk's
/// own asks end unsent, the way a call with no address must
/// (tehas-app/tehas-factory#5589).
fn upstream_rig_asks(
    acts: Vec<Act>,
    repo: &str,
    settings_row: bool,
    addresses: Vec<IpAddr>,
) -> UpstreamRig {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let fake = fake(A, acts);
    let up = upstream_on(fake.port, &["upstream-a"], "client-long", today);
    let rt =
        Runtime::open_for(&wasm, "i", &[], Some(repo), &corpus_reach()).expect("the engine starts");
    let desk = Desk::new(limits().renew);
    let stamp = Stamp {
        request: Some([9; 16]),
        port: None,
        scope: None,
        resolved: vec![(NAME.to_string(), addresses)],
    };
    desk.open(1, None, None, None, stamp, None);
    let lines = Arc::new(Mutex::new(Vec::new()));
    let kept = lines.clone();
    let d = Arc::new(
        CredentialDesk::new(Arc::new(rt), Some(Way::Upstream(up)), settings_row)
            .logged(move |line| kept.lock().expect("one lock").push(line)),
    );
    UpstreamRig {
        d,
        desk,
        fake,
        lines,
        _dir: dir,
    }
}

/// A rig whose upstream answers the App of its own repository, twice:
/// once for the host's own name and once for its shape in another case.
fn ok_rig(settings_row: bool) -> UpstreamRig {
    let body = tehas_ports::APP_ANSWER.replace("acme/web", RIG_REPO);
    let act = Act::Answer(answer_bytes(200, &[], body.as_bytes()));
    upstream_rig(vec![act.clone(), act], RIG_REPO, settings_row)
}

/// The mint answer of the upstream laws: the contract's four keys, the
/// read scope the desk asks of the gateway, the rig's own project and
/// an id of its own. The token is a made-up string of the law: its
/// bytes stand in no log, witness or message.
const MINTED: &str = "law-fixture-mint-token-never-real";
const MINTED_UNTIL: &str = "2999-12-31T23:59:59Z";
const MINTED_SECS: i64 = 32_503_679_999;
const MINTED_ID: &str = "987654321";

fn mint_body() -> String {
    format!(
        "{{\"token\": \"{MINTED}\", \"expires_at\": \"{MINTED_UNTIL}\", \"scope\": \"read\", \
         \"project\": {{\"id\": \"{MINTED_ID}\", \"name\": \"{RIG_REPO}\"}}}}"
    )
}

/// One App call of an upstream law, with `ask` as the `for` of a
/// settings row's host.
fn app_call(up: &UpstreamRig, ask: Option<&str>) -> Result<Item, Outcome> {
    let args = Args {
        scope: None,
        name: None,
        code: None,
        back: None,
    };
    up.d.credential(Socket::Cycle, Method::App, &args, ask, None, &up.desk)
}

/// One mint call of an upstream law, with the scope the caller asks and
/// `ask` as the `for` of a settings row's host.
fn mint_call(
    up: &UpstreamRig,
    scope: Option<Scope>,
    ask_for: Option<&str>,
) -> Result<Item, Outcome> {
    let args = Args {
        scope,
        name: None,
        code: None,
        back: None,
    };
    up.d.credential(Socket::Cycle, Method::Mint, &args, ask_for, None, &up.desk)
}

/// On an upstream row the App's facts come from the host's own
/// question over the wire, read through the ports' form: the end
/// carries them, the component is entered for nothing of it, and the
/// question carries the call's id and no credential, no idempotency
/// key and no port method (tehas-app/tehas-industry#3100).
#[test]
fn the_upstream_row_asks_its_own_question_over_the_wire() {
    let up = ok_rig(true);
    let got = app_call(&up, None).expect("the upstream App ends at its facts");
    let back = cred::of_app(&got).expect("the caller reads the facts back");
    assert_eq!(back.account.login.as_str(), "tehas-factory[bot]");
    assert!(back.here, "the sample says installed");
    assert_eq!(up.fake.accepts(), 1, "one question, one crossing");
    let saw = String::from_utf8_lossy(&up.fake.plain()).to_lowercase();
    assert!(
        saw.starts_with("get /v2/app http/1.1"),
        "the host's own GET of the contract's route: {saw}"
    );
    assert!(
        saw.contains("tehas-request-id: 09090909090909090909090909090909"),
        "the call's own id rides: {saw}"
    );
    // No credential rides with the host's own question.
    assert!(!saw.contains("authorization"), "no key: {saw}");
    assert!(!saw.contains("idempotency-key"), "no idempotency: {saw}");
    assert!(!saw.contains("tehas-port-method"), "no port method: {saw}");
    assert!(!saw.contains("cookie"), "no cookie: {saw}");
    // The host's own name is compared in any letter case, as the
    // answer's is: a `for` of another case is the host's own repository
    // and asks its question as any other would.
    let back = app_call(&up, Some("TEHAS-APP/TEHAS-FACTORY"))
        .expect("a `for` in another case asks, and answers");
    cred::of_app(&back).expect("the caller reads the facts back");
    assert_eq!(up.fake.accepts(), 2, "one question for each spelling");
    // The gateway answers of its own repository alone: a `for` naming
    // another is refused before anything is asked, or the gateway's
    // own answer would read as the other one's.
    assert_eq!(
        app_call(&up, Some("someone/else")),
        Err(Outcome::Refused(Refusal::Unsupported)),
        "a `for` that is not the host's own repository is refused by name"
    );
    assert_eq!(up.fake.accepts(), 2, "the refused ask never dialed");
    let line = "app: refused here, the upstream was not asked: the call names another project";
    assert_eq!(told(&up), [line], "the host says what it kept to itself");
}

/// The 503 of not-served from a gateway of the release before is the
/// industry to upgrade: refused by name, the desk records its cause,
/// and it is never the word for a site that is down
/// (tehas-app/tehas-industry#3100).
#[test]
fn the_older_gateway_is_refused_by_name_and_records_its_cause() {
    let up = upstream_rig(
        vec![Act::Answer(answer_bytes(
            UNSERVED,
            &[("tehas-upstream-error", "not-served")],
            b"",
        ))],
        RIG_REPO,
        false,
    );
    let got = app_call(&up, None);
    assert_eq!(
        got,
        Err(Outcome::Refused(Refusal::Unsupported)),
        "the not-yet word refuses the industry by name"
    );
    assert_eq!(
        up.lines.lock().expect("one lock").clone(),
        vec!["app: upstream does not serve it".to_string()],
        "the desk records the cause in its own words"
    );
}

/// The desk asks the gateway for the read scope and the session's, and
/// for the files one on the settings row's host alone: every further
/// scope and none at all are refused before a socket opens, on either
/// row, and files is where the row is not the settings row's. No token
/// of one scope goes under the name of another
/// (tehas-app/tehas-factory#5589, tehas-app/tehas-factory#5638).
#[test]
fn the_upstream_mint_refuses_every_scope_the_row_may_not_ask() {
    for settings_row in [false, true] {
        let up = upstream_rig(vec![], RIG_REPO, settings_row);
        for scope in [
            (!settings_row).then_some(Scope::Files),
            Some(Scope::Full),
            Some(Scope::Cycle),
            Some(Scope::CycleMerge),
            Some(Scope::Agent),
            Some(Scope::Unknown),
            None,
        ] {
            assert_eq!(
                mint_call(&up, scope, None),
                Err(Outcome::Refused(Refusal::Unsupported)),
                "{scope:?} is not asked, settings row: {settings_row}"
            );
        }
        assert_eq!(up.fake.accepts(), 0, "refused before a socket opened");
        // One line a call, and none names the scope the call asked.
        let line =
            "mint: refused here, the upstream was not asked: this host asks no token of that scope";
        let told = told(&up);
        assert_eq!(told.len(), 7, "{told:?}");
        assert!(told.iter().all(|l| l == line), "{told:?}");
    }
}

/// The settings row's host mints the files reads for its own repository,
/// named by a `for` or not: the gateway is asked the files word, and the
/// end carries the scope and the project the answer named. An answer of
/// another scope or of another repository mints nothing.
#[test]
fn the_settings_row_mints_the_files_reads_of_its_own_repository() {
    let files = mint_body().replace("\"read\"", "\"files\"");
    let act = |body: &str| Act::Answer(answer_bytes(200, &[], body.as_bytes()));
    let up = upstream_rig(vec![act(&files), act(&files)], RIG_REPO, true);
    for own in [None, Some(RIG_REPO)] {
        let got = mint_call(&up, Some(Scope::Files), own).expect("the files reads are minted");
        let minted = cred::of_mint(&got).expect("the caller reads the mint back");
        assert_eq!(minted.scope, Scope::Files);
        assert_eq!(minted.project.as_str(), RIG_REPO);
        assert_eq!(minted.token.secret.expose(), MINTED);
    }
    let saw = String::from_utf8_lossy(&up.fake.plain()).into_owned();
    assert_eq!(
        saw.matches("POST /v2/mint/files HTTP/1.1\r\n").count(),
        2,
        "{saw}"
    );
    for (what, body) in [
        ("another scope", mint_body()),
        (
            "another repository",
            files.replace(RIG_REPO, "someone/else"),
        ),
    ] {
        let up = upstream_rig(vec![act(&body)], RIG_REPO, true);
        assert_eq!(
            mint_call(&up, Some(Scope::Files), None),
            Err(lost(Sent::Maybe)),
            "an answer of {what} mints nothing"
        );
        assert_eq!(told(&up), ["mint: mint failed"]);
    }
}

/// The factory's cycle and session tokens are asked of the desk on an
/// upstream row: the session scope asks the gateway the session word,
/// the cycle's writable table, and the end names the project the answer
/// named with its id, as the read scope's does. A session mint takes no
/// `for` at all: one that names a project is refused as invalid before
/// anything is dialed (tehas-app/tehas-factory#5638).
#[test]
fn the_upstream_row_mints_the_session_scope_with_its_project_and_id() {
    let session = mint_body().replace("\"read\"", "\"session\"");
    let act = Act::Answer(answer_bytes(200, &[], session.as_bytes()));
    for settings_row in [false, true] {
        let up = upstream_rig(vec![act.clone()], RIG_REPO, settings_row);
        let got = mint_call(&up, Some(Scope::Session), None).expect("the session is minted");
        let minted = cred::of_mint(&got).expect("the caller reads the mint back");
        assert_eq!(minted.scope, Scope::Session);
        assert_eq!(minted.project.as_str(), RIG_REPO);
        assert_eq!(minted.id.as_str(), MINTED_ID);
        assert_eq!(minted.token.secret.expose(), MINTED);
        let saw = String::from_utf8_lossy(&up.fake.plain()).into_owned();
        assert_eq!(
            saw.matches("POST /v2/mint/session HTTP/1.1\r\n").count(),
            1,
            "{saw}"
        );
        let up = upstream_rig(vec![], RIG_REPO, settings_row);
        assert_eq!(
            mint_call(&up, Some(Scope::Session), Some(RIG_REPO)),
            Err(Outcome::Refused(Refusal::Invalid)),
        );
        assert_eq!(up.fake.accepts(), 0, "the refused ask never dialed");
    }
}

/// A `for` naming another project is refused before the mint asks
/// anything of anywhere: the gateway answers of its own repository
/// alone, and its answer would read as the other project's
/// (tehas-app/tehas-factory#5589).
#[test]
fn the_upstream_mint_refuses_another_project_without_dialing() {
    let up = upstream_rig(vec![], RIG_REPO, true);
    assert_eq!(
        mint_call(&up, Some(Scope::Files), Some("someone/else")),
        Err(Outcome::Refused(Refusal::Unsupported)),
        "a `for` that is not the host's own repository is refused by name"
    );
    assert_eq!(up.fake.accepts(), 0, "the refused ask never dialed");
    let line = "mint: refused here, the upstream was not asked: the call names another project";
    assert_eq!(told(&up), [line], "and the line names no project");
}

/// The 503 of not-served from a gateway of the release before this road
/// comes to the caller as the refusal it is, the very way the App's
/// road speaks it, with its cause kept and named: never the word for a
/// site that is down (tehas-app/tehas-factory#5589).
#[test]
fn the_older_gateway_refuses_the_mint_by_name_and_records_its_cause() {
    let up = upstream_rig(
        vec![Act::Answer(answer_bytes(
            UNSERVED,
            &[("tehas-upstream-error", "not-served")],
            b"",
        ))],
        RIG_REPO,
        false,
    );
    assert_eq!(
        mint_call(&up, Some(Scope::Read), None),
        Err(Outcome::Refused(Refusal::Unsupported)),
        "the not-yet word refuses the industry by name, as for the App"
    );
    assert_eq!(
        up.lines.lock().expect("one lock").clone(),
        vec!["mint: upstream does not serve it".to_string()],
        "the desk records the cause in its own words"
    );
}

/// The spent refusal comes with the time it kept, and the signed-out
/// refusal is its own kind: each reaches the caller as what it is, as
/// for the App, and neither is dressed as a failure of the way out
/// (tehas-app/tehas-factory#5589).
#[test]
fn the_spent_and_signed_out_mint_refusals_come_as_their_own_kinds() {
    let up = upstream_rig(
        vec![Act::Answer(answer_bytes(
            429,
            &[("tehas-upstream-error", "spent")],
            format!(r#"{{"until":"{MINTED_UNTIL}"}}"#).as_bytes(),
        ))],
        RIG_REPO,
        false,
    );
    assert_eq!(
        mint_call(&up, Some(Scope::Read), None),
        Err(Outcome::Spent {
            pool: tehas_ports::Pool::Calls,
            until: At::new(MINTED_SECS),
        }),
        "the spent answer comes spent, with the time it kept"
    );
    let up = upstream_rig(
        vec![Act::Answer(answer_bytes(
            401,
            &[("tehas-upstream-error", "signin")],
            b"",
        ))],
        RIG_REPO,
        false,
    );
    assert_eq!(
        mint_call(&up, Some(Scope::Read), None),
        Err(Outcome::SignedOut),
        "the signed-out answer comes signed out, not unreachable"
    );
}

/// A mint whose stamp resolved no address ends unsent: the mint asks
/// nothing of nothing, and no socket opens
/// (tehas-app/tehas-factory#5589).
#[test]
fn the_upstream_mint_with_no_address_ends_unsent() {
    let up = upstream_rig_asks(vec![], RIG_REPO, false, Vec::new());
    let got = mint_call(&up, Some(Scope::Read), None);
    assert!(
        matches!(
            got,
            Err(Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            })
        ),
        "no address, no dial, and the end says it was not sent: {got:?}"
    );
    assert_eq!(up.fake.accepts(), 0, "nothing was sent");
}

/// The client's lender: the address resolved for the laws' upstream's
/// name, and no token: the host's own question on this row carries none.
struct RigLender;

impl Lender for RigLender {
    fn lend(&self) -> Option<tehas_ports::Token> {
        None
    }
    fn scope(&self) -> Option<Scope> {
        Some(Scope::Files)
    }
    fn resolved(&self, _within: Option<Duration>) -> Vec<(String, Vec<IpAddr>)> {
        vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])]
    }
}

/// The arguments of an App call of a raw law: none of its own, and the
/// stamp as the typed client sends it.
fn app_frame() -> Vec<(String, Item)> {
    let args = Args {
        scope: None,
        name: None,
        code: None,
        back: None,
    };
    let mut entries = vec![("args".to_string(), args.item())];
    entries.extend(tehas_adapter_api::site::stamp_args(vec![(
        NAME.to_string(),
        vec![IpAddr::V4(HERE)],
    )]));
    entries
}

/// The cause of not-served rides the refused end too: the outcome
/// alone gives a caller a bare `unsupported`, the same reading a wrong
/// `for` gives. A refusal that recorded no cause stays bare, and a
/// reader that does not know the cause passes over it
/// (tehas-app/tehas-industry#3100).
#[test]
fn the_not_served_cause_rides_the_refused_end() {
    // The settings row's host, so the bare refusal below is the unknown
    // repository's, not a `for` the host may not take at all.
    let up = upstream_rig(
        vec![Act::Answer(answer_bytes(
            UNSERVED,
            &[("tehas-upstream-error", "not-served")],
            b"",
        ))],
        RIG_REPO,
        true,
    );
    let socks = temp();
    let _share = serve_credentials(&socks, &up.d);
    let mut conn = Connection::connect(&socks, Socket::Cycle).expect("the host answers");
    let end = conn
        .call_credential("app", app_frame(), None, &mut |_| None, &mut |_| None)
        .expect("the end comes");
    match end {
        End::Outcome(Outcome::Refused(Refusal::Unsupported), Some(cause)) => assert_eq!(
            cause, "upstream does not serve it",
            "the end names the industry as the thing to upgrade"
        ),
        other => panic!("the not-served end came {other:?}, refused and told"),
    }
    // A refusal of the same word with no cause behind it, as a wrong
    // `for` is, ends as bare as it ever did.
    let mut entries = app_frame();
    entries.push(("for".to_string(), Item::Text("someone/else".to_string())));
    let mut conn = Connection::connect(&socks, Socket::Cycle).expect("the host answers again");
    let end = conn
        .call_credential("app", entries, None, &mut |_| None, &mut |_| None)
        .expect("the end comes");
    match end {
        End::Outcome(Outcome::Refused(Refusal::Unsupported), None) => {}
        other => panic!("a wrong `for` ends bare, came {other:?}"),
    }
}

/// The words a gateway may name an error by, the end each leaves and the
/// cause beside it. The App not installed and the App not allowed are
/// forbidden; every other word may pass, so it stays unavailable, and a
/// word nobody knows is never repeated.
pub(super) fn gateway_words() -> [(&'static str, Outcome, &'static str); 7] {
    let denied = "the app is installed and may not do this";
    [
        (
            "absent",
            Outcome::Forbidden,
            "the app is not installed on this project",
        ),
        ("scope", Outcome::Forbidden, denied),
        ("permissions", Outcome::Forbidden, denied),
        ("busy", lost(Sent::Maybe), "upstream busy"),
        (
            "connect",
            lost(Sent::Maybe),
            "upstream could not reach the supplier",
        ),
        (
            "destination",
            lost(Sent::Maybe),
            "upstream refused the destination",
        ),
        ("planted words", lost(Sent::Maybe), "upstream error"),
    ]
}

/// One credential call over the sockets of `socks`, as its caller makes
/// it, and the whole end with its cause.
pub(super) fn raw_end(
    socks: &Path,
    socket: impl Into<sockets::Serve>,
    method: Method,
    args: &Args,
) -> End {
    let mut entries = app_frame();
    entries[0].1 = args.item();
    entries.push(("scope".to_string(), Item::Text("files".to_string())));
    let mut conn = Connection::connect(socks, socket).expect("the host answers");
    conn.call_credential(method.word(), entries, None, &mut |_| None, &mut |_| None)
        .expect("the end comes")
}

/// The App, the mint and the sign-in of an upstream row end forbidden
/// where the gateway says the App is not installed or may not do this,
/// and the cause that tells the two apart rides the end. No other word
/// ends so: it may pass, and a caller that read it as a refusal would
/// stop for good.
#[test]
fn the_two_refusals_of_the_app_end_forbidden_and_no_other_word_does() {
    let asks = [
        (Method::App, Socket::Cycle, "app"),
        (Method::Mint, Socket::Cycle, "mint"),
        (Method::SignedIn, Socket::PluginGate, "sign-in"),
    ];
    for (method, socket, said) in asks {
        let args = Args {
            scope: matches!(method, Method::Mint).then_some(Scope::Read),
            name: None,
            code: Some(Secret::new(CODE)),
            back: Some(BACK.to_string()),
        };
        for (word, outcome, cause) in gateway_words() {
            let headers = [("tehas-upstream-error", word)];
            let refused = Act::Answer(answer_bytes(UNSERVED, &headers, b"planted"));
            let up = upstream_rig(vec![refused], RIG_REPO, false);
            let socks = temp();
            let _share = serve_credentials(&socks, &up.d);
            assert_eq!(
                raw_end(&socks, socket, method, &args),
                End::Outcome(outcome, Some(cause.to_string())),
                "{said}: {word}"
            );
            assert_eq!(told(&up), [format!("{said}: {cause}")], "{word}");
            assert_eq!(up.fake.accepts(), 1, "{said}: {word}: asked once");
        }
    }
}

/// The direct path is untouched: with no upstream the App call keeps
/// the component's answer, and no /v2/app is asked of anywhere
/// (tehas-app/tehas-industry#3100).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_direct_path_still_answers_the_app_from_the_component() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig.ended(
        "the direct app ends",
        rig.call(Method::App, None, None, None, None),
    );
    let facts = cred::of_app(&got).expect("the caller reads the facts back");
    assert_eq!(facts.account.login.as_str(), BOT);
    let seen = rig.handed();
    assert!(
        seen.iter().all(|(_, path, _)| !path.contains("/v2/app")),
        "the host asked no /v2/app of anywhere: {seen:?}"
    );
}

/// The typed client against a host with an upstream row and a loopback
/// gateway: the client sends the call's own id and its lender's
/// addresses as the site's port callers do, and the App ends at the
/// gateway's answer under the call's id. The mint goes the same road
/// (tehas-app/tehas-factory#5589): the desk asks the gateway for the
/// one read-scope token the way it asks for the App, the component is
/// entered for nothing of it, and the end carries the token with the
/// answer's project id and name.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_typed_client_walks_the_upstream_row_end_to_end() {
    let dir = staged();
    let app_body = tehas_ports::APP_ANSWER
        .replace("acme/web", RIG_REPO)
        .replacen(
            '{',
            r#"{"adapter":{"release":"v2.1.0","operations":"ab12"},"#,
            1,
        );
    let mint_body = mint_body();
    let fake = fake(
        A,
        vec![
            Act::Answer(answer_bytes(200, &[], app_body.as_bytes())),
            Act::Answer(answer_bytes(200, &[], mint_body.as_bytes())),
        ],
    );
    let up = upstream_on(fake.port, &["upstream-a"], "client-long", today);
    let rt = Runtime::open_held(
        &dir.join("adapter.wasm"),
        "i",
        &[],
        Some(RIG_REPO),
        Held::Rig {
            reach: Box::new(tree_reach()),
        },
    )
    .expect("the engine starts");
    let d = Arc::new(CredentialDesk::new(
        Arc::new(rt),
        Some(Way::Upstream(up)),
        false,
    ));
    let socks = temp();
    let _share = serve_credentials(&socks, &d);
    let mut port = cred::AdapterCredentials::new(&socks, Socket::Cycle, Arc::new(RigLender), None);
    let facts = port
        .app()
        .expect("the App ends at its facts through the socket");
    assert_eq!(facts.account.login.as_str(), "tehas-factory[bot]");
    assert!(facts.here, "the gateway's answer says installed");
    assert!(facts.container_words, "and that it knows their words");
    let saw = String::from_utf8_lossy(&fake.plain()).to_lowercase();
    assert!(
        saw.starts_with("get /v2/app http/1.1"),
        "the gateway was asked the host's own question: {saw}"
    );
    assert!(
        saw.contains("tehas-request-id: "),
        "under the call's own id, sent by the client: {saw}"
    );
    assert_eq!(fake.accepts(), 1, "one question, one crossing");
    let minted = port
        .mint(Scope::Read)
        .expect("the mint ends at the gateway's token, not at the held rows");
    assert!(
        !minted.token.secret.expose().is_empty(),
        "the mint ends at a token that came through"
    );
    assert_eq!(
        minted.token.until.secs(),
        MINTED_SECS,
        "the answer's end rides the token"
    );
    assert_eq!(
        minted.scope,
        Scope::Read,
        "the end names the scope that was minted, never one merely asked"
    );
    assert_eq!(
        minted.project.as_str(),
        RIG_REPO,
        "the end names the project the answer named"
    );
    assert_eq!(
        minted.id.as_str(),
        MINTED_ID,
        "the answer's project id arrives on the end"
    );
    let saw = String::from_utf8_lossy(&fake.plain()).to_lowercase();
    assert!(
        saw.contains("post /v2/mint/read http/1.1"),
        "the gateway was asked the mint question: {saw}"
    );
    assert_eq!(
        saw.matches("tehas-request-id: ").count(),
        2,
        "each ask rode under a request id of its own: {saw}"
    );
    assert!(!saw.contains("authorization"), "no credential rides: {saw}");
    assert_eq!(fake.accepts(), 2, "one question each, and no more");
}

// The sign-in on an upstream row: the gateway holds the App's client
// secret, so the host asks it for the exchange.

/// What a sign-in law sends and gets back; none of it may be told.
const PERSON_TOKEN: &str = "law-fixture-person-token-never-real";
const BACK: &str = "https://plugins.example/_auth/callback";

fn person_answer() -> Act {
    let body = format!(
        r#"{{"token": "{PERSON_TOKEN}", "expires_at": "{MINTED_UNTIL}", "account": {{"id": 583231, "login": "ann-lee"}}}}"#
    );
    Act::Answer(answer_bytes(200, &[], body.as_bytes()))
}

/// The end of a question that failed on the way.
fn lost(sent: Sent) -> Outcome {
    Outcome::Unavailable {
        why: Passing::Unreachable,
        sent,
    }
}

/// The lines the desk told.
fn told(up: &UpstreamRig) -> Vec<String> {
    up.lines.lock().expect("one lock").clone()
}

/// One sign-in of an upstream law, on the gate's own socket.
fn sign_in(up: &UpstreamRig, at: Option<At>) -> Result<Item, Outcome> {
    let args = Args {
        scope: None,
        name: None,
        code: Some(Secret::new(CODE)),
        back: Some(BACK.to_string()),
    };
    up.d.credential(
        Socket::PluginGate,
        Method::SignedIn,
        &args,
        None,
        at,
        &up.desk,
    )
}

/// A caller's holder that counts what it is asked.
struct Counting(AtomicU32);

impl CredentialHolder for Counting {
    fn assertion(&self) -> Option<tehas_ports::Token> {
        self.0.fetch_add(1, Ordering::SeqCst);
        None
    }
    fn client(&self) -> Option<tehas_ports::Client> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(tehas_ports::Client::new(
            "law-client".to_string(),
            Secret::new("law-client-secret"),
        ))
    }
}

/// The typed client's sign-in over `up`'s sockets, as the plugin gate
/// makes it, and how often its holder was asked.
fn typed_sign_in(up: &UpstreamRig) -> (Result<tehas_ports::SignedIn, Outcome>, u32) {
    let socks = temp();
    let _share = serve_credentials(&socks, &up.d);
    let holder = Arc::new(Counting(AtomicU32::new(0)));
    let mut port = cred::AdapterCredentials::new(
        &socks,
        Socket::PluginGate,
        Arc::new(RigLender),
        Some(holder.clone()),
    );
    let back = WebLink::new(BACK).expect("the law's callback is a link");
    let got = port.signed_in(&SignInCode::new(CODE), &back);
    (got, holder.0.load(Ordering::SeqCst))
}

/// A sign-in on an upstream row is the one exchange of the gateway's
/// route and no other request: the component is not entered, the caller
/// is not asked for a client, and the person comes back with their
/// token.
#[test]
fn the_sign_in_on_an_upstream_row_is_the_one_exchange() {
    let up = upstream_rig(vec![person_answer(), person_answer()], RIG_REPO, false);
    let (got, asked) = typed_sign_in(&up);
    assert_eq!(asked, 0, "the caller's holder is asked nothing");
    let signed = got.expect("the sign-in ends at the person");
    assert_eq!(signed.account.login.as_str(), "ann-lee");
    let id = signed.account.id.as_ref().map(|id| id.as_str());
    assert_eq!(id, Some("583231"));
    assert_eq!(signed.account.kind, tehas_ports::AccountKind::Person);
    assert_eq!(signed.token.secret.expose(), PERSON_TOKEN);
    assert_eq!(signed.token.until.secs(), MINTED_SECS);
    assert_eq!(up.fake.accepts(), 1, "one exchange, one crossing");
    let saw = String::from_utf8_lossy(&up.fake.plain()).into_owned();
    assert!(
        saw.starts_with("POST /v2/signin/exchange HTTP/1.1\r\n"),
        "{saw}"
    );
    let body = format!("\r\n\r\n{{\"code\":\"{CODE}\",\"back\":\"{BACK}\"}}");
    assert!(
        saw.ends_with(&body),
        "the body is the code and the back: {saw}"
    );
    assert_eq!(up.d.witness(), "", "the component was not entered");
    assert_eq!(told(&up), [""; 0], "a good sign-in tells nothing");
}

/// Each word the gateway refuses a sign-in with has its one end. A
/// refused code ends as the direct path ends it; a gateway that does not
/// serve the exchange is the industry to upgrade, as the mint says it;
/// every other word is a failure of the way that may have spent the
/// code, `signin` too, which is the App's key refused on the App's own
/// route alone. No end and no line tells the code, the token or the
/// body.
#[test]
fn each_word_of_a_refused_sign_in_has_its_end() {
    let direct = super::credential_end(
        Method::SignedIn,
        Err(lost(Sent::Maybe)),
        None,
        super::GateReads {
            unread: true,
            refused: true,
            gate_refused: false,
            asked: true,
            out: true,
            limit: None,
        },
    );
    assert_eq!(direct, Err(Outcome::Forbidden));
    let cases = [
        (502, "code", direct, None),
        (
            502,
            "signin",
            Err(lost(Sent::Maybe)),
            Some("sign-in: upstream error"),
        ),
        (
            UNSERVED,
            "not-served",
            Err(Outcome::Refused(Refusal::Unsupported)),
            Some("sign-in: upstream does not serve it"),
        ),
        (
            400,
            "protocol",
            Err(lost(Sent::Maybe)),
            Some("sign-in: upstream request unformed"),
        ),
        (
            504,
            "deadline",
            Err(lost(Sent::Maybe)),
            Some("sign-in: upstream error"),
        ),
        (
            502,
            "planted-word",
            Err(lost(Sent::Maybe)),
            Some("sign-in: upstream error"),
        ),
    ];
    for (status, word, end, line) in cases {
        let body = format!("planted {CODE} {PERSON_TOKEN}");
        let headers = [("tehas-upstream-error", word)];
        let refused = Act::Answer(answer_bytes(status, &headers, body.as_bytes()));
        let up = upstream_rig(vec![refused, person_answer()], RIG_REPO, false);
        let got = sign_in(&up, None);
        assert_eq!(got, end, "{word}");
        assert_eq!(told(&up), Vec::from_iter(line), "{word}");
        let all = format!("{got:?} {:?} {}", told(&up), up.d.witness());
        for secret in [CODE, PERSON_TOKEN, BACK, "planted"] {
            assert!(!all.contains(secret), "{word}: {all} tells {secret}");
        }
        assert_eq!(up.fake.accepts(), 1, "{word}: asked once");
    }
}

/// A code is spent by its first exchange: whatever failed after the
/// request left, no layer between the caller and the wire sends it
/// again, though a second exchange here would sign the person in. An
/// answer that does not read is told in the host's own words alone.
#[test]
fn a_failed_exchange_is_not_sent_twice() {
    let half = b"HTTP/1.1 200 x\r\ncontent-length: 99\r\n\r\n{\"token\": \"planted".to_vec();
    let bad = Act::Answer(answer_bytes(200, &[], b"{\"token\": \"planted\"}"));
    for (what, act, line) in [
        ("a reset", Act::Reset, "sign-in: upstream down"),
        (
            "an answer that broke",
            Act::AnswerThenReset(half),
            "sign-in: upstream error",
        ),
        (
            "an answer that does not read",
            bad,
            "sign-in: upstream error",
        ),
    ] {
        let up = upstream_rig(vec![act, person_answer()], RIG_REPO, false);
        let (got, _) = typed_sign_in(&up);
        let Err(end) = got else {
            panic!("{what}: a second exchange signed the person in");
        };
        assert_eq!(end, lost(Sent::Maybe), "{what}: the code may be spent");
        assert_eq!(up.fake.accepts(), 1, "{what}: sent once");
        assert_eq!(told(&up), [line], "{what}");
    }
}

/// A sign-in that cannot leave says so and spends no code: a call with
/// no request id, one that names no host, one with no address to dial,
/// and a deadline gone by.
#[test]
fn a_sign_in_that_cannot_leave_ends_unsent() {
    for (request, line) in [
        (None, "sign-in: upstream request unformed"),
        (Some([9; 16]), "sign-in: upstream address missing"),
    ] {
        let up = upstream_rig(vec![], RIG_REPO, false);
        let stamp = Stamp {
            request,
            port: None,
            scope: None,
            resolved: Vec::new(),
        };
        up.desk.open(1, None, None, None, stamp, None);
        assert_eq!(sign_in(&up, None), Err(lost(Sent::No)), "{line}");
        assert_eq!(told(&up), [line]);
        assert_eq!(up.fake.accepts(), 0, "{line}: nothing left");
    }
    let up = upstream_rig_asks(vec![], RIG_REPO, false, Vec::new());
    assert_eq!(sign_in(&up, None), Err(lost(Sent::No)));
    assert_eq!(told(&up), ["sign-in: upstream address missing"]);
    let late = upstream_rig(vec![], RIG_REPO, false);
    assert_eq!(
        sign_in(&late, Some(At::new(1))),
        Err(Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::No,
        })
    );
    assert_eq!(up.fake.accepts() + late.fake.accepts(), 0, "nothing left");
}
