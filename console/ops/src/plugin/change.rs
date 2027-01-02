//! `tehas plugin disable <name>` and `tehas plugin remove <name>`: the lines
//! of instance.env written after one yes, and what they turn off turned off
//! at once. Neither asks a network: a plugin that misbehaves is not to wait
//! for the repositories of the others.

use super::exec::Exec;
use super::forget::{self, Forgot};
use super::{prepare, update};
use crate::instance_file::{self, Change, Edit, Refused};
use crate::update::lock::Held;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use tehas_core::env_file;
use tehas_core::exit;
use tehas_core::kept;
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::{self, Pinned};
use tehas_core::settings::load::{Host, Vars};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Disable,
    Remove,
}

impl Verb {
    pub fn of(word: &str) -> Option<Verb> {
        [Verb::Disable, Verb::Remove]
            .into_iter()
            .find(|v| v.word() == word)
    }

    pub fn word(self) -> &'static str {
        match self {
            Verb::Disable => "disable",
            Verb::Remove => "remove",
        }
    }
}

const PLUGINS: &str = "TEHAS_PLUGINS";
const OFF: &str = "TEHAS_PLUGINS_OFF";

/// The marks of a program that writes this factory's settings, in
/// `~/.config/tehas/env`.
const MANAGED: [&str; 2] = ["TEHAS_MANAGER_VERSION", "TEHAS_MANAGER_NAME"];

/// Why the settings are not this command's to write, when another program
/// writes them. The file is read here too: a shell that started before the
/// marks were written, or that is no login shell, does not have them. `stop`:
/// say too how the plugins' views are stopped at once.
pub(super) fn managed(
    get: &dyn Fn(&str) -> String,
    person: &Path,
    stop: bool,
) -> Result<(), String> {
    let text = match fs::read(kept::ENV.of_home(person)) {
        Ok(text) => String::from_utf8_lossy(&text).into_owned(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            return Err(format!(
                "~/.config/tehas/env, which says whether another program writes this factory's settings, cannot be read: {e}"
            ))
        }
    };
    let filed = |m: &&str| env_file::value(&text, m).is_some();
    let says = match MANAGED.into_iter().find(filed) {
        Some(mark) => format!("{mark} in ~/.config/tehas/env says so; take the line out if the factory is no longer managed."),
        None => match MANAGED.into_iter().find(|m| !get(m).is_empty()) {
            Some(mark) => format!("{mark} is set and says so, and not in ~/.config/tehas/env: if the factory is no longer managed, take it out of instance.env, or run this from a new login shell."),
            None => return Ok(()),
        },
    };
    let now = if stop {
        format!(
            " To stop the views of every plugin here now, run `systemctl --user stop {}`: tehas update does not start it again. A start that a plugin's hook holds goes on with `tehas phase lift <issue>`.",
            update::GATE
        )
    } else {
        String::new()
    };
    Err(format!(
        "another program writes this factory's settings, so a line written here would be lost: change the plugin there. {says}{now}"
    ))
}

/// What a verb changes, nothing when the settings say so already, and what
/// it tells a person of it.
#[derive(Debug, PartialEq, Eq)]
struct Plan {
    changes: Vec<Change>,
    /// The commit that runs, which `--yes` names.
    commit: Option<String>,
    /// The address of its repository.
    url: String,
    tells: Vec<String>,
}

/// The names of `list`, one space apart, without `name`; None when it was
/// the last.
pub(super) fn less(list: &str, is: &dyn Fn(&str) -> bool) -> Option<String> {
    let left: Vec<&str> = list.split_ascii_whitespace().filter(|w| !is(w)).collect();
    (!left.is_empty()).then(|| left.join(" "))
}

/// The plan of `verb` for the plugin `name`. Err: the settings name no such
/// plugin.
fn plan(get: &dyn Fn(&str) -> String, verb: Verb, name: &str) -> Result<Plan, String> {
    let pinned = plugin::pinned_of(get, super::allowed(get))?;
    let of = pinned.iter().find(|p| p.entry.name == name);
    let of: &Pinned = of.ok_or(super::raise::NONE_SUCH)?;
    let off = plugin::off_list(&get(OFF))?;
    let is_off = off.iter().any(|n| n == name);
    let folder = format!("~/tehas/plugins/{name}");
    let (changes, tells) = match verb {
        Verb::Disable if is_off => (Vec::new(), Vec::new()),
        Verb::Disable => {
            let all: Vec<&str> = off.iter().map(String::as_str).chain([name]).collect();
            (
                vec![(OFF.to_string(), Some(all.join(" ")))],
                vec![
                    format!("Off: this host serves nothing of {name}: no view, no skill, no hook."),
                    format!("Stays: its pin, its grants, {folder}, the data it keeps for itself and its runs. To turn it on again: tehas plugin enable {}", of.entry.url),
                ],
            )
        }
        Verb::Remove => {
            let grants = plugin::grants_setting(name);
            let entry = format!("{name}=");
            let mut changes = vec![(
                PLUGINS.to_string(),
                less(&get(PLUGINS), &|w| w.starts_with(&entry)),
            )];
            if !get(&grants).is_empty() {
                changes.push((grants, None));
            }
            if is_off {
                changes.push((OFF.to_string(), less(&get(OFF), &|w| w == name)));
            }
            (
                changes,
                vec![
                    format!("Goes: its pin, its grants and {folder}, with its code and what its last run made."),
                    "Goes for good: the data it keeps for itself on this host. No copy is made.".to_string(),
                    "Stays: its runs in the state store.".to_string(),
                ],
            )
        }
    };
    Ok(Plan {
        changes,
        commit: of.pin.as_ref().map(|p| p.commit.clone()),
        url: of.entry.url.clone(),
        tells,
    })
}

/// The lines a person says yes to.
fn shown(verb: Verb, name: &str, plan: &Plan) -> Vec<String> {
    let mut out = vec![format!("{} {name}. In instance.env:", verb.word())];
    out.extend(instance_file::shown(&plan.changes));
    out.extend(plan.tells.iter().cloned());
    out.push("Everyone signed in to a plugin's view signs in again.".to_string());
    out
}

/// Whether the change is agreed to: by `--yes` with the `commit` it is about,
/// `says` being what a refusal tells of that one, or by a person who is asked.
pub(super) fn agreed(
    (commit, says): (Option<&str>, &str),
    yes: Option<&str>,
    ask: &mut dyn FnMut() -> Option<String>,
) -> Result<(), Refused> {
    if let Some(yes) = yes {
        return match commit {
            Some(runs) if runs == yes => Ok(()),
            Some(runs) => Err(Refused(
                exit::NO,
                format!("--yes names {yes}, and {says} {runs}; nothing is written"),
            )),
            None => Err(Refused(
                exit::NO,
                "its grants name no commit for --yes to name; nothing is written: run it without --yes"
                    .to_string(),
            )),
        };
    }
    let no = |why: &str| Refused(exit::change::NO_YES, format!("{why}; nothing is written"));
    match ask() {
        Some(answer) if ["y", "yes"].contains(&answer.trim().to_lowercase().as_str()) => Ok(()),
        Some(_) => Err(no("no yes")),
        None => Err(no(
            "nobody can be asked here: name the whole commit with --yes <commit>",
        )),
    }
}

/// The one question, on a terminal. None where there is none.
pub(super) fn ask() -> Option<String> {
    if !io::stdin().is_terminal() {
        return None;
    }
    eprint!("Write this? [y/N] ");
    let _shown = io::stderr().flush();
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer).ok()?;
    Some(answer)
}

/// What the settings no longer say, turned off here: the record the hosts
/// read first, the menu, and the gate that serves the views.
fn apply(x: &mut dyn Exec, home: &Path, verb: Verb, name: &str) -> Result<(), String> {
    let mut failed = Vec::new();
    // Each is tried whatever became of the one before it: a gate that starts
    // again leaves the plugin out though its record could not be written.
    if verb == Verb::Disable || prepare::dir(home, name).is_dir() {
        let off = Enablement::off("named in TEHAS_PLUGINS_OFF");
        let written = prepare::write_enablement(home, name, &off);
        failed.extend(
            written
                .err()
                .map(|e| format!("its enablement.json was not written: {e}")),
        );
    }
    failed.extend(update::unlisted(home, name).err());
    failed.extend(update::regate(x).err());
    if verb == Verb::Remove {
        failed.extend(prepare::remove(home, name).err());
    }
    if failed.is_empty() {
        return Ok(());
    }
    Err(failed.join("; "))
}

/// The lock an update holds too, so that neither writes under the other.
pub(super) fn hold(home: &Path) -> Result<Held, Refused> {
    match Held::free(home) {
        Ok(Some(held)) => Ok(held),
        Ok(None) => Err(Refused(
            exit::change::NO_YES,
            "an update, a take or another change of a plugin is running; nothing is written, run it again"
                .to_string(),
        )),
        Err(e) => Err(Refused(
            exit::FAILED,
            format!("the update lock: {e}; nothing is written"),
        )),
    }
}

/// What the lines are written for and did not come to pass.
pub(super) fn undone(why: String) -> Refused {
    Refused(
        exit::FAILED,
        format!("the settings are written, but {why}; run tehas update"),
    )
}

/// The settings the plan was made of, those this process started with, are
/// still those of the file.
pub(super) fn still(
    edit: &Edit,
    changes: &[Change],
    get: &dyn Fn(&str) -> String,
) -> Result<(), Refused> {
    let named = changes.iter().map(|(n, _)| n.as_str());
    if named.chain([PLUGINS]).any(|n| edit.now.text(n) != get(n)) {
        return Err(Refused(
            exit::change::NO_YES,
            "instance.env changed while this command ran; nothing is written, run it again"
                .to_string(),
        ));
    }
    Ok(())
}

/// A failure of the host before the write says that nothing is written.
pub(super) fn unwritten(Refused(rc, why): Refused) -> Refused {
    if rc == exit::FAILED {
        return Refused(rc, format!("{why}; nothing is written"));
    }
    Refused(rc, why)
}

/// What the command is given of the process, so a law gives its own.
pub struct Given<'a> {
    pub home: &'a Path,
    pub start: &'a Vars,
    pub uid: &'a str,
    pub bash: &'a str,
    /// The ask that the operator deletes what a removed plugin kept.
    pub forget: forget::Ask<'a>,
}

/// The verb, run. Ok is what is said at the end.
fn run(
    x: &mut dyn Exec,
    host: &mut dyn Host,
    g: &Given,
    get: &dyn Fn(&str) -> String,
    (verb, name, yes): (Verb, &str, Option<&str>),
    ask: &mut dyn FnMut() -> Option<String>,
    tell: &mut dyn FnMut(&str),
) -> Result<String, Refused> {
    let person = g.start.text("HOME");
    managed(get, Path::new(&person), verb == Verb::Disable)
        .map_err(|why| Refused(exit::SETTINGS, why))?;
    let plan = plan(get, verb, name).map_err(|why| Refused(exit::USAGE, why))?;
    let runs = (plan.commit.as_deref(), "the settings run it at");
    if plan.changes.is_empty() {
        // The settings are not the host: a run cut short, or a line written by
        // hand, leaves the plugin served until this or an update. The line
        // stands, so nobody is asked; a commit that is named is held to it.
        if yes.is_some() {
            agreed(runs, yes, ask)?;
        }
        if !update::serves(g.home, name) {
            return Ok(format!("{name} is off already; nothing is written"));
        }
        let _held = hold(g.home)?;
        apply(x, g.home, verb, name).map_err(undone)?;
        return Ok(format!(
            "{name} is off; TEHAS_PLUGINS_OFF named it already, and the host still served it"
        ));
    }
    let who = format!("tehas plugin {}", verb.word());
    let edit = instance_file::checked(&who, &plan.changes, g.start, g.uid, g.bash, host)
        .map_err(unwritten)?;
    still(&edit, &plan.changes, get)?;
    shown(verb, name, &plan).iter().for_each(|l| tell(l));
    agreed(runs, yes, ask)?;
    // Taken once the answer is there: an update does not wait for a person.
    let _held = hold(g.home)?;
    if verb == Verb::Disable {
        edit.write().map_err(unwritten)?;
        apply(x, g.home, verb, name).map_err(undone)?;
        return Ok(format!("{name} is off"));
    }
    // Before the settings are: once they no longer name the plugin, nothing
    // else on the host says that its data has to go.
    forget::owe(g.home, name, &plan.url)
        .map_err(|e| Refused(exit::FAILED, format!("{e}; nothing is written")))?;
    if let Err(refused) = edit.write() {
        // The plugin stays, and so does its data. The refusal is what counts.
        let _ = forget::settled(g.home, name, &plan.url);
        return Err(unwritten(refused));
    }
    apply(x, g.home, verb, name).map_err(undone)?;
    Ok(removed(g, name, &plan.url))
}

/// What is said of a plugin that is removed, its data asked away. It says
/// that the data is gone only when the operator has.
fn removed(g: &Given, name: &str, url: &str) -> String {
    let why = match (g.forget)(name, url) {
        Forgot::Gone => {
            // A line that stays is asked once more, of nothing.
            let _ = forget::settled(g.home, name, url);
            return format!("{name} is removed, and the data it kept");
        }
        // No operator ever ran here, so no plugin kept anything.
        Forgot::NoOperator => return format!("{name} is removed"),
        Forgot::Down => "the plugins' operator does not answer".to_string(),
        Forgot::Kept(why) => why,
    };
    format!("{name} is removed. The data it kept, if any, is not deleted yet: {why}. Each tehas update asks for it again")
}

/// `tehas plugin disable` and `tehas plugin remove`.
pub fn main(given: &Given, get: &dyn Fn(&str) -> String, what: (Verb, &str, Option<&str>)) -> u8 {
    let (verb, name, _) = what;
    let mut host = crate::settings::quiet_host(given.bash);
    let tell = &mut |line: &str| eprintln!("{line}");
    let x = &mut super::exec::Host;
    match run(x, &mut host, given, get, what, &mut ask, tell) {
        Ok(done) => {
            tehas_core::outln!("{done}");
            exit::OK
        }
        Err(Refused(rc, why)) => {
            eprintln!("tehas plugin {}: {name}: {why}", verb.word());
            rc
        }
    }
}

#[cfg(test)]
pub(super) use tests::Factory;

#[cfg(test)]
mod tests {
    use super::super::exec::fake::{fails, ok, Fake};
    use super::*;
    use tehas_core::home::{Home, Live, State};
    use tehas_core::testdir::TestDir;
    use tehas_core::testing::{GIT_BIN, SYSTEMCTL_BIN};

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const B: &str = "89abcdef0123456789abcdef0123456789abcdef";

    /// A factory with the plugins `a` and `b`, both on, and `more` lines.
    pub struct Factory {
        pub d: TestDir,
        pub text: String,
        pub x: Fake,
        /// What the operator answers the ask to forget.
        pub forgot: Forgot,
        /// The asks it was sent, and the settings as they were then.
        pub asked: std::cell::RefCell<Vec<(String, String, String)>>,
    }

    impl Factory {
        pub fn new(more: &str) -> Factory {
            let d = TestDir::new("plugin-change");
            let text = format!("TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_APP_ID=1\nTEHAS_PLUGIN=on\nTEHAS_PLUGINS='a=https://github.com/acme/a@{A} b=https://github.com/acme/b@{B}'\nTEHAS_PLUGIN_GRANTS_A='{A} product'\n{more}");
            let home = d.join("tehas");
            fs::create_dir_all(d.join("instance")).unwrap();
            fs::write(d.join("instance/instance.env"), &text).unwrap();
            for name in ["a", "b"] {
                fs::create_dir_all(prepare::dir(&home, name).join("repo.git")).unwrap();
                prepare::write_enablement(&home, name, &Enablement::on()).unwrap();
            }
            let live = Home::new(&home).live(Live::Plugins);
            fs::create_dir_all(live.parent().unwrap()).unwrap();
            fs::write(live, r#"{"api":1,"plugins":[{"name":"a"},{"name":"b"}]}"#).unwrap();
            let mut x = Fake::default();
            x.on(SYSTEMCTL_BIN, ok(""));
            Factory {
                d,
                text,
                x,
                forgot: Forgot::Gone,
                asked: Default::default(),
            }
        }

        pub fn home(&self) -> std::path::PathBuf {
            self.d.join("tehas")
        }

        pub fn file(&self) -> String {
            fs::read_to_string(self.d.join("instance/instance.env")).unwrap()
        }

        fn menu(&self) -> String {
            fs::read_to_string(Home::new(self.home()).live(Live::Plugins)).unwrap_or_default()
        }

        /// The environment a command of this factory starts with.
        pub fn start(&self) -> Vars {
            let mut start = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
            let at = |p: &str| self.d.join(p).to_string_lossy().into_owned();
            start.set("HOME", at("person").as_bytes());
            start.set("TEHAS_HOME", at("tehas").as_bytes());
            start.set("TEHAS_INSTANCE_DIR", at("instance").as_bytes());
            start
        }

        /// The verb with the settings of the file and `marks` of the host,
        /// and an `answer` where someone is asked.
        fn go(
            &mut self,
            what: (Verb, &str, Option<&str>),
            marks: &[(&str, &str)],
            answer: &mut dyn FnMut() -> Option<String>,
        ) -> (Result<String, (u8, String)>, String) {
            let home = self.home();
            let start = self.start();
            let start_dir = self.d.join("instance");
            let text = self.text.clone();
            let get = |n: &str| {
                let mark = marks.iter().find(|(m, _)| *m == n);
                let mark = mark.map(|(_, v)| v.to_string());
                mark.or_else(|| tehas_core::env_file::value(&text, n))
                    .unwrap_or_default()
            };
            let given = Given {
                home: &home,
                start: &start,
                uid: "1000",
                bash: "bash",
                forget: &|name, url| {
                    let now = fs::read_to_string(start_dir.join("instance.env")).unwrap();
                    self.asked
                        .borrow_mut()
                        .push((name.to_string(), url.to_string(), now));
                    self.forgot.clone()
                },
            };
            let mut host = crate::settings::quiet_host("bash");
            let mut told = String::new();
            let tell = &mut |l: &str| told = format!("{told}{l}\n");
            let got = run(&mut self.x, &mut host, &given, &get, what, answer, tell);
            (got.map_err(|Refused(rc, why)| (rc, why)), told)
        }
    }

    fn yes() -> Option<String> {
        Some("y\n".to_string())
    }

    fn unasked() -> Option<String> {
        panic!("nobody is to be asked")
    }

    #[test]
    fn a_disabled_plugin_is_off_at_once_and_keeps_its_folder() {
        let mut f = Factory::new("");
        let (got, told) = f.go((Verb::Disable, "a", None), &[], &mut yes);
        assert_eq!(got, Ok("a is off".to_string()));
        assert!(told.contains("  TEHAS_PLUGINS_OFF=a\n"), "{told}");
        assert_eq!(f.file(), format!("{}TEHAS_PLUGINS_OFF=a\n", f.text));
        let home = f.home();
        let on = |n: &str| prepare::read_enablement(&home, n).unwrap().enabled;
        assert_eq!((on("a"), on("b")), (false, true));
        assert!(prepare::dir(&home, "a").join("repo.git").is_dir());
        assert!(!f.menu().contains(r#""a""#) && f.menu().contains(r#""b""#));
        assert!(f.x.ran_any(&format!(
            "{SYSTEMCTL_BIN} --user try-restart {}",
            update::GATE
        )));
        assert!(!f.x.ran_any(GIT_BIN), "no repository is asked");
    }

    #[test]
    fn a_removed_plugin_leaves_no_line_and_no_folder() {
        let mut f = Factory::new("TEHAS_PLUGINS_OFF='a b'\n");
        let (got, _) = f.go((Verb::Remove, "a", None), &[], &mut yes);
        assert_eq!(got, Ok("a is removed, and the data it kept".to_string()));
        let want = format!("TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_APP_ID=1\nTEHAS_PLUGIN=on\nTEHAS_PLUGINS=b=https://github.com/acme/b@{B}\nTEHAS_PLUGINS_OFF=b\n");
        assert_eq!(f.file(), want);
        assert!(!prepare::dir(&f.home(), "a").exists());
        assert!(prepare::dir(&f.home(), "b").is_dir());
        // The last one takes its lines with it.
        f.text = want;
        let (got, _) = f.go((Verb::Remove, "b", None), &[], &mut yes);
        assert_eq!(got, Ok("b is removed, and the data it kept".to_string()));
        assert_eq!(
            f.file(),
            "TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_APP_ID=1\nTEHAS_PLUGIN=on\n"
        );
        assert_eq!(f.menu(), "");
    }

    fn owed(f: &Factory) -> String {
        fs::read_to_string(Home::new(f.home()).state(State::PluginForget)).unwrap_or_default()
    }

    /// `remove` says before the yes that the data goes, and asks the operator
    /// for the pin's own name and address, once the settings are written.
    /// `disable` says that it stays and asks nothing.
    #[test]
    fn a_removed_plugins_data_goes_and_a_disabled_ones_stays() {
        let mut f = Factory::new("");
        let (_, told) = f.go((Verb::Disable, "a", None), &[], &mut yes);
        assert!(told.contains("the data it keeps for itself"), "{told}");
        assert!(told.contains("Stays: its pin"), "{told}");
        assert!(f.asked.borrow().is_empty() && owed(&f).is_empty());
        let mut f = Factory::new("");
        let (got, told) = f.go((Verb::Remove, "a", None), &[], &mut || {
            Some("n".to_string())
        });
        assert!(got.is_err() && f.asked.borrow().is_empty() && owed(&f).is_empty());
        assert!(
            told.contains("Goes for good: the data it keeps for itself on this host."),
            "{told}"
        );
        let (got, _) = f.go((Verb::Remove, "a", Some(A)), &[], &mut unasked);
        assert_eq!(got, Ok("a is removed, and the data it kept".to_string()));
        let asked = f.asked.borrow();
        assert_eq!(asked.len(), 1);
        let (name, url, now) = &asked[0];
        assert_eq!(
            (name.as_str(), url.as_str()),
            ("a", "https://github.com/acme/a")
        );
        assert!(!now.contains("acme/a@"), "asked before the write: {now}");
        assert_eq!(owed(&f), "");
    }

    /// An operator that is not there, is busy or is of another version holds
    /// no remove up, and nobody is told that the data is gone: the ask stands
    /// for the next update.
    #[test]
    fn data_that_is_not_gone_is_said_and_owed() {
        let busy = Forgot::Kept("a run of it is not over".to_string());
        let cases = [
            (Forgot::Down, "the plugins' operator does not answer"),
            (busy, "a run of it is not over"),
        ];
        for (forgot, says) in cases {
            let mut f = Factory::new("");
            f.forgot = forgot;
            let (got, _) = f.go((Verb::Remove, "a", Some(A)), &[], &mut unasked);
            let said = got.unwrap();
            assert!(
                said.contains("is not deleted yet") && said.contains(says),
                "{said}"
            );
            assert!(!f.file().contains("acme/a@"));
            assert_eq!(owed(&f), "a https://github.com/acme/a\n");
        }
        // Where no operator was ever set up, nothing is claimed of data.
        let mut f = Factory::new("");
        f.forgot = Forgot::NoOperator;
        let (got, _) = f.go((Verb::Remove, "a", Some(A)), &[], &mut unasked);
        assert_eq!(got, Ok("a is removed".to_string()));
    }

    /// A remove that stops after its write leaves the ask on the host, and
    /// one that cannot leave it there writes nothing.
    #[test]
    fn the_ask_is_written_down_before_the_settings_are() {
        let mut f = Factory::new("");
        f.x = Fake::default();
        f.x.on(SYSTEMCTL_BIN, fails("unit failed"));
        let (got, _) = f.go((Verb::Remove, "a", Some(A)), &[], &mut unasked);
        assert_eq!(got.unwrap_err().0, 1);
        assert_eq!(owed(&f), "a https://github.com/acme/a\n");
        let mut f = Factory::new("");
        fs::create_dir_all(Home::new(f.home()).state(State::PluginForget)).unwrap();
        let (got, _) = f.go((Verb::Remove, "a", Some(A)), &[], &mut unasked);
        let (rc, why) = got.unwrap_err();
        assert!(rc == 1 && why.contains("nothing is written"), "{why}");
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn without_a_yes_nothing_is_written() {
        let mut f = Factory::new("");
        let cases: [(Option<&str>, Option<&str>, u8, &str); 5] = [
            (None, Some("n\n"), 75, "no yes"),
            (None, Some(""), 75, "no yes"),
            (None, None, 75, "nobody can be asked here"),
            (Some(B), None, 3, "the settings run it at 0123"),
            (Some(A), None, 0, ""),
        ];
        for (flag, answer, rc, says) in cases {
            for verb in [Verb::Disable, Verb::Remove] {
                if rc == 0 && verb == Verb::Remove {
                    continue;
                }
                let mut ask = || match flag {
                    Some(_) => unasked(),
                    None => answer.map(str::to_string),
                };
                let (got, _) = f.go((verb, "a", flag), &[], &mut ask);
                match got {
                    Ok(_) => assert_eq!(rc, 0, "{says}"),
                    Err((got, why)) => {
                        assert_eq!(got, rc, "{why}");
                        assert!(why.contains(says), "{why}");
                        assert_eq!(f.file(), f.text);
                        assert!(prepare::read_enablement(&f.home(), "a").unwrap().enabled);
                    }
                }
            }
        }
    }

    #[test]
    fn a_name_not_pinned_is_a_bad_argument_and_one_off_already_is_left() {
        let mut f = Factory::new("TEHAS_PLUGINS_OFF=a\n");
        for verb in [Verb::Disable, Verb::Remove] {
            let (got, _) = f.go((verb, "guard", None), &[], &mut unasked);
            assert_eq!(got.unwrap_err().0, 64);
        }
        prepare::write_enablement(&f.home(), "a", &Enablement::off("test")).unwrap();
        update::unlisted(&f.home(), "a").unwrap();
        let (got, _) = f.go((Verb::Disable, "a", None), &[], &mut unasked);
        assert!(got.unwrap().contains("off already"));
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn a_factory_whose_settings_another_program_writes_is_refused() {
        for mark in MANAGED {
            for verb in [Verb::Disable, Verb::Remove] {
                for filed in [true, false] {
                    let mut f = Factory::new("");
                    if filed {
                        let dir = f.d.join("person/.config/tehas");
                        fs::create_dir_all(&dir).unwrap();
                        fs::write(dir.join("env"), format!("export {mark}='v1'\n")).unwrap();
                    }
                    let marks = [(mark, "v1")];
                    let marks = if filed { &[][..] } else { &marks[..] };
                    let (got, _) = f.go((verb, "a", Some(A)), marks, &mut unasked);
                    let (rc, why) = got.unwrap_err();
                    assert_eq!(rc, 78);
                    assert!(
                        why.contains("change the plugin there") && why.contains(mark),
                        "{why}"
                    );
                    assert_eq!(
                        why.contains("run this from a new login shell"),
                        !filed,
                        "{why}"
                    );
                    assert_eq!(why.contains(update::GATE), verb == Verb::Disable);
                    assert_eq!(f.file(), f.text);
                }
            }
        }
        // A file that does not read is not taken for one with no mark.
        let mut f = Factory::new("");
        fs::create_dir_all(f.d.join("person/.config/tehas/env")).unwrap();
        let (got, _) = f.go((Verb::Disable, "a", Some(A)), &[], &mut unasked);
        let (rc, why) = got.unwrap_err();
        assert!(rc == 78 && why.contains("cannot be read"), "{why}");
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn a_change_beside_the_question_is_not_written_over() {
        // The file, while the person thinks.
        let mut f = Factory::new("");
        let at = f.d.join("instance/instance.env");
        let other = format!("{}TEHAS_SITE_CONSOLE=1\n", f.text);
        let (got, _) = f.go((Verb::Disable, "a", None), &[], &mut || {
            fs::write(&at, &other).unwrap();
            yes()
        });
        assert_eq!(got.unwrap_err().0, 75);
        assert_eq!(f.file(), other);
        // The file, before the command had read it.
        let mut f = Factory::new("");
        let at = f.d.join("instance/instance.env");
        fs::write(&at, format!("{}TEHAS_PLUGINS_OFF=b\n", f.text)).unwrap();
        let (got, _) = f.go((Verb::Disable, "a", None), &[], &mut unasked);
        assert_eq!(got.unwrap_err().0, 75);
        // An update.
        let mut f = Factory::new("");
        let home = f.home();
        fs::create_dir_all(Home::new(&home).state_dir()).unwrap();
        let lock = fs::File::create(Home::new(&home).state(State::UpdateLock)).unwrap();
        lock.lock().unwrap();
        let (got, _) = f.go((Verb::Disable, "a", None), &[], &mut yes);
        let (rc, why) = got.unwrap_err();
        assert!(
            rc == 75 && why.contains("is running; nothing is written"),
            "{why}"
        );
        assert_eq!(f.file(), f.text);
    }

    #[test]
    fn a_name_on_the_list_that_the_host_still_serves_is_turned_off() {
        let mut f = Factory::new("TEHAS_PLUGINS_OFF=a\n");
        let (got, _) = f.go((Verb::Disable, "a", Some(B)), &[], &mut unasked);
        assert_eq!(got.unwrap_err().0, 3);
        assert!(update::serves(&f.home(), "a"));
        let (got, _) = f.go((Verb::Disable, "a", None), &[], &mut unasked);
        assert!(got.unwrap().contains("the host still served it"));
        assert_eq!(f.file(), f.text);
        assert!(!update::serves(&f.home(), "a") && update::serves(&f.home(), "b"));
        let gate = format!("{SYSTEMCTL_BIN} --user try-restart {}", update::GATE);
        assert!(f.x.ran_any(&gate));
        let (got, _) = f.go((Verb::Disable, "a", None), &[], &mut unasked);
        assert!(got.unwrap().contains("off already"));
    }

    #[test]
    fn each_part_is_tried_and_what_failed_is_said() {
        for verb in [Verb::Disable, Verb::Remove] {
            let mut f = Factory::new("");
            // No folder of this name can be made, and no unit answers.
            let dir = prepare::dir(&f.home(), "a");
            fs::remove_dir_all(&dir).unwrap();
            fs::write(&dir, "test-").unwrap();
            f.x = Fake::default();
            f.x.on(SYSTEMCTL_BIN, fails("unit failed"));
            let (got, _) = f.go((verb, "a", Some(A)), &[], &mut unasked);
            let (rc, why) = got.unwrap_err();
            assert_eq!(rc, 1);
            assert!(why.starts_with("the settings are written, but "), "{why}");
            assert!(why.contains("could not restart"), "{why}");
            assert_eq!(why.contains("enablement.json"), verb == Verb::Disable);
            assert!(!f.menu().contains(r#""a""#), "the menu was tried");
            assert_ne!(f.file(), f.text);
        }
    }

    #[test]
    fn a_plugin_at_a_version_is_named_by_the_commit_of_its_grants() {
        let mut f = Factory::new("");
        f.text = f.text.replace(&format!("a@{A}"), "a@v1.2.0");
        f.text = f.text.replace(&format!("b@{B}"), "b@v0.1.0");
        fs::write(f.d.join("instance/instance.env"), &f.text).unwrap();
        let (got, _) = f.go((Verb::Disable, "b", Some(B)), &[], &mut unasked);
        let (rc, why) = got.unwrap_err();
        assert!(rc == 3 && why.contains("name no commit"), "{why}");
        let (got, _) = f.go((Verb::Disable, "a", Some(A)), &[], &mut unasked);
        assert_eq!(got, Ok("a is off".to_string()));
    }

    #[test]
    fn an_update_that_waited_reads_what_was_written_meanwhile() {
        let mut f = Factory::new("TEHAS_PLUGINS_OFF='a b'\n");
        let mut start = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        let at = |p: &str| f.d.join(p).to_string_lossy().into_owned();
        start.set("HOME", at("person").as_bytes());
        start.set("TEHAS_INSTANCE_DIR", at("instance").as_bytes());
        // What it had loaded before.
        start.set("TEHAS_PLUGINS_OFF", "");
        let home = f.home();
        let step = |x: &mut Fake| {
            let no = |_: &str, _: &str| Err(crate::NoAsset::Failed("test-".to_string()));
            super::super::step_now(x, &start, &home, &no, &|_, _, _| Ok(()))
        };
        let said = step(&mut f.x);
        assert!(!said.refused, "{:?}", said.lines);
        for name in ["a", "b"] {
            assert!(!update::serves(&f.home(), name), "{:?}", said.lines);
        }
        // Settings refused by then: the plugins stay as they are.
        prepare::write_enablement(&home, "a", &Enablement::on()).unwrap();
        fs::write(f.d.join("instance/instance.env"), "TEHAS_PLUGINS=a\n").unwrap();
        let mut x = Fake::default();
        let said = step(&mut x);
        assert!(said.refused);
        assert!(
            said.lines.concat().contains("no plugin was touched"),
            "{:?}",
            said.lines
        );
        assert!(update::serves(&home, "a") && !x.ran_any(SYSTEMCTL_BIN));
    }
}
