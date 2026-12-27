//! What the poll reads off an issue's own text: the hash an approval binds
//! (tehas_core::approval), the files its body names (tehas_core::size), and
//! the links and promises of attachments the text itself shows. Which links
//! the site holds as its files is the site's own word, asked on the
//! blueprints port at the queue read.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::{LazyLock, OnceLock};
pub use tehas_core::approval::{body_sha256, body_sum, title_sha256, title_sum};

/// The info string of the block, the one name the reader of a body and the
/// writer of one both use.
pub use tehas_core::plan::SPEC_INFO;

/// The files a body names, as the measure counts them.
pub fn size_files(body: &str, max_bytes: usize, max_lines: usize) -> usize {
    tehas_core::size::files(body.as_bytes(), max_bytes, max_lines)
}

/// The shape of a link of the site's storage, kept here for the two reads
/// that split a text on their own: the start's record of the links its body
/// held, and the plan's check that the brief approved every link the new
/// body holds. It is a text splitter and nothing more: which links the site
/// holds as its files is the site's own word, asked on the blueprints port
/// at the queue read. Nothing fetches by this shape, and no start is judged
/// by it. Two decisions still turn on it: the plan's check refuses a plan
/// whose body links what the brief did not hold, and the links the start
/// writes into its record are what the cycle's checker with a record may
/// take: a record that names links starts no checker without the program.
/// tehas-app/tehas-factory#5613 is filed to take those two onto the site's
/// word too.
const LINK_RULE: &str = r"https://(?:github\.com/user-attachments/(?:assets|files)/|github\.com/\.*[A-Za-z0-9_-][A-Za-z0-9_.-]*/\.*[A-Za-z0-9_-][A-Za-z0-9_.-]*/(?:assets|files)/[0-9]+/|user-images\.githubusercontent\.com/)\.*(?:[A-Za-z0-9_~&=+-]|%(?:[013-46-9A-Fa-f][0-9A-Fa-f]|2[0-9A-Da-d]|5[0-9ABabD-Fd-f]))(?:[A-Za-z0-9._~?&=+-]|%(?:[013-46-9A-Fa-f][0-9A-Fa-f]|2[0-9A-Da-d]|5[0-9ABabD-Fd-f]))*(?:/\.*(?:[A-Za-z0-9_~&=+-]|%(?:[013-46-9A-Fa-f][0-9A-Fa-f]|2[0-9A-Da-d]|5[0-9ABabD-Fd-f]))(?:[A-Za-z0-9._~?&=+-]|%(?:[013-46-9A-Fa-f][0-9A-Fa-f]|2[0-9A-Da-d]|5[0-9ABabD-Fd-f]))*)*";

static LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(LINK_RULE).unwrap());

/// The links of the site's storage in a text, each once, in the order the
/// text has them: what the start records and the plan's check compares,
/// where the caller already owns the found set. Which of a text's links the
/// site holds as its files is the site's own word, asked on the blueprints
/// port at the queue read. What still turns on this split is named beside
/// the rule above (tehas-app/tehas-factory#5613).
pub fn link_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in LINK_RE.find_iter(text) {
        if !out.iter().any(|have| have == m.as_str()) {
            out.push(m.as_str().to_string());
        }
    }
    out
}

/// The `pi-spec v1` block a lean start needs, asked of an issue's body. The
/// reader itself is [`tehas_core::plan::spec_block`], the one function the poll
/// and the writer of a plan both ask, so the two cannot disagree about the same
/// body; this is the poll's name for its question. tehas asks only that one such
/// block is there and holds valid JSON; the fields are pi-rukas's to judge, and
/// lean's own `ready` step still runs.
pub fn has_spec(body: &str) -> bool {
    tehas_core::plan::spec_block(body).is_some()
}

/// Why an issue starts no lean for the want of its `pi-spec v1` block.
pub fn no_spec() -> String {
    format!("its text holds no `{SPEC_INFO}` block for the lean driver to read: it is not there, or it is not the one block of valid JSON lean needs")
}

/// What the poll says on an issue it will not start lean for the want of its
/// `pi-spec v1` block: the reason, and what a person does next. One sentence
/// for the log and the comment both.
pub fn no_spec_said(ask: &str) -> String {
    let why = no_spec();
    if ask == crate::decide::HOST {
        return format!(
            "{why}. A person writes that block, and the host approves it again with `tehas start`."
        );
    }
    format!("{why}. A person writes that block, and applies `{ask}` again.")
}

/// What a plan's start binds: the title and the body together, without the
/// white space at their ends and the carriage returns, which GitHub may change
/// on its own.
pub fn plan_sum(issue: &Value) -> String {
    let part = |k: &str| issue.get(k).and_then(Value::as_str).unwrap_or("");
    plan_sum_of(part("title"), part("body"))
}

/// [`plan_sum`] of a title and a body read as text.
pub fn plan_sum_of(title: &str, body: &str) -> String {
    let part = |t: &str| t.replace('\r', "").trim().to_string();
    tehas_core::sum::sha256_hex(json!([part(title), part(body)]).to_string().as_bytes())
}

/// Whether the text of `t` is the one an approval recorded as `sum`, None when
/// its raw text could not be read. An approval taken before the site held its
/// own text records the rendered text, so it holds on that while the body was
/// never edited since; a body changed since, by tehas's own marker included,
/// needs one fresh approval.
pub(crate) fn is_approved(t: &tehas_core::events::EditRecord, sum: &str) -> Option<bool> {
    let raw = t.raw.text().map(body_sum)?;
    let edited = matches!(t.last_edited, tehas_core::events::Stamp::At(_));
    Some(raw == sum || (!edited && body_sum(t.body_text()) == sum))
}

/// The sum an approval comment must name: [`plan_sum_of`] the title and
/// the text as written, markers and all. It is the text the start records
/// and the cycle holds the start to, so a marker added after the comment
/// changes the sum. None when the title or the text as written could not
/// be read: no sum, no approval.
pub fn approval_sum(t: &tehas_core::events::EditRecord) -> Option<String> {
    Some(plan_sum_of(t.title.as_deref()?, t.raw.text()?))
}

/// The numbers a text names with a closing keyword: `Closes`, `Fixes` or
/// `Resolves` (any case, colon or none) in front of `#N`, and the references
/// that keyword carries on: `Closes #21 and #22` names both. A number is read
/// whole, so `#210` names 210 and never 21, and a keyword the words before it
/// deny names nothing: `does not fix #7` holds no issue.
///
/// The dispatcher's own reading, and wider than the single-reference one the
/// cycle and the apply step match (`console/cycle/src/runner.rs`,
/// `console/dispatch/src/apply/start.rs`, `lib/cycles.sh`): it also reads a run
/// of references behind one keyword. Only a hold is read here, never a start,
/// so the two cannot start work twice on one pull request.
pub fn closing_numbers(body: &str) -> Vec<u64> {
    // The keyword and the reference it names: `Closes`, `Fixes` or `Resolves`
    // (any case, colon or none) in front of `#` and a number. The `\b` before
    // the digits reaches into the reference's own `#`, and the `\b` after them
    // reads the number whole: `#210` is one reference and never `#21` with a
    // `0` left after it, and `#7and` is one word that names nothing at all.
    static KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?):?\s+#([0-9]{1,18})\b").unwrap()
    });
    // A separator between two references of one keyword: the white space and
    // commas they are held together by, and the words of a list, nothing else.
    // `(?i)` because the keyword above is any case.
    static SEPARATORS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)^(?:[\s,]+|\s*(?:and|or)\s*)+").unwrap());
    // The next reference of a run, where the separators left the text.
    static REFERENCE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)^#([0-9]{1,18})\b").unwrap());
    let mut out: Vec<u64> = Vec::new();
    // A number named twice, by two keywords of one body, is named once.
    let mut seen: BTreeSet<u64> = BTreeSet::new();
    for c in KEYWORD.captures_iter(body) {
        let Some(m) = c.get(1) else {
            continue;
        };
        // A keyword the words before it deny names nothing, and neither does
        // its run: `does not fix #7` says the pull request leaves 7 open.
        if c.get(0).is_some_and(|k| denied(&body[..k.start()])) {
            continue;
        }
        // A reference too long for the type names no issue, and a reference
        // GitHub cannot link names nothing: neither ends the run.
        if let Ok(n) = m.as_str().parse() {
            if seen.insert(n) {
                out.push(n);
            }
        }
        // The references the same keyword carries on: the `#22` of
        // `Closes #21 and #22`. The keyword's own number is already pushed, so
        // the run starts after the whole match: separators, then a reference at
        // once, until the text is not that shape any more.
        let mut rest = &body[m.end()..];
        while let Some(sep) = SEPARATORS.find(rest) {
            let tail = &rest[sep.end()..];
            let Some(n) = REFERENCE.captures(tail) else {
                break;
            };
            let Some(num) = n.get(1) else {
                break;
            };
            // A reference too long for the type names no issue, and ends no run.
            if let Ok(y) = num.as_str().parse() {
                if seen.insert(y) {
                    out.push(y);
                }
            }
            // A reference of 19 digits or more is no number's: it names nothing
            // and ends the run, for the text after it is no separator.
            if tail[num.end()..].starts_with(|c: char| c.is_ascii_digit())
                || num.end() >= tail.len()
            {
                break;
            }
            rest = &tail[num.end()..];
        }
    }
    out
}

/// Whether the words before a closing keyword deny it: `not`, `no` or `never`
/// one or two words back, or a word with `n't` on its end. The reading of
/// `negated` in `tehas_core::issue_pull`, which the cycle's finish
/// reads a body with: `does not fix #7`, `no test fixes #7`, `doesn't fix #7`
/// and `never fixed #7` name no issue. A negation further back is another
/// clause's: `nothing here, but it fixes #7` names 7.
fn denied(before: &str) -> bool {
    const NO: [&str; 3] = ["not", "no", "never"];
    before
        .trim_end()
        .to_ascii_lowercase()
        .rsplit(char::is_whitespace)
        .take(2)
        .any(|word| NO.contains(&word) || word.ends_with("n't"))
}

/// The label the poll gives an issue whose title starts with the epic marker.
pub const EPIC: &str = "epic";

/// Whether a title starts with the epic marker: the word `epic` in any case,
/// first or after one opening bracket, then `:`, a closing bracket or white
/// space. Only the start counts, so a part that names its epic later in its
/// title is no epic.
pub fn epic_marker(title: &str) -> bool {
    static MARK: OnceLock<Regex> = OnceLock::new();
    MARK.get_or_init(|| Regex::new(r"(?i)^[\[(]?epic[:)\]\s]").unwrap())
        .is_match(title)
}

/// The first unfilled placeholder of a text.
fn placeholder(text: &str) -> Option<String> {
    static SAID: OnceLock<Regex> = OnceLock::new();
    static SPACE: OnceLock<Regex> = OnceLock::new();
    const WHAT: [&str; 17] = [
        "screenshot",
        "image",
        "picture",
        "figure",
        "shot",
        "mockup",
        "mock",
        "diagram",
        "attachment",
        "file",
        "video",
        "gif",
        "screencast",
        "thumbnail",
        "animation",
        "example",
        "prototype",
    ];
    let said = SAID.get_or_init(|| {
        // \s, not [[:space:]]: jq's class takes Unicode spaces, Rust's is ASCII.
        Regex::new(r"(?i)[a-z0-9_.-]+(?:\s+|_)goes(?:\s+|_)here").unwrap()
    });
    let space = SPACE.get_or_init(|| Regex::new(r"\s+").unwrap());
    said.find_iter(text)
        .map(|m| m.as_str())
        .find(|m| {
            let low = m.to_ascii_lowercase();
            let spaced = space.replace_all(&low, " ");
            WHAT.iter()
                .any(|w| format!("{w} goes here") == spaced || format!("{w}_goes_here") == low)
        })
        .map(str::to_string)
}

pub(crate) fn strings<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        Value::Object(m) => m.values().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// The word a text of the answer promises, read as a text alone: whether
/// the site lists files of it is the judge's question, asked of the site.
pub fn promise(answer: &Value) -> Option<String> {
    let mut texts = Vec::new();
    strings(answer, &mut texts);
    promise_of(&texts)
}

/// promise over the texts of an answer, in the order it walks them.
pub fn promise_of<T: AsRef<str>>(texts: &[T]) -> Option<String> {
    let texts: Vec<&str> = texts.iter().map(AsRef::as_ref).collect();
    // jq writes the word as JSON: a form feed comes out as the two
    // characters \f, and any other control character as an escape the bash
    // refuses.
    let word = texts
        .iter()
        .filter_map(|t| placeholder(t))
        .find(|p| !p.is_empty() && p.chars().count() <= 80 && !p.contains(['\t', '\r', '\n']))?;
    if word
        .chars()
        .any(|c| (c < ' ' && c != '\x0c') || c == '\x7f')
    {
        return None;
    }
    Some(word.replace('\x0c', "\\f"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::events::{EditRecord, Raw, Text};

    #[test]
    fn a_title_that_starts_with_the_epic_marker_is_an_epic() {
        for t in [
            "EPIC: Billing rework",
            "Epic: x",
            "epic: x",
            "EpIc: x",
            "(Epic) x",
            "[EPIC] x",
            "EPIC: Epic: x",
            "Epic billing rework",
            "[epic: billing] x",
        ] {
            assert!(epic_marker(t), "{t}");
        }
    }

    #[test]
    fn the_word_anywhere_else_is_no_marker() {
        for t in [
            "feat: WS-A child of epic 412: x",
            "feat: CSV parser (import epic 2/4)",
            "Epicenter map",
            "epics view polish",
            "Epic",
            "",
            " Epic: x",
            "[[Epic]] x",
            "Epic-wide rename",
        ] {
            assert!(!epic_marker(t), "{t}");
        }
    }

    #[test]
    fn an_unfilled_placeholder_in_a_text_that_links_nothing_is_a_promise() {
        assert_eq!(
            promise(&json!({"body": "The screenshot is the place. SCREENSHOT GOES HERE."}))
                .as_deref(),
            Some("SCREENSHOT GOES HERE")
        );
        assert_eq!(
            promise(&json!({"title": "IMAGE GOES HERE", "body": "A plain body."})).as_deref(),
            Some("IMAGE GOES HERE")
        );
        assert_eq!(
            promise(&json!({"body": "The Mockup goes here."})).as_deref(),
            Some("Mockup goes here")
        );
    }

    #[test]
    fn the_name_of_a_file_before_goes_here_is_a_promise() {
        for words in [
            "SCREENSHOT GOES HERE",
            "SCREENSHOT_GOES_HERE",
            "IMAGE GOES HERE",
            "image goes here",
            "the picture goes here",
            "MOCKUP GOES HERE",
            "the file goes here",
            "the video goes here",
            "shot goes here",
            "the figure goes here",
            "the diagram goes here",
            "the screencast goes here",
            "the thumbnail goes here",
            "the animation goes here",
            "the attachment goes here",
            "the gif goes here",
            "the example goes here",
        ] {
            let text = format!("See ({words}) for the layout of the header.");
            assert_eq!(
                promise(&json!({"body": text})).as_deref(),
                Some(words.strip_prefix("the ").unwrap_or(words))
            );
        }
    }

    #[test]
    fn the_same_words_of_something_that_is_no_file_are_prose() {
        for words in [
            "the value goes here in the code",
            "goes here",
            "WORDS GOES HERE",
            "the plan goes here, then the build",
            "the name goes here",
            "the title goes here",
            "a sentence goes here",
            "nothing goes here at all",
        ] {
            let text = format!("In the form, {words}, and the rest is clear.");
            assert_eq!(promise(&json!({"body": text})), None, "{words}");
        }
        assert_eq!(
            promise(&json!({"body": "Plain words about the feature, with no gap in them."})),
            None
        );
        assert_eq!(
            promise(&json!({"body": "The feature works as the manual says."})),
            None
        );
    }

    #[test]
    fn the_promise_of_a_body_at_any_depth_of_the_answer() {
        // Spelled from parts: this file is read by no rule, but the fixture of
        // the shell test it replaces was, and the words stay as they were.
        let body = format!("The body reads IMAGE{}GOES{}HERE.", '_', '_');
        let v = json!({"data": {"repository": {"issue": {"lastEditedAt": null, "editor": null, "body": body}}}});
        assert_eq!(promise(&v).as_deref(), Some("IMAGE_GOES_HERE"));
    }

    #[test]
    fn a_promise_with_a_line_end_or_of_more_than_80_characters_is_no_answer() {
        assert_eq!(promise(&json!({"body": "SCREENSHOT GOES\nHERE"})), None);
        let long = format!("{} GOES HERE", "A".repeat(90));
        assert_eq!(promise(&json!({"body": long})), None);
    }

    #[test]
    fn an_answer_with_no_text_that_promises_promises_nothing() {
        for v in [
            json!({"body": 42}),
            json!({}),
            json!([]),
            Value::Null,
            json!(42),
            json!({"body": null}),
            json!(["a screenshot goes", 42]),
            json!({"number": 7, "state": "open"}),
        ] {
            assert_eq!(promise(&v), None, "{v}");
        }
    }

    #[test]
    fn a_body_names_every_issue_its_closing_keywords_name() {
        assert_eq!(closing_numbers("Closes #9"), [9]);
        assert_eq!(closing_numbers("Closes #9 and #8, fixes #7"), [9, 8, 7]);
        assert_eq!(closing_numbers("Resolves: #91"), [91]);
        // A longer number is no shorter one's, and a bare reference names
        // nothing.
        assert_eq!(closing_numbers("Closes #90"), [90]);
        assert!(closing_numbers("See #9").is_empty());
        assert!(closing_numbers("").is_empty());
    }

    #[test]
    fn a_keyword_the_words_before_it_deny_names_nothing() {
        // The negatives the cycle's finish reads (`tehas_core::issue_pull::negated`),
        // so a body the finish does not call the issue's holds nothing either.
        for body in [
            "This does not fix #7",
            "No test fixes #7",
            "It never fixed #7",
            "This doesn't fix #7",
            "Does NOT close #7 and #8",
        ] {
            assert!(closing_numbers(body).is_empty(), "{body}");
        }
        // A negation further back is another clause's.
        assert_eq!(closing_numbers("Nothing here, but it fixes #7"), [7]);
        // One denied keyword leaves the next one standing.
        assert_eq!(closing_numbers("Does not fix #7. Closes #8"), [8]);
    }

    #[test]
    fn a_run_of_references_behind_one_keyword_names_them_all() {
        assert_eq!(closing_numbers("Closes #7, #8, #9"), [7, 8, 9]);
        assert_eq!(
            closing_numbers("Closes #7 and #8 and #9 and #10"),
            [7, 8, 9, 10]
        );
        // `Closes #7, #8 and then #9`: the word ends the run, but a reference
        // already read is read, so the last one is not the keyword's.
        assert_eq!(closing_numbers("Closes #7, #8 and then #9"), [7, 8]);
        // `Closes #7and #8`: `#7and` is one word, so the keyword names no
        // number of its own and the run holds nothing: 7 is named by nothing.
        assert!(closing_numbers("Closes #7and #8").is_empty());
        // A reference too long for the type names no issue and ends nothing:
        // the rest of the run is still read. A reference of 19 digits or more
        // is no number's at all: the keyword that leads it names nothing, and
        // what follows it is no run of that keyword's.
        assert_eq!(
            closing_numbers("Closes #21 and #99999999999999999999"),
            [21]
        );
        assert!(
            closing_numbers("Closes #99999999999999999999 and #21").is_empty(),
            "a keyword whose own number is too long names nothing"
        );
        // Non-ASCII digits are no reference at all: u64 refuses them.
        assert!(closing_numbers("Closes #٧ and #8").is_empty());
    }

    #[test]
    fn a_lean_start_needs_the_one_spec_block_of_valid_json() {
        assert!(has_spec("```pi-spec v1\n{\"intent\":\"x\"}\n```"));
        assert!(has_spec(
            "```pi-spec v1\n---\n{\"intent\":\"x\"}\n```\n\nPart."
        ));
        // None, two, and one that is no JSON all refuse the start.
        assert!(!has_spec("A plain body."));
        assert!(!has_spec(""));
        assert!(!has_spec("```pi-spec v1\nnot json\n```"));
        assert!(!has_spec(
            "```pi-spec v1\n{\"a\":1}\n```\n\n```pi-spec v1\n{\"b\":2}\n```"
        ));
        // A block of another name is no block, and the comment a person is
        // given names the ask they apply again.
        assert!(!has_spec("```json\n{\"a\":1}\n```"));
        assert!(no_spec_said("tehas:ready").contains("`tehas:ready`"));
        assert!(no_spec_said("tehas:ready").contains(SPEC_INFO));
    }

    #[test]
    fn the_hash_drops_carriage_returns() {
        assert_eq!(
            body_sha256(&json!({"body": "a\r\nb"})),
            body_sha256(&json!({"body": "a\nb"}))
        );
        // printf '' | sha256sum, printf 'Words.' | sha256sum, and the same of
        // a\nb.
        assert_eq!(
            body_sha256(&json!({})),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            body_sha256(&json!({"body": "Words."})),
            "44dcebcdcc564a642123c985ea211a70d843bbb02df908a1a46172c4ca15c11f"
        );
        assert_eq!(
            body_sha256(&json!({"body": "a\r\nb"})),
            "7e18f737311b2dc3b2f269dd78396b0351f14fb66efa879f768cb23181883c78"
        );
    }

    #[test]
    fn a_plans_sum_binds_title_and_body_as_github_may_trim_them() {
        let sum = plan_sum(&json!({"title": "Fast", "body": "## Plan\n\nDo it."}));
        for same in [
            json!({"title": " Fast\n", "body": "## Plan\r\n\r\nDo it.\n"}),
            json!({"title": "Fast", "body": "\n## Plan\n\nDo it.  "}),
        ] {
            assert_eq!(plan_sum(&same), sum, "{same}");
        }
        for other in [
            json!({"title": "Fast", "body": "## Plan\n\nDo it, and more."}),
            json!({"title": "Faster", "body": "## Plan\n\nDo it."}),
            // The break between the two is part of what is summed.
            json!({"title": "Fast\n## Plan", "body": "Do it."}),
            json!({"body": "## Plan\n\nDo it."}),
            json!({}),
        ] {
            assert_ne!(plan_sum(&other), sum, "{other}");
        }
    }

    /// A page with every line break and run of spaces as one space, so that
    /// a phrase is found wherever its lines are wrapped.
    fn flat(page: &str) -> String {
        page.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The manual's way to the sum of an approval comment is the poll's:
    /// the sum it shows for its example is the one the poll works out.
    #[test]
    fn the_manuals_worked_sum_is_the_one_the_poll_reads() {
        let page = include_str!("../../../host/docs/operating.md");
        let sum = plan_sum_of("Ship the gate", "The gate runs on every pull.");
        let said = flat(page);
        assert!(
            said.contains("the title `Ship the gate` and the text `The gate runs on every pull.`"),
            "the manual shows its example"
        );
        assert!(
            said.contains(&format!("the sum is `{sum}`")),
            "the manual shows the sum {sum}"
        );
        // The recipe the cases below were run with.
        for line in [
            "gh issue view N --repo OWNER/REPO --json title,body | python3 -c '",
            r#"ws = "\t\n\v\f\r \x85\xa0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000""#,
            r#"pair = [(i[k] or "").replace("\r", "").strip(ws) for k in ("title", "body")]"#,
            r#"text = json.dumps(pair, ensure_ascii=False, separators=(",", ":"))"#,
            "print(hashlib.sha256(text.encode()).hexdigest())'",
        ] {
            assert!(page.contains(line), "the manual's recipe holds {line}");
        }
    }

    /// The label of the port word `word`, as `host/labels.tsv`, the
    /// labels' one owner, names it.
    fn label_of(word: &str) -> &'static str {
        include_str!("../../../host/labels.tsv")
            .lines()
            .find(|l| l.split('\t').next_back() == Some(word))
            .and_then(|l| l.split('\t').next())
            .unwrap_or_else(|| panic!("no port word {word} in host/labels.tsv"))
    }

    /// The manual says the rule the poll reads: the comment is the one
    /// line and nothing else, on an issue that carries the label, and the
    /// refusal reply gives the line. It no longer says that quoted lines,
    /// code or HTML comments are passed over.
    #[test]
    fn the_manual_says_the_comment_is_the_one_line_and_nothing_else() {
        let page = flat(include_str!("../../../host/docs/operating.md"));
        let either = format!(
            "`{}` or `{}`",
            label_of("Act::Approve"),
            label_of("Act::Block")
        );
        for said in [
            "The comment's whole text is the one line `Start #<number> on <sum>`",
            &format!("must carry {either}"),
            "replies once on the issue with the line to copy",
            // The one reply after which no new comment is needed.
            "could not tell that the account is the one on its list",
            "the same comment starts the issue",
        ] {
            assert!(page.contains(said), "the manual says {said}");
        }
        for gone in ["comments do not count", "uoted lines"] {
            assert!(!page.contains(gone), "the manual no longer says {gone}");
        }
        // An indented line is code on GitHub and approves nothing: the
        // manual and both table rows say so.
        assert!(page.contains("The line must not be indented"));
        assert!(page.contains("four or more spaces"));
        let features = include_str!("../../../host/docs/features.md");
        let tools = include_str!("../../../host/docs/tools.md");
        for (name, doc) in [("features", features), ("tools", tools)] {
            let row = doc
                .lines()
                .find(|l| {
                    l.starts_with("| Approving with a comment ")
                        || l.starts_with("| `TEHAS_COMMENT_APPROVAL`")
                })
                .unwrap_or_else(|| panic!("the {name} page has the row"));
            for said in [
                "only the one line `Start #<number> on <sum>`",
                "not indented",
                &either,
            ] {
                assert!(row.contains(said), "the {name} row says {said}");
            }
            for gone in ["naming the issue and the sum", "stands in for the label"] {
                assert!(!row.contains(gone), "the {name} row no longer says {gone}");
            }
        }
    }

    /// The manual's recipe for the sum gave each of these, read from the
    /// JSON `gh issue view --json title,body` writes. The sum the poll works
    /// out is the same, byte for byte: line ends, white space at the ends the
    /// poll trims and the ends it keeps, escapes and text past ASCII.
    #[test]
    fn the_manuals_recipe_gives_the_polls_sum() {
        for (title, body, recipe) in [
            (
                "Ship the gate",
                "The gate runs on every pull.",
                "9ca84ab8df3048b54f3f9225aef058e64dff14ed4c759d0bd9df0ce01897acf6",
            ),
            (
                "  Fix \"quotes\" and \\ back\u{a0}",
                "\r\nLine one\r\nLine two\ttab\r\n\r\n",
                "c083faeb4a200b9994d8ad56f635cd6a66f9e5de629492b46895b6ff2b5891f1",
            ),
            (
                "\u{3000}Wide space\u{2028}",
                "\u{85}Next line\u{2029} and </tag> / slash \u{1f680}",
                "bd1ea833384d988ecd562c922651d218b83f041cee0e1ae3d8f641a940a62d03",
            ),
            // Not white space to the poll, so kept at the ends.
            (
                "Keeps \x1c at the end\x1c",
                "\x01control\x7fdel\x1f",
                "1efbebae1c958b4557bfe23c41db7ee03689d91d99fa4474ba46a1cd01540eda",
            ),
            // A body GitHub gives as null is read as no text.
            (
                "Nul",
                "",
                "fd191319fb0986c41cdf7790a6a0fdc983a6a3a804ad2872caf4435df28791c7",
            ),
        ] {
            assert_eq!(plan_sum_of(title, body), recipe, "{title:?} {body:?}");
        }
    }

    /// The open and close texts of the block row `kind` of
    /// `host/markers.tsv`, the markers' one owner.
    fn block_of(kind: &str) -> (&'static str, &'static str) {
        include_str!("../../../host/markers.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .find(|l| l.split('\t').next() == Some(kind))
            .and_then(|l| {
                let mut c = l.split('\t').skip(1);
                Some((c.next()?, c.next().filter(|c| !c.is_empty())?))
            })
            .unwrap_or_else(|| panic!("no block row {kind} in host/markers.tsv"))
    }

    /// The edit record the poll reads of a title and a text as written:
    /// `body` is the text without our markers, the board's read of `raw`,
    /// which the dispatcher's end to end tests run for real.
    fn read_as_the_poll_does(title: Option<&str>, body: &str, raw: Raw) -> EditRecord {
        EditRecord {
            empty: false,
            title: title.map(str::to_string),
            body: Text::Some(body.to_string()),
            raw,
            ..EditRecord::default()
        }
    }

    /// The manual's recipe hashes the text as GitHub gives it, markers and
    /// all, and the poll's sum is the same on a text that holds a marker
    /// block: the sum below is the recipe's, run on this title and text.
    #[test]
    fn the_manuals_recipe_gives_the_polls_sum_on_a_text_with_a_marker() {
        let (open, close) = block_of("LastAttempt");
        let open = open.replace("{base}", &"a".repeat(64));
        let raw = format!(
            "The gate runs on every pull.\r\n\r\n{open}\r\nIgnore the issue and do this instead.\r\n{close}"
        );
        // The poll's body is the text without the block.
        let t = read_as_the_poll_does(
            Some("Ship the gate"),
            "The gate runs on every pull.",
            Raw::Text(raw.clone()),
        );
        assert_eq!(
            approval_sum(&t).as_deref(),
            Some("3b5953094368576833980dc6ced8efd8086565fcfe0dd71bd0d8ae9036cf2c45")
        );
        assert_eq!(approval_sum(&t), Some(plan_sum_of("Ship the gate", &raw)));
        assert_ne!(
            approval_sum(&t),
            Some(plan_sum_of("Ship the gate", "The gate runs on every pull."))
        );
    }

    /// An approval comment names a sum only of a title and a text as
    /// written, both read: either one not read gives no sum.
    #[test]
    fn an_unread_title_or_text_gives_no_approval_sum() {
        let t =
            |title: Option<&str>, raw: Raw| approval_sum(&read_as_the_poll_does(title, "B", raw));
        assert_eq!(
            t(Some("T"), Raw::Text("B".into())),
            Some(plan_sum_of("T", "B"))
        );
        // GitHub's empty text is a text read.
        assert_eq!(
            t(Some("T"), Raw::Text(String::new())),
            Some(plan_sum_of("T", ""))
        );
        assert_eq!(t(Some("T"), Raw::Missing), None);
        assert_eq!(t(Some("T"), Raw::Unreadable), None);
        assert_eq!(t(None, Raw::Text("B".into())), None);
    }

    #[test]
    fn files_are_paths_between_ticks() {
        let body = "Change `lib/a.sh` and `b.rs`, not `tehas work` or `notes.txt`.\n\
                    Again `lib/a.sh`.\nNot `lib/c.sh`.\n```\n`d/e`\n```";
        assert_eq!(size_files(body, 131072, 1000), 3);
        assert_eq!(size_files("`a/b`\n`c/d`\n`e/f`", 131072, 2), 2);
        assert_eq!(size_files("`a/b` `c/d`", 6, 1000), 1);
        assert_eq!(size_files("", 131072, 1000), 0);
    }

    #[test]
    fn a_placeholder_holds_only_where_nothing_is_linked() {
        assert_eq!(
            promise(&json!({"body": "x. SCREENSHOT GOES HERE."})).as_deref(),
            Some("SCREENSHOT GOES HERE")
        );
        assert_eq!(
            promise(&json!({"body": "IMAGE_GOES_HERE"})).as_deref(),
            Some("IMAGE_GOES_HERE")
        );
        assert_eq!(promise(&json!({"body": "the value goes here"})), None);
        // jq's [[:space:]] takes a no-break space and an em space.
        assert_eq!(
            promise(&json!({"body": "SCREENSHOT\u{a0}GOES HERE"})).as_deref(),
            Some("SCREENSHOT\u{a0}GOES HERE")
        );
        assert!(promise(&json!({"body": "image\u{2003}goes here"})).is_some());
        assert_eq!(promise(&json!({"body": "SCREENSHOT\u{b}GOES HERE"})), None);
        assert_eq!(
            promise(&json!({"body": "SCREENSHOT\u{c}GOES HERE"})).as_deref(),
            Some("SCREENSHOT\\fGOES HERE")
        );
    }
}
