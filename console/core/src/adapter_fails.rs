//! The calls to the adapter that failed lately, kept on the host so health
//! can name an outage: `state/adapter-failures`, one line
//! `<unix second>\t<line>` for each read the poll, `tehasbot status` or
//! `tehas tidy` could not make. The line is a fixed one in our words for the
//! kind of failure, named from the typed answer of the ports ([`line_of`]) or
//! by a caller that knows the kind ([`note_label`]), and never the site's
//! text: no words are read back into a class, and the program's own log
//! keeps the text.
//!
//! Writing is best effort: a record that cannot be written changes nothing in
//! the program that failed its call. The file is cut back to the lines of the
//! last `WINDOW` once it is over `KEEP_BYTES`.

use crate::home::{Home, State};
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
    Home::new(home).state(State::AdapterFailures)
}

/// The line the health check shows for a kind a ports answer names, read
/// from the answer's parts, never from its words. The classes are its own:
/// a missing item, a signed-out actor and a lost write are the request's
/// own, and the record shows them as an answer that could not be read; a
/// `Broken` answer takes the server line on purpose, though
/// `Outcome::sites_fault` calls it the request's own.
/// [`tehas_ports::Outcome::line`] is the report's line, which says more.
pub fn line_of(outcome: &tehas_ports::Outcome) -> &'static str {
    use tehas_ports::{Outcome, Passing};
    match outcome {
        Outcome::Spent { .. } => "the adapter's rate limit was reached",
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => "the adapter did not answer in time",
        Outcome::Unavailable {
            why: Passing::Unreachable,
            ..
        } => "the adapter could not be reached",
        Outcome::Unavailable { .. } => "the adapter failed with a server error",
        Outcome::Forbidden | Outcome::Refused(_) => "the adapter refused the call",
        _ => "the adapter's answer could not be read",
    }
}

/// Keep one failed call at `now` whose kind the caller already knows, named
/// as [`line_of`] names a kind: a read through the ports knows the class of
/// a failure without words, and records the class rather than class the line
/// it logs.
pub fn note_label(home: &Path, now: i64, label: &str) {
    append(home, now, label);
}

/// Keep one failed call at `now` whose kind the ports answer names, so the
/// record holds the class the adapter gave and not a class read back out of
/// the words the log line keeps.
pub fn note_outcome(home: &Path, now: i64, outcome: &tehas_ports::Outcome) {
    append(home, now, line_of(outcome));
}

/// [`note_outcome`], or the one line of a question the industry does not know
/// where the caller says that `outcome` was `unknown`.
pub fn note_read(home: &Path, now: i64, outcome: &tehas_ports::Outcome, unknown: bool) {
    match unknown {
        true => append(home, now, tehas_ports::UNKNOWN_QUERY),
        false => note_outcome(home, now, outcome),
    }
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
    /// One of them was a question the industry does not know: no outage, and
    /// no wait mends it.
    pub unknown_query: bool,
    /// The newest one: its second and its line.
    pub last: Option<(i64, String)>,
}

impl Recent {
    /// Whether there are enough of them to warn of: one alone, where the
    /// industry has to be updated.
    pub fn outage(&self) -> bool {
        self.unknown_query || self.count >= THRESHOLD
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
        r.unknown_query |= line == tehas_ports::UNKNOWN_QUERY;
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
        note_label(&h, 1000, "the adapter could not be reached");
        note_label(&h, 1500, "the adapter could not be reached");
        note_label(&h, 1590, "the adapter did not answer in time");
        let r = recent(&h, 1600);
        assert_eq!(r.count, 2, "the one of 600 s and more ago is out");
        assert_eq!(
            r.last,
            Some((1590, "the adapter did not answer in time".into()))
        );
        assert!(!r.outage());
        note_label(&h, 1595, "the adapter's answer could not be read");
        assert!(recent(&h, 1600).outage());
    }

    #[test]
    fn no_file_is_no_failure() {
        let h = home("none");
        assert_eq!(recent(&h, 1000), Recent::default());
    }

    /// The fixed line of each kind, as the record holds it.
    const KIND_LINES: [&str; 6] = [
        "the adapter's rate limit was reached",
        "the adapter failed with a server error",
        "the adapter refused the call",
        "the adapter could not be reached",
        "the adapter did not answer in time",
        "the adapter's answer could not be read",
    ];

    #[test]
    fn the_file_keeps_a_fixed_line_per_kind_and_no_words_of_the_failing_call() {
        let h = home("kinds");
        for (i, l) in KIND_LINES.iter().enumerate() {
            note_label(&h, 1000 + i as i64, l);
        }
        let text = fs::read_to_string(path(&h)).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .map(|l| l.split_once('\t').unwrap().1)
            .collect();
        assert_eq!(kept, KIND_LINES);
    }

    #[test]
    fn no_line_of_the_record_names_a_provider() {
        // Every kind reaches the record as one fixed line of 3.3's table,
        // whether the caller came through the ports or named the kind it
        // already knew: no line of the record names a provider.
        use tehas_ports::{Outcome, Passing, Pool, Refusal, Sent, Unread};
        let h = home("provider");
        for o in [
            Outcome::Spent {
                pool: Pool::Writes,
                until: tehas_ports::At::new(1000),
            },
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            },
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe,
            },
            Outcome::Forbidden,
            Outcome::Refused(Refusal::NotMergeable),
            Outcome::Unread(Unread::Malformed),
        ] {
            note_outcome(&h, 1000, &o);
        }
        for l in KIND_LINES {
            note_label(&h, 1001, l);
        }
        let text = fs::read_to_string(path(&h)).unwrap();
        let low = text.to_ascii_lowercase();
        assert!(!low.contains("github"), "{text}");
        assert!(!low.contains("gh "), "{text}");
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
                "the adapter's rate limit was reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: Sent::No,
                },
                "the adapter did not answer in time",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::Maybe,
                },
                "the adapter could not be reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
                "the adapter failed with a server error",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Broken,
                    sent: Sent::No,
                },
                "the adapter failed with a server error",
            ),
            (Outcome::Forbidden, "the adapter refused the call"),
            (
                Outcome::Refused(Refusal::NotMergeable),
                "the adapter refused the call",
            ),
            (Outcome::NotFound, "the adapter's answer could not be read"),
            (
                Outcome::Unread(Unread::Malformed),
                "the adapter's answer could not be read",
            ),
            (
                Outcome::Conflict(tehas_ports::Lost::Changed),
                "the adapter's answer could not be read",
            ),
            (Outcome::SignedOut, "the adapter's answer could not be read"),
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
                "the adapter's rate limit was reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: Sent::No,
                },
                "the adapter did not answer in time",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::Maybe,
                },
                "the adapter could not be reached",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
                "the adapter failed with a server error",
            ),
            (
                Outcome::Unavailable {
                    why: Passing::Broken,
                    sent: Sent::No,
                },
                "the adapter failed with a server error",
            ),
            (Outcome::Forbidden, "the adapter refused the call"),
            (
                Outcome::Refused(Refusal::Invalid),
                "the adapter refused the call",
            ),
            (Outcome::NotFound, "the adapter's answer could not be read"),
            (Outcome::SignedOut, "the adapter's answer could not be read"),
            (
                Outcome::Conflict(tehas_ports::Lost::Changed),
                "the adapter's answer could not be read",
            ),
            (
                Outcome::Unread(Unread::Malformed),
                "the adapter's answer could not be read",
            ),
        ];
        for (o, want) in kinds {
            assert_eq!(line_of(&o), want, "{o:?}");
        }
    }

    #[test]
    fn a_damaged_line_is_skipped() {
        let h = home("clean");
        note_label(&h, 1000, "the adapter refused the call");
        fs::write(
            path(&h),
            fs::read_to_string(path(&h)).unwrap() + "garbage\nnope\tx\n",
        )
        .unwrap();
        let r = recent(&h, 1000);
        assert_eq!(r.count, 1);
        assert_eq!(r.last.unwrap().1, "the adapter refused the call");
    }

    #[test]
    fn a_big_file_is_cut_back_to_the_window() {
        let h = home("cut");
        let old = format!("1\t{}\n", "x".repeat(200)).repeat(400);
        fs::write(path(&h), old).unwrap();
        note_label(&h, 10_000, "the adapter failed with a server error");
        let text = fs::read_to_string(path(&h)).unwrap();
        assert_eq!(text, "10000\tthe adapter failed with a server error\n");
    }
}
