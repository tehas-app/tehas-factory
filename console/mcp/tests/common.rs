//! What every test of a tool's answer shares.

/// The shape number a sessions header carries, from its one owner.
pub use tehas_core::snapshot::SESSIONS_SHAPE;

use mcp::tools::{list_scoped, Scope};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{
    Actor, At, BlueprintWrites, Blueprints, Board, Caller, CodeHost, CodeHostWrites, Got, Identity,
    Mark, MeterRow, PortName, Realm, Site, TicketWrites, Tickets,
};

/// The code host of `repo`: the ports' fake site, whose links are
/// `https://fake.test/<project>/b/<n>` for an issue and `/c/<n>` for a pull
/// request, served on the MCP server's own caller socket, as the server
/// takes its ports from the operator. Which repository a code host links is
/// its own rule, tested on the adapter.
pub fn fake_links(repo: &str) -> Option<Arc<dyn Site>> {
    let fake = FakeSite::new(&World::new().named(repo));
    let served = tehas_adapter_api::serve::Served::temp(Arc::new(fake)).ok()?;
    Some(Arc::new(
        served.into_site(tehas_adapter_api::sockets::Socket::Mcp),
    ))
}

/// A handle a site was asked for: the repository, as whom, of which port,
/// and whether a write handle.
pub type Asked = (String, Actor, PortName, bool);

/// Every handle the sites of [`seen_links`] were asked for, each naming
/// its repository, so tests side by side read only their own.
static SEEN: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

/// The handles asked of the site of `repo` so far.
pub fn seen(repo: &str) -> Vec<Asked> {
    SEEN.lock()
        .unwrap()
        .iter()
        .filter(|a| a.0 == repo)
        .cloned()
        .collect()
}

/// The fake's code host of `repo`, as [`fake_links`] makes it, recording
/// every handle it is asked for in [`seen`].
pub fn seen_links(repo: &str) -> Option<Arc<dyn Site>> {
    Some(Arc::new(Seen {
        repo: repo.to_string(),
        inner: FakeSite::new(&World::new().named(repo)),
    }))
}

struct Seen {
    repo: String,
    inner: FakeSite,
}

impl Seen {
    fn note(&self, by: &Actor, port: PortName, write: bool) {
        SEEN.lock()
            .unwrap()
            .push((self.repo.clone(), by.clone(), port, write));
    }
}

impl Site for Seen {
    fn realms(&self) -> &[Realm] {
        self.inner.realms()
    }
    fn tickets(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Tickets + Send>> {
        self.note(by, PortName::Tickets, false);
        self.inner.tickets(by, caller)
    }
    fn ticket_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn TicketWrites + Send>> {
        self.note(by, PortName::Tickets, true);
        self.inner.ticket_writes(by, caller)
    }
    fn blueprints(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Blueprints + Send>> {
        self.note(by, PortName::Blueprints, false);
        self.inner.blueprints(by, caller)
    }
    fn blueprint_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn BlueprintWrites + Send>> {
        self.note(by, PortName::Blueprints, true);
        self.inner.blueprint_writes(by, caller)
    }
    fn code_host(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHost + Send>> {
        self.note(by, PortName::CodeHost, false);
        self.inner.code_host(by, caller)
    }
    fn code_host_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHostWrites + Send>> {
        self.note(by, PortName::CodeHost, true);
        self.inner.code_host_writes(by, caller)
    }
    fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>> {
        self.note(by, PortName::Identity, false);
        self.inner.identity(by, caller)
    }
    fn board(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Board + Send>> {
        self.note(by, PortName::Board, false);
        self.inner.board(by, caller)
    }
    fn meter(&self) -> Vec<MeterRow> {
        self.inner.meter()
    }
    fn mark_name(&self, mark: &Mark) -> String {
        self.inner.mark_name(mark)
    }
    fn read_names(&self, text: &str) -> Got<Vec<tehas_ports::Named>> {
        self.inner.read_names(text)
    }
    fn read_page(&self, page: &tehas_ports::SitePage) -> Got<Option<tehas_ports::WebLink>> {
        self.inner.read_page(page)
    }
    fn until(&self, until: At) -> Arc<dyn Site> {
        self.inner.until(until)
    }
}

fn golden_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(format!("{name}.json"))
}

/// The expected answer of a tool, captured once from the builders into
/// `tests/fixtures/golden/<name>.json` and never written by hand. The
/// compare is of bytes: `to_string_pretty` of the answer against the
/// fixture, so the fixture must be exactly the text the answer prints, its
/// layout, its spelling of numbers and its escapes, not only a tree equal to
/// it. It does not pin the order of a struct's fields: serde_json here keeps
/// a map's keys sorted, so every answer reaches the test with sorted keys
/// whatever order its struct declares. Both sides are compared with their
/// trailing newlines trimmed, so one of them is required.
pub fn pin(name: &str, answer: &Value) {
    let path = golden_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(
        trim_newlines(&serde_json::to_string_pretty(answer).expect("an answer serialises")),
        trim_newlines(&text),
        "{name} is not pinned by {}",
        path.display()
    );
}

fn trim_newlines(s: &str) -> &str {
    s.trim_end_matches('\n')
}

/// The answer, after it is checked against the outputSchema its tool lists,
/// so every answer a test reads is one a client may read by that schema.
pub fn conforms(name: &str, answer: Value) -> Value {
    let catalog = list_scoped(Scope::Full);
    let schema = catalog
        .as_array()
        .and_then(|tools| tools.iter().find(|t| t["name"] == name))
        .map(|t| t["outputSchema"].clone())
        .unwrap_or_else(|| panic!("{name} is not listed"));
    if let Err(why) = mcp::conform::check(&answer, &schema) {
        panic!("{name}: the answer does not match its outputSchema: {why}\n{answer}");
    }
    answer
}

/// Adds to `out` the path of every key in `v`, each below `prefix`.
pub fn paths(v: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                out.insert(p.clone());
                paths(x, &p, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                paths(x, &format!("{prefix}[]"), out);
            }
        }
        _ => {}
    }
}

/// Every key an answer holds, each by its path: `a.b`, and `a[].b` in an
/// array.
pub fn key_paths(v: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    paths(v, "", &mut out);
    out
}

/// The outputSchema `name` lists.
pub fn schema_of(name: &str) -> Value {
    list_scoped(Scope::Full)
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap()["outputSchema"]
        .clone()
}

/// Every property of the schema `s` says what it is, at any depth.
pub fn described(s: &Value, at: &str) {
    if let Some(p) = s["properties"].as_object() {
        for (k, v) in p {
            assert!(
                !v["description"].as_str().unwrap_or("").is_empty(),
                "{at}.{k}"
            );
            described(v, &format!("{at}.{k}"));
        }
    }
    if s["type"] == "array" {
        described(&s["items"], &format!("{at}[]"));
    }
}

/// The paths an outputSchema names, in the shape of [`key_paths`]. An object
/// with additionalProperties is a map: its keys come out as `*`.
pub fn schema_paths(s: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    if let Some(props) = s["properties"].as_object() {
        for (k, v) in props {
            let p = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            out.insert(p.clone());
            schema_paths(v, &p, out);
        }
    }
    if s["additionalProperties"].is_object() {
        out.insert(format!("{prefix}.*"));
    }
    if s["type"] == "array" {
        schema_paths(&s["items"], &format!("{prefix}[]"), out);
    }
}
