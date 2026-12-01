//! `tehasbot preview --sweep`: unclear answers, container names and labels,
//! the repository check, volumes, and its temporary file. Run as a host runs
//! it, on the stubs of console/tests/preview/. Moved from
//! test/preview_sweep_names_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;

fn removed(w: &World) -> String {
    jq_r(".removed", &pdir(w).join("sweep.json"))
}

/// How many live processes name this world in their command line: a late
/// process of the run is one, and it would write into the world after the
/// Drop of its TestDir (the leak of #3682). The gh stub is not seen here, its
/// command line names the resolved program alone: the case waits it out by
/// its own pids. This is the guard for the rest. pgrep leaves itself out.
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

/// unclear <number> <body>: a leftover of that number, and an answer of exit
/// 0 with that body. Nothing of it goes.
fn unclear(w: &World, n: u64, body: &str) {
    left(w, &n.to_string(), &leftover_sha(n));
    put(w, &format!("pull-{n}.json"), &format!("{body}\n"));
    let r = preview(w, "--sweep");
    assert_eq!(count(&fx_file(w, "docker"), &format!("*-{n}")), 2);
    assert_eq!(count(&pdir(w), &n.to_string()), 1);
    has(&r.out, &format!("#{n}: no answer from GitHub, kept"));
}

#[test]
fn an_answer_of_an_empty_object_keeps_everything() {
    let w = host("unclear-47");
    unclear(&w, 47, "{}");
}

#[test]
fn a_state_that_is_neither_open_nor_closed_keeps_everything() {
    let w = host("unclear-48");
    unclear(
        &w,
        48,
        r#"{"number":48,"state":"weird","head":{"repo":{"full_name":"acme/widget"}}}"#,
    );
}

#[test]
fn an_open_answer_with_no_head_keeps_everything() {
    let w = host("unclear-49");
    unclear(&w, 49, r#"{"number":49,"state":"open"}"#);
}

#[test]
fn an_answer_about_another_pull_request_keeps_everything() {
    let w = host("unclear-50");
    unclear(&w, 50, r#"{"number":51,"state":"closed"}"#);
}

#[test]
fn a_state_that_is_not_text_keeps_everything() {
    let w = host("unclear-53");
    unclear(&w, 53, r#"{"number":53,"state":true}"#);
}

#[test]
fn an_open_pull_request_whose_fork_was_deleted_is_removed() {
    let w = host("deleted-fork-54");
    left(&w, "54", &leftover_sha(54));
    put(
        &w,
        "pull-54.json",
        &format!(
            "{{\"number\":54,\"state\":\"open\",\"head\":{{\"sha\":\"{}\",\"repo\":null}}}}\n",
            leftover_sha(54)
        ),
    );
    let r = preview(&w, "--sweep");
    assert_eq!(count(&fx_file(&w, "docker"), "*-54"), 0);
    has(&r.out, "#54: swept, its branch is not in acme/widget");
}

#[test]
fn a_container_under_another_name_goes_with_its_closed_pull_request_once() {
    let w = host("other-name-63");
    let a = commit(&w, "one");
    pull(&w, 63, &a);
    close(&w, 63);
    put(
        &w,
        "extra-containers",
        &format!("{} 63 acme/widget debug\n", cid("c0de03")),
    );
    let r = preview(&w, "--sweep");
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de03")));
    has(&r.out, "#63: swept, the pull request is closed");
    let r = preview(&w, "--sweep");
    lacks(&r.out, "swept");
    assert_eq!(removed(&w), "0");
}

#[test]
fn a_second_container_of_an_open_pull_request_is_removed_by_id_the_serving_one_stays() {
    let w = host("second-64");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 64, &a)]);
    preview(&w, "");
    put(
        &w,
        "extra-containers",
        &format!("{} 64 acme/widget extra\n", cid("c0de04")),
    );
    let r = preview(&w, "--sweep");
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
    let w = host("names-64");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 64, &a)]);
    preview(&w, "");
    for names in [
        "tehas-preview-64,proxy/app",
        "proxy/app,tehas-preview-64",
        "proxy/a,tehas-preview-64,proxy/b",
    ] {
        put(&w, "names-64", &format!("{names}\n"));
        let r = preview(&w, "--sweep");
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
    let w = host("no-name-64");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 64, &a)]);
    preview(&w, "");
    touch(&w, "names-64");
    put(
        &w,
        "extra-containers",
        &format!("{} 64 acme/widget \n", cid("c0de06")),
    );
    let r = preview(&w, "--sweep");
    assert_eq!(container_of(&w, "64"), a);
    lacks(&docker(&w), &format!("rm -f -v {}", sid(64)));
    lacks(&docker(&w), &format!("rm -f -v {}", cid("c0de06")));
    lacks(&r.out, "swept");
}

#[test]
fn a_name_that_only_has_the_serving_name_inside_it_is_a_second_container() {
    let w = host("near-name-64");
    let a = commit(&w, "one");
    pulls(&w, &[&pull(&w, 64, &a)]);
    preview(&w, "");
    put(
        &w,
        "extra-containers",
        &format!(
            "{} 64 acme/widget tehas-preview-640\n{} 64 acme/widget x,old-tehas-preview-64\n",
            cid("c0de07"),
            cid("c0de08")
        ),
    );
    preview(&w, "--sweep");
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de07")));
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de08")));
    assert_eq!(container_of(&w, "64"), a);
}

#[test]
fn a_closed_pull_request_with_a_container_that_will_not_go_is_not_called_swept_and_is_tried_again()
{
    let w = host("stuck-66");
    let sha = leftover_sha(66);
    left(&w, "66", &sha);
    pull_gone(&w, 66, &sha);
    close(&w, 66);
    put(
        &w,
        "extra-containers",
        &format!("{} 66 acme/widget debug\n", cid("c0de09")),
    );
    put(&w, "rm-fails", &format!("{}\n", cid("c0de09")));
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    has(
        &r.out,
        "#66: a container could not be removed, tried again at the next sweep",
    );
    lacks(&r.out, "#66: swept");
    assert_eq!(count(&pdir(&w), "66"), 1);
    assert_eq!(count(&fx_file(&w, "docker"), "image-66"), 1);
    assert_eq!(removed(&w), "0");
    unput(&w, "rm-fails");
    let r = preview(&w, "--sweep");
    has(&r.out, "#66: swept, the pull request is closed");
    assert_eq!(count(&pdir(&w), "66"), 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-66"), 0);
    assert_eq!(removed(&w), "1");
}

#[test]
fn a_repository_github_does_not_show_keeps_every_pull_request_and_the_label_passes_still_run() {
    let w = host("repo-fails-52");
    left(&w, "52", &leftover_sha(52));
    put(
        &w,
        "extra-containers",
        &format!("{} 7 other/thing foreign\n", cid("c0de01")),
    );
    touch(&w, "repo-fails");
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-52"), 2);
    has(
        &r.out,
        "GitHub does not show acme/widget; nothing was swept by its word",
    );
    has(&docker(&w), &format!("rm -f -v {}", cid("c0de01")));
    assert_eq!(removed(&w), "1");
}

// An answer of exit 0 is the repository only when it says so itself.
fn a_repository_answer_of_keeps_every_pull_request(body: &str) {
    let w = host("repo-body-52");
    left(&w, "52", &leftover_sha(52));
    put(&w, "repo-body", body);
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert_eq!(count(&fx_file(&w, "docker"), "*-52"), 2);
    assert_eq!(count(&pdir(&w), "52"), 1);
    has(
        &r.out,
        "GitHub does not show acme/widget; nothing was swept by its word",
    );
    assert_eq!(grep_c(&gh_calls(&w), r"pulls/52|n52:"), 0);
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
    let w = host("capitals");
    let a = commit(&w, "one");
    let b = commit(&w, "two");
    pulls(&w, &[&pull(&w, 71, &a), &pull(&w, 72, &b)]);
    preview(&w, "");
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
    rm_calls(&w, "docker");
    rm_gh_calls(&w);
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    lacks(&r.out, "swept");
    assert_eq!(
        format!("{} {}", container_of(&w, "71"), container_of(&w, "72")),
        format!("{a} {b}")
    );
    assert_eq!(count(&fx_file(&w, "docker"), "image-7*"), 2);
    assert_eq!(grep_c(&docker(&w), r"^rm |^image rm "), 0);
    assert_eq!(removed(&w), "0");
    // Its pull requests are asked about, so a closed one goes and a second
    // container is seen.
    assert_eq!(grep_c(&gh_calls(&w), "n7[12]: pullRequest"), 2);
    close(&w, 71);
    put(
        &w,
        "extra-containers",
        &format!("{} 72 ACME/WIDGET extra\n", cid("c0de0a")),
    );
    let r = preview(&w, "--sweep");
    has(&r.out, "#71: swept, the pull request is closed");
    has(
        &r.out,
        &format!(
            "container {}: swept, a second container of #72",
            cid("c0de0a")
        ),
    );
    assert_eq!(count(&fx_file(&w, "docker"), "*-71"), 0);
    assert_eq!(container_of(&w, "72"), b);
    assert_eq!(removed(&w), "2");
}

#[test]
fn a_label_of_a_repository_that_only_starts_the_same_is_still_another_s() {
    let w = host("near-repo-73");
    left(&w, "73", &leftover_sha(73));
    put(&w, "label-repo", "acme/widget-two\n");
    let r = preview(&w, "--sweep");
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
    let w = host("volumes");
    let a = commit(&w, "one");
    let b = commit(&w, "two");
    pulls(&w, &[&pull(&w, 81, &a), &pull(&w, 82, &b)]);
    preview(&w, "");
    let a2 = commit(&w, "one");
    pulls(&w, &[&pull(&w, 81, &a2), &pull(&w, 82, &b)]);
    preview(&w, "");
    // 82 is merged: the run purges it.
    pulls(&w, &[&pull(&w, 81, &a2)]);
    preview(&w, "");
    // 81 stops within its five seconds at a new commit: the settle path.
    let a3 = commit(&w, "one");
    pulls(&w, &[&pull(&w, 81, &a3)]);
    put(&w, "settle", "false 0\n");
    preview(&w, "");
    unput(&w, "settle");
    // The sweep: a foreign container, a second container of an open pull
    // request, and what a closed one left.
    pulls(&w, &[&pull(&w, 81, &a3)]);
    preview(&w, "");
    let sha = leftover_sha(83);
    left(&w, "83", &sha);
    pull_gone(&w, 83, &sha);
    close(&w, 83);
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
    let r = preview(&w, "--sweep");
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

#[test]
fn a_notice_github_did_not_take_leaves_the_preview_serving_and_is_asked_again() {
    let w = host("notice-refused");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    w.gh_stub(
        r#"case "$1 $2" in
  "api repos/acme/widget/pulls?"*) cat "$T/fx/pulls.json" ;;
  "api repos/acme/widget/pulls/"*) cat "$T/fx/pull-$2.json" ;;
  "api -X") exit 1 ;;
esac"#,
    );
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 0);
}

#[test]
fn the_sweep_leaves_no_temporary_file_of_its_own_behind() {
    let w = host("no-tmp");
    stub_gh(&w);
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    let r = preview(&w, "--sweep");
    rc(&r, 0);
    assert!(pdir(&w).join("sweep.json").exists());
    assert_eq!(home_tmp_count(&w), 0);
}

// The sweep is stopped while it waits on the call about one pull request:
// fx/slow holds that call, and fx/held is what the wait looks for. The stub
// holding it was started by the run in a group of its own (run_capped in
// console/core/src/call.rs), so a kill of the run reaches neither it nor its
// answer: released after the kill, it wrote into the world for some
// microseconds after it, and a cleanup that raced that write was the leak of
// #3682, the re-created stub.log holding the root. The case therefore waits
// the stub out before it returns: fx/holders names it and its answer, and
// the `live=` line names whoever outlived ten seconds of the wait.
#[test]
fn a_sweep_that_is_stopped_partway_leaves_no_temporary_file_either() {
    let w = host("killed-sweep");
    stub_gh(&w);
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    touch(&w, "slow");
    clear_calls(&w);
    let bot = w.t().join("tree/bin/tehasbot");
    let r = sh(
        &w,
        &format!(
            r#"{bot} preview --sweep & sweep=$!
for _ in $(seq 200); do
  [ ! -e "{fx}/held" ] || break
  /bin/sleep 0.05
done
kill -TERM "$sweep" 2>/dev/null
: >"{fx}/go"
wait "$sweep" 2>/dev/null
printf 'rc=%s\n' "$?"
sp=$(head -n1 "{fx}/holders" 2>/dev/null)
if [ -n "$sp" ]; then
  for _ in $(seq 200); do
    if [ -d "/proc/$sp" ] || pgrep -g "$sp" >/dev/null 2>&1; then
      /bin/sleep 0.05
    else
      break
    fi
  done
fi
rest=""
for p in $(cat "{fx}/holders" 2>/dev/null); do
  [ -d "/proc/$p" ] && rest="$rest $p"
done
if [ -n "$sp" ]; then
  for p in $(pgrep -g "$sp" 2>/dev/null); do
    rest="$rest $p"
  done
fi
if [ -n "$rest" ]; then printf 'live=%s\n' "$rest"; else printf 'live=none\n'; fi
"#,
            bot = bot.display(),
            fx = fx(&w).display()
        ),
    );
    unput(&w, "slow");
    unput(&w, "go");
    unput(&w, "held");
    has(&r.out, "rc=143");
    // The world is on its way to being removed when the case returns: no
    // process of the stopped run may be alive to write into it then.
    has(&r.out, "live=none");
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
    let w = host("lock-fd");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    w.stub(
        "sleep",
        r#"for fd in /proc/$$/fd/*; do readlink "$fd"; done >"$T/fx/given""#,
    );
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    let given = cat(&fx_file(&w, "given"));
    assert!(!given.is_empty(), "the run started no sleep to look at");
    lacks(&given, "preview.lock");
    assert!(w.at().state_dir().join("preview.lock").exists());
}
