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
//! <keep>/draft.json for update. One with no open points is marked `clear`: the
//! dispatcher decides whether it needs the tick its question asks for.

use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;
use tehas_core::plan::{
    checked, clip_plan, holds_whole, made, refusal_document, text_of, text_over, APPLY_READY,
    DRAFTED, MASKED_SAID, SPEC_INFO, TAKE_ALL_THE_SAME,
};
use tehas_core::question;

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
/// What a drafted plan the check refuses is asked, around the rule it failed.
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

/// What a turn that made no title is asked. pi-rukas keeps the words a session
/// began with, so a reply cannot mend them: the next turn would end the same.
fn no_name() -> String {
    format!("pi-rukas could not make a title for the plan: all that it had was a word for a kind of work, such as `Bug` or `Feature`. It takes the words of an issue's title up to the first full stop, semicolon or dash, so `Bug. The page is blank` leaves `Bug`. A reply does not change that. Give the issue a title that begins with what is to change, end this planning session, and apply `{}` again.", tehas_core::credit::GrantLabel::Plan.name())
}

/// The document of a turn's end.
pub fn outcome(rc: i64, session: &str, keep: &Path, doc: &str) -> Result<String, String> {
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
    // From pi-rukas 3.4 on a title that is only a word for a kind of work ends
    // the turn, with a text beside its failure or with the failure alone.
    let no_title = d
        .pointer("/failure/reason")
        .is_some_and(|v| v == "stub-title");
    let ask = |q: String| json!({"question": q, "options": []});
    let mut filed = Vec::new();
    let mut more = "";
    let (text, question) = match rc {
        0 => {
            let url = d.get("url").filter(|u| !u.is_null()).or(d.get("issueUrl"));
            if let Some(u) = url.and_then(Value::as_str).filter(|u| filed_ok(u)) {
                filed.push(u.to_string());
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
            // The request tehas handed the planner, by tehas's own note: the
            // one block of it the check of this draft leaves to the person,
            // and the planner's form is never taken out of.
            let handed = turn::handed(keep);
            let request = tehas_core::plan::placed_lines(&spec, handed.as_ref());
            let spec = form::without(&title, &spec, request);
            let mut draft = json!({"title": text_of(d.get("title")), "spec": spec});
            if let Some(block) = block {
                draft["block"] = json!(block);
            }
            if let Some(handed) = handed {
                draft["handed"] = json!(handed);
            }
            std::fs::write(keep.join("draft.json"), format!("{draft}\n"))
                .map_err(|_| "the drafted plan could not be kept".to_string())?;
            let open = if qs.is_empty() {
                String::new()
            } else {
                format!("Open points, with the planner's proposals:\n\n{numbered}\n\n")
            };
            // A draft the check refuses is never offered: the tick would be
            // refused anyway. The person reads why and replies, or ends the
            // session.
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
            // `clear` tells the dispatcher to write the draft onto the
            // issue without another tick, so it is said only of a draft
            // the checks of #1210 let through: one that says nothing of
            // the issue is asked about, like any other draft.
            if clear(&d, &spec) {
                more = ",\"clear\":true";
            }
            let text = format!("{said}\n\n### {title}\n\n{}", clip_plan(&spec));
            (text, json!({"question": warned(warning, open + DRAFTED), "options": [{"label": tehas_core::plan::UPDATE, "description": "make the plan above the text of this issue"}]}))
        }
        11 if no_title => (String::new(), ask(no_name())),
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
    // The turn that handed the request over says once that the mask changed
    // it, never what it changed.
    let note = keep.join(turn::MASKED);
    let text = if note.exists() {
        let _ = std::fs::remove_file(&note);
        format!("{text}\n\n{MASKED_SAID}")
    } else {
        text
    };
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
        json!({"title": plan.title, "body": plan.body, "replaced": plan.replaced})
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
/// spec to keep. The block is found by its fence, as [`spec_block`] finds one,
/// wherever it stands: the first `pi-spec v1` fence of the body, the machine
/// part pi-rukas puts above all prose, when it closes and reads as a block.
/// Every later `pi-spec v1` fence, closed or running to the end, is the
/// draft's prose and is renamed `pi-spec-example v1`, as pi-rukas renames one,
/// so the issue holds one block. A fence inside another fence is a quote and
/// is left as it stands. A spec whose first such fence does not read, or that
/// holds none, comes from a runner that places no block and is kept as it
/// came; a later fence is not tried in its place.
///
/// [`spec_block`]: tehas_core::plan::spec_block
fn runner_block(spec: &str) -> (Option<String>, String) {
    let as_is = (None, spec.to_string());
    let lines: Vec<&str> = spec.split('\n').collect();
    let fences = tehas_core::plan::spec_fences(spec);
    let Some(&(open, Some(close))) = fences.first() else {
        return as_is;
    };
    let Some(block) = tehas_core::plan::spec_block(&lines[open..=close].join("\n")) else {
        return as_is;
    };
    let later: Vec<usize> = fences[1..].iter().map(|&(at, _)| at).collect();
    let kept = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if later.contains(&i) {
                line.replacen(SPEC_INFO, "pi-spec-example v1", 1)
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    (Some(block), kept)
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
    use tehas_core::plan::{CLIP, REFUSED};

    fn keep() -> tehas_core::testdir::TestDir {
        tehas_core::testdir::TestDir::new("plan")
    }

    fn parsed(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    const DRAFT: &str = r#"{"text":"Drafted.","title":"Fast","spec":"Do it.","questions":[{"question":"Both?","resolution":"Yes"}]}"#;

    /// The turn that handed over a request the mask changed says so once,
    /// and names no value.
    #[test]
    fn a_turn_says_once_that_the_mask_changed_the_request() {
        let k = keep();
        std::fs::write(k.join(turn::MASKED), "").unwrap();
        let asked = r#"{"text":"Q.","questions":[{"question":"Which?"}]}"#;
        let v = parsed(&outcome(11, "abc", &k, asked).unwrap());
        assert_eq!(v["text"], format!("Q.\n\n{MASKED_SAID}"));
        assert!(!k.join(turn::MASKED).exists());
        let v = parsed(&outcome(11, "abc", &k, asked).unwrap());
        assert_eq!(v["text"], "Q.");
    }

    /// A draft is kept with the note of the request its first turn handed
    /// over, so the offer, the tick and the dispatcher all leave that one
    /// block to the person; with no note, the same draft is withheld.
    #[test]
    fn a_kept_draft_carries_the_request_handed_over() {
        let earlier = "Descriptor: what the issue is\n\n## Prior context inventory\n\n- the file";
        let h = tehas_core::plan::Handed::of(7, earlier);
        let spec = format!(
            "## Deliverables\n\n1. Search is faster.\n\n````pi-original v1 id={} sha256={}\n{earlier}\n````",
            h.id, h.sha256
        );
        let doc =
            json!({"text": "Drafted.", "title": "feat: faster search", "spec": spec}).to_string();
        let k = keep();
        let v = parsed(&outcome(12, "abc", &k, &doc).unwrap());
        assert_eq!(v["question"]["options"], json!([]), "{v}");
        assert!(read_draft(&k).unwrap().get("handed").is_none());
        turn::note_handed(k.to_str().unwrap(), Some(&h)).unwrap();
        let v = parsed(&outcome(12, "abc", &k, &doc).unwrap());
        assert_eq!(
            v["question"]["options"][0]["label"],
            tehas_core::plan::UPDATE,
            "{v}"
        );
        assert_eq!(read_draft(&k).unwrap()["handed"], json!(h));
        let was = json!({"title": "search", "body": "fast"}).to_string();
        let v = parsed(&update("abc", &k, &was).unwrap());
        assert!(
            v["update"]["body"].as_str().unwrap().contains(earlier),
            "{v}"
        );
    }

    /// A plan body around the request's block, as pi-rukas lays it out.
    fn placed(text: &str, h: &tehas_core::plan::Handed) -> String {
        format!("<details data-pi=\"spec\">\n<summary>The contract, for machines (pi-spec v1)</summary>\n\n```pi-spec v1\n---\n{{\"intent\":\"x\",\"original\":{{\"id\":\"{0}\",\"sha256\":\"{1}\"}}}}\n```\n\n</details>\n\n<details data-pi=\"original\">\n<summary>The request as it was approved</summary>\n\n````pi-original v1 id={0} sha256={1}\n{text}\n````\n\n</details>\n\n## Summary\n\nSearch becomes faster.\n\n## Acceptance criteria\n\n- It is fast\n", h.id, h.sha256)
    }

    /// A request that is an earlier plan in the planner's own form: the form
    /// inside the person's block is theirs, and the draft keeps it whole, so
    /// its hash still holds when the issue is read back.
    #[test]
    fn a_request_that_is_an_earlier_filed_plan_is_kept_whole() {
        let draft = include_str!("../core/tests/drafts/e2e-fixture-24-1.drafted.md");
        let request = draft.split_once("\n\n").unwrap().1;
        let h = tehas_core::plan::Handed::of(7, request);
        let spec = placed(request, &h);
        assert!(tehas_core::plan::original_block(&spec).unwrap().verified);
        let k = keep();
        turn::note_handed(k.to_str().unwrap(), Some(&h)).unwrap();
        let doc = json!({"text": "Drafted.", "title": "feat: faster search", "spec": spec, "questions": []}).to_string();
        let v = parsed(&outcome(12, "abc", &k, &doc).unwrap());
        let d = read_draft(&k).unwrap();
        let kept = d["spec"].as_str().unwrap();
        let was = json!({"title": "search", "body": request}).to_string();
        let u = parsed(&update("abc", &k, &was).unwrap());
        let body = u["update"]["body"].as_str().unwrap_or("");
        assert_eq!(kept, spec, "the draft was changed inside the request");
        assert_eq!(
            v["question"]["options"][0]["label"],
            tehas_core::plan::UPDATE,
            "{v}"
        );
        assert_eq!(
            tehas_core::plan::read_back(("t", body), ("t", body)),
            tehas_core::plan::ReadBack::Holds
        );
    }

    /// The planner's own form outside the request's block is still taken
    /// out, also when the request has a heading of its own before it.
    #[test]
    fn the_planners_form_outside_the_request_is_taken_out() {
        let draft = include_str!("../core/tests/drafts/e2e-fixture-24-1.drafted.md");
        let (title, plan) = draft.split_once("\n\n").unwrap();
        let request = "## What I want\n\nA checked division.";
        let h = tehas_core::plan::Handed::of(7, request);
        let block = format!(
            "````pi-original v1 id={} sha256={}\n{request}\n````\n\n",
            h.id, h.sha256
        );
        let spec = plan.replacen(
            "## Context & motivation",
            &format!("{block}## Context & motivation"),
            1,
        );
        let k = keep();
        turn::note_handed(k.to_str().unwrap(), Some(&h)).unwrap();
        let doc =
            json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []}).to_string();
        let v = parsed(&outcome(12, "abc", &k, &doc).unwrap());
        assert_eq!(
            v["question"]["options"][0]["label"],
            tehas_core::plan::UPDATE,
            "{v}"
        );
        let kept = read_draft(&k).unwrap()["spec"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(kept.contains(&block), "{kept}");
        assert!(
            !kept.contains("## Prior context inventory") && !kept.contains("Type: feature"),
            "{kept}"
        );
    }

    #[test]
    fn a_draft_offers_to_update_the_issue_and_is_kept() {
        let k = keep();
        let out = outcome(12, "abc", &k, DRAFT).unwrap();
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
            "{\"spec\":\"Do it.\",\"title\":\"Fast\"}\n"
        );
        assert!(out.starts_with("{\"session\":\"abc\",\"text\":"));
    }

    const CLEAR: &str = r#"{"text":"Drafted.","title":"Fast","spec":"Do it.","questions":[]}"#;

    #[test]
    fn a_draft_with_no_open_points_is_clear_and_still_carries_its_question() {
        let k = keep();
        let v = parsed(&outcome(12, "abc", &k, CLEAR).unwrap());
        assert_eq!(v["clear"], true);
        // What the dispatcher posts when the start is not allowed: today's.
        assert_eq!(v["question"]["question"], DRAFTED);
        assert_eq!(
            std::fs::read_to_string(k.join("draft.json")).unwrap(),
            "{\"spec\":\"Do it.\",\"title\":\"Fast\"}\n"
        );
    }

    #[test]
    fn only_a_plan_session_that_says_it_has_no_open_points_is_clear() {
        let k = keep();
        let not = |doc: &str| {
            assert!(
                parsed(&outcome(12, "abc", &k, doc).unwrap())
                    .get("clear")
                    .is_none(),
                "{doc}"
            )
        };
        not(DRAFT);
        // No list is not an empty list, and an entry that is no question is
        // still something the planner left open.
        not(r#"{"title":"Fast","spec":"Do it."}"#);
        not(r#"{"title":"Fast","spec":"Do it.","questions":null}"#);
        not(r#"{"title":"Fast","spec":"Do it.","questions":[7]}"#);
        // Nothing to write, and a plan the issue could not hold whole.
        not(r#"{"text":"t","title":"Fast","spec":" \n","questions":[]}"#);
        let big = json!({"title": "Big", "spec": "x".repeat(40_001), "questions": []});
        not(&big.to_string());
        // One that is short enough once its secret is masked is held whole.
        let spec = format!("{} ghp_abcdefghijklmnop1234", "x".repeat(39_980));
        let masked = json!({"title": "Big", "spec": spec, "questions": []});
        let doc = outcome(12, "abc", &k, &masked.to_string()).unwrap();
        assert_eq!(parsed(&doc)["clear"], true);
    }

    #[test]
    fn only_a_drafted_plan_is_clear() {
        let k = keep();
        for rc in [0, 10, 11] {
            let v = parsed(&outcome(rc, "abc", &k, CLEAR).unwrap());
            assert!(v.get("clear").is_none(), "{rc}");
        }
    }

    /// A draft the text check refuses is never marked `clear` and never
    /// offered: the question says the rule, shows the open points and has no
    /// box but the end of the session.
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
            let v = parsed(&outcome(12, "abc", &k, &doc).unwrap());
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
        let doc = json!({"text": "Drafted.", "title": "feat: faster search",
            "spec": "## Deliverables\n\n1. Search is faster.\n\n- # Faster search [context param]"})
        .to_string();
        let asked = parsed(&outcome(12, "abc", &k, &doc).unwrap())["question"]["question"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            asked,
            format!("{WITHHELD}: the body echoes the planner's context: it holds lines that end in `[context param]`. {WITHHELD_NEXT}")
        );
        // The same document with a title and a text that hold says `clear`.
        let v = parsed(&outcome(12, "abc", &k, CLEAR).unwrap());
        assert_eq!(v["clear"], true);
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
            assert!(!outcome(0, "abc", &k, &doc).unwrap().contains("\"filed\""));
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
            )
            .unwrap(),
        );
        assert_eq!(two["question"]["question"], "The planner asked 2 questions. Answer each by its number in a reply.\n\n1. A?\n\n2. B?");
        let dup = parsed(&outcome(10, "s", &k, r#"{"text":"Like #3."}"#).unwrap());
        assert_eq!(dup["question"]["question"], DUPLICATE);
    }

    /// The two answers of pi-rukas 3.4 for `Bug. The page is blank`: a turn's own,
    /// with its text, and the one of a failure, which has none.
    #[test]
    fn a_turn_that_made_no_title_tells_the_person_what_to_do() {
        let k = keep();
        for doc in [
            r#"{"exitCode":11,"status":"stub-title","text":"The descriptor produced only a type-word title.","questions":[],"failure":{"reason":"stub-title","detail":"the descriptor \"Bug\" produced a stub title; nothing was filed"}}"#,
            r#"{"exitCode":11,"status":"stub-title","filed":false,"failure":{"reason":"stub-title"}}"#,
        ] {
            let v = parsed(&outcome(11, "s", &k, doc).unwrap());
            assert_eq!(v["question"]["question"], no_name(), "{doc}");
            assert_eq!(v["question"]["options"], json!([]), "{doc}");
            assert_eq!(v["text"], "", "{doc}");
        }
    }

    #[test]
    fn a_turn_that_says_nothing_or_cannot_be_read_prints_nothing() {
        let k = keep();
        assert_eq!(
            outcome(11, "s", &k, "{}"),
            Err("the turn said and asked nothing".into())
        );
        assert_eq!(
            outcome(11, "s", &k, "not json"),
            Err("the runner's answer could not be read".into())
        );
    }

    #[test]
    fn a_long_plan_is_cut_and_says_so() {
        let k = keep();
        let doc = json!({"title": "Big", "spec": "x".repeat(50_000)}).to_string();
        let v = parsed(&outcome(12, "s", &k, &doc).unwrap());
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
            json!({"title": "feat: fast", "body": "## Outcome\n\nThe p95 is under 100 ms.",
                   "replaced": "<details><summary>The text it replaced</summary>\n\n> # search\n> \n> make it fast\n> \n> really\n\n</details>"})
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
        assert_eq!(v["update"]["title"], "feat: faster search");
        assert_eq!(v["update"]["body"], json!(good));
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

    /// A plan with a secret of two lines in it is still shown whole,
    /// without the secret.
    #[test]
    fn a_plan_with_a_secret_is_shown_without_it() {
        const SECRET: &str = "first-half-4q17\nsecond-half-9z26";
        // The mask reads the environment once for a process, so the case runs
        // again in one of its own that has the secret.
        if std::env::var("MADEUP_SECRET").is_err() {
            let name = "plan::tests::a_plan_with_a_secret_is_shown_without_it";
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
            let k = keep();
            let ran = json!({"text": "Drafted.", "title": "Fast", "spec": spec, "questions": []});
            let doc = parsed(&outcome(12, "abc", &k, &ran.to_string()).unwrap());
            assert_eq!(
                question::turn_text(doc["text"].as_str().unwrap()),
                "Drafted.\n\n### Fast\n\n## Plan\n\nlogin *** refused\n- \u{2610} one"
            );
            // One too long is shown cut, and no half of the secret at the cut.
            let secret = SECRET.replace('\n', end);
            let spec = format!("{}{secret}{}", "x ".repeat(CLIP / 2 - 10), " y".repeat(100));
            // The second title is refused, and its plan is shown all the same.
            for (title, refused) in [("feat: fast", false), ("EPIC: EPIC", true)] {
                let k = keep();
                let ran =
                    json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []});
                let doc = parsed(&outcome(12, "abc", &k, &ran.to_string()).unwrap());
                let asked = doc["question"]["question"].as_str().unwrap();
                assert_eq!(asked.contains(WITHHELD), refused, "{asked}");
                let text = doc["text"].as_str().unwrap();
                assert!(text.contains("(cut: the plan is longer"), "{text:.200}");
                for piece in ["first-h", "4q17", "second-h", "9z26"] {
                    assert!(!text.contains(piece), "{piece} is shown");
                }
            }
        }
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
            let doc = parsed(&outcome(0, "abc-123", &k, &ran).unwrap());
            assert!(doc.get("filed").is_none(), "{doc}");
        }
        let ran = json!({"title": "T", "url": "https://fake.test/acme/widget/t/41"});
        let doc = parsed(&outcome(0, "abc-123", &k, &ran.to_string()).unwrap());
        assert_eq!(doc["filed"], json!(["https://fake.test/acme/widget/t/41"]));
    }

    const RUNNER_BLOCK: &str = "```pi-spec v1\n{\n  \"problem\": \"fast\"\n}\n```";

    /// The block the runner assembled is kept with the draft, and the update
    /// writes it at the top of the issue in place of the person's own.
    #[test]
    fn a_draft_with_a_block_from_the_runner_writes_it_at_the_top() {
        let k = keep();
        let spec = assembled("## Outcome\n\nThe p95 is under 100 ms.");
        outcome(12, "abc", &k, &shown(&spec)).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert_eq!(kept["block"], RUNNER_BLOCK);
        assert_eq!(kept["spec"], spec.as_str());
        let was = json!({"title": "search",
                         "body": "```pi-spec v1\n{\"intent\":\"old\"}\n```\n\nWhat the person wrote."});
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        let body = v["update"]["body"].as_str().unwrap();
        assert_eq!(body, spec);
        assert_eq!(tehas_core::plan::spec_block(body).unwrap(), RUNNER_BLOCK);
    }

    const A_MANUAL_ONE: &str =
        r#"{"criteria": [{"id": "AC1", "text": "It looks right.", "verify": "manual"}]}"#;

    /// What lean cannot deliver of the block stands in the question, before a
    /// person takes the plan, and the plan is offered as ever.
    #[test]
    fn a_drafted_block_with_a_criterion_no_run_can_check_is_said_with_the_offer() {
        let k = keep();
        let spec =
            assembled("## Outcome\n\nFast.").replace("{\n  \"problem\": \"fast\"\n}", A_MANUAL_ONE);
        let v = parsed(&outcome(12, "abc", &k, &shown(&spec)).unwrap());
        let asked = v["question"]["question"].as_str().unwrap();
        assert!(
            asked.starts_with("The lean driver cannot deliver all of the `pi-spec v1` block as it is written:\n\n- AC1 is `manual`: "),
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

    /// The comment of a question whose block has five `manual` criteria, or
    /// none, with an open point of `more` characters at its end.
    fn asked_with(manual: bool, more: usize) -> (String, String) {
        let k = keep();
        let verify = if manual { "manual" } else { "test" };
        let criteria: Vec<Value> = (1..=5)
            .map(|i| json!({"id": format!("AC{i}"), "text": "It is so.", "verify": verify}))
            .collect();
        let block = json!({ "criteria": criteria }).to_string();
        let spec =
            assembled("## Outcome\n\nFast.").replace("{\n  \"problem\": \"fast\"\n}", &block);
        let mut d: Value = serde_json::from_str(&shown(&spec)).unwrap();
        // The mention is one character longer in the comment than here.
        d["questions"] = json!([{"question": format!("Ask @alice? {}", "x".repeat(more)), "resolution": "LAST"}]);
        let v = parsed(&outcome(12, "abc", &k, &d.to_string()).unwrap());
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
        let size = |manual| {
            question::q_clean(&asked_with(manual, 1).0, 40_000)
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
            (size(true), "- AC5 is `manual`: "),
            (bare + short.chars().count(), tehas_core::lean_says::SHORT),
            (bare, "Open points, "),
        ];
        for (i, (taken, first)) in edges.iter().enumerate() {
            let room = question::QUESTION_MAX - taken;
            let (_, body) = asked_with(true, room);
            assert!(body.contains(first), "edge {i}: {body}");
            assert!(body.contains("Proposed: LAST"), "edge {i}: {body}");
            assert!(body.contains(DRAFTED), "edge {i}: {body}");
            if let Some((_, next)) = edges.get(i + 1) {
                let (_, body) = asked_with(true, room + 1);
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
            format!("# Fast\n\n```pi-spec v1\n{A_MANUAL_ONE}\n```\n"),
        )
        .unwrap();
        let v = parsed(&outcome(12, "abc", &k, CLEAR).unwrap());
        let asked = v["question"]["question"].as_str().unwrap();
        assert!(asked.contains("- AC1 is `manual`: "), "{asked}");
    }

    /// A `pi-spec v1` fence in the drafted prose below the runner's block is
    /// renamed as pi-rukas renames one, so the issue holds one block.
    #[test]
    fn a_drafted_prose_fence_named_pi_spec_is_not_written_as_a_second_block() {
        let k = keep();
        let prose = "## Outcome\n\nAn example:\n\n```pi-spec v1\n{\"problem\":\"quoted\"}\n```";
        outcome(12, "abc", &k, &shown(&assembled(prose))).unwrap();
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
        // One that never closes runs to the end of the body as a block a
        // reader may still show, so it is renamed too.
        let open = assembled("## Outcome\n\nAn example:\n\n```pi-spec v1\n{\"x\":1}\n");
        outcome(12, "abc", &k, &shown(&open)).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert_eq!(kept["block"], RUNNER_BLOCK);
        assert_eq!(
            kept["spec"],
            assembled("## Outcome\n\nAn example:\n\n```pi-spec-example v1\n{\"x\":1}\n")
        );
    }

    /// The runner's block is found by its fence wherever a layout puts it:
    /// under the prose, or in a fold, it is kept and nothing is renamed.
    #[test]
    fn a_block_away_from_the_top_is_found_by_its_fence() {
        let k = keep();
        let prose = "## Outcome\n\nThe p95 is under 100 ms.";
        for spec in [
            format!("{prose}\n\n## Spec (pi-spec v1)\n\n{RUNNER_BLOCK}"),
            format!(
                "<details><summary>Contract</summary>\n\n{RUNNER_BLOCK}\n\n</details>\n\n{prose}"
            ),
        ] {
            outcome(12, "abc", &k, &shown(&spec)).unwrap();
            let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
            assert_eq!(kept["block"], RUNNER_BLOCK, "{spec}");
            assert_eq!(kept["spec"], spec.as_str());
        }
    }

    /// A body that quotes an earlier plan in a longer fence, named or bare:
    /// the quoted `pi-spec v1` line is the quote's text, so it is neither
    /// taken for the runner's block nor renamed, above the block or below it,
    /// and the update writes the quote as it stands.
    #[test]
    fn a_quoted_earlier_plan_is_left_as_it_stands() {
        let k = keep();
        let quoted = "## Spec (pi-spec v1)\n\n```pi-spec v1\n{\"problem\":\"old\"}\n```";
        let wrappers = [("````markdown", "````"), ("````", "````"), ("~~~", "~~~")];
        let specs = wrappers.into_iter().flat_map(|(opener, closer)| {
            let quote = format!("{opener}\n{quoted}\n{closer}");
            [
                assembled(&format!("## Outcome\n\nThe earlier plan:\n\n{quote}")),
                format!("## Original request\n\n{quote}\n\n## Spec (pi-spec v1)\n\n{RUNNER_BLOCK}\n\n## Outcome\n\nFast."),
            ]
        });
        for spec in specs {
            outcome(12, "abc", &k, &shown(&spec)).unwrap();
            let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
            assert_eq!(kept["block"], RUNNER_BLOCK, "{spec}");
            assert_eq!(kept["spec"], spec.as_str());
            let was = json!({"title": "search",
                             "body": "```pi-spec v1\n{\"intent\":\"old\"}\n```\n\nWhat the person wrote."});
            let v = parsed(&update("s", &k, &was.to_string()).unwrap());
            let body = v["update"]["body"].as_str().unwrap();
            assert_eq!(body, spec);
            assert_eq!(tehas_core::plan::spec_block(body).unwrap(), RUNNER_BLOCK);
        }
    }

    /// The first `pi-spec v1` fence at the top level is the runner's block or
    /// none: when it does not read, a later one that would is not taken in
    /// its place, and nothing is renamed.
    #[test]
    fn a_later_fence_is_not_tried_in_place_of_a_first_that_does_not_read() {
        let k = keep();
        let later = "## Outcome\n\nAn example:\n\n```pi-spec v1\n{\"problem\":\"later\"}\n```";
        for first in ["```pi-spec v1\nnot json\n```", "```pi-spec v1\n```"] {
            let spec = format!("## Spec (pi-spec v1)\n\n{first}\n\n{later}");
            outcome(12, "abc", &k, &shown(&spec)).unwrap();
            let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
            assert!(kept.get("block").is_none(), "{spec}: {kept}");
            assert_eq!(kept["spec"], spec.as_str());
        }
    }

    /// A contract fenced with tildes is the runner's block as one in
    /// backticks is, and a later tilde fence in the prose is renamed.
    #[test]
    fn a_contract_in_tildes_is_the_runner_block() {
        let k = keep();
        let tildes = "~~~pi-spec v1\n{\n  \"problem\": \"fast\"\n}\n~~~";
        let spec = |name: &str| {
            format!(
                "## Spec (pi-spec v1)\n\n{tildes}\n\n## Outcome\n\nAn example:\n\n~~~~{name}\n{{\"x\":1}}\n~~~~"
            )
        };
        outcome(12, "abc", &k, &shown(&spec("pi-spec v1"))).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert_eq!(kept["block"], RUNNER_BLOCK);
        assert_eq!(kept["spec"], spec("pi-spec-example v1").as_str());
        let was = json!({"title": "search", "body": "What the person wrote."});
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        let body = v["update"]["body"].as_str().unwrap();
        assert_eq!(body, spec("pi-spec-example v1"));
        assert_eq!(tehas_core::plan::spec_block(body).unwrap(), RUNNER_BLOCK);
    }

    /// A drafted plan with \r\n line ends: the block is found and read as
    /// with \n, a later fence is renamed, and every line keeps its own end.
    #[test]
    fn a_plan_with_crlf_line_ends_keeps_its_block_and_its_line_ends() {
        let k = keep();
        let crlf = |s: String| s.replace('\n', "\r\n");
        let prose =
            |name: &str| format!("## Outcome\n\nAn example:\n\n```{name}\n{{\"x\":1}}\n```\n");
        let spec = crlf(assembled(&prose("pi-spec v1")));
        outcome(12, "abc", &k, &shown(&spec)).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert_eq!(kept["block"], RUNNER_BLOCK);
        assert_eq!(
            kept["spec"],
            crlf(assembled(&prose("pi-spec-example v1"))).as_str()
        );
        let was = json!({"title": "search", "body": "What the person wrote."});
        let v = parsed(&update("s", &k, &was.to_string()).unwrap());
        let body = v["update"]["body"].as_str().unwrap();
        assert_eq!(tehas_core::plan::spec_block(body).unwrap(), RUNNER_BLOCK);
    }

    /// A runner that places no block: no block is kept, the spec is kept as
    /// it came, and the update keeps the person's block as before (#1458).
    #[test]
    fn a_runner_without_the_block_leaves_the_body_as_today() {
        let k = keep();
        let prose = "## Outcome\n\nThe p95 is under 100 ms.";
        outcome(12, "abc", &k, &shown(prose)).unwrap();
        let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
        assert!(kept.get("block").is_none(), "{kept}");
        assert_eq!(kept["spec"], prose);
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
            outcome(12, "abc", &k, &shown(&top)).unwrap();
            let kept = parsed(&std::fs::read_to_string(k.join("draft.json")).unwrap());
            assert!(kept.get("block").is_none(), "{kept}");
            assert_eq!(kept["spec"], top.as_str());
        }
    }
}
