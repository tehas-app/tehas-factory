//! The ways of a text behind a mask. What a mask gives is often masked, joined or cut
//! once more, and a star of the first mask can take from the second what it goes by. So
//! each way that the product takes stands here as a chain and shows no word more than it
//! does with no line left out for a value with escapes; and each caller of a mask, and
//! each reader of the console file, is listed with its way. A new one is red until it
//! is listed, and its way is here.

use super::escapes::unread;
use super::{agreed, first, mask, mask_cut, mask_lines, mask_lines_to_join, mask_stream};
use super::{mask_to_join, one_line, one_line_by, text, whole_word, word, KeyState};
use crate::question::{masked, q_clean, turn_text};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

/// A pattern of the reader of the sources, made once.
macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
    };
}
pattern!(TESTS, r"\n#\[cfg\(test\)\]\nmod \w+ \{");
pattern!(HEAD, r"^\s*(?:pub(?:\([a-z]+\))? )?(?:const )?fn (\w+)");
pattern!(
    TAKEN,
    r"use (?:tehas_core|crate|super)::(mask|text|question)::(?:(\w+)|\{([^}]*)\})"
);
// The same in a list that begins above the modules.
pattern!(NESTED, r"use (?:tehas_core|crate|super)::\{([^;]*)\};");
pattern!(IN_LIST, r"\b(mask|text|question)::(?:(\w+)|\{([^}]*)\})");
pattern!(WITH_MODULE, r"\b(mask|text|question)::(\w+)\(");
pattern!(
    OF_A_MASK,
    r"(?s)\b(?:mask|text|question)\b.*\b(?:mask\w*|one_line\w*|word|whole_word|agreed|posted|q_clean|turn_text)\b|::mask$"
);
pattern!(
    RENAMED,
    r"(?s)\b(?:mask\w*|one_line\w*|word|whole_word|agreed|posted|q_clean|turn_text|question|text)\s+as\s"
);
pattern!(CONSOLE, r#"console-\{|live_console(?:_now)?\(|"console-""#);
// A name as a value: given to another function, there or on a line of its own, or kept
// under a name of its own.
pattern!(
    VALUE,
    r"(?:^\s+|\(|= |, ?)(?:(?:tehas_core::|crate::)?(mask|text|question)::)?(\w+)(?:[);,]|$)"
);
pattern!(
    LIST,
    r"^\s*(?:(?:pub(?:\([a-z]+\))? )?use [^;]*;|let \([^=]*=)"
);
pattern!(BARE, r"\b(\w+)\(");

type Way = fn(&str) -> String;

fn blank(s: &str) -> String {
    let blank = |c: char| if c.is_control() { ' ' } else { c };
    s.chars().map(blank).collect()
}

fn read_by_lines(s: &str) -> String {
    let lines: Vec<String> = s.split('\n').map(String::from).collect();
    mask_lines(&lines).0.join("\n")
}

fn first_line(s: &str) -> String {
    let line = s.lines().find(|line| !line.trim().is_empty());
    line.unwrap_or_default().to_string()
}

fn in_line(c: char) -> bool {
    c.is_ascii_alphanumeric() || " _.,:;/()=+-".contains(c)
}

fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_.:-".contains(c)
}

/// An entry of the console file, cut by characters and lines as its writer cuts it.
fn entry_cut(s: &str) -> String {
    let made = |written: &str| {
        let cut = written.split('\n').take(3).collect::<Vec<_>>().join("\n");
        let kept: String = cut.chars().take(120).collect();
        match kept.len() < written.len() {
            true => kept + "\n[...]",
            false => kept,
        }
    };
    KeyState::new().mask_entry_made(s, &made)
}

const WAYS: [(&str, Way); 30] = [
    ("shown", |s| mask(&mask(s))),
    ("cut", |s| mask(&mask_cut(s, 90))),
    ("joined by a tool", |s| mask(&blank(&mask_to_join(s)))),
    ("joined by a tool, of a window", |s| {
        let lines: Vec<String> = s.split('\n').map(String::from).collect();
        let told = mask_lines_to_join(&lines);
        if lines.len() > 1 && told.iter().any(|(_, left_out)| *left_out) {
            return "***".to_string();
        }
        let lines: Vec<&str> = told.iter().map(|(line, _)| line.as_str()).collect();
        mask(&blank(&lines.join(" ")))
    }),
    ("a notice in one line", |s| {
        let said = super::text_whole(&s.replace('\r', ""), usize::MAX, &|_| true);
        let code = |c: char| c.is_control() && c != '\t' || super::is_format(c);
        mask(&said.replace(code, "\u{fffd}"))
    }),
    ("joined for a comment", |s| {
        q_clean(&blank(&masked(s, 90)), 90)
    }),
    ("a comment", |s| q_clean(&q_clean(s, 60_000), 60_000)),
    ("a comment, cut", |s| q_clean(s, 90)),
    ("a comment under a title", |s| {
        turn_text(&format!("### A\n\n{}", text(s, 9000)))
    }),
    ("a text, cut", |s| q_clean(&text(s, 90), 60_000)),
    ("the first line", |s| {
        q_clean(&first_line(&text(s, usize::MAX)), 60_000)
    }),
    ("a log", |s| mask(&read_by_lines(s))),
    ("the console file", |s| {
        read_by_lines(&mask(&KeyState::new().mask_entry(s)))
    }),
    ("the console file, cut", |s| {
        read_by_lines(&mask(&entry_cut(s)))
    }),
    ("a line of a record", |s| {
        let made = |s: &str, most: usize| first(&one_line(s, most), in_line, most).to_string();
        q_clean(&agreed(s, in_line, 200, &made), 60_000)
    }),
    ("a word of a record", |s| {
        q_clean(&whole_word(s, in_word, 200), 60_000)
    }),
    ("a reason read back", |s| {
        q_clean(&word(s, in_line, 500).unwrap_or_default(), 60_000)
    }),
    ("a cause", |s| {
        mask(&one_line_by(s, 200, &|line| line.mask()))
    }),
    ("a tail by bytes", |s| {
        let lines: Vec<String> = s.split('\n').map(String::from).collect();
        mask(&super::mask_tail(&lines, 90))
    }),
    // Whole behind its mask, cut, and masked once more where it goes out.
    ("a plan, cut", |s| {
        let (said, _) = super::text_made(s, 90, &str::to_string);
        turn_text(&format!("### A\n\n{said}"))
    }),
    ("a plan, cut twice", |s| {
        let whole = super::text_whole(s, usize::MAX, &|_| true);
        let cut: String = whole.chars().take(90).collect();
        q_clean(&format!("### A\n\n{cut}"), 60)
    }),
    ("a title, cut", |s| {
        let made = |t: &str| crate::text::disarm(t).into_owned();
        mask(&super::text_made(s, 90, &made).0)
    }),
    // Kept with its lines, which a log joins later.
    ("a reason, joined later", |s| {
        let kept = super::text_whole(s, 90, &|_| true);
        mask(&blank(&masked(&kept, 60)))
    }),
    // What a later step takes out of a text, or refuses the text for, can begin in a line
    // that is left out.
    ("a command taken out", |s| {
        static COMMAND: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"`/work \d+ --restart[^`]*`").unwrap());
        let handoff = format!("run `/work 5 --restart {s}` now");
        let handoff = super::text_whole(&handoff, usize::MAX, &|b| b.contains("--restart"));
        q_clean(&COMMAND.replace_all(&handoff, "reply"), 60_000)
    }),
    ("refused for a marker", |s| {
        use crate::approval::{used_mark_of, used_mark_text};
        let said = |mark: String| {
            let said = crate::text::posted(&format!("{mark} {s}"));
            if crate::text::has_marker(&said) || used_mark_of(said.trim_start()).is_some() {
                return String::new();
            }
            q_clean(&said, 60_000)
        };
        let used = said(used_mark_text("IC_5"));
        said(crate::text::tables::opener("Question")) + "\n" + &used
    }),
    ("kept whole", |s| {
        let seen = crate::text::masked_seen;
        mask(&seen(&seen(s)))
    }),
    // A reader leaves out the empty lines and counts from the end.
    ("the last lines of a log", |s| {
        let read = read_by_lines(s);
        let lines: Vec<&str> = read.split('\n').filter(|l| !l.is_empty()).collect();
        mask(&lines[lines.len().saturating_sub(3)..].join("\n"))
    }),
    // Masked whole before its last lines are taken, and said on a log.
    ("its last lines", |s| {
        let read = text(s, usize::MAX);
        let lines: Vec<&str> = read.lines().collect();
        mask(&read_by_lines(
            &lines[lines.len().saturating_sub(3)..].join("\n"),
        ))
    }),
    // The lines that a search finds, each cut.
    ("searched", |s| {
        let read = read_by_lines(s);
        let hits = read.split('\n').filter(|l| l.contains("Bearer"));
        let hits = hits.map(|l| l.chars().take(60).collect::<String>());
        mask(&hits.collect::<Vec<_>>().join("\n"))
    }),
    ("a stream", |s| {
        let mut out = Vec::new();
        mask_stream(&mut s.as_bytes(), &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }),
];

/// Each function outside of the mask that calls one: its file, its name, the call, how
/// often, and the ways of what it gets.
const CALLERS: &str = include_str!("callers.txt");

/// Each function that holds the text of a cycle's console file, `console-<issue>.txt`, or
/// hands it on, with the sum of its lines. None of them joins the lines of the file or
/// makes a comment of it, and a new one that does needs a chain of its own first. Where a
/// sum is red a person reads the function for that, and writes the new one.
/// Industry reads the file too, in its workshop, and keeps the line ends.
/// A program there that makes one line of this text needs such a chain as well: no way
/// above holds for it.
const HOLD_ITS_TEXT: [(&str, &str, &str); 6] = [
    ("mcp/src/tools.rs", "console", "ef004f71cfc330dd"),
    ("mcp/src/tools.rs", "masked_tail", "260c2f8752e50756"),
    ("src/main.rs", "keys_of", "d3cadde6756f68d9"),
    ("src/snapshot.rs", "tail_read", "f73c37283e9d936e"),
    ("src/snapshot.rs", "read_on", "743d23e6bf4505f4"),
    ("src/snapshot.rs", "console_of", "38127b1fa99fd0d7"),
];

/// Each other function that names the file: it hands the name on, deletes the file or
/// looks at its age, and reads nothing of it.
const NAME_IT: [(&str, &str); 8] = [
    ("core/src/home.rs", "live_console"),
    ("core/src/home.rs", "live_console_now"),
    ("cycle/src/supervise.rs", "run"),
    ("cycle/src/watch.rs", "run"),
    ("dispatch/src/apply/stop.rs", "leftovers"),
    ("dispatch/src/read/host.rs", "leftovers"),
    ("ops/src/stop.rs", "candidates"),
    ("store/src/live.rs", "pairs"),
];

/// The source of a file without its tests, and its functions with their lines.
fn functions(source: &str) -> Vec<(String, Vec<String>)> {
    let source = TESTS.find(source).map_or(source, |m| &source[..m.start()]);
    let mut out = vec![("-".to_string(), Vec::new())];
    for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
        if let Some(name) = HEAD.captures(line) {
            out.push((name[1].to_string(), Vec::new()));
        }
        out.last_mut().unwrap().1.push(line.to_string());
    }
    out
}

/// The calls of a mask in a file, by function and call. A name is one of a mask where it
/// is written with its module, or where the file takes it from there.
fn calls(file: &str, source: &str) -> BTreeMap<(String, String), usize> {
    let of_masks: BTreeMap<&str, &[&str]> = BTreeMap::from([
        (
            "mask",
            &[
                "mask",
                "mask_cut",
                "mask_to_join",
                "mask_lines",
                "mask_lines_to_join",
                "mask_tail",
                "mask_stream",
                "leaves_out",
                "text_to_cut",
                "one_line",
                "one_line_by",
                "text",
                "text_made",
                "text_whole",
                "word",
                "whole_word",
                "agreed",
            ][..],
        ),
        ("text", &["masked", "masked_seen", "posted"][..]),
        ("question", &["masked", "q_clean", "turn_text"][..]),
    ]);
    let mut bare: BTreeMap<String, String> = BTreeMap::new();
    let nested = NESTED
        .captures_iter(source)
        .map(|list| list.extract::<1>().1[0]);
    let nested = nested.flat_map(|list| IN_LIST.captures_iter(list));
    for from in TAKEN.captures_iter(source).chain(nested) {
        let names = from.get(2).or(from.get(3)).map_or("", |m| m.as_str());
        for name in names.split(',').map(str::trim) {
            if of_masks[&from[1]].contains(&name) {
                bare.insert(name.to_string(), from[1].to_string());
            }
        }
    }
    for own in ["text", "question"] {
        if file == format!("core/src/{own}.rs") {
            let names = of_masks[own].iter();
            bare.extend(names.map(|name| (name.to_string(), own.to_string())));
        }
    }
    let mut out = BTreeMap::new();
    for (function, lines) in functions(source) {
        for line in lines {
            // The name of the function itself is no call.
            let line = match HEAD.captures(&line) {
                Some(head) => line[head.get(0).unwrap().end()..].to_string(),
                None => line,
            };
            let mut add = |module: &str, name: &str| {
                if of_masks
                    .get(module)
                    .is_some_and(|names| names.contains(&name))
                {
                    let call = format!("{module}::{name}");
                    *out.entry((function.clone(), call)).or_insert(0) += 1;
                }
            };
            for found in WITH_MODULE.captures_iter(&line) {
                add(&found[1], &found[2]);
            }
            // One that is handed on as a value is called there.
            // A list of names behind `use` or `let` hands nothing on, over lines too.
            let mut from = match LIST.find(&line) {
                Some(list) => list.end(),
                None if function == "-" && !line.contains('=') => line.len(),
                None => 0,
            };
            while let Some(found) = VALUE.captures_at(&line, from) {
                // The comma behind it stands before the next one as well.
                from = found.get(2).unwrap().end();
                let module = found.get(1).map(|m| m.as_str());
                if let Some(module) = module.or(bare.get(&found[2]).map(String::as_str)) {
                    add(module, &found[2]);
                }
            }
            for found in BARE.captures_iter(&line) {
                // Not a method, nor one written with a module.
                let before = line[..found.get(0).unwrap().start()].chars().last();
                if matches!(before, Some('.' | ':')) {
                    continue;
                }
                if let Some(module) = bare.get(&found[1]) {
                    add(module, &found[1]);
                }
            }
            for name in ["mask_entry", "mask_entry_made"] {
                if line.contains(&format!(".{name}(")) {
                    let call = (function.clone(), format!("KeyState::{name}"));
                    *out.entry(call).or_insert(0) += 1;
                }
            }
        }
    }
    out
}

/// The sources of the workspace outside of tests and of the mask.
fn sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let (mut dirs, mut out) = (vec![root.to_path_buf()], Vec::new());
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let at = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if path.is_dir() {
                if !["target", "tests", "testing", "fuzz"].contains(&&*name) {
                    dirs.push(path);
                }
            } else if name.ends_with(".rs")
                && !name.ends_with("tests.rs")
                && !at.starts_with("core/src/mask")
            {
                out.push((at, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn listed() -> BTreeMap<(String, String, String), (usize, Vec<String>)> {
    let rows = CALLERS
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty());
    let rows = rows.map(|row| {
        let parts: Vec<&str> = row.split('|').map(str::trim).collect();
        let [file, function, call, many, ways] = parts[..] else {
            panic!("a row of five parts: {row}");
        };
        let ways = ways.split(';').map(|way| way.trim().to_string()).collect();
        let key = (file.into(), function.into(), call.into());
        (key, (many.parse().unwrap(), ways))
    });
    rows.collect()
}

/// What `sources` call that the list does not hold, or holds otherwise.
fn unlisted(sources: &[(String, String)]) -> Vec<String> {
    let listed = listed();
    let mut out = Vec::new();
    for (file, source) in sources {
        for ((function, call), many) in calls(file, source) {
            let row = listed.get(&(file.clone(), function.clone(), call.clone()));
            if row.map(|row| row.0) != Some(many) {
                out.push(format!("{file} | {function} | {call} | {many} |"));
            }
        }
    }
    out
}

#[test]
fn every_caller_of_a_mask_is_listed_with_a_way_that_stands_here() {
    let sources = sources();
    let mut out = unlisted(&sources);
    let called = |(file, source): &(String, String)| {
        let calls = calls(file, source).into_keys();
        let calls = calls.map(|(function, call)| (file.clone(), function, call));
        calls.collect::<Vec<_>>()
    };
    let called: BTreeSet<_> = sources.iter().flat_map(called).collect();
    let gone = listed().into_keys().filter(|row| !called.contains(row));
    out.extend(gone.map(|row| format!("no more there: {row:?}")));
    assert!(
        out.is_empty(),
        "name the way in callers.txt, and add its chain to WAYS where it is a new one:\n{}",
        out.join("\n")
    );
    let known: BTreeSet<&str> = WAYS.iter().map(|way| way.0).collect();
    let mut taken = BTreeSet::new();
    for (row, (_, ways)) in listed() {
        for way in ways {
            assert!(known.contains(&*way), "{row:?} names no way: {way:?}");
            taken.insert(way);
        }
    }
    assert_eq!(
        taken.len(),
        WAYS.len(),
        "a way that nobody takes: {taken:?}"
    );
}

/// The list is red for a caller that nobody named: one that calls, by the bare name or with
/// its module, taken alone, in a list or in a nested one; and one that hands a mask on by its
/// name, as any argument, on a line of its own too, or under a name of its own.
#[test]
fn a_made_up_caller_is_seen() {
    for (source, call) in [
        (
            "use tehas_core::text::masked;\nfn new_one(s: Option<&str>) {\n    s.map(masked);\n}\n",
            "text::masked",
        ),
        (
            "fn new_one() {\n    let hide = tehas_core::mask::mask;\n}\n",
            "mask::mask",
        ),
        (
            "use tehas_core::text::masked;\nfn new_one(s: &str) {\n    told(\n        s,\n        masked,\n    );\n}\n",
            "text::masked",
        ),
        (
            "fn new_one(s: &str) {\n    told(\n        s,\n        tehas_core::mask::mask\n    );\n}\n",
            "mask::mask",
        ),
        (
            "use tehas_core::{home, text::{disarm, masked}};\nfn new_one(s: &str) {\n    masked(s);\n}\n",
            "text::masked",
        ),
        (
            "use tehas_core::{\n    home,\n    text::masked,\n};\nfn new_one(s: &str) {\n    masked(s);\n}\n",
            "text::masked",
        ),
        (
            "use tehas_core::text::masked;\nfn new_one(s: &str) {\n    told(0, s, s, masked)?;\n}\n",
            "text::masked",
        ),
        ("fn new_one(s: &str) -> String {\n    tehas_core::mask::mask(s)\n}\n", "mask::mask"),
        ("use tehas_core::mask::{is_format, mask};\nfn new_one(s: &str) -> String {\n    mask(s)\n}\n", "mask::mask"),
        ("use tehas_core::question;\nfn new_one(s: &str) {\n    say(&question::q_clean(s, 9));\n}\n", "question::q_clean"),
        ("use tehas_core::text::{disarm, masked};\nfn new_one(s: &str) {\n    disarm(masked(s).trim());\n}\n", "text::masked"),
        ("fn new_one(keys: &mut KeyState, s: &str) {\n    keys.mask_entry(s);\n}\n", "KeyState::mask_entry"),
    ] {
        let mut all = vec![("src/made_up.rs".to_string(), source.to_string())];
        let want = format!("src/made_up.rs | new_one | {call} | 1 |");
        assert_eq!(unlisted(&all), [want]);
        all[0].1 += "// mask::mask(s)\n#[cfg(test)]\nmod tests {\n    fn a() { mask::mask(\"\") }\n}\n";
        assert_eq!(unlisted(&all).len(), 1);
    }
}

fn sum_of(lines: &[String]) -> String {
    let lines: Vec<&str> = lines.iter().map(|line| line.trim()).collect();
    let sum = Sha256::digest(lines.join("\n").trim_end());
    sum[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// What of `sources` is not as the two lists say.
fn console_changes(sources: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (file, source) in sources {
        for (function, lines) in functions(source) {
            let at = (&**file, &*function);
            let holds = HOLD_ITS_TEXT.iter().find(|row| (row.0, row.1) == at);
            let sum = sum_of(&lines);
            if let Some(row) = holds {
                if row.2 != sum {
                    out.push(format!("{file} {function} has changed, its sum is {sum}"));
                }
            } else if lines.iter().any(|line| CONSOLE.is_match(line)) && !NAME_IT.contains(&at) {
                out.push(format!("{file} {function} is new"));
            }
        }
    }
    out
}

#[test]
fn the_console_file_reaches_nobody_who_joins_its_lines_or_makes_a_comment() {
    let all = sources();
    let read = "read each: does it join lines of the console file, or make a comment of it? Then its way is a chain first";
    assert_eq!(console_changes(&all), Vec::<String>::new(), "{read}");
    let there: BTreeSet<(String, String)> = all
        .iter()
        .flat_map(|(file, source)| {
            let named = functions(source).into_iter();
            named
                .map(|(function, _)| (file.clone(), function))
                .collect::<Vec<_>>()
        })
        .collect();
    let held = HOLD_ITS_TEXT.iter().map(|row| (row.0, row.1));
    for (file, function) in held.chain(NAME_IT) {
        assert!(
            there.contains(&(file.into(), function.into())),
            "no more there: {file} {function}"
        );
    }
    // A new one is seen, and one that is listed and goes on to make a comment.
    let new = "fn posts(home: &Home) {\n    say(&q_clean(&read(home.live_console(5)), 9));\n}\n";
    let made = |file: &str, source: String| console_changes(&[(file.to_string(), source)]);
    assert_eq!(
        made("src/made_up.rs", new.to_string()),
        ["src/made_up.rs posts is new"]
    );
    let (_, tools) = all
        .iter()
        .find(|(file, _)| file == "mcp/src/tools.rs")
        .unwrap();
    let line = "    Some(mask_tail(&lines, most))\n";
    assert!(tools.contains(line));
    let posts = tools.replace(line, "    Some(q_clean(&mask_tail(&lines, most), 9))\n");
    assert_eq!(made("mcp/src/tools.rs", posts).len(), 1);
}

/// A mask that is taken under another name, given on by another module or handed on as a
/// value would be seen by nobody here.
fn renamed(sources: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for (file, source) in sources {
        // Whole statements, as one can stand on many lines.
        for (at, _) in source.match_indices("use ") {
            let start = source[..at].rfind('\n').map_or(0, |n| n + 1);
            let before = source[start..at].trim();
            if !(before.is_empty() || before == "pub" || before.starts_with("pub(")) {
                continue;
            }
            let taken = source[at..].split(';').next().unwrap_or_default();
            if RENAMED.is_match(taken) || before.starts_with("pub") && OF_A_MASK.is_match(taken) {
                let taken = taken.split_whitespace().collect::<Vec<_>>().join(" ");
                out.push(format!("{file}: {before} {taken}"));
            }
        }
    }
    out
}

#[test]
fn no_mask_is_taken_under_another_name_or_given_on() {
    assert_eq!(renamed(&sources()), Vec::<String>::new());
    for source in [
        "use tehas_core::mask::mask as hide;\n",
        "use tehas_core::mask as m;\n",
        "use tehas_core::question::{\n    self,\n    q_clean as clean,\n};\n",
        "use tehas_core::{mask as m, text};\n",
        "pub use tehas_core::mask::mask;\n",
        "pub(crate) use crate::question::q_clean;\n",
        "pub use tehas_core::mask;\n",
        "    use tehas_core::text::masked as said;\n",
    ] {
        let made = [("src/made_up.rs".to_string(), source.to_string())];
        assert_eq!(renamed(&made).len(), 1, "{source}");
    }
    for source in [
        "use tehas_core::mask::{is_format, mask};\n",
        "pub use tehas_core::time::now;\n",
        "// use tehas_core::mask as m;\n",
    ] {
        let made = [("src/made_up.rs".to_string(), source.to_string())];
        assert_eq!(renamed(&made), Vec::<String>::new(), "{source}");
    }
}

/// The words of three letters and more, and each piece of five characters of a value.
fn shown(s: &str, values: &[String]) -> BTreeMap<String, usize> {
    let marker = Regex::new(r"-----(?:BEGIN|END) [A-Z ]*(?:-----)?\**").unwrap();
    let mut s = marker.replace_all(s, "").into_owned();
    // What the mask says in place of a text, whole or cut.
    let notice = super::escapes::LEFT_OUT;
    if let Some(at) = (4..=notice.len())
        .rev()
        .find(|at| s.contains(&notice[..*at]))
    {
        s = s.replace(&notice[..at], "");
    }
    let mut out = BTreeMap::new();
    let words = s.split(|c: char| !c.is_alphanumeric() && c != '_');
    let words = words.filter(|w| w.chars().count() > 2 && *w != "withheld");
    for word in words {
        *out.entry(word.to_string()).or_insert(0) += 1;
    }
    for value in values.iter().filter(|v| v.len() >= 8) {
        let chars: Vec<char> = value.chars().collect();
        for piece in chars
            .windows(5)
            .map(|piece| piece.iter().collect::<String>())
        {
            let many = s.matches(&piece).count();
            out.insert(format!("piece {piece}"), many);
        }
    }
    out
}

const KEY: &str = "mask::ways_tests::a_key_stays_muted_beside_a_line_that_is_left_out";

/// The reader of a log mutes the lines of a key without its header by a body and stars
/// behind them. It mutes no line of a key less where that last line is left out.
#[test]
fn a_key_stays_muted_beside_a_line_that_is_left_out() {
    if std::env::var("MADEUP_KEY_SECRET").is_err() {
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        program.args(["--exact", KEY]).env("HOME", "/nonexistent");
        program.env("MADEUP_KEY_SECRET", "say \"it\" 4417");
        let out = program.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let body = |n: usize| "madeUpKeyBody0123456789+/".repeat(3)[n..n + 64].to_string();
    let (plain, escaped) = ("say \"it\" 4417", r"say \u0022it\u0022 4417");
    let shown = |text: &[String]| {
        let mut keys = KeyState::new();
        let file: Vec<String> = text.iter().map(|line| keys.mask_entry(line)).collect();
        let read = [
            mask_lines(text).0.join("\n"),
            mask_lines(&file).0.join("\n"),
        ];
        read.map(|read| read.matches("madeUpKey").count())
    };
    let mut muted = 0;
    for lines in 0..4 {
        for long in [20, 40, 64] {
            for last in [
                format!("{}{plain} {escaped}", &body(5)[..long]),
                format!("{}*** {escaped}", &body(5)[..long]),
                format!("{plain} {escaped}"),
                format!("*** {escaped}"),
                escaped.to_string(),
            ] {
                // Before the key a line in which the mask hid something: it is muted too.
                for before in ["a plain line", "madeUpKey token: ***"] {
                    let mut text: Vec<String> = vec!["a plain line".into(), before.into()];
                    text.extend((0..lines).map(body));
                    text.extend([last.clone(), "a plain line".into()]);
                    let (old, new) = (unread(|| shown(&text)), shown(&text));
                    assert!(
                        new[0] <= old[0] && new[1] <= old[1],
                        "{old:?} {new:?} {text:?}"
                    );
                    muted += usize::from(text.concat().contains("madeUpKey") && old[1] == 0);
                }
            }
        }
    }
    assert!(muted > 20, "the reader muted few keys: {muted}");
}

/// The mark stands for the line that looked like the end of a key, and for no other that
/// is left out: by it the reader mutes the lines before.
#[test]
fn only_the_end_of_a_key_gets_its_mark() {
    let body = "madeUpKeyBody0123456789+/".repeat(3)[..64].to_string();
    let written = format!("say it\n{body}*** and it\n*** is said\nas it is");
    let (all, end) = (
        |n| std::iter::once(0..n).collect::<Vec<_>>(),
        super::KEY_END,
    );
    let without = |found: usize, as_many, written: &str, made: &str| {
        super::entry_without(&all(found), as_many, written, made)
    };
    assert_eq!(
        without(3, true, &written, &written),
        format!("***\n{end}\n***\nas it is")
    );
    // None where no line looked so.
    let plain = "a\nb\n***\nas it is";
    assert_eq!(without(3, true, plain, plain), "***\n***\n***\nas it is");
    // An entry left out whole has its lines, and a cut takes the same ones.
    let footer = "-----END RSA PRIVATE KEY-----";
    let written = format!("{footer}\nlong and so on\n\n{body}\n*** x\nmore");
    let want = format!("{footer}\n***\n\n***\n{end}");
    assert_eq!(
        without(1, false, &written, &written),
        format!("{want}\n***")
    );
    let cut = written.replace("\nmore", "\n[...]");
    assert_eq!(without(1, false, &written, &cut), format!("{want}\n[...]"));
    let cut = format!("{footer}\n[...]");
    assert_eq!(without(1, false, &written, &cut), cut);
    // What is left of a footer behind stars.
    assert_eq!(without(1, true, "a ***-----", "a ***-----"), "***-----");
}

/// A key can begin in one entry of the console file and end in another. Whatever a writer
/// cuts or leaves out, the reader shows no line of a key that it mutes with no line left
/// out, and no part of a value, on made-up files that are full of both.
#[test]
fn a_file_with_entries_cut_and_left_out_shows_no_more_of_a_key() {
    const ESCAPED: &str = r#"pa\"ss-4417"#;
    let values = ["pa\"ss-4417", "first-half\nother-half"].map(String::from);
    let masks = super::secret_masks(std::iter::empty(), &values);
    let kind = "RSA PRIVATE KEY";
    let body = "madeUpKeyBody0123456789+/".repeat(4);
    let mut seed = 0x9026_u64;
    let mut drawn = |many: usize| {
        seed = seed
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        (seed >> 33) as usize % many
    };
    // The first `lines` lines and 700 characters of an entry, cut at the end of a line.
    let made = |written: &str| {
        let head = written.split('\n').take(10).collect::<Vec<_>>().join("\n");
        let end = head
            .char_indices()
            .nth(700)
            .map_or(head.len(), |(at, _)| at);
        let end = match head[end..].starts_with('\n') || end == head.len() {
            true => end,
            false => head[..end].rfind('\n').unwrap_or(end),
        };
        match end < written.len() {
            true => format!("{}\n[...]", head[..end].trim_end()),
            false => head[..end].to_string(),
        }
    };
    let file = |entries: &[String]| {
        let (mut keys, mut file) = (KeyState::new(), Vec::new());
        for entry in entries {
            let entry = keys.mask_entry_made_by(&masks.whole, None, entry, &made);
            let lines = entry.split('\n').enumerate();
            file.extend(lines.map(|(n, line)| match n {
                0 => format!("10:11:12 coder      {line}"),
                _ => format!("{:20}{line}", ""),
            }));
        }
        let line = |line: &str| super::mask_by(&masks.lines, None, line, true);
        (super::mask_lines_by(&file, &line).0, file)
    };
    let (mut reached, mut muted) = (0, 0);
    for case in 0..6_000 {
        let mut n = 0;
        let mut line = || {
            n += 1;
            let of_key = format!("{n:03}{}", &body[n % 20..][..61]);
            match drawn(100) {
                0..30 => of_key,
                30..38 => format!("-----BEGIN {kind}-----"),
                38..50 => format!("-----END {kind}-----"),
                50..60 => format!("{ESCAPED} {}", "word ".repeat(200)),
                60..68 => format!("at {ESCAPED} end"),
                68..72 => format!("{of_key}{} {ESCAPED}", values[0]),
                72..78 => values[1].clone(),
                78..92 => "a plain line".to_string(),
                92..95 => String::new(),
                95..98 => values[0].clone(),
                _ => "a ***-----".to_string(),
            }
        };
        let entries: Vec<String> = (0..1 + case % 6)
            .map(|at| {
                let lines = (0..1 + (case / 6 + at * 5) % 6).map(|_| line());
                lines.collect::<Vec<_>>().join("\n").trim().to_string()
            })
            .collect();
        let ((old, _), (new, written)) = (unread(|| file(&entries)), file(&entries));
        let shown = |lines: &[String], n: usize| {
            let of_key = format!("{n:03}{}", &body[n % 20..][..20]);
            lines.iter().any(|line| line.contains(&of_key))
        };
        for n in 1..=n {
            let old = shown(&old, n);
            assert!(
                old || !shown(&new, n),
                "{case}, {n}: {entries:?}\n{written:?}\n{new:?}"
            );
            muted += usize::from(!old);
        }
        for part in ["ss-4417", "first-half", "other-half"] {
            assert!(
                !new.iter().any(|line| line.contains(part)),
                "{case}: {new:?}"
            );
        }
        let left_out = written.iter().any(|l| l.contains(super::escapes::LEFT_OUT));
        reached += usize::from(left_out && written.iter().any(|l| l.trim() == "[...]"));
    }
    assert!(reached > 500 && muted > 5_000, "{reached} {muted}");
}

/// The mark of a line that was the end of a key can stand in a text of anybody. Read
/// there it mutes lines, and shows none that is muted without it.
#[test]
fn a_made_up_mark_of_a_key_s_end_only_mutes_more() {
    let body = "madeUpKeyBody0123456789+/".repeat(3)[..64].to_string();
    let kind = "PRIVATE KEY";
    let lines = [
        "a plain line".to_string(),
        String::new(),
        "token: ***".into(),
        "[...]".into(),
        body.clone(),
        format!("10:11:12 coder      {body}"),
        format!("{body}***"),
        body[..20].to_string(),
        format!("-----BEGIN {kind}-----"),
        format!("-----END {kind}-----"),
        format!("-----BEGIN {kind}-----{body}-----END {kind}-----"),
    ];
    let (mut seed, mut more) = (0x5988_u64, 0);
    let mut drawn = |many: usize| {
        seed = seed
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        (seed >> 33) as usize % many
    };
    for _ in 0..20_000 {
        let mut text: Vec<String> = (0..1 + drawn(12))
            .map(|_| lines[drawn(lines.len())].clone())
            .collect();
        let at = drawn(text.len());
        let before = ["", "a word ", "10:11:12 coder      ", "    "][drawn(4)];
        // The same line, with the mark and with stars that are none.
        text[at] = format!("{before}*** *** .");
        let (without, open) = mask_lines(&text);
        text[at] = format!("{before}{}", super::KEY_END);
        let (with, open_with) = mask_lines(&text);
        assert_eq!(open, open_with, "{text:?}");
        assert_eq!(without.len(), with.len());
        for (n, (old, new)) in without.iter().zip(&with).enumerate() {
            assert!(
                n == at || new == old || new == "***",
                "{text:?}\n{without:?}\n{with:?}"
            );
            more += usize::from(new != old);
        }
    }
    assert!(more > 1000, "the mark muted next to nothing: {more}");
}

const NAME: &str = "mask::ways_tests::no_way_shows_a_word_more_for_a_line_that_is_left_out";

#[test]
fn no_way_shows_a_word_more_for_a_line_that_is_left_out() {
    let named = |n: usize| format!("MADEUP_{n}_SECRET");
    if let Ok(seed) = std::env::var("MADEUP_WAYS") {
        let values: Vec<String> = (0..8)
            .filter_map(|n| std::env::var(named(n)).ok())
            .collect();
        let mut seed: u64 = seed.parse().unwrap();
        let mut fewer = 0;
        for _ in 0..60 {
            let text = super::escaped_tests::text_of(&mut seed, &values);
            // A name at the end of a line, and its secret on the next.
            let text = format!("{text} Bearer \nmadeUp0123456789value {text}");
            for (way, run) in WAYS {
                let (old, new) = (unread(|| run(&text)), run(&text));
                fewer += usize::from(old != new);
                let (was, is) = (shown(&old, &values), shown(&new, &values));
                for (word, many) in is {
                    let before = was.get(&word).copied().unwrap_or(0);
                    assert!(
                        many <= before,
                        "{way}: {word:?} of {text:?}\nheld {values:?}\nold {old:?}\nnew {new:?}"
                    );
                }
            }
        }
        assert!(
            fewer > 0 || values.iter().all(|v| v.len() < 8),
            "nothing is left out"
        );
        return;
    }
    let mut seed = 0x5479;
    let mut rounds = Vec::new();
    for round in 0..16 {
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        program.args(["--exact", NAME]).env("HOME", "/nonexistent");
        program.env("MADEUP_WAYS", round.to_string());
        let (mut values, _) = super::escaped_tests::made_up(&mut seed);
        values.push("wide\u{1f600}part-2210".to_string());
        for (n, value) in values.iter().enumerate() {
            program.env(named(n), value);
        }
        program.stdout(std::process::Stdio::piped());
        rounds.push(program.spawn().unwrap());
    }
    for round in rounds {
        let out = round.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }
}
