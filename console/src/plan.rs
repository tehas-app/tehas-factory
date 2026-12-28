//! What a planning turn says: the runner's answer shaped as the dispatcher
//! posts it, and a drafted plan the operator chose to make the issue's own
//! text. `tehas plan` is src/plan/start.rs, the host's side of a turn
//! src/plan/turn.rs.
//!
//!   console plan update <session> <keep>
//!       the issue's {title, body} on standard input, as gh issue view gives
//!       them, and the draft in <keep>/draft.json.
//!   console plan descriptor <brief> <issue>
//!       the one line the first turn plans, read from <brief>
//!       (what plan_brief writes: `# <title>`, a blank line, then the body)
//!       and the issue's number, for a planner that takes `plan --type`.
//!       See descriptor for how the line is made.
//!
//!   console plan table
//!       this command's rows of the table of runs (test/sandbox_test.sh).
//!
//! update prints the --out document of a turn, descriptor its one line.
//! Exit 0 printed, 1 nothing to print (why on standard error), 2 a usage
//! error.
//!
//! `outcome` shapes the runner's answer. A drafted plan (exit 12) is kept in
//! <keep>/draft.json for update. Only a refine session offers to file it as a
//! new issue. A plan session's draft with no open points is marked `clear`:
//! the dispatcher decides whether it needs the tick its question asks for.

use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;
use tehas_core::plan::{
    checked, clip_plan, holds_whole, later_parts, made, refusal_document, text_of, text_over,
    APPLY_READY, CLIP, FILE_AND_CLOSE, SPEC_INFO,
};
use tehas_core::question;

mod file;
mod form;
mod start;
mod turn;

pub use start::start;
use start::table;
pub use start::words as turn_words;
pub(crate) use start::Branch;

/// pi-rukas keeps a plan's title to 72 characters in all, its prefix included,
/// and its longest prefix, `research: `, is 10 of them.
const TITLE_BUDGET: usize = 62;
/// Below this many words pi-rukas asks questions instead of planning, unless
/// the descriptor carries a code name, which tehas cannot know it has.
const MIN_WORDS: usize = 6;
/// The longest suffix tehas adds: ` (issue #n)` with a five-digit number.
const MAX_SUFFIX: usize = 13;
/// What a turn is asked to plan when the brief holds no title at all.
const NO_TITLE: &str = "the work in .tehas/brief.md";
const DRAFTED: &str = "Reply `1` (Update this issue) to make the plan, proposals included, this issue's text, or reply in your own words to change it.";
const DRAFTED_REFINE: &str = "Reply `1` (Update this issue) to make the plan, proposals included, this issue's text, `2` (File as a new issue) to file it as its own issue, or reply in your own words to change it.";
/// What a drafted plan in a refine session is asked when it says nothing of
/// later parts: one more answer says the plan holds the whole of the issue.
/// It is `4` because the question lists it after the end of the session,
/// which is `3`: the number a person knows as the end must stay the end.
const DRAFTED_REFINE_CLOSE: &str = "Reply `1` (Update this issue) to make the plan, proposals included, this issue's text, `2` (File as a new issue) to file it as its own issue, `4` (File as a new issue and close this one) to file it and close this issue, or reply in your own words to change it.";
/// What a drafted plan the check refuses is asked, around the rule it failed.
const TAKE_ALL_THE_SAME: &str = "You can take the plan all the same, or reply to change it first.";
const WITHHELD: &str = "Tehas does not offer this plan as the text of an issue";
const WITHHELD_NEXT: &str =
    "Reply to change the plan, and the next turn drafts it again, or end the session.";
const DUPLICATE: &str ="pi-rukas thinks this plan duplicates open work. Reply to say why it does not, or end the session.";

pub fn main(given: &[String]) -> u8 {
    let mut input = String::new();
    let done = match given {
        [verb, session, keep] if verb == "update" => {
            let _ = std::io::stdin().read_to_string(&mut input);
            update(session, Path::new(keep), &input)
        }
        [verb] if verb == "table" => Ok(table()),
        [verb, brief, issue] if verb == "descriptor" => {
            if issue.is_empty() || !issue.bytes().all(|b| b.is_ascii_digit()) {
                return usage();
            }
            match std::fs::read_to_string(brief) {
                Ok(text) => Ok(descriptor(&text, issue, true).0),
                Err(_) => return usage(),
            }
        }
        _ => return usage(),
    };
    match done {
        Ok(said) => {
            tehas_core::outln!("{said}");
            0
        }
        Err(why) => {
            eprintln!("console plan: {why}");
            1
        }
    }
}

fn usage() -> u8 {
    eprintln!("console plan: usage: update <session> <keep> | descriptor <brief> <issue> | table");
    2
}

/// Whether the address is one a filed plan can be named by. The link comes
/// from the site that took the filing, and only that site knows its own
/// address space: the console asks nothing of the host's name or shape, only
/// that the record carries an https address whole, with no whitespace or
/// control character in it.
fn filed_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    !rest.is_empty() && !rest.bytes().any(|b| b.is_ascii_whitespace() || b < 0x20)
}

/// The --out document, its keys in the order a turn always wrote them.
fn document(session: &str, text: &str, question: &Value, filed: &[String], more: &str) -> String {
    let mut out = format!(
        "{{\"session\":{},\"text\":{},\"question\":{}",
        json!(session),
        json!(text),
        question
    );
    if !filed.is_empty() {
        out += &format!(",\"filed\":{}", json!(filed));
    }
    out + more + "}"
}

/// A drafted plan needs no tick only when the planner lists no open points in
/// so many words and the plan is no longer than an issue holds. No list is not
/// an empty list, and an entry that is no question is still left open. What the
/// issue leaves of that length is the dispatcher's to see (`Made::whole`).
///
/// The caller joins this with [`tehas_core::plan::checked`] in this order: the
/// two answer different questions (whether the issue can hold the plan whole,
/// and whether the draft's own text says anything of the issue), and a draft
/// too long for the issue or left open by the planner is asked about whatever
/// its text reads. `checked` is the one function the dispatcher asks later on
/// the kept draft, so the two cannot answer differently for one draft.
fn clear(d: &Value, spec: &str) -> bool {
    d.get("questions")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
        && !spec.trim().is_empty()
        && holds_whole(&clip_plan(spec), spec)
}

/// The document of a turn's end. With `close` the plan was filed on the
/// answer that says the original has nothing left: the key travels with the
/// filed list, so a later poll closing the original reads it from the kept
/// outcome, not from an answer it no longer holds.
pub fn outcome(
    rc: i64,
    session: &str,
    keep: &Path,
    doc: &str,
    refine: bool,
    close: bool,
) -> Result<String, String> {
    let d: Value = serde_json::from_str(doc)
        .map_err(|_| "the runner's answer could not be read".to_string())?;
    if !d.is_object() {
        return Err("the runner's answer could not be read".into());
    }
    let qs: Vec<&Value> = d
        .get("questions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|q| q.is_object())
        .collect();
    let asked: Vec<String> = qs
        .iter()
        .map(|q| {
            let resolution = text_of(q.get("resolution"));
            let mut s = text_of(q.get("question"));
            if !resolution.is_empty() {
                s += &format!("\n   Proposed: {resolution}");
            }
            s
        })
        .collect();
    let numbered = asked
        .iter()
        .enumerate()
        .map(|(i, a)| format!("{}. {a}", i + 1))
        .collect::<Vec<_>>()
        .join("\n\n");
    let said = text_of(d.get("text"));
    let ask = |q: String| json!({"question": q, "options": []});
    let mut filed = Vec::new();
    let mut more = "";
    let (text, question) = match rc {
        0 => {
            let url = d.get("url").filter(|u| !u.is_null()).or(d.get("issueUrl"));
            if let Some(u) = url.and_then(Value::as_str).filter(|u| filed_ok(u)) {
                filed.push(u.to_string());
            }
            if close && !filed.is_empty() {
                more = ",\"close\":true";
            }
            let title = text_of(d.get("title"));
            let named = if title.is_empty() {
                String::new()
            } else {
                format!(": {title}")
            };
            (format!("Filed {}{named}.", text_of(url)), Value::Null)
        }
        12 => {
            let title = match d.get("title") {
                None | Some(Value::Null) | Some(Value::Bool(false)) => "The plan".to_string(),
                t => text_of(t),
            };
            let (block, spec) = runner_block(&text_of(d.get("spec")));
            let spec = form::without(&title, &spec);
            let mut draft = json!({"title": text_of(d.get("title")), "spec": spec});
            if let Some(block) = block {
                draft["block"] = json!(block);
            }
            std::fs::write(keep.join("draft.json"), format!("{draft}\n"))
                .map_err(|_| "the drafted plan could not be kept".to_string())?;
            let open = if qs.is_empty() {
                String::new()
            } else {
                format!("Open points, with the planner's proposals:\n\n{numbered}\n\n")
            };
            // A draft the check refuses is never offered: the tick would be
            // refused anyway, and filing it would put the same text on a new
            // issue. The person reads why and replies, or ends the session.
            if let Err(refused) = checked(&draft) {
                return Ok(document(
                    session,
                    &format!("{said}\n\n### {title}\n\n{}", clip_plan(&spec)),
                    &json!({"question": format!("{open}{WITHHELD}: {}. {WITHHELD_NEXT}", refused.line), "options": []}),
                    &[],
                    "",
                ));
            }
            // The block the issue would hold: the runner's, or else the one of
            // the request.
            let brief = std::fs::read(keep.join("brief.md")).unwrap_or_default();
            let was = json!({"body": String::from_utf8_lossy(&brief)});
            let warning = tehas_core::lean_says::warning(&text_over(&draft, &was).1);
            let mut options = vec![
                json!({"label": tehas_core::plan::UPDATE, "description": "make the plan above the text of this issue"}),
            ];
            let tick = if refine {
                let (words, tick) = filing_answers(&spec);
                options.extend(words.iter().map(|(l, d)| json!({"label": l, "description": d})));
                tick
            } else {
                // `clear` tells the dispatcher to write the draft onto the
                // issue without another tick, so it is said only of a draft
                // the checks of #1210 let through: one that says nothing of
                // the issue is asked about, like any other draft.
                if clear(&d, &spec) {
                    more = ",\"clear\":true";
                }
                DRAFTED
            };
            let text = format!("{said}\n\n### {title}\n\n{}", clip_plan(&spec));
            // `shown`: the plan as this question displays it, which a tick to
            // file files byte for byte (plan/file.rs). None is kept for a plan
            // the comment does not show whole: nothing is filed for it.
            if let Some((title, body)) = displayed(&text, &title, &spec) {
                draft["shown"] = json!({"title": title, "body": body});
            }
            std::fs::write(keep.join("draft.json"), format!("{draft}\n"))
                .map_err(|_| "the drafted plan could not be kept".to_string())?;
            (text, json!({"question": warned(warning, open + tick), "options": options}))
        }
        11 if qs.len() == 1 => (said, ask(asked[0].clone())),
        11 if qs.len() > 1 => (
            said,
            ask(format!(
                "The planner asked {} questions. Answer each by its number in a reply.\n\n{numbered}",
                qs.len()
            )),
        ),
        10 => (said, ask(DUPLICATE.into())),
        _ => (said, Value::Null),
    };
    if text.is_empty() && question.is_null() && filed.is_empty() {
        return Err("the turn said and asked nothing".into());
    }
    Ok(document(session, &text, &question, &filed, more))
}

/// The question with what lean cannot deliver of the block before it. The
/// planner's open points and the answers come first: where the comment would
/// cut them for the warning, one sentence stands in for it, or nothing.
fn warned(warning: Option<String>, asked: String) -> String {
    let Some(warning) = warning else {
        return asked;
    };
    [warning.as_str(), tehas_core::lean_says::SHORT]
        .iter()
        .map(|w| format!("{w}\n\n{TAKE_ALL_THE_SAME}\n\n{asked}"))
        .find(|q| question::question_fits(q))
        .unwrap_or(asked)
}

/// The filing answers of a refine draft's offer, put after the update: the
/// plain filing always, and the one that closes when the plan says nothing
/// of later parts. A plan that says nothing of later parts cannot answer
/// whether the original has anything left: the person says it with this
/// answer, which closes the original with the filing. The question lists it
/// after the end of the session (q_render), so the end keeps its number.
/// Each answer's label and description, and the words of the question that
/// match them. No function's signature of this file names `Value`: the
/// untyped-signatures ceiling of R4.
fn filing_answers(spec: &str) -> (&'static [(&'static str, &'static str)], &'static str) {
    if later_parts(spec).is_none() {
        (
            &[
                (
                    "File as a new issue",
                    "file the plan above as one new issue",
                ),
                (
                    FILE_AND_CLOSE,
                    "file the plan above as one new issue and close this issue",
                ),
            ],
            DRAFTED_REFINE_CLOSE,
        )
    } else {
        (
            &[(
                "File as a new issue",
                "file the plan above as one new issue",
            )],
            DRAFTED_REFINE,
        )
    }
}

/// The offer of a drafted plan whose filing was lost and whose look found
/// nothing (plan/file.rs, `settle`): the same answers as the first offer,
/// the plain filing and the one that closes when the plan still answers for
/// itself, so the person can answer again. The numbers and the end are the
/// dispatcher's to render, as ever.
pub fn reoffer(session: &str, keep: &Path) -> Result<String, String> {
    let draft: Value = serde_json::from_str(
        &std::fs::read_to_string(keep.join("draft.json"))
            .map_err(|_| "the drafted plan is not kept".to_string())?,
    )
    .map_err(|_| "the drafted plan could not be read".to_string())?;
    let (Some(title), Some(body)) = (
        draft.pointer("/shown/title").and_then(Value::as_str),
        draft.pointer("/shown/body").and_then(Value::as_str),
    ) else {
        return Err("the plan is not kept as its question showed it".to_string());
    };
    let spec = draft.get("spec").and_then(Value::as_str).unwrap_or(body);
    let mut options = vec![
        json!({"label": tehas_core::plan::UPDATE, "description": "make the plan above the text of this issue"}),
    ];
    let (words, tick) = filing_answers(spec);
    options.extend(
        words
            .iter()
            .map(|(l, d)| json!({"label": l, "description": d})),
    );
    let text = format!(
        "The earlier answer to file the plan did not reach the site, and the look found no issue filed under its title: the plan stands unfiled. Answer again to file it.\n\n### {title}\n\n{body}"
    );
    Ok(document(
        session,
        &text,
        &json!({"question": tick, "options": options}),
        &[],
        "",
    ))
}

/// The title and plan a drafted plan's question displays, as its comment
/// shows `text` (`question::turn_text`): what a tick to file files. None when
/// the comment does not show the plan whole, cut by `clip` or by the
/// comment's own bound.
fn displayed(text: &str, title: &str, spec: &str) -> Option<(String, String)> {
    if spec.chars().nth(CLIP).is_some() {
        return None;
    }
    let (title, body) = (question::turn_text(title), question::turn_text(spec));
    let shown = question::turn_text(text);
    let whole = !title.contains('\n') && shown.ends_with(&format!("### {title}\n\n{body}"));
    (whole && !body.trim().is_empty()).then_some((title, body))
}

/// The first line of the brief, which is its `# ` heading, without the marker.
fn heading(brief: &str) -> Option<&str> {
    let line = brief.lines().next()?.trim_start_matches('\u{feff}');
    let rest = line.strip_prefix('#')?;
    Some(if rest.starts_with([' ', '\t']) {
        rest.trim_start_matches([' ', '\t'])
    } else {
        rest
    })
}

/// The text of the first line when it names the issue outright, as a drafted
/// plan does: `Title: <text>`. A `Title:` later in the body is the plan's own
/// text and names nothing.
fn named(brief: &str) -> Option<&str> {
    let line = brief.lines().next()?.trim_start_matches('\u{feff}').trim();
    let rest = line.strip_prefix("Title:")?;
    Some(if rest.starts_with([' ', '\t']) {
        rest.trim_start_matches([' ', '\t'])
    } else {
        rest
    })
}

/// Words as a shell counts them: runs of characters between spaces.
fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

/// The leading types of a title that tehas takes off: each with the type
/// pi-rukas plans it as (`plan --type`), when there is one, and whether
/// pi-rukas's own trigger words (`classifyPlanType`) find that type in the
/// word itself. pi-rukas puts its own type before the title it drafts.
const TYPES: [(&str, Option<&str>, bool); 13] = [
    ("feat", Some("feature"), false),
    ("fix", Some("bug"), false),
    ("bug", Some("bug"), false),
    ("chore", Some("chore"), true),
    ("refactor", Some("chore"), true),
    ("research", Some("spike"), true),
    ("epic", Some("epic"), true),
    ("docs", None, false),
    ("test", None, false),
    ("perf", None, false),
    ("build", None, false),
    ("ci", None, false),
    ("style", None, false),
];

/// `title` without a leading conventional-commit type (`feat: `,
/// `fix(dispatch): `, `feat!: `), which pi-rukas adds to its draft again, and
/// the type pi-rukas is to plan it as. A planner that takes no `--type`
/// (`typed` false) works the type out from the descriptor's words, so a type
/// it finds that way (`chore`, `research`) stays in the title.
fn untyped(title: &str, typed: bool) -> (&str, Option<&'static str>) {
    let Some((head, rest)) = title.split_once(':') else {
        return (title, None);
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let kind = match head.split_once('(') {
        Some((kind, scope)) => match scope.strip_suffix(')') {
            Some(scope) if !scope.contains(['(', ')']) => kind,
            _ => return (title, None),
        },
        None => head,
    };
    let rest = rest.trim_start();
    match TYPES.iter().find(|(t, _, _)| t.eq_ignore_ascii_case(kind)) {
        Some(_) if rest.is_empty() => (title, None),
        Some((_, Some(plan), _)) if typed => (rest, Some(*plan)),
        Some((_, _, true)) => (title, None),
        Some(_) => (rest, None),
        None => (title, None),
    }
}

/// What the first turn of `tehas plan` plans, on one line: the issue's title,
/// or the drafted plan's own `Title:` line when the brief opens with one, so a
/// half of a split is named for its own work and not its parent's, without a
/// leading type, which the drafted title gets from pi-rukas. The issue's
/// number goes on only when the name is too short for pi-rukas to plan from
/// (MIN_WORDS) and still fits what pi-rukas keeps of a title (TITLE_BUDGET).
/// With it, the type the title's own type maps to, for `plan --type`, when
/// the planner takes one (`typed`); see `untyped`.
pub fn descriptor(brief: &str, issue: &str, typed: bool) -> (String, Option<&'static str>) {
    let named = named(brief).unwrap_or("").trim();
    let heading = heading(brief).unwrap_or("").trim();
    let (said, kind) = if !named.is_empty() {
        untyped(named, typed)
    } else if !heading.is_empty() {
        untyped(heading, typed)
    } else {
        (NO_TITLE, None)
    };
    let suffix = format!(" (issue #{issue})");
    // Sized off the longest suffix and not this one: a short number here must
    // not let a long one through when the same brief names a later issue.
    let room = said.chars().count() + MAX_SUFFIX <= TITLE_BUDGET;
    if words(said) < MIN_WORDS && room {
        (format!("{said}{suffix}"), kind)
    } else {
        (said.to_string(), kind)
    }
}

/// A drafted plan the person chose to make the issue's text. One whose title
/// or text says nothing of the issue is refused in the same document: the text
/// names the rule, the question asks for the change, and there is no `update`
/// key, so the dispatcher writes nothing and the session stays open.
pub fn update(session: &str, keep: &Path, was: &str) -> Result<String, String> {
    let was: Value = serde_json::from_str(was)
        .map_err(|_| "the text of the issue could not be read".to_string())?;
    let draft: Value = read_draft(keep).ok_or("no drafted plan is kept")?;
    let plan = match made(&draft, &was, APPLY_READY) {
        Ok(plan) => plan,
        // Refused: the text of the issue stays as it is, and the person is
        // asked for the change. The document of a refusal holds no `update`,
        // so nothing is written.
        Err(refused) => {
            let why = refused.line();
            return Ok(refused_document_of(session, &why).to_string());
        }
    };
    let more = format!(
        ",\"update\":{}",
        json!({"title": plan.title, "body": plan.body})
    );
    Ok(document(session, &plan.text, &Value::Null, &[], &more))
}

/// The document of a turn whose drafted plan is refused by the check of #1210.
/// The console has no comment of its own, so the line of the rule is both what
/// the person reads and what the question asks them to answer; the document
/// holds no `update`, so the dispatcher writes nothing and the session stays
/// open for the reply that changes the plan. It is
/// [`tehas_core::plan::refusal_document`] with the line asked twice over, once
/// as the text and once as the question, so the three keys of every outcome
/// are still made by one function.
fn refused_document_of(session: &str, why: &str) -> Value {
    refusal_document(why, why, Some(&json!(session)))
}

/// The heading pi-rukas places its assembled `pi-spec v1` block under, at
/// the top of the body it shows at exit 12 (`plan-pi-spec.ts`).
const SPEC_HEADING: &str = "## Spec (pi-spec v1)";

/// The `pi-spec v1` block pi-rukas assembled into a drafted plan, and the
/// spec to keep. The block is the runner's only when it opens the body: its
/// heading is the first line, or the second after the provenance line, and
/// the fence right under it reads as a block. Every other `pi-spec v1` fence
/// is the draft's prose and is renamed `pi-spec-example v1`, as pi-rukas
/// renames one, so the issue holds one block. A spec with no such section
/// comes from a runner that places none and is kept as it came.
fn runner_block(spec: &str) -> (Option<String>, String) {
    let as_is = (None, spec.to_string());
    let lines: Vec<&str> = spec.split('\n').collect();
    let filled = |from: usize| (from..lines.len()).find(|&i| !lines[i].trim().is_empty());
    let Some(first) = filled(0) else {
        return as_is;
    };
    let heading = if lines[first].trim() == SPEC_HEADING {
        first
    } else {
        match filled(first + 1) {
            Some(i) if lines[i].trim() == SPEC_HEADING => i,
            _ => return as_is,
        }
    };
    let Some(open) = filled(heading + 1) else {
        return as_is;
    };
    let Some(run) = opens_spec(lines[open]) else {
        return as_is;
    };
    let Some(close) = (open + 1..lines.len()).find(|&i| closes(lines[i], run)) else {
        return as_is;
    };
    let Some(block) = tehas_core::plan::spec_block(&lines[open..=close].join("\n")) else {
        return as_is;
    };
    let kept = lines
        .iter()
        .enumerate()
        .map(|(i, line)| match opens_spec(line) {
            Some(_) if i != open => line.replacen(SPEC_INFO, "pi-spec-example v1", 1),
            _ => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    (Some(block), kept)
}

/// A line's text after at most three spaces of indent.
fn unindented(line: &str) -> &str {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    &line[spaces.min(3)..]
}

/// The length of the backtick run of a line that opens a `pi-spec v1` fence.
fn opens_spec(line: &str) -> Option<usize> {
    let t = unindented(line);
    let run = t.bytes().take_while(|b| *b == b'`').count();
    (run >= 3 && t[run..].trim() == SPEC_INFO).then_some(run)
}

/// Whether a line closes a backtick fence opened with a run of `run`.
fn closes(line: &str, run: usize) -> bool {
    let t = unindented(line).trim_end();
    t.len() >= run && t.bytes().all(|b| b == b'`')
}

/// The draft a turn kept beside its session, or nothing when it is gone or no
/// document.
fn read_draft(keep: &Path) -> Option<Value> {
    std::fs::read_to_string(keep.join("draft.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::plan::REFUSED;

    fn keep() -> tehas_core::testdir::TestDir {
        tehas_core::testdir::TestDir::new("plan")
    }

    fn parsed(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    const DRAFT: &str = r#"{"text":"Drafted.","title":"Fast","spec":"Do it.","questions":[{"question":"Both?","resolution":"Yes"}]}"#;

    #[test]
    fn a_draft_offers_to_update_the_issue_and_is_kept() {
        let k = keep();
        let out = outcome(12, "abc", &k, DRAFT, false, false).unwrap();
        let v = parsed(&out);
        assert_eq!(v["text"], "Drafted.\n\n### Fast\n\nDo it.");
        assert_eq!(
            v["question"]["question"],
            format!("Open points, with the planner's proposals:\n\n1. Both?\n   Proposed: Yes\n\n{DRAFTED}")
        );
        assert_eq!(
            v["question"]["options"],
            json!([{"label": "Update this issue", "description": "make the plan above the text of this issue"}])
        );
        assert_eq!(
            std::fs::read_to_string(k.join("draft.json")).unwrap(),
            "{\"shown\":{\"body\":\"Do it.\",\"title\":\"Fast\"},\"spec\":\"Do it.\",\"title\":\"Fast\"}\n"
        );
        assert!(out.starts_with("{\"session\":\"abc\",\"text\":"));
    }

    const CLEAR: &str = r#"{"text":"Drafted.","title":"Fast","spec":"Do it.","questions":[]}"#;

    #[test]
    fn a_draft_with_no_open_points_is_clear_and_still_carries_its_question() {
        let k = keep();
        let v = parsed(&outcome(12, "abc", &k, CLEAR, false, false).unwrap());
        assert_eq!(v["clear"], true);
        // What the dispatcher posts when the start is not allowed: today's.
        assert_eq!(v["question"]["question"], DRAFTED);
        assert_eq!(
            std::fs::read_to_string(k.join("draft.json")).unwrap(),
            "{\"shown\":{\"body\":\"Do it.\",\"title\":\"Fast\"},\"spec\":\"Do it.\",\"title\":\"Fast\"}\n"
        );
    }

    #[test]
    fn only_a_plan_session_that_says_it_has_no_open_points_is_clear() {
        let k = keep();
        let not = |doc: &str, refine: bool| {
            assert!(
                parsed(&outcome(12, "abc", &k, doc, refine, false).unwrap())
                    .get("clear")
                    .is_none(),
                "{doc}"
            )
        };
        not(DRAFT, false);
        not(CLEAR, true);
        // No list is not an empty list, and an entry that is no question is
        // still something the planner left open.
        not(r#"{"title":"Fast","spec":"Do it."}"#, false);
        not(
            r#"{"title":"Fast","spec":"Do it.","questions":null}"#,
            false,
        );
        not(r#"{"title":"Fast","spec":"Do it.","questions":[7]}"#, false);
        // Nothing to write, and a plan the issue could not hold whole.
        not(
            r#"{"text":"t","title":"Fast","spec":" \n","questions":[]}"#,
            false,
        );
        let big = json!({"title": "Big", "spec": "x".repeat(40_001), "questions": []});
        not(&big.to_string(), false);
        // One that is short enough once its secret is masked is held whole.
        let spec = format!("{} ghp_abcdefghijklmnop1234", "x".repeat(39_980));
        let masked = json!({"title": "Big", "spec": spec, "questions": []});
        let doc = outcome(12, "abc", &k, &masked.to_string(), false, false).unwrap();
        assert_eq!(parsed(&doc)["clear"], true);
    }

    #[test]
    fn only_a_drafted_plan_is_clear() {
        let k = keep();
        for rc in [0, 10, 11] {
            let v = parsed(&outcome(rc, "abc", &k, CLEAR, false, false).unwrap());
            assert!(v.get("clear").is_none(), "{rc}");
        }
    }

    /// A draft the text check refuses is never marked `clear` and never
    /// offered: the question says the rule, shows the open points and has no
    /// box but the end of the session, in a plan or a refine session alike.
    #[test]
    fn a_draft_the_check_refuses_is_never_clear_nor_offered() {
        let k = keep();
        let good = "## Outcome\n\nThe p95 is under 100 ms.";
        // A title of one word written twice, long enough to be no summary of
        // anything: the rule is what the person reads, so its name stays in
        // the assertion below even though the core test pins it exactly.
        let long = "work ".repeat(9) + "work"; // 39 characters, all one word
        for (title, spec) in [
            ("EPIC: EPIC", good),
            (&long, good),
            (
                "feat: faster search",
                "Descriptor: what the issue is\n\n## Prior context inventory\n\n- the file",
            ),
            ("feat: faster search", "[context param]\n\n[context param]"),
            (
                "feat: faster search",
                "## Deliverables\n\n1. Search is faster.\n\n- # Faster search [context param]",
            ),
            (
                "feat: faster search",
                "## Deliverables\n\n1. Search is faster.\n\n## Acceptance criteria\n\n- derive the testable outcomes from the investigation findings before /work",
            ),
        ] {
            let doc = json!({"text": "Drafted.", "title": title, "spec": spec,
                "questions": [{"question": "Which index?", "resolution": "The code index."}]})
            .to_string();
            for refine in [false, true] {
                let v = parsed(&outcome(12, "abc", &k, &doc, refine, false).unwrap());
                assert!(v.get("clear").is_none(), "{doc}: {v}");
                assert_eq!(v["question"]["options"], json!([]), "{doc}: {v}");
                let asked = v["question"]["question"].as_str().unwrap();
                assert!(asked.starts_with("Open points, with the planner's proposals:\n\n1. Which index?\n   Proposed: The code index.\n\n"), "{asked}");
                assert!(asked.contains(&format!("{WITHHELD}: the ")), "{asked}");
                assert!(asked.ends_with(WITHHELD_NEXT), "{asked}");
                // The plan is still shown, so the person sees what was refused.
                assert!(v["text"].as_str().unwrap().contains(spec), "{v}");
                // And kept, so a hand-written tick is refused by update too.
                assert!(k.join("draft.json").is_file());
            }
        }
        let doc = json!({"text": "Drafted.", "title": "feat: faster search",
            "spec": "## Deliverables\n\n1. Search is faster.\n\n- # Faster search [context param]"})
        .to_string();
        let asked = parsed(&outcome(12, "abc", &k, &doc, false, false).unwrap())["question"]
            ["question"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            asked,
            format!("{WITHHELD}: the body echoes the planner's context: it holds lines that end in `[context param]`. {WITHHELD_NEXT}")
        );
        // The same document with a title and a text that hold says `clear`.
        let v = parsed(&outcome(12, "abc", &k, CLEAR, false, false).unwrap());
        assert_eq!(v["clear"], true);
    }

    /// A draft whose Later parts section names work decides for itself: two
    /// answers, as before.
    #[test]
    fn a_refine_draft_also_offers_to_file_a_new_issue() {
        let k = keep();
        let doc = json!({"text": "Drafted.", "title": "Fast",
                         "spec": "Do it.\n\n## Later parts\n\n- the rest",
                         "questions": [{"question": "Both?", "resolution": "Yes"}]})
        .to_string();
        let v = parsed(&outcome(12, "abc", &k, &doc, true, false).unwrap());
        assert!(v["question"]["question"]
            .as_str()
            .unwrap()
            .ends_with(DRAFTED_REFINE));
        let labels: Vec<&str> = v["question"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["Update this issue", "File as a new issue"]);
    }

    /// A refine draft that says nothing of later parts, as the real drafts
    /// of `core/tests/drafts` are: the question carries a third answer that
    /// files the plan and closes the original. The same plan with a Later
    /// parts section is asked as before: the section decides, not the person.
    #[test]
    fn a_refine_draft_without_a_later_parts_section_offers_to_close_too() {
        let k = keep();
        let (title, spec) = include_str!("../core/tests/drafts/e2e-fixture-24-1.drafted.md")
            .split_once("\n\n")
            .unwrap();
        let said = |spec: &str| {
            let doc = json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []})
                .to_string();
            let v = parsed(&outcome(12, "abc", &k, &doc, true, false).unwrap());
            let labels: Vec<String> = v["question"]["options"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| o["label"].as_str().unwrap().to_string())
                .collect();
            (
                labels,
                v["question"]["question"].as_str().unwrap().to_string(),
            )
        };
        let (labels, asked) = said(spec);
        assert_eq!(
            labels,
            [
                "Update this issue",
                "File as a new issue",
                "File as a new issue and close this one"
            ]
        );
        assert!(asked.ends_with(DRAFTED_REFINE_CLOSE), "{asked}");
        // The new answer stands last, so the numbers of the two before it
        // do not move.
        assert_eq!(labels[0], tehas_core::plan::UPDATE);
        // With the section the person is asked nothing of it.
        let with = format!("{spec}\n\n## Later parts\n\n- Division of `u64`.\n");
        let (labels, asked) = said(&with);
        assert_eq!(labels, ["Update this issue", "File as a new issue"]);
        assert!(asked.ends_with(DRAFTED_REFINE), "{asked}");
        // A plan session never gets the third answer: it files nothing.
        let doc =
            json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []}).to_string();
        let v = parsed(&outcome(12, "abc", &k, &doc, false, false).unwrap());
        let labels: Vec<&str> = v["question"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["Update this issue"]);
    }

    /// The document of a filing answers the close with a key the dispatcher
    /// reads, and never without a filing.
    #[test]
    fn the_filing_document_says_close_only_when_an_issue_stands_filed() {
        let k = keep();
        let ran = r#"{"title":"Fast","url":"https://fake.test/acme/widget/b/8"}"#;
        let v = parsed(&outcome(0, "abc", &k, ran, false, true).unwrap());
        assert_eq!(v["close"], true);
        assert_eq!(v["filed"], json!(["https://fake.test/acme/widget/b/8"]));
        // No address was read as filed: nothing stands closed either.
        let v = parsed(&outcome(0, "abc", &k, r#"{"title":"Fast"}"#, false, true).unwrap());
        assert!(v.get("close").is_none(), "{v}");
        // An ordinary filing says nothing of the original.
        let v = parsed(&outcome(0, "abc", &k, ran, false, false).unwrap());
        assert!(v.get("close").is_none(), "{v}");
    }

    #[test]
    fn a_filed_issue_is_named_and_a_bad_address_is_not_filed() {
        let k = keep();
        // The link is the site's: the console asks nothing of its host's
        // name, so a site anywhere names its filing.
        let out = outcome(
            0,
            "abc",
            &k,
            r#"{"title":"Fast","url":"https://fake.test/acme/widget/b/8"}"#,
            false,
            false,
        )
        .unwrap();
        assert_eq!(
            out,
            r#"{"session":"abc","text":"Filed https://fake.test/acme/widget/b/8: Fast.","question":null,"filed":["https://fake.test/acme/widget/b/8"]}"#
        );
        for bad in [
            "https://a\nb/x",
            "https://a/b/x\n",
            "http://a.example/x",
            "https://",
            "not a url",
        ] {
            let doc = json!({"url": bad}).to_string();
            assert!(!outcome(0, "abc", &k, &doc, false, false)
                .unwrap()
                .contains("\"filed\""));
        }
    }

    #[test]
    fn questions_are_asked_one_as_it_is_and_more_numbered() {
        let k = keep();
        let one = parsed(
            &outcome(
                11,
                "s",
                &k,
                r#"{"text":"Q.","questions":[{"question":"Which?","resolution":"A"}]}"#,
                false,
                false,
            )
            .unwrap(),
        );
        assert_eq!(
            one["question"],
            json!({"question": "Which?\n   Proposed: A", "options": []})
        );
        let two = parsed(
            &outcome(
                11,
                "s",
                &k,
                r#"{"questions":[{"question":"A?"},{"question":"B?"}]}"#,
                false,
                false,
            )
            .unwrap(),
        );
        assert_eq!(two["question"]["question"], "The planner asked 2 questions. Answer each by its number in a reply.\n\n1. A?\n\n2. B?");
        let dup = parsed(&outcome(10, "s", &k, r#"{"text":"Like #3."}"#, false, false).unwrap());
        assert_eq!(dup["question"]["question"], DUPLICATE);
    }

    #[test]
    fn a_turn_that_says_nothing_or_cannot_be_read_prints_nothing() {
        let k = keep();
        assert_eq!(
            outcome(11, "s", &k, "{}", false, false),
            Err("the turn said and asked nothing".into())
        );
        assert_eq!(
            outcome(11, "s", &k, "not json", false, false),
            Err("the runner's answer could not be read".into())
        );
    }

    #[test]
    fn a_long_plan_is_cut_and_says_so() {
        let k = keep();
        let doc = json!({"title": "Big", "spec": "x".repeat(50_000)}).to_string();
        let v = parsed(&outcome(12, "s", &k, &doc, false, false).unwrap());
        let t = v["text"].as_str().unwrap();
        assert!(t.ends_with("(cut: the plan is longer than a comment holds)"));
        assert!(t.chars().count() < 41_000);
    }

    #[test]
    fn a_descriptor_is_the_title_itself_when_it_is_long_enough() {
        // 58 characters, 10 words: the title, with nothing added to it.
        let title = "Implement a Rust renderer for the review issue comment bod";
        assert_eq!(title.chars().count(), 58);
        assert_eq!(words(title), 10);
        assert_eq!(plans(&format!("# {title}\n\nBody.\n"), "883"), title);
    }

    #[test]
    fn a_short_descriptor_names_the_issue_and_a_title_later_says_nothing() {
        assert_eq!(
            plans("# Faster search\n\nMake it fast.\n", "7"),
            "Faster search (issue #7)"
        );
        // A Title: line that is not the first line is the plan's own text.
        assert_eq!(
            plans("# Faster search\n\nTitle: Something else\n", "7"),
            "Faster search (issue #7)"
        );
        // Five words still asks for the number, and the room is measured off
        // the longest suffix, so a small number here is not a licence for a
        // large one: 21 + 13 is 34, well inside the budget.
        assert_eq!(
            plans("# Make it fast now then\n", "12345"),
            "Make it fast now then (issue #12345)"
        );
    }

    /// The line a planner that takes `--type` is given.
    fn plans(brief: &str, issue: &str) -> String {
        descriptor(brief, issue, true).0
    }

    #[test]
    fn a_descriptor_leaves_out_the_type_the_draft_gets_again() {
        let long = "Give the sync captured_logs a bound of its own today";
        for typed in [
            "chore: ",
            "chore:",
            "Feat: ",
            "fix(dispatch): ",
            "feat!: ",
            "refactor(plan)!: ",
            "docs: ",
        ] {
            let brief = format!("# {typed}{long}\n\nBody.\n");
            assert_eq!(plans(&brief, "1253"), long, "{typed:?}");
            let named = format!("Title: {typed}{long}\n");
            assert_eq!(plans(&named, "1253"), long, "{typed:?}");
        }
        // Short once its type is off: the number goes on.
        assert_eq!(
            plans("# feat: Faster search\n", "7"),
            "Faster search (issue #7)"
        );
        // Not a type: a word that is none, a colon later on, a scope that is
        // no scope, or a type and nothing after it.
        for kept in [
            "Note: the renderer for the review issue comment body",
            "The renderer: for the review issue comment body now",
            "fix(a(b)): the renderer for the review issue comment",
            "fix (dispatch): the renderer for the review issue",
        ] {
            assert_eq!(
                descriptor(&format!("# {kept}\n"), "7", true),
                (kept.to_string(), None)
            );
        }
        assert_eq!(plans("# feat:\n", "7"), "feat: (issue #7)");
    }

    #[test]
    fn the_type_a_title_leaves_out_is_the_type_the_planner_is_given() {
        // pi-rukas reads the type from the descriptor's words when it is given
        // none (`classifyPlanType`), and a feature by default: the request's
        // own type goes with --type, as one of pi-rukas's PLAN_TYPES.
        let long = "Give the sync captured_logs a bound of its own today";
        for (typed, kind) in [
            ("feat: ", Some("feature")),
            ("feat!: ", Some("feature")),
            ("fix(dispatch): ", Some("bug")),
            ("Bug: ", Some("bug")),
            ("chore: ", Some("chore")),
            ("refactor(plan)!: ", Some("chore")),
            ("research: ", Some("spike")),
            ("EPIC: ", Some("epic")),
            // A type pi-rukas has none of: its words decide, as before.
            ("docs: ", None),
            ("perf: ", None),
        ] {
            let brief = format!("# {typed}{long}\n\nBody.\n");
            assert_eq!(
                descriptor(&brief, "1553", true),
                (long.to_string(), kind),
                "{typed:?}"
            );
            let named = format!("Title: {typed}{long}\n\n# fix: The parent\n");
            assert_eq!(
                descriptor(&named, "1553", true),
                (long.to_string(), kind),
                "{typed:?}"
            );
        }
        // No type in the title: none is given, and pi-rukas reads the words.
        assert_eq!(
            descriptor(&format!("# {long}\n"), "7", true),
            (long.to_string(), None)
        );
    }

    #[test]
    fn a_planner_with_no_type_flag_keeps_a_type_its_words_find() {
        // Without --type, pi-rukas finds chore, refactor, research and epic in
        // the descriptor's words, so those stay; feat and fix it never finds,
        // and they come off as before.
        let long = "Give the sync captured_logs a bound of its own today";
        for typed in ["chore: ", "refactor(plan)!: ", "research: ", "EPIC: "] {
            let title = format!("{typed}{long}");
            assert_eq!(
                descriptor(&format!("# {title}\n"), "7", false),
                (title.clone(), None),
                "{typed:?}"
            );
        }
        for typed in ["feat: ", "fix(dispatch): ", "docs: "] {
            assert_eq!(
                descriptor(&format!("# {typed}{long}\n"), "7", false),
                (long.to_string(), None),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn a_title_line_of_a_draft_names_the_issue_it_is_filed_for() {
        assert_eq!(
            plans(
                "Title: A Rust renderer of the review issue\n\n# The parent\n\nBody.\n",
                "883"
            ),
            "A Rust renderer of the review issue"
        );
        // Named, yet short: the number still goes with it.
        assert_eq!(
            plans("Title: Faster search\n", "7"),
            "Faster search (issue #7)"
        );
    }

    #[test]
    fn a_descriptor_with_no_title_at_all_says_where_the_work_is() {
        // The fallback has 4 words, so the number goes with it: 27 + the
        // longest suffix, 13, is 40, inside the budget of 62.
        assert_eq!(NO_TITLE.chars().count() + MAX_SUFFIX, 40);
        assert_eq!(words(NO_TITLE), 4);
        let named = "the work in .tehas/brief.md (issue #7)";
        assert_eq!(plans("\nMake it fast.\n", "7"), named);
        assert_eq!(plans("#\n\nBody.\n", "7"), named);
        assert_eq!(plans("# \t\n\nBody.\n", "7"), named);
        assert_eq!(plans("", "7"), named);
        assert_eq!(
            plans("#\n", "12345"),
            "the work in .tehas/brief.md (issue #12345)"
        );
    }

    #[test]
    fn a_short_title_with_no_room_for_the_suffix_is_left_as_it_is() {
        // Ten words, 54 characters: the longest suffix would make 67, and
        // this number's own 65, both over what pi-rukas keeps. The rule reads
        // the longest, so the number is left off although the title is too
        // short to plan from.
        let wide = "the renderer for the review issue comment body no more";
        assert_eq!(words(wide), 10);
        assert_eq!(wide.chars().count(), 54);
        assert_eq!(plans(&format!("# {wide}\n"), "7"), wide);
        assert_eq!(plans(&format!("# {wide}\n"), "12345"), wide);
        // The suffix is never invented for a title of its own right: a Title:
        // line too short to plan from and too long for the number keeps its
        // text, and the heading under it names nothing.
        let named = "Title: the renderer for the review issue comment body no more";
        assert_eq!(words(named) - 1, 10);
        assert_eq!(plans(&format!("{named}\n\n# The parent\n"), "7"), wide);
        // Five words with room for the longest suffix: 28 + 13 is 41, so the
        // number goes with them.
        let few = "the renderer for this review";
        assert_eq!(words(few), 5);
        // pi-rukas asks below six words, and five is below six.
        assert!(words(few) < MIN_WORDS);
        assert_eq!(few.chars().count(), 28);
        assert_eq!(
            plans(&format!("# {few}\n"), "7"),
            "the renderer for this review (issue #7)"
        );
        // Seven words is enough to plan from on its own: the same title, with
        // two words more, is handed over as it is.
        let said = "the renderer for this review today now and then";
        assert_eq!(words(said), 9);
        assert_eq!(plans(&format!("# {said}\n"), "7"), said);
    }

    #[test]
    fn an_update_carries_the_draft_and_the_text_it_replaces() {
        let k = keep();
        // A plan of one line holds nothing a person wrote, so the check
        // refuses it; a drafted plan is written in whole sentences.
        std::fs::write(
            k.join("draft.json"),
            r###"{"title":"feat: fast","spec":"## Outcome\n\nThe p95 is under 100 ms."}"###,
        )
        .unwrap();
        let out = update(
            "s",
            &k,
            r#"{"title":"search","body":"make it fast\n\nreally"}"#,
        )
        .unwrap();
        let v = parsed(&out);
        assert_eq!(
            v["update"],
            json!({"title": "feat: fast", "body": "## Outcome\n\nThe p95 is under 100 ms."})
        );
        assert_eq!(v["question"], Value::Null);
        assert_eq!(v["text"], "This issue now holds the plan. Apply `tehas:ready` to build it.\n\n<details><summary>The text it replaced</summary>\n\n> # search\n> \n> make it fast\n> \n> really\n\n</details>");
        // No title of its own: the issue keeps the one it has, which the draft
        // cannot refuse.
        std::fs::write(
            k.join("draft.json"),
            r#"{"title":"","spec":"The console reads the new key."}"#,
        )
        .unwrap();
        assert_eq!(
            parsed(&update("s", &k, r#"{"title":"search","body":null}"#).unwrap())["update"]
                ["title"],
            "search"
        );
    }

    /// The drafts that were offered as an issue's text (`EPIC: EPIC` on
    /// trail-openers/nessie#1184 and tehas #1015, `EPIC: Epic` on #980,
    /// `feat: Plan issue #608` on #608, each with the brief as its body),
    /// replayed through Update this issue: the answer holds no `update`, so
    /// the person's title and body stay, and its text says why.
    #[test]
    fn update_this_issue_keeps_the_person_text_over_a_real_draft() {
        let k = keep();
        let prefixes = "the title is nothing but prefixes: epic epic";
        for (fixture, said) in [
            (
                include_str!("../core/tests/drafts/nessie-1184.drafted.md"),
                prefixes,
            ),
            (
                include_str!("../core/tests/drafts/tehas-1015.drafted.md"),
                prefixes,
            ),
            (
                include_str!("../core/tests/drafts/tehas-980.drafted.md"),
                prefixes,
            ),
            (
                include_str!("../core/tests/drafts/tehas-608.drafted.md"),
                "the title only names the issue it plans: feat plan issue 608",
            ),
        ] {
            let (title, spec) = fixture.split_once("\n\n").unwrap();
            let draft = json!({"title": title, "spec": spec}).to_string();
            std::fs::write(k.join("draft.json"), draft).unwrap();
            let was = json!({"title": "EPIC: Issue titles tehas writes must summarise the issue",
                "body": "## Problem\n\nA bad draft from the planner replaces good text."});
            let v = parsed(&update("s", &k, &was.to_string()).unwrap());
            assert!(v.get("update").is_none_or(Value::is_null), "{title}: {v}");
            let text = v["text"].as_str().unwrap();
            let opens = format!("{}: {said}.", tehas_core::plan::REFUSED);
            assert!(text.starts_with(&opens), "{text}");
            assert_eq!(v["question"]["question"], v["text"], "{title}");
        }
    }

    /// A person's `pi-spec v1` block survives the write of a plan: the lean
    /// driver reads only that block, and the draft of a plan holds none of its
    /// own, so the issue's block goes back on top of the text.
    #[test]
    fn an_update_keeps_the_issue_spec_block_at_the_top() {
        let k = keep();
        // A plan the check lets through, written over a person's issue that
        // holds the block lean reads.
        let draft = json!({"title": "feat: fast",
                           "spec": "## Outcome\n\nThe p95 is under 100 ms."});
        let plan = json!("## Outcome\n\nThe p95 is under 100 ms.");
        std::fs::write(k.join("draft.json"), draft.to_string()).unwrap();
        let was = json!({
            "title": "search",
            "body": "```pi-spec v1\n---\n{\"intent\":\"faster search\"}\n```\n\nWhat the person wrote."
        });
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        // The block is put back fenced whole, its table rule off: JSON is
        // what lean reads, and the rule is what pi-rukas drops of its own.
        assert_eq!(
            v["update"]["body"],
            json!("```pi-spec v1\n{\"intent\":\"faster search\"}\n```\n\n## Outcome\n\nThe p95 is under 100 ms.")
        );
        // A body that brings a block of its own keeps that one and loses the
        // issue's, and one with no block anywhere is written as today.
        let mine = json!({"title": "feat: fast",
                          "spec": "```pi-spec v1\n{\"intent\":\"new\"}\n```\n\n## Outcome\n\nThe p95 is under 100 ms."});
        std::fs::write(k.join("draft.json"), mine.to_string()).unwrap();
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        assert_eq!(v["update"]["body"], mine["spec"]);
        std::fs::write(k.join("draft.json"), draft.to_string()).unwrap();
        let v = parsed(
            &update(
                "s",
                &k,
                &json!({"title": "t", "body": "no block here"}).to_string(),
            )
            .unwrap(),
        );
        assert_eq!(v["update"]["body"], plan);
        // Two blocks, or one that is no JSON, are no block to keep.
        for was in [
            json!({"title": "t", "body": "```pi-spec v1\n{\"a\":1}\n```\n\n```pi-spec v1\n{\"b\":2}\n```"}),
            json!({"title": "t", "body": "```pi-spec v1\nnot json\n```"}),
        ] {
            let v = parsed(&update("s", &k, &was.to_string()).unwrap());
            assert_eq!(
                v["update"]["body"],
                json!("## Outcome\n\nThe p95 is under 100 ms."),
                "{was}"
            );
        }
    }

    /// A draft that fails the text check: the document says why, asks for the
    /// change, and holds no `update`, so nothing is written and the session
    /// stays open.
    #[test]
    fn a_draft_that_fails_the_check_changes_nothing_and_says_why() {
        let k = keep();
        let refused = |draft: &str| {
            std::fs::write(k.join("draft.json"), draft).unwrap();
            parsed(&update("s", &k, r#"{"title":"search","body":"fast"}"#).unwrap())
        };
        let good = "## Outcome\n\nThe p95 is under 100 ms.";
        let long = "work ".repeat(9) + "work"; // 39 characters, all one word
                                               // [draft, the rule it fails, what the person is told to do]
        for (title, spec, why) in [
            ("EPIC: EPIC", good, "nothing but prefixes"),
            (&long, good, "one word repeated"),
            (
                "feat: faster search",
                "Descriptor: what the issue is\n\n## Prior context inventory\n\n- the file",
                "the planner's brief",
            ),
            (
                "feat: faster search",
                "[context param]\n\n[context param]",
                "markers",
            ),
            ("feat: faster search", "", "no text"),
        ] {
            let draft = json!({"title": title, "spec": spec}).to_string();
            let v = refused(&draft);
            assert!(v.get("update").is_none(), "{draft}: {v}");
            assert_eq!(v["question"]["options"], json!([]));
            // The structural contract of a refusal: what the person reads is
            // the question they answer, it is one line, it opens with the
            // sentence of the refusal and tells them to reply. Which rule the
            // text failed is said in `textcheck`'s own words, which the core
            // test pins exactly: the name of the rule is asked here only so a
            // draft that failed some other rule cannot pass this case.
            let asked = v["question"]["question"].as_str().unwrap();
            assert_eq!(asked, v["text"].as_str().unwrap());
            assert!(asked.starts_with(REFUSED), "{draft}: {asked}");
            assert!(asked.contains(why), "{draft}: {asked}");
            assert!(asked.contains("Reply"), "{draft}: {asked}");
            // One line, so the comment that says it holds one line of its own.
            assert_eq!(asked.lines().count(), 1, "{draft}: {asked}");
            assert_eq!(v["session"], "s");
        }
        // A draft that passes is written as before, with its `update`.
        let v = refused(&json!({"title": "feat: faster search", "spec": good}).to_string());
        assert_eq!(
            v["update"],
            json!({"title": "feat: faster search", "body": good})
        );
        assert!(v["question"].is_null());
    }

    #[test]
    fn an_update_without_a_draft_or_the_issue_prints_nothing() {
        // A keep directory of its own: the tests of this file run side by side,
        // and a draft one of them kept would answer for this one.
        let k = tehas_core::testdir::TestDir::new("plan-none");
        let good = r#"{"title":"t","spec":"The console reads the new key."}"#;
        // Nothing to print and the turn fails: no draft kept, a kept draft
        // that is no document, and no issue to read. A draft the check
        // refuses, of which one holding no text is one, is an answer: it
        // prints a document that says why.
        assert!(update("s", &k, r#"{"title":"t","body":""}"#).is_err());
        std::fs::write(k.join("draft.json"), "not a document").unwrap();
        assert!(update("s", &k, r#"{"title":"t","body":""}"#).is_err());
        std::fs::write(k.join("draft.json"), good).unwrap();
        assert!(update("s", &k, "").is_err());
        let _ = std::fs::remove_dir_all(&k);
    }

    /// The body pi-rukas shows at exit 12: its provenance line, the block it
    /// assembled under its heading, then the drafted prose.
    fn assembled(prose: &str) -> String {
        format!("_Planned by pi-rukas._\n\n## Spec (pi-spec v1)\n\n```pi-spec v1\n{{\n  \"problem\": \"fast\"\n}}\n```\n\n{prose}")
    }

    fn shown(spec: &str) -> String {
        json!({"text": "Drafted.", "title": "feat: fast", "spec": spec, "questions": []})
            .to_string()
    }

    /// A plan with a secret of two lines in it is still shown and filed as one
    /// text, without the secret.
    #[test]
    fn a_plan_with_a_secret_is_filed_as_it_is_shown() {
        const SECRET: &str = "first-half-4417\nsecond-half-9026";
        // The mask reads the environment once for a process, so the case runs
        // again in one of its own that has the secret.
        if std::env::var("MADEUP_SECRET").is_err() {
            let name = "plan::tests::a_plan_with_a_secret_is_filed_as_it_is_shown";
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name])
                .env("MADEUP_SECRET", SECRET)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        for end in ["\n", "\r\n"] {
            let spec = format!(
                "## Plan\r\n\nlogin {} refused\n- [ ] one\n",
                SECRET.replace('\n', end)
            );
            let text = format!("Drafted.\n\n### Fast\n\n{spec}");
            let (title, body) = displayed(&text, "Fast", &spec).expect("the plan is shown whole");
            assert_eq!(title, "Fast");
            assert_eq!(body, "## Plan\n\nlogin *** refused\n- \u{2610} one");
            // One too long is shown cut, and no half of the secret at the cut.
            let secret = SECRET.replace('\n', end);
            let spec = format!("{}{secret}{}", "x ".repeat(CLIP / 2 - 10), " y".repeat(100));
            // The second title is refused, and its plan is shown all the same.
            for (title, refused) in [("feat: fast", false), ("EPIC: EPIC", true)] {
                let k = keep();
                let ran =
                    json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []});
                let doc = parsed(&outcome(12, "abc", &k, &ran.to_string(), true, false).unwrap());
                let asked = doc["question"]["question"].as_str().unwrap();
                assert_eq!(asked.contains(WITHHELD), refused, "{asked}");
                let text = doc["text"].as_str().unwrap();
                assert!(text.contains("(cut: the plan is longer"), "{text:.200}");
                for piece in ["first-h", "4417", "second-h", "9026"] {
                    assert!(!text.contains(piece), "{piece} is shown");
                }
            }
        }
    }

    /// The plan a tick to file files is the plan the question displayed,
    /// byte for byte: the comment the dispatcher posts is `turn_text` of the
    /// turn's text, and it ends with the kept title and body. Mentions,
    /// comment openers, boxes and CRs come out as the comment shows them.
    #[test]
    fn the_filed_plan_is_the_plan_the_question_displayed() {
        let k = keep();
        let spec = "## Plan\r\n\nAsk @alice about it.\n- [ ] one\n\
                    <!-- pi-rukas:provenance v1 plan-session=abc -->\n";
        let ran = json!({"text": "Drafted.", "title": "Ping @bob", "spec": spec, "questions": []});
        let doc = parsed(&outcome(12, "abc", &k, &ran.to_string(), true, false).unwrap());
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        let (title, body) = (
            kept["shown"]["title"].as_str().unwrap(),
            kept["shown"]["body"].as_str().unwrap(),
        );
        let posted = question::turn_text(doc["text"].as_str().unwrap());
        assert!(
            posted.ends_with(&format!("### {title}\n\n{body}")),
            "{posted}"
        );
        assert_eq!(title, "Ping @\u{200b}bob");
        assert!(
            body.contains("@\u{200b}alice") && !body.contains("@alice"),
            "{body}"
        );
        assert!(
            body.contains(r"<\!-- pi-rukas:provenance v1 plan-session=abc"),
            "{body}"
        );
        assert!(!body.contains('\r') && body.contains("☐ one"), "{body}");
    }

    /// A plan the comment cuts is kept as shown by nobody: a tick files
    /// nothing a person did not see whole.
    #[test]
    fn a_plan_the_comment_cuts_keeps_nothing_to_file() {
        let k = keep();
        let spec = "Search reads the index. ".repeat(2000);
        let ran = json!({"text": "Drafted.", "title": "Big", "spec": spec, "questions": []});
        outcome(12, "abc", &k, &ran.to_string(), true, false).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert!(kept.get("shown").is_none(), "{kept}");
    }

    /// An address with a line end in it names no issue filed (was
    /// test/plan_turns_test.sh).
    #[test]
    fn a_filed_address_with_a_line_end_in_it_is_not_filed() {
        let k = keep();
        for url in [
            "https://fake.test/acme\nwidget/t/41",
            "https://fake.test/acme/widget/t/41\n",
        ] {
            let ran = json!({"title": "Faster search", "url": url}).to_string();
            let doc = parsed(&outcome(0, "abc-123", &k, &ran, false, false).unwrap());
            assert!(doc.get("filed").is_none(), "{doc}");
        }
        let ran = json!({"title": "T", "url": "https://fake.test/acme/widget/t/41"});
        let doc = parsed(&outcome(0, "abc-123", &k, &ran.to_string(), false, false).unwrap());
        assert_eq!(doc["filed"], json!(["https://fake.test/acme/widget/t/41"]));
    }

    const RUNNER_BLOCK: &str = "```pi-spec v1\n{\n  \"problem\": \"fast\"\n}\n```";

    /// The block the runner assembled is kept with the draft, and the update
    /// writes it at the top of the issue in place of the person's own.
    #[test]
    fn a_draft_with_a_block_from_the_runner_writes_it_at_the_top() {
        let k = keep();
        let spec = assembled("## Outcome\n\nThe p95 is under 100 ms.");
        outcome(12, "abc", &k, &shown(&spec), false, false).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert_eq!(kept["block"], RUNNER_BLOCK);
        assert_eq!(kept["spec"], spec.as_str());
        // What a tick to file files: the plan as the question shows it.
        assert_eq!(kept["shown"]["body"], question::turn_text(&spec));
        let was = json!({"title": "search",
                         "body": "```pi-spec v1\n{\"intent\":\"old\"}\n```\n\nWhat the person wrote."});
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        let body = v["update"]["body"].as_str().unwrap();
        assert_eq!(body, spec);
        assert_eq!(tehas_core::plan::spec_block(body).unwrap(), RUNNER_BLOCK);
    }

    const ASKS_A_TEST: &str =
        r#"{"criteria": [{"id": "AC1", "text": "A test in a/tests/b.rs shows it."}]}"#;

    /// What lean cannot deliver of the block stands in the question, before a
    /// person takes the plan, and the plan is offered as ever.
    #[test]
    fn a_drafted_block_that_asks_for_a_test_lean_takes_back_is_said_with_the_offer() {
        let k = keep();
        let spec =
            assembled("## Outcome\n\nFast.").replace("{\n  \"problem\": \"fast\"\n}", ASKS_A_TEST);
        let v = parsed(&outcome(12, "abc", &k, &shown(&spec), false, false).unwrap());
        let asked = v["question"]["question"].as_str().unwrap();
        assert!(
            asked.starts_with("The lean driver cannot deliver all of the `pi-spec v1` block as it is written:\n\n- AC1 asks for a test at `a/tests/b.rs`."),
            "{asked}"
        );
        assert!(
            asked.ends_with(&format!(
                "\n\nYou can take the plan all the same, or reply to change it first.\n\n{DRAFTED}"
            )),
            "{asked}"
        );
        assert_eq!(v["question"]["options"][0]["label"], "Update this issue");
        assert_eq!(v["clear"], true);
        assert!(
            !v["text"].as_str().unwrap().contains("cannot deliver"),
            "{v}"
        );
    }

    /// The comment of a question whose block asks for five tests lean takes
    /// back, or for none, with an open point of `more` characters at its end.
    fn asked_with(tests: bool, more: usize) -> (String, String) {
        let k = keep();
        let text = if tests {
            "A test in console/dispatch/tests/dispatch_lean.rs shows it."
        } else {
            "It is so."
        };
        let criteria: Vec<Value> = (1..=5)
            .map(|i| json!({"id": format!("AC{i}"), "text": text, "verify": "test"}))
            .collect();
        let block = json!({ "criteria": criteria }).to_string();
        let spec =
            assembled("## Outcome\n\nFast.").replace("{\n  \"problem\": \"fast\"\n}", &block);
        let mut d: Value = serde_json::from_str(&shown(&spec)).unwrap();
        // The mention is one character longer in the comment than here.
        d["questions"] = json!([{"question": format!("Ask @alice? {}", "x".repeat(more)), "resolution": "LAST"}]);
        let v = parsed(&outcome(12, "abc", &k, &d.to_string(), false, false).unwrap());
        let asked = v["question"]["question"].as_str().unwrap().to_string();
        (
            asked,
            question::q_render(question::Kind::Plan, 7, 1, &v, ""),
        )
    }

    /// The warning gives way to the open points: at each edge of the bound the
    /// comment holds the whole question, first with the lines, then with one
    /// sentence, then with no warning.
    #[test]
    fn a_warning_never_pushes_an_open_point_out_of_the_question() {
        let size = |tests| {
            question::q_clean(&asked_with(tests, 1).0, 40_000)
                .chars()
                .count()
                - 1
        };
        let short = format!(
            "{}\n\n{TAKE_ALL_THE_SAME}\n\n",
            tehas_core::lean_says::SHORT
        );
        let bare = size(false);
        let edges = [
            (size(true), "- AC5 asks for a test at "),
            (bare + short.chars().count(), tehas_core::lean_says::SHORT),
            (bare, "Open points, "),
        ];
        for (i, (taken, first)) in edges.iter().enumerate() {
            let room = question::QUESTION_MAX - taken;
            let (_, body) = asked_with(true, room);
            assert!(body.contains(first), "edge {i}: {body}");
            assert!(body.contains("Proposed: LAST"), "edge {i}: {body}");
            assert!(body.contains(DRAFTED), "edge {i}: {body}");
            if let Some((taken, next)) = edges.get(i + 1) {
                let (_, body) = asked_with(true, room + 1);
                assert!(room + 1 <= question::QUESTION_MAX - taken);
                assert!(!body.contains(first), "past edge {i}: {body}");
                assert!(body.contains(next), "past edge {i}: {body}");
                assert!(body.contains("Proposed: LAST"), "past edge {i}: {body}");
                assert!(body.contains(DRAFTED), "past edge {i}: {body}");
            }
        }
    }

    /// A plan with no block of its own keeps the issue's, so that one is read.
    #[test]
    fn a_draft_with_no_block_is_judged_by_the_one_the_issue_keeps() {
        let k = keep();
        std::fs::write(
            k.join("brief.md"),
            format!("# Fast\n\n```pi-spec v1\n{ASKS_A_TEST}\n```\n"),
        )
        .unwrap();
        let v = parsed(&outcome(12, "abc", &k, CLEAR, false, false).unwrap());
        let asked = v["question"]["question"].as_str().unwrap();
        assert!(
            asked.contains("- AC1 asks for a test at `a/tests/b.rs`."),
            "{asked}"
        );
    }

    /// A `pi-spec v1` fence in the drafted prose below the runner's block is
    /// renamed as pi-rukas renames one, so the issue holds one block.
    #[test]
    fn a_drafted_prose_fence_named_pi_spec_is_not_written_as_a_second_block() {
        let k = keep();
        let prose = "## Outcome\n\nAn example:\n\n```pi-spec v1\n{\"problem\":\"quoted\"}\n```";
        outcome(12, "abc", &k, &shown(&assembled(prose)), false, false).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert_eq!(kept["block"], RUNNER_BLOCK);
        let renamed = assembled(
            "## Outcome\n\nAn example:\n\n```pi-spec-example v1\n{\"problem\":\"quoted\"}\n```",
        );
        assert_eq!(kept["spec"], renamed.as_str());
        let was = json!({"title": "search", "body": "What the person wrote."});
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        let body = v["update"]["body"].as_str().unwrap();
        assert_eq!(body, renamed);
        assert_eq!(tehas_core::plan::spec_block(body).unwrap(), RUNNER_BLOCK);
        assert_eq!(body.matches("```pi-spec v1\n").count(), 1);
    }

    /// A runner that places no block: no block is kept, the spec is kept as
    /// it came, and the update keeps the person's block as before (#1458).
    #[test]
    fn a_runner_without_the_block_leaves_the_body_as_today() {
        let k = keep();
        let prose = "## Outcome\n\nThe p95 is under 100 ms.";
        // A block somewhere below the top is the draft's prose, not a section
        // the runner placed: nothing is renamed and nothing is kept for it.
        let low = format!("{prose}\n\n## Spec (pi-spec v1)\n\n{RUNNER_BLOCK}");
        for spec in [prose.to_string(), low] {
            outcome(12, "abc", &k, &shown(&spec), false, false).unwrap();
            let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
            assert!(kept.get("block").is_none(), "{kept}");
            assert_eq!(kept["spec"], spec.as_str());
        }
        outcome(12, "abc", &k, &shown(prose), false, false).unwrap();
        let was = json!({"title": "search",
                         "body": "```pi-spec v1\n{\"intent\":\"old\"}\n```\n\nWhat the person wrote."});
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        assert_eq!(
            v["update"]["body"],
            json!(format!(
                "```pi-spec v1\n{{\"intent\":\"old\"}}\n```\n\n{prose}"
            ))
        );
        // A heading with no block under it, or one that is no JSON, is no
        // block the runner placed.
        for top in [
            "## Spec (pi-spec v1)\n\nNo block.".to_string(),
            "## Spec (pi-spec v1)\n\n```pi-spec v1\nnot json\n```".to_string(),
        ] {
            outcome(12, "abc", &k, &shown(&top), false, false).unwrap();
            let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
            assert!(kept.get("block").is_none(), "{kept}");
            assert_eq!(kept["spec"], top.as_str());
        }
    }
}
