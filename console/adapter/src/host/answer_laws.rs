//! The law of the cut, made from the documents themselves. For every
//! document the pinned plugin may send, the law builds the answer that
//! holds every field the document asks, all of it the instance's own,
//! and then puts a node of another repository, with every field asked
//! there, at each place where a document asks for a node's repository.
//! The host must hand on the same answer with that node's stub keys and
//! nothing else of it. The documents are read here, so a new one, a new
//! field and a new name of a position fall under the law by themselves.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};
use tehas_ports::{AnswerRoot, Answers};

use super::answer_tests::answers;
use super::table_tests::REPO;
use super::{checked_persisted_answer, Checked, CLOSERS, COUNTED};

/// One key of an answer, with what the document asks under it.
struct Asked {
    key: String,
    under: Vec<Asked>,
}

/// The words, strings and signs of a document, in order.
fn words(text: &str) -> Vec<&str> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let len = if word(first) {
            rest.find(|c| !word(c)).unwrap_or(rest.len())
        } else if rest.starts_with("...") {
            3
        } else if first == '"' {
            rest[1..].find('"').expect("a string ends") + 2
        } else {
            first.len_utf8()
        };
        out.push(&rest[..len]);
        rest = rest[len..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }
    out
}

/// Past the arguments that start at `at`, where any do.
fn past_arguments(w: &[&str], at: &mut usize) {
    if w[*at] == "(" {
        let mut depth = 0;
        loop {
            depth += i32::from(w[*at] == "(") - i32::from(w[*at] == ")");
            *at += 1;
            if depth == 0 {
                return;
            }
        }
    }
}

/// The block that starts at `at`: each key once, the fragments' keys
/// among the others.
fn block(w: &[&str], at: &mut usize, out: &mut Vec<Asked>) {
    assert_eq!(w[*at], "{", "a block starts");
    *at += 1;
    while w[*at] != "}" {
        if w[*at] == "..." {
            assert_eq!(w[*at + 1], "on", "this reader knows no named fragment");
            *at += 3;
            block(w, at, out);
            continue;
        }
        let key = w[*at];
        *at += if w[*at + 1] == ":" { 3 } else { 1 };
        past_arguments(w, at);
        while w[*at] == "@" {
            *at += 2;
            past_arguments(w, at);
        }
        let i = out.iter().position(|a| a.key == key).unwrap_or_else(|| {
            out.push(Asked {
                key: key.to_string(),
                under: Vec::new(),
            });
            out.len() - 1
        });
        if w[*at] == "{" {
            block(w, at, &mut out[i].under);
        }
    }
    *at += 1;
}

/// What the document `text` asks.
fn asked(text: &str) -> Vec<Asked> {
    let w = words(text);
    let mut at = w.iter().position(|t| *t == "{").expect("a block");
    let mut out = Vec::new();
    block(&w, &mut at, &mut out);
    assert_eq!(at, w.len(), "the document is read to its end");
    out
}

/// The answer to `asked` as JSON text, every field in it: all of it our
/// own, or with each of its texts another repository's where `foreign`.
fn answer_text(asked: &[Asked], a: &Answers, foreign: bool) -> String {
    let theirs = if foreign { "FOREIGN " } else { "" };
    let one = |f: &Asked| match f.under.as_slice() {
        [] if f.key == a.identity.number => "7001".to_string(),
        [] if f.key == a.identity.name && foreign => json!(format!("{theirs}{REPO}")).to_string(),
        [] if f.key == a.identity.name => json!(REPO).to_string(),
        // The one key that holds a count where nothing is asked under it.
        [] if f.key == COUNTED => "3".to_string(),
        [] => json!(format!("{theirs}our {}", f.key)).to_string(),
        under if f.key == a.items => format!("[{}]", answer_text(under, a, foreign)),
        under => answer_text(under, a, foreign),
    };
    let fields: Vec<String> = asked
        .iter()
        .map(|f| format!("{}:{}", json!(f.key), one(f)))
        .collect();
    format!("{{{}}}", fields.join(","))
}

/// A place where a document asks for a node with its repository: the
/// pointer to it in the answer, the key of the position, the keys its
/// repository is asked under, and the node with every field asked there
/// as another repository's, as JSON text.
struct Place {
    at: String,
    position: String,
    identities: Vec<String>,
    theirs: String,
}

/// The places under `asked`, which the answer holds at `at` under the
/// position `position`. A place is known by its shape, never by a name
/// the host holds, so a position the host does not know is found too.
fn places(asked: &[Asked], at: &str, position: &str, a: &Answers, out: &mut Vec<Place>) {
    let has = |f: &Asked, key: &str| f.under.iter().any(|u| u.key == key);
    let mut identities = Vec::new();
    for f in asked {
        let whole = has(f, &a.identity.number) && has(f, &a.identity.name);
        assert!(
            whole || !a.identity.at.contains(&f.key),
            "{at}/{}: a repository is asked without its number or its name",
            f.key
        );
        if whole {
            identities.push(f.key.clone());
        }
        if f.key == a.items {
            places(&f.under, &format!("{at}/{}/0", f.key), position, a, out);
        } else {
            places(&f.under, &format!("{at}/{}", f.key), &f.key, a, out);
        }
    }
    if !identities.is_empty() {
        out.push(Place {
            at: at.to_string(),
            position: position.to_string(),
            identities,
            theirs: answer_text(asked, a, true),
        });
    }
}

/// What the host hands on of the answer `body`, or None where it holds
/// it whole.
fn handed_bytes(body: Vec<u8>) -> Option<Vec<u8>> {
    match checked_persisted_answer(&body, Some(REPO), Some(&answers())) {
        Checked::Pass => Some(body),
        Checked::Cut { body, .. } => Some(body),
        Checked::Refused { .. } => None,
    }
}

/// The law over the documents of `operations`, the text of a plugin's
/// file of them.
pub(super) fn every_foreign_node_is_cut_to_its_stub(operations: &str) {
    let a = answers();
    let all: Value = serde_json::from_str(operations).expect("the file is JSON");
    let mut seen = BTreeSet::new();
    for o in all["operations"].as_array().expect("the operations") {
        let name = o["name"].as_str().expect("a name");
        let fields = asked(o["text"].as_str().expect("a text"));
        let text = format!("{{{}:{}}}", json!(a.data), answer_text(&fields, &a, false));
        let answer: Value = serde_json::from_str(&text).expect("the answer is JSON");
        let handed = |answer: &Value| {
            handed_bytes(answer.to_string().into_bytes())
                .map(|b| serde_json::from_slice::<Value>(&b).expect("the host hands on JSON"))
        };
        let with = |at: &str, node: Map<String, Value>| {
            let mut out = answer.clone();
            *out.pointer_mut(at).expect("the place stands") = Value::Object(node);
            out
        };
        assert_eq!(
            handed(&answer).as_ref(),
            Some(&answer),
            "{name}: our own answer is handed on whole"
        );
        let mut found = Vec::new();
        for root in &fields {
            let at = format!("/{}/{}", a.data, root.key);
            places(&root.under, &at, &root.key, &a, &mut found);
        }
        for p in &found {
            let what = format!("{name}: {}", p.at);
            let ours = answer.pointer(&p.at).expect("the place stands");
            let our_id = &ours[&p.identities[0]];
            let theirs: Map<String, Value> =
                serde_json::from_str(&p.theirs).expect("the node is JSON");
            let of = |id: &Value| {
                let mut node = theirs.clone();
                for key in &p.identities {
                    node.insert(key.clone(), id.clone());
                }
                node
            };
            let mut id = our_id.clone();
            id[&a.identity.number] = json!(999);
            let our_name = of(&id);
            id[&a.identity.name] = json!("other/things");
            let node = of(&id);
            // The results of a search are no reference: the host asks for
            // our repository alone, so another's holds the answer.
            if a.roots.get(&p.position) == Some(&AnswerRoot::Found) {
                assert_eq!(handed(&with(&p.at, node)), None, "{what}");
                continue;
            }
            seen.insert(p.position.clone());
            let mut nodes = vec![node.clone()];
            // The repository of a pull request may be one nobody can see.
            if p.identities.contains(&a.identity.at[1]) {
                let mut unseen = node.clone();
                unseen.insert(a.identity.at[1].clone(), Value::Null);
                nodes.push(unseen);
            }
            for node in nodes {
                let mut stub = node.clone();
                stub.retain(|k, _| a.stub_keys.contains(k));
                assert_eq!(
                    handed(&with(&p.at, node)),
                    Some(with(&p.at, stub)),
                    "{what}: the stub alone is left of the foreign node"
                );
            }
            // Two owners: our repository beside the other, or a third.
            let mut third = our_id.clone();
            third[&a.identity.number] = json!(998);
            third[&a.identity.name] = json!("else/where");
            for k in a
                .identity
                .at
                .iter()
                .filter(|k| p.identities != [k.as_str()])
            {
                for (whose, id) in [("ours", our_id), ("a third", &third)] {
                    let mut two = node.clone();
                    two.insert(k.clone(), id.clone());
                    assert_eq!(handed(&with(&p.at, two)), None, "{what}: {k} {whose}");
                }
            }
            // And our name under the other's number, where the answer
            // carries our own number to tell it by: a search does not.
            let root = p.at.split('/').nth(2).expect("a root");
            if answer[&a.data][root].get(&a.identity.number).is_some() {
                assert_eq!(handed(&with(&p.at, our_name)), None, "{what}: name");
            }
        }
    }
    for closing in [a.cut.as_deref().expect("a closing position"), CLOSERS] {
        assert!(seen.contains(closing), "no document asks {closing}");
    }
}

/// The law over the documents this checkout pins.
#[test]
fn every_pinned_document_gives_a_foreign_node_as_its_stub_alone() {
    every_foreign_node_is_cut_to_its_stub(super::replay_tests::OPERATIONS);
}

/// The law over a question of several tickets by their numbers, each with
/// its repository: no document this checkout pins asks one.
#[test]
fn a_question_of_several_tickets_gives_a_moved_one_as_its_stub_alone() {
    let ticket = "issue(number: 1) { number repository { databaseId nameWithOwner } title \
         parent { number repository { databaseId nameWithOwner } } \
         closedByPullRequestsReferences { nodes { number baseRepository { databaseId nameWithOwner } } } \
         closers: closedByPullRequestsReferences { nodes { number baseRepository { databaseId nameWithOwner } } } }";
    let text = format!("query Several {{ repository {{ databaseId s0: {ticket} s9: {ticket} }} }}");
    let operations = json!({"operations": [{"name": "Several", "text": text}]});
    every_foreign_node_is_cut_to_its_stub(&operations.to_string());
}

/// The law over a question that asks a ticket for a count beside its lists:
/// the count is handed on, and a foreign node beside it is cut as ever.
#[test]
fn a_question_that_asks_a_count_gives_it_beside_the_lists() {
    let node = "number repository { databaseId nameWithOwner } title";
    let text = format!(
        "query Counted {{ repository {{ databaseId issue {{ number \
         issueDependenciesSummary {{ blockedBy }} blockedBy {{ totalCount nodes {{ {node} }} }} \
         closedByPullRequestsReferences {{ nodes {{ number baseRepository {{ databaseId nameWithOwner }} }} }} \
         closers: closedByPullRequestsReferences {{ nodes {{ number baseRepository {{ databaseId nameWithOwner }} }} }} }} }} }}"
    );
    let operations = json!({"operations": [{"name": "Counted", "text": text}]});
    every_foreign_node_is_cut_to_its_stub(&operations.to_string());
}

/// The law over the documents beside the staged component.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_documents_give_a_foreign_node_as_its_stub_alone() {
    let dir = super::pinworld_laws::staged();
    let text = std::fs::read_to_string(dir.join("dist/operations.json"))
        .expect("the staged documents read");
    every_foreign_node_is_cut_to_its_stub(&text);
}
