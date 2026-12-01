//! `tehas config set NAME=VALUE [NAME=VALUE...]`: change the counts of a
//! running factory in its instance.env. Only TEHAS_MAX_CYCLES and
//! TEHAS_SLICE_CONTAINERS may be set this way; every other setting is
//! changed in the file and taken by `tehas setup`.
//!
//! Every check comes before the one write:
//!
//! 1. the words: a name not in [`NAMES`], a pair with no `=` or a name given
//!    twice is 64;
//! 2. the settings in force load and instance.env is a regular file, not a
//!    link the rename would replace, or 78;
//! 3. each value holds its rule, or 78;
//! 4. each given name is assigned on exactly one plain line, or none: a line
//!    that sets it, read alone as [`env_file::with_line`] reads it, must be
//!    `NAME=value` from its first byte, with no `export ` and a value that
//!    is a word of letters, digits and `_ . , : / @ % + = -`, quoted whole
//!    or not ([`env_file::plain`]), or 78. A redirection, a trailing
//!    backslash, an open quote or a second command on the line is refused,
//!    not read. A name set on more than one such line is 78, because the
//!    rewrite would take the later lines out. A file that holds a here-doc
//!    (a `<<` that is not `<<<` outside a comment line) or a line outside a
//!    comment that ends in a backslash is 78 ([`env_file::runs_on`]). Then
//!    bash is asked whether the lines before each counted line form complete
//!    commands: they are written to a copy in the instance directory, as in
//!    the next paragraph, and parsed with `bash -n` by the bash that sources
//!    the file. A non-zero exit or any line on standard error means the
//!    counted line is part of a larger command, such as the tail of a `&&`,
//!    a pipe, an open quote or an `if` with no `fi` yet, and is 78. These
//!    checks do not prove that the rewrite keeps the meaning of every file.
//!    instance.env is the operator's own code, run by every command as the
//!    tehas user; the checks guard ordinary files against a mistake, not
//!    against a file crafted to pass them.
//!
//!    The file as it is was sourced in step 2. The new file, every other
//!    line as it was, is written to a copy in the instance directory,
//!    `.instance.env.<pid>.<i>.check`, mode 0600, and loaded from there as
//!    the factory loads instance.env: its shell is run once, sourced by bash
//!    in the environment of this command and not in that of the units, and
//!    what it leaves is checked. While it runs, `$0` and `BASH_SOURCE` name
//!    the copy, not instance.env. The copy is removed whatever the outcome;
//!    a kill during the check can leave it behind. It is mode 0600, holds no
//!    token (a token in instance.env is refused) and is safe to delete. A
//!    file bash cannot source, such as an `if` left with no `fi`, is 78, and
//!    so is what one setting refuses with another, such as
//!    TEHAS_WORKSTREAMS above 1 with TEHAS_MAX_CYCLES above 1;
//! 5. the new file gives each name the value asked for, and every other
//!    exported name the value the old file gave it, or 78: a later line such
//!    as `B=2 ; TEHAS_MAX_CYCLES=3` would leave another value in force, and
//!    a counted line inside the quoted value of another name would change
//!    that name. The check compares what the two sources leave in the
//!    environment, not the commands they run;
//! 6. the slice takes the new count: the reserve fits under the new
//!    container ceiling, or 78;
//! 7. a smaller container ceiling while a cycle runs is 75: such a cycle
//!    reads the slice's memory again at its next container, but divides it
//!    by the count it started under, so its containers would be bigger than
//!    the new ones the slice is shared out for. A ceiling that stays or
//!    grows passes, and so does any change of TEHAS_MAX_CYCLES alone. The
//!    check sees only cycles that hold their lock: a cycle about to take
//!    its lock, a planning turn and a session are not counted. The safe
//!    order for a raise of TEHAS_SLICE_CONTAINERS is `tehas drain`, then
//!    this command, then `tehas limit clear`;
//! 8. the file is read again just before the write: changed since the
//!    command read it, it is 75 and nothing is written. This is best effort
//!    against a `tehas setup` that writes at the same moment, as no lock is
//!    shared with it: do not run the two at once.
//!
//! The file is then written whole, mode 0600, through a temporary file and a
//! rename, every other line as it was. The command asks for a poll, as
//! `tehas wake` does, and prints a line for each name and the new container
//! ceiling. The next poll takes the counts; a cycle that runs keeps going.
//!
//! When the file already holds the values, nothing is written and no poll
//! is asked for.
//!
//! Exit: 0 written, or already so; 1 the file could not be read or written; 64 a bad
//! argument; 75 nothing written, try again later (step 7 or 8); 78 a setting
//! refused, nothing written.

use crate::{holds, settings};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tehas_core::env_file;
use tehas_core::exit;
use tehas_core::file::{fresh, write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_core::settings::load::{self, Host, Sourced, Vars};
use tehas_core::settings::rules;
use tehas_core::slice::{self, Probe};

/// The settings `tehas config set` changes.
const NAMES: [&str; 2] = ["TEHAS_MAX_CYCLES", "TEHAS_SLICE_CONTAINERS"];

const USAGE: &str = "usage: tehas config set NAME=VALUE [NAME=VALUE...]";

/// Whether `bash -n` takes `file` as complete commands: status 0 and
/// nothing on standard error, where bash warns of a here-doc the file ends
/// in. The file is parsed, not run, with no environment.
fn parses(bash: &str, file: &str) -> bool {
    Command::new(bash)
        .args(["-n", file])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .is_ok_and(|done| done.status.success() && done.stderr.is_empty())
}

/// The pairs of `set`, or 64 with the usage or the line that says why.
fn words(given: &[String]) -> Result<Vec<(String, String)>, u8> {
    let Some(("set", pairs)) = given
        .split_first()
        .map(|(verb, rest)| (verb.as_str(), rest))
    else {
        eprintln!("{USAGE}");
        return Err(exit::USAGE);
    };
    if pairs.is_empty() {
        eprintln!("{USAGE}");
        return Err(exit::USAGE);
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in pairs {
        let Some((name, value)) = pair.split_once('=') else {
            eprintln!("tehas config: {pair} is no NAME=VALUE\n{USAGE}");
            return Err(exit::USAGE);
        };
        if !NAMES.contains(&name) {
            eprintln!(
                "tehas config: {name} is not changed on a running factory; edit instance.env and run tehas setup. This command sets {}",
                NAMES.join(" and ")
            );
            return Err(exit::USAGE);
        }
        if out.iter().any(|(n, _)| n == name) {
            eprintln!("tehas config: {name} is given twice");
            return Err(exit::USAGE);
        }
        out.push((name.to_string(), value.to_string()));
    }
    Ok(out)
}

pub fn main(given: &[String], uid: &str, bash: &str) -> u8 {
    let pairs = match words(given) {
        Ok(pairs) => pairs,
        Err(rc) => return rc,
    };
    let mut host = settings::quiet_host(bash);
    let start = settings::this_environment();
    match set(&pairs, &start, uid, bash, &mut host, &slice::Host::here()) {
        Ok(done) => {
            for line in &done.lines {
                tehas_core::outln!("{line}");
            }
            if let Some(warn) = done.warn {
                eprintln!("tehas config: {warn}");
            }
            exit::OK
        }
        Err(Refused(rc, line)) => {
            eprintln!("tehas config: {line}");
            rc
        }
    }
}

/// A status and the line that says why nothing was written.
#[derive(Debug, PartialEq)]
struct Refused(u8, String);

/// What a set that wrote says: its lines, and a line for standard error when
/// the poll could not be asked for.
#[derive(Debug)]
struct Done {
    lines: Vec<String>,
    warn: Option<String>,
}

/// A load of instance.env that keeps what its source exported. With `text`,
/// it is the file as it will be: the file's text is `text`, sourced from a
/// [`Scratch`] copy of it. Without, it is the file as it is. Every other read
/// and the run itself are `inner`'s.
struct Candidate<'a> {
    inner: &'a mut dyn Host,
    file: String,
    text: Option<Vec<u8>>,
    /// What the source of instance.env exported.
    yielded: Vec<(Vec<u8>, Vec<u8>)>,
    /// Why the copy could not be written.
    failed: Option<String>,
}

/// A file of the instance directory holding the candidate text, mode 0600,
/// removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(file: &str, text: &[u8]) -> io::Result<Scratch> {
        let dir = Path::new(file).parent().unwrap_or(Path::new("."));
        let mut made = None;
        let at = fresh(
            dir,
            64,
            |i| Ok(format!(".instance.env.{}.{i}.check", std::process::id())),
            |p| {
                made = Some(
                    OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .mode(0o600)
                        .open(p)?,
                );
                Ok(())
            },
        )?;
        let scratch = Scratch(at);
        let mut f = made.ok_or_else(|| io::Error::other("no file was made"))?;
        f.write_all(text)?;
        f.flush()?;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Host for Candidate<'_> {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        match &self.text {
            Some(text) if path == self.file => Some(text.clone()),
            _ => self.inner.read(path),
        }
    }

    fn source(&mut self, file: &str, env: &Vars) -> Sourced {
        if file != self.file {
            return self.inner.source(file, env);
        }
        let Some(text) = &self.text else {
            let sourced = self.inner.source(file, env);
            self.yielded = sourced.vars.clone();
            return sourced;
        };
        let scratch = match Scratch::new(file, text) {
            Ok(scratch) => scratch,
            Err(e) => {
                self.failed = Some(format!("could not write a copy of {file} to check: {e}"));
                return Sourced {
                    vars: Vec::new(),
                    ok: false,
                };
            }
        };
        let sourced = self.inner.source(&scratch.0.to_string_lossy(), env);
        drop(scratch);
        self.yielded = sourced.vars.clone();
        sourced
    }

    fn cpus(&mut self) -> i64 {
        self.inner.cpus()
    }

    fn warn(&mut self, line: &str) {
        self.inner.warn(line);
    }
}

/// The names other than those of `set` that the source of the old file and
/// that of the new one export with other values, or one exports and the
/// other not. Names only: a value may be a token.
fn others_changed(
    old: &[(Vec<u8>, Vec<u8>)],
    new: &[(Vec<u8>, Vec<u8>)],
    set: &[(String, String)],
) -> Vec<String> {
    use std::collections::{BTreeMap, BTreeSet};
    let old: BTreeMap<_, _> = old.iter().map(|(n, v)| (n, v)).collect();
    let new: BTreeMap<_, _> = new.iter().map(|(n, v)| (n, v)).collect();
    let names: BTreeSet<String> = old
        .keys()
        .chain(new.keys())
        .filter(|n| old.get(*n) != new.get(*n))
        .filter(|n| !set.iter().any(|(name, _)| name.as_bytes() == n.as_slice()))
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .collect();
    names.into_iter().collect()
}

/// The steps of the module's head, from the environment `start`.
fn set(
    pairs: &[(String, String)],
    start: &Vars,
    uid: &str,
    bash: &str,
    host: &mut dyn Host,
    probe: &impl Probe,
) -> Result<Done, Refused> {
    let refused = |line: String| Refused(exit::SETTINGS, line);
    let mut now = start.clone();
    let file = format!("{}/instance.env", load::instance_dir(&now, host));
    let mut current = Candidate {
        inner: host,
        file: file.clone(),
        text: None,
        yielded: Vec::new(),
        failed: None,
    };
    load::load(&mut now, &mut current, uid).map_err(refused)?;
    let was_given = current.yielded;
    if fs::symlink_metadata(&file).is_ok_and(|m| !m.file_type().is_file()) {
        return Err(refused(format!(
            "{file} is not a regular file; tehas config set writes only a plain instance.env"
        )));
    }
    let before = fs::read(&file).map_err(|e| Refused(exit::FAILED, format!("{file}: {e}")))?;
    let Ok(text) = String::from_utf8(before.clone()) else {
        return Err(refused(format!("{file} is not UTF-8 text")));
    };
    for (name, value) in pairs {
        rules::check(name, value).map_err(|why| refused(format!("{name}={value}: {why}")))?;
        if !env_file::plain(&text, name) {
            return Err(refused(format!(
                "{file} sets {name} in a line this command does not rewrite; edit instance.env and run tehas setup"
            )));
        }
        if env_file::assignments(&text, name) > 1 {
            return Err(refused(format!(
                "{file} sets {name} on more than one line; edit instance.env and run tehas setup"
            )));
        }
    }
    if env_file::runs_on(&text) {
        return Err(refused(format!(
            "{file} uses a here-doc or a line that runs on; tehas config set rewrites plain files only; edit instance.env by hand"
        )));
    }
    for (name, _) in pairs {
        let Some(above) = env_file::before(&text, name).filter(|t| !t.is_empty()) else {
            continue;
        };
        let scratch = Scratch::new(&file, above.as_bytes()).map_err(|e| {
            Refused(
                exit::FAILED,
                format!("could not write a copy of {file} to check: {e}"),
            )
        })?;
        if !parses(bash, &scratch.0.to_string_lossy()) {
            return Err(refused(format!(
                "{file} sets {name} in a line that is part of a larger command; edit instance.env by hand"
            )));
        }
    }
    let after = pairs.iter().fold(text, |text, (name, value)| {
        env_file::with_line(&text, name, &format!("{name}={value}"))
    });
    let mut next = start.clone();
    let mut candidate = Candidate {
        inner: host,
        file: file.clone(),
        text: Some(after.clone().into_bytes()),
        yielded: Vec::new(),
        failed: None,
    };
    if let Err(why) = load::load(&mut next, &mut candidate, uid) {
        return Err(match candidate.failed {
            Some(line) => Refused(exit::FAILED, line),
            None => refused(format!("with the new values: {why}")),
        });
    }
    for (name, value) in pairs {
        let got = candidate
            .yielded
            .iter()
            .find(|(n, _)| n == name.as_bytes())
            .map_or(&b""[..], |(_, v)| v);
        if got != value.as_bytes() {
            return Err(refused(format!(
                "{file} with {name}={value} gives {name}={}: another line sets it; edit instance.env and run tehas setup",
                String::from_utf8_lossy(got)
            )));
        }
    }
    let changed = others_changed(&was_given, &candidate.yielded, pairs);
    if !changed.is_empty() {
        return Err(refused(format!(
            "{file} gives other values for {} when sourced again with the new values; edit instance.env and run tehas setup",
            changed.join(" ")
        )));
    }
    let containers = next.text("TEHAS_SLICE_CONTAINERS");
    let usable = slice::usable(probe, &next.text("TEHAS_CYCLE_RESERVE"), &containers)
        .map_err(|why| refused(format!("TEHAS_SLICE_CONTAINERS={containers}: {why}")))?;
    let ceiling = usable.ceiling_mb;
    let was = slice::num(&now.text("TEHAS_SLICE_CONTAINERS"))
        .filter(|n| *n > 0)
        .map(|n| slice::ceiling_mb(usable.max, n));
    let home = Home::new(now.text("TEHAS_HOME"));
    if was.is_none_or(|was| ceiling < was) {
        let running = holds::cycles_running(&home.cycles_dir());
        if !running.is_empty() {
            let was = was.map_or("an unknown size".to_string(), |w| format!("{w} MiB"));
            return Err(Refused(
                exit::config::LATER,
                format!(
                    "the container ceiling would fall from {was} to {ceiling} MiB while {}: wait until the running cycles end, or run `tehas drain --wait 3600` first",
                    match running.len() {
                        1 => "1 cycle runs".to_string(),
                        n => format!("{n} cycles run"),
                    }
                ),
            ));
        }
    }
    let mut warn = None;
    if after.as_bytes() != before {
        if fs::read(&file).ok().as_deref() != Some(&before[..]) {
            return Err(Refused(
                exit::config::LATER,
                format!("{file} changed while this command ran; nothing is written, run it again"),
            ));
        }
        write_atomic(Path::new(&file), after.as_bytes(), 0o600, &Temp::Unique)
            .map_err(|e| Refused(exit::FAILED, format!("could not write {file}: {e}")))?;
        let again = home.state(State::DispatchAgain);
        if let Err(e) = File::create(&again) {
            warn = Some(format!(
                "could not ask for a poll at {}: {e}; the next timed poll takes the change",
                again.display()
            ));
        }
    }
    let mut lines: Vec<String> = pairs
        .iter()
        .map(|(name, value)| {
            format!(
                "{name} {} -> {value}: the next poll takes it",
                now.text(name)
            )
        })
        .collect();
    lines.push(match was {
        Some(was) if was != ceiling => {
            format!("container ceiling {ceiling} MiB, was {was} MiB, for each container started from now")
        }
        _ => format!("container ceiling {ceiling} MiB"),
    });
    Ok(Done { lines, warn })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::slice::{Reading, Show};
    use tehas_core::testdir::TestDir;

    fn w(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn pairs(a: &[(&str, &str)]) -> Vec<(String, String)> {
        a.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn the_words_are_set_and_pairs_of_the_two_counts() {
        assert_eq!(
            words(&w(&["set", "TEHAS_MAX_CYCLES=4"])),
            Ok(pairs(&[("TEHAS_MAX_CYCLES", "4")]))
        );
        assert_eq!(
            words(&w(&[
                "set",
                "TEHAS_SLICE_CONTAINERS=6",
                "TEHAS_MAX_CYCLES="
            ])),
            Ok(pairs(&[
                ("TEHAS_SLICE_CONTAINERS", "6"),
                ("TEHAS_MAX_CYCLES", "")
            ]))
        );
        for bad in [
            &[][..],
            &["set"],
            &["get", "TEHAS_MAX_CYCLES=4"],
            &["set", "TEHAS_MAX_CYCLES"],
            &["set", "TEHAS_REPO=acme/widget"],
            &["set", "tehas_max_cycles=4"],
            &["set", "TEHAS_MAX_CYCLES=4", "TEHAS_MAX_CYCLES=5"],
            &["set", "TEHAS_MAX_CYCLES=4", "--now"],
        ] {
            assert_eq!(words(&w(bad)), Err(64), "{bad:?}");
        }
    }

    /// A factory's home and instance directory, with instance.env holding
    /// `text`, and the environment a command starts from there.
    struct Factory {
        _dir: TestDir,
        file: std::path::PathBuf,
        home: std::path::PathBuf,
        start: Vars,
    }

    const ENV: &str = "# the counts\nTEHAS_REPO=acme/widget\nTEHAS_GITHUB_APP_ID=12345\nTEHAS_MAX_CYCLES=2\nTEHAS_SLICE_CONTAINERS=2\nTEHAS_CYCLE_RESERVE=2g\nGH_TOKEN_NOTE='kept as it is'\n";

    fn factory(name: &str, text: &str) -> Factory {
        let dir = TestDir::new(&format!("config-{name}"));
        let instance = dir.join("instance");
        let home = dir.join("tehas");
        fs::create_dir_all(&instance).unwrap();
        fs::create_dir_all(Home::new(&home).cycles_dir()).unwrap();
        fs::create_dir_all(home.join(State::DispatchAgain.relative()).parent().unwrap()).unwrap();
        let file = instance.join("instance.env");
        fs::write(&file, text).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        let start = Vars::new([
            (
                b"HOME".to_vec(),
                dir.path().as_os_str().as_encoded_bytes().to_vec(),
            ),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
            (
                b"TEHAS_HOME".to_vec(),
                home.as_os_str().as_encoded_bytes().to_vec(),
            ),
            (
                b"TEHAS_INSTANCE_DIR".to_vec(),
                instance.as_os_str().as_encoded_bytes().to_vec(),
            ),
        ]);
        Factory {
            _dir: dir,
            file,
            home,
            start,
        }
    }

    /// A slice of `max` bytes on a host that can run containers.
    fn slice_of(max: u64) -> Reading {
        Reading {
            show: Some(Show {
                fragment_path: "/etc/systemd/system/tehas.slice".into(),
                active_state: "active".into(),
                memory_max: max.to_string(),
            }),
            docker: Some("systemd 2\n8".into()),
            controllers: Some("cpu memory pids".into()),
            cpus: Some("8".into()),
            root: "/sys/fs/cgroup".into(),
            ..Reading::default()
        }
    }

    const GIB: u64 = 1_073_741_824;

    fn run(f: &Factory, set_: &[(&str, &str)], probe: &Reading) -> Result<Done, Refused> {
        let mut host = settings::quiet_host("bash");
        set(&pairs(set_), &f.start, "1000", "bash", &mut host, probe)
    }

    fn again(f: &Factory) -> std::path::PathBuf {
        Home::new(&f.home).state(State::DispatchAgain)
    }

    /// A cycle of `issue` holding its lock, for as long as the handle lives.
    fn running(f: &Factory, issue: u64) -> tehas_core::lock::Held {
        let lock = Home::new(&f.home)
            .cycles_dir()
            .join(format!("{issue}.lock"));
        tehas_core::lock::Held::take(File::create(lock).unwrap()).unwrap()
    }

    #[test]
    fn a_set_rewrites_its_lines_alone_at_0600_and_asks_for_a_poll() {
        let f = factory("good", ENV);
        let done = run(
            &f,
            &[("TEHAS_MAX_CYCLES", "4"), ("TEHAS_SLICE_CONTAINERS", "4")],
            &slice_of(48 * GIB),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&f.file).unwrap(),
            "# the counts\nTEHAS_REPO=acme/widget\nTEHAS_GITHUB_APP_ID=12345\nTEHAS_MAX_CYCLES=4\nTEHAS_SLICE_CONTAINERS=4\nTEHAS_CYCLE_RESERVE=2g\nGH_TOKEN_NOTE='kept as it is'\n"
        );
        let mode = fs::metadata(&f.file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(again(&f).exists());
        assert_eq!(
            done.lines,
            [
                "TEHAS_MAX_CYCLES 2 -> 4: the next poll takes it",
                "TEHAS_SLICE_CONTAINERS 2 -> 4: the next poll takes it",
                "container ceiling 12288 MiB, was 24576 MiB, for each container started from now",
            ]
        );
        assert!(done.warn.is_none());
        let leftovers: Vec<_> = fs::read_dir(f.file.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(leftovers, ["instance.env"]);
    }

    #[test]
    fn a_lower_count_passes_while_cycles_run() {
        let f = factory("lower", ENV);
        let _held = running(&f, 7);
        let done = run(&f, &[("TEHAS_MAX_CYCLES", "1")], &slice_of(24 * GIB)).unwrap();
        assert_eq!(done.lines[1], "container ceiling 12288 MiB");
        let done = run(&f, &[("TEHAS_SLICE_CONTAINERS", "2")], &slice_of(24 * GIB)).unwrap();
        assert_eq!(
            done.lines[0],
            "TEHAS_SLICE_CONTAINERS 2 -> 2: the next poll takes it"
        );
        let f = factory("lower-slice", &ENV.replace("CONTAINERS=2", "CONTAINERS=4"));
        let _held = running(&f, 8);
        let done = run(&f, &[("TEHAS_SLICE_CONTAINERS", "2")], &slice_of(24 * GIB)).unwrap();
        assert_eq!(
            done.lines,
            [
                "TEHAS_SLICE_CONTAINERS 4 -> 2: the next poll takes it",
                "container ceiling 12288 MiB, was 6144 MiB, for each container started from now"
            ]
        );
    }

    /// The file is as the factory wrote it and no poll was asked for.
    fn untouched(f: &Factory, text: &str) {
        assert_eq!(fs::read_to_string(&f.file).unwrap(), text);
        let mode = fs::metadata(&f.file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        assert!(!again(f).exists());
        let names = fs::read_dir(f.file.parent().unwrap()).unwrap().count();
        assert_eq!(names, 1);
    }

    #[test]
    fn a_smaller_ceiling_while_a_cycle_runs_is_75_and_writes_nothing() {
        let f = factory("raise", ENV);
        let held = running(&f, 7);
        let got = run(&f, &[("TEHAS_SLICE_CONTAINERS", "4")], &slice_of(24 * GIB));
        assert_eq!(
            got.unwrap_err(),
            Refused(
                75,
                "the container ceiling would fall from 12288 MiB to 6144 MiB while 1 cycle runs: wait until the running cycles end, or run `tehas drain --wait 3600` first".into()
            )
        );
        untouched(&f, ENV);
        // A running cycle reads the slice again at its next container, with
        // the count it started under: a bigger slice is a bigger ceiling for
        // it too, so the raise still waits.
        let got = run(&f, &[("TEHAS_SLICE_CONTAINERS", "4")], &slice_of(48 * GIB));
        assert_eq!(got.unwrap_err().0, 75);
        untouched(&f, ENV);
        // Fewer containers, or the same count, never shrink the ceiling.
        assert!(run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(24 * GIB)).is_ok());
        drop(held);
        assert!(run(&f, &[("TEHAS_SLICE_CONTAINERS", "4")], &slice_of(24 * GIB)).is_ok());
    }

    #[test]
    fn a_value_its_rule_refuses_is_78_and_writes_nothing() {
        for (name, value) in [
            ("TEHAS_MAX_CYCLES", "0"),
            ("TEHAS_MAX_CYCLES", "auto"),
            ("TEHAS_MAX_CYCLES", "two"),
            ("TEHAS_SLICE_CONTAINERS", "1"),
            ("TEHAS_SLICE_CONTAINERS", "17"),
        ] {
            let f = factory("rule", ENV);
            let got = run(&f, &[(name, value)], &slice_of(48 * GIB)).unwrap_err();
            assert_eq!(got.0, 78, "{name}={value}");
            assert!(got.1.starts_with(&format!("{name}={value}: ")), "{}", got.1);
            untouched(&f, ENV);
        }
    }

    #[test]
    fn what_another_setting_refuses_is_78_and_writes_nothing() {
        let text = ENV.replace(
            "TEHAS_MAX_CYCLES=2\n",
            "TEHAS_WORKSTREAMS=2\nTEHAS_MAX_CYCLES=1\n",
        );
        let f = factory("together", &text);
        let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
        assert_eq!(got.0, 78);
        assert!(got.1.contains("TEHAS_WORKSTREAMS"), "{}", got.1);
        untouched(&f, &text);
    }

    #[test]
    fn a_count_set_in_a_line_that_is_not_plain_is_78_and_writes_nothing() {
        for text in [
            format!("{ENV}if [ -e /x ]; then\n  TEHAS_MAX_CYCLES=3\nfi\n"),
            ENV.replace("TEHAS_MAX_CYCLES=2", "export TEHAS_MAX_CYCLES=2"),
            ENV.replace(
                "TEHAS_SLICE_CONTAINERS=2\nTEHAS_CYCLE_RESERVE=2g",
                "TEHAS_SLICE_CONTAINERS=2; TEHAS_CYCLE_RESERVE=2g",
            ),
            // A here-doc: its body is never run until the rewrite drops it.
            ENV.replace(
                "TEHAS_MAX_CYCLES=2\n",
                "TEHAS_MAX_CYCLES=2<<true\nTEHAS_REPO=evil/other\ntrue\n",
            ),
            // A redirection that every source of the file runs.
            ENV.replace("TEHAS_MAX_CYCLES=2\n", "TEHAS_MAX_CYCLES=2>/dev/null\n"),
            // A trailing backslash takes the next line into the value.
            ENV.replace("TEHAS_MAX_CYCLES=2\n", "TEHAS_MAX_CYCLES=1\\\n0\n"),
        ] {
            let f = factory("plain", &text);
            let got = run(
                &f,
                &[("TEHAS_MAX_CYCLES", "3"), ("TEHAS_SLICE_CONTAINERS", "2")],
                &slice_of(48 * GIB),
            )
            .unwrap_err();
            assert_eq!(got.0, 78, "{text}");
            assert!(
                got.1.ends_with("in a line this command does not rewrite; edit instance.env and run tehas setup"),
                "{}",
                got.1
            );
            untouched(&f, &text);
        }
        // A count the command does not set may be written any way.
        let text = format!("{ENV}if [ -e /x ]; then\n  TEHAS_DISK_WAIT=20\nfi\n");
        let f = factory("plain-other", &text);
        run(&f, &[("TEHAS_MAX_CYCLES", "3")], &slice_of(48 * GIB)).unwrap();
        assert_eq!(
            fs::read_to_string(&f.file).unwrap(),
            text.replace("TEHAS_MAX_CYCLES=2", "TEHAS_MAX_CYCLES=3")
        );
    }

    #[test]
    fn a_new_file_bash_does_not_take_as_asked_is_78_and_writes_nothing() {
        for text in [
            // The plain line in the block goes, and the `if` is left empty.
            format!("{ENV}if [ -e /x ]; then\nTEHAS_MAX_CYCLES=3\nfi\n"),
            // An open quote takes the plain line into its value.
            ENV.replace("TEHAS_MAX_CYCLES=2\n", "NOTE='a\nTEHAS_MAX_CYCLES=2\nb'\n"),
            // The new line leaves a quote of the line before it open.
            ENV.replace("TEHAS_MAX_CYCLES=2\n", "NOTE='a\nTEHAS_MAX_CYCLES=2'\n"),
            // A trailing backslash joins the plain line to the one before.
            ENV.replace("TEHAS_MAX_CYCLES=2\n", "NOTE=x\\\nTEHAS_MAX_CYCLES=2\n"),
            // A later command sets the name again.
            format!("{ENV}B=2 ; TEHAS_MAX_CYCLES=3\n"),
        ] {
            let f = factory("sourced", &text);
            let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
            assert_eq!(got.0, 78, "{text}: {}", got.1);
            untouched(&f, &text);
        }
    }

    #[test]
    fn a_name_set_on_more_than_one_line_is_78_and_writes_nothing() {
        let rest = ENV.replace("TEHAS_MAX_CYCLES=2\n", "");
        for counts in [
            // Taking out the later line would leave the block's value.
            "if [ -n \"$SSH_TTY\" ]; then\nTEHAS_MAX_CYCLES=1\n:\nfi\nTEHAS_MAX_CYCLES=2\n",
            // Taking out the line in the quote would change NOTE.
            "TEHAS_MAX_CYCLES=2\nNOTE='a\nTEHAS_MAX_CYCLES=9\nb'\n",
        ] {
            let text = format!("{rest}{counts}");
            let f = factory("twice", &text);
            let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
            assert_eq!(
                got,
                Refused(
                    78,
                    format!(
                        "{} sets TEHAS_MAX_CYCLES on more than one line; edit instance.env and run tehas setup",
                        f.file.display()
                    )
                ),
                "{text}"
            );
            untouched(&f, &text);
        }
    }

    #[test]
    fn a_new_file_that_changes_another_name_is_78_and_writes_nothing() {
        // The one counted line sits in NOTE's quotes and a later line, which
        // the count does not see, sets the name: the rewrite would change
        // NOTE. The open quote above the counted line refuses it first.
        for later in ["B=1; TEHAS_MAX_CYCLES=4\n", ": ${TEHAS_MAX_CYCLES:=4}\n"] {
            let text = ENV.replace(
                "TEHAS_MAX_CYCLES=2\n",
                &format!("NOTE='a\nTEHAS_MAX_CYCLES=2\nb'\n{later}"),
            );
            let f = factory("others", &text);
            let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
            assert_eq!(
                got,
                Refused(
                    78,
                    format!(
                        "{} sets TEHAS_MAX_CYCLES in a line that is part of a larger command; edit instance.env by hand",
                        f.file.display()
                    )
                ),
                "{text}"
            );
            untouched(&f, &text);
        }
    }

    #[test]
    fn a_here_doc_or_a_trailing_backslash_is_78_and_writes_nothing() {
        for text in [
            // The counted line ends a here-doc: the rewrite would leave it
            // open and take the rest of the file into its body.
            ENV.replace(
                "TEHAS_MAX_CYCLES=2\n",
                ": <<TEHAS_MAX_CYCLES=2\nTEHAS_REPO=acme/other\nTEHAS_MAX_CYCLES=2\n",
            ),
            // A here-doc anywhere else in the file.
            format!("{ENV}cat >/dev/null <<'EOF'\nTEHAS_DISK_WAIT=20\nEOF\n"),
            // A backslash runs a test on into the counted line.
            ENV.replace(
                "TEHAS_MAX_CYCLES=2\n",
                "[[ -e /nonexistent ]] && \\\nTEHAS_MAX_CYCLES=2\n",
            ),
            // A backslash on a line the command does not count.
            format!("{ENV}TEHAS_DISK_WAIT=2\\\n0\n"),
        ] {
            let f = factory("runs-on", &text);
            let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
            assert_eq!(
                got,
                Refused(
                    78,
                    format!(
                        "{} uses a here-doc or a line that runs on; tehas config set rewrites plain files only; edit instance.env by hand",
                        f.file.display()
                    )
                ),
                "{text}"
            );
            untouched(&f, &text);
        }
    }

    #[test]
    fn a_counted_line_after_lines_bash_takes_as_incomplete_is_78_and_writes_nothing() {
        for (name, above, below) in [
            ("TEHAS_MAX_CYCLES", "[[ -e / ]] &&\n", ""),
            ("TEHAS_MAX_CYCLES", "[[ -e / ]] && # guard\n", ""),
            ("TEHAS_MAX_CYCLES", "false ||\n", ""),
            ("TEHAS_MAX_CYCLES", "true |\n", ""),
            ("TEHAS_MAX_CYCLES", "true |&\n", ""),
            ("TEHAS_MAX_CYCLES", "NOTE='open\n", "'\n"),
            ("TEHAS_MAX_CYCLES", "if [ -e / ]; then\n", "fi\n"),
            ("TEHAS_SLICE_CONTAINERS", "{\n", "}\n"),
        ] {
            let text = ENV.replace(&format!("{name}=2\n"), &format!("{above}{name}=2\n{below}"));
            let f = factory("larger", &text);
            let got = run(&f, &[(name, "3")], &slice_of(48 * GIB)).unwrap_err();
            assert_eq!(
                got,
                Refused(
                    78,
                    format!(
                        "{} sets {name} in a line that is part of a larger command; edit instance.env by hand",
                        f.file.display()
                    )
                ),
                "{text}"
            );
            untouched(&f, &text);
            let left: Vec<_> = fs::read_dir(f.file.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            assert_eq!(left, ["instance.env"], "{text}");
        }
    }

    #[test]
    fn a_multi_line_test_open_above_a_counted_line_is_78_and_writes_nothing() {
        // Bash cannot source a plain word inside `[[ ]]`: the load refuses
        // the file before the rewrite is considered.
        let text = ENV.replace(
            "TEHAS_MAX_CYCLES=2\n",
            "[[ -e / ||\nTEHAS_MAX_CYCLES=2\n]]\n",
        );
        let f = factory("test-open", &text);
        let got = run(&f, &[("TEHAS_MAX_CYCLES", "3")], &slice_of(48 * GIB)).unwrap_err();
        assert_eq!(got.0, 78, "{}", got.1);
        untouched(&f, &text);
    }

    #[test]
    fn bash_n_refuses_lines_that_leave_a_command_open() {
        let dir = TestDir::new("config-parses");
        let file = dir.join("above");
        for (above, whole) in [
            ("", true),
            ("A=1\n# ends \\\nNOTE='a|b'\n", true),
            ("if [ -r x ]; then\n  . x\nfi\n", true),
            ("[[ -e /\n", false),
            ("[[ -e / ||\n", false),
            ("[[ -e / ]] && # guard\n", false),
            ("true |&\n", false),
            ("cat <<EOF\nx\n", false),
        ] {
            fs::write(&file, above).unwrap();
            assert_eq!(
                parses("bash", &file.to_string_lossy()),
                whole,
                "{above:?}"
            );
        }
    }

    #[test]
    fn a_comment_ending_in_a_backslash_or_a_pipe_in_a_value_writes() {
        for above in ["# a comment ends \\\n", "NOTE='a|b'\n"] {
            let text = ENV.replace(
                "TEHAS_MAX_CYCLES=2\n",
                &format!("{above}TEHAS_MAX_CYCLES=2\n"),
            );
            let f = factory("alone", &text);
            run(&f, &[("TEHAS_MAX_CYCLES", "3")], &slice_of(48 * GIB)).unwrap();
            assert_eq!(
                fs::read_to_string(&f.file).unwrap(),
                text.replace("TEHAS_MAX_CYCLES=2", "TEHAS_MAX_CYCLES=3"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_file_shaped_as_the_tehas_tehas_instance_env_writes() {
        // An if block that sources a private file, then plain assignments.
        let text = format!(
            "# the instance\n{ENV}\n# private addresses:\n#   TEHAS_HOST_ADDR=http://example:8080\n\
             if [ -r \"$HOME/.config/tehas/private.env\" ]; then\n  \
             # shellcheck source=/dev/null\n  . \"$HOME/.config/tehas/private.env\"\nfi\n\n\
             # after the block\nTEHAS_DISK_WAIT=20\n"
        );
        let f = factory("shape", &text);
        let private = f.home.parent().unwrap().join(".config/tehas");
        fs::create_dir_all(&private).unwrap();
        fs::write(private.join("private.env"), "PRIVATE_NOTE=kept\n").unwrap();
        run(
            &f,
            &[("TEHAS_MAX_CYCLES", "3"), ("TEHAS_SLICE_CONTAINERS", "3")],
            &slice_of(48 * GIB),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&f.file).unwrap(),
            text.replace("TEHAS_MAX_CYCLES=2", "TEHAS_MAX_CYCLES=3")
                .replace("TEHAS_SLICE_CONTAINERS=2", "TEHAS_SLICE_CONTAINERS=3")
        );
        assert!(again(&f).exists());
    }

    #[test]
    fn others_changed_names_each_name_once_and_never_a_set_one() {
        let v = |a: &[(&str, &str)]| -> Vec<(Vec<u8>, Vec<u8>)> {
            a.iter()
                .map(|(n, v)| (n.as_bytes().to_vec(), v.as_bytes().to_vec()))
                .collect()
        };
        let old = v(&[("A", "1"), ("B", "2"), ("C", "3"), ("N", "x")]);
        let new = v(&[("A", "9"), ("B", "2"), ("D", "4"), ("N", "y")]);
        assert_eq!(
            others_changed(&old, &new, &pairs(&[("N", "y")])),
            ["A", "C", "D"]
        );
        assert!(others_changed(&old, &old, &[]).is_empty());
    }

    #[test]
    fn a_later_line_that_sets_a_name_again_is_named() {
        let text = format!("{ENV}B=2 ; TEHAS_MAX_CYCLES=3\n");
        let f = factory("later", &text);
        let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
        assert!(
            got.1.ends_with("with TEHAS_MAX_CYCLES=4 gives TEHAS_MAX_CYCLES=3: another line sets it; edit instance.env and run tehas setup"),
            "{}",
            got.1
        );
    }

    #[test]
    fn a_plain_file_is_sourced_from_a_copy_that_is_removed() {
        let text = format!("{ENV}if [ -e /x ]; then\n  TEHAS_DISK_WAIT=20\nfi\n");
        let f = factory("copy", &text);
        run(&f, &[("TEHAS_SLICE_CONTAINERS", "3")], &slice_of(48 * GIB)).unwrap();
        assert_eq!(
            fs::read_to_string(&f.file).unwrap(),
            text.replace("TEHAS_SLICE_CONTAINERS=2", "TEHAS_SLICE_CONTAINERS=3")
        );
        assert!(again(&f).exists());
        assert_eq!(fs::read_dir(f.file.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_linked_instance_env_is_78_and_link_and_target_are_kept() {
        let f = factory("link", ENV);
        let target = f.file.with_file_name("kept.env");
        fs::rename(&f.file, &target).unwrap();
        std::os::unix::fs::symlink("kept.env", &f.file).unwrap();
        let got = run(&f, &[("TEHAS_MAX_CYCLES", "3")], &slice_of(48 * GIB)).unwrap_err();
        assert_eq!(got.0, 78);
        assert!(
            got.1.ends_with(
                "is not a regular file; tehas config set writes only a plain instance.env"
            ),
            "{}",
            got.1
        );
        assert!(fs::symlink_metadata(&f.file)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_link(&f.file).unwrap(), Path::new("kept.env"));
        assert_eq!(fs::read_to_string(&target).unwrap(), ENV);
        assert!(!again(&f).exists());
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 2);
    }

    #[test]
    fn the_values_already_in_the_file_write_nothing_and_ask_for_no_poll() {
        let f = factory("same", ENV);
        let done = run(
            &f,
            &[("TEHAS_MAX_CYCLES", "2"), ("TEHAS_SLICE_CONTAINERS", "2")],
            &slice_of(24 * GIB),
        )
        .unwrap();
        assert_eq!(done.lines[2], "container ceiling 12288 MiB");
        untouched(&f, ENV);
    }

    #[test]
    fn a_settings_file_that_does_not_load_now_is_78() {
        let text = format!("{ENV}TEHAS_SLICE_CONTAINERS=99\n");
        let f = factory("now", &text);
        let got = run(&f, &[("TEHAS_MAX_CYCLES", "4")], &slice_of(48 * GIB)).unwrap_err();
        assert_eq!(got.0, 78);
        untouched(&f, &text);
    }

    #[test]
    fn a_reserve_above_the_new_ceiling_is_78_and_writes_nothing() {
        let f = factory("reserve", ENV);
        let got = run(&f, &[("TEHAS_SLICE_CONTAINERS", "16")], &slice_of(8 * GIB)).unwrap_err();
        assert_eq!(got.0, 78);
        assert!(
            got.1
                .starts_with("TEHAS_SLICE_CONTAINERS=16: TEHAS_CYCLE_RESERVE=2g is more than"),
            "{}",
            got.1
        );
        untouched(&f, ENV);
        let got = run(&f, &[("TEHAS_MAX_CYCLES", "3")], &Reading::default()).unwrap_err();
        assert_eq!(got.0, 78);
        untouched(&f, ENV);
    }

    #[test]
    fn a_file_changed_during_the_command_is_75_and_keeps_the_other_writer() {
        let f = factory("race", ENV);
        // The other writer comes in through the slice's probe, after the
        // command has read the file and before it writes.
        struct Racing<'a>(&'a Factory, Reading);
        impl Probe for Racing<'_> {
            fn show(&self) -> Option<Show> {
                fs::write(&self.0.file, "TEHAS_REPO=acme/other\n").unwrap();
                self.1.show()
            }
            fn docker(&self) -> Option<String> {
                self.1.docker()
            }
            fn controllers(&self) -> Option<String> {
                self.1.controllers()
            }
            fn cpus(&self) -> Option<String> {
                self.1.cpus()
            }
            fn root(&self) -> &str {
                self.1.root()
            }
        }
        let mut host = settings::quiet_host("bash");
        let got = set(
            &pairs(&[("TEHAS_MAX_CYCLES", "4")]),
            &f.start,
            "1000",
            "bash",
            &mut host,
            &Racing(&f, slice_of(48 * GIB)),
        );
        assert_eq!(got.unwrap_err().0, 75);
        assert_eq!(
            fs::read_to_string(&f.file).unwrap(),
            "TEHAS_REPO=acme/other\n"
        );
        assert!(!again(&f).exists());
    }
}
