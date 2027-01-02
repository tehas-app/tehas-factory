//! The containers of cycles and finishes that outlived the command that started them.
//! One of them may still work in the folders of its issue, so nothing of the issue may
//! start, and nothing of it goes, until docker says that it is gone.
//!
//! The poll ends them before it decides: it holds the lock of each issue, which says
//! that no command owns the container, until docker has answered again. What is still
//! there is on record, so the issue is no candidate, its place goes to another, and
//! `tehas status` tells a person.
//!
//! The name of a container says which issue it is of and never whose it is: a factory
//! that shares its docker has the same names. So whoever ends one asks [`ours`] first,
//! which reads the folders that docker mounted in it, and ends it by the id of that same
//! answer. One that is not shown to be of this factory is left alone, and counts as
//! there: its name is taken, so its issue waits.

use crate::cycle_notes::Note;
use crate::file::{write_atomic, Temp};
use crate::home::{Home, State};
use crate::issue_folders::{self, Folders, Kept, Right, Wait};
use crate::lock::{held_in_process, probe, try_lock, Held, Probe};
use crate::sandbox;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::Duration;

/// How long docker may take to end them.
const ENDED: Duration = Duration::from_secs(60);

/// How long docker may take to say whose a container is.
const ASKED: Duration = Duration::from_secs(10);

/// The words that ask docker for the id of a container and, a line each, the folders of
/// the host that are mounted in it.
const INSPECT: [&str; 5] = [
    "inspect",
    "--type",
    "container",
    "--format",
    "{{.Id}}{{range .Mounts}}{{println}}{{.Source}}{{end}}",
];

/// Whose a container is that is still there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Whose {
    /// This factory's: docker did not end it.
    Ours,
    /// None of its folders is this factory's. The first of them.
    Another(String),
    /// Docker did not say.
    NotKnown,
}

/// The containers that could not be ended, by their issue.
pub type Left = BTreeMap<u64, Vec<(String, Whose)>>;

/// What the last poll left.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// Docker did not say which containers it has, so `left` is of a poll before.
    pub silent: bool,
    pub left: Left,
}

/// The id of the container `name` of `issue`, by which it may be ended, where docker
/// shows that it is this factory's: a folder of that issue in `works`, the folder of this
/// factory's workspaces, is mounted in it. Err: whose it is else, and nobody ends it.
pub fn ours(docker: &str, name: &str, issue: u64, works: &Path) -> Result<String, Whose> {
    let words: Vec<String> = INSPECT.iter().map(|w| w.to_string()).collect();
    let words = [words, vec![name.to_string()]].concat();
    let said = sandbox::asked(docker, &words, ASKED, crate::call::GRACE);
    let mut lines = said.out.lines().filter(|_| said.ok() && !said.unread);
    let id = lines.next().filter(|id| !id.is_empty());
    let mut sources: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
    // Docker has them in no order, and the one that is told is the same at each poll: the
    // folder that has the name of one of the issue's, where there is one.
    let of_issue =
        |s: &&str| s.rsplit('/').next().and_then(issue_folders::folder_of) == Some(issue);
    sources.sort_by_key(|s| (!of_issue(s), *s));
    let (Some(id), Some(first)) = (id, sources.first()) else {
        return Err(Whose::NotKnown);
    };
    let is_ours = |source: &&str| issue_folders::issue_in(works, Path::new(source)) == Some(issue);
    match sources.iter().any(is_ours) {
        true => Ok(id.to_string()),
        false => Err(Whose::Another(first.to_string())),
    }
}

/// The containers of these ids ended, which [`ours`] gave.
fn end_by_id(docker: &str, ids: Vec<String>) {
    let words = [vec!["rm".to_string(), "-f".to_string()], ids].concat();
    sandbox::asked(docker, &words, ENDED, crate::call::GRACE);
}

/// The issue that has the container `name`.
fn issue_of(name: &str) -> Option<u64> {
    let of = ["tehas-work-", "tehas-finish-", "tehas-prepare-"];
    let rest = of.iter().find_map(|of| name.strip_prefix(of))?;
    let issue = rest.split('-').next()?.parse().ok()?;
    sandbox::is_container_of(name, issue).then_some(issue)
}

/// What the last poll could not end.
pub fn read(home: &Path) -> Record {
    let text = std::fs::read_to_string(Home::new(home).state(State::LeftContainers)).ok();
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write(home: &Path, record: &Record) -> io::Result<()> {
    let file = Home::new(home).state(State::LeftContainers);
    if *record == Record::default() {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    write_atomic(
        &file,
        &serde_json::to_vec(record)?,
        0o600,
        &Temp::Predictable,
    )
}

/// The containers of issues that docker has, by their issue.
fn listed(docker: &str) -> Option<BTreeMap<u64, Vec<String>>> {
    let mut of: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for name in sandbox::containers(docker)? {
        if let Some(issue) = issue_of(&name) {
            of.entry(issue).or_default().push(name);
        }
    }
    Some(of)
}

/// What [`end`] would end, for a dry poll: it takes no lock and changes nothing.
pub fn would_end(home: &Path, docker: &str, works: &Path) -> Vec<String> {
    let Some(of) = listed(docker) else {
        return vec![format!("WARN: {SILENT}")];
    };
    let free = |issue: u64| {
        let lock = Home::new(home).cycle_note(issue, Note::Lock);
        matches!(probe(&lock), Probe::Free | Probe::Absent)
    };
    let of = of.into_iter().filter(|(issue, _)| free(*issue));
    of.flat_map(|(issue, names)| {
        let line = move |name: String| match ours(docker, &name, issue, works) {
            Ok(_) => {
                format!("would remove the container {name}: no cycle holds the lock of #{issue}")
            }
            Err(whose) => said(issue, &name, &whose),
        };
        names.into_iter().map(line)
    })
    .collect()
}

/// What is said where docker does not answer the poll.
pub const SILENT: &str = "docker did not say which containers it has, so the poll looked for none that outlived its cycle and picks nothing to start; the next poll asks again";

/// Ends every container of this factory whose issue's lock is free, for the poll. The
/// lines say what was ended and, once, what was not: `tehas status` says that as long as
/// it is so. Where docker does not say which there are, what is on record stays, and with
/// it that docker was silent.
pub fn end(home: &Path, docker: &str, works: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    let record = match listed(docker) {
        Some(of) => Record {
            silent: false,
            left: end_free(home, docker, works, of, &mut lines),
        },
        None => {
            lines.push(format!("WARN: {SILENT}"));
            Record {
                silent: true,
                ..read(home)
            }
        }
    };
    if let Err(e) = write(home, &record) {
        lines.push(format!(
            "WARN: what docker could not end is not on record ({e})"
        ));
    }
    lines
}

fn end_free(
    home: &Path,
    docker: &str,
    works: &Path,
    of: BTreeMap<u64, Vec<String>>,
    lines: &mut Vec<String>,
) -> Left {
    let mut held: Vec<(u64, Vec<String>, Held)> = Vec::new();
    for (issue, names) in of {
        let lock = Home::new(home).cycle_note(issue, Note::Lock);
        match try_lock(&lock) {
            // A `tehas stop` may have removed the file meanwhile, and a lock on a file
            // without its name holds nobody back.
            Ok(Some(held_now)) if held_in_process(&lock, Path::new("/proc/self")) => {
                held.push((issue, names, held_now));
            }
            Ok(Some(_)) => {}
            // A cycle or a finish is at work.
            Ok(None) => {}
            Err(e) => lines.push(format!("WARN: could not take the lock of #{issue} ({e})")),
        }
    }
    let (before, mut left) = (read(home).left, Left::new());
    if held.is_empty() {
        return left;
    }
    let mut ids = Vec::new();
    let mut whose: BTreeMap<&String, Whose> = BTreeMap::new();
    for (issue, names, _) in &held {
        for name in names {
            let is = ours(docker, name, *issue, works).map(|id| ids.push(id));
            whose.insert(name, is.err().unwrap_or(Whose::Ours));
        }
    }
    if !ids.is_empty() {
        end_by_id(docker, ids);
    }
    let now = sandbox::containers(docker);
    for (issue, names, _) in &held {
        for name in names {
            let is = whose[name].clone();
            if now.as_ref().is_none_or(|now| now.contains(name)) {
                let one = (name.clone(), is);
                if !before.get(issue).is_some_and(|all| all.contains(&one)) {
                    lines.push(format!("WARN: {}", said(*issue, name, &one.1)));
                }
                left.entry(*issue).or_default().push(one);
            } else if is == Whose::Ours {
                lines.push(format!(
                    "removed the container {name}: no cycle holds the lock of #{issue}"
                ));
            }
        }
    }
    left
}

/// Why a planning turn has no right to its folders.
#[derive(Debug, PartialEq, Eq)]
pub struct NoRight {
    pub why: String,
    /// Docker did not answer, which passes by itself.
    pub passes: bool,
}

/// The right to the `folders` of a planning turn, for who holds its lock, `unit` as
/// [`issue_folders::ask_in`] has it. What is left of the turn before is ended first, by its
/// id, where docker shows that it is this factory's.
pub fn right_of_a_turn(
    docker: &str,
    folders: &Folders,
    lock: &Path,
    unit: Option<&str>,
) -> Result<Right, NoRight> {
    let ask = || issue_folders::ask_in(docker, folders, lock, unit, Wait::USUAL);
    let none = |kept: Kept| NoRight {
        why: kept.to_string(),
        passes: kept == Kept::Silent,
    };
    let name = match ask() {
        Err(Kept::There(names)) => names.into_iter().next().unwrap_or_default(),
        said => return said.map_err(none),
    };
    let works = folders.workspace().parent().unwrap_or(Path::new(""));
    let whose = match ours(docker, &name, folders.issue(), works) {
        Ok(id) => {
            end_by_id(docker, vec![id]);
            Whose::Ours
        }
        Err(whose) => whose,
    };
    // One that ended by itself meanwhile is gone too.
    ask().map_err(|kept| match kept {
        Kept::There(_) => NoRight {
            why: why(&name, &whose),
            passes: false,
        },
        kept => none(kept),
    })
}

/// Why nothing of an issue starts and nothing goes, in the words of a refusal.
pub fn why(name: &str, whose: &Whose) -> String {
    match whose {
        Whose::Ours => format!("its container {name} is still there"),
        Whose::Another(folder) => format!(
            "the container {name} is not this factory's, since its folder is {folder}, and is left alone"
        ),
        Whose::NotKnown => {
            format!("docker did not say whose the container {name} is, so it is left alone")
        }
    }
}

/// What a person is told of the container `name` of `issue` that is left.
pub fn said(issue: u64, name: &str, whose: &Whose) -> String {
    let waits = format!("#{issue} does not start and nothing of it is removed");
    match whose {
        Whose::Ours => format!("{waits}: its container {name} outlived its cycle and docker did not end it. End it with {} rm -f {name}", sandbox::DOCKER),
        _ => format!("{waits}: {}. #{issue} waits until it is gone, and every other issue goes on", why(name, whose)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use crate::testing::{write_exe, DOCKER_BIN};
    use std::path::PathBuf;

    /// A home, and a docker with the containers of `has`, each with a folder it mounts.
    /// Its files: `ps` a name a line, `of-<name>` what is mounted in it, `silent`,
    /// `mute` for a docker that does not say what is mounted, `stays-<name>`, and `calls`.
    struct Host {
        d: TestDir,
        docker: String,
        works: PathBuf,
    }

    fn host(name: &str, has: &[(&str, &str)]) -> Host {
        let d = TestDir::new(name);
        std::fs::create_dir_all(Home::new(d.path()).cycles_dir()).unwrap();
        let works = d.join("work");
        std::fs::create_dir_all(&works).unwrap();
        let docker = d.join(DOCKER_BIN);
        let body = format!(
            r#"#!/bin/sh
cd '{}'
echo "$*" >>calls
for n; do :; done
case $1 in
ps) [ ! -e silent ] || exit 1; cat ps ;;
inspect) [ ! -e mute ] || exit 1; echo "id-$n"; cat "of-$n" ;;
rm) shift 2; for n; do n=${{n#id-}}; [ -e "stays-$n" ] || {{ grep -vx "$n" ps >new; mv new ps; }}; done ;;
esac
"#,
            d.path().display()
        );
        write_exe(&docker, body).unwrap();
        let h = Host {
            docker: docker.display().to_string(),
            works,
            d,
        };
        let names: String = has.iter().map(|(n, _)| format!("{n}\n")).collect();
        h.put("ps", &names);
        for (name, folder) in has {
            let folder = h.works.join(folder);
            h.put(&format!("of-{name}"), &format!("{}\n", folder.display()));
        }
        h
    }

    impl Host {
        fn put(&self, file: &str, text: &str) {
            std::fs::write(self.d.join(file), text).unwrap();
        }

        fn there(&self) -> String {
            std::fs::read_to_string(self.d.join("ps")).unwrap()
        }

        fn end(&self) -> Vec<String> {
            end(self.d.path(), &self.docker, &self.works)
        }

        fn left(&self) -> Left {
            read(self.d.path()).left
        }

        fn ours(&self, name: &str) -> Result<String, Whose> {
            ours(&self.docker, name, 7, &self.works)
        }

        fn lock(&self, issue: u64) -> Result<Option<Held>, String> {
            try_lock(&Home::new(self.d.path()).cycle_note(issue, Note::Lock))
        }
    }

    #[test]
    fn what_no_command_owns_is_ended_and_what_stays_is_on_record() {
        let has = [
            ("tehas-work-5", "w-5"),
            ("tehas-work-6", "w-6"),
            ("tehas-finish-6-41", "w-6"),
            ("tehas-work-7", "w-7"),
            ("tehas-plan-8", "w-8"),
            ("other", "w-9"),
        ];
        let h = host("left-end", &has);
        let all = h.there();
        let _held = h.lock(5);
        h.put("stays-tehas-work-7", "");
        // A dry poll names each, and leaves them and the record alone.
        let would = would_end(h.d.path(), &h.docker, &h.works);
        let named = ["tehas-work-6", "tehas-finish-6-41", "tehas-work-7"];
        assert_eq!(would.len(), 3, "{would:?}");
        assert!(
            named.iter().zip(&would).all(|(n, l)| l.contains(n)),
            "{would:?}"
        );
        assert_eq!(h.there(), all);
        assert!(h.left().is_empty());
        let lines = h.end();
        assert_eq!(
            h.there(),
            "tehas-work-5\ntehas-work-7\ntehas-plan-8\nother\n"
        );
        let seven = ("tehas-work-7".to_string(), Whose::Ours);
        assert_eq!(h.left(), Left::from([(7, vec![seven])]));
        assert_eq!(lines.len(), 3, "{lines:?}");
        let said = said(7, "tehas-work-7", &Whose::Ours);
        assert_eq!(lines[2], format!("WARN: {said}"));
        assert!(said.contains("rm -f tehas-work-7"));
        // Its lock went back, and the next poll tries again, and says it no second time.
        assert!(h.lock(7).unwrap().is_some());
        assert!(h.end().is_empty());
        assert_eq!(h.left().len(), 1);
        std::fs::remove_file(h.d.join("stays-tehas-work-7")).unwrap();
        h.end();
        assert!(h.left().is_empty());
        assert!(!Home::new(h.d.path()).state(State::LeftContainers).exists());
        // Nothing left: one question, and no removal.
        h.put("calls", "");
        assert!(h.end().is_empty());
        let calls = std::fs::read_to_string(h.d.join("calls")).unwrap();
        assert_eq!(calls.lines().count(), 1, "{calls}");
        // A record that does not go is said.
        std::fs::create_dir(Home::new(h.d.path()).state(State::LeftContainers)).unwrap();
        let lines = h.end();
        assert!(lines.len() == 1 && lines[0].contains("is not on record"));
    }

    #[test]
    fn a_docker_that_does_not_answer_ends_nothing_and_forgets_nothing() {
        let h = host("left-silent", &[("tehas-work-7", "w-7")]);
        h.put("stays-tehas-work-7", "");
        h.end();
        h.put("silent", "");
        assert_eq!(h.end(), [format!("WARN: {SILENT}")]);
        let record = read(h.d.path());
        assert!(record.silent && record.left.len() == 1, "{record:?}");
        std::fs::remove_file(h.d.join("silent")).unwrap();
        h.end();
        assert!(!read(h.d.path()).silent);
    }

    /// Two factories on one docker, with the same names: each ends its own alone.
    #[test]
    fn a_container_of_another_factory_is_left_alone_and_said_once() {
        let h = host(
            "left-another",
            &[("tehas-work-7", "/other/work/w-7"), ("tehas-work-8", "w-8")],
        );
        let lines = h.end();
        assert_eq!(h.there(), "tehas-work-7\n");
        let whose = Whose::Another("/other/work/w-7".into());
        assert_eq!(
            h.left(),
            Left::from([(7, vec![("tehas-work-7".into(), whose.clone())])])
        );
        let said = said(7, "tehas-work-7", &whose);
        assert!(lines.contains(&format!("WARN: {said}")), "{lines:?}");
        assert!(
            said.contains("/other/work/w-7") && !said.contains("rm -f"),
            "{said}"
        );
        // Docker names its folders in another order at the next poll.
        for order in ["/other/work/w-7\n/a\n", "/a\n/other/work/w-7\n"] {
            h.put("of-tehas-work-7", order);
            assert!(h.end().is_empty(), "{order}");
        }
        assert_eq!(h.left().len(), 1);
        let calls = std::fs::read_to_string(h.d.join("calls")).unwrap();
        let ended: Vec<&str> = calls.lines().filter(|l| l.starts_with("rm")).collect();
        assert_eq!(ended, ["rm -f id-tehas-work-8"]);
    }

    /// By a folder of its issue in the folder of this factory's workspaces, whoever of
    /// the issue has it and whatever the project was called. Every doubt is not ours.
    #[test]
    fn a_container_is_ours_by_its_folder_alone() {
        let h = host("left-whose", &[("c", "w-7")]);
        let of = |sources: &[&Path]| {
            let lines = sources.iter().map(|s| format!("{}\n", s.display()));
            h.put("of-c", &lines.collect::<String>());
            h.ours("c")
        };
        let at = |name: &str| h.works.join(name);
        for name in [
            "w-7",
            "former.name-7",
            "w-7.starting.5",
            "w-7.finish.41",
            "w-7.finish.41/tree",
            "w-7.state/cache",
        ] {
            let is = of(&[Path::new("/etc/x"), &at(name)]);
            assert_eq!(is.as_deref(), Ok("id-c"), "{name}");
        }
        let near = PathBuf::from(format!("{}er/w-7", h.works.display()));
        for path in [
            at("w-71"),
            at("w-8"),
            at("in/w-7"),
            at("w-7.git"),
            at("w-7/../../other"),
            near,
            h.d.join("w-7"),
            h.works.clone(),
        ] {
            let is = of(&[&path]);
            assert_eq!(is, Err(Whose::Another(path.display().to_string())));
        }
        // Docker keeps the path that it was given, which may lead through a link; the
        // folder itself may be gone.
        let link = h.d.join("link");
        std::os::unix::fs::symlink(&h.works, &link).unwrap();
        assert!(of(&[&link.join("w-7")]).is_ok());
        h.put("of-c", &format!("{}\n", at("w-7").display()));
        assert!(ours(&h.docker, "c", 7, &link).is_ok());
        assert_eq!(of(&[]), Err(Whose::NotKnown));
        h.put("mute", "");
        assert_eq!(of(&[&at("w-7")]), Err(Whose::NotKnown));
        // A factory without a folder of workspaces has no container.
        std::fs::remove_file(h.d.join("mute")).unwrap();
        assert!(ours(&h.docker, "c", 7, Path::new("")).is_err());
    }
}
