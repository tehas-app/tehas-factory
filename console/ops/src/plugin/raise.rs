//! `tehas plugin update <name> [<version>|<commit>]`: a pinned plugin moved to
//! another version after one yes. What is written is what the review of that
//! commit says to write. The commit shown is the commit written: a tag that
//! moves after the question changes no line.

use super::change::{agreed, hold, managed, still, undone, unwritten, Given};
use super::exec::{Cmd, Exec, Git};
use super::{prepare, review, update, versions};
use crate::instance_file::{self, Change, Refused};
use std::path::Path;
use tehas_core::plugin::review::{grants_line, left_out};
use tehas_core::plugin::state::Word;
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
                        "{} names no final release: name a version or a commit; nothing is written",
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
            let at = (e.name.as_str(), e.url.as_str(), tag.as_str());
            versions::remember(g.home, at, &commit, now).map_err(failed)?;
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

/// The step, and what became of the plugin `name` at `commit`: Ok is the
/// state it is in. A step that refused another plugin alone is told.
fn applied(
    x: &mut dyn Exec,
    home: &Path,
    (name, commit): (&str, &str),
    person: &mut Person,
    step: &mut Step,
) -> Result<(), Refused> {
    let said = step(x);
    said.lines.iter().for_each(|l| (person.tell)(l));
    let state = prepare::read_state(home, name).filter(|s| s.commit == commit);
    match state {
        Some(s) if s.state == Word::Ready => {
            if said.refused {
                (person.tell)("another plugin was refused, as said above");
            }
            Ok(())
        }
        Some(s) => Err(undone(format!(
            "{name} is refused at {commit}: {}",
            s.refusal
                .unwrap_or_else(|| "no reason was kept".to_string())
        ))),
        None => Err(undone(format!("{name} is not built at {commit}"))),
    }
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
    let off = plugin::off_list(&get("TEHAS_PLUGINS_OFF")).map_err(usage)?;
    // The plugins' step asks this too, but a review does not look at it.
    let manifest = r.reading.manifest.as_ref();
    let unmet = manifest.and_then(|m| prepare::tehas_unmet(g.home, m));
    r.reading.refusals.extend(unmet);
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
    let is = (Some(goal.commit.as_str()), "the version asked for is at");
    let is_off = off.iter().any(|n| n == name);
    let granted = match &r.grants {
        Some(grants) => grants.commit == goal.commit,
        None => r.asks().is_empty() && of.pin.is_some(),
    };
    if same && granted && added.is_empty() {
        // The settings are not the host: a run cut short leaves the lines
        // written and the plugin not built. They stand, so nobody is asked.
        if asked.yes.is_some() {
            agreed(is, asked.yes, person.ask)?;
        }
        let state = prepare::read_state(g.home, name);
        let ready = state.is_some_and(|s| s.state == Word::Ready && s.commit == goal.commit);
        if ready || is_off {
            return Ok(format!("{name} is at {to} already; nothing is written"));
        }
        let _held = hold(g.home)?;
        applied(x, g.home, (name, &goal.commit), person, step)?;
        return Ok(format!(
            "{name} is at {to}; the settings said so already, and it was not built"
        ));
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
    if asked.to.is_none() && of.version().is_none() {
        (person.tell)(&format!(
            "{name} is pinned at a commit now, so whether {to} is newer cannot be told"
        ));
    }
    (person.tell)("Everyone signed in to a plugin's view signs in again.");
    for (line, why) in &r.left {
        (person.tell)(&format!("not checked here: {line}: {why}"));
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
    agreed(is, asked.yes, person.ask)?;
    let _held = hold(g.home)?;
    edit.write().map_err(unwritten)?;
    if is_off {
        let said = step(x);
        said.lines.iter().for_each(|l| (person.tell)(l));
        return Ok(format!(
            "{name} is set to {to} and stays off: TEHAS_PLUGINS_OFF names it"
        ));
    }
    applied(x, g.home, (name, &goal.commit), person, step)?;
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
    use super::super::prepare::tests::{commit_files, manifest};
    use super::*;
    use std::fs;
    use tehas_core::models::ModelFile;
    use tehas_core::plugin::state::State;

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const B: &str = "89abcdef0123456789abcdef0123456789abcdef";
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
        let ready = State::new(Word::Ready, A);
        prepare::write_state(&f.home(), "a", &ready).unwrap();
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
        what: (Option<&str>, Option<&str>),
        ask: &mut dyn FnMut() -> Option<String>,
        steps: &mut u32,
    ) -> Got {
        with(f, what, ask, steps, None)
    }

    /// [`go`] where the step refuses the plugin named.
    fn with(
        f: &mut Factory,
        (to, yes): (Option<&str>, Option<&str>),
        ask: &mut dyn FnMut() -> Option<String>,
        steps: &mut u32,
        refuses: Option<&str>,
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
            // What the step leaves: the state of `a` at the commit now set,
            // refused where the test's own list says so.
            let text = fs::read_to_string(home.join("../instance/instance.env")).unwrap();
            let line = tehas_core::env_file::value(&text, "TEHAS_PLUGIN_GRANTS_A").unwrap();
            let commit = &line[..40];
            let state = match refuses {
                Some("a") => State::refused(commit, "test-why"),
                _ => State::new(Word::Ready, commit),
            };
            prepare::write_state(&home, "a", &state).unwrap();
            update::Said {
                lines: Vec::new(),
                refused: refuses.is_some(),
            }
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
            let both = format!("'a={URL}@v1.1.0 b=https://github.com/acme/b@{B}'\n");
            assert!(file.contains(&both), "{file}");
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
    fn the_tag_is_asked_once_and_the_commit_shown_is_written() {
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

    /// The file's text with `was` in place of `is`, there and in the factory.
    fn set(f: &mut Factory, was: &str, is: &str) {
        assert!(f.text.contains(was), "{was}");
        f.text = f.text.replace(was, is);
        fs::write(f.d.join("instance/instance.env"), &f.text).unwrap();
    }

    #[test]
    fn a_version_for_another_tehas_is_refused_before_the_question() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "a", "label": "A",
            "requires": {"tehas": "9.9"}, "asks": ["product"]}"#;
        let mut f = factory(r#""product""#);
        commit_files(&mut f.x, C, &[("tehas-plugin.json", m)]);
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        let (rc, why) = got.unwrap_err();
        assert!(rc == 3 && why.contains("it requires tehas 9.9"), "{why}");
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn already_is_said_of_a_plugin_that_is_built_there_alone() {
        let to = Some("v1.0.0");
        let mut f = factory(r#""product""#);
        let refused = State::refused(A, "test-why");
        prepare::write_state(&f.home(), "a", &refused).unwrap();
        let mut steps = 0;
        let (got, _) = go(&mut f, (to, Some(C)), &mut unasked, &mut steps);
        assert_eq!((got.unwrap_err().0, steps), (3, 0));
        let (got, _) = go(&mut f, (to, None), &mut unasked, &mut steps);
        assert!(got.unwrap().contains("it was not built"));
        let (got, _) = go(&mut f, (to, None), &mut unasked, &mut steps);
        assert!(got.unwrap().contains("already; nothing is written"));
        assert_eq!((f.file(), steps), (f.text.clone(), 1));
        // Pinned by the commit, and the grants still for another one.
        let mut f = factory(r#""product""#);
        set(&mut f, "a@v1.0.0", &format!("a@{C}"));
        let (got, _) = go(&mut f, (Some(C), Some(C)), &mut unasked, &mut 0);
        assert_eq!(got, Ok(format!("a is at {C}")));
        assert!(f
            .file()
            .contains(&format!("TEHAS_PLUGIN_GRANTS_A='{C} product'")));
    }

    #[test]
    fn a_plugin_pinned_at_a_commit_or_not_granted_yet_is_moved_too() {
        let mut f = factory(r#""product""#);
        set(&mut f, "a@v1.0.0", &format!("a@{A}"));
        let (got, told) = go(&mut f, (None, None), &mut yes, &mut 0);
        assert!(got.is_ok(), "{got:?}");
        assert!(told.contains("is newer cannot be told"), "{told}");
        assert!(f.file().contains(&format!("a={URL}@v1.1.0 ")));
        let mut f = factory(r#""product""#);
        set(
            &mut f,
            &format!("TEHAS_PLUGIN_GRANTS_A='{A} product'\n"),
            "",
        );
        let (got, _) = go(&mut f, (None, Some(C)), &mut unasked, &mut 0);
        assert_eq!(got.unwrap_err().0, 3);
        let (got, _) = go(&mut f, (None, None), &mut yes, &mut 0);
        assert!(got.is_ok(), "{got:?}");
        assert!(f
            .file()
            .contains(&format!("TEHAS_PLUGIN_GRANTS_A='{C} product'")));
    }

    #[test]
    fn the_end_is_that_of_the_plugin_asked_for() {
        let mut f = factory(r#""product""#);
        let (got, _) = with(&mut f, (None, None), &mut yes, &mut 0, Some("a"));
        let (rc, why) = got.unwrap_err();
        assert_eq!(rc, 1);
        assert!(
            why.starts_with("the settings are written, but ") && why.contains("test-why"),
            "{why}"
        );
        let mut f = factory(r#""product""#);
        let (got, told) = with(&mut f, (None, None), &mut yes, &mut 0, Some("b"));
        assert_eq!(got, Ok(format!("a is at v1.1.0 ({C})")));
        assert!(told.contains("another plugin was refused"), "{told}");
        let mut f = factory(r#""product""#);
        set(
            &mut f,
            "TEHAS_PLUGIN=on\n",
            "TEHAS_PLUGIN=on\nTEHAS_PLUGINS_OFF=a\n",
        );
        let (got, _) = go(&mut f, (None, None), &mut yes, &mut 0);
        assert!(got.unwrap().contains("and stays off"));
    }

    #[test]
    fn a_number_of_tokens_is_kept_and_a_running_update_waited_for() {
        let mut f = factory(r#""product", "model:9""#);
        set(
            &mut f,
            &format!("{A} product"),
            &format!("{A} product model:5000"),
        );
        let home = tehas_core::home::Home::new(f.home());
        fs::create_dir_all(home.state_dir()).unwrap();
        let lock = fs::File::create(home.state(tehas_core::home::State::UpdateLock)).unwrap();
        lock.lock().unwrap();
        let mut steps = 0;
        let (got, _) = go(&mut f, (None, Some(C)), &mut unasked, &mut steps);
        assert_eq!((got.unwrap_err().0, steps), (75, 0));
        assert_eq!(f.file(), f.text);
        lock.unlock().unwrap();
        let (got, _) = go(&mut f, (None, Some(C)), &mut unasked, &mut steps);
        assert!(got.is_ok(), "{got:?}");
        assert!(f.file().contains(&format!("'{C} product model:5000'")));
        // Kept for the step, should the repository be silent by then.
        let kept = versions::read(&f.home(), "a");
        assert_eq!(kept.stands(URL, "v1.1.0", C), Ok(None));
    }
}
