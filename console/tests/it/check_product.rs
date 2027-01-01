//! `tehas check-product`: the product checkout against the contract. The
//! command as a host has it: bin/tehas of a tree beside the console, which
//! does the work (console/src/product.rs), and the tests of its parts are
//! beside its source. Moved from test/check_product_test.sh.

use crate::common;

use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use tehas_core::home::State;
use tehas_core::testing::{copy_exe, GIT_BIN};

/// The slice file the good systemctl answer names.
const SLICE_FILE: &str = "/etc/systemd/system/tehas.slice";
/// A slice of 8 GiB in its file on 16 CPUs: a container gets 2048m and 15.00.
const SLICE_MAX: &str = "8589934592";

/// The two files a product of the contract has beyond the settings.
fn good() -> Vec<&'static str> {
    vec!["AGENTS.md=rules", ".pi/verify-cmd=# the gate\nmake test"]
}

/// pi-rukas's .pi/worktree-setup, cut down: the tree comes from the main
/// checkout, found from the worktree with --git-common-dir.
fn linker() -> String {
    format!(
        r#"root=$(dirname "$({GIT_BIN} rev-parse --path-format=absolute --git-common-dir)"); ln -s "$root/extension/node_modules" extension/node_modules"#
    )
}

/// The uid and gid of this run, as the command asks `id` for them.
fn id(flag: &str) -> String {
    let out = Command::new("id").arg(flag).output().unwrap();
    assert!(out.status.success(), "id {flag}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn image(uid: &str) -> String {
    format!("tehas/pi-rukas:uid{uid}")
}

/// A program on this process's PATH, by its path.
fn on_path(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("no {name} on PATH"))
}

/// git with the test's identity, in `dir` when it names one.
fn g(dir: Option<&Path>, args: &[&str]) -> Run {
    let mut c = tehas_core::testing::git();
    c.args([
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "init.defaultBranch=main",
    ]);
    if let Some(d) = dir {
        c.arg("-C").arg(d);
    }
    c.args(args);
    run(c)
}

#[track_caller]
fn g_ok(dir: Option<&Path>, args: &[&str]) {
    let r = g(dir, args);
    assert_eq!(r.rc, 0, "git {args:?}: {}", r.out);
}

/// The scratch cgroup tree, started again: the controllers, and the slice's
/// pressure with both averages at 0.00. No child. (lib.sh's slice_state 0.00.)
fn slice_state(w: &World) {
    let root = w.t().join("cgroup");
    let _ = fs::remove_dir_all(&root);
    let slice = root.join("tehas.slice");
    fs::create_dir_all(&slice).unwrap();
    fs::write(
        root.join("cgroup.controllers"),
        "cpuset cpu io memory hugetlb pids rdma misc\n",
    )
    .unwrap();
    fs::write(
        slice.join("memory.pressure"),
        "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
    )
    .unwrap();
}

/// A host with the slice answer in place: the console and bin/tehas of a
/// tree, nproc of 16, an active slice of 8 GiB, and the cgroup tree. The
/// host is served: its programs reach the ports' fake over the real
/// sockets, the gh of the PATH is the denied one, and the check of a
/// product asks neither for anything.
fn host() -> World {
    let w = World::new("check-product");
    let tehas = w.t().join("tree/bin/tehas");
    if !tehas.exists() {
        copy_exe(root().join("bin/tehas"), &tehas).unwrap();
    }
    w.stub("nproc", "echo 16");
    w.stub(
        SYSTEMCTL_BIN,
        &format!(
            "printf '%s\\n' 'FragmentPath={SLICE_FILE}' 'ActiveState=active' 'MemoryMax={SLICE_MAX}'"
        ),
    );
    slice_state(&w);
    w.serve(served_world());
    w
}

/// A product on a scratch origin, with these files committed, and the
/// checkout where the settings expect it. Each argument is path=content.
fn product(w: &World, files: &[&str]) {
    let t = w.t();
    for rel in ["origin", "origin.git"] {
        let _ = fs::remove_dir_all(t.join(rel));
    }
    let _ = fs::remove_dir_all(&w.home);
    w.clear_calls();
    let origin = t.join("origin");
    fs::create_dir_all(&origin).unwrap();
    g_ok(Some(&origin), &["init", "-q"]);
    for spec in files {
        let (path, content) = spec.split_once('=').expect("path=content");
        let file = origin.join(path);
        if let Some(d) = file.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(file, format!("{content}\n")).unwrap();
    }
    g_ok(Some(&origin), &["add", "-A"]);
    g_ok(
        Some(&origin),
        &["commit", "-q", "--allow-empty", "-m", "one"],
    );
    g_ok(
        None,
        &[
            "clone",
            "-q",
            "--bare",
            &origin.display().to_string(),
            &t.join("origin.git").display().to_string(),
        ],
    );
    fs::create_dir_all(w.home.join("repos")).unwrap();
    let widget = w.home.join("repos/widget");
    g_ok(
        None,
        &[
            "clone",
            "-q",
            &t.join("origin.git").display().to_string(),
            &widget.display().to_string(),
        ],
    );
    // The origin a settings check expects: a GitHub name, read from the config.
    g_ok(
        Some(&widget),
        &[
            "config",
            "remote.origin.url",
            "https://github.com/acme/widget.git",
        ],
    );
    w.set_env(&[&format!("TEHAS_CGROUP_ROOT={}", t.join("cgroup").display())]);
    w.minimal(&[]);
    fs::write(
        t.join("instance/models.json"),
        "{\"providers\": {\"lab\": {\"models\": [{\"id\": \"big\"}]}}}\n",
    )
    .unwrap();
}

/// The checkout the settings expect.
fn widget(w: &World) -> PathBuf {
    w.home.join("repos/widget")
}

/// `tehas check-product <words>` as the file ran it: bin/tehas of the tree,
/// no TEHAS_CONSOLE, so the command finds the console as an installed one does.
fn check(w: &World, words: &[&str]) -> Run {
    let mut snippet = format!(
        "unset TEHAS_CONSOLE; {} check-product",
        w.t().join("tree/bin/tehas").display()
    );
    for word in words {
        snippet.push(' ');
        snippet.push_str(word);
    }
    w.sh(&snippet)
}

/// The docker stub of the file: `info` answers systemd on v2 and 16 CPUs,
/// every other call runs `body`.
fn docker_stub(w: &World, body: &str) {
    w.stub(
        DOCKER_BIN,
        &format!("if [ \"$1\" = info ]; then printf 'systemd 2\\n16\\n'; exit 0; fi\n{body}"),
    );
}

/// The gates' run of case "--sandbox runs setup...", reading the tree it was
/// given with -w and leaving its .pi for the case to read.
const RUN_LS_PI: &str = r#"case $1 in image) exit 0 ;; run) w=""; prev=""; for a in "$@"; do [ "$prev" != -w ] || w=$a; prev=$a; done; ls "$w/.pi" >"$T/calls/tree" 2>&1; exit "${RUN_RC:-0}" ;; esac"#;

/// The gates' run of case "the clone is a work branch...": the container's
/// script runs here, in the directory given with -w.
const RUN_BASH: &str = r#"case $1 in image) exit 0 ;; run) w=""; prev=""; for a in "$@"; do [ "$prev" != -w ] || w=$a; prev=$a; done; cd "$w" && bash -c "${@: -4:1}" "${@: -3}" ;; esac"#;

/// What stands in for the image: the container's command runs here, in the
/// directory given with -w, and finds only the programs of $T/img, so a tool
/// the image lacks is one that is not there. Where each container started is
/// recorded, one line each.
fn image_stub(w: &World) {
    fs::create_dir_all(w.t().join("img")).unwrap();
    for c in [
        "bash", "sh", GIT_BIN, "ln", "dirname", "mkdir", "test", "cat", "grep", "rm", "ls",
        "readlink", "env", "sed",
    ] {
        let link = w.t().join("img").join(c);
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(on_path(c), &link).unwrap();
    }
    // bun as pi-rukas's install leaves it: a tree in the directory it ran in.
    w.fx(
        "img/bun",
        &format!(
            "#!{}\nmkdir -p node_modules && echo \"$PWD\" >node_modules/done\nexit \"${{BUN_RC:-0}}\"\n",
            on_path("bash").display()
        ),
    );
    fs::set_permissions(w.t().join("img/bun"), fs::Permissions::from_mode(0o755)).unwrap();
    w.stub(
        DOCKER_BIN,
        "if [ \"$1\" = info ]; then printf 'systemd 2\\n16\\n'; exit 0; fi\ncase $1 in image) exit 0 ;; run)
  w=\"\"; c=0; i=0; prev=\"\"
  for a in \"$@\"; do i=$((i + 1)); [ \"$prev\" != -w ] || w=$a; [ \"$c\" != 0 ] || [ \"$a\" != -c ] || c=$i; prev=$a; done
  printf \"%s\\n\" \"$w\" >>\"$T/calls/where\"
  cd \"$w\" && PATH=$T/img exec bash \"${@:c}\" ;; esac",
    );
}

/// The state file of the last run, its text.
fn result(w: &World) -> String {
    read(&w.at().state(State::CheckProduct))
}

/// A file under `$T`, as `$(cat ...)` reads one: its text without the last
/// newlines.
fn cat(w: &World, rel: &str) -> String {
    read(&w.t().join(rel)).trim_end_matches('\n').to_string()
}

/// The scratch tree of the check: every path under the home's tmp.
fn tmp_count(w: &World) -> usize {
    let d = w.home.join("tmp");
    if !d.exists() {
        return 0;
    }
    tree(&d).len()
}

/// The `ok    install` lines of a run, as the file's grep did.
fn install_lines(out: &str) -> String {
    out.lines()
        .filter(|l| l.starts_with("ok    install"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The `run ` lines of the docker calls, as the file's grep did.
fn run_calls(w: &World) -> String {
    w.calls(DOCKER_BIN)
        .lines()
        .filter(|l| l.starts_with("run "))
        .collect::<Vec<_>>()
        .join("\n")
}

// --- the cases of the file ----------------------------------------------------

#[test]
fn a_product_that_keeps_the_contract_passes_and_the_result_is_written() {
    let w = host();
    product(&w, &good());
    let r = check(&w, &[]);
    assert_eq!(r.rc, 0);
    has(&r.out, "ok    origin");
    has(&r.out, "ok    default  cycles start from origin/main");
    has(&r.out, "ok    gate     .pi/verify-cmd: make test");
    has(&r.out, "no .pi/settings.json, the instance's model is used");
    let text = result(&w);
    assert_eq!(json_at(&text, "/ok"), "true");
    assert_eq!(json_at(&text, "/failures"), "[]");
    assert_eq!(json_at(&text, "/sandbox"), "null");
}

#[test]
fn a_reader_that_goes_away_is_exit_141_and_the_result_is_still_written() {
    let w = host();
    product(&w, &good());
    let tehas = w.t().join("tree/bin/tehas").display().to_string();
    let r = w.sh(&format!(
        "{{ sleep 0.3; {tehas} check-product 2>'{}/err'; }} | true; exit ${{PIPESTATUS[0]}}",
        w.t().display()
    ));
    assert_eq!(r.rc, 141);
    assert_eq!(read(&w.t().join("err")), "");
    let text = result(&w);
    assert_eq!(json_at(&text, "/ok"), "true");
    assert_eq!(json_at(&text, "/failures"), "[]");
}

#[test]
fn settings_missing_78_before_any_git_call() {
    let w = host();
    product(&w, &good());
    w.stub(GIT_BIN, "");
    w.instance(&["PI_ENSEMBLE_SUBAGENT_MODEL=x"]);
    let r = check(&w, &[]);
    assert_eq!(r.rc, 78);
    assert_eq!(w.calls(GIT_BIN), "");
    let _ = fs::remove_file(w.t().join("bin/git"));
}

#[test]
fn no_checkout_a_failed_check_3_and_it_is_named() {
    let w = host();
    product(&w, &good());
    fs::remove_dir_all(widget(&w)).unwrap();
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3);
    has(
        &r.out,
        &format!(
            "FAIL  origin   no product checkout at {}",
            widget(&w).display()
        ),
    );
}

#[test]
fn a_checkout_of_another_repository_fails_the_origin_check() {
    let w = host();
    product(&w, &good());
    g_ok(
        Some(&widget(&w)),
        &[
            "config",
            "remote.origin.url",
            "https://github.com/acme/other.git",
        ],
    );
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  origin   ");
    has(&r.out, "not of acme/widget");
}

#[test]
fn no_origin_head_named_with_the_command_that_sets_it() {
    let w = host();
    product(&w, &good());
    g_ok(Some(&widget(&w)), &["remote", "set-head", "origin", "-d"]);
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  default  origin/HEAD is not set");
}

/// The product's `release`, which keeps the contract where `main` does not, or
/// the other way round.
fn with_release(w: &World, main: &[&str], release: &[&str]) {
    product(w, main);
    let there = widget(w);
    g_ok(Some(&there), &["checkout", "-q", "--orphan", "release"]);
    g_ok(Some(&there), &["rm", "-rfq", "--ignore-unmatch", "."]);
    for spec in release {
        let (path, content) = spec.split_once('=').expect("path=content");
        let file = there.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("{content}\n")).unwrap();
    }
    g_ok(Some(&there), &["add", "-A"]);
    g_ok(
        Some(&there),
        &["commit", "-q", "--allow-empty", "-m", "two"],
    );
    g_ok(
        Some(&there),
        &["update-ref", "refs/remotes/origin/release", "HEAD"],
    );
}

/// Cycles start from TEHAS_BRANCH, so that is the branch looked at, whatever the
/// default one holds.
#[test]
fn the_branch_that_cycles_start_from_is_checked_and_named() {
    let w = host();
    with_release(&w, &[], &good());
    w.minimal(&["TEHAS_BRANCH=release"]);
    let r = check(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "ok    default  cycles start from origin/release");
    has(&r.out, "ok    gate     .pi/verify-cmd: make test");

    let w = host();
    with_release(&w, &good(), &["README=words"]);
    w.minimal(&["TEHAS_BRANCH=release"]);
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "FAIL  agents   no AGENTS.md");
}

/// Where a cycle may merge the check says so and that it has not looked at what
/// the branch requires. Both have to ask for it, the product on the branch that
/// cycles start from, and it is no failure and no part of the result.
#[test]
fn a_product_whose_cycles_may_merge_gets_a_note_and_no_failure() {
    const ASKS: &str = ".pi/work.json={\"version\": 1, \"autoMerge\": true}";
    const DOES_NOT: &str = ".pi/work.json={\"version\": 1, \"autoMerge\": false}";
    const TEXT: &str = ".pi/work.json={\"version\": 1, \"autoMerge\": \"true\"}";
    const NOTE: &str = "note  merge    a cycle may merge into release: TEHAS_CYCLE_MERGE is on and .pi/work.json asks for it. Not checked: whether release requires status checks";
    let on = "TEHAS_CYCLE_MERGE=on";
    let cases: [(&str, Option<&str>, Option<&str>, bool); 7] = [
        (on, None, Some(ASKS), true),
        ("TEHAS_CYCLE_MERGE=1", None, Some(ASKS), true),
        ("TEHAS_CYCLE_MERGE=off", None, Some(ASKS), false),
        ("", None, Some(ASKS), false),
        (on, None, Some(DOES_NOT), false),
        (on, None, Some(TEXT), false),
        // The default branch asks, and cycles do not start there.
        (on, Some(ASKS), None, false),
    ];
    for (setting, main, release, told) in cases {
        let w = host();
        let with = |more: Option<&'static str>| good().into_iter().chain(more).collect::<Vec<_>>();
        with_release(&w, &with(main), &with(release));
        let lines = ["TEHAS_BRANCH=release", setting];
        w.minimal(&lines[..if setting.is_empty() { 1 } else { 2 }]);
        let r = check(&w, &[]);
        let case = format!("{setting} {main:?} {release:?}: {}", r.out);
        assert_eq!(r.rc, 0, "{case}");
        assert_eq!(r.out.contains(NOTE), told, "{case}");
        assert_eq!(r.out.contains("before-a-cycle-may-merge"), told, "{case}");
        assert_eq!(r.out.contains("TEHAS_CYCLE_MERGE"), told, "{case}");
        assert_eq!(json_at(&result(&w), "/failures"), "[]", "{case}");
    }
}

#[test]
fn a_branch_that_the_checkout_does_not_have_is_a_failure_that_names_it() {
    let w = host();
    product(&w, &good());
    w.minimal(&["TEHAS_BRANCH=release"]);
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "no origin/release in ");
}

#[test]
fn sandbox_the_gates_run_on_the_branch_that_cycles_start_from() {
    let w = host();
    let gate = format!(
        ".pi/verify-cmd-full=test -f only-release && test \"$({GIT_BIN} rev-parse --abbrev-ref origin/HEAD)\" = origin/release"
    );
    with_release(
        &w,
        &good(),
        &[&good()[..], &["only-release=yes", gate.as_str()]].concat(),
    );
    w.minimal(&["TEHAS_BRANCH=release"]);
    docker_stub(&w, RUN_BASH);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "ok    sandbox  the gates passed");
}

#[test]
fn no_agents_md_and_a_gate_of_comments_only_each_named() {
    let w = host();
    product(&w, &[".pi/verify-cmd=# nothing yet"]);
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  agents   no AGENTS.md");
    has(&r.out, "FAIL  gate     no command in .pi/verify-cmd");
    let v: serde_json::Value = serde_json::from_str(&result(&w)).unwrap();
    assert_eq!(v["failures"].as_array().unwrap().len(), 2);
}

/// The host's settings of Pi, with this word on projects nobody was asked
/// about, or with none.
fn host_trusts(w: &World, trust: Option<&str>) {
    let home = w.sh("printf %s \"$HOME\"");
    let agent = Path::new(home.out.trim()).join(".pi/agent");
    assert!(agent.starts_with(w.t()), "a home of the test's own");
    fs::create_dir_all(&agent).unwrap();
    let text = trust.map_or("{}".to_string(), |word| {
        format!("{{\"defaultProjectTrust\": \"{word}\"}}")
    });
    fs::write(agent.join("settings.json"), text).unwrap();
}

#[test]
fn an_uncommitted_file_decides_nothing() {
    let w = host();
    product(&w, &[".pi/verify-cmd=make test"]);
    fs::write(widget(&w).join("AGENTS.md"), "rules\n").unwrap();
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  agents");
}

#[test]
fn a_product_model_the_instance_does_not_list_fails_only_where_a_cycle_reads_it() {
    let w = host();
    product(
        &w,
        &[
            &good()[..],
            &[".pi/settings.json={\"defaultProvider\": \"lab\", \"defaultModel\": \"big\"}"],
        ]
        .concat(),
    );
    let r = check(&w, &[]);
    assert_eq!(r.rc, 0);
    has(&r.out, "ok    model    .pi/settings.json names lab/big");
    product(
        &w,
        &[
            &good()[..],
            &[".pi/settings.json={\"defaultProvider\": \"lab\", \"defaultModel\": \"small\"}"],
        ]
        .concat(),
    );
    let words = format!(
        ".pi/settings.json names lab/small, which {}/models.json does not list",
        w.t().join("instance").display()
    );
    for trust in [None, Some("ask"), Some("always")] {
        host_trusts(&w, trust);
        let r = check(&w, &[]);
        if trust == Some("always") {
            assert_eq!(r.rc, 3, "{}", r.out);
            has(&r.out, &format!("FAIL  model    {words}"));
        } else {
            assert_eq!(r.rc, 0, "{trust:?}: {}", r.out);
            has(
                &r.out,
                &format!("note  model    {words}. No cycle reads that file"),
            );
            assert_eq!(json_at(&result(&w), "/failures"), "[]");
        }
    }
}

#[test]
fn sandbox_runs_setup_the_full_gate_and_the_smoke_in_the_image_on_a_clone() {
    let w = host();
    product(
        &w,
        &[
            &good()[..],
            &[
                ".pi/verify-cmd-full=make full",
                ".pi/smoke-cmd=make smoke",
                ".pi/worktree-setup=true",
            ],
        ]
        .concat(),
    );
    docker_stub(&w, RUN_LS_PI);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0);
    has(&r.out, "ok    sandbox  the gates passed");
    let run = run_calls(&w);
    has(&run, &format!("--user {}:{}", id("-u"), id("-g")));
    has(
        &run,
        "sh .pi/worktree-setup && sh -c \"$1\" && sh -c \"$2\" gates make full make smoke",
    );
    has(&read(&w.t().join("calls/tree")), "verify-cmd-full");
    assert_eq!(tmp_count(&w), 0);
    assert_eq!(json_at(&result(&w), "/sandbox"), "true");
}

#[test]
fn sandbox_the_clone_is_a_work_branch_one_empty_commit_past_the_default_branch_as_a_cycle_s_is() {
    let w = host();
    let verify_full = format!(
        ".pi/verify-cmd-full={GIT_BIN} rev-parse --verify origin/main && {GIT_BIN} rev-parse --verify origin/HEAD && test \"$({GIT_BIN} merge-base origin/main HEAD)\" != \"$({GIT_BIN} rev-parse HEAD)\" && test -z \"$({GIT_BIN} diff --name-only origin/main)\""
    );
    product(&w, &[&good()[..], &[verify_full.as_str()]].concat());
    docker_stub(&w, RUN_BASH);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0);
    has(&r.out, "ok    sandbox  the gates passed");
}

#[test]
fn sandbox_failing_gates_are_a_failure_no_image_is_exit_1() {
    let w = host();
    product(&w, &good());
    w.set_env(&["RUN_RC=2"]);
    docker_stub(&w, RUN_BASH);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  sandbox  the gates failed");
    assert_eq!(json_at(&result(&w), "/sandbox"), "false");
    docker_stub(&w, "exit 1");
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 1);
    has(&r.out, "no sandbox image");
}

#[test]
fn golden_every_line_of_a_run_that_fails_each_check_and_the_result_file() {
    let w = host();
    product(
        &w,
        &[".pi/verify-cmd=# nothing yet", ".pi/settings.json=[1]"],
    );
    let r = check(&w, &[]);
    assert_eq!(r.rc, 3);
    assert_eq!(
        r.out.replace(&w.t().display().to_string(), "@T"),
        "ok    origin   @T/home/tehas/repos/widget is a clone of acme/widget
ok    default  cycles start from origin/main
FAIL  agents   no AGENTS.md: tehas init-product proposes one
FAIL  gate     no command in .pi/verify-cmd: tehas init-product proposes one
note  model    .pi/settings.json is not valid JSON. No cycle reads that file, so none is held up: it counts for tehas dev, in a project that a person has trusted
ok    install  no lockfile and no .pi/install-cmd: nothing to install"
    );
    let text = result(&w);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines
            .iter()
            .copied()
            .filter(|l| !l.contains("\"at\":"))
            .collect::<Vec<_>>()
            .join("\n"),
        "{
  \"v\": 1,
  \"ok\": false,
  \"failures\": [
    \"no AGENTS.md: tehas init-product proposes one\",
    \"no command in .pi/verify-cmd: tehas init-product proposes one\"
  ],
  \"sandbox\": null
}"
    );
    let at = regex::Regex::new(r#"^  "at": "\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z",$"#).unwrap();
    assert!(
        at.is_match(lines[2]),
        "the time is not the second line: {}",
        lines[2]
    );
}

#[test]
fn golden_the_settings_of_a_model_read_as_jq_reads_them() {
    let w = host();
    product(
        &w,
        &[
            &good()[..],
            &[".pi/settings.json={\"defaultProvider\": false, \"defaultModel\": null}"],
        ]
        .concat(),
    );
    let r = check(&w, &[]);
    has(
        &r.out,
        "ok    model    .pi/settings.json names no model, the instance's is used",
    );
    product(&w, &[&good()[..], &[".pi/settings.json=null"]].concat());
    let r = check(&w, &[]);
    has(
        &r.out,
        "ok    model    .pi/settings.json names no model, the instance's is used",
    );
    product(
        &w,
        &[
            &good()[..],
            &[".pi/settings.json={\"defaultProvider\": \"a/b\", \"defaultModel\": 7}"],
        ]
        .concat(),
    );
    let r = check(&w, &[]);
    has(
        &r.out.replace(&w.t().display().to_string(), "@T"),
        "note  model    .pi/settings.json names a/b/7, which @T/instance/models.json does not list",
    );
}

#[test]
fn golden_the_origin_check_strips_a_slash_and_dot_git_and_says_what_it_found() {
    let w = host();
    product(&w, &good());
    g_ok(
        Some(&widget(&w)),
        &[
            "config",
            "remote.origin.url",
            "git@github.com:acme/widget.git/",
        ],
    );
    let r = check(&w, &[]);
    has(&r.out, "ok    origin   ");
    g_ok(
        Some(&widget(&w)),
        &[
            "config",
            "remote.origin.url",
            "https://github.com/acme/widget2.git",
        ],
    );
    let r = check(&w, &[]);
    has(
        &r.out.replace(&w.t().display().to_string(), "@T"),
        "FAIL  origin   @T/home/tehas/repos/widget is a checkout of https://github.com/acme/widget2, not of acme/widget",
    );
    g_ok(
        Some(&widget(&w)),
        &["config", "--unset", "remote.origin.url"],
    );
    let r = check(&w, &[]);
    has(
        &r.out.replace(&w.t().display().to_string(), "@T"),
        "FAIL  origin   @T/home/tehas/repos/widget is a checkout of nothing, not of acme/widget",
    );
}

#[test]
fn golden_the_docker_call_of_sandbox_one_argument_a_line_and_its_order() {
    let w = host();
    let uid = id("-u");
    let gid = id("-g");
    product(
        &w,
        &[
            &good()[..],
            &[
                ".pi/verify-cmd-full=make full",
                ".pi/smoke-cmd=make smoke",
                ".pi/worktree-setup=true",
            ],
        ]
        .concat(),
    );
    w.env("REAL_GIT", &on_path(GIT_BIN).display().to_string());
    docker_stub(
        &w,
        r#"case $1 in image) printf "%s\n" "$@" >"$T/calls/inspect"; exit 0 ;; run) printf "%s\n" "$@" >"$T/calls/argv"; "$REAL_GIT" -C "${@: -9:1}" log --format="%an %ae %s" -1 >"$T/calls/tip"; "$REAL_GIT" -C "${@: -9:1}/../clone" branch --show-current >>"$T/calls/tip" ;; esac"#,
    );
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0);
    assert_eq!(
        cat(&w, "calls/inspect"),
        format!("image\ninspect\n{}", image(&uid))
    );
    let dir = w.home.join("tmp/widget/check-product");
    let argv = regex::Regex::new(&format!(
        "{}[A-Za-z0-9]{{6}}",
        regex::escape(&format!("{}.", dir.display()))
    ))
    .unwrap()
    .replace_all(&cat(&w, "calls/argv"), "@DIR")
    .to_string();
    let argv = regex::Regex::new(r"(?m)^tehas-check-product-[A-Za-z0-9]{6}-")
        .unwrap()
        .replace_all(&argv, "@NAME-")
        .to_string();
    assert_eq!(
        argv,
        format!(
            "run
--pull=never
--rm
--name
@NAME-gates
--cgroup-parent
tehas.slice
--memory
2048m
--memory-swap
2048m
--memory-reservation
2g
--cpus
15.00
--pids-limit
4096
--cpu-shares
1024
--user
{uid}:{gid}
-e
HOME=/home/vscode
-v
@DIR:@DIR
-w
@DIR/tree
--entrypoint
bash
{}
-c
sh .pi/worktree-setup && sh -c \"$1\" && sh -c \"$2\"
gates
make full
make smoke",
            image(&uid)
        )
    );
    assert_eq!(
        cat(&w, "calls/tip"),
        "tehas tehas@localhost tehas check-product: no change\ntehas/check-product"
    );
}

#[test]
fn golden_with_no_setup_and_no_smoke_the_script_is_the_gate_and_the_smoke_is_an_empty_word() {
    let w = host();
    product(&w, &good());
    docker_stub(
        &w,
        r#"case $1 in image) exit 0 ;; run) printf "%s\n" "${@: -5}" >"$T/calls/argv" ;; esac"#,
    );
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0);
    assert_eq!(
        read(&w.t().join("calls/argv")),
        "-c\nsh -c \"$1\"\ngates\nmake test\n\n"
    );
}

#[test]
fn sandbox_gates_that_outlive_tehas_verify_timeout_are_killed_by_name_and_fail_the_check() {
    let w = host();
    let uid = id("-u");
    product(&w, &good());
    w.minimal(&["TEHAS_VERIFY_TIMEOUT=1"]);
    fs::write(
        w.t().join("instance/models.json"),
        "{\"providers\": {\"lab\": {\"models\": [{\"id\": \"big\"}]}}}\n",
    )
    .unwrap();
    docker_stub(
        &w,
        // The shell ran `exec sleep 30` and killed `$$`. The harness wrapper
        // runs the body in a subshell, so the pid of `$$` is not the sleep's
        // and killing it would leave the sleep holding the console's stdout
        // pipe open. Backgrounding records the sleep's own pid and the kill
        // reaches it; the stub then ends on its own, as in the shell.
        r#"case $1 in image) exit 0 ;; run) sleep 30 & echo $! >"$T/calls/run.pid"; wait ;; kill) kill "$(cat "$T/calls/run.pid")" ;; esac"#,
    );
    let began = Instant::now();
    let r = check(&w, &["--sandbox"]);
    assert!(
        began.elapsed().as_secs() < 20,
        "the run took {}s",
        began.elapsed().as_secs()
    );
    assert_eq!(r.rc, 3);
    has(
        &r.out,
        &format!(
            "FAIL  sandbox  the gates did not end within 1s (TEHAS_VERIFY_TIMEOUT) in {}",
            image(&uid)
        ),
    );
    let name = run_calls(&w)
        .split_whitespace()
        .skip_while(|a| *a != "--name")
        .nth(1)
        .unwrap_or_default()
        .to_string();
    assert!(
        regex::Regex::new(r"^tehas-check-product-[A-Za-z0-9]{6}-gates$")
            .unwrap()
            .is_match(&name),
        "no container name: {name}"
    );
    let killed = w
        .calls(DOCKER_BIN)
        .lines()
        .filter(|l| l.starts_with("kill "))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(killed, format!("kill {name}"));
    assert_eq!(tmp_count(&w), 0);
    assert_eq!(json_at(&result(&w), "/sandbox"), "false");
}

#[test]
fn sandbox_a_tehas_verify_timeout_that_is_no_number_is_78_before_any_git_call() {
    let w = host();
    product(&w, &good());
    w.minimal(&["TEHAS_VERIFY_TIMEOUT=soon"]);
    w.stub(GIT_BIN, "");
    w.stub(DOCKER_BIN, "");
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 78);
    assert_eq!(w.calls(GIT_BIN), "");
    assert_eq!(w.calls(DOCKER_BIN), "");
    let _ = fs::remove_file(w.t().join("bin/git"));
}

/// A product whose cycles have checks of their own, and whose `.pi/verify-cmd-full`
/// is another command.
fn lean_product(w: &World, work_json: &str, more: &[&str]) {
    let file = format!(".pi/work.json={work_json}");
    let files = [&good()[..], &[".pi/verify-cmd-full=make old", &file], more].concat();
    product(w, &files);
}

const NOT_1: &str = ".pi/work.json: version is not 1, and lean refuses the file";

const TWO_CHECKS: &str = r#"{"version": 1, "verify": {"fast": "make lint", "full": "make a; make b", "test": "t {file}"}}"#;

/// The scratch directory of the check, from the arguments of docker's run.
const RUN_IN: &str = r#"for a; do case $a in */tree) tree=$a ;; esac; done"#;

/// The script of the gates' container, run on this host in the worktree.
fn run_here() -> String {
    format!(
        r#"case $1 in image) exit 0 ;; run) {RUN_IN}; cd "$tree" || exit 9; while [ "$1" != -c ]; do shift; done; exec bash "$@" ;; esac"#
    )
}

/// The check runs what a cycle runs, and names the file it has it from.
#[test]
fn sandbox_the_commands_of_pi_work_json_are_run_in_the_place_of_verify_cmd_full() {
    let w = host();
    docker_stub(
        &w,
        r#"case $1 in image) exit 0 ;; run) printf "%s\n" "$@" | sed -n "/^gates$/,\$p" >"$T/calls/argv" ;; esac"#,
    );
    for (work_json, more, want) in [
        (TWO_CHECKS, &[][..], "gates\nmake lint\nmake a; make b\n\n"),
        (
            TWO_CHECKS,
            &[".pi/smoke-cmd=make smoke"],
            "gates\nmake lint\nmake a; make b\nmake smoke\n",
        ),
        (
            r#"{"version": 1, "verify": {"full": "make all"}}"#,
            &[],
            "gates\nmake all\n\n",
        ),
        (
            r#"{"version": 1, "verify": {"fast": "make lint", "full": " "}}"#,
            &[],
            "gates\nmake lint\n\n",
        ),
        // No command in it: the files of the contract, as without it.
        (r#"{"version": 1}"#, &[], "gates\nmake old\n\n"),
        (
            r#"{"version": 1, "verify": {"test": "t {file}"}}"#,
            &[],
            "gates\nmake old\n\n",
        ),
    ] {
        lean_product(&w, work_json, more);
        let r = check(&w, &["--sandbox"]);
        assert_eq!(r.rc, 0, "{work_json}: {}", r.out);
        assert_eq!(read(&w.t().join("calls/argv")), want, "{work_json}");
        let named = "ok    gate     .pi/work.json verify.";
        let lean = !want.contains("make old");
        assert_eq!(r.out.contains(named), lean, "{work_json}: {}", r.out);
    }
    lean_product(&w, TWO_CHECKS, &[]);
    let r = check(&w, &[]);
    has(&r.out, "ok    gate     .pi/verify-cmd: make test");
    has(
        &r.out,
        "ok    gate     .pi/work.json verify.fast: make lint",
    );
    has(
        &r.out,
        "ok    gate     .pi/work.json verify.full: make a; make b",
    );
}

/// The words of the failure say which command it was. The script itself runs
/// here, with commands that end as the row says.
#[test]
fn sandbox_a_command_of_pi_work_json_that_fails_or_runs_too_long_is_named() {
    let w = host();
    let image = image(&id("-u"));
    docker_stub(&w, &run_here());
    for (fast, full, smoke, words) in [
        (
            "exit 3",
            "true",
            "true",
            "verify.fast of .pi/work.json failed in @I: exit 3",
        ),
        (
            "true",
            "exit 4",
            "true",
            "verify.full of .pi/work.json failed in @I: exit 4",
        ),
        (
            "true",
            "true",
            "exit 5",
            ".pi/smoke-cmd failed in @I: exit 5",
        ),
        // What the command writes there itself is not believed.
        (
            "true",
            "echo mine >../gate; exit 6",
            "true",
            "the gates failed in @I",
        ),
    ] {
        let work_json =
            serde_json::json!({"version": 1, "verify": {"fast": fast, "full": full}}).to_string();
        lean_product(&w, &work_json, &[&format!(".pi/smoke-cmd={smoke}")]);
        let r = check(&w, &["--sandbox"]);
        assert_eq!(r.rc, 3, "{work_json}: {}", r.out);
        let line = format!("FAIL  sandbox  {}\n", words.replace("@I", &image));
        has(&format!("{}\n", r.out), &line);
        assert_eq!(json_at(&result(&w), "/sandbox"), "false");
    }
    lean_product(
        &w,
        r#"{"version": 1, "verify": {"fast": "true", "full": "true"}}"#,
        &[],
    );
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!("ok    sandbox  the gates passed in {image}"),
    );

    lean_product(
        &w,
        r#"{"version": 1, "verify": {"fast": "true", "full": "make slow"}}"#,
        &[],
    );
    w.minimal(&["TEHAS_VERIFY_TIMEOUT=1"]);
    fs::write(w.t().join("instance/models.json"), "{}\n").unwrap();
    docker_stub(
        &w,
        &format!(
            r#"case $1 in image) exit 0 ;; run) {RUN_IN}; printf verify.full >"$tree/../gate"; sleep 30 & echo $! >"$T/calls/run.pid"; wait ;; kill) kill "$(cat "$T/calls/run.pid")" ;; esac"#
        ),
    );
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 3);
    has(
        &r.out,
        &format!("FAIL  sandbox  verify.full of .pi/work.json did not end within 1s (TEHAS_VERIFY_TIMEOUT, for all the gates together; a cycle gives each command 30 minutes or verify.tierMinutes) in {image}: make slow"),
    );
}

/// The folder is the product's while its commands run. What they leave at the name
/// is read as a few bytes of a plain file, or not at all.
#[test]
fn sandbox_what_a_command_leaves_in_the_place_of_its_name_holds_up_nothing() {
    let w = host();
    let image = image(&id("-u"));
    docker_stub(&w, &run_here());
    let outside = w.t().join("outside");
    fs::write(&outside, "verify.full").unwrap();
    for left in [
        "mkfifo ../gate".to_string(),
        "mkdir ../gate".to_string(),
        format!("ln -s {} ../gate", outside.display()),
        "ln -s /dev/zero ../gate".to_string(),
        "head -c 100000 /dev/zero >../gate".to_string(),
        "true".to_string(),
        // The name of a command that the product does not have.
        "printf .pi/smoke-cmd >../gate".to_string(),
    ] {
        let fast = format!("rm -f ../gate; {left}; exit 3");
        let work_json = serde_json::json!({"version": 1, "verify": {"fast": fast, "full": "true"}});
        lean_product(&w, &work_json.to_string(), &[]);
        let began = Instant::now();
        let r = check(&w, &["--sandbox"]);
        assert!(began.elapsed().as_secs() < 20, "{left}: held up");
        assert_eq!(r.rc, 3, "{left}: {}", r.out);
        let line = format!("FAIL  sandbox  the gates failed in {image}\n");
        has(&format!("{}\n", r.out), &line);
        assert_eq!(tmp_count(&w), 0, "{left}");
    }
}

/// A command is shown on one line, and cannot write over what stands before it.
#[test]
fn sandbox_no_control_character_of_a_command_is_shown() {
    let w = host();
    docker_stub(&w, &run_here());
    let (full, smoke) = ("exit 4 #\rok\u{1b}[2K\n#x", "exit 5 #\rok    sandbox");
    for (full, smoke, shown) in [
        (full, "true", "failed in @I: exit 4 # ok [2K #x"),
        ("true", smoke, "failed in @I: exit 5 # ok    sandbox"),
    ] {
        let work_json = serde_json::json!({"version": 1, "verify": {"full": full}});
        let smoke = format!(".pi/smoke-cmd={smoke}");
        lean_product(&w, &work_json.to_string(), &[&smoke]);
        let r = check(&w, &["--sandbox"]);
        assert_eq!(r.rc, 3, "{}", r.out);
        assert!(!r.out.contains(['\r', '\u{1b}']), "{:?}", r.out);
        has(&r.out, &shown.replace("@I", &image(&id("-u"))));
    }
}

/// Lean stops every run on such a file, so the check does not fall back on
/// another command and call the product good.
#[test]
fn a_pi_work_json_that_cannot_be_read_fails_the_check_and_runs_no_gate() {
    let w = host();
    w.stub(DOCKER_BIN, "exit 0");
    for (work_json, words) in [
        ("{", ".pi/work.json is not valid JSON"),
        ("", ".pi/work.json is not valid JSON"),
        ("[]", ".pi/work.json is not a JSON object"),
        // Lean refuses these at the start of every cycle.
        ("{}", NOT_1),
        (r#"{"verify": {"full": "b"}}"#, NOT_1),
        (r#"{"version": 2, "verify": {"full": "b"}}"#, NOT_1),
        (r#"{"version": "1", "verify": {"full": "b"}}"#, NOT_1),
        (
            r#"{"version": 1, "verify": "make"}"#,
            ".pi/work.json: verify is not an object",
        ),
        (
            r#"{"version": 1, "verify": null}"#,
            ".pi/work.json: verify is not an object",
        ),
        (
            r#"{"version": 1, "verify": {"full": 7}}"#,
            ".pi/work.json: verify.full is not a text",
        ),
        (
            r#"{"version": 1, "verify": {"fast": ["a"], "full": "b"}}"#,
            ".pi/work.json: verify.fast is not a text",
        ),
    ] {
        lean_product(&w, work_json, &[]);
        let r = check(&w, &["--sandbox"]);
        assert_eq!(r.rc, 3, "{work_json}: {}", r.out);
        has(&r.out, &format!("FAIL  gate     {words}"));
        assert_eq!(w.calls(DOCKER_BIN), "", "{work_json}");
        assert_eq!(json_at(&result(&w), "/sandbox"), "null", "{work_json}");
    }
}

#[test]
fn sandbox_nothing_to_run_is_a_failure_of_its_own_and_no_gate_reaches_docker() {
    let w = host();
    product(&w, &["AGENTS.md=rules", ".pi/verify-cmd=# nothing yet"]);
    w.stub(DOCKER_BIN, "exit 0");
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  sandbox  no gate to run in the sandbox");
    assert_eq!(w.calls(DOCKER_BIN), "");
    assert_eq!(json_at(&result(&w), "/sandbox"), "null");
}

#[test]
fn sandbox_without_origin_head_runs_nothing() {
    let w = host();
    product(&w, &good());
    g_ok(Some(&widget(&w)), &["remote", "set-head", "origin", "-d"]);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 3);
    lacks(&r.out, "sandbox");
    assert_eq!(w.calls(DOCKER_BIN), "");
}

#[test]
fn sandbox_a_signal_during_the_run_takes_the_clone_away() {
    let w = host();
    product(&w, &good());
    docker_stub(
        &w,
        r#"case $1 in image) exit 0 ;; run) : >"$T/calls/started"; exec sleep 5 ;; esac"#,
    );
    let tehas = w.t().join("tree/bin/tehas").display().to_string();
    let r = w.sh(&format!(
        "{tehas} check-product --sandbox >/dev/null 2>&1 &
pid=$!
n=0
until [ -e \"{}/calls/started\" ] || ! kill -0 $pid 2>/dev/null || [ $((n += 1)) -gt 600 ]; do sleep 0.05; done
kill -TERM $pid
wait $pid
echo status $?",
        w.t().display()
    ));
    assert_eq!(r.out, "status 143");
    assert_eq!(tmp_count(&w), 0);
}

#[test]
fn a_lockfile_at_the_root_or_one_down_is_the_install_each_in_its_directory() {
    let w = host();
    product(
        &w,
        &[
            &good()[..],
            &[
                "extension/bun.lock=x",
                "Cargo.lock=x",
                "node_modules/x/package-lock.json=x",
            ],
        ]
        .concat(),
    );
    let r = check(&w, &[]);
    assert_eq!(r.rc, 0);
    assert_eq!(
        install_lines(&r.out),
        "ok    install  ./: cargo fetch --locked
ok    install  extension/: bun install --frozen-lockfile"
    );
}

#[test]
fn dot_pi_install_cmd_is_run_in_place_of_what_the_lockfiles_say() {
    let w = host();
    product(
        &w,
        &[
            &good()[..],
            &["extension/bun.lock=x", ".pi/install-cmd=# ours\nmake deps"],
        ]
        .concat(),
    );
    let r = check(&w, &[]);
    assert_eq!(r.rc, 0);
    assert_eq!(install_lines(&r.out), "ok    install  ./: make deps");
}

/// The product, the image stand-in and the stub of case "--sandbox installs
/// at the root of its clone...", before the run. The next case runs the same
/// thing again with a bun that fails, as the file did by leaving the state
/// between its cases.
fn installs_in_the_sandbox(w: &World) {
    product(
        w,
        &[
            &good()[..],
            &[
                "extension/bun.lock=x",
                ".pi/verify-cmd-full=test -f extension/node_modules/done",
                &format!(".pi/worktree-setup={}", linker()),
            ],
        ]
        .concat(),
    );
    image_stub(w);
}

#[test]
fn sandbox_installs_at_the_root_of_its_clone_then_runs_the_gates_in_a_worktree_of_it() {
    let w = host();
    let uid = id("-u");
    installs_in_the_sandbox(&w);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 0);
    has(
        &r.out,
        "ok    install  extension/: bun install --frozen-lockfile",
    );
    has(
        &r.out,
        &format!("ok    install  the install passed in {}", image(&uid)),
    );
    has(&r.out, "ok    sandbox  the gates passed");
    let dir = w.home.join("tmp/widget/check-product");
    let where_ = regex::Regex::new(&format!(
        "{}[A-Za-z0-9]{{6}}",
        regex::escape(&format!("{}.", dir.display()))
    ))
    .unwrap()
    .replace_all(&cat(&w, "calls/where"), "@DIR")
    .to_string();
    assert_eq!(where_, "@DIR/clone\n@DIR/tree");
    // The product checkout keeps no worktree and no branch of the check.
    let worktrees = g(Some(&widget(&w)), &["worktree", "list"]);
    assert_eq!(worktrees.out.lines().count(), 1);
    let branches = g(Some(&widget(&w)), &["branch", "--list", "tehas/*"]);
    assert_eq!(branches.out, "");
    assert_eq!(tmp_count(&w), 0);
    assert_eq!(json_at(&result(&w), "/sandbox"), "true");
}

#[test]
fn sandbox_an_install_that_fails_is_a_failure_and_no_gate_runs() {
    let w = host();
    let uid = id("-u");
    installs_in_the_sandbox(&w);
    w.env("BUN_RC", "4");
    let _ = fs::remove_file(w.t().join("calls/where"));
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 3);
    has(
        &r.out,
        &format!(
            "FAIL  install  the install failed in {} (exit 4)",
            image(&uid)
        ),
    );
    lacks(&r.out, "sandbox  the gates");
    assert_eq!(read(&w.t().join("calls/where")).lines().count(), 1);
    assert_eq!(json_at(&result(&w), "/sandbox"), "false");
}

#[test]
fn sandbox_a_tool_the_image_lacks_is_named_and_nothing_is_installed() {
    let w = host();
    product(
        &w,
        &[&good()[..], &["extension/bun.lock=x", "composer.lock=x"]].concat(),
    );
    image_stub(&w);
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 3);
    has(&r.out, "FAIL  install  no composer in the sandbox image");
    lacks(&r.out, "the install failed");
    lacks(&r.out, "sandbox  the gates");
    assert_eq!(
        json_at(&result(&w), "/failures"),
        "[\"no composer in the sandbox image\"]"
    );
}

#[test]
fn a_host_with_no_console_beside_the_command_starts_nothing_78_and_says_to_install() {
    let w = host();
    let console = w.t().join("tree/libexec/console");
    fs::remove_file(&console).unwrap();
    let r = check(&w, &[]);
    assert_eq!(r.rc, 78);
    has(
        &r.out,
        &format!("tehas: no console at {}: run install.sh", console.display()),
    );
    copy_exe(w.console(), &console).unwrap();
}

#[test]
fn a_wrong_argument_is_64() {
    let w = host();
    let r = check(&w, &["--what"]);
    assert_eq!(r.rc, 64);
    assert_eq!(r.out, "usage: tehas check-product [--sandbox]");
    w.instance(&["PI_ENSEMBLE_SUBAGENT_MODEL=x"]);
    let r = check(&w, &["--what"]);
    assert_eq!(r.rc, 64);
}

#[test]
fn sandbox_a_slice_that_cannot_be_used_is_78_as_for_tehas_work_and_nothing_is_run() {
    let w = host();
    product(&w, &good());
    w.stub(
        SYSTEMCTL_BIN,
        "printf '%s\\n' FragmentPath= ActiveState=inactive MemoryMax=infinity",
    );
    let r = check(&w, &["--sandbox"]);
    assert_eq!(r.rc, 78);
    has(
        &r.out,
        "tehas check-product: no slice file on this host (sudo ./bootstrap.sh slice)",
    );
    assert_eq!(w.calls(DOCKER_BIN), "");
}
