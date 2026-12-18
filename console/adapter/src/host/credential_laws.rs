//! The desk's own laws of the credential port's socket rule
//! (tehas-app/tehas-factory#5179): the gate's socket holds the port for
//! the person's sign-in alone and refuses the other four, and the
//! cycle's socket holds no refusal for any of the five. The runtime is
//! the loaded laws' one, held with nothing installed beside the
//! component, so the only ends a call can reach are the guard's refusal
//! and the held adapter's unsent end: an end other than Forbidden is
//! the desk's own witness that the guard let the call through.

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::{At, Outcome, Passing, Scope, Secret, Sent};

use super::pinworld_laws::{cured_reach, rig, rig_at, staged, Script, CODE, ORG, REPO};

use super::sent_tests::common::{component, temp, Kind};
use super::table_tests::{
    comments, corpus_reach, given, load, operations_file, persisted, rest, rest_table, rest_vars,
    Op, REPO,
};

/// The two instance words of the laws' persisted routes, with `extra`
/// the call's own typed values beside them.
fn repository_vars<'a>(extra: &[(&'a str, &'a str, &'a str)]) -> Vec<(&'a str, &'a str, &'a str)> {
    let mut all = vec![
        ("owner", "text(100)", "instance"),
        ("name", "text(100)", "instance"),
    ];
    all.extend_from_slice(extra);
    all
}
use super::{limits, CredentialDesk, Runtime};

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

/// One row of the credential ports, as the published entry gives them:
/// the asked origin, the one place, the five bounds it needs, and the
/// ports it answers alone.
fn cred_row(
    verb: &str,
    path: &str,
    credential: tehas_ports::Class,
    methods: &[&str],
    vars: &[(&str, tehas_ports::Var)],
    body: Option<tehas_ports::Shape>,
    answer: Option<tehas_ports::Answer>,
    app: Option<tehas_ports::AppSpec>,
    grants: Option<BTreeMap<String, BTreeMap<String, String>>>,
    needs: Option<BTreeMap<String, String>>,
) -> tehas_ports::Exact {
    tehas_ports::Exact {
        origin: "api".to_string(),
        method: verb.to_string(),
        path: path.to_string(),
        vars: vars
            .iter()
            .map(|(n, v)| (n.to_string(), v.clone()))
            .collect(),
        keys: BTreeMap::new(),
        body,
        credential,
        search: None,
        methods: methods.iter().map(|m| m.to_string()).collect(),
        at: None,
        answer,
        app,
        grants,
        needs,
        pages: None,
        form: None,
    }
}

/// One variable of a row: its kind and the source that fills it.
fn cred_var(ty: &str, source: tehas_ports::Source) -> tehas_ports::Var {
    tehas_ports::Var {
        ty: ty.to_string(),
        source,
        after: None,
    }
}

/// The path an answer takes one word by, member by member.
fn taken(words: &[&str]) -> Vec<tehas_ports::Member> {
    words
        .iter()
        .map(|w| tehas_ports::Member::Word(w.to_string()))
        .collect()
}

/// The App's shape of the mint, and the scopes it may ask: the words of
/// the published entry, `full` holding every other scope and `needs`
/// the permissions `full` cannot do without.
fn mint_app() -> tehas_ports::AppSpec {
    tehas_ports::AppSpec {
        assertion: "jwt-rs256".to_string(),
        levels: ["read", "write", "admin"]
            .iter()
            .map(|w| w.to_string())
            .collect(),
        beside: [("metadata".to_string(), "read".to_string())]
            .into_iter()
            .collect(),
    }
}

/// The scopes the mint may ask, each with its permissions.
fn mint_grants() -> BTreeMap<String, BTreeMap<String, String>> {
    let perms = |list: &[(&str, &str)]| {
        list.iter()
            .map(|(n, l)| (n.to_string(), l.to_string()))
            .collect::<BTreeMap<_, _>>()
    };
    [
        (
            "full".to_string(),
            perms(&[
                ("contents", "write"),
                ("issues", "write"),
                ("pull_requests", "write"),
            ]),
        ),
        ("read".to_string(), perms(&[("contents", "read")])),
        ("files".to_string(), perms(&[("contents", "read")])),
    ]
    .into_iter()
    .collect()
}

/// What `full` cannot do without, within it.
fn mint_needs() -> BTreeMap<String, String> {
    [
        ("contents", "write"),
        ("issues", "write"),
        ("pull_requests", "write"),
    ]
    .iter()
    .map(|(n, l)| (n.to_string(), l.to_string()))
    .collect()
}

/// The rows of the five calls, the mint's with the read of the grant
/// sent before the write of the token, as the published entry has them.
/// With `group` false the row of the group question goes missing: the
/// entry then answers four of the five and none the fifth.
fn five_rows(group: bool) -> Vec<tehas_ports::Exact> {
    let mut rows = vec![
        cred_row(
            "GET",
            "/app",
            tehas_ports::Class::App,
            &["credentials.app"],
            &[],
            None,
            None,
            None,
            None,
            None,
        ),
        cred_row(
            "GET",
            "/repos/{owner}/{name}/installation",
            tehas_ports::Class::App,
            &["credentials.mint"],
            &[
                ("owner", cred_var("word", tehas_ports::Source::Instance)),
                ("name", cred_var("word", tehas_ports::Source::Instance)),
            ],
            None,
            Some(tehas_ports::Answer {
                take: [("granted".to_string(), taken(&["permissions"]))]
                    .into_iter()
                    .collect(),
                equal: [("repository_selection".to_string(), "selected".to_string())]
                    .into_iter()
                    .collect(),
                standings: BTreeMap::new(),
                show: None,
            }),
            Some(mint_app()),
            Some(mint_grants()),
            Some(mint_needs()),
        ),
        cred_row(
            "POST",
            "/app/installations/{grant}/access_tokens",
            tehas_ports::Class::App,
            &["credentials.mint"],
            &[
                ("grant", cred_var("number", tehas_ports::Source::Taken)),
                ("name", cred_var("text(100)", tehas_ports::Source::Instance)),
            ],
            Some(tehas_ports::Shape::Map(
                [
                    (
                        "repository".to_string(),
                        tehas_ports::Shape::Text("{name}".to_string()),
                    ),
                    (
                        "permissions".to_string(),
                        tehas_ports::Shape::Text("{scope}".to_string()),
                    ),
                ]
                .into_iter()
                .collect(),
            )),
            Some(tehas_ports::Answer {
                take: [
                    ("token".to_string(), taken(&["token"])),
                    ("until".to_string(), taken(&["expires_at"])),
                    ("project".to_string(), taken(&["repository", "full_name"])),
                    ("project-id".to_string(), taken(&["repository", "id"])),
                    ("permissions".to_string(), taken(&["permissions"])),
                ]
                .into_iter()
                .collect(),
                equal: [("repository_selection".to_string(), "selected".to_string())]
                    .into_iter()
                    .collect(),
                standings: BTreeMap::new(),
                show: Some(vec!["expires_at".to_string()]),
            }),
            Some(mint_app()),
            Some(mint_grants()),
            Some(mint_needs()),
        ),
        cred_row(
            "GET",
            "/user",
            tehas_ports::Class::Taken,
            &["credentials.signed_in"],
            &[],
            None,
            None,
            None,
            None,
            None,
        ),
        cred_row(
            "POST",
            "/app-manifests/{code}/conversions",
            tehas_ports::Class::None,
            &["credentials.app_made"],
            &[("code", cred_var("code", tehas_ports::Source::Taken))],
            None,
            None,
            None,
            None,
            None,
        ),
    ];
    if group {
        rows.push(cred_row(
            "GET",
            "/users/{group}",
            tehas_ports::Class::None,
            &["credentials.is_group"],
            &[("group", cred_var("login", tehas_ports::Source::Argument))],
            None,
            None,
            None,
            None,
            None,
        ));
    }
    rows
}

/// The reach the plan's laws hold: the laws' provider and the rows of
/// the five, whole or with the group question's row gone.
fn five_reach(group: bool) -> tehas_ports::Reach {
    let mut reach = corpus_reach();
    reach.exact.extend(five_rows(group));
    reach
}

/// The table the plan's laws install beside the component: a read and a
/// write of the laws' comments, so the origins carry both verbs and a
/// body, and the component is held by nothing.
fn plan_table() -> (String, String) {
    let routes = vec![
        rest("things.read", "GET", comments(), &[]),
        rest("things.write", "POST", comments(), &[]),
        persisted(
            "BoardOnePull",
            &repository_vars(&[("number", "number", "argument")]),
        ),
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
            methods("tickets.things_read", 0, &["things.read"]),
            methods("ticket-writes.things_write", 1, &["things.write"]),
            methods("board.open_change", 0, &["BoardOnePull"]),
        ]
        .join(", ")
    );
    (table, operations_file(&[Op::of("BoardOnePull")]))
}

/// The desk of the plan's laws: the asking component with the table of
/// the ordinary routes beside it, the entry holding the reach of
/// the five rows, and no way out.
fn five_desk(group: bool) -> CredentialDesk {
    five_desk_at(five_rows(group), REPO)
}

/// The desk of the plan's laws with the rows `rows` and the instance
/// repository `repo`: the desk of `five_desk`, open to the laws that
/// vary the shape of one row or the name of the instance's repository.
fn five_desk_at(rows: Vec<tehas_ports::Exact>, repo: &str) -> CredentialDesk {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Ask)).expect("the component is written");
    let dist = dir.0.join("dist");
    fs::create_dir(&dist).expect("the release folder stands beside the component");
    let (table, ops) = plan_table();
    fs::write(dist.join("routes.json"), table).expect("the table is written");
    fs::write(dist.join("operations.json"), ops).expect("the operations stand with it");
    let mut reach = corpus_reach();
    reach.exact.extend(rows);
    let rt = Runtime::open_for(&wasm, "i", &[], Some(repo), &reach).expect("the engine starts");
    assert!(
        rt.held().is_none(),
        "the desk's adapter must not be held: {}",
        rt.held().unwrap_or_default()
    );
    CredentialDesk::new(Arc::new(rt), None, false)
}

/// The five calls go under the rows of the vetted entry alone, over the
/// rig: no route of the release's table names them, the plan is the
/// entry's rows, and each call runs to the component and ends at its
/// answer — the App's facts, the group bool, the mint's token, the
/// person behind the exchange, the made App's figure. An unread end
/// fails this law: the export the calls reach must be found, read and
/// answered, never asked of nothing (tehas-app/tehas-factory#5533).
#[test]
fn the_five_calls_go_under_the_rows_of_the_vetted_entry() {
    let Some(dir) = staged() else { return };
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(Method::App, None, None, None, None)
        .expect("the App ends at its facts, not unread");
    cred::of_app(&got).expect("the App's end is facts");
    let got = rig
        .call(Method::IsGroup, None, Some(ORG.to_string()), None, None)
        .expect("the group question ends at the component's bool, not unread");
    assert_eq!(got, Item::Bool(true), "the organisation answers true");
    let got = rig
        .call(Method::Mint, Some(Scope::Files), None, None, None)
        .expect("the mint ends at its token, not unread");
    cred::of_mint(&got).expect("the mint's end is the minted token");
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
    let mut reach = cured_reach();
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

/// One call goes under its own row and no row answers for another: the
/// entry whose rows name no group question refuses that one call at the
/// entry, while each of the four its rows do name goes on running
/// (tehas-app/tehas-factory#5533).
#[test]
fn an_entry_that_lacks_the_row_of_one_call_refuses_that_call_alone() {
    let Some(dir) = staged() else { return };
    let mut reach = cured_reach();
    reach.exact.retain(|r| r.path != "/users/{group}");
    let rig = rig_at(&dir, Script::whole(), reach, REPO);
    assert_eq!(
        rig.call(Method::IsGroup, None, Some(ORG.to_string()), None, None),
        Err(Outcome::Refused(tehas_ports::Refusal::Unsupported)),
        "no row of the entry names the group question, so it is refused at the entry"
    );
    let got = rig
        .call(Method::App, None, None, None, None)
        .expect("the App still goes: one row's absence refuses its own call alone");
    cred::of_app(&got).expect("the App's end is facts");
    let got = rig
        .call(Method::Mint, Some(Scope::Files), None, None, None)
        .expect("the mint still goes");
    cred::of_mint(&got).expect("the mint's end is the minted token");
    let got = rig
        .call(
            Method::SignedIn,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            Some("https://tehas.app/back".to_string()),
        )
        .expect("the sign-in still goes");
    cred::of_signed_in(&got).expect("the sign-in's end is the person");
    let got = rig
        .call(
            Method::AppMade,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            None,
        )
        .expect("the made App still goes");
    cred::of_app_made(&got).expect("the made App's end is the made record");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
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
    let routes = vec![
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
    let routes = vec![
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
/// the argument arm of the fill holds a closed list, code, back and
/// group, and a row of the shipped entry that spoke another word would
/// sit unfilled on the published entry forever, refused only when a
/// call walked it. The law reads the shipped file whole and holds
/// every argument word of its rows to that list, so the next word
/// shows itself at the load of this test, and it holds that the group
/// word stands there, for the group question reads the name through
/// it (tehas-app/tehas-factory#5533).
#[test]
fn the_shipped_entry_speaks_only_words_the_fill_knows() {
    let text = std::fs::read_to_string("../../api/plugins-default")
        .expect("the shipped entry stands beside the laws");
    let root: serde_json::Value = serde_json::from_str(&text).expect("the shipped entry reads");
    let known = ["code", "back", "group"];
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
