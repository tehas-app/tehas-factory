//! Planning sessions: how they start, what their briefs say, and the labels
//! that ask for them.

mod common;

use common::*;
use std::fs;

fn lib_text(name: &str) -> String {
    fs::read_to_string(root().join("lib").join(name)).unwrap()
}

#[test]
fn the_issue_brief_which_every_session_is_given_asks_for_a_plan_grounded_in_the_code_with_exact_paths(
) {
    let text = lib_text("issue-brief.md");
    let brief = text.replace('\n', " ");
    has(&brief, "Ground it in the code first");
    has(&brief, "[paths: `a`, `b`]");
    has(&brief, "`.github/` or `.pi/`");
    has(
        &brief,
        "Classify the plan in its title, as a conventional-commit type",
    );
    has(&brief, "Keep a type the    request's title already has.");
    has(&brief, "no inventory of the request");
    // It asks for no test the lean driver takes back.
    has(&brief, "So ask for      no test there");
    assert!(!brief.contains("naming the test file"));
    assert!(text.len() < 4000, "{}", text.len());
}
