//! What is said of the read interface's requests and what is kept of them
//! (docs/specs/2026-12-24-read-interface.md, "The access log").
//!
//! The server in the container has no file of its own. It says each log that it
//! is about to give, and once a minute the counts of all else, as lines of
//! [`Told`] on its standard output. `tehasbot read serve` on the host writes
//! them down and answers a log with [`Kept`] on the server's standard input.
//!
//! Every word here is one of a fixed list or of a checked form. So no text of a
//! client can stand in a line, and none of a server that was taken over.

use serde::de::{Deserializer, Error};
use serde::{Deserialize, Serialize};

use crate::read_keys::is_id;

/// The longest line that either side reads.
pub const LINE_MOST: usize = 512;

/// The day of a time, both since 1970.
pub fn day_of(t: i64) -> i64 {
    t.div_euclid(86_400)
}

/// A word of a fixed list, or none.
macro_rules! words {
    ($(#[$doc:meta])* $name:ident: $($word:literal)*) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
        pub struct $name(&'static str);

        impl $name {
            pub const ALL: &'static [&'static str] = &[$($word),*];

            pub fn of(word: &str) -> Option<$name> {
                Self::ALL.iter().find(|w| **w == word).map(|w| $name(w))
            }

            pub fn word(self) -> &'static str {
                self.0
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(from: D) -> Result<$name, D::Error> {
                $name::of(&String::deserialize(from)?).ok_or(D::Error::custom("no word of the list"))
            }
        }
    };
}

words! {
    /// A route by its name in api/openapi.yaml, never the address that was asked
    /// for.
    RouteWord:
    "read-status" "read-issues" "read-endings" "read-events" "read-decisions" "read-runs"
    "read-run" "read-stop" "read-log"
}

words! {
    /// The kind of a refusal.
    Kind:
    "bad-request" "bad-parameter" "old-marker" "past-end" "no-key" "key-ended" "no-right"
    "browser" "no-route" "no-run" "no-log" "no-stop" "method" "slow" "log-too-large"
    "too-many" "head-too-large" "no-source" "busy"
}

words! {
    /// A log of a run.
    LogWord:
    "transcript" "err" "preflight" "console" "result" "dispatch" "progress"
}

/// A text of a checked form.
macro_rules! checked {
    ($(#[$doc:meta])* $name:ident, $is:path) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn of(text: &str) -> Option<$name> {
                $is(text).then(|| $name(text.to_string()))
            }

            pub fn text(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = &'static str;

            fn try_from(text: String) -> Result<$name, Self::Error> {
                $name::of(&text).ok_or("not of its form")
            }
        }

        impl From<$name> for String {
            fn from(checked: $name) -> String {
                checked.0
            }
        }
    };
}

checked! {
    /// The id of a key, which is no secret.
    KeyId, is_id
}

checked! {
    /// The id of a run or of a running cycle.
    RunId, is_run
}

/// `work-<issue>-<second>` or `plan-<issue>-<second>`.
fn is_run(text: &str) -> bool {
    let digits = |part: Option<&str>, least: usize, most: usize| {
        part.is_some_and(|p| {
            (least..=most).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())
        })
    };
    let mut parts = text.split('-');
    let mut issue = None;
    matches!(parts.next(), Some("work" | "plan"))
        && digits(parts.next().inspect(|p| issue = Some(*p)), 1, 9)
        && issue.is_some_and(|p| !p.starts_with('0'))
        && digits(parts.next(), 9, 11)
        && parts.next().is_none()
}

/// What requests have in common that are counted as one.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    /// The key, once its secret was right. An ended one has it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<KeyId>,
    /// None for a refusal before the address was looked at, or of no route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<RouteWord>,
    /// The run whose log was found, and which log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<(RunId, LogWord)>,
    pub status: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<Kind>,
}

/// A line of the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Told {
    /// A log is about to be given. The answer waits for the [`Kept`] of `n`.
    Read {
        n: u64,
        key: KeyId,
        run: RunId,
        file: LogWord,
    },
    /// So many requests of the last minute, and the longest in milliseconds.
    Count {
        seen: Seen,
        count: u64,
        longest: u64,
    },
    /// So many connections of the last minute were closed with no answer.
    Closed { count: u64 },
}

/// The host's word on [`Told::Read`]: whether it is on the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub n: u64,
    pub kept: bool,
}

/// `what` as a line with its end.
pub fn line_of(what: &impl Serialize) -> Vec<u8> {
    let mut line = serde_json::to_vec(what).expect("a line serialises");
    line.push(b'\n');
    line
}

/// First and last time, and how often.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    #[serde(with = "as_iso")]
    pub first: i64,
    #[serde(with = "as_iso")]
    pub last: i64,
    pub count: u64,
}

impl Span {
    pub fn once(now: i64) -> Span {
        Span {
            first: now,
            last: now,
            count: 1,
        }
    }

    pub fn join(&mut self, other: Span) {
        self.first = self.first.min(other.first);
        self.last = self.last.max(other.last);
        self.count = self.count.saturating_add(other.count);
    }
}

/// A line of the kept log. A file is of one day, or of one key when its days
/// were shrunk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Line {
    /// A key read a log of a run. Without a file: it read some log of it.
    Read {
        key: KeyId,
        run: RunId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<LogWord>,
        #[serde(flatten)]
        span: Span,
    },
    /// A key read more logs, which no line lists.
    More {
        key: KeyId,
        #[serde(flatten)]
        span: Span,
    },
    /// Answers of the other routes to a key.
    Route {
        key: KeyId,
        route: RouteWord,
        count: u64,
    },
    /// Refusals of a key.
    Refused { key: KeyId, kind: Kind, count: u64 },
    /// Refusals without a good key.
    Stranger { kind: Kind, count: u64 },
    /// Connections that were closed with no answer.
    Closed { count: u64 },
}

impl Line {
    /// The key that it tells of.
    pub fn key(&self) -> Option<&KeyId> {
        match self {
            Line::Read { key, .. }
            | Line::More { key, .. }
            | Line::Route { key, .. }
            | Line::Refused { key, .. } => Some(key),
            Line::Stranger { .. } | Line::Closed { .. } => None,
        }
    }
}

mod as_iso {
    use crate::time::{from_iso, iso};
    use serde::{de::Error, Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(t: &i64, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&iso(*t))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
        from_iso(&String::deserialize(from)?).ok_or(D::Error::custom("no time"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Option<Told> {
        serde_json::from_str(line).ok()
    }

    /// The harm: a server that was taken over writes a text of its own into the
    /// kept log, or a forged line.
    #[test]
    fn a_line_with_any_word_of_no_list_is_none() {
        let good = r#"{"read":{"n":1,"key":"0a1b2c3d","run":"work-7-1792485967","file":"err"}}"#;
        assert!(read(good).is_some());
        for (was, is) in [
            ("0a1b2c3d", "0a1b2c3"),
            ("0a1b2c3d", "0A1B2C3D"),
            ("0a1b2c3d", "0a1b2c\\n"),
            ("work-7-", "walk-7-"),
            ("work-7-", "work-07-"),
            ("work-7-", "work--"),
            ("work-7-", "work-7-1-"),
            ("1792485967", "17924859x7"),
            ("1792485967", "17"),
            ("1792485967", "1792485967\\n"),
            ("err", "error"),
            ("\"n\"", "\"m\""),
            ("\"n\":1", "\"n\":1,\"x\":2"),
            ("\"n\":1", "\"n\":-1"),
        ] {
            let line = good.replace(was, is);
            assert_ne!(line, good);
            assert_eq!(read(&line), None, "{line}");
        }
        let count =
            r#"{"count":{"seen":{"route":"read-runs","status":200},"count":2,"longest":9}}"#;
        assert!(read(count).is_some());
        for (was, is) in [
            ("read-runs", "/v1/runs/work-7-1792485967"),
            ("\"status\"", "\"refused\":\"no\",\"status\""),
            ("\"status\"", "\"path\":\"/x\",\"status\""),
        ] {
            assert_eq!(read(&count.replace(was, is)), None, "{is}");
        }
    }

    #[test]
    fn a_line_reads_back_as_it_was_and_is_short() {
        let key = KeyId::of("0a1b2c3d").unwrap();
        let run = RunId::of("work-999999999-17924859670").unwrap();
        let file = LogWord::of("transcript").unwrap();
        let told = Told::Count {
            seen: Seen {
                key: Some(key.clone()),
                route: RouteWord::of("read-log"),
                log: Some((run.clone(), file)),
                status: u16::MAX,
                refused: Kind::of("head-too-large"),
            },
            count: u64::MAX,
            longest: u64::MAX,
        };
        let line = line_of(&told);
        assert!(line.len() <= LINE_MOST, "{}", line.len());
        assert_eq!(serde_json::from_slice::<Told>(&line).unwrap(), told);
        let kept = Line::Read {
            key,
            run,
            file: Some(file),
            span: Span::once(1_800_000_000),
        };
        let line = line_of(&kept);
        assert_eq!(serde_json::from_slice::<Line>(&line).unwrap(), kept);
        assert_eq!(
            String::from_utf8(line).unwrap(),
            "{\"what\":\"read\",\"key\":\"0a1b2c3d\",\"run\":\"work-999999999-17924859670\",\
             \"file\":\"transcript\",\"first\":\"2027-01-15T08:00:00Z\",\
             \"last\":\"2027-01-15T08:00:00Z\",\"count\":1}\n"
        );
    }
}
