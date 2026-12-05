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
    cat(&pdir(w).join(n).join(".notice"))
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
