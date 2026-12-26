//! The factory's GitHub App: an installation token, made from the app's key
//! and kept fresh in one file (docs/specs/2026-10-24-github-app.md).
//!
//!   console tehasbot adapter-token [--cycle | --session | --lend | --read] [--check]
//!   console tehasbot git-credential get|store|erase
//!
//! Prints a token with at least 10 minutes left, making one when the kept one
//! has less. --check says when the token runs out and whether it reaches its
//! repository, and never prints the token. Every token is narrowed (#3338): it
//! names one repository and the permissions of the scope it asks under,
//! and no mint asks for all the installation has. With no flag it is the
//! host's own token, the gh shim's: TEHAS_REPO with the permissions of the
//! app's manifest, and with an upstream named the cycle's token
//! minted through the port instead. --cycle is the cycle's token
//! (#1814): made from the same app, narrowed to TEHAS_REPO alone with
//! Contents and Pull requests write and Issues read, kept in state/adapter-cycle.
//! --lend is the token the host's supervisor lends its own calls for a
//! container: the cycle's with Actions, Checks and Statuses read beside
//! it, on a read-only instance the cycle's read-only one. It is kept in
//! state/adapter-lend, mode 700 and mounted in no container, and no other
//! ask is answered from there. Where the code host refuses it and the
//! app's installation lacks one of its permissions, the ask ends 4.
//! --read is the plugin gate's, for its reads alone (spec 10.5):
//! TEHAS_REPO with Contents, Issues and Pull requests read, kept in
//! state/adapter-read, a folder of its own so a kept token of the old
//! --access ask is never picked up by it.
//! A planning turn and a dev session are given the same body in
//! state/adapter-session (--session): their programs ask it here, as
//! the cycle asks --cycle, and a thread of the asking program asks this
//! command again while the container runs, as `tehas-cycle renew` keeps
//! a cycle's. A container is given one of those, never the app's own. `tehasbot adapter-token` is what
//! the gh shim, the poll, `tehas-cycle renew`, the factory's git and
//! the programs' session and gate roads ask: `console run` loads the
//! settings and comes here.
//!
//! The plugin gate is the named caller of the read row (spec 10.4,
//! [`lender`]): on the upstream path the stamping lender, which
//! lends no token and asks no mint whatever the settings hold, and on
//! the direct path this command asked with --read, its answer kept in
//! state/adapter-read like every other row's. The other
//! callers take the stamping lender, or none, from the adapter api
//! directly: no port call of theirs asks this module for a token.
//!
//! With an upstream named (`TEHAS_ADAPTER_UPSTREAM`, #4421), the cycle's
//! and the session's token are minted through the mint port the adapter
//! host serves on the cycle's socket instead: core asks, the host asks
//! the upstream, and the token comes back as the two items a minted
//! handle carries. The no flag ask answers with the cycle's mint
//! through the same port: the host gh and git's credential helper
//! get the cycle's token, never more than its table.
//! This path reads no App key and asks no App endpoint; the asks the
//! App mints alone (--lend, --read and --check) have no
//! route through an upstream and refuse with 78. Kept tokens of the two
//! paths are marked apart, so neither hands out the other's; a token of
//! this path stays in place until a good mint replaces it; and a
//! refused mint is not asked again inside its minute.
//!
//! `git-credential` is the credential helper of the host's own git
//! (lib/adapter-app.sh): the bare ask's token, with the name git sends
//! with it, for the one origin of the release's adapter entry and for
//! nothing else. It follows the rules of the container's helper,
//! host/sandbox/tehas-git-credential.
//!
//! With no upstream named, a fresh token is asked of the adapter host's
//! credential port on the cycle's socket, `credentials.mint` of the
//! ask's scope, with the App as the holder that answers the host's
//! assertion question inside the call alone (tehas-app/tehas-factory#5226).
//! Its answer is held before anything is kept or printed: the scope
//! asked, the repository asked, a token with its end ahead, and the
//! project's id against the one on record. Only where no adapter host
//! takes the call, or the host knows no credential port, does the App
//! mint in this process as below, with the same hold of the id: a host
//! updated from 2.1 may have no adapter host yet.
//!
//! The installation of the app
//! on TEHAS_REPO and the login are looked up at GitHub with the app's JWT and
//! kept in state/github/installation (`<owner> <id>`, looked up again for
//! another owner) and state/github/login; the cycle's token uses the same two
//! files, so a cycle's own directory holds its token, its expiry and the
//! name git sends with it, and nothing else. A new
//! token asks for the login again and rewrites the file when the app was
//! renamed or is another one (`App::login_now`); state/github/login.app names
//! the app the login was kept for.
//!
//! The token is $TEHAS_HOME/state/github/token (mode 600), its expiry
//! token.expires (epoch seconds) and the name git sends with it, user,
//! beside it. The directory, not the file, is
//! what a cycle's container is given read-only: a new token is moved over the
//! old one, and a mount of the file would keep showing the old. One mint at a
//! time: state/github/lock, waited for up to 30 seconds. GitHub is asked at
//! TEHAS_ADAPTER_API [https://api.github.com, from the environment; the tests
//! point it away]. The key is TEHAS_ADAPTER_APP_KEY, which tehas setup uses for
//! a key it has not installed yet, else ~/.config/tehas/adapter-app.pem.
//!
//! A JWT or a token goes to curl on standard input, never on a command line.
//! A token is only ever printed to standard output, never logged.
//!
//! Exit: 0 a token, a check that passed, or a question of git's that is not
//! this helper's to answer; 1 no token could be had, or the
//! token does not reach TEHAS_REPO; 4 the app's installation lacks a
//! permission of --lend and its mint was refused; 64 an argument it does
//! not know; 78 the settings name no GitHub App, or an App-only ask with an upstream named.

use crate::ids::Beside;
use serde_json::Value;
use std::env;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tehas_adapter_api::credential::Untaken;
use tehas_adapter_api::http::wire::Cause;
use tehas_adapter_api::operator;
use tehas_adapter_api::site::Lender;
use tehas_adapter_api::sockets::Socket;
use tehas_adapter_api::stamp::Stamped;
use tehas_core::features;
use tehas_core::file::base64url as b64url;
use tehas_core::home::{Home, TokenDir};
use tehas_core::kept;
use tehas_core::lock::Held;
use tehas_core::plugin::fences::{self, Cure, Look, Seen};
use tehas_core::plugin::unit;
use tehas_core::{read_only, settings, time};
use tehas_cycle::renew;
use tehas_ports::{Outcome, Passing, Secret, Sent, Unread};

const USAGE: &str =
    "usage: tehasbot adapter-token [--cycle | --session | --lend | --read | --release] [--check]";
const CREDENTIAL_USAGE: &str = "usage: tehasbot git-credential get|store|erase";
const ACCEPT: &str = "Accept: application/vnd.github+json";
const LEFT: i64 = renew::LEFT as i64;
/// The seconds a token 2.1 kept has left for the record of the ids.
const RECORD_LEFT: i64 = 120;
const LOCK_WAIT: Duration = Duration::from_secs(30);

pub struct App {
    pub id: String,
    pub key: PathBuf,
}

/// The REST place of the app's installation on a repository: the one URL
/// the installation is looked up at, named in one place of this unit.
fn installation_place(repo: &str) -> String {
    format!("{}/repos/{repo}/installation", api())
}

fn api() -> String {
    api_with(&env_lookup)
}

/// The API base as the settings `lookup` gives it.
fn api_with(lookup: &dyn Fn(&str) -> Option<String>) -> String {
    lookup("TEHAS_ADAPTER_API")
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "https://api.github.com".to_string())
}

/// The signed part of the app's JSON Web Token, valid for 9 minutes and
/// back-dated one, as GitHub allows for a clock a little ahead of its own.
fn claims(id: &str, now: i64) -> String {
    let body = format!(r#"{{"iat":{},"exp":{},"iss":"{id}"}}"#, now - 60, now + 540);
    format!(
        "{}.{}",
        b64url(br#"{"alg":"RS256","typ":"JWT"}"#),
        b64url(body.as_bytes())
    )
}

/// A value inside the double quotes of a curl config: a quote or a line of
/// its own there would end the value and start an option.
fn quoted(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

/// curl's answer, when it exits 0, else the outcome that stopped it. The
/// bearer goes on standard input.
fn curl_why(bearer: &str, flags: &[&str], url: &str) -> Result<Vec<u8>, Outcome> {
    let config = format!("header = \"Authorization: Bearer {}\"\n", quoted(bearer));
    let sent = if flags.contains(&"POST") {
        Sent::Maybe
    } else {
        Sent::No
    };
    curl_config(&config, flags, Some(url), sent)
}

/// curl with `config` on its standard input; the URL there too when `url`
/// is None. A failure is an outcome of `crate::curl`: curl's words are not
/// kept, and a curl that cannot run is said on standard error.
fn curl_config(
    config: &str,
    flags: &[&str],
    url: Option<&str>,
    sent: Sent,
) -> Result<Vec<u8>, Outcome> {
    let unrun = |e: io::Error| {
        eprintln!("tehas: curl cannot run: {e}");
        Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        }
    };
    let mut child = Command::new("curl")
        .args([
            "-fsS",
            "--max-time",
            "30",
            "-w",
            crate::curl::LIMIT_OUT,
            "-K",
            "-",
        ])
        .args(flags)
        .args(["-H", ACCEPT])
        .args(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(unrun)?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child.wait_with_output().map_err(unrun)?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(crate::curl::failed(
        out.status.code(),
        &said,
        sent,
        time::now(),
    ))
}

fn curl(bearer: &str, flags: &[&str], url: &str) -> Option<Vec<u8>> {
    curl_why(bearer, flags, url).ok()
}

/// The user id GitHub gives `login`, a bot's with its `[bot]`, asked with an
/// installation token. None when GitHub does not answer, or answers for
/// another login.
fn account_id(token: &str, login: &str) -> Option<u64> {
    let name = login.replace('[', "%5B").replace(']', "%5D");
    let answer = curl(token, &[], &format!("{}/users/{name}", api()))?;
    let answer: Value = serde_json::from_slice(&answer).ok()?;
    answer["login"]
        .as_str()
        .filter(|l| l.eq_ignore_ascii_case(login))?;
    answer["id"].as_u64().filter(|id| *id > 0)
}

/// The app's slug in GitHub's answer for GET /app.
fn slug_of(answer: &[u8]) -> Option<String> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let slug = answer["slug"].as_str()?;
    settings::rules::is_login(slug).then(|| slug.to_string())
}

/// What the code host says of the app itself, from one GET /app.
pub struct Named {
    slug: String,
    client: OwnClient,
}

/// The client id in the app's own answer.
enum OwnClient {
    Missing,
    /// There, and no word a client id can be.
    Unreadable,
    Is(String),
}

/// Whose a client id is, as far as the app's own answer settles it.
#[derive(Debug, PartialEq, Eq)]
pub enum ClientOf {
    /// The app's, as the app spells it.
    App(String),
    /// Another app's: this one's own is the one here.
    Another(String),
    /// The answer names no client id to compare with.
    Unknown,
    /// The answer has one that cannot be read as a client id.
    Unreadable,
}

/// Whether `value` is in a form the code host gives client ids: `Iv1.` and
/// 16 hex digits, `Iv23` or `Ov23` and 16 letters and digits, or 20 hex
/// digits. Letter case does not count.
pub fn is_client_id_form(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    let hex = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(rest) = value.strip_prefix("iv1.") {
        return hex(rest, 16);
    }
    match value
        .strip_prefix("iv23")
        .or_else(|| value.strip_prefix("ov23"))
    {
        Some(rest) => rest.len() == 16 && rest.bytes().all(|b| b.is_ascii_alphanumeric()),
        None => hex(&value, 20),
    }
}

/// Whether `value` is, or holds, a word in the form of the code host's
/// client secrets, 40 hex digits: no form of a client id has so many.
pub fn holds_secret_form(value: &str) -> bool {
    value
        .split(|c: char| !c.is_ascii_hexdigit())
        .any(|run| run.len() >= 40)
}

impl Named {
    pub fn slug(&self) -> &str {
        &self.slug
    }

    pub fn login(&self) -> String {
        format!("{}[bot]", self.slug)
    }

    /// Whose client `given` is. Letter case alone is taken as a slip of the
    /// typing, and the app's own spelling answers.
    pub fn client_of(&self, given: &str) -> ClientOf {
        match &self.client {
            OwnClient::Missing => ClientOf::Unknown,
            OwnClient::Unreadable => ClientOf::Unreadable,
            OwnClient::Is(own) if own.eq_ignore_ascii_case(given) => ClientOf::App(own.clone()),
            OwnClient::Is(own) => ClientOf::Another(own.clone()),
        }
    }
}

/// The app's names in the code host's answer for GET /app: none without a
/// slug, which every caller needs.
fn named_in(answer: &[u8]) -> Option<Named> {
    let slug = slug_of(answer)?;
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let client = match &answer["client_id"] {
        Value::Null => OwnClient::Missing,
        Value::String(id) if tehas_core::plugin::is_client_value(id) => OwnClient::Is(id.clone()),
        _ => OwnClient::Unreadable,
    };
    Some(Named { slug, client })
}

impl App {
    /// The app the loaded settings name. The caller has required the names.
    fn loaded() -> App {
        App::loaded_with(&|name| env::var(name).ok())
    }

    /// The app the settings `lookup` gives name. A 2.1 home whose key still
    /// bears the old name answers with it, under the carry notice (carry.rs).
    fn loaded_with(lookup: &dyn Fn(&str) -> Option<String>) -> App {
        let key = lookup("TEHAS_ADAPTER_APP_KEY")
            .filter(|k| !k.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = lookup("HOME").unwrap_or_default();
                let fresh = kept::APP_KEY.of_home(Path::new(&home));
                tehas_core::carry::readable(&fresh).unwrap_or(fresh)
            });
        App {
            id: lookup("TEHAS_ADAPTER_APP_ID").unwrap_or_default(),
            key,
        }
    }

    fn readable(&self) -> bool {
        let readable = self.key_readable();
        if !readable {
            eprintln!(
                "tehas: the key of the adapter's app is not readable at {}",
                self.key.display()
            );
        }
        readable
    }

    fn sign(&self, message: &str) -> Option<Vec<u8>> {
        let mut child = Command::new("openssl")
            .args(["dgst", "-sha256", "-sign"])
            .arg(&self.key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(message.as_bytes());
        }
        let out = child.wait_with_output().ok()?;
        (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
    }

    fn jwt(&self) -> Option<String> {
        if !self.readable() {
            return None;
        }
        let signed = claims(&self.id, time::now());
        let Some(signature) = self.sign(&signed) else {
            eprintln!(
                "tehas: the token of the adapter's app could not be signed with {}",
                self.key.display()
            );
            return None;
        };
        Some(format!("{signed}.{}", b64url(&signature)))
    }

    /// GitHub's whole answer for a new installation token: the token, its
    /// expiry and its permissions. Keeps nothing. `narrowing` is the body
    /// that limits the token to one repository and the caller's
    /// permissions: there is no mint without one. Only the host's own
    /// narrowing names no permission, and GitHub then gives it what the
    /// installation holds.
    pub fn mint(&self, installation: &str, narrowing: &Narrowing) -> Option<Vec<u8>> {
        self.mint_why(installation, narrowing).ok()
    }

    /// [`App::mint`], with what stopped it.
    fn mint_why(&self, installation: &str, narrowing: &Narrowing) -> Result<Vec<u8>, Outcome> {
        let jwt = self.jwt().ok_or(Outcome::SignedOut)?;
        let answer = mint_quiet(&jwt, installation, narrowing, "30");
        if answer.is_err() {
            eprintln!("{}", mint_refused(installation, narrowing));
        }
        answer
    }

    /// A token that reads the files of `repo` and does nothing else, minted
    /// for one use: nothing of it is kept, and a refusal is the caller's to say.
    fn reader_of(&self, repo: &str) -> Result<Secret, NoReader> {
        let failed = NoReader::Failed;
        let narrowing = Narrowing::of(repo, tehas_ports::Scope::Files, true)
            .ok_or(failed("its name is not one the code host gives"))?;
        if !self.key_readable() {
            return Err(failed("the app's key is not readable"));
        }
        let jwt = self.jwt().ok_or(failed("the app's key does not sign"))?;
        let installation = match curl_why(
            &jwt,
            &["--max-time", READER_LIMIT],
            &installation_place(repo),
        ) {
            Ok(answer) => serde_json::from_slice::<Value>(&answer)
                .ok()
                .and_then(|answer| answer["id"].as_u64())
                .ok_or(failed("the app's installation could not be read"))?,
            Err(Outcome::NotFound) => return Err(NoReader::NotInstalled),
            Err(_) => return Err(failed("the app's installation could not be looked up")),
        };
        let answer = mint_quiet(&jwt, &installation.to_string(), &narrowing, READER_LIMIT)
            .map_err(|_| failed("the code host gave the app no token for it"))?;
        let token = exchanged(&answer, time::now()).map(|(token, _)| token);
        match token.filter(|t| is_token(t)) {
            Some(token) if reads_alone(&answer, repo) => Ok(Secret::new(token)),
            Some(_) => Err(NoReader::Dropped),
            None => Err(failed("the code host's answer held no token")),
        }
    }

    /// The id of the app's installation on `repo`, asked of GitHub when the
    /// one kept in `dir/installation` (`<owner> <id>`) is for another owner.
    /// None, with the repo and the link to install the app said on standard
    /// error, when the app is not installed there.
    pub fn installation(&self, repo: &str, dir: &Path) -> Option<String> {
        self.installation_of(repo, dir).ok()
    }

    /// [`App::installation`], with its failure told apart: GitHub's 404
    /// says the app is not installed on `repo`, and anything else is a
    /// lookup that failed (tehas-app/tehas-factory#5622).
    fn installation_of(&self, repo: &str, dir: &Path) -> Result<String, Lookup> {
        let (owner, _) = repo.split_once('/').ok_or(Lookup::Failed)?;
        let file = dir.join("installation");
        if let Some(id) = text(&file)
            .as_deref()
            .and_then(|t| t.split_once(' '))
            .and_then(|(kept_owner, id)| {
                (kept_owner == owner && digits(id)).then(|| id.to_string())
            })
        {
            return Ok(id);
        }
        let jwt = self.jwt().ok_or(Lookup::Failed)?;
        let found = curl_why(&jwt, &[], &installation_place(repo)).and_then(|answer| {
            serde_json::from_slice::<Value>(&answer)
                .ok()
                .and_then(|answer| answer["id"].as_u64())
                .ok_or(Outcome::Unread(Unread::Malformed))
        });
        let id = match found {
            Ok(id) => id,
            Err(why) => {
                let slug = (why == Outcome::NotFound)
                    .then(|| self.login(dir))
                    .flatten()
                    .map(|l| l.trim_end_matches("[bot]").to_string());
                eprintln!("{}", not_found(repo, slug.as_deref(), &why));
                return Err(if why == Outcome::NotFound {
                    Lookup::NotInstalled
                } else {
                    Lookup::Failed
                });
            }
        };
        if !keep_line(dir, "installation", &format!("{owner} {id}")) {
            eprintln!(
                "tehas: the app's installation could not be kept in {}",
                dir.display()
            );
        }
        Ok(id.to_string())
    }

    /// The login of the app, `<slug>[bot]`, kept in `dir/login` for the
    /// settings to read. Asked of GitHub when the file is absent or malformed.
    pub fn login(&self, dir: &Path) -> Option<String> {
        if let Some(kept) = fs::read(dir.join("login"))
            .ok()
            .and_then(|t| settings::login_of(&t))
        {
            return Some(kept);
        }
        let login = format!("{}[bot]", self.slug()?);
        if !keep_line(dir, "login", &login) {
            eprintln!(
                "tehas: the app's login could not be kept in {}",
                dir.display()
            );
        }
        Some(login)
    }

    /// The login of the app as GitHub says it now, kept in `dir/login` when it
    /// is not the kept one. An app can be renamed, and a login kept from
    /// before then names no account: a cycle that lists its pull requests by
    /// it finds none. The kept login when GitHub does not answer. Asked when a
    /// token is made, so about once an hour; `token` is that token.
    ///
    /// While `dir/login.app` names this app for the kept login, and GitHub
    /// still says that login, nothing more is asked. At a new login, another
    /// app, or one not known, GitHub is asked for the user id of the login
    /// ([`App::account_afresh`]): a renamed app's bot keeps its id, and an
    /// old login's pair may be another account's by now, so none is carried.
    /// The app is kept there only while the id on record is the one GitHub
    /// gave, so each new token asks and says so again until a person settles it.
    pub fn login_now(&self, dir: &Path, token: &str) -> Option<String> {
        let kept = fs::read(dir.join("login"))
            .ok()
            .and_then(|t| settings::login_of(&t));
        let Some(slug) = self.slug() else {
            return kept;
        };
        let login = format!("{slug}[bot]");
        let app = kept.as_deref().and_then(|kept| app_of_login(dir, kept));
        let same_app = app.as_deref() == Some(self.id.as_str());
        let stands = kept.as_deref() == Some(login.as_str());
        if same_app && stands {
            return Some(login);
        }
        match (&kept, &app) {
            (Some(old), _) if !stands => {
                eprintln!("tehas: the login of the adapter's app is now {login}, not {old}");
                renamed(old, &login);
            }
            (_, Some(was)) => eprintln!(
                "tehas: the adapter's app is now {}, not {was}, under the same login {login}",
                self.id
            ),
            _ => {}
        }
        let pair = self.account_afresh(dir, &login, token);
        // The old login stays where the new one has no id yet: the next token
        // then finds the change again.
        if pair == Pair::Unsettled && kept.is_some() {
            return Some(login);
        }
        let app_kept = match pair {
            Pair::Stands => keep_line(dir, LOGIN_APP, &app_line(&self.id, &login)),
            _ => gone(&dir.join(LOGIN_APP)),
        };
        if !app_kept {
            eprintln!(
                "tehas: the app of the login {login} could not be kept in {}",
                dir.display()
            );
        }
        if !stands && !keep_line(dir, "login", &login) {
            eprintln!(
                "tehas: the app's login could not be kept in {}",
                dir.display()
            );
        }
        Some(login)
    }

    /// Asks GitHub for the user id of `login`, the app's own, and records it
    /// where none is on record. A recorded id that differs stays, and the line names
    /// the command with which a person confirms the new one. `dir` may be the
    /// release token's folder; the token a person makes again is the factory's
    /// own, in state/github beside it.
    fn account_afresh(&self, dir: &Path, login: &str, token: &str) -> Pair {
        let Some(id) = account_id(token, login) else {
            eprintln!(
                "tehas: the user id of {login} could not be read, so nothing is recorded: the next new token asks again. To ask now, run rm -f {} && tehasbot adapter-token >/dev/null",
                dir.with_file_name("github").join("token").display()
            );
            return Pair::Unsettled;
        };
        let ask = |name: &str| account_id(token, name);
        match crate::ids::record_beside(dir, login, id, &ask) {
            Ok(Beside::Stands) => Pair::Stands,
            Ok(Beside::Bare(was)) => {
                eprintln!(
                    "tehas: the bot {login} has the user id {id}; {} keeps {was} under {}, which may be this bot or another account of that name, so nothing is recorded. Run console ids record (tehas update runs it)",
                    tehas_core::accounts::FILE,
                    tehas_core::accounts::account(login)
                );
                Pair::Differs
            }
            Ok(Beside::Differs(was)) => {
                // Only the factory's own token has put the login in the
                // settings, which the accept must find it in.
                let accept = match dir.ends_with("github") {
                    true => format!(" --accept-id '{login}'"),
                    false => String::new(),
                };
                eprintln!(
                    "tehas: the login {login} has the user id {id}, not the recorded {was}, so what the factory does under it counts as another account's. {} run tehas update{accept}",
                    crate::ids::SAME_BOT
                );
                Pair::Differs
            }
            Err(_) => Pair::Unsettled,
        }
    }

    /// How many installations the app has, from GET /app/installations, or
    /// why GitHub did not say. None when GitHub does not know the app yet: a
    /// new app may not be known everywhere at once.
    pub fn installations(&self) -> Result<Option<usize>, String> {
        let jwt = self.jwt().ok_or("the app's token could not be signed")?;
        let answer = match curl_why(&jwt, &[], &format!("{}/app/installations", api())) {
            Ok(answer) => answer,
            Err(Outcome::NotFound) => return Ok(None),
            Err(why) => return Err(why.line().to_string()),
        };
        serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|a| a.as_array().map(|a| Some(a.len())))
            .ok_or_else(|| "its answer held no list of installations".to_string())
    }

    /// The id GitHub gives `repo` of its own, asked with a token the App
    /// just minted (#5226): GET /repos/{repo} under that very token, so
    /// the repository answers for itself before the mint's token is kept
    /// or printed. None when GitHub answers nothing or names no id.
    fn repository_of(&self, token: &str, repo: &str) -> Option<String> {
        let answer = curl(token, &[], &format!("{}/repos/{repo}", api()))?;
        let answer: Value = serde_json::from_slice(&answer).ok()?;
        match &answer["id"] {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) if digits(s) => Some(s.clone()),
            _ => None,
        }
    }

    /// Whether the App's key stands readable: [`App::readable`] says it
    /// on standard error too, which the check of a read-only host does
    /// not want when it does not ask the App for anything.
    fn key_readable(&self) -> bool {
        File::open(&self.key).is_ok()
    }

    fn slug(&self) -> Option<String> {
        self.named().map(|named| named.slug)
    }

    /// What the code host says of the app, from GET /app with its JWT.
    pub fn named(&self) -> Option<Named> {
        let jwt = self.jwt()?;
        let Some(answer) = curl(&jwt, &[], &format!("{}/app", api())) else {
            eprintln!(
                "tehas: the code host did not answer GET /app for app {}",
                self.id
            );
            return None;
        };
        let named = named_in(&answer);
        if named.is_none() {
            eprintln!(
                "tehas: the code host's answer for app {} held no slug",
                self.id
            );
        }
        named
    }
}

/// The App as the credential port's holder: the host asks it for the
/// assertion inside a call this caller opened, and the key signs it as
/// [`App::jwt`] does, with the end GitHub gives a nine-minute claim. The
/// App has no client of its own to lend a sign-in.
impl tehas_ports::CredentialHolder for App {
    fn assertion(&self) -> Option<tehas_ports::Token> {
        let jwt = self.jwt()?;
        Some(tehas_ports::Token::new(
            tehas_ports::Secret::new(jwt),
            tehas_ports::At::new(time::now() + 540),
        ))
    }

    fn client(&self) -> Option<tehas_ports::Client> {
        None
    }
}

fn digits(word: &str) -> bool {
    !word.is_empty() && word.len() <= 20 && word.bytes().all(|c| c.is_ascii_digit())
}

/// Why the app's installation on a repository was not had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lookup {
    /// GitHub answered 404: the app is not installed there.
    NotInstalled,
    /// Any other failure of the lookup.
    Failed,
}

impl Lookup {
    /// The token command's status for it: [`NOT_INSTALLED`] for an app
    /// not installed, 1 for the rest. `main` says 1 for both on every row
    /// but `--release`.
    ///
    /// [`NOT_INSTALLED`]: tehas_core::token_ask::NOT_INSTALLED
    fn status(self) -> u8 {
        match self {
            Lookup::NotInstalled => tehas_core::token_ask::NOT_INSTALLED,
            Lookup::Failed => 1,
        }
    }
}

/// What is said when the installation on `repo` was not found: that the app
/// is not installed there for a 404 alone, and for any other failure that it
/// could not be looked up, and why.
fn not_found(repo: &str, slug: Option<&str>, why: &Outcome) -> String {
    if *why == Outcome::NotFound {
        not_installed(repo, slug)
    } else {
        format!(
            "tehas: could not find the installation of the adapter's app on {repo}: {}",
            why.line()
        )
    }
}

/// What is said when GitHub gives no token for `installation`. The token
/// names the repository of TEHAS_REPO, so a repository renamed on GitHub can
/// be why: the poll that would name the new name never runs without a token,
/// and the line names the setting and the rename itself.
fn mint_refused(installation: &str, narrowing: &Narrowing) -> String {
    let repo = narrowing.repo();
    format!(
        "tehas: the code host did not give the app a token for installation {installation} on {repo}; if {repo} was renamed, set TEHAS_REPO to its new name"
    )
}

/// What is said when the app has no installation on `repo`.
fn not_installed(repo: &str, slug: Option<&str>) -> String {
    match slug {
        Some(slug) => format!(
            "tehas: the adapter's app is not installed on {repo}; install it at https://github.com/apps/{slug}/installations/new"
        ),
        None => format!("tehas: the adapter's app is not installed on {repo}; install the app on it"),
    }
}

/// A file's text, without the newlines that end it.
fn text(file: &Path) -> Option<String> {
    let read = fs::read_to_string(file).ok()?;
    Some(read.trim_end_matches('\n').to_string())
}

/// Beside a narrowed token made on a read-only instance. A token kept without
/// it may write, so a read-only instance does not hand it on.
const READ_ONLY_MARK: &str = "token.read-only";

/// Beside a narrowed token minted through the upstream. A token kept without
/// it was minted by the App: neither path hands out the other's token.
const UPSTREAM_MARK: &str = "token.upstream";

/// Beside a token the App minted in this process with the host's bare
/// ask, because no adapter host took the call: a token with every
/// permission the App's installation holds. One kept from before #5882
/// also reaches every repository the App is installed on.
/// Each hand-out of the kept token says so on standard error, for as
/// long as it is kept (tehas-app/tehas-factory#5638).
const WIDE_MARK: &str = "token.wide";

/// The line each hand-out of a kept token under [`WIDE_MARK`] says.
const WIDE_LINE: &str = "tehas: the kept token was minted by the adapter's app in this process when no adapter host took the call: it has every permission the app holds, until it ends";

/// Beside an upstream token, the time the mint was last refused. While that
/// time is within [`FAILED_WAIT`] of now no mint is asked again, the
/// renewer's next ask included: a failure costs each ask no round trip and
/// says its reason once.
const FAILED_FILE: &str = "mint.failed";

/// Beside [`FAILED_FILE`], the same time once more where that refusal said
/// the upstream is busy, so an ask held off by its minute hears busy too.
const BUSY_FILE: &str = "mint.busy";

/// The exit of `token_env` for a mint the process never reached: no
/// socket directory is known and nothing listens at the one named. Not
/// a refusal of a listening port, so no `mint.failed` came of it and no
/// later ask is held off by it. A setup run whose pin finds it records
/// the pin at the first update instead of stopping; every other caller
/// treats it as a failed mint.
pub(crate) const MINT_NO_HOST: u8 = 2;

/// What an ask of the mint port gives when no token came. Unreached is
/// the failure of never arriving at the host: the mint says its own
/// line, writes no `mint.failed`, and holds no later ask off.
enum Miss {
    /// The port was reached and refused, or the ask failed on its way
    /// there, or the refusal minute holds the ask off.
    Reached,
    /// The upstream answered this ask that it is busy
    /// ([`AskMiss::Busy`]): as `Reached`, told apart for the session's ask.
    Busy,
    /// The host was never reached: no socket directory known, or
    /// nothing listening at the one named.
    Unreached,
    /// The socket directory the mint reads its host from is set to what
    /// cannot name one: empty, or bytes that are no text. A settings
    /// stop naming the setting, not a host that may yet answer: no
    /// deferral and no refusal minute stand behind it.
    Settings,
}

/// The kept token of `dir` before the name rule: the instance's setting,
/// an expiry that lasts until `by`, and a token that is not empty. The
/// name beside the token is [`named`]'s question, so a caller can tell a
/// folder without a name from one that holds nothing.
fn kept_token(dir: &Path, by: i64, read_only: Option<bool>) -> Option<String> {
    if read_only.is_some_and(|on| on != dir.join(READ_ONLY_MARK).exists()) {
        return None;
    }
    let until = text(&dir.join("token.expires"))?;
    if until.is_empty() || until.len() > 12 || !until.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if until.parse::<i64>().ok()? < by {
        return None;
    }
    text(&dir.join("token")).filter(|token| !token.is_empty())
}

/// Whether `dir` holds a name the container's git signs with: a file at
/// the name with a word in it. An empty name file counts as none.
fn named(dir: &Path) -> bool {
    text(&dir.join("user")).is_some_and(|word| !word.is_empty())
}

/// The kept token, when it lasts until `by` and a name stands beside it.
/// `read_only` is the instance's setting for a narrowed token, None for
/// the app's own: a narrowed token is handed on only when it was made
/// under the same setting.
///
/// A folder that has a token but no name file answers for nothing until
/// [`complete_name`] completes it under the lock the mint already takes.
/// A container never starts at a folder without both files.
fn kept(dir: &Path, by: i64, read_only: Option<bool>) -> Option<String> {
    if !named(dir) {
        return None;
    }
    kept_token(dir, by, read_only)
}

/// The file beside the git keeps naming the App and the project the kept
/// token was minted for (tehas-app/tehas-factory#5560): a kept token of
/// another App, key or repository is judged stale and never rides the
/// factory's git.
const APP_KEPT: &str = "token.app";

/// Whether the kept folder was kept for exactly `ident`. Where no name is
/// asked for, every kept folder answers as before; where one is, a folder
/// without the name, or with another, answers for nothing and the mint
/// goes out afresh.
fn ident_agrees(dir: &Path, ident: Option<&str>) -> bool {
    match ident {
        None => true,
        Some(name) => text(&dir.join(APP_KEPT)).is_some_and(|word| word.trim() == name),
    }
}

/// The folder of the version before the name file: a good token with no
/// name beside it, or an empty one. The name is known on the host without
/// asking anybody, so under the lock the mint already takes it is written
/// beside the kept token as a new whole file put in place, its mode and
/// owner the token's, and the folder counts as kept with its own token:
/// no ask of the network goes out, and no start stops because the mint is
/// away for a minute after an upgrade. A token past its time is minted
/// anew as today. Ok(None) is nothing to complete; Err is the reason a
/// folder that cannot be written stops with.
fn complete_name(dir: &Path, by: i64, read_only: Option<bool>) -> Result<Option<String>, String> {
    if named(dir) {
        return Ok(None);
    }
    let Some(token) = kept_token(dir, by, read_only) else {
        return Ok(None);
    };
    let user_new = dir.join("user.new");
    let moved =
        write_new(&user_new, &mint_user()) && fs::rename(&user_new, dir.join("user")).is_ok();
    if !moved {
        let _ = fs::remove_file(&user_new);
        return Err(format!(
            "the name could not be kept beside the token in {}",
            dir.display()
        ));
    }
    Ok(Some(token))
}

/// The one word git signs a token with when no kit names another: what
/// the host's own credential helper of the update proof types too
/// ([`crate::update::push`]), the name the mint keeps as `user` beside
/// the token when the release's entry names no kit of its own, and the
/// same word the caller's kept token carries beside it
/// (`console/src/login_token.rs`), from this one constant.
pub const GIT_ACCESS_TOKEN: &str = "x-access-token";

/// The name the mint keeps as `user` beside the token: the word git sends
/// with the token. The release's vetted entry names a kit by `kit_sha256`;
/// the kit beside the component that answers to that hash and names a
/// `git_user` names the word, when the word can stand: an empty one, one
/// holding a colon, and one holding a control character are refused
/// before they are written. Without a kit's word the name is
/// [`GIT_ACCESS_TOKEN`], from the one constant the update proof's helper
/// types the same word with.
fn mint_user() -> String {
    named_kit_user().unwrap_or_else(|| GIT_ACCESS_TOKEN.to_string())
}

/// Whether a word may stand as the name git sends with the token: not
/// empty, no colon (a name is asked and answered as one word), no control
/// character (the helper line the name travels on is a single line).
fn nameable(word: &str) -> bool {
    !word.is_empty() && !word.contains(':') && !word.chars().any(|c| c.is_control())
}

/// The name of the kit the release names, when its kit names one. The
/// entry is read the light way: the pin through
/// [`tehas_core::features::AdapterPin::parse`] and the default entries
/// through [`tehas_core::plugin::vetted::parse_defaults`], and the
/// adapter's entry through [`tehas_core::plugin::vetted::default_adapter`]:
/// the heavy release-entry path is not asked. A pin that does not read,
/// entries that do not take, an entry naming no kit, bytes answering to
/// another hash than the entry's, a kit that does not read, a kit naming
/// no `git_user` and a kit naming a word that cannot stand as a name all
/// name no kit: such a word is refused before it is written anywhere
/// (tehas-app/tehas-factory#5087).
fn kit_user_of(defaults: &[u8], pin: &str, kit: &[u8]) -> Option<String> {
    use tehas_core::plugin::{kit::Kit, vetted};
    let pinned = tehas_core::features::AdapterPin::parse(pin).ok()?;
    let read = vetted::parse_defaults(defaults).ok()?;
    let one = vetted::default_adapter(&read, &pinned).ok()?;
    let hash = one.entry.kit_sha256.as_deref()?;
    if tehas_core::sum::sha256_hex(kit) != hash {
        return None;
    }
    Kit::parse(kit).ok()?.git_user.filter(|word| nameable(word))
}

/// The kit's name, read from the kit folder the pack laid beside the
/// component: the file is the host's, held to the entry's hash above.
fn named_kit_user() -> Option<String> {
    let kit = fs::read(home_dir("libexec/adapter/kit/kit.json")).ok()?;
    kit_user_of(
        crate::plugin::RELEASE_DEFAULTS.as_bytes(),
        crate::plugin::RELEASE_PIN,
        &kit,
    )
}

/// The token and expiry of GitHub's answer, when the expiry is still ahead.
fn exchanged(answer: &[u8], now: i64) -> Option<(String, i64)> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let token = answer["token"].as_str().filter(|t| !t.is_empty())?;
    let until = answer["expires_at"]
        .as_str()
        .and_then(time::from_iso_jq)
        .filter(|until| *until > now)?;
    Some((token.to_string(), until))
}

/// A new file, opened with `O_NOFOLLOW`: a symlink planted at the name
/// makes this fail instead of writing through the link.
fn write_new(file: &Path, line: &str) -> bool {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(file)
        .and_then(|mut f| writeln!(f, "{line}"))
        .is_ok()
}

/// One line kept as `dir/name`, mode 600, moved into place whole.
fn keep_line(dir: &Path, name: &str, line: &str) -> bool {
    let new = dir.join(format!("{name}.new"));
    let kept = fs::create_dir_all(dir).is_ok()
        && write_new(&new, line)
        && fs::rename(&new, dir.join(name)).is_ok();
    if !kept {
        let _ = fs::remove_file(&new);
    }
    kept
}

/// The time written at `file`, when the file is a plain file of its own:
/// `symlink_metadata` is read and never followed, the open carries
/// `O_NOFOLLOW` and `O_NONBLOCK` so nothing swapped in between can be
/// followed or can make this wait, and the read takes a few dozen bytes
/// at most: the minute is a line of digits. A link, a pipe or a
/// directory at the name, and anything that does not parse, give no
/// time.
fn failure_time(file: &Path) -> Option<i64> {
    fs::symlink_metadata(file)
        .ok()?
        .file_type()
        .is_file()
        .then_some(())?;
    let mut read = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(file)
        .ok()?;
    let mut buf = [0u8; 32];
    let got = read.read(&mut buf).unwrap_or(0);
    std::str::from_utf8(&buf[..got])
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()
}

/// Whether the minute of refusals kept in `dir` came of a busy upstream:
/// [`BUSY_FILE`] names the time of that very refusal, so one left of an
/// earlier refusal says nothing of a later one.
fn failed_busy(dir: &Path) -> bool {
    let at = failure_time(&dir.join(FAILED_FILE));
    at.is_some() && failure_time(&dir.join(BUSY_FILE)) == at
}

/// How the user id on record for the app's login stands.
#[derive(PartialEq)]
enum Pair {
    /// It is the app's.
    Stands,
    /// GitHub gives another id.
    Differs,
    /// The id could not be read or written.
    Unsettled,
}

/// The file beside `login` that names the app the login was kept for, one
/// line, `<app id> <login> <address of the code host's API>`. It answers for
/// its own login at its own address alone: a login written without it, by an
/// older version or by a setup, has no known app.
const LOGIN_APP: &str = "login.app";

fn app_line(app: &str, login: &str) -> String {
    format!("{app} {login} {}", api())
}

/// The id of the app that `login` was kept for in `dir`, where it is known.
fn app_of_login(dir: &Path, login: &str) -> Option<String> {
    let line = text(&dir.join(LOGIN_APP))?;
    let (id, _) = line.split_once(' ')?;
    (digits(id) && line == app_line(id, login)).then(|| id.to_string())
}

/// Whether `file` is gone, taken away here or not there.
fn gone(file: &Path) -> bool {
    match fs::remove_file(file) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// Keeps `login` as the app's login in `dir`, as a lookup would.
pub fn keep_login(dir: &Path, login: &str) -> bool {
    keep_line(dir, "login", login)
}

/// The first poll after a fresh install should know the bot before the
/// settings are loaded again.
fn adopt(login: &str) {
    for name in ["TEHAS_BOT_LOGIN", "TEHAS_MILLWRIGHT_LOGIN"] {
        if env::var_os(name).is_none_or(|v| v.is_empty()) {
            env::set_var(name, login);
        }
    }
}

/// The rest of this process acts under the app's new login where it held the
/// old one; a login set to another account stays.
fn renamed(old: &str, new: &str) {
    for name in ["TEHAS_BOT_LOGIN", "TEHAS_MILLWRIGHT_LOGIN"] {
        if env::var(name).is_ok_and(|v| v == old) {
            env::set_var(name, new);
        }
    }
}

/// Written beside the old one and moved over it: a reader sees the old token
/// or the new one, never half of one.
///
/// The name file goes first and the token after it, each a whole file moved
/// into place: a reader that finds a token always finds the name git sends
/// with it beside it, and never a token alone.
///
/// The read-only mark goes before a token that may write and comes after one
/// that may not, so a read-only reader between the steps finds no mark and
/// makes its own under the lock: it never sees the mark beside a token that
/// writes.
fn keep(dir: &Path, user: &str, token: &str, until: i64, read_only: Option<bool>) -> bool {
    let mark = dir.join(READ_ONLY_MARK);
    if read_only != Some(true) && fs::remove_file(&mark).is_err() && mark.exists() {
        return false;
    }
    let user_new = dir.join("user.new");
    let token_new = dir.join("token.new");
    let until_new = dir.join("token.expires.new");
    let kept = write_new(&user_new, user)
        && write_new(&token_new, token)
        && write_new(&until_new, &until.to_string())
        && fs::rename(&user_new, dir.join("user")).is_ok()
        && fs::rename(&token_new, dir.join("token")).is_ok()
        && fs::rename(&until_new, dir.join("token.expires")).is_ok()
        && (read_only != Some(true) || write_new(&mark, "1"));
    if !kept {
        let _ = fs::remove_file(&user_new);
        let _ = fs::remove_file(&token_new);
        let _ = fs::remove_file(&until_new);
    }
    kept
}

/// The lock of `lock`, waited for up to `wait`, held until the value drops.
fn wait_for(mut lock: File, wait: Duration) -> Option<Held> {
    let started = Instant::now();
    loop {
        match Held::try_take(lock) {
            Ok(held) => return Some(held),
            Err((TryLockError::WouldBlock, back)) if started.elapsed() < wait => {
                lock = back;
                sleep(Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

/// What the App is asked to mint with. The scope words of the credential
/// port name the asks the stamped path takes too; the cycle's and the
/// merge's scopes are refused at the narrowing, so a token of the token
/// command can never carry them (#5226). The tables of the scopes stand
/// beside the stamp, in the adapter API: the MCP server and the plugin
/// gate may take that crate and may not take this one, and a bound and a
/// mint must not read two tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Narrow {
    /// The App mint of a scope of the credential port.
    Scope(tehas_ports::Scope),
    /// The token the host's supervisor lends its own calls for a
    /// container: `stamp::lent`'s table, made by [`Narrowing::lend`]
    /// alone.
    Lend,
    /// The factory's own push (tehas-app/tehas-factory#5560): the
    /// repository's contents written, nothing else. The factory's git
    /// asks the token command for its row now, so only the laws mint
    /// with it.
    #[cfg(test)]
    Push,
}

/// Contents write alone: what the App mints the factory's push with.
#[cfg(test)]
const PUSH_WRITE: &[(&str, &str)] = &[("contents", "write")];

/// What a token is minted with: exactly one repository, `<owner>/<name>`,
/// and the permissions of one ask. Made only by `Narrowing::of`,
/// `Narrowing::lend` and `Narrowing::push`, and `App::mint` takes nothing
/// else: no ask can ask for more than one repository or a permission of
/// another ask. The host's own ask names no permission and GitHub then
/// gives what the installation holds, which the app's manifest and its
/// acceptance bound (#5118).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrowing {
    repo: String,
    ask: Narrow,
    read_only: bool,
}

impl Narrowing {
    /// The narrowing of `scope`'s token on `repo`; None when `repo` is
    /// not `<owner>/<name>` of letters, digits, `-`, `_` and `.`.
    pub fn of(repo: &str, scope: tehas_ports::Scope, read_only: bool) -> Option<Narrowing> {
        narrowing(repo, Narrow::Scope(scope), read_only)
    }

    /// The lend's narrowing on `repo`, with the same rule for the name as
    /// [`Narrowing::of`]: no scope word of a caller makes it.
    fn lend(repo: &str, read_only: bool) -> Option<Narrowing> {
        narrowing(repo, Narrow::Lend, read_only)
    }

    /// The push ask's narrowing on `repo`: contents write, nothing
    /// wider. With the same rule for the name as [`Narrowing::of`]. The
    /// push asks the token command now, so only the laws mint with it.
    #[cfg(test)]
    fn push(repo: &str) -> Option<Narrowing> {
        narrowing(repo, Narrow::Push, false)
    }

    /// The repository, `<owner>/<name>`: its installation is the one minted on.
    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// Whether this is the host's own ask, which names no permission: its
    /// token has every permission the installation holds.
    fn bare(&self) -> bool {
        self.ask == Narrow::Scope(tehas_ports::Scope::Full)
    }

    /// The JSON body of the mint: the repository's name alone in
    /// `repositories`, the ask's permissions in their order. Each string
    /// is written by serde_json, so no name can end its own.
    ///
    /// The host's own token names its repository and no permission, so
    /// GitHub answers it with the permissions the installation holds
    /// (#5118) on that repository alone (#5882).
    /// GitHub refuses a mint that names a permission the installation was
    /// never given, so an ask pinned to the table would leave an App made
    /// by the setup wizard with fewer permissions without any host token
    /// at all; the manifest, not the mint, is what bounds the host's
    /// token. The ask still travels as the `--data` argument of the mint,
    /// never on the standard input the curl config is read from.
    pub fn body(&self) -> String {
        let quote = |w: &str| Value::String(w.to_string()).to_string();
        let name = quote(self.repo.split_once('/').map_or("", |(_, name)| name));
        if self.bare() {
            return format!(r#"{{"repositories":[{name}]}}"#);
        }
        let pairs: &[(&str, &str)] = match self.ask {
            Narrow::Scope(scope) => tehas_adapter_api::stamp::permissions(scope, self.read_only),
            Narrow::Lend => tehas_adapter_api::stamp::lent(self.read_only),
            #[cfg(test)]
            Narrow::Push => PUSH_WRITE,
        };
        let permissions: Vec<String> = pairs
            .iter()
            .map(|(what, level)| format!("{}:{}", quote(what), quote(level)))
            .collect();
        format!(
            r#"{{"repositories":[{name}],"permissions":{{{}}}}}"#,
            permissions.join(",")
        )
    }

    /// The instance's read-only setting for a token that follows it (the
    /// cycle's, the session's and the lend's), kept as a mark beside it;
    /// None for one that does not.
    fn mark(&self) -> Option<bool> {
        matches!(
            self.ask,
            Narrow::Lend | Narrow::Scope(tehas_ports::Scope::Session | tehas_ports::Scope::Read)
        )
        .then_some(self.read_only)
    }
}

/// The narrowing of `ask`'s token on `repo`; None when `repo` is not
/// `<owner>/<name>` of letters, digits, `-`, `_` and `.`, and None for the
/// cycle's and the merge's scopes: a token of the token command asks one
/// scope of the table, and these two are never answered with a wider one
/// in silence (tehas-app/tehas-factory#5226). The cycle's mint through
/// the port carries its own scope word and never passes through here.
fn narrowing(repo: &str, ask: Narrow, read_only: bool) -> Option<Narrowing> {
    if matches!(
        ask,
        Narrow::Scope(tehas_ports::Scope::Cycle | tehas_ports::Scope::CycleMerge)
    ) {
        return None;
    }
    let (owner, name) = repo.split_once('/')?;
    let word = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    };
    (word(owner) && word(name)).then(|| Narrowing {
        repo: repo.to_string(),
        ask,
        read_only,
    })
}

/// The id GitHub names for the mint's repository: the answer's
/// `repositories[0].id`, the path the entry row of the mint takes the
/// project's id from. None when the answer names none.
fn minted_id(answer: &[u8]) -> Option<String> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let id = answer["repositories"].get(0)?.get("id")?;
    match id {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if digits(s) => Some(s.clone()),
        _ => None,
    }
}

/// The name GitHub gives the mint's repository: the answer's
/// `repositories[0].full_name`. None when the answer names none.
fn minted_name(answer: &[u8]) -> Option<String> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let name = answer["repositories"].get(0)?.get("full_name")?.as_str()?;
    Some(name.to_string())
}

/// [`App::mint_why`] with the app's JWT, in `seconds` at most and a refusal
/// not said.
fn mint_quiet(
    jwt: &str,
    installation: &str,
    narrowing: &Narrowing,
    seconds: &str,
) -> Result<Vec<u8>, Outcome> {
    let url = format!("{}/app/installations/{installation}/access_tokens", api());
    let body = narrowing.body();
    let flags = [
        "--max-time",
        seconds,
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "--data",
        &body,
    ];
    curl_why(jwt, &flags, &url)
}

/// The seconds each of a reader's two calls may take: an update asks for its
/// readers before its questions for the tags, which have ten.
const READER_LIMIT: &str = "5";

/// Whether the answer of a mint is for the repository `named` and no other,
/// and gives reading and nothing more.
fn reads_alone(answer: &[u8], named: &str) -> bool {
    let Ok(answer) = serde_json::from_slice::<Value>(answer) else {
        return false;
    };
    let one = match answer["repositories"].as_array().map(Vec::as_slice) {
        Some([one]) => one["full_name"].as_str(),
        _ => None,
    };
    // GitHub gives `metadata` with every token.
    let reads = |all: &serde_json::Map<String, Value>| {
        all.contains_key("contents")
            && all
                .iter()
                .all(|(what, level)| level == "read" && (what == "contents" || what == "metadata"))
    };
    one.is_some_and(|name| name.eq_ignore_ascii_case(named))
        && answer["permissions"].as_object().is_some_and(reads)
}

/// Why the app gives no token to read a repository with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoReader {
    /// The instance's tokens come from an upstream: it holds no app.
    Upstream,
    /// The app is not installed on it, or there is no such repository.
    NotInstalled,
    /// The answer was for another repository or gave more than reading.
    Dropped,
    Failed(&'static str),
}

/// A token of the app's that reads the files of `repo` alone, and the name
/// git sends with it.
pub(crate) fn reader_of(repo: &str) -> Result<(String, Secret), NoReader> {
    if names_upstream() {
        return Err(NoReader::Upstream);
    }
    Ok((mint_user(), App::loaded().reader_of(repo)?))
}

/// What a fresh mint is held to: the project on record of a home's state
/// store (#5226), or, for the release row, the release repository the
/// instance names, which is none of the instance's projects (#5622).
#[derive(Clone, Copy)]
enum HeldTo<'a> {
    /// The id on record of the state store of this home.
    Project(&'a Path),
    /// GitHub's answer names this repository.
    Repository(&'a str),
}

/// The words of a mint answered for another project: both ids, and the
/// two ways a name comes to answer another project's id (#5226).
pub(crate) fn made_again_words(id: &str, pin: &str) -> String {
    format!(
        "tehas: the token was minted for {id}, not for {pin} (the project was made again under its name, or the name moved)"
    )
}

/// The project's id on record of `home`, as the state store of the home
/// answers it: None where nothing pins, and the status whose reason was
/// already said on standard error where the store could not answer. A
/// store under the site limit lock answers 1; a pin that cannot be read
/// from the settings answers 78 with the settings word.
fn recorded_project(home: &Path) -> Result<Option<tehas_ports::ProjectId>, u8> {
    match tehas_core::call::project_pin(home) {
        Ok(pin) => Ok(pin),
        Err(line) if line.contains("busy") || line.contains("timeout") => {
            eprintln!("tehas: {line}");
            Err(1)
        }
        Err(line) => {
            eprintln!(
                "tehas: the project's id could not be read of the store (TEHAS_HOME): {line}"
            );
            Err(78)
        }
    }
}

/// Whether the mint is for the project on record (#5226): the id GitHub
/// answered for the token's repository against the id the state store of
/// `home` pins. A foreign id drops the token, with [`made_again_words`]
/// and 78. With no record on store nothing refuses: no record refuses
/// unless the caller records. The store's own answers come through
/// [`recorded_project`].
pub(crate) fn holds_the_recorded_project(home: &Path, id: &str) -> Result<(), u8> {
    if held_by_the_record(home, id)? {
        Ok(())
    } else {
        Err(78)
    }
}

/// Whether `id` is held by the record of `home`: true where it is the id
/// on record or nothing pins, false where another id stands (and
/// [`made_again_words`] were said), and the store's own status where it
/// could not answer, kept apart from another id.
fn held_by_the_record(home: &Path, id: &str) -> Result<bool, u8> {
    match recorded_project(home)? {
        None => Ok(true),
        Some(pin) if pin.as_str() == id => Ok(true),
        Some(pin) => {
            eprintln!("{}", made_again_words(id, pin.as_str()));
            Ok(false)
        }
    }
}

/// What the credential port of the adapter host gave the direct road for
/// one mint.
#[derive(PartialEq, Eq)]
enum PortMinted {
    /// No host took the call, or the host serves no credential port: the
    /// App's mint in this process answers, as before the port, or a kept
    /// wide token goes out as it stands. A host of 2.1 has no adapter host
    /// on the direct road at all. The words say why no host minted, for
    /// the caller to say with what it does instead; None where the ask has
    /// no scope of the port's and so no host was asked.
    Unreached(Option<String>),
    /// The token and its end, held to the scope, the project and the id
    /// on record.
    Token(String, i64),
    /// Refused or dropped: the exit status, its reason said.
    Failed(u8),
    /// The lend's mint refused in a way that can mean the installation
    /// lacks a permission of it: nothing said yet, for
    /// [`lend_refused`] to ask the installation what it holds.
    LendRefused(Outcome),
}

/// The words of a mint with the token left out.
impl std::fmt::Debug for PortMinted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PortMinted::Unreached(_) => f.write_str("Unreached"),
            PortMinted::Token(_, until) => f.debug_tuple("Token").field(until).finish(),
            PortMinted::Failed(rc) => f.debug_tuple("Failed").field(rc).finish(),
            PortMinted::LendRefused(why) => write!(f, "LendRefused({why:?})"),
        }
    }
}

/// The adapter host's credential port as the token command asks it: its
/// calls, and why no host took the last one where none did, as the
/// client itself saw it (tehas-app/tehas-factory#5226).
pub(crate) trait HostPort: tehas_ports::Credentials + Send {
    fn untaken(&self) -> Option<Untaken>;
    /// The words of the last call's connect where it failed for a cause
    /// other than nothing listening: a socket this user may not open, or
    /// a host that takes no more connections (tehas-app/tehas-factory
    /// #5638).
    fn unconnected(&self) -> Option<String>;
}

impl HostPort for tehas_adapter_api::credential::AdapterCredentials {
    fn untaken(&self) -> Option<Untaken> {
        tehas_adapter_api::credential::AdapterCredentials::untaken(self)
    }

    fn unconnected(&self) -> Option<String> {
        tehas_adapter_api::credential::AdapterCredentials::unconnected(self).map(str::to_string)
    }
}

/// The writes the adapter host's mint of the host's own token needs the
/// App to hold.
const HOST_WRITES: [&str; 3] = ["contents", "issues", "pull_requests"];

/// One line on standard error. The laws read back what was said.
fn tell(line: &str) {
    eprintln!("{line}");
    #[cfg(test)]
    TOLD.with(|told| told.borrow_mut().push(line.to_string()));
}

/// The line of a fallback: why no host minted, and that the App mints in
/// this process, with every permission where the ask names none.
fn tell_in_process(why: &str, narrowing: &Narrowing) {
    let more = if narrowing.bare() {
        ", with every permission it holds"
    } else {
        ""
    };
    let reach = format!("for {} alone{more}", narrowing.repo());
    tell(&format!(
        "tehas: {why}, so the adapter's app mints the token in this process {reach}"
    ));
}

/// The scope the port is asked for `narrowing`: its own, save that a
/// read-only instance's session token is the read scope, as its table is.
/// The lend is asked by the scope the host mints it for, and on a
/// read-only instance by the read scope too, never by the lend's.
fn port_scope(narrowing: &Narrowing) -> Option<tehas_ports::Scope> {
    match narrowing.ask {
        Narrow::Scope(tehas_ports::Scope::Session) if narrowing.read_only => {
            Some(tehas_ports::Scope::Read)
        }
        Narrow::Scope(scope) => Some(scope),
        Narrow::Lend if narrowing.read_only => Some(tehas_ports::Scope::Read),
        Narrow::Lend => Some(tehas_ports::Scope::CycleMerge),
        #[cfg(test)]
        Narrow::Push => None,
    }
}

/// Whether a failed mint's end can mean that the App lacks a write the
/// host's token needs: the host's refusal, or an answer it could not
/// read, where its row was never sent. A time out, a site the host could
/// not reach, a spent budget or a key the site will not take mean
/// something else, and the App is asked nothing after them
/// (tehas-app/tehas-factory#5638).
fn may_lack_writes(why: &Outcome) -> bool {
    matches!(
        why,
        Outcome::Refused(_) | Outcome::Forbidden | Outcome::Unread(_)
    )
}

/// The status of a lend's mint that ended with `why`, its reason said:
/// [`NOT_GRANTED`] only where the code host refused it and the App's
/// installation, read with the App's own credential, lacks a permission of
/// the lend; 1 for all else. A site can answer a limit as it answers a
/// refusal, so the refusal alone proves nothing: an installation
/// that holds all, or that cannot be read, ends 1, and no narrower token
/// is lent in its place.
///
/// [`NOT_GRANTED`]: tehas_core::token_ask::NOT_GRANTED
fn lend_refused(app: &App, narrowing: &Narrowing, why: &Outcome) -> u8 {
    let repo = narrowing.repo();
    let table = tehas_adapter_api::stamp::lent(narrowing.read_only);
    let answer = may_lack_writes(why)
        .then(|| app.jwt())
        .flatten()
        .and_then(|jwt| installation_answer(&jwt, repo))
        .filter(|answer| answer.permissions.is_some());
    let lacking = answer
        .as_ref()
        .map_or_else(Vec::new, |answer| lacking(answer, table));
    if lacking.is_empty() {
        tell(&format!(
            "tehas: no token to lend on {repo}: {}",
            why.line()
        ));
        return 1;
    }
    let names: Vec<String> = lacking
        .iter()
        .map(|(what, level, _)| format!("{what} {level}"))
        .collect();
    tell(&format!(
        "tehas: the installation of the adapter's app on {repo} lacks {}, so no token with it is lent",
        names.join(", ")
    ));
    tehas_core::token_ask::NOT_GRANTED
}

/// The App's installation on a repository, as the code host answers it.
#[derive(serde::Deserialize)]
struct Installation {
    id: Option<u64>,
    /// The level held of each permission, by its name.
    permissions: Option<std::collections::BTreeMap<String, String>>,
}

/// The code host's answer for the App's installation on `repo`, read with
/// the App's own credential; None where it could not be had.
fn installation_answer(jwt: &str, repo: &str) -> Option<Installation> {
    let answer = curl(jwt, &[], &installation_place(repo))?;
    serde_json::from_slice(&answer).ok()
}

/// The permissions of `table` the `installation` holds less of:
/// each by its name, the level asked and the level held.
fn lacking<'a>(
    installation: &'a Installation,
    table: &[(&'static str, &'static str)],
) -> Vec<(&'static str, &'static str, &'a str)> {
    let held = installation.permissions.as_ref();
    table
        .iter()
        .map(|&(what, level)| {
            let have = held
                .and_then(|p| p.get(what))
                .map_or("none", String::as_str);
            (what, level, have)
        })
        .filter(|(_, level, have)| level_rank(have) < level_rank(level))
        .collect()
}

/// The host's writes the App lacks, by the permissions the host's `app`
/// call answers; None where it answers none or the App holds them all.
fn missing_writes(creds: &mut dyn HostPort) -> Option<Vec<&'static str>> {
    let facts = creds.app().ok()?;
    let missing: Vec<&str> = HOST_WRITES
        .into_iter()
        .filter(|name| {
            !facts
                .grants
                .iter()
                .any(|(n, level)| n == name && matches!(level.as_str(), "write" | "admin"))
        })
        .collect();
    (!missing.is_empty()).then_some(missing)
}

/// One mint of `narrowing` on the credential port, held before anything
/// is kept or printed: the answer must be of the scope asked, for the
/// repository asked, a token in the charset with its end ahead and within
/// a day, and for the project's id on record of `pin_home`
/// (tehas-app/tehas-factory#5226). A token that fails one of them is
/// dropped. Only a call no host took, or one the host refused as a host
/// with no credential port, is unreached, its words left to the caller;
/// a host that took the call and failed ends it with its own line. No
/// line names the token.
fn held_mint(
    creds: &mut dyn HostPort,
    narrowing: &Narrowing,
    pin_home: &Path,
    now: i64,
) -> PortMinted {
    let Some(scope) = port_scope(narrowing) else {
        return PortMinted::Unreached(None);
    };
    let repo = narrowing.repo();
    let minted = match creds.mint(scope) {
        Ok(minted) => minted,
        Err(why) => {
            match creds.untaken() {
                Some(Untaken::NoConnection) => {
                    return PortMinted::Unreached(Some(
                        "no adapter host took the call on its socket".to_string(),
                    ));
                }
                Some(Untaken::NoPort) => {
                    return PortMinted::Unreached(Some(
                        "the adapter host does not serve the credential port".to_string(),
                    ));
                }
                None => {}
            }
            // A socket that stands and would not take the call is a host
            // that is there: its words end the command, and the App mints
            // nothing in this process.
            if let Some(down) = creds.unconnected() {
                tell(&format!("tehas: {down}: no token on {repo}"));
                return PortMinted::Failed(1);
            }
            if narrowing.ask == Narrow::Lend && may_lack_writes(&why) {
                return PortMinted::LendRefused(why);
            }
            if scope == tehas_ports::Scope::Full && may_lack_writes(&why) {
                if let Some(missing) = missing_writes(creds) {
                    tell(&format!(
                        "tehas: the adapter's app may not write {} on {repo}: the adapter host mints the host's token only for an app with contents, issues and pull_requests write",
                        missing.join(", ")
                    ));
                    return PortMinted::Failed(1);
                }
            }
            tell(&format!(
                "tehas: the adapter host gave no token on {repo}: {}",
                crate::setup::told(&why)
            ));
            return PortMinted::Failed(1);
        }
    };
    if minted.scope != scope {
        tell("tehas: the adapter host answered a token of another scope: it is kept by no hand");
        return PortMinted::Failed(1);
    }
    if !minted.project.as_str().eq_ignore_ascii_case(repo) {
        tell(&format!(
            "tehas: the adapter host answered a token for {}, not for {repo}: it is kept by no hand",
            minted.project.as_str()
        ));
        return PortMinted::Failed(78);
    }
    let token = minted.token.secret.expose();
    let until = minted.token.until.secs();
    let ahead = until > now
        && now
            .checked_add(MAX_ANSWER_AHEAD)
            .is_some_and(|cap| until <= cap);
    if !is_token(token) || !ahead {
        tell("tehas: the adapter host's answer held no token with its end ahead");
        return PortMinted::Failed(1);
    }
    if let Err(rc) = holds_the_recorded_project(pin_home, minted.id.as_str()) {
        return PortMinted::Failed(rc);
    }
    PortMinted::Token(token.to_string(), until)
}

/// The opener a law sets in place of the adapter host's port.
#[cfg(test)]
type LawPort = Box<dyn Fn() -> Box<dyn HostPort>>;

#[cfg(test)]
thread_local! {
    static LAW_PORT: std::cell::RefCell<Option<LawPort>> = const { std::cell::RefCell::new(None) };
    static TOLD: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) fn set_law_port(open: impl Fn() -> Box<dyn HostPort> + 'static) {
    LAW_PORT.with(|slot| *slot.borrow_mut() = Some(Box::new(open)));
}

#[cfg(test)]
pub(crate) fn clear_law_port() {
    LAW_PORT.with(|slot| *slot.borrow_mut() = None);
}

/// The lines [`tell`] said on this thread since the last take.
#[cfg(test)]
fn take_told() -> Vec<String> {
    TOLD.with(|told| std::mem::take(&mut *told.borrow_mut()))
}

/// The credential port of the adapter host on the cycle's socket, with
/// the App as its holder: the host asks it for the assertion inside the
/// call alone. `Ok(Err(why))` where no host is asked: no socket directory
/// named, or the release's list of hosts unread. A directory named but
/// empty, or no text, is a wrong setting: 78.
fn the_hosts_port(app: &App) -> Result<Result<Box<dyn HostPort>, String>, u8> {
    #[cfg(test)]
    {
        if let Some(port) = LAW_PORT.with(|slot| slot.borrow().as_ref().map(|open| open())) {
            return Ok(Ok(port));
        }
    }
    let dir = match operator::sock_dir(&env_lookup) {
        Ok(dir) => dir,
        Err(_) if env_lookup(operator::SOCK_DIR).is_none() => {
            return Ok(Err(format!(
                "{} is not set: no adapter host is asked",
                operator::SOCK_DIR
            )));
        }
        Err(down) => {
            eprintln!("tehas: {}", down.why);
            return Err(tehas_core::exit::SETTINGS);
        }
    };
    let keys = match tehas_core::features::release_entry_hosts() {
        Ok(hosts) => tehas_adapter_api::direct::direct(hosts, None),
        Err(why) => return Ok(Err(format!("{why}: no adapter host is asked"))),
    };
    let holder: std::sync::Arc<dyn tehas_ports::CredentialHolder> = std::sync::Arc::new(App {
        id: app.id.clone(),
        key: app.key.clone(),
    });
    Ok(Ok(Box::new(
        tehas_adapter_api::credential::AdapterCredentials::new(
            &dir,
            Socket::Cycle,
            keys,
            Some(holder),
        ),
    )))
}

/// The direct road's mint on the adapter host's credential port, held as
/// [`held_mint`] holds it.
fn port_mint(app: &App, narrowing: &Narrowing, pin_home: &Path) -> PortMinted {
    match the_hosts_port(app) {
        Ok(Ok(mut port)) => held_mint(port.as_mut(), narrowing, pin_home, time::now()),
        Ok(Err(why)) => PortMinted::Unreached(Some(why)),
        Err(rc) => PortMinted::Failed(rc),
    }
}

/// Whether the release row's mint is for the repository the instance names
/// (#5622): GitHub's answer names the repository the token was given, and
/// it must be `named`. Another name, or none, drops the token with 78.
fn holds_the_named_repository(answer: &[u8], named: &str) -> Result<(), u8> {
    match minted_name(answer) {
        Some(name) if name.eq_ignore_ascii_case(named) => Ok(()),
        Some(name) => {
            eprintln!("tehas: the code host answers the token for {name}, not for {named}");
            Err(78)
        }
        None => {
            eprintln!(
                "tehas: the code host's answer for the token of {named} named no repository: the token is kept by no hand"
            );
            Err(78)
        }
    }
}

/// A token with at least 10 minutes left, or the exit status whose reason
/// was already said on standard error: no key, the exchange failed or
/// answered no token, or the mint was not for the project on record.
///
/// `lookup` is where the app's installation and login are kept; the cycle's
/// token shares the app's, state/github, the files read keeps its own.
/// `pin_home` is the home whose state store holds the project's id: the id
/// is held at every fresh mint, never on a kept token's way out.
fn token(
    app: &App,
    dir: &Path,
    lookup: &Path,
    narrowing: &Narrowing,
    ident: Option<&str>,
    pin_home: &Path,
) -> Result<String, u8> {
    token_held(
        app,
        dir,
        lookup,
        narrowing,
        ident,
        HeldTo::Project(pin_home),
    )
}

/// [`token`], with the fresh mint held to `held`.
fn token_held(
    app: &App,
    dir: &Path,
    lookup: &Path,
    narrowing: &Narrowing,
    ident: Option<&str>,
    held: HeldTo<'_>,
) -> Result<String, u8> {
    let read_only = narrowing.mark();
    if narrowing.ask == Narrow::Lend && dir.is_dir() {
        // A kept token returns below without the folder being made: one
        // that was opened since is its owner's alone again first.
        if let Err(e) = token_folder(dir, narrowing) {
            eprintln!(
                "tehas: the app's token cannot be kept in {}: {e}",
                dir.display()
            );
            return Err(1);
        }
    }
    if ident_agrees(dir, ident) && !asks_past_the_wide(app, dir, held, read_only) {
        if let Some(token) = kept_told(dir, read_only) {
            return Ok(token);
        }
    }
    // Nothing is written before the lock is even asked for when neither
    // the App's key can be read nor a kept token stands to complete: a
    // check word on a bare host leaves its home untouched, as it did
    // before the name file (tehas-app/tehas-factory#5087).
    if !app.readable()
        && !dir.join(UPSTREAM_MARK).exists()
        && (!ident_agrees(dir, ident) || kept_token(dir, time::now() + LEFT, read_only).is_none())
    {
        return Err(1);
    }
    let lock = token_folder(dir, narrowing).and_then(|()| {
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(dir.join("lock"))
    });
    let lock = match lock {
        Ok(lock) => lock,
        Err(e) => {
            eprintln!(
                "tehas: the app's token cannot be kept in {}: {e}",
                dir.display()
            );
            return Err(1);
        }
    };
    let Some(_held) = wait_for(lock, LOCK_WAIT) else {
        eprintln!("tehas: another command is making the adapter token");
        return Err(1);
    };
    // Another command may have made one while this one waited. A kept
    // wide token goes out only once the adapter host was asked: where
    // one takes the call now, its token replaces the kept one
    // (tehas-app/tehas-factory#5697).
    let mut replaced = None;
    if ident_agrees(dir, ident) {
        if let (true, HeldTo::Project(pin_home)) =
            (asks_past_the_wide(app, dir, held, read_only), held)
        {
            match port_mint(app, narrowing, pin_home) {
                PortMinted::Token(token, until) => replaced = Some((token, until)),
                PortMinted::Failed(rc) => return Err(rc),
                PortMinted::LendRefused(why) => return Err(lend_refused(app, narrowing, &why)),
                PortMinted::Unreached(_) => {}
            }
        }
        if replaced.is_none() {
            if let Some(token) = kept_told(dir, read_only) {
                return Ok(token);
            }
        }
    }
    // The folder of the version before the name file, of this path: the
    // name is known on the host, so under this lock it is written beside
    // the kept token and the token answers with it, no ask of the network
    // going out. A folder marked as the upstream's is the upstream's to
    // complete, and a token past its time is minted anew as today. A
    // folder kept for another App or repository is none of these: the
    // mint goes out afresh and notes its own name.
    if replaced.is_none() && !dir.join(UPSTREAM_MARK).exists() && ident_agrees(dir, ident) {
        match complete_name(dir, time::now() + LEFT, read_only) {
            Ok(Some(token)) => return Ok(token),
            Ok(None) => {}
            Err(why) => {
                eprintln!("tehas: {why}");
                return Err(1);
            }
        }
    }
    // The App's key is needed only from here: the kept folder above and
    // the completion of the folder of before the name file answer with
    // the host's own knowledge, no ask of the network going out, so a
    // folder with a good token answers though the key cannot be read
    // (tehas-app/tehas-factory#5087).
    if !app.readable() {
        return Err(1);
    }
    // The adapter host's credential port mints first, the App its holder
    // (tehas-app/tehas-factory#5226). Only where no host takes the call
    // does the App mint in this process, as before the port: a host
    // updated from 2.1 may have no adapter host yet. The release row's
    // repository is none of the instance's projects, and the port mints
    // for the project alone: that row is minted by the App in this
    // process, held to the repository it names (#5622).
    // Only the host's bare ask minted by the App here is wide: every
    // other mint names its permissions.
    let in_process = || app_mint(app, lookup, narrowing, held);
    let ((token, until), wide) = match (replaced, held) {
        (Some(minted), _) => (minted, false),
        (None, HeldTo::Project(pin_home)) => match port_mint(app, narrowing, pin_home) {
            PortMinted::Token(token, until) => ((token, until), false),
            PortMinted::Failed(rc) => return Err(rc),
            PortMinted::LendRefused(why) => return Err(lend_refused(app, narrowing, &why)),
            PortMinted::Unreached(why) => {
                if let Some(why) = why {
                    tell_in_process(&why, narrowing);
                }
                (in_process()?, narrowing.bare())
            }
        },
        (None, HeldTo::Repository(_)) => (in_process()?, false),
    };
    // The token about to be kept is the App's. Only a kept token of the
    // other path goes before it, under the lock, with its expiry and
    // its mark: no reader on either path ever sees a token beside the
    // other path's mark, and a mark that will not go is a failure that
    // hands out no token. With no mark the old token stays where the
    // container reads it until keep() moves the new one over it, so a
    // renewal that cannot keep takes nothing away.
    let mark = dir.join(UPSTREAM_MARK);
    if fs::symlink_metadata(&mark).is_ok() {
        for name in ["token", "token.expires", APP_KEPT] {
            let _ = fs::remove_file(dir.join(name));
        }
        if fs::remove_file(&mark).is_err() && mark.exists() {
            eprintln!(
                "tehas: the upstream's mark would not come down in {}",
                dir.display()
            );
            return Err(1);
        }
    }
    // The git keeps name the App and the project their token is for.
    // Where the folder was kept for another, its old token and its old
    // end go FIRST, under this lock: a reader between the steps finds no
    // token at all under the new name, never an old token riding a name
    // it was never minted for (tehas-app/tehas-factory#5560). A removal
    // that will not come down for any other reason than its absence
    // ends the call with its line before the name goes: the new name is
    // never written over a token that stands. The note then goes before
    // the token, so a reader finds a name with no token and mints
    // afresh, never a whole pair half from each hand.
    if let Some(name) = ident {
        if !ident_agrees(dir, Some(name)) {
            for gone in ["token", "token.expires"] {
                if let Err(e) = fs::remove_file(dir.join(gone)) {
                    if e.kind() != io::ErrorKind::NotFound {
                        eprintln!(
                            "tehas: the old token of {} would not come down: {e}",
                            dir.display()
                        );
                        return Err(1);
                    }
                }
            }
        }
        if !keep_line(dir, APP_KEPT, name) {
            eprintln!(
                "tehas: the adapter's app the token is kept for could not be noted in {}",
                dir.display()
            );
            return Err(1);
        }
    }
    // The wide mark goes before a wide token and comes down after any
    // other: no reader finds a wide token without its mark.
    if wide && !keep_line(dir, WIDE_MARK, "1") {
        eprintln!(
            "tehas: the mark of a token minted with every permission could not be kept in {}",
            dir.display()
        );
        return Err(1);
    }
    if !keep(dir, &mint_user(), &token, until, read_only) {
        eprintln!(
            "tehas: the app's token could not be kept in {}",
            dir.display()
        );
        return Err(1);
    }
    if !wide {
        if let Err(e) = fs::remove_file(dir.join(WIDE_MARK)) {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!(
                    "tehas: the mark of a wide token would not come down in {}: {e}",
                    dir.display()
                );
            }
        }
    }
    if let Some(login) = app.login_now(lookup, &token) {
        adopt(&login);
    }
    Ok(token)
}

/// The folder a token of `narrowing` is kept in, made where it is not
/// there. The lend's is its owner's alone, at each ask: no container is
/// given it, and no other account of the host may list it.
fn token_folder(dir: &Path, narrowing: &Narrowing) -> io::Result<()> {
    if narrowing.ask != Narrow::Lend {
        return fs::create_dir_all(dir);
    }
    if let Some(above) = dir.parent() {
        fs::create_dir_all(above)?;
    }
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(why) if why.kind() != io::ErrorKind::AlreadyExists => return Err(why),
        _ => {}
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

/// The App's own mint in this process, for a direct road whose adapter
/// host takes no credential call: the installation looked up and kept in
/// `lookup`, the token minted, and the mint held to `held` before
/// anything is kept or printed: the project's id to the record of a
/// home, or the release row's answer to the repository it names (#5622).
fn app_mint(
    app: &App,
    lookup: &Path,
    narrowing: &Narrowing,
    held: HeldTo<'_>,
) -> Result<(String, i64), u8> {
    let repo = narrowing.repo();
    let had_one = lookup.join("installation").exists();
    let installation = app.installation_of(repo, lookup).map_err(Lookup::status)?;
    let refused = |why: Outcome| match narrowing.ask {
        Narrow::Lend => lend_refused(app, narrowing, &why),
        _ => 1,
    };
    let answer = match app.mint_why(&installation, narrowing) {
        Ok(answer) => answer,
        Err(_) if had_one => {
            // The kept installation may be an old one: look it up once more.
            let _ = fs::remove_file(lookup.join("installation"));
            let installation = app.installation_of(repo, lookup).map_err(Lookup::status)?;
            app.mint_why(&installation, narrowing).map_err(refused)?
        }
        Err(why) => return Err(refused(why)),
    };
    let Some((token, until)) = exchanged(&answer, time::now()) else {
        eprintln!("tehas: the code host's answer for the app's token held no token and expiry");
        return Err(1);
    };
    // The project's id is held at each mint: the answer names the id of
    // the repository the token is minted on, and it must be the id on
    // record. A foreign id drops the token before anything is kept; a
    // folder's kept token goes out unchecked, it was held at its mint.
    // Every ask names its repository, so the answer should too. One that
    // names none is judged by the ask that made it (#5226): the
    // narrowing with its permissions answers as the foreign
    // id does, kept by no hand; and the bare ask of a home whose record
    // stands reads the id of the repository with the token itself,
    // before any keep or print. The bare ask with nothing on record
    // goes on: no record refuses nothing. The release row's repository is
    // none of the instance's projects, so no record is asked of it: its
    // answer must name the release repository itself (#5622).
    match held {
        HeldTo::Repository(named) => holds_the_named_repository(&answer, named)?,
        HeldTo::Project(pin_home) => match minted_id(&answer) {
            Some(id) => holds_the_recorded_project(pin_home, &id)?,
            None if !narrowing.bare() => {
                eprintln!(
                    "tehas: the code host's answer for the narrowed mint named no repository: the token is kept by no hand"
                );
                return Err(78);
            }
            None if recorded_project(pin_home)?.is_some() => {
                let id = app.repository_of(&token, narrowing.repo()).ok_or_else(|| {
                    eprintln!(
                        "tehas: the code host named no repository for the token and would not answer the id of {}",
                        narrowing.repo()
                    );
                    1
                })?;
                holds_the_recorded_project(pin_home, &id)?;
            }
            None => {}
        },
    }
    Ok((token, until))
}

/// Whether a kept token of the project's would go out under
/// [`WIDE_MARK`] with the App's key at hand: such a token is handed out
/// only after one ask of the adapter host's credential port, whose
/// token replaces it where a host now takes the call
/// (tehas-app/tehas-factory#5697).
fn asks_past_the_wide(app: &App, dir: &Path, held: HeldTo<'_>, read_only: Option<bool>) -> bool {
    matches!(held, HeldTo::Project(_))
        && dir.join(WIDE_MARK).exists()
        && app.key_readable()
        && kept_direct(dir, time::now() + LEFT, read_only).is_some()
}

/// The kept token of the direct path with [`LEFT`] to spare, as
/// [`kept_direct`] gives it, and [`WIDE_LINE`] said at each hand-out of
/// a token kept under [`WIDE_MARK`].
fn kept_told(dir: &Path, read_only: Option<bool>) -> Option<String> {
    let token = kept_direct(dir, time::now() + LEFT, read_only)?;
    if dir.join(WIDE_MARK).exists() {
        tell(WIDE_LINE);
    }
    Some(token)
}

/// The kept token of the direct path: `kept`, and only while no upstream
/// mark stands beside it. A token minted through the upstream is never
/// handed out on the direct path.
fn kept_direct(dir: &Path, by: i64, read_only: Option<bool>) -> Option<String> {
    if dir.join(UPSTREAM_MARK).exists() {
        return None;
    }
    kept(dir, by, read_only)
}

/// What is said when the ask is one the App answers alone and an
/// upstream is named: with an upstream named the App is never asked, so
/// the ask mints nothing and reads no key. The line names the thing
/// asked under the shared `tehas:` prefix of [`refused_line`], never
/// the command: the asking command prints its own words beside it. Each
/// ask is worded for what it does: a mint says the App mints it alone,
/// and the check, which mints nothing and asks what the installation
/// holds, says it asks the App alone.
fn no_route(what: &str) -> u8 {
    let why = if what == "--check" {
        "it asks the adapter's app alone"
    } else {
        "the adapter's app mints it alone"
    };
    eprintln!(
        "tehas: {what} has no route through an upstream: {why}, and the adapter's app is asked on the direct path only"
    );
    78
}

/// Whether the settings name an upstream: the one reading the path is
/// chosen by, `stamp::names_upstream` reached through [`Stamped::of`].
/// A command that chooses between the App's token and the cycle's mint
/// asks this instead of reading the setting itself (#4421).
pub fn names_upstream() -> bool {
    names_upstream_with(&env_lookup)
}

/// `names_upstream` over the settings `lookup` gives, for a command that
/// holds its instance's settings in what it loaded: the path question
/// must be asked where the run decided everything else, of the same
/// lookup its mint and its read use (#4421).
pub(crate) fn names_upstream_with(lookup: &dyn Fn(&str) -> Option<String>) -> bool {
    UpstreamMint::of(lookup, law_resolve()).is_some()
}

/// The file `bootstrap.sh plugins` writes beside the credential file for
/// the login user, and the name it exports there: the adapter host's
/// socket directory, the same one the instance's units are given. env.sh
/// exports from it, and a command that did not start from a login shell
/// asks it for the name, so the person's commands find the mint port
/// where the host put it.
pub(crate) fn adapter_sock_file(home: &Path) -> PathBuf {
    kept::ADAPTER_SOCK.of_home(home)
}

/// The name under which the mint reads the adapter host's socket
/// directory, the one the file exports and the units carry.
pub(crate) const ADAPTER_SOCK_NAME: &str = operator::SOCK_DIR;

/// The socket directory the host wrote in the file: the first line of the
/// name; None where the file is not there, is no regular file, is longer
/// than the bound, or names the name nowhere. The file is opened once,
/// never through a link and never waiting on a pipe (`O_NOFOLLOW` and
/// `O_NONBLOCK`), and the kind of the file is read from the open handle
/// (fstat), so nothing swapped in between a check and the open can be
/// followed or can block this reader. A link, a pipe or any other kind
/// of file is refused with a line: reading through a link would hand out
/// whatever the link names. At most a page plus a byte is read, and a
/// file that reaches past the bound is refused with a line, never
/// handed out with its line cut off. A value in one pair of matching
/// double or single quotes is read without them, as env.sh sourcing the
/// file would.
pub(crate) fn adapter_sock_from_file() -> Option<String> {
    let home = env::var_os("HOME")?;
    let path = adapter_sock_file(Path::new(&home));
    // Open once: the handle says what the file is, and neither a link
    // nor a pipe swapped in before this open can mislead or delay it.
    let file = match File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
    {
        Ok(file) => file,
        // Silence where the file is not there: the mint says its own
        // line that no host answers. A link is refused, never followed;
        // so is a pipe with no writer, which `O_NONBLOCK` answers at
        // once.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => {
            eprintln!(
                "tehas: {} is no regular file: the adapter socket directory is read from the file bootstrap.sh wrote, never through a link or another kind of file",
                path.display()
            );
            return None;
        }
    };
    // The kind comes from the open handle: a directory at the name
    // opens but is no file to read, and nothing else can stand here.
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        eprintln!(
            "tehas: {} is no regular file: the adapter socket directory is read from the file bootstrap.sh wrote, never through a link or another kind of file",
            path.display()
        );
        return None;
    }
    // A page plus a byte: the file is one exported line, and a reader
    // that met a huge file must return rather than fill up.
    let mut text = String::new();
    std::io::Read::read_to_string(&mut (&file).take(4097), &mut text).ok()?;
    if text.len() >= 4097 {
        // Past the bound: the one line the host writes does not fit, so
        // no part of this file is handed out.
        eprintln!(
            "tehas: {} is longer than the one exported line the host writes: the adapter socket directory is refused, never read cut off",
            path.display()
        );
        return None;
    }
    let prefix = format!("{}=", tehas_adapter_api::operator::SOCK_DIR);
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(str::trim)
        .map(without_one_quote_pair)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// The value of the line with one pair of matching double or single
/// quotes taken off, as sourcing the file in a shell would.
fn without_one_quote_pair(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() >= 2
        && (bytes[0] == b'"' || bytes[0] == b'\'')
        && bytes[0] == bytes[bytes.len() - 1]
    {
        return &value[1..value.len() - 1];
    }
    value
}

/// Point this process at the adapter host's socket directory when its own
/// environment does not name one: the file is the host's word, so a name
/// already set stands, empty or not. Silence on a file that is not there:
/// the mint says its own line that no host answers.
pub(crate) fn give_the_process_the_adapter_socket() {
    if env::var_os(tehas_adapter_api::operator::SOCK_DIR).is_some() {
        return;
    }
    if let Some(dir) = adapter_sock_from_file() {
        env::set_var(tehas_adapter_api::operator::SOCK_DIR, dir);
    }
}

/// Forget a mint refusal, for the run that asks the mint again on its own
/// account once its units are up: a refusal an earlier ask of the same
/// run left must not hold that ask off. The refusal of a listening port
/// is written again when the port refuses again.
pub(crate) fn forget_the_mint_refusal(home: &Path) {
    let _ = fs::remove_file(
        Home::new(home.to_path_buf())
            .token_dir(TokenDir::Cycle)
            .join(FAILED_FILE),
    );
}

/// The line of a mint the upstream refused: the thing asked, the path
/// and the cause the host gave, with what to do for the two causes a
/// person mends on the App itself. Never the token.
fn refused_line(what: &str, why: &str) -> String {
    let mend = if why == Cause::NotInstalled.to_string() {
        "; install the upstream's app on the repository"
    } else if why == Cause::NotAllowed.to_string() {
        "; accept the permissions the upstream's app asks for on the repository"
    } else {
        ""
    };
    format!("tehas: the {what} was not minted through the upstream: {why}{mend}")
}

/// The settings as the mint reads them: the one upstream reader stays
/// `Stamped::of`, which decides the path by the setting alone. Read
/// lossily, as the load reads them: bytes that are no text carry
/// U+FFFD into `operator::sock_dir`, which refuses the name by its own
/// line. A strict read would answer None for them and let a wrong
/// setting be missed as "the operator gave no socket directory".
fn env_lookup(name: &str) -> Option<String> {
    env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

/// The cycle's and the session's mint on the upstream path (#4421 G2b):
/// a client of the credential port the adapter host serves on the
/// cycle's socket, as on the direct road (tehas-app/tehas-factory#5638).
/// Core asks, the host asks the upstream, and the end names the token,
/// its scope, and the project with its id, all held here before the
/// token is kept. The no flag ask of the host answers with this mint
/// too: it never yields more than the cycle's table. This path reads no
/// App key, signs no JWT and asks no App endpoint; a refusal is one line
/// naming the path and the cause the host gave in its own fixed words,
/// never the token. The scope asked is the session's, the cycle's
/// writable table, or the read scope on a read-only instance: the
/// host's table answers it, no bound is ever taken from a frame or a
/// file, and the choice between the two is the instance's read-only
/// setting alone.
struct UpstreamMint {
    /// The stamping lender of the cycle's socket: its existence is the
    /// path choice (none where the settings name no upstream), and it
    /// resolves the upstream's addresses per ask, as every stamped call
    /// does.
    keys: std::sync::Arc<Stamped>,
    /// The clock the kept token and the remembered failure count on.
    now: Clock,
}

/// How one ask of the upstream mint missed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AskMiss {
    /// The socket took no connection: no host reached.
    Unreached,
    /// The host refused, or its answer was dropped: the refusal minute
    /// holds the next ask off.
    Refused,
    /// As `Refused`, with the host's cause that the upstream is busy.
    Busy,
    /// The token came, but the state store could not answer the
    /// project's id on record: it is dropped, and no minute is written,
    /// for the store's trouble is no refusal of the mint.
    Store,
}

/// The resolver of the upstream's name, as `Stamped::of` takes it.
type Resolve = std::sync::Arc<dyn Fn(&str) -> Vec<IpAddr> + Send + Sync>;

// The law's resolver: a law of `upstream_tests` sets one so no test
// asks the system's resolver. The command always runs with None, which
// resolves as every stamped call does.
#[cfg(test)]
thread_local! {
    static LAW_RESOLVE: std::sync::Mutex<Option<Resolve>> =
        const { std::sync::Mutex::new(None) };
}

/// The resolver a new mint reads: a law's fake where one is set, else
/// the system's.
pub(crate) fn law_resolve() -> Option<Resolve> {
    #[cfg(test)]
    {
        LAW_RESOLVE.with(|slot| slot.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    #[cfg(not(test))]
    {
        None
    }
}

#[cfg(test)]
pub(crate) fn set_law_resolver(f: impl Fn(&str) -> Vec<IpAddr> + Send + Sync + 'static) {
    LAW_RESOLVE.with(|slot| {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(f))
    });
}

#[cfg(test)]
pub(crate) fn clear_law_resolver() {
    LAW_RESOLVE.with(|slot| *slot.lock().unwrap_or_else(|e| e.into_inner()) = None);
}

/// The direct road mints the factory's git tokens from the App: without
/// its name the clone, the read and the push sign nothing, while with an
/// upstream named the host's cycle mint signs them and no App is asked.
/// The setting's name when a run that would make something must stop for
/// it, None when it may go on (tehas-app/tehas-factory#5560).
pub fn the_direct_road_app_setting() -> Option<&'static str> {
    let named = |k: &str| std::env::var(k).is_ok_and(|v| !v.trim().is_empty());
    let upstream = tehas_core::settings::load::names_upstream(
        &std::env::var("TEHAS_ADAPTER_UPSTREAM").unwrap_or_default(),
    );
    (!upstream && !named("TEHAS_ADAPTER_APP_ID")).then_some("TEHAS_ADAPTER_APP_ID")
}

impl UpstreamMint {
    /// The mint over the settings `lookup` gives: None on the direct
    /// path. `resolve` is the resolver of the upstream's name: None for
    /// the system's, Some for a law's fake, which sees no real DNS.
    fn of(
        lookup: &dyn Fn(&str) -> Option<String>,
        resolve: Option<Resolve>,
    ) -> Option<UpstreamMint> {
        let keys = Stamped::of(Socket::Cycle, lookup, resolve)?;
        Some(UpstreamMint {
            keys: std::sync::Arc::new(keys),
            now: Box::new(time::now),
        })
    }

    /// The token of a cycle or a session, kept in `dir` under the
    /// upstream mark: the kept one while it has [`LEFT`] seconds left
    /// under the instance's read-only setting, else one mint, asked
    /// once. `Err` names how the mint was missed: a host never reached
    /// is [`Miss::Unreached`], and it writes no `mint.failed`. One line
    /// on standard error names `what`, the path and the cause, never
    /// the token.
    fn token(
        &self,
        dir: &Path,
        lookup: &dyn Fn(&str) -> Option<String>,
        read_only: bool,
        what: &str,
    ) -> Result<String, Miss> {
        // The settings stop comes before the kept token is handed out:
        // a token kept while the setting was right must not answer for
        // a run whose setting has gone wrong. An unset name stays as
        // today: no directory known is no settings fault, and the mint
        // says its own line that no host answers.
        if lookup(operator::SOCK_DIR).is_some() {
            if let Err(down) = operator::sock_dir(lookup) {
                eprintln!("tehas: {}", down.why);
                return Err(Miss::Settings);
            }
        }
        if let Some(token) = self.kept(dir, read_only) {
            return Ok(token);
        }
        let lock = fs::create_dir_all(dir).and_then(|()| {
            OpenOptions::new()
                .append(true)
                .create(true)
                .open(dir.join("lock"))
        });
        let lock = match lock {
            Ok(lock) => lock,
            Err(e) => {
                eprintln!(
                    "tehas: the upstream's token cannot be kept in {}: {e}",
                    dir.display()
                );
                return Err(Miss::Reached);
            }
        };
        let Some(_held) = wait_for(lock, LOCK_WAIT) else {
            eprintln!("tehas: another command is making the adapter token");
            return Err(Miss::Reached);
        };
        // Another command may have minted one while this one waited.
        if let Some(token) = self.kept(dir, read_only) {
            return Ok(token);
        }
        // The folder of the version before the name file, of this path:
        // the name is known on the host, so under this lock it is written
        // beside the kept token and the token answers with it, no ask of
        // the network going out and no start stopping because the mint is
        // away for a minute after an upgrade.
        if dir.join(UPSTREAM_MARK).exists() {
            match complete_name(dir, (self.now)() + LEFT, Some(read_only)) {
                Ok(Some(token)) => return Ok(token),
                Ok(None) => {}
                Err(why) => {
                    eprintln!("tehas: {why}");
                    return Err(Miss::Reached);
                }
            }
        }
        if self.recently_failed(dir) {
            eprintln!(
                "tehas: the {what} mint failed just now: none is asked again inside its minute"
            );
            return Err(if failed_busy(dir) {
                Miss::Busy
            } else {
                Miss::Reached
            });
        }
        // Only what could be handed out wrongly goes before the ask:
        // a token of the other path (no upstream mark beside it), or
        // one kept under the other read-only setting. A token of this
        // path stays where the container reads it until keep()
        // replaces it atomically on success, as on the direct path: a
        // renewal that fails must not take a still-valid token away.
        let other =
            !dir.join(UPSTREAM_MARK).exists() || dir.join(READ_ONLY_MARK).exists() != read_only;
        if other {
            for name in ["token", "token.expires", READ_ONLY_MARK, UPSTREAM_MARK] {
                let _ = fs::remove_file(dir.join(name));
            }
        }
        let sock = match operator::sock_dir(lookup) {
            Ok(sock) => sock,
            Err(down) => {
                if lookup(operator::SOCK_DIR).is_none() {
                    // No directory known is no refusal of a port: the
                    // minute of refusals stands open for the run whose
                    // host is up, and this one says so and misses.
                    eprintln!("tehas: the {what} has no host to ask: {}", down.why);
                    return Err(Miss::Unreached);
                }
                // Set but empty, or no text: the setting is wrong, no
                // host is missing. The line names the setting; the
                // caller stops, it defers nothing.
                eprintln!("tehas: {}", down.why);
                return Err(Miss::Settings);
            }
        };
        match self.ask(&sock, lookup, read_only) {
            Ok((token, until)) => {
                if !keep_line(dir, UPSTREAM_MARK, "1")
                    || !keep(dir, &mint_user(), &token, until, Some(read_only))
                {
                    eprintln!(
                        "tehas: the upstream's {what} could not be kept in {}",
                        dir.display()
                    );
                    return Err(Miss::Reached);
                }
                let _ = fs::remove_file(dir.join(FAILED_FILE));
                let _ = fs::remove_file(dir.join(BUSY_FILE));
                Ok(token)
            }
            Err((missed, why)) => {
                eprintln!("{}", refused_line(what, &why));
                match missed {
                    AskMiss::Refused => {
                        self.failed(dir);
                        Err(Miss::Reached)
                    }
                    AskMiss::Busy => {
                        self.failed(dir);
                        // Its minute is one of a busy upstream.
                        if let Some(at) = failure_time(&dir.join(FAILED_FILE)) {
                            let _ = keep_line(dir, BUSY_FILE, &at.to_string());
                        }
                        Err(Miss::Busy)
                    }
                    AskMiss::Store => Err(Miss::Reached),
                    AskMiss::Unreached => Err(Miss::Unreached),
                }
            }
        }
    }

    /// The kept token of this path alone: only a token kept under the
    /// upstream mark is handed out here.
    fn kept(&self, dir: &Path, read_only: bool) -> Option<String> {
        if !dir.join(UPSTREAM_MARK).exists() {
            return None;
        }
        kept(dir, (self.now)() + LEFT, Some(read_only))
    }

    /// The token 2.1 kept of this path in the folder `dir` had there. Its
    /// updater asked for [`LEFT`] before the download, so less is asked here:
    /// what the record itself takes.
    fn kept_by_2_1(&self, dir: &Path, read_only: bool) -> Option<String> {
        let row = tehas_core::carry::carried_new(dir.file_name()?.to_str()?)?;
        let old = dir.with_file_name(row.old);
        // 2.1 kept no name beside a token, so the name is not asked for.
        old.join(UPSTREAM_MARK)
            .exists()
            .then(|| kept_token(&old, (self.now)() + RECORD_LEFT, Some(read_only)))?
    }

    /// Whether the last refusal was within [`FAILED_WAIT`] of now. Only
    /// a time the clock has reached counts: a time ahead of it beyond
    /// [`CLOCK_SLACK`], and one that does not parse, are no recent
    /// failure, so no stored value can hold every mint off until a day
    /// the clock may never reach. Only a plain file at the name is read
    /// at all, and only its first bytes: see [`failure_time`]. The
    /// subtraction is checked: the greatest of all times overflows
    /// nothing.
    fn recently_failed(&self, dir: &Path) -> bool {
        let now = (self.now)();
        failure_time(&dir.join(FAILED_FILE)).is_some_and(|at| {
            now.checked_sub(at)
                .is_some_and(|age| (-CLOCK_SLACK..FAILED_WAIT).contains(&age))
        })
    }

    /// The time of a refusal, kept so that no ask inside the minute
    /// renews the question: not the next command, and not the renewer.
    /// Written to a temporary name and moved into place: a symlink
    /// planted at the name is replaced, never followed into its target.
    fn failed(&self, dir: &Path) {
        // Anything other than a plain file at the name would make the
        // move into place fail and the minute be lost, so it goes
        // first: a link or a pipe by remove_file, an empty directory
        // by remove_dir. A directory with contents stays, and is said
        // once on standard error.
        let at = dir.join(FAILED_FILE);
        if let Ok(meta) = fs::symlink_metadata(&at) {
            if !meta.file_type().is_file() {
                let gone = if meta.file_type().is_dir() {
                    fs::remove_dir(&at).is_ok()
                } else {
                    fs::remove_file(&at).is_ok()
                };
                if !gone && at.exists() {
                    eprintln!(
                        "tehas: the refusal minute could not replace what stands in {}",
                        dir.display()
                    );
                }
            }
        }
        let _ = keep_line(dir, FAILED_FILE, &(self.now)().to_string());
    }

    /// The one mint, asked of the credential port on the cycle's socket:
    /// the session's scope, or the read scope on a read-only instance, as
    /// [`port_scope`] gives it for a session, with a fresh request id and
    /// the addresses resolved for the upstream on this ask. The answer is
    /// held as the direct road holds the port's (tehas-app/tehas-factory
    /// #5638): of the scope asked, for `TEHAS_REPO` in any letter case, a
    /// token in the charset with its end ahead and within a day, and for
    /// the project's id on record of `TEHAS_HOME`. A token that fails one
    /// of them is dropped. `Err` says how the ask missed: a socket that
    /// took no connection is no host reached, and a store that could not
    /// answer the id on record refused nothing; neither writes a refusal
    /// minute.
    fn ask(
        &self,
        sock: &Path,
        lookup: &dyn Fn(&str) -> Option<String>,
        read_only: bool,
    ) -> Result<(String, i64), (AskMiss, String)> {
        let repo = lookup("TEHAS_REPO").unwrap_or_default();
        let scope = Narrowing::of(&repo, tehas_ports::Scope::Session, read_only)
            .as_ref()
            .and_then(port_scope)
            .ok_or_else(|| {
                (
                    AskMiss::Refused,
                    format!("TEHAS_REPO ({repo}) is not <owner>/<name>"),
                )
            })?;
        let keys: std::sync::Arc<dyn Lender> = self.keys.clone();
        let mut port =
            tehas_adapter_api::credential::AdapterCredentials::new(sock, Socket::Cycle, keys, None);
        let minted = match tehas_ports::Credentials::mint(&mut port, scope) {
            Ok(minted) => minted,
            Err(why) => {
                if let Some(down) = port.unconnected() {
                    return Err((AskMiss::Unreached, down.to_string()));
                }
                let busy = port.cause() == Some(Cause::Busy.to_string().as_str());
                return Err((
                    if busy {
                        AskMiss::Busy
                    } else {
                        AskMiss::Refused
                    },
                    port.cause()
                        .map(host_cause)
                        .unwrap_or_else(|| why.line().to_string()),
                ));
            }
        };
        // No word of the answer is said: a host's own text reaches no
        // line, as its cause does not.
        if minted.scope != scope {
            return Err((
                AskMiss::Refused,
                "its answer was a token of another scope".to_string(),
            ));
        }
        if !minted.project.as_str().eq_ignore_ascii_case(&repo) {
            return Err((
                AskMiss::Refused,
                format!("its answer was a token for another repository than {repo}"),
            ));
        }
        let token = minted.token.secret.expose();
        if !is_token(token) {
            return Err((AskMiss::Refused, "its answer held no token".to_string()));
        }
        let until = minted.token.until.secs();
        let now = (self.now)();
        if until <= now {
            return Err((
                AskMiss::Refused,
                "its answer held no expiry ahead".to_string(),
            ));
        }
        // Only an expiry no kept reader could ever read back is no
        // answer: GitHub sets its expiry at its own clock plus one hour,
        // so a factory clock some minutes behind sees a little more than
        // an hour left and is kept whole. A day ahead of this clock
        // bounds any real drift; further than that is unreadable.
        if !now
            .checked_add(MAX_ANSWER_AHEAD)
            .is_some_and(|cap| until <= cap)
        {
            return Err((
                AskMiss::Refused,
                "its answer held an expiry no reader could keep".to_string(),
            ));
        }
        // The project's id is held at each mint, as on the direct road:
        // its own line says why where it is not the id on record. A store
        // that could not answer the record said its own line: that is no
        // answer for another project, and it holds no mint off.
        let home = PathBuf::from(lookup("TEHAS_HOME").unwrap_or_default());
        match held_by_the_record(&home, minted.id.as_str()) {
            Ok(true) => {}
            Ok(false) => {
                return Err((
                    AskMiss::Refused,
                    "its answer was not held to the project's id on record".to_string(),
                ));
            }
            Err(_) => {
                return Err((
                    AskMiss::Store,
                    "the project's id on record could not be read: its answer is kept nowhere"
                        .to_string(),
                ));
            }
        }
        Ok((token.to_string(), until))
    }
}

/// The host's fixed vocabulary for an upstream refusal: the words
/// `wire::Cause` displays. A cause that rides an end must be one of
/// these whole; any other words a host (or what stands behind it) put
/// there print as [`UNKNOWN_CAUSE`], so no carriage return, no forged
/// line and no escape of a hostile host reaches the journal.
fn host_cause(cause: &str) -> String {
    const CAUSES: [Cause; 16] = [
        Cause::KeyMismatch,
        Cause::CertificateMissing,
        Cause::CertificateExpired,
        Cause::CertificateRefused,
        Cause::Down,
        Cause::NoAddress,
        Cause::Unformed,
        Cause::Destination,
        Cause::NotInstalled,
        Cause::NotAllowed,
        Cause::NotServed,
        Cause::Query,
        Cause::Busy,
        Cause::Supplier,
        Cause::MintFailed,
        Cause::Other,
    ];
    if CAUSES.iter().any(|c| c.to_string() == cause) {
        cause.to_string()
    } else {
        UNKNOWN_CAUSE.to_string()
    }
}

/// What an unknown cause prints as: one fixed word, never the raw text.
const UNKNOWN_CAUSE: &str = "the upstream refused the mint";

/// Whether a token text is in the charset the host itself answers
/// with (printable ASCII, no space): the same rule the mint's own
/// answer is held to, so no control byte, newline or NUL enters a kept
/// file, an environment or a printed line.
fn is_token(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Repositories asked for in one page of GET /installation/repositories.
const PER_PAGE: usize = 100;
/// Pages read before giving up: 10,000 repositories.
const MAX_PAGES: usize = 100;

/// What one page of the installation's repositories says about `repo`. An
/// unreadable body is its own kind: read as an empty page it would settle a
/// repository the token reaches as one it does not, and stop the pages.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// The page names the repository, with the id GitHub gives it of its
    /// own: the one setup records (#3437).
    Found(String),
    /// The page does not name it and no page follows.
    NotHere,
    /// The page is full and does not name it: the next page has to be read.
    NextPage,
    /// The body cannot be read: no answer, in either direction.
    Unreadable,
}

/// What one page of the installation's repositories says about `repo`. A
/// page that names it without the id it has of its own is unreadable too:
/// the id is what the read is for, and an answer missing a field every
/// repository has cannot be trusted in either direction.
fn reaches(answer: &[u8], repo: &str) -> Answer {
    let Ok(answer) = serde_json::from_slice::<Value>(answer) else {
        return Answer::Unreadable;
    };
    let Some(all) = answer["repositories"].as_array() else {
        return Answer::Unreadable;
    };
    if let Some(found) = all.iter().find(|r| r["full_name"] == repo) {
        return match found["id"].as_u64() {
            Some(id) => Answer::Found(id.to_string()),
            None => Answer::Unreadable,
        };
    }
    if all.len() < PER_PAGE {
        return Answer::NotHere;
    }
    Answer::NextPage
}

/// What the pages of one read answer together: the first page that speaks
/// wins, `Some(Some(id))` on Found with the repository's own id,
/// `Some(None)` on NotHere; None when a page is unreadable, when its call
/// failed, or when no page answers and the limit passes. Pure: the pages
/// come as already read.
fn listed(pages: impl Iterator<Item = Option<Answer>>) -> Option<Option<String>> {
    for page in pages {
        match page? {
            Answer::Found(id) => return Some(Some(id)),
            Answer::NotHere => return Some(None),
            Answer::NextPage => {}
            Answer::Unreadable => return None,
        }
    }
    None
}

/// The pages of one read with the API base from the settings `lookup`
/// gives.
fn pages_with<'a>(
    lookup: &'a dyn Fn(&str) -> Option<String>,
    token: &'a str,
    repo: &'a str,
) -> impl Iterator<Item = Option<Answer>> + 'a {
    (1..=MAX_PAGES).map(move |page| {
        let url = format!(
            "{}/installation/repositories?per_page={PER_PAGE}&page={page}",
            api_with(lookup)
        );
        curl(token, &[], &url).map(|body| reaches(&body, repo))
    })
}

/// The id GitHub gives `repo` of its own, from the token's installation's
/// repository list, kept for the pin of every write (#3437, `store
/// project-pin`): Some where a page lists the repository with its id, None
/// where no page lists it, Err's line when no page answers.
pub fn repository_id(token: &str, repo: &str) -> Result<Option<String>, String> {
    repository_id_with(&env_lookup, token, repo)
}

/// `repository_id` with the API base from the settings `lookup` gives,
/// beside a token the same lookup minted: the read of GitHub goes to the
/// base the run loaded, never to the one its process happens to hold.
pub(crate) fn repository_id_with(
    lookup: &dyn Fn(&str) -> Option<String>,
    token: &str,
    repo: &str,
) -> Result<Option<String>, String> {
    listed(pages_with(lookup, token, repo))
        .ok_or_else(|| "the token could not list its repositories".to_string())
}

/// The rank of a permission level, for the check's comparison: a level
/// covers the ones below it, and only `admin` covers `admin`.
fn level_rank(level: &str) -> u8 {
    match level {
        "read" => 1,
        "write" => 2,
        "admin" => 3,
        _ => 0,
    }
}

/// What `--check` answers, minting nothing (#5226): the account, whether
/// the app is installed here, and which permissions of the mint row the
/// installation lacks. The read of GitHub goes out under the App's own
/// credential, never under a minted token; a mint would answer the
/// check's question with a secret the check has no need of. Beside these
/// answers the check says the adapter host's unit of the instance when it
/// is missing, and a check that passed then ends 78: the step of root is
/// owed, as it is for `tehas setup` (#5605). So does a check that finds a
/// protection of a plugin unit not in force on its running process.
fn check(app: &App, lookup: &Path, repo: &str) -> u8 {
    let table = tehas_adapter_api::stamp::permissions(tehas_ports::Scope::Session, read_only::on());
    check_of(app, lookup, repo, table)
}

/// [`check`], the installation compared against `table`.
fn check_of(app: &App, lookup: &Path, repo: &str, table: &[(&'static str, &'static str)]) -> u8 {
    let status = installation_check(app, lookup, repo, table);
    let mut owed = false;
    if let Some(lines) = owed_adapter_unit() {
        lines.iter().for_each(|line| say(line));
        owed = true;
    }
    if say_the_fences() {
        // setup reads this line: said only where the answers passed, so a
        // settings fault beside it stays one.
        if status == 0 {
            say(FENCES_OWED_WORDS);
        }
        owed = true;
    }
    if owed && status == 0 {
        78
    } else {
        status
    }
}

/// Says what the running processes of the instance's plugin units have of
/// their protections, and whether one waits for a cure: see
/// [`fence_lines`].
fn say_the_fences() -> bool {
    say_the_fences_of(Path::new("systemctl"), Path::new(fences::PROC))
}

/// [`say_the_fences`] with the reader of systemd and the kernel's tree given.
fn say_the_fences_of(systemd: &Path, proc: &Path) -> bool {
    let Some(instance) = env::var_os("TEHAS_INSTANCE_DIR").filter(|v| !v.is_empty()) else {
        return false;
    };
    let etc = unit::bootstrap_etc();
    let looks = fences::looks(
        &unit::records_dir(&etc),
        Path::new(&instance),
        systemd,
        proc,
    );
    let (lines, owed) = fence_lines(&looks, features::on("plugins"), fences::in_container());
    lines.iter().for_each(|line| say(line));
    fewer_lines(&etc, Path::new(&instance))
        .iter()
        .for_each(|line| say(line));
    owed
}

/// A line for each unit that a container's refusal left with fewer of its
/// protections, with the file that says so. It changes no status: the
/// service runs with what the container gives.
fn fewer_lines(etc: &Path, instance: &Path) -> Vec<String> {
    unit::fewer_lines(&etc.join("systemd/system"), &unit::records_dir(etc), instance)
        .iter()
        .map(|(unit, drop_in)| {
            format!(
                "{unit}: this container refused the mounts of part of its protections, so {} has fewer of the unit's lines: {}, and root's step tries them all again; this changes no status",
                drop_in.display(),
                fences::NESTING
            )
        })
        .collect()
}

/// The lines for what was seen, and whether one waits for a cure. A unit
/// that waits for root's step has it under the lines, once; one that the
/// host does not give what its unit names has the ways out, which on a
/// `container` is to allow nesting. What was not
/// seen is a line, which is no fault and no proof either, and so is what
/// the mounts do not show.
fn fence_lines(looks: &[Look], plugins: bool, container: bool) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut said = Vec::new();
    for Look { unit, seen, mounts } in looks {
        match seen {
            Seen::Held => {}
            Seen::Missing { names, named } => {
                let names = names.join(" and ");
                lines.push(match named {
                    false => format!("{unit}: its running process is without {names}, which the unit names"),
                    true => format!(
                        "{unit}: its running process is without {names}, though systemd has it for the unit: the process is older than that, or the host does not give it. One restart of {unit} tells which; where it stays so, {}",
                        fences::ways_out(plugins, container)
                    ),
                });
            }
            Seen::Stopped { .. } if !plugins => said.push(format!(
                "{unit}: it ended at its start, as its protections are not in force; plugins are off, so nothing waits for it"
            )),
            Seen::Stopped { named: false } => lines.push(format!(
                "{unit}: it ended at its start, as its protections are not in force, so no plugin runs"
            )),
            Seen::Stopped { named: true } => lines.push(format!(
                "{unit}: it ended at its start, as this host does not give it the protections its unit names, so no plugin runs: {}. journalctl -u {unit} has its own line",
                fences::ways_out(plugins, container)
            )),
            Seen::Refused => lines.push(format!(
                "{unit}: it is down with status 226, as this host refused the mounts its unit names, and a factory does no work without it. {}",
                match container {
                    true => format!("Root's step starts it with the lines a container takes; journalctl -u {unit} says what was refused"),
                    false => format!("This is no container, so root's step has no other lines for it: journalctl -u {unit} names the path that was refused. Put that right as root, then restart {unit}"),
                }
            )),
            Seen::NotRunning => said.push(format!(
                "{unit}: its protections were not seen, as it has no process"
            )),
            Seen::NoAnswer => said.push(format!(
                "{unit}: its protections were not seen: systemd or the process gave no answer; run this again"
            )),
        }
        match (seen, mounts) {
            (Seen::Held | Seen::Missing { .. }, None) => said.push(format!(
                "{unit}: its mounts did not read, so ProtectProc, ProtectKernelTunables and ProtectControlGroups were not seen; this changes no status"
            )),
            (_, Some(names)) if !names.is_empty() => said.push(format!(
                "{unit}: the mounts of its process do not show {}, which the unit names; this changes no status",
                names.join(" and ")
            )),
            _ => {}
        }
    }
    let cures: Vec<Cure> = looks
        .iter()
        .filter_map(|l| l.seen.cure(plugins, container))
        .collect();
    if cures.contains(&Cure::RootsStep) {
        lines.push(format!("Root's step:\n{}", plugins_step()));
    }
    lines.extend(said);
    (lines, !cures.is_empty())
}

/// The line the check says last where the token's answers all passed and a
/// protection of a plugin unit is why it ends 78: setup goes on past it.
pub(crate) const FENCES_OWED_WORDS: &str = "The answers on the app above passed; what is said of the plugin units is why this ends with 78";

/// The words that close the line the check says when the instance owes
/// the adapter host's unit: setup's step of the check reads its 78 as the
/// owed root step only where the check said them.
pub(crate) const UNIT_OWED_WORDS: &str = "the unit, the callers' drop ins and the person's socket file are what a plugins run writes for this account; until that run goes, no call of the factory reaches the adapter and the factory starts nothing";

/// The lines the check says beside its answers when the instance owes the
/// adapter host's unit, in the words every later line of this kind has
/// (install.sh's `plugin_units`, the update's own later line): None when
/// nothing is owed. Whether it is owed is decided by
/// `tehas_core::plugin::unit::adapter_unit_owed` alone, from `HOME`,
/// `TEHAS_HOME` (`~/tehas` where unset or empty, as setup reads it) and
/// `BOOTSTRAP_ETC`, as install.sh decides it. The command of root's step
/// is the one src/update/root.rs words for every line of this kind.
fn owed_adapter_unit() -> Option<Vec<String>> {
    let home = env::var_os("HOME").filter(|v| !v.is_empty())?;
    let instance = env::var_os("TEHAS_INSTANCE_DIR").filter(|v| !v.is_empty())?;
    let home = PathBuf::from(home);
    let tehas_home = tehas_home();
    let etc = unit::bootstrap_etc();
    let owed = unit::adapter_unit_owed(
        &unit::Bootstrap {
            home: &home,
            tehas_home: &tehas_home,
            etc: &etc,
        },
        Path::new(&instance),
    )?;
    let missing = match &owed {
        unit::AdapterOwed::Unit(path) => {
            format!("the adapter host's unit {} is missing", path.display())
        }
        unit::AdapterOwed::NoRecord(records) => format!(
            "no record under {} names this instance: the id of its adapter host's unit comes from there",
            records.display()
        ),
    };
    Some(vec![
        format!("{missing}: {UNIT_OWED_WORDS}"),
        format!("Root's step:\n{}", plugins_step()),
    ])
}

/// `TEHAS_HOME`, or `~/tehas` where it is unset or empty.
fn tehas_home() -> PathBuf {
    match env::var_os("TEHAS_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(env::var_os("HOME").unwrap_or_default()).join("tehas"),
    }
}

/// The command of root's step, the plugins part, for this account.
fn plugins_step() -> String {
    // The tree the step is worded for is the one the update takes: the
    // release in TEHAS_HOME's `current`, or the platform checkout of a host
    // that updates from git. TEHAS_HOME itself holds no git, VERSION or
    // COMMIT to name the version by.
    let host = crate::update::Host {
        home: tehas_home(),
        image: String::new(),
        from: env::var("TEHAS_UPDATE_FROM").unwrap_or_default(),
    };
    crate::update::root::plugins(
        &crate::update::release::running_tree(&host),
        &crate::account::name(),
        &|name| env::var(name).unwrap_or_default(),
    )
}

/// The answers of GitHub to `--check`, beside the unit line of `check`.
fn installation_check(
    app: &App,
    lookup: &Path,
    repo: &str,
    table: &[(&'static str, &'static str)],
) -> u8 {
    let login = app.login(lookup).unwrap_or_default();
    let installation = text(&lookup.join("installation"))
        .and_then(|t| t.split_once(' ').map(|(_, id)| id.to_string()))
        .unwrap_or_else(|| "unknown".to_string());
    say(&format!(
        "app {}, installation {installation}, acting as {login}",
        app.id
    ));
    if read_only::on() && app.id.is_empty() {
        // A read-only host writes nothing: the installation the check
        // compares writes against has nothing to compare. An App that
        // was never configured answers the check with one plain line
        // and nothing owed of it, so a host with reads alone passes the
        // setup step that runs it (#5226).
        say("read-only: the adapter's app mints the writes, and a read-only host asks it for none");
        return 0;
    }
    let Some(jwt) = app.jwt() else {
        return 1;
    };
    let Some(answer) = installation_answer(&jwt, repo) else {
        eprintln!("tehas adapter-token: the app's installation could not be looked up on {repo}");
        return 1;
    };
    if answer.id.is_none() {
        eprintln!(
            "tehas adapter-token: the app is not installed here on {repo}; install the app on it"
        );
        return 1;
    }
    say(&format!("installed here on {repo}"));
    let lacking = lacking(&answer, table);
    for (what, level, have) in &lacking {
        say(&format!(
            "lacking {what} {level}: the installation holds {have}"
        ));
    }
    u8::from(!lacking.is_empty())
}

/// What the arguments ask for. Said before the settings are loaded.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub check: bool,
    pub cycle: bool,
    pub session: bool,
    /// The token the host's supervisor lends its own calls for a
    /// container: asked by the supervisors alone.
    pub lend: bool,
    pub read: bool,
    /// The release row: the update's read of the instance's release
    /// repository, narrowed to that repository alone
    /// (tehas-app/tehas-factory#5622).
    pub release: bool,
}

impl Ask {
    /// How many of the flags that name a token were given: at most one.
    fn tokens(&self) -> usize {
        [self.cycle, self.session, self.lend, self.read, self.release]
            .iter()
            .filter(|on| **on)
            .count()
    }
}

/// The one line a leaving flag is answered with: what to use instead, said
/// before the 64. None is a word the command still takes (#5226).
fn leaving(word: &str) -> Option<&'static str> {
    Some(match word {
        "--access" => {
            "--access goes out: the gate's reads are --read, the reads scope on TEHAS_REPO"
        }
        "--login" => "--login goes out: --check prints the account",
        _ => return None,
    })
}

pub fn words(given: &[String]) -> Result<Ask, u8> {
    let mut ask = Ask::default();
    let given = match given {
        [word] if word.is_empty() => &[][..],
        _ => given,
    };
    for word in given {
        if let Some(line) = leaving(word) {
            eprintln!("tehasbot adapter-token: {line}");
            return Err(64);
        }
        let seen = match word.as_str() {
            "--check" => std::mem::replace(&mut ask.check, true),
            "--cycle" => std::mem::replace(&mut ask.cycle, true) || ask.tokens() > 1,
            "--session" => std::mem::replace(&mut ask.session, true) || ask.tokens() > 1,
            "--lend" => std::mem::replace(&mut ask.lend, true) || ask.tokens() > 1,
            "--read" => std::mem::replace(&mut ask.read, true) || ask.tokens() > 1,
            "--release" => std::mem::replace(&mut ask.release, true) || ask.tokens() > 1,
            _ => true,
        };
        if seen {
            eprintln!("{USAGE}");
            return Err(64);
        }
    }
    Ok(ask)
}

const NEEDS: [&str; 3] = ["TEHAS_HOME", "TEHAS_ADAPTER_APP_ID", "TEHAS_REPO"];

/// The settings an ask demands of the host. With an upstream named the
/// App is never asked and its names are not wanted. The check of a
/// read-only host asks what a host with reads alone has: `tehas setup`
/// runs it as a step, and an App with reads alone must pass its setup
/// (#5226). The check of a writing host still asks for the App, whose
/// installation it reports.
fn needs_for(upstream: bool, check: bool, read_only: bool) -> &'static [&'static str] {
    if upstream || (check && read_only) {
        &NEEDS_WITHOUT_APP
    } else {
        &NEEDS
    }
}

/// The environment names through which gh reads a person's own
/// credentials: a factory acting through the upstream gives gh none of
/// them, and a config directory of its own instead. Owned here so the
/// run's hygiene and `ids record` drop exactly the same names.
pub(crate) const GH_NAMES_OF_THE_PERSON: [&str; 7] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "TEHAS_GH_TOKEN",
    "GH_HOST",
    "GH_CONFIG_DIR",
];

/// A gh config directory of the factory's own under `home`, made empty
/// and readable only by the run, so gh reads no hosts file, no
/// git_protocol line and no stored token of the person's.
pub(crate) fn own_gh_config_dir(home: &Path) -> std::io::Result<PathBuf> {
    own_run_dir(&home.join("state/gh-config"))
}

/// A directory of the run's own at `dir`, made empty and readable only
/// by the run.
fn own_run_dir(dir: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    // A link at the name is refused, never followed: the reader would
    // read whatever the link names. A directory that stands there with
    // files in it (a stored token, a hosts file from a run under this
    // same name) goes out before the hand, so what is read is the run's
    // own.
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!(
                    "{} is a link: it must be a directory of the run's own",
                    dir.display()
                ),
            ))
        }
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(dir)?,
        Ok(_) => {}
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(why),
    }
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(dir.to_path_buf())
}

/// The HOME of the upstream run's git and gh children, and of the gh of
/// `tehas ids record`: a directory of the run's own under the home's
/// state, so no file of the person's home answers for them.
pub(crate) fn git_home(home: &Path) -> PathBuf {
    tehas_core::home::Home::new(home.to_path_buf())
        .state_dir()
        .join("git-home")
}

/// `git_home` made ready beside `own_gh_config_dir`, under the same
/// rules: a link is refused, no follow; a directory that holds files is
/// emptied.
pub(crate) fn own_git_home(home: &Path) -> std::io::Result<PathBuf> {
    own_run_dir(&git_home(home))
}

/// The settings the upstream path requires: the App ID, and with it the
/// key, is needed only where the App path is chosen (#4421 G2b).
const NEEDS_WITHOUT_APP: [&str; 2] = ["TEHAS_HOME", "TEHAS_REPO"];

fn kept_in(cycle: bool) -> PathBuf {
    let row = if cycle {
        tehas_core::token_ask::Row::Cycle
    } else {
        tehas_core::token_ask::Row::Host
    };
    token_dir(row.kept_dir())
}

/// The token `ask` names: its narrowing, the directory it is kept in and the
/// one its installation and login are looked up in. The table of the asks,
/// one law holds it (`one_table_laws_each_ask_its_scope_body_and_folder`):
/// `--cycle` mints with the session scope, and the cycle of a read-only
/// instance with the read scope; `--session` with session, `--lend` with
/// the lend's own narrowing, `--read` with read, `--release` with files on
/// `release` (TEHAS_RELEASE_REPO), and the bare ask with full. `repo` is
/// TEHAS_REPO. Pure: the caller reads the settings. Err is the line to say
/// when a repository is not `<owner>/<name>`.
fn chosen(
    ask: &Ask,
    repo: &str,
    release: &str,
    read_only: bool,
) -> Result<(Narrowing, TokenDir, TokenDir), String> {
    if ask.release {
        // The release row asks of the repository instance.env names, never
        // of the product's, and never of the built-in one: its releases are
        // public and read without an account (#5622). The token and the
        // installation and login it is minted on stand in the release
        // folder, apart from the host's own.
        let narrowing = Narrowing::of(release, tehas_ports::Scope::Files, false)
            .ok_or_else(|| format!("TEHAS_RELEASE_REPO ({release}) is not <owner>/<name>"))?;
        if release.eq_ignore_ascii_case(tehas_core::release::pinned_repo()) {
            return Err(
                "TEHAS_RELEASE_REPO names the repository built into tehas: its releases \
                 are read without an account"
                    .to_string(),
            );
        }
        return Ok((narrowing, TokenDir::Release, TokenDir::Release));
    }
    let (dir, narrowing) = if ask.read {
        (
            TokenDir::Access,
            Narrowing::of(repo, tehas_ports::Scope::Read, false),
        )
    } else if ask.session {
        (
            TokenDir::Session,
            Narrowing::of(repo, tehas_ports::Scope::Session, read_only),
        )
    } else if ask.lend {
        (TokenDir::Lend, Narrowing::lend(repo, read_only))
    } else if ask.cycle {
        (
            TokenDir::Cycle,
            if read_only {
                Narrowing::of(repo, tehas_ports::Scope::Read, true)
            } else {
                Narrowing::of(repo, tehas_ports::Scope::Session, false)
            },
        )
    } else {
        (
            TokenDir::App,
            Narrowing::of(repo, tehas_ports::Scope::Full, read_only),
        )
    };
    let narrowing =
        narrowing.ok_or_else(|| format!("TEHAS_REPO ({repo}) is not <owner>/<name>"))?;
    Ok((narrowing, dir, TokenDir::App))
}

/// The kept token's directory; `TokenDir::Session` holds a planning turn's or
/// a dev session's narrowed token.
fn token_dir(t: TokenDir) -> PathBuf {
    Home::new(PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default())).token_dir(t)
}

fn home_dir(dir: &str) -> PathBuf {
    PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default()).join(dir)
}

/// The one token path of a host command: a token with at least 10 minutes
/// left, for the command to put in its environment as GH_TOKEN. The error is
/// the exit status, the reason already said on standard error. With an
/// upstream named the ask is answered with the cycle's mint through the
/// port: the writable cycle table, or the read only table
/// when the instance is read only, from the one `permissions` table
/// source, kept in the cycle's own directory so the shim's ask and
/// `--cycle` share one token. It never yields more than the cycle's
/// table, and the App is never entered.
pub fn token_env() -> Result<String, u8> {
    token_env_with(&env_lookup)
}

/// The token a record of the ids is made with ([`crate::ids`]): `token_env`'s,
/// save on the first update from 2.1 with an upstream named. The adapter host
/// that runs then is 2.1's, which closes a connection on the frames of this
/// release, so no mint can be asked of it before this release is installed.
/// The updater of 2.1 asked it a moment ago and kept the answer, which is read
/// here and kept nowhere: it has the permissions of 2.1, and the carry takes
/// its folder away (src/update/carry.rs).
pub(crate) fn token_of_the_record() -> Result<String, u8> {
    UpstreamMint::of(&env_lookup, law_resolve())
        .and_then(|mint| mint.kept_by_2_1(&kept_in(true), read_only::on()))
        .map_or_else(token_env, Ok)
}

/// The host's whole token for the operator's direct connect, asked in this
/// process rather than by starting the console as its own child: the
/// command's answer, the kept token of the host row read beside it, and
/// the kept token's own end. Refused when the kept token is not the one
/// the command answered, or stands with no end to read: the holder lends
/// nothing its desk could not verify. The two rounds and their lines are
/// the one asker's of `tehas_core::token_ask::whole_token_with`, which the
/// child asker ends in too: a renewal turned by another mint between the
/// answer and the end is asked once more in the process as it is by the
/// child, and ends as no token there when the pair never fits.
pub fn host_whole_token() -> Result<tehas_ports::Token, String> {
    let dir = kept_in(false);
    tehas_core::token_ask::whole_token_with(
        &|| {
            token_env()
                .map(tehas_ports::Secret::new)
                .map_err(|_| "the token command gave no token".to_string())
        },
        &dir,
    )
}

/// `token_env` over the settings `lookup` gives: the one ask of a command
/// that holds its instance's settings in what it loaded and not in its own
/// process environment. A setup run decides the path from what the load
/// put into its vars, so its upstream ask must read every name it needs
/// from the same place: a read of the process would let the shell that
/// started the command choose the path, entering the App whenever the
/// shell names no upstream (#4421). With no upstream named in `lookup`
/// the ask is the App's, as ever: that branch reads the process
/// environment, not `lookup`, which is right for a command that exported
/// its settings and wrong for a setup run, whose caller therefore checks
/// the path in `lookup` alone and never hands the App branch a lookup.
pub(crate) fn token_env_with(lookup: &dyn Fn(&str) -> Option<String>) -> Result<String, u8> {
    if let Some(mint) = UpstreamMint::of(lookup, law_resolve()) {
        for name in NEEDS_WITHOUT_APP {
            if lookup(name)
                .unwrap_or_default()
                .trim_matches(' ')
                .is_empty()
            {
                let mut dir = lookup("TEHAS_INSTANCE_DIR").unwrap_or_default();
                if dir.is_empty() {
                    dir = "?".to_string();
                }
                eprintln!("tehas: {name} is not set (see {dir}/instance.env)");
                return Err(78);
            }
        }
        let repo = lookup("TEHAS_REPO").unwrap_or_default();
        let on = lookup("TEHAS_READ_ONLY").is_some_and(|v| v == "1");
        if Narrowing::of(&repo, tehas_ports::Scope::Session, on).is_none() {
            eprintln!("tehas: TEHAS_REPO ({repo}) is not <owner>/<name>");
            return Err(78);
        }
        let dir = Home::new(PathBuf::from(lookup("TEHAS_HOME").unwrap_or_default()))
            .token_dir(TokenDir::Cycle);
        return mint
            .token(&dir, lookup, on, "cycle token")
            .map_err(|miss| match miss {
                Miss::Unreached => MINT_NO_HOST,
                Miss::Reached | Miss::Busy => 1,
                Miss::Settings => tehas_core::exit::SETTINGS,
            });
    }
    settings::require(&NEEDS)?;
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    let Some(narrowing) = Narrowing::of(&repo, tehas_ports::Scope::Full, read_only::on()) else {
        eprintln!("tehas: TEHAS_REPO ({repo}) is not <owner>/<name>");
        return Err(78);
    };
    let home = PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default());
    token(
        &App::loaded(),
        &kept_in(false),
        &kept_in(false),
        &narrowing,
        None,
        &home,
    )
}

/// What a lender asks of the app: GitHub's whole answer for a token of the
/// narrowing, or None. The mint road stands for the laws alone now: the
/// factory's programs ask the token command.
#[cfg(test)]
type Mint = Box<dyn Fn(&Narrowing) -> Option<Vec<u8>> + Send + Sync>;

/// What a lender answers from: the App's mint, exchanged here from
/// GitHub's whole answer, or the token command's own answer, a token text
/// with its end, made whole by the ask.
enum Road {
    /// The App's mint, judged with its narrowing: built by the laws
    /// alone, as no program of the factory mints on it now.
    #[cfg(test)]
    Mint { narrowing: Narrowing, mint: Mint },
    /// The ask of the token command, over a closure that returns the
    /// token text with its end, or nothing.
    Minted(Box<dyn Fn() -> Option<(String, i64)> + Send + Sync>),
}

/// One caller's lender over one road: the token last had, held in memory
/// alone and lent again while it has at least 10 minutes left, so the
/// host's renewal, asked with less than nine minutes left, always gets a
/// new one. After a failed mint or a failed ask it lends nothing, and
/// asks nothing, for [`FAILED_WAIT`]. The lock is held only to read or
/// store what is kept, never across a mint: two lends that find no fresh
/// token may both ask, and the token that lasts longer is kept, whichever
/// answers last. A mint that fails leaves a kept token in place.
struct Minted {
    road: Road,
    now: Clock,
    kept: std::sync::Mutex<Kept>,
}

/// What a lender keeps: the token last minted, and when a mint last failed.
#[derive(Default)]
struct Kept {
    token: Option<tehas_ports::Token>,
    failed: Option<i64>,
}

/// Seconds a failed mint is remembered, so a GitHub that cannot be
/// reached, or an app not installed, costs each port call no round trip
/// and its reason is said once.
const FAILED_WAIT: i64 = 60;

/// Seconds of slack for a clock that steps: a kept refusal time ahead
/// of now by no more than this is still read as now, and one further
/// ahead is no recent failure at all.
const CLOCK_SLACK: i64 = 30;

/// How far ahead of this clock an answer's expiry may stand and still
/// be a token some reader could keep: GitHub sets it one hour past its
/// own clock, so a factory clock a little behind sees a little more. A
/// day bounds any real drift; an answer further ahead is refused as
/// unreadable.
const MAX_ANSWER_AHEAD: i64 = 86_400;

/// The lender's clock, in seconds since the epoch.
type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

impl Minted {
    /// The mint road's lender, built by the laws: the factory's
    /// programs ask the token command, none composes this road now.
    #[cfg(test)]
    fn new(narrowing: Narrowing, mint: Mint) -> Minted {
        Minted {
            road: Road::Mint { narrowing, mint },
            now: Box::new(time::now),
            kept: std::sync::Mutex::new(Kept::default()),
        }
    }

    /// The same lender over the ask road: the closure asks the token
    /// command and returns its answer whole, or nothing.
    fn asked(ask: Box<dyn Fn() -> Option<(String, i64)> + Send + Sync>) -> Minted {
        Minted {
            road: Road::Minted(ask),
            now: Box::new(time::now),
            kept: std::sync::Mutex::new(Kept::default()),
        }
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl tehas_adapter_api::site::Lender for Minted {
    fn lend(&self) -> Option<tehas_ports::Token> {
        {
            let now = (self.now)();
            let kept = self.kept();
            if let Some(t) = kept.token.as_ref().filter(|t| t.until.secs() >= now + LEFT) {
                return Some(t.clone());
            }
            if kept.failed.is_some_and(|at| now < at + FAILED_WAIT) {
                return None;
            }
        }
        let minted = match &self.road {
            #[cfg(test)]
            Road::Mint { narrowing, mint } => {
                mint(narrowing).and_then(|a| exchanged(&a, (self.now)()))
            }
            Road::Minted(ask) => ask(),
        };
        let mut kept = self.kept();
        let Some((token, until)) = minted else {
            kept.failed = Some((self.now)());
            return None;
        };
        let token = tehas_ports::Token::new(
            tehas_ports::Secret::new(&token),
            tehas_ports::At::new(until),
        );
        if kept.token.as_ref().is_none_or(|t| until > t.until.secs()) {
            kept.token = Some(token.clone());
        }
        kept.failed = None;
        Some(token)
    }
}

/// The plugin gate's lender, the one composition (spec 10.4): on the
/// upstream path the stamping lender, which stamps the gate's read bound
/// and the upstream's addresses, lends no token and asks no mint; on the
/// direct path the token command's read row, asked with `--read`; None
/// where the settings name no app, so nothing needs one. Both halves
/// read the settings `lookup` gives: the stamp's choice and the ask's
/// never come from two sources. The gate's program and the law below
/// call this one function, so the law runs the composition the gate
/// runs (tehas-app/tehas-factory#5237).
pub fn lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::PluginGate, lookup)
        .or_else(|| read_ask_lender(lookup))
}

/// The gate's lender over the token command's read row, built as a
/// [`Minted`] over an ask closure: the ask runs the home's own
/// `tehasbot adapter-token --read` through the one asker of the token
/// command, and its end is read from the expiry the command kept beside
/// the token in the access folder, apart from every other lender's. The
/// kept answer is lent again while it has [`LEFT`] seconds left, and a
/// failed ask is asked no again inside [`FAILED_WAIT`], so the gate
/// asks the command once a minute at most, not on every call of a port.
/// The command alone mints and keeps: no in-process mint road is
/// reached here. `None` where the settings name no app to ask for, so
/// nothing needs a lender; `None` from a lend when the command gives no
/// token.
pub fn read_ask_lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    let set = |name: &str| lookup(name).filter(|v| !v.is_empty());
    if NEEDS.iter().any(|name| set(name).is_none()) {
        return None;
    }
    let home = PathBuf::from(set("TEHAS_HOME")?);
    let dir = Home::new(home.clone()).token_dir(TokenDir::Access);
    let ask: Box<dyn Fn() -> Option<(String, i64)> + Send + Sync> = Box::new(move || {
        let token = tehas_core::token_ask::token_of_the_command(
            &tehas_core::token_ask::Program::Home(home.clone()),
            tehas_core::token_ask::Row::Read,
            None,
        )
        .ok()?;
        // The end is the command's kept answer, never a time made here:
        // a token whose end cannot be read is lent by no hand.
        let until = text(&dir.join("token.expires"))?.parse::<i64>().ok()?;
        Some((token.expose().to_string(), until))
    });
    Some(std::sync::Arc::new(Minted::asked(ask)))
}

/// The lender of the release reads of `TEHAS_RELEASE_REPO`, the one road
/// the update rides when the instance takes its releases from a private
/// repository of its own (tehas-app/tehas-factory#5622): the token
/// command's `--release` row, asked with the home's own asker, its end
/// read from the expiry the command kept beside the token in the release
/// folder. It lends the App's token for that repository alone: the host
/// sends it on the API's own host and nowhere else, it enters no argument
/// of a program and no kept file but the release token of mode 600, and a
/// refusal or a token past its end ends the read rather than ask it again
/// as nobody. [`ReleaseLender::first`] says which road the read takes.
///
/// None where the read goes out as nobody and needs no lender: with an
/// industry named, whose gateway mints its own repository alone so a
/// token for another has no route there; where the settings name no App
/// to ask one of; where `TEHAS_RELEASE_REPO` names no repository of its
/// own, reads wrong, or names the built-in one, which is public and asked
/// without an account. The built-in repository gets no token on any road.
pub fn release_ask_lender(lookup: &dyn Fn(&str) -> Option<String>) -> Option<ReleaseLender> {
    let set = |name: &str| lookup(name).filter(|v| !v.is_empty());
    if names_upstream_with(lookup) {
        return None;
    }
    if NEEDS.iter().any(|name| set(name).is_none()) {
        return None;
    }
    let named = set("TEHAS_RELEASE_REPO")?;
    if !tehas_core::release::repo_ok(&named) {
        return None;
    }
    if named.eq_ignore_ascii_case(tehas_core::release::pinned_repo()) {
        return None;
    }
    let home = PathBuf::from(set("TEHAS_HOME")?);
    let dir = Home::new(home.clone()).token_dir(TokenDir::Release);
    let refused: std::sync::Arc<std::sync::Mutex<Option<tehas_core::token_ask::Refused>>> =
        Default::default();
    let said = refused.clone();
    let ask: Box<dyn Fn() -> Option<(String, i64)> + Send + Sync> = Box::new(move || {
        let keep = |why: tehas_core::token_ask::Refused| {
            *said.lock().unwrap_or_else(|e| e.into_inner()) = Some(why)
        };
        let token = match tehas_core::token_ask::token_or_refused(
            &tehas_core::token_ask::Program::Home(home.clone()),
            tehas_core::token_ask::Row::Release,
            None,
        ) {
            Ok(token) => token,
            Err(why) => {
                keep(why);
                return None;
            }
        };
        // The end is the command's kept answer, never a time made here.
        let Some(until) = text(&dir.join("token.expires")).and_then(|t| t.parse::<i64>().ok())
        else {
            keep(tehas_core::token_ask::Refused::Failed(
                "the end of the release token the token command kept could not be read".to_string(),
            ));
            return None;
        };
        Some((token.expose().to_string(), until))
    });
    Some(ReleaseLender {
        lender: std::sync::Arc::new(Minted::asked(ask)),
        refused,
    })
}

/// The release read's lender before its first ask, with the token
/// command's last refusal beside it.
pub struct ReleaseLender {
    lender: std::sync::Arc<Minted>,
    refused: std::sync::Arc<std::sync::Mutex<Option<tehas_core::token_ask::Refused>>>,
}

impl ReleaseLender {
    /// The road of the release read, from the first ask of the token
    /// command (#5622): the lender where it gave a token; None where it
    /// said the App is not installed on the repository, and the read goes
    /// out as nobody; Err with the command's own line for any other
    /// failure, kept for [`release_token_failure`]: the read then goes
    /// out as nobody once, and the cause is said beside it.
    pub fn first(
        &self,
    ) -> Result<Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>>, String> {
        use tehas_adapter_api::site::Lender;
        if self.lender.lend().is_some() {
            return Ok(Some(self.lender.clone()));
        }
        let refused = self
            .refused
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        match refused {
            Some(tehas_core::token_ask::Refused::NotInstalled(_)) => Ok(None),
            // The release row's command never says a permission of the
            // lend is lacking or the upstream busy: here each is a failure
            // like another.
            Some(
                tehas_core::token_ask::Refused::NotGranted(why)
                | tehas_core::token_ask::Refused::Busy(why)
                | tehas_core::token_ask::Refused::Failed(why),
            ) => Err(failed(why)),
            None => Err(failed("the token command gave no token".to_string())),
        }
    }
}

/// The cause the release token of this run could not be had for, once a
/// lender's first ask failed for another cause than the App's absence.
static RELEASE_TOKEN_FAILED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// `why`, kept as the run's release token failure.
fn failed(why: String) -> String {
    *RELEASE_TOKEN_FAILED
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(why.clone());
    why
}

/// Why the release token of this run could not be had, where a lender's
/// first ask failed for another cause than the App's absence (#5622): the
/// release read then went out as nobody, and a refusal of that read names
/// this cause, not an App that is not installed.
pub fn release_token_failure() -> Option<String> {
    RELEASE_TOKEN_FAILED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

// The settle lives in the neutral module `crate::operator`. The
// re-export keeps this path working for the callers that repoint in
// their own units.
pub use crate::operator::{operator_site_in, operator_tickets};

pub fn main(given: &[String]) -> u8 {
    let ask = match words(given) {
        Ok(ask) => ask,
        Err(rc) => return rc,
    };
    // The path is chosen once, by the one reader of the upstream
    // setting: with an upstream named, --cycle, --session and the no
    // flag ask mint through the port, and every ask the App mints
    // alone refuses: never the App path with an upstream named.
    let mint = UpstreamMint::of(&env_lookup, law_resolve());
    if mint.is_some() {
        // With an upstream named the port answers --cycle, --session and
        // the no flag ask; the asks the App answers alone refuse: never
        // the App path with an upstream named.
        // --release is among them: the gateway mints its own repository
        // alone, so a token for another repository has no route there
        // (tehas-app/tehas-factory#5622).
        let what = if ask.check {
            "--check"
        } else if ask.lend {
            "--lend"
        } else if ask.read {
            "--read"
        } else if ask.release {
            "--release"
        } else {
            ""
        };
        if ask.check {
            // The units stand with an upstream too, and this asks the App
            // nothing.
            say_the_fences();
        }
        if !what.is_empty() {
            return no_route(what);
        }
    }
    let needs = needs_for(mint.is_some(), ask.check, read_only::on());
    if let Err(rc) = settings::require(needs) {
        return rc;
    }
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    let release = env::var("TEHAS_RELEASE_REPO").unwrap_or_default();
    let (narrowing, dir, lookup) = match chosen(&ask, &repo, &release, read_only::on()) {
        Ok(chosen) => chosen,
        Err(line) => {
            eprintln!("tehas adapter-token: {line}");
            return 78;
        }
    };
    let (dir, lookup) = (token_dir(dir), token_dir(lookup));
    if let Some(mint) = mint {
        // Only --cycle, --session and the no flag ask reach here; the
        // asks the App mints alone refused above. Their token is the
        // cycle's, kept in its own directory as the App path keeps it:
        // the no flag ask is answered as --cycle is, so the shim's ask
        // and the cycle's share one mint.
        let (what, dir) = if ask.session {
            ("session token", TokenDir::Session)
        } else {
            ("cycle token", TokenDir::Cycle)
        };
        let _ = narrowing;
        match mint.token(&token_dir(dir), &env_lookup, read_only::on(), what) {
            Ok(token) => {
                say(&token);
                return 0;
            }
            // Told apart on the session's row alone: a planning turn waits
            // the minute out and asks once more.
            Err(Miss::Busy) if ask.session => return tehas_core::token_ask::BUSY,
            Err(_) => return 1,
        }
    }
    let app = App::loaded();
    if ask.check {
        // The check asks the installation, not a token: it mints nothing.
        if ask.lend {
            let table = tehas_adapter_api::stamp::lent(read_only::on());
            return check_of(&app, &lookup, narrowing.repo(), table);
        }
        return check(&app, &lookup, narrowing.repo());
    }
    let home = PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default());
    // The release repository is none of the instance's projects: its mint
    // is held to the repository the instance names, not to the project on
    // record, whose id is TEHAS_REPO's (#5622).
    let held = if ask.release {
        HeldTo::Repository(&release)
    } else {
        HeldTo::Project(&home)
    };
    // The release token is kept with the App and the repository it was
    // asked for, and lent for no other: a change of TEHAS_RELEASE_REPO
    // asks a new one (tehas-app/tehas-factory#5647). GitHub reads a
    // name in any case of its letters.
    let kept_for = ask
        .release
        .then(|| format!("{} {}", app.id, release.to_ascii_lowercase()));
    let token = match token_held(&app, &dir, &lookup, &narrowing, kept_for.as_deref(), held) {
        Ok(token) => token,
        // The App not installed is told apart on the release row alone
        // (#5622): every other row answers 1 for it, as before.
        Err(rc) if rc == tehas_core::token_ask::NOT_INSTALLED && !ask.release => return 1,
        Err(rc) => return rc,
    };
    say(&token);
    0
}

/// Whether git asks for a credential: false for store and erase, which keep
/// and drop nothing here. Said before the settings are loaded.
pub fn credential_words(given: &[String]) -> Result<bool, u8> {
    match given {
        [op] if op == "get" => Ok(true),
        [op] if op == "store" || op == "erase" => Ok(false),
        _ => {
            eprintln!("{CREDENTIAL_USAGE}");
            Err(64)
        }
    }
}

/// Whether git's question is for `origin` and nothing else: https, that
/// host with its port, in any case of its letters as a person may have typed
/// it into a remote, and no path. `asked` is what git wrote, one
/// key=value line each; a key that is not read here passes in silence. A
/// second protocol or host with another value, and a line with no equals
/// sign, hold the answer.
fn asks_for(asked: &str, origin: &str) -> bool {
    let (mut protocol, mut host) = (None, None);
    for line in asked.split('\n').filter(|l| !l.is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            eprintln!("tehasbot git-credential: git asked with a line this helper cannot read");
            return false;
        };
        let held = match key {
            "protocol" => &mut protocol,
            "host" => &mut host,
            "path" if !value.is_empty() => return false,
            _ => continue,
        };
        if *held.get_or_insert(value) != value {
            return false;
        }
    }
    match (protocol, host) {
        (Some("https"), Some(host)) => origin
            .strip_prefix("https://")
            .is_some_and(|own| own.eq_ignore_ascii_case(host)),
        _ => false,
    }
}

/// What the helper prints for git's question: the name and the token for
/// `origin`, None for any other, whose ask makes no token. Err is the exit
/// status, the reason already said by `token`: a host that was not reached
/// is no token, as it is to the bare ask.
fn credential(
    asked: &str,
    origin: &str,
    token: impl FnOnce() -> Result<String, u8>,
) -> Result<Option<String>, u8> {
    if !asks_for(asked, origin) {
        return Ok(None);
    }
    let token = token().map_err(|rc| if rc == MINT_NO_HOST { 1 } else { rc })?;
    if !is_token(&token) {
        eprintln!("tehasbot git-credential: the token kept for git cannot be read");
        return Err(1);
    }
    Ok(Some(format!("username={}\npassword={token}", mint_user())))
}

/// `tehasbot git-credential`: the credential helper of the host's own git.
/// The token leaves on standard output alone, to the git that asked.
pub fn git_credential(given: &[String]) -> u8 {
    match credential_words(given) {
        Ok(true) => {}
        Ok(false) => return 0,
        Err(rc) => return rc,
    }
    let mut asked = Vec::new();
    if io::stdin().read_to_end(&mut asked).is_err() {
        eprintln!("tehasbot git-credential: git's question could not be read");
        return 1;
    }
    let origin = match tehas_core::sandbox::adapter_origin() {
        Ok(origin) => origin,
        Err(why) => {
            eprintln!("tehasbot git-credential: {why}");
            return 1;
        }
    };
    match credential(&String::from_utf8_lossy(&asked), &origin, token_env) {
        Ok(Some(lines)) => {
            say(&lines);
            0
        }
        Ok(None) => 0,
        Err(rc) => rc,
    }
}

#[cfg(test)]
mod lend_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use tehas_core::testdir::TestDir;

    /// The process's settings (`TEHAS_ADAPTER_API` and the rest) belong to
    /// one law at a time: every law that reads them through a running
    /// `main` or a mint holds this. A law elsewhere that must read the
    /// environment takes a child of the test binary instead, as the laws
    /// of [`crate::holds`] do: nothing crosses this module for it.
    static API: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(test)]
    mod upstream_tests;

    mod lend_row;

    /// The socket file is read by bootstrap's rules: a link at the name
    /// is refused, never followed (bootstrap refuses to write over one),
    /// and a value in one pair of matching double or single quotes is
    /// read without them, as env.sh sourcing the file would give it.
    #[test]
    fn adapter_sock_from_file_refuses_a_link_and_reads_a_quoted_value_plain() {
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        let d = dir("sock-file");
        let old_home = std::env::var_os("HOME");
        std::env::set_var("HOME", d.path());
        let conf = d.join(".config/tehas");
        fs::create_dir_all(&conf).unwrap();
        let file = conf.join("adapter-sock.env");
        fs::write(
            &file,
            "# Written by bootstrap.sh.\nTEHAS_ADAPTER_SOCK_DIR=\"/run/tehas-ad\"\n",
        )
        .unwrap();
        assert_eq!(
            adapter_sock_from_file().as_deref(),
            Some("/run/tehas-ad"),
            "one pair of double quotes comes off, as env.sh sourcing the file would"
        );
        fs::write(&file, "TEHAS_ADAPTER_SOCK_DIR='/run/other-ad'\n").unwrap();
        assert_eq!(
            adapter_sock_from_file().as_deref(),
            Some("/run/other-ad"),
            "one pair of single quotes comes off too"
        );
        // A link at the name is refused: the file is read from the name
        // bootstrap wrote, not from whatever a link points at.
        let real = d.join("real.env");
        fs::write(&real, "TEHAS_ADAPTER_SOCK_DIR=/run/followed\n").unwrap();
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        assert_eq!(
            adapter_sock_from_file(),
            None,
            "a link at the socket file is refused, not followed"
        );
        if let Some(home) = old_home {
            std::env::set_var("HOME", home);
        } else {
            std::env::remove_var("HOME");
        }
    }

    /// The file must be a regular file to be read at all: a FIFO at the
    /// name would have `File::open` wait for a writer that never comes,
    /// and the command asking for the mint port would never return. The
    /// read runs beside the law and is waited on briefly, so the law
    /// fails as a timed assertion instead of hanging. A file longer
    /// than the bound is refused too, never handed out with its line
    /// cut off or half read.
    #[test]
    fn adapter_sock_from_file_never_blocks_on_a_pipe() {
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        let d = dir("sock-fifo");
        let old_home = std::env::var_os("HOME");
        std::env::set_var("HOME", d.path());
        let conf = d.join(".config/tehas");
        fs::create_dir_all(&conf).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(conf.join("adapter-sock.env"))
            .status()
            .unwrap();
        assert!(made.success(), "mkfifo made a pipe at the file's name");
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sent.send(adapter_sock_from_file());
        });
        let read = got.recv_timeout(std::time::Duration::from_secs(5));
        let answer = read.expect("the read returned instead of blocking on the pipe");
        assert_eq!(
            answer, None,
            "a pipe at the socket file's name is refused, like a link"
        );
        // A file one byte over the bound is refused with a line and
        // gives back nothing: a socket directory read out of a file
        // that goes past the one line the host writes is no answer,
        // even where its line falls inside what a reader would take.
        let file = conf.join("adapter-sock.env");
        let _ = fs::remove_file(&file);
        let long = format!(
            "{}\n{}=/run/over-ad\n",
            "#".repeat(4060),
            tehas_adapter_api::operator::SOCK_DIR,
        );
        assert_eq!(long.len(), 4097, "the file is one byte over the bound");
        fs::write(&file, &long).unwrap();
        let (sent, got) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sent.send(adapter_sock_from_file());
        });
        let read = got.recv_timeout(std::time::Duration::from_secs(5));
        if let Some(home) = old_home {
            std::env::set_var("HOME", home);
        } else {
            std::env::remove_var("HOME");
        }
        let answer = read.expect("the read returned instead of waiting on the huge file");
        assert_eq!(
            answer, None,
            "a file past the bound is refused, never handed out cut off"
        );
    }

    /// The cycle ask's body on `repo`: the session scope, which the
    /// table gives the cycle (#5226).
    fn cycle(repo: &str, read_only: bool) -> Option<String> {
        Narrowing::of(repo, tehas_ports::Scope::Session, read_only).map(|n| n.body())
    }

    /// The host's own token on acme/widget.
    fn writer() -> Narrowing {
        Narrowing::of("acme/widget", tehas_ports::Scope::Full, false).unwrap()
    }

    fn dir(name: &str) -> TestDir {
        TestDir::new(&format!("github-{name}"))
    }

    /// The three files of a kept token: the name git sends with it, the
    /// token, and its expiry.
    fn put(d: &TestDir, token: &str, until: &str) {
        fs::write(d.join("user"), "a-bot[bot]\n").unwrap();
        fs::write(d.join("token"), token).unwrap();
        fs::write(d.join("token.expires"), until).unwrap();
    }

    /// The gh config directory of the factory's own is handed out as the
    /// doc says: a link at the name is refused, never followed, a
    /// directory found with files in it goes out empty, and what is made
    /// is readable only by the run.
    #[test]
    fn own_gh_config_dir_refuses_a_link_and_hands_out_an_empty_directory() {
        let d = dir("gh-config");
        let outside = d.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("hosts.yml"), "oauth_token: personal\n").unwrap();
        // The one name of the directory is its owner's to name: the
        // first hand makes it, and the test works at that name.
        let at = own_gh_config_dir(d.path()).expect("the directory is made");
        fs::remove_dir_all(&at).unwrap();
        std::os::unix::fs::symlink(&outside, &at).unwrap();
        assert!(
            own_gh_config_dir(d.path()).is_err(),
            "a link at state/gh-config is refused, not handed to gh"
        );
        assert!(
            outside.join("hosts.yml").exists(),
            "the refused link was not followed into its target"
        );
        // A directory found with files in it is emptied before the hand.
        fs::remove_file(&at).unwrap();
        fs::create_dir(&at).unwrap();
        fs::write(at.join("config.yml"), "git_protocol: ssh\n").unwrap();
        fs::write(at.join("hosts.yml"), "oauth_token: personal\n").unwrap();
        let got = own_gh_config_dir(d.path()).expect("the directory is handed out");
        assert!(
            fs::read_dir(&got)
                .expect("the directory is readable")
                .next()
                .is_none(),
            "a directory found with files in it goes out empty"
        );
        fs::remove_dir_all(&got).unwrap();
        let fresh = own_gh_config_dir(d.path()).expect("the directory is made");
        assert_eq!(
            fs::metadata(&fresh).unwrap().permissions().mode() & 0o777,
            0o700,
            "the fresh directory is readable only by the run"
        );
    }

    #[test]
    fn b64url_has_no_padding_and_the_url_letters() {
        for (data, want) in [
            (&b""[..], ""),
            (b"f", "Zg"),
            (b"fo", "Zm8"),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg"),
            (&[0xfb, 0xff, 0xfe], "-__-"),
        ] {
            assert_eq!(b64url(data), want);
        }
    }

    #[test]
    fn claims_name_the_app_and_last_ten_minutes() {
        let signed = claims("5452597", 1000);
        assert_eq!(
            signed,
            format!(
                "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.{}",
                b64url(br#"{"iat":940,"exp":1540,"iss":"5452597"}"#)
            )
        );
    }

    #[test]
    fn a_config_value_cannot_end_its_line() {
        assert_eq!(quoted("ghs_abc.def-_"), "ghs_abc.def-_");
        assert_eq!(quoted("a\"b\\c\nd\re"), "a\\\"b\\\\c\\nd\\re");
    }

    #[test]
    fn the_slug_is_a_word_of_letters_digits_and_dashes() {
        assert_eq!(
            slug_of(br#"{"slug":"tehas-app-bot"}"#).as_deref(),
            Some("tehas-app-bot")
        );
        for bad in [
            &br#"{}"#[..],
            br#"{"slug":""}"#,
            br#"{"slug":null}"#,
            br#"{"slug":7}"#,
            br#"{"slug":"-x"}"#,
            br#"{"slug":"a b"}"#,
            b"not json",
        ] {
            assert_eq!(slug_of(bad), None, "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn a_client_id_is_the_apps_another_apps_or_not_known() {
        let of = |answer: &str, given: &str| named_in(answer.as_bytes()).unwrap().client_of(given);
        let own = r#"{"slug":"a","client_id":"Iv23liAbCd"}"#;
        for same in ["Iv23liAbCd", "iv23LIabcd"] {
            assert_eq!(of(own, same), ClientOf::App("Iv23liAbCd".into()));
        }
        for other in ["Iv23liAbCe", "Iv23liAbC", "Iv1.0123", ""] {
            assert_eq!(of(own, other), ClientOf::Another("Iv23liAbCd".into()));
        }
        for (answer, want) in [
            (r#"{"slug":"a"}"#, ClientOf::Unknown),
            (r#"{"slug":"a","client_id":null}"#, ClientOf::Unknown),
            (r#"{"slug":"a","client_id":7}"#, ClientOf::Unreadable),
            (r#"{"slug":"a","client_id":""}"#, ClientOf::Unreadable),
            (r#"{"slug":"a","client_id":"a b"}"#, ClientOf::Unreadable),
        ] {
            assert_eq!(of(answer, "Iv23liAbCd"), want, "{answer}");
        }
        assert!(named_in(br#"{"client_id":"Iv23liAbCd"}"#).is_none());
    }

    #[test]
    fn the_known_forms_of_client_ids_are_told_from_other_words() {
        for id in [
            "Iv1.8a61f9b3a7aba766",
            "IV1.8A61F9B3A7ABA766",
            "Iv23liAbCdEfGhIjKlMn",
            "Ov23liAbCdEfGhIjKlMn",
            "0123456789abcdef0123",
        ] {
            assert!(is_client_id_form(id) && !holds_secret_form(id), "{id}");
        }
        let forty = "0123456789abcdef0123456789abcdef01234567";
        for word in [forty, &forty.to_uppercase(), &format!("id={forty}")] {
            assert!(
                holds_secret_form(word) && !is_client_id_form(word),
                "{word}"
            );
        }
        for word in [
            "",
            "Iv1.",
            "Iv1.8a61f9b3a7aba76g",
            "Iv23",
            "Iv23liAbCdEfGhIjKlMn0",
            "Iv23li.bCdEfGhIjKlMn",
            &forty[..19],
            &forty[..39],
        ] {
            assert!(
                !is_client_id_form(word) && !holds_secret_form(word),
                "{word}"
            );
        }
    }

    #[test]
    fn an_answer_needs_a_token_and_an_expiry_ahead() {
        let good = br#"{"token":"ghs_x","expires_at":"2026-10-20T08:46:07Z"}"#;
        assert_eq!(
            exchanged(good, 1_792_485_966),
            Some(("ghs_x".to_string(), 1_792_485_967))
        );
        assert_eq!(exchanged(good, 1_792_485_967), None);
        for bad in [
            &br#"{"message":"Bad credentials"}"#[..],
            br#"{"token":"ghs_x"}"#,
            br#"{"token":"ghs_x","expires_at":"soon"}"#,
            br#"{"token":"","expires_at":"2099-01-01T00:00:00Z"}"#,
            br#"{"token":7,"expires_at":"2099-01-01T00:00:00Z"}"#,
            br#"{"expires_at":"2099-01-01T00:00:00Z"}"#,
            b"not json",
        ] {
            assert_eq!(exchanged(bad, 0), None, "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn a_kept_token_lasts_until_the_time_asked_for() {
        let d = dir("kept");
        assert_eq!(kept(d.path(), 100, None), None);
        put(&d, "ghs_kept\n", "100\n");
        assert_eq!(kept(d.path(), 100, None).as_deref(), Some("ghs_kept"));
        assert_eq!(kept(d.path(), 101, None), None);
    }

    #[test]
    fn a_kept_token_with_a_bad_expiry_or_no_text_is_none() {
        let d = dir("bad");
        for (token, until) in [
            ("ghs_kept\n", ""),
            ("ghs_kept\n", "soon\n"),
            ("ghs_kept\n", "-5\n"),
            ("ghs_kept\n", "1234567890123\n"),
            ("\n", "100\n"),
        ] {
            put(&d, token, until);
            assert_eq!(kept(d.path(), 0, None), None, "{token:?} {until:?}");
        }
        fs::remove_file(d.join("token")).unwrap();
        fs::write(d.join("token.expires"), "100\n").unwrap();
        assert_eq!(kept(d.path(), 0, None), None);
    }

    #[test]
    fn a_new_token_is_moved_over_the_old_with_mode_600() {
        let d = dir("keep");
        put(&d, "ghs_old\n", "1\n");
        let old = fs::metadata(d.join("token")).unwrap().ino();
        assert!(keep(d.path(), "a-bot[bot]", "ghs_new", 2_000_000_000, None));
        assert_eq!(fs::read_to_string(d.join("token")).unwrap(), "ghs_new\n");
        assert_eq!(
            fs::read_to_string(d.join("token.expires")).unwrap(),
            "2000000000\n"
        );
        assert_eq!(fs::read_to_string(d.join("user")).unwrap(), "a-bot[bot]\n");
        assert_ne!(fs::metadata(d.join("token")).unwrap().ino(), old);
        for name in ["user", "token", "token.expires"] {
            let mode = fs::metadata(d.join(name)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
        assert!(!d.join("user.new").exists());
        assert!(!d.join("token.new").exists());
        assert!(!d.join("token.expires.new").exists());
    }

    /// A reader of the folder never finds a token without the name beside
    /// it: the name file is moved into place before the token, so a token
    /// that cannot be moved leaves the old one, and a folder where the
    /// name cannot be moved never takes a new token at all.
    #[test]
    fn the_name_lands_before_the_token_and_a_reader_never_finds_a_token_alone() {
        let d = dir("name-first");
        // The name cannot be moved into place: a new token never follows it.
        fs::write(d.join("token"), "ghs_old\n").unwrap();
        fs::write(d.join("token.expires"), "1\n").unwrap();
        fs::create_dir(d.join("user")).unwrap();
        assert!(!keep(
            d.path(),
            "a-bot[bot]",
            "ghs_new",
            2_000_000_000,
            None
        ));
        assert_eq!(fs::read_to_string(d.join("token")).unwrap(), "ghs_old\n");
        for name in ["user.new", "token.new", "token.expires.new"] {
            assert!(!d.join(name).exists(), "{name} left behind");
        }
        // A folder of the version before this one: a token and its expiry,
        // no name. A mint fills the name in beside the renewed token.
        let d = dir("name-first-old");
        fs::write(d.join("token"), "ghs_old\n").unwrap();
        fs::write(d.join("token.expires"), "1\n").unwrap();
        assert!(keep(d.path(), "a-bot[bot]", "ghs_new", 2_000_000_000, None));
        assert_eq!(fs::read_to_string(d.join("user")).unwrap(), "a-bot[bot]\n");
        assert_eq!(fs::read_to_string(d.join("token")).unwrap(), "ghs_new\n");
    }

    #[test]
    fn a_token_that_cannot_be_moved_leaves_nothing_beside_it() {
        let d = dir("nomove");
        fs::create_dir(d.join("token")).unwrap();
        assert!(!keep(
            d.path(),
            "a-bot[bot]",
            "ghs_new",
            2_000_000_000,
            None
        ));
        assert!(!d.join("user.new").exists());
        assert!(!d.join("token.new").exists());
        assert!(!d.join("token.expires.new").exists());
        assert!(!d.join("token.expires").exists());
    }

    /// A folder of the version before the name file has a token and no
    /// name: it answers for nothing, so a container never starts at a
    /// folder without both files. The mint completes it under the lock it
    /// already takes: the name is known on the host, and the kept token
    /// answers with it.
    #[test]
    fn a_token_folder_without_a_name_file_is_never_handed_out() {
        let d = dir("nameless");
        fs::write(d.join("token"), "ghs_kept\n").unwrap();
        fs::write(d.join("token.expires"), "2000000000\n").unwrap();
        assert_eq!(
            kept(d.path(), 0, None),
            None,
            "a token alone answers nothing"
        );
        put(&d, "ghs_kept\n", "2000000000\n");
        assert_eq!(kept(d.path(), 0, None).as_deref(), Some("ghs_kept"));
    }

    /// The upgrade in the small: an old folder with a good token gains
    /// the name and keeps its token, and no ask goes out. The name lands
    /// as a new whole file put in place, its mode the token's; two at
    /// once write one whole file; an empty name file counts as none; a
    /// token past its time is not completed, it is minted anew.
    #[test]
    fn an_old_folder_with_a_good_token_gains_the_name_and_keeps_its_token() {
        let d = dir("complete");
        fs::write(d.join("token"), "ghs_old\n").unwrap();
        fs::write(d.join("token.expires"), "2000000000\n").unwrap();
        let old = fs::metadata(d.join("token")).unwrap().ino();
        assert_eq!(kept(d.path(), 0, None), None, "no name, nothing out");
        assert_eq!(
            complete_name(d.path(), 0, None).unwrap().as_deref(),
            Some("ghs_old"),
            "the kept token answers once its name stands beside it"
        );
        assert_eq!(fs::read_to_string(d.join("token")).unwrap(), "ghs_old\n");
        assert_eq!(
            fs::metadata(d.join("token")).unwrap().ino(),
            old,
            "the token itself stays: it keeps its token"
        );
        assert_eq!(
            fs::read_to_string(d.join("user")).unwrap(),
            "x-access-token\n"
        );
        let mode = fs::metadata(d.join("user")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "the name's mode is the token's");
        assert!(!d.join("user.new").exists(), "no new file left behind");
        assert_eq!(kept(d.path(), 0, None).as_deref(), Some("ghs_old"));
        // Two at once write one whole file: a completion that finds the
        // name already there writes nothing anew.
        assert_eq!(complete_name(d.path(), 0, None).unwrap(), None);
        // An empty name file counts as none, and gains the name too.
        fs::write(d.join("user"), "").unwrap();
        assert_eq!(kept(d.path(), 0, None), None, "an empty name is none");
        assert_eq!(
            complete_name(d.path(), 0, None).unwrap().as_deref(),
            Some("ghs_old")
        );
        // A token past its time is minted anew, not completed. The hour
        // the folder must last is asked past the token's hour, so the
        // case is a token that really is past its time.
        fs::write(d.join("token.expires"), "1\n").unwrap();
        fs::remove_file(d.join("user")).unwrap();
        assert_eq!(
            complete_name(d.path(), 2, None).unwrap(),
            None,
            "a token past its time answers for nothing"
        );
    }

    /// A folder of before the name file with a good token answers though
    /// the App's key cannot be read: the name is known on the host, so it
    /// goes in beside the kept token under the lock and the token answers
    /// with it, the whole path running and no ask of the network going out
    /// (tehas-app/tehas-factory#5087).
    #[test]
    fn a_folder_with_a_good_token_answers_though_the_apps_key_cannot_be_read() {
        let d = dir("complete-no-key");
        let app = app_of(&d);
        fs::remove_file(&app.key).unwrap();
        let old_home = env::var_os("TEHAS_HOME");
        env::set_var("TEHAS_HOME", d.path());
        let tokens = d.join("tokens");
        fs::create_dir_all(&tokens).unwrap();
        fs::write(tokens.join("token"), "ghs_kept\n").unwrap();
        fs::write(tokens.join("token.expires"), "2000000000\n").unwrap();
        let f = fake(&[]);
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        match old_home {
            Some(v) => env::set_var("TEHAS_HOME", v),
            None => env::remove_var("TEHAS_HOME"),
        }
        assert_eq!(
            got,
            Ok("ghs_kept".to_string()),
            "a good token answers though the key cannot be read"
        );
        assert_eq!(
            fs::read_to_string(tokens.join("user")).unwrap(),
            format!("{GIT_ACCESS_TOKEN}\n"),
            "the name stands beside the kept token, the token itself unmoved"
        );
        assert_eq!(
            f.count("GET /repos/acme/widget/installation"),
            0,
            "the answer asks the network nothing"
        );
    }

    /// The folder that cannot be written stops with its reason: a name
    /// that cannot be put in place leaves no new file behind, and the
    /// folder answers nothing.
    #[test]
    fn a_folder_that_cannot_take_the_name_stops_with_its_reason() {
        let d = dir("complete-fail");
        fs::write(d.join("token"), "ghs_old\n").unwrap();
        fs::write(d.join("token.expires"), "2000000000\n").unwrap();
        fs::create_dir(d.join("user")).unwrap();
        let why = complete_name(d.path(), 0, None).expect_err("a name that cannot be moved");
        assert!(why.contains("the name could not be kept"), "{why}");
        assert!(!d.join("user.new").exists(), "no new file left behind");
        assert_eq!(kept(d.path(), 0, None), None);
    }

    /// The kit of the release's entry names the word git sends with the
    /// token: where a kit stands under the entry's hash and names a
    /// git_user, that word is the folder's name, when it can stand as a
    /// name. An entry that names no
    /// kit, bytes of another hash, a kit naming no name and a kit naming
    /// a word that cannot stand all name none, and the word is then the
    /// one constant the update proof's helper types the same word with.
    #[test]
    fn the_kit_of_the_entry_names_the_word_and_else_the_one_word_stands() {
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        use tehas_core::sum::sha256_hex;
        let program = r#"{"name":"scm","path":"dist/kit/bin/scm","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}"#;
        let kit = |git_user: Option<&str>| -> Vec<u8> {
            // serde_json escapes the word, so a word carrying a newline or
            // a control character is valid kit bytes that reaches the name
            // rule and not a parse fault.
            let user = git_user
                .map(|u| format!(r#","git_user":{}"#, serde_json::json!(u)))
                .unwrap_or_default();
            format!(r#"{{"kit":1,"programs":[{program}],"tools":[]{user},"env_prefixes":[]}}"#)
                .into_bytes()
        };
        // The release's own entries, with the adapter entry naming a kit
        // by the hash of these bytes.
        let mut entry: serde_json::Value =
            serde_json::from_slice(crate::plugin::RELEASE_DEFAULTS.as_bytes()).unwrap();
        let pin = crate::plugin::RELEASE_PIN;
        let bytes = kit(Some("x-access-token"));
        entry["entries"][0]["entry"]["kit_sha256"] = serde_json::json!(sha256_hex(&bytes));
        entry["entries"][0]["entry"]["kit_names"] = serde_json::json!(["scm"]);
        let defaults = serde_json::to_vec(&entry).unwrap();
        assert_eq!(
            kit_user_of(&defaults, pin, &bytes).as_deref(),
            Some("x-access-token"),
            "the kit's word lands in user"
        );
        // A kit of another hash is not the entry's kit: no word.
        assert_eq!(kit_user_of(&defaults, pin, &kit(Some("other"))), None);
        // A kit that names no name names no word either.
        let plain = kit(None);
        let mut bare = entry.clone();
        bare["entries"][0]["entry"]["kit_sha256"] = serde_json::json!(sha256_hex(&plain));
        assert_eq!(
            kit_user_of(&serde_json::to_vec(&bare).unwrap(), pin, &plain),
            None,
            "a kit of no git_user names no word"
        );
        // A kit naming a word that cannot stand as a name names no word:
        // empty, with a colon, with a control character, each is refused
        // before it is written anywhere. Each kit stands under its own
        // hash, so the refusal is the byte rule and the name rule's, not
        // the hash's: the same path answers with the word when it can
        // stand. The word that stands is one the kit's own byte rule
        // carries (console/core/src/plugin/kit.rs, plain bytes only); the
        // name rule alone is wider still, as the bracketed name below
        // shows.
        for word in ["", "a:b", "a\nb", "a\u{7}b"] {
            let of_word = kit(Some(word));
            let mut entry_of = entry.clone();
            entry_of["entries"][0]["entry"]["kit_sha256"] = serde_json::json!(sha256_hex(&of_word));
            assert_eq!(
                kit_user_of(&serde_json::to_vec(&entry_of).unwrap(), pin, &of_word),
                None,
                "the kit word {word:?} is refused, and the hash is right"
            );
        }
        let stands = kit(Some("tehas-bot"));
        let mut entry_ok = entry.clone();
        entry_ok["entries"][0]["entry"]["kit_sha256"] = serde_json::json!(sha256_hex(&stands));
        assert_eq!(
            kit_user_of(&serde_json::to_vec(&entry_ok).unwrap(), pin, &stands).as_deref(),
            Some("tehas-bot"),
            "the hash is right: the refusals above are the name rule's"
        );
        assert!(nameable("tehas-bot[bot]"), "the name rule is wider than the kit's byte rule: a bracketed name stands there, though the kit would never carry it");
        assert!(nameable(GIT_ACCESS_TOKEN));
        // The entry naming no kit names no kit word: the name is then the
        // one word the host's own credential helper of the update proof
        // signs with, from the one constant. No call of git, and no
        // identity of the host, is asked.
        assert_eq!(
            kit_user_of(crate::plugin::RELEASE_DEFAULTS.as_bytes(), pin, &bytes),
            None,
            "the shipped entry names no kit"
        );
        assert_eq!(GIT_ACCESS_TOKEN, "x-access-token");
        // No kit stands under the component: the name is the one constant.
        let d = dir("one-word");
        let old_home = env::var_os("TEHAS_HOME");
        env::set_var("TEHAS_HOME", d.path());
        assert_eq!(
            mint_user(),
            GIT_ACCESS_TOKEN,
            "without a kit's word the name is the one constant"
        );
        match old_home {
            Some(v) => env::set_var("TEHAS_HOME", v),
            None => env::remove_var("TEHAS_HOME"),
        }
        assert!(
            crate::update::push::helper().contains(&format!("username={GIT_ACCESS_TOKEN}")),
            "the update proof's helper types the same word"
        );
    }

    #[test]
    fn a_held_lock_is_waited_for_and_given_up_on() {
        let d = dir("lock");
        let open = || {
            OpenOptions::new()
                .append(true)
                .create(true)
                .open(d.join("lock"))
                .unwrap()
        };
        let held = wait_for(open(), Duration::ZERO).unwrap();
        assert!(wait_for(open(), Duration::from_millis(100)).is_none());
        drop(held);
        assert!(wait_for(open(), Duration::ZERO).is_some());
    }

    #[test]
    fn the_repository_is_found_by_its_whole_name_and_gives_its_id() {
        let answer = br#"{"repositories":[{"id":123456,"full_name":"acme/widget"}]}"#;
        assert_eq!(
            reaches(answer, "acme/widget"),
            Answer::Found("123456".to_string())
        );
        assert_eq!(reaches(answer, "acme/other"), Answer::NotHere);
        assert_eq!(
            reaches(br#"{"repositories":[]}"#, "acme/widget"),
            Answer::NotHere
        );
    }

    /// A page that names the repository but holds no id of its own is
    /// unreadable: the id is what the read is for, and it is not a
    /// statement that the repository is not there.
    #[test]
    fn a_found_repository_without_its_id_says_nothing() {
        assert_eq!(
            reaches(
                br#"{"repositories":[{"full_name":"acme/widget"}]}"#,
                "acme/widget"
            ),
            Answer::Unreadable
        );
        assert_eq!(
            reaches(
                br#"{"repositories":[{"id":"123456","full_name":"acme/widget"}]}"#,
                "acme/widget"
            ),
            Answer::Unreadable
        );
    }

    /// A body that cannot be read says nothing: read as an empty page it
    /// would call a token that reaches the repository one that does not.
    #[test]
    fn a_page_that_cannot_be_read_says_nothing() {
        assert_eq!(reaches(b"not json", "acme/widget"), Answer::Unreadable);
        assert_eq!(
            reaches(b"{\"repositories\":[", "acme/widget"),
            Answer::Unreadable
        );
        assert_eq!(
            reaches(
                br#"{"message":"Server Error","documentation_url":"https://docs.github.com"}"#,
                "acme/widget"
            ),
            Answer::Unreadable
        );
    }

    #[test]
    fn a_full_page_without_the_repository_asks_for_the_next() {
        let names: Vec<_> = (0..PER_PAGE)
            .map(|i| serde_json::json!({ "full_name": format!("acme/r{i}"), "id": i }))
            .collect();
        let page = serde_json::to_vec(&serde_json::json!({ "repositories": names })).unwrap();
        assert_eq!(reaches(&page, "acme/widget"), Answer::NextPage);
        assert_eq!(reaches(&page, "acme/r42"), Answer::Found("42".to_string()));
    }

    /// The pages settle on their answer and keep the id of the one that is
    /// there: the listing answers Some(Some(id)) on Found, Some(None) on
    /// NotHere, and None where no page answers.
    #[test]
    fn the_pages_list_the_id_or_the_absence() {
        assert_eq!(
            listed(vec![Some(Answer::NextPage), Some(Answer::Found("7".to_string()))].into_iter()),
            Some(Some("7".to_string()))
        );
        assert_eq!(listed(vec![Some(Answer::NotHere)].into_iter()), Some(None));
        assert_eq!(
            listed(
                vec![
                    Some(Answer::Unreadable),
                    Some(Answer::Found("7".to_string()))
                ]
                .into_iter()
            ),
            None
        );
        assert_eq!(listed((0..MAX_PAGES).map(|_| Some(Answer::NextPage))), None);
    }

    const ORIGIN: &str = "https://git.example.org:8443";

    #[test]
    fn git_is_answered_for_the_one_origin_and_nothing_else() {
        let token = || Ok("ghs_for_git".to_string());
        let want = format!("username={GIT_ACCESS_TOKEN}\npassword=ghs_for_git");
        for asked in [
            "protocol=https\nhost=git.example.org:8443\n\n",
            "protocol=https\nhost=git.example.org:8443",
            "protocol=https\nhost=GIT.example.org:8443\n",
            "capability[]=authtype\nprotocol=https\nhost=git.example.org:8443\npath=\nwwwauth[]=Basic realm=\"x\"\n",
            "host=git.example.org:8443\nprotocol=https\nhost=git.example.org:8443\n",
        ] {
            assert_eq!(
                credential(asked, ORIGIN, token),
                Ok(Some(want.clone())),
                "{asked:?}"
            );
        }
        for asked in [
            "",
            "protocol=https\n",
            "host=git.example.org:8443\n",
            "protocol=http\nhost=git.example.org:8443\n",
            "protocol=https\nhost=git.example.org\n",
            "protocol=https\nhost=git.example.org:8443.evil.example\n",
            "protocol=https\nhost=x@git.example.org:8443\n",
            "protocol=https\nhost=git.example.org:8443\npath=acme/widget.git\n",
            "protocol=https\nhost=git.example.org:8443\nhost=evil.example\n",
            "protocol=https\nprotocol=http\nhost=git.example.org:8443\n",
            "protocol=https\nhost=git.example.org:8443\nno equals sign\n",
        ] {
            let never = || -> Result<String, u8> { panic!("a token was made for {asked:?}") };
            assert_eq!(credential(asked, ORIGIN, never), Ok(None), "{asked:?}");
        }
    }

    #[test]
    fn git_gets_no_answer_when_there_is_no_token_or_it_would_break_a_line() {
        let asked = "protocol=https\nhost=git.example.org:8443\n";
        assert_eq!(credential(asked, ORIGIN, || Err(1)), Err(1));
        assert_eq!(credential(asked, ORIGIN, || Err(78)), Err(78));
        assert_eq!(credential(asked, ORIGIN, || Err(MINT_NO_HOST)), Err(1));
        for bad in ["", "ghs_a\nhost=evil.example", "ghs a"] {
            assert_eq!(
                credential(asked, ORIGIN, || Ok(bad.to_string())),
                Err(1),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn get_asks_and_store_and_erase_do_not() {
        let said =
            |w: &[&str]| credential_words(&w.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(said(&["get"]), Ok(true));
        assert_eq!(said(&["store"]), Ok(false));
        assert_eq!(said(&["erase"]), Ok(false));
        for bad in [&[][..], &["approve"], &["get", "get"], &[""]] {
            assert_eq!(said(bad), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn check_and_cycle_are_the_arguments_and_an_empty_word_is_none() {
        let words_of =
            |given: &[&str]| words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        let ask = |check, cycle| {
            Ok(Ask {
                check,
                cycle,
                ..Ask::default()
            })
        };
        assert_eq!(words_of(&[]), ask(false, false));
        assert_eq!(words_of(&[""]), ask(false, false));
        assert_eq!(words_of(&["--check"]), ask(true, false));
        assert_eq!(words_of(&["--cycle"]), ask(false, true));
        assert_eq!(words_of(&["--cycle", "--check"]), ask(true, true));
        assert_eq!(words_of(&["--check", "--cycle"]), ask(true, true));
        assert_eq!(words_of(&["--login"]), Err(64), "--login goes out");
        assert_eq!(
            words_of(&["--session", "--check"]),
            Ok(Ask {
                check: true,
                session: true,
                ..Ask::default()
            })
        );
        assert_eq!(words_of(&["--session", "--cycle"]), Err(64));
        assert_eq!(words_of(&["--cycle", "--session"]), Err(64));
        assert_eq!(words_of(&["--login", "--login"]), Err(64));
        assert_eq!(words_of(&["--print"]), Err(64));
        assert_eq!(words_of(&["--check", "extra"]), Err(64));
        assert_eq!(words_of(&["--cycle", "--cycle"]), Err(64));
        assert_eq!(words_of(&["", "x"]), Err(64));
    }

    #[test]
    fn a_cycles_token_is_narrowed_to_the_product_and_what_a_cycle_writes() {
        let body: Value = serde_json::from_str(&cycle("acme/widget", false).unwrap()).unwrap();
        assert_eq!(body["repositories"], serde_json::json!(["widget"]));
        assert_eq!(
            body["permissions"],
            serde_json::json!({"contents": "write", "pull_requests": "write", "issues": "read"})
        );
        for bad in [
            "widget",
            "",
            "/widget",
            "acme/",
            "acme/wid\"get",
            "acme/a b",
        ] {
            assert_eq!(cycle(bad, false), None, "{bad}");
        }
    }

    #[test]
    fn a_cycles_token_leaves_issues_and_their_labels_alone() {
        let body = cycle("acme/widget", false).unwrap();
        assert_eq!(
            body,
            r#"{"repositories":["widget"],"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}"#
        );
    }

    #[test]
    fn a_read_only_instances_cycle_token_writes_nothing() {
        let body: Value = serde_json::from_str(&cycle("acme/widget", true).unwrap()).unwrap();
        assert_eq!(body["repositories"], serde_json::json!(["widget"]));
        assert_eq!(
            body["permissions"],
            serde_json::json!({"contents": "read", "pull_requests": "read", "issues": "read"})
        );
        assert_eq!(cycle("widget", true), None);
    }

    #[test]
    fn a_narrowed_token_is_handed_on_only_under_the_setting_it_was_made_under() {
        let d = dir("mark");
        put(&d, "ghs_writes\n", "100\n");
        assert_eq!(
            kept(d.path(), 0, Some(false)).as_deref(),
            Some("ghs_writes")
        );
        assert_eq!(kept(d.path(), 0, Some(true)), None);
        assert_eq!(kept(d.path(), 0, None).as_deref(), Some("ghs_writes"));

        assert!(keep(
            d.path(),
            "a-bot[bot]",
            "ghs_reads",
            2_000_000_000,
            Some(true)
        ));
        assert!(d.join(READ_ONLY_MARK).exists());
        assert_eq!(kept(d.path(), 0, Some(true)).as_deref(), Some("ghs_reads"));
        assert_eq!(kept(d.path(), 0, Some(false)), None);

        assert!(keep(
            d.path(),
            "a-bot[bot]",
            "ghs_writes",
            2_000_000_000,
            Some(false)
        ));
        assert!(!d.join(READ_ONLY_MARK).exists());
        assert_eq!(kept(d.path(), 0, Some(true)), None);
        assert_eq!(
            kept(d.path(), 0, Some(false)).as_deref(),
            Some("ghs_writes")
        );
    }

    #[test]
    fn a_cycles_token_is_kept_apart_from_the_apps() {
        let d = dir("kept-apart");
        let old_home = env::var_os("TEHAS_HOME");
        env::set_var("TEHAS_HOME", d.path());
        let (cycle, app, session) = (kept_in(true), kept_in(false), token_dir(TokenDir::Session));
        match old_home {
            Some(v) => env::set_var("TEHAS_HOME", v),
            None => env::remove_var("TEHAS_HOME"),
        }
        // The places are the table's own: what each ask keeps is the
        // folder Home names for its row, and no two asks share one.
        let home = Home::new(d.path().to_path_buf());
        assert_eq!(cycle, home.token_dir(TokenDir::Cycle));
        assert_eq!(app, home.token_dir(TokenDir::App));
        assert_eq!(session, home.token_dir(TokenDir::Session));
        assert_ne!(cycle, app);
        assert_ne!(session, cycle);
        assert_ne!(session, app);
    }

    // A fake GitHub on a local port: each route is (METHOD path, status,
    // body); every request line it gets is kept, and every request body
    // beside its route.
    struct Fake {
        url: String,
        hits: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        bodies: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
        /// The Authorization of each GET /users/, and the arguments of the
        /// curls that ran as it was asked.
        asked: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
    }

    /// The arguments of every curl on this machine, as /proc shows them.
    fn curls() -> String {
        fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter_map(|p| fs::read(p.path().join("cmdline")).ok())
            .map(|c| String::from_utf8_lossy(&c).replace('\0', " "))
            .filter(|c| c.starts_with("curl "))
            .collect()
    }

    fn fake(routes: &[(&str, u16, &str)]) -> Fake {
        let routes: Vec<_> = routes.iter().map(|&(r, s, b)| (r, s, &[][..], b)).collect();
        fake_headed(&routes)
    }

    // The fake with headers of its own a route answers with, after the
    // status line.
    type Headed<'a> = (&'a str, u16, &'a [(&'a str, &'a str)], &'a str);

    fn fake_headed(routes: &[Headed]) -> Fake {
        use std::io::Read;
        use std::sync::{Arc, Mutex};
        let routes: Vec<(String, u16, String, String)> = routes
            .iter()
            .map(|(r, s, h, b)| {
                let head: String = h.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
                (r.to_string(), *s, head, b.to_string())
            })
            .collect();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&hits);
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let sent = Arc::clone(&bodies);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let users = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let mut line = head.lines().next().unwrap_or("").split(' ');
                let route = format!(
                    "{} {}",
                    line.next().unwrap_or(""),
                    line.next().unwrap_or("")
                );
                seen.lock().unwrap().push(route.clone());
                if route.starts_with("GET /users/") {
                    let bearer = head.lines().find_map(|l| {
                        let (name, value) = l.split_once(':')?;
                        name.eq_ignore_ascii_case("authorization")
                            .then(|| value.trim().to_string())
                    });
                    let ask = (bearer.unwrap_or_default(), curls());
                    users.lock().unwrap().push(ask);
                }
                let length = head
                    .lines()
                    .find_map(|l| {
                        let (name, value) = l.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                if length > 0 && stream.read_exact(&mut body).is_ok() {
                    sent.lock()
                        .unwrap()
                        .push((route.clone(), String::from_utf8_lossy(&body).to_string()));
                }
                let (status, head, body) = routes
                    .iter()
                    .find(|(r, _, _, _)| *r == route)
                    .map_or((404, String::new(), "{}".to_string()), |(_, s, h, b)| {
                        (*s, h.clone(), b.clone())
                    });
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Fake {
            url,
            hits,
            bodies,
            asked,
        }
    }

    impl Fake {
        /// The bodies sent to `route`, in order.
        fn sent(&self, route: &str) -> Vec<String> {
            self.bodies
                .lock()
                .unwrap()
                .iter()
                .filter(|(r, _)| r == route)
                .map(|(_, b)| b.clone())
                .collect()
        }

        fn count(&self, route: &str) -> usize {
            self.hits
                .lock()
                .unwrap()
                .iter()
                .filter(|h| *h == route)
                .count()
        }
    }

    fn app_of(d: &TestDir) -> App {
        let key = d.join("app.pem");
        let made = Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&key)
            .arg("2048")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success());
        App {
            id: "5".to_string(),
            key,
        }
    }

    fn against<T>(fake: &Fake, run: impl FnOnce() -> T) -> T {
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        env::set_var("TEHAS_ADAPTER_API", &fake.url);
        let out = run();
        env::remove_var("TEHAS_ADAPTER_API");
        out
    }

    const INSTALLED: (&str, u16, &str) = (
        "GET /repos/acme/widget/installation",
        200,
        r#"{"id":77,"account":{"login":"acme"}}"#,
    );
    const SLUG: (&str, u16, &str) = ("GET /app", 200, r#"{"slug":"acme-factory"}"#);

    #[test]
    fn installation_is_looked_up_once_per_owner() {
        let d = dir("inst-once");
        let app = app_of(&d);
        let f = fake(&[INSTALLED]);
        let (a, b) = against(&f, || {
            (
                app.installation("acme/widget", d.path()),
                app.installation("acme/gadget", d.path()),
            )
        });
        assert_eq!(a.as_deref(), Some("77"));
        assert_eq!(b.as_deref(), Some("77"));
        assert_eq!(f.count("GET /repos/acme/widget/installation"), 1);
        assert_eq!(f.hits.lock().unwrap().len(), 1);
        assert_eq!(
            fs::read_to_string(d.join("installation")).unwrap(),
            "acme 77\n"
        );
        let mode = fs::metadata(d.join("installation"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn another_owner_looks_up_again() {
        let d = dir("inst-owner");
        let app = app_of(&d);
        let f = fake(&[
            INSTALLED,
            ("GET /repos/other/widget/installation", 200, r#"{"id":88}"#),
        ]);
        let (a, b) = against(&f, || {
            (
                app.installation("acme/widget", d.path()),
                app.installation("other/widget", d.path()),
            )
        });
        assert_eq!((a.as_deref(), b.as_deref()), (Some("77"), Some("88")));
        assert_eq!(f.hits.lock().unwrap().len(), 2);
        assert_eq!(
            fs::read_to_string(d.join("installation")).unwrap(),
            "other 88\n"
        );
    }

    #[test]
    fn a_refused_mint_names_the_setting_and_a_rename_as_a_cause() {
        let said = mint_refused("174742089", &writer());
        assert_eq!(
            said,
            "tehas: the code host did not give the app a token for installation 174742089 on acme/widget; if acme/widget was renamed, set TEHAS_REPO to its new name"
        );
        // A narrowed read-only ask says the same of the repository it names.
        // The cycle's own scope is no ask of this mint (#5226): it goes
        // through the upstream's port.
        let read = Narrowing::of("acme/other", tehas_ports::Scope::Session, true).unwrap();
        assert!(mint_refused("1", &read)
            .contains("if acme/other was renamed, set TEHAS_REPO to its new name"));
    }

    #[test]
    fn not_installed_says_the_repo_and_the_link() {
        let d = dir("inst-404");
        let app = app_of(&d);
        let f = fake(&[SLUG]);
        let got = against(&f, || app.installation("acme/widget", d.path()));
        assert_eq!(got, None);
        assert!(!d.join("installation").exists());
        let said = not_installed("acme/widget", Some("acme-factory"));
        assert!(said.contains("acme/widget"), "{said}");
        assert!(
            said.contains("https://github.com/apps/acme-factory/installations/new"),
            "{said}"
        );
        assert!(not_installed("acme/widget", None).contains("acme/widget"));
    }

    #[test]
    fn only_not_found_says_the_app_is_not_installed() {
        let said = not_found("acme/widget", Some("acme-factory"), &Outcome::NotFound);
        assert!(said.contains("is not installed on acme/widget"), "{said}");
        assert!(
            said.contains("/apps/acme-factory/installations/new"),
            "{said}"
        );
        for why in [
            Outcome::SignedOut,
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
        ] {
            let said = not_found("acme/widget", None, &why);
            assert!(!said.contains("not installed"), "{said}");
            assert_eq!(
                said,
                format!(
                    "tehas: could not find the installation of the adapter's app on acme/widget: {}",
                    why.line()
                )
            );
        }
    }

    #[test]
    fn the_installations_are_asked_with_the_apps_jwt() {
        let d = dir("installations");
        let app = app_of(&d);
        let f = fake(&[INSTALLED, ("GET /app/installations", 200, r#"[{"id":77}]"#)]);
        assert_eq!(against(&f, || app.installations()), Ok(Some(1)));
    }

    // A new app may not be known everywhere at once: setup waits on it.
    #[test]
    fn an_app_github_does_not_know_yet_has_no_installations_to_count() {
        let d = dir("installations-unknown");
        let app = app_of(&d);
        let f = fake(&[]);
        assert_eq!(against(&f, || app.installations()), Ok(None));
    }

    // tehas setup stops at a refusal rather than wait ten minutes on it.
    #[test]
    fn a_refused_list_of_installations_says_why() {
        let d = dir("installations-refused");
        let app = app_of(&d);
        let f = fake(&[("GET /app/installations", 401, "{}")]);
        assert_eq!(
            against(&f, || app.installations()),
            Err(Outcome::SignedOut.line().to_string())
        );
    }

    #[test]
    fn a_403_that_spends_the_budget_reads_as_spent_through_curl() {
        let reset = time::now() + 600;
        let at = reset.to_string();
        let spent = [("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", &*at)];
        let f = fake_headed(&[
            ("GET /limited", 403, &spent, "{}"),
            ("GET /secondary", 403, &[("retry-after", "30")], "{}"),
            ("GET /refused", 403, &[], "{}"),
        ]);
        let before = time::now();
        let (limited, secondary, refused) = against(&f, || {
            let url = |p: &str| format!("{}{p}", api());
            (
                curl_why("t", &[], &url("/limited")),
                curl_why("t", &[], &url("/secondary")),
                curl_why("t", &[], &url("/refused")),
            )
        });
        let after = time::now();
        assert_eq!(
            limited,
            Err(Outcome::Spent {
                pool: tehas_ports::Pool::Calls,
                until: tehas_ports::At::new(reset)
            })
        );
        match secondary {
            Err(Outcome::Spent { until, .. }) => assert!(
                (before + 30..=after + 30).contains(&until.secs()),
                "held until {}",
                until.secs()
            ),
            o => panic!("{o:?} is no spent budget"),
        }
        assert_eq!(refused, Err(Outcome::Forbidden));
    }

    #[test]
    fn curl_says_the_outcome_of_a_refusal_in_our_words() {
        let f = fake(&[
            ("GET /ok", 200, "{}"),
            ("GET /down", 500, "{}"),
            ("POST /down", 500, "{}"),
        ]);
        let (ok, down, gone, wrote) = against(&f, || {
            let url = |p: &str| format!("{}{p}", api());
            (
                curl_why("t", &[], &url("/ok")),
                curl_why("t", &[], &url("/down")),
                curl_why("t", &[], &url("/missing")),
                curl_why("t", &["-X", "POST"], &url("/down")),
            )
        });
        assert_eq!(
            wrote,
            Err(Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe
            })
        );
        assert_eq!(ok, Ok(b"{}".to_vec()));
        assert_eq!(
            down,
            Err(Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::No
            })
        );
        assert_eq!(gone, Err(Outcome::NotFound));
        assert_eq!(
            curl_why("t", &[], "http://127.0.0.1:1/x"),
            Err(Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No
            })
        );
    }

    #[test]
    fn a_failed_mint_with_a_kept_installation_looks_it_up_once_more() {
        let d = dir("mint-stale");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 11\n").unwrap();
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let f = fake(&[
            INSTALLED,
            (
                "POST /app/installations/77/access_tokens",
                201,
                r#"{"token":"ghs_new","expires_at":"2099-01-01T00:00:00Z"}"#,
            ),
        ]);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_new".to_string()));
        assert_eq!(f.count("POST /app/installations/11/access_tokens"), 1);
        assert_eq!(f.count("GET /repos/acme/widget/installation"), 1);
        assert_eq!(f.count("POST /app/installations/77/access_tokens"), 1);
        assert_eq!(
            fs::read_to_string(d.join("installation")).unwrap(),
            "acme 77\n"
        );
    }

    #[test]
    fn a_failed_mint_with_a_fresh_lookup_is_not_tried_again() {
        let d = dir("mint-fresh");
        let app = app_of(&d);
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let f = fake(&[INSTALLED]);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1));
        assert_eq!(f.count("GET /repos/acme/widget/installation"), 1);
        assert_eq!(f.count("POST /app/installations/77/access_tokens"), 1);
    }

    // G1: with an upstream named the stamping lender stands where the
    // app's would: it lends no token and asks no mint, even with the
    // App's id and key in place. The mint goes through the App until a
    // later change takes it upstream; the stamped port calls ask GitHub
    // nothing, and there is no fallback to the mint. The law runs the
    // gate's one lender function, so it holds the composition the gate
    // runs and not one rebuilt beside it.
    #[test]
    fn an_upstream_named_asks_no_app_mint_even_with_the_app_present() {
        let d = dir("stamp-no-mint");
        let key = d.join("app.pem");
        let made = Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&key)
            .arg("2048")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "a key the mint can sign with");
        let home = d.path().display().to_string();
        let key_at = key.display().to_string();
        let lookup = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
            "TEHAS_ADAPTER_APP_KEY" => Some(key_at.clone()),
            "TEHAS_ADAPTER_UPSTREAM" => Some("https://adapter.example.org".to_string()),
            _ => None,
        };
        // The settings hold all the NEEDS names, so a lender would be
        // made on the direct path: the upstream path must reach no mint.
        assert!(super::read_ask_lender(&lookup).is_some());
        let keys = super::lender(&lookup).expect("the gate's lender is made");
        assert_eq!(
            keys.scope(),
            Some(tehas_ports::Scope::Read),
            "the gate stamps its read scope"
        );
        let f = fake(&[SLUG, MINTED]);
        let got = against(&f, || keys.lend());
        assert!(got.is_none(), "the upstream path lends no token");
        assert_eq!(
            f.count(MINTED.0),
            0,
            "no App mint is asked with an upstream named"
        );
    }

    /// The road of #5622: a release lender stands only where the read can
    /// ride the App's token on a repository of the instance's own naming;
    /// everywhere the read goes out as nobody none is made, and the
    /// built-in repository gets no token on any road.
    #[test]
    fn the_release_lender_stands_only_where_the_app_can_ask() {
        let base = |upstream: bool, release: String, app: bool| {
            let app_id = "77".to_string();
            move |name: &str| match name {
                "TEHAS_HOME" => Some("/tmp/tehas-release-lender".to_string()),
                "TEHAS_REPO" => Some("acme/widget".to_string()),
                "TEHAS_ADAPTER_APP_ID" if app => Some(app_id.clone()),
                "TEHAS_RELEASE_REPO" => Some(release.clone()),
                "TEHAS_ADAPTER_UPSTREAM" => {
                    upstream.then(|| "https://adapter.example.org".to_string())
                }
                _ => None,
            }
        };
        assert!(
            super::release_ask_lender(&base(false, "acme/releases".to_string(), true)).is_some()
        );
        assert!(
            super::release_ask_lender(&base(true, "acme/releases".to_string(), true)).is_none(),
            "behind an industry the gateway mints its own repository alone"
        );
        assert!(
            super::release_ask_lender(&base(false, "acme/releases".to_string(), false)).is_none(),
            "no App to ask one of"
        );
        assert!(
            super::release_ask_lender(&base(false, "".to_string(), true)).is_none(),
            "no repository named"
        );
        assert!(
            super::release_ask_lender(&base(false, "releases".to_string(), true)).is_none(),
            "a name that is not owner/name"
        );
        assert!(
            super::release_ask_lender(&base(
                false,
                tehas_core::release::pinned_repo().to_string(),
                true
            ))
            .is_none(),
            "the built-in repository gets no token"
        );
    }

    /// The first ask of the release road tells its three answers apart
    /// (#5622): a token rides; the App not installed sends the read out as
    /// nobody; any other failure ends the read with the command's own line.
    #[test]
    fn the_release_lenders_first_ask_tells_not_installed_from_other_failures() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("release-first");
        let home = d.path().display().to_string();
        let lookup = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
            "TEHAS_RELEASE_REPO" => Some("acme/releases".to_string()),
            _ => None,
        };
        let kept = Home::new(d.path().to_path_buf()).token_dir(TokenDir::Release);
        let bin = d.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let answer = |body: &str| {
            let part = bin.join("tehasbot.part");
            fs::write(&part, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&part, fs::Permissions::from_mode(0o755)).unwrap();
            fs::rename(&part, bin.join("tehasbot")).unwrap();
        };
        answer(&format!(
            "mkdir -p '{0}' && echo 4102444800 >'{0}/token.expires' && echo ghs_release",
            kept.display()
        ));
        let lent = release_ask_lender(&lookup).unwrap().first().unwrap();
        let token = lent.expect("a token rides").lend().unwrap();
        assert_eq!(token.secret.expose(), "ghs_release");
        answer(&format!(
            "echo \"tehas: the adapter's app is not installed on acme/releases\" >&2; exit {}",
            tehas_core::token_ask::NOT_INSTALLED
        ));
        assert!(
            release_ask_lender(&lookup)
                .unwrap()
                .first()
                .unwrap()
                .is_none(),
            "the App not installed: the read goes out as nobody"
        );
        answer("echo 'tehas: GitHub could not be reached: MINT-CAUSE' >&2; exit 1");
        let why = release_ask_lender(&lookup)
            .unwrap()
            .first()
            .map(|_| ())
            .unwrap_err();
        assert!(why.contains("MINT-CAUSE"), "{why}");
        assert!(!why.contains("not installed"), "{why}");
    }

    /// The token command tells a release repository the App is not on
    /// from a lookup that failed: GitHub's 404 is [`NOT_INSTALLED`], and
    /// a server that fails is 1 (#5622).
    ///
    /// [`NOT_INSTALLED`]: tehas_core::token_ask::NOT_INSTALLED
    #[test]
    fn a_release_ask_the_app_is_not_installed_for_answers_its_own_status() {
        let release = || Narrowing::of("acme/releases", tehas_ports::Scope::Files, false).unwrap();
        let d = dir("release-absent");
        let app = app_of(&d);
        let f = fake(&[SLUG]);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &release(), None, d.path())
        });
        assert_eq!(got, Err(tehas_core::token_ask::NOT_INSTALLED));
        assert_eq!(f.count("GET /repos/acme/releases/installation"), 1);
        let d = dir("release-down");
        let app = app_of(&d);
        let f = fake(&[SLUG, ("GET /repos/acme/releases/installation", 502, "")]);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &release(), None, d.path())
        });
        assert_eq!(got, Err(1));
    }

    /// The reader of one repository (#5861): the mint names it alone and
    /// asks for reading its contents, and what comes back is held to both.
    #[test]
    fn a_reader_is_a_token_for_reading_its_one_repository_or_none() {
        const PLACE: &str = "GET /repos/acme/tool/installation";
        const MINT: &str = "POST /app/installations/77/access_tokens";
        let d = dir("reader");
        let app = app_of(&d);
        let answered = |rest: &str| {
            format!(r#"{{"token":"ghs_test","expires_at":"2099-01-01T00:00:00Z"{rest}}}"#)
        };
        let one = r#""repositories":[{"full_name":"Acme/tool"}]"#;
        let reads = r#""permissions":{"contents":"read","metadata":"read"}"#;
        let writes = r#""permissions":{"contents":"write","metadata":"read"}"#;
        let more = r#""permissions":{"contents":"read","issues":"read"}"#;
        let two = r#""repositories":[{"full_name":"acme/tool"},{"full_name":"acme/b"}]"#;
        let other = r#""repositories":[{"full_name":"acme/b"}]"#;
        for (rest, want) in [
            (format!(",{one},{reads}"), Ok("ghs_test")),
            (format!(",{one},{writes}"), Err(NoReader::Dropped)),
            (format!(",{one},{more}"), Err(NoReader::Dropped)),
            (
                format!(",{one},\"permissions\":{{}}"),
                Err(NoReader::Dropped),
            ),
            (format!(",{two},{reads}"), Err(NoReader::Dropped)),
            (format!(",{other},{reads}"), Err(NoReader::Dropped)),
            (format!(",{one}"), Err(NoReader::Dropped)),
            (format!(",{reads}"), Err(NoReader::Dropped)),
        ] {
            let answer = answered(&rest);
            let f = fake(&[(PLACE, 200, r#"{"id":77}"#), (MINT, 201, &answer)]);
            let got = against(&f, || app.reader_of("acme/tool"));
            let got = got.as_ref().map(|t| t.expose()).map_err(|why| *why);
            assert_eq!(got, want, "{rest}");
            let bodies = f.bodies.lock().unwrap();
            let sent = bodies
                .iter()
                .map(|(_, b)| b.as_str())
                .find(|b| b.contains("tool"));
            let asked = r#"{"repositories":["tool"],"permissions":{"contents":"read"}}"#;
            assert_eq!(sent, Some(asked));
        }
        // Nothing of it is kept.
        let left = fs::read_dir(d.path()).unwrap().flatten();
        let left: Vec<_> = left.map(|e| e.path()).filter(|p| *p != app.key).collect();
        assert!(left.is_empty(), "{left:?}");

        let f = fake(&[]);
        let got = against(&f, || app.reader_of("acme/tool"));
        assert_eq!(got.map(|_| ()), Err(NoReader::NotInstalled));
        let f = fake(&[(PLACE, 502, "")]);
        let got = against(&f, || app.reader_of("acme/tool"));
        assert!(matches!(got, Err(NoReader::Failed(_))));
        // An instance on an upstream asks nobody.
        let f = fake(&[]);
        let got = against(&f, || {
            env::set_var("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org");
            let got = reader_of("acme/tool");
            env::remove_var("TEHAS_ADAPTER_UPSTREAM");
            got
        });
        assert_eq!(got.map(|_| ()), Err(NoReader::Upstream));
        assert!(f.hits.lock().unwrap().is_empty());
        let bare = App {
            id: "5".to_string(),
            key: d.join("none.pem"),
        };
        assert!(matches!(
            bare.reader_of("acme/tool"),
            Err(NoReader::Failed(_))
        ));
    }

    /// The release row's mint is held to the repository the instance
    /// names, not to the project on record (#5622): an answer for that
    /// repository gives the token, one that names another or none drops
    /// it with 78 before anything is kept.
    #[test]
    fn a_release_mint_is_held_to_the_release_repository() {
        let release = || Narrowing::of("acme/releases", tehas_ports::Scope::Files, false).unwrap();
        let answered = |repos: &str| {
            format!(r#"{{"token":"ghs_rel","expires_at":"2099-01-01T00:00:00Z"{repos}}}"#)
        };
        for (name, repos, want) in [
            (
                "own",
                r#","repositories":[{"id":654321,"full_name":"Acme/Releases"}]"#,
                Ok("ghs_rel".to_string()),
            ),
            (
                "other",
                r#","repositories":[{"id":123456,"full_name":"acme/widget"}]"#,
                Err(78),
            ),
            ("none", "", Err(78)),
        ] {
            let d = dir(&format!("release-held-{name}"));
            let app = app_of(&d);
            fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
            let body = answered(repos);
            let f = fake(&[
                (
                    "GET /repos/acme/releases/installation",
                    200,
                    r#"{"id":77,"account":{"login":"acme"}}"#,
                ),
                ("POST /app/installations/77/access_tokens", 201, &body),
            ]);
            let tokens = d.join("tokens");
            let got = against(&f, || {
                token_held(
                    &app,
                    &tokens,
                    d.path(),
                    &release(),
                    None,
                    HeldTo::Repository("acme/releases"),
                )
            });
            assert_eq!(got, want, "{name}");
            assert_eq!(tokens.join("token").exists(), want.is_ok(), "{name}");
        }
    }

    /// The gate's stamp choice and its read ask read the one `lookup`:
    /// with no upstream named the same settings make the ask of the
    /// read row, and no stamping lender answers on the direct path. The
    /// command's record is the witness: it holds the ask alone.
    #[test]
    fn the_direct_composition_asks_the_read_row_and_the_upstream_one_does_not() {
        let d = dir("gate-lender-direct");
        let key = d.join("app.pem");
        let made = Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&key)
            .arg("2048")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "a key the mint can sign with");
        let home = d.path().display().to_string();
        let key_at = key.display().to_string();
        // The command of the law's home, recording each ask and keeping
        // its answer's end beside the access folder as the row does.
        let asked = d.join("asked");
        let access =
            tehas_core::home::Home::new(d.path().to_path_buf()).token_dir(TokenDir::Access);
        fs::create_dir_all(d.join("bin")).unwrap();
        tehas_core::testing::write_exe(
            d.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\necho \"$*\" >>{}\nmkdir -p {}\nprintf '%s\\n' $(( $(date +%s) + 3600 )) >{}/token.expires\necho ghs_law_read_token\n",
                asked.display(),
                access.display(),
                access.display()
            ),
        )
        .unwrap();
        let base = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
            "TEHAS_ADAPTER_APP_KEY" => Some(key_at.clone()),
            _ => None,
        };
        // No upstream named: the ask of the read row, not the stamp.
        let direct = |name: &str| {
            if name == "TEHAS_ADAPTER_UPSTREAM" {
                Some("direct".to_string())
            } else {
                base(name)
            }
        };
        let f = fake(&[SLUG, INSTALLED, MINTED]);
        let keys = super::lender(&direct).expect("the settings make the gate's lender");
        assert_eq!(keys.scope(), None, "the direct path stamps nothing");
        let got = against(&f, || keys.lend());
        assert!(got.is_some(), "the direct path lends the row's token");
        assert_eq!(
            f.count(MINTED.0),
            0,
            "no in-process mint is asked on the direct path"
        );
        assert_eq!(
            fs::read_to_string(&asked).unwrap_or_default(),
            "adapter-token --read\n",
            "the gate asked the token command's read row"
        );
    }

    /// The gate's real direct composition asks exactly the read row
    /// and nothing else: the command's record holds one ask of it. No
    /// scope word, and no resolved entry, so a direct frame carries
    /// neither (the bytes themselves are held at the site, in caller_laws).
    /// A wrapper that minted, stamped or resolved anything of its own
    /// is red here.
    #[test]
    fn the_direct_gate_composition_asks_the_read_row_alone() {
        let d = dir("gate-direct-plain");
        let key = d.join("app.pem");
        let made = Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&key)
            .arg("2048")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "a key the mint can sign with");
        let home = d.path().display().to_string();
        let key_at = key.display().to_string();
        let asked = d.join("asked");
        let access =
            tehas_core::home::Home::new(d.path().to_path_buf()).token_dir(TokenDir::Access);
        fs::create_dir_all(d.join("bin")).unwrap();
        tehas_core::testing::write_exe(
            d.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\necho \"$*\" >>{}\nmkdir -p {}\nprintf '%s\\n' $(( $(date +%s) + 3600 )) >{}/token.expires\necho ghs_law_read_token\n",
                asked.display(),
                access.display(),
                access.display()
            ),
        )
        .unwrap();
        // The App's id and key are present and no upstream is named:
        // the settings make the direct composition.
        let lookup = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
            "TEHAS_ADAPTER_APP_KEY" => Some(key_at.clone()),
            "TEHAS_ADAPTER_UPSTREAM" => Some("direct".to_string()),
            _ => None,
        };
        let keys = super::lender(&lookup).expect("the settings make the gate's lender");
        assert_eq!(keys.scope(), None, "the direct composition stamps no scope");
        assert!(
            keys.resolved(None).is_empty(),
            "the direct composition resolves nothing"
        );
        assert!(
            keys.resolved(Some(Duration::from_millis(50))).is_empty(),
            "nor with a clock to keep"
        );
        let f = fake(&[SLUG, INSTALLED, MINTED]);
        let got = against(&f, || keys.lend());
        assert!(got.is_some(), "the read row answers on the direct path");
        assert_eq!(f.count(MINTED.0), 0, "the gate reaches no in-process mint");
        assert_eq!(
            fs::read_to_string(&asked).unwrap_or_default(),
            "adapter-token --read\n",
            "the gate asked the token command's read row, once"
        );
    }

    /// Two lends, one ask: the kept answer is lent again while it has
    /// its minutes left, so the gate asks the command no more than its
    /// hour demands. The command's record is the witness: one line.
    #[test]
    fn the_gate_lends_one_ask_to_two_lends() {
        let d = dir("gate-lender-reuse");
        let key = d.join("app.pem");
        let made = Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&key)
            .arg("2048")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "a key the mint can sign with");
        let home = d.path().display().to_string();
        let key_at = key.display().to_string();
        let asked = d.join("asked");
        let access =
            tehas_core::home::Home::new(d.path().to_path_buf()).token_dir(TokenDir::Access);
        fs::create_dir_all(d.join("bin")).unwrap();
        tehas_core::testing::write_exe(
            d.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\necho \"$*\" >>{}\nmkdir -p {}\nprintf '%s\\n' $(( $(date +%s) + 3600 )) >{}/token.expires\necho ghs_law_read_token\n",
                asked.display(),
                access.display(),
                access.display()
            ),
        )
        .unwrap();
        let lookup = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
            "TEHAS_ADAPTER_APP_KEY" => Some(key_at.clone()),
            "TEHAS_ADAPTER_UPSTREAM" => Some("direct".to_string()),
            _ => None,
        };
        let keys = super::lender(&lookup).expect("the settings make the gate's lender");
        let f = fake(&[SLUG, INSTALLED, MINTED]);
        let (first, second) = against(&f, || (keys.lend(), keys.lend()));
        let (first, second) = (
            first.expect("the read row answers"),
            second.expect("the kept answer is lent again"),
        );
        assert_eq!(
            first.secret.expose(),
            second.secret.expose(),
            "the second lend rode the first's answer"
        );
        assert_eq!(
            fs::read_to_string(&asked).unwrap_or_default(),
            "adapter-token --read\n",
            "two lends asked the command once"
        );
        assert_eq!(f.count(MINTED.0), 0, "the gate reaches no in-process mint");
    }

    /// A failed ask is asked once in its minute: two lends after a
    /// refusal make one ask line, and neither lend answers. The real
    /// clock serves: the minute is longer than the law.
    #[test]
    fn a_failed_ask_is_asked_once_in_its_minute() {
        let d = dir("gate-lender-failed");
        let key = d.join("app.pem");
        let made = Command::new("openssl")
            .args(["genrsa", "-out"])
            .arg(&key)
            .arg("2048")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(made.success(), "a key the mint can sign with");
        let home = d.path().display().to_string();
        let key_at = key.display().to_string();
        let asked = d.join("asked");
        fs::create_dir_all(d.join("bin")).unwrap();
        tehas_core::testing::write_exe(
            d.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\necho \"$*\" >>{}\necho 'the command of the law refuses' >&2\nexit 1\n",
                asked.display()
            ),
        )
        .unwrap();
        let lookup = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_ADAPTER_APP_ID" => Some("77".to_string()),
            "TEHAS_ADAPTER_APP_KEY" => Some(key_at.clone()),
            "TEHAS_ADAPTER_UPSTREAM" => Some("direct".to_string()),
            _ => None,
        };
        let keys = super::lender(&lookup).expect("the settings make the gate's lender");
        let f = fake(&[SLUG, INSTALLED, MINTED]);
        let (first, second) = against(&f, || (keys.lend(), keys.lend()));
        assert!(first.is_none(), "a refused ask lends nothing");
        assert!(second.is_none(), "nor does the next lend inside the minute");
        assert_eq!(
            fs::read_to_string(&asked).unwrap_or_default(),
            "adapter-token --read\n",
            "the failed ask was asked once in its minute"
        );
    }

    #[test]
    fn login_is_the_slug_with_bot() {
        let d = dir("login");
        let app = app_of(&d);
        let f = fake(&[SLUG]);
        let (a, b) = against(&f, || (app.login(d.path()), app.login(d.path())));
        assert_eq!(a.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(b.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(f.count("GET /app"), 1);
        assert_eq!(
            fs::read_to_string(d.join("login")).unwrap(),
            "acme-factory[bot]\n"
        );
        let mode = fs::metadata(d.join("login")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_first_token_looks_up_the_installation_and_the_login() {
        let d = dir("first");
        let app = app_of(&d);
        let f = fake(&[
            INSTALLED,
            SLUG,
            (
                "POST /app/installations/77/access_tokens",
                201,
                r#"{"token":"ghs_new","expires_at":"2099-01-01T00:00:00Z"}"#,
            ),
        ]);
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        env::remove_var("TEHAS_BOT_LOGIN");
        env::set_var("TEHAS_MILLWRIGHT_LOGIN", "someone");
        env::set_var("TEHAS_ADAPTER_API", &f.url);
        let tokens = d.join("tokens");
        let got = token(&app, &tokens, d.path(), &writer(), None, d.path());
        env::remove_var("TEHAS_ADAPTER_API");
        let (bot, wright) = (
            env::var("TEHAS_BOT_LOGIN"),
            env::var("TEHAS_MILLWRIGHT_LOGIN"),
        );
        env::remove_var("TEHAS_BOT_LOGIN");
        env::remove_var("TEHAS_MILLWRIGHT_LOGIN");
        assert_eq!(got, Ok("ghs_new".to_string()));
        assert_eq!(
            fs::read_to_string(d.join("installation")).unwrap(),
            "acme 77\n"
        );
        assert_eq!(
            fs::read_to_string(d.join("login")).unwrap(),
            "acme-factory[bot]\n"
        );
        assert_eq!(bot.as_deref(), Ok("acme-factory[bot]"));
        assert_eq!(wright.as_deref(), Ok("someone"));
    }

    const MINTED: (&str, u16, &str) = (
        "POST /app/installations/77/access_tokens",
        201,
        r#"{"token":"ghs_new","expires_at":"2099-01-01T00:00:00Z"}"#,
    );

    #[test]
    fn a_new_token_follows_a_renamed_app() {
        let d = dir("renamed");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        fs::write(d.join("login"), "acme-old[bot]\n").unwrap();
        let f = fake(&[SLUG, MINTED, BOT]);
        let line = format!("5 acme-old[bot] {}\n", f.url);
        fs::write(d.join("login.app"), line).unwrap();
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        env::set_var("TEHAS_BOT_LOGIN", "acme-old[bot]");
        env::set_var("TEHAS_MILLWRIGHT_LOGIN", "someone");
        env::set_var("TEHAS_ADAPTER_API", &f.url);
        let got = token(&app, &d.join("tokens"), d.path(), &writer(), None, d.path());
        env::remove_var("TEHAS_ADAPTER_API");
        let (bot, wright) = (
            env::var("TEHAS_BOT_LOGIN"),
            env::var("TEHAS_MILLWRIGHT_LOGIN"),
        );
        env::remove_var("TEHAS_BOT_LOGIN");
        env::remove_var("TEHAS_MILLWRIGHT_LOGIN");
        assert_eq!(got, Ok("ghs_new".to_string()));
        assert_eq!(
            fs::read_to_string(d.join("login")).unwrap(),
            "acme-factory[bot]\n"
        );
        assert_eq!(bot.as_deref(), Ok("acme-factory[bot]"));
        assert_eq!(wright.as_deref(), Ok("someone"));
    }

    #[test]
    fn a_renamed_app_keeps_its_user_id_and_tries_again_until_it_is_written() {
        let d = dir("renamed-id");
        let app = app_of(&d);
        let lookup = Home::new(d.path()).token_dir(TokenDir::App);
        fs::create_dir_all(&lookup).unwrap();
        fs::write(lookup.join("login"), "acme-old[bot]\n").unwrap();
        let ids = d.join(tehas_core::accounts::FILE);
        fs::write(&ids, "acme-old[bot] 903\n").unwrap();
        // A pair that cannot be written leaves the old login kept: here a
        // directory stands where the new file is written first.
        let tmp = ids.with_extension(format!("tmp{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let f = fake(&[SLUG, BOT]);
        let line = format!("5 acme-old[bot] {}\n", f.url);
        fs::write(lookup.join("login.app"), line).unwrap();
        let got = against(&f, || app.login_now(&lookup, "ghs_new"));
        assert_eq!(got.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(fs::read_to_string(&ids).unwrap(), "acme-old[bot] 903\n");
        assert_eq!(
            fs::read_to_string(lookup.join("login")).unwrap(),
            "acme-old[bot]\n"
        );
        // The next token sees the rename again and records the id first.
        fs::remove_dir_all(&tmp).unwrap();
        let got = against(&f, || app.login_now(&lookup, "ghs_new"));
        assert_eq!(got.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(
            fs::read_to_string(&ids).unwrap(),
            "code-host acme-factory[bot] 903\ncode-host acme-old[bot] 903\n"
        );
        assert_eq!(
            fs::read_to_string(lookup.join("login")).unwrap(),
            "acme-factory[bot]\n"
        );
    }

    /// GitHub's answer for the bot of [`SLUG`]'s app.
    const BOT: (&str, u16, &str) = (
        "GET /users/acme-factory%5Bbot%5D",
        200,
        r#"{"login":"acme-factory[bot]","id":903,"type":"Bot"}"#,
    );
    const BOT_DOWN: (&str, u16, &str) = (BOT.0, 502, "");
    const OLD_PAIR: &str = "code-host acme-old[bot] 7001\n";

    /// A home whose app's login is kept, and app 5 in its settings.
    struct Kept {
        d: TestDir,
        lookup: PathBuf,
        app: App,
    }

    impl Kept {
        /// `login` kept, for `app` where one is given, and the pairs `ids`.
        fn new(name: &str, login: &str, app: Option<&str>, ids: &str) -> Kept {
            let d = dir(name);
            let lookup = Home::new(d.path()).token_dir(TokenDir::App);
            fs::create_dir_all(&lookup).unwrap();
            fs::write(lookup.join("login"), format!("{login}\n")).unwrap();
            if let Some(app) = app {
                fs::write(lookup.join("login.app"), format!("{app} {login}\n")).unwrap();
            }
            fs::write(d.join(tehas_core::accounts::FILE), ids).unwrap();
            let app = app_of(&d);
            Kept { d, lookup, app }
        }

        /// One new token's look at the login: how often GitHub was asked for
        /// the user id. Each fake has its own address, so the line of the app
        /// is given the one it is asked at, and has it off again after.
        fn look(&self, routes: &[(&str, u16, &str)]) -> usize {
            self.look_as("acme-factory[bot]", routes)
        }

        fn look_as(&self, login: &str, routes: &[(&str, u16, &str)]) -> usize {
            let f = fake(routes);
            let file = self.lookup.join("login.app");
            let at = format!(" {}\n", f.url);
            if let Ok(line) = fs::read_to_string(&file) {
                fs::write(&file, line.replace('\n', &at)).unwrap();
            }
            let got = against(&f, || self.app.login_now(&self.lookup, "ghs_new"));
            assert_eq!(got.as_deref(), Some(login));
            if let Ok(line) = fs::read_to_string(&file) {
                assert!(line.ends_with(&at), "{line}");
                fs::write(&file, line.replace(&at, "\n")).unwrap();
            }
            for (bearer, curls) in f.asked.lock().unwrap().iter() {
                assert_eq!(bearer, "Bearer ghs_new");
                assert!(curls.contains(&f.url), "the ask is not seen: {curls}");
                assert!(!curls.contains("ghs_new"), "{curls}");
            }
            let asks = f.asked.lock().unwrap().len();
            asks
        }

        fn ids(&self) -> String {
            fs::read_to_string(self.d.join(tehas_core::accounts::FILE)).unwrap()
        }

        fn line(&self, name: &str) -> String {
            fs::read_to_string(self.lookup.join(name)).unwrap_or_default()
        }
    }

    /// Another app by hand, and one not known, as in a home of before the
    /// line: each login gets the id GitHub gives it, never the old one's.
    #[test]
    fn a_new_login_of_an_app_not_known_as_the_same_gets_its_own_user_id() {
        for (name, app) in [("other-app", Some("4")), ("no-app-kept", None)] {
            let k = Kept::new(name, "acme-old[bot]", app, OLD_PAIR);
            assert_eq!(k.look(&[SLUG, BOT]), 1, "{name}");
            assert_eq!(
                k.ids(),
                format!("code-host acme-factory[bot] 903\n{OLD_PAIR}"),
                "{name}"
            );
            assert_eq!(k.line("login"), "acme-factory[bot]\n", "{name}");
            assert_eq!(k.line("login.app"), "5 acme-factory[bot]\n", "{name}");
        }
    }

    /// The line answers for its own login alone: a version that does not
    /// write it changed the login since.
    #[test]
    fn an_app_kept_for_another_login_is_not_known() {
        let k = Kept::new("stale-app", "acme-old[bot]", None, OLD_PAIR);
        fs::write(k.lookup.join("login.app"), "5 acme-older[bot]\n").unwrap();
        assert_eq!(k.look(&[SLUG, BOT]), 1);
        assert!(k.ids().contains("acme-factory[bot] 903\n"), "{}", k.ids());
    }

    /// A rename asks once, also where the app is known: the pair of the old
    /// login may be the id of an account that took the freed name since.
    #[test]
    fn a_rename_asks_once_and_carries_no_pair_of_the_old_login() {
        let stranger = "code-host acme-old[bot] 666\n";
        let k = Kept::new("same-app", "acme-old[bot]", Some("5"), stranger);
        assert_eq!(k.look(&[SLUG, BOT]), 1);
        let now = format!("code-host acme-factory[bot] 903\n{stranger}");
        assert_eq!(k.ids(), now);
        assert_eq!(k.line("login.app"), "5 acme-factory[bot]\n");
        assert_eq!(k.look(&[SLUG, BOT]), 0);
        assert_eq!(k.ids(), now);
    }

    #[test]
    fn a_user_id_not_read_or_not_written_records_nothing_and_the_next_token_asks_again() {
        let k = Kept::new("id-down", "acme-old[bot]", Some("4"), OLD_PAIR);
        let foreign = (BOT.0, 200, r#"{"login":"acme-factory","id":904}"#);
        let zero = (BOT.0, 200, r#"{"login":"acme-factory[bot]","id":0}"#);
        for answer in [BOT_DOWN, foreign, zero] {
            assert_eq!(k.look(&[SLUG, answer]), 1);
            assert_eq!(k.ids(), OLD_PAIR);
            assert_eq!(k.line("login"), "acme-old[bot]\n");
            assert_eq!(k.line("login.app"), "4 acme-old[bot]\n");
        }
        // Nor does one that cannot be written: a directory stands where the
        // new file is written first.
        let ids = k.d.join(tehas_core::accounts::FILE);
        let tmp = ids.with_extension(format!("tmp{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        assert_eq!(k.look(&[SLUG, BOT]), 1);
        assert_eq!(k.ids(), OLD_PAIR);
        assert_eq!(k.line("login"), "acme-old[bot]\n");
        fs::remove_dir_all(&tmp).unwrap();
        assert_eq!(k.look(&[SLUG, BOT]), 1);
        assert!(k.ids().contains("acme-factory[bot] 903\n"), "{}", k.ids());
        assert_eq!(k.line("login"), "acme-factory[bot]\n");
    }

    /// Two apps swapped back find the pair of before. A pair with another id
    /// is a person's to replace: the login is kept, so the settings name it
    /// and the command the line gives records the new id.
    #[test]
    fn a_recorded_id_of_the_new_login_stays_until_a_person_accepts_the_new_one() {
        for (name, id) in [("swapped-back", 903), ("wrong-pair", 7001)] {
            let had = format!("code-host acme-factory[bot] {id}\n{OLD_PAIR}");
            let k = Kept::new(name, "acme-old[bot]", Some("4"), &had);
            assert_eq!(k.look(&[SLUG, BOT]), 1, "{name}");
            assert_eq!(k.ids(), had, "{name}");
            let login = k.line("login").trim_end().to_string();
            assert_eq!(login, "acme-factory[bot]", "{name}");
            let pairs = tehas_core::accounts::load(k.d.path()).unwrap().ids;
            let named = [login];
            let (now, _) =
                crate::ids::record(&named, &pairs, &named, &mut |_| crate::ids::Asked::Id(903))
                    .unwrap();
            assert_eq!(now["acme-factory[bot]"], 903, "{name}");
        }
    }

    /// The app renamed once more, and GitHub's answer for its bot.
    const THIRD: (&str, u16, &str) = ("GET /app", 200, r#"{"slug":"acme-third"}"#);
    const THIRD_BOT: (&str, u16, &str) = (
        "GET /users/acme-third%5Bbot%5D",
        200,
        r#"{"login":"acme-third[bot]","id":903,"type":"Bot"}"#,
    );

    /// An id on record that GitHub does not give is asked and said again at
    /// each token, and never carried on by a rename: after a swap to a login
    /// with a wrong pair, and for the wrong pair of a login that stands in a
    /// home of before the line. Once accepted, the app is known.
    #[test]
    fn an_id_nobody_accepted_is_asked_again_and_not_carried_by_a_rename() {
        let had = format!("code-host acme-factory[bot] 7001\n{OLD_PAIR}");
        for (name, login, app) in [
            ("swap-rename", "acme-old[bot]", Some("4")),
            ("standing-wrong", "acme-factory[bot]", None),
            ("standing-other", "acme-factory[bot]", Some("4")),
        ] {
            let k = Kept::new(name, login, app, &had);
            for _ in 0..2 {
                assert_eq!(k.look(&[SLUG, BOT]), 1, "{name}");
                assert_eq!(k.ids(), had, "{name}");
                assert_eq!(k.line("login"), "acme-factory[bot]\n", "{name}");
                assert_eq!(k.line("login.app"), "", "{name}");
            }
            assert_eq!(
                k.look_as("acme-third[bot]", &[THIRD, THIRD_BOT]),
                1,
                "{name}"
            );
            assert!(
                k.ids().contains("acme-third[bot] 903\n"),
                "{name}: {}",
                k.ids()
            );
            assert_eq!(k.line("login.app"), "5 acme-third[bot]\n", "{name}");

            let k = Kept::new(&format!("{name}-yes"), login, app, &had);
            k.look(&[SLUG, BOT]);
            let ids = k.d.join(tehas_core::accounts::FILE);
            fs::write(&ids, "code-host acme-factory[bot] 903\n").unwrap();
            assert_eq!(k.look(&[SLUG, BOT]), 1, "{name}");
            assert_eq!(k.line("login.app"), "5 acme-factory[bot]\n", "{name}");
            assert_eq!(k.look(&[SLUG, BOT]), 0, "{name}");
        }
    }

    /// A file of before keeps the bot under its bare name. With another id
    /// there, whose it is stays a person's to say: nothing is written, at a
    /// login that stands and at a new one, so the readers still stop and the
    /// record still names both ids. A bare pair that holds the bot's own id is
    /// the bot's.
    #[test]
    fn a_bare_pair_with_another_id_is_left_for_a_person() {
        let had = "code-host acme-factory 7001\n";
        for (name, login) in [
            ("bare-stands", "acme-factory[bot]"),
            ("bare-new", "acme-old[bot]"),
        ] {
            let k = Kept::new(name, login, None, had);
            for _ in 0..2 {
                assert_eq!(k.look(&[SLUG, BOT]), 1, "{name}");
                assert_eq!(k.ids(), had, "{name}");
                assert_eq!(k.line("login"), "acme-factory[bot]\n", "{name}");
                assert_eq!(k.line("login.app"), "", "{name}");
            }
            assert!(tehas_core::accounts::settled(k.d.path()).is_err(), "{name}");
            let pairs = tehas_core::accounts::load(k.d.path()).unwrap().ids;
            let named = ["acme-factory[bot]".to_string()];
            let said = crate::ids::record(&named, &pairs, &[], &mut |_| crate::ids::Asked::Id(903))
                .unwrap_err()
                .join("\n");
            assert!(said.contains("903") && said.contains("7001"), "{said}");
        }
        let k = Kept::new(
            "bare-same",
            "acme-factory[bot]",
            None,
            "code-host acme-factory 903\n",
        );
        assert_eq!(k.look(&[SLUG, BOT]), 1);
        assert!(k.ids().contains("acme-factory[bot] 903\n"), "{}", k.ids());
        assert_eq!(k.line("login.app"), "5 acme-factory[bot]\n");
    }

    /// The bare pair is an account's of that name, and no bot's, where the
    /// settings list the name and GitHub gives the account that very id.
    #[test]
    fn a_bare_pair_of_a_listed_account_does_not_hold_the_bot_back() {
        const ORG: &str = "GET /users/acme-factory";
        let had = "code-host acme-factory 7001\n";
        for (name, listed, org, written) in [
            ("listed", "alice Acme-Factory", 7001, true),
            ("listed-other", "alice acme-factory", 7002, false),
            ("not-listed", "alice", 7001, false),
        ] {
            let k = Kept::new(name, "acme-factory[bot]", None, had);
            let org = format!(r#"{{"login":"acme-factory","id":{org}}}"#);
            let f = fake(&[SLUG, BOT, (ORG, 200, &org)]);
            against(&f, || {
                env::set_var("TEHAS_ALLOWED_LABELERS", listed);
                k.app.login_now(&k.lookup, "ghs_new");
                env::remove_var("TEHAS_ALLOWED_LABELERS");
            });
            let now = k.ids();
            assert!(now.contains(had), "{name}: {now}");
            assert_eq!(now.contains("[bot] 903\n"), written, "{name}: {now}");
            assert_eq!(k.line("login.app").is_empty(), !written, "{name}");
        }
    }

    /// The first token after an update looks at the id of the login that
    /// stands and keeps its app; no later one asks. An id not read keeps no
    /// app, so the next token asks. Another app that took the same login is
    /// another account.
    #[test]
    fn a_standing_login_is_kept_for_its_app_once_its_id_is_seen() {
        let had = "code-host acme-factory[bot] 903\n";
        for (name, app) in [("first-run", None), ("same-login", Some("4"))] {
            let k = Kept::new(name, "acme-factory[bot]", app, had);
            let line = k.line("login.app");
            assert_eq!(k.look(&[SLUG, BOT_DOWN]), 1, "{name}");
            assert_eq!(k.line("login.app"), line, "{name}");
            for asked in [1, 0] {
                assert_eq!(k.look(&[SLUG, BOT]), asked, "{name}");
                assert_eq!(k.line("login.app"), "5 acme-factory[bot]\n", "{name}");
                assert_eq!(k.ids(), had, "{name}");
            }
        }
    }

    /// A rename to a login that has another id on record does not take it.
    #[test]
    fn a_rename_onto_a_recorded_login_keeps_its_id_for_a_person() {
        let other = format!("code-host acme-factory[bot] 7002\n{OLD_PAIR}");
        let k = Kept::new("rename-onto", "acme-old[bot]", Some("5"), &other);
        assert_eq!(k.look(&[SLUG, BOT]), 1);
        assert_eq!(k.ids(), other);
        assert_eq!(k.line("login.app"), "");
    }

    /// The same number at another code host is another app.
    #[test]
    fn an_app_kept_at_another_address_is_not_known() {
        let k = Kept::new("other-host", "acme-old[bot]", None, OLD_PAIR);
        let line = "5 acme-old[bot] http://127.0.0.1:1\n";
        fs::write(k.lookup.join("login.app"), line).unwrap();
        let f = fake(&[SLUG, BOT]);
        against(&f, || k.app.login_now(&k.lookup, "ghs_new"));
        assert!(k.ids().contains("acme-factory[bot] 903\n"), "{}", k.ids());
    }

    #[test]
    fn a_login_github_still_says_is_not_written_again() {
        let d = dir("login-same");
        let app = app_of(&d);
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let before = fs::metadata(d.join("login")).unwrap().ino();
        let f = fake(&[SLUG]);
        let got = against(&f, || app.login_now(d.path(), "ghs_new"));
        assert_eq!(got.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(f.count("GET /app"), 1);
        assert_eq!(fs::metadata(d.join("login")).unwrap().ino(), before);
    }

    #[test]
    fn the_kept_login_stands_when_github_does_not_answer() {
        let d = dir("login-down");
        let app = app_of(&d);
        fs::write(d.join("login"), "acme-old[bot]\n").unwrap();
        let f = fake(&[("GET /app", 502, "")]);
        let got = against(&f, || app.login_now(d.path(), "ghs_new"));
        assert_eq!(got.as_deref(), Some("acme-old[bot]"));
        assert_eq!(
            fs::read_to_string(d.join("login")).unwrap(),
            "acme-old[bot]\n"
        );
    }

    #[test]
    fn a_login_in_the_wrong_shape_is_looked_up_again() {
        let d = dir("login-bad");
        let app = app_of(&d);
        fs::write(d.join("login"), "acme factory\n").unwrap();
        let f = fake(&[SLUG]);
        let got = against(&f, || app.login(d.path()));
        assert_eq!(got.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(f.count("GET /app"), 1);
    }

    // #3338: one law per caller. Each caller's token names exactly one
    // repository and exactly its permissions; the table is the one place
    // they are written. The host's own token asks no permission (#5118): what
    // the installation holds is its bound, the table only the manifest's.

    /// The body of the host's own ask.
    const HOST_ASK: &str = r#"{"repositories":["widget"]}"#;

    /// The words given, as `words` reads them.
    fn asked(given: &[&str]) -> Ask {
        words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>()).unwrap()
    }

    /// The body a caller's flags choose, with the directories its token is
    /// kept and looked up in.
    fn chosen_of(given: &[&str], read_only: bool) -> (String, TokenDir, TokenDir) {
        let (n, dir, lookup) = chosen(&asked(given), "acme/widget", "", read_only).unwrap();
        (n.body(), dir, lookup)
    }

    #[test]
    fn the_hosts_own_token_asks_no_permission_and_is_kept_in_the_apps_directory() {
        // The dispatcher, the cycle supervisor and the console ask with no
        // flag, through the gh shim, `token_env` and `access`'s console.
        // The ask names its repository (#5882) and no permission: GitHub
        // hands the token what the installation holds, so an App made without
        // Actions, Checks or commit statuses still gets its token (#5118).
        for read_only in [false, true] {
            let (body, dir, lookup) = chosen_of(&[], read_only);
            assert_eq!(body, HOST_ASK, "read only: {read_only}");
            assert_eq!((dir, lookup), (TokenDir::App, TokenDir::App));
        }
        assert_eq!(writer().body(), HOST_ASK);
    }

    #[test]
    fn the_manifest_keeps_the_whole_table_while_the_hosts_own_token_asks_none() {
        // The app's bound is the manifest and the installation's acceptance
        // of it, not the host's mint: the manifest still names every
        // permission the factory was made for, and the host's own ask
        // names none, so it can ask no more than the manifest gives.
        let manifest: Value =
            serde_json::from_str(&crate::setup::manifest::json("f", "u", "r", None)).unwrap();
        let table: serde_json::Map<String, Value> =
            tehas_adapter_api::stamp::permissions(tehas_ports::Scope::Full, false)
                .iter()
                .map(|(what, level)| (what.to_string(), Value::from(*level)))
                .collect();
        assert_eq!(manifest["default_permissions"], Value::Object(table));
        let (body, _, _) = chosen_of(&[], false);
        assert_eq!(body, HOST_ASK);
    }

    #[test]
    fn a_repository_that_is_not_owner_and_name_mints_nothing() {
        let bad = |given: &[&str], repo| chosen(&asked(given), repo, "", false).unwrap_err();
        assert!(bad(&[], "widget").starts_with("TEHAS_REPO (widget)"));
        assert!(bad(&["--read"], "").starts_with("TEHAS_REPO ()"));
    }

    #[test]
    fn every_ask_names_one_repository_and_no_more_than_the_manifest() {
        let manifest: Value =
            serde_json::from_str(&crate::setup::manifest::json("f", "u", "r", None)).unwrap();
        let rank = |level: &str| match level {
            "read" => 1,
            "write" => 2,
            _ => 99,
        };
        for ask in [
            Narrow::Scope(tehas_ports::Scope::Full),
            Narrow::Scope(tehas_ports::Scope::Session),
            Narrow::Scope(tehas_ports::Scope::Files),
            Narrow::Scope(tehas_ports::Scope::Read),
        ] {
            for read_only in [false, true] {
                let n = narrowing("acme/widget", ask, read_only).unwrap();
                let body: Value = serde_json::from_str(&n.body()).unwrap();
                if ask == Narrow::Scope(tehas_ports::Scope::Full) {
                    // The host's own token asks no permission: the manifest and
                    // the installation's acceptance of it are its bound,
                    // and a list pinned at the mint would refuse the token
                    // on an App the wizard made with fewer permissions.
                    assert_eq!(body.to_string(), HOST_ASK, "{ask:?}");
                    continue;
                }
                let keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
                assert_eq!(keys, ["permissions", "repositories"], "{ask:?}");
                assert_eq!(
                    body["repositories"],
                    serde_json::json!(["widget"]),
                    "{ask:?}"
                );
                let permissions = body["permissions"].as_object().unwrap();
                assert!(!permissions.is_empty(), "{ask:?}");
                for (what, level) in permissions {
                    let most = manifest["default_permissions"][what].as_str().unwrap_or("");
                    assert!(
                        rank(level.as_str().unwrap()) <= rank(most) && !most.is_empty(),
                        "{ask:?} asks {what} {level}, the manifest gives {most}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_name_cannot_end_its_own_string_in_the_body() {
        for bad in [
            "acme/wid\"get",
            "acme/a b",
            "acme/w}",
            "acme/w,",
            "a\"/w",
            "acme/w/x",
        ] {
            assert_eq!(
                Narrowing::of(bad, tehas_ports::Scope::Full, false),
                None,
                "{bad}"
            );
        }
        let n = Narrowing::of("a-b_c.d/e-f_g.h", tehas_ports::Scope::Files, false).unwrap();
        let body: Value = serde_json::from_str(&n.body()).unwrap();
        assert_eq!(body["repositories"], serde_json::json!(["e-f_g.h"]));
    }

    #[test]
    fn the_read_flag_is_an_argument_and_one_token_is_named_at_a_time() {
        assert_eq!(
            asked(&["--read", "--check"]),
            Ask {
                read: true,
                check: true,
                ..Ask::default()
            }
        );
        let words_of =
            |given: &[&str]| words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        for two in [
            ["--read", "--cycle"],
            ["--session", "--read"],
            ["--read", "--read"],
        ] {
            assert_eq!(words_of(&two), Err(64), "{two:?}");
        }
    }

    /// The read scope reads contents, issues and pull requests alone, for
    /// the plugin gate's lender (10.4); the MCP server and the other
    /// callers lend none. Nothing is written, whatever the instance's
    /// read-only setting.
    #[test]
    fn the_read_scope_reads_contents_issues_and_pull_requests_alone() {
        for read_only in [false, true] {
            assert_eq!(
                tehas_adapter_api::stamp::permissions(tehas_ports::Scope::Read, read_only),
                [
                    ("contents", "read"),
                    ("issues", "read"),
                    ("pull_requests", "read")
                ]
            );
            let n = Narrowing::of("acme/widget", tehas_ports::Scope::Read, read_only).unwrap();
            assert_eq!(
                n.body(),
                r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#
            );
        }
    }

    /// The push ask writes contents alone: the factory's git pushes the
    /// product's branch and needs nothing wider, and a read ask never
    /// carries it (tehas-app/tehas-factory#5560).
    #[test]
    fn the_push_ask_writes_contents_alone() {
        let n = Narrowing::push("acme/widget").unwrap();
        assert_eq!(
            n.body(),
            r#"{"repositories":["widget"],"permissions":{"contents":"write"}}"#
        );
    }

    // #5226: one program asks for tokens. One law holds the table of the
    // asks, one holds the refusals, and the shipped entry says what the
    // mint row carries.

    /// The manager's table: `--cycle` mints with the session scope, and
    /// the cycle of a read-only instance with the read scope; `--session`
    /// with session, `--read` with read, and the
    /// bare ask with full. Each is kept apart from the others, the
    /// cycle's folder and the session's apart though the table is one.
    #[test]
    fn one_table_laws_each_ask_its_scope_body_and_folder() {
        use tehas_ports::Scope;
        /// One row of the manager's table: the words, the read-only ask,
        /// the scope, the mint body, and the kept and looked-up folders.
        type Row = (
            &'static [&'static str],
            bool,
            Narrow,
            &'static str,
            TokenDir,
            TokenDir,
        );
        let three = r#"{"repositories":["widget"],"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}"#;
        let read_three = r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#;
        let rows: &[Row] = &[
            (
                &[],
                false,
                Narrow::Scope(Scope::Full),
                HOST_ASK,
                TokenDir::App,
                TokenDir::App,
            ),
            (
                &["--cycle"],
                false,
                Narrow::Scope(Scope::Session),
                three,
                TokenDir::Cycle,
                TokenDir::App,
            ),
            (
                &["--cycle"],
                true,
                Narrow::Scope(Scope::Read),
                read_three,
                TokenDir::Cycle,
                TokenDir::App,
            ),
            (
                &["--session"],
                false,
                Narrow::Scope(Scope::Session),
                three,
                TokenDir::Session,
                TokenDir::App,
            ),
            (
                &["--read"],
                false,
                Narrow::Scope(Scope::Read),
                read_three,
                TokenDir::Access,
                TokenDir::App,
            ),
        ];
        for (given, read_only, ask, body, kept, lookup) in rows {
            let (n, dir, look) = chosen(&asked(given), "acme/widget", "", *read_only)
                .unwrap_or_else(|line| panic!("{given:?} read_only {read_only}: {line}"));
            assert_eq!(n.ask, *ask, "{given:?} read_only {read_only}");
            assert_eq!(n.body(), *body, "{given:?} read_only {read_only}");
            assert_eq!((dir, look), (*kept, *lookup), "{given:?}");
        }
        // The two kept tokens stay apart, though the table is one.
        let cycle = chosen(&asked(&["--cycle"]), "acme/widget", "", false).unwrap();
        let session = chosen(&asked(&["--session"]), "acme/widget", "", false).unwrap();
        assert_eq!(cycle.0, session.0, "one table");
        assert_ne!(
            cycle.1, session.1,
            "the cycles folder and the sessions, apart"
        );
    }

    /// The release ask (#5622): the Files body on the named release
    /// repository alone, kept in its own directory apart from the other
    /// tokens; the built-in repository is refused, since its releases are
    /// read as nobody and its name must never reach a mint.
    #[test]
    fn the_release_ask_narrows_to_the_release_repository_and_is_kept_apart() {
        let (n, dir, lookup) = chosen(
            &asked(&["--release"]),
            "acme/widget",
            "acme/releases",
            false,
        )
        .unwrap();
        assert_eq!(n.ask, Narrow::Scope(tehas_ports::Scope::Files));
        let body: Value = serde_json::from_str(&n.body()).unwrap();
        // The name alone, as the table's rows give it: the mint is the
        // installation's, and its repositories are named within it.
        assert_eq!(body["repositories"], serde_json::json!(["releases"]));
        assert_eq!(
            body["permissions"],
            serde_json::json!({"contents": "read"}),
            "the release read asks file reads alone"
        );
        assert_eq!((dir, lookup), (TokenDir::Release, TokenDir::Release));
        // The built-in repository never gets a token: its releases are
        // public and read as nobody.
        let pinned = tehas_core::release::pinned_repo().to_string();
        let line = chosen(&asked(&["--release"]), "acme/widget", &pinned, false).unwrap_err();
        assert!(line.contains("built into tehas"), "{line}");
        // A name that is not owner/name is refused before anything is minted.
        let line = chosen(&asked(&["--release"]), "acme/widget", "releases", false).unwrap_err();
        assert!(line.starts_with("TEHAS_RELEASE_REPO (releases)"), "{line}");
        let line = chosen(&asked(&["--release"]), "acme/widget", "", false).unwrap_err();
        assert!(line.starts_with("TEHAS_RELEASE_REPO ()"), "{line}");
    }

    /// The cycle and the cycle-merge scopes are refused: a mint of the
    /// token command never asks with them, and nothing turns them into a
    /// wider scope in silence.
    #[test]
    fn the_cycle_and_the_merge_scopes_are_refused_and_never_widened_in_silence() {
        use tehas_ports::Scope;
        for read_only in [false, true] {
            for scope in [Scope::Cycle, Scope::CycleMerge] {
                assert_eq!(
                    Narrowing::of("acme/widget", scope, read_only),
                    None,
                    "{scope:?} read_only {read_only}: refused, not answered with a wider body"
                );
                assert_eq!(
                    narrowing("acme/widget", Narrow::Scope(scope), read_only),
                    None,
                    "{scope:?} read_only {read_only}: refused at the one maker"
                );
            }
        }
    }

    /// The session scope carries the three of the shipped mint row, and
    /// reads the three when the instance reads.
    #[test]
    fn the_session_scope_writes_the_mint_rows_three_and_reads_the_three() {
        use tehas_ports::Scope;
        let table = |ro| tehas_adapter_api::stamp::permissions(Scope::Session, ro);
        assert_eq!(
            table(false),
            [
                ("contents", "write"),
                ("pull_requests", "write"),
                ("issues", "read")
            ]
        );
        assert_eq!(
            table(true),
            [
                ("contents", "read"),
                ("issues", "read"),
                ("pull_requests", "read")
            ]
        );
    }

    /// `--access` and `--login` go out: each answers its
    /// one line and exits 64. `--read` and `--release` are arguments —
    /// `--release` returns with the private release repository (#5622) —
    /// and still one token is named at a time.
    #[test]
    fn the_leaving_flags_answer_sixtyfour_and_the_coming_flags_are_arguments() {
        let words_of =
            |given: &[&str]| words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        for leaving in ["--access", "--login"] {
            assert_eq!(words_of(&[leaving]), Err(64), "{leaving} goes out");
        }
        for coming in ["--read", "--release"] {
            assert!(words_of(&[coming]).is_ok(), "{coming} is an argument");
        }
        assert_eq!(words_of(&["--cycle", "--read"]), Err(64));
        assert_eq!(words_of(&["--cycle", "--release"]), Err(64));
    }

    /// The shipped entry row for the mint carries contents write, pull
    /// requests write and issues read for the session ask, and nothing
    /// more: what the product's merge grant needs stands inside those
    /// three, so no mint asks wider.
    #[test]
    fn the_mint_row_of_the_entry_carries_the_three_the_merge_needs_and_no_more() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api/plugins-default"),
        )
        .unwrap();
        let entry: Value = serde_json::from_str(&text).unwrap();
        let rows = entry["entries"][0]["entry"]["reach"]["exact"]
            .as_array()
            .expect("the entry's rows");
        let mint = rows
            .iter()
            .find(|r| {
                r["method"] == "POST"
                    && r["path"]
                        .as_str()
                        .is_some_and(|p| p.ends_with("/access_tokens"))
            })
            .expect("the mint row");
        let session = &mint["grants"]["session"];
        let keys: Vec<_> = session.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["contents", "issues", "pull_requests"]);
        assert_eq!(session["contents"], "write");
        assert_eq!(session["issues"], "read");
        assert_eq!(session["pull_requests"], "write");
        // The merge grant merges the product's own pull request: its pull
        // requests write stands within the three, and asks no more.
        assert_eq!(mint["grants"]["session"]["pull_requests"], "write");
    }

    /// A folder kept for another project whose new note will not go: the
    /// old token goes first and the call hands out nothing at all, so
    /// the old token of the other project never answers under the new
    /// name (tehas-app/tehas-factory#5560).
    #[test]
    fn a_keep_that_fails_hands_out_no_old_token() {
        let d = dir("keep-fail");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        let tokens = d.join("tokens");
        fs::create_dir_all(&tokens).unwrap();
        fs::write(tokens.join("token"), "ghs_old\n").unwrap();
        fs::write(tokens.join("token.expires"), "2000000000\n").unwrap();
        // The note of another project stands as a folder: it can be
        // read by no hand and takes no new line.
        fs::create_dir(tokens.join("token.app")).unwrap();
        let f = fake(&[SLUG, MINTED]);
        let got = against(&f, || {
            token(
                &app,
                &tokens,
                d.path(),
                &writer(),
                Some("5 acme/widget"),
                d.path(),
            )
        });
        assert_eq!(got, Err(1), "a keep that fails hands out no token");
        assert!(
            !tokens.join("token").exists(),
            "the old token of the other project is gone, not kept under the new name"
        );
        assert!(
            tokens.join("token.app").is_dir(),
            "the new name never went where the old one stands"
        );
    }

    /// A removal of the old token that will not come down for a reason
    /// other than its absence ends the call, with one line, before the
    /// new name is written: the standing old token is never covered by a
    /// fresh name (tehas-app/tehas-factory#5560).
    #[test]
    fn a_removal_that_will_not_come_down_ends_the_mint_before_the_name() {
        let d = dir("removal-fail");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        let tokens = d.join("tokens");
        fs::create_dir_all(&tokens).unwrap();
        // The old token stands as a folder: no removal takes it down.
        fs::create_dir(tokens.join("token")).unwrap();
        fs::write(tokens.join("token.expires"), "2000000000\n").unwrap();
        fs::write(tokens.join("token.app"), "9 other/thing\n").unwrap();
        let f = fake(&[SLUG, MINTED]);
        let got = against(&f, || {
            token(
                &app,
                &tokens,
                d.path(),
                &writer(),
                Some("5 acme/widget"),
                d.path(),
            )
        });
        assert_eq!(got, Err(1), "a removal that fails ends the call");
        assert!(
            tokens.join("token").is_dir(),
            "the standing old token stays where it stands"
        );
        assert_eq!(
            fs::read_to_string(tokens.join("token.app")).unwrap(),
            "9 other/thing\n",
            "the new name was never written over the standing token"
        );
    }

    // Recorded request bodies, no network: what each caller's mint sends.
    #[test]
    fn each_callers_mint_sends_its_narrowing_and_nothing_else() {
        let d = dir("mint-bodies");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        const ROUTE: &str = "POST /app/installations/77/access_tokens";
        let f = fake(&[SLUG, MINTED_WITH_ID]);
        let asks = [
            (Narrow::Scope(tehas_ports::Scope::Full), false),
            (Narrow::Scope(tehas_ports::Scope::Session), false),
            (Narrow::Scope(tehas_ports::Scope::Session), true),
            (Narrow::Scope(tehas_ports::Scope::Files), false),
            (Narrow::Push, false),
        ];
        let made: Vec<_> = against(&f, || {
            asks.iter()
                .enumerate()
                .map(|(i, (ask, read_only))| {
                    let n = narrowing("acme/widget", *ask, *read_only).unwrap();
                    let got = token(&app, &d.join(format!("t{i}")), d.path(), &n, None, d.path());
                    (n, got)
                })
                .collect()
        });
        let sent = f.sent(ROUTE);
        assert_eq!(sent.len(), asks.len(), "{sent:?}");
        for ((n, got), body) in made.iter().zip(&sent) {
            assert_eq!(got, &Ok("ghs_new".to_string()));
            assert_eq!(body, &n.body());
            let body: Value = serde_json::from_str(body).unwrap();
            if n.ask == Narrow::Scope(tehas_ports::Scope::Full) {
                // The host's own mint asks no permission, so an
                // installation made with fewer is not refused for one it
                // was never given (#5118).
                assert_eq!(body.to_string(), HOST_ASK, "{:?}", n.ask);
                continue;
            }
            assert_eq!(body["repositories"], serde_json::json!(["widget"]));
        }
        assert_eq!(f.count(ROUTE), asks.len());
    }

    /// A lender made of full settings mints the adapter's reads on
    /// TEHAS_REPO, from the installation kept under TEHAS_HOME, and lends
    /// the token GitHub gave.
    #[test]
    fn a_lender_of_full_settings_mints_the_adapter_reads_and_lends_the_token() {
        let d = dir("lender-full");
        let app = app_of(&d);
        let kept = Home::new(d.path()).token_dir(TokenDir::App);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("installation"), "acme 77\n").unwrap();
        let home = d.path().display().to_string();
        let key = app.key.display().to_string();
        let settings = move |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_ADAPTER_APP_ID" => Some("5".to_string()),
            "TEHAS_ADAPTER_APP_KEY" => Some(key.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            _ => None,
        };
        let f = fake(&[MINTED_WITH_ID]);
        let mint_app = App::loaded_with(&settings);
        let narrowing =
            Narrowing::of("acme/widget", tehas_ports::Scope::Read, false).expect("a narrowing");
        let dir = kept.clone();
        let mint: Mint = Box::new(move |n: &Narrowing| {
            let installation = mint_app.installation(n.repo(), &dir)?;
            mint_app.mint(&installation, n)
        });
        let lent = against(&f, || Minted::new(narrowing, mint).lend());
        assert_eq!(lent.expect("a token").secret.expose(), "ghs_new");
        assert_eq!(
            f.sent("POST /app/installations/77/access_tokens"),
            [
                r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#
            ]
        );
    }

    /// The mint holds the project: an id the record does not name drops
    /// the token, and the words say the project was made again under its
    /// The mint that names one repository id, for the pin laws.
    const MINTED_WITH_ID: (&str, u16, &str) = (
        "POST /app/installations/77/access_tokens",
        201,
        r#"{"token":"ghs_new","expires_at":"2099-01-01T00:00:00Z","repositories":[{"id":222,"full_name":"acme/widget"}]}"#,
    );

    /// A store answer naming `id` (raw JSON) as the record, or answering none.
    fn store_answer(id: &str) -> String {
        format!(
            "#!/bin/sh\ncase \"$*\" in *--show*) printf '{{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":{id}}}\\n' ;; esac\n"
        )
    }

    /// The home the pin laws run in: the App's installation and login, a
    /// store of its own answering the record with `answer`, and the mint
    /// that names one repository id.
    fn pin_world(name: &str, answer: &str) -> (TestDir, Fake, App, PathBuf) {
        let d = dir(name);
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let lib = d.join("libexec");
        fs::create_dir_all(&lib).unwrap();
        let store = lib.join("store");
        fs::write(&store, answer).unwrap();
        fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
        let f = fake(&[SLUG, MINTED_WITH_ID]);
        (d, f, app, store)
    }

    /// The mint holds the project: an id the record does not name drops
    /// the token, and the words say the project was made again under its
    /// name, or the name moved (#5226).
    #[test]
    fn a_mint_of_a_foreign_project_drops_the_token_and_says_the_project_was_made_again() {
        let (d, f, app, _store) = pin_world("mint-pin-foreign", &store_answer("\"111\""));
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(
            got,
            Err(78),
            "a foreign id drops the token with the refusal"
        );
        assert!(
            !tokens.join("token").exists(),
            "the dropped token is kept nowhere"
        );
        assert_eq!(
            f.sent(MINTED_WITH_ID.0).len(),
            1,
            "the mint went out once, then refused"
        );
    }

    /// The mint of the recorded project answers, and so does a mint whose
    /// home carries no record: no record refuses nothing, unless the
    /// caller records.
    #[test]
    fn the_mint_of_the_recorded_project_answers_and_no_record_refuses_nothing() {
        let (d, f, app, store) = pin_world("mint-pin-recorded", &store_answer("\"222\""));
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(
            got,
            Ok("ghs_new".to_string()),
            "the id on record is its own"
        );
        // The same mint, with no id on record: it answers too.
        fs::write(&store, store_answer("null")).unwrap();
        let tokens = d.join("tokens-none");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_new".to_string()), "no record refuses nothing");
    }

    /// The adapter host's credential port as a law answers it: every mint
    /// answers `answer`, and each scope asked is noted.
    struct PortOfLaw {
        answer: tehas_ports::Got<tehas_ports::Minted>,
        asked: std::sync::Arc<std::sync::Mutex<Vec<tehas_ports::Scope>>>,
        untaken: Option<Untaken>,
        grants: Option<Vec<(String, String)>>,
        apps: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl HostPort for PortOfLaw {
        fn untaken(&self) -> Option<Untaken> {
            self.untaken
        }

        fn unconnected(&self) -> Option<String> {
            None
        }
    }

    impl tehas_ports::Reports for PortOfLaw {
        fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
            Ok(Vec::new())
        }
    }

    impl tehas_ports::Credentials for PortOfLaw {
        fn app(&mut self) -> tehas_ports::Got<tehas_ports::AppFacts> {
            self.apps.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let grants = self.grants.clone().ok_or(Outcome::Forbidden)?;
            let account = tehas_ports::Account::new(
                tehas_ports::Realm::CodeHost,
                tehas_ports::Login::new("acme-factory"),
                tehas_ports::AccountKind::Bot,
            );
            Ok(tehas_ports::AppFacts::new(account, grants, Vec::new()))
        }
        fn is_group(&mut self, _: &tehas_ports::Login) -> tehas_ports::Got<bool> {
            Err(Outcome::Forbidden)
        }
        fn mint(&mut self, scope: tehas_ports::Scope) -> tehas_ports::Got<tehas_ports::Minted> {
            self.asked.lock().unwrap().push(scope);
            self.answer.clone()
        }
        fn signed_in(
            &mut self,
            _: &tehas_ports::SignInCode,
            _: &tehas_ports::WebLink,
        ) -> tehas_ports::Got<tehas_ports::SignedIn> {
            Err(Outcome::Forbidden)
        }
        fn app_made(
            &mut self,
            _: &tehas_ports::SetupCode,
        ) -> tehas_ports::Got<tehas_ports::AppMade> {
            Err(Outcome::Forbidden)
        }
    }

    /// The law's port stands while this is held, and goes with it.
    struct PortHeld(
        std::sync::Arc<std::sync::Mutex<Vec<tehas_ports::Scope>>>,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
    );

    impl PortHeld {
        fn asked(&self) -> Vec<tehas_ports::Scope> {
            self.0.lock().unwrap().clone()
        }

        /// How many `app` calls the port was asked.
        fn apps(&self) -> usize {
            self.1.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    impl Drop for PortHeld {
        fn drop(&mut self) {
            clear_law_port();
        }
    }

    fn port_answers(answer: tehas_ports::Got<tehas_ports::Minted>) -> PortHeld {
        port_of_law(answer, None, None)
    }

    /// The law's port: every mint answers `answer`, the client saw the
    /// call `untaken` or taken, and `app` answers `grants` where given.
    fn port_of_law(
        answer: tehas_ports::Got<tehas_ports::Minted>,
        untaken: Option<Untaken>,
        grants: Option<Vec<(String, String)>>,
    ) -> PortHeld {
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let apps = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = asked.clone();
        let counted = apps.clone();
        let _ = take_told();
        set_law_port(move || {
            Box::new(PortOfLaw {
                answer: answer.clone(),
                asked: seen.clone(),
                untaken,
                grants: grants.clone(),
                apps: counted.clone(),
            })
        });
        PortHeld(asked, apps)
    }

    /// A token of the port: `scope` on `project`, whose id is `id`, good
    /// for an hour.
    fn port_token(
        token: &str,
        scope: tehas_ports::Scope,
        project: &str,
        id: &str,
    ) -> tehas_ports::Got<tehas_ports::Minted> {
        Ok(tehas_ports::Minted::new(
            tehas_ports::Token::new(
                tehas_ports::Secret::new(token),
                tehas_ports::At::new(time::now() + 3600),
            ),
            scope,
            tehas_ports::ProjectName::new(project),
            tehas_ports::ProjectId::new(id),
        ))
    }

    /// The direct road mints on the adapter host's credential port: the
    /// port's token is kept and answered, and the App mints nothing in
    /// this process (#5226).
    #[test]
    fn a_direct_mint_rides_the_credential_port_and_the_app_mints_nothing() {
        let (d, f, app, _store) = pin_world("port-mint", &store_answer("\"222\""));
        let port = port_answers(port_token(
            "ghs_port",
            tehas_ports::Scope::Full,
            "acme/widget",
            "222",
        ));
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_port".to_string()), "the port's token");
        assert_eq!(port.asked(), vec![tehas_ports::Scope::Full]);
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App minted nothing");
        assert_eq!(
            fs::read_to_string(tokens.join("token")).unwrap().trim_end(),
            "ghs_port",
            "the port's token is the kept one"
        );
    }

    /// A token the port minted for another id than the one on record is
    /// dropped with 78, and nothing is kept (#5226).
    #[test]
    fn a_port_mint_of_another_project_id_is_dropped() {
        let (d, f, app, _store) = pin_world("port-pin", &store_answer("\"111\""));
        let port = port_answers(port_token(
            "ghs_port",
            tehas_ports::Scope::Full,
            "acme/widget",
            "222",
        ));
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(78), "a foreign id drops the token");
        assert_eq!(port.asked().len(), 1, "the port was asked once");
        assert!(!tokens.join("token").exists(), "nothing is kept");
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "no second road mints");
    }

    /// A token of the port for another repository, of another scope, or
    /// in no token's shape is dropped, and nothing is kept (#5226).
    #[test]
    fn a_port_mint_for_another_repository_scope_or_shape_is_dropped() {
        let (d, f, app, _store) = pin_world("port-other", &store_answer("\"222\""));
        let wrong = [
            (
                port_token("ghs_port", tehas_ports::Scope::Full, "acme/other", "222"),
                78,
            ),
            (
                port_token("ghs_port", tehas_ports::Scope::Read, "acme/widget", "222"),
                1,
            ),
            (
                port_token("ghs port", tehas_ports::Scope::Full, "acme/widget", "222"),
                1,
            ),
        ];
        for (n, (answer, rc)) in wrong.into_iter().enumerate() {
            let port = port_answers(answer);
            let tokens = d.join(format!("tokens-{n}"));
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            assert_eq!(got, Err(rc), "answer {n} is dropped");
            assert_eq!(port.asked().len(), 1, "answer {n}: the port was asked");
            assert!(!tokens.join("token").exists(), "answer {n}: nothing kept");
        }
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "no second road mints");
    }

    /// The host's refusal is the answer: the App mints nothing in this
    /// process after it (#5226).
    #[test]
    fn a_refusal_of_the_host_mints_nothing_in_this_process() {
        let (d, f, app, _store) = pin_world("port-refused", &store_answer("\"222\""));
        let port = port_answers(Err(Outcome::Forbidden));
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1), "the refusal stands");
        assert_eq!(port.asked().len(), 1);
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "no second road mints");
        assert!(!tokens.join("token").exists(), "nothing is kept");
    }

    /// Where no adapter host takes the call, or the host serves no
    /// credential port, the App mints in this process, held to the
    /// record as before, and one line says why and over what: the road
    /// of a host updated from 2.1 (#5226).
    #[test]
    fn an_unreached_host_leaves_the_mint_to_the_app() {
        let (d, f, app, _store) = pin_world("port-unreached", &store_answer("\"222\""));
        let unreached = [
            (
                Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::No,
                },
                Untaken::NoConnection,
                "no adapter host took the call on its socket",
            ),
            (
                Outcome::Refused(tehas_ports::Refusal::Unsupported),
                Untaken::NoPort,
                "the adapter host does not serve the credential port",
            ),
        ];
        for (n, (why, untaken, said)) in unreached.into_iter().enumerate() {
            let port = port_of_law(Err(why), Some(untaken), None);
            let tokens = d.join(format!("tokens-{n}"));
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            assert_eq!(got, Ok("ghs_new".to_string()), "case {n}: the App's");
            assert_eq!(port.asked(), vec![tehas_ports::Scope::Full], "case {n}");
            assert_eq!(
                take_told(),
                vec![format!("tehas: {said}, so the adapter's app mints the token in this process for acme/widget alone, with every permission it holds")],
                "case {n}: the fallback says so"
            );
        }
        assert_eq!(f.count(MINTED_WITH_ID.0), 2, "the App minted each time");
    }

    /// With no socket directory set no adapter host is asked: the App
    /// mints in this process and the one line says why (#5226).
    #[test]
    fn with_no_socket_directory_the_app_mints_and_says_why() {
        let (d, f, app, _store) = pin_world("port-no-socket", &store_answer("\"222\""));
        let _ = take_told();
        let tokens = d.join("tokens");
        let got = against(&f, || {
            env::remove_var(operator::SOCK_DIR);
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_new".to_string()), "the App's");
        assert_eq!(f.count(MINTED_WITH_ID.0), 1, "the App minted");
        assert_eq!(
            take_told(),
            vec!["tehas: TEHAS_ADAPTER_SOCK_DIR is not set: no adapter host is asked, so the adapter's app mints the token in this process for acme/widget alone, with every permission it holds".to_string()],
        );
    }

    /// A host that took the call and failed ends the command with its
    /// own line: a plugin it could not mount, or GitHub it could not
    /// reach, answers as a host never reached does, and the App mints
    /// nothing in this process after it and nothing is kept (#5226).
    #[test]
    fn a_host_that_took_the_call_and_reached_nothing_ends_it() {
        let (d, f, app, _store) = pin_world("port-taken", &store_answer("\"222\""));
        let port = port_of_law(
            Err(Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            }),
            None,
            None,
        );
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1), "the host's failure stands");
        assert_eq!(port.asked().len(), 1);
        assert_eq!(
            take_told(),
            vec!["tehas: the adapter host gave no token on acme/widget: the site could not be reached".to_string()],
            "the host's line alone"
        );
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App minted nothing");
        assert!(!tokens.join("token").exists(), "nothing is kept");
    }

    /// The host's own refusal answered as unsupported, from a host that
    /// serves the credential port, ends the command: only a host with
    /// no credential port leaves the mint to the App (#5226).
    #[test]
    fn an_unsupported_refusal_of_a_host_that_took_the_call_ends_it() {
        let (d, f, app, _store) = pin_world("port-taken-unsupported", &store_answer("\"222\""));
        let port = port_of_law(
            Err(Outcome::Refused(tehas_ports::Refusal::Unsupported)),
            None,
            None,
        );
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1), "the refusal stands");
        assert_eq!(port.asked().len(), 1);
        assert_eq!(
            take_told(),
            vec![
                "tehas: the adapter host gave no token on acme/widget: refused: not supported here"
                    .to_string()
            ],
        );
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App minted nothing");
        assert!(!tokens.join("token").exists(), "nothing is kept");
    }

    /// An App without contents, issues or pull_requests write gets no
    /// host token from the adapter host, and the line names the write it
    /// lacks (#5226).
    #[test]
    fn an_app_without_the_hosts_writes_is_told_so() {
        let (d, f, app, _store) = pin_world("port-writes", &store_answer("\"222\""));
        let grants = [
            ("contents", "write"),
            ("issues", "read"),
            ("pull_requests", "write"),
            ("metadata", "read"),
        ]
        .map(|(n, l)| (n.to_string(), l.to_string()))
        .to_vec();
        let port = port_of_law(
            Err(Outcome::Unread(Unread::Inconsistent)),
            None,
            Some(grants),
        );
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1));
        assert_eq!(port.asked().len(), 1);
        assert_eq!(
            take_told(),
            vec!["tehas: the adapter's app may not write issues on acme/widget: the adapter host mints the host's token only for an app with contents, issues and pull_requests write".to_string()],
        );
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App minted nothing");
        assert!(!tokens.join("token").exists(), "nothing is kept");
    }

    /// Only a refusal that can mean a missing write asks the App's
    /// permissions after a failed mint of the host's own token: a time
    /// out, an unreachable site, a spent budget or a key the site will
    /// not take ends with the host's own line, and asks nothing more
    /// (tehas-app/tehas-factory#5638).
    #[test]
    fn only_a_refusal_asks_which_write_the_app_lacks() {
        let (d, f, app, _store) = pin_world("port-writes-asked", &store_answer("\"222\""));
        let grants = [("contents", "write"), ("issues", "read")]
            .map(|(n, l)| (n.to_string(), l.to_string()))
            .to_vec();
        let not_a_refusal = [
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            },
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
            Outcome::SignedOut,
            Outcome::Spent {
                pool: tehas_ports::Pool::Calls,
                until: tehas_ports::At::new(1_797_786_000),
            },
        ];
        for (n, why) in not_a_refusal.into_iter().enumerate() {
            let port = port_of_law(Err(why.clone()), None, Some(grants.clone()));
            let tokens = d.join(format!("tokens-{n}"));
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            assert_eq!(got, Err(1), "case {n}");
            assert_eq!(port.apps(), 0, "case {n}: the App's permissions were asked");
            // A used-up limit is told with its time, which its line lacks.
            let line = match why {
                Outcome::Spent { .. } => {
                    "the limit of GitHub on requests is used up until 2026-12-20T17:00:00Z"
                }
                _ => why.line(),
            };
            assert_eq!(
                take_told(),
                vec![format!(
                    "tehas: the adapter host gave no token on acme/widget: {line}"
                )],
                "case {n}"
            );
        }
        for (n, why) in [
            Outcome::Forbidden,
            Outcome::Refused(tehas_ports::Refusal::ReadOnly),
            Outcome::Unread(Unread::Inconsistent),
        ]
        .into_iter()
        .enumerate()
        {
            let port = port_of_law(Err(why), None, Some(grants.clone()));
            let tokens = d.join(format!("tokens-refused-{n}"));
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            assert_eq!(got, Err(1), "refusal {n}");
            assert_eq!(
                port.apps(),
                1,
                "refusal {n}: the permissions are asked once"
            );
            assert_eq!(
                take_told(),
                vec!["tehas: the adapter's app may not write issues, pull_requests on acme/widget: the adapter host mints the host's token only for an app with contents, issues and pull_requests write".to_string()],
                "refusal {n}"
            );
        }
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App minted nothing");
    }

    /// A token the App minted in this process with the host's bare ask,
    /// because no adapter host took the call, is named at each hand-out
    /// for as long as it is kept; a token of the port that replaces it
    /// takes the mark down, and is handed out without the line
    /// (tehas-app/tehas-factory#5638).
    #[test]
    fn a_wide_token_kept_after_a_fallback_is_named_at_each_hand_out() {
        let (d, f, app, _store) = pin_world("port-wide", &store_answer("\"222\""));
        let tokens = d.join("tokens");
        {
            let _port = port_of_law(
                Err(Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::No,
                }),
                Some(Untaken::NoConnection),
                None,
            );
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            assert_eq!(got, Ok("ghs_new".to_string()), "the App's");
            assert!(tokens.join(WIDE_MARK).exists(), "the wide token is marked");
            let _ = take_told();
            for n in 0..2 {
                let got = against(&f, || {
                    token(&app, &tokens, d.path(), &writer(), None, d.path())
                });
                assert_eq!(got, Ok("ghs_new".to_string()), "hand-out {n}: the kept one");
                assert_eq!(take_told(), vec![WIDE_LINE.to_string()], "hand-out {n}");
            }
        }
        assert_eq!(f.count(MINTED_WITH_ID.0), 1, "the App minted once");
        // A narrowed ask of the fallback is no wide token: no mark.
        let session = Narrowing::of("acme/widget", tehas_ports::Scope::Session, false).unwrap();
        let narrow = d.join("tokens-narrow");
        {
            let _port = port_of_law(
                Err(Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::No,
                }),
                Some(Untaken::NoConnection),
                None,
            );
            let got = against(&f, || {
                token(&app, &narrow, d.path(), &session, None, d.path())
            });
            assert!(got.is_ok(), "{got:?}");
            assert!(
                !narrow.join(WIDE_MARK).exists(),
                "a narrowed token is not wide"
            );
        }
        // The port's token replaces the wide one once it ends, and the
        // mark comes down with it.
        fs::write(tokens.join("token.expires"), (time::now() + 60).to_string()).unwrap();
        let _port = port_answers(port_token(
            "ghs_port",
            tehas_ports::Scope::Full,
            "acme/widget",
            "222",
        ));
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_port".to_string()));
        assert!(!tokens.join(WIDE_MARK).exists(), "the mark came down");
        let _ = take_told();
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_port".to_string()));
        assert!(
            take_told().is_empty(),
            "the port's token is handed out unnamed"
        );
    }

    /// A wide token kept from a fallback is handed out only after one ask
    /// of the adapter host (tehas-app/tehas-factory#5697). Where no host
    /// takes the call, or no socket directory is named, the kept token
    /// goes out as it stands, with its line and no other, and the App
    /// mints nothing more. A host that takes the call and refuses ends
    /// the hand-out with its own line and the kept token stays. At the
    /// first hand-out after a host answers, its token replaces the kept
    /// one, the mark comes down and no line names it.
    #[test]
    fn a_wide_token_kept_from_a_fallback_is_replaced_once_a_host_takes_the_call() {
        let (d, f, app, _store) = pin_world("port-wide-replaced", &store_answer("\"222\""));
        let tokens = d.join("tokens");
        let untaken = || {
            port_of_law(
                Err(Outcome::Unavailable {
                    why: Passing::Unreachable,
                    sent: Sent::No,
                }),
                Some(Untaken::NoConnection),
                None,
            )
        };
        let hand_out = || {
            against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            })
        };
        {
            let _port = untaken();
            assert_eq!(hand_out(), Ok("ghs_new".to_string()), "the App's");
            assert!(tokens.join(WIDE_MARK).exists(), "the wide token is marked");
            let _ = take_told();
            let port = untaken();
            assert_eq!(hand_out(), Ok("ghs_new".to_string()), "the kept one");
            assert_eq!(
                port.asked(),
                vec![tehas_ports::Scope::Full],
                "the host was asked once before the hand-out"
            );
            assert_eq!(take_told(), vec![WIDE_LINE.to_string()]);
        }
        // No socket directory is named at all: no host is asked, and the
        // kept token goes out with its line.
        let got = against(&f, || {
            assert!(env::var_os(operator::SOCK_DIR).is_none());
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_new".to_string()), "no directory: the kept one");
        assert_eq!(take_told(), vec![WIDE_LINE.to_string()]);
        // A host that takes the call and refuses: its line ends the
        // hand-out, and the kept token and its mark stay as they were.
        {
            let port = port_answers(Err(Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            }));
            assert_eq!(hand_out(), Err(1), "a refusal hands out no wide token");
            assert_eq!(port.asked().len(), 1);
            assert_eq!(
                take_told(),
                vec![format!(
                    "tehas: the adapter host gave no token on acme/widget: {}",
                    Outcome::Unavailable {
                        why: Passing::Timeout,
                        sent: Sent::Maybe,
                    }
                    .line()
                )]
            );
            assert!(tokens.join(WIDE_MARK).exists(), "the mark stays");
        }
        assert_eq!(f.count(MINTED_WITH_ID.0), 1, "the App minted once");
        // A host answers: its token replaces the kept one at the first
        // hand-out, though the kept one has most of its hour left.
        let port = port_answers(port_token(
            "ghs_port",
            tehas_ports::Scope::Full,
            "acme/widget",
            "222",
        ));
        assert_eq!(hand_out(), Ok("ghs_port".to_string()), "the host's token");
        assert_eq!(port.asked(), vec![tehas_ports::Scope::Full]);
        assert!(!tokens.join(WIDE_MARK).exists(), "the mark came down");
        assert_eq!(
            fs::read_to_string(tokens.join("token")).unwrap().trim_end(),
            "ghs_port",
            "the host's token is the kept one"
        );
        assert!(take_told().is_empty(), "the host's token is not named wide");
        assert_eq!(hand_out(), Ok("ghs_port".to_string()), "kept, unasked");
        assert_eq!(port.asked().len(), 1, "a kept narrow token asks nothing");
        assert!(take_told().is_empty());
        assert_eq!(f.count(MINTED_WITH_ID.0), 1, "the App minted nothing more");
    }

    /// The host's credential desk as the composed law answers it: every
    /// mint answers the host's own token for `acme/widget` with the id
    /// on record, and the App's facts are never asked.
    struct ServedDesk;

    impl tehas_adapter_api::credential::CredentialHost for ServedDesk {
        fn credential(
            &self,
            _: Socket,
            method: tehas_adapter_api::credential::Method,
            args: &tehas_adapter_api::credential::Args,
            _: Option<&str>,
            _: Option<tehas_ports::At>,
            _: &tehas_adapter_api::lend::Desk,
        ) -> tehas_ports::Got<tehas_adapter_api::frame::Item> {
            if method != tehas_adapter_api::credential::Method::Mint {
                return Err(Outcome::Forbidden);
            }
            let minted = port_token(
                "ghs_served",
                args.scope.unwrap_or(tehas_ports::Scope::Unknown),
                "acme/widget",
                "222",
            )?;
            tehas_adapter_api::credential::end_mint(&minted)
                .ok_or(Outcome::Unread(Unread::Inconsistent))
        }
    }

    /// The lender of the composed law: the direct road lends no token on
    /// a credential call.
    struct Lends;

    impl tehas_adapter_api::site::Lender for Lends {
        fn lend(&self) -> Option<tehas_ports::Token> {
            None
        }
    }

    /// A socket directory short enough for every socket's path, made
    /// 0700 as the bind asks, taken away when the law ends.
    struct ShortSocks(PathBuf);

    impl ShortSocks {
        fn new(name: &str) -> ShortSocks {
            let path = env::temp_dir().join(format!("mc-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            ShortSocks(path)
        }
    }

    impl Drop for ShortSocks {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The token command over the real credential client and the host's
    /// own answering of its socket (`serve::answer_credentials`): the
    /// mint the desk answers is held and kept, a socket nothing listens
    /// on leaves the mint to the App in this process with its line, and
    /// a socket that stands and refuses this user ends the command with
    /// the socket's own words and mints nothing in this process
    /// (tehas-app/tehas-factory#5638).
    #[test]
    fn the_real_credential_client_mints_through_the_served_socket() {
        let (d, f, app, _store) = pin_world("port-served", &store_answer("\"222\""));
        let socks = ShortSocks::new("served");
        for (socket, listener) in tehas_adapter_api::sockets::bind(&socks.0)
            .expect("the sockets bind")
            .into_bound()
        {
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { return };
                    let world = tehas_ports::fake::World::same_item();
                    let site = tehas_ports::fake::FakeSite::new(&world);
                    let desk = tehas_adapter_api::lend::Desk::new(Duration::from_secs(540));
                    tehas_adapter_api::serve::answer_credentials(
                        stream,
                        socket,
                        &site,
                        &desk,
                        None,
                        Some(&ServedDesk),
                    );
                }
            });
        }
        let open = |dir: PathBuf| {
            let holder: std::sync::Arc<dyn tehas_ports::CredentialHolder> =
                std::sync::Arc::new(App {
                    id: app.id.clone(),
                    key: app.key.clone(),
                });
            move || -> Box<dyn HostPort> {
                Box::new(tehas_adapter_api::credential::AdapterCredentials::new(
                    &dir,
                    Socket::Cycle,
                    std::sync::Arc::new(Lends),
                    Some(holder.clone()),
                ))
            }
        };
        let _ = take_told();
        set_law_port(open(socks.0.clone()));
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        clear_law_port();
        assert_eq!(got, Ok("ghs_served".to_string()), "the desk's token");
        assert!(take_told().is_empty(), "no fallback line");
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "the App minted nothing");
        // Nothing listens: no socket stands in this directory.
        let empty = ShortSocks::new("empty");
        set_law_port(open(empty.0.clone()));
        let tokens = d.join("tokens-unreached");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        clear_law_port();
        assert_eq!(got, Ok("ghs_new".to_string()), "the App's, in this process");
        assert_eq!(
            take_told(),
            vec!["tehas: no adapter host took the call on its socket, so the adapter's app mints the token in this process for acme/widget alone, with every permission it holds".to_string()],
        );
        assert_eq!(f.count(MINTED_WITH_ID.0), 1, "the App minted once");
        // A socket that stands and refuses this user: a root that opens
        // any socket cannot see this case, so it is read only where the
        // refusal holds.
        let cycle = socks.0.join(Socket::Cycle.name());
        fs::set_permissions(&cycle, fs::Permissions::from_mode(0o000)).unwrap();
        if std::os::unix::net::UnixStream::connect(&cycle).is_err() {
            set_law_port(open(socks.0.clone()));
            let tokens = d.join("tokens-refused");
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            clear_law_port();
            assert_eq!(got, Err(1), "the socket's refusal stands");
            let told = take_told();
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(
                told[0].starts_with("tehas: the adapter host does not answer ")
                    && told[0].ends_with(": no token on acme/widget"),
                "{told:?}"
            );
            assert_eq!(f.count(MINTED_WITH_ID.0), 1, "the App minted nothing more");
            assert!(!tokens.join("token").exists(), "nothing is kept");
        }
    }

    /// A port token whose end has passed, or lies more than a day ahead,
    /// is dropped and nothing is kept (#5226).
    #[test]
    fn a_port_token_must_end_ahead_and_within_a_day() {
        let (d, f, app, _store) = pin_world("port-until", &store_answer("\"222\""));
        for (n, until) in [time::now() - 60, time::now() + MAX_ANSWER_AHEAD + 3600]
            .into_iter()
            .enumerate()
        {
            let port = port_answers(Ok(tehas_ports::Minted::new(
                tehas_ports::Token::new(
                    tehas_ports::Secret::new("ghs_port"),
                    tehas_ports::At::new(until),
                ),
                tehas_ports::Scope::Full,
                tehas_ports::ProjectName::new("acme/widget"),
                tehas_ports::ProjectId::new("222"),
            )));
            let tokens = d.join(format!("tokens-{n}"));
            let got = against(&f, || {
                token(&app, &tokens, d.path(), &writer(), None, d.path())
            });
            assert_eq!(got, Err(1), "case {n}: dropped");
            assert_eq!(port.asked().len(), 1, "case {n}");
            assert!(!tokens.join("token").exists(), "case {n}: nothing kept");
        }
        assert_eq!(f.count(MINTED_WITH_ID.0), 0, "no second road mints");
    }

    /// The words of a port's mint never hold its token.
    #[test]
    fn a_port_mints_words_hold_no_token() {
        let said = format!("{:?}", PortMinted::Token("ghs_secret".to_string(), 7));
        assert!(!said.contains("ghs_secret"), "{said}");
        assert!(said.contains('7'), "{said}");
    }

    /// A read-only instance's session token asks the port for the read
    /// scope, its own table (#5226).
    #[test]
    fn a_read_only_session_asks_the_port_for_the_read_scope() {
        let (d, f, app, _store) = pin_world("port-read-only", &store_answer("\"222\""));
        let port = port_answers(port_token(
            "ghs_port",
            tehas_ports::Scope::Read,
            "acme/widget",
            "222",
        ));
        let session = Narrowing::of("acme/widget", tehas_ports::Scope::Session, true).unwrap();
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &session, None, d.path())
        });
        assert_eq!(got, Ok("ghs_port".to_string()));
        assert_eq!(port.asked(), vec![tehas_ports::Scope::Read]);
    }

    /// The store under the site limit lock answers 1: the mint asks no
    /// second time while the lock holds the answer off.
    #[test]
    fn a_store_under_the_site_limit_lock_answers_one() {
        let busy = "#!/bin/sh\nprintf '%s\\n' '{\"failed\":true,\"rc\":1,\"word\":\"busy\",\"line\":\"store: busy: the state store is held\"}' >&2\nexit 1\n";
        let (d, f, app, _store) = pin_world("mint-pin-busy", busy);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1), "the site limit lock answers 1");
        assert!(!tokens.join("token").exists(), "no token is kept");
    }

    /// The bare ask of a home whose store cannot answer keeps and prints
    /// nothing: a store under the site limit lock is no absence of a
    /// record, and the widest token goes out held to the record or not
    /// at all, so a store that cannot answer holds the ask back with 1
    /// (#5226).
    #[test]
    fn the_bare_ask_over_a_busy_store_keeps_and_prints_nothing() {
        let busy = "#!/bin/sh\nprintf '%s\\n' '{\"failed\":true,\"rc\":1,\"word\":\"busy\",\"line\":\"store: busy: the state store is held\"}' >&2\nexit 1\n";
        let (d, f, app, _store) = bare_world("mint-busy-bare", busy, r#"{"id":222}"#);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(1), "a busy store is no absence of a record");
        assert!(
            !tokens.join("token").exists(),
            "the widest token of a home the store cannot vouch for is kept by no hand"
        );
        assert_eq!(
            f.count("GET /repos/acme/widget"),
            0,
            "the refused ask of a busy store prints its token to no hand"
        );
    }

    /// The home for the mint laws whose answer names no repository: as
    /// [`pin_world`], with the bare answer (`MINTED`) and the repository
    /// itself answering with `repo_answer` (#5226).
    fn bare_world(name: &str, answer: &str, repo_answer: &str) -> (TestDir, Fake, App, PathBuf) {
        let d = dir(name);
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let lib = d.join("libexec");
        fs::create_dir_all(&lib).unwrap();
        let store = lib.join("store");
        fs::write(&store, answer).unwrap();
        fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
        let f = fake(&[SLUG, MINTED, ("GET /repos/acme/widget", 200, repo_answer)]);
        (d, f, app, store)
    }

    /// The mint's own id is the one held to the record (#5226): an
    /// answer that names the repository is never read again of the
    /// repository itself, though its own route stands.
    #[test]
    fn the_mints_own_id_is_held_to_the_record_and_the_repository_is_not_asked() {
        let (d, _gone, app, _store) = pin_world("mint-hold-own", &store_answer("\"222\""));
        // The repository's own route stands, answered with another id: if
        // the mint's own id ever asked it, the law would see the count.
        let f = fake(&[
            SLUG,
            MINTED_WITH_ID,
            ("GET /repos/acme/widget", 200, r#"{"id":111}"#),
        ]);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(
            got,
            Ok("ghs_new".to_string()),
            "the mint's id is the record's"
        );
        assert_eq!(
            f.count("GET /repos/acme/widget"),
            0,
            "an answer that names the repository asks it no second time"
        );
    }

    /// A narrowing that names one repository and gets an answer naming
    /// none is refused its own way: the token is kept by no hand, and
    /// nothing on record is asked (#5226).
    #[test]
    fn a_narrowed_mint_that_names_no_repository_is_refused_and_keeps_nothing() {
        let (d, f, app, _store) = bare_world("mint-no-id-narrowed", &store_answer("null"), "{}");
        let tokens = d.join("tokens");
        let narrowing = Narrowing::of("acme/widget", tehas_ports::Scope::Read, false).unwrap();
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &narrowing, None, d.path())
        });
        assert_eq!(got, Err(78), "a silent narrowing answers as the foreign id");
        assert!(
            !tokens.join("token").exists(),
            "the token of an answered narrowing that names no id is kept by no hand"
        );
        assert_eq!(
            f.sent(MINTED.0).len(),
            1,
            "the mint went out once, then refused"
        );
    }

    /// The bare ask of a home whose record stands reads the id of the
    /// repository with the token itself, before any keep or print: the
    /// repository that answers its record's id is kept, and the one that
    /// answers another drops the token (#5226).
    #[test]
    fn the_bare_ask_of_a_home_with_a_record_asks_the_repository_with_the_token() {
        let (d, f, app, _store) = bare_world(
            "mint-no-id-recorded",
            &store_answer("\"222\""),
            r#"{"id":222}"#,
        );
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(
            got,
            Ok("ghs_new".to_string()),
            "the repository answered its own id"
        );
        assert_eq!(
            f.count("GET /repos/acme/widget"),
            1,
            "the repository was asked with the token, once, before the keep"
        );
        // The same bare ask where the repository answers another id: the
        // token drops and the record stands.
        let (d, f, app, _store) = bare_world(
            "mint-no-id-foreign",
            &store_answer("\"111\""),
            r#"{"id":222}"#,
        );
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Err(78), "a foreign repository id drops the token");
        assert!(
            !tokens.join("token").exists(),
            "the dropped token is kept nowhere"
        );
    }

    /// The bare ask of a home with nothing on record asks nothing of the
    /// repository and goes on: no record refuses nothing (#5226).
    #[test]
    fn the_bare_ask_of_a_home_with_no_record_asks_nothing_of_the_repository() {
        let (d, f, app, _store) =
            bare_world("mint-no-id-bare", &store_answer("null"), r#"{"id":222}"#);
        let tokens = d.join("tokens");
        let got = against(&f, || {
            token(&app, &tokens, d.path(), &writer(), None, d.path())
        });
        assert_eq!(got, Ok("ghs_new".to_string()), "no record refuses nothing");
        assert_eq!(
            f.count("GET /repos/acme/widget"),
            0,
            "a home with nothing on record asks no second question"
        );
    }

    /// The settings `--check` demands. A writing host asks the App, whose
    /// installation it reports; a read-only host asks only the two names
    /// a host with reads alone has, so the setup step that runs the
    /// check passes there. A mint, read-only or not, still asks the
    /// App (#5226).
    #[test]
    fn the_check_of_a_read_only_host_demands_no_writing_settings() {
        assert_eq!(
            needs_for(false, false, false),
            &NEEDS[..],
            "a mint asks the App"
        );
        assert_eq!(
            needs_for(false, true, false),
            &NEEDS[..],
            "the check of a writing host reports the App"
        );
        assert_eq!(
            needs_for(false, true, true),
            &NEEDS_WITHOUT_APP[..],
            "the check of a read-only host asks reads alone"
        );
        assert_eq!(
            needs_for(false, false, true),
            &NEEDS[..],
            "a read-only host still mints its own token with the App"
        );
        assert_eq!(
            needs_for(true, false, false),
            &NEEDS_WITHOUT_APP[..],
            "with an upstream named the App is never asked"
        );
    }

    /// The check of a host with reads alone passes though no App
    /// stands: the App mints the writes a read-only host never makes,
    /// and the check says so in one line instead of demanding a
    /// credential the setting makes pointless (#5226).
    #[test]
    fn the_check_of_a_host_with_reads_alone_passes_without_the_app() {
        let d = dir("check-read-only");
        let app = App {
            id: String::new(),
            key: d.join("no-such-key.pem"),
        };
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        env::set_var(tehas_core::read_only::NAME, "1");
        // No instance is named, so the unit line of the check is said
        // nowhere: the law sees only the App's answer.
        let got = with_vars(&[("TEHAS_INSTANCE_DIR", None)], || {
            check(&app, d.path(), "acme/widget")
        });
        env::remove_var(tehas_core::read_only::NAME);
        assert_eq!(got, 0, "a host with reads alone passes the check");
    }

    /// The check of a host with reads alone compares the table that
    /// host's own mint answers with: an installation that holds the
    /// three reads passes it though it writes nothing, while the same
    /// installation still fails the check of a host that mints the
    /// writes (#5226).
    #[test]
    fn the_check_of_a_read_only_host_compares_the_reads_table() {
        let d = dir("check-reads-table");
        let app = app_of(&d);
        let f = fake(&[
            SLUG,
            (
                "GET /repos/acme/widget/installation",
                200,
                r#"{"id":5,"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#,
            ),
        ]);
        // No instance is named: the check answers only what GitHub says.
        let got = against(&f, || {
            env::set_var(tehas_core::read_only::NAME, "1");
            let got = with_vars(&[("TEHAS_INSTANCE_DIR", None)], || {
                check(&app, d.path(), "acme/widget")
            });
            env::remove_var(tehas_core::read_only::NAME);
            got
        });
        assert_eq!(
            got, 0,
            "reads alone are the whole of what a read-only host's mint asks"
        );
        let got = against(&f, || check(&app, d.path(), "acme/widget"));
        assert_eq!(
            got, 1,
            "the same installation still fails the check of a host that mints the writes"
        );
    }

    /// The read-only early word is for an App that was never configured
    /// alone: an App id with a key that cannot be read fails the check,
    /// for the read-only mint needs that key too (#5226).
    #[test]
    fn the_check_of_a_read_only_app_with_a_lost_key_fails() {
        let d = dir("check-lost-key");
        let app = App {
            id: "5".to_string(),
            key: d.join("no-such-key.pem"),
        };
        let f = fake(&[]);
        let got = against(&f, || {
            env::set_var(tehas_core::read_only::NAME, "1");
            let got = with_vars(&[("TEHAS_INSTANCE_DIR", None)], || {
                check(&app, d.path(), "acme/widget")
            });
            env::remove_var(tehas_core::read_only::NAME);
            got
        });
        assert_eq!(
            got, 1,
            "the read-only mint needs the key too: a lost one fails the check"
        );
    }

    /// Run `f` with each name set to its value, or taken away where the
    /// value is None, and put every name back as it was after, as the
    /// laws beside it put `TEHAS_HOME` back.
    fn with_vars<T>(vars: &[(&str, Option<&Path>)], f: impl FnOnce() -> T) -> T {
        let old: Vec<_> = vars
            .iter()
            .map(|(name, _)| (*name, env::var_os(name)))
            .collect();
        for (name, value) in vars {
            match value {
                Some(v) => env::set_var(name, v),
                None => env::remove_var(name),
            }
        }
        let got = f();
        for (name, value) in old {
            match value {
                Some(v) => env::set_var(name, v),
                None => env::remove_var(name),
            }
        }
        got
    }

    /// Stand an executable adapter host's program in the folder `lib`.
    fn plant_adapter(lib: &Path) {
        let program = lib.join("tehas-adapter");
        fs::create_dir_all(lib).unwrap();
        fs::write(&program, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// The check of an instance whose adapter host's unit is missing
    /// names the unit and prints the command of root's step beside its
    /// answers, and a check that passed ends 78 while the step is owed:
    /// the same owed the setup says last, said here where a person
    /// looks (#5605). Whether an adapter host belongs to the instance is
    /// decided from `HOME` and `TEHAS_HOME` as install.sh decides it: the
    /// program in ~/tehas/libexec, unless `TEHAS_HOME`'s libexec is
    /// another folder and holds the program, where nothing is owed.
    #[test]
    fn the_check_names_the_missing_unit_of_the_adapter_host() {
        let d = dir("check-missing-unit");
        let app = app_of(&d);
        let f = fake(&[
            SLUG,
            (
                "GET /repos/acme/widget/installation",
                200,
                r#"{"id":5,"permissions":{"contents":"write","issues":"write","pull_requests":"write"}}"#,
            ),
        ]);
        let home = d.join("home");
        let lib = home.join("tehas/libexec");
        let instance = d.join("inst");
        fs::create_dir_all(&instance).unwrap();
        plant_adapter(&lib);
        let etc = d.join("etc");
        let records = tehas_core::plugin::unit::records_dir(&etc);
        fs::create_dir_all(&records).unwrap();
        fs::write(
            records.join("0a1b2c3d"),
            format!("{}\n", instance.display()),
        )
        .unwrap();
        let unit = tehas_core::plugin::unit::unit_file(&etc, "tehas-ad-0a1b2c3d.service");
        // The check of an instance whose TEHAS_HOME is `tehas_home`.
        let run = |tehas_home: &Path| {
            against(&f, || {
                with_vars(
                    &[
                        ("HOME", Some(&home)),
                        ("TEHAS_HOME", Some(tehas_home)),
                        ("TEHAS_INSTANCE_DIR", Some(&instance)),
                        ("BOOTSTRAP_ETC", Some(&etc)),
                        ("TEHAS_UPDATE_FROM", None),
                    ],
                    || (check(&app, d.path(), "acme/widget"), owed_adapter_unit()),
                )
            })
        };
        let (got, lines) = run(&home.join("tehas"));
        assert_eq!(
            got, 78,
            "the answers are all in order, but the unit is missing: something is owed"
        );
        let lines = lines.expect("the check says the missing unit beside its answers");
        assert!(
            lines[0].contains(&unit.display().to_string()) && lines[0].ends_with(UNIT_OWED_WORDS),
            "the line names the unit itself, in the words setup reads: {}",
            lines[0]
        );
        assert!(
            lines[1].contains("bootstrap.sh plugins"),
            "the words are the command of root's step: {}",
            lines[1]
        );
        // The step is worded for the release TEHAS_HOME's `current`
        // holds, as setup's own line words it: a printed placeholder of
        // the version would fail as printed.
        let current = home.join("tehas/current");
        fs::create_dir_all(&current).unwrap();
        fs::write(current.join("VERSION"), "v2.2.0\n").unwrap();
        let (_, lines) = run(&home.join("tehas"));
        let step = &lines.expect("the unit is still missing")[1];
        assert!(
            step.contains("--detach v2.2.0") && !step.contains("VERSION"),
            "root's step checks out the installed release by its tag: {step}"
        );
        // The reverse of a second instance: TEHAS_HOME's libexec lacks
        // the program, ~/tehas/libexec has it, and the unit is owed.
        let elsewhere = d.join("srv/f2/tehas");
        fs::create_dir_all(elsewhere.join("libexec")).unwrap();
        let (got, lines) = run(&elsewhere);
        assert_eq!(
            got, 78,
            "TEHAS_HOME's libexec lacks the program: ~/tehas/libexec decides, and the unit is owed"
        );
        assert!(lines.is_some());
        // With the unit standing the check passes again: what is said is
        // the missing unit, nothing else.
        fs::create_dir_all(unit.parent().unwrap()).unwrap();
        fs::write(&unit, "[Unit]\n").unwrap();
        assert_eq!(
            run(&home.join("tehas")),
            (0, None),
            "with the unit standing the check passes"
        );
        // Where no program of the adapter host stands in ~/tehas/libexec,
        // no host of the adapter belongs to the instance: nothing new is
        // said, even with the unit gone again.
        fs::remove_file(lib.join("tehas-adapter")).unwrap();
        fs::remove_file(&unit).unwrap();
        assert_eq!(
            run(&home.join("tehas")),
            (0, None),
            "a checkout without the program says nothing new"
        );
    }

    /// The check reads the running processes of the plugin units: one that
    /// lacks a protection is a line with root's step under it, and owed; one
    /// that has no process or gave no answer is said, and owes nothing.
    #[test]
    fn the_check_names_a_protection_the_running_process_is_without() {
        let d = dir("check-fences");
        let instance = d.join("inst");
        let etc = d.join("etc");
        let records = unit::records_dir(&etc);
        fs::create_dir_all(&records).unwrap();
        fs::write(
            records.join("0a1b2c3d"),
            format!("{}\n", instance.display()),
        )
        .unwrap();
        // The adapter host is process 40 and the operator process 41.
        let systemd = d.join(tehas_core::testing::SYSTEMCTL_BIN);
        let running = |ad: &str, op: &str| {
            tehas_core::testing::write_exe(
                &systemd,
                format!("#!/bin/sh\nfor n in {ad}; do case $2 in tehas-ad-*) echo $n ;; esac; done\nfor n in {op}; do case $2 in tehas-op-*) echo $n ;; esac; done\n"),
            )
            .unwrap();
        };
        let proc = d.join("proc");
        let first = proc.join("1/net/dev");
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::write(&first, "").unwrap();
        let mounts = "1 0 0:1 / /proc rw - proc proc rw,hidepid=invisible\n\
                      2 1 0:1 / /proc/sys ro - proc proc rw\n\
                      3 0 0:2 / /sys/fs/cgroup ro - cgroup2 cgroup2 rw\n";
        let process = |pid: u32, name: &str, privileges: u8, own: bool, mounts: &str| {
            let at = proc.join(pid.to_string());
            let _ = fs::remove_dir_all(&at);
            fs::create_dir_all(at.join("net")).unwrap();
            fs::write(
                at.join("status"),
                format!("Name:\t{name}\nNoNewPrivs:\t{privileges}\n"),
            )
            .unwrap();
            fs::write(at.join("mountinfo"), mounts).unwrap();
            match own {
                true => fs::write(at.join("net/dev"), "").unwrap(),
                false => fs::hard_link(&first, at.join("net/dev")).unwrap(),
            }
        };
        let run = || {
            with_vars(
                &[
                    ("TEHAS_INSTANCE_DIR", Some(&instance)),
                    ("BOOTSTRAP_ETC", Some(&etc)),
                    ("TEHAS_PLUGIN", Some(Path::new("on"))),
                ],
                || {
                    let owed = say_the_fences_of(&systemd, &proc);
                    let looks = fences::looks(&records, &instance, &systemd, &proc);
                    let (lines, same) = fence_lines(&looks, true, true);
                    assert_eq!(owed, same);
                    (lines, owed)
                },
            )
        };
        let op = "tehas-op-0a1b2c3d.service";
        running("MainPID=40", "MainPID=41");
        process(40, "tehas-adapter", 1, false, mounts);
        process(41, "tehas-operator", 0, false, mounts);
        let (lines, owed) = run();
        assert!(owed, "{lines:?}");
        assert_eq!(
            lines[0],
            format!("{op}: its running process is without NoNewPrivileges and PrivateNetwork, which the unit names")
        );
        assert!(
            lines[1].starts_with("Root's step:\n") && lines[1].contains("plugins"),
            "{lines:?}"
        );
        assert_eq!(lines.len(), 2, "{lines:?}");
        process(41, "tehas-operator", 1, true, mounts);
        assert_eq!(run(), (vec![], false), "mended");
        // The mounts are said and decide nothing.
        for (text, said) in [
            (
                mounts.replace(",hidepid=invisible", ""),
                "do not show ProtectProc,",
            ),
            (String::new(), "did not read"),
        ] {
            process(41, "tehas-operator", 1, true, &text);
            let (lines, owed) = run();
            assert!(
                !owed && lines.len() == 1 && lines[0].contains(said),
                "{lines:?}"
            );
        }
        running("MainPID=40", "MainPID=0");
        assert_eq!(
            run(),
            (
                vec![format!(
                    "{op}: its protections were not seen, as it has no process"
                )],
                false
            )
        );
        running("MainPID=40", "MainPID=42");
        let (lines, owed) = run();
        assert!(!owed && lines[0].contains("gave no answer"), "{lines:?}");
    }

    /// A drop in that a container's refusal left with fewer lines is named,
    /// by the words bootstrap.sh writes into it; a whole one is not.
    #[test]
    fn the_check_names_the_drop_in_that_has_fewer_lines() {
        let d = dir("check-fewer");
        let instance = d.join("inst");
        let records = unit::records_dir(d.path());
        fs::create_dir_all(&records).unwrap();
        fs::write(
            records.join("0a1b2c3d"),
            format!("{}\n", instance.display()),
        )
        .unwrap();
        let mark = include_str!("../../../bootstrap.sh")
            .lines()
            .find_map(|l| l.strip_prefix("plugin_less=\"")?.strip_suffix('"'))
            .expect("bootstrap.sh has the words");
        let drop_in = |role: &str, second: &str| {
            let at = d.join(format!("systemd/system/tehas-{role}-0a1b2c3d.service.d"));
            fs::create_dir_all(&at).unwrap();
            let text = format!("# Written by bootstrap.sh\n{second}\nNoNewPrivileges=yes\n");
            fs::write(at.join("zzzz-tehas.conf"), text).unwrap();
        };
        drop_in("ad", "[Service]");
        drop_in("af", mark);
        let lines = fewer_lines(d.path(), &instance);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("tehas-af-0a1b2c3d.service: this container refused")
                && lines[0].contains("tehas-af-0a1b2c3d.service.d/zzzz-tehas.conf"),
            "{lines:?}"
        );
    }

    /// Where systemd has the protections and the host did not give them, the
    /// check names the ways out and asks for no step of root's, which would
    /// change nothing. It ends 78 all the same, and setup's line comes last.
    #[test]
    fn a_host_that_gives_no_network_is_named_with_the_ways_out_and_no_step_of_roots() {
        let look = |seen| Look {
            unit: "tehas-op-0a1b2c3d.service".to_string(),
            seen,
            mounts: None,
        };
        let names = vec!["PrivateNetwork"];
        for seen in [
            Seen::Missing { names, named: true },
            Seen::Stopped { named: true },
        ] {
            for container in [true, false] {
                let (lines, owed) = fence_lines(&[look(seen.clone())], true, container);
                assert!(
                    owed && lines[0].contains(&fences::ways_out(true, container)),
                    "{lines:?}"
                );
                assert!(!lines.concat().contains("Root's step"), "{lines:?}");
            }
        }
        let (lines, owed) = fence_lines(&[look(Seen::Stopped { named: true })], false, true);
        assert!(!owed && lines[0].contains("plugins are off"), "{lines:?}");
        // Nobody is told to switch off what is off.
        let names = vec!["PrivateNetwork"];
        let seen = Seen::Missing { names, named: true };
        let (lines, _) = fence_lines(&[look(seen)], false, true);
        assert!(lines[0].contains(fences::NESTING), "{lines:?}");
        assert!(!lines.concat().contains("TEHAS_PLUGIN"), "{lines:?}");
        let (lines, owed) = fence_lines(&[look(Seen::Stopped { named: false })], true, true);
        assert!(owed && lines[1].starts_with("Root's step:"), "{lines:?}");
        // The adapter host is waited for with plugins off too.
        let (lines, owed) = fence_lines(&[look(Seen::Refused)], false, true);
        assert!(
            owed && lines[0].contains("down with status 226"),
            "{lines:?}"
        );
        assert!(lines[1].starts_with("Root's step:"), "{lines:?}");
        let (lines, owed) = fence_lines(&[look(Seen::Refused)], false, false);
        assert!(owed && lines.len() == 1, "{lines:?}");
        assert!(
            lines[0].contains("names the path that was refused"),
            "{lines:?}"
        );
    }

    /// A second instance installed with its TEHAS_HOME elsewhere, whose
    /// libexec holds the adapter host's program, on an account whose
    /// default instance had its plugins run: no record names it, and
    /// install.sh owes nothing there, so the check says nothing new and
    /// passes (#5605).
    #[test]
    fn the_check_of_a_second_instance_with_its_own_program_owes_nothing() {
        let d = dir("check-second-instance");
        let app = app_of(&d);
        let f = fake(&[
            SLUG,
            (
                "GET /repos/acme/widget/installation",
                200,
                r#"{"id":5,"permissions":{"contents":"write","issues":"write","pull_requests":"write"}}"#,
            ),
        ]);
        let home = d.join("home");
        plant_adapter(&home.join("tehas/libexec"));
        let second = d.join("srv/f2/tehas");
        plant_adapter(&second.join("libexec"));
        let instance = d.join("inst2");
        fs::create_dir_all(&instance).unwrap();
        let etc = d.join("etc");
        fs::create_dir_all(tehas_core::plugin::unit::records_dir(&etc)).unwrap();
        let got = against(&f, || {
            with_vars(
                &[
                    ("HOME", Some(&home)),
                    ("TEHAS_HOME", Some(&second)),
                    ("TEHAS_INSTANCE_DIR", Some(&instance)),
                    ("BOOTSTRAP_ETC", Some(&etc)),
                    ("TEHAS_UPDATE_FROM", None),
                ],
                || (check(&app, d.path(), "acme/widget"), owed_adapter_unit()),
            )
        });
        assert_eq!(
            got,
            (0, None),
            "install.sh says its later line about the default TEHAS_HOME and owes nothing: no root step, no 78"
        );
    }

    // The MCP server mints nothing until #3325: no token command, no
    // installation token and no mint anywhere in its source.
    #[test]
    fn the_mcp_server_mints_nothing() {
        fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mcp");
        let mut files = Vec::new();
        sources(&root.join("src"), &mut files);
        sources(&root.join("tests"), &mut files);
        assert!(files.len() > 3, "{}", root.display());
        let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
        assert!(
            !manifest.contains("tehas-ops"),
            "the MCP server takes no ops"
        );
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            for word in [
                "adapter-token",
                "installation_token",
                "access_tokens",
                ".mint(",
                "adapter-app.pem",
                "with_installation",
            ] {
                assert!(
                    !text.contains(word),
                    "{} names {word}: the MCP server mints nothing until #3325",
                    file.display()
                );
            }
        }
    }
}
