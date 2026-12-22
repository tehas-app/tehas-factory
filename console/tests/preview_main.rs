//! `tehasbot preview` and the preview of the default branch: its build, its
//! names, its limits, GitHub not answering, and the sweep leaving it alone.
//! The host answers the code-host reads over the operator's socket, from
//! the ports' fake world. Run as a host runs it, on the stubs of
//! console/tests/preview/. Moved from test/preview_main_test.sh.

mod common;
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;
use tehas_ports::fake::{CodeHostOp, Fault, Op};

/// The first case: the head of main gets a preview. Its commit. The host
/// names main as the default branch and answers its head as the real
/// commit, so a law with no main preview answers no head for it.
fn head(w: &World) -> String {
    let m = s_main(w);
    let r = s_run(w, "");
    rc(&r, 0);
    assert_eq!(state_of(w, "main"), "serving");
    assert_eq!(jq_r(".sha", &pdir(w).join("main/state.json")), m);
    has(&r.out, "main: serving");
    assert_eq!(
        run_args(w, "main"),
        format!("run --detach --name tehas-preview-main --network tehas-previews --read-only --tmpfs /tmp --tmpfs /config --tmpfs /data --cap-drop ALL --cap-add NET_BIND_SERVICE --security-opt no-new-privileges:true --memory 256m --cpus 1 --pids-limit 128 --log-opt max-size=10m --log-opt max-file=2 --restart unless-stopped --label tehas.preview=main --label tehas.sha={m} --label tehas.repo=acme/widget tehas-preview:main ")
    );
    has(&grep(&docker(w), "^build "), "-t tehas-preview:main");
    assert_eq!(dockerfiles_in_context(w), 1);
    assert_eq!(
        git_in(
            &pdir(w).join("repo.git"),
            &["rev-parse", "refs/preview/main"]
        ),
        m
    );
    assert!(log_of(w, "main").is_file());
    m
}

/// The second case: a pull request beside it.
fn with_a_pull_request(w: &World) {
    let a = s_commit(w, "feature");
    s_pull(w, 12, &a);
    s_run(w, "");
    assert_eq!(
        jq_r(
            r#".previews | map(.name // .number | tostring) | join(" ")"#,
            &previews_json(w)
        ),
        "main 12"
    );
    assert_eq!(
        jq_r(
            r#".previews[0] | "\(.number) \(.name) \(.state) \(.address)""#,
            &previews_json(w)
        ),
        "null main serving https://uat-main.example.org/"
    );
    assert_eq!(
        jq_r(".previews[1].address", &previews_json(w)),
        "https://uat-12.example.org/"
    );
}

/// An unchanged head, after the cases before.
fn unchanged_head(w: &World) {
    rm_calls(w, DOCKER_BIN);
    s_run(w, "");
    assert_eq!(builds(w), 0);
    assert_eq!(runs(w), 0);
}

/// A new commit of main, after the cases before. Its commit.
fn new_head(w: &World) -> String {
    let old = image_id(w, "main");
    let m2 = s_main(w);
    s_run(w, "");
    assert_eq!(container_of(w, "main"), m2);
    has(&docker(w), &format!("image rm {old}"));
    m2
}

#[test]
fn the_head_of_the_default_branch_gets_a_preview_run_with_the_limits_of_a_pull_request_s() {
    let w = served("main-head");
    head(&w);
}

#[test]
fn the_list_for_the_dashboard_has_it_first_with_its_address_before_the_pull_requests() {
    let w = served("main-list");
    head(&w);
    with_a_pull_request(&w);
}

#[test]
fn a_pull_request_s_state_is_unchanged_by_it_a_number_and_no_name() {
    let w = served("main-number");
    head(&w);
    with_a_pull_request(&w);
    let state = pdir(&w).join("12/state.json");
    assert_eq!(jq_r(".number | type", &state), "number");
    assert_eq!(jq_r(r#"has("name")"#, &state), "false");
}

#[test]
fn an_unchanged_head_builds_nothing() {
    let w = served("main-unchanged");
    head(&w);
    with_a_pull_request(&w);
    unchanged_head(&w);
}

#[test]
fn a_new_commit_is_built_and_the_old_container_and_image_go() {
    let w = served("main-new");
    head(&w);
    with_a_pull_request(&w);
    unchanged_head(&w);
    new_head(&w);
}

#[test]
fn a_failed_build_keeps_the_old_preview_serving_and_is_not_tried_again_for_that_commit() {
    let w = served("main-failed");
    head(&w);
    with_a_pull_request(&w);
    unchanged_head(&w);
    let m2 = new_head(&w);
    s_main(&w);
    touch(&w, "build-fails");
    s_run(&w, "");
    assert_eq!(state_of(&w, "main"), "build-failed");
    assert_eq!(container_of(&w, "main"), m2);
    rm_calls(&w, DOCKER_BIN);
    s_run(&w, "");
    assert_eq!(builds(&w), 0);
    unput(&w, "build-fails");
    s_main(&w);
    s_run(&w, "");
    assert_eq!(state_of(&w, "main"), "serving");
}

#[test]
fn a_head_without_the_recipe_has_no_main_preview_and_the_state_says_no_recipe() {
    let w = served("main-no-recipe");
    s_commit_as(&w, "main", "norecipe");
    s_run(&w, "");
    assert_eq!(state_of(&w, "main"), "no-recipe");
    assert_eq!(count(&docker_fx(&w), "*-main"), 0);
    assert_eq!(jq_r(".previews[0].address", &previews_json(&w)), "null");
}

#[test]
fn a_head_that_loses_the_recipe_takes_the_running_preview_down() {
    let w = served("main-loses");
    s_main(&w);
    s_run(&w, "");
    s_commit_as(&w, "main", "norecipe");
    s_run(&w, "");
    assert_eq!(state_of(&w, "main"), "no-recipe");
    assert_eq!(count(&docker_fx(&w), "*-main"), 0);
}

#[test]
fn it_does_not_count_against_the_limit_of_previews() {
    let w = served("main-limit");
    w.minimal(&[
        "TEHAS_PREVIEWS=1",
        "TEHAS_DOMAIN=example.org",
        "TEHAS_PREVIEW_MAX=1",
    ]);
    s_main(&w);
    let a = s_commit(&w, "one");
    s_pull(&w, 21, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "main"), "serving");
    assert_eq!(state_of(&w, "21"), "serving");
}

#[test]
fn a_full_disk_builds_nothing_for_it_as_for_the_others() {
    let w = served("main-disk");
    s_main(&w);
    put(&w, "free", "1000\n");
    s_run(&w, "");
    assert_eq!(state_of(&w, "main"), "no-space");
    assert_eq!(builds(&w), 0);
}

#[test]
fn no_notice_is_written_for_it() {
    let w = served("main-notice");
    s_main(&w);
    s_run(&w, "");
    assert!(s_writes(&w).is_empty());
}

// The old fixtures failed the branch read, then the repository read. The
// host's two reads answer as faults of their own.
#[test]
fn github_not_answering_leaves_a_running_main_preview_running() {
    let w = served("main-github");
    let m = s_main(&w);
    s_run(&w, "");
    rm_calls(&w, DOCKER_BIN);
    s_main(&w);
    let r = s_run_with(&w, "", |f| {
        f.on(Op::CodeHost(CodeHostOp::Branch), Fault::Unreachable)
    });
    rc(&r, 0);
    assert_eq!(container_of(&w, "main"), m);
    assert_eq!(state_of(&w, "main"), "serving");
    assert_eq!(builds(&w), 0);
    has(
        &r.out,
        "the adapter did not say what the default branch is at, left as it is",
    );
    let r = s_run_with(&w, "", |f| {
        f.on(Op::CodeHost(CodeHostOp::Facts), Fault::Unreachable)
    });
    assert_eq!(container_of(&w, "main"), m);
    has(&r.out, "left as it is");
}

// The default branch name the old fixtures could hold as a word the git
// would take for an option is a name the port may answer and the run must
// not fetch.
#[test]
fn a_default_branch_name_that_git_would_take_for_an_option_is_not_fetched() {
    let w = served("main-option");
    s_world(&w)
        .as_ref()
        .clone()
        .default_branch("--upload-pack=x");
    let r = s_run(&w, "");
    rc(&r, 0);
    has(&r.out, "left as it is");
    assert_eq!(builds(&w), 0);
}

#[test]
fn a_list_of_pull_requests_that_cannot_be_read_does_not_stop_the_main_preview() {
    let w = served("main-no-list");
    s_main(&w);
    let r = s_run_with(&w, "", |f| {
        f.on(Op::CodeHost(CodeHostOp::Changes), Fault::Unreachable)
    });
    rc(&r, 0);
    assert_eq!(state_of(&w, "main"), "serving");
}

// The served world answers no head for the default branch until a law
// gives one, which is what the repository answer without a default branch
// came to in the fixtures.
#[test]
fn a_repository_answer_without_a_default_branch_leaves_it_alone() {
    let w = served("main-none");
    let a = s_commit(&w, "one");
    s_pull(&w, 22, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "22"), "serving");
    assert_eq!(count(&pdir(&w), "main"), 0);
}

#[test]
fn sweep_the_container_image_ref_and_state_of_main_stay_and_it_is_not_counted() {
    let w = served("main-sweep");
    let m = s_main(&w);
    let a = s_commit(&w, "one");
    s_pull(&w, 31, &a);
    s_run(&w, "");
    s_close(&w, 31);
    let r = s_run(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(container_of(&w, "main"), m);
    assert_eq!(count(&docker_fx(&w), "image-main"), 1);
    assert_eq!(count(&pdir(&w), "main"), 1);
    assert_eq!(
        git_in(
            &pdir(&w).join("repo.git"),
            &["rev-parse", "refs/preview/main"]
        ),
        m
    );
    assert_eq!(count(&docker_fx(&w), "*-31"), 0);
    lacks(&r.out, "main: swept");
    lacks(&r.out, "container abmain");
    assert_eq!(jq_r(".removed", &pdir(&w).join("sweep.json")), "1");
}

#[test]
fn sweep_it_keeps_main_when_github_does_not_answer_at_all() {
    let w = served("main-sweep-down");
    let m = s_main(&w);
    s_run(&w, "");
    s_run_with(&w, "--sweep", |f| {
        f.on(Op::CodeHost(CodeHostOp::Facts), Fault::Unreachable)
            .on(Op::CodeHost(CodeHostOp::Changes), Fault::Unreachable)
    });
    assert_eq!(container_of(&w, "main"), m);
    assert_eq!(count(&docker_fx(&w), "image-main"), 1);
}

#[test]
fn sweep_a_container_labelled_main_for_another_repository_is_still_swept() {
    let w = served("main-sweep-other");
    s_main(&w);
    s_run(&w, "");
    put(&w, "label-repo", "other/place\n");
    s_run(&w, "--sweep");
    assert_eq!(count(&docker_fx(&w), "container-main"), 0);
}
