//! A cycle whose last step of the end failed (#1726, part 5 of #823): which
//! step, whether the failure was on the code host's side, and the poll's
//! tries to finish it.
//!
//! The record is `state/cycles/<issue>.end-failed.json`, beside the cycle's
//! result. The cycle's report writes it, or removes the one an earlier cycle
//! left; the poll adds its tries; `tehas status` reads it. Whose fault a
//! failure was is never read out of what the failure said: the typed answer
//! of the ports decides it, in [`EndFault::of_outcome`]. A record made from
//! the words of the fixed list alone says whose fault none is, its sentence
//! names no side, and the poll finishes nothing on one.
//!
//! Only a push or a pull request that failed on the code host's side, as the host saw
//! it fail, is finished by the poll: at most `TRIES` tries, at least `APART`
//! seconds apart, within `WITHIN` seconds of the failure. The push and the pull
//! request of a cycle are its container's: a record of them made from the
//! cycle's own result is kept and shown, but the poll finishes nothing on it.
//! A handoff comment that failed is recorded, but the poll finishes nothing for
//! it: the pull request is open or there is no change to deliver.

use crate::carry::Row;
use crate::cycle_notes::Note;
use crate::home::Home;
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tehas_ports::Outcome;

/// A field of the type it is, or its default for one of another type.
fn or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Or<T> {
        It(T),
        Other(serde::de::IgnoredAny),
    }
    Ok(match Or::<T>::deserialize(d)? {
        Or::It(t) => t,
        Or::Other(_) => T::default(),
    })
}

/// The most tries the poll makes.
pub const TRIES: usize = 3;
/// The least time between two tries.
pub const APART: i64 = 600;
/// The time after the failure in which tries are made.
pub const WITHIN: i64 = 3600;
/// The longest `why` kept, in characters.
const WHY_MAX: usize = 200;

/// The steps of a cycle's end that leave the host: the push to the code
/// host and the two writes through the adapter.
pub const STEPS: [&str; 3] = ["push", "pr", "handoff"];

/// The record's key for whose fault the failed step was. 2.2 renamed it under
/// the carry law, as the public names were; the old word reads with notice.
const FAULT_KEY: Row = Row {
    old: "github",
    new: "adapter",
    kind: "state",
    note: "the end fault record's word for whose fault the failed step was",
};

/// The record of one cycle's failed end, as its file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndFault {
    pub issue: u64,
    pub attempt: u64,
    /// One of `STEPS`.
    pub step: String,
    /// Whether the failure was on the code host's side, as the typed answer
    /// of the ports told it, printed under [`FAULT_KEY`]'s word.
    #[serde(rename = "adapter")]
    pub github: bool,
    /// Whether the host saw the step fail, by a call of its own, rather than
    /// only the cycle's result saying so.
    #[serde(default, deserialize_with = "or_default")]
    pub host: bool,
    /// What gh or git said, in the words of a fixed list: never the agent's.
    #[serde(default, deserialize_with = "or_default")]
    pub why: String,
    /// When the cycle's end failed, in unix seconds.
    pub at: i64,
    /// When the poll tried to finish it.
    pub tries: Vec<i64>,
    /// Why the poll stopped trying; empty while it may still try.
    #[serde(default, deserialize_with = "or_default")]
    pub stopped: String,
    /// Whether the issue was told that the poll stopped trying.
    pub said: bool,
    /// What the last poll that would have tried waited for; empty when it
    /// waited for nothing.
    #[serde(default, deserialize_with = "or_default")]
    #[serde(skip_serializing_if = "String::is_empty")]
    pub waits: String,
}

/// What the poll does with a record now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Due {
    /// A try is due.
    Now,
    /// The next try is not before this second.
    At(i64),
    /// No try is made: why.
    Never(String),
}

/// The file of `issue` under a tehas home.
pub fn path(home: &Path, issue: u64) -> PathBuf {
    Home::new(home).cycle_note(issue, Note::EndFailed)
}

fn one_line(t: &str) -> String {
    let flat: String = t
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(WHY_MAX)
        .collect()
}

/// The words of a fixed list in what a failed call said: an HTTP status, the
/// words of a limit, a timeout or a connection error. Empty when it said none.
pub fn words(err: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;
    static WORDS: OnceLock<Regex> = OnceLock::new();
    let words = WORDS.get_or_init(|| {
        Regex::new(r"(?i)HTTP [0-9]{3}|returned error: [0-9]{3}|secondary rate limit|rate limit|timed? ?out|connection (reset|refused|closed)|could not resolve host|no such host|unexpected EOF")
            .expect("the list is a regex")
    });
    let found: Vec<&str> = err
        .lines()
        .flat_map(|l| words.find_iter(l).map(|m| m.as_str()))
        .collect();
    let mut kept: Vec<&str> = Vec::new();
    for w in found {
        if !kept.contains(&w) {
            kept.push(w);
        }
    }
    one_line(&kept.join(", "))
}

impl EndFault {
    /// A record of a step that failed at `at` with what it said, of the
    /// fixed list only. Whose fault the failure was is not read out of
    /// those words: [`EndFault::of_outcome`] alone can say it, from the
    /// typed answer of the ports. A record made here says none.
    pub fn new(issue: u64, attempt: u64, step: &str, err: &str, at: i64) -> EndFault {
        EndFault {
            issue,
            attempt,
            step: step.to_string(),
            github: false,
            host: false,
            why: words(err),
            at,
            tries: Vec::new(),
            stopped: String::new(),
            said: false,
            waits: String::new(),
        }
    }

    /// A record of a step whose write of the ports the site answered with
    /// `answer`. The site was at fault when it gave no answer in time, could
    /// not be reached, failed itself or had spent the budget; a refusal, a
    /// missing item or a forbidden write is the request's own. Its `why` is
    /// the answer's fixed line, never the site's text.
    pub fn of_outcome(issue: u64, attempt: u64, step: &str, answer: &Outcome, at: i64) -> EndFault {
        EndFault {
            github: answer.sites_fault(),
            why: answer.line().to_string(),
            ..EndFault::new(issue, attempt, step, "", at)
        }
    }

    /// The file's text.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// A record from the file's text; None for anything else. `host`, `why`,
    /// `stopped` and `waits` of another type, or missing, read as false and empty, as
    /// a record written before them does. One printed before 2.2 holds whose
    /// fault it was under [`FAULT_KEY`]'s old word: it reads with the row's
    /// notice, the new word winning when both stand.
    pub fn from_json(text: &str) -> Option<EndFault> {
        let r = match serde_json::from_str::<EndFault>(text) {
            Ok(r) => r,
            Err(_) => {
                // The parse ignores the old word: it fails without the new.
                let mut v: serde_json::Value = serde_json::from_str(text).ok()?;
                let fields = v.as_object_mut()?;
                let old = fields.remove(FAULT_KEY.old)?;
                fields.insert(FAULT_KEY.new.into(), old);
                let r: EndFault = serde_json::from_value(v).ok()?;
                eprintln!("{}", FAULT_KEY.notice());
                r
            }
        };
        (STEPS.contains(&r.step.as_str()) && r.issue > 0 && r.attempt > 0).then(|| EndFault {
            why: one_line(&r.why),
            stopped: one_line(&r.stopped),
            waits: one_line(&r.waits),
            ..r
        })
    }

    /// The step in a person's words.
    pub fn step_words(&self) -> &'static str {
        match self.step.as_str() {
            "push" => "push",
            "pr" => "pull request",
            _ => "handoff comment",
        }
    }

    /// The failure in a person's words: `its push failed on the code host's
    /// side (HTTP 502)`. Where the host did not see the step fail the
    /// sentence names no side: the host cannot tell whose fault it was.
    pub fn failure(&self) -> String {
        let why = if self.why.is_empty() {
            String::new()
        } else {
            format!(" ({})", crate::text::disarm(&self.why))
        };
        if !self.host {
            return format!("its {} failed{why}", self.step_words());
        }
        let whose = if self.github {
            "on the code host's side"
        } else {
            "by a fault of the request itself"
        };
        format!("its {} failed {whose}{why}", self.step_words())
    }

    /// Whether a try is due at `now`, and when the next one is.
    pub fn due(&self, now: i64) -> Due {
        if !self.stopped.is_empty() {
            return Due::Never(self.stopped.clone());
        }
        // Whether the host saw the step fail is asked first: a step it did
        // not see tells nothing of whose fault the failure was.
        if !self.host {
            return Due::Never(format!(
                "the host did not see the step fail, so only {} finishes it",
                crate::label_pins::FINISH
            ));
        }
        if !self.github {
            return Due::Never(format!(
                "the failure was the request's own, not the code host's, so only {} finishes it",
                crate::label_pins::FINISH
            ));
        }
        if self.step == "handoff" {
            return Due::Never("a handoff comment that failed leaves nothing to finish".into());
        }
        if self.tries.len() >= TRIES {
            return Due::Never(format!("{TRIES} tries failed"));
        }
        let next = self.tries.last().map_or(self.at, |t| t + APART);
        if next > self.at + WITHIN || now > self.at + WITHIN {
            let waited = match self.waits.is_empty() {
                true => String::new(),
                false => format!(", and when a poll last looked it waited: {}", self.waits),
            };
            return Due::Never(format!("the hour after the failure is over{waited}"));
        }
        if now >= next {
            Due::Now
        } else {
            Due::At(next)
        }
    }
}

/// The record of `issue`, when there is one that reads.
pub fn read(home: &Path, issue: u64) -> Option<EndFault> {
    let p = path(home, issue);
    if fs::symlink_metadata(&p).ok()?.file_type().is_symlink() {
        return None;
    }
    EndFault::from_json(&fs::read_to_string(p).ok()?).filter(|r| r.issue == issue)
}

/// Every record that reads, by issue.
pub fn all(home: &Path) -> Vec<EndFault> {
    let mut out: Vec<EndFault> = fs::read_dir(Home::new(home).cycles_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n: u64 = name.strip_suffix(".end-failed.json")?.parse().ok()?;
            read(home, n)
        })
        .collect();
    out.sort_by_key(|r| r.issue);
    out
}

/// Write the record, through a new file and a rename. The error says which
/// of the three failed and why, so a full disk reads apart from a permission.
pub fn write(home: &Path, r: &EndFault) -> Result<(), String> {
    let p = path(home, r.issue);
    let new = p.with_extension("json.new");
    let dir = p.parent().unwrap_or(home);
    let done = fs::create_dir_all(dir)
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))
        .and_then(|()| {
            fs::write(&new, format!("{}\n", r.to_json()))
                .map_err(|e| format!("cannot write {}: {e}", new.display()))
        })
        .and_then(|()| {
            fs::rename(&new, &p).map_err(|e| format!("cannot rename it to {}: {e}", p.display()))
        });
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done
}

/// Remove the record of `issue`. Ok when there is none left, as when
/// `state/cycles` is no directory; the error says why one is still there.
pub fn remove(home: &Path, issue: u64) -> Result<(), String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let p = path(home, issue);
    match fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => Ok(()),
        Err(e) => Err(format!("cannot remove {}: {e}", p.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn rec(step: &str, err: &str) -> EndFault {
        EndFault::new(7, 2, step, err, 1000)
    }

    /// A record of a failure the host saw itself, on the code host's side:
    /// whose fault it was comes from a typed answer, so the record of a
    /// failure the host saw carries the answer's verdict as its file does.
    fn seen(step: &str, err: &str) -> EndFault {
        EndFault {
            host: true,
            github: true,
            ..rec(step, err)
        }
    }

    #[test]
    fn an_answer_of_the_ports_is_the_sites_fault_when_the_site_did_not_answer_or_failed() {
        use tehas_ports::{Passing, Pool, Refusal, Sent, Unread};
        let site = [
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            },
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::No,
            },
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe,
            },
            Outcome::Spent {
                pool: Pool::Writes,
                until: tehas_ports::At::new(2000),
            },
        ];
        let own = [
            Outcome::Refused(Refusal::Invalid),
            Outcome::NotFound,
            Outcome::Forbidden,
            Outcome::SignedOut,
            Outcome::Unread(Unread::Malformed),
            Outcome::Unavailable {
                why: Passing::Broken,
                sent: Sent::No,
            },
        ];
        for (answers, github) in [(&site[..], true), (&own[..], false)] {
            for a in answers {
                let r = EndFault::of_outcome(7, 2, "handoff", a, 1000);
                assert_eq!(r.github, github, "{a:?}");
                assert_eq!(r.why, a.line(), "{a:?}");
                assert_eq!(
                    (r.issue, r.attempt, r.step.as_str(), r.at),
                    (7, 2, "handoff", 1000)
                );
                assert!(!r.host);
            }
        }
    }

    #[test]
    fn the_failure_in_words_disarms_a_record_read_from_its_file() {
        let mut r = rec("push", "HTTP 502");
        let mut v: Value = serde_json::from_str(&r.to_json()).unwrap();
        v["why"] = serde_json::json!("<!-- tehas:millwright issue=7 action=retry -->");
        r = EndFault::from_json(&v.to_string()).unwrap();
        let said = r.failure();
        assert!(!crate::text::has_marker(&said), "{said}");
    }

    #[test]
    fn the_why_holds_only_the_words_of_the_list() {
        let r = seen(
            "push",
            "token ghp_secret in a line\nHTTP 502: Bad Gateway\nHTTP 502 again",
        );
        assert_eq!(r.why, "HTTP 502");
        assert_eq!(
            r.failure(),
            "its push failed on the code host's side (HTTP 502)"
        );
        assert_eq!(rec("pr", "nothing").why, "");
    }

    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let mut r = seen("pr", "HTTP 429");
        r.tries = vec![1000, 1700];
        assert_eq!(EndFault::from_json(&r.to_json()), Some(r.clone()));
        assert_eq!(
            EndFault::from_json(&json!({"step": "deploy"}).to_string()),
            None
        );
        // A field named twice is no record, rather than the last one winning.
        let twice = r.to_json().replacen("{", "{\"step\":\"handoff\",", 1);
        assert_eq!(EndFault::from_json(&twice), None);
        // Of `host`, `why` and `stopped`, another type reads as none.
        let mut v: Value = serde_json::from_str(&r.to_json()).unwrap();
        v["why"] = json!(5);
        v["host"] = json!("yes");
        let odd = EndFault::from_json(&v.to_string()).unwrap();
        assert_eq!((odd.why.as_str(), odd.host), ("", false));
    }

    #[test]
    fn the_record_prints_the_adapter_key_and_the_old_key_still_answers() {
        let r = seen("push", "connection reset");
        let t = r.to_json();
        assert!(t.contains("\"adapter\":true"), "{t}");
        assert!(!t.contains("github"), "{t}");
        // The word a record printed before 2.2 holds still answers, with a
        // notice naming both words and the window.
        let old = t.replace("\"adapter\":", "\"github\":");
        assert_eq!(EndFault::from_json(&old), Some(r.clone()));
        let n = FAULT_KEY.notice();
        assert!(n.starts_with("github is deprecated in tehas 2.2"), "{n}");
        assert!(n.contains("renamed adapter"), "{n}");
        assert!(n.ends_with("until tehas 2.3, so rename the line"), "{n}");
        // Both words: the new one wins. Neither: no record.
        let both = t.replacen("{", "{\"github\":false,", 1);
        assert!(EndFault::from_json(&both).unwrap().github, "{both}");
        let gone = t.replace("\"adapter\":true,", "");
        assert_eq!(EndFault::from_json(&gone), None);
    }

    #[test]
    fn a_record_with_a_damaged_attempt_tries_or_said_does_not_read() {
        let good: Value = serde_json::from_str(&seen("push", "HTTP 502").to_json()).unwrap();
        for (field, bad) in [
            ("attempt", json!(0)),
            ("attempt", json!("1")),
            ("attempt", Value::Null),
            ("tries", json!(["x"])),
            ("tries", json!([1000, {"at": 1600}])),
            ("tries", json!("1000")),
            ("tries", Value::Null),
            ("said", json!("false")),
            ("said", Value::Null),
        ] {
            let mut v = good.clone();
            v[field] = bad.clone();
            assert_eq!(EndFault::from_json(&v.to_string()), None, "{field}: {bad}");
            v.as_object_mut().unwrap().remove(field);
            assert_eq!(EndFault::from_json(&v.to_string()), None, "{field} missing");
        }
    }

    #[test]
    fn tries_are_three_at_most_ten_minutes_apart_within_the_hour() {
        let mut r = seen("push", "HTTP 502");
        assert_eq!(r.due(1001), Due::Now);
        r.tries.push(1001);
        assert_eq!(r.due(1300), Due::At(1601));
        assert_eq!(r.due(1601), Due::Now);
        r.tries.push(1601);
        r.tries.push(2201);
        assert_eq!(r.due(9000), Due::Never("3 tries failed".into()));
        let mut late = seen("push", "HTTP 502");
        late.tries.push(4001);
        assert_eq!(
            late.due(4601),
            Due::Never("the hour after the failure is over".into())
        );
        assert!(matches!(seen("push", "HTTP 502").due(4601), Due::Never(_)));
    }

    #[test]
    fn a_failure_only_the_cycles_result_names_is_never_tried() {
        let mut r = rec("push", "HTTP 502");
        r.github = true;
        assert!(r.github);
        assert_eq!(
            r.due(1001),
            Due::Never(
                "the host did not see the step fail, so only tehas:finish finishes it".into()
            )
        );
        assert!(matches!(rec("pr", "HTTP 503").due(1001), Due::Never(_)));
        // A record written before the field reads as one the host did not see.
        let mut v: Value = serde_json::from_str(&seen("push", "HTTP 502").to_json()).unwrap();
        v.as_object_mut().unwrap().remove("host");
        assert!(!EndFault::from_json(&v.to_string()).unwrap().host);
    }

    /// A record as the cycle's report of a failed end makes it, from the
    /// words of the result alone: the host did not see the step fail, so the
    /// sentence names no side and nothing is tried on it.
    #[test]
    fn the_sentence_of_a_record_the_host_did_not_see_names_no_side() {
        let r = EndFault::new(
            7,
            2,
            "push",
            "git push failed: The requested URL returned error: 502",
            1000,
        );
        assert_eq!(r.failure(), "its push failed (returned error: 502)");
        assert_eq!(
            r.due(1001),
            Due::Never(
                "the host did not see the step fail, so only tehas:finish finishes it".into()
            )
        );
    }

    /// A handoff the site refused: the host made that write and saw the
    /// refusal, so the sentence still says the request's own.
    #[test]
    fn a_handoff_the_site_refused_still_says_the_requests_own() {
        use tehas_ports::{Outcome, Refusal};
        let r = EndFault {
            host: true,
            ..EndFault::of_outcome(7, 2, "handoff", &Outcome::Refused(Refusal::Invalid), 1000)
        };
        assert_eq!(
            r.failure(),
            "its handoff comment failed by a fault of the request itself (refused: an input is not valid)"
        );
        assert_eq!(
            r.due(1001),
            Due::Never(
                "the failure was the request's own, not the code host's, so only tehas:finish finishes it"
                    .into()
            )
        );
    }

    #[test]
    fn nothing_but_githubs_push_or_pull_request_is_tried() {
        assert!(matches!(rec("pr", "HTTP 422").due(1001), Due::Never(_)));
        assert!(matches!(
            rec("handoff", "HTTP 502").due(1001),
            Due::Never(_)
        ));
        let mut r = rec("pr", "HTTP 502");
        r.stopped = "its finish was refused".into();
        assert_eq!(r.due(1001), Due::Never("its finish was refused".into()));
    }

    #[test]
    fn the_file_is_written_listed_and_removed() {
        let dir = crate::testdir::TestDir::new("end-fault");
        let home = dir.path();
        let r = rec("push", "HTTP 502");
        assert_eq!(write(home, &r), Ok(()));
        assert_eq!(read(home, 7), Some(r.clone()));
        assert_eq!(all(home), vec![r]);
        assert_eq!(remove(home, 7), Ok(()));
        assert_eq!(remove(home, 7), Ok(()));
        assert_eq!(read(home, 7), None);
    }

    #[test]
    fn a_record_that_cannot_be_written_or_removed_says_why() {
        let dir = crate::testdir::TestDir::new("end-fault-blocked");
        let home = dir.path();
        // A directory where the record goes: no rename lands on it and no
        // remove takes it, whoever runs the test.
        fs::create_dir_all(path(home, 7).join("x")).unwrap();
        let why = write(home, &rec("push", "HTTP 502")).unwrap_err();
        assert!(why.starts_with("cannot rename it to "), "{why}");
        assert!(why.contains("7.end-failed.json: "), "{why}");
        assert!(!path(home, 7).with_extension("json.new").exists());
        let why = remove(home, 7).unwrap_err();
        assert!(why.starts_with("cannot remove "), "{why}");
    }

    #[test]
    fn no_record_is_left_where_state_cycles_is_no_directory() {
        let dir = crate::testdir::TestDir::new("end-fault-no-dir");
        let home = dir.path();
        fs::create_dir_all(Home::new(home).state_dir()).unwrap();
        fs::write(Home::new(home).cycles_dir(), "").unwrap();
        assert_eq!(remove(home, 7), Ok(()));
        assert!(write(home, &rec("push", "HTTP 502")).is_err());
    }
}
