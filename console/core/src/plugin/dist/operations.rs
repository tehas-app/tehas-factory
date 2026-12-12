//! An adapter's persisted operations at `dist/operations.json` (#3341): the
//! GraphQL documents its graphql routes name, as
//! `api/adapter-operations.schema.json` describes them. The plugin renders
//! the list and its release carries it; the factory reads it only from the
//! released package, by its vetted hash (#3345). The adapter sends a name
//! and variables, never a document, so the host holds the text here.
//! Vetting reads it as data, every object closed, and holds it to the
//! schema's words and patterns; a test holds this reader and the schema to
//! the same samples. A `null` is refused in every field, as the schema
//! refuses it. A name given twice is refused: a route is held to the one
//! operation of its name.
//!
//! [`read`] runs every check vetting runs on the file and gives the list
//! back as typed data. The host reads an adapter's list through
//! [`super::read_adapter`], beside the route table that names its
//! operations.

/// Where an adapter's release carries its persisted operations.
pub const OPERATIONS: &str = "dist/operations.json";

/// A list of persisted operations [`read`] took. Only [`read`] makes one:
/// serde does not, so no check is skipped.
///
/// ```compile_fail
/// use tehas_core::plugin::dist::operations::Operations;
/// let _ = serde_json::from_slice::<Operations>(b"{}");
/// ```
///
/// The same names, read through [`read`], do compile:
///
/// ```
/// use tehas_core::plugin::dist::operations::{read, Operations};
/// let l: Option<Operations> = read(b"{}").ok();
/// assert_eq!(l, None);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Operations {
    /// The corpus the list is written for: 1.
    pub(crate) corpus: u8,
    /// The operations the list holds, in the file's order.
    pub operations: Vec<Operation>,
}

/// One persisted operation as the plugin's file holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Operation {
    /// The document's own operation name, which a graphql route names.
    pub name: String,
    /// The document's operation type.
    pub op_type: OperationType,
    /// The sha256 the plugin wrote beside its text. The host takes an
    /// operation's sha256 from its own corpus, never from this field: a
    /// plugin writes the text and this together.
    pub sha256: String,
    /// The GraphQL document.
    pub text: String,
}

words! {
    /// A document's operation type. A subscription is no word of it.
    pub enum OperationType, read as OperationWord in "lowercase" {
        Query,
        Mutation,
    }
}

/// What serde reads: private, so only [`super::read`] builds the types
/// above, and named as before so a refusal of the shape reads the same.
mod wire {
    use super::OperationWord;
    use serde::Deserialize;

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
        op_type: OperationWord,
        sha256: String,
        text: String,
    }

    pub(super) fn list(bytes: &[u8]) -> serde_json::Result<super::Operations> {
        let l: List = serde_json::from_slice(bytes)?;
        let operations = l.operations.into_iter().map(|o| super::Operation {
            name: o.name,
            op_type: o.op_type.into(),
            sha256: o.sha256,
            text: o.text,
        });
        Ok(super::Operations {
            corpus: l.corpus,
            operations: operations.collect(),
        })
    }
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
#[cfg(test)]
pub(crate) fn refused(bytes: &[u8]) -> Option<String> {
    read(bytes).err()
}

/// The persisted operations `bytes` holds, held to every check vetting
/// runs on the file alone, or why it is not a list of corpus 1. The host
/// reads an adapter's list through [`super::read_adapter`], beside its
/// route table, and reads its own query corpus through this, to hold each
/// adapter operation to the corpus. A route table is read only through
/// [`super::read_adapter`].
pub fn read(bytes: &[u8]) -> Result<Operations, String> {
    let l = wire::list(bytes).map_err(|e| {
        format!(
            "not the operations api/adapter-operations.schema.json describes: {}",
            super::super::shown(&e.to_string(), false)
        )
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
    let mut seen = std::collections::BTreeSet::new();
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
        if !seen.insert(&o.name) {
            return Err(format!(
                "the operation {} is named twice",
                super::super::shown(&o.name, true)
            ));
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

    /// A name given twice would let a route's type be held to whichever
    /// came first, so the list is refused in either order.
    #[test]
    fn an_operation_named_twice_is_refused() {
        let sample = api("adapter-operations.sample.json");
        let query = sample["operations"][0].clone();
        let mut mutation = query.clone();
        mutation["type"] = json!("mutation");
        for pair in [[&query, &mutation], [&mutation, &query]] {
            let mut l = sample.clone();
            l["operations"] = json!(pair);
            assert_eq!(
                refused(l.to_string().as_bytes()).as_deref(),
                Some("the operation TicketExtras is named twice"),
                "{l}"
            );
        }
    }

    /// A refusal of the shape reads as it did before the typed read: serde
    /// names the private struct it reads, not the public one.
    #[test]
    fn a_refusal_of_the_shape_reads_as_before() {
        let why = refused(b"1").unwrap_or_default();
        assert!(
            why.starts_with(
                "not the operations api/adapter-operations.schema.json describes: \"invalid type: integer `1`, expected struct List"
            ),
            "{why}"
        );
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

    /// A key the list does not know and a word none of its own are copied
    /// from the file into the reason: quoted, every character that does
    /// not print escaped, and cut.
    #[test]
    fn a_parse_error_shows_the_file_s_text_escaped_and_cut() {
        let k = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
        let sample = api("adapter-operations.sample.json");
        let mut unknown = sample.clone();
        unknown[k.as_str()] = json!(1);
        let mut word = sample.clone();
        word["operations"][0]["type"] = json!(k);
        let mut got = Vec::new();
        for (what, t) in [("an unknown key", unknown), ("an unknown word", word)] {
            match refused(t.to_string().as_bytes()) {
                None => got.push(format!("{what}: read")),
                Some(why) => {
                    got.extend(super::super::super::unruly(&why).map(|e| format!("{what}: {e}")))
                }
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }
}
