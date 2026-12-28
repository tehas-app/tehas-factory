//! What a cycle is given of its issue's files, for tehas work (src/work.rs): the
//! way to $TEHAS_HOME/libexec/attach (console/attach), which holds which links
//! count, who may attach, how much an issue is given and what a file is, and
//! fetches. Here are the settings it is passed and what a start reads of its
//! answers. console/src/attach.rs is the same way for tehas plan. Who approved is
//! the caller's word: who applied the label (AGENTS.md rule 5).
//!
//! A reason here may be put on the issue, so it names no host path.

use crate::caps;
use crate::start::{is_record, record_value};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tehas_adapter_api::sockets::{Socket, CYCLE_MARK};
use tehas_core::call;
use tehas_core::events;
use tehas_core::home::{Home, State};
use tehas_ports::{Attachment, Blueprint, Got};

/// Why nothing can be checked without the program.
const NO_ATTACH: &str =
    "the issue's files could not be checked (the attachment checker is not installed)";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn env_or(name: &str, default: &str) -> String {
    let v = env(name);
    if v.is_empty() {
        default.to_string()
    } else {
        v
    }
}

/// The program, when it is there to run.
fn attach(home: &Path) -> Option<PathBuf> {
    if home.as_os_str().is_empty() {
        return None;
    }
    let bin = home.join("libexec/attach");
    tehas_core::file::runnable(&bin).then_some(bin)
}

/// Why a start waits when the site's list of a text's files could not be
/// read: an unread list is never taken for an empty one, so no checker
/// starts and the cycle says so.
fn list_unread(why: &tehas_ports::Outcome) -> String {
    format!(
        "the site's list of the issue's files could not be read: {}; no checker starts",
        tehas_adapter_api::caller::said(why)
    )
}

fn status_of(s: std::process::ExitStatus) -> i32 {
    s.code()
        .or_else(|| s.signal().map(|n| 128 + n))
        .unwrap_or(127)
}

/// Why a verb gave no answer. Said on the issue, so it names no host path.
#[derive(Debug, PartialEq)]
pub enum NoAnswer {
    NotInstalled,
    NotRun,
    TimedOut,
    Exited(i32),
    Unusable,
}

impl NoAnswer {
    pub fn says(&self, verb: &str) -> String {
        match self {
            NoAnswer::NotInstalled => "the attachment checker is not installed".to_string(),
            NoAnswer::NotRun => format!("attach: {verb} could not be run"),
            NoAnswer::TimedOut => {
                format!("attach: {verb} did not answer within {ASK_SECS} seconds")
            }
            NoAnswer::Exited(rc) => format!("attach: {verb} exited {rc}"),
            NoAnswer::Unusable => format!("attach: {verb} gave no answer that could be read"),
        }
    }
}

const ASK_SECS: u64 = 60;

/// One verb that fetches nothing, within 60 s: its answer when it is one line
/// with api 1, ok and that verb. What it says on its error stream is part of
/// the line, so a program that complains gives no answer.
fn ask(home: &Path, verb: &str, args: &[String]) -> Result<Value, NoAnswer> {
    ask_within(home, verb, args, ASK_SECS)
}

fn ask_within(home: &Path, verb: &str, args: &[String], secs: u64) -> Result<Value, NoAnswer> {
    let bin = attach(home).ok_or(NoAnswer::NotInstalled)?;
    let (mut reader, writer) = std::io::pipe().map_err(|_| NoAnswer::NotRun)?;
    let child = {
        let mut cmd = Command::new("timeout");
        cmd.args(["-k", "2", &secs.to_string()])
            .arg(&bin)
            .arg(verb)
            .args(args)
            .stdin(Stdio::null())
            .stdout(writer.try_clone().map_err(|_| NoAnswer::NotRun)?)
            .stderr(writer);
        // The child holds no token: the environment is closed, as the
        // fetch start's is, so no name of the caller rides the start. It
        // is marked as the cycle's own, so it rides the cycles' socket.
        tehas_core::attach_env::close(&mut cmd);
        cmd.env(CYCLE_MARK, Socket::Cycle.name());
        cmd.spawn()
    };
    let mut child = child.map_err(|_| NoAnswer::NotRun)?;
    let mut out = String::new();
    let _ = reader.read_to_string(&mut out);
    let status = child.wait().map_err(|_| NoAnswer::NotRun)?;
    // timeout's own statuses: 124 after TERM, 137 after the KILL of -k.
    match status_of(status) {
        0 => {}
        124 | 137 => return Err(NoAnswer::TimedOut),
        rc => return Err(NoAnswer::Exited(rc)),
    }
    let line = out.trim_end_matches('\n');
    if line.contains('\n') {
        return Err(NoAnswer::Unusable);
    }
    let v: Value = serde_json::from_str(line).map_err(|_| NoAnswer::Unusable)?;
    let ok = v.get("api").and_then(Value::as_f64) == Some(1.0)
        && v.get("ok") == Some(&Value::Bool(true))
        && v.get("verb").and_then(Value::as_str) == Some(verb);
    if ok {
        Ok(v)
    } else {
        Err(NoAnswer::Unusable)
    }
}

/// A field as `jq -r '.<key> // ""'` prints it.
fn word(v: &Value, key: &str) -> String {
    match v.get(key) {
        None | Some(Value::Null | Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// One verb that fetches, the issue on standard input, within a bound that
/// stops the child (TERM, then KILL) when it never answers. What curl says goes
/// to the cycle's log. Err is why nothing may start, and a program that gives
/// no answer is a reason too.
fn take(bin: &Path, verb: &str, args: &[&str], input: &str) -> Result<(), String> {
    let images = env_or("TEHAS_WORK_IMAGES", "1");
    take_within(bin, verb, args, input, &images, ASK_SECS)
}

/// take with the seconds of its bound and `--images` given to the child, so a
/// case can name a bound shorter than the one of a start.
fn take_within(
    bin: &Path,
    verb: &str,
    args: &[&str],
    input: &str,
    images: &str,
    secs: u64,
) -> Result<(), String> {
    let repo = env("TEHAS_REPO");
    let unchecked =
        |rc: i32| format!("the issue's files could not be checked (attach: {verb} exited {rc})");
    let mut child_args: Vec<String> = vec![
        verb.to_string(),
        "--attach".into(),
        bin.to_string_lossy().into_owned(),
        "--images".into(),
        images.to_string(),
    ];
    child_args.splice(1..1, args.iter().map(|a| a.to_string()));
    // The child holds no token: what it fetches, it fetches through the
    // adapter's socket, as its own caller with read scope alone. Its
    // environment is closed: the caller's names do not ride the start. It
    // is marked as the cycle's own, so it rides the cycles' socket and
    // counts with the cycles, never in a place kept for the console.
    let mark = [(
        std::ffi::OsStr::new(CYCLE_MARK),
        std::ffi::OsStr::new(Socket::Cycle.name()),
    )];
    let ran = call::run_input_closed_env(
        &bin.to_string_lossy(),
        &child_args,
        Some(input),
        Duration::from_secs(secs),
        &mark,
    );
    // What the checker said on its error stream goes to the cycle's log: a
    // check with no token says so there alone.
    for line in ran.err.lines().filter(|line| !line.is_empty()) {
        eprintln!("{}", tehas_core::mask::mask(line));
    }
    // A call that outlived its bound was stopped by it: the refusal names the
    // repository, the verb and the seconds waited on.
    if ran.status.is_none() {
        return Err(format!(
            "the issue's files could not be checked (attach: {verb} of {repo} gave no answer \
             within {secs} seconds)"
        ));
    }
    let rc = ran.status.unwrap_or(127);
    let answer = crate::loose::values::<Value>(&ran.out).unwrap_or_default();
    let said = answer.iter().rev().find(|v| {
        v.get("api").and_then(Value::as_f64) == Some(1.0)
            && v.get("ok") == Some(&Value::Bool(true))
            && v.get("verb").and_then(Value::as_str) == Some(verb)
    });
    match said {
        Some(v) if rc == 0 => match word(v, "why") {
            why if why.is_empty() => Ok(()),
            why => Err(why),
        },
        _ => Err(unchecked(rc)),
    }
}

/// An array of a record, as `(.<key> // [])` reads it: None for any other kind.
fn array_or_none<'a>(v: &'a Value, key: &str) -> Option<&'a [Value]> {
    match v.get(key) {
        None | Some(Value::Null | Value::Bool(false)) => Some(&[]),
        Some(Value::Array(a)) => Some(a),
        Some(_) => None,
    }
}

/// The two questions a start asks the site about its issue, asked through
/// the blueprints port by the caller's handles: the text the site holds,
/// and which of a text's links it holds as its own files.
pub struct Reader<'a> {
    pub read: &'a mut dyn FnMut() -> Got<Blueprint>,
    pub ask: &'a mut dyn FnMut(&str) -> Got<Vec<Attachment>>,
}

/// The text a start asks about: the answer it already read for the issue,
/// or the issue read through `read`, with the words the site holds in its
/// place.
fn issue_text(data: &str, read: &mut dyn FnMut() -> Got<Blueprint>) -> Result<String, String> {
    let unread = "the issue could not be read for its images";
    if data.is_empty() {
        return Ok(read().map_err(|_| unread)?.raw.unwrap_or_default());
    }
    let v: Value = serde_json::from_str(data).map_err(|_| unread)?;
    let body_ok = matches!(v.get("body"), None | Some(Value::Null | Value::String(_)));
    if !v.is_object() || !body_ok {
        return Err(unread.to_string());
    }
    Ok(data.to_string())
}

/// <dir> remade with a manifest that gives nothing, under `approval`.
fn gives_no_dir(issue: u64, dir: &Path, approval: &str) -> Result<(), String> {
    let unmade = "the directory for the issue's images could not be made";
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|_| unmade)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).map_err(|_| unmade)?;
    let manifest = dir.join("manifest.json");
    let text = attach::manifest::nothing(&issue.to_string(), approval, false);
    fs::write(&manifest, text).map_err(|_| unmade)?;
    fs::set_permissions(&manifest, fs::Permissions::from_mode(0o644)).map_err(|_| unmade)?;
    Ok(())
}

/// With no program: <dir> with a manifest that gives nothing, when the site
/// lists none of the text's links as attached. A record's links and the words
/// of a retry are what a start with one is given; else the reader asks `ask`,
/// the site's word on the blueprints port, and holds no link rule of its own.
/// An answer that could not be read starts no checker and says so. With no
/// answer kept, the issue is read through `read`, and its text as the site
/// holds it is what is asked about.
fn gives_nothing(
    issue: u64,
    dir: &Path,
    record: &str,
    data: &str,
    site: &mut Reader,
) -> Result<(), String> {
    let approval = if !record.is_empty() {
        let r = record_value(Path::new(record)).ok_or(NO_ATTACH)?;
        let mut given = 0;
        for key in ["links", "retry_context"] {
            given += array_or_none(&r, key).ok_or(NO_ATTACH)?.len();
        }
        if given != 0 {
            return Err(NO_ATTACH.to_string());
        }
        let field = |k: &str| r.get(k).cloned().unwrap_or(Value::Null);
        json!({"at": field("at"), "by": field("by"), "how": field("how")}).to_string()
    } else {
        let text = issue_text(data, site.read)?;
        match (site.ask)(&text) {
            Err(why) => return Err(list_unread(&why)),
            Ok(list) if !list.is_empty() => return Err(NO_ATTACH.to_string()),
            Ok(_) => {}
        }
        "null".to_string()
    };
    gives_no_dir(issue, dir, &approval)
}

/// Remake <dir> from the issue's text, with a manifest.json; Err is why
/// nothing may start. `approved` says an allowed account approved the text
/// with its label: the images are then taken whoever opened the issue. With
/// the dispatcher's approval record the links are the record's. `data` is the
/// answer the start already read for the issue, so it is not read again;
/// with none and no program, the issue is read through `read`. The checker
/// starts only when the site lists one of the text's links as attached:
/// `ask` is the site's word, asked through the blueprints port. An ask that
/// cannot be answered starts no checker and says so.
pub fn issue_images(
    home: &Path,
    issue: u64,
    dir: &Path,
    approved: &str,
    record: &str,
    data: &str,
    site: &mut Reader,
) -> Result<(), String> {
    let Some(bin) = attach(home) else {
        return gives_nothing(issue, dir, record, data, site);
    };
    if record.is_empty() {
        let text = issue_text(data, site.read)?;
        match (site.ask)(&text) {
            Err(why) => return Err(list_unread(&why)),
            Ok(list) if list.is_empty() => return gives_no_dir(issue, dir, "null"),
            Ok(_) => {}
        }
    }
    let (issue_str, repo, dir_str) = (issue.to_string(), env("TEHAS_REPO"), dir.to_string_lossy());
    let args: Vec<&str> = [
        issue_str.as_str(),
        dir_str.as_ref(),
        "--approved",
        approved,
        "--record",
        record,
        "--repo",
        &repo,
    ]
    .to_vec();
    take(&bin, "issue", &args, &format!("{data}\n"))
}

/// The word a cycle's start is refused with when a filed file is not what
/// its record pins: the issue is parked, and a person files again.
pub const FILES_CHANGED: &str = "plugin-files-changed";

/// What a plugin's record must be for a cycle to take its files: filed in
/// this issue, by an account that may label, the login holding the id
/// `state/account-ids` records for it, not closed, and pinning the hash the
/// line names.
fn takes(
    r: &Value,
    issue: u64,
    line: &tehas_core::plugin::draft::Files,
    allowed: &str,
    ids: &std::collections::BTreeMap<String, u64>,
) -> bool {
    let s = |k: &str| r.get(k).and_then(Value::as_str);
    let by = s("filed_by").unwrap_or("");
    let id = r.get("filed_by_id").and_then(Value::as_u64);
    s("plugin") == Some(line.plugin.as_str())
        && s("id") == Some(line.record.as_str())
        && r.get("issue").and_then(Value::as_u64) == Some(issue)
        && s("files_sha256") == Some(line.sha256.as_str())
        && r.get("closed_at").is_some_and(Value::is_null)
        && !by.is_empty()
        && events::allowed_in(allowed, by)
        && id.is_some()
        && tehas_core::accounts::id_of(ids, &tehas_core::accounts::key(by)) == id
}

/// A plugin's filed files for the cycle (plugin specification 1.0.0, v3,
/// "Drafted issues, and the prototype reaching a cycle"): each
/// `tehas-files:` line of the approved body whose record a person who may
/// label filed in this issue, copied from `state/plugin-files/` into
/// `<dir>/plugin-files/<plugin>/<id>/`, with `<dir>/plugin-files/manifest.json`.
/// The lines are read from `data`, the issue as the start held it to the
/// approval's body hash, never from a fresh read. A line no such record
/// matches gives nothing. Err, [`FILES_CHANGED`], when a record's files are
/// not what its hash pins: no cycle starts on files no one filed. `ids` are
/// the pairs of `state/account-ids`, which the start read before GitHub was
/// asked.
pub fn plugin_files(
    home: &Path,
    issue: u64,
    dir: &Path,
    record: &str,
    data: &str,
    ids: &std::collections::BTreeMap<String, u64>,
) -> Result<(), String> {
    plugin_files_of(
        home,
        issue,
        dir,
        record,
        data,
        &env("TEHAS_ALLOWED_LABELERS"),
        ids,
    )
}

fn plugin_files_of(
    home: &Path,
    issue: u64,
    dir: &Path,
    record: &str,
    data: &str,
    allowed: &str,
    ids: &std::collections::BTreeMap<String, u64>,
) -> Result<(), String> {
    if !is_record(record) {
        return Ok(());
    }
    let Some(approval) = record_value(Path::new(record)) else {
        return Ok(());
    };
    let Ok(answer) = serde_json::from_str::<Value>(data) else {
        return Ok(());
    };
    if approval.get("body_sha256").and_then(Value::as_str)
        != Some(tehas_core::approval::body_sha256(&answer).as_str())
    {
        return Ok(());
    }
    let body = answer.get("body").and_then(Value::as_str).unwrap_or("");
    let lines = tehas_core::plugin::draft::files_lines(body);
    if lines.is_empty() {
        return Ok(());
    }
    let records = crate::host::store(home, &tehas_core::verb::Verb::Records { issue })
        .map_err(|_| "the plugin records of this issue could not be read".to_string())?;
    let rows = records
        .get("records")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut given = Vec::new();
    for line in &lines {
        let Some(r) = rows.iter().find(|r| takes(r, issue, line, allowed, ids)) else {
            continue;
        };
        let src = Home::new(home)
            .state(State::PluginFiles)
            .join(&line.plugin)
            .join(&line.record);
        let dst = dir
            .join("plugin-files")
            .join(&line.plugin)
            .join(&line.record);
        let changed = |why: &str| {
            format!(
                "{FILES_CHANGED}: the files of {}/{} {why}",
                line.plugin, line.record
            )
        };
        let files = attach::plugin_files::copy(&src, &dst)
            .map_err(|why| changed(&format!("could not be taken: {why}")))?;
        if attach::plugin_files::tree_sha256(&files) != line.sha256 {
            let _ = fs::remove_dir_all(&dst);
            return Err(changed("are not the ones filed"));
        }
        given.push(json!({
            "plugin": line.plugin,
            "id": line.record,
            "sha256": line.sha256,
            "filed_by": r.get("filed_by"),
            "files": files.iter().map(|f| json!({"path": f.path, "bytes": f.bytes, "sha256": f.sha256})).collect::<Vec<_>>(),
        }));
    }
    if given.is_empty() {
        return Ok(());
    }
    let manifest = json!({"version": 1, "records": given});
    let path = dir.join("plugin-files/manifest.json");
    fs::write(
        &path,
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).unwrap_or_default()
        ),
    )
    .and_then(|()| fs::set_permissions(&path, fs::Permissions::from_mode(0o644)))
    .map_err(|_| "the manifest of the plugin files could not be written".to_string())
}

/// Whether the approval record gives the cycle comments: its retry_context
/// holds an entry, which console/attach makes comments.json of.
pub fn comments_given(record: &str) -> bool {
    is_record(record)
        && record_value(Path::new(record))
            .and_then(|r| {
                r.get("retry_context")
                    .and_then(Value::as_array)
                    .map(|a| !a.is_empty())
            })
            .unwrap_or(false)
}

/// Whether the record is a comments retry's: a retry tick that gives comments.
pub fn comments_retry(record: &str) -> bool {
    comments_given(record)
        && record_value(Path::new(record)).is_some_and(|r| {
            matches!(
                r.get("how").and_then(Value::as_str),
                Some("answer" | "reply")
            )
        })
}

/// <dir> remade with the record's comments.json and a manifest that lists no
/// file, for an instance that gives a cycle no images. Err is
/// why nothing may start.
pub fn comments_only(home: &Path, issue: u64, dir: &Path, record: &str) -> Result<(), String> {
    let unwritten =
        "the issue's comments could not be given (the attachment checker is not installed)";
    if attach(home).is_none() {
        return Err(unwritten.to_string());
    }
    let args = [
        issue.to_string(),
        dir.to_string_lossy().into_owned(),
        "--record".into(),
        record.to_string(),
        "--repo".into(),
        env("TEHAS_REPO"),
    ];
    let answer = ask(home, "comments", &args).map_err(|no| {
        format!(
            "the issue's comments could not be written ({})",
            no.says("comments")
        )
    })?;
    match word(&answer, "why") {
        why if why.is_empty() => Ok(()),
        why => Err(why),
    }
}

/// Whether the sandbox image carries the issue-comments polyfill: its
/// `tehas.rukas.polyfills` label names issue-comments@<version>. With an image
/// whose runner lists issueComments (trail-openers/pi-rukas#2020) the polyfill
/// is not asked about.
pub fn polyfill_label(image: &str) -> bool {
    let format = format!("{{{{index .Config.Labels \"{}\"}}}}", caps::POLYFILLS);
    inspect(image, &format).is_some_and(|label| polyfilled(&label))
}

/// The image's labels as one JSON object, or empty when Docker does not say.
pub fn image_labels(image: &str) -> String {
    inspect(image, "{{json .Config.Labels}}").unwrap_or_default()
}

/// A docker that does not answer is as one that does not say.
fn inspect(image: &str, format: &str) -> Option<String> {
    let out = Command::new("timeout")
        .args([
            "-k", "2", "10", "docker", "image", "inspect", "--format", format, image,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    out.ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Whether a `tehas.rukas.polyfills` label names the issue-comments polyfill.
fn polyfilled(label: &str) -> bool {
    caps::polyfills(label).contains(&"issue-comments")
}

/// Err, with the reason, when the kept manifest and <dir>'s are of the same
/// approval and a link gave other bytes this time. A program that cannot
/// answer has not held the link to its bytes, so the start stops.
pub fn changed(home: &Path, kept: &Path, dir: &Path) -> Result<(), String> {
    if !is_record(&kept.to_string_lossy()) {
        return Ok(());
    }
    let manifest = dir.join("manifest.json");
    // Nothing given has no bytes to hold to the kept manifest.
    if attach(home).is_none() {
        let given = fs::read_to_string(&manifest)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let empty = given.as_ref().is_some_and(|m| {
            let images = match m.get("images") {
                None | Some(Value::Null) => Some(0),
                Some(Value::Array(a)) => Some(a.len()),
                Some(_) => None,
            };
            let files = array_or_none(m, "files").map(<[Value]>::len);
            images.zip(files).is_some_and(|(i, f)| i + f == 0)
        });
        if empty {
            return Ok(());
        }
    }
    let args = [kept, &manifest].map(|p| p.to_string_lossy().into_owned());
    let answer = ask(home, "changed", &args).map_err(|no| {
        format!(
            "the kept manifest could not be compared ({})",
            no.says("changed")
        )
    })?;
    match word(&answer, "link") {
        link if link.is_empty() => Ok(()),
        link => Err(format!(
            "{link} gave other bytes than when this approval was first fetched"
        )),
    }
}

/// What a cycle given no images was not given.
pub enum Gap {
    /// The line that says the gap. The manifest at <file> says the same.
    Said(String),
    /// No record, an issue that links nothing, a link in place of the file.
    Nothing,
    /// No answer, and why. Exited: the program could not read the record or
    /// the kept manifest, or write <file>.
    Unread(NoAnswer),
}

pub fn left_out(home: &Path, issue: u64, file: &Path, record: &str) -> Gap {
    if !is_record(record) {
        return Gap::Nothing;
    }
    let args = [
        issue.to_string(),
        file.to_string_lossy().into_owned(),
        record.to_string(),
        "--images".into(),
        env_or("TEHAS_WORK_IMAGES", "0"),
    ];
    match ask(home, "left-out", &args) {
        Err(no) => Gap::Unread(no),
        Ok(a) => match word(&a, "gap") {
            gap if gap.is_empty() => Gap::Nothing,
            gap => Gap::Said(gap),
        },
    }
}

/// The comment that says what <what> was given and whether it was shown, or
/// nothing: `reads` is the image's own word ([`reads_images`]).
pub fn said(home: &Path, dir: &Path, what: &str, reads: &str) -> String {
    let args = [
        dir.to_string_lossy().into_owned(),
        what.to_string(),
        "--reads".into(),
        reads.to_string(),
        "--build".into(),
        home.join("sandbox/build.sh").to_string_lossy().into_owned(),
    ];
    ask(home, "said", &args).map_or(String::new(), |a| word(&a, "text"))
}

/// Whether the pi-rukas in the sandbox image reads the manifest tehas writes:
/// "1", "0", or nothing when the image's label does not say.
pub fn reads_images() -> String {
    let format =
        "{{index .Config.Labels \"tehas.rukas\"}}|{{index .Config.Labels \"tehas.rukas.images\"}}";
    let text = inspect(&env("PI_ENSEMBLE_IMAGE"), format).unwrap_or_default();
    let line = text.lines().next().unwrap_or("");
    match line.split_once('|') {
        Some((_, w @ ("1" | "0"))) => w.to_string(),
        _ => String::new(),
    }
}

/// Whether the dispatcher's record of a start was given by an allowed account,
/// or by the millwright on a person's approval: the images and files it links
/// are then taken whoever opened the issue.
pub fn record_approves(record: &str) -> bool {
    let by = record_value(Path::new(record))
        .and_then(|r| r.get("by").and_then(|b| b.as_str().map(String::from)))
        .unwrap_or_default();
    allowed(&by) || (millwright_is(&by) && millwright_base(record))
}

/// Whether <login> is one of TEHAS_ALLOWED_LABELERS.
pub fn allowed(login: &str) -> bool {
    events::allowed_in(&env("TEHAS_ALLOWED_LABELERS"), login)
}

/// Whether <login> is the millwright's account, with or without [bot].
fn millwright_is(login: &str) -> bool {
    same_account(&env("TEHAS_MILLWRIGHT_LOGIN"), login)
}

/// A GitHub App's login is <slug>[bot] to REST and <slug> to GraphQL.
fn same_account(millwright: &str, login: &str) -> bool {
    let bare = |l: &'_ str| l.strip_suffix("[bot]").unwrap_or(l).to_string();
    !millwright.is_empty() && bare(login) == bare(millwright)
}

fn shaped(v: &Value, key: &str, ok: impl Fn(&str) -> bool) -> bool {
    v.get(key)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty() && ok(s))
}

/// The row a start rests on: `row` itself when a person or the host gave
/// it, `rests_on` when the millwright, a refresh or a retry did. A derived
/// row is no base of its own. None for a kind that is no base, or a derived
/// row with no root.
pub fn root<'a>(row: &'a Value, rests_on: &'a Value) -> Option<&'a Value> {
    let how = row.get("how").and_then(Value::as_str);
    let derived = matches!(how, Some("millwright" | "refresh" | "outage-retry"));
    let root = if derived { rests_on } else { row };
    shaped(root, "how", |s| {
        matches!(s, "approved" | "host" | "answer" | "reply")
    })
    .then_some(root)
}

/// Whether the account `by` of a [`root`] of kind `how` stands on the list
/// `allowed` now. The host's approval (#1967) names no account to allow: its
/// kind is what makes it stand.
pub(crate) fn stands(how: &str, by: &str, allowed: &str) -> bool {
    how == "host" || events::allowed_in(allowed, by)
}

/// Whether a record rests on a person's approval [`base`] takes. A row
/// whose proof is the word `comment` stands as a base only while the
/// instance has comment approval on.
fn millwright_base(record: &str) -> bool {
    is_record(record)
        && record_value(Path::new(record))
            .and_then(|r| {
                base(
                    &r,
                    &env("TEHAS_ALLOWED_LABELERS"),
                    tehas_core::settings::rules::switch(&env("TEHAS_COMMENT_APPROVAL"))
                        .unwrap_or(false),
                )
            })
            .is_some()
}

/// The person's approval a record rests on, {at, by, how, body_sha256}: its
/// [`root`]. None for a missing record, a link, a shape it does not know, a
/// row with no proof, a comment row while comment approval is off, or an
/// account that does not stand on the list now ([`stands`]).
fn base(r: &Value, allowed: &str, comment_approval: bool) -> Option<Value> {
    let base = root(r, r.get("rests_on").unwrap_or(&Value::Null))?;
    let ok = shaped(base, "at", |s| {
        s.bytes()
            .all(|b| b.is_ascii_digit() || b"T:.Z-".contains(&b))
    }) && shaped(base, "by", |s| {
        s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }) && shaped(base, "proof", |s| {
        tehas_core::approval::base_proven(Some(s), comment_approval)
    }) && shaped(base, "body_sha256", |s| {
        s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    });
    let word = |k: &str| base.get(k).and_then(Value::as_str).unwrap_or_default();
    (ok && stands(word("how"), word("by"), allowed)).then(|| {
        let field = |k: &str| base.get(k).cloned().unwrap_or(Value::Null);
        json!({"at": field("at"), "by": field("by"), "how": field("how"),
            "body_sha256": field("body_sha256")})
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;
    use tehas_ports::{BlueprintNo, Depth};

    #[test]
    fn only_a_versioned_issue_comments_entry_is_the_polyfill() {
        assert!(polyfilled("issue-comments@0.1.0"));
        assert!(polyfilled("other@1 issue-comments@0.1.0\n"));
        assert!(polyfilled("other@1,issue-comments@2"));
        for no in [
            "",
            "<no value>",
            "issue-comments",
            "issue-comments@",
            "my-issue-comments@1",
        ] {
            assert!(!polyfilled(no), "{no}");
        }
    }

    #[test]
    fn a_field_reads_as_jq_prints_it() {
        let v = json!({"s": "x", "n": 3, "null": null, "f": false});
        assert_eq!(word(&v, "s"), "x");
        assert_eq!(word(&v, "n"), "3");
        assert_eq!(word(&v, "null"), "");
        assert_eq!(word(&v, "f"), "");
        assert_eq!(word(&v, "none"), "");
    }

    #[test]
    fn the_millwright_is_its_account_in_both_forms_and_no_other() {
        for setting in ["acme-millwright", "acme-millwright[bot]"] {
            for (login, yes) in [
                ("acme-millwright", true),
                ("acme-millwright[bot]", true),
                ("acme-millwright[bot][bot]", false),
                ("acme-millwright2", false),
                ("acme-millwright2[bot]", false),
                ("acme-millwrigh", false),
                ("[bot]", false),
                ("bot", false),
                ("", false),
            ] {
                assert_eq!(same_account(setting, login), yes, "{setting} {login}");
            }
        }
        assert!(!same_account("", ""));
        assert!(!same_account("", "alice"));
    }

    /// A home with one filed prototype, an approval of a body that names it,
    /// and a store that answers the record as `row` edits it.
    struct Filed {
        d: TestDir,
        record: String,
        answer: String,
    }

    fn filed(name: &str, row: impl Fn(&mut Value)) -> Filed {
        let d = TestDir::new(&format!("gives-plugin-files-{name}"));
        let src = Home::new(d.path())
            .state(State::PluginFiles)
            .join("pageticket/p-1");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("v2.html"), "<p>the prototype</p>").unwrap();
        fs::write(src.join("notes.md"), "# notes").unwrap();
        let scratch = d.path().join("scratch");
        let tree =
            attach::plugin_files::tree_sha256(&attach::plugin_files::copy(&src, &scratch).unwrap());
        fs::remove_dir_all(&scratch).unwrap();
        fs::write(
            Home::new(d.path()).state(State::AccountIds),
            "alice 583231\n",
        )
        .unwrap();
        let body = format!("Make it so.\n\ntehas-files: pageticket/p-1 {tree}\n");
        let answer = json!({"body": body}).to_string();
        let record = d.path().join("record.json");
        let approval = json!({"at": "2026-11-21T00:00:00Z", "by": "alice", "how": "approved", "links": [],
            "body_sha256": tehas_core::approval::body_sha256(&json!({"body": body}))});
        fs::write(&record, approval.to_string()).unwrap();
        let mut r = json!({"plugin": "pageticket", "id": "p-1", "kind": "prototype", "issue": 7,
            "files_sha256": tree, "filed_by": "alice", "filed_by_id": 583231, "closed_at": null});
        row(&mut r);
        let store = d.path().join("libexec/store");
        fs::create_dir_all(store.parent().unwrap()).unwrap();
        let said = json!({"api": 1, "verb": "records", "ok": true, "records": [r]}).to_string();
        tehas_core::testing::write_exe(&store, format!("#!/bin/sh\ncat <<'EOF'\n{said}\nEOF\n"))
            .unwrap();
        Filed {
            record: record.to_string_lossy().into_owned(),
            answer,
            d,
        }
    }

    fn take(f: &Filed) -> Result<(), String> {
        let ids = tehas_core::accounts::read_checked(f.d.path()).unwrap();
        plugin_files_of(
            f.d.path(),
            7,
            &f.d.path().join("given"),
            &f.record,
            &f.answer,
            "alice bob",
            &ids,
        )
    }

    #[test]
    fn a_prototype_a_person_filed_is_given_beside_the_attachments() {
        let f = filed("ok", |_| {});
        assert_eq!(take(&f), Ok(()));
        let given = f.d.path().join("given/plugin-files");
        assert_eq!(
            fs::read_to_string(given.join("pageticket/p-1/v2.html")).unwrap(),
            "<p>the prototype</p>"
        );
        let m: Value =
            serde_json::from_str(&fs::read_to_string(given.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(m["version"], 1);
        assert_eq!(m["records"][0]["plugin"], "pageticket");
        assert_eq!(m["records"][0]["filed_by"], "alice");
        assert_eq!(m["records"][0]["files"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn only_a_record_a_labeller_filed_in_this_issue_counts_and_nothing_else_is_given() {
        type Edit = Box<dyn Fn(&mut Value)>;
        let cases: Vec<(&str, Edit)> = vec![
            (
                "not-allowed",
                Box::new(|r| r["filed_by"] = json!("mallory")),
            ),
            ("other-id", Box::new(|r| r["filed_by_id"] = json!(9))),
            ("no-id", Box::new(|r| r["filed_by_id"] = Value::Null)),
            ("unfiled", Box::new(|r| r["filed_by"] = Value::Null)),
            ("other-issue", Box::new(|r| r["issue"] = json!(8))),
            (
                "closed",
                Box::new(|r| r["closed_at"] = json!(1_792_000_000)),
            ),
            (
                "other-hash",
                Box::new(|r| r["files_sha256"] = json!("b".repeat(64))),
            ),
        ];
        for (name, edit) in cases {
            let f = filed(name, edit);
            assert_eq!(take(&f), Ok(()), "{name}");
            assert!(!f.d.path().join("given/plugin-files").exists(), "{name}");
        }
    }

    #[test]
    fn the_lines_count_only_in_the_approved_body_and_with_a_record_of_it() {
        // A line added after the label: the body is not the one approved.
        let mut f = filed("edited", |_| {});
        let mut answer: Value = serde_json::from_str(&f.answer).unwrap();
        answer["body"] = json!(format!("{} ", answer["body"].as_str().unwrap()));
        f.answer = answer.to_string();
        assert_eq!(take(&f), Ok(()));
        assert!(!f.d.path().join("given/plugin-files").exists());
        // No approval record: a run by hand is given no plugin's files.
        let mut f = filed("no-record", |_| {});
        f.record = String::new();
        assert_eq!(take(&f), Ok(()));
        assert!(!f.d.path().join("given/plugin-files").exists());
    }

    #[test]
    fn files_changed_after_filing_stop_the_start() {
        let f = filed("changed", |_| {});
        fs::write(
            Home::new(f.d.path())
                .state(State::PluginFiles)
                .join("pageticket/p-1/v2.html"),
            "<p>other</p>",
        )
        .unwrap();
        let why = take(&f).unwrap_err();
        assert!(why.starts_with(FILES_CHANGED), "{why}");
        assert!(
            !why.contains(&f.d.path().to_string_lossy().into_owned()),
            "names no host path: {why}"
        );
        assert!(!f
            .d
            .path()
            .join("given/plugin-files/pageticket/p-1")
            .exists());
        // A link put among them stops it too.
        let f = filed("linked", |_| {});
        std::os::unix::fs::symlink(
            "/etc/passwd",
            Home::new(f.d.path())
                .state(State::PluginFiles)
                .join("pageticket/p-1/x"),
        )
        .unwrap();
        assert!(take(&f).unwrap_err().starts_with(FILES_CHANGED));
    }

    /// A file that is not there records no id: nothing is given, and the
    /// start goes on. One there that cannot be read stops the start before
    /// this is asked (tests/work_approval.rs).
    #[test]
    fn an_account_ids_file_that_is_not_there_gives_nothing() {
        let f = filed("ids-none", |_| {});
        fs::remove_file(Home::new(f.d.path()).state(State::AccountIds)).unwrap();
        assert_eq!(take(&f), Ok(()));
        assert!(!f.d.path().join("given/plugin-files").exists());
    }

    fn person(by: &str) -> Value {
        json!({"at": "2026-10-01T00:00:00Z", "by": by, "how": "approved",
            "body_sha256": "a".repeat(64), "links": [], "proof": "event"})
    }

    #[test]
    fn a_record_rests_on_the_persons_approval_in_each_shape_a_start_has() {
        let millwright = json!({"at": "2026-10-02T00:00:00Z", "by": "tehas-millwright", "how": "millwright",
            "body_sha256": "a".repeat(64), "rests_on": person("alice")});
        let refresh = json!({"at": "2026-10-01T00:00:00Z", "by": "alice", "how": "refresh",
            "body_sha256": "a".repeat(64), "refreshes": 1, "rests_on": person("alice")});
        for mut shape in [person("alice"), millwright, refresh] {
            shape["driver"] = json!("lean");
            let got = base(&shape, "alice bob", true).expect("an approval");
            assert_eq!(got["by"], "alice");
            assert_eq!(got["how"], "approved");
        }
    }

    /// #1967: the host's approval is a base with no account on the list.
    #[test]
    fn the_hosts_approval_is_a_base_without_an_allowed_account() {
        let mut host = person("host");
        host["how"] = json!("host");
        let millwright = json!({"at": "2026-10-02T00:00:00Z", "by": "tehas-millwright", "how": "millwright",
            "body_sha256": "a".repeat(64), "rests_on": host.clone()});
        for shape in [host, millwright] {
            let got = base(&shape, "alice", true).expect("an approval");
            assert_eq!(got["how"], "host");
        }
        assert!(base(&person("host"), "alice", true).is_none());
    }

    #[test]
    fn an_approval_that_is_not_one_is_refused() {
        assert!(base(&person("alice"), "bob", true).is_none());
        assert!(base(&person("alice\n"), "alice", true).is_none());
        assert!(base(&person("al ice"), "al ice", true).is_none());
        assert!(base(
            &json!({"how": "millwright", "rests_on": null}),
            "alice",
            true
        )
        .is_none());
        assert!(base(
            &json!({"how": "fixer", "rests_on": person("alice")}),
            "alice",
            true,
        )
        .is_none());
        let mut odd = person("alice");
        odd["how"] = json!("millwright-tick");
        assert!(base(&odd, "alice", true).is_none());
        let mut short = person("alice");
        short["body_sha256"] = json!("abc");
        assert!(base(&short, "alice", true).is_none());
    }

    /// Design step 5: a row of no proof is no base, a retry row is no base
    /// of its own, and the root it rests on must hold proof and stand.
    #[test]
    fn a_base_holds_proof_and_a_retry_row_reads_its_root() {
        // The row of a store of before the proof, or of a claim of no event.
        let mut none = person("alice");
        none.as_object_mut().unwrap().remove("proof");
        assert!(base(&none, "alice", true).is_none());
        // A retry row is no base of its own, with a root or without one.
        let mut retry = person("alice");
        retry["how"] = json!("outage-retry");
        assert!(base(&retry, "alice", true).is_none());
        retry["rests_on"] = person("alice");
        assert_eq!(base(&retry, "alice", true).unwrap()["how"], "approved");
        // The root must hold proof and stand on the list.
        let mut off = person("alice");
        off["how"] = json!("outage-retry");
        off["rests_on"] = person("mallory");
        assert!(base(&off, "alice", true).is_none());
        let mut unproven = person("alice");
        unproven["how"] = json!("outage-retry");
        unproven["rests_on"] = {
            let mut r = person("alice");
            r.as_object_mut().unwrap().remove("proof");
            r
        };
        assert!(base(&unproven, "alice", true).is_none());
        // The host's own row names no account to allow.
        let mut host = person("host");
        host["how"] = json!("host");
        host["proof"] = json!("host");
        assert_eq!(base(&host, "", true).unwrap()["how"], "host");
    }

    /// With `TEHAS_COMMENT_APPROVAL=on` a person's comment row is a
    /// base of its own.
    #[test]
    fn a_comment_row_is_a_base_with_comment_approval_on() {
        let mut said = person("alice");
        said["proof"] = json!("comment");
        assert!(base(&said, "alice", true).is_some());
    }

    /// With the setting off a comment row is still no base, exactly
    /// as before comment approval.
    #[test]
    fn a_comment_row_is_no_base_with_comment_approval_off() {
        let mut said = person("alice");
        said["proof"] = json!("comment");
        assert!(base(&said, "alice", false).is_none());
    }

    /// A scratch directory of its own, with no program in it: a home with no
    /// libexec/attach.
    fn scratch(name: &str) -> TestDir {
        TestDir::new(&format!("gives-{name}"))
    }

    fn manifest(dir: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap()
    }

    /// The site's answer that lists no file of the text.
    fn asked_none(_text: &str) -> Got<Vec<Attachment>> {
        Ok(Vec::new())
    }

    /// The site's answer that could not be had: no checker ever starts on
    /// it, and the reader says so.
    fn asked_unread(_text: &str) -> Got<Vec<Attachment>> {
        Err(tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Unreachable,
            sent: tehas_ports::Sent::No,
        })
    }

    /// An ask that must never be made: the record's links decide.
    fn never_asked(_text: &str) -> Got<Vec<Attachment>> {
        panic!("the record's links decide: the site is not asked")
    }

    /// The site's word through the blueprints port of `site`: it lists what
    /// it holds as its own, and nothing the text merely links.
    fn asked_of(site: &impl tehas_ports::Site) -> impl FnMut(&str) -> Got<Vec<Attachment>> + '_ {
        use tehas_ports::{Actor, Caller, Scope};
        let h = site
            .blueprints(&Actor::Ours(Scope::Read), Caller::new("gives"))
            .unwrap();
        move |t| h.attachments_in(t)
    }

    /// The key of item `n` of a law's world.
    fn number(n: u64) -> tehas_ports::TicketKey {
        tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
    }

    /// A home whose libexec/attach is a stub that marks its runs in `mark`
    /// and answers nothing.
    fn stub_home(name: &str, mark: &Path) -> TestDir {
        let d = scratch(name);
        fs::create_dir_all(d.join("libexec")).unwrap();
        let bin = d.join("libexec/attach");
        fs::write(
            &bin,
            format!("#!/bin/sh\necho take >> {}\nexit 0\n", mark.display()),
        )
        .unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        d
    }

    #[test]
    fn with_no_program_an_issue_that_links_nothing_gets_a_manifest_that_gives_nothing() {
        let d = scratch("nothing");
        let dir = d.join("images");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("old.png"), "x").unwrap();
        let body = r#"{"body":"No link here, and https://github.com/acme/widget/pull/3 is no attachment"}"#;
        assert_eq!(
            issue_images(
                &d,
                7,
                &dir,
                "approved",
                "",
                body,
                &mut Reader {
                    read: &mut unasked,
                    ask: &mut asked_none
                }
            ),
            Ok(())
        );
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["manifest.json"]);
        assert_eq!(
            manifest(&dir),
            json!({"version": 1, "images": [], "leftOut": [], "linksUnavailable": "The text links no file of the code host's storage.", "issue": 7, "approval": null, "leftOutMore": 0})
        );
        // Nothing was given, so the comment of what was given says nothing.
        assert_eq!(said(&d, &dir, "cycle", "1"), "");
    }

    /// The site's list decides, never the shape of the text: an unlisted
    /// link of any shape lets the start on, and the start stops only for a
    /// file the site lists as its own.
    #[test]
    fn with_no_program_the_start_stops_only_for_a_file_the_site_lists() {
        let d = scratch("links");
        let dir = d.join("images");
        for link in [
            "https://github.com/user-attachments/assets/1",
            "https://github.com/user-attachments/files/2/a.md",
            "https://github.com/acme/widget/assets/3/a.png",
            "https://github.com/acme/widget/files/4/a.zip",
            "https://user-images.githubusercontent.com/5/a.png",
        ] {
            let body = json!({"body": format!("See {link}")}).to_string();
            // The site holds nothing of this text: its shape alone holds
            // nothing back.
            let w = site_with(&format!("See {link}"));
            let site = tehas_ports::fake::FakeSite::new(&w);
            assert_eq!(
                issue_images(
                    &d,
                    7,
                    &dir,
                    "approved",
                    "",
                    &body,
                    &mut Reader {
                        read: &mut unasked,
                        ask: &mut asked_of(&site)
                    }
                ),
                Ok(()),
                "{link}: an unlisted link stopped the start"
            );
            // The site lists the link as its store's: with no program
            // nothing can be checked, and the start stops.
            assert!(w.list_file(&number(7), link));
            assert_eq!(
                issue_images(
                    &d,
                    7,
                    &dir,
                    "approved",
                    "",
                    &body,
                    &mut Reader {
                        read: &mut unasked,
                        ask: &mut asked_of(&site)
                    }
                ),
                Err(NO_ATTACH.to_string()),
                "{link}: a listed file went unchecked"
            );
        }
        // The reason may be put on the issue: it names no path of the host.
        assert!(!NO_ATTACH.contains('/'));
    }

    /// A cycle that cannot ask starts no checker and says so: no manifest
    /// is made, and the words name the list that could not be read.
    #[test]
    fn with_no_program_a_cycle_that_cannot_ask_starts_no_checker_and_says_so() {
        let d = scratch("ask-unread");
        let dir = d.join("images");
        let body = r#"{"body":"plain words"}"#;
        let why = issue_images(
            &d,
            7,
            &dir,
            "approved",
            "",
            body,
            &mut Reader {
                read: &mut unasked,
                ask: &mut asked_unread,
            },
        )
        .unwrap_err();
        assert!(
            why.contains("the site's list of the issue's files could not be read"),
            "{why}"
        );
        assert!(why.contains("no checker starts"), "{why}");
        assert!(!dir.join("manifest.json").exists(), "a manifest was made");
        // The reason may be put on the issue: it names no path of the host.
        assert!(!why.contains('/'), "{why}");
    }

    /// The checker starts only when the site lists one of the text's links:
    /// with none listed the start goes on without the program, and an ask
    /// that cannot be answered leaves the program untouched.
    #[test]
    fn the_checker_starts_only_when_the_site_lists_a_file_of_the_text() {
        let md = scratch("checker-mark");
        let mark = md.join("takes");
        let d = stub_home("checker", &mark);
        let dir = d.join("images");
        let body = r#"{"body":"see https://github.com/user-attachments/files/2/a.md"}"#;
        let w = site_with("see https://github.com/user-attachments/files/2/a.md");
        let site = tehas_ports::fake::FakeSite::new(&w);
        // Nothing listed: no checker starts, and the manifest says nothing.
        assert_eq!(
            issue_images(
                &d,
                7,
                &dir,
                "approved",
                "",
                body,
                &mut Reader {
                    read: &mut unasked,
                    ask: &mut asked_of(&site)
                }
            ),
            Ok(())
        );
        assert!(!mark.exists(), "the checker started with nothing listed");
        assert!(dir.join("manifest.json").exists());
        // Listed: the checker is asked.
        assert!(w.list_file(
            &number(7),
            "https://github.com/user-attachments/files/2/a.md"
        ));
        let _ = issue_images(
            &d,
            7,
            &dir,
            "approved",
            "",
            body,
            &mut Reader {
                read: &mut unasked,
                ask: &mut asked_of(&site),
            },
        );
        assert!(mark.exists(), "the checker did not start for a listed file");
        // An ask that cannot be answered starts no checker and says so.
        fs::remove_file(&mark).unwrap();
        let why = issue_images(
            &d,
            7,
            &dir,
            "approved",
            "",
            body,
            &mut Reader {
                read: &mut unasked,
                ask: &mut asked_unread,
            },
        )
        .unwrap_err();
        assert!(why.contains("could not be read"), "{why}");
        assert!(!mark.exists(), "the checker started on an unread list");
    }

    #[test]
    fn with_no_program_an_issue_that_cannot_be_read_stops_the_start() {
        let d = scratch("unread");
        let dir = d.join("images");
        for data in ["[1]", "nonsense", r#"{"body":7}"#] {
            assert_eq!(
                gives_nothing(
                    7,
                    &dir,
                    "",
                    data,
                    &mut Reader {
                        read: &mut unasked,
                        ask: &mut never_asked
                    }
                ),
                Err("the issue could not be read for its images".to_string()),
                "{data}"
            );
        }
    }

    #[test]
    fn with_no_program_a_record_decides_what_there_is_to_give_not_the_body() {
        let d = scratch("record");
        let dir = d.join("images");
        let record = d.join("record.json");
        let path = record.to_string_lossy().into_owned();
        let mut r = json!({"at": "2026-10-14T00:00:00Z", "by": "alice", "how": "approved",
            "body_sha256": "a".repeat(64), "links": ["https://github.com/user-attachments/assets/1111"]});
        fs::write(&record, r.to_string()).unwrap();
        assert_eq!(
            issue_images(
                &d,
                7,
                &dir,
                "approved",
                &path,
                r#"{"body":"no link"}"#,
                &mut Reader {
                    read: &mut unasked,
                    ask: &mut never_asked
                }
            ),
            Err(NO_ATTACH.to_string())
        );
        r["links"] = json!([]);
        fs::write(&record, r.to_string()).unwrap();
        let linked = r#"{"body":"https://github.com/user-attachments/files/9/any.zip"}"#;
        assert_eq!(
            issue_images(
                &d,
                7,
                &dir,
                "approved",
                &path,
                linked,
                &mut Reader {
                    read: &mut unasked,
                    ask: &mut never_asked
                }
            ),
            Ok(())
        );
        assert_eq!(
            manifest(&dir)["approval"],
            json!({"at": "2026-10-14T00:00:00Z", "by": "alice", "how": "approved"})
        );
        // A record written before 2.0 may carry comment_links: ignored.
        let mut e = r.clone();
        e["comment_links"] = json!([{"link": "L"}]);
        fs::write(&record, e.to_string()).unwrap();
        assert_eq!(
            issue_images(
                &d,
                7,
                &dir,
                "approved",
                &path,
                linked,
                &mut Reader {
                    read: &mut unasked,
                    ask: &mut never_asked
                }
            ),
            Ok(())
        );
        // The words of a retry, or a record of another shape.
        for edit in [
            json!({"retry_context": [{"source": "refresh", "text": "t"}]}),
            json!({"links": 7}),
        ] {
            let mut e = r.clone();
            for (k, v) in edit.as_object().unwrap() {
                e[k] = v.clone();
            }
            fs::write(&record, e.to_string()).unwrap();
            assert_eq!(
                issue_images(
                    &d,
                    7,
                    &dir,
                    "approved",
                    &path,
                    "{}",
                    &mut Reader {
                        read: &mut unasked,
                        ask: &mut never_asked
                    }
                ),
                Err(NO_ATTACH.to_string()),
                "{edit}"
            );
        }
    }

    /// The read of a start that was given the issue's answer: never asked.
    fn unasked() -> Got<Blueprint> {
        panic!("the issue was read again")
    }

    /// #7 on the ports' fake, `text` its body.
    fn site_with(text: &str) -> tehas_ports::fake::World {
        tehas_ports::fake::World::new().ticket(7, |t| {
            t.title("A link https://github.com/user-attachments/assets/1")
                .text(text)
        })
    }

    /// #7 read through the blueprints port of `site`.
    fn read_of(site: &impl tehas_ports::Site) -> impl FnMut() -> Got<Blueprint> + '_ {
        use tehas_ports::{Actor, Caller, Scope};
        let mut h = site
            .blueprints(&Actor::Ours(Scope::Full), Caller::new("work"))
            .unwrap();
        move || h.blueprint(BlueprintNo::new(7).unwrap(), Depth::Cut { notes: 0 })
    }

    #[test]
    fn with_no_program_and_no_answer_the_port_read_of_an_unlinked_body_gives_the_empty_manifest() {
        let d = scratch("port-nothing");
        let dir = d.join("images");
        let w = site_with("No link here.");
        let site = tehas_ports::fake::FakeSite::new(&w);
        assert_eq!(
            gives_nothing(
                7,
                &dir,
                "",
                "",
                &mut Reader {
                    read: &mut read_of(&site),
                    ask: &mut asked_none
                }
            ),
            Ok(())
        );
        let nothing = attach::manifest::nothing("7", "null", false);
        assert_eq!(
            fs::read_to_string(dir.join("manifest.json")).unwrap(),
            nothing
        );
    }

    #[test]
    fn with_no_program_and_no_answer_a_linked_body_gives_no_attach() {
        let d = scratch("port-linked");
        let dir = d.join("images");
        let link = "https://github.com/user-attachments/files/2/a.md";
        let w = site_with(&format!("See {link}"));
        assert!(w.list_file(&number(7), link));
        let site = tehas_ports::fake::FakeSite::new(&w);
        assert_eq!(
            gives_nothing(
                7,
                &dir,
                "",
                "",
                &mut Reader {
                    read: &mut read_of(&site),
                    ask: &mut asked_of(&site)
                }
            ),
            Err(NO_ATTACH.to_string())
        );
    }

    #[test]
    fn with_no_program_and_no_answer_an_unread_issue_gives_the_unread_words() {
        use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
        let d = scratch("port-unread");
        let dir = d.join("images");
        let w = site_with("No link here.");
        for fault in [Fault::Timeout, Fault::Malformed] {
            let site =
                Faulty::new(FakeSite::new(&w)).on(Op::Blueprints(BlueprintsOp::Blueprint), fault);
            assert_eq!(
                gives_nothing(
                    7,
                    &dir,
                    "",
                    "",
                    &mut Reader {
                        read: &mut read_of(&site),
                        ask: &mut never_asked
                    }
                ),
                Err("the issue could not be read for its images".to_string())
            );
        }
        let none = tehas_ports::fake::World::new();
        let site = FakeSite::new(&none);
        assert_eq!(
            gives_nothing(
                7,
                &dir,
                "",
                "",
                &mut Reader {
                    read: &mut read_of(&site),
                    ask: &mut never_asked
                }
            ),
            Err("the issue could not be read for its images".to_string())
        );
    }

    #[test]
    fn with_no_program_a_kept_manifest_is_held_only_where_something_was_given() {
        let d = scratch("changed");
        let dir = d.join("images");
        let kept = d.join("kept.json");
        gives_nothing(
            7,
            &dir,
            "",
            "{}",
            &mut Reader {
                read: &mut unasked,
                ask: &mut asked_none,
            },
        )
        .unwrap();
        fs::write(&kept, r#"{"images":[{"link":"L","sha256":"aa"}]}"#).unwrap();
        // Nothing given has no bytes to hold to the kept manifest.
        assert_eq!(changed(&d, &kept, &dir), Ok(()));
        // Something given, and no program to hold it to its bytes: the start
        // stops, and the reason names no path.
        fs::write(
            dir.join("manifest.json"),
            r#"{"images":[{"file":"image-1.png","link":"L","sha256":"aa"}],"leftOut":[]}"#,
        )
        .unwrap();
        assert_eq!(
            changed(&d, &kept, &dir),
            Err(
                "the kept manifest could not be compared (the attachment checker is not installed)"
                    .to_string()
            )
        );
        // No kept manifest: nothing to compare.
        fs::remove_file(&kept).unwrap();
        assert_eq!(changed(&d, &kept, &dir), Ok(()));
    }

    #[test]
    fn with_no_program_a_record_that_is_there_is_one_that_could_not_be_read() {
        let d = scratch("left-out");
        let record = d.join("record.json");
        fs::write(&record, "{}").unwrap();
        let file = d.join("left.json");
        assert!(matches!(
            left_out(&d, 7, &file, &record.to_string_lossy()),
            Gap::Unread(NoAnswer::NotInstalled)
        ));
        let none = d.join("no-such-record");
        assert!(matches!(
            left_out(&d, 7, &file, &none.to_string_lossy()),
            Gap::Nothing
        ));
    }

    /// A home whose libexec/attach is the shell script <body>.
    fn with_program(name: &str, body: &str) -> TestDir {
        let d = scratch(name);
        let bin = d.join("libexec/attach");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        tehas_core::testing::write_exe(&bin, format!("#!/bin/sh\n{body}\n")).unwrap();
        d
    }

    #[test]
    fn a_program_that_does_not_answer_in_time_is_told_from_one_that_answers_wrong() {
        let d = with_program("slow", "sleep 5");
        assert_eq!(ask_within(&d, "changed", &[], 1), Err(NoAnswer::TimedOut));
        for (body, no) in [
            ("exit 124", NoAnswer::TimedOut),
            ("exit 3", NoAnswer::Exited(3)),
            ("echo nonsense", NoAnswer::Unusable),
            ("", NoAnswer::Unusable),
            (
                r#"echo '{"api":1,"ok":true,"verb":"other"}'"#,
                NoAnswer::Unusable,
            ),
            (
                r#"echo '{"api":1,"ok":false,"verb":"changed"}'"#,
                NoAnswer::Unusable,
            ),
            (
                r#"echo '{"api":1,"ok":true,"verb":"changed"}'; echo more"#,
                NoAnswer::Unusable,
            ),
        ] {
            let d = with_program("wrong", body);
            assert_eq!(ask(&d, "changed", &[]), Err(no), "{body}");
        }
        let d = with_program("right", r#"echo '{"api":1,"ok":true,"verb":"changed"}'"#);
        assert!(ask(&d, "changed", &[]).is_ok());
    }

    #[test]
    fn a_fetcher_that_never_answers_is_refused_with_the_bound_named() {
        let _held = crate::testenv::hold();
        let d = with_program("fetch-hang", "sleep 30");
        std::env::set_var("TEHAS_REPO", "acme/widget");
        let got = take_within(
            &d.join("libexec/attach"),
            "issue",
            &["7", "dir"],
            r#"{"body":"https://github.com/user-attachments/assets/1"}"#,
            "1",
            1,
        )
        .unwrap_err();
        assert_eq!(
            got,
            "the issue's files could not be checked (attach: issue of acme/widget gave no answer \
             within 1 seconds)"
        );
        // The reason names no path of the host, as every reason here may be
        // put on the issue.
        assert!(!got.contains(&*d.to_string_lossy()), "{got}");
    }

    #[test]
    fn a_fetcher_that_answers_with_why_is_the_reason_of_no_start() {
        let d = with_program(
            "fetch-why",
            r#"echo '{"api":1,"ok":true,"verb":"issue","why":"no link"}'"#,
        );
        let got = take_within(
            &d.join("libexec/attach"),
            "issue",
            &["7", "dir"],
            "{}",
            "1",
            30,
        )
        .unwrap_err();
        assert_eq!(got, "no link");
    }

    #[test]
    fn a_fetcher_that_answers_without_a_why_lets_the_start_go_on() {
        let d = with_program("fetch-ok", r#"echo '{"api":1,"ok":true,"verb":"issue"}'"#);
        assert_eq!(
            take_within(
                &d.join("libexec/attach"),
                "issue",
                &["7", "dir"],
                "{}",
                "1",
                30,
            ),
            Ok(())
        );
    }

    /// The child of the cycle's fetch start sees none of the planted names:
    /// the provider's tokens, the adapter's token and app key, and a name
    /// nobody knows stand in the parent before the start, and none of them
    /// rides the child's environment.
    #[test]
    fn no_planted_name_reaches_the_cycle_fetch_child() {
        const PLANTED: [&str; 5] = [
            "GH_TOKEN",
            "GH_CYCLE_TOKEN",
            "TEHAS_GH_TOKEN",
            "TEHAS_ADAPTER_APP_KEY",
            "TEHAS_NAME_OF_NO_ONE",
        ];
        let _held = crate::testenv::hold();
        let d = scratch("planted-child");
        let bin = d.join("libexec/attach");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        let record = d.join("names-seen");
        let script = r#"#!/bin/sh
: > 'RECORD'
for n in NAMES ; do
  eval 'v=$'"$n"
  if [ -n "$v" ]; then printf '%s\n' "$n" >> 'RECORD'; fi
done
printf '%s\n' '{"api":1,"ok":true,"verb":"issue"}'
"#;
        let script = script
            .replace("RECORD", &record.to_string_lossy())
            .replace("NAMES", &PLANTED.join(" "));
        tehas_core::testing::write_exe(&bin, &script).unwrap();
        for name in PLANTED {
            std::env::set_var(name, "planted-for-the-law");
        }
        let got = take_within(&bin, "issue", &["7", "dir"], "{}", "1", 30);
        for name in PLANTED {
            std::env::remove_var(name);
        }
        assert_eq!(got, Ok(()), "the fetch start stopped");
        assert_eq!(
            fs::read_to_string(&record).unwrap_or_default(),
            "",
            "the child saw a planted name"
        );
    }

    /// The cycle's checker is started marked as the cycle's, by both
    /// roads, the verbs that fetch nothing and the fetch: it rides the
    /// cycles' socket of the host and counts with the cycles, never the
    /// console's. A mark standing in the cycle's own environment is not
    /// what rides: the start sets its own.
    #[test]
    fn the_cycles_checker_is_started_marked_to_ride_the_cycles_socket() {
        let _held = crate::testenv::hold();
        let d = scratch("marked-child");
        let bin = d.join("libexec/attach");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        let record = d.join("mark-seen");
        let script = r#"#!/bin/sh
printf '%s\n' "$1=${NAME:-none}" >> 'RECORD'
printf '{"api":1,"ok":true,"verb":"%s"}\n' "$1"
"#;
        let script = script
            .replace("RECORD", &record.to_string_lossy())
            .replace("NAME", CYCLE_MARK);
        tehas_core::testing::write_exe(&bin, &script).unwrap();
        std::env::set_var(CYCLE_MARK, "console.sock");
        let asked = ask(&d, "changed", &[]);
        let took = take_within(&bin, "issue", &["7", "dir"], "{}", "1", 30);
        std::env::remove_var(CYCLE_MARK);
        assert!(asked.is_ok(), "{asked:?}");
        assert_eq!(took, Ok(()));
        let cycle = Socket::Cycle.name();
        assert_eq!(
            fs::read_to_string(&record).unwrap_or_default(),
            format!("changed={cycle}\nissue={cycle}\n"),
        );
    }

    /// No program the cycle starts rides the console's socket: the cycle
    /// marks its own process before anything else, so every start that
    /// passes the environment on passes the mark, and the only starts
    /// that close their environment are the checker's two, which set the
    /// mark again after the close (the law above), and the model port's
    /// curl, which rides no socket of the host and must not have the keys
    /// of this process. Nothing outside the
    /// laws takes the mark away from a start or from the process. Each
    /// file of the crate is read up to its laws.
    #[test]
    fn every_start_of_the_cycle_carries_its_mark() {
        // It moves nothing, but it names the moves it looks for, so it
        // stands under the one guard the scan of the cases asks for.
        let _held = crate::testenv::hold();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![];
        let mut dirs = vec![root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(&dir).expect("the sources read") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        files.sort();
        let closers = [
            "env_clear(",
            "attach_env::close(",
            "attach_env::start(",
            "_closed(",
            "_closed_env(",
        ];
        let mut closed = vec![];
        let mut unmarked = vec![];
        for path in &files {
            let name = path
                .strip_prefix(&root)
                .expect("under src")
                .display()
                .to_string();
            if name.ends_with("tests.rs") || name == "testenv.rs" {
                continue;
            }
            let text = fs::read_to_string(path).expect("the source reads");
            let body = text
                .split("#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or_default();
            for closer in closers {
                closed.extend(body.matches(closer).map(|_| format!("{name}: {closer}")));
            }
            for taker in [
                "remove_var(CYCLE_MARK",
                "env_remove(CYCLE_MARK",
                "TEHAS_CYCLE_MARK",
            ] {
                if body.contains(taker) {
                    unmarked.push(format!("{name}: {taker}"));
                }
            }
        }
        assert_eq!(
            closed,
            [
                "gives.rs: attach_env::close(",
                "gives.rs: _closed_env(",
                "model_port.rs: env_clear(",
            ],
            "a start closes its environment, and the mark with it"
        );
        assert!(unmarked.is_empty(), "the mark is taken away: {unmarked:?}");
        let main = fs::read_to_string(root.join("main.rs")).expect("main reads");
        assert!(
            main.contains("fn main() {\n    mark_the_cycles();\n"),
            "the cycle marks its process before anything else"
        );
        assert!(
            main.contains("std::env::set_var(CYCLE_MARK, Socket::Cycle.name());"),
            "the mark is the cycles' socket's name"
        );
        let scrubbed = fs::read_to_string(root.join("finish/cmd.rs")).expect("cmd reads");
        assert!(
            !scrubbed.contains("CYCLE_MARK"),
            "the finish scrubs no mark from its starts"
        );
    }

    #[test]
    fn why_a_compare_got_no_answer_is_in_the_reason_and_names_no_path() {
        let kept_of = |d: &Path| {
            let dir = d.join("images");
            fs::create_dir_all(&dir).unwrap();
            let kept = d.join("kept.json");
            fs::write(&kept, r#"{"images":[]}"#).unwrap();
            (kept, dir)
        };
        for (body, why) in [
            (
                "exit 124",
                "attach: changed did not answer within 60 seconds",
            ),
            ("exit 2", "attach: changed exited 2"),
            (
                "echo nonsense",
                "attach: changed gave no answer that could be read",
            ),
        ] {
            let d = with_program("compare", body);
            let (kept, dir) = kept_of(d.path());
            let got = changed(&d, &kept, &dir).unwrap_err();
            assert_eq!(
                got,
                format!("the kept manifest could not be compared ({why})")
            );
            assert!(!got.contains(&*d.to_string_lossy()), "{got}");
        }
        let d = with_program("comments", "exit 124");
        assert_eq!(
            comments_only(&d, 7, &d.join("images"), "record"),
            Err("the issue's comments could not be written (attach: comments did not answer within 60 seconds)".to_string())
        );
        let d = with_program("gap", "exit 124");
        let record = d.join("record.json");
        fs::write(&record, "{}").unwrap();
        assert!(matches!(
            left_out(&d, 7, &d.join("left.json"), &record.to_string_lossy()),
            Gap::Unread(NoAnswer::TimedOut)
        ));
    }
}
