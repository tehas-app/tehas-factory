//! `tehas plan`, one turn of a planning session: later turns and what the
//! runner answers, the slice that must be there before a container starts,
//! and what a session carries from one turn to the next. Ported from
//! test/plan_turns_test.sh (T15). A stub docker answers as pi-rukas's
//! headless runner does, so no model runs: the turn's document comes from
//! `fx/doc.json`, its exit status from `fx/doc.rc`, `fx/keeps` leaves what
//! the runner keeps of the session in the clone's git directory, and
//! `fx/live` makes the runner hold. The twelve calls that are not a turn are
//! refused by the harness helper its owner holds (console/tests/common, the
//! #2818 lane). A case that reaches the code host stands on the ports' fake
//! over the operator's socket; the words a case pins of the runner sit in the
//! private consts beside this file's world.

mod common;
mod forge;
#[path = "plan/mod.rs"]
mod plan_world;

use common::*;
use plan_world::{image, names, quote};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Once;
use tehas_core::home::TokenDir;
use tehas_ports::fake::{FakeSite, Faulty};

#[path = "../cycle/tests/docker_args/mod.rs"]
mod docker_args;

use docker_args::*;

#[path = "../cycle/tests/secret_settings/mod.rs"]
mod secret_settings;

/// The runner the container runs.
const RUNNER: &str = plan_world::RUNNER;

/// The slice limits a host hands out, all fourteen words present.
const FOURTEEN: &str =
    "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024";

/// The document of a turn that asked one question, as pi-rukas numbers them.
const ASKED: &str = plan_world::ASKED;

/// The document of a turn that drafted a plan.
const SHOWN: &str = r###"{"subcommand":"plan","mode":"turn","exitCode":12,"status":"shown","session":{"id":"abc-123","turn":2},
    "text":"Drafted plan: Faster search. It has 1 open point: answer them, ask for changes, or confirm to file it as it is.",
    "title":"Faster search","spec":"## Context\n\nSearch is slow.\n\n## Acceptance criteria\n\n- p95 under 100 ms","reviewedDigest":"d1",
    "questions":[{"id":"q1","question":"Index on the title too?","options":[],"resolution":"Yes, both"}]}"###;

/// git in `dir`, its output without the last newline.
/// How many lines `find` over these paths would print: an existing start
/// path counts once, as does every entry under it at any depth, with
/// symlinks not followed.
fn found(paths: &[PathBuf]) -> usize {
    fn walk(p: &Path) -> usize {
        let Ok(md) = fs::symlink_metadata(p) else {
            return 0;
        };
        if !md.is_dir() {
            return 1;
        }
        1 + fs::read_dir(p)
            .map(|rd| rd.map(|e| walk(&e.unwrap().path())).sum::<usize>())
            .unwrap_or(0)
    }
    paths.iter().map(|p| walk(p)).sum()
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

impl Plan {
    fn new(name: &str) -> Plan {
        Plan::on(World::new(&format!("plan-{name}")))
    }

    /// As `new`, the host in a short folder: forge.sock in the turn's
    /// state fits the bound a socket binds at.
    fn short() -> Plan {
        Plan::on(World::short())
    }

    fn on(w: World) -> Plan {
        static CYCLE: Once = Once::new();
        let t = w.t().to_path_buf();
        // The product, the stubs and the container: one host world shared
        // with the command suite (console/tests/plan/mod.rs).
        let (upstream, checkout) = plan_world::host_git(&w);
        plan_world::host_stubs(&w);
        w.stub(DOCKER_BIN, &plan_world::docker_script());
        // The command as a host has it: beside the console, which shapes what
        // a turn says (console/src/plan.rs), with tehas-cycle beside it for
        // the container limits.
        symlink(root().join("bin/tehas"), t.join("tree/bin/tehas")).unwrap();
        tehas_core::testing::link_exe(
            built("tehas-cycle", &CYCLE),
            t.join("tree/libexec/tehas-cycle"),
        )
        .unwrap();
        // The command looks at the container once a second. Here it looks
        // every 0.05s: a sleep that returned at once would spin until the
        // stubbed run ends.
        w.stub("sleep", r#"exec "$(command -pv sleep)" 0.05"#);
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
        plan_world::runner_doc(&self.w, rc, doc);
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
        plan_world::runner_keeps(&self.w, record);
    }

    /// The plan turns' capability answer.
    fn caps_plan(&self) {
        plan_world::caps_plan(&self.w);
    }

    fn slice_show(&self, lines: &[&str]) {
        plan_world::slice_show(&self.w, lines);
    }

    /// A host with the root step done: an 8 GiB slice (a 2048m container
    /// ceiling), Docker on systemd and cgroup v2.
    fn slice_good(&self) {
        plan_world::slice_good(&self.w);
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
        self.w.rm_fx("fx/live");
        self.w.rm_fx("fx/keeps");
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
        plan_world::brief_and_issue(text)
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
        self.w.rm_fx("fx/keeps");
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
        plan_world::containers(&self.w)
    }

    /// The values that follow a flag of the runner's call.
    fn after(&self, flag: &str) -> Vec<String> {
        plan_world::after(&self.w, flag)
    }

    /// How many times this exact word stands in the runner's call.
    fn exactly(&self, word: &str) -> usize {
        plan_world::exactly(&self.w, word)
    }

    /// The words from the image to the end, as the shell's tail_of printed
    /// them: one line, separated by single spaces, with the last space kept.
    fn tail_of(&self) -> String {
        plan_world::tail_of(&self.w)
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
        tehas_core::testing::link_exe(self.w.console(), short.join("libexec/console")).unwrap();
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
        // As the shell's `find ... | wc -l`: an empty work or logs dir is a
        // line of its own, so it fails the refusal too.
        let made = found(&[
            self.w.home.join("work"),
            self.w.home.join("logs"),
            self.t().join("out.json"),
        ]);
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
        read(p.t().join("keep/exit")).trim_end_matches('\n'),
        "12",
    );
    eq(
        "the kept draft",
        read(p.t().join("keep/draft.json")).trim_end_matches('\n'),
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
    // The shown plan says nothing of later parts, so the question carries
    // the answer that files it and closes this issue. It stands after the
    // end of the session, which keeps `3`.
    has(
        "the question",
        o.question_said(),
        "this issue's text, `2` (File as a new issue) to file it as its own issue, `4` (File as a new issue and close this one) to file it and close this issue, or reply in your own words to change it.",
    );
    eq(
        "the options",
        &o.option_labels(),
        r#"["Update this issue","File as a new issue","File as a new issue and close this one"]"#,
    );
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
        // The later half of the old case answered the ticked Update through
        // the still-unserved gh read of the issue, so it left with the gh
        // stub: the read runs no port and the fake can answer nothing there.
        // It comes back with the unit that settles the update read.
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
    // The site files the plan: the drained command asks the blueprints
    // port, and the link of the filed issue is the site's. Issue 7 stands
    // on the site as the drained host's issue does.
    p.w.site_issue("Words.", "alice", tehas_ports::Relation::Collaborator);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    p.clear_docker_calls();
    let answer = answer_at(&p, "answer.md", "alice chose: File as a new issue");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
    // The number the site gave the blueprint is the one after its issue 7.
    let link = "https://fake.test/acme/widget/b/8";
    // The whole document, as the shell pinned it with jq -c.
    let got: serde_json::Value = serde_json::from_str(&out_text(&p)).unwrap();
    let want: serde_json::Value = serde_json::from_str(&format!(
        r#"{{"session":"abc-123","text":"Filed {link}: Faster search.","question":null,"filed":["{link}"]}}"#
    ))
    .unwrap();
    assert_eq!(got, want, "{}", out_text(&p));
    // The one write the site took for it.
    let opened =
        p.w.site_world()
            .wrote()
            .into_iter()
            .filter(|x| matches!(x.what, tehas_ports::Write::OpenBlueprint(_)))
            .count();
    assert_eq!(opened, 1);
    assert!(!p.t().join("keep/filing").exists());
    eq(
        "the kept exit",
        read(p.t().join("keep/exit")).trim_end_matches('\n'),
        "12",
    );
}

/// The tick that files and closes: the plan is filed the same way, and the
/// document says the original is to be closed, so a later poll closing it
/// reads that from the kept outcome and not from the answer.
#[test]
fn a_tick_on_file_and_close_files_on_the_host_and_says_the_close() {
    let p = Plan::new("file-close");
    p.shown();
    p.runner_keeps("{\"turn\":2}");
    p.w.site_issue("Words.", "alice", tehas_ports::Relation::Collaborator);
    let r = p.plan(&p.first_words());
    assert_eq!(r.rc, 0, "{}", r.out);
    p.clear_docker_calls();
    let answer = answer_at(
        &p,
        "answer.md",
        "alice chose: File as a new issue and close this one",
    );
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
    let link = "https://fake.test/acme/widget/b/8";
    let got: serde_json::Value = serde_json::from_str(&out_text(&p)).unwrap();
    let want: serde_json::Value = serde_json::from_str(&format!(
        r#"{{"session":"abc-123","text":"Filed {link}: Faster search.","question":null,"filed":["{link}"],"close":true}}"#
    ))
    .unwrap();
    assert_eq!(got, want, "{}", out_text(&p));
    let opened =
        p.w.site_world()
            .wrote()
            .into_iter()
            .filter(|x| matches!(x.what, tehas_ports::Write::OpenBlueprint(_)))
            .count();
    assert_eq!(opened, 1);
    assert!(!p.t().join("keep/filing").exists());
    eq(
        "the kept exit",
        read(p.t().join("keep/exit")).trim_end_matches('\n'),
        "12",
    );
}

/// The answer that files and closes, lost on the way: the site took the
/// plan, but its answer never came back, and the keep holds the draft and
/// the record of the session with its wish to close. The next turn of the
/// session, whatever its answer, settles the record before anything else:
/// it finds the plan by its title, ends filed with the close, and calls no
/// docker and no runner. One issue stands under the title.
#[test]
fn the_next_turn_after_a_lost_filing_answer_ends_filed_and_closing() {
    use tehas_ports::fake::{BlueprintsOp, Fault, Op};
    use tehas_ports::{Actor, Caller, Scope, Site, Within};
    for (n, next) in [
        "alice chose: Update this issue",
        "alice: Make it faster still.",
    ]
    .iter()
    .enumerate()
    {
        let p = Plan::new(&format!("lost-close-{n}"));
        // The runner's spec names its session, the line the look finds the
        // filed plan by.
        p.turn_doc(
            12,
            &SHOWN.replace(
                "- p95 under 100 ms",
                "- p95 under 100 ms\\n\\n<!-- pi-rukas:provenance v1 plan-session=abc-123 -->",
            ),
        );
        p.runner_keeps("{\"turn\":2}");
        p.w.site_issue("Words.", "alice", tehas_ports::Relation::Collaborator);
        let r = p.plan(&p.first_words());
        assert_eq!(r.rc, 0, "{}", r.out);
        // The first open of the plan lands on the site, and its answer is
        // lost.
        p.w.site_faults(|f| {
            f.on(
                Op::Blueprints(BlueprintsOp::Open),
                Fault::TimeoutMaybe { applied: true },
            )
            .times(1)
        });
        let answer = answer_at(
            &p,
            "answer.md",
            "alice chose: File as a new issue and close this one",
        );
        let r = p.plan(&p.later_words(&answer));
        assert_ne!(r.rc, 0, "{}", r.out);
        assert!(p.t().join("keep/draft.json").exists());
        eq(
            "the kept filing",
            &read(p.t().join("keep/filing")),
            "abc-123\nclose\n",
        );
        // The next turn, over the site as it now stands.
        p.w.site_faults(|f| f);
        p.clear_docker_calls();
        let _ = fs::remove_file(p.t().join("out.json"));
        let answer = answer_at(&p, "answer.md", next);
        let r = p.plan(&p.later_words(&answer));
        assert_eq!(r.rc, 0, "{next}: {}", r.out);
        let link = "https://fake.test/acme/widget/b/8";
        let got: serde_json::Value = serde_json::from_str(&out_text(&p)).unwrap();
        let want: serde_json::Value = serde_json::from_str(&format!(
            r#"{{"session":"abc-123","text":"Filed {link}: Faster search.","question":null,"filed":["{link}"],"close":true}}"#
        ))
        .unwrap();
        assert_eq!(got, want, "{next}: {}", out_text(&p));
        // Docker is asked of its cgroups, as every turn asks before it
        // reads its answer, and of nothing else: no container, no runner.
        let docker = p.w.calls(DOCKER_BIN);
        assert!(
            docker.lines().all(|l| l.starts_with("info ")),
            "{next}: {docker}"
        );
        let started: Vec<String> = names(&p.t().join("calls"))
            .into_iter()
            .filter(|c| c.starts_with("docker."))
            .collect();
        assert!(started.is_empty(), "{next}: {started:?}");
        assert!(plan_world::turn_args(&p.w).is_empty(), "{next}");
        assert!(!p.t().join("keep/filing").exists(), "{next}");
        let site = tehas_ports::fake::FakeSite::new(&p.w.site_world());
        let mut b = site
            .blueprints(&Actor::Ours(Scope::Full), Caller::new("law"))
            .expect("the world answers the blueprints reads");
        let first = std::num::NonZeroU32::new(20).unwrap();
        let hits = b
            .search("Faster search", Within::Titles, None, first)
            .expect("the search answers");
        assert_eq!(hits.items.len(), 1, "{next}: one issue under the title");
    }
}

/// A planning turn runs from its own copy of the install: the filing
/// carries the token the home keeps, and nothing is said of a missing one.
#[test]
fn a_filing_from_a_turns_copy_carries_the_token_its_home_keeps() {
    static CYCLE: Once = Once::new();
    let p = Plan::new("file-copied");
    p.shown();
    p.runner_keeps("{\"turn\":2}");
    p.w.site_issue("Words.", "alice", tehas_ports::Relation::Collaborator);
    let r = p.plan(&p.first_words());
    assert_eq!(r.rc, 0, "{}", r.out);
    let answer = answer_at(&p, "answer.md", "alice chose: File as a new issue");
    let copy = p.w.copied_install("plan", &built("tehas-cycle", &CYCLE));
    let words: Vec<String> = p.later_words(&answer).iter().map(|w| quote(w)).collect();
    let r = p.w.unnamed(&format!(
        "{}/bin/tehas plan {}",
        copy.display(),
        words.join(" ")
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks("the token", &r.out, "carries no token");
    let wrote = p.w.site_world().wrote();
    let opened =
        |w: &tehas_ports::fake::Wrote| matches!(w.what, tehas_ports::Write::OpenBlueprint(_));
    assert_eq!(wrote.iter().filter(|w| opened(w)).count(), 1, "{}", r.out);
}

#[test]
fn file_this_plan_files_after_the_line_of_what_the_session_filed() {
    let p = Plan::new("file-again");
    // The shell runs this on the keep of the filing case before it.
    p.shown();
    p.runner_keeps("{\"turn\":2}");
    // The filing goes to the site, as the drained command takes it.
    p.w.site_issue("Words.", "alice", tehas_ports::Relation::Collaborator);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let answer = answer_at(
        &p,
        "answer.md",
        "Already filed in this session: https://fake.test/acme/widget/t/40\n\nalice chose: File this plan",
    );
    write(p.t().join("keep/exit"), "12\n");
    p.clear_docker_calls();
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(p.containers(), 0, "{}", r.out);
    let o = out(&p);
    eq(
        "the filed list",
        &serde_json::to_string(&o.filed).unwrap(),
        r#"["https://fake.test/acme/widget/b/8"]"#,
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

/// Harm: the poll puts the reason of a failed turn on the issue, and tehas's own part of it
/// could hold the value of a setting. The runner's part is the runner's.
#[test]
fn a_turn_that_fails_gives_no_secret_that_a_rule_takes() {
    let failed = |label: &str, line: &str| {
        let p = Plan::new(label);
        p.w.minimal(&[line]);
        p.turn_doc(30, "");
        let r = p.plan(&p.first_words());
        assert!([2, 78].contains(&r.rc), "{line}: {}", r.out);
        fs::read_to_string(p.t().join("out.json")).unwrap_or_default()
    };
    let name = "a_turn_that_fails_gives_no_secret_that_a_rule_takes";
    secret_settings::over_all(name, failed);
    assert!(failed("ssp-one", "").contains("the runner exited 30"));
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
        "fx/live",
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
            read(p.t().join("calls").join(n))
                .lines()
                .any(|l| l == "stop")
        })
        .count();
    assert_eq!(stopped, 1);
    eq(
        "the kept exit",
        read(p.t().join("keep/exit")).trim_end_matches('\n'),
        "124",
    );
    p.w.rm_fx("fx/live");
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
            "TEHAS_ADAPTER_APP_KEY={}",
            p.t().join("no-such-key.pem").display()
        ),
    ]);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 1, "rc: {}", r.rc);
    // The token command says its own refusal, and the plan road says
    // its own in its own words.
    has(
        "the command's line",
        &r.out,
        "the key of the adapter's app is not readable",
    );
    has(
        "the road's own words",
        &r.out,
        "tehas plan: no session token from the app, not starting",
    );
    assert_eq!(p.containers(), 0, "{}", r.out);
    p.w.app_world("tehas-bot");
}

#[test]
fn an_invalid_instance_starts_no_container() {
    let p = Plan::new("bad-instance");
    p.reset();
    p.w.instance(&[]);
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
        read(p.t().join("keep/commit")).trim_end_matches('\n'),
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
        read(p.t().join("keep/brief.md")).trim_end_matches('\n'),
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
        read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    p.reset();
    p.w.fx(
        "fx/keeps",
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
        // As find without -L: symlinks are read as themselves, never
        // followed, and a symlink entry counts among the found.
        let md = e.path().symlink_metadata().unwrap();
        if md.is_dir() {
            if !files_only {
                v.push(rel.clone());
            }
            walk(root, &e.path(), files_only, v);
        } else if md.is_file() || (!files_only && md.is_symlink()) {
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
        read(p.t().join("keep/commit")).trim_end_matches('\n'),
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
        read(keep.join("plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    p.w.rm_fx("fx/keeps");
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
            .filter(|n| !n.ends_with("plan-7.json.lock"))
            .count(),
        0,
        "no state of the turn is left but the file of its lock"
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
        read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":2}",
    );
    // A runner that leaves the directory empty: what was kept goes.
    p.w.fx("fx/keeps", "rm -rf \"$ws/.git/pi-plan-sessions\"\n");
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
    p.w.fx("fx/keeps", "rm -rf \"$ws/.git/pi-plan-sessions\"\n");
    let _ = fs::remove_file(p.t().join("fx/doc.json"));
    p.w.fx("fx/doc.rc", "137\n");
    let answer = answer_at(&p, "answer.md", "Adopt all");
    let words = p.later_words(&answer);
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    eq(
        "the earlier record stands",
        read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    eq(
        "the out",
        &out_text(&p),
        "{\"session\":\"abc-123\",\"why\":\"the runner exited 137\"}",
    );
    // One that left an empty directory leaves it too.
    p.w.fx("fx/keeps", "rm -rf \"$ws/.git/pi-plan-sessions\"/*\n");
    let r = p.plan(&words);
    assert_eq!(r.rc, 2, "rc: {}", r.rc);
    eq(
        "the earlier record stands",
        read(p.t().join("keep/plan-sessions/abc-123/session.json")).trim_end_matches('\n'),
        "{\"turn\":1}",
    );
    p.w.rm_fx("fx/keeps");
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

// --- forge.sock of a turn ---------------------------------------------------

impl Plan {
    /// The turn's forge.sock, in its state beside the workspace.
    fn forge_sock(&self) -> PathBuf {
        self.w
            .home
            .join("work/widget-plan-7.state/forge/forge.sock")
    }

    /// A first turn served by the fake [`forge::world`], its container standing
    /// until `fx/letgo` and recording whether forge.sock stood and the
    /// marks its environment carries; started in the background, in a job
    /// of its own, and the case back once forge.sock answers. What it
    /// printed is `calls/plan.out`, its status `calls/plan.rc`, its job
    /// `calls/plan.pid`. The secrets [`forge::rows_answered`] gives are
    /// returned.
    fn served_turn_behind(&self) -> (common::Stand, [String; 2]) {
        self.served_turn_of(forge::world())
    }

    /// The same, served by `world`.
    fn served_turn_of(&self, world: tehas_ports::fake::World) -> (common::Stand, [String; 2]) {
        self.served_turn_with(world, |f| f)
    }

    /// The same, with the faults `faults` arms on the site.
    fn served_turn_with(
        &self,
        world: tehas_ports::fake::World,
        faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
    ) -> (common::Stand, [String; 2]) {
        let stand = self.w.serve_with(world, faults);
        let secrets = forge::rows_answered(&self.w);
        self.w.fx(
            "fx/live",
            &format!(
                "{}\ntrap 'exit 130' INT\n\
                 [ ! -S '{}' ] || echo served >>\"$T/calls/forge.seen\"\n\
                 while [ ! -e \"$T/fx/letgo\" ]; do sleep 0.05; done\n",
                forge::MARKS_SEEN,
                self.forge_sock().display()
            ),
        );
        let words: Vec<String> = self.first_words().iter().map(|w| quote(w)).collect();
        let cmd = self.t().join("tree/bin/tehas");
        self.w.ends_job("plan");
        let r = self.w.sh(&format!(
            "set -m\n\
             {{ '{}' plan {}; echo $? >\"$T/calls/plan.rc.w\"; \
                mv \"$T/calls/plan.rc.w\" \"$T/calls/plan.rc\"; }} \
                </dev/null >\"$T/calls/plan.out\" 2>&1 &\n\
             echo $! >\"$T/calls/plan.pid\"",
            cmd.display(),
            words.join(" ")
        ));
        assert_eq!(r.rc, 0, "{}", r.out);
        assert!(
            forge::answers_within(&self.forge_sock(), 120),
            "no supervisor answers {}: {}",
            self.forge_sock().display(),
            read(self.t().join("calls/plan.out"))
        );
        (stand, secrets)
    }

    /// The turn started by `served_turn_behind` waited for: its status.
    fn turn_ended(&self) -> String {
        let rc = self.t().join("calls/plan.rc");
        assert!(
            forge::stands_within(&rc, 120),
            "the turn did not end: {}",
            read(self.t().join("calls/plan.out"))
        );
        read(rc).trim().to_string()
    }
}

fn mode_of(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
}

/// A planning turn is served forge.sock while its container runs: a frame
/// of the container is answered, the read went out on the cycles' socket
/// as the session, `Ours(Session)`, by the caller name `forge`, with no
/// mark set on the console, and the socket, 0600 in a 0700 folder, is
/// gone once the container ends. The session's token reaches no argument,
/// file or line of the run.
#[test]
fn a_planning_turn_is_answered_on_forge_sock_as_the_session() {
    let p = Plan::short();
    let (stand, secrets) = p.served_turn_behind();
    let sock = p.forge_sock();
    eq("socket", &format!("{:o}", mode_of(&sock)), "600");
    eq(
        "folder",
        &format!("{:o}", mode_of(sock.parent().unwrap())),
        "700",
    );
    let mut client = forge::Client::connect(&sock);
    assert_eq!(client.read_7().as_deref(), Ok(forge::TEXT));
    drop(client);
    write(p.t().join("fx/letgo"), "go\n");
    p.turn_ended();
    assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
    eq("seen", &read(p.t().join("calls/forge.seen")), "served\n");
    eq("marks", &read(p.t().join("calls/marks.seen")), "");
    forge::all_as_the_session(&forge::forge_calls(&stand.site));
    for (what, text) in [
        ("the recorded calls", forge::all_files(&p.t().join("calls"))),
        (
            "state",
            forge::all_files(&p.w.home.join("work/widget-plan-7.state")),
        ),
        ("output", read(p.t().join("calls/plan.out"))),
    ] {
        for secret in &secrets {
            assert!(!text.contains(secret), "the token in {what}");
        }
    }
}

/// A turn's `gh` is tehas-forge where its image has the switch, and the kit's
/// where it has not, which one line of the turn's says.
#[test]
fn a_turns_gh_is_tehas_forge_where_the_image_has_the_switch() {
    for (image, given, warns) in [("0", 1, 0), ("3", 0, 1)] {
        let p = Plan::short();
        p.w.fx("fx/image.gh", image);
        let (_stand, _) = p.served_turn_behind();
        write(p.t().join("fx/letgo"), "go\n");
        p.turn_ended();
        let turn = plan_world::turn_args(&p.w);
        let of_gh = turn.iter().filter(|w| w.contains("TEHAS_GH"));
        assert_eq!(of_gh.filter(|w| *w == "TEHAS_GH=forge").count(), given);
        let out = read(p.t().join("calls/plan.out"));
        let said = out.matches("tehas plan: WARN: gh in the container is the one");
        assert_eq!(said.count(), warns, "{out}");
    }
}

/// A turn merges nothing, so its start does not ask for a merge: a component that
/// would not say how leaves the turn tehas-forge.
#[test]
fn a_turns_start_asks_nothing_of_a_merge() {
    let p = Plan::short();
    p.w.fx("fx/image.gh", "0");
    let ways = tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::MergeWays);
    let old = tehas_ports::fake::Fault::Refused(tehas_ports::Refusal::Unsupported);
    let (stand, _) = p.served_turn_with(forge::world(), |f| f.on(ways, old));
    write(p.t().join("fx/letgo"), "go\n");
    p.turn_ended();
    let asked = forge::forge_calls(&stand.site);
    assert!(asked.iter().all(|c| c.op != ways), "{asked:?}");
    let turn = plan_world::turn_args(&p.w);
    assert!(turn.iter().any(|w| w == "TEHAS_GH=forge"), "{turn:?}");
    let out = read(p.t().join("calls/plan.out"));
    lacks("no reason", &out, "gh in the container");
}

/// A second turn of the issue is refused in one line with 75 and touches
/// nothing of the first: its keep directory, workspace, state, container and
/// forge.sock stand, and it ends as if nothing had been. Then the lock is free.
#[test]
fn a_turn_beside_a_running_one_is_refused_and_the_running_one_ends_as_ever() {
    let p = Plan::short();
    let (_stand, _) = p.served_turn_behind();
    let calls = |p: &Plan| {
        let mut names: Vec<_> = fs::read_dir(p.t().join("calls"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .filter(|n| n.to_string_lossy().contains(".args."))
            .collect();
        names.sort();
        names
    };
    let state = p.w.home.join("work/widget-plan-7.state");
    let files = |p: &Plan| [&p.t().join("keep"), &p.tree, &state].map(|d| forge::all_files(d));
    // Its container has written what it writes before it waits.
    assert!(forge::stands_within(&p.t().join("calls/forge.seen"), 120));
    // A container after it waits for nothing: a second turn that is let in
    // ends, and is seen here as one.
    p.w.rm_fx("fx/live");
    let was = (calls(&p), files(&p));
    assert!(!was.0.is_empty() && !was.1.iter().any(String::is_empty));
    let mut second = p.first_words();
    second[2] = p.t().join("second.json").to_string_lossy().into_owned();
    let r = p.plan(&second);
    assert_eq!(r.rc, 75, "{}", r.out);
    let line = r.out.trim();
    let since = line
        .strip_prefix("tehas plan: a planning turn of #7 is running since ")
        .and_then(|l| l.strip_suffix(", not starting another"))
        .unwrap_or_else(|| panic!("{line}"));
    assert!(tehas_core::time::from_iso(since).is_some(), "{line}");
    assert!(!p.t().join("second.json").exists());
    assert_eq!((calls(&p), files(&p)), was);
    let mut client = forge::Client::connect(&p.forge_sock());
    assert_eq!(client.read_7().as_deref(), Ok(forge::TEXT));
    drop(client);
    write(p.t().join("fx/letgo"), "go\n");
    assert_eq!(p.turn_ended(), "0");
    assert!(p.t().join("out.json").is_file());
    let r = p.plan(&second);
    assert_eq!(r.rc, 0, "{}", r.out);
}

/// The dispatcher's unit holds the lock and passes it on: its program runs.
/// One whose lock is not passed on is another turn's.
#[test]
fn a_turn_under_the_lock_its_own_unit_holds_is_no_second_one() {
    let p = Plan::new("own-lock");
    let lock = tehas_core::home::Home::new(&p.w.home).plan_file(7, ".lock");
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let words: Vec<String> = p.first_words().iter().map(|w| quote(w)).collect();
    let cmd = p.t().join("tree/bin/tehas");
    for (kept, want) in [("", 0), ("9>&-", 75)] {
        let r = p.w.sh(&format!(
            "exec 9>>'{}'; flock -n 9 || exit 99; '{}' plan {} {kept}",
            lock.display(),
            cmd.display(),
            words.join(" ")
        ));
        assert_eq!(r.rc, want, "{kept:?}: {}", r.out);
    }
}

/// tehas-forge in a turn's container reads as the session. A session writes
/// no blueprint: its scope refuses that before the site is asked.
#[test]
fn a_planning_turns_container_reads_with_tehas_forge_and_writes_no_blueprint() {
    let p = Plan::short();
    let (stand, _) = p.served_turn_behind();
    let sock = p.forge_sock();
    let seen: tehas_ports::Blueprint =
        forge::data(forge::forge(&sock, "blueprint view 7", &[], ""));
    assert_eq!(seen.body.trim_end(), forge::TEXT);
    for line in [
        "blueprint create --title x --body-file -",
        "blueprint edit 7 --body-file -",
        "blueprint comment 7 --body-file -",
    ] {
        let (status, out, err) = forge::forge(&sock, line, &[], "x");
        assert_eq!((status, out.as_str()), (9, ""), "{line}");
        has("line", &err, ": forbidden: this container may not ask this");
    }
    write(p.t().join("fx/letgo"), "go\n");
    p.turn_ended();
    let calls = forge::forge_calls(&stand.site);
    forge::all_as_the_session(&calls);
    assert!(calls.iter().all(|c| c.write.is_none()), "{calls:?}");
}

/// tehas-forge in a turn's container comments on a change, a write its
/// session may make: it is made once, as the session.
#[test]
fn a_planning_turns_container_comments_on_a_change_with_tehas_forge() {
    let p = Plan::short();
    let world = forge::world().change(8, "feat", |c| c);
    forge::on_record(&p.w, world.project_id().as_str());
    let (stand, _) = p.served_turn_of(world.clone());
    let line = "change comment 8 --body-file -";
    let posted: tehas_ports::Posted<tehas_ports::CommentId> =
        forge::data(forge::forge(&p.forge_sock(), line, &[], "Done."));
    assert!(!posted.id.as_str().is_empty());
    write(p.t().join("fx/letgo"), "go\n");
    p.turn_ended();
    assert_eq!(world.wrote().len(), 1, "{:?}", world.wrote());
    let calls = forge::forge_calls(&stand.site);
    assert!(calls.iter().any(|c| c.write.is_some()), "{calls:?}");
    forge::all_as_the_session(&calls);
}

/// A case that fails before it lets its turn go leaves no job behind.
#[test]
fn a_case_that_fails_leaves_no_turn_behind() {
    let mut pid = String::new();
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let p = Plan::short();
        let _served = p.served_turn_behind();
        // The container stands, and nothing but the case ends it.
        assert!(forge::stands_within(&p.t().join("calls/forge.seen"), 120));
        pid = read(p.t().join("calls/plan.pid"));
        panic!("the case fails here, as this law wants it to");
    }));
    assert!(failed.is_err() && !pid.is_empty());
    assert!(!forge::left_behind(&pid, 5), "job {pid} was left");
}

/// Ctrl-C while the turn's container runs ends its supervisor with it:
/// the socket is gone once the command has ended.
#[test]
fn a_ctrl_c_ends_the_turns_supervisor_and_its_socket() {
    let p = Plan::short();
    let _served = p.served_turn_behind();
    let sock = p.forge_sock();
    // The container stands: the signal reaches it as a terminal's would.
    assert!(forge::stands_within(&p.t().join("calls/forge.seen"), 120));
    let r = p.w.sh("kill -INT -- -\"$(cat \"$T/calls/plan.pid\")\"");
    assert_eq!(r.rc, 0, "{}", r.out);
    // The command's stop of the container lets the stub go too.
    write(p.t().join("fx/letgo"), "go\n");
    p.turn_ended();
    assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
}

/// With no adapter host the console finds, a turn starts no supervisor and
/// says nothing of it. Its folder is mounted, 0700 and empty while the
/// container runs, all the same.
#[test]
fn a_turn_with_no_adapter_host_is_served_no_forge_sock() {
    let p = Plan::short();
    let folder = p.w.home.join("work/widget-plan-7.state/forge");
    p.w.fx(
        "fx/live",
        &format!(
            "stat -c %a '{0}' >>\"$T/calls/forge.mode\"\n\
             for e in '{0}'/* '{0}'/.[!.]*; do [ ! -e \"$e\" ] || echo \"$e\" >>\"$T/calls/forge.entries\"; done\n",
            folder.display()
        ),
    );
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    eq("folder", &read(p.t().join("calls/forge.mode")), "700\n");
    eq("entries", &read(p.t().join("calls/forge.entries")), "");
    lacks("no host", &r.out, "forge.sock");
}

/// With no forge.sock a turn's container keeps the kit's `gh`, though its image
/// has the switch and the App lends what a container's calls need: the image is
/// not asked, and the turn says no line of it. The status keeps one.
#[test]
fn a_turn_with_no_forge_sock_keeps_the_kits_gh() {
    let p = Plan::short();
    p.w.fx("fx/image.gh", "0");
    fs::create_dir_all(p.w.home.join("bin")).unwrap();
    forge::rows_answered(&p.w);
    let words = p.first_words();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let turn = plan_world::turn_args(&p.w);
    assert!(!turn.is_empty(), "no container ran");
    assert!(!turn.iter().any(|w| w.contains("TEHAS_GH")), "{turn:?}");
    lacks("no reason", &r.out, "gh in the container");
    let kept = p.w.at().state(tehas_core::home::State::ContainerGh);
    has("the status", &read(kept), "forge.sock was not served");
    let calls = fs::read_dir(p.t().join("calls")).unwrap().flatten();
    for call in calls.filter(|e| e.file_name().to_string_lossy().contains(".args.")) {
        lacks("the image is not asked", &read(call.path()), "cli-switch");
    }
}
