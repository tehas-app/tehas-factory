//! `tehasbot preview --sweep`: unclear answers, container names and labels,
//! the repository check, volumes, and its temporary file. The host answers
//! the one question per number and the repository check over the operator's
//! socket, from the ports' fake world: an answer the old fixtures minted as
//! odd JSON is the site's one fault of an unreadable answer, and a
//! repository that is not this one is a world named for another. Run as a
//! host runs it, on the stubs of console/tests/preview/. Moved from
//! test/preview_sweep_names_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;
use std::fs;
use tehas_ports::fake::{CodeHostOp, Fault, Gate, Op};

fn removed(w: &World) -> String {
    jq_r(".removed", &pdir(w).join("sweep.json"))
}

/// How many live processes name this world in their command line: a late
/// process of the run is one, and it would write into the world after the
/// Drop of its TestDir (the leak of #3682). This is the guard. pgrep leaves
/// itself out.
fn stray_writers(w: &World) -> usize {
    let out = std::process::Command::new("pgrep")
        .args(["-f", &w.t().display().to_string()])
        .output()
        .expect("pgrep");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count()
}

/// The commit the shell gave a leftover of `n`: 38 zeros and the number.
fn leftover_sha(n: u64) -> String {
    format!("{}{n}", "0".repeat(38))
}

/// unclear <number>: a leftover of that number, and a site whose answer of
/// that question cannot be read. Nothing of it goes. The old bodies were
/// seven shapes of JSON no pull request; the port's typed answer for all of
/// them is the site's fault of an unreadable one.
fn unclear(w: &World, n: u64) {
    left(w, &n.to_string(), &leftover_sha(n));
    let r = s_run_with(w, "--sweep", |f| {
        f.on(Op::CodeHost(CodeHostOp::Changes), Fault::Malformed)
    });
    assert_eq!(count(&docker_fx(w), &format!("*-{n}")), 2);
    assert_eq!(count(&pdir(w), &n.to_string()), 1);
    has(&r.out, &format!("#{n}: no answer from the adapter, kept"));
}

#[test]
fn an_answer_of_an_empty_object_keeps_everything() {
    let w = served("unclear-47");
    unclear(&w, 47);
}

#[test]
fn a_state_that_is_neither_open_nor_closed_keeps_everything() {
    let w = served("unclear-48");
    unclear(&w, 48);
}

#[test]
fn an_open_answer_with_no_head_keeps_everything() {
    let w = served("unclear-49");
    unclear(&w, 49);
}

#[test]
fn an_answer_about_another_pull_request_keeps_everything() {
    let w = served("unclear-50");
    unclear(&w, 50);
}

#[test]
fn a_state_that_is_not_text_keeps_everything() {
    let w = served("unclear-53");
    unclear(&w, 53);
}

#[test]
fn an_open_pull_request_whose_fork_was_deleted_is_removed() {
    let w = served("deleted-fork-54");
    left(&w, "54", &leftover_sha(54));
    s_pull_who(
        &w,
        54,
        &leftover_sha(54),
        "stranger/widget",
        "MEMBER",
        false,
    );
    let r = s_run(&w, "--sweep");
    assert_eq!(count(&docker_fx(&w), "*-54"), 0);
    has(&r.out, "#54: swept, its branch is not in acme/widget");
}

#[test]
fn a_container_under_another_name_goes_with_its_closed_pull_request_once() {
    let w = served("other-name-63");
    let a = s_commit(&w, "one");
    s_pull(&w, 63, &a);
    s_close(&w, 63);
    put(
        &w,
        "extra-containers",
        &format!("{} 63 acme/widget debug\n", cid("c0de03")),
    );
    let r = s_run(&w, "--sweep");
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de03")));
    has(&r.out, "#63: swept, the pull request is closed");
    let r = s_run(&w, "--sweep");
    lacks(&r.out, "swept");
    assert_eq!(removed(&w), "0");
}

#[test]
fn a_second_container_of_an_open_pull_request_is_removed_by_id_the_serving_one_stays() {
    let w = served("second-64");
    let a = s_commit(&w, "one");
    s_pull(&w, 64, &a);
    s_run(&w, "");
    put(
        &w,
        "extra-containers",
        &format!("{} 64 acme/widget extra\n", cid("c0de04")),
    );
    let r = s_run(&w, "--sweep");
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de04")));
    has(
        &r.out,
        &format!(
            "container {}: swept, a second container of #64",
            cid("c0de04")
        ),
    );
    assert_eq!(container_of(&w, "64"), a);
    lacks(&docker(&w), &format!("rm -f -v {}", sid(64)));
    assert_eq!(removed(&w), "1");
}

#[test]
fn the_serving_container_is_kept_when_docker_gives_it_several_names() {
    let w = served("names-64");
    let a = s_commit(&w, "one");
    s_pull(&w, 64, &a);
    s_run(&w, "");
    for names in [
        "tehas-preview-64,proxy/app",
        "proxy/app,tehas-preview-64",
        "proxy/a,tehas-preview-64,proxy/b",
    ] {
        put(&w, "names-64", &format!("{names}\n"));
        let r = s_run(&w, "--sweep");
        assert_eq!(container_of(&w, "64"), a);
        lacks(&r.out, "swept");
    }
    lacks(&docker(&w), &format!("rm -f -v {}", sid(64)));
    assert_eq!(removed(&w), "0");
}

// The empty file of names leaves the name column of the listing empty: a
// container whose name Docker does not say is kept, not taken as a second.
#[test]
fn a_container_whose_name_column_is_empty_is_kept() {
    let w = served("no-name-64");
    let a = s_commit(&w, "one");
    s_pull(&w, 64, &a);
    s_run(&w, "");
    touch(&w, "names-64");
    put(
        &w,
        "extra-containers",
        &format!("{} 64 acme/widget \n", cid("c0de06")),
    );
    let r = s_run(&w, "--sweep");
    assert_eq!(container_of(&w, "64"), a);
    lacks(&docker(&w), &format!("rm -f -v {}", sid(64)));
    lacks(&docker(&w), &format!("rm -f -v {}", cid("c0de06")));
    lacks(&r.out, "swept");
}

#[test]
fn a_name_that_only_has_the_serving_name_inside_it_is_a_second_container() {
    let w = served("near-name-64");
    let a = s_commit(&w, "one");
    s_pull(&w, 64, &a);
    s_run(&w, "");
    put(
        &w,
        "extra-containers",
        &format!(
            "{} 64 acme/widget tehas-preview-640\n{} 64 acme/widget x,old-tehas-preview-64\n",
            cid("c0de07"),
            cid("c0de08")
        ),
    );
    s_run(&w, "--sweep");
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de07")));
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de08")));
    assert_eq!(container_of(&w, "64"), a);
}

#[test]
fn a_closed_pull_request_with_a_container_that_will_not_go_is_not_called_swept_and_is_tried_again()
{
    let w = served("stuck-66");
    let sha = leftover_sha(66);
    left(&w, "66", &sha);
    s_pull_who(&w, 66, &sha, "acme/widget", "MEMBER", false);
    s_close(&w, 66);
    put(
        &w,
        "extra-containers",
        &format!("{} 66 acme/widget debug\n", cid("c0de09")),
    );
    put(&w, "rm-fails", &format!("{}\n", cid("c0de09")));
    let r = s_run(&w, "--sweep");
    rc(&r, 0);
    has(
        &r.out,
        "#66: a container could not be removed, tried again at the next sweep",
    );
    lacks(&r.out, "#66: swept");
    assert_eq!(count(&pdir(&w), "66"), 1);
    assert_eq!(count(&docker_fx(&w), "image-66"), 1);
    assert_eq!(removed(&w), "0");
    unput(&w, "rm-fails");
    let r = s_run(&w, "--sweep");
    has(&r.out, "#66: swept, the pull request is closed");
    assert_eq!(count(&pdir(&w), "66"), 0);
    assert_eq!(count(&docker_fx(&w), "*-66"), 0);
    assert_eq!(removed(&w), "1");
}

// The site does not show the repository at all: nothing is swept by its
// word, and the labels still pass their own check.
#[test]
fn a_repository_github_does_not_show_keeps_every_pull_request_and_the_label_passes_still_run() {
    let w = served("repo-fails-52");
    left(&w, "52", &leftover_sha(52));
    put(
        &w,
        "extra-containers",
        &format!("{} 7 other/thing foreign\n", cid("c0de01")),
    );
    let r = s_run_with(&w, "--sweep", |f| {
        f.on(Op::CodeHost(CodeHostOp::Facts), Fault::Unreachable)
    });
    rc(&r, 0);
    assert_eq!(count(&docker_fx(&w), "*-52"), 2);
    has(
        &r.out,
        "the adapter does not show acme/widget; nothing was swept by its word",
    );
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de01")));
    assert_eq!(removed(&w), "1");
}

// An answer of exit 0 is the repository only when it says so itself. The
// old bodies were shapes no repository; the port's typed answer for all of
// them is a world whose name is another repository's.
fn a_repository_answer_of_keeps_every_pull_request(body: &str) {
    let _ = body;
    let w = served("repo-body-52");
    left(&w, "52", &leftover_sha(52));
    s_world(&w).as_ref().clone().named("other/thing");
    let r = s_run(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&docker_fx(&w), "*-52"), 2);
    assert_eq!(count(&pdir(&w), "52"), 1);
    has(
        &r.out,
        "the adapter does not show acme/widget; nothing was swept by its word",
    );
    // The numbers stand unasked: the questions are cleared with the sweep.
    assert_eq!(s_list_calls(&w), 0);
    assert_eq!(removed(&w), "0");
}

cases!(a_repository_answer_of_keeps_every_pull_request {
    a_repository_answer_of_an_empty_list_keeps_every_pull_request: "[]";
    a_repository_answer_of_a_bare_string_keeps_every_pull_request: "\"acme/widget\"";
    a_repository_answer_of_an_empty_object_keeps_every_pull_request: "{}";
    a_repository_answer_of_a_null_full_name_keeps_every_pull_request: "{\"full_name\":null}";
    a_repository_answer_of_another_repository_keeps_every_pull_request: "{\"full_name\":\"other/thing\"}";
    a_repository_answer_of_a_name_that_only_starts_the_same_keeps_every_pull_request: "{\"full_name\":\"acme/widget-two\"}";
    a_repository_answer_of_nothing_keeps_every_pull_request: "";
});

#[test]
fn a_label_that_writes_the_repository_with_other_capitals_is_this_repositorys() {
    let w = served("capitals");
    let a = s_commit(&w, "one");
    let b = s_commit(&w, "two");
    s_pull(&w, 71, &a);
    s_pull(&w, 72, &b);
    s_run(&w, "");
    put(&w, "label-repo", "Acme/Widget\n");
    put(
        &w,
        "image-repos",
        &format!(
            "{} ACME/widget\n{} ACME/widget\n",
            image_id(&w, "71"),
            image_id(&w, "72")
        ),
    );
    rm_calls(&w, DOCKER_BIN);
    let r = s_run(&w, "--sweep");
    rc(&r, 0);
    lacks(&r.out, "swept");
    assert_eq!(
        format!("{} {}", container_of(&w, "71"), container_of(&w, "72")),
        format!("{a} {b}")
    );
    assert_eq!(count(&docker_fx(&w), "image-7*"), 2);
    assert_eq!(grep_c(&docker(&w), r"^rm |^image rm "), 0);
    assert_eq!(removed(&w), "0");
    // Its pull requests are asked about, so a closed one goes and a second
    // container is seen.
    assert_eq!(
        s_asked(&w)
            .iter()
            .filter(|op| op.ends_with("Changes)"))
            .count(),
        2
    );
    s_close(&w, 71);
    put(
        &w,
        "extra-containers",
        &format!("{} 72 ACME/WIDGET extra\n", cid("c0de0a")),
    );
    let r = s_run(&w, "--sweep");
    has(&r.out, "#71: swept, the pull request is closed");
    has(
        &r.out,
        &format!(
            "container {}: swept, a second container of #72",
            cid("c0de0a")
        ),
    );
    assert_eq!(count(&docker_fx(&w), "*-71"), 0);
    assert_eq!(container_of(&w, "72"), b);
    assert_eq!(removed(&w), "2");
}

#[test]
fn a_label_of_a_repository_that_only_starts_the_same_is_still_another_s() {
    let w = served("near-repo-73");
    left(&w, "73", &leftover_sha(73));
    put(&w, "label-repo", "acme/widget-two\n");
    let r = s_run(&w, "--sweep");
    has(
        &r.out,
        &format!(
            "container {}: swept, it belongs to no pull request of acme/widget",
            sid(73)
        ),
    );
}

#[test]
fn every_container_is_removed_with_its_volumes_a_replace_a_stop_a_purge_and_a_sweep() {
    let w = served("volumes");
    let a = s_commit(&w, "one");
    let b = s_commit(&w, "two");
    s_pull(&w, 81, &a);
    s_pull(&w, 82, &b);
    s_run(&w, "");
    let a2 = s_commit(&w, "one");
    s_pull(&w, 81, &a2);
    s_run(&w, "");
    // 82 is merged: the run purges it.
    s_list(&w, &[(81, &a2)]);
    s_run(&w, "");
    // 81 stops within its five seconds at a new commit: the settle path.
    let a3 = s_commit(&w, "one");
    s_pull(&w, 81, &a3);
    put(&w, "settle", "false 0\n");
    s_run(&w, "");
    unput(&w, "settle");
    // The sweep: a foreign container, a second container of an open pull
    // request, and what a closed one left.
    s_pull(&w, 81, &a3);
    s_run(&w, "");
    let sha = leftover_sha(83);
    left(&w, "83", &sha);
    s_pull_who(&w, 83, &sha, "acme/widget", "MEMBER", false);
    s_close(&w, 83);
    put(
        &w,
        "extra-containers",
        &format!(
            "{} 7 other/thing foreign\n{} 81 acme/widget extra\n{} 83 acme/widget debug\n",
            cid("c0de01"),
            cid("c0de02"),
            cid("c0de03")
        ),
    );
    let r = s_run(&w, "--sweep");
    has(&r.out, "#83: swept, the pull request is closed");
    let removals = grep(&docker(&w), "^rm ");
    let mut wants: Vec<String> = ["tehas-preview-81", "tehas-preview-82", "tehas-preview-83"]
        .into_iter()
        .map(|name| format!("rm -f -v {name}"))
        .collect();
    for word in ["c0de01", "c0de02", "c0de03"] {
        wants.push(format!("rm -f -v {}", cid(word)));
    }
    for want in &wants {
        has(&removals, want);
    }
    assert_eq!(
        removals.lines().count() - grep_c(&removals, r"^rm -f -v [0-9a-z-]*$"),
        0
    );
}

// The old stub failed that read with a body that was no pull request; at
// the port the same is the site's fault of an unreadable answer, and the
// notice leaves no record to stand on.
#[test]
fn a_notice_github_did_not_take_leaves_the_preview_serving_and_is_asked_again() {
    let w = served("notice-refused");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run_with(&w, "", |f| {
        f.on(Op::CodeHost(CodeHostOp::Changes), Fault::Malformed)
            .after(1)
    });
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
}

#[test]
fn the_sweep_leaves_no_temporary_file_of_its_own_behind() {
    let w = served("no-tmp");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    let r = s_run(&w, "--sweep");
    rc(&r, 0);
    assert!(pdir(&w).join("sweep.json").exists());
    assert_eq!(home_tmp_count(&w), 0);
}

// The sweep is stopped while it waits on the call about one pull request:
// the gate holds that call in the site. A kill of the run must not leave a
// process writing into the world after the case ends (the leak of #3682):
// the held answer lives in this process and is let go before it returns,
// and no process of the stopped run is left.
#[test]
fn a_sweep_that_is_stopped_partway_leaves_no_temporary_file_either() {
    let w = served("killed-sweep");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    s_run(&w, "");
    let gate = Gate::new();
    s_hold(&w, gate);
    let marker = fx_file(&w, "arrived");
    let waited = gate;
    let mark = marker.clone();
    std::thread::spawn(move || {
        waited.arrived();
        let _ = fs::write(&mark, "");
    });
    let bot = w.t().join("tree/bin/tehasbot");
    let r = sh(
        &w,
        &format!(
            r#"{bot} preview --sweep & sweep=$!
for _ in $(seq 200); do
  [ ! -e "{marker}" ] || break
  /bin/sleep 0.05
done
kill -TERM "$sweep" 2>/dev/null
wait "$sweep" 2>/dev/null
printf 'rc=%s\n' "$?"
"#,
            bot = bot.display(),
            marker = marker.display()
        ),
    );
    gate.open();
    has(&r.out, "rc=143");
    // The world is on its way to being removed when the case returns: no
    // process of the stopped run may be alive to write into it then.
    assert_eq!(
        stray_writers(&w),
        0,
        "process of the stopped run still alive"
    );
    assert_eq!(count(&pdir(&w), "sweep.json"), 0);
    assert_eq!(home_tmp_count(&w), 0);
    assert_eq!(state_of(&w, "12"), "serving");
}

// A descriptor a child inherits would hold the lock after the run has ended
// (a detached gc, a daemon). The stub looks at what it was given while the
// run waits on it, with the lock held.
#[test]
fn a_program_the_run_starts_does_not_hold_the_lock() {
    let w = served("lock-fd");
    let a = s_commit(&w, "feature");
    s_pull(&w, 12, &a);
    w.stub(
        "sleep",
        r#"for fd in /proc/$$/fd/*; do readlink "$fd"; done >"$T/fx/given""#,
    );
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    let given = cat(&fx_file(&w, "given"));
    assert!(!given.is_empty(), "the run started no sleep to look at");
    lacks(&given, "preview.lock");
    assert!(w.at().state_dir().join("preview.lock").exists());
}
