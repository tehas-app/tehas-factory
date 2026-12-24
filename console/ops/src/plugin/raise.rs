//! `tehas plugin update <name> [<version>|<commit>]`: a pinned plugin moved to
//! another version after one yes. What is written is what the review of that
//! commit says to write. The commit shown is the commit written: a tag that
//! moves after the question changes no line.

use super::change::{agreed, hold, managed, still, undone, unwritten, Given};
use super::exec::{Cmd, Exec, Git};
use super::{review, update, versions};
use crate::instance_file::{self, Change, Refused};
use std::path::Path;
use tehas_core::plugin::review::{grants_line, left_out};
use tehas_core::plugin::version_pin::{self, newer};
use tehas_core::plugin::{self, ask_v2, fetch, vetted, At, Pin, Pinned};
use tehas_core::settings::load::Host;
use tehas_core::{exit, grammar};

/// The plugins' step of an update, under the lock this command holds.
pub type Step<'a> = dyn FnMut(&mut dyn Exec) -> update::Said + 'a;

/// Whom the command talks to: what it tells, and its one question.
pub struct Person<'a> {
    pub ask: &'a mut dyn FnMut() -> Option<String>,
    pub tell: &'a mut dyn FnMut(&str),
}

/// What the command was asked for.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub name: &'a str,
    /// The version's tag or the commit; None: the newest final release.
    pub to: Option<&'a str>,
    pub yes: Option<&'a str>,
}

/// Where the plugin goes: the commit, and the tag when a version names it.
struct Goal {
    commit: String,
    tag: Option<String>,
}

/// The newest final release of the repository at `url`.
pub fn newest(x: &mut dyn Exec, url: &str) -> Result<Option<(String, String)>, String> {
    let done = x.run(&Cmd {
        git: Git::Stranger,
        ..Cmd::new("timeout", fetch::tags(url))
    });
    if !done.ok {
        return Err(format!(
            "{url} did not say which releases it has, asked without an account: {}",
            super::shown(&done.err, false)
        ));
    }
    version_pin::newest(&done.text()).map_err(|why| format!("{url}: {why}"))
}

/// The goal of `asked`. Ok(Err): there is none to go to, and why.
fn goal(
    x: &mut dyn Exec,
    g: &Given,
    of: &Pinned,
    asked: &Asked,
    now: i64,
) -> Result<Result<Goal, String>, Refused> {
    let failed = |why: String| Refused(exit::FAILED, format!("{why}; nothing is written"));
    let e = &of.entry;
    match asked.to {
        Some(to) if grammar::commit_id(to) => Ok(Ok(Goal {
            commit: to.to_string(),
            tag: None,
        })),
        Some(to) => {
            let at = (e.name.as_str(), e.url.as_str(), to);
            let commit = versions::named(x, g.home, at, now).map_err(failed)?;
            Ok(Ok(Goal {
                commit,
                tag: Some(to.to_string()),
            }))
        }
        None => {
            let Some((tag, commit)) = newest(x, &e.url).map_err(failed)? else {
                return Err(Refused(
                    exit::NO,
                    format!(
                        "{} has no final release: name a version or a commit; nothing is written",
                        e.url
                    ),
                ));
            };
            // Without a version named, nothing goes back.
            if of.version().is_some_and(|at| at != tag && !newer(&tag, at)) {
                return Ok(Err(format!(
                    "{} is pinned at {}, and the newest final release is {tag}; nothing is written",
                    e.name,
                    of.version().unwrap_or_default()
                )));
            }
            Ok(Ok(Goal {
                commit,
                tag: Some(tag),
            }))
        }
    }
}

/// The asks of `r` that the grants the plugin has now do not hold, whatever
/// commit they are for.
fn added(r: &review::Review) -> Vec<String> {
    let has = |ask: &str| {
        let cap = ask_v2(ask).ok();
        cap.is_some_and(|c| r.grants.as_ref().is_some_and(|g| g.caps.contains(&c)))
    };
    let asks = r.asks().iter();
    asks.filter(|a| !has(a)).cloned().collect()
}

/// The two lines the review says to write, as changes of the settings.
fn plan(
    r: &review::Review,
    entries: &str,
    name: &str,
    goal: &Goal,
) -> Result<Vec<Change>, Refused> {
    let no = |why: String| Refused(exit::NO, format!("{why}; nothing is written"));
    if let Some(why) = left_out(r.asks()) {
        return Err(no(why));
    }
    let line = grants_line(name, &goal.commit, r.asks(), r.grants.as_ref());
    if line.contains('<') {
        return Err(no(format!(
            "it asks for the model, and how many tokens one run may spend is yours to say: put the number in {line} and write both lines yourself"
        )));
    }
    let (setting, value) = line.split_once('=').unwrap_or((&line, ""));
    let entry = format!("{name}=");
    let at = goal.tag.as_ref().unwrap_or(&goal.commit);
    let entries: Vec<String> = entries
        .split_ascii_whitespace()
        .map(|w| match w.strip_prefix(&entry) {
            Some(_) => format!("{entry}{}@{at}", r.pin.url),
            None => w.to_string(),
        })
        .collect();
    let grants = value.trim_matches('"').to_string();
    Ok(vec![
        ("TEHAS_PLUGINS".to_string(), Some(entries.join(" "))),
        (setting.to_string(), Some(grants)),
    ])
}

/// The entry of the accepted signed list for the plugin at a commit.
pub type Vetted<'a> = dyn Fn(&str) -> Option<&'a vetted::Entry> + 'a;

/// The verb, run. Ok is what is said at the end.
pub fn run(
    x: &mut dyn Exec,
    host: &mut dyn Host,
    g: &Given,
    (look, vetted): (&review::Given, &Vetted),
    asked: Asked,
    person: &mut Person,
    step: &mut Step,
) -> Result<String, Refused> {
    let (get, name) = (look.get, asked.name);
    let usage = |why: String| Refused(exit::USAGE, why);
    let home = g.start.text("HOME");
    managed(get, Path::new(&home), false).map_err(|why| Refused(exit::SETTINGS, why))?;
    let pinned = plugin::pinned_of(get, super::allowed(get)).map_err(usage)?;
    let of = pinned.iter().find(|p| p.entry.name == name);
    let of = of.ok_or_else(|| usage("TEHAS_PLUGINS names no such plugin".to_string()))?;
    let goal = match goal(x, g, of, &asked, tehas_core::time::now())? {
        Ok(goal) => goal,
        Err(done) => return Ok(done),
    };
    let to = match &goal.tag {
        Some(tag) => format!("{tag} ({})", goal.commit),
        None => goal.commit.clone(),
    };
    let pin = of.pin.clone().unwrap_or_else(|| Pin {
        name: of.entry.name.clone(),
        url: of.entry.url.clone(),
        commit: goal.commit.clone(),
    });
    let look = review::Given {
        vetted: vetted(&goal.commit),
        ..*look
    };
    let mut r = review::review(x, &look, &pin, &goal.commit)
        .map_err(|why| Refused(exit::FAILED, format!("{why}; nothing is written")))?;
    if let Some(tag) = &goal.tag {
        r = r.of_version(tag);
    }
    let same = match (&of.entry.at, &goal.tag) {
        (At::Version(at), Some(tag)) => at == tag,
        (At::Commit(at), None) => *at == goal.commit,
        _ => false,
    };
    r.set = same;
    let refusals = r.refusals();
    if !refusals.is_empty() {
        r.text().iter().for_each(|l| (person.tell)(l));
        return Err(Refused(
            exit::NO,
            format!(
                "{to} is refused: {}; nothing is written",
                refusals.join("; ")
            ),
        ));
    }
    let added = added(&r);
    if same && added.is_empty() && pin.commit == goal.commit && of.pin.is_some() {
        return Ok(format!("{name} is at {to} already; nothing is written"));
    }
    let changes = plan(&r, &get("TEHAS_PLUGINS"), name, &goal)?;
    let edit = instance_file::checked(
        "tehas plugin update",
        &changes,
        g.start,
        g.uid,
        g.bash,
        host,
    )
    .map_err(unwritten)?;
    still(&edit, &changes, get)?;
    r.text().iter().for_each(|l| (person.tell)(l));
    if !added.is_empty() {
        (person.tell)(&format!(
            "asked for and not granted before: {}",
            added.join(", ")
        ));
    }
    if asked.yes == Some(goal.commit.as_str()) && !added.is_empty() {
        return Err(Refused(
            exit::NO,
            format!(
                "it asks for more than it was granted ({}), and --yes does not answer for that; nothing is written: run it without --yes",
                added.join(", ")
            ),
        ));
    }
    let is = (Some(goal.commit.as_str()), "the version asked for is at");
    agreed(is, asked.yes, person.ask)?;
    let _held = hold(g.home)?;
    edit.write().map_err(unwritten)?;
    let said = step(x);
    said.lines.iter().for_each(|l| (person.tell)(l));
    if said.refused {
        return Err(undone(
            "the plugins' step refused one, as said above".to_string(),
        ));
    }
    Ok(format!("{name} is at {to}"))
}

/// `tehas plugin update`.
pub fn main(g: &Given, look: &review::Given, vetted: &Vetted, asked: Asked, step: &mut Step) -> u8 {
    let mut host = crate::settings::quiet_host(g.bash);
    let person = &mut Person {
        ask: &mut super::change::ask,
        tell: &mut |line| eprintln!("{line}"),
    };
    let x = &mut super::exec::Host;
    match run(x, &mut host, g, (look, vetted), asked, person, step) {
        Ok(done) => {
            tehas_core::outln!("{done}");
            exit::OK
        }
        Err(Refused(rc, why)) => {
            eprintln!("tehas plugin update: {}: {why}", asked.name);
            rc
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::change::tests::Factory;
    use super::super::exec::fake::{fails, ok, Fake};
    use super::super::prepare;
    use super::super::prepare::tests::{commit_files, manifest};
    use super::*;
    use std::fs;
    use tehas_core::models::ModelFile;

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";
    const D: &str = "dddddddddddddddddddddddddddddddddddddddd";
    const URL: &str = "https://github.com/acme/a";

    /// The factory of `change` with `a` at v1.0.0 and its repository: v1.0.0
    /// at [`A`] and v1.1.0 at [`C`], which asks what `asks` says.
    fn factory(asks: &str) -> Factory {
        let mut f = Factory::new("");
        f.text = f.text.replace(&format!("a@{A}"), "a@v1.0.0");
        fs::write(f.d.join("instance/instance.env"), &f.text).unwrap();
        let repo = prepare::dir(&f.home(), "a").join("repo.git");
        fs::write(repo.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        f.x.on("cat-file -e", ok(""));
        f.x.on("update-ref refs/tehas/", ok(""));
        f.x.on("ls-tree", ok(""));
        for (commit, asks) in [(A, r#""product""#), (C, asks)] {
            let m = manifest(asks).replace("floorplan", "a");
            commit_files(&mut f.x, commit, &[("tehas-plugin.json", &m)]);
        }
        tags(
            &mut f.x,
            &[(A, "v1.0.0"), (C, "v1.1.0"), (D, "v2.0.0-rc.1")],
        );
        f
    }

    fn tags(x: &mut Fake, tags: &[(&str, &str)]) {
        let list = |only: Option<&str>| -> String {
            let of = tags.iter().filter(|(_, t)| only.is_none_or(|o| o == *t));
            of.map(|(c, t)| format!("{c}\trefs/tags/{t}\n")).collect()
        };
        x.on("ls-remote --quiet --tags", ok(&list(None)));
        for (_, t) in tags {
            let of = format!("ls-remote --quiet {URL} refs/tags/{t} ");
            x.on(&of, ok(&list(Some(t))));
        }
    }

    type Got = (Result<String, (u8, String)>, String);

    fn go(
        f: &mut Factory,
        (to, yes): (Option<&str>, Option<&str>),
        ask: &mut dyn FnMut() -> Option<String>,
        steps: &mut u32,
    ) -> Got {
        let (home, start, text) = (f.home(), f.start(), f.text.clone());
        let get = |n: &str| tehas_core::env_file::value(&text, n).unwrap_or_default();
        let given = Given {
            home: &home,
            start: &start,
            uid: "1000",
            bash: "bash",
        };
        let models = ModelFile {
            json: serde_json::json!({}),
        };
        let look = review::Given {
            home: &home,
            get: &get,
            models: &models,
            names: &[],
            operator: None,
            vetted: None,
        };
        let mut told = String::new();
        let person = &mut Person {
            ask,
            tell: &mut |l| told = format!("{told}{l}\n"),
        };
        let asked = Asked { name: "a", to, yes };
        let mut host = crate::settings::quiet_host("bash");
        let step = &mut |_: &mut dyn Exec| {
            *steps += 1;
            update::Said::default()
        };
        let got = run(
            &mut f.x,
            &mut host,
            &given,
            (&look, &|_| None),
            asked,
            person,
            step,
        );
        (got.map_err(|Refused(rc, why)| (rc, why)), told)
    }

    fn yes() -> Option<String> {
        Some("yes\n".to_string())
    }

    fn unasked() -> Option<String> {
        panic!("nobody is to be asked")
    }

    #[test]
    fn the_lines_the_review_shows_are_the_lines_written() {
        for to in [None, Some("v1.1.0")] {
            let mut f = factory(r#""product""#);
            let (got, told) = go(&mut f, (to, None), &mut yes, &mut 0);
            assert_eq!(got, Ok(format!("a is at v1.1.0 ({C})")));
            let file = f.file();
            assert!(file.contains(&format!("a={URL}@v1.1.0 b=")), "{file}");
            assert!(file.contains(&format!("TEHAS_PLUGIN_GRANTS_A='{C} product'\n")));
            assert!(
                told.contains(&format!("  TEHAS_PLUGINS: a={URL}@v1.1.0\n")),
                "{told}"
            );
            let grants = format!("  TEHAS_PLUGIN_GRANTS_A=\"{C} product\"\n");
            assert!(told.contains(&grants), "{told}");
        }
    }

    #[test]
    fn a_tag_that_moves_after_the_question_changes_nothing_written() {
        let mut f = factory(r#""product""#);
        let mut steps = 0;
        // The repository answers for the tag once, before the question.
        let (got, _) = go(&mut f, (Some("v1.1.0"), Some(C)), &mut unasked, &mut steps);
        assert!(got.is_ok(), "{got:?}");
        let asked = f.x.ran.iter().filter(|l| l.contains("ls-remote")).count();
        assert_eq!((asked, steps), (1, 1));
        assert!(f.file().contains(C) && !f.file().contains(D));
    }

    #[test]
    fn no_yes_and_a_yes_for_another_commit_write_nothing() {
        let mut f = factory(r#""product", "menu""#);
        // What `--yes` names, what a person answers, and the end.
        let cases = [
            (None, Some("no\n"), 75, "no yes"),
            (None, None, 75, "nobody can be asked"),
            (Some(D), None, 3, "the version asked for is at"),
            // The right commit, and an ask that was not granted before.
            (
                Some(C),
                None,
                3,
                "it asks for more than it was granted (menu)",
            ),
        ];
        for (flag, answer, rc, says) in cases {
            let mut steps = 0;
            let mut ask = || match flag {
                Some(_) => unasked(),
                None => answer.map(str::to_string),
            };
            let (got, _) = go(&mut f, (None, flag), &mut ask, &mut steps);
            let (got, why) = got.unwrap_err();
            assert_eq!(got, rc, "{why}");
            assert!(
                why.contains(says) && why.contains("nothing is written"),
                "{why}"
            );
            assert_eq!((f.file(), steps), (f.text.clone(), 0));
        }
        // A person may say yes to it.
        let (got, told) = go(&mut f, (None, None), &mut yes, &mut 0);
        assert!(got.is_ok(), "{got:?}");
        assert!(
            told.contains("asked for and not granted before: menu\n"),
            "{told}"
        );
        assert!(f.file().contains(&format!("{C} product menu'")));
    }

    #[test]
    fn what_cannot_run_is_refused_before_the_question() {
        for (asks, says) in [
            (r#""product", "every:1h""#, "leaves out every:1h"),
            (r#""product", "model:1000""#, "yours to say"),
            (r#""no-such-ask""#, "is refused"),
        ] {
            let mut f = factory(asks);
            let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
            let (rc, why) = got.unwrap_err();
            assert_eq!(rc, 3, "{why}");
            assert!(why.contains(says), "{why}");
            assert_eq!(f.file(), f.text);
        }
    }

    #[test]
    fn nothing_newer_is_no_change_and_no_way_back() {
        let mut f = factory(r#""product""#);
        tags(&mut f.x, &[(A, "v1.0.0")]);
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        assert!(got.unwrap().contains("already; nothing is written"));
        let mut f = factory(r#""product""#);
        tags(&mut f.x, &[(C, "v0.9.0")]);
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        assert!(got.unwrap().contains("the newest final release is v0.9.0"));
        let mut f = factory(r#""product""#);
        tags(&mut f.x, &[(C, "v2.0.0-rc.1")]);
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        assert_eq!(got.unwrap_err().0, 3);
        f.x.on("ls-remote", fails("could not resolve host"));
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        let (rc, why) = got.unwrap_err();
        assert!(rc == 1 && why.contains("could not resolve host"), "{why}");
        assert_eq!(f.file(), f.text);
    }
}
