//! `tehas console <issue> [--json]`: the tail of the console file of an
//! issue. The tail rules, the plain name and the sanitizing stand in
//! src/snapshot.rs, the one owner; this module only reads the arguments and
//! prints.
//!
//!   console tehas console <issue> [--after CURSOR] [--json]
//!     The last lines of the issue's console file, masked as a log is, or
//!     with --after the lines that follow an earlier answer's `next`.
//!     Loads no settings.

use crate::snapshot::Cursor;
use std::path::PathBuf;
use tehas_core::home::Home;

// How many of the last non-empty lines the answer keeps.
const LINES: usize = 200;

const USAGE: &str = "tehas console: usage: tehas console <issue> [--after CURSOR] [--json]";

struct Asked {
    issue: String,
    json: bool,
    after: Option<Cursor>,
}

fn bad(why: &str) -> u8 {
    eprintln!("tehas console: {why}");
    eprintln!("{USAGE}");
    64
}

/// The arguments, or 64 with the usage.
fn words(given: &[String]) -> Result<Asked, u8> {
    let issue = given.first().ok_or_else(|| bad("<issue> is a number"))?;
    let number = issue
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| issue.parse::<i64>().ok())
        .flatten()
        .filter(|n| *n > 0 && !issue.starts_with('0'));
    if number.is_none() {
        return Err(bad("<issue> is a number"));
    }
    let (mut json, mut after) = (false, None);
    let mut rest = given[1..].iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            crate::commands::JSON_FLAG if !json => json = true,
            "--after" if after.is_none() => {
                let cursor = rest
                    .next()
                    .and_then(|c| Cursor::parse(c))
                    .ok_or_else(|| bad("--after takes the next of an earlier answer"))?;
                after = Some(cursor);
            }
            _ => {
                return Err(bad(
                    "--after CURSOR and --json, each once, are all else it takes",
                ))
            }
        }
    }
    Ok(Asked {
        issue: issue.clone(),
        json,
        after,
    })
}

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

pub fn home() -> Option<String> {
    match var("TEHAS_HOME") {
        h if !h.is_empty() => Some(h),
        _ => match var("HOME") {
            h if !h.is_empty() => Some(format!("{h}/tehas")),
            _ => None,
        },
    }
}

/// Without the home of the account the mask does not know each secret in the form that
/// a console file has it in, so nothing of the file is shown.
fn may_show(account: Option<PathBuf>) -> Result<(), &'static str> {
    account.map(drop).ok_or(
        "HOME is not set and the system has no home for this account, so nothing is shown: set HOME",
    )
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
    if let Err(why) = may_show(tehas_core::served::account()) {
        eprintln!("tehas console: {why}");
        return 1;
    }
    let live = Home::new(&here).live_dir();
    let Some(body) = crate::snapshot::console_of(&live, &asked.issue, LINES, asked.after.as_ref())
    else {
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

#[cfg(test)]
mod tests {
    use super::{may_show, words, Cursor};
    use crate::commands::JSON_FLAG;

    fn words_of(given: &[&str]) -> Vec<String> {
        given.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn without_a_home_of_the_account_nothing_is_shown() {
        assert_eq!(may_show(Some("/home/account".into())), Ok(()));
        assert!(may_show(None).unwrap_err().contains("nothing is shown"));
    }

    #[test]
    fn the_issue_is_a_number_and_json_is_all_else() {
        let a = words(&words_of(&["7"])).expect("a number");
        assert_eq!((a.issue.as_str(), a.json, a.after), ("7", false, None));
        let a = words(&words_of(&["12", JSON_FLAG])).expect("the flag");
        assert_eq!((a.issue.as_str(), a.json), ("12", true));
        let a = words(&words_of(&[
            "12",
            "--after",
            "console-12.txt:3:40",
            JSON_FLAG,
        ]))
        .expect("a cursor");
        assert_eq!(
            (a.json, a.after),
            (true, Cursor::parse("console-12.txt:3:40"))
        );
        let a = words(&words_of(&[
            "12",
            JSON_FLAG,
            "--after",
            "console-12.txt:3:0",
        ]))
        .expect("either order");
        assert_eq!(
            (a.json, a.after),
            (true, Cursor::parse("console-12.txt:3:0"))
        );
        for bad in [
            &words_of(&[])[..],
            &words_of(&[""])[..],
            &words_of(&["x"])[..],
            &words_of(&["0"])[..],
            &words_of(&["-1"])[..],
            &words_of(&["07"])[..],
            &words_of(&["+7"])[..],
            &words_of(&["7+"])[..],
            &words_of(&["7", JSON_FLAG, JSON_FLAG])[..],
            &words_of(&["7", JSON_FLAG, "9"])[..],
            &words_of(&["7", "--lines", "5"])[..],
            &words_of(&["7", "--after"])[..],
            &words_of(&["7", "--after", "console-7.txt"])[..],
            &words_of(&["7", "--after", "console-7.txt:40"])[..],
            &words_of(&["7", "--after", "../x:1:1"])[..],
            &words_of(&["7", "--after", "a:1:1", "--after", "a:1:2"])[..],
        ] {
            assert_eq!(words(bad).err(), Some(64), "{bad:?}");
        }
    }
}
