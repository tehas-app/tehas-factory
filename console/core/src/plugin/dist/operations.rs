//! An adapter's persisted operations at `dist/operations.json` (#3341): the
//! GraphQL documents its graphql routes name, as
//! `api/adapter-operations.schema.json` describes them. The plugin renders
//! the list and its release carries it; the factory reads it only from the
//! released package, by its vetted hash (#3345). The adapter sends a name
//! and variables, never a document, so the host holds the text here.
//! Vetting reads it as data, every object closed, and holds it to the
//! schema's words and patterns; a test holds this reader and the schema to
//! the same samples. A `null` is refused in every field, as the schema
//! refuses it.

use serde::Deserialize;

/// Where an adapter's release carries its persisted operations.
pub const OPERATIONS: &str = "dist/operations.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    corpus: u8,
    operations: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    name: String,
    #[serde(rename = "type")]
    _type: OperationType,
    sha256: String,
    text: String,
}

/// A document's operation type. A subscription is no word of it.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum OperationType {
    Query,
    Mutation,
}

/// `^[A-Za-z][A-Za-z0-9_]*$`: a document's own operation name.
fn name(s: &str) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(|b| b.is_ascii_alphabetic())
        && b.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `^[0-9a-f]{64}$`: a sha256 in lowercase hex.
fn sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Why `bytes` is not a list of persisted operations of corpus 1, or None
/// when it is.
pub fn refused(bytes: &[u8]) -> Option<String> {
    let l: List = match serde_json::from_slice(bytes) {
        Ok(l) => l,
        Err(e) => {
            return Some(format!(
                "not the operations api/adapter-operations.schema.json describes: {e}"
            ))
        }
    };
    let say = |why: &str| {
        Some(format!(
            "{why}, as api/adapter-operations.schema.json has it"
        ))
    };
    if l.corpus != 1 {
        return say("corpus is 1");
    }
    if l.operations.is_empty() {
        return say("operations hold one or more");
    }
    for o in &l.operations {
        if !name(&o.name) {
            return say("an operation's name is A-Z or a-z, then those, 0-9 and _");
        }
        if !sha256(&o.sha256) {
            return say("an operation's sha256 is 64 of 0-9 and a-f");
        }
        if o.text.is_empty() {
            return say("an operation's text is not empty");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::refused;
    use crate::plugin::schema::{api, closed, fits};
    use serde_json::{json, Value};

    /// The sample of api/ fits the schema and the reader, and each change
    /// the schema refuses, the reader refuses too.
    #[test]
    fn the_reader_and_the_schema_take_the_same_lists() {
        let schema = api("adapter-operations.schema.json");
        closed(&schema);
        let sample = api("adapter-operations.sample.json");
        assert!(fits(&sample, &schema));
        assert_eq!(refused(sample.to_string().as_bytes()), None);
        let bent: [(&str, Value); 9] = [
            ("/corpus", json!(2)),
            ("/operations", json!([])),
            ("/operations/0/name", json!("9Ticket")),
            ("/operations/0/name", json!("Ticket.extras")),
            ("/operations/0/type", json!("subscription")),
            ("/operations/0/sha256", json!("D46092")),
            ("/operations/0/sha256", json!("g".repeat(64))),
            ("/operations/0/text", json!("")),
            ("/operations/0/text", json!(1)),
        ];
        for (at, v) in bent {
            let mut l = sample.clone();
            *l.pointer_mut(at).unwrap() = v.clone();
            assert!(!fits(&l, &schema), "the schema took {v} at {at}");
            assert!(
                refused(l.to_string().as_bytes()).is_some(),
                "the reader took {v} at {at}"
            );
        }
        for at in [
            "/corpus",
            "/operations",
            "/operations/0/name",
            "/operations/0/type",
            "/operations/0/sha256",
            "/operations/0/text",
        ] {
            let mut l = sample.clone();
            *l.pointer_mut(at).unwrap() = Value::Null;
            assert!(!fits(&l, &schema), "the schema took null at {at}");
            assert!(
                refused(l.to_string().as_bytes()).is_some(),
                "the reader took null at {at}"
            );
        }
        for (at, key) in [("", "extra"), ("/operations/0", "variables")] {
            let mut l = sample.clone();
            l.pointer_mut(at).unwrap()[key] = json!("x");
            assert!(!fits(&l, &schema), "the schema took {key} at {at:?}");
            assert!(
                refused(l.to_string().as_bytes()).is_some(),
                "the reader took {key} at {at:?}"
            );
        }
        for field in ["name", "type", "sha256", "text"] {
            let mut l = sample.clone();
            l["operations"][0].as_object_mut().unwrap().remove(field);
            assert!(!fits(&l, &schema), "the schema took no {field}");
            assert!(
                refused(l.to_string().as_bytes()).is_some(),
                "the reader took no {field}"
            );
        }
        for bytes in [&b"not json"[..], b"[]", b"{\"corpus\": 1}"] {
            assert!(
                refused(bytes).is_some(),
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}
