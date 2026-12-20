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
use tehas_ports::{At, Credentials, Outcome, Passing, Refusal, Scope, Secret, Sent};

use crate::egress::config::tests::{
    answer_bytes, fake, today, upstream_on, Act, Fake, A, HERE, NAME, UNSERVED,
};
use crate::egress::Way;

use super::pinworld_laws::{
    held_over, rig, rig_at, staged, tree_reach, Script, BOT, CODE, ORG, REPO as RIG_REPO,
};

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

/// The staged release, for a law that needs the released component:
/// where none stands, the law names itself on the error stream and
/// stands aside. A law that cannot run is never silent
/// (tehas-app/tehas-industry#3100).
fn staged_or_skip(law: &str) -> Option<std::path::PathBuf> {
    let dir = staged();
    if dir.is_none() {
        eprintln!("SKIPPED {law}");
    }
    dir
}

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
/// caller's.
fn serve_credentials(dir: &Path, d: &Arc<CredentialDesk>) {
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
            wanted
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
fn the_app_call_ends_at_its_facts_over_the_rig() {
    let Some(dir) = staged() else { return };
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
fn the_group_call_ends_at_its_bool_over_the_rig() {
    let Some(dir) = staged() else { return };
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
fn the_mint_call_ends_at_its_token_over_the_rig() {
    let Some(dir) = staged() else { return };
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
fn the_sign_in_call_ends_at_its_person_over_the_rig() {
    let Some(dir) = staged() else { return };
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
fn the_made_app_call_ends_at_its_figure_over_the_rig() {
    let Some(dir) = staged() else { return };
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

/// The installation row of the entry names its repository either of the
/// two published shapes: the rows of v2.0.0-alpha.10 call the owner and
/// the name both a word (the shape the law above runs), and the rows of
/// v2.0.0-alpha.11 call them an account and a tag. The plan holds both,
/// by the row itself: under the second shape the instance's name `my.app`
/// fills the row's place as the tag's own bytes, and an owner of
/// digits-and-letters as the account's
/// (tehas-app/tehas-factory#5533).
#[test]
fn the_installation_row_names_a_repository_whose_name_holds_a_dot() {
    let Some(dir) = staged() else { return };
    let mut reach = tree_reach();
    let installation = reach
        .exact
        .iter_mut()
        .find(|r| r.path == "/repos/{owner}/{name}/installation")
        .expect("the installation row of the entry stands");
    installation
        .vars
        .get_mut("owner")
        .expect("the row names its owner")
        .ty = "login".to_string();
    installation
        .vars
        .get_mut("name")
        .expect("the row names its name")
        .ty = "tag".to_string();
    let repo = "8am/my.app";
    let rig = rig_at(&dir, Script::whole_at(repo), reach, repo);
    let got = rig
        .call(Method::Mint, Some(Scope::Files), None, None, None)
        .expect("under the second shape the instance's name fills the row's place as the tag's own bytes, its owner as the login's");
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
fn an_entry_that_lacks_the_row_of_one_call_holds_the_adapter() {
    let Some(dir) = staged() else { return };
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

/// The gateway mints one scope word the desk asks and no other: Files,
/// every further scope and none at all are refused before a socket
/// opens, until the gateway serves them. The desk mints no wider token
/// than the gateway's one, and never a token of one scope under the
/// name of another (tehas-app/tehas-factory#5589).
#[test]
fn the_upstream_mint_refuses_every_scope_the_gateway_does_not_serve() {
    let up = upstream_rig(vec![], RIG_REPO, false);
    for scope in [
        Some(Scope::Files),
        Some(Scope::Full),
        Some(Scope::Cycle),
        Some(Scope::CycleMerge),
        Some(Scope::Session),
        Some(Scope::Agent),
        Some(Scope::Unknown),
        None,
    ] {
        assert_eq!(
            mint_call(&up, scope, None),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "only the read scope goes to the gateway, {scope:?} does not"
        );
    }
    assert_eq!(up.fake.accepts(), 0, "refused before a socket opened");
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
    serve_credentials(&socks, &up.d);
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

/// The direct path is untouched: with no upstream the App call keeps
/// the component's answer, and no /v2/app is asked of anywhere
/// (tehas-app/tehas-industry#3100).
#[test]
fn the_direct_path_still_answers_the_app_from_the_component() {
    let Some(dir) = staged_or_skip("the_direct_path_still_answers_the_app_from_the_component")
    else {
        return;
    };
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
fn the_typed_client_walks_the_upstream_row_end_to_end() {
    let Some(dir) = staged_or_skip("the_typed_client_walks_the_upstream_row_end_to_end") else {
        return;
    };
    let app_body = tehas_ports::APP_ANSWER.replace("acme/web", RIG_REPO);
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
    serve_credentials(&socks, &d);
    let mut port = cred::AdapterCredentials::new(&socks, Socket::Cycle, Arc::new(RigLender), None);
    let facts = port
        .app()
        .expect("the App ends at its facts through the socket");
    assert_eq!(facts.account.login.as_str(), "tehas-factory[bot]");
    assert!(facts.here, "the gateway's answer says installed");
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
