//! What a plugin kept for itself, deleted once `tehas plugin remove` took the
//! plugin away. Those files are the operator's, whose folder no other user
//! can open, so it is asked over its door.
//!
//! The operator may be stopped, of another version, or busy with a run of
//! the plugin. So the ask is first written down, in `state/plugin-forget`,
//! one `<name> <address>` a line, and its line goes only when the operator
//! has said that nothing is left. Each `tehas update` asks again for the
//! lines that stand: a remove that was stopped halfway, or met no operator,
//! is not the last chance.

use std::io;
use std::path::Path;
use std::time::Duration;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_core::plugin::door::{self, Ended, Stopped};
use tehas_core::plugin::{is_name, repo_spelling, supervise};

/// The longest a person waits for the operator to delete the files.
const WAIT: Duration = Duration::from_secs(30);

/// What became of one ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forgot {
    /// The operator says that nothing is left.
    Gone,
    /// No operator ever ran here for the instance, so nothing was kept.
    NoOperator,
    /// The operator does not answer at all.
    Down,
    /// It is there, and the files may be too: why, for a person.
    Kept(String),
}

/// The ask for a plugin's name and its repository's address.
pub type Ask<'a> = &'a dyn Fn(&str, &str) -> Forgot;

/// The ask of the operator of the instance directory `instance`.
pub fn at_door(instance: &Path, name: &str, url: &str) -> Forgot {
    // The folder the unit runs programs from, whatever TEHAS_HOME is.
    let home = std::env::var_os("HOME").unwrap_or_default();
    let host = Host {
        records: Path::new(supervise::RECORDS),
        var: Path::new(supervise::VAR),
        libexec: &Path::new(&home).join("tehas/libexec"),
    };
    at(&host, instance, name, url)
}

/// Where a host has the instances' records and directories, and the programs
/// that the units run.
struct Host<'a> {
    records: &'a Path,
    var: &'a Path,
    libexec: &'a Path,
}

fn at(host: &Host, instance: &Path, name: &str, url: &str) -> Forgot {
    let Host {
        records,
        var,
        libexec,
    } = *host;
    // Its socket may listen with no program behind it, and never answer.
    if !supervise::operator_was_here(records, var, libexec, instance) {
        return Forgot::NoOperator;
    }
    match supervise::door_socket(records, var, instance) {
        Some(sock) => over(&sock, name, url),
        None => Forgot::NoOperator,
    }
}

/// The ask over the door at `sock`.
fn over(sock: &Path, name: &str, url: &str) -> Forgot {
    let f = door::Forget {
        key: u64::from(std::process::id()),
        id: 1,
        plugin: name.to_string(),
        repo: url.to_string(),
    };
    let asked = door::connect(sock).and_then(|mut s| door::forget(&mut s, &f, WAIT));
    Forgot::Kept(match asked {
        Ok(()) => return Forgot::Gone,
        Err(Stopped::Down) => return Forgot::Down,
        Err(Stopped::Ended(Ended::Full)) => "a run of it is not over".to_string(),
        Err(Stopped::Ended(Ended::Failed(why))) => {
            format!("the operator could not delete all of it: {why}")
        }
        // The one refusal an operator from before this ask gives it.
        Err(Stopped::Refused(_)) => {
            "the operator that runs here does not know the ask: it is of another version"
                .to_string()
        }
        Err(Stopped::Peer(why)) => format!("the operator refused to be asked: {why}"),
        Err(Stopped::Ended(Ended::Trapped(_)) | Stopped::Crashed | Stopped::Late) => {
            "the operator gave no answer".to_string()
        }
    })
}

/// The file of the lines, as a person is told of it.
const FILE: &str = State::PluginForget.relative();

/// The lines that stand. One that is no name and address is passed over, and
/// goes with the next write.
fn owed(home: &Path) -> io::Result<Vec<(String, String)>> {
    let text = match std::fs::read_to_string(Home::new(home).state(State::PluginForget)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let pair = |l: &str| {
        let (name, url) = l.split_once(' ')?;
        (is_name(name) && repo_spelling(url).is_some()).then(|| (name.to_string(), url.to_string()))
    };
    Ok(text.lines().filter_map(pair).collect())
}

fn write(home: &Path, lines: &[(String, String)]) -> io::Result<()> {
    let at = Home::new(home).state(State::PluginForget);
    if lines.is_empty() {
        return match std::fs::remove_file(at) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text: String = lines.iter().map(|(n, u)| format!("{n} {u}\n")).collect();
    write_atomic(&at, text.as_bytes(), 0o600, &Temp::Unique)
}

/// Writes down that what `name` of `url` kept has to go. The caller holds the
/// update's lock, as for each of these. Err is told with the file's name.
pub fn owe(home: &Path, name: &str, url: &str) -> Result<(), String> {
    let told = |e: io::Error| format!("{FILE}: {e}");
    let mut lines = owed(home).map_err(told)?;
    let line = (name.to_string(), url.to_string());
    if !lines.contains(&line) {
        lines.push(line);
    }
    write(home, &lines).map_err(told)
}

/// Takes the line of [`owe`] back: it is done, or the plugin stays.
pub fn settled(home: &Path, name: &str, url: &str) -> io::Result<()> {
    let mut lines = owed(home)?;
    lines.retain(|(n, u)| (n.as_str(), u.as_str()) != (name, url));
    write(home, &lines)
}

/// Asks once more for each line that stands. What it says is for the person
/// who runs the update: nothing of an operator that is not there, since a
/// host may have none for long.
///
/// A plugin that is `there` again, by its name and its address, may have
/// written since: its files are its own once more, and its line goes unasked.
pub fn again(home: &Path, there: &dyn Fn(&str, &str) -> bool, ask: Ask) -> Vec<String> {
    let lines = match owed(home) {
        Ok(lines) => lines,
        Err(e) => return vec![format!("plugins: {FILE} cannot be read: {e}")],
    };
    let mut said = Vec::new();
    let mut left = Vec::new();
    for (name, url) in lines {
        if there(&name, &url) {
            said.push(format!(
                "plugin {name}: it is in the settings again, so what it kept on this host stays"
            ));
            continue;
        }
        match ask(&name, &url) {
            Forgot::Gone => said.push(format!(
                "plugin {name}: what it kept on this host is deleted, as it was removed"
            )),
            Forgot::Kept(why) => {
                said.push(format!(
                    "plugin {name}: removed, and what it kept on this host is not deleted yet: {why}"
                ));
                left.push((name, url));
            }
            Forgot::Down | Forgot::NoOperator => left.push((name, url)),
        }
    }
    if let Err(e) = write(home, &left) {
        said.push(format!("plugins: {FILE}: {e}"));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use tehas_core::testdir::TestDir;

    const URL: &str = "https://github.com/acme/a";

    fn lines(home: &Path) -> String {
        std::fs::read_to_string(Home::new(home).state(State::PluginForget)).unwrap_or_default()
    }

    /// A line stands until the operator says that nothing is left, whatever
    /// else it says, and one plugin's line is not another's.
    #[test]
    fn a_line_goes_only_when_the_operator_says_gone() {
        let d = TestDir::new("plugin-forget");
        owe(&d, "a", URL).unwrap();
        owe(&d, "a", URL).unwrap();
        owe(&d, "b", URL).unwrap();
        let both = format!("a {URL}\nb {URL}\n");
        assert_eq!(lines(&d), both);
        let gone = |_: &str, _: &str| false;
        for no in [Forgot::Down, Forgot::NoOperator] {
            assert_eq!(again(&d, &gone, &|_, _| no.clone()), Vec::<String>::new());
            assert_eq!(lines(&d), both, "{no:?}");
        }
        let said = again(&d, &gone, &|n, _| match n {
            "a" => Forgot::Gone,
            _ => Forgot::Kept("a run of it is not over".to_string()),
        });
        assert_eq!(
            said,
            [
                "plugin a: what it kept on this host is deleted, as it was removed",
                "plugin b: removed, and what it kept on this host is not deleted yet: a run of it is not over"
            ]
        );
        assert_eq!(lines(&d), format!("b {URL}\n"));
        settled(&d, "b", "https://github.com/acme/other").unwrap();
        assert_eq!(lines(&d), format!("b {URL}\n"));
        settled(&d, "b", URL).unwrap();
        assert!(!Home::new(&*d).state(State::PluginForget).exists());
    }

    /// A host whose plugins run made the units and no operator's program ever
    /// came has nothing to delete. An operator that is stopped, or was taken
    /// away after it had run, may have: that is told as before.
    #[test]
    fn an_operator_that_never_ran_is_not_one_that_is_down() {
        use std::fs;
        // Short names: a socket's path has 107 bytes at most.
        let d = TestDir::new("pf");
        let (records, var, libexec) = (d.join("records"), d.join("v"), d.join("libexec"));
        let instance = d.join("inst");
        let op = var.join("0a1b2c3d/op");
        for dir in [&records, &libexec, &op, &var.join("0a1b2c3d/door")] {
            fs::create_dir_all(dir).unwrap();
        }
        let host = Host {
            records: &records,
            var: &var,
            libexec: &libexec,
        };
        let asked = || at(&host, &instance, "a", URL);
        assert_eq!(asked(), Forgot::NoOperator, "no record names the instance");
        fs::write(
            records.join("0a1b2c3d"),
            format!("{}\n", instance.display()),
        )
        .unwrap();
        assert_eq!(asked(), Forgot::NoOperator, "the units alone");
        // The socket listens with nothing behind it: nobody waits for it.
        let sock = var.join("0a1b2c3d/door/op.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        assert_eq!(asked(), Forgot::NoOperator, "a socket alone");
        drop(listener);
        fs::remove_file(&sock).unwrap();

        // Installed and down, also where the program cannot be run.
        let program = libexec.join("tehas-operator");
        fs::write(&program, "").unwrap();
        assert_eq!(asked(), Forgot::Down, "the program stands");
        fs::remove_file(&program).unwrap();
        assert_eq!(asked(), Forgot::NoOperator);

        // It ran once and is gone, with what it made and without.
        std::thread::sleep(Duration::from_millis(50));
        fs::create_dir(op.join("kept")).unwrap();
        assert_eq!(asked(), Forgot::Down, "it left files");
        fs::remove_dir(op.join("kept")).unwrap();
        assert_eq!(asked(), Forgot::Down, "it had files");

        // What cannot be looked at is no proof.
        fs::remove_dir_all(&op).unwrap();
        assert_eq!(asked(), Forgot::NoOperator, "no directory of its own");
        std::os::unix::fs::symlink(&op, &op).unwrap();
        assert_eq!(asked(), Forgot::Down, "a directory that does not read");
    }

    /// What each end of the ask is told as. Only the operator's own word, an
    /// answer with no bytes at this ask's key, is "gone".
    #[test]
    fn only_the_operators_word_reads_as_gone() {
        let d = TestDir::new("plugin-forget-door");
        let sock = d.join("op.sock");
        assert_eq!(over(&sock, "a", URL), Forgot::Down);
        let listener = UnixListener::bind(&sock).unwrap();
        let answered = |answer: Option<door::Answer>, own_key: bool| {
            std::thread::scope(|s| {
                s.spawn(|| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let (kind, key, id, len) = door::read_head(&mut stream).ok().unwrap();
                    assert_eq!(kind, door::KIND_FORGET);
                    let mut body = vec![0u8; len];
                    stream.read_exact(&mut body).unwrap();
                    let f = door::Forget::decode(key, id, &body).unwrap();
                    assert_eq!((f.plugin.as_str(), f.repo.as_str()), ("a", URL));
                    let (key, id) = if own_key { (key, id) } else { (0, 0) };
                    if let Some(answer) = answer {
                        stream.write_all(&answer.encode(key, id).unwrap()).unwrap();
                    }
                });
                over(&sock, "a", URL)
            })
        };
        let gone = || door::Answer::Returned(Vec::new());
        assert_eq!(answered(Some(gone()), true), Forgot::Gone);
        let kept = [
            (None, true, "gave no answer"),
            (Some(gone()), false, "gave no answer"),
            (
                Some(door::Answer::Returned(b"x".to_vec())),
                true,
                "gave no answer",
            ),
            (Some(door::Answer::Full), true, "a run of it is not over"),
            (
                Some(door::Answer::Failed("no room".into())),
                true,
                "no room",
            ),
            (
                Some(door::Answer::Refused(door::DOOR_REFUSALS[0])),
                false,
                "of another version",
            ),
            (
                Some(door::Answer::Peer(door::REFUSALS[1])),
                false,
                "not the instance's login user",
            ),
        ];
        for (answer, own_key, says) in kept {
            match answered(answer.clone(), own_key) {
                Forgot::Kept(why) => assert!(why.contains(says), "{answer:?}: {why}"),
                other => panic!("{answer:?} read as {other:?}"),
            }
        }
    }
}
