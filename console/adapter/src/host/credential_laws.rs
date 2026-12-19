//! The desk's own laws of the credential port's socket rule
//! (tehas-app/tehas-factory#5179): the gate's socket holds the port for
//! the person's sign-in alone and refuses the other four, and the
//! cycle's socket holds no refusal for any of the five. The runtime is
//! the loaded laws' one, held with nothing installed beside the
//! component, so the only ends a call can reach are the guard's refusal
//! and the held adapter's unsent end: an end other than Forbidden is
//! the desk's own witness that the guard let the call through.

use std::fs;
use std::sync::Arc;

use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::{At, Outcome, Passing, Scope, Secret, Sent};

use super::pinworld_laws::{
    held_over, rig, rig_at, staged, tree_reach, Script, CODE, ORG, REPO as RIG_REPO,
};

use super::sent_tests::common::{component, temp, Kind};
use super::table_tests::{comments, corpus_reach, given, load, rest, rest_table, rest_vars, REPO};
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
