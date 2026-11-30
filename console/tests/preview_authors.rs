//! `tehasbot preview`: forks and who opened a pull request, and reading
//! every page of the open pull requests. Run as a host runs it, on the
//! stubs of console/tests/preview/. Moved from test/preview_authors_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;

#[test]
fn a_pull_request_from_a_fork_is_never_built() {
    let w = host("fork");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_repo(&w, 13, &a, "stranger/widget", "MEMBER")]);
    let r = preview(&w, "");
    assert_eq!(builds(&w), 0);
    assert_eq!(runs(&w), 0);
    assert_eq!(count(&pdir(&w), "13"), 0);
    has(&r.out, "1 pull request from elsewhere, not built");
}

#[test]
fn a_pull_request_whose_head_repository_is_gone_is_never_built() {
    let w = host("head-gone");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_repo(&w, 14, &a, "", "MEMBER")]);
    preview(&w, "");
    assert_eq!(builds(&w), 0);
}

// Anyone can open a pull request between two branches a public repository
// already has. Its head is in the repository, and it is not built.
fn opened_between_branches_is_never_built(who: &str) {
    let w = host("between-branches");
    let a = commit(&w, "feature");
    pulls(
        &w,
        &[&pull_repo(&w, 16, &a, "acme/widget", who)],
    );
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(builds(&w), 0);
    assert_eq!(runs(&w), 0);
    assert_eq!(count(&pdir(&w), "16"), 0);
    has(
        &r.out,
        "1 pull request opened by someone outside the repository, not built",
    );
    lacks(&r.out, "from elsewhere");
    assert_eq!(writes(&w), "");
}

cases!(opened_between_branches_is_never_built {
    a_pull_request_opened_by_none_between_branches_of_the_repository_is_never_built: "NONE";
    a_pull_request_opened_by_contributor_between_branches_of_the_repository_is_never_built: "CONTRIBUTOR";
    a_pull_request_opened_by_first_time_contributor_between_branches_of_the_repository_is_never_built: "FIRST_TIME_CONTRIBUTOR";
    a_pull_request_opened_by_first_timer_between_branches_of_the_repository_is_never_built: "FIRST_TIMER";
    a_pull_request_opened_by_mannequin_between_branches_of_the_repository_is_never_built: "MANNEQUIN";
    a_pull_request_opened_by_lowercase_member_between_branches_of_the_repository_is_never_built: "member";
    a_pull_request_opened_by_lowercase_owner_between_branches_of_the_repository_is_never_built: "Owner";
});

fn a_list_that_does_not_say_who_opened_it_builds_and_removes_nothing(shape: &str) {
    let w = host("unclear");
    let a = commit(&w, "feature");
    let p12 = pull(&w, 12, &a);
    let p16 = pull(&w, 16, &a);
    pulls(&w, &[&p12, &p16]);
    preview(&w, "");
    assert_eq!(
        format!("{} {}", state_of(&w, "12"), state_of(&w, "16")),
        "serving serving"
    );
    let b = commit(&w, "other");
    let p17 = pull(&w, 17, &b);
    let p16 = pull(&w, 16, &a);
    let shaped = jq_run(&["-c", shape], Some(&format!("{p16}\n")));
    pulls(&w, &[&p17, &shaped]);
    clear_calls(&w);
    let r = preview(&w, "");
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
// that serves is removed.
cases!(a_list_that_does_not_say_who_opened_it_builds_and_removes_nothing {
    a_list_that_delits_the_association_builds_and_removes_nothing: "del(.author_association)";
    a_list_with_a_null_association_builds_and_removes_nothing: ".author_association = null";
    a_list_with_the_association_as_a_list_builds_and_removes_nothing: ".author_association = [\"OWNER\"]";
    a_list_with_the_association_as_a_word_builds_and_removes_nothing: ".author_association = true";
});

#[test]
fn a_fork_that_does_not_say_who_opened_it_stops_nothing() {
    let w = host("unclear-fork");
    let a = commit(&w, "feature");
    pulls(
        &w,
        &[
            &pull(&w, 12, &a),
            &pull_repo(&w, 26, &a, "stranger/widget", ""),
        ],
    );
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    lacks(&r.out, "does not say who");
}

fn a_pull_request_opened_by_one_of_ours_is_built(who: &str) {
    let w = host("one-of-ours");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_repo(&w, 16, &a, "acme/widget", who)]);
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "16"), "serving");
    lacks(&r.out, "outside the repository");
}

cases!(a_pull_request_opened_by_one_of_ours_is_built {
    a_pull_request_opened_by_owner_is_built: "OWNER";
    a_pull_request_opened_by_member_is_built: "MEMBER";
    a_pull_request_opened_by_collaborator_is_built: "COLLABORATOR";
});

// The list is read in pages of 100. Only the newest page was asked for at
// first: a hundred newer pull requests from forks push every one of ours off
// it, and the run then finds none of them open and removes every preview.
#[test]
fn a_run_reads_every_page_of_open_pull_requests_not_the_newest_one_only() {
    let w = host("every-page");
    let a = commit(&w, "feature");
    pull(&w, 12, &a);
    page(&w, 1, &page_of(100, 101, "stranger/widget", "NONE"));
    let second = jq_file(&["-s", "."], ".", &fx_file(&w, "pull-12.json"));
    put(&w, "pulls-2.json", &format!("{second}\n"));
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(runs(&w), 1);
    has(&r.out, "100 pull requests from elsewhere, not built");
    assert_eq!(pages_read(&w), 2);
}

#[test]
fn a_list_longer_than_the_run_reads_builds_and_removes_nothing() {
    let w = host("too-long");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    for p in 1..=10 {
        page(
            &w,
            p,
            &page_of(100, 1001 + (p - 1) * 100, "stranger/widget", "NONE"),
        );
    }
    // The tenth page is full, so the run asks for one more to know where the
    // list ends. This one has a pull request in it: the list goes past what
    // was read.
    page(&w, 11, &page_of(30, 2001, "stranger/widget", "NONE"));
    clear_calls(&w);
    let r = preview(&w, "");
    rc(&r, 0);
    has(
        &r.out,
        "the open pull requests are more than 1000: the list was not read, nothing was built or removed",
    );
    assert_eq!(pages_read(&w), 11);
    assert_eq!(builds(&w), 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(cat(&fx_file(&w, "docker/container-12")), a);
    lacks(&r.out, "no longer open, removed");
    assert_eq!(
        jq_r(
            "(now - (.generatedAt | fromdateiso8601)) < 120",
            &previews_json(&w)
        ),
        "true"
    );
}

// A thousand open pull requests is the last list that fits in ten pages. The
// eleventh answer is empty, which is where GitHub ends: the list was read,
// and the run goes on with what it read.
#[test]
fn a_thousand_open_pull_requests_is_a_list_that_was_read() {
    let w = host("thousand");
    let a = commit(&w, "feature");
    let p12 = pull(&w, 12, &a);
    for p in 1..=9 {
        page(
            &w,
            p,
            &page_of(100, 101 + (p - 1) * 100, "stranger/widget", "NONE"),
        );
    }
    page_with(
        &w,
        10,
        &page_of(99, 1001, "stranger/widget", "NONE"),
        &[&p12],
    );
    clear_calls(&w);
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(pages_read(&w), 11);
    lacks(&r.out, "more than 1000");
    has(&r.out, "999 pull requests from elsewhere, not built");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(runs(&w), 1);
}

#[test]
fn pull_requests_by_people_outside_the_repository_take_no_place_from_the_others() {
    let w = host("no-place");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=2",
    ]);
    let a = commit(&w, "one");
    let b = commit(&w, "two");
    pulls(
        &w,
        &[
            &pull_repo(&w, 29, &a, "acme/widget", "NONE"),
            &pull_repo(&w, 28, &a, "acme/widget", "NONE"),
            &pull_repo(&w, 27, &b, "acme/widget", "CONTRIBUTOR"),
            &pull_repo(&w, 26, &a, "stranger/widget", "NONE"),
            &pull(&w, 22, &b),
            &pull_repo(&w, 21, &a, "acme/widget", "COLLABORATOR"),
        ],
    );
    let r = preview(&w, "");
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

// Each page is an answer of its own, taken at its own moment: a pull request
// can fall between two of them and be in neither. The run asks GitHub about
// one it means to remove before it removes anything.
#[test]
fn a_pull_request_that_fell_between_two_pages_keeps_its_preview() {
    let w = host("between-pages");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    page(&w, 1, &page_of(100, 101, "stranger/widget", "NONE"));
    page(&w, 2, &page_of(40, 201, "stranger/widget", "NONE"));
    clear_calls(&w);
    let r = preview(&w, "");
    rc(&r, 0);
    has(&r.out, "#12: open though the list did not say so, kept");
    lacks(&r.out, "no longer open, removed");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(cat(&fx_file(&w, "docker/container-12")), a);
    assert_eq!(count(&pdir(&w), "12"), 1);
    assert_eq!(count(&fx_file(&w, "docker"), "*-12"), 2);
}

#[test]
fn nothing_is_removed_when_github_does_not_answer_about_that_pull_request() {
    let w = host("no-answer");
    let a = commit(&w, "feature");
    let b = commit(&w, "other");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    pulls(&w, &[&pull(&w, 13, &b)]);
    touch(&w, "pull-12.rc");
    clear_calls(&w);
    let r = preview(&w, "");
    rc(&r, 0);
    has(&r.out, "#12: no answer from GitHub, kept");
    lacks(&r.out, "no longer open, removed");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(cat(&fx_file(&w, "docker/container-12")), a);
    assert_eq!(count(&fx_file(&w, "docker"), "*-12"), 2);
}

#[test]
fn a_pull_request_that_comes_back_on_two_pages_takes_no_place_from_another() {
    let w = host("back-twice");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=2",
    ]);
    let a = commit(&w, "one");
    let b = commit(&w, "two");
    // The list moves while it is read: #12 is at the end of page 1 and again
    // at the start of page 2. Counted twice it would push #11 over the limit.
    page_with(
        &w,
        1,
        &page_of(99, 101, "stranger/widget", "NONE"),
        &[&pull(&w, 12, &a)],
    );
    page_with(
        &w,
        2,
        "[]",
        &[&pull(&w, 12, &a), &pull(&w, 11, &b)],
    );
    clear_calls(&w);
    let r = preview(&w, "");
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
fn a_preview_whose_pull_request_turns_out_to_be_an_outsiders_is_removed_at_the_next_run()
{
    let w = host("turned-outsider");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 16, &a)]);
    preview(&w, "");
    assert_eq!(state_of(&w, "16"), "serving");
    pulls(&w, &[&pull_repo(&w, 16, &a, "acme/widget", "NONE")]);
    let r = preview(&w, "");
    has(
        &r.out,
        "#16: it was not opened by someone of acme/widget, removed",
    );
    assert_eq!(count(&fx_file(&w, "docker"), "*-16"), 0);
    assert_eq!(count(&pdir(&w), "16"), 0);
}

#[test]
fn a_head_that_is_not_a_commit_id_is_never_built() {
    let w = host("bad-head");
    pulls(
        &w,
        &[r#"{"number":15,"title":"x","html_url":"u","author_association":"MEMBER","head":{"sha":"main; id","repo":{"full_name":"acme/widget"}}}"#],
    );
    preview(&w, "");
    assert_eq!(builds(&w), 0);
}
