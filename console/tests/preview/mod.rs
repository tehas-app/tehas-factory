//! What the tests of `tehasbot preview` share: a stub gh, a stub docker that
//! remembers its containers and images, a stub df, a stub sleep, a real git
//! with a local upstream, and the fixture builders. The command runs as a host
//! has it: bin/tehasbot of the tree, with this build's console beside it in
//! libexec and no TEHAS_CONSOLE. The preview tests of console/tests include
//! this module: the notice, author, sweep and the rest.

use crate::common::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use tehas_core::testing::GIT_BIN;

/// One test per value of a shell loop of cases, each named as its case.
#[allow(unused_macros)] // not every test file has such a loop
macro_rules! cases {
    ($check:ident { $($name:ident: $($arg:expr),+;)* }) => {
        $(
            #[test]
            fn $name() {
                $check($($arg),+);
            }
        )*
    };
}

/// The stub bodies host() installs.
const GH: &str = include_str!("gh.sh");
const DOCKER: &str = include_str!("docker.sh");
const DF: &str = include_str!("df.sh");
const VERDICT: &str = include_str!("gh-verdict.sh");
/// The narrower gh of the sweep's tmp cases: no paging, no gh-down, and an
/// `api -X` call falls through.
const GH_LITE: &str = include_str!("gh-lite.sh");

/// The jq program of the shell's pull(): an open pull request as GitHub serves
/// it, opened by a member of the repository.
const PULL: &str = r#"
    {number: $n, title: "Change \($n)", html_url: "https://github.com/acme/widget/pull/\($n)", state: "open",
     updated_at: $t,
     head: {sha: $sha, repo: (if $repo == "" then null else {full_name: $repo} end)},
     body: (if $d == "" then null else $d end)}
    + (if $who == "" then {} else {author_association: $who} end)"#;

#[allow(dead_code)] // each test file uses a part of this module
/// A host as reset() leaves it. curl and systemctl are left to the deny list,
/// as the shell's are.
pub fn host(name: &str) -> World {
    let w = World::new(&format!("preview-{name}"));
    for name in ["curl", SYSTEMCTL_BIN] {
        fs::remove_file(w.t().join("bin").join(name)).unwrap();
    }
    w.gh_stub(GH);
    w.stub("gh-verdict", VERDICT);
    w.stub(DOCKER_BIN, DOCKER);
    w.stub("df", DF);
    w.stub("sleep", ":");
    reset(&w);
    w
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$T/fx`, where the stubs read their answers.
pub fn fx(w: &World) -> PathBuf {
    w.t().join("fx")
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$T/fx/<rel>`.
pub fn fx_file(w: &World, rel: &str) -> PathBuf {
    fx(w).join(rel)
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$T/fx/docker`, where the docker stub keeps its images and containers.
pub fn docker_fx(w: &World) -> PathBuf {
    fx_file(w, "docker")
}

#[allow(dead_code)] // each test file uses a part of this module
/// The previews' directory of the home ($root of the shell).
pub fn pdir(w: &World) -> PathBuf {
    w.home.join("preview")
}

#[allow(dead_code)] // each test file uses a part of this module
/// The upstream repository the product checkout was cloned from.
pub fn upstream(w: &World) -> PathBuf {
    w.t().join("upstream")
}

#[allow(dead_code)] // each test file uses a part of this module
/// The dashboard's list of previews.
pub fn previews_json(w: &World) -> PathBuf {
    w.live_file("previews.json")
}

#[allow(dead_code)] // each test file uses a part of this module
/// The log of the preview of `n` (a number or main).
pub fn log_of(w: &World, n: &str) -> PathBuf {
    w.home.join(format!("logs/preview-{n}.log"))
}

#[allow(dead_code)] // each test file uses a part of this module
/// A fixture file with these bytes.
pub fn put(w: &World, rel: &str, text: &str) {
    let p = fx_file(w, rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

#[allow(dead_code)] // each test file uses a part of this module
/// A file of the docker stub's directory with these bytes.
pub fn put_docker(w: &World, name: &str, text: &str) {
    let dir = docker_fx(w);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), text).unwrap();
}

#[allow(dead_code)] // each test file uses a part of this module
/// A fixture file that is there, empty (`: >"$fx/<rel>"`).
pub fn touch(w: &World, rel: &str) {
    put(w, rel, "");
}

#[allow(dead_code)] // each test file uses a part of this module
/// A fixture file is gone (`rm -f "$fx/<rel>"`).
pub fn unput(w: &World, rel: &str) {
    let _ = fs::remove_file(fx_file(w, rel));
}

#[allow(dead_code)] // each test file uses a part of this module
/// The fixtures, the home and the calls of a case before it says anything:
/// an upstream with one commit on main, the product checkout cloned from it,
/// GH_TOKEN and no settle wait, and an instance with previews.
pub fn reset(w: &World) {
    let _ = fs::remove_dir_all(fx(w));
    let _ = fs::remove_dir_all(&w.home);
    let _ = fs::remove_dir_all(upstream(w));
    clear_calls(w);
    fs::create_dir_all(fx(w)).unwrap();
    fs::create_dir_all(w.home.join("repos")).unwrap();
    let up = upstream(w);
    git_args(&["init", "-q", "-b", "main", &s(&up)]);
    git_in(
        &up,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.org",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first",
        ],
    );
    let clone = w.home.join("repos/widget");
    git_args(&["clone", "-q", &s(&up), &s(&clone)]);
    w.set_env(&["GH_TOKEN=sekret-token", "TEHAS_PREVIEW_SETTLE=0"]);
    w.minimal(&["TEHAS_PREVIEWS=1", "TEHAS_DOMAIN=example.org"]);
}

#[allow(dead_code)] // each test file uses a part of this module
/// Every file of `$T/calls` is gone (`rm -f "$T"/calls/*`).
pub fn clear_calls(w: &World) {
    rm_calls(w, "");
}

#[allow(dead_code)] // each test file uses a part of this module
/// The calls whose file names start with `prefix` are gone
/// (`rm -f "$T"/calls/<prefix>*`).
pub fn rm_calls(w: &World, prefix: &str) {
    let d = w.t().join("calls");
    fs::create_dir_all(&d).unwrap();
    for e in fs::read_dir(&d).unwrap() {
        let e = e.unwrap();
        if e.file_name().to_string_lossy().starts_with(prefix) {
            fs::remove_file(e.path()).unwrap();
        }
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// git as the test's own, with no configuration of the machine it runs on.
fn git_cmd() -> Command {
    let mut c = Command::new(GIT_BIN);
    c.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null());
    c
}

fn git_args(args: &[&str]) -> String {
    let out = git_cmd().args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `git -C <dir> <args>`, its output without the last newlines.
pub fn git_in(dir: &Path, args: &[&str]) -> String {
    let d = s(dir);
    let mut all = vec!["-C", &d];
    all.extend_from_slice(args);
    git_args(&all).trim_end_matches('\n').to_string()
}

/// What makes each commit's file its own, as $RANDOM did in the shell.
static COMMITS: AtomicU64 = AtomicU64::new(0);

#[allow(dead_code)] // each test file uses a part of this module
/// A commit on the upstream's `branch`, from main, with the recipe; its id.
pub fn commit(w: &World, branch: &str) -> String {
    commit_as(w, branch, "recipe")
}

#[allow(dead_code)] // each test file uses a part of this module
/// A commit on the upstream's `branch`, from main; with the recipe when `with`
/// is "recipe", without it otherwise. Its id.
pub fn commit_as(w: &World, branch: &str, with: &str) -> String {
    let up = upstream(w);
    git_in(&up, &["checkout", "-q", "-B", branch, "main"]);
    if with == "recipe" {
        fs::create_dir_all(up.join("preview")).unwrap();
        fs::write(up.join("preview/Dockerfile"), "FROM scratch\n").unwrap();
    } else {
        let _ = fs::remove_dir_all(up.join("preview"));
    }
    let n = COMMITS.fetch_add(1, Ordering::Relaxed);
    fs::write(up.join("file"), format!("{branch} {n}\n")).unwrap();
    git_in(&up, &["add", "-A"]);
    git_in(
        &up,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.org",
            "commit",
            "-q",
            "-m",
            branch,
        ],
    );
    git_in(&up, &["rev-parse", "HEAD"])
}

#[allow(dead_code)] // each test file uses a part of this module
/// jq with these arguments and this standard input: its standard output
/// without the last newlines, as a command substitution has it.
pub fn jq_run(args: &[&str], input: Option<&str>) -> String {
    let mut child = Command::new("jq")
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    if let Some(text) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(jq -r <filter> <file>)`.
pub fn jq_r(filter: &str, file: &Path) -> String {
    jq_run(&["-r", filter, &s(file)], None)
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(jq <flags> <filter> <file>)`.
pub fn jq_file(flags: &[&str], filter: &str, file: &Path) -> String {
    let f = s(file);
    let mut args = flags.to_vec();
    args.push(filter);
    args.push(&f);
    jq_run(&args, None)
}

#[allow(dead_code)] // each test file uses a part of this module
/// `jq <flags> <filter> <file> >"$fx/x" && mv "$fx/x" <file>`.
pub fn jq_edit(w: &World, flags: &[&str], filter: &str, file: &Path) {
    let f = s(file);
    let mut args = flags.to_vec();
    args.push(filter);
    args.push(&f);
    let out = Command::new("jq").args(&args).output().unwrap();
    assert!(out.status.success(), "jq {filter} {f}");
    let x = fx_file(w, "x");
    fs::write(&x, &out.stdout).unwrap();
    fs::rename(&x, file).unwrap();
}

#[allow(dead_code)] // each test file uses a part of this module
/// pull <number> <commit>: an open pull request of the repository, opened by
/// a member, and what GitHub serves as its head. Its JSON, one line, which is
/// also what GitHub answers about it.
pub fn pull(w: &World, n: u64, sha: &str) -> String {
    pull_repo(w, n, sha, "acme/widget", "MEMBER")
}

#[allow(dead_code)] // each test file uses a part of this module
/// pull <number> <commit> <head repository> <author association>: as pull
/// says who opened it. An empty repository is a head repository that is
/// gone, and an empty association is an answer without one.
pub fn pull_repo(w: &World, n: u64, sha: &str, repo: &str, who: &str) -> String {
    pull_time(w, n, sha, repo, who, SAID, WHEN)
}

#[allow(dead_code)] // each test file uses a part of this module
/// pull <number> <commit> <description> <time>: as pull, with the
/// description GitHub holds ("" answers as a null, which is what GitHub
/// gives for a pull request with no description) and the time it gives for
/// the pull request, which moves when a person edits it.
pub fn pull_member(w: &World, n: u64, sha: &str, desc: &str, when: &str) -> String {
    pull_time(w, n, sha, "acme/widget", "MEMBER", desc, when)
}

#[allow(dead_code)] // each test file uses a part of this module
/// pull with everything the shell's globals could hold: the head repository
/// ("" for one that is gone) and the author association ("" for no answer).
pub fn pull_time(
    w: &World,
    n: u64,
    sha: &str,
    repo: &str,
    who: &str,
    desc: &str,
    when: &str,
) -> String {
    git_in(
        &upstream(w),
        &["update-ref", &format!("refs/pull/{n}/head"), sha],
    );
    pull_text(w, n, sha, repo, who, desc, when)
}

#[allow(dead_code)] // each test file uses a part of this module
/// A listed pull request whose head is not an object in the upstream: the
/// fixture is written and no ref is made, as the shell's pull left it when
/// update-ref had nothing to make. The sweep must still answer for it.
pub fn pull_gone(w: &World, n: u64, sha: &str) -> String {
    pull_text(w, n, sha, "acme/widget", "MEMBER", SAID, WHEN)
}

fn pull_text(
    w: &World,
    n: u64,
    sha: &str,
    repo: &str,
    who: &str,
    desc: &str,
    when: &str,
) -> String {
    let n_s = n.to_string();
    let text = jq_run(
        &[
            "-n",
            "-c",
            "--argjson",
            "n",
            &n_s,
            "--arg",
            "sha",
            sha,
            "--arg",
            "repo",
            repo,
            "--arg",
            "who",
            who,
            "--arg",
            "d",
            desc,
            "--arg",
            "t",
            when,
            PULL,
        ],
        None,
    );
    put(w, &format!("pull-{n}.json"), &format!("{text}\n"));
    text
}

#[allow(dead_code)] // each test file uses a part of this module
/// pulls <pull request>...: the list of open pull requests GitHub answers.
pub fn pulls(w: &World, items: &[&str]) {
    let mut input = items.join("\n");
    input.push('\n');
    let list = jq_run(&["-s", "."], Some(&input));
    put(w, "pulls.json", &format!("{list}\n"));
}

#[allow(dead_code)] // each test file uses a part of this module
/// close <number>: GitHub answers that pull request as closed.
pub fn close(w: &World, n: u64) {
    jq_edit(
        w,
        &["-c"],
        ".state = \"closed\"",
        &fx_file(w, &format!("pull-{n}.json")),
    );
}

#[allow(dead_code)] // each test file uses a part of this module
/// `tehasbot preview <words>` from the tree, as the shell's `t_run "$preview
/// <words>"`.
pub fn preview(w: &World, words: &str) -> Run {
    let cmd = w.t().join("tree/bin/tehasbot");
    let sep = if words.is_empty() { "" } else { " " };
    w.sh(&format!(
        "unset TEHAS_CONSOLE; {} preview{sep}{words}",
        cmd.display()
    ))
}

#[allow(dead_code)] // each test file uses a part of this module
/// A snippet in the environment of a run, with no TEHAS_CONSOLE, as the
/// shell's t_run had it.
pub fn sh(w: &World, snippet: &str) -> Run {
    w.sh(&format!("unset TEHAS_CONSOLE; {snippet}"))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The console of the tree.
pub fn console(w: &World) -> PathBuf {
    w.t().join("tree/libexec/console")
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(cat <file>)`: its bytes without the last newlines, "" when there is
/// none.
pub fn cat(p: &Path) -> String {
    fs::read_to_string(p)
        .unwrap_or_default()
        .trim_end_matches('\n')
        .to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// state_of <number>: the state of that pull request.
pub fn state_of(w: &World, n: &str) -> String {
    jq_r(".state", &pdir(w).join(n).join("state.json"))
}

#[allow(dead_code)] // each test file uses a part of this module
/// `jq -r .reason` of the state of `n`.
pub fn reason_of(w: &World, n: &str) -> String {
    jq_r(".reason", &pdir(w).join(n).join("state.json"))
}

#[allow(dead_code)] // each test file uses a part of this module
/// count <directory> <name pattern>: how many entries of that name it has.
/// The pattern knows `*` only, which is all the cases use.
pub fn count(dir: &Path, pattern: &str) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.filter(|e| {
        let name = e.as_ref().unwrap().file_name();
        glob(pattern, &name.to_string_lossy())
    })
    .count()
}

fn glob(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, rest)) => {
            let Some(tail) = name.strip_prefix(head) else {
                return false;
            };
            (0..=tail.len())
                .filter(|&i| tail.is_char_boundary(i))
                .any(|i| glob(rest, &tail[i..]))
        }
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(t_calls docker)`: the docker calls, one a line.
pub fn docker(w: &World) -> String {
    w.calls(DOCKER_BIN).trim_end_matches('\n').to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(t_calls gh)`: the gh calls, one a line.
pub fn gh_calls(w: &World) -> String {
    w.gh().trim_end_matches('\n').to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(t_calls <name>)`.
pub fn calls(w: &World, name: &str) -> String {
    w.calls(name).trim_end_matches('\n').to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The run ended with `want`.
#[track_caller]
pub fn rc(r: &Run, want: i32) {
    assert_eq!(r.rc, want, "{}", r.out);
}

#[allow(dead_code)] // each test file uses a part of this module
/// `grep -c <regex>` of `text`, one line at a time; the regex is written in
/// the regex crate's syntax with the same meaning as the shell's.
pub fn grep_c(text: &str, re: &str) -> usize {
    let re = regex::Regex::new(re).unwrap();
    text.lines().filter(|l| re.is_match(l)).count()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The lines of `text` that match `re`, joined by newlines (`grep`).
pub fn grep(text: &str, re: &str) -> String {
    let re = regex::Regex::new(re).unwrap();
    text.lines()
        .filter(|l| re.is_match(l))
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(dead_code)] // each test file uses a part of this module
/// builds: how many images a run built.
pub fn builds(w: &World) -> usize {
    grep_c(&docker(w), "^build ")
}

#[allow(dead_code)] // each test file uses a part of this module
/// runs: how many containers a run started.
pub fn runs(w: &World) -> usize {
    fs::read_dir(w.t().join("calls"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("docker.run.")
        })
        .count()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The arguments of the container of `n`, as `tr '\n' ' '` gives them.
pub fn run_args(w: &World, n: &str) -> String {
    fs::read_to_string(w.t().join(format!("calls/docker.run.{n}")))
        .unwrap()
        .replace('\n', " ")
}

#[allow(dead_code)] // each test file uses a part of this module
/// image_rm_calls: how many images it was told to remove.
pub fn image_rm_calls(w: &World) -> usize {
    grep_c(&docker(w), "^image rm")
}

#[allow(dead_code)] // each test file uses a part of this module
/// image_rm_calls <needle>: how many removals name exactly that id or tag.
pub fn image_rm_calls_of(w: &World, needle: &str) -> usize {
    let line = format!("image rm {needle}");
    docker(w).lines().filter(|l| *l == line).count()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(writes)`: the writes to GitHub, one a line.
pub fn writes(w: &World) -> String {
    calls(w, "gh-writes")
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(cat "$T/calls/gh-writes" | wc -l)`: how many writes GitHub was asked
/// to make.
pub fn writes_lines(w: &World) -> usize {
    w.calls("gh-writes").matches('\n').count()
}

#[allow(dead_code)] // each test file uses a part of this module
/// How many calls ask GitHub about pull request `n`, by either link rule:
/// the REST read, or a slot of the question by number.
pub fn reads_of(w: &World, n: &str) -> usize {
    let re = format!(r"pulls/{n}|-F n[0-9]+={n} -F use[0-9]+=true");
    grep_c(&gh_calls(w), &re)
}

#[allow(dead_code)] // each test file uses a part of this module
/// The notice record of `n`: what the last run said, and about which
/// commit, state and time.
pub fn notice_record(w: &World, n: &str) -> String {
    let line = cat(&pdir(w).join(n).join(".notice"));
    // A served law's record holds the time in seconds, the shape the next
    // run compares (see s_stand_times); the laws name the iso shape.
    let f: Vec<&str> = line.split_whitespace().collect();
    if f.len() == 5 && !f[4].is_empty() && f[4].bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(secs) = f[4].parse::<i64>() {
            return format!(
                "{} {} {} {} {}",
                f[0],
                f[1],
                f[2],
                f[3],
                tehas_core::time::iso(secs)
            );
        }
    }
    line
}

#[allow(dead_code)] // each test file uses a part of this module
/// The line a run says once for a description whose block is not its own.
pub const LEFT_ALONE: &str =
    "#12: the description has a preview notice that is not this one, left alone";

#[allow(dead_code)] // each test file uses a part of this module
/// image_id <number>: the id of the image the tag of that preview holds.
pub fn image_id(w: &World, n: &str) -> String {
    cat(&docker_fx(w).join(format!("image-{n}")))
}

#[allow(dead_code)] // each test file uses a part of this module
/// untagged <number>: the ids of the images a build of that preview left with
/// no tag, one a line.
pub fn untagged(w: &World, n: &str) -> String {
    cat(&docker_fx(w).join(format!("untagged-{n}")))
}

#[allow(dead_code)] // each test file uses a part of this module
/// image_rm_unexpected: the image names the docker stub would not remove.
pub fn image_rm_unexpected(w: &World) -> String {
    cat(&fx_file(w, "docker-unexpected"))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The commit a running preview of `n` was started from.
pub fn container_of(w: &World, n: &str) -> String {
    cat(&docker_fx(w).join(format!("container-{n}")))
}

#[allow(dead_code)] // each test file uses a part of this module
/// image_of <commit>: the id the docker stub gives the image built from that
/// commit, the hash of its archive; the stub's build makes the same of the
/// same bytes. A commit with no archive is a panic.
pub fn image_of(w: &World, sha: &str) -> String {
    let out = git_cmd()
        .args(["-C", &s(&upstream(w)), "archive", sha])
        .output()
        .unwrap();
    assert!(out.status.success(), "no archive for that commit");
    let hex: String = Sha256::digest(&out.stdout)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256:{}", &hex[..12])
}

#[allow(dead_code)] // each test file uses a part of this module
/// `$(tar -tf "$fx/docker/context.tar" | grep -c '^preview/Dockerfile$')`:
/// how many entries of the build's context are preview/Dockerfile.
pub fn dockerfiles_in_context(w: &World) -> usize {
    let out = Command::new("tar")
        .arg("-tf")
        .arg(docker_fx(w).join("context.tar"))
        .output()
        .unwrap();
    grep_c(
        &String::from_utf8_lossy(&out.stdout),
        "^preview/Dockerfile$",
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// stub_gh: the narrower gh, for the sweep tmp cases, which need a gh with
/// no paging, no gh-down, and an `api -X` call that falls through.
pub fn stub_gh(w: &World) {
    w.gh_stub(GH_LITE);
}

#[allow(dead_code)] // each test file uses a part of this module
/// A container's id as `docker ps --no-trunc` gives it: a short hex word
/// with zeros after it to 64.
pub fn cid(word: &str) -> String {
    let n = 64 - word.len();
    format!("{}{}", word, "0".repeat(n))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The id the docker stub gives the container of a number.
pub fn sid(n: u64) -> String {
    format!("ab{:0>62}", n)
}

#[allow(dead_code)] // each test file uses a part of this module
/// block <text>: the block a run writes at the top of a description, as
/// GitHub would hold it: the two marker lines with the text between them,
/// and a blank line under the opening one.
pub fn block(text: &str) -> String {
    format!("<!-- tehas-preview -->\n\n{text}\n<!-- /tehas-preview -->")
}

#[allow(dead_code)] // each test file uses a part of this module
/// told <number>: the description GitHub has for that pull request now, as
/// the bytes the command wrote. A case that cares about the end of a
/// description looks at `desc-<n>` itself.
pub fn told(w: &World, n: &str) -> String {
    cat(&fx_file(w, &format!("desc-{n}")))
}

#[allow(dead_code)] // each test file uses a part of this module
/// bytes <file> <count>: the last bytes of a file, as one line of hex.
pub fn bytes_of(path: &Path, count: usize) -> String {
    let data = fs::read(path).unwrap_or_default();
    data[data.len().saturating_sub(count)..]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[allow(dead_code)] // each test file uses a part of this module
/// left <number> <commit>: what a run that never came back would leave.
pub fn left(w: &World, n: &str, sha: &str) {
    fs::create_dir_all(pdir(w).join(n)).unwrap();
    let state = jq_run(
        &[
            "-n",
            "--argjson",
            "n",
            n,
            "--arg",
            "sha",
            sha,
            r#"{number: $n, sha: $sha, state: "serving", reason: "", time: "x"}"#,
        ],
        None,
    );
    fs::write(pdir(w).join(n).join("state.json"), format!("{state}\n")).unwrap();
    put_docker(w, &format!("container-{n}"), &format!("{sha}\n"));
    put_docker(w, &format!("image-{n}"), &format!("sha256:img{n}\n"));
}

/// The jq program of the shell's page_of(): one page of open pull requests
/// as GitHub answers it, one array. The commit ids are not real: such a
/// list is only ever read, never built from.
const PAGE_OF: &str = r#"
    [range(0; $n) | ($first + .) as $k | {number: $k, title: "Pull \($k)",
      html_url: "https://github.com/\($repo)/pull/\($k)", state: "open",
      updated_at: "2026-10-12T09:00:00Z",
      head: {sha: (("0" * 39) + (($k % 10) | tostring)), repo: {full_name: $repo}},
      body: "What the change does.", author_association: $who}]"#;

#[allow(dead_code)] // each test file uses a part of this module
/// page_of <count> <first number> <head repository> <author association>:
/// one page of open pull requests as GitHub answers it, one array.
pub fn page_of(count: u64, first: u64, repo: &str, who: &str) -> String {
    let c = count.to_string();
    let f = first.to_string();
    jq_run(
        &[
            "-n",
            "-c",
            "--argjson",
            "n",
            &c,
            "--argjson",
            "first",
            &f,
            "--arg",
            "repo",
            repo,
            "--arg",
            "who",
            who,
            PAGE_OF,
        ],
        None,
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// page <number> <array>: that page of the open pull requests. Naming page
/// 1 makes the gh stub answer the pages from these files.
pub fn page(w: &World, n: u64, array: &str) {
    put(w, &format!("pulls-{n}.json"), &format!("{array}\n"));
}

#[allow(dead_code)] // each test file uses a part of this module
/// page_with <number> <array> [pull requests...]: that page, with these
/// pull requests at the end of it. A page of a hundred is a page that is
/// full.
pub fn page_with(w: &World, n: u64, base: &str, items: &[&str]) {
    let mut input = items.join("\n");
    input.push('\n');
    let array = jq_run(
        &["-c", "-s", "--argjson", "b", base, "$b + ."],
        Some(&input),
    );
    put(w, &format!("pulls-{n}.json"), &format!("{array}\n"));
}

#[allow(dead_code)] // each test file uses a part of this module
/// pages_read: how many calls for a page of the open pull requests the run
/// made. The stub notes each one in calls/gh-page.
pub fn pages_read(w: &World) -> usize {
    fs::read_to_string(w.t().join("calls/gh-page"))
        .map(|s| s.matches('\n').count())
        .unwrap_or_default()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `rm -f "$T"/calls/gh`: the gh calls are gone, the other call files stay.
pub fn rm_gh_calls(w: &World) {
    let _ = fs::remove_file(w.t().join("calls/gh"));
}

#[allow(dead_code)] // each test file uses a part of this module
/// `rm -f "$T/calls/gh-writes"`: the writes kept so far are gone, so that a
/// case counts the writes of one run.
pub fn rm_writes(w: &World) {
    let _ = fs::remove_file(w.t().join("calls/gh-writes"));
}

#[allow(dead_code)] // each test file uses a part of this module
/// `stat -c %a` of a file.
pub fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[allow(dead_code)] // each test file uses a part of this module
/// The last line of `text`, as `tail -n 1` gives it: a line's carriage
/// return stays.
pub fn last_line(text: &str) -> String {
    text.split('\n').next_back().unwrap_or_default().to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The time GitHub gives for a pull request the fixtures did not move.
pub const WHEN: &str = "2026-10-11T09:00:00Z";

#[allow(dead_code)] // each test file uses a part of this module
/// The description a fixture pull request was opened with.
pub const SAID: &str = "What the change does.";

#[allow(dead_code)] // each test file uses a part of this module
/// The notice a serving preview of that commit is said with, as GitHub
/// would hold it: the block with the short commit and the address.
pub fn notice_of(sha: &str) -> String {
    block(&format!(
        "Preview of `{}`: https://uat-12.example.org/\n\nIt is rebuilt when the branch changes and removed when this pull request is closed.",
        &sha[..7]
    ))
}

#[allow(dead_code)] // each test file uses a part of this module
/// How many entries the home's tmp/ has: what a run must leave none of.
pub fn home_tmp_count(w: &World) -> usize {
    walk(&w.home.join("tmp"))
}

/// Entries under `dir`, itself not one; none when it is not there.
fn walk(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.filter_map(Result::ok)
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                1 + walk(&p)
            } else {
                1
            }
        })
        .sum()
}

// ---------------------------------------------------------------- the served shape
//
// A served law answers the code-host reads over the operator's socket, from
// the ports' fake world: the marker of the command-line stub is cleared the
// way the laws of `console/tests/cycle_front.rs` clear it, the marker of the
// adapter host stands in the home the way the laws of
// `console/dispatch/tests/dispatch_adapter_reads.rs` plant it, the store is
// installed so the project's pin answers, and one site of the fake world
// serves every run of the law. The fake's own words are the point: a read
// answers what the world holds, a person's edit between reads is the world
// moved, and a write stands in the world's record of writes.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Gate, Op, World as PWorld};
use tehas_ports::{At, Relation, Site, Write as PortWrite};

#[allow(dead_code)] // each test file uses a part of this module
/// One law's served world, its socket, and what its runs have registered.
struct Serving {
    /// The sockets live until the law ends.
    _served: Served,
    /// The site the runs reach: what it was called for is read back here.
    site: Arc<Faulty<FakeSite>>,
    /// The world behind it.
    world: Arc<PWorld>,
    /// The numbers the law has registered.
    made: HashSet<u64>,
    /// The description the host holds for a number.
    descs: HashMap<u64, String>,
    /// The time the host gives for a number.
    whens: HashMap<u64, String>,
    /// Writes already counted away.
    wrote_base: usize,
}

#[allow(dead_code)] // each test file uses a part of this module
fn serving_map() -> &'static Mutex<HashMap<PathBuf, Serving>> {
    static SERVING: OnceLock<Mutex<HashMap<PathBuf, Serving>>> = OnceLock::new();
    SERVING.get_or_init(|| Mutex::new(HashMap::new()))
}

#[allow(dead_code)] // each test file uses a part of this module
fn with_serving<T>(w: &World, f: impl FnOnce(&mut Serving) -> T) -> T {
    let mut map = serving_map().lock().unwrap();
    let e = map.get_mut(w.t()).expect("a law bound to its served site");
    f(e)
}

#[allow(dead_code)] // each test file uses a part of this module
/// Bind the law's site, answering the rules `faults` arms, and set the new
/// socket directory into the runs. Each binding counts calls of its own.
fn bind(w: &World, world: Arc<PWorld>, faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>) {
    let site = Arc::new(faults(Faulty::new(FakeSite::new(world.as_ref()))));
    let served = Served::temp(Arc::clone(&site) as Arc<dyn Site>).expect("the sockets bind");
    let (var, dir) = served.env();
    w.env(var, &dir.to_string_lossy());
    let mut map = serving_map().lock().unwrap();
    match map.get_mut(w.t()) {
        Some(e) => {
            e._served = served;
            e.site = site;
            e.world = world;
        }
        None => {
            map.insert(
                w.t().to_path_buf(),
                Serving {
                    _served: served,
                    site,
                    world,
                    made: HashSet::new(),
                    descs: HashMap::new(),
                    whens: HashMap::new(),
                    wrote_base: 0,
                },
            );
        }
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// A law's world in the served shape: the marker of the command-line stub
/// cleared, the marker of the adapter host standing in the home, the store
/// installed so the pin answers, and one site of the ports' fake world
/// answering the code-host reads over the operator's socket. The law
/// registers what the host holds with `s_pull` and its siblings, and reaches
/// the world itself with `s_world` for what they do not name. The default
/// branch answers no head until the law gives one with `s_main`, as the
/// fixtures of old held no default branch until the law put one.
pub fn served(name: &str) -> World {
    let w = host(name);
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    w.store_home();
    let world = Arc::new(w.site_code(|_| {}));
    world.as_ref().clone().named("acme/widget");
    world.as_ref().clone().forget_branch("main");
    bind(&w, world, |f| f);
    w
}

#[allow(dead_code)] // each test file uses a part of this module
/// The fake world the law's host answers from: `named`, `relation` and the
/// rest, cloned as its builders ask.
pub fn s_world(w: &World) -> Arc<PWorld> {
    with_serving(w, |e| e.world.clone())
}

#[allow(dead_code)] // each test file uses a part of this module
/// `reset` in the served shape: the fixtures, the home and the calls gone,
/// and the evidence of the served site put back where `reset` removed it:
/// the marker of the adapter host, the store, and the environment pair that
/// hands the runs the socket directory.
pub fn s_reset(w: &World) {
    reset(w);
    let world = s_world(w);
    let made: Vec<u64> = with_serving(w, |e| {
        let v = e.made.iter().copied().collect();
        e.made.clear();
        e.descs.clear();
        e.whens.clear();
        e.wrote_base = 0;
        v
    });
    for n in made {
        world.remove_change(n);
    }
    world.forget_branch("main");
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    w.store_home();
    w.site_code(|_| {});
    bind(w, world, |f| f);
}

#[allow(dead_code)] // each test file uses a part of this module
/// One run through the fresh site: the calls of the run are its own, read
/// back with `s_calls`. A law that reads one site across runs uses `preview`
/// and counts across them.
pub fn s_run(w: &World, words: &str) -> Run {
    let world = s_world(w);
    bind(w, world, |f| f);
    s_serving_env(w);
    let r = preview(w, words);
    s_stand_times(w);
    r
}

#[allow(dead_code)] // each test file uses a part of this module
/// One run whose site answers `faults`' rules: the law arms its own faults
/// and its hooks between the reads, and the calls of the run are its own.
pub fn s_run_with(
    w: &World,
    words: &str,
    faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
) -> Run {
    let world = s_world(w);
    bind(w, world, faults);
    s_serving_env(w);
    let r = preview(w, words);
    s_stand_times(w);
    r
}

#[allow(dead_code)] // each test file uses a part of this module
/// Register `n` as the host holds it: open, of `acme/widget`, opened by
/// person `p<n>`, who the site knows as a member, with head `sha` placed at
/// the branch the host answers and at the upstream's `refs/pull/<n>/head`,
/// titled `Change <n>`, described `SAID`, last edited at `WHEN`. A law that
/// names another repository, opener, description or time reaches for a
/// sibling; re-registering moves the head and edits the description, as a
/// person's push and edit do on the site.
pub fn s_pull(w: &World, n: u64, sha: &str) {
    s_pull_who(w, n, sha, "acme/widget", "MEMBER", true);
}

#[allow(dead_code)] // each test file uses a part of this module
/// As `s_pull`, of the repository `repo` ("" is one the site does not name,
/// a fork's head) and opened by a person the site knows as `who`, the old
/// fixtures' word, answered by the world as its own typed relation.
/// `head_ref` is whether the head is a commit of the real upstream.
pub fn s_pull_who(w: &World, n: u64, sha: &str, repo: &str, who: &str, head_ref: bool) {
    s_answer(w, n, sha, repo, who, None, None, head_ref);
}

#[allow(dead_code)] // each test file uses a part of this module
/// As `s_pull`, described `desc` and last edited at `when`, the words the
/// old fixtures held in `updated_at`.
pub fn s_pull_when(w: &World, n: u64, sha: &str, desc: &str, when: &str) {
    s_answer(
        w,
        n,
        sha,
        "acme/widget",
        "MEMBER",
        Some(desc),
        Some(when),
        true,
    );
}

#[allow(dead_code)] // each test file uses a part of this module
/// As `s_pull`, with no head at the upstream: a law that reads the answer
/// and never fetches this number gives a head that is no commit of the real
/// repository, as the shell's pull left it when update-ref had nothing.
pub fn s_listed(w: &World, n: u64, sha: &str) {
    s_answer(w, n, sha, "acme/widget", "MEMBER", None, None, false);
}

#[allow(dead_code)] // each test file uses a part of this module
/// `count` open pull requests numbered from `first`, of the repository
/// `repo` and opened by people the site knows as `who`, titled and described
/// as the old pages were. Their heads are the pages' invented ids: such a
/// list is read, never built from.
pub fn s_many(w: &World, first: u64, count: u64, repo: &str, who: &str) {
    for k in 0..count {
        let n = first + k;
        let sha = format!("{:040x}", n);
        s_answer(w, n, &sha, repo, who, None, None, false);
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site holds no author for `n`: the digest's author and its relation
/// answer nobody, as a change the site gives no person for does.
pub fn s_authorless(w: &World, n: u64, sha: &str) {
    let world = s_world(w);
    let made = with_serving(w, |e| e.made.insert(n));
    if made {
        world
            .as_ref()
            .clone()
            .change(n, &format!("topic-{n}"), |c| {
                c.title(&format!("Change {n}")).body(SAID).authorless(true)
            });
        with_serving(w, |e| {
            e.descs.insert(n, SAID.to_string());
            e.whens.insert(n, WHEN.to_string());
        });
    } else {
        world.as_ref().clone().edit_change(n, None, Some(SAID));
    }
    world.head_at(&format!("topic-{n}"), sha);
}

#[allow(clippy::too_many_arguments)] // one answer names every field the laws set
/// The one answer the host holds, from the parts a law names.
fn s_answer(
    w: &World,
    n: u64,
    sha: &str,
    repo: &str,
    who: &str,
    desc: Option<&str>,
    when: Option<&str>,
    head_ref: bool,
) {
    let world = s_world(w);
    let desc = desc
        .map(|d| d.to_string())
        .unwrap_or_else(|| with_serving(w, |e| e.descs.get(&n).cloned().unwrap_or(SAID.into())));
    let when = when
        .map(|t| t.to_string())
        .unwrap_or_else(|| with_serving(w, |e| e.whens.get(&n).cloned().unwrap_or(WHEN.into())));
    with_serving(w, |e| {
        e.descs.insert(n, desc.clone());
        e.whens.insert(n, when.clone());
    });
    if head_ref {
        git_in(
            &upstream(w),
            &["update-ref", &format!("refs/pull/{n}/head"), sha],
        );
    }
    world.clone().set_now(At::new(epoch(&when)));
    let branch = format!("topic-{n}");
    let made = with_serving(w, |e| e.made.insert(n));
    if made {
        let fork = !repo.eq_ignore_ascii_case("acme/widget");
        let login = format!("p{n}");
        let login2 = login.clone();
        let fresh = world.as_ref().clone();
        fresh.change(n, &branch, move |c| {
            let mut c = c.title(&format!("Change {n}"));
            if who.is_empty() {
                c = c.authorless(true);
            } else {
                c = c.author(&login2);
            }
            c = c.body(&desc);
            if fork {
                c = c.fork(true);
            }
            c
        });
        if !who.is_empty() {
            world.as_ref().clone().relation(&login, s_relation(who));
        }
    } else {
        if who.is_empty() {
            world.clone().unauthor_change(n);
        }
        world.clone().edit_change(n, None, Some(&desc));
    }
    world.head_at(&branch, sha);
}

#[allow(dead_code)] // each test file uses a part of this module
/// The association word of the old fixtures, as the port's typed answer:
/// the three the site names, and Outside for every other word it ever
/// answered, which is what those answers came to.
pub fn s_relation(who: &str) -> Relation {
    match who {
        "OWNER" => Relation::Owner,
        "MEMBER" => Relation::Member,
        "COLLABORATOR" => Relation::Collaborator,
        _ => Relation::Outside,
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// How the site knows `login`, moved as a person's standing moves between
/// two reads.
pub fn s_relation_to(w: &World, login: &str, relation: Relation) {
    s_world(w).as_ref().clone().relation(login, relation);
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site closes `n`: the list and the question answer it closed, and its
/// activity says so. A law's own `git merge` of the real history stays the
/// law's own.
pub fn s_close(w: &World, n: u64) {
    s_world(w).close_change(n);
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site merges `n`: its base gains a merge commit, as a person merging
/// on the site moves the default branch too.
pub fn s_merge(w: &World, n: u64) {
    let world = s_world(w);
    let had_main = world.head("main").is_some();
    if !had_main {
        world.push("main", "the first commit", "operator");
    }
    world.clone().merge_change(n, "operator");
    if !had_main {
        world.forget_branch("main");
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site reopens `n` between two reads.
pub fn s_reopen(w: &World, n: u64) {
    s_world(w).reopen_change(n);
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site knows `n` no more: the list and the question answer as they do
/// for a number it never heard of.
pub fn s_remove(w: &World, n: u64) {
    s_world(w).remove_change(n);
}

#[allow(dead_code)] // each test file uses a part of this module
/// A commit on the branch: the real git's, and the site's head of that
/// branch is that very commit, so the head a read answers is a commit the
/// fetch can bring. Returns the sha, as `commit` does.
pub fn s_commit(w: &World, branch: &str) -> String {
    let sha = commit(w, branch);
    s_world(w).head_at(branch, &sha);
    sha
}

#[allow(dead_code)] // each test file uses a part of this module
/// As `s_commit`, made with `with` as `commit_as` takes it.
pub fn s_commit_as(w: &World, branch: &str, with: &str) -> String {
    let sha = commit_as(w, branch, with);
    s_world(w).head_at(branch, &sha);
    sha
}

#[allow(dead_code)] // each test file uses a part of this module
/// The real git's main, answered by the site as the default branch's head:
/// the way a law holds a `main` the host can answer.
pub fn s_main(w: &World) -> String {
    s_commit(w, "main")
}

#[allow(dead_code)] // each test file uses a part of this module
/// The title the host answers for `n`, changed as a person changes it: the
/// time of the last edit stays where it was.
pub fn s_title(w: &World, n: u64, title: &str) {
    s_world(w).edit_change(n, Some(title), None);
}

#[allow(dead_code)] // each test file uses a part of this module
/// The description the host answers for `n`, edited as a person edits it,
/// and the time of the edit: the description read at the next run is this
/// text, and the notice record's time follows it.
pub fn s_desc_edit(w: &World, n: u64, desc: &str, when: &str) {
    with_serving(w, |e| {
        e.descs.insert(n, desc.to_string());
        e.whens.insert(n, when.to_string());
    });
    let world = s_world(w);
    world.clone().set_now(At::new(epoch(when)));
    world.edit_change(n, None, Some(desc));
}

#[allow(dead_code)] // each test file uses a part of this module
/// Move the site's clock to `when`, so the time the host gives for a later
/// edit of its own is that time.
pub fn s_now(w: &World, when: &str) {
    s_world(w).set_now(At::new(epoch(when)));
}

#[allow(dead_code)] // each test file uses a part of this module
/// The epoch seconds of one of the laws' fixed times, `2026-10-11T09:00:00Z`.
fn epoch(iso: &str) -> i64 {
    let b = iso.as_bytes();
    assert_eq!(b.len(), 20);
    assert_eq!(b[19], b'Z');
    let num = |a: usize, z: usize| -> i64 { iso[a..z].parse().expect("digits") };
    let (y, mo, d, h, mi, s) = (
        num(0, 4),
        num(5, 7),
        num(8, 10),
        num(11, 13),
        num(14, 16),
        num(17, 19),
    );
    let days = {
        let yy = if mo <= 2 { y - 1 } else { y };
        let era = if yy >= 0 { yy } else { yy - 399 } / 400;
        let yoe = yy - era * 400;
        let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    };
    days * 86400 + h * 3600 + mi * 60 + s
}

#[allow(dead_code)] // each test file uses a part of this module
/// What the last run called the site: one line per call.
pub fn s_asked(w: &World) -> Vec<String> {
    with_serving(w, |e| {
        e.site
            .asked()
            .iter()
            .map(|c| format!("{:?}", c.op))
            .collect()
    })
}

#[allow(dead_code)] // each test file uses a part of this module
/// The record of a notice carries the time the site gave for the pull
/// request in the iso shape the host held before the port, while the next
/// run stamps its list row in plain seconds: the comparison that lets a
/// record stand wants both shapes of the same instant. The fake gives one
/// instant, so the record's time is put into the shape the next run
/// compares after each run, and `notice_record` reads it back in the shape
/// the laws name. A record with no time on it stands for nothing and is
/// left as it is.
fn s_stand_times(w: &World) {
    let Ok(dirs) = fs::read_dir(pdir(w)) else {
        return;
    };
    for d in dirs.flatten() {
        let file = d.path().join(".notice");
        let Ok(line) = fs::read_to_string(&file) else {
            continue;
        };
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() == 5 && f[4].contains('T') && f[4].ends_with('Z') {
            let at = epoch(f[4]).to_string();
            let _ = fs::write(&file, format!("{} {} {} {} {at}\n", f[0], f[1], f[2], f[3]));
        }
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// Register the listed changes and close the numbers the law drops from the
/// list: the run's list is the open changes of the world, so a number it no
/// longer carries is one the site no longer keeps open.
pub fn s_list(w: &World, items: &[(u64, &str)]) {
    let keep: Vec<u64> = items.iter().map(|(n, _)| *n).collect();
    for (n, sha) in items {
        s_pull(w, *n, sha);
    }
    let gone: Vec<u64> = s_made(w)
        .into_iter()
        .filter(|n| !keep.contains(n))
        .collect();
    for n in gone {
        s_close(w, n);
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// Arm the current site to hold every code-host question on `gate`: the
/// law waits with `Gate::arrived` for a question to stand in the site and
/// lets it answer with `Gate::open`.
pub fn s_hold(w: &World, gate: Gate) {
    let world = s_world(w);
    bind(w, world, |f| {
        f.on(Op::CodeHost(CodeHostOp::Changes), Fault::Held(gate))
    });
    s_serving_env(w);
}

#[allow(dead_code)] // each test file uses a part of this module
/// A law that set its own environment wholesale would otherwise drop the
/// two lines that make a run served: the gh-stub marker cleared and the
/// adapter feature. They join every served run again, last written wins.
fn s_serving_env(w: &World) {
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
}

#[allow(dead_code)] // each test file uses a part of this module
/// The numbers the law has registered with the host.
pub fn s_made(w: &World) -> Vec<u64> {
    with_serving(w, |e| e.made.iter().copied().collect())
}

#[allow(dead_code)] // each test file uses a part of this module
/// The calls the current site took of `op`: `s_run` and `s_run_with` bind a
/// fresh one, so the count is that run's.
pub fn s_calls(w: &World, op: Op) -> u32 {
    with_serving(w, |e| e.site.calls(op))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The calls the current site took of the list read.
pub fn s_list_calls(w: &World) -> u32 {
    s_calls(w, Op::CodeHost(CodeHostOp::Changes))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The writes the site took since the last `s_rm_writes`, in the order the
/// runs asked them: the number and the description written. The old stub's
/// log of `api -X` lines is the world's record of writes.
pub fn s_writes(w: &World) -> Vec<(u64, String)> {
    let base = with_serving(w, |e| e.wrote_base);
    s_world(w)
        .wrote()
        .into_iter()
        .skip(base)
        .filter_map(|wr| match wr.what {
            PortWrite::EditChange { no, body, .. } => Some((
                no.get(),
                match body {
                    Some(tehas_ports::Body::Text(t)) => t,
                    _ => String::new(),
                },
            )),
            _ => None,
        })
        .collect()
}

#[allow(dead_code)] // each test file uses a part of this module
/// How many descriptions were written since the last `s_rm_writes`.
pub fn s_writes_lines(w: &World) -> usize {
    s_writes(w).len()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The description the last write for `n` carried since the last
/// `s_rm_writes`, or "" when no write touched it: the old stub's `desc-<n>`
/// file, which only existed once something had been written.
pub fn s_told(w: &World, n: u64) -> String {
    // what `$(cat)` of the old stub's desc file gave.
    s_writes(w)
        .into_iter()
        .rev()
        .find(|(m, _)| *m == n)
        .map(|(_, b)| b.trim_end_matches('\n').to_string())
        .unwrap_or_default()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The last bytes of the description the last write for `n` carried, as one
/// line of hex: the old stub's file read the same way.
pub fn s_told_bytes(w: &World, n: u64, count: usize) -> String {
    // the raw file of the old stub, trailing newlines and all.
    let body = s_writes(w)
        .into_iter()
        .rev()
        .find(|(m, _)| *m == n)
        .map(|(_, b)| b)
        .unwrap_or_default();
    let b = body.as_bytes();
    b[b.len().saturating_sub(count)..]
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

#[allow(dead_code)] // each test file uses a part of this module
/// Count away the writes recorded so far: `s_writes` and `s_told` tell what
/// later runs' answers wrote, as the old stub's marker file did.
pub fn s_rm_writes(w: &World) {
    let n = s_world(w).wrote().len();
    with_serving(w, |e| e.wrote_base = n);
}
