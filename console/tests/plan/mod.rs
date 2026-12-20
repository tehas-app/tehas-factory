//! The plan host both plan suites share: `plan.rs` pins the command and
//! `plan_turns.rs` the turns, but both build the same host on the harness's
//! World: the same product checkout and stubs, one container fixture as the
//! docker stub, the same runner answers, and the same reads of what a turn
//! left in `calls/`. One owner of this world (R1). A third file,
//! `read_only_writes.rs`, runs a turn on it for its writes.
#![allow(dead_code)] // each file uses a part of this module

use crate::common::*;
use crate::docker_args::security_of;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Once;
use tehas_core::testing::GIT_BIN;

/// The runner the container runs.
pub const RUNNER: &str = "/opt/pi-rukas/bin/pi-rukas-headless";

/// The runner's answer of a turn that asks one question.
pub const ASKED: &str = r#"{"subcommand":"plan","mode":"turn","exitCode":11,"status":"question","session":{"id":"abc-123","turn":1},
  "text":"The plan needs answers before it can be drafted (1 question).",
  "questions":[{"id":"q1","question":"Which store, SQLite or files?","options":[],"resolution":"SQLite"}]}"#;

/// The image a turn runs.
pub fn image() -> String {
    let out = Command::new("id").arg("-u").output().unwrap();
    let uid = String::from_utf8(out.stdout).unwrap().trim().to_string();
    format!("tehas/pi-rukas:uid{uid}")
}

/// A word as bash reads it back, in single quotes.
pub fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Sorted, by value.
pub fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// The names in `dir`, sorted, none when there is no `dir`.
pub fn names(dir: &Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut v: Vec<String> = rd
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn commit(dir: &Path, args: &[&str]) {
    let mut a: Vec<&str> = vec![
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "commit",
        "-q",
    ];
    a.extend(args.iter().copied());
    git(dir, &a);
}

/// The product repository and the host's checkout of it, on main with an
/// empty first commit and the gate committed. Returns both paths.
pub fn host_git(w: &World) -> (PathBuf, PathBuf) {
    let t = w.t().to_path_buf();
    let upstream = t.join("git/acme/widget");
    let checkout = w.home.join("repos/widget");
    fs::create_dir_all(&upstream).unwrap();
    git(&upstream, &["init", "-q", "-b", "main"]);
    commit(&upstream, &["--allow-empty", "-m", "first"]);
    // One case runs tehas work, which parks a product with no gate. The
    // gate is read at the clone's commit, so it is committed here.
    fs::create_dir_all(upstream.join(".pi")).unwrap();
    fs::write(upstream.join(".pi/verify-cmd"), "scripts/verify.sh\n").unwrap();
    git(&upstream, &["add", "-f", "--", ".pi/verify-cmd"]);
    commit(&upstream, &["-m", "gate"]);
    fs::create_dir_all(checkout.parent().unwrap()).unwrap();
    git(
        &t,
        &[
            "clone",
            "-q",
            &upstream.to_string_lossy(),
            &checkout.to_string_lossy(),
        ],
    );
    git(
        &checkout,
        &[
            "fetch",
            "-q",
            &upstream.to_string_lossy(),
            "+refs/heads/main:refs/remotes/origin/main",
        ],
    );
    git(&checkout, &["checkout", "-q", "main"]);
    (upstream, checkout)
}

/// The host's fixed stubs and files: no gh but the denied recorder of the
/// PATH, which names and fails a case that reaches it (the image cases ask
/// the ports' fake for their reads), the gh shim for the attach reads, the
/// CPU count, the git identity, Pi's settings as install.sh leaves them on
/// a host, systemd behind the slice file, and the real attachment checker
/// beside the home.
pub fn host_stubs(w: &World) {
    // The denied recorder of the PATH stands for gh; the stub of it goes
    // first while the harness installs one, and when the harness installs
    // none this removes nothing and the recorder stays.
    let _ = fs::remove_file(w.t().join("bin/gh"));
    tehas_core::testing::install_gh_shim(&w.home).unwrap();
    w.stub("nproc", "echo 16");
    w.fx(
        "home/.gitconfig",
        "[user]\n\tname = Test Bot\n\temail = bot@example.com\n",
    );
    w.fx(
        "home/.pi/agent/settings.json",
        "{\"retry\":{\"provider\":{\"timeoutMs\":600000,\"maxRetries\":8,\"maxRetryDelayMs\":60000}}}\n",
    );
    w.fx("home/.pi/agent/models.json", "{\"providers\":{}}\n");
    w.stub(SYSTEMCTL_BIN, r#"cat "$T/slice.show""#);
    static ATTACH: Once = Once::new();
    tehas_core::testing::link_exe(built("attach", &ATTACH), w.home.join("libexec/attach")).unwrap();
}

/// The docker stub of a plan host: the container of a planning turn, from
/// the one fixture, its git program named by the core testing module (the
/// PM's ruling, 2026-12-01).
pub fn docker_script() -> String {
    include_str!("../fixtures/plan-docker.sh").replace("@GIT@", GIT_BIN)
}

/// The answer the container's runner gives: the document on stdout and the
/// exit status, as the fixture reads them.
pub fn runner_doc(w: &World, rc: u8, doc: &str) {
    w.fx("fx/doc.json", &format!("{doc}\n"));
    w.fx("fx/doc.rc", &format!("{rc}\n"));
}

/// The runner answers one question, and exits 11.
#[allow(dead_code)] // each plan suite uses a part of this module
pub fn asked(w: &World) {
    runner_doc(w, 11, ASKED);
}

/// What the runner keeps of the session in the clone's git directory, as
/// it would leave it.
pub fn runner_keeps(w: &World, record: &str) {
    w.fx(
        "fx/keeps",
        &format!(
            "mkdir -p \"$ws/.git/pi-plan-sessions/abc-123\"\nprintf '%s\\n' '{record}' >\"$ws/.git/pi-plan-sessions/abc-123/session.json\"\n"
        ),
    );
}

/// The capability answer of a plan host: pi-rukas reads images and runs
/// plan turns.
pub fn caps_plan(w: &World) {
    w.fx(
        "caps.json",
        "{\"contract\":\"0.14.0\",\"features\":{\"planTurns\":true}}\n",
    );
}

/// `systemctl show`'s answer: these lines.
pub fn slice_show(w: &World, lines: &[&str]) {
    w.fx("slice.show", &format!("{}\n", lines.join("\n")));
}

/// The cgroup tree, started again: the controllers, and the slice's
/// pressure with `full` as its avg60.
pub fn slice_state(w: &World, full: &str) {
    let _ = fs::remove_dir_all(w.t().join("cgroup"));
    let write = |p: PathBuf, text: &str| {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    write(
        w.t().join("cgroup/cgroup.controllers"),
        "cpuset cpu io memory hugetlb pids rdma misc\n",
    );
    write(
        w.t().join("cgroup/tehas.slice/memory.pressure"),
        &format!(
            "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60={full} avg300=0.00 total=0\n"
        ),
    );
}

/// A host with the root step done: an 8 GiB slice (a 2048m container
/// ceiling), Docker on systemd and cgroup v2, and nothing in the slice.
pub fn slice_good(w: &World) {
    slice_show(
        w,
        &[
            "FragmentPath=/etc/systemd/system/tehas.slice",
            "ActiveState=active",
            "MemoryMax=8589934592",
        ],
    );
    w.fx("docker.info", "systemd 2\n");
    slice_state(w, "0.00");
}

/// The recorded docker calls, in the numeric order of their counters.
fn docker_calls(w: &World) -> Vec<PathBuf> {
    let dir = w.t().join("calls");
    let mut calls: Vec<(u32, PathBuf)> = names(&dir)
        .into_iter()
        .filter_map(|n| {
            let n = n.strip_prefix("docker.args.")?;
            let n = n.parse().ok()?;
            Some((n, dir.join(format!("docker.args.{n}"))))
        })
        .collect();
    calls.sort();
    calls.into_iter().map(|(_, p)| p).collect()
}

/// The arguments of the call that ran the runner, one per line; empty when
/// no call did.
pub fn turn_args(w: &World) -> Vec<String> {
    for f in docker_calls(w) {
        let text = fs::read_to_string(&f).unwrap();
        if text.lines().any(|l| l == RUNNER) {
            return text.lines().map(String::from).collect();
        }
    }
    vec![]
}

/// How many containers were started. A start first asks its image whether it
/// carries git's helper, and that question is no container of a turn.
pub fn containers(w: &World) -> usize {
    docker_calls(w)
        .into_iter()
        .filter(|f| {
            let text = fs::read_to_string(f).unwrap();
            !text
                .lines()
                .any(|l| l == tehas_core::sandbox::CREDENTIAL_HELPER)
        })
        .count()
}

/// The values that follow a flag of the runner's call.
pub fn after(w: &World, flag: &str) -> Vec<String> {
    security_of(&turn_args(w), flag)
}

/// How many times this exact word stands in the runner's call.
pub fn exactly(w: &World, word: &str) -> usize {
    turn_args(w).iter().filter(|a| *a == word).count()
}

/// The words from the image to the end, as the shell's tail_of printed
/// them: one line, separated by single spaces, with the last space kept.
#[allow(dead_code)] // plan.rs reads the tail its own way, through tail_words
pub fn tail_of(w: &World) -> String {
    let args = turn_args(w);
    let img = image();
    match args.iter().position(|a| *a == img) {
        Some(at) => {
            let mut s = args[at..].join(" ");
            s.push(' ');
            s
        }
        None => String::new(),
    }
}

/// The approved text as a turn is given it: the text, then the issue
/// brief of the checkout.
pub fn brief_and_issue(text: &str) -> String {
    let issue_brief = fs::read_to_string(root().join("lib/issue-brief.md")).unwrap();
    format!("{text}\n\n---\n\n{issue_brief}")
}
