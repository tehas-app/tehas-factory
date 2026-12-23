//! `tehasbot preview`: the notice when GitHub does not answer or take it,
//! and when there is no preview. A run that stops before it reaches GitHub,
//! and a host with no console, are in console/tests/preview_early.rs. The
//! host answers the code-host reads over the operator's socket, from the
//! ports' fake world: an answer that is no pull request is a fault of the
//! site, and a write GitHub does not take is a fault on the write. Run as a
//! host runs it, on the stubs of console/tests/preview/. Moved from
//! test/preview_notice_errors_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;
use tehas_ports::fake::{CodeHostOp, Fault, Op};
use tehas_ports::{At, Pool};

/// The read of one pull request is the call after the list; a fault armed
/// `after(1)` hits that read and leaves the list answering.
fn list_op() -> Op {
    Op::CodeHost(CodeHostOp::Changes)
}

fn an_answer_about_the_pull_request_that_is_not_one_writes_nothing(odd: &str) {
    // The old fixtures wrote this number's answer as odd JSON of each
    // shape; the port's answer is the one the site gives for all of them:
    // a fault whose word is `Unread`.
    let _ = odd;
    let w = served("odd-answer");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    let r = s_run_with(&w, "", |f| f.on(list_op(), Fault::Malformed).after(1));
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert!(s_writes(&w).is_empty());
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
    has(
        &r.out,
        "#12: the answer about this pull request was not understood",
    );
    s_run(&w, "");
    assert_eq!(s_writes_lines(&w), 1);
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

// The old rate-limit file failed the read of that pull request alone with
// the site's budget answer; at the port the same is a Spent fault on that
// one call.
#[test]
fn a_pull_request_github_does_not_answer_about_gets_no_notice_and_is_asked_again() {
    let w = served("no-answer-about");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    let r = s_run_with(&w, "", |f| {
        f.on(
            list_op(),
            Fault::Spent {
                pool: Pool::Calls,
                until: At::new(1),
            },
        )
        .after(1)
    });
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert!(s_writes(&w).is_empty());
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
    has(
        &r.out,
        "#12: the description could not be read (the budget is spent until later), tried again at the next run",
    );
    s_run(&w, "");
    assert_eq!(s_writes_lines(&w), 1);
}

// The world forgets the number while the run reads: the list still holds
// it, and the question finds nothing.
#[test]
fn a_pull_request_github_does_not_show_gets_no_notice_and_is_asked_again() {
    let w = served("not-shown");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    let world = s_world(&w);
    let r = s_run_with(&w, "", move |f| {
        let world = world.clone();
        f.when(list_op(), 2, move |_| {
            world.remove_change(12);
        })
    });
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert!(s_writes(&w).is_empty());
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
    has(
        &r.out,
        "#12: the description could not be read (not found, or not visible to this actor), tried again at the next run",
    );
}

#[test]
fn unable_to_create_for_a_full_disk_is_said_once_with_the_figures() {
    let w = served("full-disk");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    put(&w, "free", "1048576\n");
    s_run(&w, "");
    s_run(&w, "");
    assert_eq!(s_writes_lines(&w), 1);
    has(&s_told(&w, 12), "Unable to create a preview");
    has(&s_told(&w, 12), "1.0 GB is free and 5.0 GB is needed");
}

#[test]
fn unable_to_create_for_a_failed_build_is_said() {
    let w = served("build-fails");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    touch(&w, "build-fails");
    s_run(&w, "");
    has(&s_told(&w, 12), "Unable to create a preview");
    has(&s_told(&w, 12), "The build failed");
}

#[test]
fn no_recipe_and_over_the_limit_add_nothing_to_a_description_that_has_no_notice() {
    let w = served("no-notice-for-none");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=1",
    ]);
    let a = s_commit_as(&w, "feature", "none");
    let b = s_commit(&w, "other");
    s_pull(&w, 13, &b);
    s_pull(&w, 12, &a);
    s_run(&w, "");
    assert_eq!(
        format!("{} {}", state_of(&w, "13"), state_of(&w, "12")),
        "serving over-limit"
    );
    assert!(s_writes(&w).iter().all(|(n, _)| *n != 12));
    s_rm_writes(&w);
    s_list(&w, &[(12, &a)]);
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "no-recipe");
    assert!(s_writes(&w).is_empty());
    // Asked once for the commit and state, not at every run.
    s_run(&w, "");
    assert_eq!(s_list_calls(&w).saturating_sub(1), 0);
}

#[test]
fn a_serving_preview_that_goes_over_the_limit_has_its_notice_say_there_is_none() {
    let w = served("over-the-limit");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=1",
    ]);
    let a = s_commit(&w, "one");
    let b = s_commit(&w, "two");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    has(&s_told(&w, 12), "<!-- tehas-preview -->");
    has(&s_told(&w, 12), "https://uat-12.example.org/");
    // Pull 13 carries #12's notice as its description, as the shell's global
    // desc did: writing #13's own notice overwrites a block that gives
    // another pull request's address.
    let said = s_told(&w, 12);
    s_rm_writes(&w);
    s_pull_when(&w, 13, &b, &said, WHEN);
    s_pull_when(&w, 12, &a, &said, WHEN);
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "over-limit");
    assert_eq!(s_writes_lines(&w), 2);
    let told = s_told(&w, 12);
    has(&told, "<!-- tehas-preview -->");
    has(
        &told,
        &format!(
            "There is no preview of `{}`. More than 1 pull requests are open.",
            &a[..7]
        ),
    );
    lacks(&told, "https://uat-12.example.org/");
    lacks(&told, "Unable to create");
    assert_eq!(
        s_told(&w, 12),
        format!(
            "{}\n\n{SAID}",
            block(&format!(
                "There is no preview of `{}`. More than 1 pull requests are open.",
                &a[..7]
            ))
        )
    );
    // Once, not at every run.
    s_rm_writes(&w);
    s_run(&w, "");
    assert!(s_writes(&w).is_empty());
}

#[test]
fn a_serving_preview_whose_new_commit_has_no_recipe_has_its_notice_say_there_is_none() {
    let w = served("new-commit-no-recipe");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    let desc = s_told(&w, 12);
    s_rm_writes(&w);
    let a2 = s_commit_as(&w, "feature", "none");
    s_pull_when(&w, 12, &a2, &desc, WHEN);
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "no-recipe");
    assert_eq!(s_writes_lines(&w), 1);
    let told = s_told(&w, 12);
    has(
        &told,
        &format!(
            "There is no preview of `{}`. The commit has no preview/Dockerfile.",
            &a2[..7]
        ),
    );
    lacks(&told, "https://uat-12.example.org/");
    assert_eq!(
        s_told(&w, 12),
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
    let w = served("gone-refused");
    let desc = "Keep this.\n<!-- /tehas-preview -->";
    let a = s_commit_as(&w, "feature", "none");
    s_pull_when(&w, 12, &a, desc, WHEN);
    let r = s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "no-recipe");
    assert!(s_writes(&w).is_empty());
    has(&notice_record(&w, "12"), &format!("{a} no-recipe refused"));
    has(&r.out, LEFT_ALONE);
}

// The old fixture made the write itself fail; at the port the site fails
// the write and leaves the description as it was.
#[test]
fn a_notice_github_did_not_take_is_tried_again_at_the_next_run() {
    let w = served("write-fails-once");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    let r = s_run_with(&w, "", |f| {
        f.on(
            Op::CodeHost(CodeHostOp::EditChange),
            Fault::Server { applied: false },
        )
    });
    assert_eq!(state_of(&w, "12"), "serving");
    assert!(s_writes(&w).is_empty());
    assert_eq!(
        notice_record(&w, "12"),
        format!("{a} serving failed 1 {WHEN}")
    );
    has(
        &r.out,
        "#12: the notice was not written, tried again at the next run",
    );
    s_run(&w, "");
    assert_eq!(s_writes_lines(&w), 1);
    assert_eq!(s_writes(&w).last().unwrap().0, 12);
    assert_eq!(
        notice_record(&w, "12"),
        format!("{a} serving said 0 {WHEN}")
    );
}

#[test]
fn three_writes_github_did_not_take_are_enough_for_that_commit_and_state() {
    let w = served("write-fails-thrice");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    let fails = |f: tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>| {
        f.on(
            Op::CodeHost(CodeHostOp::EditChange),
            Fault::Server { applied: false },
        )
    };
    s_run_with(&w, "", fails);
    s_run_with(&w, "", fails);
    let r = s_run_with(&w, "", fails);
    // Three runs each had their write refused, and this run's write is the
    // third the site refused.
    assert_eq!(s_calls(&w, Op::CodeHost(CodeHostOp::EditChange)), 1);
    assert_eq!(
        notice_record(&w, "12"),
        format!("{a} serving gaveup 3 {WHEN}")
    );
    // The line about it is said once, with the third write GitHub did not
    // take.
    assert_eq!(grep_c(&r.out, "the notice was not written three times"), 1);
    // Runs after that ask GitHub for the description no more than they
    // write, and say nothing: a stuck pull request does not fill the log
    // every five minutes.
    for _ in 4..=6 {
        s_rm_writes(&w);
        let r = s_run(&w, "");
        assert!(s_writes(&w).is_empty());
        assert_eq!(s_list_calls(&w).saturating_sub(1), 0);
        assert_eq!(grep_c(&r.out, "the notice was not written"), 0);
    }
}

// What GitHub says about the pull request at the moment of the edit counts,
// not only the list the run was given: one closed between the list and the
// read keeps its description. The list still answers it open; the world
// closes it just before the read asks.
#[test]
fn a_pull_request_merged_between_the_list_and_the_read_gets_no_notice() {
    let w = served("merged-between");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    let world = s_world(&w);
    let r = s_run_with(&w, "", move |f| {
        let world = world.clone();
        f.when(list_op(), 2, move |_| {
            world.close_change(12);
        })
    });
    assert_eq!(state_of(&w, "12"), "serving");
    assert!(s_writes(&w).is_empty());
    has(
        &r.out,
        "#12: the pull request is no longer open, nothing was written",
    );
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 1);
}

#[test]
fn a_container_that_never_starts_is_said_once_not_at_every_retry() {
    let w = served("never-starts-once");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    touch(&w, "run-fails");
    s_run(&w, "");
    s_run(&w, "");
    s_run(&w, "");
    assert_eq!(s_writes_lines(&w), 1);
    has(&s_told(&w, 12), "Unable to create a preview");
}
