//! `tehas plugin enable <address>[@<version>|@<commit>]`: a plugin turned on
//! after one yes. Its name is its manifest's, so its commit is fetched to a
//! scratch folder first, and a no leaves nothing of it on the host. A plugin
//! that was turned off comes on again from the host's own copy.

use super::account::WithAccount;
use super::change::{agreed, hold, less, managed, still, unwritten, Given};
use super::exec::Exec;
use super::raise::{self, Goal, Person, Step, Vetted};
use super::{prepare, review, versions};
use crate::instance_file::{self, Change, Refused};
use std::fs;
use std::path::{Path, PathBuf};
use tehas_core::plugin::state::Word;
use tehas_core::plugin::{self, version_pin, At, Entry, Pin, Pinned};
use tehas_core::settings::load::Host;
use tehas_core::{exit, features, grammar};

const PLUGINS: &str = "TEHAS_PLUGINS";
const OFF: &str = "TEHAS_PLUGINS_OFF";
const SWITCH: &str = "TEHAS_PLUGIN";

/// What the plugin is called until its manifest has said its name.
const UNNAMED: &str = "new";

/// What the command was asked for.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub url: &'a str,
    /// The version's tag or the commit; None: the newest final release.
    pub at: Option<&'a str>,
    pub yes: Option<&'a str>,
    pub tokens: Option<u64>,
}

/// The address and the version or commit of `word`, or why TEHAS_PLUGINS
/// would not take it.
pub fn address(word: &str) -> Result<(String, Option<String>), String> {
    let is_at = |at: &str| grammar::commit_id(at) || version_pin::is_tag(at);
    let (url, at) = match word.rsplit_once('@') {
        Some((url, at)) if is_at(at) => (url, Some(at)),
        Some((url, _)) if url.trim_start_matches("https://").contains('/') => {
            return Err(
                "after the @ comes a version's tag, v<major>.<minor>.<patch>, or the whole commit"
                    .to_string(),
            );
        }
        _ => (word, None),
    };
    if url.contains(char::is_whitespace) {
        return Err("an address has no blanks".to_string());
    }
    let entry = format!("{UNNAMED}={url}@{}", at.unwrap_or("v0.0.0"));
    let front = format!("{UNNAMED}: ");
    plugin::entries_of(&entry, 1)
        .map_err(|why| why.strip_prefix(&front).unwrap_or(&why).to_string())?;
    Ok((url.to_string(), at.map(str::to_string)))
}

/// A folder that stands in for the home while a plugin is only looked at.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn failed(why: String) -> Refused {
    let why = why.strip_prefix(&format!("{UNNAMED}: ")).unwrap_or(&why);
    Refused(exit::FAILED, format!("{why}; nothing is written"))
}

fn no(why: String) -> Refused {
    Refused(exit::NO, format!("{why}; nothing is written"))
}

/// Where the plugin at `url` goes: `at`, or the newest final release.
fn goal(x: &mut dyn Exec, work: &Path, url: &str, at: Option<&str>) -> Result<Goal, Refused> {
    match at {
        Some(commit) if grammar::commit_id(commit) => Ok(Goal {
            commit: commit.to_string(),
            tag: None,
        }),
        Some(tag) => {
            let now = tehas_core::time::now();
            let commit = versions::named(x, work, (UNNAMED, url, tag), now).map_err(failed)?;
            Ok(Goal {
                commit,
                tag: Some(tag.to_string()),
            })
        }
        None => {
            let newest = raise::newest(x, url).map_err(failed)?;
            let (tag, commit) = newest.ok_or_else(|| {
                no(format!(
                    "{url} names no final release: name a version or a commit after an @, or push a tag such as v0.1.0"
                ))
            })?;
            Ok(Goal {
                commit,
                tag: Some(tag),
            })
        }
    }
}

/// The commit fetched to `work`, and the name its manifest gives the plugin.
fn name(x: &mut dyn Exec, work: &Path, url: &str, commit: &str) -> Result<String, Refused> {
    let pin = Pin {
        name: UNNAMED.to_string(),
        url: url.to_string(),
        commit: commit.to_string(),
    };
    prepare::fetched(x, work, &pin, commit).map_err(failed)?;
    let read = prepare::read(x, work, UNNAMED, commit).map_err(|why| failed(why.into()))?;
    let name = read.raw["name"].as_str().filter(|n| plugin::is_name(n));
    if read.raw.is_null() {
        return Err(no("its tehas-plugin.json is no JSON".to_string()));
    }
    let name = name.ok_or_else(|| {
        no("its tehas-plugin.json gives no plugin name: 1 to 12 characters of a-z and 0-9, a letter first".to_string())
    })?;
    // Fetched once: the review reads the folder of the plugin's own name.
    fs::rename(prepare::dir(work, UNNAMED), prepare::dir(work, name))
        .map_err(|e| failed(format!("the scratch folder: {e}")))?;
    Ok(name.to_string())
}

fn at_of(entry: &Entry) -> &str {
    match &entry.at {
        At::Commit(at) | At::Version(at) => at,
    }
}

/// The answer for a plugin that the settings have on: `update` moves it.
fn on_already(of: &Pinned, asked: &Asked, person: &mut Person) -> Result<String, Refused> {
    let (name, at) = (&of.entry.name, at_of(&of.entry));
    let to = asked.at.unwrap_or(at);
    let how = format!("tehas plugin update {name} {to}");
    if to != at || asked.tokens.is_some() || of.pin.is_none() {
        return Err(Refused(
            exit::USAGE,
            format!("TEHAS_PLUGINS has {name} at {at} already; nothing is written: run {how}"),
        ));
    }
    if asked.yes.is_some() {
        let runs = of.pin.as_ref().map(|p| p.commit.as_str());
        agreed((runs, "the settings run it at"), asked.yes, person.ask)?;
    }
    Ok(format!(
        "TEHAS_PLUGINS has {name} at {at} already; nothing is written. If it is not on, run {how}"
    ))
}

/// Whether the host built the plugin `name` at `commit` and has it on. Its
/// hooks and skills are taken as soon as the settings turn plugins on; only a
/// view waits for the menu and the gate.
fn built(home: &Path, name: &str, commit: &str) -> bool {
    let state = prepare::read_state(home, name);
    state.is_some_and(|s| s.state == Word::Ready && s.commit == commit)
        && prepare::read_enablement(home, name).is_some_and(|e| e.enabled)
}

/// What a person reads of a factory whose plugins the lines turn on.
fn switched(get: &dyn Fn(&str) -> String, home: &Path, others: &[&Pinned], person: &mut Person) {
    (person.tell)("Plugins are off in this factory: TEHAS_PLUGIN=on turns all of them on.");
    if !others.is_empty() {
        let named = |p: &&Pinned| {
            let pin = p.pin.as_ref();
            let before = if pin.is_some_and(|pin| built(home, &pin.name, &pin.commit)) {
                ", built here before: its hooks and skills act once the lines are written"
            } else {
                ""
            };
            format!(
                "It starts {} too ({}@{}){before}",
                p.entry.name,
                p.entry.url,
                at_of(&p.entry)
            )
        };
        others.iter().map(named).for_each(|l| (person.tell)(&l));
    }
    for needs in ["TEHAS_DOMAIN", "TEHAS_PLUGIN_ACCESS"] {
        if get(needs).is_empty() {
            (person.tell)(&format!(
                "{needs} is not set: the gate of the views, which tehas update installs, does not start without it"
            ));
        }
    }
}

/// The verb, run. Ok is what is said at the end. `x` has the app's account by
/// its type, so that a private repository is asked with it.
pub fn run(
    x: &mut WithAccount,
    host: &mut dyn Host,
    g: &Given,
    (look, vetted): (&review::Given, &Vetted),
    asked: Asked,
    person: &mut Person,
    step: &mut Step,
) -> Result<String, Refused> {
    let (get, url) = (look.get, asked.url);
    let usage = |why: String| Refused(exit::USAGE, why);
    let home = g.start.text("HOME");
    managed(get, Path::new(&home), false).map_err(|why| Refused(exit::SETTINGS, why))?;
    let pinned = plugin::pinned_of(get, super::allowed(get)).map_err(usage)?;
    let off = plugin::off_list(&get(OFF)).map_err(usage)?;
    let is_off = |name: &str| off.iter().any(|n| n == name);
    let on = features::on_in("plugins", get);
    let here = pinned.iter().find(|p| p.entry.url == url);
    if let Some(of) = here.filter(|p| on && !is_off(&p.entry.name)) {
        return on_already(of, &asked, person);
    }
    let work = Scratch(review::scratch_dir().map_err(failed)?);
    // One that is there and off comes back as it was, unless a version is
    // named: from the host's own store, so a silent repository is no matter.
    let stored = here.filter(|_| asked.at.is_none());
    let stored = stored.and_then(|p| Some((p, p.pin.as_ref()?)));
    let (from, goal, name) = match stored {
        Some((of, pin)) => {
            let goal = Goal {
                commit: pin.commit.clone(),
                tag: of.version().map(str::to_string),
            };
            (g.home, goal, pin.name.clone())
        }
        None => {
            let at = asked.at.or(here.map(|p| at_of(&p.entry)));
            let goal = goal(x, &work.0, url, at)?;
            let name = name(x, &work.0, url, &goal.commit)?;
            (work.0.as_path(), goal, name)
        }
    };
    let of = pinned.iter().find(|p| p.entry.name == name);
    if let Some(of) = of.filter(|p| p.entry.url != url) {
        return Err(no(format!(
            "it is called {name}, and TEHAS_PLUGINS has a {name} of {}",
            of.entry.url
        )));
    }
    if let Some(of) = here.filter(|p| p.entry.name != name) {
        return Err(no(format!(
            "it is called {name}, and TEHAS_PLUGINS has {url} as {}",
            of.entry.name
        )));
    }
    let pin = of.and_then(|p| p.pin.clone()).unwrap_or_else(|| Pin {
        name: name.clone(),
        url: url.to_string(),
        commit: goal.commit.clone(),
    });
    let look = review::Given {
        home: from,
        vetted: vetted(&name, &goal.commit),
        ..*look
    };
    let set = of.is_some_and(|p| at_of(&p.entry) == goal.at());
    let mut r = raise::judged(x, g.home, &look, (&pin, &goal, set), person)?;
    // Before the question: Ctrl-C at it is a no, and ends without a drop.
    drop(work);
    let added = raise::added(&r);
    let tokens = (r.grants.as_ref().and_then(|g| g.tokens), asked.tokens);
    let budget = raise::budget(&r, asked.tokens, &goal)?;

    let entry = format!("{name}={url}@{}", goal.at());
    let front = format!("{name}=");
    let was = get(PLUGINS);
    let kept = was.split_ascii_whitespace();
    let mut entries: Vec<&str> = kept
        .map(|w| if w.starts_with(&front) { &entry } else { w })
        .collect();
    if of.is_none() {
        entries.push(&entry);
    }
    let entries = entries.join(" ");
    plugin::entries_of(&entries, super::allowed(get)).map_err(no)?;
    let mut changes: Vec<Change> = vec![
        (PLUGINS.to_string(), Some(entries)),
        raise::granted(&r, &name, &goal, budget.as_ref())?,
    ];
    if is_off(&name) {
        changes.push((OFF.to_string(), less(&get(OFF), &|w| w == name)));
    }
    if !on {
        changes.push((SWITCH.to_string(), Some("on".to_string())));
    }
    let who = "tehas plugin enable";
    let edit =
        instance_file::checked(who, &changes, g.start, g.uid, g.bash, host).map_err(unwritten)?;
    still(&edit, &changes, get)?;

    r.grants = budget;
    let how = format!("{who} {url}@{}", goal.at());
    raise::told(&r, &added, tokens, &how, person);
    (person.tell)(&format!("enable {name}. In instance.env:"));
    for line in instance_file::shown(&changes) {
        (person.tell)(&line);
    }
    let others = pinned.iter().filter(|p| !on && p.entry.name != name);
    let others: Vec<&Pinned> = others.filter(|p| !is_off(&p.entry.name)).collect();
    if !on {
        switched(get, g.home, &others, person);
    }
    if let (Some(tag), Some(_)) = (&goal.tag, stored) {
        (person.tell)(&format!(
            "This is the commit that {tag} was granted at; the update asks the repository whether the tag is still there"
        ));
    }
    let yes = asked.yes == Some(goal.commit.as_str());
    raise::beyond_yes(yes, &added, tokens)?;
    if yes && !others.is_empty() {
        let why = "it starts other plugins too, and --yes does not answer for them";
        return Err(Refused(
            exit::NO,
            format!("{why}; nothing is written: {}", raise::BY_HAND),
        ));
    }
    let is = (Some(goal.commit.as_str()), "the version asked for is at");
    agreed(is, asked.yes, person.ask)?;
    let _held = hold(g.home)?;
    edit.write().map_err(unwritten)?;
    if let (Some(tag), None) = (&goal.tag, stored) {
        // Only for a repository that is silent when the step asks it again.
        let at = (name.as_str(), url, tag.as_str());
        let now = tehas_core::time::now();
        if let Err(why) = versions::remember(g.home, at, &goal.commit, now) {
            (person.tell)(&why);
        }
    }
    if !on && built(g.home, &name, &goal.commit) {
        return Ok(format!(
            "{name} was built here before, so its hooks and skills act from now on. Its views do NOT run yet: run tehas update"
        ));
    }
    if !on {
        return Ok(format!(
            "{name} is NOT running yet: plugins were off in this factory, and the settings turn them on now. Run tehas update"
        ));
    }
    raise::applied(x, (&name, &goal.commit), person, step)?;
    let waits = prepare::waiting(g.home, &name);
    Ok(format!("{name} is on at {}{waits}", goal.shown()))
}

#[cfg(test)]
mod tests {
    use super::super::change::Factory;
    use super::super::exec::fake::{fails, ok, Fake};
    use super::super::prepare::tests::{commit_files, manifest, skills_manifest};
    use super::super::update;
    use super::*;
    use tehas_core::env_file;
    use tehas_core::models::ModelFile;
    use tehas_core::plugin::enablement::Enablement;
    use tehas_core::plugin::state::State;

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";
    const URL: &str = "https://github.com/acme/c";

    /// The factory of `change`, with a plugin `c` in a repository beside it:
    /// v1.0.0 at [`C`], which asks what `asks` says. `was` is `is` in the file.
    fn factory(asks: &str, (was, is): (&str, &str)) -> Factory {
        let mut f = Factory::new("");
        assert!(f.text.contains(was));
        f.text = f.text.replace(was, is);
        fs::write(f.d.join("instance/instance.env"), &f.text).unwrap();
        for what in [
            "init",
            "config",
            "fetch",
            "cat-file -e",
            "update-ref",
            "ls-tree",
        ] {
            f.x.on(what, ok(""));
        }
        called(&mut f.x, C, asks, "c");
        called(&mut f.x, A, r#""product""#, "a");
        let tag = format!("{C}\trefs/tags/v1.0.0\n");
        f.x.on("ls-remote", ok(&tag));
        f
    }

    fn called(x: &mut Fake, commit: &str, asks: &str, name: &str) {
        let m = manifest(asks).replace("floorplan", name);
        commit_files(x, commit, &[("tehas-plugin.json", &m)]);
    }

    type Got = (Result<String, (u8, String)>, String, u32);

    fn go(f: &mut Factory, asked: Asked, ask: &mut dyn FnMut() -> Option<String>) -> Got {
        let (home, start, text) = (f.home(), f.start(), f.text.clone());
        // As the load gives them: a switch is 1 or 0.
        let get = |n: &str| match (n, env_file::value(&text, n)) {
            (SWITCH, on) => i32::from(on.as_deref() == Some("on")).to_string(),
            (_, value) => value.unwrap_or_default(),
        };
        let given = Given {
            home: &home,
            start: &start,
            uid: "1000",
            bash: "bash",
            forget: &|_, _| panic!("nothing is to be forgotten"),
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
        let (mut told, mut steps) = (String::new(), 0);
        let person = &mut Person {
            ask,
            tell: &mut |l| told = format!("{told}{l}\n"),
        };
        let file = f.d.join("instance/instance.env");
        // The step builds every plugin that the file has on.
        let step = &mut |_: &mut dyn Exec| {
            steps += 1;
            let text = fs::read_to_string(&file).unwrap();
            let get = |n: &str| env_file::value(&text, n).unwrap_or_default();
            let off = plugin::off_list(&get(OFF)).unwrap();
            let mut said = update::Said::default();
            for p in plugin::pinned_of(&get, 9).unwrap() {
                if let Some(pin) = p.pin.filter(|p| !off.contains(&p.name)) {
                    said.came.push(update::Came {
                        name: pin.name,
                        commit: pin.commit,
                        refusal: None,
                    });
                }
            }
            said
        };
        let mut host = crate::settings::quiet_host("bash");
        let with = (&look, &(|_: &str, _: &str| None) as &Vetted);
        let x = &mut WithAccount::of_no_app(&mut f.x);
        let got = run(x, &mut host, &given, with, asked, person, step);
        (got.map_err(|Refused(rc, why)| (rc, why)), told, steps)
    }

    fn asked<'a>(at: Option<&'a str>, yes: Option<&'a str>) -> Asked<'a> {
        Asked {
            url: URL,
            at,
            yes,
            tokens: None,
        }
    }

    fn yes() -> Option<String> {
        Some("yes\n".to_string())
    }

    fn unasked() -> Option<String> {
        panic!("nobody is to be asked")
    }

    const AS_IT_IS: (&str, &str) = ("", "");

    #[test]
    fn a_plugin_is_turned_on_with_the_lines_that_were_shown() {
        for (at, entry) in [(None, "v1.0.0"), (Some("v1.0.0"), "v1.0.0"), (Some(C), C)] {
            let mut f = factory(r#""product", "model:9000""#, AS_IT_IS);
            let (got, told, steps) = go(&mut f, asked(at, None), &mut yes);
            assert!(got.as_ref().unwrap().starts_with("c is on at "), "{got:?}");
            assert_eq!(steps, 1);
            let grants = format!("TEHAS_PLUGIN_GRANTS_C='{C} product model:9000'");
            let entry = format!(" c={URL}@{entry}'");
            for text in [&told, &f.file()] {
                assert!(text.contains(&grants) && text.contains(&entry), "{text}");
            }
            assert!(f.file().starts_with(&f.text[..60]));
        }
    }

    #[test]
    fn a_skill_that_no_chat_shows_is_named_before_the_question() {
        let mut f = factory(r#""product""#, AS_IT_IS);
        let m = skills_manifest().replace("floorplan", "c");
        let skill = "---\nname: grill\ndescription: Grill\n---\nAsk.\n";
        let files = [("tehas-plugin.json", &*m), ("skills/grill/SKILL.md", skill)];
        commit_files(&mut f.x, C, &files);
        let no = &mut || Some("no\n".to_string());
        let (got, told, _) = go(&mut f, asked(None, None), no);
        assert_eq!(got.unwrap_err().0, 75);
        assert!(
            told.contains("no chat shows it: its author names"),
            "{told}"
        );
    }

    /// A plugin whose hook would hold every start is never turned on here.
    #[test]
    fn a_start_hook_is_refused_before_the_question() {
        const HOOK: &str = "hook:before:cycle.started";
        let mut f = factory(r#""product""#, AS_IT_IS);
        let hooks = format!(r#""hooks": [{{"at": "{HOOK}", "entry": "dist/hook/b.js"}}], "asks""#);
        let m = manifest(&format!("\"{HOOK}\"")).replace("floorplan", "c");
        let m = m.replace("\"asks\"", &hooks);
        let files = [
            ("tehas-plugin.json", &*m),
            ("dist/hook/b.js", "export {};\n"),
        ];
        commit_files(&mut f.x, C, &files);
        let ask = &mut || panic!("it was asked");
        let (got, _, steps) = go(&mut f, asked(None, None), ask);
        let no = got.unwrap_err();
        assert!(no.0 == exit::NO && no.1.contains("not grantable in this release"));
        assert_eq!((steps, f.file()), (0, f.text.clone()));
    }

    #[test]
    fn a_no_leaves_nothing_on_the_host() {
        let mut f = factory(r#""product""#, AS_IT_IS);
        for (answer, rc) in [(Some("no\n"), 75), (None, 75)] {
            let ask = &mut || answer.map(str::to_string);
            let (got, _, steps) = go(&mut f, asked(None, None), ask);
            assert_eq!((got.unwrap_err().0, steps), (rc, 0));
        }
        assert_eq!(f.file(), f.text);
        assert!(!prepare::dir(&f.home(), "c").exists());
        assert!(!prepare::dir(&f.home(), UNNAMED).exists());
        let work = Scratch(review::scratch_dir().unwrap());
        let at = work.0.clone();
        assert!(at.is_dir());
        drop(work);
        assert!(!at.exists());
    }

    #[test]
    fn what_cannot_be_turned_on_is_refused_before_the_question() {
        let v1 = Some("v1.0.0");
        for (asks, name, says) in [
            (r#""product", "every:1h""#, "c", "leaves out every:1h"),
            (r#""no-such-ask""#, "c", "is refused"),
            (
                r#""product""#,
                "a",
                "TEHAS_PLUGINS has a a of https://github.com/acme/a",
            ),
            (r#""product""#, "Not/A.Name", "gives no plugin name"),
            (r#""product""#, "token", "another name"),
        ] {
            let mut f = factory(asks, AS_IT_IS);
            called(&mut f.x, C, asks, name);
            let (got, _, _) = go(&mut f, asked(v1, None), &mut unasked);
            let (rc, why) = got.unwrap_err();
            assert!(rc == 3 && why.contains(says), "{name}: {why}");
            assert_eq!(f.file(), f.text);
        }
        for (tokens, says) in [(9001, "more than that"), (400, "")] {
            let mut f = factory(r#""model:9000""#, AS_IT_IS);
            let less = Asked {
                tokens: Some(tokens),
                ..asked(v1, None)
            };
            let (got, told, _) = go(&mut f, less, &mut yes);
            match got {
                Ok(_) => assert!(told.contains("model:400'") && f.file().contains("model:400'")),
                Err((rc, why)) => assert!(rc == 3 && !says.is_empty() && why.contains(says)),
            }
        }
        let mut f = factory(r#""product""#, AS_IT_IS);
        f.x.rules.retain(|(what, _, _)| what != "ls-remote");
        f.x.on("ls-remote", ok(&format!("{C}\trefs/tags/v2.0.0-rc.1\n")));
        assert_eq!(
            go(&mut f, asked(None, None), &mut unasked).0.unwrap_err().0,
            3
        );
        f.x.rules.retain(|(what, _, _)| what != "ls-remote");
        // Nothing is written on a failed question, a moved repository's too.
        for end in [
            "could not resolve host",
            "the requested URL returned error: 301",
        ] {
            f.x.rules.retain(|(what, _, _)| what != "ls-remote");
            f.x.on("ls-remote", fails(end));
            for at in [None, v1] {
                let (rc, why) = go(&mut f, asked(at, None), &mut unasked).0.unwrap_err();
                assert!(rc == 1 && !why.contains("new:"), "{why}");
                assert_eq!(f.file(), f.text);
            }
        }
    }

    #[test]
    fn a_yes_given_beforehand_is_not_for_what_nobody_granted() {
        let mut f = factory(r#""product""#, AS_IT_IS);
        for (yes, says) in [
            (C, "more than it was granted (product)"),
            (A, "--yes names"),
        ] {
            let (rc, why) = go(&mut f, asked(None, Some(yes)), &mut unasked)
                .0
                .unwrap_err();
            assert!(rc == 3 && why.contains(says), "{why}");
        }
        assert_eq!(f.file(), f.text);
        // A script's way: the refusal points at the lines, all of them told.
        let (got, told, _) = go(&mut f, asked(None, Some(C)), &mut unasked);
        assert!(got
            .unwrap_err()
            .1
            .contains("write the lines above to instance.env"));
        assert!(
            told.contains(&format!("  TEHAS_PLUGIN_GRANTS_C='{C} product'\n")),
            "{told}"
        );
        assert!(told.contains(&format!(" c={URL}@v1.0.0'\n")), "{told}");
        let mut f = factory("", AS_IT_IS);
        let (got, _, _) = go(&mut f, asked(None, Some(C)), &mut unasked);
        assert!(got.is_ok(), "{got:?}");
    }

    #[test]
    fn a_factory_with_plugins_off_is_told_what_else_starts() {
        let off = ("TEHAS_PLUGIN=on\n", "TEHAS_PLUGIN=off\n");
        let mut f = factory("", off);
        let (got, _, _) = go(&mut f, asked(None, Some(C)), &mut unasked);
        let (rc, why) = got.unwrap_err();
        assert!(rc == 3 && why.contains("starts other plugins"), "{why}");
        let (got, told, steps) = go(&mut f, asked(None, None), &mut yes);
        assert!(got.unwrap().starts_with("c is NOT running yet"));
        assert_eq!(steps, 0);
        let others = format!("It starts a too (https://github.com/acme/a@{A})\nIt starts b too (");
        assert!(
            told.contains(&others) && told.contains("  TEHAS_PLUGIN=on\n"),
            "{told}"
        );
        assert!(f.file().contains("\nTEHAS_PLUGIN=on\n"));
        for needs in ["TEHAS_DOMAIN is not set", "TEHAS_PLUGIN_ACCESS is not set"] {
            assert!(told.contains(needs), "{told}");
        }
        // One that was built before acts at once, and that is said.
        let mut f = factory("", off);
        prepare::write_state(&f.home(), "a", &State::new(Word::Ready, A)).unwrap();
        let (_, told, _) = go(&mut f, asked(None, None), &mut yes);
        assert!(
            told.contains(&format!("a@{A}), built here before")),
            "{told}"
        );
        let url = "https://github.com/acme/a";
        let a = Asked {
            url,
            ..asked(None, None)
        };
        let mut f = factory("", off);
        prepare::write_state(&f.home(), "a", &State::new(Word::Ready, A)).unwrap();
        let (got, _, _) = go(&mut f, a, &mut yes);
        assert!(got.unwrap().contains("hooks and skills act from now on"));
        // Turned off before the plugins were: nothing of it acts yet.
        let mut f = factory("", off);
        prepare::write_state(&f.home(), "a", &State::new(Word::Ready, A)).unwrap();
        prepare::write_enablement(&f.home(), "a", &Enablement::off("test-off")).unwrap();
        let (got, _, _) = go(&mut f, a, &mut yes);
        assert!(got.unwrap().starts_with("a is NOT running yet"));
        // One that the off-list names does not start.
        let off = ("TEHAS_PLUGIN=on\n", "TEHAS_PLUGINS_OFF='a b'\n");
        let mut f = factory("", off);
        let (got, told, _) = go(&mut f, asked(None, Some(C)), &mut unasked);
        assert!(got.is_ok() && !told.contains("It starts"), "{got:?}");
    }

    #[test]
    fn a_plugin_that_was_turned_off_comes_back_as_it_was() {
        let url = "https://github.com/acme/a";
        let a = |at, yes| Asked {
            url,
            ..asked(at, yes)
        };
        let mut f = factory(
            "",
            (
                "TEHAS_PLUGIN=on\n",
                "TEHAS_PLUGIN=on\nTEHAS_PLUGINS_OFF='a b'\n",
            ),
        );
        // From the host's own store: nobody asks its repository.
        for net in ["ls-remote", "fetch --quiet"] {
            f.x.rules.retain(|(what, _, _)| what != net);
            f.x.on(net, fails("could not resolve host"));
        }
        let repo = prepare::dir(&f.home(), "a").join("repo.git");
        fs::write(repo.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let (got, _, _) = go(&mut f, a(None, Some(A)), &mut unasked);
        assert_eq!(got, Ok(format!("a is on at {A}")));
        let on = f
            .text
            .replace("TEHAS_PLUGINS_OFF='a b'", "TEHAS_PLUGINS_OFF=b");
        assert_eq!(f.file(), on);
        // On in the settings: nothing to do here, or `update`'s to do.
        f.text = on;
        let (got, _, _) = go(&mut f, a(None, None), &mut unasked);
        assert!(got.unwrap().contains("already; nothing is written"));
        let (rc, why) = go(&mut f, a(Some("v1.0.0"), None), &mut unasked)
            .0
            .unwrap_err();
        assert!(
            rc == 64 && why.contains("run tehas plugin update a v1.0.0"),
            "{why}"
        );
        assert_eq!(
            go(&mut f, a(None, Some(C)), &mut unasked).0.unwrap_err().0,
            3
        );
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn an_address_is_one_that_the_settings_take() {
        let is = |url: &str, at: Option<&str>| Ok((url.to_string(), at.map(str::to_string)));
        assert_eq!(address(URL), is(URL, None));
        assert_eq!(
            address(&format!("{URL}@v1.0.0-rc.1")),
            is(URL, Some("v1.0.0-rc.1"))
        );
        assert_eq!(address(&format!("{URL}@{C}")), is(URL, Some(C)));
        for bad in [
            "c",
            "http://github.com/acme/c",
            "https://me@github.com/acme/c",
            "https://github.com/acme/../c",
            "https://github.com/acme/c@main",
            "https://github.com/acme/c@v1.0.0 d=https://github.com/acme/d",
        ] {
            let why = address(bad).unwrap_err();
            assert!(!why.contains("new"), "{bad}: {why}");
            assert_eq!(
                why.starts_with("after the @"),
                bad.contains("/c@"),
                "{bad}: {why}"
            );
        }
    }
}
