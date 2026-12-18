//! The credential rig (tehas-app/tehas-factory#5533): one rig, the five
//! calls, the shipped files read themselves. The component is the one
//! the pin names, the routes file and the operations the release
//! carries, the desk the host's own, the gate its gate, and the way out
//! a wire that answers as the code host answers. The entry stands under
//! a marked copy of the shipped file whose two credential rows carry the
//! cures the design and the code host's own description give; the copy
//! is marked, one law names the rows it cured, and both fall the day the
//! pin moves. Made-up rows stand nowhere. Each law ends at the final
//! answer of the host, read back as the caller reads it. Without the
//! staged release every law of the component stands aside, as the
//! pin-world check stages it.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
use tehas_adapter_api::frame::{self, Body, Frame, Item, Kind};
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::{self as p, At, Outcome, Secret, Token};

use super::{CredentialDesk, Held, Runtime, limits};

/// The marked copy, read from the crate's own directory: the shipped
/// entry with the two rows the rig cures, and a `_rig` word naming it.
const CURED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pinworld-entry-cured.json");

/// The shipped entry of this checkout, beside the crate.
const SHIPPED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/plugins-default");

/// The staged release, where the pin-world check put it: None where the
/// check did not run and every law of the component stands aside.
fn staged() -> Option<std::path::PathBuf> {
    std::env::var("TEHAS_PINWORLD_DIR").ok().map(Into::into)
}

/// Now, in the wall's seconds.
fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The calendar text an answer gives an end: the form the rows prove.
fn calendar(secs: i64) -> String {
    tehas_ports::events::rfc3339::text(At::new(secs)).expect("the calendar text")
}

/// The rig's reach: the marked copy's own rows, read as the ports read
/// an entry's reach.
fn cured_reach() -> tehas_ports::Reach {
    let bytes = std::fs::read(CURED).expect("the marked copy stands in the crate");
    let all: serde_json::Value = serde_json::from_slice(&bytes).expect("the copy reads");
    assert!(
        all.get("_rig").is_some(),
        "the copy is marked as the rig's copy, and its word names it"
    );
    serde_json::from_value(all["entries"][0]["entry"]["reach"].clone())
        .expect("the copy's reach reads as the ports' reach")
}

/// The requests the wire was handed, in order: the method, the URL and
/// the body of each one the call sent.
type Handed = Vec<(String, String, Vec<u8>)>;

/// The code host of the laws: it answers as the code host answers, from
/// the script the law wrote, and keeps what it was handed.
struct Github {
    /// The answers by the request's whole shape: method and path, as
    /// the concrete words the rows render them.
    answers: BTreeMap<String, (u16, String)>,
    /// What the calls sent, in order.
    seen: Arc<Mutex<Handed>>,
}

impl Github {
    fn new(answers: BTreeMap<String, (u16, String)>, seen: Arc<Mutex<Handed>>) -> Self {
        Github { answers, seen }
    }

    /// The answer of a request: its path, escaped on the wire or not,
    /// read alike, so the script names one word for the bot's suffix.
    fn answered(&self, method: &str, path: &str) -> Option<&(u16, String)> {
        let plain = path.replace("%5B", "[").replace("%5D", "]");
        self.answers
            .get(&format!("{method} {path}"))
            .or_else(|| self.answers.get(&format!("{method} {plain}")))
    }
}

impl Wire for Github {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let path = out.url.path().to_string();
        let body = out.body.map(<[u8]>::to_vec).unwrap_or_default();
        self.seen
            .lock()
            .expect("one lock")
            .push((out.method.to_string(), out.url.to_string(), body));
        let answer = self
            .answered(out.method, &path)
            .unwrap_or_else(|| panic!("the rig was asked an unscripted request: {} {path}", out.method));
        Ok(Incoming {
            status: answer.0,
            headers: vec![(
                "content-type".to_string(),
                "application/json".to_string(),
            )],
            body: answer.1.clone().into_bytes(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The caller's end of the desk's line: the holder of the App's key,
/// answering the two questions the desk may ask of it and nothing
/// else. Each answer rides the call its question was asked under, and
/// the caller goes when the desk's end closes.
fn serve_holder(theirs: UnixStream, assertion: &str, client_id: &str, client_secret: &str) {
    let mut theirs = theirs;
    let mut seq = 0u64;
    loop {
        let mut head = [0u8; 4];
        if theirs.read_exact(&mut head).is_err() {
            return;
        }
        let len = u32::from_be_bytes(head) as usize;
        let mut buffer = vec![0u8; 4 + len];
        buffer[..4].copy_from_slice(&head);
        if theirs.read_exact(&mut buffer[4..]).is_err() {
            return;
        }
        let Ok(question) = frame::decode(&buffer) else {
            return;
        };
        if question.kind != Kind::Callback {
            continue;
        }
        let why = question.body.text("why").unwrap_or_default().to_string();
        let item = match why.as_str() {
            "app" => cred::app_answer(&Token::new(
                Secret::new(assertion),
                At::new(now_secs() + 3_600),
            )),
            "client" => cred::client_answer(&p::Client::new(
                client_id.to_string(),
                Secret::new(client_secret),
            )),
            _ => Item::Map(vec![("refused".to_string(), Item::Bool(true))]),
        };
        let reply = Frame {
            v: frame::PROTOCOL_V,
            seq,
            call: question.call,
            kind: Kind::Callback,
            body: Body::item(item),
        };
        seq += 1;
        if theirs.write_all(&frame::encode(&reply)).is_err() {
            return;
        }
    }
}

/// What a law scripts: each answer of the code host, by the whole
/// shape of the request its row sends. None stands for the code host
/// knowing nothing there.
struct Script {
    installation: Option<String>,
    token: String,
    app: String,
    bot: String,
    /// The installations list whole, as the code host answers it.
    installations: String,
    exchange: Option<String>,
    person: String,
    conversions: String,
    /// The whole body of `GET /users/{group}`, the group answer.
    group: Option<String>,
}

/// The words the concrete paths hold: the instance's repository, the
/// installation figure the first row took, and the code of the calls
/// that carry one.
const REPO: &str = "tehas-app/tehas-factory";
const BOT: &str = "tehas-factory[bot]";
const ORG: &str = "tehas-org";
const GRANT: &str = "12345";
const CODE: &str = "c0de-1234";

impl Script {
    /// The standing script: everything the code host holds, answered
    /// as GitHub answers it — the installation of this repository, with
    /// every repository of it (the setup's own choice), and a token of
    /// the selection the request named.
    fn whole() -> Self {
        Script {
            installation: Some(format!(
                r#"{{"id":{GRANT},"account":{{"id":7,"login":"acme","type":"Organization"}},
                 "permissions":{{"contents":"write","issues":"write","metadata":"read","pull_requests":"write"}},
                 "repository_selection":"all"}}"#
            )),
            token: format!(
                r#"{{"token":"ghs_m1nt-t0k3n","expires_at":"{}","permissions":{{"contents":"read","metadata":"read","issues":"read","pull_requests":"read"}},
                 "repository_selection":"selected",
                 "repositories":[{{"id":9001,"full_name":"{REPO}"}}]}}"#,
                calendar(now_secs() + 3_600)
            ),
            app: r#"{"id":99,"slug":"tehas-factory","node_id":"A_1"}"#.to_string(),
            bot: format!(r#"{{"id":100,"login":"{BOT}","type":"Bot"}}"#),
            installations: "[]".to_string(),
            exchange: Some(
                r#"{"access_token":"p3rson-tok3n","expires_in":28800,"token_type":"bearer"}"#
                    .to_string(),
            ),
            person: r#"{"id":77,"login":"tehas-person","type":"User"}"#.to_string(),
            conversions: r#"{"id":500,"slug":"tehas-new","pem":"-----BEGIN RSA PRIVATE KEY-----\nbWFrZXNoaWZ0\n-----END RSA PRIVATE KEY-----\n","client_id":"Iv1.abc123","client_secret":"s3cr3t-v4lu3"}"#
                .to_string(),
            group: Some(format!(r#"{{"login":"{ORG}","type":"Organization"}}"#)),
        }
    }

    /// The shapes and their answers, every path concrete as the rows
    /// render it from the instance and the words the calls carry.
    fn table(&self) -> BTreeMap<String, (u16, String)> {
        let mut out: BTreeMap<String, (u16, String)> = BTreeMap::new();
        let mut put = |shape: String, body: Option<&String>| {
            let (status, body) = match body {
                Some(b) => (200u16, b.clone()),
                None => (404u16, r#"{"message":"Not Found"}"#.to_string()),
            };
            out.insert(shape, (status, body));
        };
        put(format!("GET /repos/{REPO}/installation"), self.installation.as_ref());
        put(
            format!("POST /app/installations/{GRANT}/access_tokens"),
            Some(&self.token),
        );
        put("/app".to_string(), Some(&self.app));
        put(format!("GET /users/{BOT}"), Some(&self.bot));
        put(
            "/app/installations".to_string(),
            Some(&self.installations),
        );
        put(
            "/login/oauth/access_token".to_string(),
            self.exchange.as_ref(),
        );
        put("/user".to_string(), Some(&self.person));
        put(
            format!("POST /app-manifests/{CODE}/conversions"),
            Some(&self.conversions),
        );
        put(format!("GET /users/{ORG}"), self.group.as_ref());
        out
    }
}

/// The desk of a law: the published component, the table of the shipped
/// files standing under the marked copy's reach, and the wire answering
/// as the code host answers. The caller's end of the desk's line answers
/// the holder's two questions; the law ends by dropping the desk, which
/// closes the line and lets the caller go.
fn rig(dir: &std::path::Path, script: Script) -> Rig {
    let wasm = dir.join("adapter.wasm");
    let reach = cured_reach();
    let rt = Runtime::open_held(
        &wasm,
        "i",
        &[],
        Some(REPO),
        Held::Rig {
            reach: Box::new(reach),
        },
    )
    .expect("the engine starts");
    assert!(
        rt.held().is_none(),
        "the published component starts the host under the rig's entry: {:?}",
        rt.held()
    );
    assert!(rt.table.is_some(), "the rig's table loaded");
    let seen: Arc<Mutex<Handed>> = Arc::new(Mutex::new(Vec::new()));
    let answers = script.table();
    let seen_of_wire = seen.clone();
    let desk = Desk::new(limits().renew);
    let theirs = desk.rig_open(1, None).expect("the line is paired");
    let caller = std::thread::spawn(|| serve_holder(theirs, "rig-assertion-jwt", "Iv1.abc123", "s3cr3t-v4lu3"));
    let d = CredentialDesk::new_with_wire(Arc::new(rt), false, move || {
        Box::new(Github::new(answers.clone(), seen_of_wire.clone()))
    });
    Rig {
        d,
        desk,
        seen,
        caller,
    }
}

/// One law's rig: the desk, the caller's desk of the same line, what
/// the wire was handed, and the holder's caller to end.
struct Rig {
    d: CredentialDesk,
    desk: Desk,
    seen: Arc<Mutex<Handed>>,
    caller: std::thread::JoinHandle<()>,
}

impl Rig {
    /// One call, ended as the caller ends it, and the line closed.
    fn call(
        &self,
        method: Method,
        scope: Option<p::Scope>,
        name: Option<String>,
        code: Option<Secret>,
        back: Option<String>,
    ) -> Result<Item, Outcome> {
        let args = Args {
            scope,
            name,
            code,
            back,
        };
        self.d
            .credential(Socket::Cycle, method, &args, None, None, &self.desk)
    }

    /// The requests the calls sent, in order.
    fn handed(&self) -> Handed {
        self.seen.lock().expect("one lock").clone()
    }
}

/// The App's facts, ended whole: the component answers the facts, the
/// installed list and the here; the host reads the account for itself,
/// and the end carries both (tehas-app/tehas-factory#5533).
#[test]
fn the_app_ends_on_the_component_s_facts_and_the_host_s_account() {
    let Some(dir) = staged() else { return };
    let rig = rig(&dir, Script::whole());
    let got = rig
        .call(Method::App, None, None, None, None)
        .expect("the app ends");
    let facts = cred::of_app(&got).expect("the caller reads the facts back");
    assert_eq!(
        facts.account.login.as_str(),
        BOT,
        "the account the host reads for itself, out of the rows its hops took"
    );
    assert!(facts.here, "the component saw the installation and says here");
    assert!(
        facts
            .grants
            .contains(&("contents".to_string(), "write".to_string())),
        "the grants the component read out of the whole answer ride the end: {:?}",
        facts.grants
    );
    let seen = rig.handed();
    assert!(
        seen.iter()
            .any(|(m, u, _)| m == "GET" && u.ends_with("/installation")),
        "the installation row went out: {seen:?}"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The group question ends as the component answers it: true for an
/// organisation, false for a person, not there where the code host
/// knows no such account. The host proves nothing of its own there.
#[test]
fn the_group_answer_is_the_component_s() {
    let Some(dir) = staged() else { return };
    let group = |script: Script, want: Result<Item, Outcome>| {
        let rig = rig(&dir, script);
        let got = rig.call(
            Method::IsGroup,
            None,
            Some(ORG.to_string()),
            None,
            None,
        );
        assert_eq!(got, want, "the group ended {got:?}");
        drop(rig.d);
        drop(rig.desk);
        let _ = rig.caller.join();
    };
    group(
        Script {
            group: Some(format!(r#"{{"login":"{ORG}","type":"Organization"}}"#)),
            ..Script::whole()
        },
        Ok(Item::Bool(true)),
    );
    group(
        Script {
            group: Some(format!(r#"{{"login":"{ORG}","type":"User"}}"#)),
            ..Script::whole()
        },
        Ok(Item::Bool(false)),
    );
    group(
        Script {
            group: None,
            ..Script::whole()
        },
        Err(Outcome::NotFound),
    );
}

/// The mint ends whole: the token, its end, the project proved out of
/// the repositories list the answer carries, and its id — the equal of
/// the row holding over the answer as the code host gives it.
#[test]
fn the_mint_ends_whole_on_the_answer_as_github_gives_it() {
    let Some(dir) = staged() else { return };
    let rig = rig(&dir, Script::whole());
    let secs = now_secs();
    let got = rig
        .call(Method::Mint, Some(p::Scope::Files), None, None, None)
        .expect("the mint ends");
    let minted = cred::of_mint(&got).expect("the caller reads the mint back");
    assert_eq!(minted.token.secret.expose(), "ghs_m1nt-t0k3n");
    assert!(
        minted.token.until.secs() > secs,
        "the token ends after now, at the end the answer named"
    );
    assert_eq!(minted.project.as_str(), REPO);
    assert_eq!(minted.id.as_str(), "9001", "the id rides the list the request named");
    assert_eq!(minted.scope, p::Scope::Files);
    let seen = rig.handed();
    let mint_body = seen
        .iter()
        .find(|(m, u, _)| m == "POST" && u.ends_with("/access_tokens"))
        .expect("the token row went out")
        .2
        .clone();
    let text = String::from_utf8(mint_body).expect("the body is words");
    assert!(
        text.contains("\"repositories\""),
        "the mint body names its repositories, as the cured row words it: {text}"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The equal that does not hold takes nothing: an answer of another
/// selection than the row proves ends the mint unread, whatever the
/// component answered — the refusal stands while the answer was whole.
#[test]
fn an_equal_that_refuses_ends_the_mint_unread() {
    let Some(dir) = staged() else { return };
    let rig = rig(
        &dir,
        Script {
            token: format!(
                r#"{{"token":"ghs_m1nt-t0k3n","expires_at":"{}","permissions":{{"contents":"read","metadata":"read","issues":"read","pull_requests":"read"}},
                 "repository_selection":"all",
                 "repositories":[{{"id":9001,"full_name":"{REPO}"}}]}}"#,
                calendar(now_secs() + 3_600)
            ),
            ..Script::whole()
        },
    );
    assert_eq!(
        rig.call(Method::Mint, Some(p::Scope::Files), None, None, None),
        Err(Outcome::Unread(p::Unread::Inconsistent)),
        "a whole answer whose equal did not hold is read as unread, not as a fault of the row"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The sign-in ends with the person behind the token the exchange
/// carried: the host reads the account of the very token, and the
/// token's end comes from the seconds the answer lasted.
#[test]
fn the_sign_in_ends_with_the_person_behind_their_token() {
    let Some(dir) = staged() else { return };
    let rig = rig(&dir, Script::whole());
    let secs = now_secs();
    let got = rig
        .call(
            Method::SignedIn,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            Some("https://tehas.app/back".to_string()),
        )
        .expect("the sign-in ends");
    let signed = cred::of_signed_in(&got).expect("the caller reads the person back");
    assert_eq!(signed.account.login.as_str(), "tehas-person");
    assert_eq!(signed.account.id.as_ref().map(|i| i.as_str()), Some("77"));
    assert_eq!(signed.token.secret.expose(), "p3rson-tok3n");
    assert!(
        signed.token.until.secs() >= secs + 28_800 - 60,
        "the token lasts the seconds the answer gave, from now"
    );
    let seen = rig.handed();
    let exchange = seen
        .iter()
        .find(|(m, u, _)| m == "POST" && u.ends_with("/login/oauth/access_token"))
        .expect("the exchange row went out");
    let body = String::from_utf8(exchange.2.clone()).expect("the body is words");
    assert!(
        body.contains("Iv1.abc123"),
        "the exchange body carries the client the caller's holder gave: {body}"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The made App ends with its key and its client, and the figure the
/// row took as a number stands in the end as text.
#[test]
fn the_made_app_ends_with_its_key_and_its_client() {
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
        .expect("the made app ends");
    let made = cred::of_app_made(&got).expect("the caller reads the app back");
    assert_eq!(made.app, "500", "the id the row took as a number ends as text");
    assert_eq!(made.login.as_str(), "tehas-new");
    assert!(made.key.expose().starts_with("-----BEGIN RSA PRIVATE KEY-----"));
    let client = made.client.expect("the answer carried the client");
    assert_eq!(client.id, "Iv1.abc123");
    assert_eq!(client.secret.expose(), "s3cr3t-v4lu3");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// Where the code host knows no installation of this instance's
/// repository the call ends installed nowhere: the component saw the
/// 404 of the whole answer and says so, and the end is not a fault.
#[test]
fn no_installation_ends_the_app_installed_nowhere() {
    let Some(dir) = staged() else { return };
    let rig = rig(
        &dir,
        Script {
            installation: None,
            ..Script::whole()
        },
    );
    let got = rig
        .call(Method::App, None, None, None, None)
        .expect("the app ends");
    let facts = cred::of_app(&got).expect("the caller reads the facts back");
    assert!(!facts.here, "the App stands installed nowhere, not as a fault");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The copy names its own rows: exactly the installation row and the
/// token row stand cured against the shipped file, and no other word
/// of the entry moved. This law falls the day the pin moves, and the
/// copy goes with it (tehas-app/tehas-factory#5533).
#[test]
fn the_marked_copy_names_the_rows_it_cured() {
    let shipped: serde_json::Value = serde_json::from_slice(&std::fs::read(SHIPPED).expect("the shipped entry reads"))
        .expect("the shipped entry is JSON");
    let copy: serde_json::Value =
        serde_json::from_slice(&std::fs::read(CURED).expect("the copy reads")).expect("the copy is JSON");
    let rows = |all: &serde_json::Value| -> Vec<(String, String, String)> {
        all["entries"][0]["entry"]["reach"]["exact"]
            .as_array()
            .expect("the rows stand")
            .iter()
            .map(|r| {
                (
                    r["method"].as_str().expect("the verb").to_string(),
                    r["path"].as_str().expect("the place").to_string(),
                    serde_json::to_string(r).expect("the row writes"),
                )
            })
            .collect()
    };
    let before = rows(&shipped);
    let after = rows(&copy);
    assert_eq!(
        before.len(),
        after.len(),
        "the copy stands over the same rows, cured: no row was added or dropped"
    );
    let mut cured = Vec::new();
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(
            (a.0.as_str(), a.1.as_str()),
            (b.0.as_str(), b.1.as_str()),
            "a row's verb or place moved, which no cure may do"
        );
        if a.2 != b.2 {
            cured.push(format!("{} {}", a.0, a.1));
        }
    }
    assert_eq!(
        cured,
        vec![
            "GET /repos/{owner}/{name}/installation".to_string(),
            "POST /app/installations/{grant}/access_tokens".to_string(),
        ],
        "the copy cures the installation row alone of its equal, and the token row alone \
         into the list the code host knows; no other row moved"
    );
    let mark = copy.get("_rig").expect("the copy is marked");
    assert!(
        mark["cured"]
            .as_array()
            .is_some_and(|a| a.len() == 2),
        "the mark names the two rows: {mark}"
    );
}
