// Every node of a persisted read's answer is proved by the request, or
// the whole answer is refused before the adapter sees it. The check runs
// on the host's answer path, `Data::request`, where every answer of
// every port call passes: after the gate let the request out, and before
// a byte of the answer reaches the component. A persisted read is known
// by the route it must take, a POST to the endpoint alone (`located`); a
// rest answer is no persisted read and passes unwalked.
//
// The proof is the request, at two layers the adapter cannot reach: the
// gate fills the repository's owner and name from the instance alone,
// and the table sends only the corpus's own text, whose rooted reads ask
// `repository(owner: $owner, name: $name)`. So the root of the answer is
// the instance's by construction, and the walk starts there: it reads
// the whole answer with the host's own strict reader (mint's, which
// keeps a name that came twice rather than quietly keeping the last),
// and classifies every key of the data by what the request reaches.
// Nodes under the root inherit its proof: they are read as the instance
// says they are. A reference to another repository passes as a stub of
// its coordinates alone, for the frozen port carries those, and the
// adapter cannot choose them; with content under them the answer is
// refused. An account carries its typename, login, number and date
// alone, each of them a scalar, and proves nothing, no one's. The
// `viewer` passes as the account of the credential the host itself
// attaches, of its typename, login and number alone, each a scalar.
// An item of `nodes(ids:)` is refused whoever it is, for the ids come
// from the adapter and no request anchored them. A `repository`, a
// `baseRepository` or a `nameWithOwner` met under an anchored node must
// name the instance's own, by the root's number or, where the root
// carries none, the instance's name apart from ASCII case. Anything else
// of the answer, a root the request has no anchor for as much as a node
// of another repository, refuses the whole answer. The reason names the
// count alone: no id value, no name of another repository and nothing
// else of the answer reaches a line or the adapter.

use crate::egress::config::mint::{read, Number, Word};

/// The response keys of reference positions: nodes that other
/// repositories may link to the instance's, which pass as stubs of
/// their coordinates alone and carry nothing else foreign.
const REFERENCE_KEYS: [&str; 9] = [
    "closingIssuesReferences",
    "closers",
    "closedByPullRequestsReferences",
    "blockedBy",
    "subIssues",
    "parent",
    "source",
    "closer",
    "blockingIssue",
];

/// The response keys of accounts: actors of content, whose objects
/// carry a typename, a login, a number and a date, each a scalar, and
/// prove nothing.
const ACCOUNT_KEYS: [&str; 7] = [
    "author", "editor", "actor", "assignee", "assignees", "mergedBy", "tagger",
];

/// The keys an account object may carry.
const ACCOUNT_VALUE_KEYS: [&str; 4] = ["__typename", "login", "databaseId", "date"];

/// The keys a foreign reference may carry to pass as a stub: coordinates
/// and links, no content.
const STUB_KEYS: [&str; 7] = [
    "__typename",
    "number",
    "state",
    "merged",
    "url",
    "repository",
    "baseRepository",
];

/// The keys an identity of a repository may carry.
const IDENTITY_KEYS: [&str; 2] = ["databaseId", "nameWithOwner"];

/// The shape of a connection around a list of nodes, and of a count of
/// them, named once beside the corpus: the keys are data the check is
/// given, not keys it writes.
const CONNECTION: &str = include_str!("fixtures/connection.json");

/// The keys of a connection, read from [`CONNECTION`]: the text array
/// of its `"keys"`. A table that does not read, or a key of no text,
/// gives no keys: nothing of an answer then reads as a connection, and
/// its nodes are held. The check fails closed on its own words.
fn connection_keys() -> Vec<String> {
    match read(CONNECTION.as_bytes()) {
        Some(Word::Object(entries)) => match entries.iter().find(|(k, _)| k == "keys") {
            Some((_, Word::Array(items))) if items.iter().all(|i| matches!(i, Word::Text(_))) => {
                items
                    .iter()
                    .map(|i| match i {
                        Word::Text(t) => t.clone(),
                        _ => unreachable!("checked whole"),
                    })
                    .collect()
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The keys the `viewer` may carry: the credential's own account, which
/// no argument reaches.
const VIEWER_KEYS: [&str; 3] = ["login", "databaseId", "__typename"];

/// The keys a node with no identity may carry: a commit is no node, and
/// a typename alone is none either.
const COMMIT_KEYS: [&str; 2] = ["__typename", "oid"];

/// Why the answer of a persisted read is refused, or None when every
/// node of it can be proved from the request. `repository` is the
/// instance's, `owner/name`, as the loaded table holds it. The reason
/// names the count of the nodes the check could not prove and nothing
/// else of the answer.
fn refused_persisted_answer(body: &[u8], repository: Option<&str>) -> Option<String> {
    let (owner, name) = match repository.and_then(|r| r.split_once('/')) {
        Some(parts) => parts,
        None => {
            return Some(
                "the answer of a persisted read is held: the host knows no repository of the instance to prove it against"
                    .to_string(),
            )
        }
    };
    let top = match read(body) {
        Some(Word::Object(top)) => top,
        _ => {
            return Some(
                "the answer of a persisted read is held: it is not the JSON of one".to_string(),
            )
        }
    };
    // The `data` alone is walked: an `errors` entry names a node the
    // upstream did not resolve, an `extensions` one is the upstream's
    // own, and a `data` of none, or of none at all, resolves to nothing
    // there is to prove.
    let mut foreign = 0;
    for (key, value) in &top {
        if key != "data" {
            continue;
        }
        foreign += match value {
            Word::Object(entries) => held_root(entries, owner, name),
            Word::Null => 0,
            _ => 1,
        };
    }
    (foreign > 0).then(|| {
        format!(
            "the answer of a persisted read is held: {foreign} {} of it cannot be proved the instance's",
            if foreign == 1 { "node" } else { "nodes" }
        )
    })
}

/// The count of nodes the check cannot prove at the root of the data:
/// each key is checked as the request anchors it, and an entry of a name
/// that came twice is checked as twice.
fn held_root(entries: &[(String, Word)], owner: &str, name: &str) -> usize {
    let mut foreign = 0;
    for (key, value) in entries {
        match key.as_str() {
            "repository" => match value {
                Word::Null => {}
                Word::Object(repo) => {
                    let here = number_of(repo, "databaseId");
                    foreign += own_root(repo, here, owner, name);
                }
                _ => foreign += 1,
            },
            "search" => match value {
                Word::Null => {}
                Word::Object(search) => foreign += own(search, None, owner, name),
                _ => foreign += 1,
            },
            "viewer" => foreign += held_viewer(value),
            "nodes" => foreign += held_ids(value),
            _ => foreign += 1,
        }
    }
    foreign
}

/// The count within the root's own object. Its `nameWithOwner`,
/// `repository` and `baseRepository` are not read again: the request
/// named this repository by owner and name, and reading its name off the
/// answer again would refuse a repository the instance renamed.
fn own_root(entries: &[(String, Word)], here: Option<u64>, owner: &str, name: &str) -> usize {
    let mut foreign = 0;
    for (key, value) in entries {
        if matches!(key.as_str(), "repository" | "baseRepository" | "nameWithOwner") {
            continue;
        }
        foreign += own_entry(key, value, here, owner, name);
    }
    foreign
}

/// The count within an object the request proved: a reference position
/// and an account are read as their own classes, an identity met here
/// must name the instance, and anything else is read under it, deeper.
fn own(entries: &[(String, Word)], here: Option<u64>, owner: &str, name: &str) -> usize {
    let mut foreign = 0;
    for (key, value) in entries {
        foreign += own_entry(key, value, here, owner, name);
    }
    foreign
}

/// The count within one key and value of a proven object.
fn own_entry(key: &str, value: &Word, here: Option<u64>, owner: &str, name: &str) -> usize {
    if REFERENCE_KEYS.contains(&key) {
        return reference(value, here, owner, name);
    }
    if ACCOUNT_KEYS.contains(&key) {
        return account(value);
    }
    match key {
        "repository" | "baseRepository" => {
            if identity_owns(value, here, owner, name) {
                0
            } else {
                1
            }
        }
        "nameWithOwner" => match value {
            Word::Text(t) if t.eq_ignore_ascii_case(&format!("{owner}/{name}")) => 0,
            _ => 1,
        },
        _ => held_value(value, here, owner, name),
    }
}

/// The count of nodes the check cannot prove within `value`, seen under
/// an object the request proved.
fn held_value(value: &Word, here: Option<u64>, owner: &str, name: &str) -> usize {
    match value {
        Word::Object(entries) => own(entries, here, owner, name),
        Word::Array(items) => items
            .iter()
            .map(|i| held_value(i, here, owner, name))
            .sum(),
        _ => 0,
    }
}

/// The count within a reference position: a connection of nodes, a count
/// of them, or the one node the position names.
fn reference(value: &Word, here: Option<u64>, owner: &str, name: &str) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            let conn = connection_keys();
            let connection = entries.iter().all(|(k, _)| conn.iter().any(|c| c == k));
            if connection {
                match entries.iter().find(|(k, _)| k == "nodes").map(|(_, v)| v) {
                    Some(Word::Array(items)) => items
                        .iter()
                        .map(|i| reference_node(i, here, owner, name))
                        .sum(),
                    Some(Word::Null) | None => 0,
                    _ => 1,
                }
            } else {
                reference_node(value, here, owner, name)
            }
        }
        _ => 1,
    }
}

/// The count within one node of a reference position. The instance's
/// own, by the root's number or by its name where the root carries none,
/// is read under itself. A node of no identity at all is a commit or a
/// typename, and no node. A foreign one passes as a stub of coordinates
/// alone, each of them a scalar; a key beyond them, or one of them
/// carrying an object or an array, is unproven.
fn reference_node(item: &Word, here: Option<u64>, owner: &str, name: &str) -> usize {
    let entries = match item {
        Word::Object(entries) => entries,
        Word::Null => return 0,
        _ => return 1,
    };
    let id = entries
        .iter()
        .find(|(k, _)| k == "repository" || k == "baseRepository");
    match id {
        Some((_, v)) if identity_owns(v, here, owner, name) => own(entries, here, owner, name),
        Some(_) => {
            let stub = entries.iter().all(|(k, _)| STUB_KEYS.contains(&k.as_str()))
                && entries.iter().all(|(k, v)| match k.as_str() {
                    "repository" | "baseRepository" => stub_identity(v),
                    _ => scalar(v),
                });
            if stub {
                0
            } else {
                1
            }
        }
        None => {
            let values = entries.iter().all(|(_, v)| scalar(v));
            let shape = entries.iter().all(|(k, _)| COMMIT_KEYS.contains(&k.as_str()))
                || entries.iter().all(|(k, _)| STUB_KEYS.contains(&k.as_str()));
            if values && shape {
                0
            } else {
                1
            }
        }
    }
}

/// The count within an account: its typename, login, number and date
/// alone, each of them a scalar, or a connection of accounts so shaped.
/// An id, an object or an array, or a proof key under an account, is
/// unproven: an account proves nothing, whoever it is.
fn account(value: &Word) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            // Read once for the arm: the connection shape, from the table.
            let conn = connection_keys();
            if entries
                .iter()
                .all(|(k, _)| ACCOUNT_VALUE_KEYS.contains(&k.as_str()))
                && entries.iter().all(|(_, v)| scalar(v))
            {
                0
            } else if entries.iter().all(|(k, _)| conn.iter().any(|c| c == k)) {
                match entries.iter().find(|(k, _)| k == "nodes").map(|(_, v)| v) {
                    Some(Word::Array(items)) => items.iter().map(account).sum(),
                    Some(Word::Null) | None => 0,
                    _ => 1,
                }
            } else {
                1
            }
        }
        _ => 1,
    }
}

/// The count for a root `viewer`: the credential's own account, which no
/// argument reaches, of its typename, login and number alone, each of
/// them a scalar.
fn held_viewer(value: &Word) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            let keys = entries.iter().all(|(k, _)| VIEWER_KEYS.contains(&k.as_str()));
            let scalars = entries
                .iter()
                .all(|(_, v)| !matches!(v, Word::Object(_) | Word::Array(_)));
            if keys && scalars {
                0
            } else {
                1
            }
        }
        _ => 1,
    }
}

/// The count for a root `nodes(ids:)`: the ids come from the adapter, so
/// every item the upstream resolved is unproven, and only items of none
/// resolved pass.
fn held_ids(value: &Word) -> usize {
    match value {
        Word::Null => 0,
        Word::Array(items) => items
            .iter()
            .filter(|i| !matches!(i, Word::Null))
            .count(),
        _ => 1,
    }
}

/// Whether `value` is the identity of the instance's own repository: a
/// `databaseId` equal to the root's, or, where the root carries none or
/// the identity does not, a `nameWithOwner` that is the instance's
/// apart from ASCII case. An identity of any other key proves nothing.
fn identity_owns(value: &Word, here: Option<u64>, owner: &str, name: &str) -> bool {
    let entries = match value {
        Word::Object(entries) => entries,
        _ => return false,
    };
    if !entries
        .iter()
        .all(|(k, _)| IDENTITY_KEYS.contains(&k.as_str()))
    {
        return false;
    }
    if let (Some(here), Some(id)) = (here, number_of(entries, "databaseId")) {
        return id == here;
    }
    matches!(
        entries.iter().find(|(k, _)| k == "nameWithOwner").map(|(_, v)| v),
        Some(Word::Text(t)) if t.eq_ignore_ascii_case(&format!("{owner}/{name}"))
    )
}

/// Whether `value` is an identity of the keys a stub's may carry, each
/// of them a scalar: the number and name of a repository, never a whole
/// object in their place.
fn stub_identity(value: &Word) -> bool {
    matches!(value, Word::Object(entries) if entries
        .iter()
        .all(|(k, _)| IDENTITY_KEYS.contains(&k.as_str()))
        && entries.iter().all(|(_, v)| scalar(v)))
}

/// Whether `value` is neither an object nor an array: a stub's
/// coordinate, an account's value and an identity's number and name are
/// scalars, and anything else in their place is content.
fn scalar(value: &Word) -> bool {
    !matches!(value, Word::Object(_) | Word::Array(_))
}

/// The number `key` of `entries`, where it is one.
fn number_of(entries: &[(String, Word)], key: &str) -> Option<u64> {
    entries.iter().find(|(k, _)| k == key).and_then(|(_, v)| match v {
        Word::Number(Number::Pos(n)) => Some(*n),
        _ => None,
    })
}
