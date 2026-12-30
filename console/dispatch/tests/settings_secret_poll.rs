//! A value can keep the rule of its setting and be refused later, by what the site, a
//! program or the host answers. A whole poll of a served site with each setting holding a
//! made-up secret that its rule takes: nothing that the poll says or writes has it.

mod common;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::settings::rules;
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

/// Everything that a poll says and writes of each setting, on the site that `serve` makes.
fn found(kind: &str, serve: impl Fn(&str) -> (common::World, Served) + Sync) -> Vec<String> {
    let names = names();
    let asked = |part: usize| {
        let mut found = Vec::new();
        for name in names.iter().skip(part).step_by(12) {
            for (value, secret) in values(name) {
                let (w, _served) = serve(&format!("ssp-{kind}-{part}"));
                w.real_health();
                let file = w.t().join("instance/instance.env");
                let have = fs::read_to_string(&file).unwrap();
                fs::write(&file, format!("{have}{name}={value}\n")).unwrap();
                let r = w.poll();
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
                    found.push(format!("{name}={value} (exit {}) {l}", r.rc));
                }
            }
        }
        found
    };
    std::thread::scope(|s| {
        let asked = &asked;
        let parts: Vec<_> = (0..12).map(|part| s.spawn(move || asked(part))).collect();
        let parts = parts.into_iter();
        parts.flat_map(|p| p.join().unwrap()).collect()
    })
}

#[test]
fn a_poll_says_and_writes_no_secret_that_a_rule_takes() {
    let found = found("ok", |name| {
        common::served_world(&common::ready_world(), name, 1)
    });
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
}

/// Harm: the name of the check stood in the log each time that the site did not answer.
#[test]
fn a_poll_of_a_site_that_does_not_answer_says_and_writes_none_either() {
    let found = found("down", |name| {
        let world = common::ready_world();
        let site = Faulty::new(FakeSite::new(&world))
            .on(Op::CodeHost(CodeHostOp::Checks), Fault::Unreachable);
        let site = Arc::new(common::CleanIds::new(Arc::new(site)));
        common::served_over(site, &world, name, 1)
    });
    assert!(found.is_empty(), "{}:\n{}", found.len(), found.join("\n"));
}
