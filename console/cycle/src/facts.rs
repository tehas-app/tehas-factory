//! What an ended cycle left, as tehas-cycle reads it for its report: the
//! files of the protocol in state/cycles/<issue>.*, the newest run log, the
//! start and image on the cycle's record, the approval it used, and the
//! state of its workspace. The cycle's end builds them typed, in process
//! (`host::facts_with`); `report` decides from them.
//!
//! The wire of `tehas-cycle report <facts.json>` is one JSON object, which
//! [`Facts::from_json`] reads. In it a file is a string (a regular file and what it holds), {"link": true} (a
//! link, which is never read), {"unreadable": true} (a regular file that could
//! not be read), or {"link": false, "unreadable": true} (an unreadable regular
//! file too, the shape the reader that predates these types saw), or absent.
//! The run log is {"name", "text"}, with
//! {"truncated": true} when only its end is held, or {"name", "unreadable":
//! true} for one that could not be read.

use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use tehas_core::driver::Driver;

use crate::last_attempt::WorkState;
use crate::loose::Node;
use crate::runner::LOG_TAIL;

/// A file of the cycle's protocol, as `[ -f ] && [ ! -L ]` sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum File {
    Absent,
    Link,
    /// A regular file that is there but could not be read.
    Unreadable,
    Text(String),
}

impl File {
    /// What a regular file that is not a link holds.
    pub fn text(&self) -> Option<&str> {
        match self {
            File::Text(s) => Some(s),
            _ => None,
        }
    }
}

/// The wire shape of a protocol file, and the one owner of its JSON: a
/// string, `{"link": true}`, `{"unreadable": true}`, and a `{"link": false}`
/// that also says `{"unreadable": true}`, an unreadable regular file. The
/// host writes it from a seen [`File`]; serde reads it and
/// [`WireFile::into_file`] says what file it is; anything else is no file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum WireFile {
    Text(String),
    Link {
        link: bool,
        /// Shared with the link so a `{"link": false}` that also says
        /// `unreadable` reaches the unreadable arm of [`WireFile::into_file`]
        /// rather than being read as no file. The host writes no such shape.
        /// A word of another shape is no word: the link still reads as the
        /// link it says, as the reader that predates this type read it.
        #[serde(
            default,
            skip_serializing_if = "std::ops::Not::not",
            deserialize_with = "bool_or_ignored"
        )]
        unreadable: bool,
    },
    Unreadable {
        unreadable: bool,
    },
}

/// The `unreadable` word a link may carry in any shape: a bool is read as
/// it says, and a word of another shape is ignored, so the shape stays a
/// shape and the link stays the link it says.
fn bool_or_ignored<'de, D: serde::de::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    struct Word;
    impl<'de> serde::de::Visitor<'de> for Word {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a bool, or anything else to ignore")
        }
        fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<bool, E> {
            Ok(v)
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_string<E: serde::de::Error>(self, _: String) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<bool, E> {
            Ok(false)
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<bool, A::Error> {
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(false)
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
            while map
                .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
                .is_some()
            {}
            Ok(false)
        }
    }
    d.deserialize_any(Word)
}

impl WireFile {
    /// The file a shape names: what is no shape of a file is no file.
    fn read<'de, D: serde::de::Deserializer<'de>>(d: D) -> File {
        WireFile::deserialize(d).map_or(File::Absent, WireFile::into_file)
    }

    fn into_file(self) -> File {
        match self {
            WireFile::Text(s) => File::Text(s),
            // A link, whatever else it says.
            WireFile::Link { link: true, .. } => File::Link,
            // Not a link: the unreadable regular file the reader that
            // predates this type saw.
            WireFile::Link {
                link: false,
                unreadable: true,
            } => File::Unreadable,
            WireFile::Link { .. } => File::Absent,
            WireFile::Unreadable { unreadable: true } => File::Unreadable,
            WireFile::Unreadable { .. } => File::Absent,
        }
    }
}

impl TryFrom<File> for WireFile {
    type Error = File;

    /// The shape of a file the host saw. The host reports a file it did not
    /// see as no file and never writes one, so an absent file has no shape
    /// and comes back as the error.
    fn try_from(f: File) -> Result<WireFile, File> {
        match f {
            File::Text(s) => Ok(WireFile::Text(s)),
            File::Link => Ok(WireFile::Link {
                link: true,
                unreadable: false,
            }),
            File::Unreadable => Ok(WireFile::Unreadable { unreadable: true }),
            File::Absent => Err(f),
        }
    }
}

/// The newest run log of the issue, logs/work-<issue>-*.jsonl. Of a log longer
/// than the bound the host holds its end and says `truncated`.
#[derive(Clone, Debug)]
pub struct RunLog {
    pub name: String,
    /// None for a log that could not be read.
    pub text: Option<String>,
    /// Whether only the end of the log is held.
    pub truncated: bool,
}

impl RunLog {
    /// Whether tehas holds the whole of the log: the host read all of it, and
    /// what the facts hold is no longer than the bound a log is read at. A log
    /// that could not be read at all is not held whole.
    pub fn whole(&self) -> bool {
        match &self.text {
            Some(t) => !self.truncated && t.len() <= LOG_TAIL as usize,
            None => false,
        }
    }
}

impl Serialize for RunLog {
    /// The shape the facts promise: `{"name", "text"}`, with
    /// `{"truncated": true}` when only the end is held, or
    /// `{"name", "unreadable": true}` for one that could not be read.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("name", &self.name)?;
        match &self.text {
            Some(t) => {
                m.serialize_entry("text", t)?;
                if self.truncated {
                    m.serialize_entry("truncated", &true)?;
                }
            }
            None => m.serialize_entry("unreadable", &true)?,
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for RunLog {
    /// Read back the shape the [`Serialize`] above writes, so the wire has
    /// one owner: `name` as text, `text` only when it is text, `truncated`
    /// only when it says true. A name or a text of another shape is read as
    /// the empty word and no text, as the hand reader that predates this
    /// type read them.
    fn deserialize<D: serde::de::Deserializer<'de>>(d: D) -> Result<RunLog, D::Error> {
        use serde::de::{MapAccess, Visitor};
        struct Log;
        impl<'de> Visitor<'de> for Log {
            type Value = RunLog;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a run log object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RunLog, A::Error> {
                let mut name = String::new();
                let mut text: Option<String> = None;
                let mut truncated = false;
                while let Some(key) = map.next_key::<String>()? {
                    let value: serde_json::Value = map.next_value()?;
                    match key.as_str() {
                        "name" => name = value.as_str().unwrap_or("").to_string(),
                        "text" => text = value.as_str().map(str::to_string),
                        "truncated" => truncated = value.as_bool() == Some(true),
                        _ => {}
                    }
                }
                Ok(RunLog {
                    name,
                    text,
                    truncated,
                })
            }
        }
        d.deserialize_map(Log)
    }
}

/// The site the preflight kept, when it kept one: the report reads its
/// addresses back through it. Its debug says only whether there is one.
#[derive(Clone, Default)]
pub struct ReportSite(pub Option<std::sync::Arc<dyn tehas_ports::Site>>);

impl std::fmt::Debug for ReportSite {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "site:{}", self.0.is_some())
    }
}

#[derive(Clone, Debug)]
pub struct Facts {
    pub issue: u64,
    /// The site the run was given. Nothing of the report reads it: a
    /// change's number comes from the digest that carries it, and a
    /// stored address prints as it was stored.
    pub site: ReportSite,
    pub repo: String,
    /// $HOME, for a path said in ~ form.
    pub home: String,
    pub hostname: String,
    /// $TEHAS_WORK_DIR-<issue>, the cycle's workspace.
    pub workdir: String,
    /// The parent of the workspace holds .tehas-workspaces.
    pub workspaces_marked: bool,
    /// The workspace is a directory now.
    pub workdir_dir: bool,
    /// The trees that starts of the issue set aside, the newest first.
    pub aside: Vec<String>,
    /// tehas work's exit status, and whether a signal stopped the cycle.
    pub rc: i64,
    pub signalled: bool,
    /// When the cycle took its lock, and now, in seconds.
    pub started: i64,
    pub now: i64,
    /// The start on record: its attempt, who and how, when it was approved,
    /// and whether it is the dispatcher's own retry after an outage.
    pub attempt: u64,
    pub start_by: String,
    pub start_how: String,
    pub approval_at: String,
    pub requeued: bool,
    /// The issue carried `needs-human-attention` when it was started.
    pub attention: bool,
    /// TEHAS_DRIVER: the driver of a start no label chose.
    pub driver_default: Driver,
    pub(crate) files: HashMap<String, File>,
    pub run_log: Option<RunLog>,
    /// The store's answer to cycle-show, or the word of its failure.
    pub record: Result<Value, String>,
    /// The store's answer to approval-current, or the word of its failure.
    pub approval: Result<Value, String>,
    /// When the image on the record was built, as docker prints .Created.
    pub image_built: String,
    /// The store's answer to history-show, or the word of its failure.
    pub history: Result<Value, String>,
    /// The run's state in the workspace, .pi/work-state/<issue>.json. One
    /// that is no object says nothing.
    pub work_state: Option<WorkState>,
}

/// The store's answer, or the word of its failure: "unknown" when the facts
/// hold none, "malformed" when what they hold is not a store's answer.
pub(crate) fn answer(v: Option<&Value>) -> Result<Value, String> {
    match v {
        Some(Value::Object(o)) => match o.get("error") {
            None => Ok(v.cloned().unwrap_or_default()),
            Some(Value::String(w)) => Err(w.clone()),
            Some(_) => Err("malformed".into()),
        },
        Some(_) => Err("malformed".into()),
        None => Err("unknown".into()),
    }
}

impl Facts {
    pub fn from_json(v: &Value) -> Result<Facts, String> {
        let issue = v
            .get("issue")
            .and_then(Value::as_u64)
            .filter(|n| *n > 0)
            .ok_or("the facts name no issue")?;
        let start = v.get("start").cloned().unwrap_or(Value::Null);
        let attempt = start
            .get("attempt")
            .and_then(Value::as_u64)
            .ok_or("the facts name no attempt")?;
        // The report's outcome and the writes of the cycle's end depend on
        // these: a default would report a wrong outcome or write to no repo.
        let repo = v
            .get("repo")
            .and_then(Value::as_str)
            .filter(|r| !r.is_empty())
            .ok_or("the facts name no repo")?
            .to_string();
        let time = |k: &str| v.get(k).and_then(Value::as_i64);
        let started = time("started").ok_or("the facts hold no start time")?;
        let now = time("now").ok_or("the facts hold no time now")?;
        let signalled = v
            .get("signalled")
            .and_then(Value::as_bool)
            .ok_or("the facts do not say whether a signal stopped the cycle")?;
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        // An exit status of 0 is the verdict of success, so a missing one is
        // not read as 0.
        let int = |k: &str| {
            v.get(k)
                .and_then(Value::as_i64)
                .ok_or(format!("the facts hold no whole number for {k}"))
        };
        // A word of the facts: text as it is, a number as it prints, nothing
        // else as the empty word.
        let st = |o: &Value, k: &str| match o.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let files = v
            .get("files")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .map(|(k, f)| (k.clone(), WireFile::read(f.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let run_log = v
            .get("run_log")
            .and_then(|r| serde_json::from_value::<RunLog>(r.clone()).ok());
        Ok(Facts {
            issue,
            site: ReportSite::default(),
            repo,
            home: st(v, "home"),
            hostname: st(v, "hostname"),
            workdir: st(v, "workdir"),
            workspaces_marked: flag("workspaces_marked"),
            workdir_dir: flag("workdir_dir"),
            aside: v["aside"]
                .as_array()
                .map(|all| {
                    all.iter()
                        .filter_map(|p| p.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            rc: int("rc")?,
            signalled,
            started,
            now,
            attempt,
            start_by: st(&start, "by"),
            start_how: st(&start, "how"),
            approval_at: st(&start, "approval_at"),
            requeued: start.get("requeued") == Some(&Value::Bool(true)),
            attention: start.get("attention") == Some(&Value::Bool(true)),
            driver_default: Driver::default_of(
                v.get("driver_default")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            ),
            files,
            run_log,
            record: answer(v.get("record")),
            approval: answer(v.get("approval")),
            image_built: st(v, "image_built"),
            history: answer(v.get("history")),
            work_state: v.get("work_state").filter(|s| !s.is_null()).map(|s| {
                serde_json::from_value::<Node<WorkState>>(s.clone())
                    .ok()
                    .and_then(Node::into_object)
                    .unwrap_or_default()
            }),
        })
    }

    /// A file of the protocol, state/cycles/<issue>.<name>.
    pub fn file(&self, name: &str) -> &File {
        self.files.get(name).unwrap_or(&File::Absent)
    }

    /// The facts, or what makes them unfit for a report, in the words the
    /// wire's reader uses: a report of no issue or of no repo would decide a
    /// wrong outcome or write nowhere.
    pub fn checked(self) -> Result<Facts, String> {
        if self.issue == 0 {
            return Err("the facts name no issue".into());
        }
        if self.repo.is_empty() {
            return Err("the facts name no repo".into());
        }
        Ok(self)
    }

    /// Whether the cycle's approval bound the lean driver: since 2.4 every
    /// start writes its driver with the approval's inputs, and a record that
    /// names none is an old one, which runs lean now. The copy of the
    /// driver's record is kept for a lean run alone.
    ///
    /// The facts hold the answer of `approval-current`, which names the two
    /// rows of the issue's latest start: `approval`, an unused one, and
    /// `current`, the one a run took. Either may be the row that bound the
    /// driver, so both are read. The `view` shape is that of `approval-view`,
    /// `{at, how, driver}`, which a reader of the published approval holds
    /// instead. A row that is there and names no driver is lean; one that
    /// names the old driver, or a word this tehas does not know, is no lean
    /// start. An answer that holds no such row, or the
    /// word of the store's failure, is no record: the cycle keeps none rather
    /// than guessing at one.
    pub(crate) fn approved_lean(&self) -> bool {
        let Ok(a) = &self.approval else {
            return false;
        };
        // The object a row names its driver in: the word on the row's own, as
        // `approval-view` writes it, or the one among the row's inputs, which
        // the store writes with its inputs (console/store/src/approval.rs,
        // `approval_json`). A row that holds neither names no driver, which is
        // lean.
        let no_driver = Value::Null;
        let reads_lean = |a: &Value| {
            let holder = match a.get("driver") {
                Some(_) => a,
                None => match a.get("input") {
                    Some(i @ Value::Object(_)) => i,
                    // A row whose inputs are no object says nothing: keep no
                    // record rather than guess at one.
                    Some(_) => return false,
                    None => &no_driver,
                },
            };
            Driver::of_record(holder) == Some(Driver::Lean)
        };
        let whole = (a.get("driver").is_some() || a.get("input").is_some()).then_some(a);
        [a.get("approval"), a.get("current"), a.get("view")]
            .into_iter()
            .flatten()
            .filter(|a| a.is_object())
            .chain(whole.filter(|a| a.is_object()))
            .any(reads_lean)
    }
}

/// `read -r -n <n>` of a file's first line, as bash reads it into one
/// variable with IFS empty: up to the line end or `n` bytes.
pub fn first_bytes(text: &str, n: usize) -> String {
    let line = text.split('\n').next().unwrap_or("");
    let mut end = line.len().min(n);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_string()
}

/// `read -r a b c` of a first line: the words, as the default IFS splits
/// them. With `n`, only the first `n` bytes are read.
pub fn words(text: &str, n: Option<usize>) -> Vec<String> {
    let line = match n {
        Some(n) => first_bytes(text, n),
        None => text.split('\n').next().unwrap_or("").to_string(),
    };
    line.split([' ', '\t'])
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// `read -r v` of one line: the line with the default IFS's blanks taken
/// off either end.
pub fn line(text: &str) -> String {
    text.split('\n')
        .next()
        .unwrap_or("")
        .trim_matches([' ', '\t'])
        .to_string()
}

/// The first two lines of `head -c 100`, as `{ read -r a; read -r b; }`
/// reads them.
pub fn two_lines(text: &str) -> (String, String) {
    let head = first_bytes_any(text, 100);
    let mut lines = head.split('\n');
    let a = lines.next().unwrap_or("").trim_matches([' ', '\t']);
    let b = lines.next().unwrap_or("").trim_matches([' ', '\t']);
    (a.to_string(), b.to_string())
}

/// The first `n` bytes of a text, across lines.
fn first_bytes_any(text: &str, n: usize) -> &str {
    let mut end = text.len().min(n);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    // The wire builders say their JSON as text; a test parses it when it
    // needs to change a key before the facts read it.
    fn minimal() -> String {
        serde_json::json!({
            "issue": 7, "repo": "acme/widget", "rc": 0, "signalled": false,
            "started": 1000, "now": 1600, "start": {"attempt": 1},
        })
        .to_string()
    }

    fn facts_of(text: &str) -> Facts {
        let v: Value = serde_json::from_str(text).expect("the test wire parses");
        Facts::from_json(&v).expect("the facts read")
    }

    #[test]
    fn facts_with_what_the_end_needs_are_read() {
        let f = facts_of(&minimal());
        assert_eq!(
            (f.repo.as_str(), f.started, f.now, f.signalled),
            ("acme/widget", 1000, 1600, false)
        );
    }

    #[test]
    fn facts_missing_or_mistyping_what_the_end_needs_are_refused() {
        for (k, bad) in [
            ("repo", Value::Null),
            ("repo", Value::from("")),
            ("repo", Value::from(5)),
            ("started", Value::Null),
            ("started", Value::from("1000")),
            ("now", Value::Null),
            ("now", Value::from(1.5)),
            ("signalled", Value::Null),
            ("signalled", Value::from("false")),
        ] {
            let mut v: Value = serde_json::from_str(&minimal()).expect("the test wire parses");
            match bad {
                Value::Null => {
                    v.as_object_mut().unwrap().remove(k);
                }
                b => v[k] = b,
            }
            assert!(
                Facts::from_json(&v).is_err(),
                "{k} = {:?} was read",
                v.get(k)
            );
        }
    }

    #[test]
    fn reads_are_bashs() {
        assert_eq!(first_bytes("12345\nx", 3), "123");
        assert_eq!(
            words("  3600 tehas  review x\n", Some(200)),
            ["3600", "tehas", "review", "x"]
        );
        assert_eq!(line("  killed \nmore"), "killed");
        assert_eq!(two_lines("60\n review\nx"), ("60".into(), "review".into()));
    }

    fn least() -> String {
        serde_json::json!({"issue": 7, "repo": "acme/widget", "rc": 0,
                           "signalled": false, "started": 100, "now": 160,
                           "start": {"attempt": 1}})
        .to_string()
    }

    #[test]
    fn an_exit_status_or_a_time_that_is_not_a_number_is_refused() {
        assert_eq!(facts_of(&least()).rc, 0);
        for (k, bad) in [
            ("rc", None),
            ("rc", Some(serde_json::json!("1"))),
            ("rc", Some(Value::Null)),
            ("rc", Some(serde_json::json!(1.5))),
            ("started", None),
            ("started", Some(serde_json::json!("100"))),
            ("now", None),
            ("now", Some(Value::Null)),
        ] {
            let mut v: Value = serde_json::from_str(&least()).expect("the test wire parses");
            match bad {
                Some(b) => v[k] = b,
                None => {
                    v.as_object_mut().unwrap().remove(k);
                }
            }
            let e = Facts::from_json(&v).unwrap_err();
            let want = match k {
                "started" => "the facts hold no start time".to_string(),
                "now" => "the facts hold no time now".to_string(),
                _ => format!("the facts hold no whole number for {k}"),
            };
            assert_eq!(e, want);
        }
    }

    #[test]
    fn an_answer_of_the_store_that_is_not_an_object_is_no_answer() {
        let mut v: Value = serde_json::from_str(&least()).expect("the test wire parses");
        v["record"] = serde_json::json!({"cycle": {"attempt": 1}});
        v["approval"] = serde_json::json!("store down");
        v["history"] = serde_json::json!({"error": 3});
        let f = Facts::from_json(&v).unwrap();
        assert!(f.record.is_ok());
        assert_eq!(f.approval, Err("malformed".into()));
        assert_eq!(f.history, Err("malformed".into()));
        v["approval"] = serde_json::json!({"error": "busy"});
        v["history"] = serde_json::json!([1]);
        v.as_object_mut().unwrap().remove("record");
        let f = Facts::from_json(&v).unwrap();
        assert_eq!(f.approval, Err("busy".into()));
        assert_eq!(f.history, Err("malformed".into()));
        assert_eq!(f.record, Err("unknown".into()));
    }

    #[test]
    fn the_file_wire_reads_what_the_host_writes_and_nothing_else() {
        for (wire, want) in [
            (serde_json::json!("text"), File::Text("text".into())),
            (serde_json::json!({"link": true}), File::Link),
            (serde_json::json!({"unreadable": true}), File::Unreadable),
            (
                serde_json::json!({"link": true, "unreadable": true}),
                File::Link,
            ),
            // A word of another shape on a link is no word: the link still
            // reads as the link it says.
            (
                serde_json::json!({"link": true, "unreadable": null}),
                File::Link,
            ),
            (
                serde_json::json!({"link": true, "unreadable": "x"}),
                File::Link,
            ),
            (
                serde_json::json!({"link": true, "unreadable": 1}),
                File::Link,
            ),
            (serde_json::json!(null), File::Absent),
            (serde_json::json!(5), File::Absent),
            (serde_json::json!(true), File::Absent),
            (serde_json::json!([]), File::Absent),
            (serde_json::json!({"link": false}), File::Absent),
            (serde_json::json!({"link": "true"}), File::Absent),
            (serde_json::json!({"unreadable": false}), File::Absent),
            (
                serde_json::json!({"link": false, "unreadable": true}),
                File::Unreadable,
            ),
            (
                serde_json::json!({"link": false, "unreadable": false}),
                File::Absent,
            ),
            (serde_json::json!({"other": 1}), File::Absent),
        ] {
            let got = WireFile::read(wire.clone());
            assert_eq!(got, want, "{wire} was read as {got:?}");
        }
        // The bytes the host writes, pinned: what lands in state/cycles
        // stays what it always was, one word per file.
        assert_eq!(
            serde_json::to_string(&WireFile::try_from(File::Link).expect("a link has a shape"))
                .unwrap(),
            r#"{"link":true}"#
        );
        assert_eq!(
            serde_json::to_string(
                &WireFile::try_from(File::Unreadable).expect("an unreadable has a shape")
            )
            .unwrap(),
            r#"{"unreadable":true}"#
        );
        assert_eq!(
            serde_json::to_string(
                &WireFile::try_from(File::Text("t".into())).expect("a text has a shape")
            )
            .unwrap(),
            r#""t""#
        );
        // What the host writes of each file the facts keep, the facts read
        // back as the same file.
        for f in [File::Text("t".into()), File::Link, File::Unreadable] {
            let w = serde_json::to_value(
                WireFile::try_from(f.clone()).expect("a file the host saw has a shape"),
            )
            .expect("a file writes");
            assert_eq!(WireFile::read(w.clone()), f, "{w} was read back wrong");
        }
        // The host reports a file it did not see as no file, so an absent
        // file has no shape to write.
        assert!(WireFile::try_from(File::Absent).is_err());
    }

    #[test]
    fn the_run_log_wire_reads_back_what_its_writer_writes() {
        for (l, shape) in [
            (
                RunLog {
                    name: "logs/work-7-a.jsonl".into(),
                    text: Some("line".into()),
                    truncated: false,
                },
                serde_json::json!({"name": "logs/work-7-a.jsonl", "text": "line"}),
            ),
            (
                RunLog {
                    name: "logs/work-7-b.jsonl".into(),
                    text: Some("end".into()),
                    truncated: true,
                },
                serde_json::json!({
                    "name": "logs/work-7-b.jsonl",
                    "text": "end",
                    "truncated": true,
                }),
            ),
            (
                RunLog {
                    name: "logs/work-7-c.jsonl".into(),
                    text: None,
                    truncated: false,
                },
                serde_json::json!({"name": "logs/work-7-c.jsonl", "unreadable": true}),
            ),
        ] {
            // The bytes the host writes, pinned to the words of the shape
            // the facts promise: no more, no less.
            let w = serde_json::to_value(&l).expect("a log writes");
            assert_eq!(w, shape, "the log wrote the wrong bytes");
            let back: RunLog = serde_json::from_value(w.clone()).expect("the log reads back");
            assert_eq!(
                (back.name, back.text, back.truncated),
                (l.name, l.text, l.truncated),
                "{w}"
            );
        }
        // What the hand reader read leniently, the type reads the same: a
        // name that is no text is the empty word, a text that is no text is
        // no text, and what is no object is no run log.
        let l: RunLog = serde_json::from_value(serde_json::json!(
            {"name": 7, "text": 8, "truncated": "yes"}
        ))
        .expect("the log reads");
        assert_eq!(
            (l.name.as_str(), l.text.as_deref(), l.truncated),
            ("", None, false)
        );
        assert!(serde_json::from_value::<RunLog>(serde_json::json!("text")).is_err());
    }

    #[test]
    fn the_approval_of_the_start_says_whether_the_run_went_lean() {
        // The facts of `least()` with the store's answer to `approval-current`
        // as `approval`, or with none.
        let lean = |approval: Option<Value>| {
            let mut v: Value = serde_json::from_str(&least()).expect("the test wire parses");
            if let Some(a) = approval {
                v["approval"] = a;
            }
            facts_of(&v.to_string()).approved_lean()
        };
        // The answer of `approval-current`: the row of the latest start under
        // `current`, its inputs under `input`. A row since 2.4 names its driver; an
        // older row that names none reads lean.
        let current = |driver: Option<&str>| {
            let input = match driver {
                Some(d) => serde_json::json!({"driver": d}),
                None => serde_json::json!({}),
            };
            Some(serde_json::json!({
                "api": 1, "verb": "approval-current", "ok": true,
                "current": {"at": "900", "how": "approved", "input": input}
            }))
        };
        assert!(lean(current(Some("lean"))));
        assert!(!lean(current(Some("classic"))));
        assert!(lean(current(None)));
        // An approval taken by a run: the same row under `approval`, which is
        // what the facts hold when the start's row is still unused.
        let unused = |driver: &str| {
            Some(serde_json::json!({
                "api": 1, "verb": "approval-current", "ok": true,
                "approval": {"at": "900", "how": "approved", "input": {"driver": driver}}
            }))
        };
        assert!(lean(unused("lean")));
        assert!(!lean(unused("classic")));
        assert!(lean(unused("")));
        // The approval-view's shape, which holds the word on its own. A view
        // that names none is lean, like any record that names none.
        assert!(lean(Some(
            serde_json::json!({"view": {"at": "9", "how": "approved", "driver": "lean"}})
        )));
        assert!(lean(Some(
            serde_json::json!({"view": {"at": "9", "how": "approved"}})
        )));
        assert!(!lean(Some(
            serde_json::json!({"view": {"at": "9", "how": "approved", "driver": "classic"}})
        )));
        // No answer at all, or one of the store's errors, is no record: none
        // is kept on a guess.
        assert!(!lean(None));
        assert!(!lean(Some(Value::Null)));
        assert!(!lean(Some(serde_json::json!({"error": "store"}))));
        // A word of another type, or of another shape, names no driver.
        assert!(!lean(Some(serde_json::json!({"input": {"driver": true}}))));
        // An answer that holds no row is no record either.
        assert!(!lean(Some(
            serde_json::json!({"api": 1, "verb": "approval-current", "ok": true})
        )));
    }

    #[test]
    fn checked_facts_refuse_as_the_wire_reader_does() {
        let f = facts_of(&least());
        assert!(f.clone().checked().is_ok());
        for (k, want) in [
            ("repo", "the facts name no repo"),
            ("issue", "the facts name no issue"),
        ] {
            let mut v: Value = serde_json::from_str(&least()).expect("the test wire parses");
            let mut typed = f.clone();
            if k == "repo" {
                v[k] = Value::from("");
                typed.repo.clear();
            } else {
                v[k] = Value::from(0);
                typed.issue = 0;
            }
            let wire = Facts::from_json(&v).unwrap_err();
            assert_eq!(wire, want);
            assert_eq!(typed.checked().unwrap_err(), wire, "{k}");
        }
    }
}
