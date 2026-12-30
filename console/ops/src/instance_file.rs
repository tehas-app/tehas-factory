//! Changes a few settings in the instance.env of a running factory, every
//! other line as it was. `tehas config set` says at its head what is checked
//! before the write (its steps 2 to 5 and 8) and why. `tehas setup` writes
//! the file by a road of its own.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tehas_core::env_file;
use tehas_core::exit;
use tehas_core::file::{fresh, write_atomic, Temp};
use tehas_core::kept;
use tehas_core::settings::load::{self, Host, Sourced, Vars};
use tehas_core::settings::rules;

/// A status and the line that says why nothing was written.
#[derive(Debug, PartialEq)]
pub struct Refused(pub u8, pub String);

/// Whether `bash -n` takes `file` as complete commands: status 0 and
/// nothing on standard error, where bash warns of a here-doc the file ends
/// in. The file is parsed, not run, with no environment.
pub fn parses(bash: &str, file: &str) -> bool {
    Command::new(bash)
        .args(["-n", file])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .is_ok_and(|done| done.status.success() && done.stderr.is_empty())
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

/// A setting's name and its new value, or None to take its line out.
pub type Change = (String, Option<String>);

/// The names other than those of `set` that the source of the old file and
/// that of the new one export with other values, or one exports and the
/// other not. Names only: a value may be a token.
pub fn others_changed(
    old: &[(Vec<u8>, Vec<u8>)],
    new: &[(Vec<u8>, Vec<u8>)],
    set: &[Change],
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

/// A new instance.env that passed every check and is not written yet.
pub struct Edit {
    file: String,
    before: Vec<u8>,
    after: String,
    /// The settings in force, and those the new file gives.
    pub now: Vars,
    pub next: Vars,
}

/// The line that gives `name` the value: one of blanks stands in quotes.
pub fn line(name: &str, value: &str) -> String {
    let quote = if value.contains([' ', '\t']) { "'" } else { "" };
    format!("{name}={quote}{value}{quote}")
}

/// The `changes` as a person is told of them, a line each.
pub fn shown(changes: &[Change]) -> Vec<String> {
    let of = changes.iter().map(|(name, value)| match value {
        Some(value) => format!("  {}", line(name, value)),
        None => format!("  the line of {name} is taken out"),
    });
    of.collect()
}

/// The file with `pairs` set in it, from the environment `start`, or why
/// not. `who` is the command a refusal names.
pub fn checked(
    who: &str,
    pairs: &[Change],
    start: &Vars,
    uid: &str,
    bash: &str,
    host: &mut dyn Host,
) -> Result<Edit, Refused> {
    let refused = |line: String| Refused(exit::SETTINGS, line);
    let mut now = start.clone();
    let file = load::instance_dir(&now, host)
        .file(kept::INSTANCE_ENV)
        .display()
        .to_string();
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
            "{file} is not a regular file; {who} writes only a plain instance.env"
        )));
    }
    let before = fs::read(&file).map_err(|e| Refused(exit::FAILED, format!("{file}: {e}")))?;
    let Ok(text) = String::from_utf8(before.clone()) else {
        return Err(refused(format!("{file} is not UTF-8 text")));
    };
    for (name, value) in pairs {
        if let Some(value) = value {
            rules::check(name, value)
                .map_err(|why| refused(tehas_core::settings::invalid(name, &why)))?;
        }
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
            "{file} uses a here-doc or a line that runs on; {who} rewrites plain files only; edit instance.env by hand"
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
    let after = pairs.iter().fold(text, |text, (name, value)| match value {
        Some(value) => env_file::with_line(&text, name, &line(name, value)),
        None => env_file::without(&text, name),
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
        let got = candidate.yielded.iter().find(|(n, _)| n == name.as_bytes());
        let got = got.map(|(_, v)| String::from_utf8_lossy(v));
        let want = value.as_deref();
        // A value of nothing and no value are one to every reader.
        if got.as_deref().unwrap_or_default() != want.unwrap_or_default() {
            return Err(refused(format!(
                "{file} with {} gives {}: another line sets it; edit instance.env and run tehas setup",
                want.map_or(format!("no line of {name}"), |v| tehas_core::settings::named(name, v)),
                tehas_core::settings::named(name, &got.unwrap_or_default())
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
    Ok(Edit {
        file,
        before,
        after,
        now,
        next,
    })
}

impl Edit {
    /// Writes the new file, and says whether there was anything to write.
    /// A file that changed since it was read is left as it is.
    pub fn write(&self) -> Result<bool, Refused> {
        let (file, after) = (&self.file, self.after.as_bytes());
        if after == self.before {
            return Ok(false);
        }
        if fs::read(file).ok().as_deref() != Some(&self.before[..]) {
            return Err(Refused(
                exit::config::LATER,
                format!("{file} changed while this command ran; nothing is written, run it again"),
            ));
        }
        write_atomic(Path::new(file), after, 0o600, &Temp::Unique)
            .map_err(|e| Refused(exit::FAILED, format!("could not write {file}: {e}")))?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;
    use tehas_core::testdir::TestDir;

    const PLUGINS: &str = "TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_APP_ID=1\n# kept\nTEHAS_PLUGIN=on\nTEHAS_PLUGINS='a=https://github.com/acme/a@0123456789abcdef0123456789abcdef01234567 b=https://github.com/acme/b@89abcdef0123456789abcdef0123456789abcdef'\nTEHAS_PLUGIN_GRANTS_A='0123456789abcdef0123456789abcdef01234567 product'\nTEHAS_PLUGINS_OFF=a\n";

    fn edit(text: &str, pairs: &[(&str, Option<&str>)]) -> (TestDir, Result<Edit, Refused>) {
        let d = TestDir::new("instance-file");
        let at = d.join("instance");
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join("instance.env"), text).unwrap();
        let mut start = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        start.set("HOME", d.join("home").to_string_lossy().as_bytes());
        start.set("TEHAS_INSTANCE_DIR", at.to_string_lossy().as_bytes());
        let pairs: Vec<Change> = pairs
            .iter()
            .map(|(n, v)| (n.to_string(), v.map(str::to_string)))
            .collect();
        let mut host = settings::quiet_host("bash");
        let got = checked("test", &pairs, &start, "1000", "bash", &mut host);
        (d, got)
    }

    #[test]
    fn a_line_is_taken_out_and_a_value_of_blanks_is_quoted() {
        let b = "b=https://github.com/acme/b@89abcdef0123456789abcdef0123456789abcdef";
        let (d, got) = edit(
            PLUGINS,
            &[
                ("TEHAS_PLUGINS", Some(b)),
                ("TEHAS_PLUGIN_GRANTS_A", None),
                (
                    "TEHAS_PLUGIN_GRANTS_B",
                    Some("89abcdef0123456789abcdef0123456789abcdef product model:1000"),
                ),
                ("TEHAS_PLUGINS_OFF", None),
            ],
        );
        let got = got.map_err(|e| e.1).unwrap();
        assert_eq!(got.next.text("TEHAS_PLUGINS"), b);
        assert_eq!(got.write(), Ok(true));
        assert_eq!(
            fs::read_to_string(d.join("instance/instance.env")).unwrap(),
            format!("TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_APP_ID=1\n# kept\nTEHAS_PLUGIN=on\nTEHAS_PLUGINS={b}\nTEHAS_PLUGIN_GRANTS_B='89abcdef0123456789abcdef0123456789abcdef product model:1000'\n")
        );
    }

    #[test]
    fn a_line_that_another_one_sets_again_is_not_taken_out() {
        let text = format!("{PLUGINS}true; TEHAS_PLUGINS_OFF=b\n");
        let (_d, got) = edit(&text, &[("TEHAS_PLUGINS_OFF", None)]);
        let Err(Refused(rc, why)) = got else {
            panic!("it was taken")
        };
        assert_eq!(rc, exit::SETTINGS);
        assert!(why.contains("another line sets it"), "{why}");
    }

    #[test]
    fn what_the_settings_refuse_together_is_not_written() {
        // A plugin off that is not pinned.
        let (_d, got) = edit(PLUGINS, &[("TEHAS_PLUGINS", None)]);
        assert!(got.is_err_and(|e| e.0 == exit::SETTINGS));
    }
}
