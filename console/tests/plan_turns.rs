//! `tehas plan`, one turn of a planning session: later turns and what the
//! runner answers, the slice that must be there before a container starts,
//! and what a session carries from one turn to the next. Ported from
//! test/plan_turns_test.sh (T15). A stub docker answers as pi-rukas's
//! headless runner does, so no model runs: the turn's document comes from
//! `fx/doc.json`, its exit status from `fx/doc.rc`, `fx/keeps` leaves what
//! the runner keeps of the session in the clone's git directory, and
//! `fx/live` makes the runner hold. The twelve calls that are not a turn are
//! refused by the harness helper its owner holds (console/tests/common, the
//! #2818 lane). The words a case pins of gh and of the runner sit in the
//! private consts beside this file's world.

mod common;

use common::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use tehas_core::home::TokenDir;
use tehas_core::testing::GIT_BIN;

#[path = "../cycle/tests/docker_args/mod.rs"]
mod docker_args;

use docker_args::*;

/// The runner the container runs.
const RUNNER: &str = "/opt/pi-rukas/bin/pi-rukas-headless";

/// The expected call line of the issue read, spelled here once.
const ISSUE_VIEW_LINE: &str = "issue view 7 --repo acme/widget --json title,body";

/// The slice limits a host hands out, all fourteen words present.
const FOURTEEN: &str =
    "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024";

/// The document of a turn that asked one question, as pi-rukas numbers them.
const ASKED: &str = r#"{"subcommand":"plan","mode":"turn","exitCode":11,"status":"question","session":{"id":"abc-123","turn":1},
    "text":"The plan needs answers before it can be drafted (1 question).",
    "questions":[{"id":"q1","question":"Which store, SQLite or files?","options":[],"resolution":"SQLite"}]}"#;

/// The document of a turn that drafted a plan.
const SHOWN: &str = r###"{"subcommand":"plan","mode":"turn","exitCode":12,"status":"shown","session":{"id":"abc-123","turn":2},
    "text":"Drafted plan: Faster search. It has 1 open point: answer them, ask for changes, or confirm to file it as it is.",
    "title":"Faster search","spec":"## Context\n\nSearch is slow.\n\n## Acceptance criteria\n\n- p95 under 100 ms","reviewedDigest":"d1",
    "questions":[{"id":"q1","question":"Index on the title too?","options":[],"resolution":"Yes, both"}]}"###;

/// git in `dir`, its output without the last newline.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

fn id_u() -> String {
    let out = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The image a turn runs.
fn image() -> String {
    format!("tehas/pi-rukas:uid{}", id_u())
}

/// A word as bash reads it back, in single quotes.
fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The names in `dir`, sorted, none when there is no `dir`.
fn names(dir: &Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut v: Vec<String> = rd
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// How many entries are under `dir`, at any depth.
fn under(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|rd| {
            rd.map(|e| {
                let p = e.unwrap().path();
                1 + if p.is_dir() && !p.is_symlink() {
                    under(&p)
                } else {
                    0
                }
            })
            .sum()
        })
        .unwrap_or(0)
}

fn write(p: impl AsRef<Path>, text: &str) {
    let p = p.as_ref();
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p.as_ref()).unwrap_or_default()
}

#[track_caller]
fn eq(what: &str, got: &str, want: &str) {
    assert_eq!(got, want, "{what}");
}

#[track_caller]
fn has(what: &str, text: &str, part: &str) {
    assert!(text.contains(part), "{what}: {text:?} lacks {part:?}");
}

#[track_caller]
fn lacks(what: &str, text: &str, part: &str) {
    assert!(!text.contains(part), "{what}: {text:?} holds {part:?}");
}

/// A host whose slice is good, with a product checkout of acme/widget whose
/// main holds the gate, and a docker stub that answers the runner: a plan
/// turn reads `fx/doc.json` and exits `fx/doc.rc`, and `fx/keeps` and
/// `fx/live` make it keep and hold. The CPU quota follows the host's CPUs,
/// 16, and the command looks at the container every 0.05s.
struct Plan {
    w: World,
    /// The product repository.
    upstream: PathBuf,
    /// The host's checkout of it.
    checkout: PathBuf,
    /// The workspace of the turn of issue 7, as a plan names it.
    tree: PathBuf,
    /// What a container sees of that workspace.
    ws: PathBuf,
}

/// The docker stub of a plan host: the info and the capability answer read
/// fixtures, every call records its arguments and its token, the runner's
/// call notes what the container holds and leaves what the turn answers.
fn docker_stub() -> String {
    let body = r###"if [ "$1" = info ]; then cat "$T/docker.info"; exit; fi
# tehas plan and tehas work ask the image what it supports.
case " $* " in *" --capabilities "*) cat "$T/caps.json" 2>/dev/null; exit ;; esac
if [ -e "$T/docker.n" ]; then n=$(<"$T/docker.n"); else n=0; fi
n=$((n+1)); printf "%s\n" "$n" >"$T/docker.n"
printf "%s\n" "$@" >"$T/calls/docker.args.$n"
printf "%s\n" "${GH_TOKEN:-}" >"$T/calls/docker.token.$n"
case " $* " in
  *" stop "*) : >"$T/calls/stopped" ;;
  *" @RUNNER@ plan "*)
  ws=$T/home/tehas/work/widget-plan-7
  cat "$ws/.tehas/brief.md" >"$T/calls/brief.seen" 2>/dev/null
  cat "$ws/.tehas/answer.md" >"$T/calls/answer.seen" 2>/dev/null
  @GIT@ -C "$ws" status --porcelain >"$T/calls/tree.status" 2>&1
  cp "$ws/.git/info/exclude" "$T/calls/exclude.seen" 2>/dev/null
  mkdir -p "$ws/.tehas/definition" && echo "{}" >"$ws/.tehas/definition/app.json"
  @GIT@ -C "$ws" status --porcelain -uall >"$T/calls/tree.status.definition" 2>&1
  @GIT@ -C "$ws" rev-parse HEAD >"$T/calls/head.seen" 2>&1
  cat "$ws.images/manifest.json" >"$T/calls/manifest.seen" 2>/dev/null
  (cd "$ws/.git/pi-plan-sessions" 2>/dev/null && find . -type f | LC_ALL=C sort) >"$T/calls/sessions.given"
  cat "$ws/.git/pi-plan-sessions/abc-123/session.json" >"$T/calls/sessions.first" 2>/dev/null
  [ ! -e "$T/keeps" ] || . "$T/keeps"
  [ ! -e "$T/live" ] || . "$T/live"
  cat "$T/doc.json" 2>/dev/null
  exit "$(cat "$T/doc.rc" 2>/dev/null || echo 11)" ;;
  *" image inspect "*) cat "$T/image.label" 2>/dev/null ;;
esac"###;
    body.replace("@RUNNER@", RUNNER).replace("@GIT@", GIT_BIN)
}

impl Plan {
    fn new(name: &str) -> Plan {
        static CYCLE: Once = Once::new();
        static ATTACH: Once = Once::new();
        let w = World::new(&format!("plan-{name}"));
        fs::remove_file(w.t().join("bin/gh")).unwrap();
        tehas_core::testing::install_gh_shim(&w.home).unwrap();
        w.stub("nproc", "echo 16");
        let t = w.t().to_path_buf();
        let upstream = t.join("git/acme/widget");
        let checkout = w.home.join("repos/widget");
        fs::create_dir_all(&upstream).unwrap();
        git(&upstream, &["init", "-q", "-b", "main"]);
        commit(&upstream, &["--allow-empty", "-m", "first"]);
        // One case runs tehas work, which parks a product with no gate. The
        // gate is read at the clone's commit, so it is committed here.
        write(upstream.join(".pi/verify-cmd"), "scripts/verify.sh\n");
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
        w.stub(DOCKER_BIN, &docker_stub());
        // The command as a host has it: beside the console, which shapes what
        // a turn says (console/src/plan.rs), with tehas-cycle beside it for
        // the container limits.
        symlink(root().join("bin/tehas"), t.join("tree/bin/tehas")).unwrap();
        tehas_core::testing::link_exe(
            &built("tehas-cycle", &CYCLE),
            &t.join("tree/libexec/tehas-cycle"),
        )
        .unwrap();
        w.fx(
            "home/.gitconfig",
            "[user]\n\tname = Test Bot\n\temail = bot@example.com\n",
        );
        // Pi's settings as install.sh leaves them on a host.
        w.fx(
            "home/.pi/agent/settings.json",
            "{\"retry\":{\"provider\":{\"timeoutMs\":600000,\"maxRetries\":8,\"maxRetryDelayMs\":60000}}}\n",
        );
        w.fx("home/.pi/agent/models.json", "{\"providers\":{}}\n");
        w.stub(SYSTEMCTL_BIN, r#"cat "$T/slice.show""#);
        // The command looks at the container once a second. Here it looks
        // every 0.05s: a sleep that returned at once would spin until the
        // stubbed run ends.
        w.stub("sleep", r#"exec "$(command -pv sleep)" 0.05"#);
        // An issue's attachments are read by the real attachment checker.
        tehas_core::testing::link_exe(&built("attach", &ATTACH), &w.home.join("libexec/attach"))
            .unwrap();
        let tree = w.home.join("work/widget-plan-7");
        let ws = w.home.join("work/widget");
        let p = Plan {
            upstream,
            checkout,
            tree,
            ws,
            w,
        };
        p.slice_good();
        p.reset();
        p
    }

    fn t(&self) -> &Path {
        self.w.t()
    }

    /// What the runner answers: `turn_doc <exit status> <document>`.
    fn turn_doc(&self, rc: u8, doc: &str) {
        self.w.fx("doc.json", &format!("{doc}\n"));
        self.w.fx("doc.rc", &format!("{rc}\n"));
    }

    /// A turn that asked one question.
    fn asked(&self) {
        self.turn_doc(11, ASKED);
    }

    /// A turn that drafted a plan.
    fn shown(&self) {
        self.turn_doc(12, SHOWN);
    }

    /// What the runner keeps of the session in the clone's git directory, as
    /// it would leave it.
    fn runner_keeps(&self, record: &str) {
        self.w.fx(
            "keeps",
            &format!(
                "mkdir -p \"$ws/.git/pi-plan-sessions/abc-123\"\nprintf '%s\\n' '{record}' >\"$ws/.git/pi-plan-sessions/abc-123/session.json\"\n"
            ),
        );
    }

    /// The plan turns' capability answer.
    fn caps_plan(&self) {
        self.w.fx(
            "caps.json",
            "{\"contract\":\"0.14.0\",\"features\":{\"planTurns\":true}}\n",
        );
    }

    fn slice_show(&self, lines: &[&str]) {
        self.w.fx("slice.show", &format!("{}\n", lines.join("\n")));
    }

    fn slice_state(&self, full: &str) {
        let _ = fs::remove_dir_all(self.t().join("cgroup"));
        write(
            self.t().join("cgroup/cgroup.controllers"),
            "cpuset cpu io memory hugetlb pids rdma misc\n",
        );
        write(
            self.t()
                .join("cgroup/tehas.slice")
                .join("memory.pressure"),
            &format!(
                "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60={full} avg300=0.00 total=0\n"
            ),
        );
    }

    /// A host with the root step done: an 8 GiB slice (a 2048m container
    /// ceiling), Docker on systemd and cgroup v2.
    fn slice_good(&self) {
        self.slice_show(&[
            "FragmentPath=/etc/systemd/system/tehas.slice",
            "ActiveState=active",
            "MemoryMax=8589934592",
        ]);
        self.w.fx("docker.info", "systemd 2\n");
        self.slice_state("0.00");
    }

    /// The world of the shell's reset(): a fresh fixture set, the asked
    /// answer, the minimal instance, the token and the cgroup root, a good
    /// slice and the issue's brief.
    fn reset(&self) {
        self.w.clear_calls();
        let _ = fs::remove_dir_all(self.t().join("calls"));
        fs::create_dir_all(self.t().join("calls")).unwrap();
        let _ = fs::remove_file(self.t().join("docker.n"));
        let _ = fs::remove_file(self.t().join("out.json"));
        self.w.rm_fx("live");
        self.w.rm_fx("keeps");
        let _ = fs::remove_dir_all(self.t().join("keep"));
        self.asked();
        self.caps_plan();
        self.w.minimal(&[]);
        self.env(&["GH_TOKEN=test-token"]);
        self.slice_good();
        self.w.fx("brief.md", "# Faster search\n\nMake it fast.\n");
    }

    /// Where a case's brief stands: the shell's reset wrote it to $T/brief.md.
    fn brief_path(&self) -> PathBuf {
        self.t().join("brief.md")
    }

    /// What a call recorded at `name`, with the newlines a shell's `$(cat)`
    /// would take away.
    fn seen(&self, name: &str) -> String {
        self.call_seen(name).trim_end_matches('\n').to_string()
    }

    /// The approved text as a turn is given it: the brief, then the issue
    /// brief.
    fn with_brief(&self, text: &str) -> String {
        let issue_brief = fs::read_to_string(root().join("lib/issue-brief.md")).unwrap();
        format!("{text}\n\n---\n\n{issue_brief}")
    }

    /// The words of every later run, as T_ENV gave them.
    fn env(&self, pairs: &[&str]) {
        self.w.set_env(pairs);
        let root = self.t().join("cgroup");
        self.w.env("TEHAS_CGROUP_ROOT", &root.to_string_lossy());
    }

    /// tehas plan with these words, as a host runs it. No program the gate
    /// denies is reached.
    fn plan<S: AsRef<str>>(&self, words: &[S]) -> Run {
        self.plan_at(&self.t().join("tree"), words)
    }

    /// tehas plan with these words, run from the bin of `tree`.
    fn plan_at<S: AsRef<str>>(&self, tree: &Path, words: &[S]) -> Run {
        let words: Vec<String> = words.iter().map(|w| quote(w.as_ref())).collect();
        let cmd = tree.join("bin/tehas");
        let r = self
            .w
            .sh(&format!("{} plan {}", cmd.display(), words.join(" ")));
        assert_eq!(read(self.t().join("denied")), "", "{}", r.out);
        r
    }

    /// The words of a first turn of issue 7, as the dispatcher gives them.
    fn first_words(&self) -> Vec<String> {
        vec![
            "7".into(),
            "--out".into(),
            self.t().join("out.json").to_string_lossy().into_owned(),
            "--keep".into(),
            self.t().join("keep").to_string_lossy().into_owned(),
            "--brief".into(),
            self.brief_path().to_string_lossy().into_owned(),
        ]
    }

    /// The words of a later turn of issue 7, whose answer sits at `answer`.
    fn later_words(&self, answer: &Path) -> Vec<String> {
        vec![
            "7".into(),
            "--out".into(),
            self.t().join("out.json").to_string_lossy().into_owned(),
            "--keep".into(),
            self.t().join("keep").to_string_lossy().into_owned(),
            "--session".into(),
            "abc-123".into(),
            "--answer".into(),
            answer.to_string_lossy().into_owned(),
        ]
    }

    /// A session whose first turn ran and kept its record.
    fn first_turn_ran(&self) {
        self.reset();
        self.runner_keeps("{\"turn\":1}");
        let words = self.first_words();
        let r = self.plan(&words);
        assert_eq!(r.rc, 0, "{}", r.out);
        self.w.rm_fx("keeps");
        self.clear_docker_calls();
    }

    /// The docker calls are forgotten.
    fn clear_docker_calls(&self) {
        self.w.clear_calls();
        let _ = fs::remove_dir_all(self.t().join("calls"));
        fs::create_dir_all(self.t().join("calls")).unwrap();
        let _ = fs::remove_file(self.t().join("docker.n"));
    }

    /// How many containers were started.
    fn containers(&self) -> usize {
        names(&self.t().join("calls"))
            .into_iter()
            .filter(|n| n.starts_with("docker.args."))
            .count()
    }

    /// The arguments of the call that ran the runner, one per line.
    fn turn_args(&self) -> Vec<String> {
        let mut files: Vec<PathBuf> = names(&self.t().join("calls"))
            .into_iter()
            .filter(|n| n.starts_with("docker.args."))
            .map(|n| self.t().join("calls").join(n))
            .collect();
        files.sort();
        for f in files {
            let text = read(&f);
            if text.lines().any(|l| l == RUNNER) {
                return text.lines().map(String::from).collect();
            }
        }
        vec![]
    }

    /// The values that follow a flag of the runner's call.
    fn after(&self, flag: &str) -> Vec<String> {
        let args = self.turn_args();
        args.windows(2)
            .filter(|w| w[0] == flag)
            .map(|w| w[1].clone())
            .collect()
    }

    /// How many times this exact word stands in the runner's call.
    fn exactly(&self, word: &str) -> usize {
        self.turn_args().iter().filter(|a| *a == word).count()
    }

    /// The words from the image to the end, as the shell's tail_of printed
    /// them: one line, separated by single spaces, with the last space kept.
    fn tail_of(&self) -> String {
        let args = self.turn_args();
        let image = image();
        match args.iter().position(|a| *a == image) {
            Some(at) => {
                let mut s = args[at..].join(" ");
                s.push(' ');
                s
            }
            None => String::new(),
        }
    }

    /// What the container saw at `rel` under the workspace.
    fn call_seen(&self, name: &str) -> String {
        read(self.t().join(format!("calls/{name}")))
    }

    /// A second tree whose tehas-cycle hands out exactly these limits words
    /// for `sandbox limits`, and the real one for anything else.
    fn short_tree(&self, words: &[&str]) -> PathBuf {
        static CYCLE: Once = Once::new();
        let short = self.t().join("short");
        let _ = fs::remove_dir_all(&short);
        fs::create_dir_all(short.join("bin")).unwrap();
        fs::create_dir_all(short.join("libexec")).unwrap();
        symlink(root().join("bin/tehas"), short.join("bin/tehas")).unwrap();
        symlink(root().join("bin/tehasbot"), short.join("bin/tehasbot")).unwrap();
        symlink(root().join("lib"), short.join("lib")).unwrap();
        tehas_core::testing::link_exe(&self.w.console(), &short.join("libexec/console")).unwrap();
        let real = built("tehas-cycle", &CYCLE);
        let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
        let body = format!(
            "#!/bin/bash\n[ \"$1 $2\" = \"sandbox limits\" ] || exec {} \"$@\"\nprintf '%s\\0' {}\n",
            real.display(),
            words.join(" ")
        );
        tehas_core::testing::write_exe(short.join("libexec/tehas-cycle"), body).unwrap();
        short
    }

    /// A host whose work and logs are gone, as `without` left it.
    fn without(&self) {
        self.reset();
        let _ = fs::remove_dir_all(self.w.home.join("work"));
        let _ = fs::remove_dir_all(self.w.home.join("logs"));
    }

    /// A run that was refused before anything was made.
    fn refused(&self, r: &Run) {
        assert_eq!(r.rc, 78, "{}", r.out);
        assert_eq!(self.containers(), 0, "{}", r.out);
        lacks("docker calls", &self.w.calls(DOCKER_BIN), "run ");
        let made = under(&self.w.home.join("work"))
            + under(&self.w.home.join("logs"))
            + usize::from(self.t().join("out.json").exists());
        assert_eq!(made, 0, "{}", r.out);
    }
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

/// `out.json` as the cases read it: the fields they name, and the order
/// their pins spell them in. `out_text` is the whole document.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Out {
    text: Option<String>,
    session: Option<String>,
    question: Option<Question>,
    update: Option<Update>,
    filed: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Question {
    question: Option<String>,
    options: Vec<Opt>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Opt {
    label: Option<String>,
}

/// The field order is the order the pins spell: body, then title.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Update {
    body: Option<String>,
    title: Option<String>,
}

impl Out {
    /// The text the document says.
    fn text_said(&self) -> &str {
        self.text.as_deref().expect("the text is said")
    }

    /// The question the document says.
    fn question_said(&self) -> &str {
        self.question
            .as_ref()
            .and_then(|q| q.question.as_deref())
            .expect("the question is said")
    }

    /// The options as the document says them, for a pin of the whole list.
    fn options_said(&self) -> String {
        serde_json::to_string(
            &self
                .question
                .iter()
                .flat_map(|q| q.options.iter())
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }

    /// The labels the options say, in their order.
    fn option_labels(&self) -> String {
        serde_json::to_string(
            &self
                .question
                .iter()
                .flat_map(|q| q.options.iter())
                .map(|o| &o.label)
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }
}

fn out(p: &Plan) -> Out {
    serde_json::from_str(&read(p.t().join("out.json"))).expect("out.json")
}

/// The bytes of `out.json` as the shell's `$(jq -c .)` saw them: the file is
/// pretty, the pin is the same document reprinted compact. The document as a
/// whole, not the `Out` above, which keeps only the fields the cases read.
fn out_text(p: &Plan) -> String {
    let doc: serde_json::Value =
        serde_json::from_str(&read(p.t().join("out.json"))).expect("out.json");
    serde_json::to_string(&doc).unwrap()
}

fn answer_at(p: &Plan, name: &str, text: &str) -> PathBuf {
    let path = p.t().join(name);
    write(&path, &format!("{text}\n"));
    path
}

// --- Later turns and what the runner answers ------------------------------------

#[test]
fn a_later_turn_resumes_the_session_and_gives_the_answer_as_it_was_written() {
    let p = Plan::new("later-resume");
    p.first_turn_ran();
    let answer = answer_at(
        &p,
        "answer.md",
        "- \"Adopt all\", but keep `tagged-at` open\n\nsecond line with 'quotes' and $HOME",
    );
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq(
        "the runner's call",
        &p.tail_of(),
        &format!(
            "{IMG} {RUNNER} plan --resume abc-123 --answer {WS}/.tehas/answer.md ",
            IMG = image(),
            WS = p.ws.display()
        ),
    );
    eq(
        "the answer as written",
        &p.call_seen("answer.seen"),
        &read(&answer),
    );
    eq("the tree stays clean", &p.call_seen("tree.status"), "");
    assert!(!p.ws.join(".tehas/brief.md").exists());
}

#[test]
fn a_drafted_plan_is_posted_with_its_title_and_spec_and_one_box() {
    let p = Plan::new("drafted-posted");
    p.shown();
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = out(&p);
    eq(
        "the text",
        o.text_said(),
        "Drafted plan: Faster search. It has 1 open point: answer them, ask for changes, or confirm to file it as it is.\n\n### Faster search\n\n## Context\n\nSearch is slow.\n\n## Acceptance criteria\n\n- p95 under 100 ms",
    );
    eq(
        "the question",
        o.question_said(),
        "Open points, with the planner's proposals:\n\n1. Index on the title too?\n   Proposed: Yes, both\n\nReply `1` (Update this issue) to make the plan, proposals included, this issue's text, or reply in your own words to change it.",
    );
    eq(
        "the options",
        &o.option_labels(),
        r#"["Update this issue"]"#,
    );
    eq(
        "the kept exit",
        &read(p.t().join("keep/exit"))
            .trim_end_matches('\n')
            .to_string(),
        "12",
    );
    eq(
        "the kept draft",
        &read(p.t().join("keep/draft.json"))
            .trim_end_matches('\n')
            .to_string(),
        r###"{"shown":{"body":"## Context\n\nSearch is slow.\n\n## Acceptance criteria\n\n- p95 under 100 ms","title":"Faster search"},"spec":"## Context\n\nSearch is slow.\n\n## Acceptance criteria\n\n- p95 under 100 ms","title":"Faster search"}"###,
    );
}

#[test]
fn a_refine_session_s_drafted_plan_also_offers_file_as_a_new_issue() {
    let p = Plan::new("refine-offer");
    p.shown();
    let mut words = p.first_words();
    words.extend(["--kind".into(), "refine".into()]);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = out(&p);
    has(
        "the question",
        o.question_said(),
        "this issue's text, `2` (File as a new issue) to file it as its own issue, or reply in your own words to change it.",
    );
    eq(
        "the options",
        &o.option_labels(),
        r#"["Update this issue","File as a new issue"]"#,
    );
}

#[test]
fn update_this_issue_runs_no_container_and_hands_the_plan_to_the_dispatcher() {
    let p = Plan::new("update-issue");
    // The shell runs this on the keep of the refine turn before it.
    p.shown();
    let mut words = p.first_words();
    words.extend(["--kind".into(), "refine".into()]);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    p.w.gh_stub("printf \"%s\\n\" \"$*\" >>\"$T/calls/gh.args\"; cat \"$T/view.json\"");
    p.w.fx(
        "view.json",
        "{\"title\":\"search\",\"body\":\"make it fast\\n\\nreally\"}\n",
    );
    p.clear_docker_calls();
    let answer = answer_at(&p, "answer.md", "alice chose: Update this issue");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
    eq(
        "the gh call",
        &read(p.t().join("calls/gh.args"))
            .trim_end_matches('\n')
            .to_string(),
        ISSUE_VIEW_LINE,
    );
    let o = out(&p);
    eq(
        "the out",
        &serde_json::to_string(&(&o.session, &o.question, &o.update)).unwrap(),
        r###"["abc-123",null,{"body":"## Context\n\nSearch is slow.\n\n## Acceptance criteria\n\n- p95 under 100 ms","title":"Faster search"}]"###,
    );
    eq(
        "the text",
        o.text_said(),
        &format!(
            "This issue now holds the plan. Apply `{}` to build it.\n\n<details><summary>The text it replaced</summary>\n\n> # search\n> \n> make it fast\n> \n> really\n\n</details>",
            label_of("Act::Approve")
        ),
    );
}

#[test]
fn an_update_this_issue_that_cannot_be_read_or_has_no_draft_fails() {
    let p = Plan::new("update-fails");
    p.shown();
    let mut words = p.first_words();
    words.extend(["--kind".into(), "refine".into()]);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The t_case of the shell's case clears the calls: the seed turn belongs
    // to the case before and stands in the keep only.
    p.clear_docker_calls();
    p.w.fx(
        "view.json",
        "{\"title\":\"search\",\"body\":\"make it fast\\n\\nreally\"}\n",
    );
    let answer = answer_at(&p, "answer.md", "alice chose: Update this issue");
    let words = p.later_words(&answer);
    let _ = fs::remove_file(p.t().join("out.json"));
    p.w.gh_stub("exit 1");
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "{}", r.out);
    assert!(!p.t().join("out.json").exists(), "{}", r.out);
    p.w.gh_stub("cat \"$T/view.json\"");
    let _ = fs::remove_file(p.t().join("keep/draft.json"));
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
}

#[test]
fn a_draft_the_text_check_refuses_is_shown_and_never_offered() {
    for (title, spec) in [
        ("EPIC: EPIC", "## Context\n\nSearch is slow."),
        ("work work", "## Context\n\nSearch is slow."),
        (
            "Faster search",
            "Descriptor: what the issue is\n\n## Prior context inventory\n\n- the file",
        ),
        ("Faster search", "[context param]\n\n[context param]"),
    ] {
        let p = Plan::new("text-check");
        p.turn_doc(
            12,
            &format!(
                r###"{{"subcommand":"plan","mode":"turn","exitCode":12,"status":"shown","session":{{"id":"abc-123","turn":2}},"text":"Drafted.","title":{title},"spec":{spec},"questions":[]}}"###,
                title = serde_json::to_string(title).unwrap(),
                spec = serde_json::to_string(spec).unwrap(),
            ),
        );
        let words = p.first_words();
        let r = p.plan(&words);
        assert_eq!(r.rc, 0, "{}", r.out);
        let o = out(&p);
        // Shown with the rule it failed and no box to tick, and no clear is
        // said: jq's [.clear, .question.options[].label] is then [null].
        eq(
            "no clear is said",
            &json_at(&read(p.t().join("out.json")), "/clear"),
            "null",
        );
        eq("no options", &o.options_said(), "[]");
        has(
            "the refusal",
            o.question_said(),
            "Tehas does not offer this plan as the text of an issue",
        );
        let answer = answer_at(&p, "answer.md", "alice chose: Update this issue");
        p.w.gh_stub(
            r#"case "$*" in *"{ databaseId nameWithOwner } }") exit 0 ;; esac; printf "%s\n" "$*" >>"$T/calls/gh.args"; cat "$T/view.json""#,
        );
        p.w.fx(
            "view.json",
            "{\"title\":\"search\",\"body\":\"make it fast\"}\n",
        );
        p.clear_docker_calls();
        let words = p.later_words(&answer);
        let r = p.plan(&words);
        assert_eq!(r.rc, 0, "{}", r.out);
        // The text is one line. What the person reads is the same text as
        // the question, as the comment the dispatcher posts holds one line
        // of its own.
        let o = out(&p);
        eq(
            "no update, no box, one line",
            &serde_json::to_string(&(
                &o.update,
                o.question.as_ref().map_or(0, |q| q.options.len()),
                o.text_said().lines().count(),
            ))
            .unwrap(),
            "[null,0,1]",
        );
        let q = o.question_said();
        has(
            "the refusal",
            q,
            "Tehas did not make the drafted plan this issue's text",
        );
        has("the ask", q, "Reply");
        eq("the text is the question", o.text_said(), q);
    }
}

#[test]
fn a_plan_longer_than_a_comment_holds_is_cut_and_says_so() {
    let p = Plan::new("cut-plan");
    // Words, so the text check lets the plan be offered.
    let spec = "Search reads the index. ".repeat(50000 / 23 + 1);
    let spec = &spec[..50000];
    p.turn_doc(
        12,
        &format!(
            r###"{{"session":{{"id":"abc-123"}},"text":"Drafted.","title":"Big","spec":{spec},"questions":[]}}"###,
            spec = serde_json::to_string(spec).unwrap(),
        ),
    );
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = out(&p);
    has(
        "the cut is said",
        o.text_said(),
        "(cut: the plan is longer than a comment holds)",
    );
    assert!(o.text_said().chars().count() < 41000);
    eq(
        "the question",
        o.question_said(),
        "Reply `1` (Update this issue) to make the plan, proposals included, this issue's text, or reply in your own words to change it.",
    );
}

#[test]
fn a_tick_on_file_as_a_new_issue_files_on_the_host_and_names_the_issue() {
    let p = Plan::new("file-new");
    p.shown();
    p.runner_keeps("{\"turn\":2}");
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    p.clear_docker_calls();
    // What GitHub answers the host's POST of the issue.
    p.w.fx(
        "view.json",
        "{\"number\":41,\"html_url\":\"https://github.com/acme/widget/issues/41\",\"title\":\"Faster search\",\"body\":\"\"}\n",
    );
    p.w.gh_stub("printf \"%s\\n\" \"$*\" >>\"$T/calls/gh.create\"; cat \"$T/view.json\"");
    let answer = answer_at(&p, "answer.md", "alice chose: File as a new issue");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
    let o = out(&p);
    eq(
        "the out",
        &serde_json::to_string(&(&o.session, &o.text, &o.question, &o.filed)).unwrap(),
        r#"["abc-123","Filed https://github.com/acme/widget/issues/41: Faster search.",null,["https://github.com/acme/widget/issues/41"]]"#,
    );
    assert!(!p.t().join("keep/filing").exists());
    eq(
        "the kept exit",
        &read(p.t().join("keep/exit"))
            .trim_end_matches('\n')
            .to_string(),
        "12",
    );
}

#[test]
fn file_this_plan_files_after_the_line_of_what_the_session_filed() {
    let p = Plan::new("file-again");
    // The shell runs this on the keep of the filing case before it.
    p.shown();
    p.runner_keeps("{\"turn\":2}");
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let answer = answer_at(
        &p,
        "answer.md",
        "Already filed in this session: https://github.com/acme/widget/issues/40\n\nalice chose: File this plan",
    );
    write(p.t().join("keep/exit"), "12\n");
    p.clear_docker_calls();
    p.w
        .fx("view.json", "{\"number\":41,\"html_url\":\"https://github.com/acme/widget/issues/41\",\"title\":\"Faster search\",\"body\":\"\"}\n");
    p.w.gh_stub("printf \"%s\\n\" \"$*\" >>\"$T/calls/gh.create\"; cat \"$T/view.json\"");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
    let o = out(&p);
    eq(
        "the filed list",
        &serde_json::to_string(&o.filed).unwrap(),
        r#"["https://github.com/acme/widget/issues/41"]"#,
    );
}

#[test]
fn any_other_answer_after_a_drafted_plan_changes_it() {
    for (last, answer) in [
        ("12", "alice replied on the issue: make it two issues"),
        ("11", "alice chose: File this plan"),
        ("", "alice chose: File this plan"),
        ("11", "alice chose: Update this issue"),
    ] {
        let p = Plan::new("other-answer");
        p.first_turn_ran();
        if last.is_empty() {
            let _ = fs::remove_file(p.t().join("keep/exit"));
        } else {
            write(p.t().join("keep/exit"), &format!("{last}\n"));
        }
        let answer_file = answer_at(&p, "answer.md", answer);
        let words = p.later_words(&answer_file);
        let r = p.plan(&words);
        assert_eq!(r.rc, 0, "{}", r.out);
        eq(
            "the resume names the session",
            &p.after("--resume").join(" "),
            "abc-123",
        );
        assert_eq!(p.exactly("--confirm"), 0, "{}", r.out);
        eq("the answer as written", &p.seen("answer.seen"), answer);
    }
}

#[test]
fn two_or_more_questions_are_posted_as_one_numbered_text() {
    let p = Plan::new("two-questions");
    p.turn_doc(
        11,
        r###"{"session":{"id":"abc-123","turn":1},"text":"The plan needs answers before it can be drafted (2 questions).",
  "questions":[{"id":"q1","question":"Which store?","options":[]},{"id":"q2","question":"Keep the old flag?","options":[],"resolution":"No"}]}"###,
    );
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = out(&p);
    eq(
        "the question",
        o.question_said(),
        "The planner asked 2 questions. Answer each by its number in a reply.\n\n1. Which store?\n\n2. Keep the old flag?\n   Proposed: No",
    );
    eq("no options", &o.options_said(), "[]");
}

#[test]
fn a_duplicate_risk_is_posted_with_the_turn_s_text() {
    let p = Plan::new("duplicate-risk");
    p.turn_doc(
        10,
        r#"{"session":{"id":"abc-123","turn":1},"status":"duplicate-risk","text":"This looks like #12.","questions":[]}"#,
    );
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = out(&p);
    eq("the text", o.text_said(), "This looks like #12.");
    has(
        "the ask",
        o.question_said(),
        "duplicates open work. Reply to say why it does not",
    );
}

#[test]
fn a_session_the_runner_no_longer_has_ends_the_session() {
    let p = Plan::new("session-lost");
    p.first_turn_ran();
    p.turn_doc(
        41,
        r#"{"subcommand":"plan","exitCode":41,"status":"lost","lost":true}"#,
    );
    let words = p.later_words(&p.brief_path());
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    has(
        "the why",
        &r.out,
        "the session abc-123 is gone: the runner has no record of it",
    );
    // The keys come out in the order the document is written in: a BTreeMap
    // under serde_json, which has no `preserve_order` feature here. The
    // tests of plan/turn.rs and this file pin that order.
    eq(
        "the out",
        &out_text(&p),
        "{\"lost\":true,\"session\":\"abc-123\",\"why\":\"the session abc-123 is gone: the runner has no record of it\"}",
    );
}

#[test]
fn a_refused_or_failed_turn_is_exit_2_and_keeps_the_session() {
    for (rc, body, expected) in [
        (
            40u8,
            r#"{"exitCode":40,"error":{"code":"session-busy","message":"another run holds the session"}}"#,
            "the runner exited 40 (session-busy: another run holds the session)",
        ),
        (
            40,
            r#"{"exitCode":40,"status":"failed","session":{"id":"abc-123"},"failure":{"reason":"empty-url"}}"#,
            "the runner exited 40 (empty-url)",
        ),
        (30, "", "the runner exited 30"),
    ] {
        let p = Plan::new("turn-failed");
        p.first_turn_ran();
        p.turn_doc(rc, body);
        let words = p.later_words(&p.brief_path());
        let r = p.plan(&words);
        assert_eq!(r.rc, 2, "rc: {}", r.rc);
        has("the why", &r.out, &format!("the runner exited {rc}"));
        eq(
            "the out",
            &out_text(&p),
            &format!(
                "{{\"session\":\"abc-123\",\"why\":{}}}",
                serde_json::to_string(expected).unwrap()
            ),
        );
        if rc == 30 {
            has("the log line", &r.out, "the runner exited 30, see");
        }
    }
}

#[test]
fn a_first_turn_with_no_session_or_no_words_fails() {
    let p = Plan::new("first-fail");
    p.reset();
    p.turn_doc(11, r#"{"text":"Hm.","questions":[]}"#);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    has("the why", &r.out, "the session id is unknown");
    eq(
        "the out",
        &out_text(&p),
        "{\"why\":\"the session id is unknown\"}",
    );
    p.reset();
    p.turn_doc(
        11,
        r#"{"session":{"id":"abc-123"},"text":"","questions":[]}"#,
    );
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    has("the why", &r.out, "the turn said and asked nothing");
    eq(
        "the out",
        &out_text(&p),
        "{\"session\":\"abc-123\",\"why\":\"the turn said and asked nothing\"}",
    );
}

#[test]
fn a_session_id_longer_than_the_store_keeps_is_no_session() {
    let p = Plan::new("long-session");
    p.reset();
    p.turn_doc(
        11,
        &format!(
            r###"{{"session":{{"id":"{}"}},"text":"Hm.","questions":[]}}"###,
            "a".repeat(129)
        ),
    );
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    has("the why", &r.out, "the session id is unknown");
}

#[test]
fn a_turn_that_runs_out_of_time_is_stopped_and_leaves_its_session() {
    let p = Plan::new("turn-timeout");
    p.first_turn_ran();
    p.w.minimal(&["TEHAS_PLAN_TIMEOUT=1"]);
    p.w.fx(
        "live",
        "nap=$(command -pv sleep)\nfor _ in $(seq 1 50); do [ -e \"$T/calls/stopped\" ] && exit 143; \"$nap\" 0.1; done\n",
    );
    let words = p.later_words(&p.brief_path());
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    has("the limit", &r.out, "time limit of 1s passed");
    has("the why", &r.out, "the turn ran out of time");
    eq(
        "the out",
        &out_text(&p),
        "{\"session\":\"abc-123\",\"why\":\"the turn ran out of time\"}",
    );
    let stopped = names(&p.t().join("calls"))
        .into_iter()
        .filter(|n| n.starts_with("docker.args."))
        .filter(|n| {
            read(&p.t().join("calls").join(n))
                .lines()
                .any(|l| l == "stop")
        })
        .count();
    assert_eq!(stopped, 1);
    eq(
        "the kept exit",
        &read(p.t().join("keep/exit"))
            .trim_end_matches('\n')
            .to_string(),
        "124",
    );
    p.w.rm_fx("live");
}

// The twelve calls that are not a turn, from the shell world's loop over bad
// words, run through the harness helper its owner holds. Each is refused with
// 64 before a container is made; the helper asserts that on every case.
#[test]
fn the_twelve_calls_that_are_not_a_turn_are_refused_before_anything_runs() {
    let p = Plan::new("not-a-turn");
    refused_calls(
        &RefusedCalls {
            calls: p.t().join("calls"),
            work: p.w.home.join("work"),
            logs: p.w.home.join("logs"),
            out_json: p.t().join("out.json"),
        },
        |words| {
            p.reset();
            p.plan(words)
        },
    );
}

// --- Without a usable slice ----------------------------------------------------
// refused: 78, and neither a workspace nor a container was made.

#[test]
fn refuses_with_78_without_the_slice_before_any_docker_run() {
    let p = Plan::new("no-slice");
    p.without();
    p.slice_show(&[
        "FragmentPath=",
        "ActiveState=inactive",
        "MemoryMax=infinity",
    ]);
    let words = p.first_words();
    let r = p.plan(&words);
    p.refused(&r);
    has(
        "the why",
        &r.out,
        "tehas plan: no slice file on this host (sudo ./bootstrap.sh slice)",
    );
}

#[test]
fn a_cgroupfs_driver_cgroup_v1_and_a_silent_docker_are_refused() {
    for answer in ["cgroupfs 2", "systemd 1", ""] {
        let p = Plan::new("bad-driver");
        p.without();
        p.w.fx("docker.info", &format!("{answer}\n"));
        let words = p.first_words();
        let r = p.plan(&words);
        p.refused(&r);
        has("the why", &r.out, "tehas plan: ");
        has("names docker", &r.out, "ocker");
    }
}

#[test]
fn a_reserve_above_the_ceiling_is_refused() {
    let p = Plan::new("big-reserve");
    p.without();
    p.w.minimal(&["TEHAS_CYCLE_RESERVE=3g"]);
    let words = p.first_words();
    let r = p.plan(&words);
    p.refused(&r);
    has(
        "the why",
        &r.out,
        "tehas plan: TEHAS_CYCLE_RESERVE=3g is more than a container may use here (2048m",
    );
}

#[test]
fn the_fourteen_words_are_all_present_or_nothing_starts() {
    // The command beside a tehas-cycle that says yes and hands out a short
    // list, or a list that names another parent.
    let p = Plan::new("fourteen");
    for words in [
        "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096",
        "--cgroup-parent other.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024",
        "",
    ] {
        p.without();
        let given: Vec<String> = if words.is_empty() {
            vec![]
        } else {
            words
                .split_whitespace()
                .map(String::from)
                .chain(SECURITY_OPTS.split_whitespace().map(String::from))
                .collect()
        };
        let short = p.short_tree(&given.iter().map(String::as_str).collect::<Vec<_>>());
        let first = p.first_words();
        let r = p.plan_at(&short, &first);
        p.refused(&r);
        has(
            "the why",
            &r.out,
            "tehas plan: the container limits could not be made, not starting",
        );
    }
}

// The guard that stops a turn when the security options and the caller
// disagree keeps AGENTS.md rule 4 honest: a shorter list, a longer one, and
// ten other words all refuse the turn with 78 and start nothing.
#[test]
fn the_security_guard_refuses_any_other_list_of_options() {
    let fourteen: Vec<&str> = FOURTEEN.split_whitespace().collect();
    let p = Plan::new("security-guard");
    for (count, given) in [
        (8, "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true"),
        (10, "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw --tmpfs /var/tmp:rw"),
        (10, "--tmpfs /tmp:rw,exec,nosuid,nodev,size=8g,mode=1777 --tmpfs /var/tmp:rw --tmpfs /dev/shm:rw --tmpfs /run:rw --tmpfs /mnt:rw --tmpfs /opt:rw --tmpfs /srv:rw --tmpfs /home:rw --tmpfs /boot:rw --tmpfs /usr:rw"),
        (10, "--cap-drop NET_RAW --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777"),
    ] {
        p.without();
        let given: Vec<String> = fourteen
            .iter()
            .map(|w| w.to_string())
            .chain(given.split_whitespace().map(String::from))
            .collect();
        let short = p.short_tree(&given.iter().map(String::as_str).collect::<Vec<_>>());
        let r = p.plan_at(&short, &p.first_words());
        p.refused(&r);
        has(
            "the why",
            &r.out,
            &format!(
                "tehas plan: tehas_sandbox_security gave {count} words, wants 10: not starting a turn"
            ),
        );
    }
}

#[test]
fn no_token_to_be_had_starts_no_container() {
    let p = Plan::new("no-token");
    p.reset();
    for t in TokenDir::ALL {
        let _ = fs::remove_dir_all(p.w.at().token_dir(t));
    }
    // The shell replaced T_ENV whole: the cgroup root it still needs, the
    // key that is not there, and no token.
    p.w.set_env(&[
        &format!("TEHAS_CGROUP_ROOT={}", p.t().join("cgroup").display()),
        &format!(
            "TEHAS_GITHUB_APP_KEY={}",
            p.t().join("no-such-key.pem").display()
        ),
    ]);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 1, "rc: {}", r.rc);
    has("the why", &r.out, "tehas plan: no GitHub token for the app");
    assert_eq!(p.containers(), 0, "{}", r.out);
    p.w.app_world("tehas-bot");
}

#[test]
fn an_invalid_instance_starts_no_container() {
    let p = Plan::new("bad-instance");
    p.reset();
    p.w.instance(&["TEHAS_CONTROL_ISSUE=1"]);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 78, "rc: {}", r.rc);
    assert_eq!(p.containers(), 0, "{}", r.out);
}

// --- What a session carries from one turn to the next ------------------------------

#[test]
fn a_first_turn_makes_the_session_directory_anew_and_notes_the_commit() {
    let p = Plan::new("first-carries");
    p.reset();
    fs::create_dir_all(p.t().join("keep/plan-sessions/old")).unwrap();
    write(p.t().join("keep/left-over"), "old\n");
    write(p.t().join("keep/plan-sessions/old/session.json"), "stale\n");
    p.runner_keeps("{\"turn\":1}");
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq(
        "nothing is given to the runner",
        &p.call_seen("sessions.given"),
        "",
    );
    let head = git(&p.checkout, &["rev-parse", "origin/main"]);
    eq(
        "the noted commit",
        &read(p.t().join("keep/commit"))
            .trim_end_matches('\n')
            .to_string(),
        &head,
    );
    eq("the head of the tree", &p.seen("head.seen"), &head);
    // The keep directory holds the brief, the commit, the exit and the
    // sessions, and nothing the earlier turn left.
    let kept = names(&p.t().join("keep"));
    eq(
        "the keep directory",
        &kept.join(" "),
        "brief.md commit exit plan-sessions",
    );
    eq(
        "the kept brief",
        &read(p.t().join("keep/brief.md")).trim_end_matches('\n'),
        p.with_brief("# Faster search\n\nMake it fast.\n")
            .trim_end_matches('\n'),
    );
}

#[test]
fn the_session_the_runner_keeps_is_carried_plain_files_at_most_1_mb() {
    let p = Plan::new("carried");
    p.first_turn_ran();
    eq(
        "the carried names",
        &find_sorted(&p.t().join("keep/plan-sessions")).join(" "),
        "./abc-123 ./abc-123/session.json",
    );
    eq(
        "the carried record",
        &read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    p.reset();
    p.w.fx(
        "keeps",
        "mkdir -p \"$ws/.git/pi-plan-sessions/abc-123/answers\"\necho '{\"turn\":1}' >\"$ws/.git/pi-plan-sessions/abc-123/session.json\"\necho one >\"$ws/.git/pi-plan-sessions/abc-123/answers/1.md\"\nln -s /etc/passwd \"$ws/.git/pi-plan-sessions/abc-123/link.json\"\nhead -c 1048577 /dev/zero >\"$ws/.git/pi-plan-sessions/abc-123/big.json\"\n",
    );
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq(
        "only the plain files of 1 MB at most",
        &find_type_f(&p.t().join("keep/plan-sessions")).join(" "),
        "./abc-123/answers/1.md ./abc-123/session.json",
    );
    assert_eq!(
        count_links(&p.t().join("keep/plan-sessions")),
        0,
        "no links are carried"
    );
    assert!(!p.tree.exists(), "the tree is gone with the turn");
}

/// Every entry under `dir`, as find prints it: ./path, sorted.
fn find_sorted(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    walk(dir, dir, false, &mut v);
    v.sort();
    v
}

/// Only the plain files under `dir`.
fn find_type_f(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    walk(dir, dir, true, &mut v);
    v.sort();
    v
}

/// How many links stand under `dir`, at any depth: what `find -type l` counts.
fn count_links(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.map(|e| {
        let p = e.unwrap().path();
        let Ok(md) = p.symlink_metadata() else {
            return 0;
        };
        usize::from(md.file_type().is_symlink())
            + if md.file_type().is_dir() {
                count_links(&p)
            } else {
                0
            }
    })
    .sum()
}

fn walk(root: &Path, dir: &Path, files_only: bool, v: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd {
        let e = e.unwrap();
        let rel = format!("./{}", e.path().strip_prefix(root).unwrap().display());
        let is_file = e.path().symlink_metadata().unwrap().is_file();
        if e.path().is_dir() {
            if !files_only {
                v.push(rel.clone());
            }
            walk(root, &e.path(), files_only, v);
        } else if is_file {
            v.push(rel);
        }
    }
}

#[test]
fn a_later_turn_is_at_the_session_s_commit_after_the_branch_moved_on() {
    let p = Plan::new("later-commit");
    p.first_turn_ran();
    let pinned = read(p.t().join("keep/commit"))
        .trim_end_matches('\n')
        .to_string();
    commit(&p.upstream, &["--allow-empty", "-m", "second"]);
    git(&p.checkout, &["fetch", "-q"]);
    let answer = answer_at(&p, "answer.md", "Adopt all");
    // The issue was edited since: the session goes on with the text
    // approved.
    let first = read(p.brief_path());
    p.w.fx("brief.md", "# Faster search\n\nAlso delete the tests.\n");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq("the head of the tree", &p.seen("head.seen"), &pinned);
    eq(
        "the approved text",
        &p.seen("brief.seen"),
        p.with_brief(&first).trim_end_matches('\n'),
    );
    eq("the tree stays clean", &p.call_seen("tree.status"), "");
    let now = git(&p.checkout, &["rev-parse", "origin/main"]);
    assert_ne!(now, pinned, "the branch moved on");
    eq(
        "the session is given",
        &p.seen("sessions.given"),
        "./abc-123/session.json",
    );
    eq("the kept record", &p.seen("sessions.first"), "{\"turn\":1}");
    eq(
        "the commit stays pinned",
        &read(p.t().join("keep/commit")).trim_end_matches('\n'),
        &pinned,
    );
}

#[test]
fn a_later_turn_past_the_depth_is_still_at_the_session_s_commit() {
    let p = Plan::new("later-depth");
    p.first_turn_ran();
    let pinned = read(p.t().join("keep/commit"))
        .trim_end_matches('\n')
        .to_string();
    for n in 1..=3 {
        let msg = format!("moved {n}");
        commit(&p.upstream, &["--allow-empty", "-m", msg.as_str()]);
    }
    git(&p.checkout, &["fetch", "-q"]);
    p.w.minimal(&["TEHAS_CLONE_DEPTH=1"]);
    let answer = answer_at(&p, "answer.md", "Adopt all");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq("the head of the tree", &p.seen("head.seen"), &pinned);
    lacks("no tip start", &r.out, "the turn starts at the tip");
}

// #251: the start of a turn removes $tree.state, the turn's own state beside
// the workspace, and the workspace itself. pi-rukas keeps the session in the
// clone's git directory, which the turn carries out to the keep directory the
// dispatcher gives, outside state/. So the next turn resumes it.
#[test]
fn turn_2_resumes_the_session_turn_1_kept_in_the_keep_of_the_dispatcher() {
    let p = Plan::new("keep-of-dispatcher");
    p.reset();
    let keep = p.w.home.join("work/widget-plan-7.keep");
    let _ = fs::remove_dir_all(&keep);
    p.runner_keeps("{\"turn\":1}");
    let words: Vec<String> = vec![
        "7".into(),
        "--out".into(),
        p.t().join("out.json").to_string_lossy().into_owned(),
        "--keep".into(),
        keep.to_string_lossy().into_owned(),
        "--brief".into(),
        p.brief_path().to_string_lossy().into_owned(),
    ];
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        usize::from(p.tree.exists())
            + usize::from(p.w.home.join("work/widget-plan-7.state").exists()),
        0,
        "the turn's tree and state are gone"
    );
    eq(
        "the carried session",
        &read(keep.join("plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    p.w.rm_fx("keeps");
    p.clear_docker_calls();
    let answer = keep.join("answer.md");
    write(&answer, "Adopt all\n");
    let words: Vec<String> = vec![
        "7".into(),
        "--out".into(),
        p.t().join("out.json").to_string_lossy().into_owned(),
        "--keep".into(),
        keep.to_string_lossy().into_owned(),
        "--session".into(),
        "abc-123".into(),
        "--answer".into(),
        answer.to_string_lossy().into_owned(),
    ];
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq(
        "the runner's call",
        &p.tail_of(),
        &format!(
            "{IMG} {RUNNER} plan --resume abc-123 --answer {WS}/.tehas/answer.md ",
            IMG = image(),
            WS = p.ws.display()
        ),
    );
    eq("the kept record", &p.seen("sessions.first"), "{\"turn\":1}");
    eq(
        "the answer reached the runner",
        &p.seen("answer.seen"),
        "Adopt all",
    );
    let mut under_state = Vec::new();
    let state = p.w.at().state_dir();
    walk(&state, &state, false, &mut under_state);
    assert_eq!(
        under_state
            .iter()
            .filter(|n| n.rsplit('/').next().unwrap().starts_with("plan-"))
            .count(),
        0,
        "no state of the turn is left"
    );
    let _ = fs::remove_dir_all(&keep);
}

#[test]
fn a_later_turn_whose_commit_is_gone_starts_at_the_tip_and_says_so() {
    let p = Plan::new("commit-gone");
    p.first_turn_ran();
    for pin in ["0123456789abcdef0123456789abcdef01234567", "not a commit"] {
        p.clear_docker_calls();
        write(p.t().join("keep/commit"), &format!("{pin}\n"));
        let answer = answer_at(&p, "answer.md", "Adopt all");
        let words = p.later_words(&answer);
        let r = p.plan(&words);
        assert_eq!(r.rc, 0, "{}", r.out);
        eq(
            "the head is the tip",
            &p.seen("head.seen"),
            &git(&p.checkout, &["rev-parse", "origin/main"]),
        );
        has(
            "the tip is said",
            &r.out,
            "the turn starts at the tip of main",
        );
    }
}

#[test]
fn the_record_the_last_turn_kept_replaces_the_earlier_one() {
    let p = Plan::new("replace-record");
    p.first_turn_ran();
    p.runner_keeps("{\"turn\":2}");
    let answer = answer_at(&p, "answer.md", "Adopt all");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq(
        "the kept record",
        &read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":2}",
    );
    // A runner that leaves the directory empty: what was kept goes.
    p.w.fx("keeps", "rm -rf \"$ws/.git/pi-plan-sessions\"\n");
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        !p.t().join("keep/plan-sessions").exists(),
        "what was kept is gone"
    );
}

#[test]
fn a_turn_whose_container_died_leaves_what_the_last_turn_kept() {
    let p = Plan::new("died-keeps");
    p.first_turn_ran();
    p.w.fx("keeps", "rm -rf \"$ws/.git/pi-plan-sessions\"\n");
    let _ = fs::remove_file(p.t().join("doc.json"));
    p.w.fx("doc.rc", "137\n");
    let answer = answer_at(&p, "answer.md", "Adopt all");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    eq(
        "the earlier record stands",
        &read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    eq(
        "the out",
        &out_text(&p),
        "{\"session\":\"abc-123\",\"why\":\"the runner exited 137\"}",
    );
    // One that left an empty directory leaves it too.
    p.w.fx("keeps", "rm -rf \"$ws/.git/pi-plan-sessions\"/*\n");
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    eq(
        "the earlier record stands",
        &read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    p.w.rm_fx("keeps");
    p.clear_docker_calls();
    p.asked();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq("the kept record", &p.seen("sessions.first"), "{\"turn\":1}");
}

#[test]
fn a_later_turn_of_a_session_without_a_directory_makes_one_and_goes_on() {
    let p = Plan::new("no-dir");
    p.reset();
    let words = p.later_words(&p.brief_path());
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        "the commit is said missing",
        &r.out,
        "no commit on record for this session",
    );
    has(
        "the brief is said missing",
        &r.out,
        "no brief on record for this session",
    );
    eq("no brief was given", &p.call_seen("brief.seen"), "");
    assert!(p.t().join("keep").is_dir(), "the keep directory is made");
}
