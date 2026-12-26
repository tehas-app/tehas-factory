//! The credential rig (tehas-app/tehas-factory#5533): one rig, the five
//! calls, the shipped files read themselves. The component is the one
//! the pin names, the routes file and the operations the release
//! carries, the desk the host's own, the gate its gate, and the way out
//! a wire that answers as the code host answers. The entry is the vetted
//! entry that stands beside the checkout, the one the vetting tool wrote
//! from the pinned release: the rig and the files beside it read the
//! same bytes, and entry and release move or fall together. Made-up rows
//! stand nowhere. Each law ends at the final
//! answer of the host, read back as the caller reads it. The laws of
//! the component are ignored ones, for they need the staged release:
//! scripts/pinworld-laws.sh asks for them.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
use tehas_adapter_api::frame::{self, Body, Frame, Item, Kind};
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::Socket;
use tehas_adapter_api::words::Stamp;
use tehas_ports::{self as p, At, Outcome, Secret, Token};

use tehas_adapter_api::caller::End;

use crate::egress::config::tests::{answer_bytes, fake, today, upstream_on, Act, A, UNSERVED};
use crate::egress::Way;

use super::credential_laws::{gateway_words, raw_end, serve_credentials};
use super::sent_tests::common::temp;
use super::{limits, mount, CredentialDesk, Data, Held, Runtime};

/// The vetted entry of this checkout, beside the crate: the one the
/// vetting tool wrote from the pinned release, and the rig's own entry.
const SHIPPED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/plugins-default");

/// The staged release, where the pin-world check put it. The laws that take
/// it are ignored ones: asked for with no release named, they fall.
pub(super) fn staged() -> std::path::PathBuf {
    std::env::var("TEHAS_PINWORLD_DIR")
        .expect("TEHAS_PINWORLD_DIR names the staged release")
        .into()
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

/// The rig's reach: the rows of the vetted entry that stands beside the
/// checkout, read as the ports read an entry's reach.
pub(super) fn tree_reach() -> tehas_ports::Reach {
    let bytes = std::fs::read(SHIPPED).expect("the vetted entry stands beside the crate");
    let all: serde_json::Value = serde_json::from_slice(&bytes).expect("the entry reads");
    serde_json::from_value(all["entries"][0]["entry"]["reach"].clone())
        .expect("the entry's reach reads as the ports' reach")
}

/// The rig's opening kept whole, for the law of the entry that lacks a
/// row: an entry whose word and table stand apart holds the host at
/// its opening, and that hold is the exit the law reads, so the law
/// needs the opening without the rigs assertions upon it
/// (tehas-app/tehas-factory#5533).
pub(super) fn held_over(
    dir: &std::path::Path,
    reach: tehas_ports::Reach,
    repo: &str,
) -> Option<String> {
    match Runtime::open_held(
        &dir.join("adapter.wasm"),
        "i",
        &[],
        Some(repo),
        Held::Rig {
            reach: Box::new(reach),
        },
    ) {
        Ok(rt) => rt.held().map(str::to_string),
        Err(why) => Some(why),
    }
}

/// The requests the wire was handed, in order: the method, the URL and
/// the body of each one the call sent.
type Handed = Vec<(String, String, Vec<u8>)>;

/// What went out on each request the wire was handed: the URL, the
/// secret the gate sent, and the credential class it was under.
type TokenLog = Arc<Mutex<Vec<(String, Option<String>, Credential)>>>;

/// Headers of one answer, by their names.
type Named = Vec<(&'static str, String)>;

/// Headers of the answers of the wire, by the shape of the request.
type Headers = BTreeMap<String, Named>;

/// The code host of the laws: it answers as the code host answers, from
/// the script the law wrote, and keeps what it was handed.
struct Github {
    /// The answers by the request's whole shape: method and path, as
    /// the concrete words the rows render them.
    answers: BTreeMap<String, (u16, String)>,
    /// The headers of an answer beside its content type, by the same shape.
    headers: Headers,
    /// What the calls sent, in order.
    seen: Arc<Mutex<Handed>>,
    /// The token and the hop class the gate attached to each request,
    /// in order: the round law of the standing pair reads the factory
    /// token on both requests from here (tehas-app/tehas-factory#5243).
    tokens: TokenLog,
}

impl Github {
    fn new(answers: BTreeMap<String, (u16, String)>, seen: Arc<Mutex<Handed>>) -> Self {
        Github {
            answers,
            headers: Headers::new(),
            seen,
            tokens: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// As [`Github::new`], with the tokens the gate attaches kept for
    /// the standing law to read.
    fn with_tokens(
        answers: BTreeMap<String, (u16, String)>,
        seen: Arc<Mutex<Handed>>,
        tokens: TokenLog,
    ) -> Self {
        Github {
            answers,
            headers: Headers::new(),
            seen,
            tokens,
        }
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
        self.seen.lock().expect("one lock").push((
            out.method.to_string(),
            out.url.to_string(),
            body,
        ));
        self.tokens.lock().expect("one lock").push((
            out.url.to_string(),
            out.credential.map(|t| t.secret.expose().to_string()),
            out.class,
        ));
        let answer = self.answered(out.method, &path).unwrap_or_else(|| {
            panic!(
                "the rig was asked an unscripted request: {} {path}",
                out.method
            )
        });
        if answer.0 == 302 {
            // The redirect: the gate follows the location, finds no
            // granted origin there and refuses the hop.
            return Ok(Incoming {
                status: 302,
                headers: vec![("location".to_string(), answer.1.clone())],
                body: Vec::new(),
                peer: None,
            });
        }
        let mut headers = vec![("content-type".to_string(), "application/json".to_string())];
        let plain = path.replace("%5B", "[").replace("%5D", "]");
        let named = self.headers.get(&format!("{} {plain}", out.method));
        headers.extend(
            named
                .into_iter()
                .flatten()
                .map(|(k, v)| (k.to_string(), v.clone())),
        );
        Ok(Incoming {
            status: answer.0,
            headers,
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
pub(super) fn serve_holder(
    theirs: UnixStream,
    assertion: &str,
    client_id: &str,
    client_secret: &str,
) {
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
/// knowing nothing there. The rig and its script are open to the host's
/// own law modules beside this one, so the laws of the plan walk the
/// very rig, over the shipped rows, and ask answers of it.
pub(super) struct Script {
    pub(super) installation: Option<String>,
    pub(super) token: String,
    pub(super) app: String,
    pub(super) bot: String,
    /// The installations list whole, as the code host answers it.
    pub(super) installations: String,
    pub(super) exchange: Option<String>,
    pub(super) person: String,
    pub(super) conversions: String,
    /// The whole body of `GET /users/{group}`, the group answer.
    pub(super) group: Option<String>,
    /// The whole body of `GET /user/{id}`, the standing account answer:
    /// None is the code host knowing no such account
    /// (tehas-app/tehas-factory#5243).
    pub(super) standing_account: Option<String>,
    /// The whole body of the standing permission answer for the login
    /// the account row took.
    pub(super) standing_permission: Option<String>,
    /// The shapes the code host answers with a redirect: the gate
    /// follows the location and refuses it, so the row of that shape
    /// never answers and no word of it is taken.
    pub(super) redirect: Vec<(String, String)>,
    /// The shapes the code host refuses: the status of the answer and its
    /// headers beside the content type.
    pub(super) refused: Vec<(String, u16, Named)>,
}

/// The words the concrete paths hold: the instance's repository, the
/// installation figure the first row took, and the code of the calls
/// that carry one.
pub(super) const REPO: &str = "tehas-app/tehas-factory";
pub(super) const BOT: &str = "tehas-factory[bot]";
pub(super) const ORG: &str = "tehas-org";
pub(super) const GRANT: &str = "12345";
pub(super) const CODE: &str = "c0de-1234";
/// The account the standing law asks, and the login its answer wears.
const STANDING_ID: &str = "7";
const ASKED_LOGIN: &str = "rig-person";

impl Script {
    /// The standing script: everything the code host holds, answered
    /// as GitHub answers it — the installation of this repository, with
    /// every repository of it (the setup's own choice), and a token of
    /// the selection the request named.
    pub(super) fn whole() -> Self {
        Self::whole_at(REPO)
    }

    /// The standing script for an instance speaking another
    /// repository's name.
    pub(super) fn whole_at(repo: &str) -> Self {
        Script {
            // The installation answers what the shipped row reads:
            // the figure of the grant and the permissions, with no
            // account in the room and no equal to prove (tehas-app/tehas-factory#5533).
            installation: Some(format!(
                r#"{{"id":{GRANT},
                 "permissions":{{"contents":"write","issues":"write","metadata":"read","pull_requests":"write"}},
                 "repository_selection":"all"}}"#
            )),
            // The permissions answer is the scope the mint law asks —
            // `files` — plus the beside `metadata` the row grants: a
            // wider list than what was asked proves nothing, and the
            // mint must mint well in this rig before any law breaks
            // one word of it.
            token: format!(
                r#"{{"token":"ghs_m1nt-t0k3n","expires_at":"{}","permissions":{{"contents":"read","metadata":"read"}},
                 "repository_selection":"selected",
                 "repositories":[{{"id":9001,"full_name":"{repo}"}}]}}"#,
                calendar(now_secs() + 3_600)
            ),
            // The App's own answer carries its permissions beside the
            // figure and the slug: the component reads the facts it
            // answers out of this body, and one without permissions
            // leaves the grants nothing to be read from.
            app: r#"{"id":99,"slug":"tehas-factory","node_id":"A_1","permissions":{"contents":"write","issues":"write","metadata":"read","pull_requests":"write"}}"#.to_string(),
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
            standing_account: Some(format!(
                r#"{{"id":{STANDING_ID},"login":"{ASKED_LOGIN}","type":"User"}}"#
            )),
            standing_permission: Some(format!(
                r#"{{"role_name":"admin","user":{{"id":{STANDING_ID},"login":"{ASKED_LOGIN}"}}}}"#
            )),
            redirect: Vec::new(),
            refused: Vec::new(),
        }
    }

    /// The table for an instance speaking `repo`.
    pub(super) fn table_at(&self, repo: &str) -> BTreeMap<String, (u16, String)> {
        let mut out: BTreeMap<String, (u16, String)> = BTreeMap::new();
        // Each row answers with the status the code host's own
        // description gives for its call, so the row cannot pass a
        // law the real answer would fail: the two created answers
        // stand, every read and the token exchange answer 200.
        let mut put = |shape: String, status: u16, body: Option<&String>| {
            let (status, body) = match body {
                Some(b) => (status, b.clone()),
                None => (404u16, r#"{"message":"Not Found"}"#.to_string()),
            };
            out.insert(shape, (status, body));
        };
        put(
            format!("GET /repos/{repo}/installation"),
            200u16,
            self.installation.as_ref(),
        );
        put(
            format!("POST /app/installations/{GRANT}/access_tokens"),
            201u16,
            Some(&self.token),
        );
        put("GET /app".to_string(), 200u16, Some(&self.app));
        put(format!("GET /users/{BOT}"), 200u16, Some(&self.bot));
        put(
            "GET /app/installations".to_string(),
            200u16,
            Some(&self.installations),
        );
        put(
            "POST /login/oauth/access_token".to_string(),
            200u16,
            self.exchange.as_ref(),
        );
        put("GET /user".to_string(), 200u16, Some(&self.person));
        put(
            format!("POST /app-manifests/{CODE}/conversions"),
            201u16,
            Some(&self.conversions),
        );
        put(format!("GET /users/{ORG}"), 200u16, self.group.as_ref());
        put(
            format!("GET /user/{STANDING_ID}"),
            200u16,
            self.standing_account.as_ref(),
        );
        put(
            format!("GET /repos/{repo}/collaborators/{ASKED_LOGIN}/permission"),
            200u16,
            self.standing_permission.as_ref(),
        );
        for (shape, where_to) in &self.redirect {
            out.insert(shape.clone(), (302, where_to.clone()));
        }
        for (shape, status, _) in &self.refused {
            let body = r#"{"message":"You may not ask now."}"#.to_string();
            out.insert(shape.clone(), (*status, body));
        }
        out
    }
}

/// The desk of a law: the published component, the table of the shipped
/// files standing under the vetted entry beside the checkout, and the
/// wire answering as the code host answers. The caller's end of the desk's line answers
/// the holder's two questions; the law ends by dropping the desk, which
/// closes the line and lets the caller go.
pub(super) fn rig(dir: &std::path::Path, script: Script) -> Rig {
    rig_at(dir, script, tree_reach(), REPO)
}

/// The same rig over the reach `rows` and the instance named `repo`:
/// the laws that vary the shape of one row, or the name of the
/// instance's repository, walk it with their own table of rows.
pub(super) fn rig_at(
    dir: &std::path::Path,
    script: Script,
    reach: tehas_ports::Reach,
    repo: &str,
) -> Rig {
    let wasm = dir.join("adapter.wasm");
    let rt = Runtime::open_held(
        &wasm,
        "i",
        &[],
        Some(repo),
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
    let answers = script.table_at(repo);
    let refused = script.refused.iter();
    let headers: Headers = refused.map(|(s, _, h)| (s.clone(), h.clone())).collect();
    let seen_of_wire = seen.clone();
    let desk = Desk::new(limits().renew);
    // The rig pairs its own line and opens its call with the very
    // public parts the host uses to start a connection and a call:
    // nothing of the desk is test-gated, and the law runs over the
    // same pass a socket's call runs.
    let (ours, theirs) = UnixStream::pair().expect("the line is paired");
    desk.attach(ours);
    desk.open(1, None, None, None, Stamp::default(), None);
    let caller = std::thread::spawn(|| {
        serve_holder(theirs, "rig-assertion-jwt", "Iv1.abc123", "s3cr3t-v4lu3")
    });
    let d = CredentialDesk::new_with_wire(Arc::new(rt), false, move || {
        let mut github = Github::new(answers.clone(), seen_of_wire.clone());
        github.headers = headers.clone();
        Box::new(github)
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
pub(super) struct Rig {
    pub(super) d: CredentialDesk,
    pub(super) desk: Desk,
    seen: Arc<Mutex<Handed>>,
    pub(super) caller: std::thread::JoinHandle<()>,
}

impl Rig {
    /// One call, ended as the caller ends it, and the line closed.
    pub(super) fn call(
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
    pub(super) fn handed(&self) -> Handed {
        self.seen.lock().expect("one lock").clone()
    }

    /// One call ended at the answer a law asked for. A fall panics
    /// with the end it gave, every request the gate recorded with its
    /// decision and rule, and the words the rows took: a rig that says
    /// only Refused(Invalid) costs an hour each time, so the evidence
    /// rides the panic for good (tehas-app/tehas-factory#5533).
    pub(super) fn ended(&self, what: &str, got: Result<Item, Outcome>) -> Item {
        match got {
            Ok(item) => item,
            Err(why) => panic!("{what}: {why:?}; {}", self.witness()),
        }
    }

    /// The evidence of the last call, in one line: the gate records
    /// with their rules and the taken words (tehas-app/tehas-factory#5533).
    pub(super) fn witness(&self) -> String {
        self.d.witness()
    }
}

/// The App's facts, ended whole: the component answers the facts, the
/// installed list and the here; the host reads the account for itself,
/// and the end carries both (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_app_ends_on_the_component_s_facts_and_the_host_s_account() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig.ended(
        "the app ends",
        rig.call(Method::App, None, None, None, None),
    );
    let facts = cred::of_app(&got).expect("the caller reads the facts back");
    assert_eq!(
        facts.account.login.as_str(),
        BOT,
        "the account the host reads for itself, out of the rows its hops took"
    );
    assert!(
        facts.here,
        "the component saw the installation and says here"
    );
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

/// The end of one credential call whose request of `shape` the code host
/// refuses with `status` under `headers`, and the witness of the rig.
fn ended_refused(
    dir: &std::path::Path,
    method: Method,
    shape: &str,
    status: u16,
    headers: &[(&'static str, String)],
) -> (Result<Item, Outcome>, String) {
    let mut script = Script::whole();
    script.refused = vec![(shape.to_string(), status, headers.to_vec())];
    let rig = rig(dir, script);
    let coded = matches!(method, Method::SignedIn | Method::AppMade);
    let got = rig.call(
        method,
        (method == Method::Mint).then_some(p::Scope::Files),
        (method == Method::IsGroup).then(|| ORG.to_string()),
        coded.then(|| Secret::new(CODE.to_string())),
        (method == Method::SignedIn).then(|| "https://tehas.app/back".to_string()),
    );
    let last = rig.handed().pop().map(|(m, u, _)| format!("{m} {u}"));
    let told = format!("last asked {last:?}; {}", rig.witness());
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
    (got, told)
}

/// The headers of a used-up limit that ends at `reset`, as GitHub gives them.
fn used_up(reset: i64) -> [(&'static str, String); 2] {
    [
        ("x-ratelimit-remaining", "0".to_string()),
        ("x-ratelimit-reset", reset.to_string()),
    ]
}

/// A used-up limit that a question of a credential call meets ends the call
/// as that limit, with the time GitHub gave: the component says the limit and
/// the host reads its time, at the mint and at each question of the setup of a
/// new app. Every question is asked before the law speaks, and it names each
/// that ends in another way. The sign-in has a law of its own below.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn a_used_up_limit_ends_every_credential_call_with_its_time() {
    let dir = staged();
    // The shapes the rig itself scripts, each by the end of its path.
    let table = Script::whole().table_at(REPO);
    let shape = |end: &str| {
        let named = table.keys().find(|k| k.ends_with(end));
        named.expect("the rig scripts it").as_str()
    };
    let here = shape("/installation");
    let reset = now_secs() + 1_800;
    let mut wrong = Vec::new();
    for (method, shape) in [
        (Method::Mint, here),
        (Method::Mint, shape("/access_tokens")),
        (Method::IsGroup, &format!("GET /users/{ORG}")),
        (Method::AppMade, shape("/conversions")),
        (Method::App, "GET /app"),
        (Method::App, &format!("GET /users/{BOT}")),
        (Method::App, "GET /app/installations"),
        (Method::App, here),
    ] {
        for status in [403, 429] {
            let (got, told) = ended_refused(&dir, method, shape, status, &used_up(reset));
            if !matches!(&got, Err(Outcome::Spent { until, .. }) if until.secs() == reset) {
                wrong.push(format!(
                    "{} at {shape}, {status}: {got:?}; {told}",
                    method.word()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A sign-in asks for the exchange of its code and then who the person is. A
/// limit that either meets is not told as one, and no end says that nothing
/// was sent: the code may be spent. The plugin says so; the host, whose row
/// took nothing of the answer, ends the call unread.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn a_used_up_limit_at_the_exchange_never_calls_the_code_unspent() {
    let dir = staged();
    for shape in ["POST /login/oauth/access_token", "GET /user"] {
        let (verb, path) = shape.split_once(' ').expect("a verb and a path");
        for status in [403, 429] {
            let limit = used_up(now_secs() + 1_800);
            let (got, told) = ended_refused(&dir, Method::SignedIn, shape, status, &limit);
            assert!(
                told.starts_with(&format!("last asked Some(\"{verb} https://"))
                    && told.contains(&format!("{path}\"); the gate")),
                "{status}: {shape} was not the last question: {got:?}; {told}"
            );
            let may_be_spent = matches!(
                got,
                Err(Outcome::Unread(_)
                    | Outcome::Unavailable {
                        sent: p::Sent::Maybe,
                        ..
                    })
            );
            assert!(may_be_spent, "{shape}, {status}: {got:?}; {told}");
        }
    }
}

/// The installed list of the App, answered as GitHub answers it: a
/// list of one installation, not an object. The shipped row holds no
/// answer part, so the list ends the call no unread: the row records
/// itself answered, shows the list whole, and the App ends with the
/// component's facts (tehas-app/tehas-factory#5533). The empty list
/// stands in the standing script and rides the law above.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_installed_list_answer_ends_the_app_not_unread() {
    let dir = staged();
    let mut script = Script::whole();
    script.installations = format!(
        r#"[{{"id":{GRANT},"account":{{"id":7,"login":"{ORG}","type":"Organization"}},"repository_selection":"all"}}]"#
    );
    let rig = rig(&dir, script);
    let got = rig.call(Method::App, None, None, None, None);
    if let Err(Outcome::Unread(why)) = &got {
        panic!(
            "a list answer of the row that takes nothing is no unread of {why:?}; {}",
            rig.witness()
        );
    }
    let got = rig.ended("the app ends over a list answer", got);
    let facts = cred::of_app(&got).expect("the caller reads the facts back");
    assert_eq!(
        facts.account.login.as_str(),
        BOT,
        "the account the host reads for itself rides the list answer too"
    );
    let seen = rig.handed();
    assert!(
        seen.iter()
            .any(|(m, u, _)| m == "GET" && u.ends_with("/app/installations")),
        "the installed list row went out: {seen:?}"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The group question ends as the component answers it: true for an
/// organisation, false for a person, not there where the code host
/// knows no such account. The host proves nothing of its own there.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_group_answer_is_the_component_s() {
    let dir = staged();
    let group = |script: Script, want: Result<Item, Outcome>| {
        let rig = rig(&dir, script);
        let got = rig.call(Method::IsGroup, None, Some(ORG.to_string()), None, None);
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
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_mint_ends_whole_on_the_answer_as_github_gives_it() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let secs = now_secs();
    let got = rig.ended(
        "the mint ends",
        rig.call(Method::Mint, Some(p::Scope::Files), None, None, None),
    );
    let minted = cred::of_mint(&got).expect("the caller reads the mint back");
    assert_eq!(minted.token.secret.expose(), "ghs_m1nt-t0k3n");
    assert!(
        minted.token.until.secs() > secs,
        "the token ends after now, at the end the answer named"
    );
    assert_eq!(minted.project.as_str(), REPO);
    assert_eq!(
        minted.id.as_str(),
        "9001",
        "the id rides the list the request named"
    );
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

/// A project whose name begins with a dot, as `.github`, or ends in
/// `.lock` gets its token through the shipped entry: the entry's
/// installation row and its four other rows that put the project's name
/// in a path type that name as a file name, which takes both, since the
/// GitHub plugin v2.0.1. They typed it as a tag before, and git's rules
/// for a tag refuse both, so such a project got no token
/// (tehas-app/tehas-plugin-github#310).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn a_project_named_like_dot_github_gets_its_token_through_the_shipped_entry() {
    let dir = staged();
    for repo in ["tehas-app/.github", "tehas-app/x.lock"] {
        let rig = rig_at(&dir, Script::whole_at(repo), tree_reach(), repo);
        let got = rig.ended(
            &format!("the mint of {repo} ends"),
            rig.call(Method::Mint, Some(p::Scope::Files), None, None, None),
        );
        let minted = cred::of_mint(&got).expect("the caller reads the mint back");
        assert_eq!(
            minted.project.as_str(),
            repo,
            "the project is the instance's"
        );
        assert_eq!(minted.token.secret.expose(), "ghs_m1nt-t0k3n");
        let seen = rig.handed();
        assert!(
            seen.iter()
                .any(|(m, u, _)| m == "GET" && u.ends_with(&format!("{repo}/installation"))),
            "the installation row of {repo} went out: {seen:?}"
        );
        drop(rig.d);
        drop(rig.desk);
        let _ = rig.caller.join();
    }
}

/// The equal that does not hold takes nothing. The rig first mints
/// well — the very script, every member whole, the end read back as
/// the caller reads it — and only then is the one word the equal
/// proves changed, `repository_selection` answering another selection
/// than the row names. The mint that ended whole must end unread on
/// that one word alone: a law that only sees the unread could not
/// tell the equal from any other fault of the mint, and this one can
/// (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_equal_that_refuses_ends_the_mint_unread() {
    let dir = staged();
    // First: the same rig mints well, whole.
    let well = rig(&dir, Script::whole());
    let got = well.ended(
        "the rig mints well before any word of it is broken",
        well.call(Method::Mint, Some(p::Scope::Files), None, None, None),
    );
    let minted = cred::of_mint(&got).expect("the caller reads the mint back");
    assert_eq!(minted.token.secret.expose(), "ghs_m1nt-t0k3n");
    drop(well.d);
    drop(well.desk);
    let _ = well.caller.join();
    // Then: one word, the selection the equal proves, answers another.
    let rig = rig(
        &dir,
        Script {
            token: format!(
                r#"{{"token":"ghs_m1nt-t0k3n","expires_at":"{}","permissions":{{"contents":"read","metadata":"read"}},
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
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_sign_in_ends_with_the_person_behind_their_token() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let secs = now_secs();
    let got = rig.ended(
        "the sign-in ends",
        rig.call(
            Method::SignedIn,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            Some("https://tehas.app/back".to_string()),
        ),
    );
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
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_made_app_ends_with_its_key_and_its_client() {
    let dir = staged();
    let rig = rig(&dir, Script::whole());
    let got = rig.ended(
        "the made app ends",
        rig.call(
            Method::AppMade,
            None,
            None,
            Some(Secret::new(CODE.to_string())),
            None,
        ),
    );
    let made = cred::of_app_made(&got).expect("the caller reads the app back");
    assert_eq!(
        made.app, "500",
        "the id the row took as a number ends as text"
    );
    assert_eq!(made.login.as_str(), "tehas-new");
    assert!(made
        .key
        .expose()
        .starts_with("-----BEGIN RSA PRIVATE KEY-----"));
    let client = made.client.expect("the answer carried the client");
    assert_eq!(client.id, "Iv1.abc123");
    assert_eq!(client.secret.expose(), "s3cr3t-v4lu3");
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The two calls the component makes through the gateway, the group
/// question and the making of an App, end as the host's own three do:
/// forbidden with its cause where the App is not installed or may not do
/// this, and unavailable with its cause at every other word.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_group_and_the_made_app_end_forbidden_on_the_two_refusals_alone() {
    let dir = staged();
    let held = Held::Rig {
        reach: Box::new(tree_reach()),
    };
    let wasm = dir.join("adapter.wasm");
    let rt = Arc::new(Runtime::open_held(&wasm, "i", &[], Some(REPO), held).expect("it starts"));
    for method in [Method::IsGroup, Method::AppMade] {
        let args = Args {
            scope: None,
            name: Some(ORG.to_string()),
            code: Some(Secret::new(CODE)),
            back: None,
        };
        for (word, outcome, cause) in gateway_words() {
            let headers = [("tehas-upstream-error", word)];
            let refused = Act::Answer(answer_bytes(UNSERVED, &headers, b"planted"));
            let fake = fake(A, vec![refused]);
            let up = upstream_on(fake.port, &["upstream-a"], "client-long", today);
            let way = Some(Way::Upstream(up));
            let d = Arc::new(CredentialDesk::new(rt.clone(), way, false));
            let socks = temp();
            let _share = serve_credentials(&socks, &d);
            assert_eq!(
                raw_end(&socks, Socket::Cycle, method, &args),
                End::Outcome(outcome, Some(cause.to_string())),
                "{}: {word}: {}",
                method.word(),
                d.witness()
            );
            assert_eq!(fake.accepts(), 1, "{}: {word}: asked once", method.word());
        }
    }
}

/// The silent plugin, told (tehas-app/tehas-factory#5533): when the
/// component answers a call the host reads without asking the wire one
/// thing, no row could have taken a word, and the call ends with the
/// word the export itself gave, or the hosts refusal of a request
/// never made, and never as an unread answer that sends the reader to
/// the rows. Where the component does ask the wire, as the wired
/// release does, this law asks nothing of the end and only holds that
/// the hosts own word stands aside: the hand of the wire names which
/// world the law stands in.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn a_host_read_call_that_asked_nothing_ends_told_never_unread() {
    let dir = staged();
    for (method, code, back) in [
        (Method::Mint, None, None),
        (
            Method::SignedIn,
            Some(Secret::new(CODE.to_string())),
            Some("https://tehas.app/back".to_string()),
        ),
        (Method::AppMade, Some(Secret::new(CODE.to_string())), None),
    ] {
        let rig = rig(&dir, Script::whole());
        let scope = matches!(method, Method::Mint).then_some(p::Scope::Files);
        let ended = rig.call(method, scope, None, code, back);
        if rig.handed().is_empty() {
            // The silent world: the word is the exports own where it
            // gave one, the hosts refusal of a request never made
            // where it gave none. Either way a refusal, never an
            // unread answer.
            assert!(
                matches!(ended, Err(Outcome::Refused(_))),
                "a host-read call whose plugin asked nothing ends with a clear word, never unread: {}",
                method.word(),
            );
        } else {
            assert!(
                !matches!(ended, Err(Outcome::Refused(p::Refusal::ReadOnly))),
                "the word of the silent plugin stands aside once the component asked the wire: {}",
                method.word(),
            );
        }
        drop(rig.d);
        drop(rig.desk);
        let _ = rig.caller.join();
    }
}

/// A request the gate refused ends as the refusal the plugin reports,
/// never as an unread answer (tehas-app/tehas-factory#5533). The mint,
/// the sign-in and the made App each walk the world where the code
/// host answers one row of the call with a redirect the gate follows
/// and refuses: the row never answers, no word of it is taken, the
/// record names the refusal, and the export tells its own word at the
/// end, the hosts reading standing aside before it. The wired plugin
/// answers a row whose hop was refused with its own word of a server
/// it may still have reached: the end is that clear word, never the
/// unread that sends the reader to rows that never answered.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn a_request_the_gate_refused_ends_as_the_plugin_reports_not_unread() {
    let dir = staged();
    let code = || Some(Secret::new(CODE.to_string()));
    let back = || Some("https://tehas.app/back".to_string());
    const NOWHERE: &str = "https://stranger.invalid/gone";
    // (1) The mint: the code host redirects the installation row, the
    // gate follows the location and refuses it, no word is taken, and
    // the export tells.
    {
        let mut script = Script::whole();
        script.redirect.push((
            format!("GET /repos/{REPO}/installation"),
            NOWHERE.to_string(),
        ));
        let rig = rig(&dir, script);
        let ended = rig.call(Method::Mint, Some(p::Scope::Files), None, None, None);
        assert!(
        matches!(ended, Err(Outcome::Unavailable { .. })),
        "a mint whose row the gate refused ends as the clear word the plugin reports, never unread: gave {ended:?}; {}",
        rig.witness(),
    );
        assert!(
            rig.witness().contains("Refused"),
            "the gate record names the refusal the redirect drew: {}",
            rig.witness(),
        );
        drop(rig.d);
        drop(rig.desk);
        let _ = rig.caller.join();
    }
    // (2) The sign-in: the code host redirects the exchange.
    {
        let mut script = Script::whole();
        script.redirect.push((
            "POST /login/oauth/access_token".to_string(),
            NOWHERE.to_string(),
        ));
        let rig = rig(&dir, script);
        let ended = rig.call(Method::SignedIn, None, None, code(), back());
        assert!(
        matches!(ended, Err(Outcome::Unavailable { .. })),
        "a sign-in whose exchange the gate refused ends as the clear word the plugin reports, never unread: gave {ended:?}; {}",
        rig.witness(),
    );
        assert!(
            rig.witness().contains("Refused"),
            "the gate record names the refusal the redirect drew: {}",
            rig.witness(),
        );
        drop(rig.d);
        drop(rig.desk);
        let _ = rig.caller.join();
    }
    // (3) The made App: the code host redirects the conversions row.
    {
        let mut script = Script::whole();
        script.redirect.push((
            format!("POST /app-manifests/{CODE}/conversions"),
            NOWHERE.to_string(),
        ));
        let rig = rig(&dir, script);
        let ended = rig.call(Method::AppMade, None, None, code(), None);
        assert!(
        matches!(ended, Err(Outcome::Unavailable { .. })),
        "a made App whose row the gate refused ends as the clear word the plugin reports, never unread: gave {ended:?}; {}",
        rig.witness(),
    );
        drop(rig.d);
        drop(rig.desk);
        let _ = rig.caller.join();
    }
}

/// Where the code host knows no installation of this instance's
/// repository the call ends installed nowhere: the component saw the
/// 404 of the whole answer and says so, and the end is not a fault.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn no_installation_ends_the_app_installed_nowhere() {
    let dir = staged();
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
    assert!(
        !facts.here,
        "the App stands installed nowhere, not as a fault"
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The App account is the bot's and it must prove both of its words.
/// An installed App whose bot row speaks a login and no id is an
/// answer the host cannot read: the end is unread, never an account
/// guessed from the slug of the App (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_app_installed_here_is_unread_when_the_bots_row_proves_no_id() {
    let dir = staged();
    let rig = rig(
        &dir,
        Script {
            bot: format!(r#"{{"login":"{BOT}","type":"Bot"}}"#),
            ..Script::whole()
        },
    );
    let ended = rig.call(Method::App, None, None, None, None);
    assert!(
        matches!(ended, Err(Outcome::Unread(p::Unread::Inconsistent))),
        "a bot row that proves no id leaves the installed App unread, never guessed: gave {ended:?}; {}",
        rig.witness(),
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The same stand where nothing stands installed: the here of none
/// tells the rest nothing, and a plugin that leaves the bot row out
/// must not have the slug of the App taken for the account of the
/// call (tehas-app/tehas-factory#5533).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_app_installed_nowhere_is_unread_when_the_bots_row_proves_no_id() {
    let dir = staged();
    let rig = rig(
        &dir,
        Script {
            installation: None,
            bot: format!(r#"{{"login":"{BOT}","type":"Bot"}}"#),
            ..Script::whole()
        },
    );
    let ended = rig.call(Method::App, None, None, None, None);
    assert!(
        matches!(ended, Err(Outcome::Unread(p::Unread::Inconsistent))),
        "nowhere installed is no leave-out: a bot row without its id leaves the call unread: gave {ended:?}; {}",
        rig.witness(),
    );
    drop(rig.d);
    drop(rig.desk);
    let _ = rig.caller.join();
}

/// The run of the standing call: its end, the requests the wire was
/// handed, and the token and class the gate attached to each.
struct StandingRun {
    got: Result<p::Standing, p::Outcome>,
    handed: Handed,
    tokens: Vec<(String, Option<String>, Credential)>,
}

/// The standing pair of the round law: the account row of the entry,
/// armed by the caller's own argument, with the permission row of the
/// instance's project beside it under the standing port method alone
/// (tehas-app/tehas-factory#5243).
fn standing_pair_reach() -> tehas_ports::Reach {
    let mut reach = tree_reach();
    // The pair goes whole: the entry's own standing rows come out and
    // the rig's two go in, so no law plans against a row it did not write.
    let mut account = reach
        .exact
        .iter()
        .find(|r| r.is_standing() && r.vars.contains_key("id"))
        .cloned()
        .expect("the entry carries the account row of the pair");
    account
        .vars
        .get_mut("id")
        .expect("the account row names its id")
        .source = p::Source::Argument;
    reach.exact.retain(|r| !r.is_standing());
    reach.exact.push(account);
    let permission: p::Exact = serde_json::from_value(serde_json::json!({
        "origin": "api",
        "method": "GET",
        "path": "/repos/{owner}/{name}/collaborators/{account-login}/permission",
        "vars": {
            "owner": {"ty": "login", "source": "instance"},
            "name": {"ty": "filename", "source": "instance"},
            "account-login": {"ty": "login", "source": "taken"}
        },
        "keys": {},
        "body": null,
        "credential": "factory",
        "methods": ["identity.standing"],
        "answer": {
            "take": {
                "level": ["role_name"],
                "account-id": ["user", "id"],
                "account-login": ["user", "login"]
            },
            "standings": {"read": "read", "admin": "admin"}
        }
    }))
    .expect("the permission row reads");
    reach.exact.push(permission);
    reach
}

/// The standing call through the host's own entry: the staged component
/// mounted over the script's wire as the credential desk mounts it,
/// the desk's opening carrying the factory token both requests of the
/// pair must ride, and the identity handle asking the standing of the
/// id it carries (tehas-app/tehas-factory#5243).
fn standing_call(dir: &std::path::Path, script: Script) -> StandingRun {
    let rt = Arc::new(
        Runtime::open_held(
            &dir.join("adapter.wasm"),
            "i",
            &[],
            Some(REPO),
            Held::Rig {
                reach: Box::new(standing_pair_reach()),
            },
        )
        .expect("the engine starts"),
    );
    assert!(
        rt.held().is_none(),
        "the published component starts the host under the rig's entry: {:?}",
        rt.held()
    );
    assert!(rt.table.is_some(), "the rig's table loaded");
    let seen: Arc<Mutex<Handed>> = Arc::new(Mutex::new(Vec::new()));
    let tokens: TokenLog = Arc::new(Mutex::new(Vec::new()));
    let answers = script.table_at(REPO);
    let desk = Desk::new(limits().renew);
    // The factory token the pair must ride: the gate asks the keys of
    // the desk, and the desk hands out the token its call carried.
    desk.open(
        1,
        Some((
            7,
            Token::new(
                Secret::new("factory-rig-token"),
                At::new(now_secs() + 3_600),
            ),
        )),
        None,
        None,
        Stamp::default(),
        None,
    );
    let data = Data::with_wire(
        &rt.plugin,
        &rt.instance,
        Vec::new(),
        rt.table.clone(),
        Box::new(Github::with_tokens(answers, seen.clone(), tokens.clone())),
        &rt.site_hosts,
        desk.clone(),
    )
    .expect("the pass starts");
    let adapter = mount(&rt, data, &desk).expect("the component answers the world");
    let mut handle = p::Site::identity(
        &adapter,
        &p::Actor::Ours(p::Scope::Full),
        p::Caller::new("law.standing"),
    )
    .expect("the identity handle opens");
    let got = p::Identity::standing(&mut *handle, &p::AccountId::new(STANDING_ID));
    let handed = seen.lock().expect("one lock").clone();
    let tokens = tokens.lock().expect("one lock").clone();
    StandingRun {
        got,
        handed,
        tokens,
    }
}

/// The round law of the standing read over the staged release: from
/// the standing caller through the host's entry to both requests and
/// back, the factory token on both, the asked id on the caller's own
/// argument in the account place, the login the account answer took in
/// the permission place, and an end that reads the pair
/// (tehas-app/tehas-factory#5243).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_standing_call_goes_whole_under_the_factory_token() {
    let dir = staged();
    let run = standing_call(&dir, Script::whole());
    assert_eq!(
        run.handed.len(),
        2,
        "the pair of the entry went out, each once: {:?}",
        run.handed
    );
    assert!(
        run.handed[0].1.ends_with(&format!("/user/{STANDING_ID}")),
        "the id on the caller's own argument fills the account row: {:?}",
        run.handed[0].1
    );
    assert!(
        run.handed[1].1.ends_with(&format!(
            "/repos/{REPO}/collaborators/{ASKED_LOGIN}/permission"
        )),
        "the login the account answer took fills the permission row: {:?}",
        run.handed[1].1
    );
    assert_eq!(run.tokens.len(), 2, "one token record per request");
    for (url, secret, class) in &run.tokens {
        assert_eq!(
            *class,
            Credential::Factory,
            "the {url} row is of the factory class"
        );
        assert_eq!(
            secret.as_deref(),
            Some("factory-rig-token"),
            "the {url} request went out under the factory's token"
        );
    }
    assert_eq!(
        run.got,
        Ok(p::Standing::Admin),
        "the pair ends the admin standing the rows read: gave {:?}",
        run.got
    );
}

/// The account GitHub does not know: the user answer is a 404, the pair
/// reads no standing for anyone, and the ask ends refused, never as
/// the standing of a nobody
/// (tehas-app/tehas-factory#5243).
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn an_account_github_does_not_know_is_refused() {
    let dir = staged();
    let run = standing_call(
        &dir,
        Script {
            standing_account: None,
            ..Script::whole()
        },
    );
    assert!(
        matches!(run.got, Err(p::Outcome::NotFound)),
        "a 404 on the user answer ends the ask refused, not as the standing of a nobody: gave {:?}",
        run.got
    );
    assert_eq!(
        run.handed.len(),
        1,
        "the account read asked and the permission read never went: {:?}",
        run.handed
    );
}
