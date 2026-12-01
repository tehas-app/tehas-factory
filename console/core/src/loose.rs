//! A key of a small document, read in the one shape its reader takes. A
//! reader that wants a number, a word, a flag or a list of numbers at a key
//! tells that shape from any other without failing the whole document, so an
//! odd value is the reader's own answer (none, empty, unreadable), as it was
//! when the reader asked a parsed document for it key by key.

use serde::de::{Deserializer, IgnoredAny};
use serde::Deserialize;
use std::collections::BTreeMap;

/// One value of a key. Null is not here: a document's keys are read as
/// `Option<Loose>`, so a null is None and an absent key is no entry.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Loose {
    /// A whole number of zero or more.
    Whole(u64),
    Text(String),
    Flag(bool),
    /// A list of whole numbers of zero or more.
    Wholes(Vec<u64>),
    /// Any other value: a negative or fractional number, another list, an
    /// object.
    Other(IgnoredAny),
}

/// The top-level keys of a document, None when it is no object.
pub(crate) fn keys<'de, D: Deserializer<'de>>(doc: D) -> Option<BTreeMap<String, Option<Loose>>> {
    BTreeMap::deserialize(doc).ok()
}

/// The word at a key, None when the key holds no string or is not there.
pub(crate) fn text(keys: &BTreeMap<String, Option<Loose>>, key: &str) -> Option<String> {
    match keys.get(key) {
        Some(Some(Loose::Text(s))) => Some(s.clone()),
        _ => None,
    }
}
