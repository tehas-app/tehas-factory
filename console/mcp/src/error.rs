//! Why a read gives no answer, by kind.
//!
//! The functions behind the tools answer with these, so a caller decides by
//! the type and never by the words. The sentences are MCP's, each written
//! once: here, but for the rule of an argument, which the reader of that
//! argument words (`BadArgument`).

use std::fmt;

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The caller asked in a way the read does not take.
    Argument(BadArgument),
    /// What was asked for is not there. Every file that would hold it was read.
    Absent(Absent),
    /// What was asked for was not found, and `source`, which could hold it,
    /// was not read to its end. MCP says the sentence of `Absent` alone.
    Unsure { absent: Absent, source: BadSource },
    /// The offset is past the end of the masked log, which has `size` bytes.
    PastEnd { size: u64 },
    /// Every place to send a log is taken.
    Busy,
    /// The counts are written by `has` and cannot be given by `asked`.
    OtherGrouping { has: String, asked: &'static str },
    /// A run without the kind and issue its logs are found by, as
    /// `factory_log` says it: the same cause as `Fault::Unplaced`, which is
    /// the sentence of `factory_search`.
    Unplaced,
    /// A file of the factory does not give the answer.
    Source(BadSource),
}

/// What is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Absent {
    /// A run by its id, in the days the snapshot keeps.
    Run { id: String, days: i64 },
    /// The run a page of the list was to come after.
    Before { days: i64 },
    /// A stopped work run of the issue.
    Stop { issue: u64, days: i64 },
    /// Any run or stage of the issue.
    Story { issue: i64, days: i64 },
    /// A running cycle of the issue.
    Cycle { issue: u64 },
    /// A log of the run by its word; `logs` are the words it has.
    Log {
        word: &'static str,
        logs: Vec<&'static str>,
    },
}

/// What is wrong with the arguments, and the sentence that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadArgument {
    pub fault: ArgumentFault,
    says: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgumentFault {
    /// The arguments as a whole are no object.
    NotObject,
    /// An argument the read does not take, as the caller named it.
    Unknown(String),
    /// This argument is missing, of another type or out of its range.
    Value(&'static str),
    /// Of arguments that exclude each other, none is given or too many.
    Choice(&'static [&'static str]),
}

/// A file, and why it gives no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadSource {
    pub file: SourceFile,
    pub fault: Fault,
}

/// A file the reads answer from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceFile {
    /// A published file of `live/`, by its name.
    Live(&'static str),
    /// The snapshot of runs.
    Runs,
    /// The counts of outcomes.
    Counts,
    /// A log of the dispatcher or of refresh, by its name.
    Log(String),
    /// A log of one run, by its word.
    RunLog(&'static str),
    /// The folder of the logs.
    LogDir,
}

/// Why a file gives no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Missing,
    Unreadable,
    /// The first line is over the bound of a header. MCP says `Unreadable`.
    LongHeader,
    /// The file got shorter while it was read. MCP says `Unreadable`.
    Shrunk,
    /// A link, a directory or a device.
    NotPlain,
    /// Another file took its place while it was opened. MCP says `NotPlain`.
    Replaced,
    /// Over the 16 MiB a log may have.
    TooLarge,
    TooManyLines,
    NotJson,
    NotObject,
    OtherApi,
    OtherShape,
    NoHeader,
    NoDays,
    NoGrouping,
    NoTime,
    /// The header is of another file.
    OtherFile,
    NoFileSystem,
    /// The run has no kind and issue to find its logs by.
    Unplaced {
        id: String,
    },
    /// The run lists two logs of one word.
    LogTwice {
        id: String,
        word: String,
    },
    /// The snapshot names the log as no log is named.
    LogName,
    /// The run does not match the schema, and where.
    RunShape {
        id: String,
        why: String,
    },
    /// The answer made from the file does not match the tool's schema.
    AnswerShape {
        tool: &'static str,
        why: String,
    },
    Uncompressed,
    Unserved,
}

/// The sentence of the reads that take any object.
pub(crate) const AN_OBJECT: &str = "the arguments are an object";

fn argument(fault: ArgumentFault, says: impl Into<String>) -> ReadError {
    ReadError::Argument(BadArgument {
        fault,
        says: says.into(),
    })
}

pub(crate) fn not_object(says: &str) -> ReadError {
    argument(ArgumentFault::NotObject, says)
}

/// `rest` follows the name the caller gave.
pub(crate) fn unknown(given: &str, rest: &str) -> ReadError {
    let says = format!("{given} is not an argument{rest}");
    argument(ArgumentFault::Unknown(given.to_string()), says)
}

pub(crate) fn choice(of: &'static [&'static str], says: &str) -> ReadError {
    argument(ArgumentFault::Choice(of), says)
}

/// `rule` follows the argument's name: what it should have been.
pub(crate) fn value(name: &'static str, rule: &str) -> ReadError {
    argument(ArgumentFault::Value(name), format!("{name} {rule}"))
}

pub(crate) fn range(name: &'static str, max: u64) -> ReadError {
    value(name, &format!("is from 1 to {max}"))
}

pub(crate) fn one_of(name: &'static str, words: &[&str]) -> ReadError {
    value(name, &format!("is one of {}", words.join(", ")))
}

/// The `id` of a call is text, and no session id.
pub(crate) fn session_id() -> ReadError {
    value("id", "is like work-12-1792485967")
}

/// The `id` of a call is missing or no text.
pub(crate) fn session_id_text() -> ReadError {
    value("id", "is a string like work-12-1792485967")
}

impl Absent {
    /// The refusal: a plain absence, unless a file that could hold it was
    /// not read.
    pub(crate) fn unless(self, unread: Option<BadSource>) -> ReadError {
        match unread {
            None => ReadError::Absent(self),
            Some(source) => ReadError::Unsure {
                absent: self,
                source,
            },
        }
    }
}

impl ReadError {
    /// The same refusal after one more file was looked at.
    pub(crate) fn unless(self, unread: Option<BadSource>) -> ReadError {
        match self {
            ReadError::Absent(what) => what.unless(unread),
            other => other,
        }
    }
}

impl SourceFile {
    pub(crate) fn bad(self, fault: Fault) -> ReadError {
        ReadError::Source(BadSource { file: self, fault })
    }
}

impl Fault {
    /// Why a file did not open.
    pub(crate) fn opening(e: std::io::Error) -> Fault {
        match e.kind() {
            std::io::ErrorKind::NotFound => Fault::Missing,
            _ => Fault::Unreadable,
        }
    }

    /// Why bytes that were there did not read.
    pub(crate) fn reading(e: std::io::Error) -> Fault {
        match e.kind() {
            std::io::ErrorKind::UnexpectedEof => Fault::Shrunk,
            _ => Fault::Unreadable,
        }
    }
}

impl BadSource {
    pub(crate) fn live(file: &'static str, fault: Fault) -> BadSource {
        BadSource {
            file: SourceFile::Live(file),
            fault,
        }
    }

    /// What MCP says after the file's name.
    pub fn why(&self) -> String {
        use SourceFile::{Counts, Live, Log, LogDir, RunLog, Runs};
        match (&self.fault, &self.file) {
            (Fault::Missing, Live(_)) => "not published",
            (Fault::Missing, Runs | Counts) => "not written",
            (Fault::Missing, Log(_)) => "is not written yet",
            (Fault::Missing, RunLog(_) | LogDir) => "is gone",
            (Fault::Unreadable | Fault::LongHeader | Fault::Shrunk, _) => "could not be read",
            (Fault::NotPlain | Fault::Replaced, _) => "is not a plain file",
            (Fault::TooLarge, _) => "is over 16 MiB and is not served",
            (Fault::TooManyLines, _) => "has over 1,000,000 lines and is not served",
            (Fault::NotJson, _) => "is not complete JSON",
            (Fault::NotObject, _) => "is not one object",
            (Fault::OtherApi, Live(_)) => "is of another api",
            (Fault::OtherApi, _) => "has a header of another api",
            (Fault::OtherShape, Runs) => {
                "has a header of another shape: run tehas update, or analytics sessions, to rewrite it"
            }
            (Fault::OtherShape, _) => "has a header of another shape",
            (Fault::NoHeader, _) => "has no header",
            (Fault::NoDays, _) => "has a header without days",
            (Fault::NoGrouping, _) => "has a header without a grouping",
            (Fault::NoTime, _) => "has a header without a time",
            (Fault::OtherFile, _) => "has a header for another file",
            (Fault::NoFileSystem, _) => "names no file system",
            (Fault::LogName, _) => "has a name in the snapshot that is not a log's",
            (Fault::Uncompressed, _) => "could not be compressed",
            (Fault::Unserved, _) => "could not be served",
            (Fault::Unplaced { id }, _) => {
                return format!("has no session {id} with a kind and issue to find its logs by")
            }
            (Fault::LogTwice { id, word }, _) => {
                return format!("lists the {word} log of {id} twice")
            }
            (Fault::RunShape { id, why }, _) => {
                return format!("has session {id} that does not match the schema: {why}")
            }
            (Fault::AnswerShape { tool, why }, _) => {
                return format!("gives an answer that does not match the schema of {tool}: {why}")
            }
        }
        .to_string()
    }
}

impl fmt::Display for SourceFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SourceFile::Live(name) => name,
            SourceFile::Runs => crate::snapshot::FILE,
            SourceFile::Counts => crate::outcomes::FILE,
            SourceFile::Log(name) => name,
            SourceFile::RunLog(word) => word,
            SourceFile::LogDir => "logs",
        })
    }
}

impl fmt::Display for Absent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Absent::Run { id, days } => write!(f, "no session {id} in the last {days} days"),
            Absent::Before { days } => {
                write!(f, "before is not a session of the last {days} days")
            }
            Absent::Stop { issue, days } => write!(
                f,
                "issue {issue} has no stopped work run in the last {days} days"
            ),
            Absent::Story { issue, days } => write!(
                f,
                "no cycle of the last {days} days and no stage for issue {issue}"
            ),
            Absent::Cycle { issue } => write!(f, "no running cycle for issue {issue}"),
            Absent::Log { word, logs } => {
                let logs = match logs.as_slice() {
                    [] => "none".to_string(),
                    some => some.join(", "),
                };
                write!(f, "the session has no {word} log; its logs are {logs}")
            }
        }
    }
}

/// MCP's sentence, whole.
impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Argument(bad) => f.write_str(&bad.says),
            ReadError::Absent(absent) | ReadError::Unsure { absent, .. } => absent.fmt(f),
            ReadError::PastEnd { size } => {
                write!(f, "offset is past the end; the size is {size}")
            }
            ReadError::Busy => f.write_str("two logs are being sent; try again in a few seconds"),
            ReadError::OtherGrouping { has, asked } => {
                write!(
                    f,
                    "the host writes its counts grouped by {has}, not {asked}"
                )
            }
            ReadError::Unplaced => {
                f.write_str("the session has no kind and issue to find its logs by")
            }
            ReadError::Source(bad) => write!(f, "{} {}", bad.file, bad.why()),
        }
    }
}

impl std::error::Error for ReadError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Args;
    use crate::snapshot::Snapshot;
    use crate::tools::{no_links, Dirs};
    use crate::{decisions, events, logs, park, sessions};
    use serde_json::{json, Value};
    use std::path::PathBuf;
    use tehas_core::home::Home;
    use tehas_core::snapshot::SESSIONS_SHAPE;
    use tehas_core::testdir::TestDir;
    use tehas_core::time::{iso, now};

    fn world(name: &str) -> (TestDir, Dirs) {
        let root = TestDir::new(&format!("mcp-kind-{name}"));
        let dirs = Dirs {
            live: Home::new(&*root).live_dir(),
            sessions: root.join("mcp"),
            logs: root.join("logs"),
            links: no_links,
        };
        for d in [&dirs.live, &dirs.sessions, &dirs.logs] {
            std::fs::create_dir_all(d).unwrap();
        }
        (root, dirs)
    }

    fn runs(dirs: &Dirs, rows: &[String]) -> PathBuf {
        let path = dirs.sessions.join(crate::snapshot::FILE);
        let head =
            json!({"api": 1, "days": 30, "generatedAt": iso(now()), "sessions": SESSIONS_SHAPE});
        let rows: String = rows.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(&path, format!("{head}\n{rows}")).unwrap();
        path
    }

    fn live(dirs: &Dirs, file: &str, text: &str) {
        std::fs::write(dirs.live.join(file), text).unwrap();
    }

    fn log(dirs: &Dirs, args: impl Into<Args>) -> ReadError {
        let args = logs::LogArgs::read(&args.into()).unwrap();
        logs::call(dirs, &args).map(|_| ()).unwrap_err()
    }

    fn missing(file: &'static str) -> BadSource {
        BadSource::live(file, Fault::Missing)
    }

    // Harm: a reader is told a run is gone for good when the file that keeps
    // the runs could not be read.
    #[test]
    fn a_run_of_a_file_that_broke_is_not_said_to_be_gone() {
        let (_root, dirs) = world("broke");
        let path = runs(&dirs, &[]);
        let snap = Snapshot::open(&dirs.sessions, now()).unwrap();
        let find = || sessions::find(&snap, "work-1-1234567890").map(|_| ());
        let absent = Absent::Run {
            id: "work-1-1234567890".into(),
            days: 30,
        };
        assert_eq!(find(), Err(ReadError::Absent(absent.clone())));
        let unsure = |fault| {
            Err(ReadError::Unsure {
                absent: absent.clone(),
                source: BadSource {
                    file: SourceFile::Runs,
                    fault,
                },
            })
        };
        std::fs::remove_file(&path).unwrap();
        assert_eq!(find(), unsure(Fault::Missing));
        std::fs::create_dir(&path).unwrap();
        assert_eq!(find(), unsure(Fault::Unreadable));
        assert_eq!(
            find().unwrap_err().to_string(),
            ReadError::Absent(absent.clone()).to_string()
        );
    }

    // Harm: a cycle that runs is said not to run, because the file that lists
    // the cycles is not there or holds something else.
    #[test]
    fn a_cycle_is_absent_only_when_the_list_was_read() {
        let (_root, dirs) = world("cycle");
        runs(&dirs, &[]);
        let by_issue = json!({"issue": 7, "file": "err"});
        let by_id = json!({"id": "work-7-1792485967", "file": "err"});
        let cycle = Absent::Cycle { issue: 7 };
        let run = Absent::Run {
            id: "work-7-1792485967".into(),
            days: 30,
        };
        let odd = BadSource::live("running.json", Fault::NotObject);
        let both = |unread: Option<BadSource>| {
            assert_eq!(
                log(&dirs, by_issue.clone()),
                cycle.clone().unless(unread.clone())
            );
            assert_eq!(log(&dirs, by_id.clone()), run.clone().unless(unread));
        };
        both(Some(missing("running.json")));
        live(&dirs, "running.json", "[]");
        both(Some(odd));
        live(&dirs, "running.json", r#"{"cycles": []}"#);
        both(None);

        // A running cycle whose folder of logs does not open has no known
        // logs, and that is not the same as having none.
        let t = now() - 60;
        live(
            &dirs,
            "running.json",
            &json!({"cycles": [{"issue": 7, "running": true, "startedAt": t}]}).to_string(),
        );
        let none = Absent::Log {
            word: "err",
            logs: vec![],
        };
        assert_eq!(
            log(&dirs, by_issue.clone()),
            ReadError::Absent(none.clone())
        );
        std::fs::remove_dir(&dirs.logs).unwrap();
        assert_eq!(
            log(&dirs, by_issue.clone()),
            none.unless(Some(BadSource {
                file: SourceFile::LogDir,
                fault: Fault::Missing,
            }))
        );
    }

    #[test]
    fn a_story_is_absent_only_when_every_list_was_read() {
        let (_root, dirs) = world("story");
        runs(&dirs, &[]);
        let args = sessions::IssueArgs::read(&Args::from(json!({"issue": 7}))).unwrap();
        let story = Absent::Story { issue: 7, days: 30 };
        for file in ["status.json", "running.json", "health.json"] {
            assert_eq!(
                sessions::issue(&dirs, &args).map(|_| ()).unwrap_err(),
                story.clone().unless(Some(missing(file)))
            );
            live(&dirs, file, "{}");
        }
        assert_eq!(
            sessions::issue(&dirs, &args).map(|_| ()).unwrap_err(),
            ReadError::Absent(story)
        );
    }

    #[test]
    fn a_stop_and_a_marker_have_kinds_of_their_own() {
        let (_root, dirs) = world("stop");
        runs(&dirs, &[]);
        let args = park::ParkArgs::read(&Args::from(json!({"issue": 7}))).unwrap();
        assert_eq!(
            park::call(&dirs, &args).map(|_| ()).unwrap_err(),
            ReadError::Absent(Absent::Stop { issue: 7, days: 30 })
        );
        let before = json!({"before": "work-9-1792485967"});
        let args = sessions::ListArgs::read(&Args::from(before)).unwrap();
        assert_eq!(
            sessions::list(&dirs, &args).map(|_| ()).unwrap_err(),
            ReadError::Absent(Absent::Before { days: 30 })
        );
    }

    // Harm: a new factory without a dispatcher's log yet reads as a broken
    // one, or a broken one as new.
    #[test]
    fn a_dispatchers_log_not_written_is_not_one_that_does_not_read() {
        let (_root, dirs) = world("dispatch");
        let args = decisions::DecisionsArgs::read(&Args::from(json!({}))).unwrap();
        let why = || decisions::call(&dirs, &args).map(|_| ()).unwrap_err();
        let log = SourceFile::Log("dispatch.log".into());
        assert_eq!(why(), log.clone().bad(Fault::Missing));
        std::fs::create_dir(dirs.logs.join("dispatch.log")).unwrap();
        assert_eq!(why(), log.clone().bad(Fault::NotPlain));
        let args = events::EventsArgs::read(&Args::from(json!({}))).unwrap();
        assert_eq!(
            events::call(&dirs.logs, &args).map(|_| ()).unwrap_err(),
            log.bad(Fault::NotPlain)
        );
    }

    #[test]
    fn a_header_too_long_is_not_one_that_does_not_read() {
        let (_root, dirs) = world("header");
        let path = dirs.sessions.join(crate::snapshot::FILE);
        let open = || {
            Snapshot::open(&dirs.sessions, now())
                .map(|_| ())
                .unwrap_err()
        };
        std::fs::write(&path, "x".repeat(1024 * 1024 + 1)).unwrap();
        assert_eq!(open(), SourceFile::Runs.bad(Fault::LongHeader));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert_eq!(open(), SourceFile::Runs.bad(Fault::Unreadable));
    }

    #[test]
    fn a_log_refuses_by_kind() {
        let (_root, dirs) = world("log");
        let name = "work-7-261021-100000.jsonl.err";
        let run = |issue: u64, kind: &str| {
            json!({"id": format!("work-{issue}-1792485967"), "kind": kind, "issue": issue,
                   "started": iso(now()), "logs": [{"word": "err", "name": name, "bytes": 1}]})
            .to_string()
        };
        runs(&dirs, &[run(7, "work"), run(8, "other")]);
        let ask = |file: &str, offset: u64| {
            log(
                &dirs,
                json!({"id": "work-7-1792485967", "file": file, "offset": offset}),
            )
        };
        let err = |fault| SourceFile::RunLog("err").bad(fault);
        assert_eq!(
            ask("result", 0),
            ReadError::Absent(Absent::Log {
                word: "result",
                logs: vec!["err"],
            })
        );
        assert_eq!(ask("err", 0), err(Fault::Missing));
        let path = dirs.logs.join(name);
        std::fs::write(&path, "012345678\n").unwrap();
        assert_eq!(ask("err", 11), ReadError::PastEnd { size: 10 });
        std::fs::File::create(&path)
            .and_then(|f| f.set_len(logs::LOG_MAX + 1))
            .unwrap();
        assert_eq!(ask("err", 0), err(Fault::TooLarge));
        let other = json!({"id": "work-8-1792485967", "file": "err"});
        assert_eq!(log(&dirs, other), ReadError::Unplaced);
    }

    // Harm: a caller is told of another argument than the one it got wrong.
    #[test]
    fn an_argument_is_named_by_its_fault() {
        let fault = |e: ReadError| match e {
            ReadError::Argument(bad) => bad.fault,
            other => panic!("{other:?}"),
        };
        let of = |v: Value| fault(events::EventsArgs::read(&Args::from(v)).unwrap_err());
        assert_eq!(of(json!("x")), ArgumentFault::NotObject);
        assert_eq!(
            of(json!({"since": 1})),
            ArgumentFault::Unknown("since".into())
        );
        assert_eq!(of(json!({"limit": 0})), ArgumentFault::Value("limit"));
        assert_eq!(of(json!({"after": "x"})), ArgumentFault::Value("after"));
        let of = |v: Value| fault(logs::LogArgs::read(&Args::from(v)).unwrap_err());
        assert_eq!(
            of(json!({"file": "err"})),
            ArgumentFault::Choice(&["id", "issue"])
        );
        assert_eq!(
            of(json!({"issue": 7, "file": "x"})),
            ArgumentFault::Value("file")
        );
    }
}
