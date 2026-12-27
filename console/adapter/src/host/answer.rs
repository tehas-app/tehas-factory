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
// the repository by the instance's owner and name. So the root of the
// answer is the instance's by construction, and the walk starts there:
// it reads the whole answer with the host's own strict reader (mint's,
// which keeps a name that came twice rather than quietly keeping the
// last), and classifies every key of the data by what the request
// reaches. The names of the keys the walk reads are the reach's: the
// walk holds no word of its own and reads them from the [`Answers`] the
// entry of the release gives it. A reach with no answers holds every
// persisted answer back unproved: the walk never guesses a word.
//
// Nodes under the root inherit its proof: they are read as the instance
// says they are. A reference to another repository passes as a stub of
// its coordinates alone, for the frozen port carries those, and the
// adapter cannot choose them; with content under them the answer is
// refused. An account carries its own keys alone, each of them a
// scalar, and proves nothing, no one's. The self root passes as the
// account of the credential the host itself attaches, of its own keys
// alone, each of them a scalar. An item of the ids root is refused
// whoever it is, for the ids come from the adapter and no request
// anchored them. An identity of a repository, or the name of one, met
// under an anchored node must name the instance's own, by the root's
// number or, where the root carries none, the instance's name apart
// from ASCII case. Anything else of the answer, a root the request has
// no anchor for as much as a node of another repository, refuses the
// whole answer. The reason names the count alone: no id value, no name
// of another repository and nothing else of the answer reaches a line
// or the adapter.
//
// A foreign node at a closing position, the one the reach names as its
// cut or the second name documents give it (`CLOSERS`), comes with its
// content. No reader of the factory shows a field of such a node beyond
// its coordinates, so the host cuts the node down to them: its stub keys
// of scalars, its identity reduced to a number and a name or kept as
// null, and nothing else of it. The rest of the answer then passes, from
// the very bytes the origin answered. Documents may ask a node for its
// repository under two keys; where both name the same one it is one
// owner's. A node that claims two owners, by two identities or by the
// instance's name under another number than the root's, is never passed.
//
// A foreign node at any other reference position, an issue's part of
// another repository with its title for one, is cut the same way under
// a stricter rule: its identity must be one plain number and one plain
// name that is not the instance's, and everything else it carries must
// be a scalar. A node of another repository that lists nodes of its own
// is no plain reference, and it and any other node the check cannot
// prove hold the whole answer as before. A cut answer is read by the
// check again, and it is refused whole unless that reading proves every
// node.
//
// A count is no node. One field of a ticket may hold how many tickets it
// waits for as one whole number (`counts`): such a number passes there,
// directly under an object the request proved, and nowhere else.
//
// A document that asks several tickets by their numbers asks each under
// an alias of its own (`ASKED`), directly under the repository of the
// request. The supplier may answer a number whose ticket was moved with
// the ticket at its new place, in another repository. That one ticket is
// cut to its coordinates and the others pass, byte for byte as the
// origin answered them; without the cut one moved ticket would hold the
// answer of all. It is cut at that place alone, and only where each
// identity it carries is one plain number and one plain name that is not
// the instance's, and all of them the same. Any other node asked there
// is walked as every node under the root is.
// What the adapter so learns of a moved ticket is its coordinates, as far
// as the question asks for them: the name and the number of the other
// repository, and the ticket's number there, its type, its state and its
// address. It may ask any number of its own repository, so it can learn
// where any ticket of it was moved to. A closing reference to another
// repository gives the same coordinates today, and nothing of the content
// passes with either.

use crate::egress::config::mint::{read, Number, Word};
use tehas_ports::{AnswerRoot, Answers};

/// The three a walk reads an answer against: the instance's owner and
/// name, and the reach's words for an answer. Carried as one proof so
/// the walk's steps stay short; a walk runs only when all three stand.
struct Proof<'a> {
    owner: &'a str,
    name: &'a str,
    a: &'a Answers,
}

impl Proof<'_> {
    /// Whether `key` is one of the fields the reach says carry an
    /// identity.
    fn is_identity(&self, key: &str) -> bool {
        self.a.identity.at.iter().any(|k| k == key)
    }

    /// Whether `key` is one of the two the reach says an identity may
    /// carry.
    fn is_identity_key(&self, key: &str) -> bool {
        key == self.a.identity.number || key == self.a.identity.name
    }

    /// Whether `key` is a closing position: the one the reach names its
    /// cut, or the second name documents give it.
    fn closes(&self, key: &str) -> bool {
        self.a
            .cut
            .as_deref()
            .is_some_and(|cut| key == cut || key == CLOSERS)
    }

    /// Whether `value`, met under `key` in an object the request proved, is
    /// a count and nothing else: under a field the reach's `linked` names,
    /// an object of the one key [`COUNTED`], once, that holds a whole number
    /// of 0 or more. Such a number names no node, so there is none to prove
    /// and none to cut. Both walks ask here; what is no such count they
    /// read as they read every other key.
    fn counts(&self, key: &str, value: &Word) -> bool {
        let Word::Object(entries) = value else {
            return false;
        };
        let number = matches!(
            entries.as_slice(),
            [(k, Word::Number(Number::Zero | Number::Pos(_)))] if k == COUNTED
        );
        number && self.a.linked.iter().any(|k| k == key)
    }

    /// Whether `name` is the instance's own, apart from ASCII case.
    fn is_own_name(&self, name: &str) -> bool {
        name.eq_ignore_ascii_case(&format!("{}/{}", self.owner, self.name))
    }

    /// Whether `id` holds the two keys of an identity alone, neither of
    /// them twice: a name that came twice may say two owners.
    fn names_one(&self, id: &[(String, Word)]) -> bool {
        id.iter().all(|(k, _)| self.is_identity_key(k))
            && [&self.a.identity.number, &self.a.identity.name]
                .iter()
                .all(|key| id.iter().filter(|(k, _)| k == *key).count() < 2)
    }
}

/// The aliases a document asks its tickets under, one ticket each, by
/// number and directly under the repository of the request.
const ASKED: [&str; 10] = [
    "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9",
];

/// Whether `value`, met under `key` directly under the repository of the
/// request, is a ticket asked by its number that lives in another
/// repository: every identity it carries, one at least, is a plain one,
/// and all of them name the same repository, not the instance's. The
/// root's own number `here` must stand to tell the two apart: without it
/// a renamed instance would read as another repository.
fn moved_away(key: &str, value: &Word, here: Option<u64>, p: &Proof) -> bool {
    let Word::Object(entries) = value else {
        return false;
    };
    let mut ids = entries.iter().filter(|(k, _)| p.is_identity(k)).peekable();
    ASKED.contains(&key)
        && here.is_some()
        && ids.peek().is_some()
        && ids.all(|(_, id)| plain_identity(id, p))
        && one_stranger(entries, here, p)
}

/// Why the answer of a persisted read is refused, or None when every
/// node of it can be proved from the request. `repository` is the
/// instance's, `owner/name`, as the loaded table holds it; `answers`
/// are the reach's words for an answer, and None holds the answer back
/// whole: without them no node can be proved. The reason names the
/// count of the nodes the check could not prove and nothing else of
/// the answer.
fn refused_persisted_answer(
    body: &[u8],
    repository: Option<&str>,
    answers: Option<&Answers>,
) -> Option<String> {
    let (owner, name) = match repository.and_then(|r| r.split_once('/')) {
        Some(parts) => parts,
        None => {
            return Some(
                "the answer of a persisted read is held: the host knows no repository of the instance to prove it against"
                    .to_string(),
            )
        }
    };
    let p = match answers {
        Some(a) => Proof { owner, name, a },
        None => {
            return Some(
                "the answer of a persisted read is held: the reach gives the host no answers to prove it against"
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
    // The body's own field alone is walked: an entry beside it names a
    // node the upstream did not resolve, one more is the upstream's
    // own, and a body of none, or of none at all, resolves to nothing
    // there is to prove.
    let mut foreign = 0;
    for (key, value) in &top {
        if *key != p.a.data {
            continue;
        }
        foreign += match value {
            Word::Object(entries) => held_root(entries, &p),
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
/// each key is checked as the request anchors it, by the root the reach
/// gives it, and an entry of a name that came twice is checked as twice.
fn held_root(entries: &[(String, Word)], p: &Proof) -> usize {
    let mut foreign = 0;
    for (key, value) in entries {
        match p.a.roots.get(key.as_str()) {
            Some(AnswerRoot::Own) => match value {
                Word::Null => {}
                Word::Object(repo) => {
                    let here = number_of(repo, &p.a.identity.number);
                    foreign += own_root(repo, here, p);
                }
                _ => foreign += 1,
            },
            Some(AnswerRoot::Found) => match value {
                Word::Null => {}
                Word::Object(search) => foreign += own(search, None, p),
                _ => foreign += 1,
            },
            Some(AnswerRoot::This) => foreign += held_viewer(value, p),
            Some(AnswerRoot::Ids) => foreign += held_ids(value),
            None => foreign += 1,
        }
    }
    foreign
}

/// The count within the root's own object. Its identity keys and its
/// name are not read again: the request named this repository by owner
/// and name, and reading its name off the answer again would refuse a
/// repository the instance renamed. A ticket asked by its number that
/// lives elsewhere ([`moved_away`]) passes as a stub alone, as a foreign
/// node of a reference position does.
fn own_root(entries: &[(String, Word)], here: Option<u64>, p: &Proof) -> usize {
    let mut foreign = 0;
    for (key, value) in entries {
        if p.is_identity(key) || *key == p.a.identity.name {
            continue;
        }
        foreign += if moved_away(key, value, here, p) {
            reference_node(value, false, here, p)
        } else {
            own_entry(key, value, here, p)
        };
    }
    foreign
}

/// The count within an object the request proved: a reference position
/// and an account are read as their own classes, an identity met here
/// must name the instance, and anything else is read under it, deeper.
fn own(entries: &[(String, Word)], here: Option<u64>, p: &Proof) -> usize {
    let mut foreign = 0;
    for (key, value) in entries {
        foreign += own_entry(key, value, here, p);
    }
    foreign
}

/// The count within one key and value of a proven object.
fn own_entry(key: &str, value: &Word, here: Option<u64>, p: &Proof) -> usize {
    if p.counts(key, value) {
        return 0;
    }
    if p.a.references.iter().any(|k| k == key) {
        return reference(value, p.closes(key), here, p);
    }
    if p.a.accounts.iter().any(|k| k == key) {
        return account(value, p);
    }
    if p.is_identity(key) {
        return if identity_owns(value, here, p) {
            0
        } else {
            1
        };
    }
    if key == p.a.identity.name {
        return match value {
            Word::Text(t) if p.is_own_name(t) => 0,
            _ => 1,
        };
    }
    held_value(value, here, p)
}

/// The count of nodes the check cannot prove within `value`, seen under
/// an object the request proved.
fn held_value(value: &Word, here: Option<u64>, p: &Proof) -> usize {
    match value {
        Word::Object(entries) => own(entries, here, p),
        Word::Array(items) => items.iter().map(|i| held_value(i, here, p)).sum(),
        _ => 0,
    }
}

/// The count within a reference position: a connection of nodes, a count
/// of them, or the one node the position names. `closer` says the
/// position is a closing one, where an identity may be null.
fn reference(value: &Word, closer: bool, here: Option<u64>, p: &Proof) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            let connection = entries
                .iter()
                .all(|(k, _)| p.a.connection.iter().any(|c| c == k));
            if connection {
                match entries.iter().find(|(k, _)| *k == p.a.items).map(|(_, v)| v) {
                    Some(Word::Array(items)) => items
                        .iter()
                        .map(|i| reference_node(i, closer, here, p))
                        .sum(),
                    Some(Word::Null) | None => 0,
                    _ => 1,
                }
            } else {
                reference_node(value, closer, here, p)
            }
        }
        _ => 1,
    }
}

/// The count within one node of a reference position. The instance's
/// own, by the root's number or by its name where the root carries none,
/// is read under itself. A node of no identity at all is a bare thing,
/// and no node. A foreign one passes as a stub of coordinates alone,
/// each of them a scalar; a key beyond them, or one of them carrying an
/// object or an array, is unproven, and so is a node of two owners.
/// At a closing position the identity of a repository the instance
/// cannot see arrives as null: such a closer is a foreign one for the
/// stub, its null kept as its coordinates give it, and it is the host's
/// to cut.
fn reference_node(item: &Word, closer: bool, here: Option<u64>, p: &Proof) -> usize {
    let entries = match item {
        Word::Object(entries) => entries,
        Word::Null => return 0,
        _ => return 1,
    };
    let id = entries.iter().find(|(k, _)| p.is_identity(k));
    match id {
        Some((_, v)) if identity_owns(v, here, p) => own(entries, here, p),
        Some(_) => {
            let stub = one_stranger(entries, here, p)
                && entries.iter().all(|(k, _)| p.a.stub_keys.iter().any(|s| s == k))
                && entries.iter().all(|(k, v)| {
                    if p.is_identity(k) {
                        stub_identity(v, p) || (closer && matches!(v, Word::Null))
                    } else {
                        scalar(v)
                    }
                });
            if stub {
                0
            } else {
                1
            }
        }
        None => {
            let values = entries.iter().all(|(_, v)| scalar(v));
            let shape = entries.iter().all(|(k, _)| p.a.bare_keys.iter().any(|b| b == k))
                || entries.iter().all(|(k, _)| p.a.stub_keys.iter().any(|s| s == k));
            if values && shape {
                0
            } else {
                1
            }
        }
    }
}

/// The count within an account: its own keys alone, each of them a
/// scalar, or a connection of accounts so shaped. An id, an object or an
/// array, or a proof key under an account, is unproven: an account
/// proves nothing, whoever it is.
fn account(value: &Word, p: &Proof) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            if entries
                .iter()
                .all(|(k, _)| p.a.account_keys.iter().any(|x| x == k))
                && entries.iter().all(|(_, v)| scalar(v))
            {
                0
            } else if entries
                .iter()
                .all(|(k, _)| p.a.connection.iter().any(|c| c == k))
            {
                match entries.iter().find(|(k, _)| *k == p.a.items).map(|(_, v)| v) {
                    Some(Word::Array(items)) => items.iter().map(|i| account(i, p)).sum(),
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

/// The count for the self root: the credential's own account, which no
/// argument reaches, of the keys the reach gives it alone, each of them
/// a scalar.
fn held_viewer(value: &Word, p: &Proof) -> usize {
    match value {
        Word::Null => 0,
        Word::Object(entries) => {
            let keys = entries
                .iter()
                .all(|(k, _)| p.a.self_keys.iter().any(|s| s == k));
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

/// The count for the ids root: the ids come from the adapter, so every
/// item the upstream resolved is unproven, and only items of none
/// resolved pass.
fn held_ids(value: &Word) -> usize {
    match value {
        Word::Null => 0,
        Word::Array(items) => items.iter().filter(|i| !matches!(i, Word::Null)).count(),
        _ => 1,
    }
}

/// Whether `value` is the identity of the instance's own repository: the
/// number the reach names, equal to the root's, or, where the root
/// carries none or the identity does not, the name the reach names as
/// the instance's apart from ASCII case. An identity of any other key,
/// or of a key that came twice, proves nothing.
fn identity_owns(value: &Word, here: Option<u64>, p: &Proof) -> bool {
    let entries = match value {
        Word::Object(entries) => entries,
        _ => return false,
    };
    if !p.names_one(entries) {
        return false;
    }
    if let (Some(here), Some(id)) = (here, number_of(entries, &p.a.identity.number)) {
        return id == here;
    }
    matches!(
        entries.iter().find(|(k, _)| *k == p.a.identity.name).map(|(_, v)| v),
        Some(Word::Text(t)) if p.is_own_name(t)
    )
}

/// Whether the identities of a node name one repository and not the
/// instance's: each key once and an object or null, and those that are
/// not null of the same number and the same name where they are several.
fn one_stranger(entries: &[(String, Word)], here: Option<u64>, p: &Proof) -> bool {
    let ids: Vec<_> = entries.iter().filter(|(k, _)| p.is_identity(k)).collect();
    let clean = ids.iter().enumerate().all(|(i, (key, v))| {
        matches!(v, Word::Null | Word::Object(_))
            && !identity_owns(v, here, p)
            && ids[..i].iter().all(|(k, _)| k != key)
    });
    let mut named = ids
        .iter()
        .filter(|(_, v)| !matches!(v, Word::Null))
        .map(|(_, v)| coordinates(v, p));
    let first = named.next().flatten();
    clean && named.all(|other| other.is_some() && other == first)
}

/// The number and the name of the identity `value`, where it has both.
fn coordinates<'w>(value: &'w Word, p: &Proof) -> Option<(u64, &'w str)> {
    let Word::Object(id) = value else {
        return None;
    };
    let name = id.iter().find(|(k, _)| *k == p.a.identity.name);
    match name {
        Some((_, Word::Text(name))) => Some((number_of(id, &p.a.identity.number)?, name)),
        _ => None,
    }
}

/// Whether `value`, an identity that is not the instance's, is one a stub
/// may carry: the number and the name of a repository, each once and a
/// scalar, never a whole object in their place. The instance's own name
/// under another number claims two owners and is no stub's.
fn stub_identity(value: &Word, p: &Proof) -> bool {
    matches!(value, Word::Object(entries) if p.names_one(entries)
        && entries.iter().all(|(_, v)| scalar(v)
            && !matches!(v, Word::Text(t) if p.is_own_name(t))))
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
// the foreign nodes at a reference position among it. The cut splices
// the original bytes: the host has no JSON writer, and a `Word` keeps
// neither a bool's value nor a number that is not a positive integer,
// so a rewritten answer would lose what the answer said. What the cut
// keeps is kept as it lay in the body, between the marks below, and the
// bytes outside them are the answer's own. The span reading beside this
// is the mint reader's mirror, held to it by a law; the mint's reader
// is the check's one accepted reader and the cut changes none of it.

/// What the host does with a persisted read's answer once the check has
/// spoken. `Checked::Pass` hands on the bytes as they came,
/// `Checked::Cut` the answer with the foreign references the check
/// refuses (`cut` of them) and the tickets asked by number that live
/// elsewhere (`moved`) spliced down to their coordinates, and
/// `Checked::Refused` the whole answer back with the reason naming the
/// count alone. The shape has no `Debug` on purpose: a cut holds the
/// answer's bytes, and nothing may print them.
enum Checked {
    Pass,
    Cut {
        body: Vec<u8>,
        cut: usize,
        moved: usize,
    },
    Refused { why: String },
}

/// The host's line for a cut: the count of the references cut, with the
/// noun and the pronoun agreed to it, and nothing else of the answer.
fn cut_line(cut: usize) -> String {
    format!(
        "{cut} {} to another repository cut to {} coordinates",
        if cut == 1 { "reference" } else { "references" },
        if cut == 1 { "its" } else { "their" }
    )
}

/// The host's line for the tickets [`moved_away`] that were cut: their
/// count and nothing else of the answer. No reference led to them, the
/// document asked for them, so they get words of their own.
fn moved_line(moved: usize) -> String {
    let (tickets, its, live, it, were) = if moved == 1 {
        ("ticket", "its number", "lives", "its", "was")
    } else {
        ("tickets", "their numbers", "live", "their", "were")
    };
    format!(
        "{moved} {tickets} asked by {its} {live} in another repository and {were} cut to {it} coordinates"
    )
}

/// The most characters of a branch's name a line of the log shows.
const BRANCH_SHOWN: usize = 100;

/// The host's line for a merge-as of change `no` that named what is not
/// the branch it was to delete: which of the three it was, and that the
/// merge was sent. A merge the project's pin refused is the same `Unread`
/// to its caller, was not sent, and has no such line. Text git
/// refuses as a name is not shown at all. A branch's name comes last in
/// the line, without the characters a reader does not see, its other
/// control characters replaced as in any line from outside
/// (`tehas_core::text::trim`), and cut at [`BRANCH_SHOWN`].
fn misnamed_line(no: p::ChangeNo, why: &Misnamed) -> String {
    let (what, named) = match why {
        Misnamed::NoBranch => ("a name git refuses", None),
        Misnamed::Another(b) => ("another branch than the change's own", Some(b)),
        Misnamed::NotAsked(b) => ("a branch where none was to be deleted", Some(b)),
    };
    let line = format!(
        "merge-as of change {}: the merge was sent and may be done, and its answer names {what}: read the change before another merge",
        no.get()
    );
    let Some(named) = named else {
        return line;
    };
    let seen = tehas_core::text::trim(&tehas_core::text::shown(named.as_str()));
    let short: String = seen.chars().take(BRANCH_SHOWN).collect();
    let cut = if short.len() < seen.len() { "..." } else { "" };
    format!("{line}; it names {short}{cut}")
}

/// The answer of a persisted read as the host hands it on: unchanged
/// where the check proves every node; cut, and handed on cut, where
/// the check refuses and the references can be cut so that it proves every
/// node of the cut body; and refused whole where no cut is open, the
/// cut body still holds a node the check cannot prove, or the reach
/// gives no answers to walk by. The reason names the count of the
/// unproven nodes of the answer as it came, the same line the check
/// names on its own.
fn checked_persisted_answer(
    body: &[u8],
    repository: Option<&str>,
    answers: Option<&Answers>,
) -> Checked {
    let why = match refused_persisted_answer(body, repository, answers) {
        None => return Checked::Pass,
        Some(why) => why,
    };
    let (cut_body, cut, moved) = match cut_plan(body, repository, answers) {
        Some(cut) => cut,
        None => return Checked::Refused { why },
    };
    match refused_persisted_answer(&cut_body, repository, answers) {
        None => Checked::Cut {
            body: cut_body,
            cut,
            moved,
        },
        Some(_) => Checked::Refused { why },
    }
}

/// The marks of the cut within an answer: the byte span of each node
/// to cut and the bytes it keeps, in body order, spliced into the body.
/// None where the answer cannot be read twice the same way, holds no
/// node to cut, or is walked without the reach's answers: the answer
/// is refused whole, as the check said.
fn cut_plan(
    body: &[u8],
    repository: Option<&str>,
    answers: Option<&Answers>,
) -> Option<(Vec<u8>, usize, usize)> {
    let (owner, name) = repository?.split_once('/')?;
    let a = answers?;
    let p = Proof { owner, name, a };
    let top = read(body)?;
    let spans = read_spans(body)?;
    let mut marks: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let moved = plan_answer(&top, &spans, &p, &mut marks)?;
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
    Some((out, marks.len() - moved, moved))
}

/// The marks within one answer, walked as [`refused_persisted_answer`]
/// walks it: the same keys under the same anchors, so a node the walk
/// never sees is never cut. A disagreement between the word tree and
/// the spans gives no marks at all. Gives how many of the marks are
/// tickets [`moved_away`].
fn plan_answer(
    top: &Word,
    span: &Spanned,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<usize> {
    let Word::Object(pairs) = top else {
        return Some(0);
    };
    let (_, w, e) = zip_obj(pairs, span)?
        .into_iter()
        .find(|(k, _, _)| *k == p.a.data)?;
    plan_data(w, &e.value, p, marks)
}

/// The data root, walked as [`held_root`] walks it: only the roots the
/// request anchors hold a node to cut.
fn plan_data<'s>(
    w: &Word,
    s: &'s Spanned<'s>,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<usize> {
    let Word::Object(pairs) = w else {
        return Some(0);
    };
    let mut moved = 0;
    for (key, vw, ve) in zip_obj(pairs, s)? {
        match p.a.roots.get(key) {
            Some(AnswerRoot::Own) => {
                if let Word::Object(rp) = vw {
                    let repo = zip_obj(rp, &ve.value)?;
                    let here = repo
                        .iter()
                        .find(|(k, _, _)| *k == p.a.identity.number.as_str())
                        .and_then(|(_, w, _)| match w {
                            Word::Number(Number::Pos(n)) => Some(*n),
                            _ => None,
                        });
                    for (k, kw, ke) in &repo {
                        if p.is_identity(k) || *k == p.a.identity.name {
                            continue;
                        }
                        if moved_away(k, kw, here, p) {
                            moved += plan_stranger(kw, &ke.value, here, p, marks)?;
                        } else {
                            plan_entry(k, kw, &ke.value, here, p, marks)?;
                        }
                    }
                }
            }
            Some(AnswerRoot::Found) => plan_own(vw, &ve.value, None, p, marks)?,
            _ => {}
        }
    }
    Some(moved)
}

/// One entry under a proven object, walked as [`own_entry`] walks it.
fn plan_entry(
    key: &str,
    w: &Word,
    s: &Spanned,
    here: Option<u64>,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    if p.counts(key, w) {
        return Some(());
    }
    if p.a.references.iter().any(|k| k == key) {
        return plan_reference(p.closes(key), w, s, here, p, marks);
    }
    if p.a.accounts.iter().any(|k| k == key) {
        return Some(());
    }
    if p.is_identity(key) || key == p.a.identity.name {
        return Some(());
    }
    plan_value(w, s, here, p, marks)
}

/// The value under a proven object, walked as [`held_value`] walks it.
fn plan_value<'s>(
    w: &Word,
    s: &'s Spanned<'s>,
    here: Option<u64>,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    match w {
        Word::Object(_) => plan_own(w, s, here, p, marks),
        Word::Array(items) => {
            if items.len() != s.items.len() {
                return None;
            }
            for (iw, is) in items.iter().zip(&s.items) {
                plan_value(iw, is, here, p, marks)?;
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
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(pairs) = w else {
        return Some(());
    };
    let z = zip_obj(pairs, s)?;
    if z.iter()
        .all(|(k, _, _)| p.a.connection.iter().any(|c| c == *k))
    {
        if let Some((_, Word::Array(items), ne)) = z.iter().find(|(k, _, _)| *k == p.a.items) {
            if items.len() != ne.value.items.len() {
                return None;
            }
            for (iw, is) in items.iter().zip(&ne.value.items) {
                plan_reference_node(closer, iw, is, here, p, marks)?;
            }
        }
    } else {
        plan_reference_node(closer, w, s, here, p, marks)?;
    }
    Some(())
}

/// One node of a reference position, walked as [`reference_node`]
/// walks it. An own node is walked under itself: its own references, if
/// it lists any, may cut. A foreign node marks its cut only where
/// [`reference_node`] counts it as one the check refuses: a node the
/// check passes, a clean stub of coordinates, keeps every byte it came
/// with, whitespace and all, and one whose identity is none at all, or a
/// scalar, marks nothing: the check refuses it whole. Outside a closing
/// position, only a [`plain_reference`] is cut.
fn plan_reference_node(
    closer: bool,
    w: &Word,
    s: &Spanned,
    here: Option<u64>,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(entries) = w else {
        return Some(());
    };
    let z = zip_obj(entries, s)?;
    let Some((_, iv, _)) = z.iter().find(|(k, _, _)| p.is_identity(k)) else {
        return Some(());
    };
    if identity_owns(iv, here, p) {
        return plan_own(w, s, here, p, marks);
    }
    let cuttable = if closer {
        matches!(iv, Word::Null | Word::Object(_))
    } else {
        plain_reference(entries, iv, p)
    };
    if !cuttable || !one_stranger(entries, here, p) || reference_node(w, closer, here, p) != 1 {
        return Some(());
    }
    if let Some(kept) = kept_bytes(&z, s, p) {
        marks.push((s.from, s.to, kept));
    }
    Some(())
}

/// The mark of a ticket [`moved_away`]: cut where the check refuses it,
/// so a clean stub keeps every byte it came with. What lies below its
/// coordinates is not walked and not kept, and one that leaves no clean
/// stub marks nothing: the check refuses the answer whole. Gives the
/// count of its marks.
fn plan_stranger(
    w: &Word,
    s: &Spanned,
    here: Option<u64>,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<usize> {
    let Word::Object(entries) = w else {
        return Some(0);
    };
    if reference_node(w, false, here, p) != 1 {
        return Some(0);
    }
    let Some(kept) = kept_bytes(&zip_obj(entries, s)?, s, p) else {
        return Some(0);
    };
    marks.push((s.from, s.to, kept));
    Some(1)
}

/// Whether a foreign node is a reference and no more: its identity
/// `id` is one plain number and one plain name, not the instance's, and
/// every other value it carries is a scalar.
fn plain_reference(entries: &[(String, Word)], id: &Word, p: &Proof) -> bool {
    plain_identity(id, p) && entries.iter().all(|(k, v)| p.is_identity(k) || scalar(v))
}

/// Whether `id` is the identity of another repository and no more: one
/// plain number and one plain name, not the instance's, and no third key.
fn plain_identity(id: &Word, p: &Proof) -> bool {
    let Word::Object(id) = id else {
        return false;
    };
    let named = id
        .iter()
        .any(|(k, v)| *k == p.a.identity.name && matches!(v, Word::Text(t) if !p.is_own_name(t)));
    id.len() == 2 && named && number_of(id, &p.a.identity.number).is_some()
}

/// An own object, walked as [`own`] walks it.
fn plan_own<'s>(
    w: &Word,
    s: &'s Spanned<'s>,
    here: Option<u64>,
    p: &Proof,
    marks: &mut Vec<(usize, usize, Vec<u8>)>,
) -> Option<()> {
    let Word::Object(pairs) = w else {
        return Some(());
    };
    for (k, kw, ke) in zip_obj(pairs, s)? {
        plan_entry(k, kw, &ke.value, here, p, marks)?;
    }
    Some(())
}

/// The bytes a foreign node keeps: the original bytes of its
/// coordinate entries alone, in the order they came, wrapped in braces;
/// the identity of another repository keeps its number and name, each a
/// scalar, and a null identity is kept as null. None where the node is
/// no clean node to cut, and the whole answer is refused instead: a
/// key that came twice and a stub key carrying an object or an array are
/// no coordinates.
fn kept_bytes(z: &[(&str, &Word, &SpanEntry)], s: &Spanned, p: &Proof) -> Option<Vec<u8>> {
    let mut names = std::collections::HashSet::with_capacity(z.len());
    for (k, _, _) in z {
        if !names.insert(*k) {
            return None;
        }
    }
    let mut kept: Vec<Vec<u8>> = Vec::new();
    for (k, w, e) in z {
        if p.is_identity(k) {
            match w {
                Word::Null => kept.push(s.body[e.from..e.value.to].to_vec()),
                Word::Object(inner) => {
                    let iz = zip_obj(inner, &e.value)?;
                    let mut names = std::collections::HashSet::with_capacity(iz.len());
                    for (k, _, _) in &iz {
                        if !names.insert(*k) {
                            return None;
                        }
                    }
                    if iz.iter().all(|(k, w, _)| p.is_identity_key(k) && scalar(w)) {
                        kept.push(s.body[e.from..e.value.to].to_vec());
                        continue;
                    }
                    let mut id = s.body[e.from..e.value.from].to_vec();
                    id.push(b'{');
                    let mut first = true;
                    for (k, w, ke) in &iz {
                        if p.is_identity_key(k) && scalar(w) {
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
            }
        } else if p.a.stub_keys.iter().any(|x| x == k) {
            if !scalar(w) {
                return None;
            }
            kept.push(s.body[e.from..e.value.to].to_vec());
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
