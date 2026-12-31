//! A value can keep the rule of its setting and be refused later, by what the site, a
//! program or the host answers. A whole poll of a served site with each setting holding a
//! made-up secret that its rule takes: nothing that the poll says or writes has it.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State};
use tehas_core::settings::rules;
use tehas_core::testdir::TestDir;
use tehas_core::testing::share_exes;
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};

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

/// Which part of the settings a run of this program asks, for the test that began it.
const PART: &str = "SETTINGS_SECRET_PART";
const PARTS: usize = 12;

/// Everything that a poll says and writes of each setting of one part, on the site that
/// `serve` makes.
fn asked(part: usize, serve: impl Fn(&str) -> (common::World, Served)) {
    let mut polls = 0;
    for name in names().iter().skip(part).step_by(PARTS) {
        for (value, secret) in values(name) {
            let (w, _served) = serve(&format!("ssp-{part}"));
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
            holding(w.t(), secret, &mut at);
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
fn over_all(name: &str, serve: impl Fn(&str) -> (common::World, Served)) {
    if let Ok(part) = std::env::var(PART) {
        return asked(part.parse().unwrap(), serve);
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
    assert!(polls > 100, "{polls} polls: some part asked nothing");
}

#[test]
fn a_poll_says_and_writes_no_secret_that_a_rule_takes() {
    over_all(
        "a_poll_says_and_writes_no_secret_that_a_rule_takes",
        |name| common::served_world(&common::ready_world(), name, 1),
    );
}

/// Harm: the name of the check stood in the log each time that the site did not answer.
#[test]
fn a_poll_of_a_site_that_does_not_answer_says_and_writes_none_either() {
    let name = "a_poll_of_a_site_that_does_not_answer_says_and_writes_none_either";
    over_all(name, |name| {
        let world = common::ready_world();
        let site = Faulty::new(FakeSite::new(&world))
            .on(Op::CodeHost(CodeHostOp::Checks), Fault::Unreachable);
        let site = Arc::new(common::CleanIds::new(Arc::new(site)));
        common::served_over(site, &world, name, 1)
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
