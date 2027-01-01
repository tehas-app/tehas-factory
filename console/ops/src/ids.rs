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
//! The ids are asked of the adapter program that stands beside this console
//! with its component, or in the home's libexec (`child_program`): the
//! record starts it as the child host for `TEHAS_REPO` and asks the identity
//! port for the account of each login, lending it the factory's token. A
//! login the port answers without is `Missing`, any other refusal is
//! `Failed`; the child's own words are its reasons. Where no such program
//! stands the record starts no gh: it refuses with 78, names the install of
//! the adapter host as the cure ([`NO_ADAPTER`]), and records nothing.
//!
//! Every line is written `<realm> <login> <id>`, the realm `code-host` for
//! these logins; a pair of the tickets realm is kept as it is. A file of 1.x
//! lines, `<login> <id>`, or whose lines only end in spaces or carriage
//! returns, is read as its pairs say, checked as above, and written back
//! once in that form: the update's one rewrite (R9). A file that cannot be
//! read with certainty stops with 78 before GitHub is asked, names the line,
//! and is left as it is.
//!
//! With an upstream named, the child is lent the token minted through the
//! upstream, asked the way the cycle's calls ask it (console/ops/src/github.rs):
//! neither the App's credential nor the person's is used. On the direct path
//! a GH_TOKEN of the person's environment stands, and with none it is lent
//! the App's token, made from its key as `tehasbot adapter-token` makes it.
//! A GH_TOKEN line of instance.env never reaches it: the load refuses the
//! line. A token that cannot be had stops with
//! 78, except on the upstream path and only there: when no token could be
//! minted through the upstream the record ends with its own status 75, since
//! the same command may pass once the mint host answers.
//!
//! With an upstream named, a record that ends 0 then gives git the bot
//! account's identity, as the direct road's setup does: the login of
//! TEHAS_BOT_LOGIN, the id just recorded for it, and an identity that
//! stands is kept. One with only user.name or only user.email set is
//! named with the half it lacks, nothing is written, and the record ends
//! 78: the cycle needs both. A login or an id that is not there is named,
//! nothing is written, and the record ends 78. `tehas update` gives it
//! the same way after its record. The cycle refuses to start without one.
//!
//! Exit: 0 recorded, 64 bad words or an --accept-id of no listed login, 75
//! when no token could be minted through the upstream, 78 as above or
//! TEHAS_HOME unset or the file cannot be read or written.

use crate::update::findings::{not_ours, Me};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tehas_adapter_api::site::Lender;
use tehas_core::accounts::{self, account, folded, key};
use tehas_core::settings::rules::is_login;
use tehas_ports::{Actor, Caller, Identity, Login, Outcome, RepoName, Scope, Site};

const USAGE: &str = "usage: console ids record [--accept-id <login>]...";

/// Why the record stops where no adapter program stands to ask: it starts
/// no gh, and the cure is the adapter host a release install puts in the
/// home.
pub const NO_ADAPTER: &str = "no adapter program stands beside this console or in the home's libexec, and the record asks no gh: install the adapter host, which a release install puts in libexec/tehas-adapter (tehas update from a release with the adapter on), then run it again; no user id was recorded";

/// What to compare before a bot's id is accepted, and when to accept it. An app
/// made anew under the same name is another account, with another id.
pub(crate) const SAME_BOT: &str = "Compare the new id with the one on an old comment that you know this bot wrote. If it is the same, or you made its app anew yourself,";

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
    for (at, login) in logins.iter().enumerate() {
        // One can stand there that is no login: it is said by its place, unless it is short.
        let place = format!("{} of {LOGINS}", at + 1);
        let shown = tehas_core::settings::failed_word(login, &place);
        let key = key(login);
        if asked.contains(&folded(&key)) {
            continue;
        }
        asked.push(folded(&key));
        match ask(login) {
            Asked::Missing => faults.push(format!(
                "tehas: the login {shown} does not resolve to an account; take it out of the settings or correct it"
            )),
            Asked::Failed(why) => faults.push(format!(
                "tehas: the user id of the login {shown} could not be read{why}"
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
            (Some(was), _) if !accepted => {
                let look = match key.ends_with("[bot]") {
                    true => SAME_BOT,
                    false => "Compare the new id with the one on an old comment that you know is theirs. If it is the same person,",
                };
                faults.push(format!(
                    "tehas: the login {login} now has the user id {id}, not the recorded {was}: the login may have changed hands. {look} run tehas update --accept-id {login}"
                ));
            }
            (None, Some(was)) if !accepted => faults.push(format!(
                "tehas: the bot {login} has the user id {id}; {} keeps {was} under {}, which may be this bot or another account of that name. {SAME_BOT} run tehas update --accept-id {login}",
                accounts::FILE,
                account(key)
            )),
            _ => {
                // A first record is said too, so that a person can look whose
                // account the login is now.
                let was = other.map(|w| format!(" (it was {w})"));
                if was.is_some() || cases.is_empty() {
                    let was = was.unwrap_or_default();
                    said.push(format!(
                        "accounts: {login} is recorded with the user id {id}{was}"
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

/// Where [`logins`] come from, in their order.
const LOGINS: &str = "TEHAS_ALLOWED_LABELERS, TEHAS_BOT_LOGIN and TEHAS_MILLWRIGHT_LOGIN";

/// The settings' logins as written, the allowed ones first.
fn logins() -> Vec<String> {
    logins_of(&|k| env::var(k).ok().filter(|v| !v.is_empty()))
}

/// A token the record could not give its child.
#[derive(Debug, PartialEq)]
pub(crate) struct Missed {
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

/// The adapter program this record starts as its child, None where none
/// stands and the record refuses: the one answer the look and the start
/// both take. It is the program of
/// the running console's own tree while the component, the table and the
/// operations stand there with it, since that program knows the words this
/// console starts it with: on the first update from 2.1 the home still holds
/// the program of 2.1, which knows no `--child`. For the home's own console
/// it is the tree current names, under the same terms: a first update that
/// was cut between its copies leaves the console of this release beside the
/// program of 2.1, and the next update starts here. Else it is the home's, as for
/// a console built from a checkout, whose folder has no component. The
/// suites' gh stub changes nothing here: the record asks no gh on any road.
fn child_program(home: &Path) -> Option<PathBuf> {
    let console = env::current_exe().ok();
    child_program_of(
        &tehas_core::features::env_lookup,
        console.as_deref(),
        home,
        &Me::this_account(),
    )
}

/// `child_program` for the console at `console`, run by `me`. A folder of the
/// console that another account may write is said and passed over: the console
/// in it can be safe from that account where a new name beside it is not, as
/// in a folder with the sticky bit. The home's program is judged as it always
/// was.
fn child_program_of(
    look: &dyn Fn(&str) -> Option<String>,
    console: Option<&Path>,
    home: &Path,
    me: &Me,
) -> Option<PathBuf> {
    use tehas_core::features;
    program_of_the_release(look, console, home, me).or_else(|| {
        features::adapter_installed_in(look, Some(home))
            .then(|| home.join("libexec").join("tehas-adapter"))
    })
}

/// The adapter program of the running console's own tree, or of the tree
/// current names for the home's own console, None where that tree does not
/// carry all of it. The release reads of `tehas update` take it before the
/// home's as well: a home that was cut between its copies still holds the
/// program of the version before.
pub fn release_program(home: &Path) -> Option<PathBuf> {
    let console = env::current_exe().ok();
    program_of_the_release(
        &tehas_core::features::env_lookup,
        console.as_deref(),
        home,
        &Me::this_account(),
    )
}

fn program_of_the_release(
    look: &dyn Fn(&str) -> Option<String>,
    console: Option<&Path>,
    home: &Path,
    me: &Me,
) -> Option<PathBuf> {
    use tehas_core::features;
    console
        .and_then(Path::parent)
        .filter(|dir| dir.ends_with("libexec"))
        .and_then(Path::parent)
        .and_then(|tree| match home.canonicalize() {
            Ok(home) if home == tree => home.join("current").canonicalize().ok(),
            _ => Some(tree.to_path_buf()),
        })
        .filter(|tree| {
            features::adapter_installed_in(look, Some(tree))
                && features::adapter_left_out(tree).is_none()
        })
        .filter(
            |tree| match not_ours(&tree.join("libexec").to_string_lossy(), me) {
                None => true,
                Some(line) => {
                    eprintln!("{line}, so the adapter program in it is not started");
                    false
                }
            },
        )
        .map(|tree| tree.join("libexec").join("tehas-adapter"))
}

/// The token the child host lends its calls with, held for the length of
/// the record: the factory's own word. `pub(crate)` because setup's label make lends the same word.
pub(crate) struct ChildToken {
    token: String,
    until: i64,
}

impl ChildToken {
    pub(crate) fn new(token: &str) -> ChildToken {
        ChildToken {
            token: token.to_string(),
            // An hour, as the mint's own answer is: a record asks for a
            // few logins, every one of them inside its bound.
            until: tehas_core::time::now() + 3600,
        }
    }
}

impl Lender for ChildToken {
    fn lend(&self) -> Option<tehas_ports::Token> {
        Some(tehas_ports::Token::new(
            tehas_ports::Secret::new(&self.token),
            tehas_ports::At::new(self.until),
        ))
    }
}

/// The token the child host acts with: with an upstream named the mint
/// port of the host's service answers through `token_env`, in this
/// process, and the App is never entered; on the direct path a token the
/// person left stands and the App's is made when they left none. The
/// token goes to the child alone: no name of this process's environment
/// is set, so no later child of the update inherits it
/// (tehas-app/tehas-factory#5700). A GH_TOKEN line of instance.env never
/// gets this far: the load refuses it (tehas-app/tehas-factory#5568). The
/// error is the ending the refusal deserves.
fn give_the_child_the_token(
    upstream: bool,
    mint: &mut dyn FnMut() -> Result<String, u8>,
    app: &mut dyn FnMut() -> Result<String, u8>,
    look: &dyn Fn(&str) -> Option<String>,
) -> Result<String, Missed> {
    let missed = |code, reached, why: &str| Missed {
        code,
        reached,
        why: why.to_string(),
    };
    if upstream {
        return match mint() {
            Ok(token) => Ok(token),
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
    if let Some(token) = look("GH_TOKEN").filter(|t| !t.is_empty()) {
        return Ok(token);
    }
    app().ok().filter(|t| !t.is_empty()).ok_or_else(|| {
        missed(
            tehas_core::exit::SETTINGS,
            true,
            "no adapter token for the app, so no user id was recorded",
        )
    })
}

/// The token of the record on the host's road: [`give_the_child_the_token`]
/// over the real mint, the App's token and the process's environment.
pub(crate) fn the_records_token(upstream: bool) -> Result<String, Missed> {
    give_the_child_the_token(
        upstream,
        &mut crate::github::token_of_the_record,
        &mut crate::github::token_env,
        &tehas_core::features::env_lookup,
    )
}

/// What the child host's identity port said of a login, shaped as the
/// record's asks: the id it carries, the absence of the answer of
/// `not-found`, and every other refusal in the answer's own line. A name
/// GitHub would not give is the absence of an account, and reaches no
/// call.
fn ask_the_child(who: &mut dyn Identity, login: &str) -> Asked {
    if !login_shaped(login) {
        return Asked::Missing;
    }
    let login = Login::new(login);
    match who.account_by_login(&login) {
        Ok(account) => match account
            .id
            .as_ref()
            .and_then(|id| id.as_str().parse::<u64>().ok())
        {
            Some(id) => Asked::Id(id),
            None => Asked::Failed(": its answer held no id".into()),
        },
        Err(Outcome::NotFound) => Asked::Missing,
        Err(why) => Asked::Failed(format!(": {}", tehas_adapter_api::caller::said(&why))),
    }
}

/// The opener of the record's child host: the shape a law hands its own
/// site over the ports' fake while the real one execs the program, as the
/// release reads' maker of handles is handed over.
type ChildOpener<'a> = dyn Fn(
        &Path,
        &RepoName,
        std::sync::Arc<dyn Lender>,
    ) -> Result<std::sync::Arc<dyn Site + Send + Sync>, String>
    + 'a;

/// The children this run has started. A child ends when it is dropped,
/// which would take the socket away beneath a call still open, so the run
/// holds each until it ends; a command records once.
static HELD: std::sync::OnceLock<std::sync::Mutex<Vec<tehas_adapter_api::child::Child>>> =
    std::sync::OnceLock::new();

/// The record's real opener: start the adapter's program as the child of
/// one repository, bound on the console socket, and hand the site over its
/// socket with the factory's token to lend, wrapped to name the entry's
/// hosts (10.3): an entry that carries none is said and hands no lender.
fn open_child(
    program: &Path,
    repo: &RepoName,
    keys: std::sync::Arc<dyn Lender>,
) -> Result<std::sync::Arc<dyn Site + Send + Sync>, String> {
    let child = tehas_adapter_api::child::Child::start(
        program,
        tehas_adapter_api::sockets::Socket::Console,
        repo,
        None,
        tehas_core::read_folder::sum_of,
    )
    .map_err(|down| down.why)?;
    let keys = tehas_adapter_api::direct::lender(
        tehas_core::features::release_entry_hosts(),
        Some(keys),
        &|why| eprintln!("tehas: ids record: {why}, so the child dials no host"),
    );
    let site = child.site(Ok(None), keys, None).map_err(|down| down.why)?;
    HELD.get_or_init(Default::default)
        .lock()
        .map_err(|_| "the child holds of the run are closed".to_string())?
        .push(child);
    Ok(std::sync::Arc::new(site))
}

/// What a child record carries along: the home the pairs are recorded in,
/// the adapter's program `child_program` named, the logins to record and the
/// accepts they stand under, whether the road runs upstream, the environment
/// words read, and the opener the law hands its own site with.
struct Carried<'a> {
    home: &'a Path,
    program: &'a Path,
    logins: &'a [String],
    accept: &'a [String],
    upstream: bool,
    look: &'a dyn Fn(&str) -> Option<String>,
    open: &'a ChildOpener<'a>,
}

/// `record` asked of the adapter's child host: the program bound for the
/// instance's repository, the factory's token lent with each call, and the
/// identity port asked for every login. The token is had first; then
/// `first` runs once, and the child stands only after both. A child that
/// cannot be started, a name that is no repository, and an answer that
/// carries no id each stop the record with its own line and nothing
/// written; a mint that cannot be had ends it with 75, and a token the
/// settings refuse with 78.
fn record_over_child(
    carried: &Carried<'_>,
    first: &mut dyn FnMut() -> u8,
    give: &mut dyn FnMut(bool) -> Result<String, Missed>,
) -> Ended {
    if carried.upstream {
        crate::github::give_the_process_the_adapter_socket();
    }
    let token = match give(carried.upstream) {
        Ok(token) => token,
        Err(missed) => {
            eprintln!("tehas: ids record: {}", missed.why);
            return if missed.code == tehas_core::exit::ids::NO_MINT {
                Ended::NoMint {
                    reached: missed.reached,
                }
            } else {
                Ended::Status(missed.code)
            };
        }
    };
    let repo = match (carried.look)("TEHAS_REPO")
        .filter(|r| !r.is_empty())
        .and_then(|r| RepoName::new(r).ok())
    {
        Some(repo) => repo,
        None => {
            eprintln!(
                "tehas: ids record: the child host asks for one repository; TEHAS_REPO does not name owner/name: no user id was recorded"
            );
            return Ended::Status(78);
        }
    };
    let rc = first();
    if rc != 0 {
        return Ended::Status(rc);
    }
    let keys = std::sync::Arc::new(ChildToken::new(&token));
    let site = match (carried.open)(carried.program, &repo, keys) {
        Ok(site) => site,
        Err(why) => {
            eprintln!(
                "tehas: ids record: no child host answers for {}: {why}: no user id was recorded",
                repo.as_str()
            );
            return Ended::Status(78);
        }
    };
    let mut who = match site.identity(&Actor::Ours(Scope::Read), Caller::new("ids")) {
        Ok(who) => who,
        Err(why) => {
            eprintln!(
                "tehas: ids record: the child host for {} serves no identity port ({}): no user id was recorded",
                repo.as_str(),
                why.line()
            );
            return Ended::Status(78);
        }
    };
    Ended::Status(record_in(
        carried.home,
        carried.logins,
        carried.accept,
        &mut |l| ask_the_child(&mut *who, l),
    ))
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

/// The home whose state/github `dir` is.
fn home_of(dir: &Path) -> Option<&Path> {
    dir.parent()
        .filter(|s| s.ends_with("state"))
        .and_then(Path::parent)
}

/// How the pair of a bot stands beside the id the code host gives it.
pub enum Beside {
    /// The id is on record.
    Stands,
    /// The bot is recorded with this other id.
    Differs(u64),
    /// The bot has no pair, and its bare name, which may be the bot's of
    /// before, holds this other id.
    Bare(u64),
}

/// Records `id`, as the code host gives it, for the bot `login` in the home of
/// `dir`, the state/github that keeps the app's login, and says so on standard
/// error. Another id on record stays, under the bot's login or, as [`record`]
/// has it, under its bare name: that one is another account's only where the
/// settings list the name and `ask` gives that id for it. A file that cannot
/// be read, or a write that failed, is said and is the error. A `dir` outside
/// a home's state is said and records nothing.
pub fn record_beside(
    dir: &Path,
    login: &str,
    id: u64,
    ask: &dyn Fn(&str) -> Option<u64>,
) -> std::io::Result<Beside> {
    let Some(home) = home_of(dir) else {
        eprintln!(
            "tehas: {} is not in a home's state; the user id of {login} is not recorded",
            dir.display()
        );
        return Ok(Beside::Stands);
    };
    let file = home.join(accounts::FILE);
    let had = accounts::load(home).map_err(|u| {
        let line = u.says(&file.display().to_string());
        eprintln!("{line}");
        std::io::Error::other(line)
    })?;
    let whole = accounts::bot_key(login);
    match accounts::id_of(&had.ids, &whole) {
        Some(was) if was != id => return Ok(Beside::Differs(was)),
        Some(_) => return Ok(Beside::Stands),
        None => {}
    }
    let bare = account(&whole);
    if let Some(was) = accounts::id_of(&had.ids, bare).filter(|was| *was != id) {
        let listed = logins().iter().any(|l| folded(&key(l)) == folded(bare));
        if !listed || ask(bare) != Some(was) {
            return Ok(Beside::Bare(was));
        }
    }
    let mut ids = had.ids;
    ids.insert(whole, id);
    if let Err(e) = write(home, &ids, &had.tickets) {
        eprintln!("tehas: could not write {}: {e}", file.display());
        return Err(e);
    }
    eprintln!("tehas: {login} is recorded with the user id {id}, as the code host gives it");
    Ok(Beside::Stands)
}

/// `console ids record`, for `tehas update`'s gate.
pub fn record_here(accept: &[String]) -> u8 {
    record_then(accept, &mut || 0).code()
}

/// `record_here`, with `first` run once the token is had and before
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
    // The ids ride the child host the adapter program gives; where none
    // stands the record refuses and starts no gh.
    let Some(program) = child_program(Path::new(&home)) else {
        eprintln!("tehas: ids record: {NO_ADAPTER}");
        return Ended::Status(78);
    };
    record_over_child(
        &Carried {
            home: Path::new(&home),
            program: &program,
            logins: &logins,
            accept,
            upstream,
            look: &tehas_core::features::env_lookup,
            open: &open_child,
        },
        first,
        &mut the_records_token,
    )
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

/// On the upstream road, git's identity of the bot account, once the
/// record has put its id in `home`'s file: the login the load gives
/// TEHAS_BOT_LOGIN and its recorded id, read by `accounts::bot_with`
/// over `var`, written through the git `git` makes. 0 on the direct road,
/// where setup gives it. An identity git already has is kept, and the
/// status is 0, before the login and id are looked at: a factory whose
/// person set it by hand needs neither. A half-set one is named with the
/// half it lacks, since a cycle needs both, and the status is 78.
/// Otherwise a missing login or id is named, nothing is written, and the
/// status is 78.
pub(crate) fn give_the_bot_its_identity(
    home: &Path,
    var: &dyn Fn(&str) -> String,
    git: &dyn Fn() -> std::process::Command,
) -> u8 {
    if !tehas_core::settings::load::names_upstream(&var("TEHAS_ADAPTER_UPSTREAM")) {
        return 0;
    }
    let refused = |why: String| {
        eprintln!("tehas: git's identity: {why}, so no identity was written");
        tehas_core::exit::SETTINGS
    };
    let held = crate::setup::GitIdentity::read(git);
    if let Some(missing) = held.missing_half() {
        let set = if missing == "user.name" {
            "user.email"
        } else {
            "user.name"
        };
        return refused(format!(
            "{set} is set and {missing} is not, and a cycle needs both: set {missing} in git's global settings, or unset {set} to have the bot's identity written"
        ));
    }
    if held.kept() {
        return 0;
    }
    let (login, id) = accounts::bot_with(home, var);
    if account(&login).is_empty() {
        return refused("TEHAS_BOT_LOGIN names no bot login".into());
    }
    let Some(id) = id else {
        return refused(format!(
            "no user id is recorded for {login} in {}",
            accounts::FILE
        ));
    };
    match crate::setup::give_git_an_identity(git, &login, &id.to_string()) {
        Ok(()) => 0,
        Err(why) => refused(why),
    }
}

/// Whether the upstream road still owes `home` its ids, over the
/// settings `var` reads: an upstream is named, and a bot login is set
/// whose id is not on record, or a login the record lists has no pair (an
/// absent file has none). With no bot login set the bot owes no id, and
/// only the logins that are set are asked about. A file that cannot be
/// read owes them too, and the record names its fault. False on the
/// direct road, where the update records the ids in its own run.
pub(crate) fn owed(home: &Path, var: &dyn Fn(&str) -> String) -> bool {
    if !tehas_core::settings::load::names_upstream(&var("TEHAS_ADAPTER_UPSTREAM")) {
        return false;
    }
    let (bot, id) = accounts::bot_with(home, var);
    if !account(&bot).is_empty() && id.is_none() {
        return true;
    }
    let Ok(had) = accounts::load(home) else {
        return true;
    };
    logins_of(&|name| Some(var(name)).filter(|v| !v.is_empty()))
        .iter()
        .any(|login| accounts::id_of(&had.ids, &key(login)).is_none())
}

/// [`owed`] for this process: its home and its settings.
pub(crate) fn owed_here() -> bool {
    let home = env::var("TEHAS_HOME").unwrap_or_default();
    owed(Path::new(&home), &|name| env::var(name).unwrap_or_default())
}

/// Whether this process's settings set the bot's login, as
/// [`give_the_bot_its_identity`] reads it: with none set the bot owes
/// git no identity either.
pub(crate) fn names_a_bot_here() -> bool {
    let home = env::var("TEHAS_HOME").unwrap_or_default();
    let (bot, _) = accounts::bot_with(Path::new(&home), &|name| env::var(name).unwrap_or_default());
    !account(&bot).is_empty()
}

/// [`give_the_bot_its_identity`] for this process: its home, its
/// settings and the person's git.
pub(crate) fn give_the_bot_its_identity_here() -> u8 {
    let home = env::var("TEHAS_HOME").unwrap_or_default();
    give_the_bot_its_identity(
        Path::new(&home),
        &|name| env::var(name).unwrap_or_default(),
        &crate::setup::git_here,
    )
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
    match record_here(&accept) {
        0 => give_the_bot_its_identity_here(),
        rc => rc,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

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

    /// What stands there can be no login but a secret: a long one is said by its place.
    #[test]
    fn a_long_login_that_is_nobodys_is_named_by_its_place() {
        let of = |login: &str| {
            let all = logins(&["alice", login]);
            record(&all, &BTreeMap::new(), &[], &mut |l| match l {
                "alice" => Asked::Id(1001),
                "hunter2hunter-down" => Asked::Failed(": no answer".into()),
                _ => Asked::Missing,
            })
            .unwrap_err()
            .join(" ")
        };
        assert!(of("bob").starts_with("tehas: the login bob does not resolve"));
        for login in ["hunter2hunter", "hunter2hunter-down"] {
            let why = of(login);
            assert!(!why.contains("hunter2"), "{why}");
            assert!(why.contains("login 2 of TEHAS_ALLOWED_LABELERS"), "{why}");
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
        // Each first record names its number, and a second one says nothing.
        assert_eq!(
            said,
            [
                "accounts: alice is recorded with the user id 1001",
                "accounts: mill[bot] is recorded with the user id 3001"
            ]
        );
        let both = logins(&["alice", "mill[bot]"]);
        assert!(record(&both, &ids, &[], &mut github).unwrap().1.is_empty());
    }

    /// After an update the change of nobody listed is in doubt: the record of a
    /// home that knew one of them alone holds the bot, the millwright and every
    /// allowed login, or it stops and names the one it lacks, and then nothing
    /// is installed.
    #[test]
    fn after_a_record_everybody_listed_counts_by_the_id_on_record() {
        use tehas_ports::{Account, AccountId, AccountKind, Realm};
        let ids_of = |login: &str| match login {
            "alice" => Asked::Id(1001),
            "Bob" => Asked::Id(1002),
            "carol" => Asked::Id(1003),
            "fac[bot]" => Asked::Id(2001),
            "mill[bot]" => Asked::Id(3001),
            _ => Asked::Missing,
        };
        let settings = |allowed: &'static str| {
            move |k: &str| match k {
                "TEHAS_ALLOWED_LABELERS" => Some(allowed.to_string()),
                "TEHAS_BOT_LOGIN" => Some("fac[bot]".to_string()),
                "TEHAS_MILLWRIGHT_LOGIN" => Some("mill[bot]".to_string()),
                _ => None,
            }
        };
        let had: BTreeMap<String, u64> = [("alice".to_string(), 1001)].into();
        let all = logins_of(&settings("alice Bob carol"));
        let (ids, _) = record(&all, &had, &[], &mut |l| ids_of(l)).unwrap();
        let known = accounts::Accounts::new(accounts::listed("alice Bob carol", "mill[bot]"), ids);
        for (login, id, kind) in [
            ("alice", 1001, AccountKind::Person),
            ("bob", 1002, AccountKind::Person),
            ("carol", 1003, AccountKind::Person),
            ("mill", 3001, AccountKind::Bot),
        ] {
            let by = |id: u64| {
                let mut a = Account::new(Realm::CodeHost, Login::new(login), kind);
                a.id = Some(AccountId::new(id.to_string()));
                a
            };
            assert!(known.counts(&by(id)), "{login}");
            assert!(!known.counts(&by(9)), "{login}");
        }
        let lacks = logins_of(&settings("alice dave"));
        let faults = record(&lacks, &had, &[], &mut |l| ids_of(l)).unwrap_err();
        assert!(faults[0].contains("dave"), "{faults:?}");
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
        assert!(faults[0].contains(SAME_BOT), "{faults:?}");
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
        let look = "with the one on an old comment that you know is theirs";
        assert!(faults[0].contains(look), "{faults:?}");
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

    /// After a rename the new name on the list is recorded by a plain update, as
    /// the manual says; the old name's pair stays.
    #[test]
    fn a_renamed_account_listed_by_its_new_name_is_recorded_with_nothing_to_accept() {
        let had = accounts::parse("alice 1001\nbob 1002\n").unwrap();
        let mut now = |l: &str| match l {
            "alice" => Asked::Id(1001),
            "bobby" => Asked::Id(1002),
            _ => Asked::Missing,
        };
        let (ids, _) = record(&logins(&["alice", "bobby"]), &had, &[], &mut now).unwrap();
        let want = accounts::parse("alice 1001\nbob 1002\nbobby 1002\n").unwrap();
        assert_eq!(ids, want);
    }

    /// The command a doubted account is told of heals that account and no other,
    /// where the app and a person of its bare name are both listed.
    #[test]
    fn the_command_that_heals_an_account_takes_its_new_id_and_no_other_s() {
        use tehas_dispatch::snapshot::Doubt;
        let both = logins(&["mill", "mill[bot]"]);
        let had = accounts::parse("mill 1\nmill[bot] 2\n").unwrap();
        for (app, person_now, app_now) in [(false, 11, 2), (true, 1, 22)] {
            let (_, clear) = Doubt::Other.says("mill", app);
            let named = clear.split("--accept-id ").nth(1).unwrap();
            let accept = logins(&[named.trim_end_matches('`')]);
            assert_eq!(unlisted(&accept, &both), None, "{clear}");
            let now = |person: u64, app: u64| {
                move |l: &str| Asked::Id(if l == "mill" { person } else { app })
            };
            let got = record(&both, &had, &accept, &mut now(person_now, app_now));
            let want = accounts::parse(&format!("mill {person_now}\nmill[bot] {app_now}\n"));
            assert_eq!(got.unwrap().0, want.unwrap(), "{clear}");
            // The other one's new id is not taken with it.
            assert!(record(&both, &had, &accept, &mut now(11, 22)).is_err());
        }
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
    fn a_token_records_nothing_into_a_file_that_cannot_be_read() {
        let h = home("beside-unreadable");
        let text = "acme-old 4242\nbob  1\n";
        fs::write(h.join(accounts::FILE), text).unwrap();
        let dir = tehas_core::home::Home::new(&h).token_dir(tehas_core::home::TokenDir::App);
        assert!(record_beside(&dir, "acme-new[bot]", 4242, &|_| None).is_err());
        assert_eq!(fs::read_to_string(h.join(accounts::FILE)).unwrap(), text);
        fs::remove_dir_all(&h).unwrap();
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

    // ---- The child host's road ------------------------------------------

    use std::sync::{Arc, Mutex};
    use tehas_ports::{Account, AccountId, AccountKind, Login, Refusal};

    /// What the law's identity answers of one login.
    #[derive(Clone)]
    pub(crate) enum Says {
        Has(u64),
        Absent,
        WithoutId,
        Refused,
    }

    /// The law's child identity: answers logins from its table, counts
    /// every login it was asked for, and refuses every other ask. The
    /// count is shared with every handle the site hands out.
    pub(crate) struct Answered {
        table: BTreeMap<String, Says>,
        asked: Arc<Mutex<Vec<String>>>,
    }

    impl Answered {
        pub(crate) fn of(table: &[(&str, Says)]) -> Arc<Answered> {
            Arc::new(Answered {
                table: table
                    .iter()
                    .map(|(l, s)| (l.to_string(), s.clone()))
                    .collect(),
                asked: Arc::new(Mutex::new(Vec::new())),
            })
        }
        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Identity for Answered {
        fn me(&mut self) -> tehas_ports::Got<Account> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn standing(&mut self, _: &AccountId) -> tehas_ports::Got<tehas_ports::Standing> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn account_by_login(&mut self, login: &Login) -> tehas_ports::Got<Account> {
            self.asked.lock().unwrap().push(login.as_str().to_string());
            match self.table.get(login.as_str()) {
                Some(Says::Has(id)) => Ok(account_of(login.as_str(), Some(*id))),
                Some(Says::WithoutId) => Ok(account_of(login.as_str(), None)),
                Some(Says::Absent) | None => Err(Outcome::NotFound),
                Some(Says::Refused) => Err(Outcome::Unavailable {
                    why: tehas_ports::Passing::Server,
                    sent: tehas_ports::Sent::Maybe,
                }),
            }
        }
        fn assignable(&mut self, _: &AccountId) -> tehas_ports::Got<bool> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
    }

    impl tehas_ports::Reports for Answered {
        fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
            Ok(Vec::new())
        }
    }

    fn account_of(login: &str, id: Option<u64>) -> Account {
        let mut account = Account::new(
            tehas_ports::Realm::CodeHost,
            Login::new(login),
            AccountKind::Person,
        );
        account.id = id.map(|id| AccountId::new(id.to_string()));
        account
    }

    /// The law's child site: the identity of `who`, and no other port.
    pub(crate) struct ChildOf {
        who: Arc<Answered>,
        no_identity: bool,
    }

    impl ChildOf {
        pub(crate) fn of(who: &Arc<Answered>) -> Arc<dyn Site + Send + Sync> {
            Arc::new(ChildOf {
                who: who.clone(),
                no_identity: false,
            })
        }
        fn without_identity(who: &Arc<Answered>) -> Arc<dyn Site + Send + Sync> {
            Arc::new(ChildOf {
                who: who.clone(),
                no_identity: true,
            })
        }
    }

    impl Site for ChildOf {
        fn realms(&self) -> &[tehas_ports::Realm] {
            &[tehas_ports::Realm::CodeHost]
        }
        fn tickets(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Tickets + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn ticket_writes(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::TicketWrites + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn blueprints(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Blueprints + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn blueprint_writes(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::BlueprintWrites + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn code_host(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn code_host_writes(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHostWrites + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn identity(&self, _: &Actor, _: Caller) -> tehas_ports::Got<Box<dyn Identity + Send>> {
            if self.no_identity {
                return Err(Outcome::Refused(Refusal::Unsupported));
            }
            Ok(Box::new(Answered {
                table: self.who.table.clone(),
                asked: self.who.asked.clone(),
            }))
        }
        fn board(
            &self,
            _: &Actor,
            _: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
            Err(Outcome::Refused(Refusal::Unsupported))
        }
        fn meter(&self) -> Vec<tehas_ports::MeterRow> {
            Vec::new()
        }
        fn mark_name(&self, mark: &tehas_ports::Mark) -> String {
            match mark {
                tehas_ports::Mark::Project(name) => name.as_str().to_string(),
                _ => String::new(),
            }
        }
        /// It holds no names and no pages: the readings answer `Ok`.
        fn read_names(&self, _: &str) -> tehas_ports::Got<Vec<tehas_ports::Named>> {
            Ok(Vec::new())
        }
        fn read_page(
            &self,
            _: &tehas_ports::SitePage,
        ) -> tehas_ports::Got<Option<tehas_ports::WebLink>> {
            Ok(None)
        }
        fn until(&self, _: tehas_ports::At) -> Arc<dyn Site> {
            Arc::new(ChildOf {
                who: self.who.clone(),
                no_identity: self.no_identity,
            })
        }
    }

    /// The record of a law's opener: the order of the road's parts and
    /// the repository the child was opened for.
    struct Road {
        events: Mutex<Vec<String>>,
        opens: Mutex<Vec<String>>,
    }

    fn road() -> Arc<Road> {
        Arc::new(Road {
            events: Mutex::new(Vec::new()),
            opens: Mutex::new(Vec::new()),
        })
    }

    /// `record_over_child` with the law's site: the program it is handed,
    /// the repository `acme/widget`, and a child that hands
    /// over the law's site.
    fn over_child(
        h: &Path,
        logins: &[&str],
        site: Arc<dyn Site + Send + Sync>,
        _who: &Arc<Answered>,
        r: &Arc<Road>,
    ) -> Ended {
        let site_held = site;
        record_over_child(
            &Carried {
                home: h,
                program: Path::new("/new/libexec/tehas-adapter"),
                logins: &logins
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<String>>(),
                accept: &[],
                upstream: false,
                look: &|n| {
                    if n == "TEHAS_REPO" {
                        Some("acme/widget".to_string())
                    } else {
                        None
                    }
                },
                open: &|program, repo, keys| {
                    r.events.lock().unwrap().push("child".to_string());
                    assert_eq!(
                        program,
                        Path::new("/new/libexec/tehas-adapter"),
                        "the child is the program the look named"
                    );
                    assert!(
                        keys.lend().is_some(),
                        "the child is lent the factory's token"
                    );
                    r.opens.lock().unwrap().push(repo.as_str().to_string());
                    Ok(site_held.clone())
                },
            },
            &mut || {
                r.events.lock().unwrap().push("first".to_string());
                0
            },
            &mut |_| {
                r.events.lock().unwrap().push("token".to_string());
                Ok("tok".to_string())
            },
        )
    }

    /// A tree or a home at `root` with an adapter program and, when
    /// `whole`, what the program reads beside it.
    fn adapter_at(root: &Path, whole: bool) -> std::path::PathBuf {
        use tehas_core::features;
        let libexec = root.join("libexec");
        for file in [
            "tehas-adapter",
            features::ADAPTER_COMPONENT,
            features::ADAPTER_ROUTES,
            features::ADAPTER_OPERATIONS,
        ]
        .iter()
        .take(if whole { 4 } else { 1 })
        {
            let file = libexec.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        libexec.join("tehas-adapter")
    }

    /// The one answer the look and the start take: the program beside the
    /// running console while all it reads stands with it, else the home's,
    /// else none.
    #[test]
    fn the_child_is_the_whole_adapter_beside_the_console_then_the_homes_then_none() {
        use tehas_core::features;
        let me = Me::this_account();
        let d = tehas_core::testdir::TestDir::new("child-program");
        let (release, old, bare) = (d.join("release"), d.join("old"), d.join("bare"));
        let new = adapter_at(&release, true);
        let homes = adapter_at(&old, false);
        std::fs::create_dir_all(&bare).unwrap();
        let console = release.join("libexec/console");
        let ask =
            |console: &Path, home: &Path| child_program_of(&|_| None, Some(console), home, &me);
        assert_eq!(ask(&console, &old), Some(new.clone()));
        assert_eq!(ask(&console, &bare), Some(new.clone()));
        assert_eq!(
            child_program_of(&|_| None, None, &old, &me),
            Some(homes.clone())
        );

        // A selector that turns the adapter off leaves none; the suites'
        // gh stub changes nothing, as the record asks no gh on any road.
        let off = |n: &str| (n == "TEHAS_ADAPTER").then(|| "on".to_string());
        assert_eq!(child_program_of(&off, Some(&console), &old, &me), None);
        let stub = |n: &str| (n == features::GH_STUB_VAR).then(|| "1".to_string());
        assert_eq!(
            child_program_of(&stub, Some(&console), &old, &me),
            Some(new.clone())
        );

        // A build in a checkout has the program beside it and no component,
        // and so has a package that lacks any of the three.
        let build = d.join("target/release");
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(build.join("tehas-adapter"), "").unwrap();
        assert_eq!(ask(&build.join("console"), &old), Some(homes.clone()));
        assert_eq!(ask(&build.join("console"), &bare), None);
        for lost in [
            features::ADAPTER_COMPONENT,
            features::ADAPTER_ROUTES,
            features::ADAPTER_OPERATIONS,
        ] {
            let tree = d.join(lost.replace('/', "-"));
            adapter_at(&tree, true);
            std::fs::remove_file(tree.join("libexec").join(lost)).unwrap();
            let console = tree.join("libexec/console");
            assert_eq!(ask(&console, &old), Some(homes.clone()), "{lost}");
            assert_eq!(ask(&console, &bare), None, "{lost}");
        }
    }

    /// A folder of the console that another account may write to lends no
    /// program: not a name anyone put there, and not one of another owner's
    /// folder. The home's own console asks for the program of the tree current
    /// names, on the same terms, and else for the home's.
    #[test]
    fn a_program_beside_the_console_counts_only_in_a_folder_of_our_own() {
        use std::os::unix::fs::PermissionsExt;
        let mut me = Me::this_account();
        let d = tehas_core::testdir::TestDir::new("child-folder");
        let (release, old) = (d.join("release"), d.join("old"));
        let new = adapter_at(&release, true);
        let homes = adapter_at(&old, true);
        let libexec = release.join("libexec");
        let console = libexec.join("console");
        let mode = |m| {
            std::fs::set_permissions(&libexec, std::fs::Permissions::from_mode(m)).unwrap();
        };
        mode(0o1777);
        assert_eq!(
            child_program_of(&|_| None, Some(&console), &old, &me),
            Some(homes.clone())
        );
        mode(0o755);
        assert_eq!(
            child_program_of(&|_| None, Some(&console), &old, &me),
            Some(new)
        );
        me.uid = me.uid.map(|uid| uid + 1);
        assert_eq!(
            child_program_of(&|_| None, Some(&console), &old, &me),
            Some(homes.clone())
        );
        let own = old.canonicalize().unwrap().join("libexec/console");
        assert_eq!(
            child_program_of(&|_| None, Some(&own), &old, &me),
            Some(homes.clone())
        );
        // The home's own console takes the tree current names, on the same
        // terms.
        std::os::unix::fs::symlink(&release, old.join("current")).unwrap();
        let ask = |me: &Me| child_program_of(&|_| None, Some(&own), &old, me);
        assert_eq!(ask(&me), Some(homes.clone()), "another account's");
        me = Me::this_account();
        assert_eq!(
            ask(&me),
            Some(
                release
                    .canonicalize()
                    .unwrap()
                    .join("libexec/tehas-adapter")
            )
        );
        std::fs::remove_file(
            release
                .join("libexec")
                .join(tehas_core::features::ADAPTER_ROUTES),
        )
        .unwrap();
        assert_eq!(ask(&me), Some(homes), "a tree that lacks a part");
    }

    #[test]
    fn the_ids_of_an_adapter_host_are_asked_of_the_childs_identity() {
        let h = home("child-road");
        let who = Answered::of(&[("alice", Says::Has(1001))]);
        let r = road();
        let ended = over_child(&h, &["alice"], ChildOf::of(&who), &who, &r);
        assert_eq!(ended, Ended::Status(0), "the child's answer records the id");
        assert_eq!(
            fs::read_to_string(h.join(accounts::FILE)).unwrap(),
            "code-host alice 1001\n",
            "the pair is the one the identity port gave"
        );
        assert_eq!(who.asked(), vec!["alice".to_string()]);
        assert_eq!(r.opens.lock().unwrap().as_slice(), ["acme/widget"]);
        assert_eq!(
            r.events.lock().unwrap().as_slice(),
            ["token", "first", "child"],
            "the token is had first, the owed step runs next, and only then the child stands"
        );
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_child_answer_of_not_found_stops_the_record_and_is_named() {
        let h = home("child-missing");
        let who = Answered::of(&[("gone", Says::Absent)]);
        let r = road();
        let ended = over_child(&h, &["gone"], ChildOf::of(&who), &who, &r);
        assert_eq!(
            ended,
            Ended::Status(78),
            "an absent account stops the record"
        );
        assert!(!h.join(accounts::FILE).exists(), "nothing was written");
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_child_answer_without_an_id_is_said_and_stops_the_record() {
        let h = home("child-noid");
        let who = Answered::of(&[("alice", Says::WithoutId)]);
        let r = road();
        let ended = over_child(&h, &["alice"], ChildOf::of(&who), &who, &r);
        assert_eq!(ended, Ended::Status(78));
        assert!(!h.join(accounts::FILE).exists());
        // A refusal is the record's `Failed` too: the same stop, in the
        // answer's own words.
        let who = Answered::of(&[("alice", Says::Refused)]);
        let ended = over_child(&h, &["alice"], ChildOf::of(&who), &who, &r);
        assert_eq!(ended, Ended::Status(78));
        assert!(!h.join(accounts::FILE).exists());
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_child_that_does_not_stand_stops_the_record_with_78() {
        let h = home("child-down");
        let who = Answered::of(&[("alice", Says::Has(1001))]);
        let r = road();
        let ended = record_over_child(
            &Carried {
                home: &h,
                program: &h,
                logins: &logins(&["alice"]),
                accept: &[],
                upstream: false,
                look: &|n| (n == "TEHAS_REPO").then(|| "acme/widget".to_string()),
                open: &|_, _, _| Err("the child does not start".to_string()),
            },
            &mut || 0,
            &mut |_| {
                r.events.lock().unwrap().push("token".to_string());
                Ok("tok".to_string())
            },
        );
        assert_eq!(
            ended,
            Ended::Status(78),
            "a child that cannot stand stops the record"
        );
        assert!(!h.join(accounts::FILE).exists(), "nothing was written");
        assert!(who.asked().is_empty(), "no login was asked of a dead child");
        assert!(
            r.events.lock().unwrap().contains(&"token".to_string()),
            "the token was had before the child was tried"
        );
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_child_serving_no_identity_port_stops_the_record() {
        let h = home("child-no-port");
        let who = Answered::of(&[("alice", Says::Has(1001))]);
        let r = road();
        let ended = over_child(&h, &["alice"], ChildOf::without_identity(&who), &who, &r);
        assert_eq!(
            ended,
            Ended::Status(78),
            "a child with no identity port stops the record"
        );
        assert!(!h.join(accounts::FILE).exists());
        assert_eq!(
            r.opens.lock().unwrap().len(),
            1,
            "the child was opened once"
        );
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_child_record_without_a_repository_named_never_opens_a_child() {
        let h = home("child-norepo");
        let r = road();
        let ended = record_over_child(
            &Carried {
                home: &h,
                program: &h,
                logins: &logins(&["alice"]),
                accept: &[],
                upstream: false,
                look: &|_| None,
                open: &|_, _, _| panic!("no child stands for no repository"),
            },
            &mut || 0,
            &mut |_| Ok("tok".to_string()),
        );
        assert_eq!(ended, Ended::Status(78));
        assert!(r.opens.lock().unwrap().is_empty());
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn an_unshaped_login_reaches_no_call_and_is_named_missing() {
        let who = Answered::of(&[("alice", Says::Has(1001))]);
        let mut who = Box::new(Answered {
            table: who.table.clone(),
            asked: Arc::new(Mutex::new(Vec::new())),
        });
        assert_eq!(ask_the_child(&mut *who, "../x"), Asked::Missing);
        assert_eq!(ask_the_child(&mut *who, "a?b"), Asked::Missing);
        assert!(
            who.asked.lock().unwrap().is_empty(),
            "a name GitHub would not give asks no call"
        );
        assert_eq!(ask_the_child(&mut *who, "alice"), Asked::Id(1001));
    }

    #[test]
    fn the_child_token_asks_the_mint_once_and_the_direct_road_the_app() {
        // Upstream: the mint answers once, the App is never entered, and
        // its token is the one held for lending.
        let mut minted = 0;
        let mut app_asks = 0;
        let got = give_the_child_the_token(
            true,
            &mut || {
                minted += 1;
                Ok("ghs_up".to_string())
            },
            &mut || {
                app_asks += 1;
                Ok("ghs_app".to_string())
            },
            &|_| None,
        );
        assert_eq!(got.as_deref(), Ok("ghs_up"), "the minted token is held");
        assert_eq!((minted, app_asks), (1, 0), "the App was not entered");
        // Each refusal of the mint: the owed
        // settings word is a 78, and any other a 75 that may pass once
        // the host answers, said apart by whether a host was reached.
        let Missed { code, .. } = give_the_child_the_token(
            true,
            &mut || Err(tehas_core::exit::SETTINGS),
            &mut || panic!("the App is not entered for a refused setting"),
            &|_| None,
        )
        .unwrap_err();
        assert_eq!(code, tehas_core::exit::SETTINGS);
        let Missed { code, reached, .. } = give_the_child_the_token(
            true,
            &mut || Err(crate::github::MINT_NO_HOST),
            &mut || panic!("the App is not entered for a host that is not there"),
            &|_| None,
        )
        .unwrap_err();
        assert_eq!(
            (code, reached),
            (tehas_core::exit::ids::NO_MINT, false),
            "no host to mint through is 75 unreached"
        );
        let Missed { code, reached, .. } = give_the_child_the_token(
            true,
            &mut || Err(1),
            &mut || panic!("the App is not entered for a refused mint"),
            &|_| None,
        )
        .unwrap_err();
        assert_eq!(
            (code, reached),
            (tehas_core::exit::ids::NO_MINT, true),
            "a refused mint is 75 reached"
        );
        // Direct: a token the person left stands and asks the App
        // nothing; a bare road asks the App once and holds the token it
        // answered.
        let mut app_asks = 0;
        let got = give_the_child_the_token(
            false,
            &mut || panic!("the direct road mints nothing of the upstream's"),
            &mut || {
                app_asks += 1;
                Ok("ghs_app".to_string())
            },
            &|n| (n == "GH_TOKEN").then(|| "ghs_person".to_string()),
        );
        assert_eq!(
            got.as_deref(),
            Ok("ghs_person"),
            "the person's token stands"
        );
        assert_eq!(
            app_asks, 0,
            "the App was not entered for a token that is there"
        );
        let got = give_the_child_the_token(
            false,
            &mut || panic!("the direct road mints nothing of the upstream's"),
            &mut || Ok("ghs_app".to_string()),
            &|_| None,
        );
        assert_eq!(
            got.as_deref(),
            Ok("ghs_app"),
            "the App's token is held for lending"
        );
        let Missed { code, .. } = give_the_child_the_token(
            false,
            &mut || panic!("the direct road mints nothing of the upstream's"),
            &mut || Err(78),
            &|_| None,
        )
        .unwrap_err();
        assert_eq!(
            code,
            tehas_core::exit::SETTINGS,
            "an App that gives no token stays 78"
        );
    }

    /// tehas-app/tehas-factory#5522: the record starts no gh on any road,
    /// and where no adapter program stands its refusal names the cure.
    #[test]
    fn the_record_starts_no_gh_and_its_refusal_names_the_adapter() {
        let code = tehas_core::testing::product_code(include_str!("ids.rs"));
        for start in ["call::run(", "Command::new(", "\"gh\""] {
            assert!(!code.contains(start), "the record holds {start}");
        }
        assert_eq!(
            NO_ADAPTER,
            "no adapter program stands beside this console or in the home's libexec, and the record asks no gh: install the adapter host, which a release install puts in libexec/tehas-adapter (tehas update from a release with the adapter on), then run it again; no user id was recorded"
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

    /// A home whose record holds `ids`, a person's HOME beside it, and
    /// the settings of an upstream with `login` as TEHAS_BOT_LOGIN.
    struct GitRun {
        d: tehas_core::testdir::TestDir,
        login: String,
        upstream: String,
    }

    impl GitRun {
        fn new(name: &str, login: &str, ids: &str) -> GitRun {
            let d = tehas_core::testdir::TestDir::new(name);
            fs::create_dir_all(d.join("tehas/state")).unwrap();
            fs::create_dir_all(d.join("person")).unwrap();
            if !ids.is_empty() {
                fs::write(d.join("tehas").join(accounts::FILE), ids).unwrap();
            }
            GitRun {
                d,
                login: login.into(),
                upstream: "https://gateway.example:8443".into(),
            }
        }

        fn direct(mut self) -> GitRun {
            self.upstream = String::new();
            self
        }

        /// git as the person runs it: its HOME and nothing else of theirs.
        fn git(&self) -> std::process::Command {
            let mut git = crate::setup::git_here();
            git.env("HOME", self.d.join("person"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("GIT_CONFIG_GLOBAL");
            git
        }

        fn give(&self) -> u8 {
            let var = |name: &str| match name {
                "TEHAS_ADAPTER_UPSTREAM" => self.upstream.clone(),
                "TEHAS_BOT_LOGIN" => self.login.clone(),
                _ => String::new(),
            };
            give_the_bot_its_identity(&self.d.join("tehas"), &var, &|| self.git())
        }

        fn global(&self, key: &str) -> String {
            let out = self
                .git()
                .args(["config", "--global", key])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }

        fn written(&self) -> bool {
            self.d.join("person/.gitconfig").exists()
        }
    }

    /// The live factory's bot and the line its record holds.
    fn bot() -> (String, String) {
        let login = accounts::bot_key("tehas-e2e-lab");
        let ids = format!("code-host {login} 369156487\n");
        (login, ids)
    }

    /// The upstream road, the manager's line and the bot's recorded id:
    /// git commits as the bot account, as the direct road's setup makes it.
    #[test]
    fn the_upstream_record_gives_git_the_bots_identity() {
        let (login, ids) = bot();
        let run = GitRun::new("identity-up", &login, &ids);
        assert_eq!(run.give(), 0);
        assert_eq!(run.global("user.name"), login);
        assert_eq!(
            run.global("user.email"),
            tehas_core::accounts::noreply("369156487", &login)
        );
    }

    /// The record as install.sh runs it under setup on the upstream road:
    /// the run's hygiene names /dev/null as git's global file, no system
    /// file and the factory's helper pairs. The identity still goes to the
    /// person's own global file, and a plain git of the person's, as the
    /// cycle's check runs it, reads it back.
    #[test]
    fn the_upstream_record_under_setups_hygiene_gives_the_person_s_git_the_identity() {
        let (login, ids) = bot();
        let run = GitRun::new("identity-hygiene", &login, &ids);
        let person = run.d.join("person");
        let path = env::var("PATH").unwrap_or_default();
        let mut vars =
            tehas_core::settings::load::Vars::new([(b"PATH".to_vec(), path.clone().into_bytes())]);
        vars.set("HOME", person.to_str().unwrap());
        vars.set("TEHAS_HOME", run.d.join("tehas").to_str().unwrap());
        vars.set("TEHAS_ADAPTER_UPSTREAM", run.upstream.as_str());
        vars.set("TEHAS_BOT_LOGIN", login.as_str());
        vars.set("GIT_CONFIG_PARAMETERS", "'user.name'='someone else'");
        assert!(crate::setup::the_upstream_run_s_hygiene(&mut vars));
        // The factory's helper pairs, as lib/adapter-app.sh leaves them.
        vars.set("GIT_CONFIG_COUNT", "2");
        vars.set("GIT_CONFIG_KEY_0", "credential.helper");
        vars.set("GIT_CONFIG_VALUE_0", "");
        vars.set("GIT_CONFIG_KEY_1", "credential.helper");
        vars.set("GIT_CONFIG_VALUE_1", "!/nowhere/tehasbot git-credential");
        assert_eq!(vars.text("GIT_CONFIG_GLOBAL"), "/dev/null");
        assert_eq!(vars.text("GIT_CONFIG_NOSYSTEM"), "1");
        assert_eq!(vars.text("HOME"), person.to_str().unwrap());
        let var = |name: &str| vars.text(name);
        let git = || crate::setup::the_person_s_git(&vars);
        assert_eq!(
            give_the_bot_its_identity(&run.d.join("tehas"), &var, &git),
            0
        );
        assert!(run.written(), "the identity is in the person's own file");
        // The cycle's check: git with the person's HOME and PATH and no
        // config named in its environment.
        let clean = tehas_core::settings::load::Vars::new([
            (b"PATH".to_vec(), path.into_bytes()),
            (
                b"HOME".to_vec(),
                person.to_str().unwrap().as_bytes().to_vec(),
            ),
        ]);
        let plain = |key: &str| {
            let out = crate::setup::the_person_s_git(&clean)
                .args(["config", "--global", key])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert_eq!(plain("user.name"), login);
        assert_eq!(
            plain("user.email"),
            tehas_core::accounts::noreply("369156487", &login)
        );
    }

    /// No TEHAS_BOT_LOGIN: refused by name, nothing written.
    #[test]
    fn the_upstream_record_without_a_bot_login_writes_no_identity() {
        let run = GitRun::new("identity-no-login", "", &bot().1);
        assert_eq!(run.give(), 78);
        assert!(!run.written());
    }

    /// A login with no id on record, or no record at all: refused by
    /// name, nothing written.
    #[test]
    fn the_upstream_record_without_the_bots_id_writes_no_identity() {
        for ids in ["code-host alice 1001\n", ""] {
            let run = GitRun::new("identity-no-id", &bot().0, ids);
            assert_eq!(run.give(), 78, "{ids:?}");
            assert!(!run.written(), "{ids:?}");
        }
    }

    /// An identity that stands is kept, as the direct road's setup keeps it.
    #[test]
    fn the_upstream_record_keeps_an_identity_that_stands() {
        let (login, ids) = bot();
        let run = GitRun::new("identity-kept", &login, &ids);
        fs::write(
            run.d.join("person/.gitconfig"),
            "[user]\n\tname = someone\n\temail = someone@example.com\n",
        )
        .unwrap();
        assert_eq!(run.give(), 0);
        assert_eq!(run.global("user.name"), "someone");
        assert_eq!(run.global("user.email"), "someone@example.com");
    }

    /// A half-set identity is none a cycle starts with, as it reads
    /// both: the record names the half that is missing and ends 78, and
    /// the person's file stays as it was (tehas-app/tehas-factory#5725).
    #[test]
    fn the_upstream_record_refuses_a_half_set_identity_and_names_the_missing_half() {
        let (login, ids) = bot();
        for (missing, file) in [
            ("user.email", "[user]\n\tname = someone\n"),
            ("user.name", "[user]\n\temail = someone@example.com\n"),
        ] {
            let run = GitRun::new("identity-half", &login, &ids);
            fs::write(run.d.join("person/.gitconfig"), file).unwrap();
            let held = crate::setup::GitIdentity::read(&|| run.git());
            assert_eq!(held.missing_half(), Some(missing), "{file:?}");
            assert_eq!(run.give(), 78, "{file:?}");
            assert_eq!(
                fs::read_to_string(run.d.join("person/.gitconfig")).unwrap(),
                file,
                "nothing is written over the half that stands"
            );
        }
    }

    /// tehas-app/tehas-factory rc.1 join: an upstream factory whose
    /// person set git's identity by hand, run as install.sh and tehas
    /// update run it under setup's hygiene. With no TEHAS_BOT_LOGIN, or
    /// with a login but no id on record, the identity that stands is
    /// kept: 0, the person's file unchanged, nothing written.
    #[test]
    fn the_upstream_record_keeps_a_hand_set_identity_without_a_login_or_an_id() {
        let hand = "[user]\n\tname = someone\n\temail = someone@example.com\n";
        for (login, ids) in [(String::new(), bot().1), (bot().0, String::new())] {
            let run = GitRun::new("identity-hand", &login, &ids);
            let person = run.d.join("person");
            fs::write(person.join(".gitconfig"), hand).unwrap();
            let mut vars = tehas_core::settings::load::Vars::new([(
                b"PATH".to_vec(),
                env::var("PATH").unwrap_or_default().into_bytes(),
            )]);
            vars.set("HOME", person.to_str().unwrap());
            vars.set("TEHAS_HOME", run.d.join("tehas").to_str().unwrap());
            vars.set("TEHAS_ADAPTER_UPSTREAM", run.upstream.as_str());
            vars.set("TEHAS_BOT_LOGIN", login.as_str());
            assert!(crate::setup::the_upstream_run_s_hygiene(&mut vars));
            assert_eq!(vars.text("GIT_CONFIG_GLOBAL"), "/dev/null");
            let var = |name: &str| vars.text(name);
            let git = || crate::setup::the_person_s_git(&vars);
            assert_eq!(
                give_the_bot_its_identity(&run.d.join("tehas"), &var, &git),
                0,
                "{login:?} {ids:?}"
            );
            assert_eq!(
                fs::read_to_string(person.join(".gitconfig")).unwrap(),
                hand,
                "{login:?} {ids:?}"
            );
            let names: Vec<_> = fs::read_dir(&person).unwrap().collect();
            assert_eq!(names.len(), 1, "{login:?} {ids:?}: nothing else is written");
        }
    }

    /// The direct road is setup's: the record writes nothing there.
    #[test]
    fn the_direct_record_writes_no_identity() {
        let (login, ids) = bot();
        let run = GitRun::new("identity-direct", &login, &ids).direct();
        assert_eq!(run.give(), 0);
        assert!(!run.written());
    }
}
