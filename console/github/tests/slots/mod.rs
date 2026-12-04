//! The questions of several numbers, as the adapter asks them now: one
//! fixed document of slots, each slot's number in `$n<k>` and asked only
//! where `$use<k>` is true, answered under the alias `s<k>`. The recordings
//! were made of the questions they replace, each number under an alias of
//! its own (`n<number>`, or `i<number>` for the closers and the body
//! histories). GitHub answers an alias the same whatever it is called, so
//! a recording answers the slot question by its aliases renamed: each
//! asked number's node and errors under its slot, the nodes and errors of
//! numbers not asked left out, everything else as recorded.

use serde_json::{Map, Value};

/// The value of the field `name` gh is given, `-f` or `-F`.
#[allow(dead_code)]
pub fn field<'a>(args: &'a [&str], name: &str) -> Option<&'a str> {
    args.windows(2)
        .filter(|w| w[0] == "-f" || w[0] == "-F")
        .find_map(|w| w[1].strip_prefix(&format!("{name}=")))
}

/// The numbers a slot question asks, in slot order: the slots used. A
/// used slot after one not used, a slot with no number, or a question of
/// no slot, panics: the adapter fills the slots in order.
#[allow(dead_code)]
pub fn asked(args: &[&str]) -> Vec<u64> {
    let mut out = Vec::new();
    let mut ended = false;
    for k in 0.. {
        let Some(used) = field(args, &format!("use{k}")) else {
            assert!(k > 0, "no slot in {args:?}");
            break;
        };
        let number: u64 = field(args, &format!("n{k}"))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("slot {k} has no number: {args:?}"));
        match used {
            "true" => {
                assert!(!ended, "slot {k} used after one not used: {args:?}");
                out.push(number);
            }
            "false" => ended = true,
            other => panic!("slot {k} used is {other}"),
        }
    }
    out
}

/// The recorded answer of the question by number aliases, `alias` naming
/// each, as the slot question of `asked` is answered. One that is no JSON
/// is as recorded.
#[allow(dead_code)]
pub fn reslot(recorded: &str, asked: &[u64], alias: impl Fn(u64) -> String) -> String {
    let is_alias = |key: &str| {
        key.len() > 1
            && key.starts_with(|c: char| c.is_ascii_alphabetic())
            && key[1..].bytes().all(|b| b.is_ascii_digit())
    };
    rename(recorded, asked, &alias, &is_alias)
}

/// [`reslot`] of a recording made for the question of `held`: the aliases
/// of held numbers not asked are left out, and any other alias, one the
/// recorded question never asked, stays as recorded.
#[allow(dead_code)]
pub fn reslot_held(
    recorded: &str,
    held: &[u64],
    asked: &[u64],
    alias: impl Fn(u64) -> String,
) -> String {
    let was_asked = |key: &str| held.iter().any(|n| alias(*n) == key);
    rename(recorded, asked, &alias, &was_asked)
}

/// The answer with each asked number's alias renamed to its slot, and the
/// nodes and errors of the other aliases `drop` names left out.
fn rename(
    recorded: &str,
    asked: &[u64],
    alias: &dyn Fn(u64) -> String,
    drop: &dyn Fn(&str) -> bool,
) -> String {
    let slot_of = |key: &str| asked.iter().position(|n| alias(*n) == key);
    let is_alias = drop;
    // An answer cut short is no JSON: it reads as no answer either way.
    let Ok(mut v) = serde_json::from_str::<Value>(recorded.trim()) else {
        return recorded.to_string();
    };
    if let Some(Value::Object(repo)) = v.pointer_mut("/data/repository") {
        let mut out = Map::new();
        for (key, node) in std::mem::take(repo) {
            match slot_of(&key) {
                Some(k) => {
                    out.insert(format!("s{k}"), node);
                }
                None if is_alias(&key) => {}
                None => {
                    out.insert(key, node);
                }
            }
        }
        *repo = out;
    }
    if let Some(Value::Array(errors)) = v.get_mut("errors") {
        errors.retain_mut(|e| {
            let Some(Value::Array(path)) = e.get_mut("path") else {
                return true;
            };
            let Some(Value::String(key)) = path.get(1).cloned() else {
                return true;
            };
            if path.first() != Some(&Value::String("repository".into())) {
                return true;
            }
            match slot_of(&key) {
                Some(k) => {
                    path[1] = Value::String(format!("s{k}"));
                    true
                }
                None => !is_alias(&key),
            }
        });
    }
    serde_json::to_string(&v).expect("an answer")
}

/// The text of the corpus document named `name`.
#[allow(dead_code)]
pub fn document(name: &str) -> String {
    tehas_github::corpus::operations()
        .expect("the corpus")
        .into_iter()
        .find(|op| op.name == name)
        .unwrap_or_else(|| panic!("no document {name} in the corpus"))
        .text
}

/// The name of the corpus document `text` is, None for any other text.
#[allow(dead_code)]
pub fn name_of(text: &str) -> Option<String> {
    tehas_github::corpus::operations()
        .expect("the corpus")
        .into_iter()
        .find(|op| op.text == text)
        .map(|op| op.name)
}
