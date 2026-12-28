//! `tehas read-key` as a person types it: through the front of bin/tehas, in a
//! home of its own, with no settings and no unit there. What the command does
//! with the keys is held beside its code (console/ops/src/read_key.rs).

mod common;

use common::schema_errors;
use serde::Deserialize;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use tehas_core::home::Home;
use tehas_core::read_folder::ReadFolder;
use tehas_core::read_keys::{check, Refusal, Right};
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;
use tehas_core::time::now;

struct Host {
    t: TestDir,
    home: PathBuf,
}

impl Host {
    fn new(name: &str) -> Host {
        let t = TestDir::new(name);
        let home = t.join("tehas");
        fs::create_dir(&home).unwrap();
        fs::create_dir(t.join("bin")).unwrap();
        write_exe(t.join("bin/timedatectl"), "#!/bin/sh\necho yes\n").unwrap();
        Host { t, home }
    }

    /// `tehas <words>` with these settings in the environment, under a umask
    /// that takes nothing away.
    fn tehas(&self, env: &[(&str, &str)], words: &[&str]) -> Output {
        let path = format!("{}:/usr/bin:/bin", self.t.join("bin").display());
        let mut c = Command::new("bash");
        c.args(["-c", "umask 000; exec \"$@\"", "bash"])
            .arg(env!("CARGO_BIN_EXE_console"))
            .args(["front", "/nowhere", "1000", "/bin/bash", "tehas"])
            .args(words)
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.t.path())
            .env("TEHAS_HOME", &self.home)
            .envs(env.iter().copied());
        c.output().unwrap()
    }

    fn folder(&self) -> ReadFolder {
        ReadFolder::of(&Home::new(&self.home))
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The parts of the three answers that these tests read.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    id: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    keys: Vec<Named>,
    #[serde(default)]
    removed: Vec<Named>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Named {
    id: String,
    state: Option<String>,
}

/// The one line of standard output, which fits its schema.
#[track_caller]
fn json(out: &Output, schema: &str) -> Answer {
    assert!(out.status.success(), "{}", text(&out.stderr));
    let line = text(&out.stdout);
    assert_eq!(schema_errors(schema, &line), "", "{schema}");
    serde_json::from_str(&line).unwrap()
}

const MAKE: [&str; 6] = ["read-key", "make", "--name", "north", "--rights", "logs"];

/// The commands work before the interface was ever there and whatever its
/// switch says, on a host with no settings at all.
#[test]
fn the_commands_work_with_the_interface_off_and_never_there() {
    for env in [
        &[][..],
        &[("TEHAS_READ_SERVER", "off")],
        &[("TEHAS_READ_SERVER", "on")],
    ] {
        let h = Host::new("read-key-off");
        let none = h.tehas(env, &["read-key", "list", "--json"]);
        assert_eq!(json(&none, "read-key-list").keys, []);
        assert!(!h.home.join("read").exists(), "list makes nothing");
        let made = h.tehas(env, &[&MAKE[..], &["--json"]].concat());
        let made = json(&made, "read-key-make");
        let listed = h.tehas(env, &["read-key", "list", "--json"]);
        let listed = json(&listed, "read-key-list");
        assert_eq!(listed.keys[0].id, made.id);
        assert_eq!(listed.keys[0].state.as_deref(), Some("good"));
        let gone = h.tehas(env, &["read-key", "remove", &made.id, "--json"]);
        assert_eq!(json(&gone, "read-key-remove").removed[0].id, made.id);
        let all = h.tehas(env, &["read-key", "remove", "--all", "--json"]);
        assert_eq!(json(&all, "read-key-remove").removed, []);
    }
    let h = Host::new("read-key-nohome");
    let code = |env| h.tehas(env, &["read-key", "list"]).status.code();
    assert_eq!(code(&[("TEHAS_HOME", "")]), Some(0));
    assert_eq!(code(&[("TEHAS_HOME", ""), ("HOME", "")]), Some(78));
}

/// The key that is printed is the key that opens, with its one right.
#[test]
fn the_printed_key_opens_what_it_was_given_until_it_is_removed() {
    let h = Host::new("read-key-opens");
    let out = text(&h.tehas(&[], &MAKE).stdout);
    let field = |name: &str| {
        let line = out.lines().find_map(|l| l.strip_prefix(name));
        line.unwrap_or_else(|| panic!("{name}")).trim().to_string()
    };
    let header = format!("Bearer {}", field("key"));
    let reader = check(&h.folder(), Some(&header), now()).unwrap();
    assert_eq!((reader.id(), reader.name()), (&*field("id"), "north"));
    assert_eq!(reader.may(Right::Logs), Ok(()));
    assert_eq!(
        reader.may(Right::Status),
        Err(Refusal::NoRight(Right::Status))
    );
    assert!(h
        .tehas(&[], &["read-key", "remove", &field("id")])
        .status
        .success());
    assert_eq!(
        check(&h.folder(), Some(&header), now()),
        Err(Refusal::NoKey)
    );
}

fn mode(p: &Path) -> u32 {
    fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
}

/// With a umask that takes nothing away the folders are the owner's alone, and
/// so is each file at every moment that this test can see it.
#[test]
fn the_folders_and_their_files_are_the_owners_alone_from_the_first_byte() {
    let h = Host::new("read-key-modes");
    let (read, log) = (h.home.join("read"), h.home.join("read-log"));
    let done = AtomicBool::new(false);
    let watch = || {
        let (mut seen, mut open) = (0u64, Vec::new());
        while !done.load(Ordering::Relaxed) {
            for dir in [&read, &log] {
                let names = fs::read_dir(dir).into_iter().flatten().flatten();
                for path in names.map(|e| e.path()).chain([dir.clone()]) {
                    if let Ok(m) = fs::symlink_metadata(&path) {
                        seen += 1;
                        if m.permissions().mode() & 0o077 != 0 {
                            open.push(path);
                        }
                    }
                }
            }
        }
        (seen, open)
    };
    let (seen, open) = std::thread::scope(|s| {
        let watching = s.spawn(watch);
        for _ in 0..20 {
            assert!(h.tehas(&[], &MAKE).status.success());
        }
        done.store(true, Ordering::Relaxed);
        watching.join().unwrap()
    });
    assert!(seen > 0);
    assert_eq!(open, Vec::<PathBuf>::new());
    assert_eq!((mode(&read), mode(&log)), (0o700, 0o700));
    for dir in [&read, &log] {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            assert_eq!(mode(&path), 0o600, "{}", path.display());
        }
    }
}

/// Every command is run, those that are refused too, some with a key pasted
/// where an id or a name belongs. The key is in the one answer of `make` and
/// nowhere else, and the hash in the store alone.
#[test]
fn no_key_and_no_hash_is_in_any_other_output_or_log() {
    let h = Host::new("read-key-leak");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let key = json(&made, "read-key-make").key;
    let secret = &key[key.len() - 43..];
    let store = h.home.join("read/keys.json");
    let kept = fs::read_to_string(&store).unwrap();
    let at = kept.find("\"sha256\":\"").unwrap() + 10;
    let hash = &kept[at..at + 64];
    assert!(!kept.contains(secret));
    let mut said = text(&made.stderr);
    let mut run = |words: &[&str]| {
        let out = h.tehas(&[], words);
        said.push_str(&text(&out.stdout));
        said.push_str(&text(&out.stderr));
        out.status.code().unwrap()
    };
    for words in [
        &["read-key", "list"][..],
        &["read-key", "list", "--json"],
        &["read-key", "make", "--name", "north", "--rights", "status"],
    ] {
        assert_eq!(run(words), 0, "{}", words[1]);
    }
    for words in [
        &["read-key", "remove", &key][..],
        &["read-key", "list", &key],
        &["read-key", &key],
        &["read-key", "make", "--name", &key, "--rights", "logs"],
        &["read-key", "make", "--name", "a", "--rights", &key],
        &[
            "read-key", "make", "--name", "a", "--rights", "logs", "--days", &key,
        ],
        &["read-key", "remove", secret],
        &["read-key", "remove", hash],
    ] {
        assert_eq!(run(words), 64);
    }
    // A list that is damaged in its hash is an error that shows none of it.
    fs::write(&store, kept.replacen(hash, &format!("{hash}\" \""), 1)).unwrap();
    assert_eq!(run(&["read-key", "list"]), 1);
    assert_eq!(run(&["read-key", "remove", "0a1b2c3d"]), 1);
    assert_eq!(run(&["read-key", "remove", "--all"]), 0);
    for e in fs::read_dir(h.home.join("read-log")).unwrap() {
        said.push_str(&fs::read_to_string(e.unwrap().path()).unwrap());
    }
    assert!(said.contains("north"), "the search finds what is there");
    for (what, value) in [("key", secret), ("hash", hash)] {
        assert!(!said.contains(value), "a {what} is in an output or a log");
    }
}
