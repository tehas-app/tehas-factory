//! Every published setting with a made-up secret in it, in the forms that its rule takes,
//! and a law over all of them in processes of their own.

use std::fs;
use std::process::{Command, Stdio};
use tehas_core::settings::rules;
use tehas_core::testdir::TestDir;
use tehas_core::testing::share_exes;

pub const SECRET: &str = "hunter2hunter";
/// Which part of the settings a run of this program asks, for the test that began it.
const PART: &str = "SETTINGS_SECRET_PART";
const PARTS: usize = 12;

/// Every published setting, one of each that ends in a name.
fn names() -> Vec<String> {
    let at = concat!(env!("CARGO_MANIFEST_DIR"), "/api/settings-rules.json");
    let above = ["/../..", "/.."].map(|up| at.replace("/api/", &format!("{up}/api/")));
    let text = above.iter().find_map(|at| fs::read_to_string(at).ok());
    let doc: serde_json::Value = serde_json::from_str(&text.unwrap()).unwrap();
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

/// What `posted` gives for each setting, in each form of it, has no secret.
/// The test `name` asks: each part is a run of this program of its own, for a served site
/// keeps its sockets until its process ends.
pub fn over_all(name: &str, posted: impl Fn(&str, &str) -> String) {
    if let Ok(part) = std::env::var(PART) {
        let part: usize = part.parse().unwrap();
        let mut asked = 0;
        for name in names().iter().skip(part).step_by(PARTS) {
            for value in values(name) {
                let said = posted(&format!("ssc-{part}"), &format!("{name}={value}"));
                asked += 1;
                if let Some(line) = said.lines().find(|l| l.contains(SECRET)) {
                    let from = line.find(SECRET).unwrap().saturating_sub(160);
                    let near: String = line.chars().skip(from).take(320).collect();
                    tehas_core::outln!("FOUND {name}={value}: {near}");
                }
            }
        }
        tehas_core::outln!("ASKED {asked}");
        return;
    }
    let programs = TestDir::new("ssc-programs");
    let me = std::env::current_exe().unwrap();
    let begin = |part: usize| {
        let mut run = Command::new(&me);
        share_exes(&mut run, &programs);
        run.args(["--exact", name, "--nocapture"])
            .env(PART, part.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let runs: Vec<_> = (0..PARTS).map(begin).collect();
    let (mut found, mut asked) = (Vec::new(), 0);
    for run in runs {
        let out = run.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}\n{why}");
        for line in said.lines() {
            if let Some((_, l)) = line.split_once("FOUND ") {
                found.push(l.to_string());
            } else if let Some((_, n)) = line.split_once("ASKED ") {
                asked += n.parse::<usize>().unwrap();
            }
        }
    }
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
    assert!(asked > 40, "{asked} asked: some part asked nothing");
}
