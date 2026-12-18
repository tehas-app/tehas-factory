//! The GitHub calls that failed lately, kept on the host so health can name an
//! outage: `state/adapter-failures`, one line `<unix second>\t<line>` for each
//! read the poll, `tehasbot status` or `tehas tidy` could not make. The line is
//! a fixed one in our words for the kind of failure ([`line`]), never gh's
//! text: the program's own log keeps that.
//!
//! Writing is best effort: a record that cannot be written changes nothing in
//! the program that failed its call. The file is cut back to the lines of the
//! last `WINDOW` once it is over `KEEP_BYTES`.

use crate::home::{Home, State};
use crate::retry::Fault;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The window health counts failures over: ten minutes.
pub const WINDOW: i64 = 600;
/// From this many failures in the window, health warns.
pub const THRESHOLD: usize = 3;
/// The size past which a write cuts the file back to the window.
const KEEP_BYTES: u64 = 64 * 1024;

/// The file under a tehas home.
pub fn path(home: &Path) -> PathBuf {
    Home::new(home).state(State::GithubFailures)
}

/// The line the health check shows for a kind of failure.
pub fn line(fault: Fault) -> &'static str {
    match fault {
        Fault::Limit => "GitHub's rate limit was reached",
        Fault::Server => "GitHub failed with a server error",
        Fault::Refused => "GitHub refused the call",
        Fault::Slow => "GitHub did not answer in time",
        Fault::Down => "GitHub could not be reached",
        Fault::Unread => "GitHub's answer could not be read",
        Fault::Other => "a call to GitHub failed",
    }
}

/// The line the health check shows for a kind a ports answer names, read
/// from the answer's parts, never from its words. The classes are its own,
/// not those `line` gives for a logged line: a missing item, a signed-out
/// actor and a lost write are the request's own, and the record shows them
/// as an answer that could not be read; a `Broken` answer takes the server
/// line on purpose, though `Outcome::sites_fault` calls it the request's
/// own, and `Other` is the words classifier's, which no answer gives.
/// [`tehas_ports::Outcome::line`] is the report's line, which says more.
pub fn line_of(outcome: &tehas_ports::Outcome) -> &'static str {
    use tehas_ports::{Outcome, Passing};
    match outcome {
        Outcome::Spent { .. } => "GitHub's rate limit was reached",
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => "GitHub did not answer in time",
        Outcome::Unavailable {
            why: Passing::Unreachable,
            ..
        } => "GitHub could not be reached",
        Outcome::Unavailable { .. } => "GitHub failed with a server error",
        Outcome::Forbidden | Outcome::Refused(_) => "GitHub refused the call",
        _ => "GitHub's answer could not be read",
    }
}

/// Keep one failed call at `now`, of the kind the logged line `said` names
/// (`retry::fault_of`).
pub fn note(home: &Path, now: i64, said: &str) {
    append(home, now, line(crate::retry::fault_of(said)));
}

/// Keep one failed call at `now` whose kind the caller already knows, named
/// as `line` names it: a read through the ports knows the class of a failure
/// without words, and records the class rather than class the line it logs.
pub fn note_label(home: &Path, now: i64, label: &str) {
    append(home, now, label);
}

/// Keep one failed call at `now` whose kind the ports answer names, so the
/// record holds the class the adapter gave and not a class read back out of
/// the words the log line keeps.
pub fn note_outcome(home: &Path, now: i64, outcome: &tehas_ports::Outcome) {
    append(home, now, line_of(outcome));
}

fn append(home: &Path, now: i64, label: &str) {
    let file = path(home);
    let entry = format!("{now}\t{label}\n");
    if fs::metadata(&file).is_ok_and(|m| m.len() > KEEP_BYTES) {
        let kept: String = lines(&file)
            .into_iter()
            .filter(|(at, _)| now - at < WINDOW)
            .map(|(at, l)| format!("{at}\t{l}\n"))
            .collect();
        let _ = fs::write(&file, kept + &entry);
        return;
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&file) {
        let _ = f.write_all(entry.as_bytes());
    }
}

fn lines(file: &Path) -> Vec<(i64, String)> {
    fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (at, rest) = l.split_once('\t')?;
            Some((at.parse().ok()?, rest.to_string()))
        })
        .collect()
}

/// The failures of the window that ends at `now`.
#[derive(Debug, Default, PartialEq)]
pub struct Recent {
    pub count: usize,
    /// The newest one: its second and its line.
    pub last: Option<(i64, String)>,
}

impl Recent {
    /// Whether there are enough of them to warn of.
    pub fn outage(&self) -> bool {
        self.count >= THRESHOLD
    }
}

/// What the file holds of the last `WINDOW` seconds before `now`. A line of
/// the future, from a clock set back, is not counted. The 2.1 name answers.
pub fn recent(home: &Path, now: i64) -> Recent {
    let mut r = Recent::default();
    let fresh = path(home);
    let file = crate::carry::readable(&fresh).unwrap_or(fresh);
    for (at, line) in lines(&file) {
        if at > now || now - at >= WINDOW {
            continue;
        }
        r.count += 1;
        if r.last.as_ref().is_none_or(|(t, _)| at >= *t) {
            r.last = Some((at, line));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    fn home(name: &str) -> TestDir {
        let d = TestDir::new(&format!("github-fails-{name}"));
        fs::create_dir_all(Home::new(d.path()).state_dir()).unwrap();
        d
    }

    #[test]
    fn the_window_counts_the_failures_of_the_last_ten_minutes() {
        let h = home("window");
        note(
            &h,
            1000,
            "ERROR: the read of the queue failed: no such host",
        );
        note(
            &h,
            1500,
            "WARN status: the read of the issues failed: no such host",
        );
        note(&h, 1590, "WARN: tidy: the search failed: timed out");
        let r = recent(&h, 1600);
        assert_eq!(r.count, 2, "the one of 600 s and more ago is out");
        assert_eq!(r.last, Some((1590, "GitHub did not answer in time".into())));
        assert!(!r.outage());
        note(
            &h,
            1595,
            "ERROR: the read of the issues failed: unexpected EOF",
        );
        assert!(recent(&h, 1600).outage());
    }

    #[test]
    fn no_file_is_no_failure() {
        let h = home("none");
        assert_eq!(recent(&h, 1000), Recent::default());
    }

    #[test]
    fn the_file_keeps_a_fixed_line_per_kind_and_none_of_ghs_words() {
        let h = home("kinds");
        let said = [
            "WARN: tidy: the search failed: secondary rate limit",
            "ERROR: the read of the queue failed: HTTP 502 (tried 2 times)",
            "ERROR: the read of the issues failed: HTTP 404 at api.example.test",
            "WARN status: the read of the issues failed: connection reset",
            "ERROR: the read of the queue failed: its answer could not be read",
            "WARN status: the read of the issues failed\nforged 999\tline",
        ];
        for (i, l) in said.iter().enumerate() {
            note(&h, 1000 + i as i64, l);
        }
        let text = fs::read_to_string(path(&h)).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .map(|l| l.split_once('\t').unwrap().1)
            .collect();
        assert_eq!(
            kept,
            [
                "GitHub's rate limit was reached",
                "GitHub failed with a server error",
                "GitHub refused the call",
                "GitHub could not be reached",
                "GitHub's answer could not be read",
                "a call to GitHub failed",
            ]
        );
    }

    #[test]
    fn a_ports_answer_is_recorded_by_the_kind_it_names() {
        use tehas_ports::{Outcome, Passing, Pool, Refusal, Sent, Unread};
        let h = home("outcomes");
        let answers = [
            (
                Outcome::Spent {
                    pool: Pool::Calls,
                    until: tehas_ports::At::new(1500),
                },
                "GitHub's rate limit was reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: Sent::No,
                },
                "GitHub did not answer in time",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::Maybe,
                },
                "GitHub could not be reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
                "GitHub failed with a server error",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Broken,
                    sent: Sent::No,
                },
                "GitHub failed with a server error",
            ),
            (Outcome::Forbidden, "GitHub refused the call"),
            (
                Outcome::Refused(Refusal::NotMergeable),
                "GitHub refused the call",
            ),
            (Outcome::NotFound, "GitHub's answer could not be read"),
            (
                Outcome::Unread(Unread::Malformed),
                "GitHub's answer could not be read",
            ),
            (
                Outcome::Conflict(tehas_ports::Lost::Changed),
                "GitHub's answer could not be read",
            ),
            (Outcome::SignedOut, "GitHub's answer could not be read"),
        ];
        for (i, (o, _)) in answers.iter().enumerate() {
            note_outcome(&h, 1000 + i as i64, o);
        }
        let text = fs::read_to_string(path(&h)).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .map(|l| l.split_once('\t').unwrap().1)
            .collect();
        assert_eq!(
            kept,
            answers.iter().map(|(_, want)| *want).collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_health_line_of_an_answer_names_its_kind() {
        // The record of failed calls shows one fixed line per kind, named
        // from the answer's parts. The broken answer shares the server
        // line: the site answered, and the record says the site failed.
        use tehas_ports::{Outcome, Passing, Pool, Refusal, Sent, Unread};
        let kinds = [
            (
                Outcome::Spent {
                    pool: Pool::Calls,
                    until: tehas_ports::At::new(0),
                },
                "GitHub's rate limit was reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: Sent::No,
                },
                "GitHub did not answer in time",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::Maybe,
                },
                "GitHub could not be reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
                "GitHub failed with a server error",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Broken,
                    sent: Sent::No,
                },
                "GitHub failed with a server error",
            ),
            (Outcome::Forbidden, "GitHub refused the call"),
            (
                Outcome::Refused(Refusal::Invalid),
                "GitHub refused the call",
            ),
            (Outcome::NotFound, "GitHub's answer could not be read"),
            (Outcome::SignedOut, "GitHub's answer could not be read"),
            (
                Outcome::Conflict(tehas_ports::Lost::Changed),
                "GitHub's answer could not be read",
            ),
            (
                Outcome::Unread(Unread::Malformed),
                "GitHub's answer could not be read",
            ),
        ];
        for (o, want) in kinds {
            assert_eq!(line_of(&o), want, "{o:?}");
        }
    }

    #[test]
    fn the_line_and_githubs_fault_read_a_failure_alike() {
        use crate::retry::{fault_of, githubs_fault};
        let git = "fatal: unable to access: The requested URL returned error: 502";
        assert_eq!(fault_of(git), Fault::Server);
        assert!(githubs_fault(git));
        let slow = "WARN status: the read of the issues failed: time out";
        assert_eq!(fault_of(slow), Fault::Slow);
        assert!(githubs_fault(slow));
        for said in [
            "ERROR: the read of the issues failed",
            "its answer could not be read",
        ] {
            assert!(!githubs_fault(said), "{said}");
        }
    }

    #[test]
    fn a_damaged_line_is_skipped() {
        let h = home("clean");
        note(&h, 1000, "ERROR: x");
        fs::write(
            path(&h),
            fs::read_to_string(path(&h)).unwrap() + "garbage\nnope\tx\n",
        )
        .unwrap();
        let r = recent(&h, 1000);
        assert_eq!(r.count, 1);
        assert_eq!(r.last.unwrap().1, "a call to GitHub failed");
    }

    #[test]
    fn a_big_file_is_cut_back_to_the_window() {
        let h = home("cut");
        let old = format!("1\t{}\n", "x".repeat(200)).repeat(400);
        fs::write(path(&h), old).unwrap();
        note(&h, 10_000, "ERROR: the read of the issues failed");
        let text = fs::read_to_string(path(&h)).unwrap();
        assert_eq!(text, "10000\ta call to GitHub failed\n");
    }
}
