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
//
// A node of another repository under `closedByPullRequestsReferences`
// is a closing pull request of that repository, and content under it
// refuses the whole page today. No reader of the factory shows a field
// of such a closer beyond its coordinates, so the host cuts the node
// down to them: its stub keys of scalars, its identity reduced to a
// number and a name or kept as null, and nothing else of it. The rest
// of the answer then passes, from the very bytes the origin answered.
// Only the closer nodes themselves are cut: an issue of another
// repository that lists its own closers is no closer, and any other
// node the check cannot prove holds the whole answer as before. A cut
// answer is read by the check again, and it is refused whole unless
// that reading proves every node.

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

/// The one reference position whose nodes are closing pull requests:
/// the only position the host cuts at. Its foreign nodes are cut to
/// their coordinates rather than refused, and a node whose repository
/// key is present but null, of a repository deleted or unseen, is
/// treated as foreign and cut the same way.
const CLOSER_POSITION: &str = "closedByPullRequestsReferences";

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
        return reference(value, key == CLOSER_POSITION, here, owner, name);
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
/// of them, or the one node the position names. `closer` says the
/// position is the closers position of an instance issue, whose foreign
/// nodes the host may cut to their coordinates.
fn reference(value: &Word, closer: bool, here: Option<u64>, owner: &str, name: &str) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            let conn = connection_keys();
            let connection = entries.iter().all(|(k, _)| conn.iter().any(|c| c == k));
            if connection {
                match entries.iter().find(|(k, _)| k == "nodes").map(|(_, v)| v) {
                    Some(Word::Array(items)) => items
                        .iter()
                        .map(|i| reference_node(i, closer, here, owner, name))
                        .sum(),
                    Some(Word::Null) | None => 0,
                    _ => 1,
                }
            } else {
                reference_node(value, closer, here, owner, name)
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
/// carrying an object or an array, is unproven. At the closers position
/// the identity of a repository the instance cannot see arrives as
/// null: such a closer is a foreign one for the stub, its null kept as
/// its coordinates give it, and it is the host's to cut.
fn reference_node(
    item: &Word,
    closer: bool,
    here: Option<u64>,
    owner: &str,
    name: &str,
) -> usize {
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
                    "repository" | "baseRepository" => {
                        stub_identity(v) || (closer && matches!(v, Word::Null))
                    }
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

// ------------------------------------------------------------ the cut
//
// The check above counts; the cut below mends what it counted, and only
// the foreign closers of an instance issue among it. The cut splices
// the original bytes: the host has no JSON writer, and a `Word` keeps
// neither a bool's value nor a number that is not a positive integer,
// so a rewritten answer would lose what the answer said. What the cut
// keeps is kept as it lay in the body, between the marks below, and the
// bytes outside them are the answer's own. The span reading beside this
// is the mint reader's mirror, held to it by a law; the mint's reader
// is the check's one accepted reader and the cut changes none of it.

/// What the host does with a persisted read's answer once the check has
/// spoken. `Checked::Pass` hands on the bytes as they came,
/// `Checked::Cut` the answer with the foreign closers of an instance
/// issue the check refuses spliced down to their coordinates, and
/// `Checked::Refused` the whole answer back with the reason naming the
/// count alone. The shape has no `Debug` on purpose: a cut holds the
/// answer's bytes, and nothing may print them.
enum Checked {
    Pass,
    Cut { body: Vec<u8>, cut: usize },
    Refused { why: String },
}

/// The host's line for a cut: the count of the closers cut, with the
/// noun and the pronoun agreed to it, and nothing else of the answer.
fn cut_line(cut: usize) -> String {
    format!(
        "{cut} closing {} of another repository cut to {} coordinates",
        if cut == 1 { "pull request" } else { "pull requests" },
        if cut == 1 { "its" } else { "their" }
    )
}

/// The answer of a persisted read as the host hands it on: unchanged
/// where the check proves every node; cut, and handed on cut, where
/// the check refuses and the closers can be cut so that it proves every
/// node of the cut body; and refused whole where no cut is open or the
/// cut body still holds a node the check cannot prove. The reason
/// names the count of the unproven nodes of the answer as it came, the
/// same line the check names on its own.
fn checked_persisted_answer(body: &[u8], repository: Option<&str>) -> Checked {
    let why = match refused_persisted_answer(body, repository) {
        None => return Checked::Pass,
        Some(why) => why,
    };
    let (cut_body, cut) = match cut_plan(body, repository) {
        Some(cut) => cut,
        None => return Checked::Refused { why },
    };
    match refused_persisted_answer(&cut_body, repository) {
        None => Checked::Cut {
            body: cut_body,
            cut,
        },
        Some(_) => Checked::Refused { why },
    }
}

/// The marks of the cut within an answer: the byte span of each closer
/// to cut and the bytes it keeps, in body order, spliced into the body.
/// None where the answer cannot be read twice the same way, or holds no
/// closer to cut: the answer is refused whole, as the check said.
fn cut_plan(body: &[u8], repository: Option<&str>) -> Option<(Vec<u8>, usize)> {
    let (owner, name) = repository?.split_once('/')?;
    let top = read(body)?;
    let spans = read_spans(body)?;
    let mut marks: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    plan_answer(&top, &spans, owner, name, &mut marks)?;
    if marks.is_empty() {
        return None;
    }
    marks.sort_by_key(|(from, _, _)| *from);
    let mut out = Vec::with_capacity(body.len());
    let mut at = 0;
    for (from, to, kept) in &marks {
        if *from < at || to <= from {
            return None;
        }
        out.extend_from_slice(&body[at..*from]);
        out.extend_from_slice(kept);
        at = *to;
    }
    out.extend_from_slice(&body[at..]);
    Some((out, marks.len()))
}

/// The marks within one answer, walked as [`refused_persisted_answer`]
/// walks it: the same keys under the same anchors, so a node the walk
/// never sees is never cut. A disagreement between the word tree and
/// the spans gives no marks at all.
fn plan_answer(
    top: &Word,
    span: &Spanned,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(pairs) = top else {
        return Some(());
    };
    let (_, w, e) = zip_obj(pairs, span)?.into_iter().find(|(k, _, _)| *k == "data")?;
    plan_data(w, &e.value, owner, name, marks)
}

/// The data root, walked as [`held_root`] walks it: only the roots the
/// request anchors hold a closer to cut.
fn plan_data<'s>(
    w: &Word,
    s: &'s Spanned<'s>,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(pairs) = w else {
        return Some(());
    };
    for (key, vw, ve) in zip_obj(pairs, s)? {
        match key {
            "repository" => {
                if let Word::Object(rp) = vw {
                    let repo = zip_obj(rp, &ve.value)?;
                    let here = repo
                        .iter()
                        .find(|(k, _, _)| *k == "databaseId")
                        .and_then(|(_, w, _)| match w {
                            Word::Number(Number::Pos(n)) => Some(*n),
                            _ => None,
                        });
                    for (k, kw, ke) in &repo {
                        if matches!(*k, "repository" | "baseRepository" | "nameWithOwner") {
                            continue;
                        }
                        plan_entry(k, kw, &ke.value, here, owner, name, marks)?;
                    }
                }
            }
            "search" => plan_own(vw, &ve.value, None, owner, name, marks)?,
            _ => {}
        }
    }
    Some(())
}

/// One entry under a proven object, walked as [`own_entry`] walks it.
fn plan_entry(
    key: &str,
    w: &Word,
    s: &Spanned,
    here: Option<u64>,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    if REFERENCE_KEYS.contains(&key) {
        return plan_reference(key == CLOSER_POSITION, w, s, here, owner, name, marks);
    }
    if ACCOUNT_KEYS.contains(&key) {
        return Some(());
    }
    match key {
        "repository" | "baseRepository" | "nameWithOwner" => Some(()),
        _ => plan_value(w, s, here, owner, name, marks),
    }
}

/// The value under a proven object, walked as [`held_value`] walks it.
fn plan_value<'s>(
    w: &Word,
    s: &'s Spanned<'s>,
    here: Option<u64>,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    match w {
        Word::Object(_) => plan_own(w, s, here, owner, name, marks),
        Word::Array(items) => {
            if items.len() != s.items.len() {
                return None;
            }
            for (iw, is) in items.iter().zip(&s.items) {
                plan_value(iw, is, here, owner, name, marks)?;
            }
            Some(())
        }
        _ => Some(()),
    }
}

/// The entries of an object's word and its spans, entry by entry: None
/// where the two readings of one body disagree, which is no cut.
fn zip_obj<'w, 's>(
    pairs: &'w [(String, Word)],
    span: &'s Spanned<'s>,
) -> Option<Vec<(&'w str, &'w Word, &'s SpanEntry<'s>)>> {
    if pairs.len() != span.entries.len() {
        return None;
    }
    pairs
        .iter()
        .zip(span.entries.iter())
        .map(|((k, w), e)| (k == &e.key).then_some((k.as_str(), w, e)))
        .collect()
}

/// A reference position, walked as [`reference`] walks it.
fn plan_reference(
    closer: bool,
    w: &Word,
    s: &Spanned,
    here: Option<u64>,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(pairs) = w else {
        return Some(());
    };
    let z = zip_obj(pairs, s)?;
    let conn = connection_keys();
    if z.iter().all(|(k, _, _)| conn.iter().any(|c| c == k)) {
        if let Some((_, Word::Array(items), ne)) = z.iter().find(|(k, _, _)| *k == "nodes") {
            if items.len() != ne.value.items.len() {
                return None;
            }
            for (iw, is) in items.iter().zip(&ne.value.items) {
                plan_reference_node(closer, iw, is, here, owner, name, marks)?;
            }
        }
    } else {
        plan_reference_node(closer, w, s, here, owner, name, marks)?;
    }
    Some(())
}

/// One node of a reference position, walked as [`reference_node`]
/// walks it. An own node is walked under itself: its own closers, if it
/// lists any, may cut. At the closers position a node marks its cut
/// only where [`reference_node`] counts it as one the check refuses: a
/// node the check passes, a clean stub of coordinates, keeps every byte
/// it came with, whitespace and all, and one whose identity is none at
/// all, or a scalar, marks nothing: the check refuses it whole, as
/// today.
fn plan_reference_node(
    closer: bool,
    w: &Word,
    s: &Spanned,
    here: Option<u64>,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(entries) = w else {
        return Some(());
    };
    let z = zip_obj(entries, s)?;
    let Some((_, iv, _)) = z.iter().find(|(k, _, _)| *k == "repository" || *k == "baseRepository")
    else {
        return Some(());
    };
    if identity_owns(iv, here, owner, name) {
        return plan_own(w, s, here, owner, name, marks);
    }
    if !closer || !matches!(iv, Word::Null | Word::Object(_)) {
        return Some(());
    }
    if reference_node(w, true, here, owner, name) != 1 {
        return Some(());
    }
    if let Some(kept) = kept_bytes(&z, s) {
        marks.push((s.from, s.to, kept));
    }
    Some(())
}

/// An own object, walked as [`own`] walks it.
fn plan_own<'s>(
    w: &Word,
    s: &'s Spanned<'s>,
    here: Option<u64>,
    owner: &str,
    name: &str,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(pairs) = w else {
        return Some(());
    };
    for (k, kw, ke) in zip_obj(pairs, s)? {
        plan_entry(k, kw, &ke.value, here, owner, name, marks)?;
    }
    Some(())
}

/// The bytes a foreign closer node keeps: the original bytes of its
/// coordinate entries alone, in the order they came, wrapped in braces;
/// the identity of another repository keeps its number and name, each a
/// scalar, and a null identity is kept as null. None where the node is
/// no clean closer to cut, and the whole answer is refused instead: a
/// key that came twice, a stub key carrying an object or an array, or
/// two identity keys are no closer's coordinates.
fn kept_bytes<'s>(z: &[(&str, &Word, &SpanEntry<'s>)], s: &'s Spanned<'s>) -> Option<Vec<u8>> {
    let mut names = std::collections::HashSet::with_capacity(z.len());
    for (k, _, _) in z {
        if !names.insert(*k) {
            return None;
        }
    }
    if z.iter()
        .filter(|(k, _, _)| matches!(*k, "repository" | "baseRepository"))
        .count()
        > 1
    {
        return None;
    }
    let mut kept: Vec<Vec<u8>> = Vec::new();
    for (k, w, e) in z {
        match *k {
            "repository" | "baseRepository" => match w {
                Word::Null => kept.push(s.body[e.from..e.value.to].to_vec()),
                Word::Object(inner) => {
                    let iz = zip_obj(inner, &e.value)?;
                    let mut names = std::collections::HashSet::with_capacity(iz.len());
                    for (k, _, _) in &iz {
                        if !names.insert(*k) {
                            return None;
                        }
                    }
                    if iz.iter().all(|(k, w, _)| IDENTITY_KEYS.contains(k) && scalar(w)) {
                        kept.push(s.body[e.from..e.value.to].to_vec());
                        continue;
                    }
                    let mut id = s.body[e.from..e.value.from].to_vec();
                    id.push(b'{');
                    let mut first = true;
                    for (k, w, ke) in &iz {
                        if IDENTITY_KEYS.contains(k) && scalar(w) {
                            if !first {
                                id.push(b',');
                            }
                            first = false;
                            id.extend_from_slice(&s.body[ke.from..ke.value.to]);
                        }
                    }
                    id.push(b'}');
                    kept.push(id);
                }
                _ => {}
            },
            key if STUB_KEYS.contains(&key) => {
                if !scalar(w) {
                    return None;
                }
                kept.push(s.body[e.from..e.value.to].to_vec());
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    out.push(b'{');
    for (i, bytes) in kept.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        out.extend_from_slice(bytes);
    }
    out.push(b'}');
    Some(out)
}

/// A value of the answer with the bytes it came from. The word tree of
/// the same body is read by [`read`] alone; the spans let the cut keep
/// the original bytes, and the plan walks the two together.
struct Spanned<'a> {
    body: &'a [u8],
    from: usize,
    to: usize,
    entries: Vec<SpanEntry<'a>>,
    items: Vec<Spanned<'a>>,
}

/// One entry of a spanned object: the key as text, where the entry
/// began, and its value.
struct SpanEntry<'a> {
    key: String,
    from: usize,
    value: Spanned<'a>,
}

/// The deepest nesting the span reading takes, the mint reader's own.
const SPAN_DEPTH_MAX: usize = 32;

/// Read the whole body as one answer with the span of every value, or
/// nothing: the mirror of the mint's [`read`], the same grammar and the
/// same refusals, kept beside it and held to it by a law. The mint's
/// reader stays the check's one accepted reader, untouched by the cut.
fn read_spans(body: &[u8]) -> Option<Spanned<'_>> {
    let mut at = SpanReader { body, at: 0 };
    let value = at.value(0)?;
    at.spaces();
    (at.at == body.len()).then_some(value)
}

struct SpanReader<'a> {
    body: &'a [u8],
    at: usize,
}

impl<'a> SpanReader<'a> {
    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.body.get(self.at).copied()
    }

    /// Whether the bytes here are `text` exactly, as the mint reader
    /// reads a literal's word or a brace.
    fn word(&mut self, text: &str) -> Option<()> {
        self.body.get(self.at..self.at + text.len())?;
        if self.body[self.at..self.at + text.len()] != *text.as_bytes() {
            return None;
        }
        self.at += text.len();
        Some(())
    }

    fn value(&mut self, depth: usize) -> Option<Spanned<'a>> {
        if depth > SPAN_DEPTH_MAX {
            return None;
        }
        self.spaces();
        let from = self.at;
        let (entries, items) = match self.peek()? {
            b'{' => (self.pairs(depth)?, Vec::new()),
            b'[' => (Vec::new(), self.parts(depth)?),
            b'"' => {
                self.string()?;
                (Vec::new(), Vec::new())
            }
            b't' => {
                self.word("true")?;
                (Vec::new(), Vec::new())
            }
            b'f' => {
                self.word("false")?;
                (Vec::new(), Vec::new())
            }
            b'n' => {
                self.word("null")?;
                (Vec::new(), Vec::new())
            }
            b'-' | b'0'..=b'9' => {
                self.number()?;
                (Vec::new(), Vec::new())
            }
            _ => return None,
        };
        Some(Spanned {
            body: self.body,
            from,
            to: self.at,
            entries,
            items,
        })
    }

    /// An object's entries, each with the byte where its key began.
    fn pairs(&mut self, depth: usize) -> Option<Vec<SpanEntry<'a>>> {
        self.word("{")?;
        self.spaces();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Some(Vec::new());
        }
        let mut entries = Vec::new();
        loop {
            self.spaces();
            let from = self.at;
            let key = self.string()?;
            self.spaces();
            self.word(":")?;
            let value = self.value(depth + 1)?;
            entries.push(SpanEntry { key, from, value });
            self.spaces();
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Some(entries);
                }
                _ => return None,
            }
        }
    }

    /// An array's items.
    fn parts(&mut self, depth: usize) -> Option<Vec<Spanned<'a>>> {
        self.word("[")?;
        self.spaces();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Some(Vec::new());
        }
        let mut items = Vec::new();
        loop {
            self.spaces();
            items.push(self.value(depth + 1)?);
            self.spaces();
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Some(items);
                }
                _ => return None,
            }
        }
    }

    /// A string, read as the mint reader reads one: the text of a key,
    /// the value of any string scanned past, cut keeping bytes alone.
    fn string(&mut self) -> Option<String> {
        self.word("\"")?;
        let mut text = String::new();
        loop {
            let b = self.peek()?;
            self.at += 1;
            match b {
                b'"' => return Some(text),
                b'\\' => {
                    let mark = self.peek()?;
                    self.at += 1;
                    match mark {
                        b'"' | b'\\' | b'/' => text.push(mark as char),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => {
                            text.push(self.escaped()?);
                        }
                        _ => return None,
                    }
                }
                _ if b < 0x20 => return None,
                _ => {
                    self.at -= 1;
                    let start = self.at;
                    while matches!(self.peek(), Some(b) if b != b'"' && b != b'\\' && b >= 0x20) {
                        self.at += 1;
                    }
                    text.push_str(std::str::from_utf8(&self.body[start..self.at]).ok()?);
                }
            }
        }
    }

    /// A `\uXXXX`, and a low surrogate beside a high one, as the mint
    /// reader reads them: a lone surrogate is no character.
    fn escaped(&mut self) -> Option<char> {
        let high = self.hex4()?;
        if (0xDC00..=0xDFFF).contains(&high) {
            return None;
        }
        if !(0xD800..=0xDBFF).contains(&high) {
            return char::from_u32(high as u32);
        }
        self.word("\\u")?;
        let low = self.hex4()?;
        if !(0xDC00..=0xDFFF).contains(&low) {
            return None;
        }
        char::from_u32(0x1_0000 + ((high as u32 - 0xD800) << 10) + (low as u32 - 0xDC00))
    }

    fn hex4(&mut self) -> Option<u16> {
        let part = self.body.get(self.at..self.at + 4)?;
        let mut value: u16 = 0;
        for &b in part {
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return None,
            };
            value = value * 16 + u16::from(digit);
        }
        self.at += 4;
        Some(value)
    }

    /// A number, read by the mint reader's grammar and scanned past.
    fn number(&mut self) -> Option<()> {
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek()? {
            b'0' => self.at += 1,
            b'1'..=b'9' => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.at += 1;
                }
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
            if self.at == digits {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
            if self.at == digits {
                return None;
            }
        }
        Some(())
    }
}
