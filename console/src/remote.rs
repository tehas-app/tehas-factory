//! `tehas remote`: the runner commands of the feature `remote-runner`, still
//! being built. The arguments are read as the rows of api/commands.txt name
//! them, and then every subcommand stops with 78: nothing of an attempt run
//! outside the factory is built in this release. The objects the commands
//! will print and read are in api/remote-*.schema.json.
//!
//! Exit: 64 a bad argument; 78 the feature is off or still being built.

use crate::commands::JSON_FLAG as JSON;
use std::env;
use tehas_core::{exit, features};

const USAGE: &str = include_str!("usage/remote.txt");

/// The words of an outcome `stopped` takes.
const OUTCOMES: [&str; 4] = ["refused", "failed", "lost", "cancelled"];

/// The subcommand the arguments name, or 64 with the usage.
pub fn words(given: &[String]) -> Result<&'static str, u8> {
    let usage = || {
        eprint!("{USAGE}");
        exit::USAGE
    };
    let Some((sub, rest)) = given.split_first() else {
        return Err(usage());
    };
    // Each subcommand with the flags that take a value and the flag alone it
    // takes, and the flags it must have.
    let (name, valued, alone, needed): (&str, &[&str], &[&str], &[&str]) = match sub.as_str() {
        "offers" => ("offers", &[], &[JSON], &[]),
        "take" => ("take", &["--blueprint"], &[JSON], &["--blueprint"]),
        "download" => ("download", &["--cycle"], &[], &["--cycle"]),
        "token" => ("token", &["--cycle"], &[JSON], &["--cycle"]),
        "check-in" => ("check-in", &["--cycle"], &[JSON], &["--cycle"]),
        "result" => ("result", &["--cycle"], &[JSON], &["--cycle"]),
        "stopped" => (
            "stopped",
            &["--cycle", "--outcome", "--reason"],
            &[JSON],
            &["--cycle", "--outcome"],
        ),
        _ => return Err(usage()),
    };
    let mut seen: Vec<&str> = Vec::new();
    let mut i = 0;
    while let Some(word) = rest.get(i) {
        let word = word.as_str();
        if seen.contains(&word) {
            return Err(usage());
        }
        if let Some(flag) = valued.iter().find(|f| **f == word) {
            let Some(value) = rest.get(i + 1) else {
                return Err(usage());
            };
            let fits = match *flag {
                "--blueprint" => number(value),
                "--cycle" => value
                    .split_once('-')
                    .is_some_and(|(b, a)| number(b) && number(a)),
                "--outcome" => OUTCOMES.contains(&value.as_str()),
                // A flag is never the reason.
                _ => !value.is_empty() && !value.starts_with("--"),
            };
            if !fits {
                return Err(usage());
            }
            seen.push(flag);
            i += 2;
        } else if let Some(flag) = alone.iter().find(|f| **f == word) {
            seen.push(flag);
            i += 1;
        } else {
            return Err(usage());
        }
    }
    if needed.iter().any(|f| !seen.contains(f)) {
        return Err(usage());
    }
    Ok(name)
}

/// 1 to 9 digits, no leading zero: a blueprint's number, or a part of a
/// cycle id.
fn number(s: &str) -> bool {
    (1..=9).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn main(given: &[String]) -> u8 {
    let sub = match words(given) {
        Ok(s) => s,
        Err(rc) => return rc,
    };
    let what = format!("tehas remote {sub}");
    let get = |name: &str| env::var(name).unwrap_or_default();
    match features::needs("remote-runner", &what, &get) {
        Err(why) => eprintln!("{what}: {why}"),
        Ok(()) => eprintln!("{what}: nothing of it is built in this release"),
    }
    exit::SETTINGS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(words: &[&str]) -> Result<&'static str, u8> {
        let given: Vec<String> = words.iter().map(|s| s.to_string()).collect();
        super::words(&given)
    }

    #[test]
    fn each_subcommand_takes_the_flags_of_its_row() {
        assert_eq!(w(&["offers"]), Ok("offers"));
        assert_eq!(w(&["offers", JSON]), Ok("offers"));
        assert_eq!(w(&["take", "--blueprint", "12", JSON]), Ok("take"));
        assert_eq!(w(&["download", "--cycle", "12-4"]), Ok("download"));
        assert_eq!(w(&["token", JSON, "--cycle", "12-4"]), Ok("token"));
        assert_eq!(w(&["check-in", "--cycle", "12-4"]), Ok("check-in"));
        assert_eq!(w(&["result", "--cycle", "12-4", JSON]), Ok("result"));
        assert_eq!(
            w(&[
                "stopped",
                "--cycle",
                "12-4",
                "--outcome",
                "lost",
                "--reason",
                "the node went away",
                JSON,
            ]),
            Ok("stopped")
        );
    }

    #[test]
    fn a_bad_argument_is_64() {
        for bad in [
            &[][..],
            &["relay", "--cycle", "12-4"],
            &["offers", "--cycle", "12-4"],
            &["take"],
            &["take", "--blueprint", "012"],
            &["download", "--cycle", "12"],
            &["download", "--cycle", "12-4", JSON],
            &["token", "--cycle", "12-4", JSON, JSON],
            &["stopped", "--cycle", "12-4"],
            &["stopped", "--cycle", "12-4", "--outcome", "finished"],
            &[
                "stopped",
                "--cycle",
                "12-4",
                "--outcome",
                "lost",
                "--reason",
            ],
            &["result", "--job", "12", "--attempt", "4"],
            &[
                "stopped",
                "--cycle",
                "12-4",
                "--outcome",
                "lost",
                "--reason",
                JSON,
            ],
            &[
                "stopped",
                "--cycle",
                "12-4",
                "--outcome",
                "lost",
                "--reason",
                "--anything",
            ],
        ] {
            assert_eq!(w(bad), Err(exit::USAGE), "{bad:?}");
        }
    }

    #[test]
    fn every_subcommand_stops_with_78_while_the_feature_is_building() {
        let given: Vec<String> = ["offers", JSON].iter().map(|s| s.to_string()).collect();
        assert_eq!(main(&given), exit::SETTINGS);
    }
}
