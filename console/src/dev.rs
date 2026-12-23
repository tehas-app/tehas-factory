//! `tehas dev`: an interactive Pi session on the factory host, in the sandbox
//! image, in a clone of the product that is kept between sessions, or with
//! `--disposable` in a fresh one removed with the session.
//! src/usage/dev.txt says what a person is told.
//!
//!   console tehas dev <arguments>            one session; exits as that says
//!   console tehas dev-login "Name <email>" [-- <pi arguments>]
//!                                            the same for another account, as
//!                                            the tehas user: libexec/dev-login
//!   console dev table                        its row of the table of runs
//!   console dev token <login> < token        keep a caller's token for the
//!                                            login: src/login_token.rs
//!
//! Every refusal that needs neither GitHub nor a write comes first. bin/tehas
//! and libexec/dev-login exec this, so the pid, the terminal and the signal
//! dispositions are the caller's. dev-login stays a script: the sudo rule of
//! `bootstrap.sh dev` names that one file and no arguments.
//!
//! The session is spawned, not exec'd: the terminal is put back after it. The
//! docker client shares this program's stdio, so it has the real terminal. The
//! clone's lock is held here for the session's life, on a file that closes on
//! exec, so the docker client does not hold it past this program.

use crate::{account, attach, clean, label, login_token};
use serde_json::Value;
use std::env;
use std::fs;
use std::io::IsTerminal;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tehas_core::home::{Home, Live};
use tehas_core::lock;
use tehas_core::models;
use tehas_core::sandbox::{self, Identity, Kind, Paths, Taken, Token};
use tehas_core::settings;
use tehas_core::slice::{self, Host, Load, Reading};

pub const USAGE: &str = include_str!("usage/dev.txt");

/// What a session cannot start without.
const NEEDS: [&str; 3] = [
    "TEHAS_REPO",
    "PI_ENSEMBLE_SUBAGENT_MODEL",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER",
];

/// What the words of the command ask for.
#[derive(Debug, Default, PartialEq)]
pub struct Words {
    pub name: String,
    pub author: String,
    pub issue: String,
    pub pi: Vec<String>,
    /// A fresh clone, removed with the session.
    pub disposable: bool,
    /// The login, folded, whose token its caller keeps for the session to
    /// act with in place of the App's; empty for the App's.
    pub login: String,
}

fn control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

fn word_char(c: char) -> bool {
    c != '<' && c != '>' && !c.is_ascii_whitespace()
}

// Name <email>, on one line.
fn author_ok(author: &str) -> bool {
    let Some((name, mail)) = author.rsplit_once(" <") else {
        return false;
    };
    let Some((user, host)) = mail.strip_suffix('>').and_then(|mail| mail.split_once('@')) else {
        return false;
    };
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| word_char(c) && c != '@');
    !control(author)
        && !name.contains(['<', '>'])
        && name.chars().next().is_some_and(word_char)
        && name.chars().next_back().is_some_and(word_char)
        && plain(user)
        && plain(host)
}

// One plain word: it becomes a directory, a file name and a container name.
fn name_ok(name: &str) -> bool {
    !name.starts_with(['_', '-'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The words, or what to refuse them with.
fn parse(given: &[String]) -> Result<Option<Words>, String> {
    let mut words = Words {
        name: "main".to_string(),
        ..Words::default()
    };
    let mut named = false;
    let mut at = 0;
    while at < given.len() {
        let word = given[at].as_str();
        let next = given.get(at + 1).map(String::as_str);
        match word {
            "-h" | "--help" => return Ok(None),
            "--author" => {
                let Some(author) = next else {
                    return Err("--author needs a value: \"Name <email>\"".to_string());
                };
                if !author_ok(author) {
                    return Err(format!(
                        "not an author, expected \"Name <email>\": {author}"
                    ));
                }
                words.author = author.to_string();
                at += 2;
            }
            "--issue" => {
                let Some(issue) = next else {
                    return Err("--issue needs an issue number".to_string());
                };
                let digits = !issue.is_empty() && issue.bytes().all(|b| b.is_ascii_digit());
                if !digits || issue.starts_with('0') {
                    return Err(format!("not an issue number: {issue}"));
                }
                words.issue = issue.to_string();
                at += 2;
            }
            "--disposable" => {
                words.disposable = true;
                at += 1;
            }
            "--login" => {
                let Some(login) = next else {
                    return Err("--login needs a login".to_string());
                };
                let Some(folded) = login_token::login_of(login) else {
                    // Never the word itself: a token mistyped into the
                    // login's place must not come back on the screen.
                    return Err("not a login: the word after --login names none".to_string());
                };
                words.login = folded;
                at += 2;
            }
            "--" => {
                words.pi = given[at + 1..].to_vec();
                break;
            }
            "" => return Err(format!("unknown argument: {word}")),
            w if w.starts_with('-') || named => return Err(format!("unknown argument: {w}")),
            w => {
                // The word token is taken, whatever shape the call puts
                // it in: a name is never that word, and the two word
                // form above is the only way through it.
                if w == "token" {
                    return Err("the word token asks a login: tehas dev token <login>".to_string());
                }
                words.name = w.to_string();
                named = true;
                at += 1;
            }
        }
    }
    if !name_ok(&words.name) {
        return Err(format!(
            "not a name for a clone (letters, digits, _ and -): {}",
            words.name
        ));
    }
    if !words.login.is_empty() && !words.disposable {
        return Err(
            "--login needs --disposable: a caller's token goes only into a disposable session"
                .to_string(),
        );
    }
    Ok(Some(words))
}

// The container's name: the one the run line carries, and the one a caught
// signal stops the container by.
fn container_name(name: &str) -> String {
    format!("tehas-dev-{name}")
}

// The command of a docker call of this command: the one place its program
// name is written, for the session's line and for the stop of a container a
// caught signal leaves behind.
fn docker() -> Command {
    Command::new("docker")
}

// The docker line of a session, in order.
struct Session<'a> {
    name: &'a str,
    limits: &'a [String],
    security: &'a [String],
    user: &'a str,
    tree: &'a str,
    mounts: &'a [String],
    images: Option<&'a str>,
    envs: &'a [String],
    hosts: &'a [String],
    image: &'a str,
    pi: &'a [String],
}

impl Session<'_> {
    fn words(&self) -> Vec<String> {
        let mut w: Vec<String> = [
            "run",
            sandbox::NEVER_PULL,
            "--rm",
            "-it",
            "--init",
            "--name",
        ]
        .map(String::from)
        .to_vec();
        w.push(container_name(self.name));
        w.extend_from_slice(self.limits);
        w.extend_from_slice(self.security);
        w.extend(["--user", self.user, "-w", self.tree].map(String::from));
        w.extend_from_slice(self.mounts);
        if let Some(images) = self.images {
            w.extend([
                "-v".to_string(),
                format!("{images}:{images}:ro"),
                "-e".to_string(),
                format!("PI_ENSEMBLE_EXTRA_IMAGE_DIRS={images}"),
            ]);
        }
        w.extend_from_slice(self.envs);
        // By name: Pi draws a terminal interface, and docker's own default
        // describes a plainer terminal than most people sit at.
        w.extend(["-e", "TERM", "-e", "COLORTERM"].map(String::from));
        w.extend_from_slice(self.hosts);
        w.extend([self.image, "pi"].map(String::from));
        w.extend_from_slice(self.pi);
        w
    }
}

fn table() -> String {
    let image = "PI_ENSEMBLE_IMAGE";
    let session = Session {
        name: "",
        limits: &[],
        security: &[],
        user: "",
        tree: "",
        mounts: &[],
        images: None,
        envs: &[],
        hosts: &[],
        image,
        pi: &[],
    };
    let words = session.words();
    let at = words.iter().position(|w| w == image);
    let entry = at.map_or("", |i| &words[i + 1]);
    format!("dev\t{image}\t{entry}")
}

fn split_author(author: &str) -> (String, String) {
    let name = author.rsplit_once(" <").map_or(author, |(n, _)| n);
    let mail = author.rsplit_once('<').map_or(author, |(_, m)| m);
    (
        name.to_string(),
        mail.strip_suffix('>').unwrap_or(mail).to_string(),
    )
}

// Anything with files in it that has no .git directory is somebody's, not ours.
fn not_a_clone(tree: &Path) -> bool {
    tree.exists() && (!tree.is_dir() || fs::read_dir(tree).map_or(true, |mut d| d.next().is_some()))
}

// Made beside its place and moved there whole. A clone that stopped halfway has a
// .git directory too, and the next run would take it for a finished one. The name
// starts with a dot, which no clone's name can.
fn make_clone(devs: &str, name: &str, tree: &str, src: &str, branch: &str) -> bool {
    let making = format!("{devs}/.{name}.making");
    let _ = fs::remove_dir_all(&making);
    // A person's tree, kept between sessions: its whole history.
    let made = sandbox::clone(src, &making, branch, 0)
        && (!Path::new(tree).is_dir() || fs::remove_dir(tree).is_ok())
        && fs::rename(&making, tree).is_ok();
    if !made {
        let _ = fs::remove_dir_all(&making);
    }
    made
}

// The running cycles, from the view or from the one object an earlier version
// wrote.
fn running_said(view: &str) -> Option<String> {
    let doc: Value = serde_json::from_str(view).ok()?;
    let one = [doc.clone()];
    let cycles: &[Value] = match doc.get("cycles") {
        Some(Value::Array(list)) => list,
        Some(_) => return None,
        None if doc.get("running") == Some(&Value::Bool(true)) => &one,
        None => &[],
    };
    let issues: Vec<String> = cycles
        .iter()
        .filter_map(|c| c.get("issue"))
        .map(|i| i.as_str().map_or_else(|| i.to_string(), str::to_string))
        .collect();
    match issues.as_slice() {
        [] => None,
        [one] => Some(format!(
            "a cycle is running on issue {one}; the session shares the model endpoint with it"
        )),
        many => Some(format!(
            "cycles are running on issues {}; the session shares the model endpoint with them",
            many.join(", ")
        )),
    }
}

// What the room looks like now, with the cycles that hold a lock. The session's
// own memory comes off it once its container runs.
fn room_said(home: &str, usable: &slice::Usable, load: &Load) -> String {
    let issues = lock::held_in(&Home::new(home).cycles_dir());
    let cycles = Home::of_text(home).cycles_dir();
    let cids: Vec<String> = issues
        .iter()
        .map(|n| cycles.join(format!("{n}.cid")).display().to_string())
        .collect();
    let reading = Reading::of_room(slice::root(), &cids);
    let room = slice::room(&reading, usable, &load.reserve, issues.len() as u64);
    let why = match room.why.as_str() {
        "pressure" => " (it is under memory pressure)".to_string(),
        "full" => " (it holds as many containers as their ceilings fit)".to_string(),
        "unreadable" if room.note.is_empty() => " (its use could not be read)".to_string(),
        "unreadable" => format!(" (its use could not be read: {})", room.note),
        _ => String::new(),
    };
    format!(
        "tehas dev: tehas.slice has room for {} more cycles{why}",
        room.room
    )
}

// Pi leaves the terminal on its alternate screen with the cursor hidden when its
// container is killed. These do nothing to a terminal that is in order.
fn terminal_back() {
    if !std::io::stdout().is_terminal() {
        return;
    }
    let run = |program: &str, word: &str| {
        let _ = Command::new(program)
            .arg(word)
            .stderr(Stdio::null())
            .status();
    };
    run("stty", "sane");
    run("tput", "rmcup");
    run("tput", "cnorm");
}

fn refuse(line: String) -> u8 {
    eprintln!("{line}");
    78
}

/// Whose name the commits carry.
struct Committer {
    /// The author to store; empty for the bot.
    author: String,
    name: String,
    email: String,
    said: String,
}

// The author given now, else the stored one, else the bot's, which is the tehas
// user's own git identity. Err is the exit status.
fn committer(given: &Words, stored: &str) -> Result<Committer, u8> {
    let mut author = given.author.clone();
    if author.is_empty() && Path::new(stored).exists() {
        let text = fs::read_to_string(stored).unwrap_or_default();
        author = text.lines().next().unwrap_or("").to_string();
        if !author_ok(&author) {
            eprintln!("tehas dev: {stored} does not hold \"Name <email>\"; give --author again");
            return Err(64);
        }
    }
    if !author.is_empty() {
        let (name, email) = split_author(&author);
        let said = author.clone();
        return Ok(Committer {
            author,
            name,
            email,
            said,
        });
    }
    let (name, email) = (
        crate::review::git_global("user.name"),
        crate::review::git_global("user.email"),
    );
    if name.is_empty() || email.is_empty() {
        eprintln!(
            "tehas dev: git user.name and user.email are not set for {}, and {} has no --author",
            account::name(),
            given.name
        );
        return Err(64);
    }
    let said =
        format!("the bot, {name} <{email}>. Give --author \"Name <email>\" once to use your own");
    Ok(Committer {
        author,
        name,
        email,
        said,
    })
}

// What marks a clone as a disposable session's: written by the host beside the
// clone, where no container is given anything, before the clone is made, and
// removed last.
fn marker(devs: &str, name: &str) -> String {
    format!("{devs}/{name}.disposable")
}

// Where a stored author is read and written: nowhere for a disposable session.
fn stored_author(given: &Words, devs: &str) -> String {
    if given.disposable {
        return String::new();
    }
    format!("{devs}/{}.author", given.name)
}

// Whether the clone is still to make. An existing clone is known by its .git
// directory and by nothing git would have to be run for. A disposable session
// always makes it: what an earlier one of the name left goes first, under the
// lock. It never takes a kept clone, and a kept session never starts in what a
// disposable one left. Err is the exit status.
fn fresh_clone(given: &Words, devs: &str) -> Result<bool, u8> {
    let tree = format!("{devs}/{}", given.name);
    let mark = marker(devs, &given.name);
    // Only a regular file is a marker: a link or a directory at its name was
    // not written by this command, and nothing it points to is touched.
    let entry = fs::symlink_metadata(&mark).ok();
    let left = entry.as_ref().is_some_and(fs::Metadata::is_file);
    if entry.is_some() && !left {
        return Err(refuse(format!(
            "tehas dev: {mark} is not a file this command wrote, not touching {tree}"
        )));
    }
    let fresh = !Path::new(&tree).join(".git").is_dir();
    match (given.disposable, left) {
        (true, true) => return Ok(true),
        (false, true) => {
            return Err(refuse(format!(
                "tehas dev: {tree} was left by a disposable session; start it with --disposable to remove it and begin again"
            )))
        }
        (true, false) if !fresh => {
            return Err(refuse(format!(
                "tehas dev: {tree} is a kept clone, a disposable session does not take it"
            )))
        }
        _ => {}
    }
    if fresh && not_a_clone(Path::new(&tree)) {
        return Err(refuse(format!(
            "tehas dev: {tree} exists and is not a clone, not touching it"
        )));
    }
    Ok(fresh)
}

// What a disposable session of <name> has, removed: the clone, its state, its
// images, and then its marker. What stayed, each named.
fn remove_disposable(devs: &str, name: &str) -> Vec<String> {
    let mut stayed: Vec<String> = [
        format!("{devs}/{name}"),
        format!("{devs}/{name}.state"),
        format!("{devs}/{name}.images"),
    ]
    .into_iter()
    .filter(|p| !clean::remove(Path::new(p)))
    .collect();
    let mark = marker(devs, name);
    if stayed.is_empty() && !clean::remove(Path::new(&mark)) {
        stayed.push(mark);
    }
    stayed
}

// Under the lock, before a disposable session's clone is made: its marker,
// and nothing an earlier session of the name left. The build output directory
// is made again, as the lock left it.
fn begin_disposable(given: &Words, devs: &str) -> Result<(), String> {
    let name = &given.name;
    let mark = marker(devs, name);
    let state = format!("{devs}/{name}.state");
    let mut left = vec![format!("{devs}/{name}"), state.clone()];
    // With --issue the images were fetched for this session already.
    if given.issue.is_empty() {
        left.push(format!("{devs}/{name}.images"));
    }
    // Never through a link: the check under the lock found a regular file
    // or nothing.
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&mark);
    if written.is_err() {
        return Err(format!("tehas dev: cannot write {mark}"));
    }
    if let Some(p) = left.iter().find(|p| !clean::remove(Path::new(p))) {
        return Err(format!(
            "tehas dev: could not remove {p}, which an earlier disposable session of {name} left"
        ));
    }
    fs::create_dir_all(format!("{state}/target"))
        .map_err(|_| format!("tehas dev: cannot make {state}/target"))
}

// Every refusal that needs neither GitHub nor a write, in the order a session
// meets them. Nothing here writes. Err is the exit status.
fn ready(given: &Words) -> Result<Taken, u8> {
    // No container starts outside the slice, and none with half its limits.
    let taken = sandbox::take(&Host::here(), &Load::from_env(), "tehas dev", "a session");
    let taken = taken.map_err(refuse)?;
    let on = |k: &str| env::var(k).is_ok_and(|v| v == "1");
    if !given.issue.is_empty() && !on("TEHAS_WORK_IMAGES") {
        return Err(refuse(
            "tehas dev: this instance gives no images (TEHAS_WORK_IMAGES), so --issue has nothing to give"
                .to_string(),
        ));
    }
    let devs = format!("{}/dev", env::var("TEHAS_HOME").unwrap_or_default());
    committer(given, &stored_author(given, &devs))?;
    fresh_clone(given, &devs)?;
    Ok(taken)
}

// The issue's images, by the rules a cycle is given them. Who applied
// the label decides (rule 5). Err is the exit status.
fn images(given: &Words) -> Result<(), u8> {
    if given.issue.is_empty() {
        return Ok(());
    }
    let devs = format!("{}/dev", env::var("TEHAS_HOME").unwrap_or_default());
    fs::create_dir_all(&devs).map_err(|_| 78u8)?;
    let dir = format!("{devs}/{}.images", given.name);
    let approved =
        match label::allowed_issue(&given.issue, Some(tehas_core::credit::GrantLabel::Ready)) {
            0 => Ok("approved"),
            2 => Err("the issue's label events could not be read for its images".to_string()),
            _ => Ok(""),
        };
    let got = approved.and_then(|word| attach::issue_images(&given.issue, &dir, word));
    if let Err(why) = got {
        let _ = fs::remove_dir_all(&dir);
        eprintln!("tehas dev: {why}, not starting a session");
        return Err(4);
    }
    let reads = attach::reads_images(&env::var("PI_ENSEMBLE_IMAGE").unwrap_or_default());
    for line in attach::said(&dir, "session", &reads)
        .iter()
        .flat_map(|t| t.split('\n'))
    {
        tehas_core::outln!("tehas dev: {line}");
    }
    Ok(())
}

// With --login: the session of the login opened, its caller's first token
// given and checked with the provider, or the exit status. The wait for the
// token is TEHAS_DEV_TOKEN_WAIT seconds, two minutes when unset.
fn caller(
    given: &Words,
    home: &str,
    stopped: &dyn Fn() -> bool,
) -> Result<Option<login_token::Session>, u8> {
    if given.login.is_empty() {
        return Ok(None);
    }
    let whose = crate::wiring::token_login(&env::var("TEHAS_REPO").unwrap_or_default());
    let whose = whose.ok_or_else(|| refuse("tehas dev: TEHAS_REPO is not owner/name".into()))?;
    let kind = login_token::kind().ok_or_else(|| {
        refuse(
            "tehas dev: the release's default entries name no provider and no token shapes".into(),
        )
    })?;
    let wait = env::var("TEHAS_DEV_TOKEN_WAIT")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(120);
    let wait = std::time::Duration::from_secs(wait);
    let place = Home::of_text(home);
    login_token::start(&place, &given.login, wait, &*whose, &kind, stopped).map(Some)
}

// Up to the point the container's words can be made. Err is the exit status.
fn prepared(given: &Words) -> Result<Taken, u8> {
    crate::settings::loaded(&NEEDS)?;
    sandbox::settings_ok().map_err(refuse)?;
    settings::checkout().map_err(refuse)?;
    settings::branch().map_err(refuse)?;
    let taken = ready(given)?;
    // The session's token for the container's git, had from the token
    // command; it goes by name to what is started and is never an
    // argument. No token of the App's own and none of the load stands in
    // the environment any child inherits.
    crate::session::tokens("tehas dev")?;
    images(given)?;
    Ok(taken)
}

/// `tehas dev`.
pub fn start(given: &[String]) -> u8 {
    // The caller's give, as `tehas dev token <login> < token`: the verb of
    // src/login_token.rs, which a person reaches through this command too.
    if let [verb, login] = given {
        if verb == "token" {
            return login_token::command(login, crate::wiring::token_login);
        }
    }
    let words = match parse(given) {
        Ok(Some(words)) => words,
        Ok(None) => {
            tehas_core::out!("{USAGE}");
            return 0;
        }
        Err(why) => {
            eprintln!("tehas dev: {why}");
            eprint!("{USAGE}");
            return 64;
        }
    };
    match prepared(&words) {
        Ok(taken) => session(&words, &taken),
        Err(rc) => rc,
    }
}

// What another account may ask for: its author and pi's arguments, nothing more.
fn login_words<'a>(account: &str, given: &'a [String]) -> Result<(&'a str, &'a [String]), String> {
    if account.is_empty() {
        return Err("this is run by sudo for another account; type: tehas dev".to_string());
    }
    if !name_ok(account) {
        return Err(format!(
            "the account name {account} cannot name a clone (letters, digits, _ and -)"
        ));
    }
    let Some((author, rest)) = given.split_first() else {
        return Err("no author was given; type: tehas dev".to_string());
    };
    match rest.split_first() {
        None => Ok((author, rest)),
        Some((word, pi)) if word == "--" => Ok((author, pi)),
        Some((word, _)) => Err(format!("unknown argument: {word}")),
    }
}

// sudo cleared the environment, so the tehas user's own is loaded, as the timers
// do. It is a shell file, and it exports what a command should have and keeps the
// rest to itself. The shell ends in this program again.
const ENTER: &str = r#"if [ -r "$0" ]; then . "$0"; fi; exec "$@""#;

/// `tehas dev` for another account, as the tehas user. The clone is the account
/// sudo was asked by (SUDO_USER, which the caller cannot set); the author is a
/// label, checked for its shape. Exit: that of the session; 64 not started by
/// sudo, an account whose name cannot name a clone, or other arguments.
pub fn login(given: &[String]) -> u8 {
    let account = env::var_os("SUDO_USER").unwrap_or_default();
    let account = account.to_string_lossy();
    let (author, pi) = match login_words(&account, given) {
        Ok(words) => words,
        Err(why) => {
            eprintln!("tehas dev: {why}");
            return 64;
        }
    };
    let Some(program) = env::current_exe().ok() else {
        return refuse("tehas dev: this program cannot find itself".to_string());
    };
    let Some(root) = program.parent().and_then(Path::parent) else {
        return refuse(format!("tehas dev: no home above {}", program.display()));
    };
    // The caller's directory is usually one the tehas user cannot read.
    let home = env::var_os("HOME").unwrap_or_default();
    if env::set_current_dir(home).is_err() {
        let _ = env::set_current_dir("/");
    }
    let failed = Command::new("bash")
        .args(["-c", ENTER])
        .arg(root.join("env.sh"))
        .arg(&program)
        .args(["tehas", "dev", &account, "--author", author, "--"])
        .args(pi)
        .exec();
    refuse(format!("tehas dev: cannot run bash: {failed}"))
}

fn session(given: &Words, taken: &Taken) -> u8 {
    let var = |k: &str| env::var(k).unwrap_or_default();
    let name = given.name.as_str();
    let load = Load::from_env();
    let branch = match settings::branch() {
        Ok(branch) => branch,
        Err(line) => return refuse(line),
    };
    let home = var("TEHAS_HOME");
    let devs = format!("{home}/dev");
    let tree = format!("{devs}/{name}");
    let stored = stored_author(given, &devs);
    // The clone's own state on the host: what this session writes and nothing a
    // cycle wrote. Kept with the clone, or removed with a disposable one.
    let state = format!("{devs}/{name}.state");
    let runs = format!("{state}/runs");

    let who = match committer(given, &stored) {
        Ok(who) => who,
        Err(rc) => return rc,
    };
    if let Err(rc) = fresh_clone(given, &devs) {
        return rc;
    }
    if fs::create_dir_all(&devs).is_err() {
        return 78;
    }
    if !stored.is_empty()
        && !who.author.is_empty()
        && fs::write(&stored, format!("{}\n", who.author)).is_err()
    {
        return refuse(format!("tehas dev: cannot write {stored}"));
    }
    // One session acts with a login's token at a time, and its caller gives
    // the token once it is open: its end, or a refusal before it, removes it.
    let token = if given.login.is_empty() {
        Token::App
    } else {
        Token::Caller(&given.login)
    };
    // Ctrl-C belongs to the session: it must not take the terminal's
    // reset away. The flags are taken BEFORE the caller's first token
    // can stand: between that wait and the container lie the clone's
    // lock, the fetch and the clone, and a signal in that window must
    // find the flags standing, so the token given then goes back with
    // its session and nothing starts.
    let interrupted = Arc::new(AtomicBool::new(false));
    let _ = signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&interrupted));
    // A disposable session is removed when its container ends, also when the
    // terminal closes or the command is told to stop.
    if given.disposable {
        for sig in [signal_hook::consts::SIGHUP, signal_hook::consts::SIGTERM] {
            let _ = signal_hook::flag::register(sig, Arc::clone(&interrupted));
        }
    }
    // The question the two waits ask, for the first token and for the
    // clone's lock, and the answer when one of them is stopped.
    let stopped = {
        let standing = Arc::clone(&interrupted);
        move || standing.load(Ordering::SeqCst)
    };
    let stopped_answer = |caller: &mut Option<login_token::Session>| -> u8 {
        if let Some(session) = caller.take() {
            session.end();
        }
        tehas_core::outln!("tehas dev: stopped before the session started");
        130
    };
    let mut caller = match caller(given, &home, &stopped) {
        Ok(caller) => caller,
        Err(rc) => return rc,
    };
    // A signal during the wait for the token: what the caller gave goes
    // back with its session and no container is started.
    if stopped() {
        return stopped_answer(&mut caller);
    }

    // The clone's lock, held for the session's life, so no session meets a
    // target half removed.
    let wait = env::var("TEHAS_DEV_LOCK_WAIT")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(300);
    let target = format!("{state}/target");
    // It makes the build output again under the lock, if the cleaner took it
    // during the wait: docker would make it root's.
    let Ok(_lock) = clean::open_session(&home, name, wait, &stopped) else {
        if stopped() {
            return stopped_answer(&mut caller);
        }
        return refuse(format!("tehas dev: not starting a session of {name}"));
    };
    // Asked again under the lock: during the wait another session of the name
    // may have made its clone, or left something at its name.
    let fresh = match fresh_clone(given, &devs) {
        Ok(fresh) => fresh,
        Err(rc) => {
            // Only empty ones, as the lock made them.
            let _ = fs::remove_dir(&target);
            let _ = fs::remove_dir(&state);
            return rc;
        }
    };
    // A refusal from here on, once a disposable clone may be made, removes it.
    let undone = |line: String| {
        if given.disposable {
            said_stayed(name, &remove_disposable(&devs, name));
        }
        refuse(line)
    };

    if given.disposable {
        let src = var("TEHAS_WORK_REPO");
        // The tip the product's remote has now, not the one the checkout
        // last fetched.
        if !tehas_core::depth::fetch_tip(&src, &branch) {
            // Nothing made: only what the lock made empty, and the images
            // fetched for this session.
            let _ = fs::remove_dir(&target);
            let _ = fs::remove_dir(&state);
            if !given.issue.is_empty() {
                let _ = fs::remove_dir_all(format!("{devs}/{name}.images"));
            }
            eprintln!(
                "tehas dev: could not fetch {branch} from the product's remote into {src}, not starting a disposable session"
            );
            return 1;
        }
        if let Err(line) = begin_disposable(given, &devs) {
            return refuse(line);
        }
    }
    if fresh {
        if !make_clone(&devs, name, &tree, &var("TEHAS_WORK_REPO"), &branch) {
            if given.disposable {
                said_stayed(name, &remove_disposable(&devs, name));
            }
            // Only empty ones: a state a person kept from an earlier clone stays.
            let _ = fs::remove_dir(&target);
            let _ = fs::remove_dir(&state);
            return refuse(format!(
                "tehas dev: could not make the clone {tree}, not starting a session"
            ));
        }
        let when = if given.disposable {
            "fetched now"
        } else {
            "last fetched"
        };
        tehas_core::outln!(
            "tehas dev: made {tree} at the tip of {branch} the product checkout {when}"
        );
    }

    let who_git = Identity {
        tree: &tree,
        name: &who.name,
        email: &who.email,
    };
    let envs = match sandbox::env_options(
        Kind::Session,
        &who_git,
        &sandbox::ensemble(Kind::Session),
        &sandbox::tokens(),
    ) {
        Ok(envs) => envs,
        Err(why) => return undone(format!("tehas dev: {why}, not starting a session")),
    };
    let paths = Paths {
        tree: &tree,
        host: &tree,
        state: &state,
        runs: &runs,
    };
    let mounts = sandbox::prepared_mounts_with(Kind::Session, &paths, token).map_err(|why| {
        if !why.is_empty() {
            eprintln!("{why}");
        }
    });
    let at = Path::new(&state);
    let models = models::write_for_container(&at.join("models.json"), &at.join("endpoints"));
    let (Ok(mounts), Some(())) = (mounts, models) else {
        return undone("tehas dev: could not prepare the sandbox, not starting a session".into());
    };
    let hosts = match sandbox::network(&var("PI_ENSEMBLE_HOST_ALIASES")) {
        Ok(hosts) => hosts,
        Err(why) => return undone(format!("tehas dev: {why}, not starting a session")),
    };

    tehas_core::outln!("tehas dev: {tree}, commits as {}", who.said);
    if let Token::Caller(login) = token {
        tehas_core::outln!("tehas dev: acts as {login}, with the token its caller keeps fresh");
    }
    let view = fs::read_to_string(Home::of_text(&home).live(Live::Running)).unwrap_or_default();
    if let Some(said) = running_said(&view) {
        tehas_core::outln!("tehas dev: {said}");
    }
    tehas_core::outln!("{}", room_said(&home, &taken.slice, &load));

    let images = (!given.issue.is_empty()).then(|| format!("{devs}/{name}.images"));
    let user = sandbox::user();
    let image = var("PI_ENSEMBLE_IMAGE");
    let line = Session {
        name,
        limits: &taken.limits,
        security: &taken.security,
        user: &user,
        tree: &tree,
        mounts: &mounts,
        images: images.as_deref(),
        envs: &envs,
        hosts: &hosts,
        image: &image,
        pi: &given.pi,
    };
    // The session's Pi signs its git with the helper the image must carry:
    // an image of an older release lacks the file and the person would sit
    // at a mute git (tehas-app/tehas-factory#5087). Ask before the agent
    // begins, as the cycle's start does; a docker that cannot ask is the
    // session's own question to answer. And the client carries no
    // GH_TOKEN of the host's own environment: the container's git signs
    // from its credential folder, as the push check's does
    // (tehas-app/tehas-factory#5087).
    if tehas_core::sandbox::image_holds_helper(&image) == Ok(false) {
        return undone(format!(
            "tehas dev: the sandbox image {image} is older than this host: it carries no {}; build it with {home}/sandbox/build.sh or, for an image of your own, put the helper into it, no session",
            tehas_core::sandbox::CREDENTIAL_HELPER
        ));
    }
    // A signal during the making: nothing starts now, and what the
    // caller gave goes back with its session.
    if interrupted.load(Ordering::SeqCst) {
        if let Some(session) = caller.take() {
            session.end();
        }
        return undone("tehas dev: stopped before the container started".to_string());
    }
    // forge.sock, served from just before the container starts until it
    // ends, and ended on every way out (src/forge.rs).
    let lookup = tehas_core::features::env_lookup;
    let own = caller
        .as_ref()
        .and_then(|session| Some(session.lent(login_token::kind()?)));
    let forge = match token {
        Token::App => crate::forge::start(
            "tehas dev",
            Path::new(&state),
            Path::new(&home),
            &lookup,
            || crate::forge::lender("tehas dev", &lookup),
        ),
        Token::Caller(login) => own.and_then(|own| {
            crate::forge::start_person(
                "tehas dev",
                Path::new(&state),
                Path::new(&home),
                &lookup,
                login,
                own,
                &|line| eprintln!("{line}"),
            )
        }),
    };
    let mut run = docker();
    let status = run.args(line.words()).env_remove("GH_TOKEN").status();
    drop(forge);
    let rc = status.map_or(127, |s| {
        s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0))
    });
    terminal_back();
    if given.disposable {
        // A hangup ends the docker client while its container keeps running:
        // after a caught signal, stop the container by name before anything
        // of the name is removed. One that ended on its own is gone with
        // --rm, and a stop names nothing then.
        if interrupted.load(Ordering::SeqCst) {
            let _ = docker()
                .args(["rm", "-f", &container_name(name)])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let mut stayed = remove_disposable(&devs, name);
        let token_gone = caller.map(login_token::Session::end);
        if let (Token::Caller(login), Some(false)) = (token, token_gone) {
            stayed.push(
                Home::of_text(&home)
                    .login_token_dir(login)
                    .display()
                    .to_string(),
            );
        }
        if said_stayed(name, &stayed) {
            return 74;
        }
        tehas_core::outln!("tehas dev: removed {tree}, its state and its marker");
        if let Token::Caller(login) = token {
            tehas_core::outln!("tehas dev: removed the token of {login}");
        }
    }
    rc as u8
}

// Each path a disposable session could not remove, named. True when one stayed.
fn said_stayed(name: &str, stayed: &[String]) -> bool {
    for p in stayed {
        eprintln!(
            "tehas dev: could not remove {p}; the next start of {name} with --disposable removes it"
        );
    }
    !stayed.is_empty()
}

pub fn main(given: &[String]) -> u8 {
    match given {
        [verb] if verb == "table" => {
            tehas_core::outln!("{}", table());
            0
        }
        [verb, login] if verb == "token" => login_token::command(login, crate::wiring::token_login),
        _ => {
            eprintln!("console dev: usage: table | token <login> < token");
            64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn an_author_is_a_name_and_an_address_on_one_line() {
        for good in [
            "Ada Lovelace <ada@example.com>",
            "A <a@b>",
            "A B-C D <x.y@z>",
        ] {
            assert!(author_ok(good), "{good}");
        }
        for bad in [
            "",
            "Ada",
            "<a@b>",
            " Ada <a@b>",
            "Ada  <a@b> x",
            "Ada <a b@c>",
            "Ada <ab>",
            "Ada <a@b@c>",
            "A<da <a@b>",
            "Ada\n <a@b>",
        ] {
            assert!(!author_ok(bad), "{bad}");
        }
    }

    /// A token mistyped into the login's place must not come back on
    /// the screen: the line says it is no login, never what it was.
    #[test]
    fn the_login_refusal_never_says_the_word_it_was_given() {
        // The dot is a token character and no login character: exactly
        // the line a person mistypes into the login's place.
        let why = parse(&given(&["--disposable", "--login", "ghu_abc.def456789"])).unwrap_err();
        assert!(why.starts_with("not a login"), "{why}");
        assert!(!why.contains("ghu_"), "{why}");
    }

    #[test]
    fn the_words_of_a_session() {
        let w = parse(&given(&[
            "zed", "--author", "A <a@b>", "--issue", "7", "--", "-r", "x",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(w.name, "zed");
        assert_eq!(w.author, "A <a@b>");
        assert_eq!(w.issue, "7");
        assert_eq!(w.pi, ["-r", "x"]);
        assert_eq!(parse(&given(&[])).unwrap().unwrap().name, "main");
        assert!(!w.disposable);
        let once = parse(&given(&["p-alice", "--disposable"]))
            .unwrap()
            .unwrap();
        assert_eq!((once.name.as_str(), once.disposable), ("p-alice", true));
        assert_eq!(once.login, "");
        let caller = parse(&given(&["p-alice", "--disposable", "--login", "Alice"]))
            .unwrap()
            .unwrap();
        assert_eq!(caller.login, "alice");
        assert_eq!(parse(&given(&["--help"])).unwrap(), None);
    }

    #[test]
    fn words_that_cannot_be_right_are_refused() {
        for bad in [
            vec!["--resume"],
            vec!["main", "other"],
            vec![""],
            vec!["a/b"],
            vec!["_x"],
            vec!["--author"],
            vec!["--author", "nobody"],
            vec!["--issue"],
            vec!["--issue", "x"],
            vec!["--issue", "07"],
            vec!["--issue", ""],
            vec!["--login"],
            vec!["--disposable", "--login", "a/b"],
            vec!["--disposable", "--login", "../x"],
            vec!["--disposable", "--login", ""],
            vec!["--login", "alice"],
        ] {
            assert!(parse(&given(&bad)).is_err(), "{bad:?}");
        }
    }

    /// The taken word is refused wherever a name is taken, so no order of
    /// the flags lets a clone be named token. The two word form above the
    /// parse still gives a login its token, and a word only like the
    /// taken one is a name.
    #[test]
    fn the_taken_word_never_names_a_clone_and_a_like_word_still_does() {
        for bad in [
            vec!["token"],
            vec!["--disposable", "token"],
            vec!["token", "--disposable"],
        ] {
            assert_eq!(
                parse(&given(&bad)).err(),
                Some("the word token asks a login: tehas dev token <login>".to_string()),
                "{bad:?}"
            );
        }
        assert_eq!(parse(&given(&["tokens"])).unwrap().unwrap().name, "tokens");
    }

    #[test]
    fn an_account_gets_a_clone_of_its_own_name_and_gives_only_an_author() {
        let alone = given(&["A <a@b>"]);
        let (author, pi) = login_words("alice", &alone).unwrap();
        assert_eq!((author, pi.len()), ("A <a@b>", 0));
        let words = given(&["A <a@b>", "--", "-r", "--author", "x"]);
        let (_, pi) = login_words("alice", &words).unwrap();
        assert_eq!(pi, given(&["-r", "--author", "x"]));
        let said = |account: &str, w: &[&str]| login_words(account, &given(w)).unwrap_err();
        assert_eq!(
            said("", &["A <a@b>"]),
            "this is run by sudo for another account; type: tehas dev"
        );
        for bad in ["../main", "a.b", "-x", "_x", "a b"] {
            assert_eq!(
                said(bad, &["A <a@b>"]),
                format!("the account name {bad} cannot name a clone (letters, digits, _ and -)")
            );
        }
        assert_eq!(said("alice", &[]), "no author was given; type: tehas dev");
        assert_eq!(said("alice", &["A <a@b>", "bob"]), "unknown argument: bob");
    }

    #[test]
    fn a_session_line_has_the_terminal_the_images_and_the_arguments_of_pi() {
        let w = Session {
            name: "zed",
            limits: &given(&["--memory", "2048m"]),
            security: &given(&["--cap-drop", "ALL"]),
            user: "1:2",
            tree: "/t",
            mounts: &given(&["-v", "/a:/b"]),
            images: Some("/i"),
            envs: &given(&["-e", "GH_TOKEN"]),
            hosts: &given(&["--add-host=m:1.2.3.4"]),
            image: "img",
            pi: &given(&["-r"]),
        }
        .words();
        assert_eq!(
            w.join(" "),
            "run --pull=never --rm -it --init --name tehas-dev-zed --memory 2048m --cap-drop ALL \
             --user 1:2 -w /t -v /a:/b -v /i:/i:ro -e PI_ENSEMBLE_EXTRA_IMAGE_DIRS=/i \
             -e GH_TOKEN -e TERM -e COLORTERM --add-host=m:1.2.3.4 img pi -r"
        );
        assert_eq!(table(), "dev\tPI_ENSEMBLE_IMAGE\tpi");
    }

    #[test]
    fn the_running_cycles_are_said_once() {
        assert_eq!(running_said(""), None);
        assert_eq!(running_said(r#"{"cycles":[]}"#), None);
        let one = running_said(r#"{"cycles":[{"issue":7}]}"#).unwrap();
        assert!(one.starts_with("a cycle is running on issue 7;"));
        let two = running_said(r#"{"cycles":[{"issue":7},{"issue":8}]}"#).unwrap();
        assert!(two.starts_with("cycles are running on issues 7, 8;"));
        let old = running_said(r#"{"running":true,"issue":5}"#).unwrap();
        assert!(old.starts_with("a cycle is running on issue 5;"));
        assert_eq!(running_said(r#"{"running":false,"issue":5}"#), None);
    }

    #[test]
    fn an_author_splits_at_its_last_address() {
        assert_eq!(
            split_author("Ada L <ada@example.com>"),
            ("Ada L".to_string(), "ada@example.com".to_string())
        );
    }

    const LAW_SESSION: &str = "ghs_law_session_token";
    /// The load's own App token, which the road must take out of the
    /// environment: no load token stands in any child of a session.
    const LAW_LOAD: &str = "ghs_law_load_token";

    /// The token command of the law's home: the stub the law wrote beside
    /// the console's place, recording each ask in `asked`.
    fn law_console(home: &Path, body: &str) {
        tehas_core::testing::write_exe(home.join("console"), body).unwrap();
    }

    /// The child of this test binary runs the session road with the law's
    /// home and token command: the home goes into the child's environment,
    /// as a process-wide set_var in the parallel run would race any other
    /// test that reads it. The child says one `rc=` line the law reads.
    fn tokens_cmd(home: &Path) -> std::process::Command {
        tokens_cmd_from(&std::env::current_exe().unwrap(), home)
    }

    /// The same child run from a program of the law's own choosing, so a
    /// law can stand a copy of the test binary in the place of the console
    /// beside itself, as an installed host has it.
    fn tokens_cmd_from(exe: &Path, home: &Path) -> std::process::Command {
        let mut cmd = std::process::Command::new(exe);
        cmd.args([
            "--exact",
            "dev::tests::the_child_walks_the_dev_session_road",
            "--nocapture",
        ])
        .env("TEHAS_DEV_TOKEN_CHILD", "1")
        .env("TEHAS_DEV_TOKEN_SAY", home.join("said"))
        .env("TEHAS_HOME", home)
        .env("TEHAS_REPO", "acme/widget")
        .env("TEHAS_ADAPTER_APP_ID", "77")
        .env("TEHAS_ADAPTER_RENEW_EVERY", "3600")
        .env("TEHAS_CONSOLE", home.join("console"))
        .env("GH_TOKEN", LAW_LOAD)
        .env_remove("TEHAS_CONSOLE_CMD")
        .env_remove("TEHAS_ADAPTER_UPSTREAM")
        .env_remove("TEHAS_ADAPTER_SOCK_DIR")
        .env_remove(sandbox::CYCLE_TOKEN)
        .stdin(std::process::Stdio::null());
        cmd
    }

    fn ran(cmd: &mut std::process::Command) -> (i32, String, String) {
        let ran = cmd.output().expect("the child runs");
        (
            ran.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&ran.stdout).to_string(),
            String::from_utf8_lossy(&ran.stderr).to_string(),
        )
    }

    #[test]
    fn the_child_walks_the_dev_session_road() {
        // Only the laws above run it with the marker; alone it is nothing.
        if std::env::var("TEHAS_DEV_TOKEN_CHILD").is_err() {
            return;
        }
        let line = match crate::session::tokens("tehas dev") {
            Ok(()) => {
                let gh = env::var("GH_TOKEN").unwrap_or_else(|_| "(none)".to_string());
                let cycle = env::var(sandbox::CYCLE_TOKEN).unwrap_or_else(|_| "(none)".to_string());
                format!("rc=ok gh={gh} cycle={cycle}")
            }
            Err(rc) => format!("rc={rc}"),
        };
        // The file the law reads: stdout belongs to the harness.
        let _ = fs::write(
            std::env::var("TEHAS_DEV_TOKEN_SAY").unwrap_or_default(),
            format!("{line}\n"),
        );
    }

    fn said(home: &Path) -> String {
        fs::read_to_string(home.join("said"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    fn asked(home: &Path) -> String {
        fs::read_to_string(home.join("asked")).unwrap_or_default()
    }

    /// The dev session's token arrives through the token command alone:
    /// one ask of the session's row, the answer under the container's
    /// name, and no load token left in the environment for any child.
    #[test]
    fn the_dev_session_token_arrives_through_the_token_command() {
        let d = tehas_core::testdir::TestDir::new("dev-token-road");
        law_console(
            d.path(),
            "#!/bin/sh\necho \"$*\" >>\"$TEHAS_HOME/asked\"\ncase \"$*\" in *--session*) echo ghs_law_session_token ;; *) echo ghs_other ;; esac\n",
        );
        let (rc, out, err) = ran(&mut tokens_cmd(d.path()));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(
            said(d.path()),
            format!("rc=ok gh=(none) cycle={LAW_SESSION}"),
            "the dev session kept a token of its own or lost the command's answer: {out}{err}"
        );
        assert_eq!(
            asked(d.path()),
            "tehasbot adapter-token --session\n",
            "the road asked the token command once, for the session's row"
        );
    }

    /// A session whose token the command will not give starts nothing:
    /// 1, and the line names the path the token was asked along and never
    /// the token.
    #[test]
    fn the_dev_refuses_when_the_token_command_gives_no_session_token() {
        let d = tehas_core::testdir::TestDir::new("dev-token-none");
        tehas_core::testing::write_exe(d.join("console"), "#!/bin/sh\nexit 1\n").unwrap();
        let (rc, out, err) = ran(&mut tokens_cmd(d.path()));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(said(d.path()), "rc=1", "the road refused without a token");
        assert!(err.contains("no session token from the app"), "{err}");
        assert!(
            !err.contains(LAW_SESSION) && !err.contains(LAW_LOAD),
            "{err}"
        );
    }

    /// On an installed host `bin/tehas` sets the console without exporting
    /// it, so neither name reaches the program: the road finds the console
    /// beside itself, as dev finds itself, and never stops at 78 for a
    /// name unset. The ask then runs the copy of this test binary that
    /// stands beside it under the console's own name, which refuses: the
    /// stop is the ask's 1, not the 78.
    #[test]
    fn the_dev_finds_the_console_beside_itself_with_neither_name_set() {
        let d = tehas_core::testdir::TestDir::new("dev-console-self");
        let beside = d.join("bin/console");
        fs::create_dir_all(beside.parent().unwrap()).expect("the bin folder stands");
        tehas_core::testing::copy_exe(std::env::current_exe().unwrap(), &beside)
            .expect("a console stands beside the program");
        let (rc, out, err) = ran(tokens_cmd_from(&beside, d.path())
            .env_remove("TEHAS_CONSOLE")
            .env_remove("TEHAS_CONSOLE_CMD"));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(
            said(d.path()),
            "rc=1",
            "the console was found beside the program, only the ask refused: {out}{err}"
        );
    }
}
