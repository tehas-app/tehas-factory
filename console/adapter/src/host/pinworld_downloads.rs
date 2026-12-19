//! The laws that read the published files of the pin (10.2,
//! tehas-app/tehas-factory#5557): the route table and the operations the
//! pinned adapter's release carries, beside the release's own entry. The
//! pin-world step fetches the release, holds it to the pin's digests and
//! names the staging directory in `TEHAS_PINWORLD_DIR`; without that word
//! these laws stand aside, as no published files are on hand. With the
//! word set, a missing file falls the law: silence is what hid the
//! downloads from every law, and stands hid no longer. The table these
//! laws walk is the production load's own (`Runtime::open_held` beside
//! the pin and the default entries), so what they see is what the host
//! serves, row for row.
//!
//! What they walk for each download row the release ships: the first
//! request leaves on the row's host with the row's method, the row's
//! accept and the credential the row names and no other; a signed
//! redirect of the supplier is followed onward with no credential of its
//! own; and the bytes of the answer reach the caller's writer, at most
//! the size the row expects of them. A row of no credential that stands
//! on the factory's host of a call sends nothing while no token stands:
//! it fails closed, with nothing on the wire. Once, the same walk runs
//! behind a gateway: the request leaves under the credential its row
//! names, and the gateway is handed that word alone.

use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Incoming, Keys, Outgoing, Stamp, Wire};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::shim::Sinks;
use tehas_ports::{At, Scope, Secret, Token};

use super::table_tests::given;
use super::{limits, now_secs, Data, Held, Runtime, COMPONENT_PIN, DEFAULT_ENTRIES};

/// The instance these laws stand on: the words the table fills its rows
/// with, and the one no request may turn into another.
const REPOSITORY: &str = "acme/widget";

/// The staging directory the pin-world step names, None where it names
/// none: without it these laws stand aside.
fn pinworld() -> Option<PathBuf> {
    std::env::var("TEHAS_PINWORLD_DIR").ok().map(PathBuf::from)
}

/// One download row of the published table, and the port method of the
/// published map that names it.
struct Row {
    operation: String,
    origin: String,
    path: String,
    accept: String,
    size: u64,
    /// The credential word the row itself names.
    class: String,
    method: String,
    /// Each adapter-given variable with its ty word.
    vars: Vec<(String, String)>,
    /// The names of the row's instance-given variables, the words only
    /// the host may give.
    host_vars: Vec<String>,
}

/// The published bytes read whole, or the law falls: the word is set, so
/// the step promises the files, and a missing one is the fault to name.
fn published(dir: &Path) -> (Vec<Row>, Vec<(String, String)>) {
    let read = |name: &str| -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_else(|why| {
            panic!("TEHAS_PINWORLD_DIR is set and {name} does not read: {why}")
        })
    };
    let routes: Value =
        serde_json::from_str(&read("dist/routes.json")).expect("the published routes are JSON");
    let all: Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the shipped defaults are JSON");
    let hosts = all["entries"][0]["entry"]["origins"]
        .as_array()
        .expect("the shipped entry names its origins")
        .iter()
        .map(|o| {
            (
                o["id"].as_str().expect("an origin id").to_string(),
                o["host"].as_str().expect("an origin host").to_string(),
            )
        })
        .collect::<Vec<_>>();
    let methods = routes["methods"]
        .as_object()
        .expect("the published table names its methods");
    let mut rows = Vec::new();
    for r in routes["routes"].as_array().expect("the published routes") {
        if r["kind"].as_str() != Some("sink") {
            continue;
        }
        let operation = r["operation"].as_str().expect("a row's name").to_string();
        let method = methods
            .iter()
            .find(|(_, m)| {
                m["operations"]
                    .as_array()
                    .is_some_and(|o| o.iter().any(|x| x.as_str() == Some(operation.as_str())))
            })
            .map(|(name, _)| name.clone())
            .expect("every published download row stands under a method");
        rows.push(Row {
            operation,
            origin: r["origin"].as_str().expect("a row's origin").to_string(),
            path: r["path"].as_str().expect("a row's path").to_string(),
            accept: r["accept"].as_str().expect("a row's accept").to_string(),
            size: r["expect_size"]
                .as_str()
                .expect("a row's size")
                .parse()
                .expect("a size word"),
            class: r["credential"]
                .as_str()
                .expect("a row's credential")
                .to_string(),
            method,
            vars: r["variables"]
                .as_array()
                .expect("a row's variables")
                .iter()
                .filter(|v| v["source"].as_str() == Some("adapter"))
                .map(|v| {
                    (
                        v["name"].as_str().expect("a variable's name").to_string(),
                        v["ty"].as_str().expect("a variable's ty").to_string(),
                    )
                })
                .collect(),
            host_vars: r["variables"]
                .as_array()
                .expect("a row's variables")
                .iter()
                .filter(|v| v["source"].as_str() == Some("instance"))
                .map(|v| v["name"].as_str().expect("a variable's name").to_string())
                .collect(),
        });
    }
    (rows, hosts)
}

/// A full commit digest of lower case hex: what a `sha` row asks its
/// word to be, forty of it, or the fill rules send the request home
/// before the law ever reaches the row it came to read.
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// The word a planted value of ty `ty` takes: a plain number for a
/// number, a plain figure for a big id, a whole commit digest for a
/// sha, letters for the rest.
fn planted(ty: &str) -> &'static str {
    if ty == "number" {
        "7"
    } else if ty == "bigid" {
        "4711"
    } else if ty == "sha" {
        SHA
    } else {
        "abc123"
    }
}

/// The request of row `row`: its template, its args, and an accept the
/// host must replace with the row's own.
fn ask(row: &Row) -> wh::Outbound {
    wh::Outbound {
        origin: row.origin.clone(),
        method: "GET".to_string(),
        path: row.path.clone(),
        args: row
            .vars
            .iter()
            .map(|(n, t)| (n.clone(), planted(t).to_string()))
            .collect(),
        query: Vec::new(),
        headers: vec![("accept".to_string(), "text/plain".to_string())],
        body: None,
    }
}

/// The concrete path `row` takes once filled: the instance's words for
/// its own variables, the planted values for the adapter's.
fn filled_path(row: &Row) -> String {
    let (owner, name) = REPOSITORY.split_once('/').expect("owner/name");
    let mut out = row.path.clone();
    for (word, value) in [("{owner}", owner), ("{name}", name), ("{repo}", name)] {
        out = out.replace(word, value);
    }
    for (var, ty) in &row.vars {
        out = out.replace(&format!("{{{var}}}"), planted(ty));
    }
    out
}

/// The args of row: each adapter variable with its planted word. The
/// planted words are constants, so the rows stand on statics alone.
fn args_of(row: &Row) -> Vec<(&'static str, &'static [&'static str])> {
    row.vars
        .iter()
        .map(|(n, t)| {
            let name: &'static str = match n.as_str() {
                "asset" => "asset",
                "file" => "file",
                "name" => "name",
                "no" => "no",
                "id" => "id",
                "uid" => "uid",
                "sha" => "sha",
                "ref" => "ref",
                "at" => "at",
                _ => "other",
            };
            (name, planted_values(t))
        })
        .collect()
}

/// The single planted word of ty `ty` as a standing list, so the args of
/// a row need no temporary to borrow. The words are the very ones
/// `planted` gives, read from it so the two paths of a row fill alike.
fn planted_values(ty: &str) -> &'static [&'static str] {
    if ty == "number" {
        &["7"]
    } else if ty == "bigid" {
        &["4711"]
    } else if ty == "sha" {
        &[SHA]
    } else {
        &["abc123"]
    }
}

/// What one request of a law's wire was handed.
#[derive(Clone, Debug)]
struct Saw {
    url: String,
    accept: Option<String>,
    /// The secret of the token the gate handed the wire, None where it
    /// handed none.
    credential: Option<String>,
    class: Credential,
}

/// One scripted answer of the wire below: its status, its headers and
/// its body.
type Script = (u16, Vec<(String, String)>, Vec<u8>);

/// A wire of scripted answers, keeping every request it was handed.
struct Scripted {
    answers: Mutex<VecDeque<Script>>,
    seen: Mutex<Vec<Saw>>,
    up: bool,
}

impl Scripted {
    fn seen(&self) -> Vec<Saw> {
        self.seen.lock().expect("one lock").clone()
    }

    /// One answer off the script, and its keeping: the wire path and the
    /// shared handle path ask the same body.
    fn answer(&self, out: &Outgoing<'_>) -> Result<Incoming, tehas_adapter_api::http::wire::Fault> {
        let (status, headers, body) = self
            .answers
            .lock()
            .expect("one lock")
            .pop_front()
            .expect("the law scripted every answer");
        self.seen.lock().expect("one lock").push(Saw {
            url: out.url.to_string(),
            accept: out
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("accept"))
                .map(|(_, v)| v.clone()),
            credential: out.credential.map(|t| t.secret.expose().to_string()),
            class: out.class,
        });
        Ok(Incoming {
            status,
            headers,
            body,
            peer: None,
        })
    }
}

impl Wire for Scripted {
    fn send(
        &mut self,
        out: &Outgoing<'_>,
    ) -> Result<Incoming, tehas_adapter_api::http::wire::Fault> {
        self.answer(out)
    }
    fn upstream(&self) -> bool {
        self.up
    }
}

/// The law's own handle of a shared scripted wire: the gate and the data
/// own this handle while the law reads the kept requests through the Arc
/// beside it. A local wrapper, for the orphan law lets no trait stand on
/// another crate's `Arc` directly.
struct Shared(Arc<Scripted>);

impl Wire for Shared {
    fn send(
        &mut self,
        out: &Outgoing<'_>,
    ) -> Result<Incoming, tehas_adapter_api::http::wire::Fault> {
        self.0.answer(out)
    }
    fn upstream(&self) -> bool {
        self.0.up
    }
}

/// The keys of the gateway law: a factory token that must never be
/// asked for, and the frame's words the upstream path reads.
struct LawKeys {
    asked: Mutex<Vec<String>>,
}

impl Keys for LawKeys {
    fn factory(&mut self, call: &str, _by: Instant) -> Option<Token> {
        self.asked.lock().expect("one lock").push(call.to_string());
        Some(Token::new(
            Secret::new("pin-token"),
            At::new(now_secs() + 3600),
        ))
    }
    fn secret_in(&self, bytes: &[u8]) -> bool {
        bytes.windows(9).any(|w| w == b"pin-token")
    }
    fn longest_secret(&self) -> usize {
        9
    }
    fn stamp(&self) -> Stamp {
        Stamp {
            request: Some([7u8; 16]),
            scope: Some(Scope::Read),
            resolved: hosts_of()
                .into_iter()
                .map(|(_, h)| (h, vec![std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)]))
                .collect(),
        }
    }
}

/// Every origin host of the shipped entry, for the stamp's addresses.
fn hosts_of() -> Vec<(String, String)> {
    let all: Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the shipped defaults are JSON");
    all["entries"][0]["entry"]["origins"]
        .as_array()
        .expect("the shipped entry names its origins")
        .iter()
        .map(|o| {
            (
                o["id"].as_str().expect("an origin id").to_string(),
                o["host"].as_str().expect("an origin host").to_string(),
            )
        })
        .collect()
}

/// The published table through the production hold, or the fall that
/// names why the published files do not answer.
fn published_table(dir: &Path) -> Arc<super::Table> {
    let rt = Runtime::open_held(
        &dir.join("adapter.wasm"),
        "i",
        &[],
        Some(REPOSITORY),
        Held::Pinned {
            pin: COMPONENT_PIN.to_string(),
            defaults: DEFAULT_ENTRIES.to_vec(),
        },
    )
    .expect("the published files open the host");
    if let Some(why) = rt.held() {
        panic!("the published files hold the adapter: {why}");
    }
    rt.table.expect("the published table loads")
}

/// Every download row the release ships goes the way the host begins
/// it: the first request leaves on its host, with its method, the accept
/// its row names in place of the one the request wore, and no credential
/// of anyone's, and the bytes of the answer reach the caller's writer. A
/// row that names the factory's credential on the factory's host sends
/// nothing while no token stands for it: it fails closed, with nothing
/// on the wire and nothing in the writer.
#[test]
fn every_shipped_download_row_leaves_bare_or_fails_closed() {
    let Some(dir) = pinworld() else { return };
    let (rows, hosts) = published(&dir);
    assert_eq!(rows.len(), 11, "the release ships eleven download rows");
    let table = published_table(&dir);
    let bytes: Vec<u8> = b"download-bytes".to_vec();
    for row in &rows {
        let host = hosts
            .iter()
            .find(|(id, _)| *id == row.origin)
            .map(|(_, h)| h.clone())
            .expect("the shipped entry names the row's origin");
        let answers = vec![(200u16, Vec::new(), bytes.clone())];
        let wire = Arc::new(Scripted {
            answers: Mutex::new(answers.into()),
            seen: Mutex::new(Vec::new()),
            up: false,
        });
        let mut d = Data::with_wire(
            "p",
            "i",
            Vec::new(),
            Some(table.clone()),
            Box::new(Shared(wire.clone())),
            &[],
            tehas_adapter_api::lend::Desk::new(limits().renew),
        )
        .expect("the data starts");
        let vals = args_of(row);
        let args = given(&vals);
        d.enter(Some((row.method.as_str(), &args)), At::new(now_secs() + 30));
        let mut into: Vec<u8> = Vec::new();
        let out = Sinks::request_sink(&mut d, ask(row), 4096, &mut into);
        let seen = wire.seen();
        if row.class == "factory" {
            assert!(
                out.is_err(),
                "the factory's own row sends nothing without its token"
            );
            assert!(seen.is_empty(), "nothing went out for {}", row.operation);
            assert!(
                into.is_empty(),
                "no file stands where the call failed closed"
            );
            continue;
        }
        assert!(
            out.is_ok(),
            "the download of {} leaves: {out:?}",
            row.operation
        );
        assert_eq!(into, bytes, "the bytes of the answer reach the writer");
        assert_eq!(seen.len(), 1, "one request serves the row");
        assert_eq!(
            seen[0].url,
            format!("https://{host}{}", filled_path(row)),
            "the request goes to the host and path of the row"
        );
        assert_eq!(
            seen[0].accept.as_deref(),
            Some(row.accept.as_str()),
            "the request leaves with the accept its row names, not the one it wore"
        );
        assert_eq!(
            seen[0].credential, None,
            "the row of no credential carries nobody's token"
        );
        assert_eq!(
            seen[0].class,
            Credential::None,
            "the hop stands of no credential"
        );
    }
}

/// The same walk once behind a gateway, for every shipped row: the
/// request leaves under the credential its row names, the gateway's wire
/// is handed that word alone, and no token crosses to the upstream, not
/// even for the rows of the factory's own host, where the upstream mints
/// its own. A public attachment is fetched there too, and the bytes of
/// every row reach the caller's writer.
#[test]
fn a_download_is_fetched_behind_a_gateway_under_the_word_its_row_names() {
    let Some(dir) = pinworld() else { return };
    let (rows, hosts) = published(&dir);
    let table = published_table(&dir);
    let bytes: Vec<u8> = b"gateway-bytes".to_vec();
    for row in &rows {
        let host = hosts
            .iter()
            .find(|(id, _)| *id == row.origin)
            .map(|(_, h)| h.clone())
            .expect("the shipped entry names the row's origin");
        // The two rows on the factory's host are answered with the
        // store's signed address, at the download row of the very same
        // call: the hop goes only to a route the method of the call
        // lists, and carries no credential of its own.
        let twin = if row.class == "factory" {
            let twin = rows
                .iter()
                .find(|t| t.origin != "api" && t.method == row.method && t.origin != row.origin)
                .expect("the call lists a download row of the store");
            Some(twin)
        } else {
            None
        };
        let answers = match &twin {
            None => vec![(200u16, Vec::new(), bytes.clone())],
            Some(twin) => {
                let twin_host = hosts
                    .iter()
                    .find(|(id, _)| *id == twin.origin)
                    .map(|(_, h)| h.clone())
                    .expect("the twin's origin stands in the entry");
                vec![
                    (
                        302,
                        vec![(
                            "location".to_string(),
                            format!(
                                "https://{twin_host}{}?Sig=abc123&Exp=4711",
                                filled_path(twin)
                            ),
                        )],
                        Vec::new(),
                    ),
                    (200, Vec::new(), bytes.clone()),
                ]
            }
        };
        let wire = Arc::new(Scripted {
            answers: Mutex::new(answers.into()),
            seen: Mutex::new(Vec::new()),
            up: true,
        });
        let keys = LawKeys {
            asked: Mutex::new(Vec::new()),
        };
        let grant = tehas_adapter_api::http::grant::Grant::with_reach(
            table.origins.clone(),
            &[],
            &[],
            table
                .reach
                .clone()
                .expect("the published entry holds a reach"),
        )
        .expect("the grant is made");
        let mut gate = Gate::new(
            "p",
            "i",
            Some(REPOSITORY),
            grant,
            limits(),
            Shared(wire.clone()),
            keys,
        );
        let vals = args_of(row);
        let args = given(&vals);
        let call = table
            .call(&row.method, &args)
            .expect("the published method is routed");
        gate.begin(call, Instant::now() + Duration::from_secs(30), None)
            .expect("the call begins");
        let mut into: Vec<u8> = Vec::new();
        let out = gate.request_sink(ask(row), row.size, &mut into);
        assert!(
            out.is_ok(),
            "behind the gateway the download leaves: {out:?}"
        );
        assert_eq!(into, bytes, "the bytes reach the writer behind the gateway");
        let seen = wire.seen();
        assert_eq!(
            seen.len(),
            if twin.is_some() { 2 } else { 1 },
            "one request serves the row, and the signed redirect one more"
        );
        assert_eq!(
            seen[0].url,
            format!("https://{host}{}", filled_path(row)),
            "the gateway takes the request to the host of the row"
        );
        assert_eq!(
            seen[0].class,
            if row.class == "factory" {
                Credential::Factory
            } else {
                Credential::None
            },
            "the gateway is handed the very class the row names"
        );
        assert_eq!(
            seen[0].credential, None,
            "no token of the factory crosses to the upstream"
        );
        if let Some(twin) = twin {
            let twin_host = hosts
                .iter()
                .find(|(id, _)| *id == twin.origin)
                .map(|(_, h)| h.clone())
                .expect("the twin's origin stands in the entry");
            let hop = &seen[1];
            assert_eq!(
                hop.url,
                format!(
                    "https://{twin_host}{}?Sig=abc123&Exp=4711",
                    filled_path(twin)
                ),
                "the signed hop goes to the download route the method lists"
            );
            assert_eq!(
                hop.credential, None,
                "the hop carries no credential of its own"
            );
        }
    }
}

/// The same walk on the direct road with the factory's token lent: every
/// factory row of the shipped files goes to its bytes, the token on its
/// first hop and on no other. The rows of the store's own host are
/// answered with the store's signed redirect, so their hop onto the
/// download host of the very same call wears no credential of anyone's;
/// a row of no credential wears none either, token though there is one
/// to lend. The words the request left on are the row's own host and
/// path, and the bytes of the answer reach the caller's writer.
#[test]
fn the_lent_token_rides_the_factory_rows_on_the_direct_road_and_no_further() {
    let Some(dir) = pinworld() else { return };
    let (rows, hosts) = published(&dir);
    let table = published_table(&dir);
    let bytes: Vec<u8> = b"lent-bytes".to_vec();
    let mut factory_walked = 0;
    for row in &rows {
        let twin = if row.class == "factory" {
            let twin = rows
                .iter()
                .find(|t| t.origin != "api" && t.method == row.method && t.origin != row.origin)
                .expect("the call lists a download row of the store");
            Some(twin)
        } else {
            None
        };
        let answers = match &twin {
            None => vec![(200u16, Vec::new(), bytes.clone())],
            Some(twin) => {
                let twin_host = hosts
                    .iter()
                    .find(|(id, _)| *id == twin.origin)
                    .map(|(_, h)| h.clone())
                    .expect("the twin's origin stands in the entry");
                vec![
                    (
                        302,
                        vec![(
                            "location".to_string(),
                            format!(
                                "https://{twin_host}{}?Sig=abc123&Exp=4711",
                                filled_path(twin)
                            ),
                        )],
                        Vec::new(),
                    ),
                    (200, Vec::new(), bytes.clone()),
                ]
            }
        };
        let wire = Arc::new(Scripted {
            answers: Mutex::new(answers.into()),
            seen: Mutex::new(Vec::new()),
            up: false,
        });
        let keys = LawKeys {
            asked: Mutex::new(Vec::new()),
        };
        let grant = tehas_adapter_api::http::grant::Grant::with_reach(
            table.origins.clone(),
            &[],
            &[],
            table
                .reach
                .clone()
                .expect("the published entry holds a reach"),
        )
        .expect("the grant is made");
        let mut gate = Gate::new(
            "p",
            "i",
            Some(REPOSITORY),
            grant,
            limits(),
            Shared(wire.clone()),
            keys,
        );
        let vals = args_of(row);
        let args = given(&vals);
        let call = table
            .call(&row.method, &args)
            .expect("the published method is routed");
        gate.begin(call, Instant::now() + Duration::from_secs(30), None)
            .expect("the call begins");
        let mut into: Vec<u8> = Vec::new();
        let out = gate.request_sink(ask(row), row.size, &mut into);
        assert!(
            out.is_ok(),
            "on the direct road the download leaves: {out:?}"
        );
        assert_eq!(into, bytes, "the bytes reach the writer on the direct road");
        let seen = wire.seen();
        assert_eq!(
            seen.len(),
            if twin.is_some() { 2 } else { 1 },
            "one request serves the row, and the signed redirect one more"
        );
        if row.class == "factory" {
            factory_walked += 1;
            assert_eq!(
                seen[0].credential.as_deref(),
                Some("pin-token"),
                "the factory row of {} leaves under the very token its row names",
                row.operation
            );
        } else {
            assert_eq!(
                seen[0].credential, None,
                "a row of no credential takes nobody's token though one stands lent"
            );
        }
        if twin.is_some() {
            assert_eq!(
                seen[1].credential, None,
                "the signed hop of {} wears no credential of anyone's",
                row.operation
            );
        }
    }
    assert_eq!(
        factory_walked, 6,
        "the release ships six factory rows and all six went"
    );
}

/// The shipped rows that stand on instance words refuse a foreign owner
/// and name, direct and behind a gateway alike: the request that gives
/// what the host alone fills is refused before a byte leaves, for the
/// instance's words are the host's to give and no request turns them
/// into another's (10.2, the one instance these laws stand on).
#[test]
fn a_foreign_owner_and_name_is_refused_on_the_shipped_rows_direct_and_behind_a_gateway() {
    let Some(dir) = pinworld() else { return };
    let (rows, _) = published(&dir);
    let table = published_table(&dir);
    let mut walked = 0;
    for row in &rows {
        if row.host_vars.is_empty() {
            continue;
        }
        walked += 1;
        let vals = args_of(row);
        let args = given(&vals);
        let ask_foreign = || {
            let mut ask = ask(row);
            for name in &row.host_vars {
                ask.args.push((name.clone(), "not-mine".to_string()));
            }
            ask
        };
        // Direct: the host's own request path, nothing scripted to
        // answer, for nothing may go out.
        let wire = Arc::new(Scripted {
            answers: Mutex::new(VecDeque::new()),
            seen: Mutex::new(Vec::new()),
            up: false,
        });
        let mut d = Data::with_wire(
            "p",
            "i",
            Vec::new(),
            Some(table.clone()),
            Box::new(Shared(wire.clone())),
            &[],
            tehas_adapter_api::lend::Desk::new(limits().renew),
        )
        .expect("the data starts");
        d.enter(Some((row.method.as_str(), &args)), At::new(now_secs() + 30));
        let mut into: Vec<u8> = Vec::new();
        let out = Sinks::request_sink(&mut d, ask_foreign(), row.size, &mut into);
        assert_eq!(
            out.as_ref().map(|_| ()),
            Err(&wh::Error::Refused(wh::Rule::Path)),
            "the foreign pair is refused on the direct road, at the path the \
             host alone fills: {} {out:?}",
            row.operation
        );
        assert!(
            wire.seen().is_empty() && into.is_empty(),
            "nothing went out and nothing stands for the foreign pair, direct: {}",
            row.operation
        );
        // Behind a gateway: the same pair, refused before its first byte
        // there too.
        let wire = Arc::new(Scripted {
            answers: Mutex::new(VecDeque::new()),
            seen: Mutex::new(Vec::new()),
            up: true,
        });
        let keys = LawKeys {
            asked: Mutex::new(Vec::new()),
        };
        let grant = tehas_adapter_api::http::grant::Grant::with_reach(
            table.origins.clone(),
            &[],
            &[],
            table
                .reach
                .clone()
                .expect("the published entry holds a reach"),
        )
        .expect("the grant is made");
        let mut gate = Gate::new(
            "p",
            "i",
            Some(REPOSITORY),
            grant,
            limits(),
            Shared(wire.clone()),
            keys,
        );
        let call = table
            .call(&row.method, &args)
            .expect("the published method is routed");
        gate.begin(call, Instant::now() + Duration::from_secs(30), None)
            .expect("the call begins");
        let mut into: Vec<u8> = Vec::new();
        let out = gate.request_sink(ask_foreign(), row.size, &mut into);
        assert_eq!(
            out.as_ref().map(|_| ()),
            Err(&wh::Error::Refused(wh::Rule::Path)),
            "the foreign pair is refused behind the gateway, at the path the \
             host alone fills: {} {out:?}",
            row.operation
        );
        assert!(
            wire.seen().is_empty() && into.is_empty(),
            "nothing went out and nothing stands for the foreign pair, gateway: {}",
            row.operation
        );
    }
    assert_eq!(walked, 5, "five shipped rows stand on instance words");
}
