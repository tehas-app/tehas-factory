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
//!
//! [`read`] runs every check vetting runs on the file and gives the list
//! back as typed data, and [`refused`] is its refusal. The host reads the
//! list through [`super::read_adapter`], beside the route table that
//! names its operations.

use serde::Deserialize;

/// Where an adapter's release carries its persisted operations.
pub const OPERATIONS: &str = "dist/operations.json";

/// A list of persisted operations [`read`] took. Only [`read`] makes one.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Operations {
    pub corpus: u8,
    pub operations: Vec<Operation>,
}

/// One persisted operation as the plugin's file holds it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Operation {
    pub name: String,
    #[serde(rename = "type")]
    pub op_type: OperationType,
    /// The sha256 the plugin wrote beside its text. The host takes an
    /// operation's sha256 from the signed vetted entry or its own corpus,
    /// never from this field: a plugin writes the text and this together.
    pub sha256: String,
    pub text: String,
}

/// A document's operation type. A subscription is no word of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OperationType {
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
    read(bytes).err()
}

/// The persisted operations `bytes` holds, held to every check vetting
/// runs on the file alone, or why it is not a list of corpus 1.
pub fn read(bytes: &[u8]) -> Result<Operations, String> {
    let l: Operations = serde_json::from_slice(bytes).map_err(|e| {
        format!("not the operations api/adapter-operations.schema.json describes: {e}")
    })?;
    let say = |why: &str| {
        Err(format!(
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
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::{read, OperationType};
    use crate::plugin::schema::{api, closed, fits};
    use serde_json::{json, Value};

    /// Every list of these tests goes through both readers: `read`
    /// refuses what `refused` refuses, in the same words, and takes the
    /// rest.
    fn refused(bytes: &[u8]) -> Option<String> {
        let said = super::refused(bytes);
        assert_eq!(
            read(bytes).err(),
            said,
            "{}",
            String::from_utf8_lossy(bytes)
        );
        said
    }

    /// A read of the schema's sample gives back each operation's name,
    /// type, sha256 and text.
    #[test]
    fn a_read_gives_back_the_list_s_values() {
        let sample = api("adapter-operations.sample.json");
        let l = read(sample.to_string().as_bytes()).unwrap();
        assert_eq!(l.corpus, 1);
        assert_eq!(l.operations.len(), 2);
        for (o, want) in l
            .operations
            .iter()
            .zip(sample["operations"].as_array().unwrap())
        {
            assert_eq!(o.name, want["name"].as_str().unwrap());
            assert_eq!(o.sha256, want["sha256"].as_str().unwrap());
            assert_eq!(o.text, want["text"].as_str().unwrap());
        }
        assert_eq!(l.operations[0].name, "TicketExtras");
        assert_eq!(l.operations[0].op_type, OperationType::Query);
        assert_eq!(l.operations[1].name, "LabelAdd");
        assert_eq!(l.operations[1].op_type, OperationType::Mutation);
    }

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
