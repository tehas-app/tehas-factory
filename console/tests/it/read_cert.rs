//! `tehas read-cert` end to end: bin/tehas of this checkout with this build's
//! console, on a home of its own. The renewal, the dates and the certificate
//! itself are tested beside the code (console/ops/src/read_cert/tests.rs).
//! Here: what reaches the disk, the output, other programs and the pack, and
//! the objects of api/read-cert-show.*.json, api/read-cert-make.*.json and
//! api/read-cert-switch.*.json.
//!
//! To write the samples again after a change to the object:
//!   TEHAS_SAMPLES_WRITE=1 cargo test --locked -p console --test read_cert

use crate::common;

use common::*;
use serde::Deserialize;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tehas_core::file::write_atomic;
use tehas_core::file::Temp;

fn host(name: &str) -> World {
    let w = World::new(&format!("read-cert-{name}"));
    w.stub("timedatectl", "echo yes");
    w
}

fn read_cert(w: &World, words: &[&str]) -> Run {
    w.tehas("read-cert", words)
}

/// Every field the three commands print, those of a certificate among them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    api: Option<u8>,
    now: Option<String>,
    state: Option<State>,
    current: Option<Box<Answer>>,
    next: Option<Box<Answer>>,
    pin: Option<String>,
    made: Option<String>,
    ends: Option<String>,
    certificate: Option<String>,
    r#as: Option<String>,
    new: Option<bool>,
    switched: Option<bool>,
}

/// Whether the server would open its port.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    word: String,
    written: Option<String>,
}

impl Answer {
    fn pin(&self) -> &str {
        self.pin.as_deref().unwrap()
    }

    fn pins(&self) -> [Option<&str>; 2] {
        [&self.current, &self.next].map(|c| c.as_ref().map(|c| c.pin()))
    }

    /// The same fields without what differs from run to run: the clock, the
    /// pins and the certificates.
    fn shape(mut self) -> Answer {
        for text in [
            &mut self.now,
            &mut self.pin,
            &mut self.made,
            &mut self.ends,
            &mut self.certificate,
        ] {
            *text = text.take().map(|_| "text".into());
        }
        if let Some(state) = &mut self.state {
            state.written = state.written.take().map(|_| "text".into());
        }
        for cert in [&mut self.current, &mut self.next] {
            *cert = cert.take().map(|c| Box::new(c.shape()));
        }
        self
    }
}

/// What a command prints with `--json`, held to its schema.
#[track_caller]
fn printed(w: &World, words: &[&str]) -> String {
    let r = read_cert(w, &[words, &["--json"]].concat());
    assert_eq!(r.rc, 0, "{words:?}: {}", r.out);
    let schema = format!("read-cert-{}", words[0]);
    assert_eq!(schema_errors(&schema, &r.out), "", "{words:?}");
    r.out
}

#[track_caller]
fn object(w: &World, words: &[&str]) -> Answer {
    serde_json::from_str(&printed(w, words)).unwrap()
}

fn folder(w: &World) -> PathBuf {
    w.at().read_dir()
}

fn mode(p: &Path) -> u32 {
    fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
}

/// The lines of the private keys in the folder, each long enough to be found
/// nowhere by chance.
fn key_lines(w: &World) -> Vec<String> {
    let mut lines = vec![];
    for file in ["current.pem", "next.pem"] {
        let Ok(text) = fs::read_to_string(folder(w).join(file)) else {
            continue;
        };
        let key = text.split("-----END PRIVATE KEY").next().unwrap();
        lines.extend(key.lines().skip(1).map(str::to_string));
    }
    lines.retain(|l| l.len() >= 16);
    assert!(lines.len() >= 2, "{lines:?}");
    lines
}

/// Every file under `dir`.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        match fs::symlink_metadata(&p).unwrap() {
            m if m.is_dir() => out.extend(files(&p)),
            m if m.is_file() => out.push(p),
            _ => {}
        }
    }
    out
}

/// No server, no unit and no setting is asked for: a factory makes its
/// certificate before the read interface is switched on.
#[test]
fn the_commands_work_before_the_server_was_ever_there_and_while_it_is_off() {
    for server in [None, Some("TEHAS_READ_SERVER=off")] {
        let w = host("off");
        w.set_env(&server.into_iter().collect::<Vec<_>>());
        assert_eq!(object(&w, &["show"]).pins(), [None, None]);
        assert!(!folder(&w).exists(), "show makes nothing");
        let first = object(&w, &["make"]);
        assert_eq!(first.r#as.as_deref(), Some("current"));
        let next = object(&w, &["make", "--days", "365"]);
        assert_eq!(next.r#as.as_deref(), Some("next"));
        let switched = object(&w, &["switch", "--to", next.pin()]);
        assert_eq!(switched.switched, Some(true));
        let shown = object(&w, &["show"]);
        assert_eq!(shown.pins(), [Some(next.pin()), None]);
        assert_eq!(shown.current.unwrap().certificate, next.certificate);
        assert_eq!(w.calls(SYSTEMCTL_BIN), "");
        // The first command wrote when the interface was made.
        let alive = fs::read_to_string(folder(&w).join("alive")).unwrap();
        assert!(
            tehas_core::time::from_iso(alive.trim()).is_some(),
            "{alive}"
        );
    }
}

#[test]
fn a_bad_argument_is_64_and_writes_nothing() {
    let w = host("bad");
    for bad in [
        &[][..],
        &["renew"],
        &["make", "--days", "7"],
        &["switch", "--to", "current"],
    ] {
        let r = read_cert(&w, bad);
        assert_eq!(r.rc, 64, "{bad:?}: {}", r.out);
        has(&r.out, "usage: tehas read-cert");
    }
    assert!(!folder(&w).exists());
    let r = w.tehas("help", &["read-cert"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage: tehas read-cert show");
}

/// The harm: the server has no certificate it can use. The command is ended
/// by the system in the middle of its write, with part of the bytes on the
/// disk: `ulimit -f` counts 512 bytes here and the file is longer. The file
/// in progress is as closed as the others from its first byte, though the
/// umask is as loose as can be.
#[test]
fn a_cut_in_the_middle_of_a_write_leaves_the_old_files_whole() {
    let w = host("cut");
    let old = object(&w, &["make"]);
    let waiting = object(&w, &["make"]);
    let at = |f: &str| folder(&w).join(f);
    let before = ["current.pem", "next.pem"].map(|f| fs::read(at(f)).unwrap());
    let tehas = root().join("bin/tehas");
    let r = w.sh(&format!(
        r#"umask 0; bash --posix -c 'ulimit -c 0; ulimit -f 1; exec "$@"' cut '{}' read-cert make --replace"#,
        tehas.display()
    ));
    assert_ne!(r.rc, 0, "{}", r.out);
    let shown = object(&w, &["show"]);
    assert_eq!(
        shown.pins(),
        [Some(old.pin()), Some(waiting.pin())],
        "the waiting one can be switched to"
    );
    let after = ["current.pem", "next.pem"].map(|f| fs::read(at(f)).unwrap());
    assert!(before == after);
    let half = at("next.pem.new");
    assert_eq!(fs::metadata(&half).unwrap().len(), 512, "it was cut midway");
    assert_eq!(mode(&half), 0o600);
    // The next run finishes, and nothing of the cut one is left.
    let new = object(&w, &["make", "--replace"]);
    let switched = object(&w, &["switch", "--to", new.pin()]);
    assert_eq!(switched.switched, Some(true));
    assert!(!half.exists());
}

/// The harm: another account on the host reads the private key.
#[test]
fn the_folder_and_its_files_are_the_owners_alone_with_a_loose_umask() {
    let w = host("modes");
    let tehas = root().join("bin/tehas");
    let r = w.sh(&format!(
        "umask 0; '{0}' read-cert make && '{0}' read-cert make",
        tehas.display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(mode(&folder(&w)), 0o700);
    let found = files(&folder(&w));
    assert!(found.len() >= 3, "{found:?}");
    for f in found {
        assert_eq!(mode(&f), 0o600, "{}", f.display());
    }
}

/// The harm: someone who reads an output, a log or the list of processes can
/// pose as the factory. Every program the commands could start is one that
/// writes its arguments down first.
#[test]
fn the_private_key_is_in_no_output_no_argument_and_no_other_file() {
    let w = host("secret");
    for program in ["openssl", "id", "logger", "curl", "tar"] {
        let real = ["/usr/bin", "/bin"]
            .map(|d| format!("{d}/{program}"))
            .into_iter()
            .find(|p| Path::new(p).is_file())
            .unwrap_or_else(|| "/bin/false".into());
        w.stub(program, &format!("exec {real} \"$@\""));
    }
    let mut said = String::new();
    let mut keys = vec![];
    let mut go = |words: &[&str]| {
        for form in [&[][..], &["--json"]] {
            said.push_str(&read_cert(&w, &[words, form].concat()).out);
        }
        keys.extend(key_lines(&w));
    };
    go(&["make"]);
    go(&["make", "--replace"]);
    go(&["show"]);
    let next = object(&w, &["show"]).next.unwrap();
    go(&["switch", "--to", next.pin()]);
    go(&["switch", "--to", &"0".repeat(64)]);
    // A file with a key and no certificate of it is refused with no word of it.
    let current = folder(&w).join("current.pem");
    let whole = fs::read_to_string(&current).unwrap();
    write_atomic(&current, &whole.as_bytes()[..300], 0o600, &Temp::Pid).unwrap();
    go(&["show"]);
    assert_eq!(read_cert(&w, &["show"]).rc, 1);
    assert!(said.contains("BEGIN CERTIFICATE"), "{said}");
    assert!(!said.contains("PRIVATE KEY"), "{said}");
    for key in &keys {
        assert!(!said.contains(key.as_str()), "a command printed it");
    }
    // The programs' arguments (calls/), the logs and all else of the host.
    let own = folder(&w);
    let mut read = 0;
    for f in files(w.t()) {
        if f.starts_with(&own) {
            continue;
        }
        let bytes = String::from_utf8_lossy(&fs::read(&f).unwrap()).into_owned();
        read += 1;
        for key in &keys {
            assert!(!bytes.contains(key.as_str()), "{}", f.display());
        }
    }
    assert!(read > 5, "{read}");
    assert!(
        w.t().join("calls/timedatectl").is_file(),
        "no argument was recorded"
    );
}

/// `TEHAS_SAMPLES_WRITE=1` writes them. Their certificates are throwaway ones:
/// the private keys go with the home of the test.
#[test]
fn the_samples_are_objects_the_commands_print() {
    let w = host("samples");
    let show = || printed(&w, &["show"]);
    let none = show();
    let first = printed(&w, &["make"]);
    let current = show();
    let made = printed(&w, &["make"]);
    let again = printed(&w, &["make"]);
    let both = show();
    let next: Answer = serde_json::from_str(&made).unwrap();
    let switched = printed(&w, &["switch", "--to", next.pin()]);
    let served = printed(&w, &["switch", "--to", next.pin()]);
    // The machine was off for two hours, or its state is an old one.
    let ago = tehas_core::time::now() - 7200;
    let alive = folder(&w).join("alive");
    fs::write(&alive, tehas_core::read_folder::alive_text(ago)).unwrap();
    let old = show();
    assert_eq!(
        fs::read_to_string(&alive).unwrap(),
        tehas_core::read_folder::alive_text(ago),
        "show wrote the time"
    );
    for (sample, now) in [
        ("read-cert-show.none", none),
        ("read-cert-show.old", old),
        ("read-cert-show.current", current),
        ("read-cert-show.sample", both),
        ("read-cert-make.first", first),
        ("read-cert-make.sample", made),
        ("read-cert-make.waiting", again),
        ("read-cert-switch.sample", switched),
        ("read-cert-switch.served", served),
    ] {
        let file = root().join(format!("api/{sample}.json"));
        if std::env::var_os("TEHAS_SAMPLES_WRITE").is_some() {
            fs::write(&file, format!("{now}\n")).unwrap();
        }
        let kept: Answer = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let now: Answer = serde_json::from_str(&now).unwrap();
        assert_eq!(kept.shape(), now.shape(), "{sample}");
    }
}

/// `tehas read confirm` loads no settings, so it works while the interface is
/// off and whatever they hold.
#[test]
fn confirm_needs_no_settings_and_shows_no_word_that_it_refuses() {
    let w = host("confirm");
    w.env("TEHAS_READ_SERVER", "off");
    object(&w, &["make"]);
    let folder = folder(&w);
    let old = tehas_core::read_folder::alive_text(tehas_core::time::now() - 7200);
    fs::write(folder.join("alive"), &old).unwrap();
    for words in [
        &[][..],
        &["serve"],
        &["confirm", "--json"],
        &["confirm", "Zq7Zq7"],
    ] {
        let r = w.tehas("read", words);
        assert_eq!(r.rc, 64, "{words:?}: {}", r.out);
        lacks(&r.out, "Zq7");
        assert_eq!(fs::read_to_string(folder.join("alive")).unwrap(), old);
    }
    let before = object(&w, &["show"]);
    assert_eq!(before.state.unwrap().word, "old");
    let r = w.tehas("read", &["confirm"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let shown = object(&w, &["show"]);
    has(&r.out, shown.pins()[0].unwrap());
    assert_eq!(shown.state.unwrap().word, "good");
    for line in key_lines(&w) {
        lacks(&r.out, &line);
    }
}

/// With a key in the list a certificate that waits is a renewal: refused, a
/// person could not confirm in the midst of one. With none served it is not.
#[test]
fn confirm_takes_a_renewal_that_waits_and_no_waiting_one_without_a_served_one() {
    let w = host("confirm-next");
    object(&w, &["make"]);
    let words = ["make", "--name", "north", "--rights", "status"];
    assert_eq!(w.tehas("read-key", &words).rc, 0);
    object(&w, &["make"]);
    let r = w.tehas("read", &["confirm"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "keys         1");

    let shown = object(&w, &["show"]);
    fs::remove_file(folder(&w).join("current.pem")).unwrap();
    let r = w.tehas("read", &["confirm"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, &format!("switch --to {}", shown.pins()[1].unwrap()));
}

/// The harm: a person follows the manual after somebody may have got into the
/// container, and a key or a private key that it could read is still good. The
/// commands and the signs are those of host/docs/tools-control.md.
#[test]
fn the_steps_after_a_taken_container_leave_no_key_and_no_certificate_of_before() {
    let manual = fs::read_to_string(root().join("host/docs/tools-control.md")).unwrap();
    let part = manual
        .split("**When somebody may have got into")
        .nth(1)
        .unwrap();
    let steps: Vec<&str> = part.split("```").nth(1).unwrap().trim().lines().collect();
    let w = host("taken");
    let make = ["make", "--name", "a", "--rights", "logs"];
    assert_eq!(w.tehas("read-key", &make).rc, 0);
    object(&w, &["make"]);
    object(&w, &["make"]);
    let before = object(&w, &["show"]);
    let before = before.pins().map(|pin| pin.unwrap().to_string());

    let mut pin = String::new();
    for step in &steps {
        let step = step.replace("<the pin that make gave>", &pin);
        let words: Vec<&str> = step.split(' ').collect();
        match words[..] {
            // The unit's stop and start.
            [_, "--user", ..] => {}
            ["tehas", "read-key", ..] => assert_eq!(w.tehas("read-key", &words[2..]).rc, 0),
            ["tehas", "read-cert", "make", ..] => {
                pin = object(&w, &words[2..]).pin().to_string();
            }
            ["tehas", "read-cert", ..] => assert_eq!(read_cert(&w, &words[2..]).rc, 0, "{step}"),
            _ => panic!("{step}"),
        }
    }
    assert_eq!(w.tehas("read-key", &["list"]).out.trim(), "no keys");
    let after = object(&w, &["show"]);
    assert_eq!(after.pins(), [Some(&*pin), None]);
    assert!(!before.contains(&pin));
    // The port opens on it.
    assert_eq!(after.state.unwrap().word, "good");
}
