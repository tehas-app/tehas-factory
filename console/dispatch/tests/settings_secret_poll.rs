//! A value can keep the rule of its setting and be refused later, by what the site, a
//! program or the host answers. A whole poll of a served site with each setting holding a
//! made-up secret that its rule takes: nothing that the poll says or writes has it.

mod common;

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State};
use tehas_core::settings::rules;
use tehas_core::testdir::TestDir;
use tehas_core::testing::share_exes;
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};
use tehas_ports::{Act, At, Mark};

/// Every published setting, one of each that ends in a name.
fn names() -> Vec<String> {
    let text = fs::read_to_string(common::root().join("api/settings-rules.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let lists = doc.as_object().unwrap().values();
    let rows = lists.filter_map(serde_json::Value::as_array).flatten();
    let mut out: Vec<String> = rows
        .filter_map(|row| row["rule"].as_str().and(row["name"].as_str()))
        .map(|name| name.replace("<NAME>", "A").replace("<ROLE>", "WORKER"))
        .collect();
    out.sort();
    out.dedup();
    assert!(out.len() > 90, "{}", out.len());
    out
}

/// The made-up secrets in the forms that a rule can take, each with what to look for.
fn values(name: &str) -> Vec<(String, &'static str)> {
    let (word, digits) = ("hunter2hunter", "987654321");
    let forms = [
        (word.to_string(), word),
        (format!("improvement={word}"), word),
        (format!("bug={word}"), word),
        (format!("branch:{word}"), word),
        (format!("PI_ENSEMBLE_{}", "HUNTER2HUNTER"), "HUNTER2HUNTER"),
        (format!("{word}.example"), word),
        (format!("https://{word}.example/x.js"), word),
        (format!("{word}.example:192.0.2.1"), word),
        (format!(".{word}"), word),
        (digits.to_string(), digits),
        (format!("{digits}m"), digits),
        (format!("/services/T0A/{word}"), word),
        (format!("{word}..{word}"), word),
    ];
    let takes = |v: &str| rules::check(name, v).is_ok();
    forms.into_iter().filter(|(v, _)| takes(v)).collect()
}

/// The files below `dir` that hold `secret`, each with the line.
fn holding(dir: &Path, secret: &str, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let at = entry.path();
        if at.is_symlink() {
            continue;
        }
        if at.is_dir() {
            holding(&at, secret, out);
        } else if let Ok(bytes) = fs::read(&at) {
            let text = String::from_utf8_lossy(&bytes);
            if let Some(line) = text.lines().find(|l| l.contains(secret)) {
                let at = at.display().to_string();
                let from = line.find(secret).unwrap().saturating_sub(120);
                let near: String = line.chars().skip(from).take(260).collect();
                out.push(format!("{at}: {near}"));
            }
        }
    }
}

/// The settings of a number or a size that a line, the status or health says as it is, too
/// large a one as well: a release says so of them.
const NUMBERS: &[&str] = &[
    "TEHAS_CHILD_TIMEOUT",
    "TEHAS_CYCLE_MIN_FREE",
    "TEHAS_CYCLE_RESERVE",
    "TEHAS_MAX_AWAITING",
    "TEHAS_MAX_CYCLES",
    "TEHAS_PLAN_TIMEOUT",
    "TEHAS_VERIFY_TIMEOUT",
    "TEHAS_WORK_TIMEOUT",
];

/// A host, its served site, and what stands behind that site.
type Host = (common::World, Served, tehas_ports::fake::World);

/// Which part of the settings a run of this program asks, for the test that began it.
const PART: &str = "SETTINGS_SECRET_PART";
const PARTS: usize = 12;

/// What a law reads of a poll.
#[derive(Clone, Copy, PartialEq)]
enum Reads {
    /// Everything that it says, writes and posts.
    All,
    /// What it posts alone, of two values of a setting but every one of the branch. What git
    /// says of a branch that is not there stands in the log of the host.
    Posts,
}

/// What a poll says and writes of each setting of one part, on the site that `serve` makes.
fn asked(part: usize, reads: Reads, serve: impl Fn(&str) -> Host) {
    let mut polls = 0;
    for name in names().iter().skip(part).step_by(PARTS) {
        let all = reads == Reads::All || name == "TEHAS_BRANCH";
        for (value, secret) in values(name)
            .into_iter()
            .take(if all { usize::MAX } else { 2 })
        {
            let (w, _served, site) = serve(&format!("ssp-{part}"));
            w.real_health();
            let file = w.t().join("instance/instance.env");
            let have = fs::read_to_string(&file).unwrap();
            fs::write(&file, format!("{have}{name}={value}\n")).unwrap();
            let r = w.poll();
            polls += 1;
            let mut at = Vec::new();
            if let Some(line) = r.out.lines().find(|l| l.contains(secret)) {
                at.push(format!("said: {line}"));
            }
            // What it posts is read by more people than a log is.
            let posted = format!("{:?}", site.wrote());
            if let Some(from) = posted.find(secret) {
                let near = posted.chars().skip(from.saturating_sub(160));
                at.push(format!("POSTED: {}", near.take(320).collect::<String>()));
            }
            // A path is told in a log, where a person has to go to it.
            if value.starts_with('/') || reads == Reads::Posts {
                at.retain(|l| l.starts_with("POSTED: "));
            } else {
                holding(w.t(), secret, &mut at);
            }
            at.retain(|l| !l.contains("instance.env: "));
            let number = secret.bytes().all(|b| b.is_ascii_digit());
            if number && NUMBERS.contains(&name.as_str()) {
                continue;
            }
            for l in at {
                tehas_core::outln!("FOUND {name}={value} (exit {}) {l}", r.rc);
            }
        }
    }
    tehas_core::outln!("ASKED {polls}");
}

/// The test `name` over all the parts, side by side, each in a run of this program: a
/// served site keeps its sockets until its process ends, and there are hundreds.
fn over_all(name: &str, reads: Reads, serve: impl Fn(&str) -> Host) {
    if let Ok(part) = std::env::var(PART) {
        return asked(part.parse().unwrap(), reads, serve);
    }
    let programs = TestDir::new("ssp-programs");
    let runs: Vec<_> = (0..PARTS)
        .map(|part| {
            let mut run = Command::new(std::env::current_exe().unwrap());
            run.args(["--exact", name, "--nocapture"])
                .env(PART, part.to_string())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            share_exes(&mut run, &programs);
            run.spawn().unwrap()
        })
        .collect();
    let (mut found, mut polls) = (Vec::new(), 0);
    for run in runs {
        let out = run.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}\n{why}");
        for line in said.lines() {
            // The harness says the name of the test on the line of the first word.
            if let Some((_, l)) = line.split_once("FOUND ") {
                found.push(l.to_string());
            } else if let Some((_, n)) = line.split_once("ASKED ") {
                polls += n.parse::<usize>().unwrap();
            }
        }
    }
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
    let least = if reads == Reads::All { 100 } else { 60 };
    assert!(polls > least, "{polls} polls: some part asked nothing");
}

#[test]
fn a_poll_says_and_writes_no_secret_that_a_rule_takes() {
    over_all(
        "a_poll_says_and_writes_no_secret_that_a_rule_takes",
        Reads::All,
        |name| {
            let world = common::ready_world();
            let (w, served) = common::served_world(&world, name, 1);
            (w, served, world)
        },
    );
}

/// Harm: the name of the check stood in the log each time that the site did not answer.
#[test]
fn a_poll_of_a_site_that_does_not_answer_says_and_writes_none_either() {
    let name = "a_poll_of_a_site_that_does_not_answer_says_and_writes_none_either";
    over_all(name, Reads::All, |name| {
        let world = common::ready_world();
        let site = Faulty::new(FakeSite::new(&world))
            .on(Op::CodeHost(CodeHostOp::Checks), Fault::Unreachable);
        let site = Arc::new(common::CleanIds::new(Arc::new(site)));
        let (w, served) = common::served_over(site, &world, name, 1);
        (w, served, world)
    });
}

/// Harm: the name of a check that a person had taken out again stood in the file for good.
#[test]
fn the_note_of_a_check_goes_with_its_setting() {
    let (w, _served) = common::served_world(&common::ready_world(), "ssp-note", 1);
    let note = Home::new(&w.home).state(State::BranchCheck);
    w.home_file(&note, "the check hunter2hunter on main could not be read\n");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.read_home(&note).trim(), "");
}

/// The tehas-cycle of this build: above the harness when the workspace built it, built once
/// here otherwise, as the programs of the common world are.
fn tehas_cycle() -> PathBuf {
    let above = || {
        let exe = std::env::current_exe().unwrap();
        let mut dirs = exe.ancestors().skip(1).map(|dir| dir.join("tehas-cycle"));
        dirs.find(|p| p.is_file())
    };
    above().unwrap_or_else(|| {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let target = std::env::var_os("CARGO_TARGET_DIR");
        let built = Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--offline",
                "--quiet",
                "-p",
                "tehas-cycle",
            ])
            .arg("--manifest-path")
            .arg(here.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(target.map_or_else(|| here.join("target"), PathBuf::from))
            .status();
        assert!(built.unwrap().success());
        above().expect("the tehas-cycle of this build is above the test binary")
    })
}

/// The real finish for `w`, with a kept workspace of #7 one commit over the main of a remote
/// that is a folder: every address of the site leads to it, and no other is reached.
fn real_finish(w: &common::World) {
    let git = |dir: &Path, words: &[&str]| {
        let mut c = tehas_core::testing::git();
        c.args(["-c", "user.email=tehas@invalid", "-c", "user.name=tehas"]);
        let out = c.arg("-C").arg(dir).args(words).output().unwrap();
        let why = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{words:?}: {why}");
    };
    let origin = w.t().join("remotes/fake.test/acme/widget.git");
    let seed = w.t().join("seed");
    let kept = w.home.join("work/widget-7");
    fs::create_dir_all(&seed).unwrap();
    fs::create_dir_all(origin.parent().unwrap()).unwrap();
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    git(&seed, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let (seed, origin) = (seed.display().to_string(), origin.display().to_string());
    git(w.t(), &["clone", "-q", "--bare", &seed, &origin]);
    git(
        w.t(),
        &["clone", "-q", &origin, &kept.display().to_string()],
    );
    git(&kept, &["checkout", "-q", "-b", "feature/issue-7"]);
    git(
        &kept,
        &["commit", "-q", "--allow-empty", "-m", "the change"],
    );
    let remotes = w.t().join("remotes").display().to_string();
    let config = format!("[url \"{remotes}/\"]\n\tinsteadOf = https://\n");
    w.home_file("../.gitconfig", &config);
    // The finish reads the workspace in a container of the sandbox image: here that is this
    // host's git, with the image that the finish asked for.
    let docker = r#"case "$1" in
  image) for image do :; done; printf '%s' "$image" >"$T/image"; echo sha256:1 ;;
  run)
    image=$(cat "$T/image")
    while [ "$1" != "$image" ]; do [ "$1" != --entrypoint ] || entry=$2; shift; done
    shift
    exec "$entry" "$@" ;;
  rm) echo "$3" ;;
esac"#;
    w.stub(tehas_core::testing::DOCKER_BIN, docker);
    w.env("TEHAS_FINISH_CMD", &tehas_cycle().display().to_string());
}

/// A finish that a person asks for, by the real tehas-cycle.
fn finish_asked(name: &str) -> Host {
    let site = tehas_ports::fake::World::new().named("acme/widget");
    let finish = Mark::Act(Act::Finish);
    site.board_id(&finish, "LA_act_finish");
    let at = |when: &str| common::epoch(when);
    let labelled = at("2026-10-02T00:00:00Z");
    let applied = common::credited_mark(&site, finish.clone(), "alice", labelled, "LA_act_finish");
    let asks = common::words::marker("Millwright", &[("issue", "7"), ("action", "finish")]);
    let ask = format!("{asks}\nThe disk was full.");
    let site = site.ticket(7, |t| {
        t.title("Seven")
            .text("Words.")
            .mark(finish)
            .note(71, "alice", At::new(at("2026-10-01T23:59:00Z")), &ask)
            .seeded(applied)
    });
    let (w, served) = common::served_world(&site, name, 1);
    let label = common::label_of_mark("Act::Finish");
    common::pins_saved(&w, &[(&label, "LA_act_finish")]);
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    real_finish(&w);
    (w, served, site)
}

/// A finish that the poll makes by itself, of a cycle whose push failed.
fn finish_by_the_poll(name: &str) -> Host {
    let site = tehas_ports::fake::World::new()
        .named("acme/widget")
        .ticket(7, |t| {
            t.title("Seven")
                .text("Words.")
                .mark(Mark::State(tehas_ports::State::NeedsPerson))
                .seeded(common::approved_event())
                .seeded(common::taken_event())
        });
    common::ready_known(&site);
    let (w, served) = common::served_world(&site, name, 1);
    let record = json!({"issue": 7, "attempt": 1, "step": "push", "adapter": true,
        "host": true, "why": "the site failed", "at": tehas_core::time::now() - 660, "tries": [],
        "stopped": "", "said": false});
    fs::create_dir_all(w.cycles_dir()).unwrap();
    let file = w.cycles_dir().join("7.end-failed.json");
    fs::write(file, format!("{record}\n")).unwrap();
    common::pin_ready(&w);
    w.t_ended(7, "alice", "approved", &[]);
    real_finish(&w);
    (w, served, site)
}

/// Harm: the comment of a refused finish held what stood in TEHAS_BRANCH.
#[test]
fn a_finish_that_a_person_asks_for_posts_no_secret_that_a_rule_takes() {
    let name = "a_finish_that_a_person_asks_for_posts_no_secret_that_a_rule_takes";
    over_all(name, Reads::Posts, finish_asked);
}

#[test]
fn a_finish_of_the_poll_itself_posts_no_secret_that_a_rule_takes() {
    let name = "a_finish_of_the_poll_itself_posts_no_secret_that_a_rule_takes";
    over_all(name, Reads::Posts, finish_by_the_poll);
}

/// The two laws above walk the whole road: with the branch that is there the finish comes to
/// its push, and with one that is not the issue is told the name of the setting.
#[test]
fn a_real_finish_comes_to_its_push_or_names_the_setting() {
    for host in [finish_asked, finish_by_the_poll] {
        let (w, _served, _site) = host("ssp-finish");
        let r = w.poll();
        let origin = w.t().join("remotes/fake.test/acme/widget.git");
        let pushed = origin.join("refs/heads/finish/issue-7").is_file();
        assert!(pushed, "{}", r.out);
        let (w, _served, site) = host("ssp-finish-none");
        let file = w.t().join("instance/instance.env");
        let have = fs::read_to_string(&file).unwrap();
        fs::write(&file, format!("{have}TEHAS_BRANCH=hunter2hunter\n")).unwrap();
        let r = w.poll();
        let said = common::said_of(&site, 7).join("\n");
        let wants = "the branch of TEHAS_BRANCH could not be fetched";
        assert!(said.contains(wants), "{said}\n{}", r.out);
    }
}
