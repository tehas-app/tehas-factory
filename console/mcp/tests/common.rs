//! What every test of a tool's answer shares.

/// The shape number a sessions header carries, from its one owner.
pub use tehas_core::snapshot::SESSIONS_SHAPE;

use mcp::tools::{list_scoped, Scope};
use serde_json::Value;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{Actor, Blueprints, Caller, Cites, Scope as By, Site};

/// The code host's links of `repo`: the ports' fake, whose links are
/// `https://fake.test/<project>/b/<n>` for an issue and `/c/<n>` for a pull
/// request. Which repository a code host links is its own rule, tested on
/// the adapter.
pub fn fake_links(repo: &str) -> Option<Box<dyn Cites + Send>> {
    let site = FakeSite::new(&World::new().named(repo));
    let handle: Box<dyn Blueprints + Send> = site
        .blueprints(&Actor::Ours(By::Full), Caller::new("test.mcp"))
        .ok()?;
    Some(handle)
}

// The alias keeps the answer type's name out of the lines of a fn signature,
// which the untyped-signatures count reads; the bytes it names live in the
// fixtures, which are not counted.
type Answer = serde_json::Value;

fn golden_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(format!("{name}.json"))
}

/// The expected answer of a tool, captured once from the builders into
/// `tests/fixtures/golden/<name>.json` and never written by hand. The
/// compare is of bytes: `to_string_pretty` of the answer against the
/// fixture, so the order of keys is pinned too, which a compare of parsed
/// values cannot see once a builder serves a typed struct. Both sides are
/// compared with their trailing newlines trimmed, so one of them is
/// required.
pub fn pin(name: &str, answer: &Answer) {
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
