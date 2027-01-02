//! tehas state pack and unpack: a stopped factory's state as one tar, to move
//! it to another machine (console/src/usage/state.txt says how and why), and
//! the store's check, for a program that moves one to compare both sides.
//!
//!   console state pack [--rehearse] -    the tar on standard output
//!   console state unpack [--rehearse] -  the tar on standard input
//!   console state check [--json]         the store's integrity and rows
//!   console state copy --to <file> [--json]
//!                                        a copy of the store at that moment
//!   console state load --from <file> [--json]
//!                                        a copy loaded into a new store
//!
//! The home is $TEHAS_HOME, which `console run` has loaded.
//!
//! The tar holds tehas-state.json first, {"api":1,"tag":...,"schema":...},
//! then state/, repos/, live/ and mcp/ of the home where they exist. The
//! store is not copied as a file: state/tehas.db is a copy the store made of
//! itself (store copy), so what is still in its WAL is in it, and neither
//! tehas.db-wal nor tehas.db-shm is packed. state/github, state/adapter-cycle,
//! state/adapter-session and state/adapter-lend, the live tokens, are
//! not packed either: the target mints its own, and unpack keeps the target's.
//! Nor is state/adapter-logins, the tokens callers give their sessions.
//! Nor are read/ and read-log/, the private key, the keys and the kept log of
//! the read interface: another machine makes its own.
//! Nor are state/outsource and state/memory/cycles, which only outsource
//! wrote before 2.0 dropped it and the update removes.
//!
//! Pack refuses (1) while a cycle or a planning turn runs, or a tehas-* unit
//! is active; --rehearse skips those refusals to size or try a pack on a
//! running factory, changes nothing in the home, and marks the manifest
//! "rehearsal":true, which unpack takes only with --rehearse. Unpack refuses
//! (1) while a tehas-* unit is active, another release, another schema, a
//! manifest that is not the first entry, a tar that tar itself will not
//! extract safely, anything staged but the manifest and the four directories,
//! a link that is absolute, leaves its directory or has a `..` after a name, a
//! device, pipe or socket, a setuid, setgid or world-writable entry, and a
//! store that does not check. It reads the tar to a directory beside the
//! home, extracts and checks it there, and only then swaps the four
//! directories, so a refused or broken tar leaves the home as it was. It
//! starts no unit. A SIGTERM, SIGHUP or SIGINT removes the directories made
//! here, except once the swap has begun.
//!
//! unpack --rehearse takes a rehearsal tar, and it replaces the state as unpack
//! does: the old state is gone afterwards. It is for a machine that will be
//! rebuilt.
//!
//! check prints the answer of `store check` as the store printed it, or, for
//! a person, its schema, integrity and rows. It reads only and refuses
//! nothing, so it runs on a running factory too. A store that does not check
//! is 1, one that cannot be used 78, and neither prints on standard output.
//!
//! copy asks `store copy` for a copy of the store at a name that is not taken,
//! made while cycles run and write, and says the copy's schema, as `store
//! check` reads it, its rows but meta's, and the time it took. A relative name
//! is the working directory's. The store refuses a name that is taken, a
//! directory that is not there and one under live/: 1, its reason in one line.
//!
//! load refuses (1) unless the factory is drained, as `tehas drain` leaves it,
//! and no cycle or planning turn runs, then asks `store load` for the rest: it
//! refuses a copy that is not there, does not check or is of a newer schema, a
//! store that holds history and a cycle lock held, each in one line, and
//! brings a copy of an older schema forward. It never replaces the store's
//! file: the rows are loaded in one transaction, and a refusal leaves the
//! store as it was.
//!
//! None calls GitHub, Docker or the network.
//!
//! Exit: 0 done; 1 refused or failed, said on standard error; 64 usage; 78
//! the release or the state store of the home cannot be read.

use crate::store;
use serde_json::{json, Value};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::verb::{Plans, Verb};

const USAGE: &str = "usage: tehas state pack [--rehearse] - | unpack [--rehearse] - | check [--json] | copy --to <file> [--json] | load --from <file> [--json]";
const MANIFEST: &str = "tehas-state.json";
const DIRS: [&str; 4] = ["state", "repos", "live", "mcp"];
const ACTIVE: &str = "--state=active,activating,deactivating,reloading";

type Fail = (u8, String);

/// What a signal does. The handler holds this lock from reading it to the
/// exit, so an arm, a disarm or a drop waits for a signal already under way.
enum Clean {
    /// Ends the process, as the default action would.
    Exit,
    /// Removes the directory, then ends the process.
    Remove(PathBuf),
    /// Nothing: the swap has the old state in the directory.
    Hold,
}

static CLEAN: Mutex<Clean> = Mutex::new(Clean::Exit);

fn clean() -> MutexGuard<'static, Clean> {
    CLEAN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn main(given: &[String]) -> u8 {
    let given: Vec<&str> = given.iter().map(String::as_str).collect();
    let Some(home) = std::env::var_os("TEHAS_HOME").map(PathBuf::from) else {
        eprintln!("tehas state: TEHAS_HOME is not set");
        return 78;
    };
    let done = match given.as_slice() {
        ["pack", "-"] => pack(&home, false),
        ["pack", "--rehearse", "-"] => pack(&home, true),
        ["unpack", "-"] => unpack(&home, false),
        ["unpack", "--rehearse", "-"] => unpack(&home, true),
        ["check"] => check(&home, false),
        ["check", "--json"] => check(&home, true),
        ["copy", "--to", to] => copy(&home, to, false),
        ["copy", "--to", to, "--json"] | ["copy", "--json", "--to", to] => copy(&home, to, true),
        ["load", "--from", from] => load(&home, from, false),
        ["load", "--from", from, "--json"] | ["load", "--json", "--from", from] => {
            load(&home, from, true)
        }
        _ => {
            eprintln!("{USAGE}");
            return 64;
        }
    };
    match done {
        Ok(()) => 0,
        Err((rc, why)) => {
            // A reader that went away is 141 and says nothing.
            if !why.is_empty() {
                eprintln!("tehas state: {why}");
            }
            rc
        }
    }
}

fn io_fail(what: &str) -> impl Fn(io::Error) -> Fail + '_ {
    move |e| (1, format!("{what}: {e}"))
}

/// The release in use, read as `tehas api` reads it: the first line of
/// docs/version.txt, its tag when it is "v1.2.3+abc1234", the whole when it is
/// a bare tag or a bare commit.
fn tag(home: &Path) -> Result<String, Fail> {
    let text = fs::read_to_string(home.join("docs/version.txt")).unwrap_or_default();
    let first = text.lines().next().unwrap_or("").trim();
    let tag = first.split('+').next().unwrap_or("");
    if tag.is_empty()
        || tag.len() > 100
        || !tag
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return Err((
            78,
            format!("{}/docs/version.txt names no release", home.display()),
        ));
    }
    Ok(tag.to_string())
}

/// What `store check` says of a store: its schema. A refusal is 1; a store
/// that cannot be run or used, a failed integrity check among them (`store`
/// says 78 `corrupt`), is 78 when it is the host's own (`own`) and 1 when it
/// came in a tar.
fn checked(home: &Path, own: bool) -> Result<i64, Fail> {
    let unusable = if own { 78 } else { 1 };
    let v = match store::call(home, &Verb::Check) {
        Ok(v) => v,
        Err(r) if r.rc == 1 => {
            return Err((1, format!("the state store does not check: {}", r.line)))
        }
        Err(r) => {
            return Err((
                unusable,
                format!("the state store cannot be used: {}", r.line),
            ))
        }
    };
    if v["integrity"] != json!("ok") {
        return Err((
            1,
            format!("the state store does not check: {}", v["integrity"]),
        ));
    }
    v["schema"]
        .as_i64()
        .ok_or_else(|| (unusable, "the state store gave no schema".to_string()))
}

/// `tehas state check`: the store's answer, whole or for a person.
fn check(home: &Path, json: bool) -> Result<(), Fail> {
    let said = store::line(home, &Verb::Check).map_err(|r| {
        if r.rc == 1 {
            (1, format!("the state store does not check: {}", r.line))
        } else {
            (78, format!("the state store cannot be used: {}", r.line))
        }
    })?;
    if json {
        tehas_core::outln!("{said}");
        return Ok(());
    }
    let v: Value = serde_json::from_str(&said).unwrap_or(Value::Null);
    for line in person(&v) {
        tehas_core::outln!("{line}");
    }
    Ok(())
}

/// `tehas state copy`: the store's copy of itself at `to`, and what it says of
/// the copy.
fn copy(home: &Path, to: &str, json: bool) -> Result<(), Fail> {
    if to.is_empty() {
        return Err((64, USAGE.to_string()));
    }
    let target = std::path::absolute(to).map_err(io_fail("could not name the target"))?;
    let target = target.to_string_lossy();
    let to = Verb::Copy {
        to: target.to_string(),
    };
    let v = store::call(home, &to).map_err(|r| {
        let why = r
            .line
            .strip_prefix("store: ")
            .and_then(|l| l.strip_prefix(&format!("{}: ", r.word)))
            .filter(|_| {
                r.rc == 1 && ["exists", "no-directory", "served"].contains(&r.word.as_str())
            });
        match why {
            Some(why) => (1, why.to_string()),
            None if r.rc == 1 => (1, format!("the state store made no copy: {}", r.line)),
            None => (78, format!("the state store cannot be used: {}", r.line)),
        }
    })?;
    let answer = json!({"api": 1, "target": target, "schema": v["schema"], "rows": v["rows"], "ms": v["ms"]});
    if json {
        tehas_core::outln!("{answer}");
    } else {
        tehas_core::outln!(
            "copied the state store to {target}: schema {}, {} rows, {} ms",
            v["schema"],
            v["rows"],
            v["ms"]
        );
    }
    Ok(())
}

/// `tehas state load`: the store filled from the copy at `from`, when the
/// factory is drained and its store holds no history.
fn load(home: &Path, from: &str, json: bool) -> Result<(), Fail> {
    if from.is_empty() {
        return Err((64, USAGE.to_string()));
    }
    let source = std::path::absolute(from).map_err(io_fail("could not name the copy"))?;
    let source = source.to_string_lossy();
    if !crate::holds::drained(&Home::new(home).state(State::Limit)) {
        return Err((
            1,
            "the factory is not drained: run tehas drain, then load".to_string(),
        ));
    }
    no_work_running(home)?;
    let from = Verb::Load {
        from: source.to_string(),
    };
    let v = store::call(home, &from).map_err(|r| {
        let why = r
            .line
            .strip_prefix("store: ")
            .and_then(|l| l.strip_prefix(&format!("{}: ", r.word)))
            .filter(|_| {
                r.rc == 1
                    && ["no-copy", "bad-copy", "newer-copy", "history", "running"]
                        .contains(&r.word.as_str())
            });
        match why {
            Some(why) => (1, why.to_string()),
            None if r.rc == 1 => (1, format!("the state store loaded nothing: {}", r.line)),
            None => (78, format!("the state store cannot be used: {}", r.line)),
        }
    })?;
    let answer = json!({"api": 1, "source": source, "schema": v["schema"], "rows": v["rows"], "ms": v["ms"]});
    if json {
        tehas_core::outln!("{answer}");
    } else {
        tehas_core::outln!(
            "loaded the state store from {source}: schema {}, {} rows, {} ms",
            v["schema"],
            v["rows"],
            v["ms"]
        );
    }
    Ok(())
}

/// The lines of a check for a person: the schema, the integrity and a line
/// per table.
fn person(v: &Value) -> Vec<String> {
    let mut out = vec![
        format!("schema      {}", v["schema"]),
        format!(
            "integrity   {}",
            v["integrity"].as_str().unwrap_or("unknown")
        ),
    ];
    if let Some(rows) = v["rows"].as_object() {
        out.extend(rows.iter().map(|(t, n)| format!("rows        {t} {n}")));
    }
    out
}

/// The seconds one `systemctl --user` of pack is given. A bus that does not
/// answer is refused, so a hung bus fails the no-active-unit check closed
/// rather than packing over a running factory.
const SYSTEMCTL_SECS: u64 = 20;
/// The seconds a `tar` of pack or unpack is given. Generous: an archive of the
/// whole state is large, but a tar that never ends is still stopped.
const TAR_SECS: u64 = 600;

/// The tehas-* units `systemctl --user` reports as running or on their way.
fn active_units() -> Result<Vec<String>, Fail> {
    active_units_of("systemctl", SYSTEMCTL_SECS)
}

/// active_units with the program and its bound named, so a case can give it a
/// stub that hangs. A call that outlived its bound gives no status and is a
/// refusal, so a hung bus fails the no-active-unit check closed.
fn active_units_of(program: &str, secs: u64) -> Result<Vec<String>, Fail> {
    let ran = tehas_core::call::run(
        program,
        &[
            "--user".to_string(),
            "list-units".to_string(),
            "--plain".to_string(),
            "--no-legend".to_string(),
            ACTIVE.to_string(),
            "tehas-*".to_string(),
        ],
        Duration::from_secs(secs),
    );
    if !ran.ok() {
        return Err((
            1,
            "could not ask systemctl which units are active".to_string(),
        ));
    }
    Ok(ran
        .out
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|u| u.starts_with("tehas-"))
        .map(String::from)
        .collect())
}

fn no_active_unit() -> Result<(), Fail> {
    let units = active_units()?;
    if units.is_empty() {
        return Ok(());
    }
    Err((1, format!("a unit is active: {}", units.join(" "))))
}

/// An answer of the host's own store: 1 when it refused, 78 when it cannot be
/// used.
fn answer(home: &Path, verb: &Verb) -> Result<Value, Fail> {
    store::call(home, verb).map_err(|r| {
        (
            if r.rc == 1 { 1 } else { 78 },
            format!("the state store did not answer {}: {}", verb.name(), r.line),
        )
    })
}

fn numbers(v: &Value, path: &str) -> Vec<i64> {
    v.pointer(path)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_i64().or_else(|| x["issue"].as_i64()))
                .collect()
        })
        .unwrap_or_default()
}

/// A cycle or a planning turn that runs, as the store has it.
fn no_work_running(home: &Path) -> Result<(), Fail> {
    let shown = answer(home, &Verb::CyclesRunning)?;
    // An open record whose lock is free is a cycle killed before it reported.
    let (killed, live): (Vec<&Value>, Vec<&Value>) = shown["cycles"]
        .as_array()
        .into_iter()
        .flatten()
        .partition(|c| c["lock"]["state"] == "free");
    let mut cycles: Vec<i64> = live.iter().filter_map(|c| c["issue"].as_i64()).collect();
    cycles.extend(numbers(&answer(home, &Verb::LocksHeld)?, "/held"));
    cycles.sort_unstable();
    cycles.dedup();
    if let Some(n) = cycles.first() {
        return Err((1, format!("a cycle is running for #{n}")));
    }
    if let Some(n) = killed.iter().find_map(|c| c["issue"].as_i64()) {
        return Err((
            1,
            format!("the cycle for #{n} was killed before it reported and its record is open: tehas stop {n} ends it"),
        ));
    }
    if shown["probe_rc"].as_i64() != Some(0) {
        return Err((
            1,
            format!(
                "could not tell whether a cycle runs: {}",
                shown["why"].as_str().unwrap_or("the store could not probe")
            ),
        ));
    }
    let plans = answer(home, &Verb::PlanShow(Plans::Open))?;
    let running = plans["sessions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["running"] == json!(true));
    if let Some(s) = running {
        return Err((1, format!("a planning turn is running for #{}", s["issue"])));
    }
    Ok(())
}

/// A directory made 0700, removed when dropped and when a signal
/// comes (but not while the swap runs, which has the old state in it).
struct Scratch {
    dir: PathBuf,
    keep: bool,
}

impl Scratch {
    fn new(parent: &Path, name: &str) -> Result<Scratch, Fail> {
        let dir = parent.join(format!(".{name}-{}", std::process::id()));
        // The handler is in place before the directory exists, and the
        // directory is made under its lock, so no signal finds it unarmed.
        if let Ok(mut signals) = Signals::new([SIGTERM, SIGHUP, SIGINT]) {
            std::thread::spawn(move || {
                for sig in signals.forever() {
                    let held = clean();
                    match &*held {
                        // A signal during the swap is dropped by design.
                        Clean::Hold => continue,
                        Clean::Remove(d) => remove_all(d),
                        Clean::Exit => {}
                    }
                    std::process::exit(128 + sig);
                }
            });
        }
        let mut armed = clean();
        remove_all(&dir);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(io_fail(&format!("could not make {}", dir.display())))?;
        *armed = Clean::Remove(dir.clone());
        drop(armed);
        Ok(Scratch { dir, keep: false })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let mut held = clean();
        *held = Clean::Exit;
        if !self.keep {
            remove_all(&self.dir);
        }
    }
}

/// Makes the directories below `dir` writable, which tar -p may have taken
/// away, so the removal can go through.
fn make_writable(dir: &Path) {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            make_writable(&e.path());
        }
    }
}

/// Removes `dir`, and says so if it could not.
fn remove_all(dir: &Path) {
    if !dir.exists() {
        return;
    }
    make_writable(dir);
    if let Err(e) = fs::remove_dir_all(dir) {
        eprintln!("tehas state: could not remove {}: {e}", dir.display());
    }
}

fn pack(home: &Path, rehearse: bool) -> Result<(), Fail> {
    if !rehearse {
        no_active_unit()?;
        no_work_running(home)?;
    }
    let tag = tag(home)?;
    let schema = checked(home, true)?;
    let scratch = Scratch::new(&std::env::temp_dir(), "tehas-state")?;
    let mut manifest = json!({"api": 1, "tag": tag, "schema": schema});
    if rehearse {
        manifest["rehearsal"] = json!(true);
    }
    fs::write(scratch.dir.join(MANIFEST), format!("{manifest}\n"))
        .map_err(io_fail("could not write the manifest"))?;
    let copy = scratch.dir.join("tehas.db.copy");
    let whole = scratch.dir.join("state.tar");
    let to = Verb::Copy {
        to: copy.to_string_lossy().into_owned(),
    };
    answer(home, &to)?;
    let mut tar = Command::new("tar");
    tar.env("LC_ALL", "C")
        .args(["-c", "--anchored", "--numeric-owner", "-f"])
        .arg(&whole)
        .args([
            "--exclude=state/tehas.db",
            "--exclude=state/tehas.db-wal",
            "--exclude=state/tehas.db-shm",
            "--exclude=state/github",
            "--exclude=state/adapter-cycle",
            "--exclude=state/adapter-session",
            "--exclude=state/adapter-lend",
            "--exclude=state/adapter-logins",
            "--exclude=state/outsource",
            "--exclude=state/memory/cycles",
        ])
        .args(["--transform", "s|^tehas\\.db\\.copy$|state/tehas.db|"]);
    if rehearse {
        // A running factory changes files under tar: that is not a failure.
        tar.args(["--warning=no-file-changed", "--ignore-failed-read"]);
    }
    tar.arg("-C")
        .arg(&scratch.dir)
        .arg(MANIFEST)
        .arg("-C")
        .arg(home);
    for dir in DIRS.iter().filter(|d| home.join(d).is_dir()) {
        tar.arg(dir);
    }
    tar.arg("-C").arg(&scratch.dir).arg("tehas.db.copy");
    // The tar is finished before a byte of it is sent, so a tar that failed
    // never reaches the other end looking whole. It runs in a group of its own
    // under a bound that stops it (TERM, then KILL) when it never ends.
    let mut child = tar
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(io_fail("could not run tar"))?;
    let status = tehas_core::call::wait(
        &mut child,
        Duration::from_secs(TAR_SECS),
        tehas_core::call::GRACE,
        true,
    );
    // A call that ran out of time was stopped by the bound: no status, and pack
    // refuses as it would a tar that failed.
    let ended = status.is_some_and(|s| ExitStatus::from_raw(s).success() || (rehearse && s == 1));
    if !ended {
        return Err((
            1,
            "tar failed or gave no answer within its bound".to_string(),
        ));
    }
    let mut made = fs::File::open(&whole).map_err(io_fail("could not read the tar"))?;
    io::copy(&mut made, &mut io::stdout().lock()).map_err(|e| match e.kind() {
        io::ErrorKind::BrokenPipe => (tehas_core::exit::CLOSED, String::new()),
        _ => (1, format!("could not write the tar: {e}")),
    })?;
    Ok(())
}

/// tar's arguments of one call, with the LC_ALL that keeps its words steady.
fn tar_words(args: &[&str], archive: &Path) -> Vec<String> {
    args.iter()
        .map(|a| a.to_string())
        .chain(["-f".to_string(), archive.to_string_lossy().into_owned()])
        .collect()
}

/// What a failed tar is refused with: its words of the failure, which it puts
/// on standard error. Standard output is added after it, as the unbounded call
/// of `unpack` still does for `tar refused the archive`: `call` keeps the two
/// streams apart, and a refusal that dropped what the program printed on
/// standard output would say less than it used to.
fn tar_why(ran: &tehas_core::call::Ran) -> String {
    format!("{} {}", ran.err.trim(), ran.out.trim())
        .trim()
        .to_string()
}

/// The first line of a `tar -t` listing, read as it comes and not held whole:
/// the first entry is all the caller looks at, and a listing of a large archive
/// must not be kept in memory to name it. None when tar gave no answer or did
/// not answer in time; None when the archive holds nothing, which is what the
/// empty listing of the unbounded call gave.
fn tar_first_line(program: &str, args: &[&str], archive: &Path) -> Result<Option<String>, Fail> {
    let ran = tehas_core::call::run_input_bounded(
        program,
        &tar_words(args, archive),
        None,
        Duration::from_secs(TAR_SECS),
        &[("LC_ALL", "C")],
        ONE_LINE,
    );
    if !ran.ok() {
        return Err((
            1,
            format!("the archive does not read as a tar: {}", tar_why(&ran)),
        ));
    }
    Ok(ran.out.lines().next().map(str::to_string))
}

/// One more than a line long enough for the manifest's name: what a listing is
/// cut to, so the `-t` listing is not held whole.
const ONE_LINE: u64 = 4096;

fn tar_out(args: &[&str], archive: &Path) -> Result<Vec<u8>, Fail> {
    tar_out_of("tar", args, archive)
}

/// tar_out with the program named, so a case can give it a stub.
fn tar_out_of(program: &str, args: &[&str], archive: &Path) -> Result<Vec<u8>, Fail> {
    if args == ["-t"] {
        // The listing is read for its first line alone.
        return Ok(tar_first_line(program, args, archive)?
            .map(|l| (l + "\n").into_bytes())
            .unwrap_or_default());
    }
    let ran = tehas_core::call::run_input_env(
        program,
        &tar_words(args, archive),
        None,
        Duration::from_secs(TAR_SECS),
        &[("LC_ALL", "C")],
    );
    if ran.ok() {
        Ok(ran.out.into_bytes())
    } else {
        Err((
            1,
            format!("the archive does not read as a tar: {}", tar_why(&ran)),
        ))
    }
}

/// The manifest's tag, schema and rehearsal mark, when it is one this command
/// reads.
fn manifest(text: &[u8]) -> Result<(String, i64, bool), Fail> {
    let bad = || {
        (
            1,
            format!("{MANIFEST} is not the manifest of an archive this command reads"),
        )
    };
    let v: Value = serde_json::from_slice(text).map_err(|_| bad())?;
    match (v["api"].as_i64(), v["tag"].as_str(), v["schema"].as_i64()) {
        (Some(1), Some(tag), Some(schema)) => {
            Ok((tag.to_string(), schema, v["rehearsal"] == json!(true)))
        }
        _ => Err(bad()),
    }
}

/// Why a link may not be kept: its target is absolute, or resolved lexically
/// from the link's place it leaves the top directory it is in. `place` is the
/// link's directory, relative to the staging directory, starting at the top.
fn bad_link(place: &Path, target: &Path) -> Option<&'static str> {
    if target.is_absolute() {
        return Some("is absolute");
    }
    let mut depth = place.components().count();
    let mut named = false;
    for c in target.components() {
        match c {
            // `..` after a name could climb out through a link of the tar.
            Component::ParentDir if named => return Some("has a .. after a name"),
            Component::ParentDir => {
                depth -= 1;
                if depth == 0 {
                    return Some("leaves its directory");
                }
            }
            Component::Normal(_) => named = true,
            _ => {}
        }
    }
    None
}

/// The staged tree, entry by entry, without following a link: only the
/// manifest and the four directories at the top, each a real directory, and
/// below them files, directories and links that stay in their directory.
fn walk(dir: &Path, root: &Path) -> Result<(), Fail> {
    let entries =
        fs::read_dir(dir).map_err(io_fail(&format!("could not read {}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(io_fail("could not read the staged archive"))?;
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let meta =
            fs::symlink_metadata(&path).map_err(io_fail("could not read the staged archive"))?;
        let kind = meta.file_type();
        if !kind.is_symlink() && meta.mode() & 0o6002 != 0 {
            return Err((
                1,
                format!(
                    "the archive holds a setuid, setgid or world-writable entry: {}",
                    rel.display()
                ),
            ));
        }
        let top = dir == root;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if top {
            let fine = if name == MANIFEST {
                kind.is_file()
            } else {
                DIRS.contains(&name.as_ref()) && kind.is_dir()
            };
            if !fine {
                return Err((
                    1,
                    format!(
                        "the archive holds an entry outside the state: {}",
                        rel.display()
                    ),
                ));
            }
        }
        if kind.is_dir() {
            walk(&path, root)?;
        } else if kind.is_symlink() {
            let target = fs::read_link(&path).map_err(io_fail("could not read a link"))?;
            let place = rel.parent().unwrap_or(Path::new(""));
            if let Some(why) = bad_link(place, &target) {
                return Err((
                    1,
                    format!(
                        "the archive holds a link that {why}: {} to {}",
                        rel.display(),
                        target.display()
                    ),
                ));
            }
        } else if kind.is_block_device()
            || kind.is_char_device()
            || kind.is_fifo()
            || kind.is_socket()
        {
            return Err((
                1,
                format!(
                    "the archive holds a device, pipe or socket: {}",
                    rel.display()
                ),
            ));
        }
    }
    Ok(())
}

/// `io::copy` splices a pipe into a file, and on overlayfs that holds the file's
/// lock while the pipe is empty, so the signal thread's unlink would wait on the
/// sender. A plain read holds nothing.
fn receive(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buf = [0; 64 * 1024];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => to.write_all(&buf[..n])?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

fn unpack(home: &Path, rehearse: bool) -> Result<(), Fail> {
    no_active_unit()?;
    let mine = tag(home)?;
    let schema = checked(home, true)?;
    let parent = home
        .parent()
        .ok_or((78, "the home has no parent directory".to_string()))?;
    let mut scratch = Scratch::new(parent, "tehas-incoming")?;
    let archive = scratch.dir.join("archive.tar");
    let mut file = fs::File::create(&archive).map_err(io_fail("could not write the archive"))?;
    receive(&mut io::stdin().lock(), &mut file).map_err(io_fail("could not read the archive"))?;
    drop(file);

    let names = tar_out(&["-t"], &archive)?;
    if names.split(|b| *b == b'\n').next() != Some(MANIFEST.as_bytes()) {
        return Err((
            1,
            format!("{MANIFEST} is not the first entry of the archive"),
        ));
    }
    let (theirs, their_schema, rehearsal) = manifest(&tar_out(&["-x", "-O", MANIFEST], &archive)?)?;
    if rehearsal && !rehearse {
        return Err((
            1,
            "the archive is a rehearsal of a running factory; unpack --rehearse takes it"
                .to_string(),
        ));
    }
    if theirs != mine {
        return Err((
            1,
            format!("the archive is from release {theirs}, this host runs {mine}"),
        ));
    }
    if their_schema != schema {
        return Err((
            1,
            format!(
                "the archive holds schema {their_schema}, this host's store is at schema {schema}"
            ),
        ));
    }

    let new = scratch.dir.join("new");
    fs::create_dir(&new).map_err(io_fail("could not make the staging directory"))?;
    let out = Command::new("tar")
        .env("LC_ALL", "C")
        .args(["-x", "-p", "--no-same-owner", "-f"])
        .arg(&archive)
        .arg("-C")
        .arg(&new)
        .stdin(Stdio::null())
        .output()
        .map_err(io_fail("could not run tar"))?;
    if !out.status.success() {
        return Err((
            1,
            format!(
                "tar refused the archive: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ));
    }
    walk(&new, &new)?;
    // The live token is the target's own, never the source's.
    for t in TokenDir::ALL {
        let token = Home::new(&new).token_dir(t);
        if fs::symlink_metadata(&token).is_ok() {
            fs::remove_dir_all(&token).map_err(io_fail("could not drop the archive's token"))?;
        }
    }
    if fs::symlink_metadata(Home::new(&new).state(State::StoreDb)).is_err() {
        return Err((1, "the archive holds no state store".to_string()));
    }
    // The store is checked where it is, with the installed store binary.
    std::os::unix::fs::symlink(home.join("libexec"), new.join("libexec"))
        .map_err(io_fail("could not link libexec"))?;
    let got = checked(&new, false)?;
    if got != their_schema {
        return Err((
            1,
            format!("the unpacked store is at schema {got}, the manifest says {their_schema}"),
        ));
    }
    fs::remove_file(new.join("libexec")).map_err(io_fail("could not unlink libexec"))?;
    no_active_unit()?;
    // From here a signal must not take the directory that holds the old state.
    *clean() = Clean::Hold;
    if let Err(u) = keep_tokens(home, &new, &scratch.dir) {
        if u.keep_scratch {
            scratch.keep = true;
        }
        return Err(u.why);
    }
    if let Err(u) = swap(home, &new, &scratch.dir.join("old")) {
        // The target's tokens go back where they were found.
        let stuck = tokens_back(home, &new);
        let u = if stuck.is_empty() {
            u
        } else {
            UnpackFail {
                why: (u.why.0, rollback_tokens_line(&u.why.1, &stuck)),
                keep_scratch: true,
            }
        };
        if u.keep_scratch {
            scratch.keep = true;
        }
        return Err(u.why);
    }
    Ok(())
}

/// What a failed path of an unpack says about the scratch: the rest of the
/// state stands in it, so the caller keeps it when `keep_scratch` is set.
#[derive(Debug)]
struct UnpackFail {
    why: Fail,
    keep_scratch: bool,
}

/// The words of a failure whose put-back left things in the scratch.
fn left_in(why: Fail, stuck: &[&str], scratch: &Path) -> UnpackFail {
    UnpackFail {
        why: (
            why.0,
            format!(
                "{}; could not put back {}, they are left in {}",
                why.1,
                stuck.join(", "),
                scratch.display()
            ),
        ),
        keep_scratch: true,
    }
}

/// This host's token directories move into the unpacked store before the
/// swap. If a later move fails, the ones already moved go back where they
/// were found; a put-back that fails leaves them in the scratch, named.
fn keep_tokens(home: &Path, new: &Path, scratch: &Path) -> Result<(), UnpackFail> {
    let mut moved: Vec<TokenDir> = Vec::new();
    let failure: Option<Fail> = (|| {
        for t in TokenDir::ALL {
            let own_token = Home::new(home).token_dir(t);
            if fs::symlink_metadata(&own_token).is_ok() {
                if let Err(e) = fs::rename(&own_token, Home::new(new).token_dir(t)) {
                    return Some(io_fail("could not keep this host's token")(e));
                }
                moved.push(t);
            }
        }
        None
    })();
    let Some((rc, why)) = failure else {
        return Ok(());
    };
    let mut stuck = Vec::new();
    for t in moved {
        if fs::rename(Home::new(new).token_dir(t), Home::new(home).token_dir(t)).is_err() {
            stuck.push(t.relative());
        }
    }
    if stuck.is_empty() {
        return Err(UnpackFail {
            why: (rc, why),
            keep_scratch: false,
        });
    }
    Err(left_in((rc, why), &stuck, scratch))
}

/// The failure line when a token cannot be put back: it names the exact
/// path of each token that stands stuck, where a person can find it.
fn rollback_tokens_line(why: &str, stuck: &[PathBuf]) -> String {
    let names: Vec<String> = stuck.iter().map(|p| p.display().to_string()).collect();
    format!("{why}; could not put back the tokens {}", names.join(", "))
}

/// The target's tokens go back where they were found: each one the staging
/// directory `new` holds moves under `home` again, as the forward loop left
/// them. The paths of the moves that failed come back: their directories
/// stand where they are, and the failure keeps and names the exact path
/// each stands at, rather than dropping the word.
fn tokens_back(home: &Path, new: &Path) -> Vec<PathBuf> {
    let mut stuck = Vec::new();
    for t in TokenDir::ALL {
        let in_new = Home::new(new).token_dir(t);
        if fs::symlink_metadata(&in_new).is_err() {
            continue;
        }
        if fs::rename(&in_new, Home::new(home).token_dir(t)).is_err() {
            stuck.push(in_new);
        }
    }
    stuck
}

/// Each directory of the state moves out of the home and its new one moves in;
/// if any move fails, what moved is put back, and if a put-back fails the
/// directory holding the rest is kept and named.
fn swap(home: &Path, new: &Path, old: &Path) -> Result<(), UnpackFail> {
    fs::create_dir(old).map_err(|e| UnpackFail {
        why: io_fail("could not make the directory for the old state")(e),
        keep_scratch: false,
    })?;
    let there = |p: PathBuf| fs::symlink_metadata(p).is_ok();
    let mut aside: Vec<&str> = Vec::new();
    let mut placed: Vec<&str> = Vec::new();
    let moved: Result<(), Fail> = (|| {
        for d in DIRS {
            if there(home.join(d)) {
                fs::rename(home.join(d), old.join(d))
                    .map_err(io_fail(&format!("could not move {d} aside")))?;
                aside.push(d);
            }
            if there(new.join(d)) {
                fs::rename(new.join(d), home.join(d))
                    .map_err(io_fail(&format!("could not place {d}")))?;
                placed.push(d);
            }
        }
        Ok(())
    })();
    let Err((rc, why)) = moved else {
        return Ok(());
    };
    let mut stuck = Vec::new();
    for d in placed {
        if fs::rename(home.join(d), new.join(d)).is_err() {
            stuck.push(d);
        }
    }
    for d in aside {
        if fs::rename(old.join(d), home.join(d)).is_err() {
            stuck.push(d);
        }
    }
    if stuck.is_empty() {
        return Err(UnpackFail {
            why: (rc, why),
            keep_scratch: false,
        });
    }
    let scratch = old.parent().unwrap_or(old);
    Err(left_in((rc, why), &stuck, scratch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_reads_for_a_person_a_line_per_table() {
        let v = json!({"api":1,"verb":"check","ok":true,"schema":9,
            "integrity":"ok","rows":{"cycles":2,"actions":0}});
        assert_eq!(
            person(&v),
            [
                "schema      9",
                "integrity   ok",
                "rows        actions 0",
                "rows        cycles 2"
            ]
        );
    }

    #[test]
    fn receive_passes_every_byte_on() {
        let sent = vec![7; 200 * 1024];
        let mut got = Vec::new();
        receive(&mut sent.as_slice(), &mut got).unwrap();
        assert_eq!(got, sent);
    }

    /// A home holding the given tokens, each with a file naming itself.
    fn home_with_tokens(names: &[TokenDir]) -> tehas_core::testdir::TestDir {
        let base = tehas_core::testdir::TestDir::new("keep-tokens");
        for t in names {
            let dir = Home::new(base.path()).token_dir(*t);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("token"), format!("{}\n", t.relative())).unwrap();
        }
        base
    }

    #[test]
    fn every_host_token_moves_into_the_unpacked_store() {
        let base = home_with_tokens(&TokenDir::ALL);
        let home = base.path();
        let new = base.join("new");
        let scratch = base.join("scratch");
        fs::create_dir_all(Home::new(&new).token_dir(TokenDir::App).parent().unwrap()).unwrap();
        fs::create_dir_all(&scratch).unwrap();
        keep_tokens(home, &new, &scratch).unwrap();
        for t in TokenDir::ALL {
            assert!(
                !Home::new(home).token_dir(t).exists(),
                "{} left behind",
                t.relative()
            );
            assert_eq!(
                fs::read_to_string(Home::new(&new).token_dir(t).join("token")).unwrap(),
                format!("{}\n", t.relative())
            );
        }
    }

    #[test]
    fn a_later_token_move_failure_puts_the_moved_token_back() {
        let base = home_with_tokens(&[TokenDir::App, TokenDir::Cycle]);
        let home = base.path();
        let new = base.join("new");
        let scratch = base.join("scratch");
        fs::create_dir_all(Home::new(&new).token_dir(TokenDir::App).parent().unwrap()).unwrap();
        fs::create_dir_all(&scratch).unwrap();
        // The cycle token's place in the unpacked store is held by other
        // contents, so the second move fails after the first has succeeded.
        let block = Home::new(&new).token_dir(TokenDir::Cycle);
        fs::create_dir_all(&block).unwrap();
        fs::write(block.join("block"), "x").unwrap();
        let u = keep_tokens(home, &new, &scratch).expect_err("the cycle's move is blocked");
        assert!(!u.keep_scratch, "nothing is stuck: {}", u.why.1);
        // The app's token is back where it was found, with its file.
        assert_eq!(
            fs::read_to_string(Home::new(home).token_dir(TokenDir::App).join("token")).unwrap(),
            format!("{}\n", TokenDir::App.relative())
        );
    }

    #[test]
    fn the_left_in_answer_keeps_the_scratch_and_names_it() {
        // A stuck put-back is not reachable through keep_tokens in one
        // call: a token whose move succeeded has vacated its place in
        // the home, so the rename back always finds it free. The stuck
        // path guards the race where a unit starts in the gap and writes
        // a fresh token there; the put-back then fails and the scratch
        // must stand with the token in it. What that answer says is the
        // contract tested here; the move itself is tested above.
        let u = left_in(
            (
                1,
                "could not keep this host's token: Permission denied".to_string(),
            ),
            &[TokenDir::App.relative(), TokenDir::Cycle.relative()],
            Path::new("/home/tehas/tehas-incoming-7"),
        );
        assert!(u.keep_scratch, "a left-in failure keeps the scratch");
        assert_eq!(
            u.why,
            (
                1,
                "could not keep this host's token: Permission denied; could not put back state/github, state/adapter-cycle, they are left in /home/tehas/tehas-incoming-7".to_string()
            )
        );
    }

    #[test]
    fn the_left_in_answer_with_one_path_is_unchanged() {
        let u = left_in(
            (
                1,
                "could not keep this host's token: Permission denied".to_string(),
            ),
            &[TokenDir::App.relative()],
            Path::new("/home/tehas/tehas-incoming-7"),
        );
        assert_eq!(
            u.why,
            (
                1,
                "could not keep this host's token: Permission denied; could not put back state/github, they are left in /home/tehas/tehas-incoming-7".to_string()
            )
        );
    }

    /// The rollback's token moves answer by path: only the ones the staging
    /// directory holds are moved back, a move that fails is kept, its token
    /// stays where it stands and the home's own token stays home, and the
    /// failure names the exact path the stuck token stands at.
    #[test]
    fn a_token_the_rollback_cannot_put_back_is_named() {
        let d = tehas_core::testdir::TestDir::new("state-tokens-back");
        let home = d.join("home");
        let new = d.join("new");
        fs::create_dir_all(Home::new(&home).token_dir(TokenDir::App)).unwrap();
        fs::create_dir_all(Home::new(&home).token_dir(TokenDir::Cycle)).unwrap();
        fs::write(
            Home::new(&home).token_dir(TokenDir::Cycle).join("keep"),
            "k\n",
        )
        .unwrap();
        fs::create_dir_all(Home::new(&new).token_dir(TokenDir::Cycle)).unwrap();
        fs::write(
            Home::new(&new).token_dir(TokenDir::Cycle).join("token"),
            "t\n",
        )
        .unwrap();
        // The app's token is nowhere under the staging directory: no word
        // about it. The cycle's cannot land on the home's own full
        // directory: it is stuck where it stands.
        assert_eq!(
            tokens_back(&home, &new),
            [Home::new(&new).token_dir(TokenDir::Cycle)]
        );
        assert!(Home::new(&new)
            .token_dir(TokenDir::Cycle)
            .join("token")
            .exists());
        // The home's own token stayed home: the blocked move took nothing
        // out of it.
        assert!(Home::new(&home)
            .token_dir(TokenDir::Cycle)
            .join("keep")
            .exists());
        // A free way back puts it home and says nothing.
        fs::remove_dir_all(Home::new(&home).token_dir(TokenDir::Cycle)).unwrap();
        assert!(tokens_back(&home, &new).is_empty());
        assert!(Home::new(&home)
            .token_dir(TokenDir::Cycle)
            .join("token")
            .exists());
        // The failure line for a stuck token names the exact path it
        // stands at, so no one has to search the staging tree for it.
        assert_eq!(
            rollback_tokens_line(
                "could not place state",
                &[Home::new(&new).token_dir(TokenDir::Cycle)]
            ),
            format!(
                "could not place state; could not put back the tokens {}",
                Home::new(&new).token_dir(TokenDir::Cycle).display()
            )
        );
    }

    #[test]
    fn rollback_tokens_line_separates_paths_when_the_home_has_a_space() {
        let home = PathBuf::from("/home/tehas user");
        let one = Home::new(&home).token_dir(TokenDir::App);
        let two = Home::new(&home).token_dir(TokenDir::Cycle);
        assert_eq!(
            rollback_tokens_line("could not place state", std::slice::from_ref(&one)),
            "could not place state; could not put back the tokens /home/tehas user/state/github"
        );
        assert_eq!(
            rollback_tokens_line("could not place state", &[one, two]),
            "could not place state; could not put back the tokens /home/tehas user/state/github, /home/tehas user/state/adapter-cycle"
        );
    }

    /// A scratch is made under its parent and removed when dropped, and
    /// left in place when kept: the words of a failure that says what is
    /// left in it must stay true.
    #[test]
    fn a_scratch_is_removed_when_not_kept_and_left_when_kept() {
        let d = tehas_core::testdir::TestDir::new("state-scratch-keep");
        let parent = d.join("work");
        fs::create_dir_all(&parent).unwrap();
        let gone = Scratch::new(&parent, "gone").unwrap();
        fs::write(gone.dir.join("token"), "t\n").unwrap();
        let gone_dir = gone.dir.clone();
        drop(gone);
        assert!(!gone_dir.exists());
        let mut held = Scratch::new(&parent, "held").unwrap();
        fs::write(held.dir.join("token"), "t\n").unwrap();
        let held_dir = held.dir.clone();
        held.keep = true;
        drop(held);
        assert!(held_dir.join("token").exists());
    }

    #[test]
    fn a_link_inside_its_directory_is_kept() {
        for (place, target) in [
            ("repos/p", "main.c"),
            ("repos/p", "../q/file"),
            ("repos/p/deep", "../../q"),
            ("repos", "p/main.c"),
            ("live", "./a.json"),
        ] {
            assert_eq!(
                bad_link(Path::new(place), Path::new(target)),
                None,
                "{place} {target}"
            );
        }
    }

    #[test]
    fn a_link_that_is_absolute_or_leaves_its_directory_is_refused() {
        for (place, target) in [
            ("repos/p", "/etc/passwd"),
            ("repos/p", "../../state/tehas.db"),
            ("repos", "../state"),
            ("repos/p/deep", "../../../mcp"),
            ("live", ".."),
            ("repos/p", "up/.."),
            ("repos/p", "up/../.."),
            ("repos/p", "a/b/../../.."),
        ] {
            assert!(
                bad_link(Path::new(place), Path::new(target)).is_some(),
                "{place} {target}"
            );
        }
    }

    #[test]
    fn a_hung_systemctl_makes_pack_refuse_the_no_active_unit_check() {
        let d = tehas_core::testdir::TestDir::new("state-hung-systemctl");
        let systemctl = d.join("systemctl");
        tehas_core::testing::write_exe(&systemctl, "#!/bin/sh\nexec sleep 30\n").unwrap();
        let began = std::time::Instant::now();
        // A bus that never answers is refused, not read as no unit at all: the
        // check fails closed, so pack does not go on over a running factory.
        let got = active_units_of(&systemctl.to_string_lossy(), 1);
        assert_eq!(
            got.err().map(|(rc, _)| rc),
            Some(1),
            "a hung systemctl is a refusal"
        );
        assert!(
            began.elapsed() < std::time::Duration::from_secs(4),
            "the call ended at its bound, not when the sleep did"
        );
    }

    #[test]
    fn a_tar_listing_of_many_lines_is_not_held_whole() {
        let d = tehas_core::testdir::TestDir::new("state-tar-listing");
        // A directory of many files, so the archive has a listing of many lines
        // to read and tar does not fail on an entry that cannot be stated.
        let many = d.join("many");
        fs::create_dir_all(&many).unwrap();
        for n in 0..2000 {
            fs::write(many.join(format!("entry{n}")), "x").unwrap();
        }
        let archive = d.join("a.tar");
        let made = Command::new("tar")
            .env("LC_ALL", "C")
            .args(["-cf"])
            .arg(&archive)
            .arg(&many)
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "the archive is made");
        let first = tar_first_line("tar", &["-t"], &archive).unwrap();
        // A name of the archive, and only one line: the whole listing is not
        // held.
        assert!(first.is_some(), "the first entry is read");
        assert_eq!(first.as_deref().unwrap().lines().count(), 1);
    }

    /// A tar that refuses is refused with its own words, whichever stream it
    /// put them on: `call` keeps the two apart, and what follows the colon of
    /// the refusal is what the program printed, as it was before the bound.
    #[test]
    fn a_tar_that_refuses_is_refused_with_its_words_from_either_stream() {
        for (name, body) in [
            ("err", "#!/bin/sh\necho 'tar: truncated archive' >&2\nexit 2\n"),
            ("out", "#!/bin/sh\necho 'tar: truncated archive'\nexit 2\n"),
            (
                "both",
                "#!/bin/sh\necho 'tar: truncated archive' >&2\necho 'tar: partial listing'\nexit 2\n",
            ),
        ] {
            let d = tehas_core::testdir::TestDir::new(&format!("state-tar-refusal-{name}"));
            let tar = d.join("tar");
            tehas_core::testing::write_exe(&tar, body).unwrap();
            let archive = d.join("a.tar");
            fs::write(&archive, "bytes").unwrap();
            for args in [&["-t"][..], &["-x", "-O", MANIFEST][..]] {
                let got = tar_out_of(&tar.to_string_lossy(), args, &archive)
                    .err()
                    .unwrap_or_else(|| panic!("a tar that exits 2 is a refusal: {name} {args:?}"));
                assert_eq!(got.0, 1, "the exit status of a refusal");
                let want = if name == "both" {
                    "tar: truncated archive tar: partial listing"
                } else {
                    "tar: truncated archive"
                };
                assert_eq!(
                    got.1,
                    format!("the archive does not read as a tar: {want}"),
                    "{} of {args:?}",
                    if name == "both" {
                        "both streams"
                    } else {
                        name
                    }
                );
            }
        }
    }

    #[test]
    fn a_manifest_needs_api_1_a_tag_and_a_schema() {
        assert_eq!(
            manifest(br#"{"api":1,"tag":"v0.17.0","schema":9}"#).unwrap(),
            ("v0.17.0".to_string(), 9, false)
        );
        assert!(
            manifest(br#"{"api":1,"tag":"v1","schema":9,"rehearsal":true}"#)
                .unwrap()
                .2
        );
        for bad in [
            r#"{"api":2,"tag":"v1","schema":9}"#,
            r#"{"api":1,"schema":9}"#,
            r#"{"api":1,"tag":"v1"}"#,
            "nope",
        ] {
            assert!(manifest(bad.as_bytes()).is_err(), "{bad}");
        }
    }
}
