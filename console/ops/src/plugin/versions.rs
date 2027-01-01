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
use tehas_core::plugin::version_pin::{answer, decide, Record, Tag};
use tehas_core::plugin::Pinned;

const VERSIONS: &str = "versions.json";

/// The exit of `timeout` when the time ran out.
pub(super) const TIMED_OUT: i32 = 124;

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

/// The record kept, when it says something new. When the new one of an
/// answer cannot be written, the old one is taken away: at a later silence
/// it would still confirm what the answer said no to. A silence says no to
/// nothing.
fn keep(
    home: &Path,
    name: &str,
    was: &Record,
    record: &Record,
    answered: bool,
) -> Result<(), String> {
    if record == was {
        return Ok(());
    }
    write(home, name, record).map_err(|e| {
        let why = format!("versions.json could not be written: {e}");
        if !answered {
            return why;
        }
        match fs::remove_file(dir(home, name).join(VERSIONS)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                format!("{why}, and the old one stays: {e}")
            }
            _ => why,
        }
    })
}

/// What each tag names, `asked` being the addresses with their tags: all
/// asked side by side, with no account of the host's own.
pub fn ask(x: &mut dyn Exec, asked: &[(&str, &str)]) -> Vec<Tag> {
    let cmds: Vec<Cmd> = asked
        .iter()
        .map(|(url, tag)| Cmd {
            git: Git::Stranger,
            asks: Some(url.to_string()),
            ..Cmd::new("timeout", fetch::tag(url, tag))
        })
        .collect();
    x.run_all(&cmds)
        .iter()
        .zip(asked)
        .map(|(done, (_, tag))| told(done, tag))
        .collect()
}

/// What a version pin came to once its repository was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    pub name: String,
    /// The tag, with its `v`.
    pub version: String,
    /// Ok: the tag stands at the granted commit, with what a person is told
    /// of it. Err: why the plugin is refused.
    pub tag: Result<Option<String>, String>,
}

/// Each version pin of `pinned` that names a commit to run, its tag asked at
/// `now` and the answer kept. An answer that cannot be kept refuses: a later
/// silence would bring back what it said no to.
pub fn settle<'a>(
    x: &mut dyn Exec,
    home: &Path,
    pinned: impl Iterator<Item = &'a Pinned>,
    now: i64,
) -> Vec<Settled> {
    let at: Vec<_> = pinned
        .filter_map(|p| Some((p.version()?, p.pin.as_ref()?)))
        .collect();
    let asked: Vec<_> = at.iter().map(|(v, pin)| (pin.url.as_str(), *v)).collect();
    let tags = ask(x, &asked);
    at.iter()
        .zip(tags)
        .map(|((version, pin), tag)| {
            let was = read(home, &pin.name);
            let mut record = was.clone();
            let of = (pin.name.as_str(), pin.url.as_str(), *version);
            let answered = !matches!(tag, Tag::Silent(_));
            let tag = decide(&mut record, of, &pin.commit, &tag, now);
            let tag = match keep(home, &pin.name, &was, &record, answered) {
                Ok(()) => tag,
                Err(why) if answered => Err(why),
                Err(why) => tag.map(|note| Some(format!("{}; {why}", note.unwrap_or_default()))),
            };
            Settled {
                name: pin.name.clone(),
                version: version.to_string(),
                tag,
            }
        })
        .collect()
}

/// Keep that the tag `version` names `commit`, as its repository just said in
/// a list of its releases: an update that meets a silent one goes by it.
pub fn remember(
    home: &Path,
    (name, url, version): (&str, &str, &str),
    commit: &str,
    now: i64,
) -> Result<(), String> {
    let was = read(home, name);
    let mut record = was.clone();
    record.keep(url, version, &Tag::At(commit.to_string()), now);
    keep(home, name, &was, &record, true).map_err(|why| format!("{name}: {why}"))
}

/// The commit the tag `version` names now, for a person who reviews it: the
/// answer is kept as an update's is, and without one there is nothing to
/// review.
pub fn named(
    x: &mut dyn Exec,
    home: &Path,
    (name, url, version): (&str, &str, &str),
    now: i64,
) -> Result<String, String> {
    let tag = ask(x, &[(url, version)]).pop();
    let tag = tag.unwrap_or_else(|| Tag::Silent("nothing was asked".to_string()));
    let was = read(home, name);
    let mut record = was.clone();
    record.keep(url, version, &tag, now);
    let answered = !matches!(tag, Tag::Silent(_));
    keep(home, name, &was, &record, answered).map_err(|why| format!("{name}: {why}"))?;
    match tag {
        Tag::At(commit) => Ok(commit),
        Tag::Gone => Err(format!("{name}: {url} has no tag {version}: push the tag, or name a version it has")),
        Tag::Silent(why) => Err(format!(
            "{name}: {url} did not say which commit the tag {version} is at: {why}; a commit in place of the version works only where this host can fetch it"
        )),
    }
}

/// One question's end. Only what git ended well is an answer.
fn told(done: &Done, tag: &str) -> Tag {
    match done.exit {
        Some(0) => answer(&done.text(), tag),
        Some(TIMED_OUT) => Tag::Silent(format!("nothing came in {} seconds", fetch::TAG_LIMIT)),
        _ => Tag::Silent(done.told()),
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
    fn an_answer_that_cannot_be_kept_refuses_the_version() {
        let get = |k: &str| match k {
            "TEHAS_PLUGINS" => format!("demo={URL}x@v1.2.0"),
            "TEHAS_PLUGIN_GRANTS_DEMO" => A.to_string(),
            _ => String::new(),
        };
        let pinned = tehas_core::plugin::pinned_of(&get, 1).unwrap();
        let line = format!("{A}\tHEAD\n{A}\trefs/tags/v1.2.0\n");
        let mut x = Fake::default();
        x.on("ls-remote", exited(0, &line, ""));
        let home = TestDir::new("versions-kept");
        let got = settle(&mut x, &home, pinned.iter(), 7);
        assert_eq!((got.len(), &got[0].tag), (1, &Ok(None)));
        // A folder stands where the record goes.
        let shut = TestDir::new("versions-shut");
        fs::create_dir_all(dir(&shut, "demo").join(VERSIONS)).unwrap();
        let got = settle(&mut x, &shut, pinned.iter(), 7);
        let why = got[0].tag.as_ref().unwrap_err();
        assert!(why.contains("versions.json could not be written"), "{why}");
    }

    #[test]
    fn each_tag_is_asked_and_answered_in_its_place() {
        let mut x = Fake::default();
        let head = format!("{A}\tHEAD\n");
        let line = format!("{head}{A}\trefs/tags/v1.2.0\n");
        for (what, done) in [
            ("example/a ", exited(0, &line, "")),
            ("example/b ", exited(0, &head, "")),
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

    /// The host as [`ask`] uses it: what it was given at once.
    #[derive(Default)]
    struct Batches(Vec<Vec<Cmd>>);

    impl Exec for Batches {
        fn run(&mut self, cmd: &Cmd) -> Done {
            self.run_all(std::slice::from_ref(cmd)).remove(0)
        }

        fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
            self.0.push(cmds.to_vec());
            cmds.iter().map(|_| exited(1, "", "")).collect()
        }
    }

    #[test]
    fn the_tags_are_asked_all_at_once_and_as_nobody() {
        let mut x = Batches::default();
        let asked = [
            ("https://h.example/a", "v1.2.0"),
            ("https://h.example/b", "v2.0.0"),
        ];
        assert_eq!(ask(&mut x, &asked).len(), 2);
        assert_eq!(x.0.len(), 1, "one batch");
        assert_eq!(x.0[0].len(), 2);
        assert!(x.0[0].iter().all(|c| c.git == Git::Stranger));
    }

    /// An answer that another program still holds may lack the tag's line. It is a silence,
    /// which changes nothing, and never the word that the tag is gone, which is kept.
    #[test]
    fn a_tag_is_not_gone_where_another_program_holds_the_answer() {
        struct Says(&'static str);
        impl Exec for Says {
            fn run(&mut self, _: &Cmd) -> Done {
                let line = format!("{} echo '{A}\tHEAD'", self.0);
                super::super::exec::Host.run(&Cmd::new("sh", vec!["-c".into(), line]))
            }
            fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
                cmds.iter().map(|c| self.run(c)).collect()
            }
        }
        let said = |before| ask(&mut Says(before), &[(URL, "v1.2.0")]).remove(0);
        assert!(
            !matches!(said(""), Tag::Silent(_)),
            "it answers without the tag"
        );
        let held = said("sleep 60 2>/dev/null &");
        assert!(
            matches!(&held, Tag::Silent(why) if why.contains("may not be whole")),
            "{held:?}"
        );
    }

    #[test]
    fn the_reason_of_a_silence_is_the_fault_that_git_named() {
        let err = "fatal: unable to access 'https://h.example/a/long/path/of/a/plugin/': Could not resolve host: h.example";
        let Tag::Silent(why) = told(&exited(128, "", err), "v1.2.0") else {
            panic!("an answer");
        };
        assert_eq!(why, "Could not resolve host (rest hidden)");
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
