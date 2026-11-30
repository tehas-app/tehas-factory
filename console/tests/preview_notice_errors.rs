//! `tehasbot preview`: the notice when GitHub does not answer or take it,
//! and when there is no preview. A run that stops before it reaches GitHub,
//! and a host with no console, are in console/tests/preview_early.rs. Run
//! as a host runs it, on the stubs of console/tests/preview/. Moved from
//! test/preview_notice_errors_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;

const SAID: &str = "What the change does.";

fn an_answer_about_the_pull_request_that_is_not_one_writes_nothing(odd: &str) {
    let w = host("odd-answer");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    put(&w, "pull-12.json", &format!("{odd}\n"));
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
    has(
        &r.out,
        "#12: the answer about this pull request was not understood",
    );
    pulls(&w, &[&pull(&w, 12, &a)]);
    rm_writes(&w);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(&writes(&w), "api -X PATCH repos/acme/widget/pulls/12");
}

cases!(an_answer_about_the_pull_request_that_is_not_one_writes_nothing {
    an_empty_object_answers_about_the_pull_request_that_is_not_one: "{}";
    an_answer_with_no_title_and_an_odd_number: "{\"number\":13,\"body\":\"x\"}";
    an_answer_with_a_description_that_is_a_number: "{\"number\":12,\"body\":7}";
    an_answer_that_is_an_array: "[]";
    an_answer_that_is_a_word: "\"acme/widget\"";
    an_answer_that_is_no_json_at_all: "not json";
    an_answer_that_is_nothing: "";
});

#[test]
fn a_pull_request_github_does_not_answer_about_gets_no_notice_and_is_asked_again() {
    let w = host("no-answer-about");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    touch(&w, "pull-12.rc");
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
    has(
        &r.out,
        "#12: the description could not be read (the budget is spent until later), tried again at the next run",
    );
    unput(&w, "pull-12.rc");
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
}

#[test]
fn a_pull_request_github_does_not_show_gets_no_notice_and_is_asked_again() {
    let w = host("not-shown");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    unput(&w, "pull-12.json");
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
    has(
        &r.out,
        "#12: the description could not be read (not found, or not visible to this actor), tried again at the next run",
    );
}

#[test]
fn unable_to_create_for_a_full_disk_is_said_once_with_the_figures() {
    let w = host("full-disk");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    put(&w, "free", "1048576\n");
    preview(&w, "");
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(&writes(&w), "Unable to create a preview");
    has(&writes(&w), "1.0 GB is free and 5.0 GB is needed");
}

#[test]
fn unable_to_create_for_a_failed_build_is_said() {
    let w = host("build-fails");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    touch(&w, "build-fails");
    preview(&w, "");
    has(&writes(&w), "Unable to create a preview");
    has(&writes(&w), "The build failed");
}

#[test]
fn no_recipe_and_over_the_limit_add_nothing_to_a_description_that_has_no_notice() {
    let w = host("no-notice-for-none");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=1",
    ]);
    let a = commit_as(&w, "feature", "none");
    let b = commit(&w, "other");
    pulls(&w, &[&pull(&w, 13, &b), &pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(
        format!("{} {}", state_of(&w, "13"), state_of(&w, "12")),
        "serving over-limit"
    );
    assert_eq!(grep_c(&writes(&w), "PATCH repos/acme/widget/pulls/12"), 0);
    rm_writes(&w);
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "no-recipe");
    assert_eq!(writes(&w), "");
    // Asked once for the commit and state, not at every run.
    rm_gh_calls(&w);
    preview(&w, "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        0
    );
}

#[test]
fn a_serving_preview_that_goes_over_the_limit_has_its_notice_say_there_is_none() {
    let w = host("over-the-limit");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=1",
    ]);
    let a = commit(&w, "one");
    let b = commit(&w, "two");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    let wr = writes(&w);
    has(
        &wr,
        "api -X PATCH repos/acme/widget/pulls/12 -f body=<!-- tehas-preview -->",
    );
    has(&wr, "https://uat-12.example.org/");
    rm_writes(&w);
    pulls(
        &w,
        &[
            &pull(&w, 13, &b),
            &pull_time(&w, 12, &a, "acme/widget", "MEMBER", &told(&w, "12"), WHEN),
        ],
    );
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "over-limit");
    assert_eq!(writes_lines(&w), "2");
    let said = writes(&w)
        .lines()
        .filter(|l| l.contains(&a[..7]))
        .collect::<Vec<&str>>()
        .join("\n");
    has(&said, "api -X PATCH repos/acme/widget/pulls/12");
    has(&said, "<!-- tehas-preview -->");
    has(
        &said,
        &format!(
            "There is no preview of `{}`. More than 1 pull requests are open.",
            &a[..7]
        ),
    );
    lacks(&said, "https://uat-12.example.org/");
    lacks(&said, "Unable to create");
    assert_eq!(
        told(&w, "12"),
        format!(
            "{}\n\n{SAID}",
            block(&format!(
                "There is no preview of `{}`. More than 1 pull requests are open.",
                &a[..7]
            ))
        )
    );
    // Once, not at every run.
    rm_writes(&w);
    preview(&w, "");
    assert_eq!(writes(&w), "");
}

#[test]
fn a_serving_preview_whose_new_commit_has_no_recipe_has_its_notice_say_there_is_none() {
    let w = host("new-commit-no-recipe");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    rm_writes(&w);
    let desc = told(&w, "12");
    let a2 = commit_as(&w, "feature", "none");
    pulls(
        &w,
        &[&pull_time(
            &w,
            12,
            &a2,
            "acme/widget",
            "MEMBER",
            &desc,
            WHEN,
        )],
    );
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "no-recipe");
    assert_eq!(writes_lines(&w), "1");
    let wr = writes(&w);
    has(&wr, "api -X PATCH repos/acme/widget/pulls/12");
    has(
        &wr,
        &format!(
            "There is no preview of `{}`. The commit has no preview/Dockerfile.",
            &a2[..7]
        ),
    );
    lacks(&wr, "https://uat-12.example.org/");
    assert_eq!(
        told(&w, "12"),
        format!(
            "{}\n\n{SAID}",
            block(&format!(
                "There is no preview of `{}`. The commit has no preview/Dockerfile.",
                &a2[..7]
            ))
        )
    );
}

#[test]
fn a_preview_that_goes_leaves_a_description_with_a_marker_line_of_its_own_alone() {
    let w = host("gone-refused");
    let desc = "Keep this.\n<!-- /tehas-preview -->";
    let a = commit_as(&w, "feature", "none");
    pulls(
        &w,
        &[&pull_time(&w, 12, &a, "acme/widget", "MEMBER", desc, WHEN)],
    );
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "12"), "no-recipe");
    assert_eq!(writes(&w), "");
    has(
        &cat(&pdir(&w).join("12").join(".notice")),
        &format!("{a} no-recipe refused"),
    );
    has(
        &r.out,
        "#12: the description has a preview notice that is not this one, left alone",
    );
}

#[test]
fn a_notice_github_did_not_take_is_tried_again_at_the_next_run() {
    let w = host("write-fails-once");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    touch(&w, "write-fails");
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving failed 1 {WHEN}")
    );
    has(
        &r.out,
        "#12: the notice was not written, tried again at the next run",
    );
    unput(&w, "write-fails");
    rm_writes(&w);
    preview(&w, "");
    has(&writes(&w), "api -X PATCH repos/acme/widget/pulls/12");
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving said 0 {WHEN}")
    );
}

#[test]
fn three_writes_github_did_not_take_are_enough_for_that_commit_and_state() {
    let w = host("write-fails-thrice");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    touch(&w, "write-fails");
    preview(&w, "");
    preview(&w, "");
    let r = preview(&w, "");
    assert_eq!(
        grep_c(&gh_calls(&w), "api -X PATCH repos/acme/widget/pulls/12"),
        3
    );
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving gaveup 3 {WHEN}")
    );
    // The line about it is said once, with the third write GitHub did not
    // take.
    assert_eq!(grep_c(&r.out, "the notice was not written three times"), 1);
    // Runs after that ask GitHub for the description no more than they
    // write, and say nothing: a stuck pull request does not fill the log
    // every five minutes.
    for _ in 4..=6 {
        rm_gh_calls(&w);
        rm_writes(&w);
        let r = preview(&w, "");
        assert_eq!(writes(&w), "");
        assert_eq!(
            grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
            0
        );
        assert_eq!(grep_c(&r.out, "the notice was not written"), 0);
    }
}

// What GitHub says about the pull request at the moment of the edit counts,
// not only the list the run was given: one merged in between keeps its
// description.
#[test]
fn a_pull_request_merged_between_the_list_and_the_read_gets_no_notice() {
    let w = host("merged-between");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    close(&w, 12);
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    has(
        &r.out,
        "#12: the pull request is no longer open, nothing was written",
    );
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 1);
}

#[test]
fn a_container_that_never_starts_is_said_once_not_at_every_retry() {
    let w = host("never-starts-once");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    touch(&w, "run-fails");
    preview(&w, "");
    preview(&w, "");
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(&writes(&w), "Unable to create a preview");
}
