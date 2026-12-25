//! `tehasbot preview`: forks and who opened a pull request, and reading the
//! whole of the open pull requests. The host answers the code-host reads
//! over the operator's socket, from the ports' fake world. Run as a host
//! runs it, on the stubs of console/tests/preview/. Moved from
//! test/preview_authors_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;
use tehas_ports::fake::{CodeHostOp, Fault, Op};
use tehas_ports::Relation;

#[test]
fn a_pull_request_from_a_fork_is_never_built() {
    let w = served("fork");
    let a = commit(&w, "feature");
    s_pull_who(&w, 13, &a, "stranger/widget", "MEMBER", false);
    let r = s_run(&w, "");
    assert_eq!(builds(&w), 0);
    assert_eq!(runs(&w), 0);
    assert_eq!(count(&pdir(&w), "13"), 0);
    has(&r.out, "1 pull request from elsewhere, not built");
}

// The port answers a head that is no branch of the repository as a fork's
// head: the old null head repository is the same answer at the seam.
#[test]
fn a_pull_request_whose_head_repository_is_gone_is_never_built() {
    let w = served("head-gone");
    let a = commit(&w, "feature");
    s_pull_who(&w, 14, &a, "", "MEMBER", false);
    s_run(&w, "");
    assert_eq!(builds(&w), 0);
}

// Anyone can open a pull request between two branches a public repository
// already has. Its head is in the repository, and it is not built.
fn opened_between_branches_is_never_built(who: &str) {
    let w = served("between-branches");
    let a = s_commit(&w, "feature");
    s_pull_who(&w, 16, &a, "acme/widget", who, true);
    let r = s_run(&w, "");
    rc(&r, 0);
    assert_eq!(builds(&w), 0);
    assert_eq!(runs(&w), 0);
    assert_eq!(count(&pdir(&w), "16"), 0);
    has(
        &r.out,
        "1 pull request opened by someone outside the repository, not built",
    );
    lacks(&r.out, "from elsewhere");
    assert!(s_writes(&w).is_empty());
}

cases!(opened_between_branches_is_never_built {
    a_pull_request_opened_by_none_between_branches_of_the_repository_is_never_built: "NONE";
    a_pull_request_opened_by_contributor_between_branches_of_the_repository_is_never_built: "CONTRIBUTOR";
    a_pull_request_opened_by_first_time_contributor_between_branches_of_the_repository_is_never_built: "FIRST_TIME_CONTRIBUTOR";
    a_pull_request_opened_by_first_timer_between_branches_of_the_repository_is_never_built: "FIRST_TIMER";
    a_pull_request_opened_by_mannequin_between_branches_of_the_repository_is_never_built: "MANNEQUIN";
    a_pull_request_opened_by_lowercase_member_between_branches_of_the_repository_is_never_built: "member";
    a_pull_request_opened_by_a_capitalised_owner_between_branches_of_the_repository_is_never_built: "Owner";
});

// A site that answers no author for a change makes the list one that does
// not say who opened each: nothing is built and nothing removed.
fn a_list_that_does_not_say_who_opened_it_builds_and_removes_nothing(_shape: &str) {
    let w = served("unclear");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_pull(&w, 16, &a);
    s_run(&w, "");
    assert_eq!(
        format!("{} {}", state_of(&w, "12"), state_of(&w, "16")),
        "serving serving"
    );
    let b = commit(&w, "other");
    s_listed(&w, 17, &b);
    s_pull_who(&w, 16, &a, "acme/widget", "", true);
    clear_calls(&w);
    let r = s_run(&w, "");
    rc(&r, 0);
    has(
        &r.out,
        "the list of open pull requests does not say who opened each; nothing was built or removed",
    );
    assert_eq!(builds(&w), 0);
    assert_eq!(grep_c(&docker(&w), "^rm "), 0);
    assert_eq!(
        format!("{} {}", state_of(&w, "12"), state_of(&w, "16")),
        "serving serving"
    );
    assert_eq!(count(&pdir(&w), "17"), 0);
    assert_eq!(
        jq_r(
            "(now - (.generatedAt | fromdateiso8601)) < 120",
            &previews_json(&w)
        ),
        "true"
    );
}

// A list that does not say who opened a pull request is not a clear answer.
// The sweep keeps on it, and so does the run: nothing is built and nothing
// that serves is removed. The shapes are the cases' names; the site's one
// answer for all of them is a change it gives no person for.
cases!(a_list_that_does_not_say_who_opened_it_builds_and_removes_nothing {
    a_list_that_deletes_the_association_builds_and_removes_nothing: "del";
    a_list_with_a_null_association_builds_and_removes_nothing: "null";
    a_list_with_the_association_as_a_list_builds_and_removes_nothing: "list";
    a_list_with_the_association_as_a_word_builds_and_removes_nothing: "true";
});

#[test]
fn a_fork_that_does_not_say_who_opened_it_stops_nothing() {
    let w = served("unclear-fork");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_pull_who(&w, 26, &a, "stranger/widget", "", false);
    let r = s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    lacks(&r.out, "does not say who");
}

fn a_pull_request_opened_by_one_of_ours_is_built(who: &str) {
    let w = served("one-of-ours");
    let a = s_commit(&w, "feature");
    s_pull_who(&w, 16, &a, "acme/widget", who, true);
    let r = s_run(&w, "");
    assert_eq!(state_of(&w, "16"), "serving");
    lacks(&r.out, "outside the repository");
}

cases!(a_pull_request_opened_by_one_of_ours_is_built {
    a_pull_request_opened_by_owner_is_built: "OWNER";
    a_pull_request_opened_by_member_is_built: "MEMBER";
    a_pull_request_opened_by_collaborator_is_built: "COLLABORATOR";
});

// The whole list is one answer of the port, whole or not at all: a hundred
// newer pull requests from forks come in it beside every one of ours, and
// none of ours is lost for being off the newest page.
#[test]
fn a_run_reads_every_page_of_open_pull_requests_not_the_newest_one_only() {
    let w = served("every-page");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_many(&w, 101, 100, "stranger/widget", "NONE");
    let r = s_run(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(runs(&w), 1);
    has(&r.out, "100 pull requests from elsewhere, not built");
    // One answer of the port is one call, not a page walk: the list once,
    // the one question of the single row's notice, and its re-read after
    // the write.
    assert_eq!(s_list_calls(&w), 3);
}

// A list past the bound the run asks with is no list at all. The old ten
// full pages and one more are a world of more changes than the bound.
#[test]
fn a_list_longer_than_the_run_reads_builds_and_removes_nothing() {
    let w = served("too-long");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    s_many(&w, 1001, 1001, "stranger/widget", "NONE");
    clear_calls(&w);
    let r = s_run(&w, "");
    rc(&r, 0);
    has(
        &r.out,
        "the list of open pull requests is too long to be read whole: nothing was built or removed",
    );
    assert_eq!(s_list_calls(&w), 1);
    assert_eq!(builds(&w), 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(container_of(&w, "12"), a);
    lacks(&r.out, "no longer open, removed");
    assert_eq!(
        jq_r(
            "(now - (.generatedAt | fromdateiso8601)) < 120",
            &previews_json(&w)
        ),
        "true"
    );
}

// A thousand open pull requests is the longest list the run reads: the
// answer was whole, and the run goes on with what it read.
#[test]
fn a_thousand_open_pull_requests_is_a_list_that_was_read() {
    let w = served("thousand");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_many(&w, 101, 999, "stranger/widget", "NONE");
    clear_calls(&w);
    let r = s_run(&w, "");
    rc(&r, 0);
    // The list once, the one question of the single row's notice, and its
    // re-read after the write: a whole answer, not a walk of eleven pages.
    assert_eq!(s_list_calls(&w), 3);
    lacks(&r.out, "too long to be read whole");
    has(&r.out, "999 pull requests from elsewhere, not built");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(runs(&w), 1);
}

#[test]
fn pull_requests_by_people_outside_the_repository_take_no_place_from_the_others() {
    let w = served("no-place");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=2",
    ]);
    let a = commit(&w, "one");
    let b = s_commit(&w, "two");
    s_pull_who(&w, 29, &a, "acme/widget", "NONE", false);
    s_pull_who(&w, 28, &a, "acme/widget", "NONE", false);
    s_pull_who(&w, 27, &a, "acme/widget", "CONTRIBUTOR", false);
    s_pull_who(&w, 26, &a, "stranger/widget", "NONE", false);
    s_pull(&w, 22, &b);
    s_pull_who(&w, 21, &b, "acme/widget", "COLLABORATOR", true);
    let r = s_run(&w, "");
    assert_eq!(
        format!("{} {}", state_of(&w, "22"), state_of(&w, "21")),
        "serving serving"
    );
    assert_eq!(runs(&w), 2);
    let left: usize = (26..=29).map(|n| count(&pdir(&w), &n.to_string())).sum();
    assert_eq!(left, 0);
    // A fork is counted as a fork, whoever opened it, and the rest in a line
    // of their own.
    has(&r.out, "1 pull request from elsewhere, not built");
    has(
        &r.out,
        "3 pull requests opened by someone outside the repository, not built",
    );
}

// The list is one answer, but the run still asks GitHub about a change it
// means to remove before it removes anything: a change closed between the
// list and the question is open again when the question is asked, and keeps
// its preview.
#[test]
fn a_pull_request_that_fell_between_two_pages_keeps_its_preview() {
    let w = served("between-pages");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    s_many(&w, 101, 100, "stranger/widget", "NONE");
    s_many(&w, 201, 40, "stranger/widget", "NONE");
    s_close(&w, 12);
    clear_calls(&w);
    let world = s_world(&w);
    let r = s_run_with(&w, "", move |f| {
        let world = world.clone();
        f.when(Op::CodeHost(CodeHostOp::Changes), 2, move |_| {
            world.reopen_change(12);
        })
    });
    rc(&r, 0);
    has(&r.out, "#12: open though the list did not say so, kept");
    lacks(&r.out, "no longer open, removed");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(container_of(&w, "12"), a);
    assert_eq!(count(&pdir(&w), "12"), 1);
    assert_eq!(count(&docker_fx(&w), "*-12"), 2);
}

// No answer about the change the run means to remove: it keeps. The old
// rate-limit file was the one read that asked about that pull request
// alone; at the port the same is a fault on that question.
#[test]
fn nothing_is_removed_when_github_does_not_answer_about_that_pull_request() {
    let w = served("no-answer");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    let b = s_commit(&w, "other");
    s_pull(&w, 13, &b);
    clear_calls(&w);
    s_close(&w, 12);
    let r = s_run_with(&w, "", |f| {
        f.on(Op::CodeHost(CodeHostOp::Changes), Fault::Unreachable)
            .after(1)
    });
    rc(&r, 0);
    has(&r.out, "#12: no answer from the adapter, kept");
    lacks(&r.out, "no longer open, removed");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(container_of(&w, "12"), a);
    assert_eq!(count(&docker_fx(&w), "*-12"), 2);
}

// A change that would answer twice in a page walk is one change of the
// port's one answer: counted once, it takes no place from another.
#[test]
fn a_pull_request_that_comes_back_on_two_pages_takes_no_place_from_another() {
    let w = served("back-twice");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=2",
    ]);
    let b = s_commit(&w, "two");
    // The list moved while it was read in the old shape: #12 answered twice.
    // One answer holds each change once, and #11 keeps its place under the
    // limit.
    s_many(&w, 101, 99, "stranger/widget", "NONE");
    s_pull(&w, 12, &s_commit(&w, "one"));
    s_pull(&w, 11, &b);
    clear_calls(&w);
    let r = s_run(&w, "");
    rc(&r, 0);
    assert_eq!(
        format!("{} {}", state_of(&w, "12"), state_of(&w, "11")),
        "serving serving"
    );
    assert_eq!(runs(&w), 2);
    lacks(&r.out, "over-limit");
    has(&r.out, "99 pull requests from elsewhere, not built");
}

#[test]
fn a_preview_whose_pull_request_turns_out_to_be_an_outsiders_is_removed_at_the_next_run() {
    let w = served("turned-outsider");
    let a = s_commit(&w, "feature");
    s_pull(&w, 16, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "16"), "serving");
    s_relation_to(&w, "p16", Relation::Outside);
    let r = s_run(&w, "");
    has(
        &r.out,
        "#16: it was not opened by someone of acme/widget, removed",
    );
    assert_eq!(count(&docker_fx(&w), "*-16"), 0);
    assert_eq!(count(&pdir(&w), "16"), 0);
}

// The head a law once wrote into the fixture as "main; id" cannot cross a
// typed port at all: the adapter's answer for an answer that does not
// parse is a fault, and a fault reads no list and builds nothing.
#[test]
fn a_head_that_is_not_a_commit_id_is_never_built() {
    let w = served("bad-head");
    s_pull_who(&w, 15, &"0".repeat(40), "acme/widget", "MEMBER", false);
    let r = s_run_with(&w, "", |f| {
        f.on(Op::CodeHost(CodeHostOp::Changes), Fault::Malformed)
    });
    rc(&r, 0);
    assert_eq!(builds(&w), 0);
    lacks(&r.out, "serving");
}
