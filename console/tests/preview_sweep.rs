//! `tehasbot preview --sweep`: a closed pull request's leftovers go, an
//! open one's stay, and leftovers of no pull request go. Run as a host
//! runs it, on the stubs of console/tests/preview/. Moved from
//! test/preview_sweep_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;
use std::fs;

fn removed(w: &World) -> String {
    jq_r(".removed", &pdir(w).join("sweep.json"))
}

fn fs_mkdirs(w: &World, rel: &str) {
    fs::create_dir_all(fx(w).join(rel)).unwrap();
}

#[test]
fn a_merged_pull_requests_leftovers_are_removed_an_open_ones_are_kept() {
    let w = host("merged");
    let a = commit(&w, "one");
    let b = commit(&w, "two");
    pulls(&w, &[&pull(&w, 31, &a), &pull(&w, 32, &b)]);
    preview(&w, "");
    jq_edit(
        &w,
        &[],
        r#".state = "closed" | .merged = true"#,
        &fx_file(&w, "pull-31.json"),
    );
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-31"), 0);
    assert_eq!(count(&pdir(&w), "31"), 0);
    assert_eq!(cat(&fx_file(&w, "docker/container-32")), b);
    has(&r.out, "#31: swept, the pull request is closed");
    assert_eq!(removed(&w), "1");
    assert_eq!(
        jq_r(".lastSweep.removed", &previews_json(&w)),
        "1"
    );
}

#[test]
fn a_pull_request_github_does_not_know_is_removed() {
    let w = host("unknown-40");
    left(&w, "40", "0000000000000000000000000000000000000040");
    let r = preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-40"), 0);
    has(&r.out, "#40: swept, there is no such pull request");
}

#[test]
fn no_answer_keeps_everything() {
    let w = host("gh-down-41");
    left(&w, "41", "0000000000000000000000000000000000000041");
    touch(&w, "gh-down");
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-41"), 2);
    has(&r.out, "#41: no answer from GitHub, kept");
}

#[test]
fn an_answer_that_is_a_failure_keeps_everything() {
    let w = host("403-42");
    left(&w, "42", "0000000000000000000000000000000000000042");
    put(&w, "pull-42.json", "{}\n");
    touch(&w, "pull-42.rc");
    preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-42"), 2);
}

#[test]
fn an_empty_answer_with_exit_0_is_no_answer_and_keeps_everything() {
    let w = host("empty-46");
    left(&w, "46", "0000000000000000000000000000000000000046");
    touch(&w, "pull-46.json");
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-46"), 2);
    assert_eq!(count(&pdir(&w), "46"), 1);
    has(&r.out, "#46: no answer from GitHub, kept");
}

#[test]
fn a_pull_request_that_moved_to_a_fork_is_removed() {
    let w = host("moved-fork");
    let a = commit(&w, "one");
    pull_repo(&w, 43, &a, "stranger/widget", "MEMBER");
    left(&w, "43", &a);
    preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-43"), 0);
}

fn an_open_pull_request_opened_by_an_outsider_is_removed(who: &str) {
    let w = host("outsider-43");
    let a = commit(&w, "one");
    pull_repo(&w, 43, &a, "acme/widget", who);
    left(&w, "43", &a);
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-43"), 0);
    assert_eq!(count(&pdir(&w), "43"), 0);
    has(
        &r.out,
        "#43: swept, it was not opened by someone of acme/widget",
    );
    assert_eq!(removed(&w), "1");
}

cases!(an_open_pull_request_opened_by_an_outsider_is_removed {
    an_open_pull_request_opened_by_none_is_removed: "NONE";
    an_open_pull_request_opened_by_a_contributor_is_removed: "CONTRIBUTOR";
    an_open_pull_request_opened_by_a_first_time_contributor_is_removed: "FIRST_TIME_CONTRIBUTOR";
    an_open_pull_request_opened_by_lowercase_member_is_removed: "member";
});

fn an_open_pull_request_of_the_repositorys_own_people_is_kept(who: &str) {
    let w = host("own-people-43");
    let a = commit(&w, "one");
    pull_repo(&w, 43, &a, "acme/widget", who);
    left(&w, "43", &a);
    let r = preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-43"), 2);
    assert_eq!(count(&pdir(&w), "43"), 1);
    lacks(&r.out, "#43");
}

cases!(an_open_pull_request_of_the_repositorys_own_people_is_kept {
    an_open_pull_request_opened_by_an_owner_is_kept: "OWNER";
    an_open_pull_request_opened_by_a_member_is_kept: "MEMBER";
    an_open_pull_request_opened_by_a_collaborator_is_kept: "COLLABORATOR";
});

#[test]
fn an_open_answer_that_does_not_say_who_opened_it_keeps_everything() {
    let w = host("unclear-43");
    let a = commit(&w, "one");
    pull_repo(&w, 43, &a, "acme/widget", "");
    left(&w, "43", &a);
    let r = preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-43"), 2);
    assert_eq!(count(&pdir(&w), "43"), 1);
    has(&r.out, "#43: no answer from GitHub, kept");
    for odd in ["null", "7", "[\"NONE\"]", "{\"x\":\"NONE\"}"] {
        jq_edit(
            &w,
            &["-c", "--argjson", "who", odd],
            ".author_association = $who",
            &fx_file(&w, "pull-43.json"),
        );
        let r = preview(&w, "--sweep");
        assert_eq!(count(&fx_file(&w, "docker"), "*-43"), 2);
        has(&r.out, "#43: no answer from GitHub, kept");
    }
}

fn a_fork_is_a_fork_whoever_opened_it(who: &str) {
    let w = host("fork-43");
    let a = commit(&w, "one");
    pull_repo(&w, 43, &a, "stranger/widget", who);
    left(&w, "43", &a);
    let r = preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-43"), 0);
    has(&r.out, "#43: swept, its branch is not in acme/widget");
}

cases!(a_fork_is_a_fork_whoever_opened_it {
    a_fork_opened_by_a_member_is_removed: "MEMBER";
    a_fork_opened_by_none_is_removed: "NONE";
    a_fork_whose_answer_does_not_say_who_is_removed: "";
});

#[test]
fn an_image_with_no_container_and_no_directory_is_removed() {
    let w = host("image-44");
    fs_mkdirs(&w, "docker");
    put(&w, "docker/image-44", "sha256:img44\n");
    preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "image-44"), 0);
}

#[test]
fn a_container_of_another_repository_and_one_with_no_number_are_removed_by_id() {
    let w = host("foreign");
    put(
        &w,
        "extra-containers",
        &format!(
            "{} 7 other/thing foreign\n{} x acme/widget broken\n",
            cid("c0de01"),
            cid("c0de02")
        ),
    );
    preview(&w, "--sweep");
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de01")));
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de02")));
    assert_eq!(grep_c(&gh_calls(&w), r"pulls/7|n7:"), 0);
}

#[test]
fn a_label_whose_number_is_not_one_to_nine_digits_belongs_to_no_pull_request() {
    let w = host("odd-labels");
    put(
        &w,
        "extra-containers",
        &format!(
            "{} 1234567890 acme/widget big\n{} 012 acme/widget zero\n{} 999999999 acme/widget fine\n",
            cid("c0de0b"),
            cid("c0de0c"),
            cid("c0de0d")
        ),
    );
    fs_mkdirs(&w, "docker");
    put(&w, "extra-images", "sha256:big tehas-preview:1234567890\n");
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    has(
        &r.out,
        &format!(
            "container {}: swept, it belongs to no pull request of acme/widget",
            cid("c0de0b")
        ),
    );
    has(
        &r.out,
        &format!(
            "container {}: swept, it belongs to no pull request of acme/widget",
            cid("c0de0c")
        ),
    );
    has(&r.out, "image sha256:big: swept, it belongs to no preview");
    assert_eq!(
        grep_c(
            &gh_calls(&w),
            r"pulls/1234567890|pulls/012|pulls/12$|n1234567890:|n012:|n12:"
        ),
        0
    );
    // Nine digits is a number: GitHub is asked, and it knows no such pull
    // request.
    assert_eq!(grep_c(&gh_calls(&w), "n999999999: pullRequest"), 1);
    has(&r.out, "#999999999: swept, there is no such pull request");
}

#[test]
fn a_line_whose_id_is_not_one_is_skipped_and_nothing_is_removed_by_it() {
    let w = host("bad-ids");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 64, &a)]);
    preview(&w, "");
    left(&w, "65", "0000000000000000000000000000000000000065");
    pull_gone(&w, 65, "0000000000000000000000000000000000000065");
    jq_edit(
        &w,
        &[],
        r#".state = "closed""#,
        &fx_file(&w, "pull-65.json"),
    );
    // A short hex word is no whole id: Docker would take it as a prefix of
    // one.
    put(
        &w,
        "extra-containers",
        "--volumes 7 other/thing foreign\ntehas-preview-64 64 acme/widget extra\nC0DE05 65 acme/widget other\nc0de05 65 acme/widget short\n0 7 other/thing one\n",
    );
    rm_calls(&w, "docker");
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(
        grep_c(&r.out, "^an id that is not one, skipped$"),
        5
    );
    assert_eq!(
        grep_c(
            &docker(&w),
            r"^rm -f -v --volumes|^rm -f -v tehas-preview-64|^rm -f -v C0DE05|^rm -f -v c0de05$|^rm -f -v 0$"
        ),
        0
    );
    assert_eq!(cat(&fx_file(&w, "docker/container-64")), a);
    // What is left of #65 is said, and it is not counted as swept.
    has(
        &r.out,
        "#65: a container could not be removed, tried again at the next sweep",
    );
    lacks(&r.out, "#65: swept");
    assert_eq!(count(&pdir(&w), "65"), 1);
    assert_eq!(removed(&w), "0");
}

#[test]
fn an_image_the_host_lists_with_no_tag_is_removed() {
    let w = host("dangling");
    put(&w, "extra-images", "sha256:dangling <none>:<none>\n");
    preview(&w, "--sweep");
    has(&docker(&w), "image rm sha256:dangling");
}

#[test]
fn the_image_a_re_tag_left_dangling_is_listed_and_removed() {
    let w = host("dangling-66");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 66, &a)]);
    preview(&w, "");
    let first = image_id(&w, "66");
    let a2 = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 66, &a2)]);
    touch(&w, "run-fails");
    preview(&w, "");
    unput(&w, "run-fails");
    assert_eq!(untagged(&w, "66"), first);
    rm_calls(&w, "docker");
    preview(&w, "--sweep");
    assert_eq!(image_rm_calls_of(&w, &first), 1);
    assert_eq!(untagged(&w, "66"), "");
    // The tagged image of the open pull request stays.
    assert_eq!(image_rm_calls_of(&w, "tehas-preview:66"), 0);
    assert_eq!(image_id(&w, "66"), image_of(&w, &a2));
}

#[test]
fn a_stopped_commit_leaves_no_image_for_the_sweep() {
    let w = host("stopped-67");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 67, &a)]);
    preview(&w, "");
    let a2 = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 67, &a2)]);
    put(&w, "settle", "false 0\n");
    preview(&w, ""); // its build made an image and its container stopped at once
    assert_eq!(
        format!("{} {}", image_id(&w, "67"), untagged(&w, "67")),
        " "
    );
    rm_calls(&w, "docker");
    preview(&w, "--sweep");
    has(&docker(&w), "image ls --filter label=tehas.preview");
    assert_eq!(image_rm_calls(&w), 0);
}

#[test]
fn nothing_to_remove_writes_a_zero_and_no_line_about_removing() {
    let w = host("nothing-45");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 45, &a)]);
    preview(&w, "");
    let r = preview(&w, "--sweep");
    assert_eq!(removed(&w), "0");
    lacks(&r.out, "swept");
    assert_eq!(cat(&fx_file(&w, "docker/container-45")), a);
}
