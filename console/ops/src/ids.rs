//! The user ids of the accounts that may authorise work (tehas_core::accounts).
//!
//!   console ids record [--accept-id <login>]...
//!     asks GitHub for the user id of each login of TEHAS_ALLOWED_LABELERS,
//!     TEHAS_BOT_LOGIN and TEHAS_MILLWRIGHT_LOGIN (`GET /users/<login>`;
//!     the bot's whole login is listed always, also when
//!     TEHAS_MILLWRIGHT_APP names another millwright) and records the pairs in
//!     $TEHAS_HOME/state/account-ids. The pair of a login no longer listed
//!     stays, so a login listed again later must still be the same account.
//!     install.sh runs it, and `tehas update` with the --accept-id it was given.
//!
//! A login that does not resolve, or that GitHub could not be asked about,
//! stops with 78 and names it. So does a login whose id is not the recorded
//! one: the login may have changed hands, and only a person who knows it did
//! not confirms the new id with --accept-id. Nothing is written then.
//!
//! A bot is recorded under its whole login, `<slug>[bot]`, a person or an
//! organisation under its login. A file of before keeps a bot under its bare
//! slug, which is also the key of an account of that name: the pair is the
//! bot's when it holds the id GitHub gives the bot, and is then written under
//! the whole login. A bare pair that holds another id stops the run with 78,
//! unless it is the id GitHub gives a listed login of that name, or a person
//! confirms the bot's id with --accept-id; the pair stays as it is. This
//! holds for 1.x lines and realm lines alike.
//!
//! Every line is written `<realm> <login> <id>`, the realm `code-host` for
//! these logins; a pair of the tickets realm is kept as it is. A file of 1.x
//! lines, `<login> <id>`, or whose lines only end in spaces or carriage
//! returns, is read as its pairs say, checked as above, and written back
//! once in that form: the update's one rewrite (R9). A file that cannot be
//! read with certainty stops with 78 before GitHub is asked, names the line,
//! and is left as it is.
//!
//! With an upstream named, gh is given the token minted through the
//! upstream, asked the way the cycle's calls ask it (console/ops/src/github.rs):
//! neither the App's credential nor the person's is used, and a GH_TOKEN
//! of the person's is replaced. On the direct path, with an app named and
//! no GH_TOKEN, gh is given the app's token, made from its key as
//! `tehasbot github-token` makes it. A first install runs this before the
//! shim is in place, so gh has no other token. A token that cannot be had
//! stops with 78, except on the upstream path and only there: when no
//! token could be minted through the upstream the record ends with its
//! own status 75, since the same command may pass once the mint host
//! answers.
//!
//! Exit: 0 recorded, 64 bad words or an --accept-id of no listed login, 75
//! when no token could be minted through the upstream, 78 as above or
//! TEHAS_HOME unset or the file cannot be read or written.

use crate::forge::CALL_BOUND;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use tehas_core::accounts::{self, account, folded, key};
use tehas_core::forge::{Bounded, GhRunner};
use tehas_core::settings::rules::is_login;

const USAGE: &str = "usage: console ids record [--accept-id <login>]...";

/// What GitHub said of a login.
#[derive(Debug, PartialEq)]
pub enum Asked {
    Id(u64),
    /// No such account.
    Missing,
    /// The call failed for another reason, said in the words.
    Failed(String),
}

/// The pairs to record and the lines a run says, or the lines that stop it.
pub type Recorded = Result<(BTreeMap<String, u64>, Vec<String>), Vec<String>>;

/// The pairs to record, or the lines that stop the run. `logins` are the
/// settings' logins as written, `had` the recorded pairs, `accept` the logins
/// whose new id a person confirmed. Logins compare as `accounts::key` and
/// `accounts::folded` give them, as the vouch reads the file: a pair of the
/// login in another case is its pair, and is replaced by the login as
/// written; a bot and an account of its bare name are two.
pub fn record(
    logins: &[String],
    had: &BTreeMap<String, u64>,
    accept: &[String],
    ask: &mut dyn FnMut(&str) -> Asked,
) -> Recorded {
    let mut faults = Vec::new();
    let mut answers: Vec<(&String, String, u64)> = Vec::new();
    let mut asked = Vec::new();
    for login in logins {
        let key = key(login);
        if asked.contains(&folded(&key)) {
            continue;
        }
        asked.push(folded(&key));
        match ask(login) {
            Asked::Missing => faults.push(format!(
                "tehas: the login {login} does not resolve to a GitHub account; take it out of the settings or correct it"
            )),
            Asked::Failed(why) => faults.push(format!(
                "tehas: GitHub could not be asked for the user id of {login}{why}"
            )),
            Asked::Id(id) => answers.push((login, key, id)),
        }
    }
    let bare = |l: &str| folded(account(l));
    // A bare pair that holds the id GitHub gives a bot of that slug is the
    // bot's, written before bots were keyed whole.
    let old: Vec<&String> = had
        .iter()
        .filter(|(l, w)| {
            !l.ends_with("[bot]")
                && answers
                    .iter()
                    .any(|(_, k, id)| k.ends_with("[bot]") && bare(k) == folded(l) && id == *w)
        })
        .map(|(l, _)| l)
        .collect();
    let mut ids = had.clone();
    old.iter().for_each(|l| {
        ids.remove(*l);
    });
    let mut said = Vec::new();
    for (login, key, id) in &answers {
        let (fold, id) = (folded(key), *id);
        let accepted = accept.iter().any(|a| folded(&accounts::key(a)) == fold);
        let cases: Vec<&String> = had
            .keys()
            .filter(|l| folded(l) == fold && !old.contains(l))
            .collect();
        let other = cases.iter().map(|l| had[*l]).find(|w| *w != id);
        // A bot with no pair of its own whose slug has a bare one that is no
        // listed account's: that pair may be the bot's, with another id.
        let shared = (key.ends_with("[bot]") && cases.is_empty())
            .then(|| {
                had.iter()
                    .filter(|(l, _)| folded(l) == bare(key) && !old.contains(l))
                    .map(|(_, w)| *w)
                    .find(|w| {
                        !answers.iter().any(|(_, k, i)| {
                            !k.ends_with("[bot]") && folded(k) == bare(key) && i == w
                        })
                    })
            })
            .flatten();
        match (other, shared) {
            (Some(was), _) if !accepted => faults.push(format!(
                "tehas: the login {login} now has the user id {id}, not the recorded {was}: the login may have changed hands. If it is the same person, run tehas update --accept-id {login}"
            )),
            (None, Some(was)) if !accepted => faults.push(format!(
                "tehas: the bot {login} has the user id {id}; {} keeps {was} under {}, which may be this bot or another account of that name. If it was this bot, run tehas update --accept-id {login}",
                accounts::FILE,
                account(key)
            )),
            _ => {
                if let Some(w) = other {
                    said.push(format!(
                        "accounts: {login} is recorded with the user id {id} (it was {w})"
                    ));
                }
                cases.iter().for_each(|l| {
                    ids.remove(*l);
                });
                ids.insert(key.clone(), id);
            }
        }
    }
    if faults.is_empty() {
        Ok((ids, said))
    } else {
        Err(faults)
    }
}

/// The first of `accept` that names none of `logins`, in any case.
fn unlisted<'a>(accept: &'a [String], logins: &[String]) -> Option<&'a String> {
    accept
        .iter()
        .find(|a| !logins.iter().any(|l| folded(&key(l)) == folded(&key(a))))
}

/// The settings' logins as written, the allowed ones first, each login
/// read through `look`: the allowed ones, then the bot's own login and
/// the millwright's, each listed once. The bot is listed always, under
/// its whole login: with `TEHAS_MILLWRIGHT_APP` set the millwright
/// answers as the app's account, and the bot's line of the settings
/// stands beside it rather than being lost.
fn logins_of(look: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |login: String| {
        if !login.is_empty() && !out.iter().any(|l| l.eq_ignore_ascii_case(&login)) {
            out.push(login);
        }
    };
    for login in look("TEHAS_ALLOWED_LABELERS")
        .unwrap_or_default()
        .split_whitespace()
    {
        add(login.to_string());
    }
    for name in ["TEHAS_BOT_LOGIN", "TEHAS_MILLWRIGHT_LOGIN"] {
        if let Some(login) = look(name) {
            add(login.trim().to_string());
        }
    }
    out
}

/// The settings' logins as written, the allowed ones first.
fn logins() -> Vec<String> {
    logins_of(&|k| env::var(k).ok().filter(|v| !v.is_empty()))
}

/// Give gh the token this record acts with, set through `put` under the
/// two names gh and the factory's shim read. With an upstream named the
/// token is the one minted through the upstream, asked the way the
/// cycle's calls ask it: neither the App's credential nor the person's
/// is used, and a token the person left in the environment is replaced,
/// so every ask answers as the factory's own. On the direct path the
/// App's credential is given, and a token of the person's own stands.
/// The error is the exit status the refusal deserves, whether an
/// adapter host was reached, and the one line saying what could not be
/// had: a mint stopped by the settings is 78, the stop every other
/// settings fault takes; any other failure to mint through the upstream
/// is 75, and the same command may pass once the mint host answers.
fn give_gh_the_token(
    upstream: bool,
    mint: &mut dyn FnMut() -> Result<String, u8>,
    app: &mut dyn FnMut() -> Result<(), u8>,
    put: &mut dyn FnMut(&str, &str),
) -> Result<(), Missed> {
    let missed = |code, reached, why: &str| Missed {
        code,
        reached,
        why: why.to_string(),
    };
    if upstream {
        return match mint() {
            Ok(token) => {
                put("GH_TOKEN", &token);
                put("TEHAS_GH_TOKEN", &token);
                Ok(())
            }
            // A mint that stopped on the settings is not a host that may
            // yet answer: its 78 comes through, said and retried like
            // every other settings stop. Only a mint that was refused or
            // failed is the record's own 75.
            Err(tehas_core::exit::SETTINGS) => Err(missed(
                tehas_core::exit::SETTINGS,
                true,
                "the upstream mint stopped on the settings, so no user id was recorded",
            )),
            Err(crate::github::MINT_NO_HOST) => Err(missed(
                tehas_core::exit::ids::NO_MINT,
                false,
                "no token minted through the upstream: no adapter host answers, so no user id was recorded",
            )),
            Err(_) => Err(missed(
                tehas_core::exit::ids::NO_MINT,
                true,
                "no token minted through the upstream, so no user id was recorded",
            )),
        };
    }
    app().map_err(|_| {
        missed(
            tehas_core::exit::SETTINGS,
            true,
            "no GitHub token for the app, so no user id was recorded",
        )
    })
}

/// A token the record could not give its gh.
struct Missed {
    code: u8,
    /// False only when no adapter host was there to ask.
    reached: bool,
    why: String,
}

/// How a record ended: its status, or no token minted through the
/// upstream, with whether an adapter host was reached to refuse it.
#[derive(Debug, PartialEq)]
pub(crate) enum Ended {
    Status(u8),
    NoMint { reached: bool },
}

impl Ended {
    /// The exit status of `console ids record` for this ending.
    pub(crate) fn code(&self) -> u8 {
        match self {
            Ended::Status(code) => *code,
            Ended::NoMint { .. } => tehas_core::exit::ids::NO_MINT,
        }
    }
}

/// A login of the shape GitHub allows, with `[bot]` for an app: nothing that
/// could reach the path as anything but one name.
fn login_shaped(login: &str) -> bool {
    is_login(account(login))
}

fn ask_github(gh: &mut dyn GhRunner, login: &str) -> Asked {
    if !login_shaped(login) {
        return Asked::Missing;
    }
    match gh.run(&["api", &format!("users/{login}"), "--jq", ".id"]) {
        Ok(out) => match out.trim().parse::<u64>() {
            Ok(id) => Asked::Id(id),
            Err(_) => Asked::Failed(": its answer held no id".into()),
        },
        Err(why) if why.contains("404") => Asked::Missing,
        Err(why) => Asked::Failed(why),
    }
}

/// The file written whole, in the one form tehas writes: the code host's
/// pairs `ids` and the tickets realm's `tickets`.
fn write(
    home: &Path,
    ids: &BTreeMap<String, u64>,
    tickets: &BTreeMap<String, u64>,
) -> std::io::Result<()> {
    let file = home.join(accounts::FILE);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, accounts::text(ids, tickets))?;
    fs::rename(&tmp, &file)
}

/// Records the user id of `old` under `new` in `home` when the app's slug
/// changed (`accounts::carried`), and says so on standard error. Ok(true)
/// when the file was written, Ok(false) when there was nothing to add; a
/// file that cannot be read, or a write that failed, is said and is the
/// error.
pub fn carry(home: &Path, old: &str, new: &str) -> std::io::Result<bool> {
    let had = accounts::load(home).map_err(|u| {
        let line = u.says(&home.join(accounts::FILE).display().to_string());
        eprintln!("{line}");
        std::io::Error::other(line)
    })?;
    let Some(ids) = accounts::carried(&had.ids, old, new) else {
        return Ok(false);
    };
    if let Err(e) = write(home, &ids, &had.tickets) {
        eprintln!(
            "tehas: could not write {}: {e}",
            home.join(accounts::FILE).display()
        );
        return Err(e);
    }
    eprintln!(
        "tehas: {} is recorded with the user id of {}",
        accounts::bot_key(new),
        accounts::bot_key(old)
    );
    Ok(true)
}

/// `carry` in the home of `dir`, the state/github that keeps the app's
/// login, before that login is rewritten from `old` to `new`. False only
/// when the pair could not be written: the old login is then kept, so the
/// next token sees the rename and tries again. A `dir` outside a home's
/// state is said and records nothing.
pub fn carry_beside(dir: &Path, old: &str, new: &str) -> bool {
    let Some(home) = dir
        .parent()
        .filter(|s| s.ends_with("state"))
        .and_then(Path::parent)
    else {
        eprintln!(
            "tehas: {} is not in a home's state; the user id of {} is not recorded under {}",
            dir.display(),
            account(old),
            account(new)
        );
        return true;
    };
    carry(home, old, new).is_ok()
}

/// `console ids record`, for `tehas update`'s gate.
pub fn record_here(accept: &[String]) -> u8 {
    record_then(accept, &mut || 0).code()
}

/// The environment of the record's children: names hidden from the
/// process and names given to it for the length of the record, each put
/// back when the record ends. The gh the record runs inherits them from
/// the process; the process stands again as it was found, so the update
/// that ran the record goes on spawning its other children (install.sh,
/// the finisher) with the person's own environment, as setup's `tool`
/// holds its git and gh children apart from the installer's.
struct ForTheChildren {
    saved: Vec<(String, Option<std::ffi::OsString>)>,
}

impl ForTheChildren {
    fn new() -> ForTheChildren {
        ForTheChildren { saved: Vec::new() }
    }
    fn hide(&mut self, name: &str) {
        self.saved.push((name.to_string(), env::var_os(name)));
        env::remove_var(name);
    }
    fn give(&mut self, name: &str, value: &std::ffi::OsStr) {
        self.saved.push((name.to_string(), env::var_os(name)));
        env::set_var(name, value);
    }
    /// Hold the name's value for the restore without changing it: for a
    /// name another call of the record may set on the process.
    fn save(&mut self, name: &str) {
        self.saved.push((name.to_string(), env::var_os(name)));
    }
}

impl Drop for ForTheChildren {
    fn drop(&mut self) {
        for (name, value) in self.saved.drain(..).rev() {
            match value {
                Some(v) => env::set_var(name, v),
                None => env::remove_var(name),
            }
        }
    }
}

/// `record_here`, with `first` run once gh holds the token and before
/// any id is asked: a status other than 0 from it ends the record with
/// nothing written. The update records the project pin there on the
/// upstream path, so the ids go on record only once the pin is, and the
/// kept token serves both.
pub(crate) fn record_then(accept: &[String], first: &mut dyn FnMut() -> u8) -> Ended {
    let Some(home) = env::var("TEHAS_HOME").ok().filter(|h| !h.is_empty()) else {
        eprintln!("console ids: TEHAS_HOME is not set");
        return Ended::Status(78);
    };
    let logins = logins();
    if let Some(a) = unlisted(accept, &logins) {
        eprintln!(
            "tehas: --accept-id {a} names no login of TEHAS_ALLOWED_LABELERS or the millwright"
        );
        return Ended::Status(64);
    }
    // Checked before a token is made: nothing is asked of GitHub for a file
    // that cannot be recorded into.
    if let Err(code) = loaded(Path::new(&home)) {
        return Ended::Status(code);
    }
    let upstream = crate::github::names_upstream();
    // The names the record gives its children live on the process only
    // for the record's length: the gh the record runs sees them, and
    // the process holds the person's own again when the record ends, so
    // the update's later children keep the person's HOME, netrc and gh
    // config. Never set these on the process past this guard: the
    // update spawns install.sh in the same process.
    let mut children = upstream.then(ForTheChildren::new);
    if let Some(children) = children.as_mut() {
        // The socket directory is the host's word for the login user,
        // written beside the credential file: an update run from a
        // command that did not start from a login shell finds it there,
        // as env.sh exports it for one that did. Its value goes with
        // the guard: the record's mint asks with it, the process forgets.
        children.save(crate::github::ADAPTER_SOCK_NAME);
        crate::github::give_the_process_the_adapter_socket();
        // The record acts as the factory, not as the person who ran the
        // update: no token, host or stored config of theirs reaches the
        // gh the ids are asked through, which gets a config directory
        // of its own under the home.
        for name in crate::github::GH_NAMES_OF_THE_PERSON {
            children.hide(name);
        }
        // gh and git act as the factory, not as the person who ran the
        // update: the record's children are given NETRC naming an empty
        // file and HOME an empty directory of the factory's own, so no
        // netrc or file of the person's home answers a 401 for them.
        children.give("NETRC", std::ffi::OsStr::new("/dev/null"));
        let dir = match crate::github::own_gh_config_dir(Path::new(&home)) {
            Ok(dir) => dir,
            Err(why) => {
                eprintln!("tehas: ids record: the gh config directory of the factory's own cannot be made under {home}: {why}");
                return Ended::Status(78);
            }
        };
        children.give("GH_CONFIG_DIR", dir.as_os_str());
        let own_home = match crate::github::own_git_home(Path::new(&home)) {
            Ok(dir) => dir,
            Err(why) => {
                eprintln!("tehas: ids record: the home of the factory's own cannot be made under {home}: {why}");
                return Ended::Status(78);
            }
        };
        children.give("HOME", own_home.as_os_str());
    }
    if let Err(missed) = give_gh_the_token(
        upstream,
        &mut crate::github::token_env,
        &mut crate::github::give_gh_the_app,
        &mut |k, v| match children.as_mut() {
            Some(children) => children.give(k, std::ffi::OsStr::new(v)),
            None => env::set_var(k, v),
        },
    ) {
        eprintln!("tehas: ids record: {}", missed.why);
        return if missed.code == tehas_core::exit::ids::NO_MINT {
            Ended::NoMint {
                reached: missed.reached,
            }
        } else {
            Ended::Status(missed.code)
        };
    }
    let rc = first();
    if rc != 0 {
        return Ended::Status(rc);
    }
    // gh by PATH, as `tehas labels` runs it: a login shell has the app's shim
    // first, and an install from a checkout has the person's own.
    let mut gh = Bounded::new("gh", CALL_BOUND);
    Ended::Status(record_in(Path::new(&home), &logins, accept, &mut |l| {
        ask_github(&mut gh, l)
    }))
}

/// The pairs of `home`, or 78 said when its file cannot be read.
fn loaded(home: &Path) -> Result<accounts::Pairs, u8> {
    accounts::load(home).map_err(|u| {
        eprintln!(
            "{}",
            u.says(&home.join(accounts::FILE).display().to_string())
        );
        eprintln!("tehas: no user id was recorded");
        78
    })
}

/// `record` against the file of `home`, and the file written when the pairs
/// or its form changed. A file that cannot be read with certainty stops
/// before GitHub is asked and is left as it is.
fn record_in(
    home: &Path,
    logins: &[String],
    accept: &[String],
    ask: &mut dyn FnMut(&str) -> Asked,
) -> u8 {
    let file = home.join(accounts::FILE);
    let had = match loaded(home) {
        Ok(p) => p,
        Err(code) => return code,
    };
    match record(logins, &had.ids, accept, ask) {
        Ok((ids, said)) => {
            if ids != had.ids || !had.tidy {
                if let Err(e) = write(home, &ids, &had.tickets) {
                    eprintln!("tehas: could not write {}: {e}", file.display());
                    return 78;
                }
            }
            said.iter().for_each(|l| tehas_core::outln!("{l}"));
            0
        }
        Err(faults) => {
            faults.iter().for_each(|l| eprintln!("{l}"));
            eprintln!("tehas: no user id was recorded");
            78
        }
    }
}

pub fn main(given: &[String]) -> u8 {
    let mut words = given.iter();
    if words.next().map(String::as_str) != Some("record") {
        eprintln!("{USAGE}");
        return 64;
    }
    let mut accept = Vec::new();
    while let Some(w) = words.next() {
        match (w.as_str(), words.next()) {
            ("--accept-id", Some(l)) => accept.push(l.clone()),
            _ => {
                eprintln!("{USAGE}");
                return 64;
            }
        }
    }
    record_here(&accept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::home::{Home, TokenDir};

    fn logins(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    fn github(login: &str) -> Asked {
        match login {
            "alice" => Asked::Id(1001),
            "mill[bot]" => Asked::Id(3001),
            "down" => Asked::Failed(": HTTP 502".into()),
            _ => Asked::Missing,
        }
    }

    #[test]
    fn each_login_is_recorded_by_its_whole_login() {
        let (ids, said) = record(
            &logins(&["alice", "mill[bot]"]),
            &BTreeMap::new(),
            &[],
            &mut github,
        )
        .unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host alice 1001\ncode-host mill[bot] 3001\n"
        );
        assert!(said.is_empty());
    }

    fn org_and_bot(login: &str) -> Asked {
        match login {
            "tehas-app" => Asked::Id(344514095),
            "tehas-app[bot]" | "app/tehas-app" => Asked::Id(347290281),
            "jane" => Asked::Id(1001),
            "jane[bot]" => Asked::Id(2002),
            _ => Asked::Missing,
        }
    }

    #[test]
    fn an_organisation_and_the_bot_of_its_name_are_recorded_side_by_side() {
        let both = logins(&["tehas-app", "tehas-app[bot]"]);
        let (ids, _) = record(&both, &BTreeMap::new(), &[], &mut org_and_bot).unwrap();
        let text = "code-host tehas-app 344514095\ncode-host tehas-app[bot] 347290281\n";
        assert_eq!(accounts::text(&ids, &BTreeMap::new()), text);
        // Recorded again, each is its own pair.
        let (again, said) = record(&both, &ids, &[], &mut org_and_bot).unwrap();
        assert_eq!(again, ids);
        assert!(said.is_empty());
        let had = accounts::parse("Jane 1001\n").unwrap();
        let (ids, _) =
            record(&logins(&["jane", "jane[bot]"]), &had, &[], &mut org_and_bot).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host jane 1001\ncode-host jane[bot] 2002\n"
        );
    }

    #[test]
    fn a_bare_pair_with_the_bots_id_is_written_under_the_bots_login() {
        let had = accounts::parse("alice 1001\ntehas-app 347290281\n").unwrap();
        let (ids, _) = record(&logins(&["app/tehas-app"]), &had, &[], &mut org_and_bot).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host alice 1001\ncode-host tehas-app[bot] 347290281\n"
        );
        // A 2.0 file with realms reads the same.
        let realm =
            accounts::parse("code-host alice 1001\ncode-host tehas-app 347290281\n").unwrap();
        let (ids, _) = record(&logins(&["tehas-app[bot]"]), &realm, &[], &mut org_and_bot).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host alice 1001\ncode-host tehas-app[bot] 347290281\n"
        );
        // With the organisation listed too, the bare pair was the bot's, so
        // the organisation is recorded afresh.
        let both = logins(&["tehas-app", "tehas-app[bot]"]);
        let (ids, _) = record(&both, &had, &[], &mut org_and_bot).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host alice 1001\ncode-host tehas-app 344514095\ncode-host tehas-app[bot] 347290281\n"
        );
    }

    #[test]
    fn a_bare_pair_that_may_be_the_bot_with_another_id_stops_until_it_is_accepted() {
        let had = accounts::parse("tehas-app 5\n").unwrap();
        let bot = logins(&["tehas-app[bot]"]);
        let faults = record(&bot, &had, &[], &mut org_and_bot).unwrap_err();
        assert!(faults[0].contains("347290281") && faults[0].contains("keeps 5 under tehas-app"));
        assert!(faults[0].contains("tehas update --accept-id tehas-app[bot]"));
        // Accepted, the bot is recorded and the bare pair, which may be an
        // account of that name, stays.
        let (ids, _) = record(&bot, &had, &bot, &mut org_and_bot).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host tehas-app 5\ncode-host tehas-app[bot] 347290281\n"
        );
        // A bare pair GitHub gives a listed login of that name is that
        // account's, not the bot's.
        let had = accounts::parse("tehas-app 344514095\n").unwrap();
        let both = logins(&["tehas-app", "tehas-app[bot]"]);
        let (ids, _) = record(&both, &had, &[], &mut org_and_bot).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host tehas-app 344514095\ncode-host tehas-app[bot] 347290281\n"
        );
        // The accept of the bare name is not the bot's.
        assert!(record(
            &bot,
            &accounts::parse("tehas-app 5\n").unwrap(),
            &logins(&["tehas-app"]),
            &mut org_and_bot
        )
        .is_err());
    }

    #[test]
    fn a_login_that_does_not_resolve_stops_and_is_named() {
        let faults = record(
            &logins(&["alice", "gone"]),
            &BTreeMap::new(),
            &[],
            &mut github,
        )
        .unwrap_err();
        assert_eq!(faults.len(), 1);
        assert!(faults[0].contains("gone") && faults[0].contains("does not resolve"));
        let faults = record(&logins(&["down"]), &BTreeMap::new(), &[], &mut github).unwrap_err();
        assert!(faults[0].contains("down") && faults[0].contains("HTTP 502"));
    }

    #[test]
    fn an_id_that_changed_stops_until_it_is_accepted() {
        let had = accounts::parse("alice 999\n").unwrap();
        let faults = record(&logins(&["alice"]), &had, &[], &mut github).unwrap_err();
        assert!(faults[0].contains("1001") && faults[0].contains("999"));
        assert!(faults[0].contains("tehas update --accept-id alice"));
        let (ids, said) =
            record(&logins(&["alice"]), &had, &logins(&["alice"]), &mut github).unwrap();
        assert_eq!(ids.get("alice"), Some(&1001));
        assert!(said[0].contains("1001") && said[0].contains("999"));
    }

    #[test]
    fn a_login_no_longer_listed_keeps_its_pair() {
        let had = accounts::parse("alice 1001\nbob 1002\n").unwrap();
        let (ids, _) = record(&logins(&["alice"]), &had, &[], &mut github).unwrap();
        assert_eq!(ids, had);
    }

    fn alice_is(id: u64) -> impl FnMut(&str) -> Asked {
        move |l: &str| {
            if l.eq_ignore_ascii_case("alice") {
                Asked::Id(id)
            } else {
                Asked::Missing
            }
        }
    }

    #[test]
    fn a_pair_of_the_login_in_another_case_is_its_pair() {
        // The list said alice, a person writes Alice, and the login has
        // changed hands meanwhile.
        let had = accounts::parse("alice 5\n").unwrap();
        let faults = record(&logins(&["Alice"]), &had, &[], &mut alice_is(99)).unwrap_err();
        assert!(faults[0].contains("changed hands") && faults[0].contains("5"));
        // A pair in another case of the same id is taken over by the login as
        // written, so the file holds one pair for it.
        let (ids, said) = record(&logins(&["Alice"]), &had, &[], &mut alice_is(5)).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host Alice 5\n"
        );
        assert!(said.is_empty());
    }

    #[test]
    fn an_accepted_id_replaces_the_pairs_of_every_case() {
        // The file reader stops on such a file; record still settles a map
        // that holds both cases.
        let had = BTreeMap::from([
            ("Alice".to_string(), 5),
            ("alice".to_string(), 99),
            ("bob".to_string(), 7),
        ]);
        let faults = record(&logins(&["alice"]), &had, &[], &mut alice_is(99)).unwrap_err();
        assert!(faults[0].contains("99") && faults[0].contains("recorded 5"));
        let (ids, said) = record(
            &logins(&["alice"]),
            &had,
            &logins(&["ALICE"]),
            &mut alice_is(99),
        )
        .unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host alice 99\ncode-host bob 7\n"
        );
        assert!(said[0].contains("99") && said[0].contains("it was 5"));
    }

    #[test]
    fn an_accept_names_a_listed_login_in_any_case() {
        let listed = logins(&["Alice", "mill[bot]"]);
        assert_eq!(
            unlisted(&logins(&["alice", "MILL[bot]", "app/mill"]), &listed),
            None
        );
        // A bot's accept names the bot: its bare name is another account.
        assert_eq!(
            unlisted(&logins(&["mill"]), &listed),
            Some(&"mill".to_string())
        );
        assert_eq!(
            unlisted(&logins(&["bob"]), &listed),
            Some(&"bob".to_string())
        );
    }

    #[test]
    fn a_renamed_bot_is_recorded_with_its_old_id_and_the_old_pair_stays() {
        let home = std::env::temp_dir().join(format!("tehas-ids-carry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(!carry(&home, "acme-old[bot]", "acme-new[bot]").unwrap());
        assert!(!home.join(accounts::FILE).exists());
        let none = BTreeMap::new();
        write(&home, &accounts::parse("acme-old 4242\n").unwrap(), &none).unwrap();
        // A bare key is not known to be the bot's.
        assert!(!carry(&home, "acme-old[bot]", "acme-new[bot]").unwrap());
        write(
            &home,
            &accounts::parse("acme-old[bot] 4242\n").unwrap(),
            &none,
        )
        .unwrap();
        assert!(carry(&home, "acme-old[bot]", "acme-new[bot]").unwrap());
        assert_eq!(
            fs::read_to_string(home.join(accounts::FILE)).unwrap(),
            "code-host acme-new[bot] 4242\ncode-host acme-old[bot] 4242\n"
        );
        assert!(!carry(&home, "acme-old[bot]", "acme-new[bot]").unwrap());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_carry_beside_the_login_is_false_only_when_it_could_not_be_written() {
        let home = std::env::temp_dir().join(format!("tehas-ids-beside-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let dir = Home::new(&home).token_dir(TokenDir::App);
        fs::create_dir_all(&dir).unwrap();
        write(
            &home,
            &accounts::parse("code-host acme-old[bot] 4242\n").unwrap(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert!(carry_beside(&dir, "acme-old[bot]", "acme-new[bot]"));
        assert_eq!(
            fs::read_to_string(home.join(accounts::FILE)).unwrap(),
            "code-host acme-new[bot] 4242\ncode-host acme-old[bot] 4242\n"
        );
        // Nothing to add is no failure.
        assert!(carry_beside(&dir, "acme-old[bot]", "acme-new[bot]"));
        // A file that cannot be written is: here a directory stands in the
        // way of the temporary file's rename.
        let tmp = home
            .join(accounts::FILE)
            .with_extension(format!("tmp{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        assert!(!carry_beside(&dir, "acme-old[bot]", "acme-other[bot]"));
        fs::remove_dir_all(&tmp).unwrap();
        // A login kept outside a home's state records nothing and stops nothing.
        assert!(carry_beside(&home, "acme-old[bot]", "acme-other[bot]"));
        assert!(!fs::read_to_string(home.join(accounts::FILE))
            .unwrap()
            .contains("acme-other"));
        fs::remove_dir_all(&home).unwrap();
    }

    fn home(name: &str) -> std::path::PathBuf {
        let h = std::env::temp_dir().join(format!("tehas-ids-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&h);
        fs::create_dir_all(h.join(accounts::FILE).parent().unwrap()).unwrap();
        h
    }

    /// Records alice into `home` and says whether GitHub was asked.
    fn record_alice(home: &Path) -> (u8, bool) {
        let mut asked = false;
        let code = record_in(home, &logins(&["alice"]), &[], &mut |l| {
            asked = true;
            github(l)
        });
        (code, asked)
    }

    #[test]
    fn an_absent_file_is_recorded() {
        let h = home("absent");
        assert_eq!(record_alice(&h), (0, true));
        assert_eq!(
            fs::read_to_string(h.join(accounts::FILE)).unwrap(),
            "code-host alice 1001\n"
        );
        fs::remove_dir_all(&h).unwrap();
    }

    /// The update's one rewrite (R9): a 1.x file reads as the code host's
    /// pairs, is checked as they say, and is written once with every line's
    /// realm; a tickets realm's pair is kept. The file written then reads
    /// tidy, so the next update leaves it as it is.
    #[test]
    fn a_1x_file_is_checked_then_written_once_with_its_realms() {
        let h = home("realm");
        let file = h.join(accounts::FILE);
        fs::write(&file, "alice 1001\nbob 1002\ntickets alice 77\n").unwrap();
        assert_eq!(record_alice(&h), (0, true));
        let written = "code-host alice 1001\ncode-host bob 1002\ntickets alice 77\n";
        assert_eq!(fs::read_to_string(&file).unwrap(), written);
        assert!(accounts::load(&h).unwrap().tidy);
        let stamp = fs::metadata(&file).unwrap().modified().unwrap();
        assert_eq!(record_alice(&h), (0, true));
        assert_eq!(fs::read_to_string(&file).unwrap(), written);
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), stamp);
        // A 1.x pair whose id changed hands stops as before, and the file is
        // left in its 1.x form.
        fs::write(&file, "alice 999\n").unwrap();
        assert_eq!(record_alice(&h), (78, true));
        assert_eq!(fs::read_to_string(&file).unwrap(), "alice 999\n");
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn trailing_spaces_and_crlf_are_checked_then_written_plain() {
        for text in ["alice 1001\r\nbob 1002\r\n", "alice 1001 \nbob 1002\t\n"] {
            let h = home("tidy");
            fs::write(h.join(accounts::FILE), text).unwrap();
            assert_eq!(record_alice(&h), (0, true));
            assert_eq!(
                fs::read_to_string(h.join(accounts::FILE)).unwrap(),
                "code-host alice 1001\ncode-host bob 1002\n"
            );
            fs::remove_dir_all(&h).unwrap();
        }
    }

    #[test]
    fn a_crlf_file_whose_id_changed_hands_stops_and_is_kept() {
        let h = home("crlf-hands");
        let text = "alice 999\r\n";
        fs::write(h.join(accounts::FILE), text).unwrap();
        assert_eq!(record_alice(&h), (78, true));
        assert_eq!(fs::read_to_string(h.join(accounts::FILE)).unwrap(), text);
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_stops_before_github_and_is_kept() {
        let cases: [&[u8]; 6] = [
            b"alice 999\njira bob 1002\n",
            b"alice 999\nbob\n",
            b"alice 999\nbob  1002\n",
            b"alice 999\nbob x\n",
            b"alice 999\nbob 10\xff\n",
            b"alice 999\nalice 7\n",
        ];
        for text in cases {
            let h = home("unreadable");
            fs::write(h.join(accounts::FILE), text).unwrap();
            assert_eq!(accounts::load(&h).unwrap_err().line, Some(2), "{text:?}");
            assert_eq!(record_alice(&h), (78, false), "{text:?}");
            assert_eq!(fs::read(h.join(accounts::FILE)).unwrap(), text);
            fs::remove_dir_all(&h).unwrap();
        }
    }

    #[test]
    fn a_login_github_would_not_give_stops_and_is_kept() {
        for text in ["\u{feff}alice 999\nbob 1002\n", "al\u{200b}ice 999\n"] {
            let h = home("not-login");
            fs::write(h.join(accounts::FILE), text).unwrap();
            let u = accounts::load(&h).unwrap_err();
            assert_eq!(u.line, Some(1), "{text:?}");
            assert!(u.says(accounts::FILE).contains("line 1"));
            assert_eq!(record_alice(&h), (78, false), "{text:?}");
            assert_eq!(fs::read_to_string(h.join(accounts::FILE)).unwrap(), text);
            fs::remove_dir_all(&h).unwrap();
        }
    }

    #[test]
    fn a_file_that_is_there_with_no_pairs_stops_and_is_kept() {
        for text in ["", "  \n"] {
            let h = home("no-pairs");
            fs::write(h.join(accounts::FILE), text).unwrap();
            assert_eq!(record_alice(&h), (78, false), "{text:?}");
            assert_eq!(fs::read_to_string(h.join(accounts::FILE)).unwrap(), text);
            fs::remove_dir_all(&h).unwrap();
        }
    }

    #[test]
    fn a_link_an_oversized_or_closed_file_stops_and_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let h = home("whole");
        let file = h.join(accounts::FILE);
        fs::write(h.join("other"), "alice 999\n").unwrap();
        std::os::unix::fs::symlink(h.join("other"), &file).unwrap();
        assert_eq!(record_alice(&h), (78, false));
        assert!(fs::symlink_metadata(&file)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(h.join("other")).unwrap(), "alice 999\n");
        fs::remove_file(&file).unwrap();

        let big = vec![b'a'; 64 * 1024 + 1];
        fs::write(&file, &big).unwrap();
        assert_eq!(record_alice(&h), (78, false));
        assert_eq!(fs::read(&file).unwrap(), big);

        fs::write(&file, "alice 999\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        // A process that reads past permissions has nothing to show here.
        if fs::read(&file).is_err() {
            assert_eq!(record_alice(&h), (78, false));
        }
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "alice 999\n");
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_carry_into_a_file_that_cannot_be_read_writes_nothing() {
        let h = home("carry-unreadable");
        let text = "acme-old 4242\nbob  1\n";
        fs::write(h.join(accounts::FILE), text).unwrap();
        assert!(carry(&h, "acme-old[bot]", "acme-new[bot]").is_err());
        assert_eq!(fs::read_to_string(h.join(accounts::FILE)).unwrap(), text);
        fs::remove_dir_all(&h).unwrap();
    }

    /// With an upstream named the record acts with the token minted
    /// through the upstream: the mint is asked once, its token is what
    /// gh is given under both names, and the App is never entered. On
    /// the direct path the App's credential is given and no mint is
    /// asked. A mint that cannot be had stops the record with its own
    /// line and gives gh nothing.
    #[test]
    fn the_upstream_record_asks_the_mint_and_not_the_app() {
        let mut minted = 0;
        let mut app_asks = 0;
        let mut given: Vec<(String, String)> = Vec::new();
        let got = give_gh_the_token(
            true,
            &mut || {
                minted += 1;
                Ok("ghs_up".to_string())
            },
            &mut || {
                app_asks += 1;
                Ok(())
            },
            &mut |k, v| given.push((k.to_string(), v.to_string())),
        );
        assert!(got.is_ok(), "the minted token is had");
        assert_eq!(minted, 1, "the upstream mint was not asked");
        assert_eq!(app_asks, 0, "the App was entered");
        assert_eq!(
            given,
            vec![
                ("GH_TOKEN".to_string(), "ghs_up".to_string()),
                ("TEHAS_GH_TOKEN".to_string(), "ghs_up".to_string()),
            ],
            "gh is given the minted token under both names"
        );
        // The direct path: the App's credential, no mint, no puts.
        let mut minted = 0;
        let mut app_asks = 0;
        let got = give_gh_the_token(
            false,
            &mut || {
                minted += 1;
                Ok("no".to_string())
            },
            &mut || {
                app_asks += 1;
                Ok(())
            },
            &mut |_, _| panic!("the direct path puts nothing of its own"),
        );
        assert!(got.is_ok(), "the App's token is had");
        assert_eq!(
            (app_asks, minted),
            (1, 0),
            "the direct path asks the App, not the mint"
        );
        // A mint that was refused or failed is the record's own line and
        // its own status 75: nothing of the App's reaches gh, the words
        // name the upstream, and the same command may pass once the host
        // answers. A mint that stopped on the settings is no such
        // promise: its 78 comes through unchanged.
        let mut app_asks = 0;
        let Missed {
            code, why: line, ..
        } = give_gh_the_token(
            true,
            &mut || Err(1),
            &mut || {
                app_asks += 1;
                Ok(())
            },
            &mut |_, _| panic!("a refused mint gives gh nothing"),
        )
        .unwrap_err();
        assert_eq!(app_asks, 0, "the App was entered for a mint refused");
        assert_eq!(
            code,
            tehas_core::exit::ids::NO_MINT,
            "a mint that was refused or failed is the record's 75"
        );
        assert!(
            line.contains("minted through the upstream")
                && line.contains("no user id was recorded"),
            "{line}"
        );
        let mut app_asks = 0;
        let Missed {
            code, why: line, ..
        } = give_gh_the_token(
            true,
            &mut || Err(78),
            &mut || {
                app_asks += 1;
                Ok(())
            },
            &mut |_, _| panic!("a settings refusal gives gh nothing"),
        )
        .unwrap_err();
        assert_eq!(app_asks, 0, "the App was entered for a refused setting");
        assert_eq!(
            code,
            tehas_core::exit::SETTINGS,
            "the mint's settings refusal is 78, not a 75 to retry later"
        );
        assert!(line.contains("no user id was recorded"), "{line}");
        // Every other failure keeps 78: an App that gives no token on the
        // direct path is a setting or a key that will not mend by waiting.
        let Missed { code, .. } = give_gh_the_token(
            false,
            &mut || panic!("the direct path mints nothing"),
            &mut || Err(78),
            &mut |_, _| panic!("a refused App gives gh nothing"),
        )
        .unwrap_err();
        assert_eq!(
            code,
            tehas_core::exit::SETTINGS,
            "an App that gives no token stays 78"
        );
    }

    /// The bot's login is listed always, the whole login: with the
    /// millwright's App set the millwright answers as the app's account
    /// and the bot's own line stands beside it, and without it the bot
    /// is listed once. Its id is recorded under the whole login.
    #[test]
    fn the_bot_login_is_listed_also_when_the_millwright_is_an_app() {
        let with_app = |k: &str| match k {
            "TEHAS_ALLOWED_LABELERS" => Some("alice bob".to_string()),
            "TEHAS_BOT_LOGIN" => Some("acme-factory[bot]".to_string()),
            "TEHAS_MILLWRIGHT_LOGIN" => Some("app/acme-factory".to_string()),
            _ => None,
        };
        assert_eq!(
            logins_of(&with_app),
            vec!["alice", "bob", "acme-factory[bot]", "app/acme-factory"],
            "the bot is listed also with the millwright's App"
        );
        // Without the app setting the millwright is the bot: listed once.
        let plain = |k: &str| match k {
            "TEHAS_ALLOWED_LABELERS" => Some("alice".to_string()),
            "TEHAS_BOT_LOGIN" => Some("mill[bot]".to_string()),
            "TEHAS_MILLWRIGHT_LOGIN" => Some("mill[bot]".to_string()),
            _ => None,
        };
        assert_eq!(logins_of(&plain), vec!["alice", "mill[bot]"]);
        // And its id is recorded under its whole login.
        let (ids, _) = record(&logins_of(&plain), &BTreeMap::new(), &[], &mut github).unwrap();
        assert_eq!(
            accounts::text(&ids, &BTreeMap::new()),
            "code-host alice 1001\ncode-host mill[bot] 3001\n"
        );
    }

    #[test]
    fn only_a_login_shaped_name_reaches_the_path() {
        assert!(login_shaped("alice-2"));
        assert!(login_shaped("mill[bot]"));
        assert!(!login_shaped("../x"));
        assert!(!login_shaped("a?b"));
        assert!(!login_shaped("-x"));
        assert!(!login_shaped(""));
    }
}
