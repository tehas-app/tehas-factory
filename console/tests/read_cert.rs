//! `tehas read-cert` end to end: bin/tehas of this checkout with this build's
//! console, on a home of its own. The renewal, the dates and the certificate
//! itself are tested beside the code (console/ops/src/read_cert/tests.rs).
//! Here: what reaches the disk, the output, other programs and the pack, and
//! the objects of api/read-cert-show.*.json, api/read-cert-make.*.json and
//! api/read-cert-switch.*.json.
//!
//! To write the samples again after a change to the object:
//!   TEHAS_SAMPLES_WRITE=1 cargo test --locked -p console --test read_cert

mod common;

use common::*;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tehas_core::file::write_atomic;
use tehas_core::file::Temp;

fn host(name: &str) -> World {
    World::new(&format!("read-cert-{name}"))
}

fn read_cert(w: &World, words: &[&str]) -> Run {
    w.tehas("read-cert", words)
}

/// The object a command prints, held to its schema.
#[track_caller]
fn object(w: &World, words: &[&str]) -> Value {
    let r = read_cert(w, &[words, &["--json"]].concat());
    assert_eq!(r.rc, 0, "{words:?}: {}", r.out);
    let schema = format!("read-cert-{}", words[0]);
    assert_eq!(schema_errors(&schema, &r.out), "", "{words:?}");
    serde_json::from_str(&r.out).unwrap()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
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
        let none = object(&w, &["show"]);
        assert_eq!(none.as_object().unwrap().len(), 2, "{none}");
        assert!(!folder(&w).exists(), "show makes nothing");
        let first = object(&w, &["make"]);
        assert_eq!(first["as"], "current");
        let next = object(&w, &["make", "--days", "365"]);
        assert_eq!(next["as"], "next");
        let pin = text(&next["pin"]);
        let switched = object(&w, &["switch", "--to", &pin]);
        assert_eq!(switched["switched"], true);
        let shown = object(&w, &["show"]);
        assert_eq!(shown["current"]["pin"], json!(pin));
        assert_eq!(shown["current"]["certificate"], next["certificate"]);
        assert!(shown.get("next").is_none(), "{shown}");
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
    let old = text(&object(&w, &["make"])["pin"]);
    let waiting = text(&object(&w, &["make"])["pin"]);
    let at = |f: &str| folder(&w).join(f);
    let before = ["current.pem", "next.pem"].map(|f| fs::read(at(f)).unwrap());
    let tehas = root().join("bin/tehas");
    let r = w.sh(&format!(
        r#"umask 0; bash --posix -c 'ulimit -c 0; ulimit -f 1; exec "$@"' cut '{}' read-cert make --replace"#,
        tehas.display()
    ));
    assert_ne!(r.rc, 0, "{}", r.out);
    let shown = object(&w, &["show"]);
    assert_eq!(shown["current"]["pin"], json!(old));
    assert_eq!(
        shown["next"]["pin"],
        json!(waiting),
        "it can be switched to"
    );
    let after = ["current.pem", "next.pem"].map(|f| fs::read(at(f)).unwrap());
    assert!(before == after);
    let half = at("next.pem.new");
    assert_eq!(fs::metadata(&half).unwrap().len(), 512, "it was cut midway");
    assert_eq!(mode(&half), 0o600);
    // The next run finishes, and nothing of the cut one is left.
    let new = text(&object(&w, &["make", "--replace"])["pin"]);
    assert_eq!(object(&w, &["switch", "--to", &new])["switched"], true);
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
    for program in ["openssl", "id", "logger", "curl", "git", "tar"] {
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
    let next = text(&object(&w, &["show"])["next"]["pin"]);
    go(&["switch", "--to", &next]);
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
    assert!(w.t().join("calls/id").is_file(), "no argument was recorded");
}

/// `TEHAS_SAMPLES_WRITE=1` writes them. Their certificates are throwaway ones:
/// the private keys go with the home of the test.
#[test]
fn the_samples_are_objects_the_commands_print() {
    let w = host("samples");
    let show = || object(&w, &["show"]);
    let none = show();
    let first = object(&w, &["make"]);
    let current = show();
    let made = object(&w, &["make"]);
    let again = object(&w, &["make"]);
    let both = show();
    let pin = text(&made["pin"]);
    let switched = object(&w, &["switch", "--to", &pin]);
    let served = object(&w, &["switch", "--to", &pin]);
    for (sample, now) in [
        ("read-cert-show.none", none),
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
        let sample = fs::read_to_string(&file).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(
            schema_errors(name.split('.').next().unwrap(), &sample),
            "",
            "{name}"
        );
        let sample: Value = serde_json::from_str(&sample).unwrap();
        // The clock, the pins and the certificates differ from run to run.
        assert_eq!(shape(&sample), shape(&now), "{name}");
    }
}

/// The fields of an object, with the words that say what was done.
fn shape(v: &Value) -> Value {
    match v {
        Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), shape(v))).collect(),
        Value::String(s) if s == "current" || s == "next" => v.clone(),
        Value::String(_) => json!("text"),
        other => other.clone(),
    }
}
