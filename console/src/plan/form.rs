//! The planner's own form in a plan it drafted. pi-rukas opens the prose of
//! every plan with the same two sections (`draftSpec` in its `plan-draft.ts`):
//!
//! ```text
//! ## Context & motivation
//!
//! Descriptor: <what it was asked to plan>
//! Type: <its type>
//!
//! ## Prior context inventory
//!
//! - <a line of the request or of tehas's briefs> [context param]
//! - <a fact from elsewhere> [<where>]
//!
//! ## Technical context
//! ```
//!
//! The text check refuses a body that holds it, and no reader of the issue
//! needs it. [`without`] takes it out of a draft, and only where it stands
//! exactly so: any other draft is left as it came, for the check to judge.

use super::SPEC_HEADING;

const CONTEXT: &str = "## Context & motivation";
const DESCRIPTOR: &str = "Descriptor: ";
const TYPE: &str = "Type: ";
const INVENTORY: &str = "## Prior context inventory";
const NEXT: &str = "## Technical context";
/// The end of an inventory line that repeats what the planner was given.
const GIVEN: &str = " [context param]";
/// The inventory's one line when it lists nothing.
const COLD: &str = "- none — cold start";
/// The sections one of which holds what the plan is to reach.
const AIMS: [&str; 2] = ["## Acceptance criteria", "## Expected deliverable"];

/// `spec` without the planner's form. What the form alone says stays: an
/// inventory line from elsewhere under its heading, and the descriptor's
/// sentence where neither `title` nor the rest of the plan holds it.
///
/// `request` is the first and last line of the block of the person's request
/// that tehas placed, as `tehas_core::plan::placed_lines` finds it. Its lines
/// are the person's: the form is never looked for or cut there, so a request
/// that is an earlier plan stays whole and its hash still holds.
pub(super) fn without(title: &str, spec: &str, request: Option<(usize, usize)>) -> String {
    taken_out(title, spec, request).unwrap_or_else(|| spec.to_string())
}

/// What stands for a line of the request: no line of the form reads so.
const HELD: &str = "\u{0}";

fn taken_out(title: &str, spec: &str, request: Option<(usize, usize)>) -> Option<String> {
    let whole: Vec<&str> = spec.lines().collect();
    let held = |i: usize| request.is_some_and(|(open, close)| (open..=close).contains(&i));
    let lines: Vec<&str> = (whole.iter().enumerate())
        .map(|(i, l)| if held(i) { HELD } else { l })
        .collect();
    let heading = |l: &str| l.starts_with("## ");
    let start = lines
        .iter()
        .position(|l| heading(l) && l.trim_end() != SPEC_HEADING)?;
    let next = |from: usize| (from..lines.len()).find(|&i| !lines[i].trim().is_empty());

    let descriptor = next(start + 1)?;
    let inventory = next(descriptor + 2)?;
    let end = (inventory + 1..lines.len()).find(|&i| heading(lines[i]))?;
    let asked = lines[descriptor].strip_prefix(DESCRIPTOR)?.trim();
    let the_form = lines[start].trim_end() == CONTEXT
        && lines[descriptor + 1].starts_with(TYPE)
        && lines[inventory].trim_end() == INVENTORY
        && lines[end].trim_end() == NEXT;
    if !the_form || !has_aims(&lines[end..]) {
        return None;
    }

    let mut facts = Vec::new();
    for line in lines[inventory + 1..end].iter().map(|l| l.trim_end()) {
        if line.is_empty() {
            continue;
        }
        // A line that is no entry is nothing the form writes.
        if !line.starts_with("- ") {
            return None;
        }
        if !line.ends_with(GIVEN) && !line.starts_with(COLD) {
            facts.push(line);
        }
    }

    let (head, rest) = (whole[..start].join("\n"), whole[end..].join("\n"));
    let mut out = head;
    if !out.is_empty() {
        out.push('\n');
    }
    if ![title, &out, &rest].iter().any(|t| t.contains(asked)) {
        out += &format!("{CONTEXT}\n\n{asked}\n\n");
    }
    if !facts.is_empty() {
        out += &format!("{INVENTORY}\n\n{}\n\n", facts.join("\n"));
    }
    out += &rest;
    if spec.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

/// Whether the plan says what it is to reach. Without that, taking the form
/// out would pass off what is left as a plan.
fn has_aims(lines: &[&str]) -> bool {
    lines
        .iter()
        .skip_while(|l| !AIMS.iter().any(|a| l.starts_with(a)))
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .any(|l| l.starts_with("- "))
}

#[cfg(test)]
mod tests {
    use super::super::{outcome, update, WITHHELD};
    use super::*;
    use serde_json::{json, Value};
    use tehas_core::testdir::TestDir;

    /// Two drafts of one session, as the comments of tehas-e2e-fixture#24
    /// hold them: the second one's inventory ends with a line from elsewhere.
    const FIRST: &str = include_str!("../../core/tests/drafts/e2e-fixture-24-1.drafted.md");
    const SECOND: &str = include_str!("../../core/tests/drafts/e2e-fixture-24-2.drafted.md");
    const ELSEWHERE: &str = "- A checked division [issue #24 (OPEN)]";

    fn read(draft: &str) -> (&str, &str) {
        draft.split_once("\n\n").unwrap()
    }

    /// What the turn of a draft asks, and the directory that keeps the draft.
    struct Turn {
        clear: bool,
        options: usize,
        asked: String,
        keep: TestDir,
    }

    fn drafted(title: &str, spec: &str) -> Turn {
        let keep = TestDir::new("plan-form");
        let ran = json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []});
        let out = outcome(12, "abc", &keep, &ran.to_string()).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        Turn {
            clear: v["clear"] == true,
            options: v["question"]["options"].as_array().unwrap().len(),
            asked: v["question"]["question"].as_str().unwrap().to_string(),
            keep,
        }
    }

    #[test]
    fn a_true_draft_is_offered_and_becomes_the_text_of_the_issue() {
        for draft in [FIRST, SECOND] {
            let (title, spec) = read(draft);
            assert!(drafted(title, spec).clear, "{title}");
            let Turn {
                options,
                asked,
                keep,
                ..
            } = drafted(title, spec);
            assert_eq!(options, 1, "{asked}");

            let was = json!({"title": "A checked division", "body": "Divide."}).to_string();
            let v: Value = serde_json::from_str(&update("abc", &keep, &was).unwrap()).unwrap();
            let body = v["update"]["body"].as_str().unwrap();
            assert_eq!(body, without(title, spec, None));
        }
    }

    /// Every line outside the form stands, in its order, and of the form
    /// only the line from elsewhere does.
    #[test]
    fn only_the_form_leaves_a_true_draft() {
        for (draft, left) in [
            (FIRST, String::new()),
            (SECOND, format!("{INVENTORY}\n\n{ELSEWHERE}\n\n")),
        ] {
            let (title, spec) = read(draft);
            let spec = format!("{spec}\n## Later parts\n\n- Division of `u64`.\n");
            let (head, form) = spec.split_once(CONTEXT).unwrap();
            let (_, rest) = form.split_once(NEXT).unwrap();
            let got = without(title, &spec, None);
            assert_eq!(got, format!("{head}{left}{NEXT}{rest}"));
            assert!(got.contains("```pi-spec v1\n"), "{got}");
            assert!(got.contains("- `checked_div(1, 0)` is `None`\n"), "{got}");
            assert!(got.ends_with("## Later parts\n\n- Division of `u64`.\n"));
            assert_eq!(without(title, &got, None), got);
        }
    }

    #[test]
    fn a_descriptor_said_nowhere_else_stays_as_a_sentence() {
        let (title, spec) = read(FIRST);
        let spec = spec.replace(
            "Descriptor: A checked division (issue #24)",
            "Descriptor: Divide with care. Zero gives nothing.",
        );
        let got = without(title, &spec, None);
        let says = format!("{CONTEXT}\n\nDivide with care. Zero gives nothing.\n\n{NEXT}");
        assert!(got.contains(&says), "{got}");
        assert!(!got.contains("Type: feature"), "{got}");
    }

    #[test]
    fn an_inventory_of_nothing_leaves_with_the_form() {
        let spec = format!("{CONTEXT}\n\nDescriptor: Fast\nType: epic\n\n{INVENTORY}\n\n{COLD} (no prior context)\n\n{NEXT}\n\n- x\n\n## Acceptance criteria\n\n- fast");
        assert_eq!(
            without("EPIC: Fast", &spec, None),
            format!("{NEXT}\n\n- x\n\n## Acceptance criteria\n\n- fast")
        );
    }

    #[test]
    fn a_draft_of_another_form_is_left_alone_and_withheld() {
        let (title, spec) = read(FIRST);
        let criteria = spec.find("## Acceptance criteria").unwrap();
        let references = spec.find("## References").unwrap();
        for (what, other) in [
            ("no type", spec.replace("\nType: feature", "")),
            ("another heading", spec.replace(CONTEXT, "## Context")),
            (
                "prose in the inventory",
                spec.replace(INVENTORY, &format!("{INVENTORY}\n\nA person wrote this.")),
            ),
            ("another next section", spec.replace(NEXT, "## Notes")),
            (
                "no criteria",
                format!("{}{}", &spec[..criteria], &spec[references..]),
            ),
            (
                "cut in the inventory",
                spec[..spec.find(NEXT).unwrap()].into(),
            ),
        ] {
            assert_ne!(other, spec, "{what}");
            assert_eq!(without(title, &other, None), other, "{what}");
            let turn = drafted(title, &other);
            assert_eq!(turn.options, 0, "{what}");
            assert!(turn.asked.starts_with(WITHHELD), "{what}: {}", turn.asked);
        }
    }

    /// The check still judges what is left.
    #[test]
    fn a_second_echo_of_the_context_is_still_withheld() {
        let (title, spec) = read(FIRST);
        let echoed = format!("{spec}\n- # A checked division [context param]\n");
        let Turn { options, asked, .. } = drafted(title, &echoed);
        assert_eq!(options, 0, "{asked}");
        assert!(asked.contains("echoes the planner's context"), "{asked}");
    }
}
