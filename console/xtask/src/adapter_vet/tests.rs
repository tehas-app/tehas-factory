//! The laws of the vet itself (tehas-app/tehas-factory#5177): an entry
//! that is not the asset's own is refused; a difference outside the
//! closed list is named and wider; a row no route uses, a document that
//! breaks a corpus law, and a field the tool does not know are each
//! refused or named; no printed line reads as the tool's own.
//!
//! Everything runs over one fixture provider, invented whole and shared
//! by no word with a real one: its origin `depot.example`, its root
//! `/v9/yards/{owner}/sheds/{name}`, its documents `Keep`. The plugin
//! name is the pin's own, `github`, because the derivation reads the
//! manifest under it. The outside world rides the two handles of
//! [`Effects`]: no test reaches the network, a git tree or the clock.

use super::{
    asset, compare, derive, diff, documents_whole, escaped, laws, quoted, vet, Effects, Options,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;
use tehas_core::features::AdapterPin;
use tehas_core::plugin::dist;
use tehas_core::plugin::vetted::{parse_defaults, DefaultEntry, Defaults, Entry, Origin};

mod lend;

const TAG: &str = "v2.0.0-alpha.9";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const COMPONENT: &[u8] = b"the depot component";
const KEEP: &str = "query Keep($owner: String!, $name: String!) {\n shed(owner: $owner, name: $name) {\n shedId\n shedPath\n ledgers {\n nodes {\n yard {\n shedId\n shedPath\n }\n }\n }\n }\n}";

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The pin with the package's own hash filled in: the vet checks the
/// asset against it before any member is read.
fn pin_text(asset: &str) -> String {
    format!(
        "tag={TAG}\ncommit={COMMIT}\nasset-sha256={asset}\ncomponent-sha256={}\n",
        sha(COMPONENT)
    )
}

fn pin_for(asset: &str) -> AdapterPin {
    AdapterPin::parse(&pin_text(asset)).expect("the fixture is a pin")
}

/// The pin of an in-memory fixture, whose bytes are no tarball: the
/// derivation reads the component hash from it; the asset hash alone
/// belongs to the whole-command test.
fn pin() -> AdapterPin {
    pin_for(&"0".repeat(64))
}

fn reach() -> Value {
    json!({
        "roots": [
            {"origin": "api", "path": "/v9/yards/{owner}/sheds/{name}", "barred": ["yards"]},
            {"origin": "api", "path": "/v9/yards/{owner}/sheds/{name}/items", "barred": ["yards"]}
        ],
        "locators": [],
        "exact": [{
            "origin": "api", "method": "GET", "path": "/v9/wardens/{keeper}",
            "vars": {"keeper": {"ty": "login", "source": "adapter"}},
            "keys": {}, "body": null, "credential": "factory",
            "methods": ["identity.account_by_login"]
        }],
        "persisted": {"origin": "api", "path": "/v9/ask"},
        "search": {
            "scope": "shed", "plain": ["state"], "dated": [], "refused": ["OR"],
            "field": "seek", "argument": "text", "key": "q"
        },
        "answers": {
            "data": "data",
            "roots": {"shed": "own", "seek": "found", "keeper": "self", "stalls": "ids"},
            "identity": {"at": ["yard"], "number": "shedId", "name": "shedPath"},
            "references": ["ledgers"],
            "accounts": ["warden"],
            "account_keys": ["keeperName"],
            "self_keys": ["mine"],
            "stub_keys": ["stub"],
            "bare_keys": ["bare"],
            "connection": ["nextPart"],
            "items": "nodes",
            "linked": ["beside"]
        },
        "headers": {}
    })
}

fn manifest(extra: Option<(&str, Value)>) -> Value {
    let mut adapter = json!({
        "world": "tehas:adapter@2.0.0",
        "component": "dist/wasm/adapter.wasm",
        "realms": ["issues", "tickets"],
        "ports": ["https"],
        "credential": "token",
        "reach": reach(),
        "docs": "https://depot.example/manual",
        "git_root": "https://depot.example/",
        "container_hosts": ["depot.example"],
        "token_shapes": [{"prefix": "dpt", "rest": "alnum", "least": 20}],
        "settle_seconds": 60
    });
    if let Some((field, value)) = extra {
        adapter
            .as_object_mut()
            .unwrap()
            .insert(field.to_string(), value);
    }
    json!({
        "plugin": 2,
        "spec": "2.0.0-r8",
        "name": "github",
        "label": "Depot",
        "kind": "adapter",
        "runtime": "component",
        "asks": ["http"],
        "origins": {
            "api": {
                "url": "https://depot.example", "credential": true,
                "methods": ["GET", "POST"], "body": "bounded(1000)"
            }
        },
        "adapter": adapter
    })
}

fn m_with_reach(m: &Value, r: Value) -> Value {
    let mut m = m.clone();
    m["adapter"]["reach"] = r;
    m
}

fn routes(with_items: bool) -> Value {
    let mut table = json!({
        "mapping": 1,
        "origins": [{"id": "api", "host": "depot.example", "credential": "factory"}],
        "routes": [
            {
                "operation": "Account", "kind": "rest", "method": "GET",
                "path": "/v9/wardens/{keeper}", "origin": "api",
                "pools": ["calls"], "credential": "factory",
                "variables": [{"name": "keeper", "ty": "login", "source": "adapter"}]
            },
            {
                "operation": "Keep", "kind": "graphql", "type": "query", "method": "POST",
                "path": "/v9/ask", "origin": "api", "pools": ["calls"], "credential": "factory",
                "variables": [
                    {"name": "owner", "ty": "login", "source": "instance"},
                    {"name": "name", "ty": "label", "source": "instance"}
                ]
            }
        ],
        "methods": {
            "board.read": {"credential": "factory", "writes": 0, "operations": ["Keep"]},
            "identity.account_by_login": {"credential": "factory", "writes": 0, "operations": ["Account"]}
        }
    });
    if with_items {
        table["routes"].as_array_mut().unwrap().push(json!({
            "operation": "Items", "kind": "rest", "method": "GET",
            "path": "/v9/yards/{owner}/sheds/{name}/items", "origin": "api",
            "pools": ["calls"], "credential": "factory",
            "variables": [
                {"name": "owner", "ty": "login", "source": "instance"},
                {"name": "name", "ty": "label", "source": "instance"}
            ]
        }));
        table["methods"]["board.read"]["operations"]
            .as_array_mut()
            .unwrap()
            .push(json!("Items"));
    }
    table
}

fn operations(text: &str) -> Value {
    json!({
        "corpus": 2,
        "operations": [{
            "name": "Keep", "type": "query", "sha256": sha(text.as_bytes()), "text": text
        }]
    })
}

/// The package as the vet holds it: members by name, no tar involved.
fn fixture() -> asset::Asset {
    files(&manifest(None), &routes(true), &operations(KEEP), None)
}

fn files(manifest: &Value, routes: &Value, ops: &Value, kit: Option<(&str, &str)>) -> asset::Asset {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.insert(
        "tehas-plugin.json".to_string(),
        serde_json::to_vec(manifest).unwrap(),
    );
    files.insert(
        "dist/routes.json".to_string(),
        serde_json::to_vec(routes).unwrap(),
    );
    files.insert(
        "dist/operations.json".to_string(),
        serde_json::to_vec(ops).unwrap(),
    );
    files.insert("dist/wasm/adapter.wasm".to_string(), COMPONENT.to_vec());
    if let Some((dir, body)) = kit {
        files.insert(
            format!("{}{dir}/file.txt", asset::KIT),
            body.as_bytes().to_vec(),
        );
    }
    asset::Asset {
        bytes: Vec::new(),
        files,
    }
}

fn derived(a: &asset::Asset) -> derive::Derived {
    derive::entry(a, &pin()).expect("the fixture derives")
}

/// A program file the kit reader reads: a shebang, then one word. The
/// kit programs of these laws are forges, as the pack laws name theirs:
/// the words gh and gh-cli belong to the real package and stand only in
/// the check that runs over it (tehas-app/tehas-factory#5586).
const FORGE_PROGRAM: &[u8] = b"#!/bin/sh\necho forge\n";

/// One kit whole, as the plugin's pack lays it: the file the kit reader
/// reads and its program file, with the two manifest fields that name
/// them (tehas-app/tehas-factory#5586). The manifest side rides with the
/// files so no law lets the two sides drift apart: the hash is the kit
/// file's own bytes, the names its programs and its tools.
fn kit_parts() -> (Vec<u8>, Vec<u8>, String, Vec<String>) {
    let file = json!({
        "kit": 1,
        "programs": [{
            "name": "forge", "path": "dist/kit/bin/forge", "sha256": sha(FORGE_PROGRAM)
        }],
        "tools": [{
            "name": "forge-cli",
            "url": "https://depot.example/forge/2.107.0/forge.tgz",
            "sha256": sha(b"the depot archive"),
            "member": "forge_2.107.0_linux_amd64/bin/forge"
        }],
        "git_user": "x-access-token",
        "env_prefixes": ["FORGE_"]
    });
    let json_bytes = serde_json::to_vec(&file).unwrap();
    let file_sha = sha(&json_bytes);
    let names = vec!["forge".to_string(), "forge-cli".to_string()];
    (json_bytes, FORGE_PROGRAM.to_vec(), file_sha, names)
}

/// The manifest text with the kit named: the file's hash and the listed
/// names, as text so the helper carries no untyped thing in its
/// signature.
fn manifest_kit(sha_hex: &str, names: &[String]) -> String {
    let mut m = manifest(Some(("kit_sha256", json!(sha_hex))));
    m["adapter"]["kit_names"] = json!(names);
    m.to_string()
}

/// The package with a kit the manifest names, both sides from
/// [`kit_parts`], the kit under the one folder as the pack lays it.
fn with_kit() -> asset::Asset {
    let (json_bytes, program, file_sha, names) = kit_parts();
    kit_of_members(
        &manifest_kit(&file_sha, &names),
        vec![
            ("kit.json".to_string(), json_bytes),
            ("bin/forge".to_string(), program),
        ],
    )
}

/// The package of the manifest text `m` with these kit members, under
/// the one kit folder. The text is read here, so no untyped thing
/// stands in the signature.
fn kit_of_members(m: &str, members: Vec<(String, Vec<u8>)>) -> asset::Asset {
    let held: Value = serde_json::from_str(m).unwrap();
    let mut a = files(&held, &routes(true), &operations(KEEP), None);
    for (name, bytes) in members {
        a.files.insert(format!("{}{name}", asset::KIT), bytes);
    }
    a
}

/// A list of one entry, whole: the shape `api/plugins-default` holds.
fn defaults_of(entry: &Entry) -> Vec<u8> {
    let list = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: derive::PLUGIN.to_string(),
            list_serial: 1,
            expires: None,
            entry: entry.clone(),
        }],
    };
    serde_json::to_vec(&list).unwrap()
}

/// A derived entry with the two words the list itself owns filled, so
/// the list's reader accepts it as a standing entry.
fn standing(entry: &Entry) -> Entry {
    let mut e = entry.clone();
    e.at = "2026-12-18T12:00:00Z".to_string();
    e.by = "the fixture".to_string();
    e
}

fn effects<'a>(base_defaults: &'a [u8], base_pin: &'a str, fetched: &'a [u8]) -> Effects<'a> {
    Effects {
        read_ref: Box::new(move |reference, path| {
            if reference != "base" && reference != "HEAD" {
                return None;
            }
            match path {
                "api/plugins-default" => Some(base_defaults.to_vec()),
                "api/adapter/component.pin" => Some(base_pin.as_bytes().to_vec()),
                _ => None,
            }
        }),
        fetch: Box::new(move |_| Some(fetched.to_vec())),
    }
}

/// The base's adapter: its table and operations read by the host's own
/// reader, for a difference of the table.
fn base_adapter(table: &Value, reach: Option<&tehas_ports::Reach>) -> dist::Adapter {
    dist::read_adapter(
        &serde_json::to_vec(table).unwrap(),
        Some(&serde_json::to_vec(&operations(KEEP)).unwrap()),
        reach,
    )
    .expect("the base table reads")
}

// ------------------------------------------------------------- the laws

#[test]
fn the_fixture_derives_the_entry_the_asset_gives_and_keeps_every_law() {
    let a = fixture();
    let d = derived(&a);
    assert!(laws::check(&d).is_empty(), "{:?}", laws::check(&d));
    assert_eq!(d.entry.commit, COMMIT);
    assert_eq!(d.entry.version, "2.0.0-alpha.9");
    assert_eq!(d.entry.policy, "tehas:adapter@2.0.0");
    assert_eq!(d.entry.label.as_deref(), Some("Depot"));
    assert_eq!(d.entry.grants, ["http"]);
    assert_eq!(d.entry.operations.as_ref().unwrap().len(), 1);
    assert_eq!(
        d.entry.wasm["dist/wasm/adapter.wasm"].sha256,
        sha(COMPONENT)
    );
    assert!(d.entry.wasm["dist/wasm/adapter.wasm"].rebuilt);
    assert_eq!(d.entry.tests, "passed");
    assert_eq!(d.entry.settle_seconds, Some(60));
    // The entry reads as the list's reader holds an entry, once the list
    // has filled its own two words.
    let list = parse_defaults(&defaults_of(&standing(&d.entry))).expect("the derived entry stands");
    assert_eq!(list.entries.len(), 1);
}

#[test]
fn an_entry_not_derived_from_the_asset_is_refused() {
    let d = derived(&fixture());
    let mut typed = d.entry.clone();
    typed.grants = vec!["http".to_string(), "feed:advisories".to_string()];
    let found: Vec<String> = derive::differences(&typed, &d.entry)
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(found, ["entry.grants"], "a typed grant is seen");
    // A typed reach, a typed origin host and a dropped label all stand
    // outside what the asset gives, and each is named.
    typed
        .reach
        .as_mut()
        .unwrap()
        .locators
        .push("extra".to_string());
    assert!(derive::differences(&typed, &d.entry)
        .iter()
        .any(|(n, _, _)| n == "entry.reach"));
    typed = d.entry.clone();
    typed.origins.as_mut().unwrap()[0].host = "elsewhere.example".to_string();
    assert!(derive::differences(&typed, &d.entry)
        .iter()
        .any(|(n, _, _)| n == "entry.origins"));
    typed = d.entry.clone();
    typed.label = None;
    assert_eq!(derive::differences(&typed, &d.entry).len(), 1);
    // The list's own words stand outside the comparison: no asset speaks
    // them, so they name no difference.
    let mut kept = d.entry.clone();
    kept.at = "2026-12-18T12:00:00Z".to_string();
    kept.by = "a hand".to_string();
    assert!(derive::differences(&kept, &d.entry).is_empty());
}

#[test]
fn a_vendor_library_is_a_field_no_asset_can_fill() {
    let m = manifest(Some((
        "vendor",
        json!({
            "solid": {
                "version": "1.8.1", "upstream": "npm:solid@1.8.1",
                "files": {"lib.js": "0".repeat(64)}
            }
        }),
    )));
    let a = files(&m, &routes(true), &operations(KEEP), None);
    let refusals = derive::entry(&a, &pin())
        .err()
        .expect("a vendor audit is underived");
    assert!(
        refusals.iter().any(|w| w.contains("vendor")),
        "{refusals:?}"
    );
}

#[test]
fn a_wider_reach_is_named() {
    let d = derived(&fixture());
    let mut base = d.entry.clone();
    base.reach
        .as_mut()
        .unwrap()
        .locators
        .push("extra".to_string());
    let lines = diff::entry_differences(&base, &d.entry);
    assert!(
        lines
            .iter()
            .any(|l| l.what == "entry.reach" && l.verdict == "wider"),
        "{lines:?}"
    );
}

/// An entry that gains a row saying factory on an origin the table
/// gives no credential (tehas-app/tehas-factory#5515) is wider: such a
/// row lets the factory's token onto a host that stands bare today,
/// and nothing on the closed list covers it.
#[test]
fn an_entry_that_gains_a_token_row_on_an_origin_of_none_is_wider() {
    let d = derived(&fixture());
    let mut now = d.entry.clone();
    now.origins.as_mut().unwrap().push(Origin {
        id: "web".to_string(),
        host: "pages.example".to_string(),
        credential: false,
    });
    now.reach.as_mut().unwrap().exact.push(tehas_ports::Exact {
        origin: "web".to_string(),
        method: "GET".to_string(),
        path: "/files/{no}/{file}".to_string(),
        vars: [
            (
                "no".to_string(),
                tehas_ports::Var {
                    ty: "number".to_string(),
                    source: tehas_ports::Source::Argument,
                    after: None,
                },
            ),
            (
                "file".to_string(),
                tehas_ports::Var {
                    ty: "text(255)".to_string(),
                    source: tehas_ports::Source::Argument,
                    after: None,
                },
            ),
        ]
        .into_iter()
        .collect(),
        keys: Default::default(),
        body: None,
        credential: tehas_ports::Class::Factory,
        search: None,
        methods: vec!["board.file".to_string()],
        at: None,
        answer: None,
        app: None,
        grants: None,
        needs: None,
        pages: None,
        form: None,
    });
    let base = d.entry;
    let lines = diff::entry_differences(&base, &now);
    assert!(
        lines
            .iter()
            .any(|l| l.what == "entry.reach" && l.verdict == "wider"),
        "a gained token row is named wider: {lines:?}"
    );
}

#[test]
fn a_changed_document_is_printed_whole() {
    let d = derived(&fixture());
    let mut base = d.entry.clone();
    base.operations
        .as_mut()
        .unwrap()
        .insert("Keep".to_string(), "f".repeat(64));
    let mut lines = diff::entry_differences(&base, &d.entry);
    let at = lines
        .iter()
        .position(|l| l.what == "entry.operations")
        .expect("a changed document is wider");
    assert_eq!(lines[at].verdict, "wider");
    lines[at].whole.extend(documents_whole(&d));
    assert!(
        lines[at]
            .whole
            .iter()
            .any(|l| l.starts_with("> query Keep")),
        "the document stands with its text: {:?}",
        lines[at].whole
    );
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.what.starts_with("entry.") && l.verdict == "wider")
            .count(),
        1
    );
}

#[test]
fn an_exact_row_no_route_uses_is_refused() {
    let mut r = reach();
    r["exact"].as_array_mut().unwrap().push(json!({
        "origin": "api", "method": "GET", "path": "/v9/idle/{thing}",
        "vars": {"thing": {"ty": "label", "source": "argument"}},
        "keys": {}, "body": null, "credential": "factory",
        "methods": ["board.read"]
    }));
    let a = files(
        &m_with_reach(&manifest(None), r),
        &routes(true),
        &operations(KEEP),
        None,
    );
    let d = derive::entry(&a, &pin()).expect("it derives");
    let refusals = laws::check(&d);
    assert!(
        refusals
            .iter()
            .any(|w| w.contains("/v9/idle") && w.contains("no route")),
        "{refusals:?}"
    );
}

#[test]
fn two_rows_of_one_place_each_used_by_one_route_are_both_read_used() {
    // The wall of the first match: two rows of one place, methods
    // apart, each sent by a route of its own. The use was asked at the
    // first row the path alone found, so of two rows of one shape only
    // the first was ever read used and the second was called idle. The
    // use is asked at the place, on the credential and through a
    // shared method now, and both rows stand.
    let mut r = reach();
    for (word, method) in [("one", "code-host.first"), ("two", "code-host.second")] {
        r["exact"].as_array_mut().unwrap().push(json!({
            "origin": "api", "method": "GET", "path": format!("/v9/many/{{{word}}}"),
            "vars": {word: {"ty": "login", "source": "adapter"}},
            "keys": {}, "body": null, "credential": "factory",
            "methods": [method]
        }));
    }
    let mut table = routes(true);
    for (word, op, method) in [
        ("one", "ManyOne", "code-host.first"),
        ("two", "ManyTwo", "code-host.second"),
    ] {
        table["routes"].as_array_mut().unwrap().push(json!({
            "operation": op, "kind": "rest", "method": "GET",
            "path": format!("/v9/many/{{{word}}}"), "origin": "api",
            "pools": ["calls"], "credential": "factory",
            "variables": [{ "name": word, "ty": "login", "source": "adapter" }]
        }));
        table["methods"][method] =
            json!({"credential": "factory", "writes": 0, "operations": [op]});
    }
    let a = files(
        &m_with_reach(&manifest(None), r),
        &table,
        &operations(KEEP),
        None,
    );
    let d = derive::entry(&a, &pin()).expect("the pair derives");
    let refusals = laws::check(&d);
    assert!(
        refusals.is_empty(),
        "each row is used by its own route: {refusals:?}"
    );
}

#[test]
fn a_credentials_row_used_by_place_verb_and_credential_is_read_used() {
    // The wall of the published table: its methods name no credentials
    // method, so the shared method test can never hold for a row the
    // credential ports answer alone. Place, verb and the credential the
    // route itself wears decide such a row, and it stands used.
    let mut r = reach();
    r["exact"].as_array_mut().unwrap().push(json!({
        "origin": "api", "method": "GET", "path": "/v9/vaults",
        "vars": {}, "keys": {}, "body": null, "credential": "app",
        "methods": ["credentials.vaults"]
    }));
    let mut table = routes(true);
    table["routes"].as_array_mut().unwrap().push(json!({
        "operation": "credentials.vaults", "kind": "rest", "method": "GET",
        "path": "/v9/vaults", "origin": "api",
        "pools": ["calls"], "credential": "app", "variables": []
    }));
    let a = files(
        &m_with_reach(&manifest(None), r),
        &table,
        &operations(KEEP),
        None,
    );
    let d = derive::entry(&a, &pin()).expect("it derives");
    let refusals = laws::check(&d);
    assert!(
        refusals.is_empty(),
        "the route of the row's own credential stands at its place: {refusals:?}"
    );
}

#[test]
fn a_component_row_is_still_refused_without_a_shared_method() {
    // The other way of the two laws: the shared method test stays for
    // every row the credential ports do not answer alone. A route of
    // the row's place, verb and credential, yet no entry of the table's
    // methods naming the route for any method of the row, leaves the
    // component's row idle and the vet says so.
    let mut r = reach();
    r["exact"].as_array_mut().unwrap().push(json!({
        "origin": "api", "method": "GET", "path": "/v9/quiet/{key}",
        "vars": {"key": {"ty": "label", "source": "argument"}},
        "keys": {}, "body": null, "credential": "factory",
        "methods": ["quiet.read"]
    }));
    let mut table = routes(true);
    table["routes"].as_array_mut().unwrap().push(json!({
        "operation": "Quiet", "kind": "rest", "method": "GET",
        "path": "/v9/quiet/{key}", "origin": "api",
        "pools": ["calls"], "credential": "factory",
        "variables": [{"name": "key", "ty": "label", "source": "argument"}]
    }));
    let a = files(
        &m_with_reach(&manifest(None), r),
        &table,
        &operations(KEEP),
        None,
    );
    let d = derive::entry(&a, &pin()).expect("it derives");
    let refusals = laws::check(&d);
    assert!(
        refusals
            .iter()
            .any(|w| w.contains("/v9/quiet") && w.contains("no route")),
        "{refusals:?}"
    );
}

/// The vet's words over one place: a row, a route and their shared
/// method, each of the credential the spec names; the path's braces
/// fill themselves, the owner and the name from the instance and
/// every other word from the adapter.
fn place_check(path: &str, row: &str, route: &str, method: (&str, &str), op: &str) -> Vec<String> {
    let (word, worn) = method;
    let (mut vars, mut variables) = (serde_json::Map::new(), Vec::new());
    for seg in path.split('/').filter(|s| s.starts_with('{')) {
        let name = seg.trim_matches(|c| c == '{' || c == '}');
        let (ty, source) = match name {
            "owner" => ("login", "instance"),
            "name" => ("label", "instance"),
            _ => ("label", "adapter"),
        };
        vars.insert(name.to_string(), json!({"ty": ty, "source": source}));
        variables.push(json!({"name": name, "ty": ty, "source": source}));
    }
    let mut r = reach();
    r["exact"].as_array_mut().unwrap().push(json!({
        "origin": "api", "method": "GET", "path": path, "vars": vars, "keys": {},
        "body": null, "credential": row, "methods": [word]
    }));
    let mut table = routes(true);
    table["routes"].as_array_mut().unwrap().push(json!({
        "operation": op, "kind": "rest", "method": "GET", "path": path, "origin": "api",
        "pools": ["calls"], "credential": route, "variables": variables
    }));
    table["methods"][word] = json!({"credential": worn, "writes": 0, "operations": [op]});
    let m = m_with_reach(&manifest(None), r);
    laws::check(&derived(&files(&m, &table, &operations(KEEP), None)))
}

/// The vet said the row idle: its words name the path and no route.
fn said_idle(refusals: &[String], word: &str) {
    assert!(
        refusals
            .iter()
            .any(|w| w.contains(word) && w.contains("no route")),
        "{refusals:?}"
    );
}

#[test]
fn a_none_row_over_a_none_route_under_a_factory_method_is_read_used() {
    // The wall of the public images row: a row of no credential under
    // a factory method at a none route gives less than its method and
    // never more than its place, so the row stands used.
    let refusals = place_check(
        "/v9/pics/{key}",
        "none",
        "none",
        ("code-host.pics", "factory"),
        "Pics",
    );
    assert!(
        refusals.is_empty(),
        "the none row under its method stands used: {refusals:?}"
    );
}

#[test]
fn a_none_row_over_a_route_wearing_factory_is_refused() {
    // Less than its method the row may give, never less than its
    // place: a none row at a factory route is idle, even where a none
    // method lists it. The route stands under a root.
    let refusals = place_check(
        "/v9/yards/{owner}/sheds/{name}/quiet/{key}",
        "none",
        "factory",
        ("quiet.read", "none"),
        "Quiet",
    );
    said_idle(&refusals, "/quiet/");
}

#[test]
fn a_factory_row_over_a_none_route_is_refused() {
    // The other way of the same bound: more than its place no row may
    // wear either. A factory row at a none route is idle, even where a
    // factory method lists it. The route stands under a root.
    let refusals = place_check(
        "/v9/yards/{owner}/sheds/{name}/glyphs/{key}",
        "factory",
        "none",
        ("glyphs.fetch", "factory"),
        "Glyphs",
    );
    said_idle(&refusals, "/glyphs/");
}

#[test]
fn a_person_row_under_a_factory_method_is_refused() {
    // The row's credential is its method's or none, never another's:
    // a person row under a factory method is idle at a person route.
    let refusals = place_check(
        "/v9/diary/{key}",
        "person",
        "person",
        ("diary.read", "factory"),
        "Diary",
    );
    said_idle(&refusals, "/v9/diary");
}

#[test]
fn a_person_row_at_a_person_route_under_a_person_list_method_is_read_used() {
    // One arm decides the person rows, the host's own list and nothing
    // else: the route at the place wears person, a method of the row
    // lists the route's operation, and the host serves that method to a
    // person's handle. The method may carry another credential, as the
    // published identity method does: the row is the person's, the
    // table's methods word says how the host answers it, and the host
    // list says whether a person may ask it at all. The published
    // second GET user row of the person stands used this way.
    let refusals = place_check(
        "/v9/diary/{key}",
        "person",
        "person",
        ("identity.me", "factory"),
        "Diary",
    );
    assert!(
        refusals.is_empty(),
        "the person row its host list serves stands used: {refusals:?}"
    );
}

#[test]
fn a_person_row_under_a_person_method_outside_the_host_list_is_refused() {
    // The other way of the same arm: the list admits, nothing else. A
    // method that itself wears person does not carry a person row: the
    // host would refuse the call under a lent person token before
    // anything is sent, and an idle row is refused.
    let refusals = place_check(
        "/v9/ledger/{key}",
        "person",
        "person",
        ("ledger.read", "person"),
        "Ledger",
    );
    said_idle(&refusals, "/v9/ledger");
}

/// The root's arm answers a deep path by name and asks no credential:
/// only a read of the factory's own credential may join under one unseen.
#[test]
fn a_deep_read_route_fits_the_list_by_the_factory_credential_alone() {
    let verdict = |cred: &str| {
        let mut table = routes(true);
        table["routes"].as_array_mut().unwrap().push(json!({
            "operation": "Notes", "kind": "rest", "method": "GET",
            "path": "/v9/yards/{owner}/sheds/{name}/items/notes", "origin": "api",
            "pools": ["calls"], "credential": cred,
            "variables": [
                {"name": "owner", "ty": "login", "source": "instance"},
                {"name": "name", "ty": "label", "source": "instance"}
            ]
        }));
        // The reader lets no app route stand under a root without a row
        // of its own, and such a row answers a credential port alone:
        // both stand for the app case, so the closed list answers it.
        let row = cred == "app";
        let word = ["board.note", "credentials.note"][row as usize];
        table["methods"][word] = json!({"credential": cred, "writes": 0, "operations": ["Notes"]});
        let m = if row {
            let mut r = reach();
            r["exact"].as_array_mut().unwrap().push(json!({
                "origin": "api", "method": "GET",
                "path": "/v9/yards/{owner}/sheds/{name}/items/notes",
                "vars": {
                    "owner": {"ty": "login", "source": "instance"},
                    "name": {"ty": "label", "source": "instance"}
                },
                "keys": {}, "body": null, "credential": "app",
                "methods": [word]
            }));
            m_with_reach(&manifest(None), r)
        } else {
            manifest(None)
        };
        let now = derived(&files(&m, &table, &operations(KEEP), None));
        let base = base_adapter(&routes(false), now.entry.reach.as_ref());
        diff::table_differences(&base, now.entry.reach.as_ref(), &now)
            .into_iter()
            .find(|l| l.what == "route Notes joins the table")
            .map(|l| l.verdict)
            .unwrap_or_else(|| panic!("the new deep route is not told"))
    };
    assert_eq!(verdict("factory"), "same");
    assert_eq!(verdict("person"), "wider");
    assert_eq!(verdict("app"), "wider");
}

#[test]
fn a_field_the_tool_does_not_know_is_wider() {
    let d = derived(&fixture());
    let mut list = json!({
        "api": 1,
        "entries": [{
            "plugin": "github", "list_serial": 1,
            "entry": serde_json::to_value(&d.entry).unwrap()
        }]
    });
    list["entries"][0]["entry"]["mystery"] = json!(true);
    let base = serde_json::to_vec(&list).unwrap();
    let base_pin = pin_text(&"0".repeat(64));
    let effects = effects(&base, &base_pin, &[]);
    let verdict = compare(&effects, &pin(), "base", &d, &base);
    assert!(!verdict.same, "an unknown field is never within same");
    assert!(
        verdict
            .lines
            .iter()
            .any(|l| l.what.contains("does not read")),
        "{:?}",
        verdict.lines
    );
}

#[test]
fn a_changed_origin_host_is_wider() {
    let d = derived(&fixture());
    let mut base = d.entry.clone();
    base.origins.as_mut().unwrap()[0].host = "elsewhere.example".to_string();
    let lines = diff::entry_differences(&base, &d.entry);
    assert!(
        lines
            .iter()
            .any(|l| l.what == "entry.origins" && l.verdict == "wider"),
        "{lines:?}"
    );
}

#[test]
fn a_write_variable_that_leaves_the_intent_is_wider() {
    // The row's variable takes the component's word where the call's
    // filled it before: the reach says so, and a reach difference lies
    // outside the closed list whole.
    let mut r = reach();
    r["exact"][0]["vars"]["keeper"]["source"] = json!("argument");
    let a = files(
        &m_with_reach(&manifest(None), r),
        &routes(true),
        &operations(KEEP),
        None,
    );
    let base = derive::entry(&a, &pin()).expect("it derives");
    let d = derived(&fixture());
    let lines = diff::entry_differences(&base.entry, &d.entry);
    assert!(
        lines
            .iter()
            .any(|l| l.what == "entry.reach" && l.verdict == "wider"),
        "{lines:?}"
    );
}

#[test]
fn a_method_that_gains_a_write_is_wider() {
    let d = derived(&fixture());
    let mut grown = routes(true);
    grown["methods"]["board.read"]["writes"] = json!(1);
    let base = base_adapter(&grown, d.entry.reach.as_ref());
    let lines = diff::table_differences(&base, d.entry.reach.as_ref(), &d);
    assert!(
        lines
            .iter()
            .any(|l| l.what.contains("board.read") && l.verdict == "wider"),
        "{lines:?}"
    );
}

#[test]
fn a_read_route_joining_a_method_of_no_writes_is_within_same() {
    let d = derived(&fixture());
    // The base carries the table without Items: the pass added the read
    // route and let a method of no writes name it.
    let base = base_adapter(&routes(false), d.entry.reach.as_ref());
    let lines = diff::table_differences(&base, d.entry.reach.as_ref(), &d);
    assert!(
        lines.iter().all(|l| l.verdict == "same"),
        "the closed list covers it: {lines:?}"
    );
    assert!(lines.iter().any(|l| l.what.contains("Items")));
}

#[test]
fn a_route_named_by_a_writing_method_is_wider() {
    let mut joined = routes(true);
    // The very route the closed list admits, and a method that writes
    // names it: the standing of the ask ends where a write begins.
    joined["methods"]["board.write"] =
        json!({"credential": "factory", "writes": 1, "operations": ["Items"]});
    let a = files(&manifest(None), &joined, &operations(KEEP), None);
    let now = derive::entry(&a, &pin()).expect("it derives");
    let base = base_adapter(&routes(false), now.entry.reach.as_ref());
    let lines = diff::table_differences(&base, now.entry.reach.as_ref(), &now);
    assert!(
        lines
            .iter()
            .any(|l| l.what.contains("Items") && l.verdict == "wider"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.what.contains("board.write") && l.verdict == "wider"),
        "{lines:?}"
    );
}

#[test]
fn a_removed_route_is_wider() {
    let base = base_adapter(&routes(true), derived(&fixture()).entry.reach.as_ref());
    // The asset now carries the table without Items.
    let a = files(&manifest(None), &routes(false), &operations(KEEP), None);
    let now = derive::entry(&a, &pin()).expect("it derives");
    let lines = diff::table_differences(&base, now.entry.reach.as_ref(), &now);
    assert!(
        lines
            .iter()
            .any(|l| l.what.contains("Items") && l.verdict == "wider"),
        "{lines:?}"
    );
    // And a base table the host cannot read is wider whole.
    let broken = json!({"mapping": 1});
    let refused = dist::read_adapter(
        &serde_json::to_vec(&broken).unwrap(),
        Some(&serde_json::to_vec(&operations(KEEP)).unwrap()),
        now.entry.reach.as_ref(),
    );
    assert!(refused.is_err(), "the reader is the one that refuses");
}

#[test]
fn a_changed_kit_is_wider() {
    let d = derived(&fixture());
    assert!(d.entry.kit_sha256.is_none(), "no kit, no field");
    let (json_bytes, _, file_sha, names) = kit_parts();
    let now = derive::entry(&with_kit(), &pin()).expect("a kit derives");
    // The hash is the kit file's own bytes, the word the install, the
    // pack and the image build hold the folder to: never a listing of
    // the folder, and the names are the file's programs and tools.
    assert_eq!(now.entry.kit_sha256.as_deref(), Some(file_sha.as_str()));
    assert_eq!(now.entry.kit_names.as_deref(), Some(&names[..]));
    assert_eq!(sha(&json_bytes), file_sha, "the hash names the kit file");
    let lines = diff::entry_differences(&d.entry, &now.entry);
    assert!(
        lines
            .iter()
            .any(|l| l.what == "entry.kit_sha256" && l.verdict == "wider")
            && lines
                .iter()
                .any(|l| l.what == "entry.kit_names" && l.verdict == "wider"),
        "{lines:?}"
    );
}

#[test]
fn a_package_that_names_a_kit_and_carries_none_is_refused() {
    let (_, _, file_sha, names) = kit_parts();
    let a = kit_of_members(&manifest_kit(&file_sha, &names), Vec::new());
    let why = derive::entry(&a, &pin())
        .err()
        .expect("the manifest names what the package lacks");
    assert!(
        why.iter()
            .any(|l| l.contains("names a kit the package does not carry")),
        "{why:?}"
    );
}

#[test]
fn a_package_that_carries_a_kit_the_manifest_does_not_name_is_refused() {
    let (json_bytes, program, _, _) = kit_parts();
    let members = vec![
        ("kit.json".to_string(), json_bytes),
        ("bin/forge".to_string(), program),
    ];
    let a = kit_of_members(&manifest(None).to_string(), members);
    let why = derive::entry(&a, &pin())
        .err()
        .expect("the package carries what the manifest lacks");
    assert!(
        why.iter()
            .any(|l| l.contains("carries a kit the manifest does not name")),
        "{why:?}"
    );
}

#[test]
fn the_kit_file_holds_the_manifest_to_its_hash_and_its_names() {
    let (json_bytes, program, file_sha, names) = kit_parts();
    let members = vec![
        ("kit.json".to_string(), json_bytes.clone()),
        ("bin/forge".to_string(), program.clone()),
    ];
    // A manifest naming another hash for the kit file is refused.
    let a = kit_of_members(&manifest_kit(&"0".repeat(64), &names), members.clone());
    let why = derive::entry(&a, &pin())
        .err()
        .expect("the hash is the file's own");
    assert!(
        why.iter().any(|l| l.contains("the manifest names")),
        "{why:?}"
    );
    // A manifest dropping one of the names the file lists is refused.
    let a = kit_of_members(
        &manifest_kit(&file_sha, &["forge".to_string()]),
        vec![
            ("kit.json".to_string(), json_bytes),
            ("bin/forge".to_string(), program),
        ],
    );
    let why = derive::entry(&a, &pin())
        .err()
        .expect("the names are the file's own");
    assert!(why.iter().any(|l| l.contains("forge-cli")), "{why:?}");
}

#[test]
fn a_kit_program_that_is_not_what_the_file_names_is_refused() {
    let (json_bytes, _, file_sha, names) = kit_parts();
    let members = vec![
        ("kit.json".to_string(), json_bytes),
        (
            "bin/forge".to_string(),
            b"#!/bin/sh\necho tampered\n".to_vec(),
        ),
    ];
    let a = kit_of_members(&manifest_kit(&file_sha, &names), members);
    let why = derive::entry(&a, &pin())
        .err()
        .expect("the program is the bytes the kit names");
    assert!(why.iter().any(|l| l.contains("the file is")), "{why:?}");
}

#[test]
fn a_kit_folder_without_its_file_is_refused() {
    let (_, program, file_sha, names) = kit_parts();
    let a = kit_of_members(
        &manifest_kit(&file_sha, &names),
        vec![("bin/forge".to_string(), program)],
    );
    let why = derive::entry(&a, &pin())
        .err()
        .expect("a folder is no kit without its file");
    assert!(why.iter().any(|l| l.contains("no kit file")), "{why:?}");
}

#[test]
fn no_printed_line_reads_as_the_tools_own() {
    // A document authored to speak as the tool: its text carries the
    // tool's words, a control character and a bidirectional override.
    let hostile = "query Keep($owner: String!, $name: String!) {\n shed(owner: $owner, name: $name) {\n shedId\n shedPath\n }\n}\n# same\n# \u{202e}wider \u{200b}all";
    let a = files(&manifest(None), &routes(true), &operations(hostile), None);
    let d = derive::entry(&a, &pin()).expect("the comment rides the document");
    let hash = d.entry.operations.as_ref().unwrap()["Keep"].clone();
    for line in documents_whole(&d) {
        assert!(
            line == format!("document Keep {hash}") || line.starts_with("> "),
            "a printed plugin line stands prefixed: {line:?}"
        );
        assert_ne!(line, "same");
        assert_ne!(line, "wider");
        assert!(!line.contains('\u{202e}'), "the override is escaped");
        assert!(!line.contains('\u{200b}'), "the zero-width is escaped");
    }
    // Control, bidirectional and invisible characters cannot ride a
    // printed line at all.
    assert_eq!(
        escaped("a\u{7}b\u{202e}c\u{200b}d"),
        "a\\u{7}b\\u{202e}c\\u{200b}d"
    );
    for line in quoted("same\nwider\n> not the tool") {
        assert_ne!(line, "same");
        assert_ne!(line, "wider");
        assert!(line.starts_with("> "));
    }
}

/// A list the table gives no fixed words for has no longest value. The
/// tool says so by its name, and says nothing of a list whose words the
/// table names or of a single value.
#[test]
fn a_list_of_no_fixed_words_is_named_as_not_measured() {
    let listed = |words: Value| {
        let text = "query Keep($owner: String!, $name: String!, $tags: [String!]) {\n shed(owner: $owner, name: $name) {\n shedId\n shedPath\n ledgers(tags: $tags) {\n nodes {\n yard {\n shedId\n shedPath\n }\n }\n }\n }\n}";
        let mut table = routes(true);
        let mut tags = json!({"name": "tags", "ty": "list(text(20))?", "source": "argument"});
        if !words.is_null() {
            tags["words"] = words;
        }
        table["routes"][1]["variables"]
            .as_array_mut()
            .unwrap()
            .push(tags);
        let a = files(&manifest(None), &table, &operations(text), None);
        laws::unmeasured(&derive::entry(&a, &pin()).expect("the document reads"))
    };
    assert_eq!(
        listed(Value::Null),
        ["not measured: Keep: the list tags has no longest value and counted as null"]
    );
    let words = json!([{"kind": "marked", "word": "TAGGED"}]);
    assert_eq!(listed(words), Vec::<String>::new());
}

/// The laws of the documents read by the entry's answer words and the
/// running host by its own. The fixture names its provider's words, so each
/// set it holds otherwise is said, with the words either side has alone.
#[test]
fn answer_words_the_host_does_not_share_are_named() {
    let a = files(&manifest(None), &routes(true), &operations(KEEP), None);
    let derived = derive::entry(&a, &pin()).expect("the document reads");
    let said = laws::answers_otherwise(&derived);
    assert!(
        said.iter().any(|l| l.contains(
            ": identity.at: the host alone has repository, baseRepository, the entry alone "
        )),
        "{said:?}"
    );
}

/// The host sends at most 20480 bytes for one question. A document whose
/// text alone is more takes the whole table with it at the host's load, and
/// one that fits only until its variables are filled would load and then
/// fail for the projects with a long name. The tool refuses both.
#[test]
fn a_document_the_host_would_not_send_is_refused() {
    let vetted = |text: &str| {
        let a = files(&manifest(None), &routes(true), &operations(text), None);
        laws::check(&derive::entry(&a, &pin()).expect("the document reads"))
    };
    let padded = |n: usize| format!("{KEEP}{}", " ".repeat(n));
    let bare = |text: &str| {
        let body = json!({"query": text, "operationName": "Keep", "variables": {}});
        body.to_string().len()
    };
    let room = 20480 - bare(&padded(0));
    let whole = vetted(&padded(room + 1));
    assert!(
        whole
            .iter()
            .any(|l| l.contains("below its operation's own text")),
        "{whole:?}"
    );
    // `"owner":"<255>","name":"<255>"`: the route declares a login and a
    // label, and the host sends both words with no look at either type.
    let filled = 8 + 257 + 1 + 7 + 257;
    assert_eq!(vetted(&padded(room - filled)), Vec::<String>::new());
    let sent = vetted(&padded(room - filled + 1));
    assert!(
        sent.iter()
            .any(|l| l.contains("Keep: its question may take 20481 bytes")),
        "{sent:?}"
    );
}

/// A manifest may name no reach. The host then refuses the plugin, and so
/// does the tool, in the host's words.
#[test]
fn a_plugin_with_no_reach_is_refused_as_the_host_refuses_it() {
    let mut m = manifest(None);
    m["adapter"].as_object_mut().unwrap().remove("reach");
    let a = files(&m, &routes(true), &operations(KEEP), None);
    let said = laws::check(&derive::entry(&a, &pin()).expect("it derives"));
    assert_eq!(
        said,
        ["the host refuses the table: the vetted entry holds no reach to fit the table under"]
    );
}

#[test]
fn a_document_that_breaks_a_corpus_law_is_refused() {
    let broken: [(&str, &str); 6] = [
        (
            "an own root of no anchor",
            "query Keep { shed { shedId shedPath } }",
        ),
        (
            "a root of no class",
            "query Keep($owner: String!, $name: String!) { thing(owner: $owner, name: $name) { shedId } }",
        ),
        (
            "an anchored variable of no instance",
            "query Keep($owner: String!, $name: String!, $other: String!) { shed(owner: $owner, name: $other) { shedId } }",
        ),
        (
            "an alias that forges a proof key",
            "query Keep($owner: String!, $name: String!) { shed(owner: $owner, name: $name) { shedId shedPath yard: note } }",
        ),
        (
            "a reference of no identity",
            "query Keep($owner: String!, $name: String!) { shed(owner: $owner, name: $name) { shedId shedPath ledgers { nodes { shedId shedPath } } } }",
        ),
        (
            "an object of no class",
            "query Keep($owner: String!, $name: String!) { shed(owner: $owner, name: $name) { shedId shedPath odd { shedId } } }",
        ),
    ];
    for (why, text) in broken {
        let a = files(&manifest(None), &routes(true), &operations(text), None);
        let d = derive::entry(&a, &pin()).expect("the document still reads");
        let refusals = laws::check(&d);
        assert!(
            !refusals.is_empty(),
            "{why}: the vet let the document through"
        );
    }
    // And a mutation is no operation of the corpus.
    let a = files(
        &manifest(None),
        &routes(true),
        &operations(
            "mutation Keep($owner: String!, $name: String!) { shed(owner: $owner, name: $name) { shedId } }",
        ),
        None,
    );
    let d = derive::entry(&a, &pin()).expect("it reads");
    assert!(!laws::check(&d).is_empty());
    // A document no route of the table names is one the host would
    // never send.
    let mut ops = operations(KEEP);
    ops["operations"].as_array_mut().unwrap().push(json!({
        "name": "Idle", "type": "query", "sha256": sha(KEEP.as_bytes()), "text": KEEP
    }));
    let a = files(&manifest(None), &routes(true), &ops, None);
    let d = derive::entry(&a, &pin()).expect("both documents read");
    let refusals = laws::check(&d);
    assert!(
        refusals
            .iter()
            .any(|w| w.contains("Idle") && w.contains("no route")),
        "{refusals:?}"
    );
}

#[test]
fn a_component_that_is_not_the_pins_own_is_refused() {
    let mut swapped = fixture();
    swapped.files.insert(
        "dist/wasm/adapter.wasm".to_string(),
        b"another build".to_vec(),
    );
    let refusals = derive::entry(&swapped, &pin())
        .err()
        .expect("the pin holds");
    assert!(
        refusals.iter().any(|w| w.contains("not the pin's")),
        "{refusals:?}"
    );
}

#[test]
fn the_vet_over_a_package_answers_its_verdict_and_refuses_a_typed_entry() {
    let Some(tgz) = packed("pkg", &fixture()) else {
        eprintln!("no tar on this host: the whole-command read stands down");
        return;
    };
    let want = sha(&tgz);
    let dir = tempdir("vet");
    let root = dir.join("checkout");
    std::fs::create_dir_all(root.join("api/adapter")).unwrap();
    std::fs::write(root.join("api/adapter/component.pin"), pin_text(&want)).unwrap();
    let asset = asset::from_bytes(&tgz, &want).expect("the package reads");
    let d = derive::entry(&asset, &pin_for(&want)).expect("the asset derives");
    let list = defaults_of(&standing(&d.entry));
    std::fs::write(root.join("api/plugins-default"), &list).unwrap();
    std::fs::write(dir.join("package.tgz"), &tgz).unwrap();
    let opts = Options {
        package: dir.join("package.tgz"),
        write: false,
        base: "base".to_string(),
        root: root.clone(),
    };
    let base_pin = pin_text(&want);
    let effects = effects(&list, &base_pin, &tgz);
    let report = vet(&opts, &effects).expect("the entry is the asset's own");
    assert_eq!(report.last, "same", "{:?}", report.lines);
    assert!(report.lines.is_empty(), "nothing changed to print");
    assert!(
        report
            .notes
            .iter()
            .any(|l| l.starts_with("the host reads answers by its own words: ")),
        "{:?}",
        report.notes
    );

    // An entry typed by a hand: the vet refuses it by the field's name.
    let mut typed = standing(&d.entry);
    typed.grants = vec!["http".to_string(), "feed:advisories".to_string()];
    std::fs::write(root.join("api/plugins-default"), defaults_of(&typed)).unwrap();
    let refused = vet(&opts, &effects)
        .err()
        .expect("a typed entry is refused");
    assert_eq!(refused.0, 2);
    assert!(
        refused
            .1
            .iter()
            .any(|w| w.contains("entry not the asset's own") && w.contains("entry.grants")),
        "{:?}",
        refused.1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// One route of the fixture past the shed: its method, its origin, its
/// path there and the kind of its `mark`.
type Past<'a> = (&'a str, &'a str, &'a str, &'a str);

/// The vet of the fixture with the rows `chosen` past the shed, each a
/// method and a path, and the routes `past` in its table.
fn vet_of_chosen(chosen: &[(&str, &str)], past: &[Past<'_>]) -> Vec<String> {
    let shed = "/v9/yards/{owner}/sheds/{name}";
    let mut r = reach();
    r["chosen"] = chosen
        .iter()
        .map(|(method, past)| json!({"method": method, "path": format!("{shed}/{past}")}))
        .collect();
    let mut m = m_with_reach(&manifest(None), r);
    m["origins"]["api"]["methods"] = json!(["GET", "POST", "PATCH", "DELETE"]);
    let mut table = routes(true);
    if past.iter().any(|(_, origin, _, _)| *origin == "annex") {
        m["origins"]["annex"] = json!({
            "url": "https://annex.example", "credential": false,
            "methods": ["GET", "DELETE"], "body": "bounded(1000)"
        });
        let origin = json!({"id": "annex", "host": "annex.example", "credential": "none"});
        table["origins"].as_array_mut().unwrap().push(origin);
        // A row of the reach names the route there, so the table loads.
        m["adapter"]["reach"]["exact"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "origin": "annex", "method": "DELETE", "path": format!("{shed}/{OF_ITEM}"),
                "vars": {
                    "owner": {"ty": "login", "source": "instance"},
                    "name": {"ty": "label", "source": "instance"},
                    "no": {"ty": "number", "source": "intent"},
                    "mark": {"ty": "label", "source": "intent"}
                },
                "keys": {}, "body": null, "credential": "none", "methods": ["account.read"]
            }));
    }
    for (n, (method, origin, past, ty)) in past.iter().enumerate() {
        let source = if *origin == "annex" {
            "intent"
        } else {
            "adapter"
        };
        let mut variables = vec![
            json!({"name": "owner", "ty": "login", "source": "instance"}),
            json!({"name": "name", "ty": "label", "source": "instance"}),
            json!({"name": "mark", "ty": ty, "source": source}),
        ];
        if past.contains("{no}") {
            variables.push(json!({"name": "no", "ty": "number", "source": "intent"}));
        }
        table["routes"].as_array_mut().unwrap().push(json!({
            "operation": format!("marks.m{n}"), "kind": "rest", "method": method,
            "path": format!("{shed}/{past}"), "origin": origin,
            "pools": [if *method == "GET" { "calls" } else { "writes" }],
            "credential": if *origin == "annex" { "none" } else { "factory" },
            "variables": variables
        }));
    }
    laws::check(&derived(&files(&m, &table, &operations(KEEP), None)))
}

const OF_ITEM: &str = "items/{no}/marks/{mark}";
const OF_SHED: &str = "marks/{mark}";

#[test]
fn a_chosen_row_that_ends_in_a_variable_is_typed_label_by_the_table() {
    let chosen = [("DELETE", OF_ITEM), ("PATCH", OF_SHED)];
    let vet = |ty| {
        vet_of_chosen(
            &chosen,
            &[
                ("DELETE", "api", OF_ITEM, "label"),
                ("PATCH", "api", OF_SHED, "label"),
                ("GET", "api", OF_SHED, ty),
            ],
        )
    };
    assert_eq!(vet("label"), Vec::<String>::new());
    for said in [
        vet("tag"),
        vet("filename"),
        vet_of_chosen(&chosen, &[]),
        // A route of the row's method at an origin of no root is none.
        vet_of_chosen(&chosen[..1], &[("DELETE", "annex", OF_ITEM, "label")]),
    ] {
        assert!(
            said.iter()
                .any(|w| w.contains("is chosen") && w.contains("type it `label`")),
            "{said:?}"
        );
    }
    let said = vet("tag").join(" ");
    for word in [
        "/marks/{mark} is chosen",
        "may carry a slash",
        "type it `label`",
        "carry the figure",
    ] {
        assert!(said.contains(word), "{word}: {said}");
    }
}

/// The segment before a mark's name is a fixed word, and past every root
/// the row lies under stands more than the name.
#[test]
fn a_chosen_row_has_a_fixed_word_of_its_own_before_its_last_variable() {
    for path in ["items/{no}/{mark}", "items/{mark}", "{mark}"] {
        let said = vet_of_chosen(&[("DELETE", path)], &[("DELETE", "api", path, "label")]);
        assert!(
            said.iter()
                .any(|w| w.contains("is chosen") && w.contains("fixed word")),
            "{path}: {said:?}"
        );
    }
}

/// The published entry chooses two rows that end in a variable and carry
/// no figure, and both are the label's. Another is held to the label kind
/// by the vet before it is written here.
#[test]
fn the_published_entry_chooses_label_rows_alone() {
    let r = shipped_reach();
    let mut methods = Vec::new();
    for row in &r.chosen {
        if row.carried.is_none() && row.path.ends_with('}') {
            assert!(row.path.ends_with("labels/{name}"), "{}", row.path);
            methods.push(row.method.as_str());
        }
    }
    assert_eq!(methods, ["PATCH", "DELETE"]);
}

#[test]
fn the_published_entry_takes_an_escaped_slash_in_a_labels_name_alone() {
    let r = shipped_reach();
    let own = r.roots[0].path.replace("{owner}", "acme");
    let own = own.replace("{repo}", "widgets");
    let another = own.replace("acme", "evil");
    let f = |method, path: &str| {
        let asked = tehas_ports::Asked {
            origin: "api",
            method,
            path,
            query: None,
        };
        r.filled(SHIPPED_REPO, tehas_ports::Class::Factory, &asked)
    };
    for (method, past) in [
        ("DELETE", "issues/7/labels/kind%2Fbug"),
        ("GET", "issues/7/labels/kind%2Fbug"),
        ("GET", "labels/kind%2Fbug"),
    ] {
        let path = format!("{own}/{past}");
        assert_eq!(
            f(method, &path),
            vec![tehas_ports::Fit::Root],
            "{method} {path}"
        );
    }
    for (method, path) in [
        ("PATCH", format!("{own}/labels/kind%2Fbug")),
        ("DELETE", format!("{own}/labels/kind%2Fbug")),
        ("DELETE", format!("{own}/issues/7/labels/a%2F..%2Fb")),
        (
            "DELETE",
            format!("{own}/issues/7/dependencies/blocked_by/1%2F2"),
        ),
        ("DELETE", format!("{another}/issues/7/labels/kind%2Fbug")),
        ("GET", format!("{own}/contents/a%2Fb")),
        ("GET", "/user%2F7".to_string()),
        ("GET", "/users%2Focto".to_string()),
        ("GET", "/user%2f7".to_string()),
        ("DELETE", format!("{own}/issues/7/LABELS/a%2Fb")),
        ("GET", format!("{own}/LABELS/a%2Fb")),
    ] {
        assert_eq!(f(method, &path), vec![], "{method} {path}");
    }
}

/// The package as a real `.tar.gz`, built by the system's tar; None when
/// the host has none.
fn packed(tag: &str, asset: &asset::Asset) -> Option<Vec<u8>> {
    let dir = tempdir(tag);
    for (name, bytes) in &asset.files {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let out = dir.join("package.tgz");
    let status = std::process::Command::new("tar")
        .arg("-czf")
        .arg(&out)
        .arg("tehas-plugin.json")
        .arg("dist/")
        .current_dir(&dir)
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    let bytes = std::fs::read(&out).ok()?;
    let _ = std::fs::remove_dir_all(&dir);
    Some(bytes)
}

fn tempdir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tehas-adapter-vet-test-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// The published entry's own reach, read from the checkout's list beside
// this tool (tehas-app/tehas-factory#5551): the gateway's side of the
// root, held against the instance and against the words that could open
// another shape. These laws read the list the release ships, where the
// ports' own laws keep to made up words.

/// The instance the laws stand a factory on.
const SHIPPED_REPO: &str = "acme/widgets";

/// The reach of the adapter entry of the checkout's `api/plugins-default`,
/// the same list the vet itself reads.
fn shipped_reach() -> tehas_ports::Reach {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bytes =
        std::fs::read(root.join("api/plugins-default")).expect("the checkout's vetted list reads");
    let defaults = parse_defaults(&bytes).expect("the checkout's vetted list parses");
    defaults
        .entries
        .into_iter()
        .find(|e| e.plugin == derive::PLUGIN)
        .expect("the checkout's list names the adapter")
        .entry
        .reach
        .expect("the adapter entry carries its reach")
}

/// Whether the published root carries a plain factory read of `path`.
fn published_root_stands(r: &tehas_ports::Reach, path: &str) -> bool {
    let asked = tehas_ports::Asked {
        origin: "api",
        method: "GET",
        path,
        query: None,
    };
    r.filled(SHIPPED_REPO, tehas_ports::Class::Factory, &asked)
        .contains(&tehas_ports::Fit::Root)
}

#[test]
fn the_published_entry_keeps_every_law() {
    shipped_reach().check().expect("the published entry");
}

#[test]
fn the_published_root_fills_on_the_own_project_alone() {
    let r = shipped_reach();
    for path in [
        "/repos/acme/widgets",
        "/repos/acme/widgets/",
        "/repos/acme/widgets/issues",
        "/repos/acme/widgets/pulls/7",
        "/repos/acme/widgets/contents/src/repos/x",
        "/repos/acme/widgets/contents/networks/y",
        "/repos/acme/widgets/issues/networks",
    ] {
        assert!(
            published_root_stands(&r, path),
            "the own project stands, a folder may be called repos: {path}"
        );
    }
    for path in [
        "/repos/evil/widgets",
        "/repos/evil/widgets/issues",
        "/repos/acme/others/issues",
        "/repos/acme/widgets-archive",
        "/repos/acme/widgets-archive/issues",
        "/repos/EVIL/others",
        "/repos/acme/widgets/repos",
        "/repos/acme/widgets/repos/x",
        "/repos/acme/widgets/Repos",
        "/repos/acme/widgets/networks",
        "/repos/acme/./widgets",
        "/repos/acme/widgets/../widgets/issues",
        "/repos//acme/widgets",
        "/repos/acme//widgets/issues",
        "/repos/acme/%2e%2e/widgets",
        "/repos/acme/widgets%2fissues",
        "/repos/acme/widgets/objects%2Fissues",
    ] {
        assert!(
            !published_root_stands(&r, path),
            "{path} opens no shape on the own project"
        );
    }
}

/// The bytes a name of a release may hold, read over the published
/// entry: the wire words the request itself carries, the ones only an
/// escape may bring, and the query that is told apart at its ampersands
/// first.
#[test]
fn the_published_entry_reads_the_names_a_release_can_hold() {
    let r = shipped_reach();
    for path in [
        "/repos/acme/widgets/contents/my%20file",
        "/repos/acme/widgets/contents/caf%C3%A9.md",
        "/repos/acme/widgets/contents/%F0%9F%98%80.md",
    ] {
        assert!(
            published_root_stands(&r, path),
            "a name the release holds stands: {path}"
        );
    }
    let asked = tehas_ports::Asked {
        origin: "api",
        method: "GET",
        path: "/repos/acme/widgets",
        query: Some("label=bug%3Ahigh"),
    };
    assert!(
        r.filled(SHIPPED_REPO, tehas_ports::Class::Factory, &asked)
            .contains(&tehas_ports::Fit::Root),
        "a label with a colon in the query stands"
    );
    for path in [
        "/repos/acme/widgets/contents/a\\b",
        "/repos/acme/widgets/contents/a%5cb",
        "/repos/acme/widgets/contents/a;b",
        "/repos/acme/widgets/contents/a%3bb",
        "/repos/acme/widgets/contents/a%252fb",
        "/repos/acme/widgets/contents/a%09b",
        "/repos/acme/widgets/contents/a%00b",
        "/repos/acme/widgets/contents/a%2fb",
        "/repos/acme/widgets/contents/a b",
        "/repos/acme/widgets/contents/a\u{1}b",
        "/repos/acme/widgets/contents/café.md",
    ] {
        assert!(!published_root_stands(&r, path), "{path} stands on nothing");
    }
}

/// The one refusal the published root still lacked a law for: a query
/// key that names a project or an account. The whole word `name` beside
/// the owner and the repository is the label's own and stands.
#[test]
fn the_published_root_refuses_a_query_key_that_names_a_project_or_an_account() {
    let r = shipped_reach();
    for query in [
        "owner=evil",
        "%6fwner=evil",
        "repo=x",
        "OWNER=evil",
        "REPO=x",
        "accountName=evil",
        "state=open;owner=evil",
    ] {
        let asked = tehas_ports::Asked {
            origin: "api",
            method: "GET",
            path: "/repos/acme/widgets",
            query: Some(query),
        };
        assert!(
            !r.filled(SHIPPED_REPO, tehas_ports::Class::Factory, &asked)
                .contains(&tehas_ports::Fit::Root),
            "{query} names a project or an account and opens no shape"
        );
    }
    let asked = tehas_ports::Asked {
        origin: "api",
        method: "GET",
        path: "/repos/acme/widgets",
        query: Some("name=anything"),
    };
    assert!(
        r.filled(SHIPPED_REPO, tehas_ports::Class::Factory, &asked)
            .contains(&tehas_ports::Fit::Root),
        "the whole word name beside the owner and the repository is the label's"
    );
}

/// The host writes release names with an escaped slash inside them.
#[test]
fn the_published_entry_reads_a_value_that_names_a_release() {
    let r = shipped_reach();
    let cls = tehas_ports::Class::Factory;
    let ask = |path, query| tehas_ports::Asked {
        origin: "api",
        method: "GET",
        path,
        query: Some(query),
    };
    let api = "/repos/acme/widgets";
    let root = &tehas_ports::Fit::Root;
    let document = &tehas_ports::Fit::Persisted;
    let f = |p, q| r.filled(SHIPPED_REPO, cls, &ask(p, q));
    for (path, query, want) in [
        (api, "head=acme%3Afix%2Fx", root),
        (api, "sha=release%2Fv22", root),
        ("/graphql", "q=repo%3Aacme%2Fwidgets", document),
    ] {
        assert!(
            f(path, query).contains(want),
            "{query} is data for the host, read whole"
        );
    }
}
