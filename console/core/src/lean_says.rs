//! What the lean driver cannot deliver of a `pi-spec v1` block, said while a
//! person can still change the text: under a drafted plan, and with the start
//! of a cycle. It only says: no start is refused for it, and the fields stay
//! pi-rukas's to judge.

use crate::plan::{spec_text, text_of};
use serde_json::Value;

/// What stands in for [`warning`] where there is no room for its lines. The
/// comment of a cycle's start has room for them.
pub const SHORT: &str = "The lean driver cannot deliver all of the `pi-spec v1` block as it is written. The comment of a cycle's start says what.";

/// The most lines one block gets; the rest are counted.
const MOST_LINES: usize = 5;
/// The most characters of a criterion's id that are repeated.
const ID_MAX: usize = 8;

/// What a person reads of the block in `body`: a sentence and a line for each
/// criterion and the size where there is something to say, or nothing. Of the
/// block it repeats only ids of plain characters, so none of its markup
/// reaches a comment; the writer masks it.
pub fn warning(body: &str) -> Option<String> {
    let spec: Value = serde_json::from_str(&spec_text(body)?).ok()?;
    let mut lines = Vec::new();
    // First, so the count of lines never leaves it out.
    if spec.get("size").and_then(Value::as_str) == Some("L") {
        lines.push(
            "- The size is `L`, too large for one run: the driver refuses it. Split the issue."
                .to_string(),
        );
    }
    let criteria = spec.get("criteria").and_then(Value::as_array);
    for (i, c) in criteria.into_iter().flatten().enumerate() {
        if c.get("verify").and_then(Value::as_str) == Some("manual") {
            lines.push(format!("- {} is `manual`: the run cannot check it, so the pull request stays a draft. Write `test`, or `command` with the command that checks it.", id_of(&text_of(c.get("id")), i + 1)));
        }
    }
    if lines.is_empty() {
        return None;
    }
    let left = lines.len().saturating_sub(MOST_LINES);
    lines.truncate(MOST_LINES);
    if left > 0 {
        lines.push(format!("- And {left} more of this kind."));
    }
    Some(format!(
        "The lean driver cannot deliver all of the `pi-spec v1` block as it is written:\n\n{}",
        lines.join("\n")
    ))
}

/// The criterion's id where it is one word of letters and digits, else its
/// place in the list.
fn id_of(id: &str, nth: usize) -> String {
    let plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if plain && id.len() <= ID_MAX {
        id.to_string()
    } else {
        format!("Criterion {nth}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block(spec: impl std::fmt::Display) -> String {
        format!("Why.\n\n```pi-spec v1\n{spec}\n```\n")
    }

    /// pi-rukas keeps the test files that a run writes from 3.3 on.
    #[test]
    fn a_test_in_a_tests_folder_is_nothing_to_say() {
        let spec = json!({
            "criteria": [
                {"id": "AC1", "text": "A test in console/adapter/tests/adapter_host_laws.rs shows it.", "verify": "test"},
                {"id": "AC2", "text": "A test in the tests folder shows it.", "verify": "test"}
            ],
            "scope": {"paths": ["console/adapter/tests/adapter_host_laws.rs", "test/"]},
            "size": "S"
        });
        assert_eq!(warning(&block(spec)), None);
    }

    #[test]
    fn a_criterion_nobody_can_check_and_a_size_too_large_are_named() {
        let said = warning(&block(json!({
            "criteria": [{"id": "AC1", "text": "It looks right.", "verify": "manual"}],
            "size": "L"
        })))
        .unwrap();
        assert!(
            said.contains(
                "- AC1 is `manual`: the run cannot check it, so the pull request stays a draft."
            ),
            "{said}"
        );
        assert!(
            said.contains(
                "- The size is `L`, too large for one run: the driver refuses it. Split the issue."
            ),
            "{said}"
        );
    }

    #[test]
    fn a_size_too_large_is_said_however_many_criteria_are_named() {
        let c = json!({"id": "AC1", "text": "It looks right.", "verify": "manual"});
        let said = warning(&block(json!({"criteria": vec![c; 9], "size": "L"}))).unwrap();
        assert!(said.contains("\n\n- The size is `L`"), "{said}");
        assert!(said.ends_with("- And 5 more of this kind."), "{said}");
    }

    #[test]
    fn a_body_with_no_block_or_a_block_of_another_shape_says_nothing() {
        for body in [
            "It looks right, `manual`.".to_string(),
            block(json!([1, 2])),
            block(json!("x")),
            block(json!({"criteria": {"a": 1}, "scope": [], "size": 3})),
            block(json!({"criteria": [null, 4, {"verify": 5}]})),
        ] {
            assert_eq!(warning(&body), None, "{body}");
        }
    }

    #[test]
    fn a_hostile_block_reaches_no_reader() {
        for id in [
            "<!-- a:mark -->",
            "@alice",
            "```",
            "a\u{202e}b",
            "[x](y)",
            "ABCDEFGHI",
        ] {
            let c = json!({"id": id, "text": format!("{id} shows it."), "verify": "manual"});
            let said = warning(&block(json!({"criteria": [c]}))).unwrap();
            assert!(said.contains("\n\n- Criterion 1 is `manual`: "), "{said}");
            assert!(!said.contains(id), "{id}: {said}");
        }
        // However many criteria, the lines stay few.
        let c = json!({"id": "AC1", "text": "x".repeat(9_000), "verify": "manual"});
        let said = warning(&block(json!({"criteria": vec![c; 400]}))).unwrap();
        assert!(said.chars().count() < 2_500, "{}", said.chars().count());
        assert!(said.ends_with("- And 395 more of this kind."), "{said}");
    }
}
