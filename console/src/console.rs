//! `tehas console <issue> [--json]`: the tail of the console file of an
//! issue, as `tehas top` shows one on the screen. The tail rules, the plain
//! name and the sanitizing stand in src/snapshot.rs, the one owner; this
//! module only reads the arguments and prints.
//!
//!   console tehas console <issue> [--json]
//!     The last lines of the issue's console file. Loads no settings.

use tehas_core::home::Home;

// How many of the last non-empty lines the answer keeps.
const LINES: usize = 200;

const USAGE: &str = "tehas console: usage: tehas console <issue> [--json]";

struct Asked {
    issue: String,
    json: bool,
}

fn bad(why: &str) -> u8 {
    eprintln!("tehas console: {why}");
    eprintln!("{USAGE}");
    64
}

/// The arguments, or 64 with the usage.
pub fn words(given: &[String]) -> Result<Asked, u8> {
    let issue = given.first().ok_or_else(|| bad("<issue> is a number"))?;
    let number = issue
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0 && !issue.starts_with('0'));
    if number.is_none() {
        return Err(bad("<issue> is a number"));
    }
    match &given[1..] {
        [] => Ok(Asked {
            issue: issue.clone(),
            json: false,
        }),
        [f] if f == "--json" => Ok(Asked {
            issue: issue.clone(),
            json: true,
        }),
        _ => Err(bad("--json, once, is all else it takes")),
    }
}

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn home() -> Option<String> {
    match var("TEHAS_HOME") {
        h if !h.is_empty() => Some(h),
        _ => match var("HOME") {
            h if !h.is_empty() => Some(format!("{h}/tehas")),
            _ => None,
        },
    }
}

pub fn main(given: &[String]) -> u8 {
    let asked = match words(given) {
        Ok(a) => a,
        Err(rc) => return rc,
    };
    let Some(here) = home() else {
        eprintln!("tehas console: neither TEHAS_HOME nor HOME is set");
        return 64;
    };
    let live = Home::new(&here).live_dir();
    let Some(body) = crate::snapshot::console_of(&live, &asked.issue, LINES) else {
        eprintln!("tehas console: no console file of issue {}", asked.issue);
        return 1;
    };
    if asked.json {
        tehas_core::outln!("{}", format!("{{\"api\":1,{}", &body[1..]));
    } else {
        let value: serde_json::Value = serde_json::from_str(&body).expect("the section prints");
        for line in value["lines"].as_array().expect("the lines are an array") {
            tehas_core::outln!("{}", line.as_str().expect("a line is text"));
        }
    }
    0
}
