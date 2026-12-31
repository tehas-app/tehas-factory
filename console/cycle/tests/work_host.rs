//! What a cycle of tehas work does on the host: the workspace of an earlier
//! cycle, the issue's lock, the live view, what is kept on record and the
//! container's counts of kills and refused starts.

mod work;

use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use tehas_core::home::Home;
use tehas_core::testing::DOCKER_BIN;
use work::{git_out, has, lacks, root, slice_id, Run, World, RUNNER};

/// The tree that a start set aside last.
fn kept(w: &World) -> PathBuf {
    let base = w.ws.display().to_string();
    let base = base.strip_suffix("-7").unwrap();
    let all = tehas_core::issue_folders::Folders::of(base, "", 7).aside();
    let newest = all.unwrap().into_iter().next();
    newest.map_or(w.ws.join("nothing-is-aside"), |a| a.path)
}

fn lockf(w: &World) -> PathBuf {
    Home::new(&w.home).cycle_note(7, "lock")
}

/// Every path under `dir`, at any depth; none when it is missing.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_under(&p));
        }
        out.push(p);
    }
    out
}

fn ran(w: &World) -> usize {
    fs::read_dir(w.t())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("ran-"))
        .count()
}

fn docker_runs(w: &World) -> usize {
    fs::read_dir(w.path("calls"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
                .count()
        })
        .unwrap_or(0)
}

fn all_docker_args(w: &World) -> String {
    let mut s = String::new();
    for e in fs::read_dir(w.path("calls")).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with("docker.args.") {
            s.push_str(&fs::read_to_string(e.path()).unwrap());
        }
    }
    s
}

/// The calls are forgotten, as `rm -f "$T"/calls/docker*` does.
fn clear_docker(w: &World) {
    for e in fs::read_dir(w.path("calls")).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with(DOCKER_BIN) {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p)
        .unwrap_or_default()
        .trim_end_matches('\n')
        .to_string()
}

fn json_at(p: impl AsRef<Path>) -> Value {
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

fn running(w: &World) -> Value {
    json_at(w.live.join("running.json"))
}

/// `flock -n <lock> true` succeeds.
fn lock_free(p: &Path) -> bool {
    Command::new("flock")
        .arg("-n")
        .arg(p)
        .arg("true")
        .status()
        .unwrap()
        .success()
}

// --- The workspace of an earlier cycle ----------------------------------------

/// A first cycle, then everything an agent could leave to be run later
/// planted in its workspace, and a second cycle.
fn planted(name: &str) -> (World, Run) {
    let w = World::new(name);
    w.work7();
    // The state file is under a directory of its own: the product's .pi is
    // a tracked file of the clone, not a leftover.
    let ws = &w.ws;
    fs::create_dir_all(ws.join(".git/hooks")).unwrap();
    fs::create_dir_all(ws.join("agent-state")).unwrap();
    let hook = format!("#!/bin/sh\ntouch \"{}\"\n", w.path("ran-hook").display());
    for h in ["post-checkout", "reference-transaction"] {
        let p = ws.join(".git/hooks").join(h);
        fs::write(&p, &hook).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let t = w.t().display().to_string();
    git_out(
        ws,
        &[
            "config",
            "core.fsmonitor",
            &format!("touch {t}/ran-fsmonitor; false"),
        ],
    );
    git_out(
        ws,
        &["config", "core.sshCommand", &format!("touch {t}/ran-ssh")],
    );
    fs::write(ws.join("left-over.txt"), "left\n").unwrap();
    fs::write(
        ws.join("agent-state/9.json"),
        "{\"pipelineState\":{\"status\":\"merged\"}}\n",
    )
    .unwrap();
    w.clear_calls();
    let r = w.work7();
    (w, r)
}

/// Every program a world starts is given the tests' resolver, an address
/// that reads, and git a mail address, so none asks the machine's resolver
/// or reaches the network (tehas-app/tehas-factory#5771).
#[test]
fn every_run_of_a_world_names_the_tests_resolver_and_a_mail_address() {
    let w = World::new("work-resolver");
    let r = w.sh(&tehas_core::testing::given(
        tehas_adapter_api::names::TEST_RESOLVER,
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    tehas_core::testing::asks_nothing(&r.out);
}

#[test]
fn what_an_earlier_cycle_left_in_the_workspace_is_gone_and_the_host_runs_none_of_it() {
    let (w, r) = planted("host-left");
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(ran(&w), 0);
    for p in ["left-over.txt", "agent-state", ".git/hooks/post-checkout"] {
        assert!(!w.ws.join(p).exists(), "{p} is there");
    }
    // The gate of the product is in the clone, as in the commit it was made at.
    assert_eq!(read(w.ws.join(".pi/verify-cmd")), "scripts/verify.sh");
    let fsmonitor = tehas_core::testing::git()
        .arg("-C")
        .arg(&w.ws)
        .args(["config", "--get", "core.fsmonitor"])
        .output()
        .unwrap();
    assert!(!fsmonitor.status.success(), "core.fsmonitor is set");
    assert_eq!(
        git_out(&w.ws, &["rev-parse", "HEAD"]),
        git_out(&w.upstream, &["rev-parse", "main"])
    );
}

#[test]
fn what_a_stopped_cycle_left_is_kept_beside_the_new_workspace_not_deleted() {
    let (w, _) = planted("host-kept");
    let k = kept(&w);
    assert_eq!(read(k.join("left-over.txt")), "left");
    assert_eq!(
        git_out(&k, &["config", "--get", "core.fsmonitor"]),
        format!("touch {}/ran-fsmonitor; false", w.t().display())
    );
}

#[test]
fn the_kept_workspace_is_given_to_no_container() {
    let (w, _) = planted("host-kept-hidden");
    lacks(&all_docker_args(&w), "before-retry");
}

/// The case before, and a second retry.
fn retried(name: &str) -> World {
    let (w, _) = planted(name);
    fs::write(w.ws.join("second.txt"), "second\n").unwrap();
    w.work7();
    w
}

/// Each start sets the last workspace aside under a name of its own, so none is
/// replaced, and one that nobody can write stands in no start's way.
#[test]
fn every_retry_keeps_what_each_cycle_before_it_left() {
    let w = retried("host-second");
    let k = kept(&w);
    let mode = fs::metadata(&k).unwrap().permissions().mode();
    fs::set_permissions(&k, fs::Permissions::from_mode(mode & !0o222)).unwrap();
    fs::write(w.ws.join("third.txt"), "third\n").unwrap();
    let r = w.work7();
    assert_eq!(ran(&w), 0);
    let to = format!("goes to {}.before-retry.", w.ws.display());
    has(&r.out, &to);
    fs::set_permissions(&k, fs::Permissions::from_mode(mode)).unwrap();
    let names = fs::read_dir(w.home.join("work")).unwrap().flatten();
    let aside: Vec<PathBuf> = names
        .map(|e| e.path())
        .filter(|p| p.display().to_string().contains(".before-retry."))
        .collect();
    let holds = |file: &str| aside.iter().filter(|p| p.join(file).exists()).count();
    assert_eq!(aside.len(), 3, "{aside:?}");
    for file in ["left-over.txt", "second.txt", "third.txt"] {
        assert_eq!(holds(file), 1, "{file}");
        assert!(!w.ws.join(file).exists(), "{file}");
    }
    assert!(!aside
        .iter()
        .any(|p| p.display().to_string().contains("starting")));
}

/// The result of a run can remove a workspace, so it is of that run alone: a client of
/// an earlier one, which has the earlier file open still, writes into no later result.
#[test]
fn the_result_of_a_run_is_a_file_of_its_own() {
    use std::io::Write as _;
    let w = World::new("host-result-own");
    let result = Home::new(&w.home).cycle_note(7, "result.json");
    fs::create_dir_all(result.parent().unwrap()).unwrap();
    fs::write(&result, "earlier\n").unwrap();
    let mut earlier = fs::OpenOptions::new().append(true).open(&result).unwrap();
    w.container("says blocked; exit 10");
    let r = w.work7();
    earlier.write_all(b"late\n").unwrap();
    let said = read(&result);
    assert!(said.contains("schemaVersion"), "{said}: {}", r.out);
    assert!(
        !said.contains("earlier") && !said.contains("late"),
        "{said}"
    );
}

/// Docker falls silent while a start checks its push, so it is not known that nothing
/// of the issue is at work when the clone is to take the workspace's place: no container
/// runs, and the last workspace stands where it was.
#[test]
fn a_start_that_cannot_take_the_place_runs_no_container() {
    let w = retried("host-no-place");
    fs::write(w.ws.join("third.txt"), "third\n").unwrap();
    clear_docker(&w);
    fs::write(w.path("push-slow"), "").unwrap();
    let silent = w.sh_spawn(
        "for _ in $(seq 300); do [ -e \"$T/slow-began\" ] && break; \"$(command -pv sleep)\" 0.1; done
: >\"$T/docker-silent\"; : >\"$T/slow-goes-on\"",
    );
    let r = w.work7();
    let _ = silent.wait_with_output();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "docker did not say whether a container of #7 is left",
    );
    has(&r.out, &format!("left is at: {}", w.ws.display()));
    lacks(&w.calls(DOCKER_BIN), "work-lean");
    assert_eq!(read(w.ws.join("third.txt")), "third");
}

/// A container that outlived its cycle may still be at work in the workspace, so
/// nothing of it is moved until docker says that none is left.
#[test]
fn a_retry_moves_nothing_until_the_containers_of_its_issue_are_gone() {
    for (file, left, why) in [
        (
            "docker-silent",
            "",
            "docker did not say whether a container of #7 is left",
        ),
        (
            "rm-fails",
            "tehas-work-7",
            "its container tehas-work-7 is still there",
        ),
        (
            "rm-fails",
            "tehas-finish-7-41",
            "its container tehas-finish-7-41 is still there",
        ),
        (
            "rm-fails",
            "tehas-prepare-7-41",
            "its container tehas-prepare-7-41 is still there",
        ),
    ] {
        let w = retried("host-left-container");
        fs::write(w.ws.join("third.txt"), "third\n").unwrap();
        // The scratch of the issue is the /tmp of a container that is still there.
        let scratch = w.path("scratch");
        w.minimal(&[&format!("TEHAS_SCRATCH_DIR={}", scratch.display())]);
        let in_use = scratch.join("widget-7/in-use");
        fs::create_dir_all(in_use.parent().unwrap()).unwrap();
        fs::write(&in_use, "x").unwrap();
        clear_docker(&w);
        fs::write(w.path(file), "").unwrap();
        fs::write(w.path("containers"), format!("{left}\n")).unwrap();
        let r = w.work7();
        assert_eq!(r.rc, 78, "{}", r.out);
        let left_so = format!("{why}, so nothing of #7 was touched, not starting a cycle");
        has(&r.out, &left_so);
        let note = Home::new(&w.home).cycle_note(7, "refused");
        assert_eq!(read(note).trim_end(), "container-left");
        assert_eq!(read(w.ws.join("third.txt")), "third");
        assert_eq!(read(kept(&w).join("second.txt")), "second");
        assert!(in_use.exists(), "{}", r.out);
        lacks(&w.calls(DOCKER_BIN), "work-lean");
        // Docker answers again: what was left is ended, and the cycle starts.
        fs::remove_file(w.path(file)).unwrap();
        w.work7();
        assert_eq!(read(kept(&w).join("third.txt")), "third");
        assert!(!in_use.exists());
        has(&w.calls(DOCKER_BIN), "work-lean");
    }
}

#[test]
fn a_commit_the_cycle_made_on_its_own_branch_does_not_reach_the_next_cycle() {
    let w = World::new("host-planted-commit");
    w.work7();
    work::commit(&w.ws, "planted", None);
    w.work7();
    let main = git_out(&w.upstream, &["rev-parse", "main"]);
    assert_eq!(git_out(&w.ws, &["rev-parse", "HEAD"]), main);
    assert_eq!(git_out(&w.checkout, &["rev-parse", "main"]), main);
}

// --- The issue's lock ----------------------------------------------------------

/// Another process holds the issue's lock until it is killed.
fn hold_lock(w: &World) -> Child {
    let lock = lockf(w);
    let child = Command::new("flock")
        .arg(&lock)
        .args(["sleep", "300"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..600 {
        if !lock_free(&lock) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    child
}

#[test]
fn a_cycle_of_the_same_issue_that_holds_its_lock_is_left_alone_exit_5_nothing_moved_no_container() {
    let w = World::new("host-locked");
    w.work7();
    fs::write(w.ws.join("held.txt"), "mine\n").unwrap();
    clear_docker(&w);
    let mut holder = hold_lock(&w);
    let r = w.work7();
    let _ = holder.kill();
    let _ = holder.wait();
    assert_eq!(r.rc, 5, "{}", r.out);
    has(
        &r.out,
        "tehas work: a cycle for #7 is running, not starting another",
    );
    assert_eq!(read(w.ws.join("held.txt")), "mine");
    assert!(!kept(&w).join("held.txt").exists());
    assert_eq!(docker_runs(&w), 0);
    lacks(&w.calls(DOCKER_BIN), "run ");
}

#[test]
fn under_tehasbot_cycle_the_lock_it_holds_is_handed_down_as_fd_9_and_the_cycle_starts() {
    let w = World::new("host-fd9");
    w.work7();
    let r = w.sh(&format!(
        "exec 9>'{}' && flock -n 9 || exit 99; \"{}\" 7",
        lockf(&w).display(),
        w.work_cmd().display()
    ));
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &w.cycle_args().join(" "),
        &format!("{RUNNER} work-lean 7 --timeout 360 --json --base main"),
    );
}

#[test]
fn a_run_by_hand_holds_the_issues_lock_while_its_container_runs_and_lets_go_at_the_end() {
    let w = World::new("host-lock-held");
    w.work7();
    let lock = lockf(&w);
    w.fs(
        "container.sh",
        format!(
            "if flock -n '{}' true; then echo free; else echo held; fi >\"$T/lock.seen\"\n",
            lock.display()
        ),
    );
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(read(w.path("lock.seen")), "held");
    assert!(lock_free(&lock));
}

#[test]
fn another_issues_workspace_and_transcripts_are_left_alone() {
    let w = World::new("host-other-issue");
    let files = [
        "home/tehas/work/widget-9/notes.txt",
        "home/tehas/work/widget-9.state/note.json",
        "home/.pi/agent/ensemble-runs/issue-9/a-1-coder.json",
    ];
    for f in files {
        w.fs(f, "keep\n");
    }
    w.work7();
    for f in files {
        assert_eq!(read(w.path(f)), "keep", "{f}");
    }
    let args = all_docker_args(&w);
    lacks(&args, "widget-9");
    lacks(&args, "issue-9");
}

// --- The live view ------------------------------------------------------------

/// The console of the tree is a stub with this body.
fn console_is(w: &World, body: &str) {
    w.stub("console", body);
    fs::rename(w.path("bin/console"), w.tree.join("libexec/console")).unwrap();
}

#[test]
fn the_cycles_status_line_is_the_drivers_last_notice_published_as_the_consoles_mask_leaves_it() {
    let w = World::new("host-status-line");
    w.fs(
        "container.sh",
        r#"cat >&2 <<'LINES'
{"v":1,"kind":"step-started","event":{"step":"develop"}}
{"v":1,"kind":"log","message":"step 3 of the cycle"}
{"v":1,"kind":"log","unstable":true,"message":"not this"}
LINES
"#,
    );
    // This stub is the console's mask: the page's line is what it left in
    // the now file.
    console_is(
        &w,
        r#"now= prev=
for a in "$@"; do [ "$prev" = --now ] && now=$a; prev=$a; done
[ -n "$now" ] || exit 0
sed "s/cycle/[masked]/" >"$now.new" <<NOTICE
develop
step 3 of the cycle
NOTICE
mv "$now.new" "$now""#,
    );
    w.container_waits_for_step("develop");
    // The view is published from the cycle's heartbeats.
    w.under_cycle();
    w.work7();
    let v = running(&w);
    assert_eq!(v["last"]["statusText"], "step 3 of the [masked]");
    assert_eq!(v["last"]["step"], "develop");
}

#[test]
fn no_command_writes_to_pi_through_a_fifo() {
    let hits: Vec<PathBuf> = files_under(&root().join("libexec"))
        .into_iter()
        .filter(|p| {
            p.is_file()
                && fs::read(p)
                    .unwrap()
                    .windows(3)
                    .any(|w| w == b">&4".as_slice())
        })
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
}

#[test]
fn without_a_console_the_command_stops_with_78_and_publishes_nothing_of_the_cycle() {
    let w = World::new("host-no-console");
    w.under_cycle();
    w.work7();
    let console = w.tree.join("libexec/console");
    fs::rename(&console, w.path("console.kept")).unwrap();
    w.under_cycle();
    let before = fs::read_to_string(w.live.join("running.json")).unwrap();
    // Only the console of this tree may answer, as on a host.
    let r = w.sh(&format!(
        "env -u TEHAS_WATCH_TICK -u TEHAS_CONSOLE_CMD -u TEHAS_WATCH_CLOCK \"{}\" 7",
        w.work_cmd().display()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!(
            "no console beside this command at {}, run install.sh",
            console.display()
        ),
    );
    assert_eq!(
        fs::read_to_string(w.live.join("running.json")).unwrap(),
        before
    );
}

#[test]
fn a_console_that_writes_no_now_file_leaves_the_status_line_empty() {
    let w = World::new("host-no-now");
    // The driver has a notice and the console a line to give: the status is
    // empty only for want of a now file.
    w.fs(
        "container.sh",
        r#"cat >&2 <<'LINES'
{"v":1,"kind":"step-started","event":{"step":"develop"}}
{"v":1,"kind":"log","message":"step 3 of the cycle"}
{"v":1,"kind":"log","unstable":true,"message":"not this"}
LINES
"#,
    );
    w.fs("now.step", "develop");
    w.fs("now.text", "step 3 of the cycle");
    w.touch("now.off");
    w.under_cycle();
    w.work7();
    let v = running(&w);
    assert_eq!(
        json!([v["last"]["statusText"], v["last"]["status"]]),
        json!(["", "running"])
    );
}

/// Another cycle on the store: `running`, `status`, its last heartbeat at
/// `updated` (epoch), started a minute before it.
fn other(w: &World, issue: u64, running: bool, status: &str, updated: i64) {
    let now = tehas_core::time::now() as i64;
    w.live_cycle(
        issue,
        running,
        status,
        "develop",
        now - updated + 60,
        now - updated,
    );
}

fn now() -> i64 {
    tehas_core::time::now() as i64
}

/// The runs of the live view in the order the cases make them, up to `upto`:
/// 1 alone, 2 with 9 running, 3 with 5 ended long ago, 4 with 11 quiet.
fn views(name: &str, upto: u32) -> World {
    let w = World::new(name);
    w.under_cycle();
    w.work7();
    if upto >= 2 {
        other(&w, 9, true, "running", now());
        w.under_cycle();
        w.work7();
    }
    if upto >= 3 {
        other(&w, 5, false, "handoff", 1000);
        w.under_cycle();
        w.work7();
    }
    if upto >= 4 {
        other(&w, 11, true, "running", now() - 300);
        w.under_cycle();
        // Cycle 11 is lost two minutes after its last heartbeat. The container
        // waits until it sees 11 shown as lost, then for the next second.
        w.container(&format!(
            r#"for _ in $(seq 300); do [ "$(jq -r .status "{}/cycles/11.json" 2>/dev/null)" = lost ] && break; "$nap" 0.1; done
s=$(date +%s); while [ "$(date +%s)" = "$s" ]; do "$nap" 0.1; done"#,
            w.live.display()
        ));
        w.work7();
        w.rm("container.sh");
    }
    w
}

#[test]
fn the_cycles_heartbeat_is_published_as_a_live_file_of_its_own_and_the_view_has_it_as_the_last_one()
{
    let w = views("host-view-own", 1);
    let c = json_at(w.live.join("cycles/7.json"));
    assert_eq!(
        json!([c["issue"], c["running"], c["console"]]),
        json!([7, false, "console-7.txt"])
    );
    let v = running(&w);
    assert_eq!(
        json!([v["cycles"].as_array().unwrap().len(), v["last"]["issue"]]),
        json!([0, 7])
    );
}

#[test]
fn another_cycle_that_is_running_is_in_the_view_beside_it() {
    let w = views("host-view-other", 2);
    let v = running(&w);
    let mut got: Vec<Value> = v["cycles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["issue"].clone())
        .collect();
    got.push(v["last"]["issue"].clone());
    assert_eq!(got, [json!(9), json!(7)]);
    assert_eq!(v["cycles"][0]["console"], "console-9.txt");
}

#[test]
fn a_finished_cycle_that_is_not_the_last_one_leaves_the_view_and_the_disk() {
    let w = views("host-view-finished", 3);
    let mut files: Vec<String> = fs::read_dir(w.live.join("cycles"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    files.sort();
    assert_eq!(files, ["7.json", "9.json"]);
    assert_eq!(running(&w)["last"]["issue"], 7);
}

#[test]
fn a_cycle_that_has_been_quiet_for_two_minutes_is_no_longer_shown_as_running() {
    let w = views("host-view-quiet", 4);
    let v = running(&w);
    let issues: Vec<Value> = v["cycles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["issue"].clone())
        .collect();
    // Cycle 9 of the case before is still heard from.
    assert_eq!(json!([issues, v["last"]["issue"]]), json!([[9], 7]));
    let lost: Vec<Value> = json_at(w.live.join("endings.json"))
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["issue"] == 11)
        .map(|e| e["status"].clone())
        .collect();
    assert_eq!(lost, [json!("lost")]);
}

#[test]
fn a_cycle_with_no_start_on_record_runs_and_says_once_that_its_heartbeat_is_not_on_record() {
    let w = World::new("host-no-start");
    w.fresh();
    let r = w.work7();
    assert_eq!(
        r.out
            .lines()
            .filter(|l| l.contains("the heartbeat of #7 is not on record (nocycle)"))
            .count(),
        1,
        "{}",
        r.out
    );
    assert!(!w.live.join("cycles/7.json").exists());
}

#[test]
fn a_cycle_that_is_stopped_is_recorded_as_interrupted() {
    let w = World::new("host-interrupted");
    // The cycle's call stays alive until docker stop is called.
    w.container(r#""$nap" 60 >/dev/null 2>&1 & echo $! >"$T/sleeper.pid"; wait"#);
    w.under_cycle();
    // Every wait is bounded. The live file says running only after the trap is set.
    let r = w.sh(&format!(
        "\"{work}\" 7 >\"$T/work.out\" 2>&1 & pid=$!
for _ in $(seq 600); do [ \"$(jq -r .running \"{live}/cycles/7.json\" 2>/dev/null)\" = true ] && break; sleep 0.1; done
kill -TERM $pid; wait $pid; echo rc=$?",
        work = w.work_cmd().display(),
        live = w.live.display()
    ));
    has(&r.out, "rc=2");
    has(&w.calls(DOCKER_BIN), "stop -t 10 tehas-work-7");
    let c = json_at(w.live.join("cycles/7.json"));
    assert_eq!(
        json!([c["running"], c["status"]]),
        json!([false, "interrupted"])
    );
}

// --- What is kept on record ----------------------------------------------------

const COMMIT40: &str = "0123456789abcdef0123456789abcdef01234567";

fn image_id() -> String {
    format!("sha256:{}", "e".repeat(64))
}

/// `<image> <rukas_commit>` of the cycle on record, null as `null`.
fn image_row(w: &World) -> String {
    let c = &w.row(&["cycle-show", "7"])["cycle"];
    let s = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    format!("{} {}", s(&c["image"]), s(&c["rukas_commit"]))
}

#[test]
fn the_images_id_and_the_pi_rukas_commit_of_its_label_are_on_record_read_before_the_container_starts(
) {
    let w = World::new("host-image-record");
    w.fresh();
    w.under_cycle();
    w.fs("image.inspect", format!("{} {COMMIT40}\n", image_id()));
    // What the cycle's record holds as the container runs.
    w.container(r#""$T/store-bin" cycle-show 7 >"$T/calls/at-run.json"; says handoff"#);
    w.work7();
    assert_eq!(image_row(&w), format!("{} {COMMIT40}", image_id()));
    let at_run: Value = serde_json::from_str(&w.calls("at-run.json")).unwrap();
    assert_eq!(at_run["cycle"]["image"], image_id().as_str());
    assert!(at_run["cycle"]["settings"]
        .as_object()
        .is_some_and(|s| s.contains_key("PI_ENSEMBLE_SUBAGENT_MODEL")));
    let docker = w.calls(DOCKER_BIN);
    has(
        &docker,
        &format!(
            "image inspect --format {{{{.Id}}}} {{{{index .Config.Labels \"tehas.rukas\"}}}} {}",
            w.image
        ),
    );
    let inspect = docker.lines().position(|l| l.starts_with("image inspect"));
    let run = docker
        .lines()
        .position(|l| l.contains("pi-rukas-headless work-lean "));
    assert!(
        matches!((inspect, run), (Some(a), Some(b)) if a < b),
        "{docker}"
    );
}

#[test]
fn an_image_without_the_label_is_on_record_by_its_id_alone() {
    let w = World::new("host-image-no-label");
    w.fresh();
    w.under_cycle();
    w.fs("image.inspect", format!("{} \n", image_id()));
    w.work7();
    assert_eq!(image_row(&w), format!("{} null", image_id()));
}

#[test]
fn an_answer_that_is_not_an_image_id_puts_none_on_record_nor_a_commit_that_is_no_commit() {
    let w = World::new("host-image-bad");
    w.fresh();
    w.under_cycle();
    w.fs("image.inspect", "not-an-id 0123456 $(touch x)\n");
    w.work7();
    assert!(w.row(&["cycle-show", "7"])["cycle"]["image"].is_null());
    w.fs("image.inspect", format!("{} not-a-commit\n", image_id()));
    w.work7();
    assert_eq!(image_row(&w), format!("{} null", image_id()));
}

#[test]
fn an_image_id_that_was_cut_off_is_none_and_the_cycle_runs_the_tag() {
    let w = World::new("host-image-held");
    w.fresh();
    w.under_cycle();
    w.env("TEHAS_STOP_WAIT", "2");
    w.fs("image.inspect", format!("{} {COMMIT40}\n", image_id()));
    w.fs("image-held", "");
    w.work7();
    assert!(w.row(&["cycle-show", "7"])["cycle"]["image"].is_null());
    let run = w.cycle_args();
    assert!(run.contains(&w.image), "{run:?}");
    assert!(!run.contains(&image_id()), "{run:?}");
}

#[test]
fn run_on_its_own_tehas_work_puts_nothing_on_a_cycles_record() {
    let w = World::new("host-image-by-hand");
    w.fresh();
    w.fs("image.inspect", format!("{} {COMMIT40}\n", image_id()));
    w.work7();
    assert!(w.row(&["cycle-show", "7"])["cycle"].is_null());
}

#[test]
fn what_the_container_is_given_of_the_settings_is_on_record_before_it_starts_with_the_cycles_running(
) {
    let w = World::new("host-settings-record");
    w.fresh();
    w.under_cycle();
    w.fs("image.inspect", format!("{} {COMMIT40}\n", image_id()));
    w.container("says handoff");
    let r = w.work7();
    assert_eq!(r.rc, 0, "{}", r.out);
    let f = w.row(&["cycle-show", "7"])["cycle"]["settings"].clone();
    let mut keys: Vec<&String> = f
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with("PI_ENSEMBLE_"))
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "PI_ENSEMBLE_CYCLE_DEADLINE",
            "PI_ENSEMBLE_HANDOFF_CHANNEL",
            "PI_ENSEMBLE_HANDOFF_TIMEOUT_MS",
            "PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS",
            "PI_ENSEMBLE_LEAN_DIRECT_LAND",
            "PI_ENSEMBLE_LEAN_MERGE",
            "PI_ENSEMBLE_MAX_WORKSTREAMS",
            "PI_ENSEMBLE_SANDBOX_MODE",
            "PI_ENSEMBLE_SPAWN_TIMEOUT_MS",
            "PI_ENSEMBLE_SUBAGENT_MODEL",
            "PI_ENSEMBLE_SUBAGENT_PROVIDER",
            "PI_ENSEMBLE_VERIFY_CONCURRENCY",
            "PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS",
            "PI_ENSEMBLE_VERIFY_TIMEOUT_MS",
            "PI_ENSEMBLE_WORKSPACE_ROOT",
        ]
    );
    let text = |k: &str| f[k].as_str().map_or_else(|| f[k].to_string(), String::from);
    assert_eq!(text("PI_ENSEMBLE_SUBAGENT_MODEL"), "test-model");
    assert_eq!(text("PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS"), "1800000");
    assert_eq!(text("PI_ENSEMBLE_WORKSPACE_ROOT"), "[withheld]");
    // This command holds the issue's lock, so it counts itself.
    assert_eq!(text("concurrentCycles"), "1");
    let f = f.to_string();
    lacks(&f, "GH_TOKEN");
    lacks(&f, "ghs_app");
    // The file it was handed in is gone.
    let left: Vec<PathBuf> = files_under(&w.home.join("tmp"))
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("settings."))
        })
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

// --- The container's counts -----------------------------------------------------

fn scope(w: &World, id: &str) -> PathBuf {
    w.path(&format!("cgroup/tehas.slice/docker-{id}.scope"))
}

/// A container that runs until the watch has read its counts, then its scope
/// goes with it, and it runs on until the watch has looked once more.
fn scope_goes(w: &World) {
    w.container(&format!(
        "looked; looked; rm -rf '{}'; looked; looked",
        scope(w, &w.cid).display()
    ));
}

#[test]
fn the_containers_oom_kill_count_is_printed_and_written_to_the_state_directory_and_is_not_read_from_the_slice(
) {
    let w = World::new("host-oom");
    w.fresh();
    w.slice_good();
    w.slice_child(&w.cid, 1000, 0, "max", 3);
    w.slice_child(&slice_id('b'), 1000, 0, "max", 5);
    w.fs(
        "cgroup/tehas.slice/memory.events",
        "low 0\nhigh 0\nmax 9\noom 9\noom_kill 9\n",
    );
    // The scope goes with the container: the count is the last one seen.
    scope_goes(&w);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "tehas work: 3 processes in this cycle's container were killed for memory",
    );
    assert_eq!(read(&w.oom_file), "3");
    assert!(!w.cid_file.exists());
}

fn kill_line(id: &str) -> String {
    format!("oom-kill:constraint=CONSTRAINT_MEMCG,nodemask=(null),oom_memcg=/tehas.slice/docker-{id}.scope,task_memcg=/tehas.slice/docker-{id}.scope,task=pi,pid=9,uid=1001\n")
}

#[test]
fn kills_after_the_last_look_at_the_scope_are_counted_from_the_kernel_log_this_containers_alone() {
    let w = World::new("host-oom-kernel");
    w.fresh();
    w.slice_good();
    w.slice_child(&w.cid, 1000, 0, "max", 1);
    // One line of each kill with its cgroup. The scope goes at once with the
    // kills that ended the cycle, before a tick could see them.
    w.fs(
        "kernel.log",
        format!(
            "{}{}Memory cgroup out of memory: Killed process 9 (pi)\n",
            kill_line(&w.cid),
            kill_line(&slice_id('b'))
        ),
    );
    w.container(&format!(
        r#""$nap" 1; {{ for i in 1 2 3 4; do echo 'oom-kill:constraint=CONSTRAINT_MEMCG,task_memcg=/tehas.slice/docker-{cid}.scope,task=pi'; done; }} >>'{log}'; rm -rf '{scope}'; exit 137"#,
        cid = w.cid,
        log = w.path("kernel.log").display(),
        scope = scope(&w, &w.cid).display()
    ));
    let r = w.work7();
    assert_eq!(r.rc, 137, "{}", r.out);
    let said = "tehas work: 5 processes in this cycle's container were killed for memory (pi)";
    has(&r.out, said);
    assert_eq!(read(&w.oom_file), "5");
    has(&read(w.live.join("console-7.txt")), said);
    let j = w.calls("journalctl");
    has(&j, "-k");
    has(&j, "--since @");
}

#[test]
fn a_kernel_log_that_cannot_be_read_or_says_fewer_leaves_the_count_of_the_scope() {
    let w = World::new("host-oom-fewer");
    w.fresh();
    w.slice_good();
    w.slice_child(&w.cid, 1000, 0, "max", 3);
    w.fs("kernel.log", kill_line(&w.cid));
    scope_goes(&w);
    w.work7();
    assert_eq!(read(&w.oom_file), "3");
    w.rm("kernel.log");
    w.fresh();
    w.slice_good();
    w.slice_child(&w.cid, 1000, 0, "max", 3);
    scope_goes(&w);
    w.work7();
    assert_eq!(read(&w.oom_file), "3");
}

#[test]
fn the_starts_the_pids_limit_refused_are_printed_and_written_to_the_state_directory() {
    let w = World::new("host-pids");
    w.fresh();
    w.slice_good();
    let b = slice_id('b');
    w.slice_child(&w.cid, 1000, 0, "max", 0);
    w.slice_child(&b, 1000, 0, "max", 0);
    fs::write(scope(&w, &w.cid).join("pids.events"), "max 41\n").unwrap();
    fs::write(scope(&w, &b).join("pids.events"), "max 7\n").unwrap();
    scope_goes(&w);
    let r = w.work7();
    has(
        &r.out,
        "tehas work: this cycle's container reached its limit of processes, 41 starts were refused",
    );
    assert_eq!(read(&w.forks_file), "41");
    lacks(&r.out, "killed for memory");
}

#[test]
fn the_pids_limit_the_container_reached_goes_on_the_second_line_of_the_count() {
    let w = World::new("host-pids-max");
    w.fresh();
    w.slice_good();
    w.slice_child(&w.cid, 1000, 0, "max", 0);
    fs::write(scope(&w, &w.cid).join("pids.events"), "max 21\n").unwrap();
    fs::write(scope(&w, &w.cid).join("pids.max"), "2048\n").unwrap();
    // The container stands until the watch has read: the clock says stalled,
    // the watch reads the counts while the container still stands and stops
    // it, and the scope goes with it then. No half-second stand waits for a
    // loaded machine to run it out before the first look.
    w.fs("clock.check", "stalled\n");
    w.container(&format!(
        r#""$nap" 120 >/dev/null 2>&1 & echo $! >"$T/sleeper.pid"; wait; rm -rf '{}'"#,
        scope(&w, &w.cid).display()
    ));
    w.work7();
    assert_eq!(read(&w.forks_file), "21\n2048");
}

#[test]
fn a_container_that_stayed_under_the_pids_limit_leaves_no_count_and_one_left_by_an_earlier_cycle_is_removed(
) {
    let w = World::new("host-pids-none");
    w.fresh();
    w.slice_good();
    fs::create_dir_all(w.forks_file.parent().unwrap()).unwrap();
    fs::write(&w.forks_file, "9\n").unwrap();
    w.slice_child(&w.cid, 1000, 0, "max", 0);
    fs::write(scope(&w, &w.cid).join("pids.events"), "max 0\n").unwrap();
    // The container stays under the limit until the watch has read it: the
    // stalled word makes the watch look at the counts and stop the container
    // itself, so no half-second stand waits for a loaded host to run it out.
    w.fs("clock.check", "stalled\n");
    w.container(r#""$nap" 120 >/dev/null 2>&1 & echo $! >"$T/sleeper.pid"; wait"#);
    let r = w.work7();
    lacks(&r.out, "limit of processes");
    assert!(!w.forks_file.exists());
}

/// The two docker clients of the cycle that sign or mount, the push check
/// and the container start, are given none of the host's own token: the
/// world stands a token in the host environment, the cycle runs whole, and
/// each named client's own recorded line answers none (the plan and the
/// dev session have this law; the cycle kept its record unread until now,
/// tehas-app/tehas-factory#5087).
#[test]
fn the_push_check_and_the_container_start_of_a_cycle_carry_not_the_hosts_token() {
    let w = World::new("clients-no-token");
    w.fresh();
    w.under_cycle();
    w.fs("image.inspect", format!("{} {COMMIT40}\n", image_id()));
    w.container("says handoff");
    w.env("GH_TOKEN", "hosts-own");
    let r = w.work7();
    assert_eq!(r.rc, 0, "{}", r.out);
    let mut checked = 0;
    for e in fs::read_dir(w.path("calls")).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Some(pid) = n.strip_prefix("docker.args.") else {
            continue;
        };
        if !pid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        // The stub records one argument to a line, so the words of a
        // client are read as one line joined with spaces before the
        // check asks for its words.
        let args = fs::read_to_string(e.path())
            .unwrap()
            .lines()
            .collect::<Vec<_>>()
            .join(" ");
        if args.contains(" push --dry-run ") || args.contains("work-lean") {
            let env = fs::read_to_string(w.path(&format!("calls/docker.env.{pid}"))).unwrap();
            assert_eq!(
                env.trim_end(),
                "GH_TOKEN=none",
                "the client of {args} was given the host token",
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 2, "the push check and the container start ran");
}

#[test]
fn a_cid_file_and_a_count_left_by_a_cycle_that_was_killed_outright_are_not_this_cycles() {
    let w = World::new("host-cid-left");
    w.fresh();
    w.slice_good();
    fs::create_dir_all(w.cid_file.parent().unwrap()).unwrap();
    fs::write(&w.cid_file, format!("{}\n", slice_id('b'))).unwrap();
    fs::write(&w.oom_file, "5\n").unwrap();
    w.slice_child(&slice_id('b'), 1000, 0, "max", 5);
    w.container(r#"touch "$T/calls/ran""#);
    let r = w.work7();
    assert!(w.path("calls/ran").exists());
    lacks(&r.out, "killed for memory");
    assert!(!w.cid_file.exists() && !w.oom_file.exists());
}

#[test]
fn a_cid_file_that_does_not_hold_a_container_id_reads_no_cgroup() {
    let w = World::new("host-cid-bad");
    w.fresh();
    w.fs("cid", "../../tehas.slice\n");
    w.fs("cgroup/tehas.slice/memory.events", "oom_kill 9\n");
    w.container(r#""$nap" 0.5"#);
    let r = w.work7();
    lacks(&r.out, "killed for memory");
    assert!(!w.oom_file.exists());
}
