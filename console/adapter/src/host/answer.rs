// Every node of a persisted read's answer belongs to the instance's
// repository, or the whole answer is refused before the adapter sees it
// (tehas-app/tehas-factory#4610). The check runs on the host's answer
// path, `Data::request`, where every answer of every port call passes:
// after the gate let the request out, and before a byte of the answer
// reaches the component. A persisted read is known by the route it must
// take, a POST to the endpoint alone (`located`); a rest answer is no
// persisted read and passes unwalked.
//
// The walk reads the whole answer with the host's own strict reader
// (mint's, which keeps a name that came twice rather than quietly
// keeping the last): every object carrying an `id`, a `repository` or a
// `nameWithOwner` must belong to the instance's repository, an account
// node must be its owner, and anything else foreign or unprovable
// refuses the whole answer. The reason names the count alone: no id
// value, no name of another repository and nothing else of the answer
// reaches a line or the adapter.

use crate::egress::config::mint::{read, Word};

/// Whether `value` is the text `want`, GitHub names comparing apart from
/// ASCII case.
fn own_text(value: &Word, want: &str) -> bool {
    matches!(value, Word::Text(t) if t.eq_ignore_ascii_case(want))
}

/// Why the answer of a persisted read is refused, or None when every
/// node of it can be proved the instance's. `repository` is the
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
    let (foreign, _) = held_nodes(&top, false, owner, name);
    (foreign > 0).then(|| {
        format!(
            "the answer of a persisted read is held: {foreign} {} of it cannot be proved the instance's",
            if foreign == 1 { "node" } else { "nodes" }
        )
    })
}

/// The count of nodes of the object `entries` the check cannot prove the
/// instance's, and whether the object itself is proven. An object is
/// proven by a `nameWithOwner` that is the instance's repository, by a
/// `repository` that is proven in turn, by an `owner` login beside a
/// `name` that are the instance's, or by a `login` of the instance's
/// owner. An object that carries only an `id` is proven under an object
/// already proven. A `login` under nothing proven is the instance's
/// owner alone: a `login` argument can reach any account. Children of a
/// proven object are seen under it; a `repository` value is seen under
/// nothing, whatever its parent is.
fn held_nodes(entries: &[(String, Word)], under: bool, owner: &str, name: &str) -> (usize, bool) {
    let mut foreign = 0;
    let mut proven = false;
    let mut named = false;
    let mut id = false;
    for (key, value) in entries {
        match key.as_str() {
            "nameWithOwner" => {
                named = true;
                if own_text(value, &format!("{owner}/{name}")) {
                    proven = true;
                } else {
                    foreign += 1;
                }
            }
            "repository" => {
                named = true;
                match value {
                    Word::Object(repo) => {
                        let (of, is) = held_nodes(repo, false, owner, name);
                        foreign += of;
                        if !is {
                            foreign += 1;
                        }
                    }
                    _ => foreign += 1,
                }
            }
            "id" => match value {
                Word::Text(_) => id = true,
                _ => foreign += 1,
            },
            "login" => {
                if own_text(value, owner) {
                    proven = true;
                } else if !under {
                    foreign += 1;
                }
            }
            _ => {}
        }
    }
    if !proven {
        let owns = entries.iter().find(|(k, _)| k == "owner").is_some_and(|(_, o)| {
            matches!(o, Word::Object(o) if o.iter().any(|(k, v)| k == "login" && own_text(v, owner)))
        });
        let named_own = entries
            .iter()
            .any(|(k, v)| k == "name" && own_text(v, name));
        if owns && named_own {
            proven = true;
        }
    }
    if id && !named && !(under || proven) {
        foreign += 1;
    }
    for (key, value) in entries {
        if key == "repository" {
            continue;
        }
        foreign += held_value(value, under || proven, owner, name);
    }
    (foreign, proven)
}

/// The count of nodes the check cannot prove within `value`, seen under
/// a proven object when `under` says so.
fn held_value(value: &Word, under: bool, owner: &str, name: &str) -> usize {
    match value {
        Word::Object(entries) => held_nodes(entries, under, owner, name).0,
        Word::Array(items) => items
            .iter()
            .map(|i| held_value(i, under, owner, name))
            .sum(),
        _ => 0,
    }
}
