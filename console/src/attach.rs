//! Files attached to an issue, for a command of this program: the way to
//! $TEHAS_HOME/libexec/attach (console/attach), as cycle/src/gives.rs is for
//! tehas work. The approved word stays with the caller: it is who applied the
//! label (rule 5).

use serde_json::Value;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

// What stops the start, or nothing, from what `attach issue` ended with.
fn take_said(rc: i32, out: &str) -> Option<String> {
    let doc = (rc == 0).then(|| answer(out, "issue")).flatten();
    let Some(doc) = doc else {
        return Some(format!(
            "the issue's files could not be checked (attach: issue exited {rc})"
        ));
    };
    Some(word(&doc, "why")).filter(|why| !why.is_empty())
}

/// A private repository answers the fetch of an issue's linked images only
/// to a token, and the `attach` program reads one from `GH_TOKEN`. On the
/// branch that keeps the adapter host the App's own token never stands
/// there: core minted the session's token into the container's name, and
/// the fetch of the same start takes that one (#4986). Where a token of
/// the run's own already stands, the fetch keeps taking it.
fn give_the_fetch_its_token(cmd: &mut Command) {
    if var("GH_TOKEN").is_empty() {
        let session = var(tehas_core::sandbox::CYCLE_TOKEN);
        if !session.is_empty() {
            cmd.env("GH_TOKEN", session);
        }
    }
}

// curl's own words go to the caller's terminal.
fn take(bin: &Path, issue: &str, dir: &str, approved: &str) -> Result<(), String> {
    let mut cmd = Command::new(bin);
    cmd.args(["issue", issue, dir, "--approved", approved, "--record", ""])
        .args(["--repo", &var("TEHAS_REPO")])
        .arg("--attach")
        .arg(bin)
        .args(["--images", &or("TEHAS_WORK_IMAGES", "1")])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit());
    give_the_fetch_its_token(&mut cmd);
    let done = cmd.output();
    let (rc, out) = done.map_or((127, Vec::new()), |o| {
        let rc = o.status.code();
        let rc = rc.unwrap_or_else(|| 128 + o.status.signal().unwrap_or(0));
        (rc, o.stdout)
    });
    take_said(rc, &String::from_utf8_lossy(&out)).map_or(Ok(()), Err)
}

use attach::link::may_link;

fn empty_manifest(issue: &str) -> String {
    attach::manifest::nothing(issue, "null", false)
}

/// The issue as the operator's site reads it, as the cycle work path does.
fn guide(issue: &str, ask: crate::wiring::Settle) -> Option<tehas_ports::Blueprint> {
    use tehas_ports::{Actor, BlueprintNo, Caller, Depth, Scope};
    let no = issue.parse::<u64>().ok().and_then(BlueprintNo::new)?;
    let (home, pin) = crate::wiring::home_pin();
    let lookup = tehas_core::features::env_lookup;
    let site = match crate::wiring::settle(&lookup, home.as_deref(), pin, ask) {
        crate::wiring::Settled::Site(site) => site,
        _ => return None,
    };
    site.blueprints(&Actor::Ours(Scope::Full), Caller::new("attach"))
        .ok()?
        .blueprint(no, Depth::Cut { notes: 0 })
        .ok()
}

// With no program nothing can be checked, so a text that links a file stops and
// one that links nothing goes on. Err is why.
fn gives_nothing(issue: &str, dir: &str, ask: crate::wiring::Settle) -> Result<(), String> {
    let unread = "the issue could not be read for its images";
    let body = guide(issue, ask)
        .map(|b| b.body)
        .ok_or_else(|| unread.to_string())?;
    if may_link(&body) {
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
        None => gives_nothing(issue, dir, tehas_ops::operator::operator_site_in),
    }
}

// The new files and what was left out, from what `attach answer` ended with.
fn answer_said(rc: i32, out: &str) -> Result<(String, String), String> {
    let doc = (rc == 0).then(|| answer(out, "answer")).flatten();
    let Some(doc) = doc else {
        return Err(format!(
            "the issue's files could not be checked (attach: answer exited {rc})"
        ));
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
        if may_link(&String::from_utf8_lossy(&reply)) {
            return Err(NOT_INSTALLED.to_string());
        }
        return Ok((String::new(), String::new()));
    };
    let mut cmd = Command::new(&bin);
    cmd.args(["answer", dir, text, id, "--attach"])
        .arg(&bin)
        .args(["--images", &or("TEHAS_WORK_IMAGES", "1")])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit());
    give_the_fetch_its_token(&mut cmd);
    let done = cmd.output();
    let (rc, out) = done.map_or((127, Vec::new()), |o| {
        let rc = o.status.code();
        let rc = rc.unwrap_or_else(|| 128 + o.status.signal().unwrap_or(0));
        (rc, o.stdout)
    });
    answer_said(rc, &String::from_utf8_lossy(&out))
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
    let line = Command::new("docker")
        .args(["image", "inspect", "--format", LABELS, image])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map_or(String::new(), |o| {
            String::from_utf8_lossy(&o.stdout).into_owned()
        });
    label_said(&line)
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
    let done = Command::new("timeout")
        .args(["-k", "2", "60"])
        .arg(bin)
        .args(["said", dir, what, "--reads", reads])
        .args(["--build", &format!("{home}/sandbox/build.sh")])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    said_text(&done.stdout, &done.stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_text_that_may_link_a_file_is_known_as_the_shell_knew_it() {
        for link in [
            "see https://github.com/user-attachments/assets/1",
            "https://github.com/a/b/files/2/x.md",
            r#"{"body":"https:\/\/github.com\/a\/assets\/1"}"#,
            "https://user-images.githubusercontent.com/1/x.png",
        ] {
            assert!(may_link(link), "{link}");
        }
        for plain in [
            "",
            "https://github.com/a/b",
            "/assets/ before https://github.com/a",
            "https://example.com/x/assets/1",
        ] {
            assert!(!may_link(plain), "{plain}");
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

    thread_local! {
        static ATTACH_WORLD: std::cell::RefCell<Option<tehas_ports::fake::World>> =
            const { std::cell::RefCell::new(None) };
    }

    fn law_settle(
        _lookup: &dyn Fn(&str) -> Option<String>,
        _home: Option<&std::path::Path>,
        _pin: Result<Option<tehas_ports::ProjectId>, String>,
    ) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
        let world = ATTACH_WORLD.with(|w| w.borrow().clone());
        Ok(world.map(|world| {
            Box::new(tehas_ports::fake::FakeSite::new(&world)) as Box<dyn tehas_ports::Site>
        }))
    }

    /// The reading of `gives_nothing` goes to the operator's site: linking a
    /// file stops on the missing checker, linking nothing goes on, no site
    /// cannot be read.
    #[test]
    fn gives_nothing_reads_the_issue_on_the_operators_site() {
        let d = tehas_core::testdir::TestDir::new("attach-site-read");
        let dir = d.join("images").display().to_string();
        let plant = |body: Option<&str>| {
            ATTACH_WORLD.with(|w| {
                *w.borrow_mut() =
                    body.map(|body| tehas_ports::fake::World::new().blueprint(7, |b| b.body(body)))
            })
        };
        plant(Some("see https://github.com/user-attachments/assets/1"));
        assert_eq!(
            gives_nothing("7", &dir, law_settle),
            Err(NOT_INSTALLED.to_string())
        );
        plant(Some("plain text, no links"));
        assert_eq!(gives_nothing("7", &dir, law_settle), Ok(()));
        plant(None);
        let why = gives_nothing("7", &dir, law_settle).err().unwrap();
        assert!(why.starts_with("the issue could not be read"), "{why}");
    }

    const SESSION_TOKEN: &str = "ghs_core_minted_session";
    const APP_TOKEN: &str = "ghs_app_own";

    /// The stub of the attachment program: it records the token its
    /// environment gives it and answers as the program does, a private
    /// repository refusing the fetch that carries no token.
    fn stub_program(home: &Path) {
        fs::create_dir_all(home.join("libexec")).expect("the libexec directory is made");
        let bin = home.join("libexec/attach");
        fs::write(
            &bin,
            r#"#!/bin/sh
printf '%s' "${GH_TOKEN-}" > "$TEHAS_ATTACH_RECORD"
if [ -z "${GH_TOKEN:-}" ]; then
  printf '%s\n' '{"api":1,"ok":true,"verb":"issue","why":"the link could not be read: the repository is private"}'
else
  printf '%s\n' '{"api":1,"ok":true,"verb":"issue","why":null}'
fi
"#,
        )
        .expect("the stub is put");
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).expect("the stub runs");
    }

    /// One `issue_images` in a child of this test binary, with the law's
    /// token names planted or taken away: the environment of a parallel
    /// run is not one law's to set. The child's stub records the token it
    /// was given and the child leaves one `rc=` line the law reads.
    fn fetch_in_child(home: &Path, gh: Option<&str>, cycle: Option<&str>) -> (String, String) {
        let record = home.join("token-seen");
        let say = home.join("said");
        let _ = fs::remove_file(&record);
        let _ = fs::remove_file(&say);
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "attach::tests::the_child_fetches_the_images",
            "--nocapture",
        ])
        .env("TEHAS_ATTACH_CHILD", "1")
        .env("TEHAS_HOME", home)
        .env("TEHAS_REPO", "acme/widget")
        .env("TEHAS_ATTACH_RECORD", &record)
        .env("TEHAS_ATTACH_DIR", home.join("images"))
        .env("TEHAS_ATTACH_SAY", &say)
        .env_remove("GH_TOKEN")
        .env_remove(tehas_core::sandbox::CYCLE_TOKEN)
        .stdin(Stdio::null());
        if let Some(token) = gh {
            cmd.env("GH_TOKEN", token);
        }
        if let Some(token) = cycle {
            cmd.env(tehas_core::sandbox::CYCLE_TOKEN, token);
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

    /// The fetch of the issue's images takes the token core minted: on
    /// the branch that keeps the adapter host `GH_TOKEN` stands nowhere
    /// and the session's mint in the container's name answers the private
    /// repository. Where a token of the run's own stands, the fetch keeps
    /// taking it, and a fetch given no token at all stops on the private
    /// answer (#4986).
    #[test]
    fn the_fetch_of_the_images_takes_the_token_the_session_holds() {
        let d = tehas_core::testdir::TestDir::new("attach-session-token");
        stub_program(d.path());
        // The served shape: no `GH_TOKEN`, the session's mint in the
        // container's name: the fetch carries it and the private
        // repository answers.
        let (said, seen) = fetch_in_child(d.path(), None, Some(SESSION_TOKEN));
        assert_eq!(said, "rc=ok", "the session's mint did not answer the fetch");
        assert_eq!(
            seen, SESSION_TOKEN,
            "the fetch did not take the session's mint"
        );
        // The direct shape: the App's own stands in `GH_TOKEN` and the
        // fetch keeps taking it, as it did.
        let (said, seen) = fetch_in_child(d.path(), Some(APP_TOKEN), Some(SESSION_TOKEN));
        assert_eq!(
            said, "rc=ok",
            "the run's own token no longer answers the fetch"
        );
        assert_eq!(
            seen, APP_TOKEN,
            "the fetch took another token than the run's own"
        );
        // No token at all: the private answer stops the fetch, named.
        let (said, seen) = fetch_in_child(d.path(), None, None);
        assert!(
            said.starts_with("rc=err") && said.contains("private"),
            "a fetch with no token did not stop on the private answer: {said}"
        );
        assert_eq!(seen, "", "a fetch with no token carried one");
    }
}
