//! The state of one preview, preview/<number>/state.json, and the list for the
//! dashboard, live/previews.json, made from all of them.

use super::run::{say, Preview, MAIN};
use super::Pull;
use crate::edge;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Number, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use tehas_core::time;

fn stamp() -> String {
    time::iso(time::now())
}

fn pretty<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text.into_bytes()
}

/// One row of state.json, and one row of the previews list: the keys the
/// preview writes, typed, and the keys it does not know kept as they were
/// read, so a rewrite prints them again. `title` and `url` come from
/// pull.json and the preview only ever writes them on: it reads no word of
/// their shape, so they stay documents.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
struct StateRow {
    number: Option<Number>,
    name: Option<String>,
    sha: Option<String>,
    state: Option<String>,
    reason: Option<String>,
    time: Option<String>,
    #[serde(deserialize_with = "present")]
    title: Option<Value>,
    #[serde(deserialize_with = "present")]
    url: Option<Value>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// A key that was read, null included: the plain `Option` field would read a
/// written null as no key, and the rewrite would lose it.
fn present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

/// The keys a row of either file holds, of its own or of the rest: as a
/// map, so serde_json writes them sorted, as it wrote the documents.
macro_rules! known_fields {
    ($fields:expr, $row:expr) => {{
        if let Some(number) = &$row.number {
            $fields.insert("number".to_string(), json!(number));
        }
        if let Some(name) = &$row.name {
            $fields.insert("name".to_string(), json!(name));
        }
        if let Some(sha) = &$row.sha {
            $fields.insert("sha".to_string(), json!(sha));
        }
        if let Some(state) = &$row.state {
            $fields.insert("state".to_string(), json!(state));
        }
        if let Some(reason) = &$row.reason {
            $fields.insert("reason".to_string(), json!(reason));
        }
        if let Some(time) = &$row.time {
            $fields.insert("time".to_string(), json!(time));
        }
        if let Some(title) = &$row.title {
            $fields.insert("title".to_string(), title.clone());
        }
        if let Some(url) = &$row.url {
            $fields.insert("url".to_string(), url.clone());
        }
        for (key, value) in &$row.rest {
            $fields.insert(key.clone(), value.clone());
        }
    }};
}

impl StateRow {
    /// A value as `jq -r` prints it into a command substitution, of the key.
    fn word(&self, key: &str) -> String {
        let found = match key {
            "number" => self.number.as_ref().map(|n| Value::String(n.to_string())),
            "name" => self.name.clone().map(Value::String),
            "sha" => self.sha.clone().map(Value::String),
            "state" => self.state.clone().map(Value::String),
            "reason" => self.reason.clone().map(Value::String),
            "time" => self.time.clone().map(Value::String),
            "title" => self.title.clone(),
            "url" => self.url.clone(),
            _ => self.rest.get(key).cloned(),
        };
        word_found(found)
    }
}

impl Serialize for StateRow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields: BTreeMap<String, Value> = BTreeMap::new();
        known_fields!(fields, self);
        fields.serialize(serializer)
    }
}

/// A value as `jq -r` prints it, `$a // $b` of jq first: null and false are
/// not there, a string is its text and the rest its JSON text, and the
/// newlines it ends with are lost, as a command substitution loses them.
fn word_found(found: Option<Value>) -> String {
    let text = match found.filter(|v| !matches!(v, Value::Null | Value::Bool(false))) {
        Some(Value::String(text)) => text,
        Some(other) => other.to_string(),
        None => String::new(),
    };
    text.trim_end_matches('\n').to_string()
}

/// The row of the previews list: the state's keys and the address, which
/// the list alone writes, null when the preview does not serve.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
struct PreviewRow {
    #[serde(flatten)]
    row: StateRow,
    address: Option<String>,
}

impl Serialize for PreviewRow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields: BTreeMap<String, Value> = BTreeMap::new();
        known_fields!(fields, self.row);
        fields.insert("address".to_string(), json!(self.address));
        fields.serialize(serializer)
    }
}

/// The figures of the disk, as the list writes them.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Disk {
    // The order the map of the old code wrote its keys in, for the bytes.
    free_bytes: Option<u64>,
    low: bool,
    min_free_bytes: u64,
}

/// The row of sweep.json: what the sweep removed and when, and the keys
/// the preview does not know kept as they were read.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
struct SweepRow {
    time: Option<String>,
    removed: Option<u64>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl Serialize for SweepRow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields: BTreeMap<String, Value> = BTreeMap::new();
        if let Some(time) = &self.time {
            fields.insert("time".to_string(), json!(time));
        }
        if let Some(removed) = &self.removed {
            fields.insert("removed".to_string(), json!(removed));
        }
        for (key, value) in &self.rest {
            fields.insert(key.clone(), value.clone());
        }
        fields.serialize(serializer)
    }
}

/// What sweep.json is to the list: nothing, or the row it reads. A file of
/// null or false is nothing, as jq's `//` passes those by.
enum Sweep {
    Absent,
    Row(SweepRow),
}

/// The document of live/previews.json. serde_json writes an object of a
/// map sorted, and the entries go here in that order.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PreviewList {
    generated_at: String,
    disk: Disk,
    last_sweep: Option<SweepRow>,
    previews: Vec<PreviewRow>,
}

impl Serialize for PreviewList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(4))?;
        map.serialize_entry("disk", &self.disk)?;
        map.serialize_entry("generatedAt", &self.generated_at)?;
        map.serialize_entry("lastSweep", &self.last_sweep)?;
        map.serialize_entry("previews", &self.previews)?;
        map.end()
    }
}

/// What pull.json holds for the state: the title and the address, and
/// nothing else is ever read of it.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
struct PullDoc {
    title: Option<Value>,
    url: Option<Value>,
}

impl PullDoc {
    /// A value of pull.json as `jq -r` prints it, `$a // $b` first.
    fn word_title(&self) -> String {
        word_found(self.title.clone())
    }

    /// The title and the address of pull.json, as they go into a state.
    /// Both are the document the preview was given, whole: it never reads
    /// inside them, so they stay counted, the two opaque readers of the
    /// seam. None when the file holds something else than an object.
    fn title_and_url(&self) -> Option<(Value, Value)> {
        let kept = |found: &Value| !matches!(found, Value::Null | Value::Bool(false));
        let title = self.title.clone().filter(kept).unwrap_or(json!(""));
        let url = self.url.clone().filter(kept).unwrap_or(Value::Null);
        Some((title, url))
    }
}

/// Every row of a file of states. An empty file is none, and None when the
/// file cannot be read, or is not rows of objects: a list that stops at
/// one would stay stale through the runs that only refresh it.
fn values(file: &Path) -> Option<Vec<StateRow>> {
    let text = fs::read_to_string(file).ok()?;
    let found = serde_json::Deserializer::from_str(&text)
        .into_iter::<Value>()
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    found
        .into_iter()
        .map(|row| {
            if row.is_object() {
                serde_json::from_value(row).ok()
            } else {
                None
            }
        })
        .collect()
}

/// The first row of a state file, none when there is none to read.
fn first_state(file: &Path) -> Option<StateRow> {
    values(file)?.into_iter().next()
}

/// The pull.json beside a state: its first value must be an object, and an
/// empty file is the object of no keys. None when it cannot be read, or is
/// no object.
fn read_pull(file: &Path) -> Option<PullDoc> {
    let text = fs::read_to_string(file).ok()?;
    let first = match serde_json::Deserializer::from_str(&text)
        .into_iter::<Value>()
        .next()
    {
        None => return Some(PullDoc::default()),
        Some(found) => found.ok()?,
    };
    if first.is_null() {
        return Some(PullDoc::default());
    }
    if !first.is_object() {
        return None;
    }
    serde_json::from_value(first).ok()
}

/// sweep.json, as the list wants it: the row, or nothing when the file is
/// empty or says null or false. None when it cannot be read, or is no row.
fn read_sweep(file: &Path) -> Option<Sweep> {
    let text = fs::read_to_string(file).ok()?;
    let first = match serde_json::Deserializer::from_str(&text)
        .into_iter::<Value>()
        .next()
    {
        None => return Some(Sweep::Absent),
        Some(found) => found.ok()?,
    };
    if matches!(first, Value::Null | Value::Bool(false)) {
        return Some(Sweep::Absent);
    }
    if !first.is_object() {
        return None;
    }
    serde_json::from_value(first).ok().map(Sweep::Row)
}

/// What pull.json holds for one pull request of the list. None for a title
/// that is not text: nothing else of a list is read as a title.
pub(super) fn pull_file(pulls: &[Pull], n: u64) -> Option<String> {
    let pull = pulls.iter().find(|pull| pull.number == Some(n));
    let title = match pull {
        Some(pull) => pull.title()?,
        None => String::new(),
    };
    let url = pull.map_or("null", |pull| pull.url.as_str());
    Some(format!(
        "{{\"title\":{},\"url\":{url}}}\n",
        Value::String(title)
    ))
}

impl Preview {
    fn state_file(&self, n: &str) -> std::path::PathBuf {
        self.root.join(n).join("state.json")
    }

    pub(super) fn field(&self, n: &str, key: &str) -> String {
        first_state(&self.state_file(n)).map_or(String::new(), |state| state.word(key))
    }

    /// Written only when it differs, so "time" is when the state began. A
    /// state that was not written says why on standard error, so the line of
    /// the state is never printed for a state that is not on disk.
    pub(super) fn mark(&self, n: &str, sha: &str, state: &str, reason: &str) -> bool {
        let who = if n == MAIN {
            n.to_string()
        } else {
            format!("#{n}")
        };
        match self.write_state(n, sha, state, reason) {
            Ok(false) => {}
            Ok(true) if reason.is_empty() => say(format_args!("{who}: {state}")),
            Ok(true) => say(format_args!("{who}: {state} ({reason})")),
            Err(why) => {
                let _ = writeln!(
                    io::stderr(),
                    "console preview: {who}: the state {state} was not recorded: {why}"
                );
                return false;
            }
        }
        true
    }

    /// True when the state was written, false when it was already there, and
    /// the cause when it could not be written.
    fn write_state(&self, n: &str, sha: &str, state: &str, reason: &str) -> Result<bool, String> {
        if self.field(n, "sha") == sha && self.field(n, "state") == state {
            return Ok(false);
        }
        let dir = self.root.join(n);
        fs::create_dir_all(&dir)
            .map_err(|why| format!("cannot create {}: {why}", dir.display()))?;
        let pull = dir.join("pull.json");
        if !pull.is_file() {
            fs::write(&pull, "{}\n")
                .map_err(|why| format!("cannot write {}: {why}", pull.display()))?;
        }
        let (title, url) = read_pull(&pull)
            .and_then(|pull| pull.title_and_url())
            .ok_or_else(|| format!("{} is not an object of JSON", pull.display()))?;
        let digits = n.bytes().all(|b| b.is_ascii_digit());
        let mut row = json!({
            "number": if digits { n.parse().ok() } else { None::<u64> },
            "sha": sha, "state": state, "reason": reason, "time": stamp(),
            "title": title, "url": url,
        });
        if !digits {
            row["name"] = json!(n);
        }
        let file = self.state_file(n);
        edge::put(&file, &pretty(&row))
            .map_err(|why| format!("cannot write {}: {why}", file.display()))?;
        Ok(true)
    }

    /// A pull request that got a new title has it in its state, whatever the
    /// state is. No state began, so "time" stays and no line is written. A
    /// state that cannot be read is left for mark.
    pub(super) fn retitle(&self, n: &str) {
        let file = self.state_file(n);
        if !file.is_file() {
            return;
        }
        let pull = read_pull(&self.root.join(n).join("pull.json"));
        let new = pull.as_ref().map_or(String::new(), PullDoc::word_title);
        if self.field(n, "title") == new {
            return;
        }
        let Some((title, url)) = pull.as_ref().and_then(PullDoc::title_and_url) else {
            return;
        };
        let Some(mut state) = first_state(&file) else {
            return;
        };
        state.title = Some(title);
        state.url = Some(url);
        let _ = edge::put(&file, &pretty(&state));
    }

    /// Every state of a directory that holds one, in the order of their names.
    fn states(&self) -> Option<Vec<StateRow>> {
        let mut names: Vec<String> = fs::read_dir(&self.root)
            .ok()?
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.') && self.state_file(name).is_file())
            .collect();
        names.sort();
        let mut rows = Vec::new();
        for name in &names {
            rows.extend(values(&self.state_file(name))?);
        }
        Some(rows)
    }

    fn list(&self) -> Option<PreviewList> {
        let sweep = self.root.join("sweep.json");
        let last_sweep = if sweep.is_file() {
            match read_sweep(&sweep)? {
                Sweep::Absent => None,
                Sweep::Row(row) => Some(row),
            }
        } else {
            None
        };
        let (main, mut pulls): (Vec<StateRow>, Vec<StateRow>) = self
            .states()?
            .into_iter()
            .partition(|state| state.name.as_deref() == Some(MAIN));
        // A row of neither kind has no number to be sorted by, and the list is
        // not written.
        let of = |state: &StateRow| state.number.as_ref().and_then(Number::as_f64);
        if pulls.iter().any(|state| of(state).is_none()) {
            return None;
        }
        pulls.sort_by(|a, b| {
            of(b)
                .partial_cmp(&of(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let previews: Vec<PreviewRow> = main
            .into_iter()
            .chain(pulls)
            .map(|row| {
                let address = (row.state.as_deref() == Some("serving")).then(|| {
                    let name = match row.name.as_deref() {
                        Some(MAIN) => MAIN.to_string(),
                        _ => row.word("number"),
                    };
                    self.address(&name)
                });
                PreviewRow { row, address }
            })
            .collect();
        Some(PreviewList {
            generated_at: stamp(),
            disk: Disk {
                free_bytes: self.free.map(|kb| kb.saturating_mul(1024)),
                min_free_bytes: self.min_kb.saturating_mul(1024),
                low: self.low,
            },
            last_sweep,
            previews,
        })
    }

    pub(super) fn write_list(&self) -> bool {
        let Some(list) = self.list() else {
            return false;
        };
        edge::put(&self.live.join("previews.json"), &pretty(&list)).is_ok()
    }

    pub(super) fn write_sweep(&self, removed: u64) -> bool {
        let row = SweepRow {
            time: Some(stamp()),
            removed: Some(removed),
            rest: Map::new(),
        };
        edge::put(&self.root.join("sweep.json"), &pretty(&row)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::super::run::scratch;
    use super::*;

    fn state(preview: &Preview, n: &str) -> StateRow {
        first_state(&preview.state_file(n)).unwrap()
    }

    #[test]
    fn a_mark_writes_the_state_and_keeps_the_time_it_began() {
        let preview = scratch("mark");
        assert!(preview.mark("12", "abc", "building", ""));
        let first = state(&preview, "12");
        assert_eq!(first.number, Some(Number::from(12)));
        assert_eq!(first.sha.as_deref(), Some("abc"));
        assert_eq!(first.state.as_deref(), Some("building"));
        assert_eq!(first.reason.as_deref(), Some(""));
        assert_eq!(first.title, Some(json!("")));
        assert_eq!(first.url, Some(Value::Null));
        assert_eq!(first.name, None);

        let mut older = first.clone();
        older.time = Some("then".to_string());
        fs::write(
            preview.state_file("12"),
            serde_json::to_string(&older).unwrap(),
        )
        .unwrap();
        assert!(preview.mark("12", "abc", "building", "another reason"));
        assert_eq!(
            state(&preview, "12"),
            older,
            "the same state is not written"
        );
        assert!(preview.mark("12", "abc", "serving", ""));
        assert_ne!(state(&preview, "12").time, older.time);
    }

    #[test]
    fn a_mark_carries_the_title_and_main_has_a_name_and_no_number() {
        let preview = scratch("mark-main");
        fs::create_dir_all(preview.root.join("main")).unwrap();
        fs::write(
            preview.root.join("main/pull.json"),
            r#"{"title":"T","url":"u"}"#,
        )
        .unwrap();
        assert!(preview.mark("main", "abc", "no-recipe", "No file."));
        let row = state(&preview, "main");
        assert_eq!(row.number, None, "the null number reads as none");
        assert_eq!(row.name.as_deref(), Some("main"));
        assert_eq!(row.title, Some(json!("T")));
        assert_eq!(row.url, Some(json!("u")));
        assert_eq!(row.reason.as_deref(), Some("No file."));
    }

    #[test]
    fn a_pull_file_that_cannot_be_read_marks_nothing() {
        let preview = scratch("mark-bad");
        fs::create_dir_all(preview.root.join("12")).unwrap();
        for bad in ["not json", "[]", "\"text\"", "12"] {
            fs::write(preview.root.join("12/pull.json"), bad).unwrap();
            assert!(!preview.mark("12", "abc", "serving", ""), "{bad}");
        }
        assert!(!preview.state_file("12").exists());
        fs::write(preview.root.join("12/pull.json"), "").unwrap();
        assert!(
            preview.mark("12", "abc", "serving", ""),
            "empty is no title"
        );
    }

    #[test]
    fn a_state_that_cannot_be_written_names_the_cause_and_is_not_recorded() {
        let preview = scratch("mark-fails");
        fs::write(preview.root.join("12"), "a file").unwrap();
        let why = preview.write_state("12", "abc", "serving", "").unwrap_err();
        assert!(why.starts_with("cannot create "), "{why}");
        assert!(why.contains("/12: "), "{why}");
        assert!(!preview.mark("12", "abc", "serving", ""));

        fs::create_dir_all(preview.root.join("13")).unwrap();
        for bad in ["not json", "[]"] {
            fs::write(preview.root.join("13/pull.json"), bad).unwrap();
            let why = preview.write_state("13", "abc", "serving", "").unwrap_err();
            assert!(why.ends_with("pull.json is not an object of JSON"), "{why}");
        }
        assert!(!preview.state_file("13").exists());

        fs::create_dir_all(preview.state_file("14")).unwrap();
        let why = preview.write_state("14", "abc", "serving", "").unwrap_err();
        assert!(why.starts_with("cannot write "), "{why}");
        assert!(why.contains("state.json: "), "{why}");
        assert!(!preview.mark("14", "abc", "serving", ""));
        assert!(preview.state_file("14").is_dir());
        assert_eq!(preview.field("14", "state"), "");
    }

    #[test]
    fn a_recorded_state_says_it_was_written_and_then_that_it_was_there() {
        let preview = scratch("mark-written");
        assert_eq!(preview.write_state("12", "abc", "serving", ""), Ok(true));
        assert_eq!(preview.write_state("12", "abc", "serving", ""), Ok(false));
        assert!(preview.mark("12", "abc", "serving", ""));
        assert_eq!(preview.field("12", "state"), "serving");
    }

    #[test]
    fn a_new_title_changes_the_title_and_the_address_and_nothing_else() {
        let preview = scratch("retitle");
        assert!(preview.mark("12", "abc", "serving", ""));
        let was = state(&preview, "12");
        fs::write(
            preview.root.join("12/pull.json"),
            r#"{"title":"New","url":"https://x/12"}"#,
        )
        .unwrap();
        preview.retitle("12");
        let now = state(&preview, "12");
        assert_eq!(now.title, Some(json!("New")));
        assert_eq!(now.url, Some(json!("https://x/12")));
        assert_eq!(now.time, was.time);
        assert_eq!(now.state, was.state);
    }

    #[test]
    fn a_retitle_leaves_what_it_cannot_read() {
        let preview = scratch("retitle-bad");
        preview.retitle("12");
        assert!(!preview.state_file("12").exists(), "no state, none made");
        assert!(preview.mark("12", "abc", "serving", ""));
        fs::write(preview.root.join("12/pull.json"), r#"{"title":"New"}"#).unwrap();
        fs::write(preview.state_file("12"), "not json").unwrap();
        preview.retitle("12");
        assert_eq!(
            fs::read_to_string(preview.state_file("12")).unwrap(),
            "not json"
        );
    }

    #[test]
    fn a_title_is_cut_at_180_characters_and_must_be_text() {
        let pulls = super::super::read_pages(
            &json!([
                {"number": 12, "title": "ä".repeat(200), "html_url": "u"},
                {"number": 13, "html_url": null},
                {"number": 14, "title": 7},
                {"number": 15, "title": false, "html_url": {"b": [1, "x"], "a": 2}},
                {"number": 16, "html_url": false},
            ])
            .to_string(),
        )
        .unwrap();
        let file: Value = serde_json::from_str(&pull_file(&pulls, 12).unwrap()).unwrap();
        assert_eq!(file["title"].as_str().unwrap().chars().count(), 180);
        assert_eq!(file["url"], "u");
        assert_eq!(
            pull_file(&pulls, 13).unwrap(),
            "{\"title\":\"\",\"url\":null}\n"
        );
        assert_eq!(
            pull_file(&pulls, 99).unwrap(),
            "{\"title\":\"\",\"url\":null}\n",
            "not in the list is no title"
        );
        assert_eq!(pull_file(&pulls, 14), None);
        // An address is kept as GitHub gave it, whatever its type.
        assert_eq!(
            pull_file(&pulls, 15).unwrap(),
            "{\"title\":\"\",\"url\":{\"a\":2,\"b\":[1,\"x\"]}}\n"
        );
        assert_eq!(
            pull_file(&pulls, 16).unwrap(),
            "{\"title\":\"\",\"url\":null}\n"
        );
    }

    fn list_of(preview: &Preview) -> PreviewList {
        assert!(preview.write_list());
        serde_json::from_str(&fs::read_to_string(preview.live.join("previews.json")).unwrap())
            .unwrap()
    }

    #[test]
    fn the_list_has_main_first_then_the_newest_and_an_address_only_when_serving() {
        let mut preview = scratch("list");
        for (n, state) in [
            ("9", "serving"),
            ("100", "build-failed"),
            ("12", "serving"),
            ("main", "serving"),
        ] {
            assert!(preview.mark(n, "abc", state, ""));
        }
        preview.free = Some(2);
        preview.low = false;
        let list = list_of(&preview);
        let rows: Vec<(Option<Number>, Option<Option<String>>)> = list
            .previews
            .iter()
            .map(|row| (row.row.number.clone(), Some(row.address.clone())))
            .collect();
        assert_eq!(
            rows,
            [
                (
                    None,
                    Some(Some("https://uat-main.example.org/".to_string()))
                ),
                (Some(Number::from(100)), Some(None)),
                (
                    Some(Number::from(12)),
                    Some(Some("https://uat-12.example.org/".to_string()))
                ),
                (
                    Some(Number::from(9)),
                    Some(Some("https://uat-9.example.org/".to_string()))
                ),
            ]
        );
        assert_eq!(list.disk.free_bytes, Some(2048));
        assert_eq!(list.disk.min_free_bytes, 1024 * 1024);
        assert!(!list.disk.low);
        assert_eq!(list.last_sweep, None);
        assert!(list.generated_at.ends_with('Z'));
    }

    #[test]
    fn no_figure_is_null_and_low() {
        let mut preview = scratch("list-low");
        preview.free = None;
        preview.low = true;
        let list = list_of(&preview);
        assert_eq!(list.disk.free_bytes, None);
        assert!(list.disk.low);
        assert!(list.previews.is_empty());
    }

    #[test]
    fn the_last_sweep_is_in_the_list() {
        let preview = scratch("list-sweep");
        assert!(preview.write_sweep(3));
        assert_eq!(list_of(&preview).last_sweep.unwrap().removed, Some(3));
    }

    #[test]
    fn a_state_or_a_sweep_that_cannot_be_read_writes_no_list() {
        let preview = scratch("list-bad");
        fs::write(preview.live.join("previews.json"), "before").unwrap();
        assert!(preview.mark("12", "abc", "serving", ""));
        fs::write(preview.state_file("12"), "not json").unwrap();
        assert!(!preview.write_list());
        fs::write(preview.state_file("12"), r#"{"name":"odd"}"#).unwrap();
        assert!(
            !preview.write_list(),
            "a row with no number cannot be sorted"
        );
        fs::remove_file(preview.state_file("12")).unwrap();
        fs::write(preview.root.join("sweep.json"), "not json").unwrap();
        assert!(!preview.write_list());
        assert_eq!(
            fs::read_to_string(preview.live.join("previews.json")).unwrap(),
            "before"
        );
    }

    #[test]
    fn an_empty_state_is_no_row_and_the_list_is_still_written() {
        let preview = scratch("list-empty");
        assert!(preview.mark("12", "abc", "serving", ""));
        assert!(preview.mark("13", "abc", "serving", ""));
        for empty in ["", " \n"] {
            fs::write(preview.state_file("13"), empty).unwrap();
            let rows = list_of(&preview).previews;
            assert_eq!(rows.len(), 1, "{empty:?}");
            assert_eq!(rows[0].row.number, Some(Number::from(12)));
        }
    }

    #[test]
    fn a_state_of_two_objects_is_two_rows_as_jq_read_it() {
        let preview = scratch("list-two");
        fs::create_dir_all(preview.root.join("12")).unwrap();
        fs::write(
            preview.state_file("12"),
            "{\"number\":12}\n{\"number\":13}\n",
        )
        .unwrap();
        let numbers: Vec<Option<Number>> = list_of(&preview)
            .previews
            .iter()
            .map(|row| row.row.number.clone())
            .collect();
        assert_eq!(numbers, [Some(Number::from(13)), Some(Number::from(12))]);
    }

    #[test]
    fn a_state_that_is_a_null_or_not_an_object_writes_no_list() {
        let preview = scratch("list-null");
        assert!(preview.mark("12", "abc", "serving", ""));
        for bad in ["null", "[]", "12", "\"text\""] {
            fs::write(preview.state_file("12"), bad).unwrap();
            assert!(!preview.write_list(), "{bad}");
        }
    }

    #[test]
    fn a_directory_without_a_state_and_a_hidden_one_are_not_rows() {
        let preview = scratch("list-dirs");
        fs::create_dir_all(preview.root.join("repo.git")).unwrap();
        fs::create_dir_all(preview.root.join(".old")).unwrap();
        fs::write(preview.root.join(".old/state.json"), "not json").unwrap();
        assert!(list_of(&preview).previews.is_empty());
    }

    #[test]
    fn a_title_that_is_no_text_is_written_as_it_came() {
        let preview = scratch("mark-loose");
        fs::create_dir_all(preview.root.join("12")).unwrap();
        fs::write(
            preview.root.join("12/pull.json"),
            r#"{"title":7,"url":false}"#,
        )
        .unwrap();
        assert!(preview.mark("12", "abc", "serving", ""));
        let row = state(&preview, "12");
        assert_eq!(row.title, Some(json!(7)));
        // A false url is not there for jq's `//`, so the state holds null.
        assert_eq!(row.url, Some(Value::Null));
    }

    #[test]
    fn a_state_with_a_key_it_does_not_know_keeps_it_through_a_retitle() {
        let preview = scratch("retitle-keeps");
        fs::create_dir_all(preview.root.join("12")).unwrap();
        fs::write(
            preview.state_file("12"),
            "{\"time\":\"then\",\"custom\":{\"z\":1,\"a\":2}}\n",
        )
        .unwrap();
        fs::write(
            preview.root.join("12/pull.json"),
            r#"{"title":"New","url":"u"}"#,
        )
        .unwrap();
        preview.retitle("12");
        assert_eq!(
            fs::read_to_string(preview.state_file("12")).unwrap(),
            "{\n  \"custom\": {\n    \"a\": 2,\n    \"z\": 1\n  },\n  \"time\": \"then\",\n  \"title\": \"New\",\n  \"url\": \"u\"\n}\n",
            "the unknown key is kept, its keys sorted as serde_json writes them"
        );
    }

    #[test]
    fn a_word_loses_the_newlines_it_ends_with() {
        let preview = scratch("field-trim");
        fs::create_dir_all(preview.root.join("12")).unwrap();
        fs::write(
            preview.root.join("12/state.json"),
            "{\"sha\":\"abc\\n\\n\"}\n",
        )
        .unwrap();
        assert_eq!(preview.field("12", "sha"), "abc");
    }

    #[test]
    fn a_number_written_as_text_orders_no_list() {
        let preview = scratch("list-text-number");
        fs::create_dir_all(preview.root.join("12")).unwrap();
        fs::write(preview.root.join("12/state.json"), "{\"number\":\"12\"}\n").unwrap();
        assert!(
            !preview.write_list(),
            "jq's as_f64 says no to text, and the row has no number to sort by"
        );
    }

    #[test]
    fn a_sweep_that_is_false_is_not_there() {
        let preview = scratch("list-sweep-false");
        fs::write(preview.root.join("sweep.json"), "false").unwrap();
        assert!(preview.write_list());
        let list = serde_json::from_str::<PreviewList>(
            &fs::read_to_string(preview.live.join("previews.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(list.last_sweep, None, "jq's `//` passes false by");
    }
}
