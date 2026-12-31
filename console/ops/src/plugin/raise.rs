//! `tehas plugin update <name> [<version>|<commit>]`: a pinned plugin moved to
//! another version after one yes. What is written is what the review of that
//! commit says to write. The commit shown is the commit written: a tag that
//! moves after the question changes no line.

use super::account::WithAccount;
use super::change::{agreed, hold, managed, still, undone, unwritten, Given};
use super::exec::{Cmd, Exec, Git};
use super::{prepare, review, update, versions};
use crate::instance_file::{self, Change, Refused};
use std::path::Path;
use tehas_core::plugin::review::{grants_line, left_out, tokens_asked};
use tehas_core::plugin::state::Word;
use tehas_core::plugin::version_pin::{self, newer};
use tehas_core::plugin::{self, ask_v2, fetch, vetted, At, Grants, Pin, Pinned};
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
    /// The tokens a run may spend, where the person names a number.
    pub tokens: Option<u64>,
}

/// Where the plugin goes: the commit, and the tag when a version names it.
pub(super) struct Goal {
    pub commit: String,
    pub tag: Option<String>,
}

impl Goal {
    /// The word that names it in the settings and on the command line.
    pub fn at(&self) -> &str {
        self.tag.as_ref().unwrap_or(&self.commit)
    }

    /// How a person is told of it: the tag with its commit.
    pub fn shown(&self) -> String {
        match &self.tag {
            Some(tag) => format!("{tag} ({})", self.commit),
            None => self.commit.clone(),
        }
    }
}

/// The newest final release of the repository at `url`.
pub fn newest(x: &mut dyn Exec, url: &str) -> Result<Option<(String, String)>, String> {
    let done = x.run(&Cmd {
        git: Git::Stranger,
        asks: Some(url.to_string()),
        ..Cmd::new("timeout", fetch::tags(url))
    });
    if !done.ok {
        let asked = "it was asked without an account: ";
        let ahead = if done.why.is_none() { asked } else { "" };
        let why = format!("{ahead}{}", done.told());
        return Err(format!("{url} did not say which releases it has: {why}"));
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
                        "{} names no final release: name a version or a commit, or push a tag such as v0.1.0; nothing is written",
                        e.url
                    ),
                ));
            };
            // Without a version named, nothing goes back.
            if of.version().is_some_and(|at| at != tag && !newer(&tag, at)) {
                if asked.tokens.is_some() {
                    return Err(Refused(
                        exit::NO,
                        format!(
                            "{} is pinned at {}, and the newest final release is {tag}: name the version that --tokens is for; nothing is written",
                            e.name,
                            of.version().unwrap_or_default()
                        ),
                    ));
                }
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
pub(super) fn added(r: &review::Review) -> Vec<String> {
    let has = |ask: &str| {
        let cap = ask_v2(ask).ok();
        cap.is_some_and(|c| r.grants.as_ref().is_some_and(|g| g.caps.contains(&c)))
    };
    let asks = r.asks().iter();
    asks.filter(|a| !has(a)).cloned().collect()
}

/// `tehas plugin` lists the names; `enable` takes an address.
pub(super) const NONE_SUCH: &str = "TEHAS_PLUGINS names no such plugin: tehas plugin lists them, and tehas plugin enable <address> turns a new one on";
const NOT_ALL: &str = "a plugin was refused or could not be read, as said above";

/// The step, and what became of the plugin `name` at `commit`: Ok when it is
/// served there. The step is asked and not `state.json`, which can be an
/// older one. A step that refused another plugin alone is told.
pub(super) fn applied(
    x: &mut dyn Exec,
    (name, commit): (&str, &str),
    person: &mut Person,
    step: &mut Step,
) -> Result<(), Refused> {
    let said = step(x);
    said.lines.iter().for_each(|l| (person.tell)(l));
    let came = said.came.iter().find(|c| c.name == name);
    match came.filter(|c| c.commit == commit) {
        None => return Err(undone(format!("{name} is not built at {commit}"))),
        // The reason says what to do: mostly another update ends the same.
        Some(update::Came {
            refusal: Some(why), ..
        }) => {
            return Err(Refused(
                exit::FAILED,
                format!("the settings are written, but {name} is refused at {commit}: {why}"),
            ))
        }
        Some(_) => {}
    }
    if !said.unapplied.is_empty() {
        return Err(undone(said.unapplied.join("; ")));
    }
    if said.refused {
        (person.tell)(NOT_ALL);
    }
    Ok(())
}

/// The step for a plugin that TEHAS_PLUGINS_OFF names, which builds nothing
/// of it.
fn kept_off(
    x: &mut dyn Exec,
    home: &Path,
    name: &str,
    person: &mut Person,
    step: &mut Step,
) -> Result<(), Refused> {
    let mut said = step(x);
    said.lines.iter().for_each(|l| (person.tell)(l));
    if update::serves(home, name) {
        said.unapplied.push(format!("{name} is still served"));
    }
    if !said.unapplied.is_empty() {
        return Err(undone(said.unapplied.join("; ")));
    }
    if said.refused {
        (person.tell)(NOT_ALL);
    }
    Ok(())
}

/// The grants whose tokens the new line goes by: the ones there are, with the
/// number the person names in place of theirs.
pub(super) fn budget(
    r: &review::Review,
    tokens: Option<u64>,
    goal: &Goal,
) -> Result<Option<Grants>, Refused> {
    let no = |why: String| Err(Refused(exit::NO, format!("{why}; nothing is written")));
    let most = tokens_asked(r.asks());
    if most == Some(None) {
        return no(
            "it asks for the model with no number of tokens that a grant can hold, 1 to 999999999"
                .to_string(),
        );
    }
    let Some(n) = tokens else {
        return Ok(r.grants.clone());
    };
    match most {
        None => no("it does not ask for the model, so --tokens gives nothing".to_string()),
        Some(Some(most)) if n > most => no(format!(
            "it asks for model:{most}, and --tokens {n} is more than that"
        )),
        Some(_) => Ok(Some(Grants {
            tokens,
            ..r.grants.clone().unwrap_or_else(|| Grants {
                commit: goal.commit.clone(),
                caps: Vec::new(),
                tokens,
                words: Vec::new(),
            })
        })),
    }
}

/// The review of the `goal` of `pin`, which the settings name already when
/// `set`. One that would not run in this factory, whose home is `home`, is
/// told and refused.
pub(super) fn judged(
    x: &mut dyn Exec,
    home: &Path,
    look: &review::Given,
    (pin, goal, set): (&Pin, &Goal, bool),
    person: &mut Person,
) -> Result<review::Review, Refused> {
    let mut r = review::review(x, look, pin, &goal.commit)
        .map_err(|why| Refused(exit::FAILED, format!("{why}; nothing is written")))?;
    if let Some(tag) = &goal.tag {
        r = r.of_version(tag);
    }
    r.set = set;
    // The plugins' step asks this too, after the lines are written.
    let manifest = r.reading.manifest.as_ref();
    let unmet = manifest.and_then(|m| prepare::tehas_unmet(home, m));
    r.reading.refusals.extend(unmet);
    let refusals = r.refusals();
    if refusals.is_empty() {
        return Ok(r);
    }
    r.text().iter().for_each(|l| (person.tell)(l));
    Err(Refused(
        exit::NO,
        format!(
            "{} is refused: {}; nothing is written",
            goal.shown(),
            refusals.join("; ")
        ),
    ))
}

/// What a person reads before the question: the review, what is asked beyond
/// the grants, the model's tokens and what was not checked. `had` is the
/// number the plugin had, `tokens` the one named now, and `how` the command
/// that gives another.
pub(super) fn told(
    r: &review::Review,
    added: &[String],
    (had, tokens): (Option<u64>, Option<u64>),
    how: &str,
    person: &mut Person,
) {
    r.text().iter().for_each(|l| (person.tell)(l));
    if !added.is_empty() {
        (person.tell)(&format!(
            "asked for and not granted before: {}",
            added.join(", ")
        ));
    }
    if let Some(Some(most)) = tokens_asked(r.asks()) {
        let gets = tokens.or(had).unwrap_or(most).min(most);
        if let Some(had) = had.filter(|had| *had != gets) {
            (person.tell)(&format!("it had model:{had}; it gets model:{gets}"));
        }
        if gets < most {
            (person.tell)(&format!(
                "it asks for model:{most}; it gets model:{gets}. To give it more: {how} --tokens <number>"
            ));
        }
    }
    for (line, why) in &r.left {
        (person.tell)(&format!("not checked here: {line}: {why}"));
    }
    (person.tell)("Everyone signed in to a plugin's view signs in again.");
}

/// What is left where `--yes` does not answer, a host that a script sets up
/// among them. The lines are told before each refusal that says so.
pub(super) const BY_HAND: &str =
    "run it without --yes, or write the lines above to instance.env yourself and run tehas update";

/// What `--yes` with the goal's own commit still does not answer for: an ask
/// that was not granted, and more tokens. One with another commit is refused
/// by [`agreed`].
pub(super) fn beyond_yes(
    yes: bool,
    added: &[String],
    (had, tokens): (Option<u64>, Option<u64>),
) -> Result<(), Refused> {
    let no = |why: String| {
        Err(Refused(
            exit::NO,
            format!("{why}; nothing is written: {BY_HAND}"),
        ))
    };
    if yes && !added.is_empty() {
        return no(format!(
            "it asks for more than it was granted ({}), and --yes does not answer for that",
            added.join(", ")
        ));
    }
    match (had, tokens) {
        (Some(had), Some(n)) if yes && n > had => no(format!(
            "it had model:{had}, and --yes does not answer for more"
        )),
        _ => Ok(()),
    }
}

/// The grants line the review says to write, as a change of the settings.
pub(super) fn granted(
    r: &review::Review,
    name: &str,
    goal: &Goal,
    budget: Option<&Grants>,
) -> Result<Change, Refused> {
    if let Some(why) = left_out(r.asks()) {
        return Err(Refused(exit::NO, format!("{why}; nothing is written")));
    }
    let line = grants_line(name, &goal.commit, r.asks(), budget);
    let (setting, value) = line.split_once('=').unwrap_or((&line, ""));
    let value = value.trim_matches('"').to_string();
    Ok((setting.to_string(), Some(value)))
}

/// The two lines the review says to write, as changes of the settings.
fn plan(
    r: &review::Review,
    entries: &str,
    name: &str,
    goal: &Goal,
    budget: Option<&Grants>,
) -> Result<Vec<Change>, Refused> {
    let grants = granted(r, name, goal, budget)?;
    let entry = format!("{name}=");
    let at = goal.at();
    let entries: Vec<String> = entries
        .split_ascii_whitespace()
        .map(|w| match w.strip_prefix(&entry) {
            Some(_) => format!("{entry}{}@{at}", r.pin.url),
            None => w.to_string(),
        })
        .collect();
    Ok(vec![
        ("TEHAS_PLUGINS".to_string(), Some(entries.join(" "))),
        grants,
    ])
}

/// The entry of the accepted signed list for the plugin named, at a commit.
pub type Vetted<'a> = dyn Fn(&str, &str) -> Option<&'a vetted::Entry> + 'a;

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
    let (get, name) = (look.get, asked.name);
    let usage = |why: String| Refused(exit::USAGE, why);
    let home = g.start.text("HOME");
    managed(get, Path::new(&home), false).map_err(|why| Refused(exit::SETTINGS, why))?;
    let pinned = plugin::pinned_of(get, super::allowed(get)).map_err(usage)?;
    let of = pinned.iter().find(|p| p.entry.name == name);
    let of = of.ok_or_else(|| usage(NONE_SUCH.to_string()))?;
    let goal = match goal(x, g, of, &asked, tehas_core::time::now())? {
        Ok(goal) => goal,
        Err(done) => return Ok(done),
    };
    let to = goal.shown();
    let pin = of.pin.clone().unwrap_or_else(|| Pin {
        name: of.entry.name.clone(),
        url: of.entry.url.clone(),
        commit: goal.commit.clone(),
    });
    let same = match (&of.entry.at, &goal.tag) {
        (At::Version(at), Some(tag)) => at == tag,
        (At::Commit(at), None) => *at == goal.commit,
        _ => false,
    };
    let look = review::Given {
        vetted: vetted(name, &goal.commit),
        ..*look
    };
    let mut r = judged(x, g.home, &look, (&pin, &goal, same), person)?;
    let off = plugin::off_list(&get("TEHAS_PLUGINS_OFF")).map_err(usage)?;
    let added = added(&r);
    let is = (Some(goal.commit.as_str()), "the version asked for is at");
    let is_off = off.iter().any(|n| n == name);
    let granted = match &r.grants {
        Some(grants) => grants.commit == goal.commit,
        None => r.asks().is_empty() && of.pin.is_some(),
    };
    let had = r.grants.as_ref().and_then(|g| g.tokens);
    let as_given = asked.tokens.is_none() || asked.tokens == had;
    if same && granted && added.is_empty() && as_given {
        // The settings are not the host: a run cut short leaves the lines
        // written and the plugin not built. They stand, so nobody is asked.
        if asked.yes.is_some() {
            agreed(is, asked.yes, person.ask)?;
        }
        if is_off {
            if update::serves(g.home, name) {
                let _held = hold(g.home)?;
                kept_off(x, g.home, name, person, step)?;
            }
            return Ok(format!(
                "{name} is at {to} already and stays off: TEHAS_PLUGINS_OFF names it; nothing is written"
            ));
        }
        let state = prepare::read_state(g.home, name);
        let ready = state.is_some_and(|s| s.state == Word::Ready && s.commit == goal.commit);
        if ready && prepare::read_enablement(g.home, name).is_some_and(|e| e.enabled) {
            return Ok(format!("{name} is at {to} already; nothing is written"));
        }
        let _held = hold(g.home)?;
        applied(x, (name, &goal.commit), person, step)?;
        return Ok(format!(
            "{name} is at {to}; the settings said so already, and it was not on"
        ));
    }
    let budget = budget(&r, asked.tokens, &goal)?;
    let changes = plan(&r, &get("TEHAS_PLUGINS"), name, &goal, budget.as_ref())?;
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
    // The review names the lines by the grants it holds: these are the ones
    // that are written.
    r.grants = budget;
    let tokens = (had, asked.tokens);
    let how = format!("tehas plugin update {name} {}", goal.at());
    told(&r, &added, tokens, &how, person);
    if asked.to.is_none() && of.version().is_none() {
        (person.tell)(&format!(
            "{name} is pinned at a commit now, so whether {to} is newer cannot be told"
        ));
    }
    let yes = asked.yes == Some(goal.commit.as_str());
    beyond_yes(yes, &added, tokens)?;
    agreed(is, asked.yes, person.ask)?;
    let _held = hold(g.home)?;
    edit.write().map_err(unwritten)?;
    if is_off {
        kept_off(x, g.home, name, person, step)?;
        return Ok(format!(
            "{name} is set to {to} and stays off: TEHAS_PLUGINS_OFF names it"
        ));
    }
    applied(x, (name, &goal.commit), person, step)?;
    let waits = prepare::waiting(g.home, name);
    Ok(format!("{name} is at {to}{waits}"))
}

#[cfg(test)]
mod tests {
    use super::super::change::Factory;
    use super::super::exec::fake::{exited, fails, ok, Fake};
    use super::super::exec::Done;
    use super::super::prepare::tests::{commit_files, manifest};
    use super::*;
    use std::fs;
    use tehas_core::models::ModelFile;
    use tehas_core::plugin::enablement::Enablement;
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
        on(&f.home(), A);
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

    /// `a` ready at `commit` and turned on.
    fn on(home: &Path, commit: &str) {
        prepare::write_state(home, "a", &State::new(Word::Ready, commit)).unwrap();
        prepare::write_enablement(home, "a", &Enablement::on()).unwrap();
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
        with(f, asked(what), ask, steps, None)
    }

    fn asked<'a>((to, yes): (Option<&'a str>, Option<&'a str>)) -> Asked<'a> {
        Asked {
            name: "a",
            to,
            yes,
            tokens: None,
        }
    }

    /// [`go`] where the step ends as `ends` says: it refuses the plugin named,
    /// touches `none`, or does not restart the `gate`.
    fn with(
        f: &mut Factory,
        asked: Asked,
        ask: &mut dyn FnMut() -> Option<String>,
        steps: &mut u32,
        ends: Option<&str>,
    ) -> Got {
        let (home, start, text) = (f.home(), f.start(), f.text.clone());
        let get = |n: &str| tehas_core::env_file::value(&text, n).unwrap_or_default();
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
        let mut told = String::new();
        let person = &mut Person {
            ask,
            tell: &mut |l| told = format!("{told}{l}\n"),
        };
        let mut host = crate::settings::quiet_host("bash");
        let step = &mut |_: &mut dyn Exec| {
            *steps += 1;
            // What the step leaves: `a` at the commit now set, refused, not
            // touched or not applied where the test says so.
            let text = fs::read_to_string(home.join("../instance/instance.env")).unwrap();
            let line = tehas_core::env_file::value(&text, "TEHAS_PLUGIN_GRANTS_A").unwrap();
            let commit = &line[..40];
            let refusal = (ends == Some("a")).then(|| "test-why".to_string());
            let mut said = update::Said {
                refused: matches!(ends, Some("a" | "b" | "none")),
                ..update::Said::default()
            };
            if ends == Some("none") {
                return said;
            }
            if ends == Some("gate") {
                said.unapplied.push("test-gate".to_string());
            }
            let off = tehas_core::env_file::value(&text, "TEHAS_PLUGINS_OFF");
            if off.as_deref() == Some("a") {
                prepare::write_enablement(&home, "a", &Enablement::off("test-off")).unwrap();
                update::unlisted(&home, "a").unwrap();
                return said;
            }
            if refusal.is_none() {
                on(&home, commit);
            }
            said.came.push(update::Came {
                name: "a".to_string(),
                commit: commit.to_string(),
                refusal: refusal.map(tehas_core::plugin::state::Refusal::of),
            });
            said
        };
        let got = run(
            &mut WithAccount::of_no_app(&mut f.x),
            &mut host,
            &given,
            (&look, &|_, _| None),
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

    /// What changed since the pin is not known then, and `--yes` does not go
    /// on without it.
    #[test]
    fn a_pin_that_was_not_read_in_time_writes_nothing() {
        use super::super::exec::{fake::stopped, Over};
        let mut f = factory(r#""product""#);
        let list = format!("ls-tree -r -z --name-only {A}");
        f.x.on(&list, stopped(Over::Late));
        let mut steps = 0;
        let (got, _) = go(&mut f, (Some("v1.1.0"), Some(C)), &mut unasked, &mut steps);
        let why = format!("the pin {A}: the commit was not read in its time, 120 seconds: this host may be busy, try again; nothing is written");
        assert_eq!(got, Err((exit::FAILED, why)));
        assert_eq!((f.file(), steps), (f.text.clone(), 0));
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
            (r#""product", "model:0""#, "no number of tokens"),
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
        let less = Asked {
            tokens: Some(5),
            ..asked((None, None))
        };
        let (got, _) = with(&mut f, less, &mut unasked, &mut 0, None);
        assert_eq!(got.unwrap_err().0, 3);
        let mut f = factory(r#""product""#);
        tags(&mut f.x, &[(C, "v2.0.0-rc.1")]);
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        assert_eq!(got.unwrap_err().0, 3);
        f.x.on("ls-remote", fails("fatal: Could not resolve host: x"));
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        let (rc, why) = got.unwrap_err();
        assert!(
            rc == 1 && why.contains("Could not resolve host (rest hidden)"),
            "{why}"
        );
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn the_newest_release_of_a_private_repository_is_asked_with_its_account() {
        use crate::github::NoReader;
        /// Answers a question that has an account, and refuses any other.
        struct Private;
        impl Exec for Private {
            fn run(&mut self, cmd: &Cmd) -> Done {
                match &cmd.lent {
                    Some(_) => ok(&format!("{C}\trefs/tags/v1.1.0\n")),
                    None => exited(128, "", "fatal: could not read Username for 'x'"),
                }
            }
        }
        let mut host = Private;
        let origin = || Some("https://github.com".to_string());
        let account = |_: &str| {
            Ok((
                "test-u".to_string(),
                tehas_ports::Secret::new("test-t".to_string()),
            ))
        };
        let mut with = WithAccount::new(&mut host, origin(), &account);
        let got = newest(&mut with, URL);
        assert_eq!(got, Ok(Some(("v1.1.0".to_string(), C.to_string()))));
        let none = |_: &str| Err(NoReader::NotInstalled);
        let mut with = WithAccount::new(&mut host, origin(), &none);
        let why = newest(&mut with, URL).unwrap_err();
        assert!(why.contains("install the app on it"), "{why}");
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
        assert!(got.unwrap().contains("it was not on"));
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
        let (got, _) = with(&mut f, asked((None, None)), &mut yes, &mut 0, Some("a"));
        let (rc, why) = got.unwrap_err();
        assert_eq!(rc, 1);
        assert!(
            why.starts_with("the settings are written, but ") && why.contains("test-why"),
            "{why}"
        );
        let mut f = factory(r#""product""#);
        let (got, told) = with(&mut f, asked((None, None)), &mut yes, &mut 0, Some("b"));
        assert_eq!(got, Ok(format!("a is at v1.1.0 ({C})")));
        assert!(told.contains(NOT_ALL), "{told}");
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
        let mut f = factory(r#""product", "model:9000""#);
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

    #[test]
    fn the_tokens_written_are_the_ones_a_person_was_shown() {
        let model = r#""product", "model:9000""#;
        let had = |n: &str| {
            let mut f = factory(model);
            set(&mut f, &format!("{A} product"), &format!("{A} product{n}"));
            f
        };
        let say = |tokens, yes| Asked {
            tokens,
            ..asked((None, yes))
        };
        for (n, tokens, written) in [
            ("", None, 9000),
            ("", Some(400), 400),
            (" model:5000", None, 5000),
            (" model:5000", Some(7000), 7000),
            (" model:5000", Some(400), 400),
            (" model:50000", None, 9000),
        ] {
            let mut f = had(n);
            let (got, told) = with(&mut f, say(tokens, None), &mut yes, &mut 0, None);
            assert!(got.is_ok(), "{got:?}");
            let line = format!("'{C} product model:{written}'");
            assert!(f.file().contains(&line), "{}", f.file());
            let less = format!("it asks for model:9000; it gets model:{written}.");
            assert_eq!(told.contains(&less), written < 9000, "{told}");
            let shown = format!("TEHAS_PLUGIN_GRANTS_A=\"{C} product model:{written}\"");
            assert!(told.contains(&shown), "{told}");
        }
        // Less needs no new yes; more does, and more than the ask is no.
        let mut f = had(" model:5000");
        let (got, _) = with(&mut f, say(Some(400), Some(C)), &mut unasked, &mut 0, None);
        assert!(got.is_ok(), "{got:?}");
        for (tokens, says) in [(7000, "it had model:5000"), (9001, "more than that")] {
            let mut f = had(" model:5000");
            let (got, _) = with(
                &mut f,
                say(Some(tokens), Some(C)),
                &mut unasked,
                &mut 0,
                None,
            );
            let (rc, why) = got.unwrap_err();
            assert!(rc == 3 && why.contains(says), "{why}");
            assert_eq!(f.file(), f.text);
        }
        let mut f = factory(r#""product""#);
        let (got, _) = with(&mut f, say(Some(5), None), &mut unasked, &mut 0, None);
        assert!(got.unwrap_err().1.contains("does not ask for the model"));
    }

    #[test]
    fn the_number_alone_is_changed_where_the_version_stands() {
        let mut f = factory(r#""product", "model:9000""#);
        let was = format!("{A} product");
        set(&mut f, "a@v1.0.0", "a@v1.1.0");
        set(&mut f, &was, &format!("{C} product model:5000"));
        on(&f.home(), C);
        let (got, _) = go(&mut f, (None, None), &mut unasked, &mut 0);
        assert!(got.unwrap().contains("already"));
        let more = Asked {
            tokens: Some(9000),
            ..asked((None, None))
        };
        let (got, _) = with(&mut f, more, &mut yes, &mut 0, None);
        assert!(got.is_ok(), "{got:?}");
        assert!(f.file().contains(&format!("'{C} product model:9000'")));
    }

    #[test]
    fn a_state_from_before_the_step_is_no_success() {
        // The tag at the commit that runs: the state there is ready already.
        for (ends, says) in [("none", "is not built"), ("gate", "test-gate")] {
            let mut f = factory(r#""product""#);
            set(&mut f, "a@v1.0.0", &format!("a@{A}"));
            let to = asked((Some("v1.0.0"), None));
            let (got, _) = with(&mut f, to, &mut yes, &mut 0, Some(ends));
            let (rc, why) = got.unwrap_err();
            assert!(rc == 1 && why.contains(says), "{why}");
        }
    }

    #[test]
    fn already_is_said_only_where_the_host_does_as_the_settings_say() {
        let mut f = factory(r#""product""#);
        prepare::write_enablement(&f.home(), "a", &Enablement::off("test-off")).unwrap();
        let mut steps = 0;
        let (got, _) = go(&mut f, (Some("v1.0.0"), None), &mut unasked, &mut steps);
        assert!(got.unwrap().contains("it was not on"));
        // Off in the settings, and served still.
        set(
            &mut f,
            "TEHAS_PLUGIN=on\n",
            "TEHAS_PLUGIN=on\nTEHAS_PLUGINS_OFF=a\n",
        );
        let (got, _) = go(&mut f, (Some("v1.0.0"), None), &mut unasked, &mut steps);
        assert!(got.unwrap().contains("stays off"));
        assert_eq!((steps, f.file()), (2, f.text.clone()));
        on(&f.home(), A);
        let to = asked((Some("v1.0.0"), None));
        let (got, _) = with(&mut f, to, &mut unasked, &mut steps, Some("none"));
        let (rc, why) = got.unwrap_err();
        assert!(rc == 1 && why.contains("still served"), "{why}");
    }
}
