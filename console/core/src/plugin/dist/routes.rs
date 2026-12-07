//! An adapter's route table at `dist/routes.json` (#3301): mapping 1 of the
//! adapter's port, as `api/adapter-routes.schema.json` describes it. The
//! plugin renders it and its release carries it; the factory reads it only
//! from the released package, by its vetted hash (#3345). Vetting reads it
//! as data, every object closed, and holds it to the schema's words and
//! patterns; a test holds this reader and the schema to the same samples.
//! A field left out is absent, and a `null` is refused in every field, as
//! the schema refuses it.

use serde::{Deserialize, Deserializer};

/// Where an adapter's release carries its route table: the one file of
/// `dist/` that is neither code, a page nor a module.
pub const ROUTES: &str = "dist/routes.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    mapping: u8,
    origins: Vec<Origin>,
    routes: Vec<Route>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Origin {
    id: String,
    host: String,
    #[serde(rename = "credential")]
    _credential: Credential,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Credential {
    Factory,
    Person,
    None,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    operation: String,
    #[serde(rename = "kind")]
    _kind: RouteKind,
    #[serde(default, deserialize_with = "present")]
    #[serde(rename = "method")]
    _method: Option<Method>,
    #[serde(default, deserialize_with = "present")]
    path: Option<String>,
    origin: String,
    #[serde(default)]
    keys: Vec<(String, String)>,
    pools: Vec<Pool>,
    #[serde(rename = "credential")]
    _credential: Credential,
    #[serde(default, deserialize_with = "present")]
    #[serde(rename = "accept")]
    _accept: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[serde(rename = "expect_size")]
    _expect_size: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[serde(rename = "limit")]
    _limit: Option<String>,
    #[serde(default, deserialize_with = "present")]
    when: Option<When>,
    #[serde(default)]
    variables: Vec<Variable>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum RouteKind {
    Rest,
    Graphql,
    Sink,
}

#[derive(Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum Method {
    Get,
    Post,
    Patch,
    Put,
    Delete,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Pool {
    Calls,
    Priced,
    Search,
    Writes,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct When {
    after: String,
    status: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variable {
    name: String,
    #[serde(rename = "ty")]
    _ty: String,
    #[serde(rename = "source")]
    _source: Source,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    Instance,
    Argument,
}

/// An optional field that is there holds a value: a `null` is refused, as
/// no type of the schema allows it, and only a field left out is absent.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// A word of the shape `first` then `rest`, each byte by its test.
fn word(s: &str, first: fn(u8) -> bool, rest: fn(u8) -> bool) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(first) && b.all(rest)
}

fn lower(b: u8) -> bool {
    b.is_ascii_lowercase()
}

/// `^[a-z][a-z0-9-]*$`: an origin's id.
fn id(s: &str) -> bool {
    word(s, lower, |b| lower(b) || b.is_ascii_digit() || b == b'-')
}

/// `^[a-z][a-z0-9.]*$`: an operation.
fn operation(s: &str) -> bool {
    word(s, lower, |b| lower(b) || b.is_ascii_digit() || b == b'.')
}

/// Why `bytes` is not a route table of mapping 1, or None when it is.
pub fn refused(bytes: &[u8]) -> Option<String> {
    let t: Table = match serde_json::from_slice(bytes) {
        Ok(t) => t,
        Err(e) => {
            return Some(format!(
                "not the route table api/adapter-routes.schema.json describes: {e}"
            ))
        }
    };
    let say = |why: &str| Some(format!("{why}, as api/adapter-routes.schema.json has it"));
    if t.mapping != 1 {
        return say("mapping is 1");
    }
    if t.origins.is_empty() || t.routes.is_empty() {
        return say("origins and routes each hold one or more");
    }
    for o in &t.origins {
        if !id(&o.id) {
            return say("an origin's id is a-z, then a-z, 0-9 and -");
        }
        let host = |b: u8| lower(b) || b.is_ascii_digit() || b == b'.' || b == b'-';
        if o.host.is_empty() || !o.host.bytes().all(host) {
            return say("an origin's host is a-z, 0-9, . and -");
        }
    }
    for r in &t.routes {
        if !operation(&r.operation) || r.when.as_ref().is_some_and(|w| !operation(&w.after)) {
            return say("an operation is a-z, then a-z, 0-9 and .");
        }
        if !id(&r.origin) {
            return say("a route's origin is a-z, then a-z, 0-9 and -");
        }
        if r.path.as_ref().is_some_and(|p| !p.starts_with('/')) {
            return say("a route's path starts with /");
        }
        if r.pools.is_empty() {
            return say("a route names one or more pools");
        }
        let key = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if r.keys
            .iter()
            .any(|(k, _)| !word(k, |b| b.is_ascii_alphabetic() || b == b'_', key))
        {
            return say("a key's name is A-Z, a-z and _, then those and 0-9");
        }
        if r.when
            .as_ref()
            .is_some_and(|w| !(100..=599).contains(&w.status))
        {
            return say("a status is 100 to 599");
        }
        let name = |b: u8| lower(b) || b.is_ascii_digit() || b == b'_';
        if r.variables.iter().any(|v| !word(&v.name, lower, name)) {
            return say("a variable's name is a-z, then a-z, 0-9 and _");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::refused;
    use crate::plugin::schema::{api, fits};
    use serde_json::{json, Value};

    /// A table of every field the schema has.
    const TABLE: &str = r#"{
            "mapping": 1,
            "origins": [
                {"id": "api", "host": "api.example.com", "credential": "factory"},
                {"id": "assets", "host": "objects.example.com", "credential": "none"}
            ],
            "routes": [{
                "operation": "issues.get",
                "kind": "rest",
                "method": "GET",
                "path": "/items/{owner}/{number}",
                "origin": "api",
                "keys": [["number", "u64"]],
                "pools": ["calls"],
                "credential": "factory",
                "accept": "application/json",
                "expect_size": "small",
                "limit": "one page",
                "when": {"after": "issues.list", "status": 304},
                "variables": [{"name": "owner", "ty": "string", "source": "instance"}]
            }, {
                "operation": "events.post",
                "kind": "sink",
                "origin": "api",
                "pools": ["priced", "calls"],
                "credential": "person"
            }]
        }"#;

    /// Each change the schema refuses, the reader refuses too, and the
    /// whole table fits both.
    #[test]
    fn the_reader_and_the_schema_take_the_same_tables() {
        let schema = api("adapter-routes.schema.json");
        let t: Value = serde_json::from_str(TABLE).unwrap();
        assert!(fits(&t, &schema));
        assert_eq!(refused(t.to_string().as_bytes()), None);
        let bent: [(&str, Value); 17] = [
            ("/mapping", json!(2)),
            ("/origins", json!([])),
            ("/routes", json!([])),
            ("/origins/0/id", json!("Api")),
            ("/origins/0/host", json!("api.example.com:443")),
            ("/origins/0/credential", json!("app")),
            ("/routes/0/operation", json!("Issues.get")),
            ("/routes/0/kind", json!("soap")),
            ("/routes/0/method", json!("HEAD")),
            ("/routes/0/path", json!("repos")),
            ("/routes/0/origin", json!("9api")),
            ("/routes/0/keys", json!([["9n", "u64"]])),
            ("/routes/0/pools", json!([])),
            ("/routes/0/when/status", json!(600)),
            ("/routes/0/when/after", json!("Issues")),
            ("/routes/0/variables/0/name", json!("Owner")),
            ("/routes/0/variables/0/source", json!("env")),
        ];
        for (at, v) in bent {
            let mut t: Value = serde_json::from_str(TABLE).unwrap();
            *t.pointer_mut(at).unwrap() = v;
            assert!(!fits(&t, &schema), "the schema took {at}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took {at}"
            );
        }
        for at in [
            "/routes/0/method",
            "/routes/0/path",
            "/routes/0/keys",
            "/routes/0/accept",
            "/routes/0/expect_size",
            "/routes/0/limit",
            "/routes/0/when",
            "/routes/0/variables",
        ] {
            let mut t: Value = serde_json::from_str(TABLE).unwrap();
            *t.pointer_mut(at).unwrap() = Value::Null;
            assert!(!fits(&t, &schema), "the schema took null at {at}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took null at {at}"
            );
        }
        for (at, key) in [
            ("", "extra"),
            ("/origins/0", "port"),
            ("/routes/0", "body"),
            ("/routes/0/when", "then"),
            ("/routes/0/variables/0", "default"),
        ] {
            let mut t: Value = serde_json::from_str(TABLE).unwrap();
            t.pointer_mut(at).unwrap()[key] = json!("x");
            assert!(!fits(&t, &schema), "the schema took {key} at {at:?}");
            assert!(
                refused(t.to_string().as_bytes()).is_some(),
                "the reader took {key} at {at:?}"
            );
        }
        for bytes in [&b"not json"[..], b"[]", b"{\"mapping\": 1}"] {
            assert!(
                refused(bytes).is_some(),
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}
