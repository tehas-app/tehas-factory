//! `tehas read-key` as a person types it: through the front of bin/tehas, in a
//! home of its own, with no settings and no unit there. What the command does
//! with the keys is held beside its code (console/ops/src/read_key.rs).

mod common;

use common::{schema_errors, World};
use serde::Deserialize;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tehas_core::home::Home;
use tehas_core::read_folder::{alive_text, LogFile, LogLine, ReadFile, ReadFolder};
use tehas_core::read_keys::{self, check, Refusal, Right, Store};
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
        self.command(env, words).output().unwrap()
    }

    fn command(&self, env: &[(&str, &str)], words: &[&str]) -> Command {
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
        c
    }

    /// The command while no file can grow past `kib` KiB: its status and its
    /// words for a person.
    fn tight(&self, kib: u32, words: &[&str]) -> (Option<i32>, String) {
        let run = self.command(&[], words);
        let script = format!("trap '' XFSZ; ulimit -f {kib}; exec \"$@\"");
        let mut c = Command::new("bash");
        c.args(["-c", &script, "bash"])
            .arg(run.get_program())
            .args(run.get_args())
            .env_clear();
        for (name, value) in run.get_envs() {
            c.env(name, value.unwrap());
        }
        let out = c.output().unwrap();
        (out.status.code(), text(&out.stderr))
    }

    /// A new key, as `make --json` gives it.
    fn make(&self) -> Answer {
        let made = self.tehas(&[], &[&MAKE[..], &["--json"]].concat());
        json(&made, "read-key-make")
    }

    /// Whether a request with this key is let in.
    fn opens(&self, made: &Answer) -> bool {
        let header = format!("Bearer {}", made.key);
        check(&self.folder(), Some(&header), now()).is_ok()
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

/// The harm: a person gives a key with a right that shows more than they think, and
/// nobody told them.
#[test]
fn make_says_what_the_rights_of_the_key_show_and_leaves_its_answer_alone() {
    let h = Host::new("read-key-shows");
    let make = |rights: &str, json: &[&str]| {
        let words = ["read-key", "make", "--name", "north", "--rights", rights];
        let out = h.tehas(&[], &[&words[..], json].concat());
        assert!(out.status.success(), "{}", text(&out.stderr));
        (text(&out.stdout), text(&out.stderr))
    };
    let of = |right: &str| format!("tehas read-key: {right} shows ");
    let mask = "the mask does not know a password";
    for json in [&[][..], &["--json"]] {
        let (_, said) = make("status", json);
        assert!(!said.contains(" shows ") && !said.contains(mask), "{said}");
        for given in ["events", "runs", "logs", "status,events,runs,logs"] {
            let (answer, said) = make(given, json);
            for right in ["events", "runs", "logs"] {
                let is_given = given.contains(right);
                assert_eq!(said.contains(&of(right)), is_given, "{given}: {said}");
            }
            assert_eq!(said.matches(mask).count(), 1, "{given}: {said}");
            assert!(!answer.contains(" shows ") && !answer.contains(mask));
        }
    }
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
    assert_eq!(reader.may(Right::Logs).unwrap().right(), Right::Logs);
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

/// A key that nobody was shown is not left behind, and the command ends with a
/// status of its own and no panic.
#[test]
fn a_key_that_could_not_be_shown_is_taken_out_again() {
    for json in [&["--json"][..], &[]] {
        let h = Host::new("read-key-full");
        let mut c = h.command(&[], &[&MAKE[..], json].concat());
        c.stdout(
            fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap(),
        );
        let out = c.stderr(std::process::Stdio::piped()).output().unwrap();
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("taken out again"), "{said}");
        let listed = h.tehas(&[], &["read-key", "list", "--json"]);
        assert_eq!(crate::json(&listed, "read-key-list").keys, []);
        for words in [
            &["read-key", "list"][..],
            &["read-key", "remove", "--all"],
            &["read-cert", "make"],
            &["read-cert", "show"],
        ] {
            let mut c = h.command(&[], words);
            c.stdout(
                fs::OpenOptions::new()
                    .write(true)
                    .open("/dev/full")
                    .unwrap(),
            );
            assert_eq!(c.output().unwrap().status.code(), Some(1), "{words:?}");
        }
    }
}

/// On a full disk a removal cannot write its line. The key stops all the same,
/// the command says that it is not done, and the next one writes the line. A
/// key that finds no room for its line is not made.
#[test]
fn on_a_full_disk_a_key_goes_and_none_is_made() {
    let h = Host::new("read-key-room");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let made = json(&made, "read-key-make");
    let header = format!("Bearer {}", made.key);
    let list = h.home.join("read/keys.json");
    let log = h.home.join("read-log/keys.log");
    let old = fs::read_to_string(&list).unwrap();
    // No file grows past 1 KiB, and the log is nearly there.
    let mut full = fs::read_to_string(&log).unwrap();
    let frame = "{\"name\":\"\"}\n".len();
    let pad = "x".repeat(1020 - full.len() - frame);
    full.push_str(&format!("{{\"name\":\"{pad}\"}}\n"));
    fs::write(&log, &full).unwrap();
    let tight = |words: &[&str]| h.tight(1, words);
    let (rc, said) = tight(&MAKE);
    assert_eq!(rc, Some(1), "{said}");
    assert_eq!(fs::read_to_string(&list).unwrap(), old);
    assert_eq!(fs::read_to_string(&log).unwrap(), full, "no half line");

    let (rc, said) = tight(&["read-key", "remove", &made.id]);
    assert_eq!(rc, Some(1), "{said}");
    assert!(said.contains("run the command again"), "{said}");
    let ask = || check(&h.folder(), Some(&header), now()).map(|_| ());
    assert_eq!(ask(), Err(Refusal::NoKey));
    assert_eq!(fs::read_to_string(&log).unwrap(), full, "no half line");

    // There is room again.
    let again = h.tehas(&[], &["read-key", "remove", &made.id]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    fs::write(&list, old).unwrap();
    assert!(h.tehas(&[], &["read-key", "list"]).status.success());
    assert_eq!(
        ask(),
        Err(Refusal::NoKey),
        "the old list brings nothing back"
    );
}

/// A disk with no room at all: a stolen key goes with `remove --all`, because
/// to take the list away needs none. With room again the next run ends it.
#[test]
fn with_no_room_at_all_remove_all_shuts_every_key() {
    let h = Host::new("read-key-none");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let made = json(&made, "read-key-make");
    let header = format!("Bearer {}", made.key);
    let ask = || check(&h.folder(), Some(&header), now()).map(|_| ());
    let list = h.home.join("read/keys.json");
    let old = fs::read_to_string(&list).unwrap();

    let (rc, said) = h.tight(0, &["read-key", "remove", &made.id]);
    assert_eq!(rc, Some(1), "{said}");
    assert!(said.contains("the key still opens"), "{said}");
    assert_eq!(ask(), Ok(()), "as it says");

    let (rc, said) = h.tight(0, &["read-key", "remove", "--all"]);
    assert_eq!(rc, Some(1), "{said}");
    assert!(said.contains("every key is shut now"), "{said}");
    assert!(said.contains("run the command again"), "{said}");
    assert_eq!(ask(), Err(Refusal::NoKey));

    let again = h.tehas(&[], &["read-key", "remove", "--all"]);
    assert!(again.status.success(), "{}", text(&again.stderr));
    fs::write(&list, old).unwrap();
    assert!(h.tehas(&[], &["read-key", "list"]).status.success());
    assert_eq!(
        ask(),
        Err(Refusal::NoKey),
        "the old list brings nothing back"
    );
}

/// The harm: on a disk that is still full a second `remove --all` said that the
/// key still opens, with the list away and every key shut. One key was taken out
/// before, so the log has something to teach a list that cannot be written.
#[test]
fn with_no_room_a_second_remove_all_does_not_say_that_a_key_opens() {
    let h = Host::new("read-key-twice");
    let make = || {
        let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
        json(&made, "read-key-make")
    };
    let (before, made) = (make(), make());
    let gone = h.tehas(&[], &["read-key", "remove", &before.id]);
    assert!(gone.status.success());
    let header = format!("Bearer {}", made.key);
    for words in [
        &["read-key", "remove", "--all"][..],
        &["read-key", "remove", "--all"],
        &["read-key", "remove", &made.id],
        &["read-key", "remove", "--all"],
    ] {
        let (rc, said) = h.tight(0, words);
        assert_eq!(rc, Some(1), "{said}");
        for part in ["every key is shut now", "keys.log", "run the command again"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(!said.contains("still opens"), "{said}");
        assert!(!h.home.join("read/keys.json").exists());
        let asked = check(&h.folder(), Some(&header), now()).map(|_| ());
        assert_eq!(asked, Err(Refusal::NoKey));
    }
    let done = h.tehas(&[], &["read-key", "remove", "--all"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
}

/// The harm: the list is lost, a key goes by its id while no list can be
/// written, and the words said that none is left, though the newest list put
/// back opens the other key.
#[test]
fn with_the_list_lost_a_removal_by_id_says_that_another_key_is_left() {
    let h = Host::new("read-key-left");
    let (one, two) = (h.make(), h.make());
    let list = h.home.join("read/keys.json");
    let newest = fs::read_to_string(&list).unwrap();
    fs::remove_file(&list).unwrap();
    // The log takes a line more, and the folder of the list no new file.
    let read = h.home.join("read");
    let mode = |m| fs::set_permissions(&read, fs::Permissions::from_mode(m)).unwrap();
    let remove = |id: &str| {
        mode(0o500);
        let out = h.tehas(&[], &["read-key", "remove", id]);
        mode(0o700);
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("every key is shut now"), "{said}");
        said
    };
    let is_none_left = |said: &str| said.contains("none is left to take out");
    for (id, own) in [(&*one.id, "is taken out"), ("00000000", "has no key")] {
        let said = remove(id);
        assert!(!is_none_left(&said), "{said}");
        for part in [own, id, "1 key more", "read-key remove --all"] {
            assert!(said.contains(part), "{part}: {said}");
        }
    }
    fs::write(&list, newest).unwrap();
    fs::set_permissions(&list, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(h.tehas(&[], &["read-key", "list"]).status.success());
    assert_eq!([&one, &two].map(|k| h.opens(k)), [false, true]);
    let quiet = h.tehas(&[], &["read-key", "list"]);
    assert_eq!(
        text(&quiet.stderr),
        "",
        "a key taken out by its id leaves no sign"
    );

    fs::remove_file(&list).unwrap();
    let said = remove(&two.id);
    assert!(is_none_left(&said), "{said}");
}

/// The harm: a `remove --all` on a full disk takes the list away and writes no
/// line. The words of the next removal said to put the newest list back, and
/// that opens the stolen key again with no sign of it.
#[test]
fn after_a_remove_all_with_no_room_no_words_ask_for_the_old_list() {
    let h = Host::new("read-key-cut");
    let (stolen, other) = (h.make(), h.make());
    let list = h.home.join("read/keys.json");
    let old = fs::read_to_string(&list).unwrap();
    let put_back = || {
        fs::write(&list, &old).unwrap();
        fs::set_permissions(&list, fs::Permissions::from_mode(0o600)).unwrap();
        let looked = h.tehas(&[], &["read-key", "list"]);
        assert!(looked.status.success(), "{}", text(&looked.stderr));
        [&stolen, &other].map(|k| h.opens(k))
    };
    let (rc, said) = h.tight(0, &["read-key", "remove", "--all"]);
    assert_eq!(rc, Some(1), "{said}");
    assert!(!list.exists(), "{said}");
    let (rc, by_id) = h.tight(0, &["read-key", "remove", &other.id]);
    assert_eq!(rc, Some(1), "{by_id}");
    let listed = text(&h.tehas(&[], &["read-key", "list"]).stderr);
    assert_eq!(put_back(), [true, true], "why nobody may be sent there");
    for said in [said, by_id, listed] {
        assert!(said.contains("remove --all") || said.contains("run the command again"));
        for way in ["newest", "keys.json back", "mode 0600"] {
            assert!(!said.contains(way), "{way}: {said}");
        }
    }

    // The way that is named holds, whatever comes back after it.
    let done = h.tehas(&[], &["read-key", "remove", "--all"]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(put_back(), [false, false]);
}

const REMOVE_ALL: [&str; 3] = ["read-key", "remove", "--all"];

/// Puts `bytes` at `path` as the commands write a file.
fn put(path: &Path, bytes: &str) {
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

/// The harm: a key was taken out while the log was lost, `list` said to put the
/// whole log back, and that took the only line of the removal away: an old list
/// then opened the key.
#[test]
fn with_a_lost_or_torn_log_the_words_ask_for_no_copy_of_it() {
    for torn in [false, true] {
        let h = Host::new("read-key-nolog");
        let (one, two) = (h.make(), h.make());
        let (list, log) = (
            h.home.join("read/keys.json"),
            h.home.join("read-log/keys.log"),
        );
        let old = fs::read_to_string(&list).unwrap();
        if torn {
            let whole = fs::read_to_string(&log).unwrap();
            put(&log, &whole[..whole.len() - 9]);
        } else {
            fs::remove_file(&log).unwrap();
        }
        let gone = h.tehas(&[], &["read-key", "remove", &one.id]);
        assert!(gone.status.success(), "{}", text(&gone.stderr));
        let said = text(&h.tehas(&[], &["read-key", "list"]).stderr);
        assert!(said.contains("Put no copy of it back"), "{said}");
        assert!(said.contains("Take every key out"), "{said}");
        assert!(!said.contains("whole file"), "{said}");
        // What the words ask for holds.
        assert!(h.tehas(&[], &REMOVE_ALL).status.success());
        put(&list, &old);
        h.tehas(&[], &["read-key", "list"]);
        assert_eq!([&one, &two].map(|k| h.opens(k)), [false, false]);
    }
}

/// The harm: a stolen key opened until there was room again, as `remove --all`
/// kept a list whose log was lost, for the ids that it alone knew. An old list
/// opens nothing beside a log that does not know its keys.
#[test]
fn with_no_room_remove_all_shuts_every_key_whatever_became_of_the_log() {
    for how in ["missing", "empty", "cut", "open to others"] {
        let h = Host::new("read-key-thrice");
        let made = [h.make(), h.make()];
        let (list, log) = (
            h.home.join("read/keys.json"),
            h.home.join("read-log/keys.log"),
        );
        let old = fs::read_to_string(&list).unwrap();
        let whole = fs::read_to_string(&log).unwrap();
        match how {
            "missing" => fs::remove_file(&log).unwrap(),
            "empty" => put(&log, ""),
            "cut" => put(&log, &whole[..=whole.find('\n').unwrap()]),
            _ => fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap(),
        }
        let shut = [false, false];
        for time in 0..3 {
            let (rc, said) = h.tight(0, &REMOVE_ALL);
            // Again it is done when neither file knows a key any more.
            let is_done = time > 0 && how != "cut";
            assert_eq!(rc, Some(i32::from(!is_done)), "{how}: {said}");
            let is_said = said.contains("every key is shut now");
            assert_eq!(is_said, !is_done, "{how}: {said}");
            assert!(!list.exists(), "{how}");
            assert_eq!([&made[0], &made[1]].map(|k| h.opens(k)), shut, "{how}");
        }
        let done = h.tehas(&[], &REMOVE_ALL);
        assert!(done.status.success(), "{how}: {}", text(&done.stderr));
        put(&list, &old);
        h.tehas(&[], &["read-key", "list"]);
        assert_eq!([&made[0], &made[1]].map(|k| h.opens(k)), shut, "{how}");
    }
}

/// The harm: with the list lost and a line of the log torn, a removal by id said
/// that none is left to take out, and the key of the torn line was left.
#[test]
fn with_a_torn_log_no_removal_by_id_says_that_none_is_left() {
    let h = Host::new("read-key-torn");
    let one = h.make();
    h.make();
    let log = h.home.join("read-log/keys.log");
    let whole = fs::read_to_string(&log).unwrap();
    put(&log, &whole[..whole.len() - 9]);
    fs::remove_file(h.home.join("read/keys.json")).unwrap();
    let read = h.home.join("read");
    let mode = |m| fs::set_permissions(&read, fs::Permissions::from_mode(m)).unwrap();
    mode(0o500);
    let out = h.tehas(&[], &["read-key", "remove", &one.id]);
    mode(0o700);
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(!said.contains("none is left"), "{said}");
    for part in ["every key is shut now", "has lost lines", "remove --all"] {
        assert!(said.contains(part), "{part}: {said}");
    }
}

/// The harm: a removal whose line could not be written did not say that an old
/// list opens the key until the command has run again.
#[test]
fn a_removal_without_its_line_says_that_an_old_list_can_open_the_key() {
    for all in [false, true] {
        let h = Host::new("read-key-noline");
        let made = h.make();
        let log = h.home.join("read-log/keys.log");
        fs::set_permissions(&log, fs::Permissions::from_mode(0o400)).unwrap();
        let which = if all { "--all" } else { &*made.id };
        let out = h.tehas(&[], &["read-key", "remove", which]);
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(
            said.contains("an old list that is put back can open"),
            "{said}"
        );
        assert!(said.contains("run the command again"), "{said}");
    }
}

/// The same with no room for the line either: to run the command again takes
/// out the one key, and the words said that it does so for all.
#[test]
fn with_no_room_for_its_line_a_removal_by_id_speaks_of_its_own_key() {
    let h = Host::new("read-key-own");
    let (one, two) = (h.make(), h.make());
    let list = h.home.join("read/keys.json");
    let newest = fs::read_to_string(&list).unwrap();
    fs::remove_file(&list).unwrap();
    let (rc, said) = h.tight(0, &["read-key", "remove", &one.id]);
    assert_eq!(rc, Some(1), "{said}");
    let again = "run the command again";
    let danger = "an old list that is put back can open it";
    for part in [
        &*one.id,
        danger,
        again,
        "1 key more",
        "read-key remove --all",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    // What the words ask for does what they say, and no more.
    let done = h.tehas(&[], &["read-key", "remove", &one.id]);
    assert!(done.status.success(), "{}", text(&done.stderr));
    fs::write(&list, newest).unwrap();
    assert!(h.tehas(&[], &["read-key", "list"]).status.success());
    assert_eq!([&one, &two].map(|k| h.opens(k)), [false, true]);
}

/// Words that cannot be written stop no removal.
#[test]
fn remove_all_goes_through_when_nobody_can_be_told() {
    let h = Host::new("read-key-mute");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let header = format!("Bearer {}", json(&made, "read-key-make").key);
    let log = h.home.join("read-log/keys.log");
    fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
    let full = fs::OpenOptions::new().write(true).open("/dev/full");
    let mut c = h.command(&[], &["read-key", "remove", "--all"]);
    let out = c.stderr(full.unwrap()).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let asked = check(&h.folder(), Some(&header), now()).map(|_| ());
    assert_eq!(asked, Err(Refusal::NoKey));
}

/// Nor do they turn a done command into a panic: the answer is whole on standard
/// output and the status is that of what was done.
#[test]
fn words_that_cannot_be_written_change_no_answer_and_no_status() {
    let h = Host::new("read-key-panic");
    let run = |words: &[&str]| {
        let full = fs::OpenOptions::new().write(true).open("/dev/full");
        let mut c = h.command(&[], words);
        let out = c.stderr(full.unwrap()).output().unwrap();
        (out.status.code(), text(&out.stdout))
    };
    let fits = |(rc, line): (Option<i32>, String), schema: &str| -> Answer {
        assert_eq!(rc, Some(0), "{schema}");
        assert_eq!(schema_errors(schema, &line), "", "{schema}");
        serde_json::from_str(&line).unwrap()
    };
    let make = || fits(run(&[&MAKE[..], &["--json"]].concat()), "read-key-make").id;
    let (one, two) = (make(), make());
    let gone = fits(
        run(&["read-key", "remove", &one, "--json"]),
        "read-key-remove",
    );
    assert_eq!(gone.removed[0].id, one);
    let gone = fits(
        run(&["read-key", "remove", "--all", "--json"]),
        "read-key-remove",
    );
    assert_eq!(gone.removed[0].id, two);
    // `list` has something to say: that the list is gone.
    make();
    fs::remove_file(h.home.join("read/keys.json")).unwrap();
    fits(run(&["read-key", "list", "--json"]), "read-key-list");
    // A command that fails keeps its status.
    assert_eq!(run(&["read-key", "remove"]).0, Some(64));
    fs::write(h.home.join("read/keys.json"), "{").unwrap();
    assert_eq!(run(&["read-key", "list"]).0, Some(1));
}

/// A list that is gone, and one that lacks a key which was never taken out: a
/// person reads it on standard error, a program in a field, and the command is
/// done all the same.
#[test]
fn list_says_that_the_list_is_gone_or_lacks_a_key() {
    let h = Host::new("read-key-gone");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let lost = json(&made, "read-key-make").id;
    fs::remove_file(h.home.join("read/keys.json")).unwrap();
    let schema = common::root().join("api/read-key-list.schema.json");
    let schema: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(schema).unwrap()).unwrap();
    let words = &schema["properties"]["unlisted"]["properties"]["word"]["enum"];
    let step = |n: usize| ["remove --all", "remove <id>"][n];
    for (n, told) in ["there is no ", &lost].into_iter().enumerate() {
        let plain = h.tehas(&[], &["read-key", "list"]);
        assert_eq!(plain.status.code(), Some(0));
        let said = text(&plain.stderr);
        assert!(said.contains("no line calls taken out"), "{said}");
        assert!(said.contains(told) && said.contains(step(n)), "{said}");

        let out = h.tehas(&[], &["read-key", "list", "--json"]);
        json(&out, "read-key-list");
        assert_eq!(text(&out.stderr), said);
        let listed: serde_json::Value = serde_json::from_str(&text(&out.stdout)).unwrap();
        assert_eq!(listed["unlisted"]["word"], words[n]);
        assert!(listed["unlisted"]["step"]
            .as_str()
            .unwrap()
            .ends_with(step(n)));
        assert!(h.tehas(&[], &MAKE).status.success());
    }
    let gone = h.tehas(&[], &["read-key", "remove", &lost]);
    assert!(text(&gone.stdout).contains("is taken out"));
    let quiet = h.tehas(&[], &["read-key", "list", "--json"]);
    assert_eq!(text(&quiet.stderr), "");
    assert!(!text(&quiet.stdout).contains("unlisted"));
}

/// A key that `list` cannot shut is not called shut, and the command fails.
#[test]
fn list_fails_while_a_removed_key_still_opens() {
    let h = Host::new("read-key-stuck");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let id = json(&made, "read-key-make").id;
    let mode = |m| {
        let read = h.home.join("read");
        fs::set_permissions(read, fs::Permissions::from_mode(m)).unwrap();
    };
    mode(0o500);
    let gone = h.tehas(&[], &["read-key", "remove", &id]);
    let listed = h.tehas(&[], &["read-key", "list", "--json"]);
    mode(0o700);
    assert_eq!(gone.status.code(), Some(1));
    assert_eq!(listed.status.code(), Some(1));
    assert!(text(&listed.stdout).contains("\"state\":\"good\""));
    assert!(text(&listed.stderr).contains("still opens"));
}

/// The run of the host that nobody types says that the keys are closed, with
/// the command to use, and closes them for the server too.
#[test]
fn the_health_run_closes_the_keys_when_their_log_is_lost() {
    let w = World::new("read-key-closed");
    w.stub("timedatectl", "echo yes");
    let f = ReadFolder::of(&w.at());
    let dates = (now(), now() + 86_400);
    let header = plant(&f, dates);
    assert!(check(&f, Some(&header), now()).is_ok());
    fs::remove_file(f.log_dir().join("keys.log")).unwrap();
    let ran = w.health();
    assert!(
        ran.out.contains("tehas read-key remove --all"),
        "{}",
        ran.out
    );
    assert_eq!(check(&f, Some(&header), now()), Err(Refusal::NoSource));
}

/// Each word of a state and of `closed` that the schema has is one that `list`
/// prints, and it tells a reader what a word that it does not know means.
#[test]
fn a_closed_list_fits_its_schema() {
    let h = Host::new("read-key-schema");
    assert!(h.tehas(&[], &MAKE).status.success());
    fs::remove_file(h.home.join("read-log/keys.log")).unwrap();
    let out = h.tehas(&[], &["read-key", "list", "--json"]);
    let listed = json(&out, "read-key-list");
    assert_eq!(listed.keys[0].state.as_deref(), Some("closed"));
    let said = text(&out.stderr);
    assert!(said.contains("tehas read-key remove --all"), "{said}");
    let schema = common::root().join("api/read-key-list.schema.json");
    let schema: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(schema).unwrap()).unwrap();
    let state = &schema["properties"]["keys"]["items"]["properties"]["state"];
    assert_eq!(
        state["enum"],
        serde_json::json!(["good", "ended", "unknown", "removed", "closed"])
    );
    let told = state["description"].as_str().unwrap();
    assert!(told.contains("does not know takes the key as not good"));
}

/// An id that is not there is no error, and the answer says where it looked
/// and whether the log of this home has the id.
#[test]
fn remove_says_which_home_it_looked_in() {
    let h = Host::new("read-key-home");
    let made = h.tehas(&[], &[&MAKE[..], &["--json"]].concat());
    let id = json(&made, "read-key-make").id;
    let other = h.t.path().join("tehas-other");
    fs::create_dir(&other).unwrap();
    let env = [("TEHAS_HOME", other.to_str().unwrap())];
    let remove = |env: &[(&str, &str)]| {
        let out = h.tehas(env, &["read-key", "remove", &id]);
        assert_eq!(out.status.code(), Some(0));
        text(&out.stdout)
    };
    let said = remove(&env);
    assert!(said.contains(other.to_str().unwrap()), "{said}");
    assert!(said.contains("the log has no key of that id"), "{said}");
    assert!(remove(&[]).contains("is taken out"));
    let said = remove(&[]);
    assert!(said.contains(h.home.to_str().unwrap()), "{said}");
    assert!(said.contains("taken out before"), "{said}");
}

/// The line of a key that was made.
#[derive(serde::Serialize)]
struct Made {
    id: String,
}

impl LogLine for Made {
    const FILE: LogFile = LogFile::Keys;
}

/// A key made two days ago that has ended since, in the store of `w`, with the
/// time that the running server writes; its header.
fn ended(w: &World) -> String {
    let day = 86_400;
    plant(&ReadFolder::of(&w.at()), (now() - 2 * day, now() - day))
}

/// A key with these dates in the store `f`; its header.
fn plant(f: &ReadFolder, dates: (i64, i64)) -> String {
    let (item, key) = read_keys::make([1; 4], [1; 32], "north", &[Right::Logs], dates).unwrap();
    let locked = f.lock(Duration::ZERO).unwrap();
    // As `make` does it: the line first, then the key.
    let line = Made {
        id: item.label().id.clone().unwrap(),
    };
    locked.append_log(&[line]).unwrap();
    let mut store = Store {
        items: vec![item],
        ..Store::default()
    };
    read_keys::save(&locked, &mut store).unwrap();
    let alive = alive_text(now());
    locked.write(ReadFile::Alive, alive.as_bytes()).unwrap();
    format!("Bearer {key}")
}

/// On a host where nobody types a command the health run is what puts an ended
/// key down as ended, so that it stays so when the clock is set back.
#[test]
fn the_health_run_writes_an_ended_key_down() {
    let w = World::new("read-key-health");
    w.stub("timedatectl", "echo yes");
    let header = ended(&w);
    let f = ReadFolder::of(&w.at());
    let before = now() - 86_400 - 3600;
    assert!(check(&f, Some(&header), before).is_ok());
    let ran = w.health();
    let kind = check(&f, Some(&header), before).unwrap_err();
    assert_eq!(kind.kind(), "key-ended", "{}", ran.out);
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
