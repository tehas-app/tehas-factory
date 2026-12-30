//! The table of what the tests' stand-ins for systemctl take
//! (`tehas_core::testing::SYSTEMCTL_COMMANDS`), held to the real program.
//!
//! The health file asked systemd without a command for weeks and was refused each
//! time, and its tests stayed green: their stand-in took any words.

use std::path::Path;
use std::process::{Command, Output};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{write_exe, SYSTEMCTL_BIN, SYSTEMCTL_COMMANDS, SYSTEMCTL_OPTIONS};

/// What was refused for its words alone, and not for a unit or a bus.
fn is_refused(out: &Output) -> bool {
    let said = String::from_utf8_lossy(&out.stderr);
    said.contains("Unknown command verb") || said.contains("unrecognized option")
}

/// Asked with an empty home and a bus that is not there: the words are read
/// first, and nothing on this machine can change.
fn asked(program: &Path, home: &Path, words: &[&str]) -> Option<Output> {
    let mut asks = Command::new(program);
    asks.args(words).env_clear().env("LC_ALL", "C");
    asks.env("HOME", home).env("PATH", "/usr/bin:/bin");
    asks.env("XDG_RUNTIME_DIR", home.join("none"));
    asks.env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
    asks.output().ok()
}

/// Each word of the table in a call, and calls that are wrong by one word.
fn calls() -> (Vec<Vec<&'static str>>, Vec<Vec<&'static str>>) {
    let commands = SYSTEMCTL_COMMANDS.iter();
    let mut taken: Vec<Vec<&str>> = commands.map(|c| vec!["--user", c, "x.service"]).collect();
    taken.extend(SYSTEMCTL_OPTIONS.iter().map(|option| match *option {
        "-p" => vec!["--user", "show", "-p", "ActiveState", "x.service"],
        "--state=*" => vec!["--user", "list-units", "--state=active"],
        option => vec!["--user", option, "list-units"],
    }));
    let refused = vec![
        vec!["--user", "--failed", "--plain", "--no-legend", "tehas-*"],
        vec!["--user", "restrat", "x.service"],
        vec!["--user", "--faild", "list-units"],
    ];
    (taken, refused)
}

#[test]
fn a_stand_in_takes_and_refuses_what_the_table_says() {
    let dir = TestDir::new("words-of-a-stand-in");
    let program = dir.join(SYSTEMCTL_BIN);
    write_exe(&program, "#!/bin/sh\necho ran\n").unwrap();
    let (taken, refused) = calls();
    for words in taken.iter().chain([&vec!["--user", "--failed"]]) {
        let out = asked(&program, dir.path(), words).unwrap();
        assert!(out.status.success() && out.stdout == b"ran\n", "{words:?}");
    }
    for words in refused {
        let out = asked(&program, dir.path(), &words).unwrap();
        assert!(is_refused(&out) && out.stdout.is_empty(), "{words:?}");
        assert_eq!(out.status.code(), Some(1));
    }
    // Another program is left as its test wrote it.
    let other = dir.join("other");
    write_exe(&other, "#!/bin/sh\necho ran\n").unwrap();
    let out = asked(&other, dir.path(), &["restrat"]).unwrap();
    assert_eq!(out.stdout, b"ran\n");
}

#[test]
fn the_real_one_takes_and_refuses_the_same() {
    let dir = TestDir::new("words-of-the-real-one");
    let real = ["/usr/bin", "/bin"].map(|dir| Path::new(dir).join(SYSTEMCTL_BIN));
    let Some(real) = real.into_iter().find(|program| program.is_file()) else {
        eprintln!("NOT ASKED: this machine has no {SYSTEMCTL_BIN}");
        return;
    };
    let (taken, refused) = calls();
    for (words, is_wrong) in
        (taken.iter().map(|w| (w, false))).chain(refused.iter().map(|w| (w, true)))
    {
        let out = asked(&real, dir.path(), words).unwrap();
        assert!(!out.status.success(), "it reached a systemd: {words:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(is_refused(&out), is_wrong, "{words:?}: {said}");
    }
}
