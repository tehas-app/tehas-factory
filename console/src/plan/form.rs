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
        // A sentence that reads as a fence would hold all that follows, the
        // request block too; a backslash keeps it a sentence.
        let escape = if tehas_core::plan::is_fence(asked) {
            "\\"
        } else {
            ""
        };
        out += &format!("{CONTEXT}\n\n{escape}{asked}\n\n");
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

    /// Every request, every plan and every place of the block in it, in
    /// fences of 4, 5 and 10 signs, backticks and tildes, LF, CRLF and lone
    /// CR: the placed block stays line for line and by its hash, the form
    /// around it is cut as with a plain line in its place, and the check says
    /// the same of both.
    #[test]
    fn a_placed_block_stays_whole_and_the_form_around_it_goes_as_before() {
        use tehas_core::plan::{checked, original_block, placed_lines, Handed};
        const MARK: &str = "@@THE BLOCK@@";
        let (title, plan) = read(FIRST);
        let (_, plan2) = read(SECOND);
        let inner_h = Handed::of(3, plan);
        let nested = format!(
            "Before.\n\n````pi-original v1 id={} sha256={}\n{plan}\n````\n\nAfter.",
            inner_h.id, inner_h.sha256
        );
        let requests: Vec<String> = vec![
            plan.into(),
            plan2.into(),
            plan.trim_end().into(),
            format!("\n\n{plan}\n\n"),
            nested,
            "## What I want\n\n- a\n- b".into(),
            "Plain words.".into(),
            String::new(),
            plan.replace('\n', "\r\n"),
            plan.replace('\n', "\r"),
            "a\u{0}b\n\u{0}\n## Technical context\n\n## Acceptance criteria\n\n- x".into(),
            format!("{CONTEXT}\n\nDescriptor: q\nType: t\n\n{INVENTORY}\n\n- none [x]\n\n{NEXT}"),
            "- a line [context param]\n- another [elsewhere]".into(),
        ];
        let noaims = plan
            .replace("## Acceptance criteria", "## Other")
            .replace("## Expected deliverable", "## Other2");
        let plans: Vec<String> = vec![
            plan.into(),
            plan2.into(),
            plan.trim_end().into(),
            noaims,
            "## Summary\n\nWords.\n\n## Acceptance criteria\n\n- x\n".into(),
            plan.replace("Type: feature", "Kind: feature"),
        ];
        let (mut n, mut placed, mut cut, mut refused, mut nohash) = (0, 0, 0, 0, 0);
        for r in &requests {
            let h = Handed::of(7, r);
            let lf = r.replace("\r\n", "\n").replace('\r', "\n");
            for p in &plans {
                let pl: Vec<&str> = p.split('\n').collect();
                for at in 0..=pl.len() {
                    for (fence, gap, crlf) in [
                        ("`````", "", 0),
                        ("``````````", "\n", 0),
                        ("~~~~", "", 0),
                        ("`````", "\n", 1),
                        ("`````", "", 2),
                        ("`````", "", 3),
                    ] {
                        let mut block = format!(
                            "{fence}pi-original v1 id={} sha256={}\n{lf}\n{fence}",
                            h.id, h.sha256
                        );
                        if crlf == 2 {
                            block = block.replace('\n', "\r\n");
                        }
                        if crlf == 3 {
                            block = block.replace('\n', "\r");
                        }
                        let put = |b: &str| {
                            let mut v: Vec<String> = pl.iter().map(|s| s.to_string()).collect();
                            v.insert(at, format!("{gap}{b}{gap}"));
                            let s = v.join("\n");
                            if crlf == 1 {
                                s.replace("\r\n", "\n").replace('\n', "\r\n")
                            } else {
                                s
                            }
                        };
                        let spec = put(&block);
                        n += 1;
                        let req = placed_lines(&spec, Some(&h));
                        let got = without(title, &spec, req);
                        let Some((o, c)) = req else {
                            nohash += 1;
                            let inside =
                                pl[..at].iter().filter(|l| l.starts_with("```")).count() % 2 == 1;
                            assert!(crlf == 3 || inside, "not placed: at {at} {fence} {spec:?}");
                            continue;
                        };
                        placed += 1;
                        // 1. the block, line for line and by its hash
                        let (o2, c2) = placed_lines(&got, Some(&h))
                            .unwrap_or_else(|| panic!("BLOCK LOST at {at} {got:?}"));
                        let (a, b): (Vec<&str>, Vec<&str>) =
                            (spec.lines().collect(), got.lines().collect());
                        assert_eq!(a[o..=c], b[o2..=c2], "BLOCK CHANGED");
                        if crlf == 0 {
                            assert!(got.contains(&block), "BYTES");
                        }
                        let k = original_block(&got).unwrap();
                        assert!(k.verified && k.text == lf, "HASH");
                        // 2. the rest, as the base cuts it with a plain line there
                        let base = without(title, &put(MARK), None);
                        let back = [&b[..o2], &[MARK], &b[c2 + 1..]].concat().join("\n");
                        let basel = base.lines().collect::<Vec<_>>().join("\n");
                        assert_eq!(back, basel, "CUT DIFFERS at {at}");
                        if got != spec && got.lines().count() != spec.lines().count() {
                            cut += 1;
                        }
                        // 3. the check says the same of both
                        let x = checked(&json!({"title": title, "spec": got, "handed": h}));
                        let y = checked(&json!({"title": title, "spec": base.replace(MARK, "")}));
                        assert_eq!(x.is_ok(), y.is_ok(), "CHECK DIFFERS at {at}: {got}");
                        let form_left = b[..o2]
                            .iter()
                            .chain(&b[c2 + 1..])
                            .any(|l| l.starts_with(INVENTORY));
                        let gone = p.contains("Kind: feature") || p.contains("## Other2");
                        if gone && form_left {
                            assert!(x.is_err(), "FORM OFFERED at {at}: {got}");
                        }
                        if x.is_err() {
                            refused += 1;
                        }
                    }
                }
            }
        }
        assert!(
            cut > 500 && refused > 500 && placed > 5000,
            "bodies {n} placed {placed} cut {cut} refused {refused} not-a-block {nohash}"
        );
    }

    /// Through the real offer and the real write: where the block stands
    /// outside a fence, a plan offered is written with the block whole and
    /// none of the form, and a plan withheld is not written.
    #[test]
    fn the_offer_and_the_write_keep_the_placed_block() {
        use super::super::turn;
        use tehas_core::plan::{original_block, Handed};
        let (title, plan) = read(FIRST);
        let h = Handed::of(7, plan);
        let (mut offered, mut withheld) = (0, 0);
        let pl: Vec<&str> = plan.split('\n').collect();
        for at in 0..=pl.len() {
            if pl[..at].iter().filter(|l| l.starts_with("```")).count() % 2 == 1 {
                continue;
            }
            let mut v = pl.clone();
            let block = format!(
                "`````pi-original v1 id={} sha256={}\n{plan}\n`````",
                h.id, h.sha256
            );
            v.insert(at, &block);
            let spec = v.join("\n");
            let keep = TestDir::new("rd-form");
            turn::note_handed(keep.to_str().unwrap(), Some(&h)).unwrap();
            let doc = json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []})
                .to_string();
            let out: Value =
                serde_json::from_str(&outcome(12, "abc", &keep, &doc).unwrap()).unwrap();
            let was = json!({"title": "A checked division", "body": plan}).to_string();
            let up: Value = serde_json::from_str(&update("abc", &keep, &was).unwrap()).unwrap();
            let yes = !out["question"]["options"].as_array().unwrap().is_empty();
            assert_eq!(yes, up["update"]["body"].is_string(), "at {at}");
            if yes {
                offered += 1;
                let b = up["update"]["body"].as_str().unwrap();
                let o = original_block(b).unwrap();
                assert!(o.verified && b.contains(&block), "at {at}");
                assert!(
                    !b.replace(&block, "").contains(INVENTORY),
                    "FORM OFFERED at {at}"
                );
            } else {
                withheld += 1;
            }
        }
        assert!(
            offered > 0 && withheld > 0,
            "offered {offered} withheld {withheld}"
        );
    }

    /// A descriptor sentence that reads as a fence, as of an issue titled
    /// `~~~ ...`, stays a sentence: as a fence of its own it would hold the
    /// rest of the plan, the request block with it, and the block would be
    /// checked as the planner's words.
    #[test]
    fn a_descriptor_that_reads_as_a_fence_holds_no_block_after_it() {
        use super::super::turn;
        use tehas_core::plan::{placed_lines, Handed};
        let (title, plan) = read(FIRST);
        let h = Handed::of(7, plan);
        let block = format!(
            "`````pi-original v1 id={} sha256={}\n{plan}\n`````",
            h.id, h.sha256
        );
        for sentence in [
            "~~~ Divide with care",
            "```` Divide with care",
            "~~~~",
            "~~~",
        ] {
            let spec = plan
                .replace(
                    "Descriptor: A checked division (issue #24)",
                    &format!("Descriptor: {sentence}"),
                )
                .replace(NEXT, &format!("{NEXT}\n\n{block}"));
            let request = placed_lines(&spec, Some(&h));
            assert!(request.is_some(), "{sentence}");
            let got = without(title, &spec, request);
            assert!(
                placed_lines(&got, Some(&h)).is_some(),
                "the block is held in a fence: {got}"
            );
            assert!(
                got.contains(&format!("{CONTEXT}\n\n\\{sentence}\n\n")),
                "{got}"
            );
            // The walk does hold it after the bare sentence.
            let bare = got.replace(&format!("\\{sentence}"), sentence);
            assert!(placed_lines(&bare, Some(&h)).is_none(), "{sentence}");

            let keep = TestDir::new("plan-form");
            turn::note_handed(keep.to_str().unwrap(), Some(&h)).unwrap();
            let doc = json!({"text": "Drafted.", "title": title, "spec": spec, "questions": []});
            let out: Value =
                serde_json::from_str(&outcome(12, "abc", &keep, &doc.to_string()).unwrap())
                    .unwrap();
            let options = out["question"]["options"].as_array().unwrap().len();
            assert_eq!(options, 1, "{sentence}: {}", out["question"]["question"]);
            let was = json!({"title": "A checked division", "body": plan}).to_string();
            let up: Value = serde_json::from_str(&update("abc", &keep, &was).unwrap()).unwrap();
            let body = up["update"]["body"].as_str().unwrap();
            assert!(body.contains(&block), "{sentence}: {body}");
        }
    }
}
