//! Every refusal of the read interface, in the one shape of RFC 9457. A reader
//! decides by the status and the kind. The sentence is for a person, and
//! api/openapi.yaml has the same list.

use crate::error::{Absent, ArgumentFault, Fault, ReadError, SourceFile};
use serde::Serialize;
use tehas_core::read_keys::{self, Right};
use tehas_core::time::iso;

/// What stands in `parameter` for a name that the route does not know. The
/// name itself is the client's text, which could be a key.
pub const UNKNOWN: &str = "unknown";

/// What is missing or cannot be read, never by its address on the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Live,
    Runs,
    Logs,
    Keys,
    ReadLog,
}

impl Source {
    pub const fn word(self) -> &'static str {
        match self {
            Source::Live => "live",
            Source::Runs => "runs",
            Source::Logs => "logs",
            Source::Keys => "keys",
            Source::ReadLog => "read-log",
        }
    }
}

impl From<&SourceFile> for Source {
    fn from(file: &SourceFile) -> Source {
        match file {
            SourceFile::Live(_) => Source::Live,
            SourceFile::Runs | SourceFile::Counts => Source::Runs,
            SourceFile::Log(_) | SourceFile::RunLog(_) | SourceFile::LogDir => Source::Logs,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    BadRequest,
    BadParameter(&'static str),
    OldMarker {
        days: i64,
    },
    PastEnd {
        size: u64,
    },
    NoKey,
    /// In seconds since 1970.
    KeyEnded {
        ended: i64,
    },
    NoRight(Right),
    Browser,
    NoRoute,
    NoRun {
        days: i64,
    },
    NoLog {
        logs: Vec<&'static str>,
    },
    NoStop {
        days: i64,
    },
    Method,
    Slow,
    LogTooLarge,
    TooMany,
    HeadTooLarge,
    NoSource(Source),
    Busy,
}

/// The body of a refusal.
#[derive(Serialize, Default)]
struct Problem {
    #[serde(rename = "type")]
    urn: String,
    title: &'static str,
    status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    parameter: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    days: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    right: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    logs: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'static str>,
}

impl Refusal {
    /// The status, the kind and the sentence.
    const fn says(&self) -> (u16, &'static str, &'static str) {
        match self {
            Refusal::BadRequest => (
                400,
                "bad-request",
                "The request could not be read, or has a body.",
            ),
            Refusal::BadParameter(_) => (
                400,
                "bad-parameter",
                "A parameter is unknown, given twice or out of range.",
            ),
            Refusal::OldMarker { .. } => (
                400,
                "old-marker",
                "The run named by before is not kept. Start the list again.",
            ),
            Refusal::PastEnd { .. } => (400, "past-end", "The offset is past the end of the log."),
            Refusal::NoKey => (401, "no-key", "This needs a key of the read interface."),
            Refusal::KeyEnded { .. } => (401, "key-ended", "This key has passed its end date."),
            Refusal::NoRight(_) => (403, "no-right", "This key has not the right to read this."),
            Refusal::Browser => (403, "browser", "Web pages cannot read a factory."),
            Refusal::NoRoute => (404, "no-route", "There is nothing at this address."),
            Refusal::NoRun { .. } => (
                404,
                "no-run",
                "No run with this id is kept. A running cycle's id ends with the cycle.",
            ),
            Refusal::NoLog { .. } => (404, "no-log", "This run has no such log."),
            Refusal::NoStop { .. } => (
                404,
                "no-stop",
                "This issue has no stopped run that is kept.",
            ),
            Refusal::Method => (405, "method", "This interface only answers GET."),
            Refusal::Slow => (408, "slow", "The request took too long."),
            Refusal::LogTooLarge => (413, "log-too-large", "This log is too large to serve."),
            Refusal::TooMany => (429, "too-many", "This key has too many requests open."),
            Refusal::HeadTooLarge => (
                431,
                "head-too-large",
                "The request's headers are too large.",
            ),
            Refusal::NoSource(_) => (
                503,
                "no-source",
                "The factory's file with this answer is missing or cannot be read.",
            ),
            Refusal::Busy => (
                503,
                "busy",
                "The factory is busy. Try again in a few seconds.",
            ),
        }
    }

    pub const fn status(&self) -> u16 {
        self.says().0
    }

    /// The last word of `type`, and what a log may say of the refusal.
    pub const fn kind(&self) -> &'static str {
        self.says().1
    }

    /// The headers that go with this refusal alone.
    pub const fn headers(&self) -> &'static [(&'static str, &'static str)] {
        match self {
            Refusal::Method => &[("Allow", "GET")],
            Refusal::NoKey | Refusal::KeyEnded { .. } => &[("WWW-Authenticate", "Bearer")],
            Refusal::TooMany | Refusal::Busy => &[("Retry-After", "5")],
            _ => &[],
        }
    }

    pub fn body(&self) -> Vec<u8> {
        let (status, kind, title) = self.says();
        let mut problem = Problem {
            urn: format!("urn:tehas:factory:{kind}"),
            title,
            status,
            ..Problem::default()
        };
        match self {
            Refusal::BadParameter(name) => problem.parameter = Some(name),
            Refusal::OldMarker { days } | Refusal::NoRun { days } | Refusal::NoStop { days } => {
                problem.days = Some(*days)
            }
            Refusal::PastEnd { size } => problem.size = Some(*size),
            Refusal::KeyEnded { ended } => problem.ended = Some(iso(*ended)),
            Refusal::NoRight(right) => problem.right = Some(right.word()),
            Refusal::NoLog { logs } => problem.logs = Some(logs.clone()),
            Refusal::NoSource(source) => problem.source = Some(source.word()),
            _ => {}
        }
        serde_json::to_vec(&problem).expect("a refusal serialises")
    }
}

impl From<read_keys::Refusal> for Refusal {
    fn from(why: read_keys::Refusal) -> Refusal {
        match why {
            read_keys::Refusal::NoSource => Refusal::NoSource(Source::Keys),
            read_keys::Refusal::NoKey => Refusal::NoKey,
            read_keys::Refusal::Ended { ends, .. } => Refusal::KeyEnded { ended: ends },
            read_keys::Refusal::NoRight(right) => Refusal::NoRight(right),
        }
    }
}

/// By the kind alone. The words of a [`ReadError`] are MCP's, and some hold a
/// value of the file that did not fit.
impl From<ReadError> for Refusal {
    fn from(why: ReadError) -> Refusal {
        match why {
            ReadError::Argument(bad) => match bad.fault {
                ArgumentFault::Value(name) => Refusal::BadParameter(name),
                ArgumentFault::Unknown(_) => Refusal::BadParameter(UNKNOWN),
                ArgumentFault::NotObject | ArgumentFault::Choice(_) => Refusal::BadRequest,
            },
            ReadError::Absent(what) => match what {
                Absent::Run { days, .. } => Refusal::NoRun { days },
                Absent::Before { days } => Refusal::OldMarker { days },
                Absent::Stop { days, .. } => Refusal::NoStop { days },
                Absent::Log { logs, .. } => Refusal::NoLog { logs },
                // No route tells an issue's story or takes a log by its issue.
                Absent::Story { .. } | Absent::Cycle { .. } => Refusal::NoRoute,
            },
            ReadError::Unsure { source, .. } => Refusal::NoSource(Source::from(&source.file)),
            ReadError::PastEnd { size } => Refusal::PastEnd { size },
            ReadError::Busy => Refusal::Busy,
            ReadError::OtherGrouping { .. } | ReadError::Unplaced => {
                Refusal::NoSource(Source::Runs)
            }
            ReadError::Source(bad) => match (&bad.file, &bad.fault) {
                (SourceFile::RunLog(_), Fault::TooLarge | Fault::TooManyLines) => {
                    Refusal::LogTooLarge
                }
                (file, _) => Refusal::NoSource(Source::from(file)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The harm: a reader takes a log that is never served for one that a later
    /// try may give.
    #[test]
    fn a_log_over_either_bound_is_too_large_and_no_fault_of_the_source() {
        let of = |file: SourceFile, fault| Refusal::from(file.bad(fault));
        for fault in [Fault::TooLarge, Fault::TooManyLines] {
            assert_eq!(
                of(SourceFile::RunLog("err"), fault.clone()),
                Refusal::LogTooLarge
            );
            assert_eq!(of(SourceFile::Runs, fault), Refusal::NoSource(Source::Runs));
        }
    }
}
