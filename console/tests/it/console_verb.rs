//! `tehas console` as a host runs it: the plain answer, the file that is
//! not there, and the home that is not there. The `--json` answer and its
//! samples stand in console/tests/it/json_contract.rs; the tail rules beside
//! the source in src/snapshot.rs.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tehas_core::home::Home;
use tehas_core::testdir::TestDir;

const CONSOLE: &str = env!("CARGO_BIN_EXE_console");

/// The verb through the front, as bin/tehas reaches it: the front runs it
/// with no settings and no store. Its home is TEHAS_HOME; with none given,
/// neither HOME nor TEHAS_HOME is set, as on a host with neither.
fn front(dir: &TestDir, home: Option<&Path>, words: &[&str]) -> (i32, String, String) {
    let mut c = Command::new(CONSOLE);
    c.arg("front")
        .arg(dir.path().join("libexec"))
        .args(["1000", "/bin/bash", "tehas", "console"])
        .args(words)
        .env_clear()
        .env("PATH", "/usr/bin:/bin");
    if let Some(h) = home {
        c.env("TEHAS_HOME", h);
    }
    let Output {
        status,
        stdout,
        stderr,
        ..
    } = c.output().expect("the console binary runs");
    (
        status.code().expect("an exit code"),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// The last lines of the issue's console file, one per line, masked as a
/// log is, with no JSON around them. The trailing blank lines take no room.
#[test]
fn the_plain_answer_prints_the_masked_lines() {
    let d = TestDir::new("console-verb-plain");
    let home = d.path().join("tehas");
    let live = Home::new(&home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(
        live.join("console-7.txt"),
        "one\nexport DB_PASSWORD=zyxwvutsrq0123456789abcdef\nthree\n\n\n",
    )
    .unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["7"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert_eq!(out, "one\nexport DB_PASSWORD=***\nthree\n");
    assert_eq!(err, "");
}

/// The harm: the verb is started with no HOME, does not know the home that a console
/// file has in its shape, and shows the end of a secret below it.
#[test]
fn with_no_home_set_it_shows_no_more_than_with_it() {
    let d = TestDir::new("console-verb-env");
    let home = d.path().join("tehas");
    let live = Home::new(&home).live_dir();
    fs::create_dir_all(&live).unwrap();
    // The home that the system has for this account.
    let system = Command::new("/bin/bash")
        .args(["-c", "echo ~"])
        .env_clear()
        .output()
        .unwrap();
    let account = String::from_utf8(system.stdout).unwrap().trim().to_string();
    assert!(account.starts_with('/') && account.len() > 1, "{account}");
    let secret = format!("{account}/keys/Zt6nLp3QwV8y");
    let folders = tehas_core::served::Folders::of(&home, Some(Path::new(&account)));
    fs::write(
        live.join("console-7.txt"),
        folders.in_shape(&format!("uses {secret} here\n")),
    )
    .unwrap();
    let shown = |set: Option<&str>| {
        let mut c = Command::new(CONSOLE);
        c.arg("front").arg(d.path().join("libexec"));
        c.args(["1000", "/bin/bash", "tehas", "console", "7"]);
        c.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("TEHAS_HOME", &home);
        c.env("LATE_SECRET", &secret)
            .envs(set.map(|home| ("HOME", home)));
        String::from_utf8(c.output().unwrap().stdout).unwrap()
    };
    for set in [Some(account.as_str()), Some(""), None] {
        assert_eq!(shown(set), "uses *** here\n", "HOME {set:?}");
    }
}

/// No file of that issue's name: the answer is 1, and the line says so.
#[test]
fn no_console_file_of_the_issue_is_one() {
    let d = TestDir::new("console-verb-missing");
    let home = d.path().join("tehas");
    fs::create_dir_all(Home::new(&home).live_dir()).unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["4"]);
    assert_eq!(rc, 1, "out: {out}");
    assert!(err.contains("no console file of issue 4"), "stderr: {err}");
}

/// Neither TEHAS_HOME nor HOME: 64, as an argument that cannot be right.
#[test]
fn no_home_is_64() {
    let d = TestDir::new("console-verb-nohome");
    let (rc, out, err) = front(&d, None, &["7"]);
    assert_eq!(rc, 64, "out: {out}");
    assert!(
        err.contains("neither TEHAS_HOME nor HOME is set"),
        "stderr: {err}"
    );
}

/// A number with a sign is no number: 64 with the usage, not 1.
#[test]
fn a_signed_number_is_a_usage_error() {
    let d = TestDir::new("console-verb-signed");
    let home = d.path().join("tehas");
    let live = Home::new(&home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("console-7.txt"), "seven\n").unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["+7"]);
    assert_eq!(rc, 64, "out: {out}");
    assert!(err.contains("usage"), "stderr: {err}");
}

/// A key that crosses lines prints no body of it. The rule is the core's
/// (its own tests are in src/mask.rs); these pin the verb's plain path and
/// the window that starts inside a key: the kept 200 lines begin below the
/// header, so the body and an orphan footer mute from the window's first
/// line. The `--json` answer serializes the same masked section, and
/// json_contract pins its shape. #4019.
#[test]
fn a_key_that_spans_lines_prints_no_body() {
    let body1 = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
    let body2 = "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=";
    let key =
        format!("-----BEGIN EC PRIVATE KEY-----\n{body1}\n{body2}\n-----END EC PRIVATE KEY-----\n");
    let d = TestDir::new("console-verb-pem");
    let home = d.path().join("tehas");
    let live = Home::new(&home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("console-7.txt"), format!("before\n{key}after\n")).unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["7"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(out.starts_with("before\n"), "{out}");
    assert!(out.ends_with("after\n"), "{out}");
    assert!(
        !out.contains("MHcCAQEE") && !out.contains("dGVzdGluZ2xpbmVz"),
        "{out}"
    );

    // A window whose kept 200 lines start inside a key: four lines with the
    // header sit above the window, so its first lines are a body line, the
    // other body line and the footer, and they mute from the window's start.
    let mut lines: Vec<String> = (1..4).map(|i| format!("filler {i}")).collect();
    lines.push("-----BEGIN EC PRIVATE KEY-----".to_string());
    lines.push(body1.to_string());
    lines.push(body2.to_string());
    lines.push("-----END EC PRIVATE KEY-----".to_string());
    lines.extend((9..205).map(|i| format!("more {i}")));
    lines.push("done".to_string());
    fs::write(live.join("console-8.txt"), lines.join("\n") + "\n").unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["8"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(
        !out.contains("MHcCAQEE") && !out.contains("dGVzdGluZ2xpbmVz"),
        "{out}"
    );
    assert!(out.ends_with("done\n"), "{out}");
    assert!(out.starts_with("***\n"), "{out}");

    // The read holds the whole small file and masks it before the cut, so
    // a block opened above the kept 200 lines keeps its state into them.
    // The file has 251 lines and the window keeps lines 52..251: the header
    // sits on line 6, two hundred and forty-six lines above the file's end,
    // and the key is long: two hundred and forty-four body lines, the file
    // stopping before its footer. A cut that masked after keeping would mute
    // the body lines by the leading-run rule and print the last line, which
    // is too short to be read as body: the block the header opened above the
    // cut mutes it too. #4019.
    let short_last = "qZx7wRt2vBn4";
    let mut lines: Vec<String> = (1..6).map(|i| format!("filler {i}")).collect();
    lines.push("-----BEGIN EC PRIVATE KEY-----".to_string());
    lines.extend((0..122).flat_map(|_| [body1.to_string(), body2.to_string()]));
    lines.push(short_last.to_string());
    assert_eq!(lines.len(), 251);
    fs::write(live.join("console-9.txt"), lines.join("\n") + "\n").unwrap();
    let (rc, out, err) = front(&d, Some(&home), &["9"]);
    assert_eq!(rc, 0, "stderr: {err}");
    assert!(
        !out.contains("MHcCAQEE") && !out.contains("dGVzdGluZ2xpbmVz"),
        "{out}"
    );
    // The line that a cut-first mask would print: no marker is left in the
    // window, and it is no shape the run rule reads.
    assert!(!out.contains(short_last), "{out}");
    assert!(out.starts_with("***\n"), "{out}");
    assert_eq!(out.lines().count(), 200, "{out}");
}
