//! What a cycle puts on an issue can be read by everybody who can read the repository. A
//! whole start with each setting holding a made-up secret that its rule takes, a path too:
//! nothing that it posts has it.

mod work;

use std::fs;
use std::process::{Command, Stdio};
use tehas_core::home::Home;
use tehas_core::settings::rules;
use tehas_ports::State as Is;
use work::{epoch, World};

const SECRET: &str = "hunter2hunter";
/// Which part of the settings a run of this program asks, for the test that began it.
const PART: &str = "SETTINGS_SECRET_PART";
const PARTS: usize = 12;

/// Every published setting, one of each that ends in a name.
fn names() -> Vec<String> {
    let at = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/settings-rules.json");
    let doc: serde_json::Value = serde_json::from_str(&fs::read_to_string(at).unwrap()).unwrap();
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

/// The secret in the forms that a rule can take.
fn values(name: &str) -> Vec<String> {
    let forms = [
        SECRET.to_string(),
        format!("/services/T0A/{SECRET}"),
        format!("improvement={SECRET}"),
        format!("branch:{SECRET}"),
        format!("{SECRET}.example"),
        format!("https://{SECRET}.example/x.js"),
        format!("{SECRET}.example:192.0.2.1"),
        format!(".{SECRET}"),
    ];
    let takes = |v: &String| rules::check(name, v).is_ok();
    forms.into_iter().filter(takes).collect()
}

/// Everything that a start of #7 by `tehasbot cycle` posts, with `line` in instance.env.
fn posted(label: &str, line: &str) -> String {
    let w = World::new(label);
    w.caps_continue();
    w.issue_is("Words.", "", "");
    w.writes_to_site();
    w.marked(&[Is::Running]);
    fs::create_dir_all(Home::new(&w.home).cycles_dir()).unwrap();
    w.minimal(&[line]);
    w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
    w.cycle7();
    format!("{}\n{:?}", w.notes(), w.site_wrote())
}

/// Each part is a run of this program of its own: a served site keeps its sockets until its
/// process ends.
#[test]
fn a_cycle_posts_no_secret_that_a_rule_takes() {
    if let Ok(part) = std::env::var(PART) {
        let part: usize = part.parse().unwrap();
        let mut starts = 0;
        for name in names().iter().skip(part).step_by(PARTS) {
            for value in values(name) {
                let said = posted(&format!("ssc-{part}"), &format!("{name}={value}"));
                starts += 1;
                if let Some(line) = said.lines().find(|l| l.contains(SECRET)) {
                    let from = line.find(SECRET).unwrap().saturating_sub(160);
                    let near: String = line.chars().skip(from).take(320).collect();
                    tehas_core::outln!("FOUND {name}={value}: {near}");
                }
            }
        }
        tehas_core::outln!("ASKED {starts}");
        return;
    }
    let me = std::env::current_exe().unwrap();
    let begin = |part: usize| {
        Command::new(&me)
            .args(["--exact", "a_cycle_posts_no_secret_that_a_rule_takes"])
            .arg("--nocapture")
            .env(PART, part.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let runs: Vec<_> = (0..PARTS).map(begin).collect();
    let (mut found, mut starts) = (Vec::new(), 0);
    for run in runs {
        let out = run.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}\n{why}");
        for line in said.lines() {
            if let Some((_, l)) = line.split_once("FOUND ") {
                found.push(l.to_string());
            } else if let Some((_, n)) = line.split_once("ASKED ") {
                starts += n.parse::<usize>().unwrap();
            }
        }
    }
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
    assert!(starts > 40, "{starts} starts: some part asked nothing");
}

/// The start whose scratch cannot be made is told on the issue, by the name of its setting:
/// the law above looks at real words, and not at an empty page.
#[test]
fn a_start_with_no_scratch_names_its_setting_on_the_issue() {
    let said = posted(
        "ssc-one",
        &format!("TEHAS_SCRATCH_DIR=/services/T0A/{SECRET}"),
    );
    assert!(
        said.contains("below `TEHAS_SCRATCH_DIR` could not be"),
        "{said}"
    );
    assert!(!said.contains(SECRET), "{said}");
}
