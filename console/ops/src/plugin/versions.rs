//! The versions the plugins are pinned at (tehas-app/tehas-factory#5803):
//! each tag asked of its repository, and what the answers came to kept in
//! `~/tehas/plugins/<name>/versions.json`. The rules are core's, in
//! [`version_pin`](tehas_core::plugin::version_pin).

use super::exec::{Cmd, Done, Exec, Git};
use super::prepare::dir;
use std::fs;
use std::path::Path;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::plugin::fetch;
use tehas_core::plugin::version_pin::{answer, Record, Tag};

const VERSIONS: &str = "versions.json";

/// The exit of `timeout` when the time ran out.
const TIMED_OUT: i32 = 124;

/// What the host keeps of a plugin's versions. A file that is not there, or
/// that does not read, confirms nothing.
pub fn read(home: &Path, name: &str) -> Record {
    fs::read_to_string(dir(home, name).join(VERSIONS))
        .map(|text| Record::read(&text))
        .unwrap_or_default()
}

/// `versions.json` written whole, by rename.
pub fn write(home: &Path, name: &str, record: &Record) -> std::io::Result<()> {
    let d = dir(home, name);
    fs::create_dir_all(&d)?;
    let text = format!("{}\n", record.json());
    write_atomic(&d.join(VERSIONS), text.as_bytes(), 0o644, &Temp::Unique)
}

/// What each tag names, `asked` being the addresses with their tags: all
/// asked side by side, as nobody.
pub fn ask(x: &mut dyn Exec, asked: &[(&str, &str)]) -> Vec<Tag> {
    let cmds: Vec<Cmd> = asked
        .iter()
        .map(|(url, tag)| Cmd {
            git: Git::Stranger,
            ..Cmd::new("timeout", fetch::tag(url, tag))
        })
        .collect();
    x.run_all(&cmds)
        .iter()
        .zip(asked)
        .map(|(done, (_, tag))| told(done, tag))
        .collect()
}

/// One question's end. Only what git ended well is an answer.
fn told(done: &Done, tag: &str) -> Tag {
    match done.exit {
        Some(0) => answer(&done.text(), tag),
        Some(TIMED_OUT) => Tag::Silent(format!("nothing came in {} seconds", fetch::TAG_LIMIT)),
        _ => Tag::Silent(super::quoted(&done.err)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::exec::fake::{exited, Fake};
    use super::*;
    use tehas_core::testdir::TestDir;

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const URL: &str = "https://h.example/";

    #[test]
    fn each_tag_is_asked_and_answered_in_its_place() {
        let mut x = Fake::default();
        let line = format!("{A}\trefs/tags/v1.2.0\n");
        for (what, done) in [
            ("example/a ", exited(0, &line, "")),
            ("example/b ", exited(0, "", "")),
            ("example/c ", exited(124, &line, "")),
            (
                "example/d ",
                exited(128, &line, "fatal: \u{1b}[2J could not read Username"),
            ),
        ] {
            x.rules.push((what.to_string(), done, None));
        }
        let urls = ["a", "b", "c", "d"].map(|n| format!("{URL}{n}"));
        let asked: Vec<_> = urls.iter().map(|u| (u.as_str(), "v1.2.0")).collect();
        let got = ask(&mut x, &asked);
        assert_eq!(got[0], Tag::At(A.to_string()));
        assert_eq!(got[1], Tag::Gone);
        assert_eq!(got[2], Tag::Silent("nothing came in 10 seconds".into()));
        // A list that git did not end well is no answer, and its words show
        // no control character.
        let Tag::Silent(why) = &got[3] else {
            panic!("{:?}", got[3]);
        };
        assert!(why.contains("could not read Username"), "{why}");
        assert!(!why.contains('\u{1b}'), "{why}");
        assert_eq!(x.ran.len(), 4);
        assert!(x.ran[0].starts_with("timeout 10 git "), "{}", x.ran[0]);
    }

    #[test]
    fn a_record_is_kept_and_a_broken_one_confirms_nothing() {
        let d = TestDir::new("plugin-versions");
        assert_eq!(read(d.path(), "demo"), Record::default());
        let mut r = Record::default();
        r.keep(URL, "v1.2.0", &Tag::At(A.to_string()), 10);
        write(d.path(), "demo", &r).unwrap();
        assert_eq!(read(d.path(), "demo"), r);
        fs::write(dir(d.path(), "demo").join(VERSIONS), "{").unwrap();
        assert_eq!(read(d.path(), "demo"), Record::default());
    }
}
