//! Files attached to an issue, for a command of this program: the way to
//! $TEHAS_HOME/libexec/attach (console/attach), as cycle/src/gives.rs is for
//! tehas work. The approved word stays with the caller: it is who applied the
//! label (rule 5).

use serde_json::Value;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tehas_core::call;

const NOT_INSTALLED: &str =
    "the issue's files could not be checked (the attachment checker is not installed)";

fn var(name: &str) -> String {
    env::var(name).unwrap_or_default()
}

fn or(name: &str, default: &str) -> String {
    Some(var(name))
        .filter(|v| !v.is_empty())
        .unwrap_or(default.to_string())
}

fn program() -> Option<PathBuf> {
    let home = var("TEHAS_HOME");
    let bin = Path::new(&home).join("libexec/attach");
    let ready = !home.is_empty() && tehas_core::file::runnable(&bin);
    ready.then_some(bin)
}

// The answer of a verb, when it is one.
fn answer(text: &str, verb: &str) -> Option<Value> {
    let doc: Value = serde_json::from_str(text.trim_end_matches('\n')).ok()?;
    let good = doc.get("api") == Some(&Value::from(1))
        && doc.get("ok") == Some(&Value::Bool(true))
        && doc.get("verb") == Some(&Value::from(verb));
    good.then_some(doc)
}

// `.key // ""`.
fn word(doc: &Value, key: &str) -> String {
    match doc.get(key) {
        None | Some(Value::Null | Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// Why there is no answer of the checker's `verb`, which ended with `rc`.
fn unchecked(verb: &str, rc: i32) -> String {
    let how = match rc {
        124 => format!("gave no answer in {} minutes", FETCH_WAIT.as_secs() / 60),
        _ => format!("exited {rc}"),
    };
    format!("the issue's files could not be checked (attach: {verb} {how})")
}

// What stops the start, or nothing, from what `attach issue` ended with.
fn take_said(rc: i32, out: &str) -> Option<String> {
    let doc = (rc == 0).then(|| answer(out, "issue")).flatten();
    let Some(doc) = doc else {
        return Some(unchecked("issue", rc));
    };
    Some(word(&doc, "why")).filter(|why| !why.is_empty())
}

/// How long the fetch of a session's files may take, all of them.
const FETCH_WAIT: Duration = Duration::from_secs(600);

/// How the checker ended and what it printed. 124 is one that did not answer in
/// `wait`. It stays in the caller's group, so who stops the command at a terminal
/// stops the fetch, and the next command does not meet it. What it said beside its
/// answer goes to the caller's terminal.
fn fetched(cmd: Command, wait: Duration) -> (i32, String) {
    let ran = call::read_beside(cmd, wait);
    let rc = match ran.status {
        None if ran.not_started() => 127,
        None => 124,
        Some(0) if ran.unread => 124,
        Some(rc) => rc,
    };
    eprint!("{}", ran.err);
    (rc, ran.out)
}

fn take(bin: &Path, issue: &str, dir: &str, approved: &str) -> Result<(), String> {
    let mut cmd = tehas_core::attach_env::start(bin);
    cmd.args(["issue", issue, dir, "--approved", approved, "--record", ""])
        .args(["--repo", &var("TEHAS_REPO")])
        .arg("--attach")
        .arg(bin)
        .args(["--images", &or("TEHAS_WORK_IMAGES", "1")]);
    let (rc, out) = fetched(cmd, FETCH_WAIT);
    take_said(rc, &out).map_or(Ok(()), Err)
}

fn empty_manifest(issue: &str) -> String {
    attach::manifest::nothing(issue, "null")
}

/// The operator's site, settled once for a check: its own line on a
/// refusal, the poll's words when no site serves the reads.
fn site_of(branch: &crate::plan::Branch<'_>) -> Result<Box<dyn tehas_ports::Site>, String> {
    match crate::wiring::settle(
        branch.lookup,
        branch.home.as_deref(),
        branch.pin.clone(),
        branch.settle,
    ) {
        crate::wiring::Settled::Site(site) => Ok(site),
        crate::wiring::Settled::Refused(why) => Err(why),
        crate::wiring::Settled::Direct => Err(tehas_core::features::no_site("the ticket reads")),
    }
}

/// The text as the operator's site holds it, asked through the tickets port:
/// the one read the check of a start without the attachment program makes.
/// The body is asked whole, never at the cut depth: a link behind the cut
/// would let a text that must refuse pass, and a body too large to give whole
/// leaves the issue unread and the start stopped.
fn issue_text_from(site: &dyn tehas_ports::Site, issue: &str) -> Result<String, String> {
    use tehas_ports::{Actor, Caller, Depth, Scope, TicketKey};
    let unread = "the issue could not be read for its images";
    let Ok(no) = issue.parse::<std::num::NonZeroU64>() else {
        return Err(unread.to_string());
    };
    let mut read = site
        .tickets(&Actor::Ours(Scope::Full), Caller::new("attach"))
        .map_err(|_| unread.to_string())?;
    read.ticket(
        &TicketKey::Number(no),
        Depth::Last {
            notes: std::num::NonZeroU32::MIN,
        },
        None,
    )
    .map(|got| got.text)
    .map_err(|_| unread.to_string())
}

/// The site's word on which files of `text` it holds as its own: the reader
/// asks on the blueprints port and holds no link rule of its own. An answer
/// that could not be read says so: it is never taken for an empty one.
fn ask_of(
    site: &dyn tehas_ports::Site,
    text: &str,
) -> Result<Vec<tehas_ports::Attachment>, String> {
    use tehas_ports::{Actor, Caller, Scope};
    site.blueprints(&Actor::Ours(Scope::Read), Caller::new("attach"))
        .and_then(|h| h.attachments_in(text))
        .map_err(|why| {
            format!(
                "the site's list of the issue's files could not be read: {}; no checker starts",
                why.line()
            )
        })
}

/// With no attachment program nothing can be checked, so a text whose files
/// the site lists stops and one that lists none goes on. Err is why. The
/// text and its files' list come from the operator's site, in one settle,
/// never from a command of the host; a list that could not be read stops too.
fn gives_nothing(issue: &str, dir: &str, branch: &crate::plan::Branch<'_>) -> Result<(), String> {
    let site = site_of(branch)?;
    let text = issue_text_from(&*site, issue)?;
    if !ask_of(&*site, &text)?.is_empty() {
        return Err(NOT_INSTALLED.to_string());
    }
    let manifest = Path::new(dir).join("manifest.json");
    let mode = |path: &Path, bits| fs::set_permissions(path, fs::Permissions::from_mode(bits));
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir)
        .and_then(|()| mode(Path::new(dir), 0o755))
        .and_then(|()| fs::write(&manifest, empty_manifest(issue)))
        .and_then(|()| mode(&manifest, 0o644))
        .map_err(|_| "the directory for the issue's images could not be made".to_string())
}

/// tehas_issue_images, with no approval record: remake `dir` from the issue's
/// text, with a manifest.json. `approved` is the word `approved` when an allowed
/// account applied the label. Err is why nothing may start.
pub fn issue_images(issue: &str, dir: &str, approved: &str) -> Result<(), String> {
    match program() {
        Some(bin) => take(&bin, issue, dir, approved),
        None => {
            let host_lookup = tehas_core::features::env_lookup;
            gives_nothing(issue, dir, &crate::plan::Branch::of_the_host(&host_lookup))
        }
    }
}

// The new files and what was left out, from what `attach answer` ended with.
fn answer_said(rc: i32, out: &str) -> Result<(String, String), String> {
    let doc = (rc == 0).then(|| answer(out, "answer")).flatten();
    let Some(doc) = doc else {
        return Err(unchecked("answer", rc));
    };
    match word(&doc, "why") {
        why if why.is_empty() => Ok((word(&doc, "new"), word(&doc, "left"))),
        why => Err(why),
    }
}

/// tehas_answer_images: add to a planning session's `dir` what the reply in
/// `text` links. Ok holds the new files and what was left out, Err why no turn
/// may run. With no program a reply that links nothing gives nothing.
pub fn answer_images(dir: &str, text: &str, id: &str) -> Result<(String, String), String> {
    let Some(bin) = program() else {
        let reply = fs::read(text).map_err(|_| NOT_INSTALLED.to_string())?;
        // The same rule as the start's check: the host branch's site says
        // which of the reply's links are its files, and an answer it cannot
        // give stops the turn.
        let host_lookup = tehas_core::features::env_lookup;
        let branch = crate::plan::Branch::of_the_host(&host_lookup);
        let site = site_of(&branch)?;
        if !ask_of(&*site, &String::from_utf8_lossy(&reply))?.is_empty() {
            return Err(NOT_INSTALLED.to_string());
        }
        return Ok((String::new(), String::new()));
    };
    let mut cmd = tehas_core::attach_env::start(&bin);
    cmd.args(["answer", dir, text, id, "--attach"])
        .arg(&bin)
        .args(["--images", &or("TEHAS_WORK_IMAGES", "1")]);
    let (rc, out) = fetched(cmd, FETCH_WAIT);
    answer_said(rc, &out)
}

fn label_said(line: &str) -> String {
    let images = line.lines().next().and_then(|l| l.split_once('|'));
    let images = images.map_or("", |(_, images)| images);
    let known = images == "1" || images == "0";
    if known { images } else { "" }.to_string()
}

/// tehas_rukas_reads_images: 1 the image's pi-rukas reads the manifest, 0 it does
/// not, nothing when the image does not say.
pub fn reads_images(image: &str) -> String {
    const LABELS: &str =
        r#"{{index .Config.Labels "tehas.rukas"}}|{{index .Config.Labels "tehas.rukas.images"}}"#;
    let mut cmd = Command::new("docker");
    cmd.args(["image", "inspect", "--format", LABELS, image]);
    let line = call::read(cmd, call::SITE_BOUND).answer();
    label_said(&line.unwrap_or_default())
}

// One line that is an answer of `said`, and nothing on standard error.
fn said_text(out: &[u8], err: &[u8]) -> Option<String> {
    let out = String::from_utf8_lossy(out);
    let out = out.trim_end_matches('\n');
    if !err.is_empty() || out.contains('\n') {
        return None;
    }
    let text = word(&answer(out, "said")?, "text");
    let text = text.trim_end_matches('\n');
    (!text.is_empty()).then(|| text.to_string())
}

/// tehas_issue_images_said: what `dir` gave a `what`, within 60 s. Nothing when
/// there is nothing to say or no program to say it.
pub fn said(dir: &str, what: &str, reads: &str) -> Option<String> {
    let bin = program()?;
    let home = or("TEHAS_HOME", &format!("{}/tehas", var("HOME")));
    let mut cmd = Command::new(bin);
    cmd.args(["said", dir, what, "--reads", reads])
        .args(["--build", &format!("{home}/sandbox/build.sh")]);
    // The child holds no token: its environment is the closed list, as
    // every other start of this program gives it.
    tehas_core::attach_env::close(&mut cmd);
    let ran = call::read_grace(cmd, Duration::from_secs(60), Duration::from_secs(2));
    if !ran.ok() || ran.unread {
        return None;
    }
    said_text(ran.out.as_bytes(), ran.err.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fetch ends by its time, also when the checker left a program that holds
    /// what it says.
    #[test]
    fn a_fetch_that_does_not_end_is_cut_off() {
        let sh = |script: &str, ms| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            fetched(cmd, Duration::from_millis(ms))
        };
        assert_eq!(sh("exec sleep 30", 300).0, 124);
        assert_eq!(sh("setsid sleep 3 & echo said", 300).0, 124);
        assert_eq!(sh("echo said; exit 3", 60_000), (3, "said\n".to_string()));
        assert_eq!(sh("echo said", 60_000), (0, "said\n".to_string()));
        let none = Command::new("/no/such/checker");
        assert_eq!(fetched(none, Duration::from_secs(1)).0, 127);
        let late =
            "the issue's files could not be checked (attach: issue gave no answer in 10 minutes)";
        assert_eq!(take_said(124, "").as_deref(), Some(late));
    }

    #[test]
    fn a_reply_gives_its_new_files_or_stops_the_turn() {
        let good = r#"{"api":1,"ok":true,"verb":"answer","why":null,"new":"- image-2.png","left":"- x.zip: zips are off"}"#;
        assert_eq!(
            answer_said(0, good),
            Ok(("- image-2.png".into(), "- x.zip: zips are off".into()))
        );
        let why = r#"{"api":1,"ok":true,"verb":"answer","why":"a link failed","new":"","left":""}"#;
        assert_eq!(answer_said(0, why), Err("a link failed".into()));
        for (rc, out) in [
            (3, good),
            (0, ""),
            (0, r#"{"api":1,"ok":true,"verb":"issue","why":null}"#),
        ] {
            assert_eq!(
                answer_said(rc, out),
                Err(format!(
                    "the issue's files could not be checked (attach: answer exited {rc})"
                ))
            );
        }
    }

    #[test]
    fn a_start_stops_on_what_the_program_says_and_on_no_answer() {
        let good = r#"{"api":1,"ok":true,"verb":"issue","why":null}"#;
        assert_eq!(take_said(0, good), None);
        let why = r#"{"api":1,"ok":true,"verb":"issue","why":"a link failed"}"#;
        assert_eq!(take_said(0, why).unwrap(), "a link failed");
        for (rc, out) in [
            (3, good),
            (0, ""),
            (0, "nonsense"),
            (0, r#"{"api":2,"ok":true,"verb":"issue"}"#),
            (0, r#"{"api":1,"ok":false,"verb":"issue"}"#),
            (0, r#"{"api":1,"ok":true,"verb":"answer"}"#),
        ] {
            assert_eq!(
                take_said(rc, out).unwrap(),
                format!("the issue's files could not be checked (attach: issue exited {rc})")
            );
        }
    }

    #[test]
    fn a_manifest_that_gives_nothing_names_no_files() {
        let doc: Value = serde_json::from_str(&empty_manifest("7")).unwrap();
        assert_eq!(doc["issue"], 7);
        assert_eq!(doc.get("files"), None);
        assert_eq!(doc["approval"], Value::Null);
    }

    #[test]
    fn an_image_says_one_or_zero_or_nothing() {
        assert_eq!(label_said(&format!("{}|1\n", "a".repeat(40))), "1");
        assert_eq!(label_said("|0\n"), "0");
        for none in ["", "|", "abc|2\n", "abc\n", "abc|<no value>\n"] {
            assert_eq!(label_said(none), "", "{none}");
        }
    }

    #[test]
    fn the_said_text_is_one_answer_with_nothing_beside_it() {
        let good = br#"{"api":1,"ok":true,"verb":"said","text":"Given.\n"}"#;
        assert_eq!(said_text(good, b"").unwrap(), "Given.");
        assert_eq!(said_text(good, b"warning"), None);
        let none = br#"{"api":1,"ok":true,"verb":"said","text":null}"#;
        assert_eq!(said_text(none, b""), None);
        assert_eq!(said_text(b"{}\n{}", b""), None);
    }

    const SESSION_TOKEN: &str = "ghs_core_minted_session";
    const APP_TOKEN: &str = "ghs_app_own";

    /// The names the laws plant in the parent before a start: the provider's
    /// tokens, the adapter's token and app key, and a name nobody knows.
    /// The child of a closed start sees none of them.
    const PLANTED: [&str; 5] = [
        "GH_TOKEN",
        "GH_CYCLE_TOKEN",
        "TEHAS_GH_TOKEN",
        "TEHAS_ADAPTER_APP_KEY",
        "TEHAS_NAME_OF_NO_ONE",
    ];

    /// The stub of the attachment program: it records every planted name its
    /// environment gives it and answers as the program does for `verb`,
    /// fetching through the socket and refusing nothing for want of a token.
    fn stub_program(home: &Path, verb: &str) {
        fs::create_dir_all(home.join("libexec")).expect("the libexec directory is made");
        let bin = home.join("libexec/attach");
        let record = home.join("names-seen").to_string_lossy().into_owned();
        let script = r#"#!/bin/sh
: > 'RECORD'
for n in NAMES ; do
  eval 'v=$'"$n"
  if [ -n "$v" ]; then printf '%s\n' "$n" >> 'RECORD'; fi
done
printf '%s\n' 'ANSWER'
"#;
        let script = script
            .replace("RECORD", &record)
            .replace("NAMES", &PLANTED.join(" "))
            .replace(
                "ANSWER",
                &format!(r#"{{"api":1,"ok":true,"verb":"{verb}","why":null,"new":"","left":""}}"#),
            );
        fs::write(&bin, script).expect("the stub is put");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("the stub runs");
    }

    /// One start of the program in a child of this test binary, running the
    /// child law `exact` with `envs` added: the environment of a parallel
    /// run is not one law's to set. The child's stub records the planted
    /// names it was given, and the child leaves one `rc=` line the law reads.
    fn run_in_child(home: &Path, exact: &str, envs: &[(&str, String)]) -> (String, String) {
        let record = home.join("names-seen");
        let say = home.join("said");
        let _ = fs::remove_file(&record);
        let _ = fs::remove_file(&say);
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", exact, "--nocapture"])
            .env("TEHAS_ATTACH_CHILD", "1")
            .env("TEHAS_HOME", home)
            .env("TEHAS_ATTACH_SAY", &say)
            .env_remove("GH_TOKEN")
            .env_remove(tehas_core::sandbox::CYCLE_TOKEN)
            .stdin(std::process::Stdio::null());
        for (name, value) in envs {
            cmd.env(name, value);
        }
        cmd.output().expect("the child runs");
        (
            fs::read_to_string(&say)
                .unwrap_or_default()
                .trim()
                .to_string(),
            fs::read_to_string(&record).unwrap_or_default(),
        )
    }

    /// One `issue_images` in a child, with the law's token names planted or
    /// taken away.
    fn fetch_in_child(home: &Path, gh: Option<&str>, cycle: Option<&str>) -> (String, String) {
        let mut envs = vec![
            ("TEHAS_REPO", "acme/widget".to_string()),
            (
                "TEHAS_ATTACH_DIR",
                home.join("images").to_string_lossy().into_owned(),
            ),
        ];
        if let Some(token) = gh {
            envs.push(("GH_TOKEN", token.to_string()));
        }
        if let Some(token) = cycle {
            envs.push((tehas_core::sandbox::CYCLE_TOKEN, token.to_string()));
        }
        run_in_child(home, "attach::tests::the_child_fetches_the_images", &envs)
    }

    /// The start's own environment, with every planted name set: the five
    /// names, planted in the parent before the start.
    fn planted_envs(home: &Path, dir_var: &'static str) -> Vec<(&'static str, String)> {
        let mut envs: Vec<(&str, String)> = PLANTED
            .iter()
            .map(|name| (*name, "planted-for-the-law".to_string()))
            .collect();
        if !dir_var.is_empty() {
            envs.push((dir_var, home.join("images").to_string_lossy().into_owned()));
        }
        envs
    }

    #[test]
    fn the_child_fetches_the_images() {
        // Only the law below runs it with the marker; alone it is nothing.
        if std::env::var("TEHAS_ATTACH_CHILD").is_err() {
            return;
        }
        let dir = std::env::var("TEHAS_ATTACH_DIR").unwrap_or_default();
        let line = match issue_images("7", &dir, "approved") {
            Ok(()) => "rc=ok".to_string(),
            Err(why) => format!("rc=err {why}"),
        };
        let _ = fs::write(
            std::env::var("TEHAS_ATTACH_SAY").unwrap_or_default(),
            format!("{line}\n"),
        );
    }

    /// The child of the answer start sees none of the planted names, at
    /// `answer_images`.
    #[test]
    fn no_planted_name_reaches_the_answer_start_child() {
        let d = tehas_core::testdir::TestDir::new("attach-planted-answer");
        stub_program(d.path(), "answer");
        let reply = d.path().join("reply.md");
        fs::write(&reply, "a reply with no file linked").expect("the reply is put");
        let mut envs = planted_envs(d.path(), "TEHAS_ANSWER_DIR");
        envs.push(("TEHAS_ANSWER_TEXT", reply.to_string_lossy().into_owned()));
        let (said, seen) = run_in_child(
            d.path(),
            "attach::tests::the_child_answers_the_images",
            &envs,
        );
        assert_eq!(said, "rc=ok", "the answer start stopped: {said}");
        assert_eq!(seen, "", "the child saw a planted name");
    }

    #[test]
    fn the_child_answers_the_images() {
        // Only the law above runs it with the marker; alone it is nothing.
        if std::env::var("TEHAS_ATTACH_CHILD").is_err() {
            return;
        }
        let dir = std::env::var("TEHAS_ANSWER_DIR").unwrap_or_default();
        let text = std::env::var("TEHAS_ANSWER_TEXT").unwrap_or_default();
        let line = match answer_images(&dir, &text, "4003") {
            Ok(_) => "rc=ok".to_string(),
            Err(why) => format!("rc=err {why}"),
        };
        let _ = fs::write(
            std::env::var("TEHAS_ATTACH_SAY").unwrap_or_default(),
            format!("{line}\n"),
        );
    }

    /// The child of the issue start sees none of the planted names, at
    /// `take`.
    #[test]
    fn no_planted_name_reaches_the_issue_start_child() {
        let d = tehas_core::testdir::TestDir::new("attach-planted-issue");
        stub_program(d.path(), "issue");
        let (said, seen) = run_in_child(
            d.path(),
            "attach::tests::the_child_fetches_the_images",
            &planted_envs(d.path(), "TEHAS_ATTACH_DIR"),
        );
        assert_eq!(said, "rc=ok", "the fetch start stopped: {said}");
        assert_eq!(seen, "", "the child saw a planted name");
    }

    /// The fetch of the issue's images holds no token: neither the mint
    /// core gave the session nor a token of the run's own reaches the
    /// program's environment, whatever stands in the caller's. The
    /// program asks the adapter's socket as its own caller instead; the
    /// road this law told before (#4986) is gone.
    #[test]
    fn no_token_rides_the_image_fetch_of_a_start() {
        let d = tehas_core::testdir::TestDir::new("attach-session-token");
        stub_program(d.path(), "issue");
        for (gh, cycle) in [
            (None, Some(SESSION_TOKEN)),
            (Some(APP_TOKEN), Some(SESSION_TOKEN)),
            (None, None),
        ] {
            let (said, seen) = fetch_in_child(d.path(), gh, cycle);
            assert_eq!(said, "rc=ok", "the fetch stopped: {said}");
            assert_eq!(seen, "", "the fetch was given a token");
        }
    }

    // The read of the issue's text rides the operator's site: a law hands
    // its branch its own lookup, home, pin and settle, and the world below.
    // Nothing of the outside world is reached and no command of the host is
    // started.

    thread_local! {
        /// The world the law's fake site answers from.
        static LAW_WORLD: std::cell::RefCell<Option<tehas_ports::fake::World>> =
            const { std::cell::RefCell::new(None) };
        /// Set when the law wants the site to refuse the ask for the text's
        /// files.
        static LAW_FAULT_ASK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    fn plant(world: Option<tehas_ports::fake::World>) {
        LAW_WORLD.with(|w| *w.borrow_mut() = world);
    }

    /// The key of item 7 of a law's world.
    fn number(n: u64) -> tehas_ports::TicketKey {
        tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
    }

    /// A settle that answers with the law's fake site over its world, or
    /// with the direct answer where the law planted none. With the ask
    /// faulted, the site answers no question about a text's files.
    fn law_settle(
        _lookup: &dyn Fn(&str) -> Option<String>,
        _home: Option<&std::path::Path>,
        _pin: Result<Option<tehas_ports::ProjectId>, String>,
    ) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
        let world = LAW_WORLD.with(|w| w.borrow().clone());
        Ok(world.map(|world| {
            let site = tehas_ports::fake::FakeSite::new(&world);
            if LAW_FAULT_ASK.with(|f| f.get()) {
                Box::new(
                    tehas_ports::fake::Faulty::new(site)
                        .on_attachments_in(tehas_ports::fake::Fault::Timeout),
                ) as Box<dyn tehas_ports::Site>
            } else {
                Box::new(site) as Box<dyn tehas_ports::Site>
            }
        }))
    }

    /// A settle that refuses with its own line.
    fn refused_settle(
        _lookup: &dyn Fn(&str) -> Option<String>,
        _home: Option<&std::path::Path>,
        _pin: Result<Option<tehas_ports::ProjectId>, String>,
    ) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
        Err("the adapter host gives no socket to ask".to_string())
    }

    fn branch_over<'a>(
        lookup: &'a dyn Fn(&str) -> Option<String>,
        settle: crate::wiring::Settle,
    ) -> crate::plan::Branch<'a> {
        crate::plan::Branch {
            lookup,
            home: None,
            pin: Ok(None),
            settle,
        }
    }

    #[test]
    fn a_check_with_no_site_standing_refuses_in_the_polls_words() {
        plant(None);
        let d = tehas_core::testdir::TestDir::new("attach-no-site");
        let why = gives_nothing(
            "7",
            d.path().to_str().unwrap(),
            &branch_over(&|_| None, law_settle),
        )
        .unwrap_err();
        assert!(why.contains("no site serves the ticket reads"), "{why}");
        assert!(
            why.contains("sudo /opt/tehas/bootstrap.sh plugins <user>"),
            "{why}"
        );
        assert!(!d.path().join("manifest.json").exists(), "nothing is made");
    }

    #[test]
    fn a_refused_settle_keeps_its_own_line_and_makes_nothing() {
        let d = tehas_core::testdir::TestDir::new("attach-refused");
        let why = gives_nothing(
            "7",
            d.path().to_str().unwrap(),
            &branch_over(&|_| None, refused_settle),
        )
        .unwrap_err();
        assert_eq!(why, "the adapter host gives no socket to ask");
        assert!(!d.path().join("manifest.json").exists(), "nothing is made");
    }

    #[test]
    fn an_issue_that_links_a_file_stops_and_one_that_links_nothing_gives_the_manifest() {
        let linking = tehas_ports::fake::World::new().ticket(7, |t| {
            t.text("see https://github.com/user-attachments/assets/1")
        });
        assert!(linking.list_file(&number(7), "https://github.com/user-attachments/assets/1"));
        plant(Some(linking));
        let d = tehas_core::testdir::TestDir::new("attach-links");
        assert_eq!(
            gives_nothing(
                "7",
                d.path().to_str().unwrap(),
                &branch_over(&|_| None, law_settle)
            ),
            Err(NOT_INSTALLED.to_string()),
            "a text that links a file went on with no checker"
        );

        let plain = tehas_ports::fake::World::new().ticket(7, |t| t.text("plain words only"));
        plant(Some(plain));
        let d = tehas_core::testdir::TestDir::new("attach-plain");
        gives_nothing(
            "7",
            d.path().to_str().unwrap(),
            &branch_over(&|_| None, law_settle),
        )
        .expect("a text that links nothing gives the manifest");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(d.path().join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(doc["issue"], 7);
        assert_eq!(doc.get("files"), None);
        plant(None);
    }

    #[test]
    fn a_link_at_the_very_end_of_a_long_text_is_seen() {
        let far = format!(
            "{} https://github.com/user-attachments/assets/9",
            "x".repeat(300)
        );
        let world = tehas_ports::fake::World::new().ticket(7, |t| t.text(&far));
        assert!(world.list_file(&number(7), "https://github.com/user-attachments/assets/9"));
        plant(Some(world));
        let site = site_of(&branch_over(&|_| None, law_settle)).unwrap();
        let text = issue_text_from(&*site, "7")
            .expect("the long text is given whole, not cut short of its end");
        assert!(
            text.ends_with("user-attachments/assets/9"),
            "the read cut the body before its link"
        );
        let d = tehas_core::testdir::TestDir::new("attach-far");
        assert_eq!(
            gives_nothing(
                "7",
                d.path().to_str().unwrap(),
                &branch_over(&|_| None, law_settle)
            ),
            Err(NOT_INSTALLED.to_string()),
            "a link behind the reach of the cut depth passed the check"
        );
        plant(None);
    }

    /// A list of the issue's files that could not be read is never taken
    /// for an empty one: the check stops, says so, and makes nothing.
    #[test]
    fn an_unread_list_of_the_issues_files_stops_the_check_and_says_so() {
        let plain = tehas_ports::fake::World::new().ticket(7, |t| t.text("plain words only"));
        plant(Some(plain));
        LAW_FAULT_ASK.with(|f| f.set(true));
        let d = tehas_core::testdir::TestDir::new("attach-ask-unread");
        let why = gives_nothing(
            "7",
            d.path().to_str().unwrap(),
            &branch_over(&|_| None, law_settle),
        )
        .unwrap_err();
        LAW_FAULT_ASK.with(|f| f.set(false));
        assert!(
            why.contains("the site's list of the issue's files could not be read"),
            "{why}"
        );
        assert!(why.contains("no checker starts"), "{why}");
        assert!(
            !d.path().join("manifest.json").exists(),
            "a manifest was made"
        );
        plant(None);
    }
}
