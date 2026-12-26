//! Every road by which a text leaves the factory for the code host, by the
//! source of the workspace: where a write of the ports is made that takes a
//! text, and what keeps a secret of an agent's words out of it. A road that
//! stands in no row is red, and so is a row with no road.
//!
//! What a container asks through forge.sock is no typed write there: its road
//! is `rules::told`, held for every write of the list in
//! `forge-supervise/src/edge/tests/masked.rs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The crates that carry a write to the site and word none.
const BELOW: [&str; 3] = ["ports", "adapter", "adapter-api"];

/// The writes of `tehas_ports::Write` that take a text.
const TEXT: [&str; 10] = [
    "TicketNote",
    "EditTicket",
    "NewTarget",
    "EditTarget",
    "EditBlueprint",
    "Comment",
    "EditComment",
    "EditChange",
    "CommentChange",
    "MergeAs",
];

/// Those whose text stands in a record of its own, found by its name.
const RECORDS: [(&str, &str); 5] = [
    ("FileTicket", "NewTicket"),
    ("EnsureMark", "MarkSpec"),
    ("OpenBlueprint", "NewBlueprint"),
    ("OpenChange", "NewChange"),
    ("Propose", "Proposal"),
];

/// Those with no text of anybody's: numbers, names the factory knows, dates.
const PLAIN: [&str; 17] = [
    "Mark",
    "Unmark",
    "Close",
    "SetKind",
    "WaitOn",
    "StopWaiting",
    "Assign",
    "AddPart",
    "SetTarget",
    "Prepare",
    "MarkChange",
    "UnmarkChange",
    "CloseChange",
    "Merge",
    "SetDraft",
    "Tag",
    "Unknown",
];

/// The methods of the write ports that take a text bare. The others take a
/// record of [`RECORDS`] or no text.
const BARE: [&str; 9] = [
    "note",
    "edit",
    "new_target",
    "edit_target",
    "comment",
    "edit_comment",
    "edit_change",
    "comment_change",
    "merge_as",
];

const NOT_BARE: [&str; 27] = [
    "open",
    "open_change",
    "mark_change",
    "unmark_change",
    "close_change",
    "merge",
    "propose",
    "tag",
    "set_draft",
    "merges_as",
    "apply",
    "prepare",
    "prepare_one",
    "ensure_mark",
    "mark",
    "unmark",
    "close",
    "close_at",
    "file",
    "set_kind",
    "wait_on",
    "stop_waiting",
    "assign",
    "add_part",
    "set_target",
    "send",
    "read_only",
];

/// The roads: the file, the write, how many there are in it, and what holds an
/// agent's words there.
const ROADS: [(&str, &str, usize, &str); 27] = [
    ("core/src/label_pins/site.rs", "MarkSpec", 1, "the factory's own labels"),
    ("cycle/src/apply.rs", "TicketNote", 2, "the report's words, what an agent wrote of them masked in runner.rs as it is read, and the question's, masked in core question"),
    ("cycle/src/apply.rs", "EditTicket", 1, "a marker alone; the steps and the paths its note names are masked in last_attempt.rs"),
    ("cycle/src/apply.rs", "CommentChange", 1, "the report's words, masked as they are read"),
    ("cycle/src/apply.rs", ".comment", 2, "its own function, which ends at the TicketNote"),
    ("cycle/src/finish/run.rs", "NewChange", 1, "the asker's reason, masked in finish/plan.rs"),
    ("cycle/src/relay.rs", "NewBlueprint", 1, "a cycle's text, posted() as the rules plan it"),
    ("cycle/src/relay.rs", ".comment", 1, "a cycle's text, posted() as the rules plan it"),
    ("cycle/src/relay.rs", ".edit", 1, "a cycle's text, posted() as the rules plan it"),
    ("cycle/src/start.rs", "TicketNote", 1, "the factory's words on why no cycle started; what they quote of an issue, a comment or a record has its markers broken and is not masked"),
    ("dispatch/src/apply.rs", "TicketNote", 2, "the factory's words; a plan's are masked in apply/plan.rs, a question's in core question"),
    ("dispatch/src/apply.rs", "EditComment", 1, "the factory's own question, as it stands, and a line of its own"),
    ("dispatch/src/apply/park_ask.rs", "TicketNote", 1, "the question as the cycle's report made it, masked there"),
    ("dispatch/src/apply/plan.rs", "EditTicket", 2, "a plan's title and body, masked in update_text"),
    ("forge-supervise/src/merges.rs", "MergeAs", 1, "the row of a merge, of the arguments rules::told gave"),
    ("forge-supervise/src/rules.rs", "Comment", 1, "a cycle's comment, posted()"),
    ("forge-supervise/src/rules.rs", "NewBlueprint", 1, "a cycle's issue, posted()"),
    ("forge-supervise/src/rules.rs", ".comment", 2, "the same, sent"),
    ("forge-supervise/src/rules.rs", ".edit", 2, "a cycle's edit, posted()"),
    ("forge/src/calls.rs", "NewBlueprint", 1, "in the container: it goes through forge.sock, rules::told"),
    ("forge/src/gh/label_writes.rs", "MarkSpec", 1, "in the container: it goes through forge.sock, rules::told"),
    ("forge/src/gh/pr_writes.rs", "NewChange", 1, "in the container: it goes through forge.sock, rules::told"),
    ("src/notice.rs", ".edit_change", 1, "the body as the site has it, and the factory's own notice"),
    ("src/plan/file.rs", "NewBlueprint", 1, "the plan a person was shown, masked as it was drafted"),
    ("src/plan/start.rs", ".note", 1, "the factory's words on a planning session"),
    ("src/product.rs", "NewChange", 1, "the factory's words, for a person's command"),
    ("xtask/src/tag.rs", "NewChange", 1, "a person's release tool, on that person's own account"),
];

/// Every Rust source under `dir` that is no test's.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        let name = name.to_string_lossy();
        if path.is_dir() {
            if !["target", "fixtures"].contains(&&*name) && !name.ends_with("tests") {
                sources(&path, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            out.push(path);
        }
    }
}

/// The code of a file, without its comments and its test module.
fn code(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let end = lines
        .windows(2)
        .position(|w| w[0].trim() == "#[cfg(test)]" && w[1].starts_with("mod "))
        .unwrap_or(lines.len());
    let code = lines[..end]
        .iter()
        .filter(|l| !l.trim_start().starts_with("//"));
    code.copied().collect::<Vec<_>>().join("\n")
}

/// How often `code` makes a value of the record `name`: a pattern that takes
/// one apart, its declaration and an impl are none.
fn made(code: &str, name: &str) -> usize {
    let opens = format!("{name} {{");
    let made = |at: usize| {
        let before = &code[..at];
        let word = |c: char| c.is_alphanumeric() || c == '_';
        if before.ends_with(word)
            || ["struct ", "for ", "impl ", "-> "]
                .iter()
                .any(|w| before.ends_with(w))
        {
            return false;
        }
        let rest = &code[at + opens.len()..];
        let mut depth = 1;
        let end = rest.find(|c| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            depth == 0
        });
        let (held, after) = rest.split_at(end.expect("a brace that closes"));
        let after = after[1..].trim_start();
        let taken = ["=>", "|", "if "].iter().any(|w| after.starts_with(w))
            || (after.starts_with('=') && !after.starts_with("=="));
        !(held.contains("..") || taken)
    };
    let all = code.match_indices(&opens);
    all.filter(|(at, _)| made(*at)).count()
}

/// How often `code` calls the method `name` of a write handle: a call of its
/// own `self` is a function of the file's.
fn called(code: &str, name: &str) -> usize {
    let call = format!(".{name}(");
    let all = code.match_indices(&call);
    all.filter(|(at, _)| !code[..*at].ends_with("self")).count()
}

/// The roads of one file, by the write.
fn roads_of(text: &str) -> Vec<(String, usize)> {
    let code = code(text);
    let texts = TEXT
        .iter()
        .map(|w| ((*w).to_string(), made(&code, &format!("Write::{w}"))));
    let records = RECORDS
        .iter()
        .map(|(_, r)| ((*r).to_string(), made(&code, r)));
    let mut all: Vec<_> = texts.chain(records).collect();
    if code.contains("Writes") || code.contains("_writes(") {
        all.extend(BARE.iter().map(|m| (format!(".{m}"), called(&code, m))));
    }
    all.retain(|(_, n)| *n > 0);
    all
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn every_road_of_a_text_to_the_code_host_is_on_the_list() {
    let mut all = Vec::new();
    sources(&root(), &mut all);
    let mut found = BTreeMap::new();
    for path in all {
        let rel = path.strip_prefix(root()).unwrap().to_string_lossy();
        if BELOW.contains(&rel.split('/').next().unwrap()) {
            continue;
        }
        for (write, n) in roads_of(&fs::read_to_string(&path).unwrap()) {
            found.insert((rel.to_string(), write), n);
        }
    }
    let listed: BTreeMap<_, _> = ROADS
        .iter()
        .map(|(file, write, n, _)| (((*file).to_string(), (*write).to_string()), *n))
        .collect();
    assert_eq!(listed.len(), ROADS.len(), "a road stands on the list twice");
    let differ = |a: &BTreeMap<(String, String), usize>, b: &BTreeMap<_, usize>| -> Vec<String> {
        let gone = a.iter().filter(|(k, n)| b.get(*k) != Some(*n));
        gone.map(|((file, write), n)| format!("{file} {write} x{n}"))
            .collect()
    };
    let new = differ(&found, &listed);
    assert!(
        new.is_empty(),
        "a text goes out on no row: mask it (tehas_core::text::masked), then list it: {new:#?}"
    );
    let stale = differ(&listed, &found);
    assert!(stale.is_empty(), "a row with no road: {stale:#?}");
}

/// The names declared in the block of `text` that starts with `head`, at one
/// step of indent.
fn declared(text: &str, head: &str) -> Vec<String> {
    let block = text.split(head).nth(1).expect("the block");
    let block = block.split("\n}\n").next().expect("its end");
    let name = |l: &str| -> Option<String> {
        let l = l.strip_prefix("    ")?;
        let l = l
            .strip_prefix("fn ")
            .or_else(|| l.starts_with(|c: char| c.is_ascii_uppercase()).then_some(l))?;
        let end = l.find(|c: char| !(c.is_alphanumeric() || c == '_'));
        Some(l[..end.unwrap_or(l.len())].to_string())
    };
    block.lines().filter_map(name).collect()
}

/// A write that joins the ports is told apart here first: with a text, whose
/// roads the law above then finds, or with none.
#[test]
fn every_write_of_the_ports_is_known_to_take_a_text_or_none() {
    let read = |f: &str| fs::read_to_string(root().join("ports/src").join(f)).unwrap();
    let writes = declared(&read("write.rs"), "pub enum Write {\n");
    assert_eq!(
        writes.len(),
        TEXT.len() + RECORDS.len() + PLAIN.len(),
        "{writes:?}"
    );
    for w in &writes {
        let w = w.as_str();
        assert!(
            TEXT.contains(&w) || PLAIN.contains(&w) || RECORDS.iter().any(|(r, _)| *r == w),
            "{w}: does it take a text?"
        );
    }
    for (file, head) in [
        ("blueprints.rs", "pub trait BlueprintWrites: Blueprints {\n"),
        ("code_host.rs", "pub trait CodeHostWrites: CodeHost {\n"),
        ("tickets.rs", "pub trait TicketWrites: Tickets {\n"),
        ("write.rs", "pub trait Writes {\n"),
    ] {
        let methods = declared(&read(file), head);
        assert!(methods.len() > 1, "{file}");
        for m in &methods {
            let m = m.as_str();
            assert!(
                BARE.contains(&m) || NOT_BARE.contains(&m),
                "{file} {m}: does it take a text?"
            );
        }
    }
}

#[test]
fn the_law_tells_a_write_made_from_one_taken_apart() {
    let made_ = "let w = Write::Comment { on, body: Body::Text(t), markers: vec![] };";
    let taken = "match w { Write::Comment { on, body } => 1, Write::Comment { .. } | X => 2 }";
    assert_eq!(roads_of(made_), [("Comment".to_string(), 1)]);
    assert_eq!(roads_of(taken), []);
    let bare =
        "fn f(w: &mut dyn CodeHostWrites) { w.comment_change(no, body, &[]); self.note(1); }";
    assert_eq!(roads_of(bare), [(".comment_change".to_string(), 1)]);
    // The test module and the comments are not read.
    let tests = format!("// {made_}\n#[cfg(test)]\nmod tests {{\n{made_}\n}}\n");
    assert_eq!(roads_of(&tests), []);
}
