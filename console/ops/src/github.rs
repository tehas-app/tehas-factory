//! The factory's GitHub App: an installation token, made from the app's key
//! and kept fresh in one file (docs/specs/2026-10-24-github-app.md).
//!
//!   console tehasbot github-token [--cycle | --session | --access | --release] [--check] [--login]
//!
//! Prints a token with at least 10 minutes left, making one when the kept one
//! has less. --check says when the token runs out and whether it reaches its
//! repository, and never prints the token. Every token is narrowed (#3338): it
//! names one repository and the permissions of the one who asks (`Caller`),
//! and no mint asks for all the installation has. With no flag it is the
//! host's own token, the gh shim's: TEHAS_REPO with the permissions of the
//! app's manifest, and with an upstream named the cycle's token
//! minted through the port instead. --cycle is the cycle's token
//! (#1814): made from the same app, narrowed to TEHAS_REPO alone with
//! Contents and Pull requests write and Issues read, kept in state/github-cycle.
//! --access is the plugin gate's, for its access questions alone (spec 10.5):
//! TEHAS_REPO with Metadata read, kept in state/github-access. --release is
//! the update's read of tehas's releases: TEHAS_RELEASE_REPO with Contents
//! read, kept in state/github-release with its own installation and login, so
//! a release repository of another owner never rewrites the app's lookup.
//! A planning turn and a dev session are given the same body in
//! state/github-session (--session), which a thread of the command keeps
//! fresh while the container runs, as `tehas-cycle renew` keeps a cycle's
//! (`renew_session`). A container is given one of those, never the app's own. `tehasbot github-token` is what
//! the gh shim, the poll and `tehas-cycle renew` ask: `console run` loads the
//! settings and comes here.
//!
//! The plugin gate is the one program whose lender comes here (spec
//! 10.4, [`lender`]): on the upstream path the stamping lender, which
//! lends no token and asks no mint whatever the settings hold, and on
//! the direct path the adapter's reads (`Caller::AdapterRead`) minted
//! on TEHAS_REPO with that narrowing, held in memory while they have
//! at least 10 minutes left and never kept in a file. The other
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
//! App mints alone (--access, --release, --login and --check) have no
//! route through an upstream and refuse with 78. Kept tokens of the two
//! paths are marked apart, so neither hands out the other's; a token of
//! this path stays in place until a good mint replaces it; and a
//! refused mint is not asked again inside its minute.
//!
//! --login prints the app's login, `<slug>[bot]`. The installation of the app
//! on TEHAS_REPO and the login are looked up at GitHub with the app's JWT and
//! kept in state/github/installation (`<owner> <id>`, looked up again for
//! another owner) and state/github/login; the cycle's token uses the same two
//! files, so a cycle's own directory holds a token and nothing else. A new
//! token asks for the login again and rewrites the file when the app was
//! renamed (`App::login_now`).
//!
//! The token is $TEHAS_HOME/state/github/token (mode 600), its expiry
//! token.expires (epoch seconds) beside it. The directory, not the file, is
//! what a cycle's container is given read-only: a new token is moved over the
//! old one, and a mount of the file would keep showing the old. One mint at a
//! time: state/github/lock, waited for up to 30 seconds. GitHub is asked at
//! TEHAS_GITHUB_API [https://api.github.com, from the environment; the tests
//! point it away]. The key is TEHAS_GITHUB_APP_KEY, which tehas setup uses for
//! a key it has not installed yet, else ~/.config/tehas/github-app.pem.
//!
//! A JWT or a token goes to curl on standard input, never on a command line.
//! A token is only ever printed to standard output, never logged.
//!
//! Exit: 0 a token, or a check that passed; 1 no token could be had, or the
//! token does not reach TEHAS_REPO; 64 an argument it does not know; 78 the
//! settings name no GitHub App, or an App-only ask with an upstream named.

use serde_json::Value;
use std::env;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tehas_adapter_api::caller::{Connection, End};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::http::wire::Cause;
use tehas_adapter_api::operator;
use tehas_adapter_api::site::Lender;
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_adapter_api::stamp::Stamped;
use tehas_adapter_api::typed::encode;
use tehas_core::file::base64url as b64url;
use tehas_core::home::{Home, TokenDir};
use tehas_core::lock::Held;
use tehas_core::{read_only, settings, time};
use tehas_cycle::renew;
use tehas_ports::{Outcome, Passing, Sent, Unread};

const USAGE: &str =
    "usage: tehasbot github-token [--cycle | --session | --access | --release] [--check] [--login]";
const ACCEPT: &str = "Accept: application/vnd.github+json";
const LEFT: i64 = renew::LEFT as i64;
const LOCK_WAIT: Duration = Duration::from_secs(30);

pub struct App {
    pub id: String,
    pub key: PathBuf,
}

fn api() -> String {
    api_with(&env_lookup)
}

/// The API base as the settings `lookup` gives it.
fn api_with(lookup: &dyn Fn(&str) -> Option<String>) -> String {
    lookup("TEHAS_GITHUB_API")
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

/// GitHub's answer to POST /app-manifests/{code}/conversions, which needs no
/// authentication and works once per code. The code goes to curl on standard
/// input, inside the URL.
pub fn convert_manifest(code: &str) -> Result<Vec<u8>, String> {
    let config = format!(
        "url = \"{}\"\nrequest = \"POST\"\n",
        quoted(&format!("{}/app-manifests/{code}/conversions", api()))
    );
    curl_config(&config, &[], None, Sent::Maybe).map_err(|o| o.line().to_string())
}

/// Whether a GitHub account is an organisation, from GET /users/{login}.
pub fn is_org(login: &str) -> Result<bool, String> {
    let config = format!(
        "url = \"{}\"\n",
        quoted(&format!("{}/users/{login}", api()))
    );
    let answer = curl_config(&config, &[], None, Sent::No).map_err(|o| o.line().to_string())?;
    let answer: Value =
        serde_json::from_slice(&answer).map_err(|_| "its answer was not JSON".to_string())?;
    match answer["type"].as_str() {
        Some(kind) => Ok(kind == "Organization"),
        None => Err("its answer named no account type".to_string()),
    }
}

fn curl(bearer: &str, flags: &[&str], url: &str) -> Option<Vec<u8>> {
    curl_why(bearer, flags, url).ok()
}

/// The app's slug in GitHub's answer for GET /app.
fn slug_of(answer: &[u8]) -> Option<String> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let slug = answer["slug"].as_str()?;
    settings::rules::is_login(slug).then(|| slug.to_string())
}

impl App {
    /// The app the loaded settings name. The caller has required the names.
    fn loaded() -> App {
        App::loaded_with(&|name| env::var(name).ok())
    }

    /// The app the settings `lookup` gives name.
    fn loaded_with(lookup: &dyn Fn(&str) -> Option<String>) -> App {
        let key = lookup("TEHAS_GITHUB_APP_KEY")
            .filter(|k| !k.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(lookup("HOME").unwrap_or_default())
                    .join(".config/tehas/github-app.pem")
            });
        App {
            id: lookup("TEHAS_GITHUB_APP_ID").unwrap_or_default(),
            key,
        }
    }

    fn readable(&self) -> bool {
        let readable = File::open(&self.key).is_ok();
        if !readable {
            eprintln!(
                "tehas: the GitHub App's key is not readable at {}",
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
                "tehas: the GitHub App's token could not be signed with {}",
                self.key.display()
            );
            return None;
        };
        Some(format!("{signed}.{}", b64url(&signature)))
    }

    /// GitHub's whole answer for a new installation token: the token, its
    /// expiry and its permissions. Keeps nothing. `narrowing` is the body
    /// that limits the token to one repository and the caller's permissions:
    /// there is no mint without one, so none asks for all the installation
    /// has.
    pub fn mint(&self, installation: &str, narrowing: &Narrowing) -> Option<Vec<u8>> {
        let jwt = self.jwt()?;
        let url = format!("{}/app/installations/{installation}/access_tokens", api());
        let body = narrowing.body();
        let flags = [
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "--data",
            &body,
        ];
        let answer = curl(&jwt, &flags, &url);
        if answer.is_none() {
            eprintln!("tehas: GitHub did not give the app a token for installation {installation}");
        }
        answer
    }

    /// The id of the app's installation on `repo`, asked of GitHub when the
    /// one kept in `dir/installation` (`<owner> <id>`) is for another owner.
    /// None, with the repo and the link to install the app said on standard
    /// error, when the app is not installed there.
    pub fn installation(&self, repo: &str, dir: &Path) -> Option<String> {
        let (owner, _) = repo.split_once('/')?;
        let file = dir.join("installation");
        if let Some(id) = text(&file)
            .as_deref()
            .and_then(|t| t.split_once(' '))
            .and_then(|(kept_owner, id)| {
                (kept_owner == owner && digits(id)).then(|| id.to_string())
            })
        {
            return Some(id);
        }
        let jwt = self.jwt()?;
        let found = curl_why(&jwt, &[], &format!("{}/repos/{repo}/installation", api())).and_then(
            |answer| {
                serde_json::from_slice::<Value>(&answer)
                    .ok()
                    .and_then(|answer| answer["id"].as_u64())
                    .ok_or(Outcome::Unread(Unread::Malformed))
            },
        );
        let id = match found {
            Ok(id) => id,
            Err(why) => {
                let slug = (why == Outcome::NotFound)
                    .then(|| self.login(dir))
                    .flatten()
                    .map(|l| l.trim_end_matches("[bot]").to_string());
                eprintln!("{}", not_found(repo, slug.as_deref(), &why));
                return None;
            }
        };
        if !keep_line(dir, "installation", &format!("{owner} {id}")) {
            eprintln!(
                "tehas: the app's installation could not be kept in {}",
                dir.display()
            );
        }
        Some(id.to_string())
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
    /// token is made, so about once an hour.
    pub fn login_now(&self, dir: &Path) -> Option<String> {
        let kept = fs::read(dir.join("login"))
            .ok()
            .and_then(|t| settings::login_of(&t));
        let Some(slug) = self.slug() else {
            return kept;
        };
        let login = format!("{slug}[bot]");
        if kept.as_deref() == Some(login.as_str()) {
            return Some(login);
        }
        if let Some(old) = &kept {
            eprintln!("tehas: the GitHub App's login is now {login}, not {old}");
            renamed(old, &login);
            if !crate::ids::carry_beside(dir, old, &login) {
                return Some(login);
            }
        }
        if !keep_line(dir, "login", &login) {
            eprintln!(
                "tehas: the app's login could not be kept in {}",
                dir.display()
            );
        }
        Some(login)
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

    /// Whether the app is installed on `repo`, from GET
    /// /repos/{repo}/installation; why not when it is not.
    pub fn reaches(&self, repo: &str) -> Result<(), String> {
        let jwt = self.jwt().ok_or("the app's token could not be signed")?;
        let answer = curl_why(&jwt, &[], &format!("{}/repos/{repo}/installation", api()))
            .map_err(|o| o.line().to_string())?;
        serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|a| a["id"].as_u64())
            .map(|_| ())
            .ok_or_else(|| "its answer held no installation id".to_string())
    }

    /// The app's slug, from GET /app with its JWT.
    pub fn slug(&self) -> Option<String> {
        let jwt = self.jwt()?;
        let Some(answer) = curl(&jwt, &[], &format!("{}/app", api())) else {
            eprintln!("tehas: GitHub did not answer GET /app for app {}", self.id);
            return None;
        };
        let slug = slug_of(&answer);
        if slug.is_none() {
            eprintln!("tehas: GitHub's answer for app {} held no slug", self.id);
        }
        slug
    }
}

fn digits(word: &str) -> bool {
    !word.is_empty() && word.len() <= 20 && word.bytes().all(|c| c.is_ascii_digit())
}

/// What is said when the installation on `repo` was not found: that the app
/// is not installed there for a 404 alone, and for any other failure that it
/// could not be looked up, and why.
fn not_found(repo: &str, slug: Option<&str>, why: &Outcome) -> String {
    if *why == Outcome::NotFound {
        not_installed(repo, slug)
    } else {
        format!(
            "tehas: could not find the GitHub App's installation on {repo}: {}",
            why.line()
        )
    }
}

/// What is said when the app has no installation on `repo`.
fn not_installed(repo: &str, slug: Option<&str>) -> String {
    match slug {
        Some(slug) => format!(
            "tehas: the GitHub App is not installed on {repo}; install it at https://github.com/apps/{slug}/installations/new"
        ),
        None => format!("tehas: the GitHub App is not installed on {repo}; install the app on it"),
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

/// Beside an upstream token, the time the mint was last refused. While that
/// time is within [`FAILED_WAIT`] of now no mint is asked again, the
/// renewer's next ask included: a failure costs each ask no round trip and
/// says its reason once.
const FAILED_FILE: &str = "mint.failed";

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
    /// The host was never reached: no socket directory known, or
    /// nothing listening at the one named.
    Unreached,
    /// The socket directory the mint reads its host from is set to what
    /// cannot name one: empty, or bytes that are no text. A settings
    /// stop naming the setting, not a host that may yet answer: no
    /// deferral and no refusal minute stand behind it.
    Settings,
}

/// The kept token, when it lasts until `by`. `read_only` is the instance's
/// setting for a narrowed token, None for the app's own: a narrowed token is
/// handed on only when it was made under the same setting.
fn kept(dir: &Path, by: i64, read_only: Option<bool>) -> Option<String> {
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
/// The read-only mark goes before a token that may write and comes after one
/// that may not, so a read-only reader between the steps finds no mark and
/// makes its own under the lock: it never sees the mark beside a token that
/// writes.
fn keep(dir: &Path, token: &str, until: i64, read_only: Option<bool>) -> bool {
    let mark = dir.join(READ_ONLY_MARK);
    if read_only != Some(true) && fs::remove_file(&mark).is_err() && mark.exists() {
        return false;
    }
    let token_new = dir.join("token.new");
    let until_new = dir.join("token.expires.new");
    let kept = write_new(&token_new, token)
        && write_new(&until_new, &until.to_string())
        && fs::rename(&token_new, dir.join("token")).is_ok()
        && fs::rename(&until_new, dir.join("token.expires")).is_ok()
        && (read_only != Some(true) || write_new(&mark, "1"));
    if !kept {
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

/// Who asks for a token, and so the permissions it is minted with
/// (#3338), and the permission bound its socket stamps on every port
/// call (10.4). The table stands beside the stamp, in the adapter API:
/// the MCP server and the plugin gate may take that crate and may not
/// take this one, and a bound and a mint must not read two tables.
pub use tehas_adapter_api::stamp::Caller;

/// What a token is minted with: exactly one repository, `<owner>/<name>`,
/// and the permissions of one caller. Made only by `Narrowing::of`, and
/// `App::mint` takes nothing else: a token for every repository the app is
/// installed on, or with every permission it holds, cannot be asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrowing {
    repo: String,
    caller: Caller,
    read_only: bool,
}

impl Narrowing {
    /// The narrowing of `caller`'s token on `repo`; None when `repo` is not
    /// `<owner>/<name>` of letters, digits, `-`, `_` and `.`.
    pub fn of(repo: &str, caller: Caller, read_only: bool) -> Option<Narrowing> {
        let (owner, name) = repo.split_once('/')?;
        let word = |w: &str| {
            !w.is_empty()
                && w.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        };
        (word(owner) && word(name)).then(|| Narrowing {
            repo: repo.to_string(),
            caller,
            read_only,
        })
    }

    /// The repository, `<owner>/<name>`: its installation is the one minted on.
    pub fn repo(&self) -> &str {
        &self.repo
    }

    /// The JSON body of the mint: the repository's name alone in
    /// `repositories`, the caller's permissions in their order. Each string
    /// is written by serde_json, so no name can end its own.
    pub fn body(&self) -> String {
        let quote = |w: &str| Value::String(w.to_string()).to_string();
        let name = self.repo.split_once('/').map_or("", |(_, name)| name);
        let permissions: Vec<String> = self
            .caller
            .permissions(self.read_only)
            .iter()
            .map(|(what, level)| format!("{}:{}", quote(what), quote(level)))
            .collect();
        format!(
            r#"{{"repositories":[{}],"permissions":{{{}}}}}"#,
            quote(name),
            permissions.join(",")
        )
    }

    /// The instance's read-only setting for a token that follows it (the
    /// cycle's), kept as a mark beside it; None for one that does not.
    fn mark(&self) -> Option<bool> {
        (self.caller == Caller::Cycle).then_some(self.read_only)
    }
}

/// A token with at least 10 minutes left, or None with one line on standard
/// error: no key, the exchange failed or answered no token.
///
/// `lookup` is where the app's installation and login are kept; the cycle's
/// token shares the app's, state/github, the release read keeps its own.
fn token(app: &App, dir: &Path, lookup: &Path, narrowing: &Narrowing) -> Option<String> {
    let read_only = narrowing.mark();
    let repo = narrowing.repo();
    if let Some(token) = kept_direct(dir, time::now() + LEFT, read_only) {
        return Some(token);
    }
    if !app.readable() {
        return None;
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
                "tehas: the app's token cannot be kept in {}: {e}",
                dir.display()
            );
            return None;
        }
    };
    let Some(_held) = wait_for(lock, LOCK_WAIT) else {
        eprintln!("tehas: another command is making the GitHub token");
        return None;
    };
    // Another command may have made one while this one waited.
    if let Some(token) = kept_direct(dir, time::now() + LEFT, read_only) {
        return Some(token);
    }
    let had_one = lookup.join("installation").exists();
    let installation = app.installation(repo, lookup)?;
    let answer = match app.mint(&installation, narrowing) {
        Some(answer) => answer,
        None if had_one => {
            // The kept installation may be an old one: look it up once more.
            let _ = fs::remove_file(lookup.join("installation"));
            let installation = app.installation(repo, lookup)?;
            app.mint(&installation, narrowing)?
        }
        None => return None,
    };
    let Some((token, until)) = exchanged(&answer, time::now()) else {
        eprintln!("tehas: GitHub's answer for the app's token held no token and expiry");
        return None;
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
        for name in ["token", "token.expires"] {
            let _ = fs::remove_file(dir.join(name));
        }
        if fs::remove_file(&mark).is_err() && mark.exists() {
            eprintln!(
                "tehas: the upstream's mark would not come down in {}",
                dir.display()
            );
            return None;
        }
    }
    if !keep(dir, &token, until, read_only) {
        eprintln!(
            "tehas: the app's token could not be kept in {}",
            dir.display()
        );
        return None;
    }
    if let Some(login) = app.login_now(lookup) {
        adopt(&login);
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
/// the check, which mints nothing and asks what a token reaches, says
/// it asks the App alone, and the login, which reads the App's own
/// name and mints nothing, says the App answers it alone.
fn no_route(what: &str) -> u8 {
    let why = if what == "--check" {
        "it asks the GitHub App alone"
    } else if what == "--login" {
        "the GitHub App answers it alone"
    } else {
        "the GitHub App mints it alone"
    };
    eprintln!(
        "tehas: {what} has no route through an upstream: {why}, and the App is asked on the direct path only"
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
pub(crate) const ADAPTER_SOCK_FILE: &str = ".config/tehas/adapter-sock.env";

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
    let path = Path::new(&home).join(ADAPTER_SOCK_FILE);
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
/// and the cause the host gave. Never the token.
fn refused_line(what: &str, why: &str) -> String {
    format!("tehas: the {what} was not minted through the upstream: {why}")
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
/// the client of the mint port the host serves on the two sockets a cycle
/// works on. Core asks, the host asks the upstream, and the token crosses
/// back as the two items a minted handle carries. The no flag ask of the
/// host answers with this mint too: it never yields more than the
/// cycle's table. This path reads no App key, signs no JWT and
/// asks no App endpoint; a refusal is one line naming the path and the
/// cause the host gave in its own fixed words, never the token. The
/// frame's bound is the cycle's own pairs from `Caller::permissions`, the
/// one table the mint's body is built from: no bound is ever taken from a
/// frame or a file, and the choice between the cycle's two tables is the
/// `read_only` ask alone.
struct UpstreamMint {
    /// The stamping lender of the cycle's socket: its existence is the
    /// path choice (none where the settings name no upstream), and it
    /// resolves the upstream's addresses per ask, as every stamped call
    /// does.
    keys: Stamped,
    /// The clock the kept token and the remembered failure count on.
    now: Clock,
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
fn law_resolve() -> Option<Resolve> {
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
fn set_law_resolver(f: impl Fn(&str) -> Vec<IpAddr> + Send + Sync + 'static) {
    LAW_RESOLVE.with(|slot| {
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(f))
    });
}

#[cfg(test)]
fn clear_law_resolver() {
    LAW_RESOLVE.with(|slot| *slot.lock().unwrap_or_else(|e| e.into_inner()) = None);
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
            keys,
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
            eprintln!("tehas: another command is making the GitHub token");
            return Err(Miss::Reached);
        };
        // Another command may have minted one while this one waited.
        if let Some(token) = self.kept(dir, read_only) {
            return Ok(token);
        }
        if self.recently_failed(dir) {
            eprintln!(
                "tehas: the {what} mint failed just now: none is asked again inside its minute"
            );
            return Err(Miss::Reached);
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
        match self.ask(&sock, read_only) {
            Ok((token, until)) => {
                if !keep_line(dir, UPSTREAM_MARK, "1") || !keep(dir, &token, until, Some(read_only))
                {
                    eprintln!(
                        "tehas: the upstream's {what} could not be kept in {}",
                        dir.display()
                    );
                    return Err(Miss::Reached);
                }
                let _ = fs::remove_file(dir.join(FAILED_FILE));
                Ok(token)
            }
            Err((reached, why)) => {
                eprintln!("{}", refused_line(what, &why));
                if reached {
                    self.failed(dir);
                    return Err(Miss::Reached);
                }
                Err(Miss::Unreached)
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

    /// The one mint frame: the cycle's choice of its two tables, the
    /// cycle's bound from the caller table, a fresh request id, and the
    /// addresses resolved for the upstream on this ask. The token the
    /// answer carries must be non-empty with its expiry ahead; an
    /// answer that gives neither gives nothing. `Err` says whether the
    /// socket took the connection at all: one that did not is no host
    /// reached, and writes no refusal minute.
    fn ask(&self, sock: &Path, read_only: bool) -> Result<(String, i64), (bool, String)> {
        let mut conn =
            Connection::connect(sock, Socket::Cycle).map_err(|down| (false, down.why))?;
        let args =
            encode(&(read_only,)).map_err(|_| (true, "its ask would not encode".to_string()))?;
        let mut frame = vec![
            ("args".to_string(), args),
            (
                "request".to_string(),
                Item::Bytes(request_id().map_err(|e| (true, e))?),
            ),
            ("permissions".to_string(), bound_item(read_only)),
        ];
        let resolved: Vec<(String, Item)> = self
            .keys
            .resolved(None)
            .into_iter()
            .map(|(name, addresses)| {
                (
                    name,
                    Item::List(
                        addresses
                            .into_iter()
                            .map(|a| Item::Text(a.to_string()))
                            .collect(),
                    ),
                )
            })
            .collect();
        if !resolved.is_empty() {
            frame.push(("resolved".to_string(), Item::Map(resolved)));
        }
        let end = conn
            .call(Port::Mint, "cycle", frame, None, None, &mut |_| None)
            .map_err(|outcome| (true, outcome.line().to_string()))?;
        match end {
            End::Answer(item) if matches!(item, Item::Map(_)) => {
                let token = item
                    .get("token")
                    .and_then(Item::text)
                    .filter(|token| is_token(token))
                    .ok_or((true, "its answer held no token".to_string()))?;
                let until = item
                    .get("until")
                    .and_then(Item::int)
                    .ok_or((true, "its answer held no expiry ahead".to_string()))?;
                let now = (self.now)();
                if until <= now {
                    return Err((true, "its answer held no expiry ahead".to_string()));
                }
                // Only an expiry no kept reader could ever read back is
                // no answer: GitHub sets its expiry at its own clock
                // plus one hour, so a factory clock some minutes behind
                // sees a little more than an hour left and is kept
                // whole. A day ahead of this clock bounds any real
                // drift; further than that is unreadable.
                if !now
                    .checked_add(MAX_ANSWER_AHEAD)
                    .is_some_and(|cap| until <= cap)
                {
                    return Err((
                        true,
                        "its answer held an expiry no reader could keep".to_string(),
                    ));
                }
                Ok((token.to_string(), until))
            }
            End::Answer(_) => Err((true, "its answer was no token".to_string())),
            End::Outcome(outcome, cause) => Err((
                true,
                cause
                    .as_deref()
                    .map(host_cause)
                    .unwrap_or_else(|| outcome.line().to_string()),
            )),
        }
    }
}

/// The host's fixed vocabulary for an upstream refusal: the words
/// `wire::Cause` displays. A cause that rides an end must be one of
/// these whole; any other words a host (or what stands behind it) put
/// there print as [`UNKNOWN_CAUSE`], so no carriage return, no forged
/// line and no escape of a hostile host reaches the journal.
fn host_cause(cause: &str) -> String {
    const CAUSES: [Cause; 13] = [
        Cause::KeyMismatch,
        Cause::CertificateMissing,
        Cause::CertificateExpired,
        Cause::CertificateRefused,
        Cause::Down,
        Cause::NoAddress,
        Cause::Unformed,
        Cause::Destination,
        Cause::NotServed,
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

/// The frame's bound: the pairs `Caller::permissions` gives the cycle,
/// the one function both `Narrowing::body` and the mint port read, so
/// the read-only and the writable ask ask the same on both paths.
fn bound_item(read_only: bool) -> Item {
    Item::Map(
        Caller::Cycle
            .permissions(read_only)
            .iter()
            .map(|(name, level)| (name.to_string(), Item::Text(level.to_string())))
            .collect(),
    )
}

/// The request id of the mint frame: 16 bytes of the system's random
/// source. A factory-class request that names no id is held unformed.
fn request_id() -> Result<Vec<u8>, String> {
    let mut id = [0u8; 16];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut id))
        .map_err(|_| "no request id could be read".to_string())?;
    Ok(id.to_vec())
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

/// Whether `repo` is among the pages: `settles` asks `listed` and keeps
/// only the direction of the answer.
fn settles(pages: impl Iterator<Item = Option<Answer>>) -> Option<bool> {
    listed(pages).map(|found| found.is_some())
}

/// The pages of the installation's repositories, as far as the limit: each
/// answered page says what it says about `repo`, a failed call nothing.
fn pages<'a>(token: &'a str, repo: &'a str) -> impl Iterator<Item = Option<Answer>> + 'a {
    pages_with(&env_lookup, token, repo)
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

/// Whether the token's installation reaches `repo`, read page by page; None
/// when a page cannot be read, its call fails, or the page limit is passed
/// without an answer.
fn reaches_any(token: &str, repo: &str) -> Option<bool> {
    settles(pages(token, repo))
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

fn check(app: &App, dir: &Path, lookup: &Path, token: &str, repo: &str) -> u8 {
    let login = env::var("TEHAS_BOT_LOGIN").unwrap_or_default();
    let installation = text(&lookup.join("installation"))
        .and_then(|t| t.split_once(' ').map(|(_, id)| id.to_string()))
        .unwrap_or_else(|| "unknown".to_string());
    say(&format!(
        "app {}, installation {installation}, acting as {login}",
        app.id
    ));
    let until = text(&dir.join("token.expires"))
        .and_then(|until| until.parse().ok())
        .map_or_else(|| "an expiry that cannot be read".to_string(), time::iso);
    say(&format!("token good until {until}"));
    let Some(found) = reaches_any(token, repo) else {
        eprintln!("tehas github-token: the token could not list its repositories");
        return 1;
    };
    if !found {
        eprintln!(
            "tehas github-token: the app's installation does not reach {repo}; install the app on it"
        );
        return 1;
    }
    say(&format!("it reaches {repo}"));
    0
}

/// What the arguments ask for. Said before the settings are loaded.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub check: bool,
    pub cycle: bool,
    pub session: bool,
    pub access: bool,
    pub release: bool,
    pub login: bool,
}

impl Ask {
    /// How many of the flags that name a token were given: at most one.
    fn tokens(&self) -> usize {
        [self.cycle, self.session, self.access, self.release]
            .iter()
            .filter(|on| **on)
            .count()
    }
}

pub fn words(given: &[String]) -> Result<Ask, u8> {
    let mut ask = Ask::default();
    let given = match given {
        [word] if word.is_empty() => &[][..],
        _ => given,
    };
    for word in given {
        let seen = match word.as_str() {
            "--check" => std::mem::replace(&mut ask.check, true),
            "--cycle" => std::mem::replace(&mut ask.cycle, true) || ask.tokens() > 1,
            "--session" => std::mem::replace(&mut ask.session, true) || ask.tokens() > 1,
            "--access" => std::mem::replace(&mut ask.access, true) || ask.tokens() > 1,
            "--release" => std::mem::replace(&mut ask.release, true) || ask.tokens() > 1,
            "--login" => std::mem::replace(&mut ask.login, true),
            _ => true,
        };
        if seen {
            eprintln!("{USAGE}");
            return Err(64);
        }
    }
    Ok(ask)
}

const NEEDS: [&str; 3] = ["TEHAS_HOME", "TEHAS_GITHUB_APP_ID", "TEHAS_REPO"];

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
    token_dir(if cycle {
        TokenDir::Cycle
    } else {
        TokenDir::App
    })
}

/// The token `ask` names: its narrowing, the directory it is kept in and the
/// one its installation and login are looked up in. `repo` is TEHAS_REPO and
/// `release` the release read's repository. Pure: the caller reads the
/// settings. Err is the line to say when a repository is not
/// `<owner>/<name>`.
fn chosen(
    ask: &Ask,
    repo: &str,
    release: &str,
    read_only: bool,
) -> Result<(Narrowing, TokenDir, TokenDir), String> {
    let (on, caller, dir, lookup) = if ask.release {
        (
            release,
            Caller::Release,
            TokenDir::Release,
            TokenDir::Release,
        )
    } else if ask.access {
        (repo, Caller::Access, TokenDir::Access, TokenDir::App)
    } else if ask.session {
        (repo, Caller::Cycle, TokenDir::Session, TokenDir::App)
    } else if ask.cycle {
        (repo, Caller::Cycle, TokenDir::Cycle, TokenDir::App)
    } else {
        (repo, Caller::Writer, TokenDir::App, TokenDir::App)
    };
    let narrowing = Narrowing::of(on, caller, read_only).ok_or_else(|| {
        let name = if ask.release {
            "TEHAS_RELEASE_REPO"
        } else {
            "TEHAS_REPO"
        };
        format!("{name} ({on}) is not <owner>/<name>")
    })?;
    Ok((narrowing, dir, lookup))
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
/// when the instance is read only, from the one `Caller::permissions`
/// source, kept in the cycle's own directory so the shim's ask and
/// `--cycle` share one token. It never yields more than the cycle's
/// table, and the App is never entered.
pub fn token_env() -> Result<String, u8> {
    token_env_with(&env_lookup)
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
        if Narrowing::of(&repo, Caller::Cycle, on).is_none() {
            eprintln!("tehas: TEHAS_REPO ({repo}) is not <owner>/<name>");
            return Err(78);
        }
        let dir = Home::new(PathBuf::from(lookup("TEHAS_HOME").unwrap_or_default()))
            .token_dir(TokenDir::Cycle);
        return mint
            .token(&dir, lookup, on, "cycle token")
            .map_err(|miss| match miss {
                Miss::Unreached => MINT_NO_HOST,
                Miss::Reached => 1,
                Miss::Settings => tehas_core::exit::SETTINGS,
            });
    }
    settings::require(&NEEDS)?;
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    let Some(narrowing) = Narrowing::of(&repo, Caller::Writer, read_only::on()) else {
        eprintln!("tehas: TEHAS_REPO ({repo}) is not <owner>/<name>");
        return Err(78);
    };
    token(&App::loaded(), &kept_in(false), &kept_in(false), &narrowing).ok_or(1)
}

/// What a lender asks of the app: GitHub's whole answer for a token of the
/// narrowing, or None.
type Mint = Box<dyn Fn(&Narrowing) -> Option<Vec<u8>> + Send + Sync>;

/// One caller's lender over the app's mint: its narrowing, and the token
/// last minted, held in memory alone and lent again while it has at least
/// 10 minutes left, so the host's renewal, asked with less than nine
/// minutes left, always gets a new one. After a failed mint it lends
/// nothing, and asks no mint, for [`FAILED_WAIT`]. The lock is held only
/// to read or store what is kept, never across a mint: two lends that find
/// no fresh token may both mint, and the token that lasts longer is kept,
/// whichever answers last. A mint that fails leaves a kept token in place.
struct Minted {
    narrowing: Narrowing,
    mint: Mint,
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
    fn new(narrowing: Narrowing, mint: Mint) -> Minted {
        Minted {
            narrowing,
            mint,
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
        let minted = (self.mint)(&self.narrowing).and_then(|a| exchanged(&a, (self.now)()));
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
/// direct path the adapter's reads, minted by ops with their own
/// narrowing; None where the settings name no app, so nothing needs one.
/// Both halves read the settings `lookup` gives: the stamp's choice and
/// the mint's never come from two sources. The gate's program and the
/// law below call this one function, so the law runs the composition the
/// gate runs.
pub fn lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::PluginGate, lookup)
        .or_else(|| lender_with(lookup, Caller::AdapterRead))
}

/// The minted half of [`lender`]: the adapter's reads with `caller`'s
/// narrowing, minted from the app the settings `lookup` gives. The
/// direct path's composition, where no upstream is named.
fn lender_with(
    lookup: &dyn Fn(&str) -> Option<String>,
    caller: Caller,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    let set = |name: &str| lookup(name).filter(|v| !v.is_empty());
    if NEEDS.iter().any(|name| set(name).is_none()) {
        return None;
    }
    let narrowing = Narrowing::of(&set("TEHAS_REPO")?, caller, read_only::on())?;
    let app = App::loaded_with(lookup);
    let dir = Home::new(PathBuf::from(set("TEHAS_HOME")?)).token_dir(TokenDir::App);
    let mint: Mint = Box::new(move |n: &Narrowing| {
        let installation = app.installation(n.repo(), &dir)?;
        app.mint(&installation, n)
    });
    Some(std::sync::Arc::new(Minted::new(narrowing, mint)))
}

/// Where the adapter host's socket directory for this instance is, the
/// three answers a caller of the adapter host acts on: `Ok(Some(dir))`
/// names the directory its operator is asked at, `Ok(None)` means this
/// instance has no adapter host and the caller reads GitHub directly, as
/// the poll's callers do, and `Err` is the line naming what stands in the
/// way, so a person can act on it.
///
/// (a) `TEHAS_ADAPTER_SOCK_DIR`, set and naming a directory in `lookup`:
///     that directory, any spaces about the value trimmed away. A value
///     that is empty or only spaces counts as unset for the environment;
///     a blank value in the drop in is refused by name under (b). (b)
///     Else the drop in that
///     `bootstrap.sh plugins` leaves for the dispatcher's unit,
///     `HOME`/.config/systemd/user/tehas-dispatch.service.d/
///     tehas-adapter.conf, read from the person's home as `lookup` gives
///     it: the directory its `Environment` line names, spaces about it
///     trimmed; a drop in that
///     cannot be read, that names no `TEHAS_ADAPTER_SOCK_DIR`, or that
///     names a blank one, is refused by name. Only the one form that
///     `bootstrap.sh` writes is read, `Environment=TEHAS_ADAPTER_SOCK_DIR=
///     <dir>`: any other form of the line is refused by name. (c) Else,
///     with no drop in: no adapter host for this instance. The plugin
///     part is what serves an instance with an adapter host: every
///     release install carries the adapter's program in libexec, so
///     that program alone is no evidence and the drop in is the one left.
pub(crate) fn adapter_sock_dir(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<String>, String> {
    if let Some(dir) = lookup(tehas_core::features::ADAPTER_SOCK_VAR)
        .map(|dir| dir.trim().to_string())
        .filter(|dir| !dir.is_empty())
    {
        return Ok(Some(dir));
    }
    // (b) The drop in of the dispatcher's unit, under the person's home:
    // the units take the directory from that file, and a run from a login
    // shell asks the same file when the environment names nothing.
    let Some(home) = lookup("HOME").filter(|home| !home.is_empty()) else {
        return Ok(None);
    };
    let drop_in = std::path::Path::new(&home)
        .join(".config/systemd/user/tehas-dispatch.service.d")
        .join("tehas-adapter.conf");
    // What stands where the drop in should be is itself the answer only
    // when it says it is gone: a directory on the path that gives no
    // search, and a link whose target is gone, are not an absent drop in.
    // Only the plain NotFound is the absence; every other failed sight,
    // and every failed read of an entry that was sighted, is the refusal
    // by name, so no half-seen drop in sends the caller to gh.
    match std::fs::symlink_metadata(&drop_in) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(refuse_the_drop_in(&drop_in, "cannot be read")),
        Ok(_) => {}
    }
    let text = std::fs::read_to_string(&drop_in)
        .map_err(|_| refuse_the_drop_in(&drop_in, "cannot be read"))?;
    // The line the units take the directory from, last one wins as the
    // unit manager reads the file; one pair of surrounding double quotes
    // comes off the value, the only wrapping such a line can carry.
    let named = text.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix("Environment=TEHAS_ADAPTER_SOCK_DIR=")
            .map(|value| value.trim().trim_matches('"').trim().to_string())
    });
    match named {
        None => Err(refuse_the_drop_in(
            &drop_in,
            "names no TEHAS_ADAPTER_SOCK_DIR",
        )),
        Some(dir) if dir.trim().is_empty() => Err(refuse_the_drop_in(
            &drop_in,
            "names a blank TEHAS_ADAPTER_SOCK_DIR",
        )),
        Some(dir) => Ok(Some(dir)),
    }
}

/// The reason a drop in that stands where the units' directory should be
/// named gives none: the line names the file itself, the setting it should
/// hold, and the directory the units take there. It never sends the person
/// to unset the environment: on this branch that is no way to read GitHub.
fn refuse_the_drop_in(path: &std::path::Path, said: &str) -> String {
    format!(
        "{}: the drop in of the tehas dispatcher unit at {} {said}; the tehas units take the adapter host's socket directory in that file, under /var/lib/tehas/<id>/sock; fix it and run again",
        tehas_core::features::ADAPTER_SOCK_VAR,
        path.display(),
    )
}

/// The operator's site of the instance the settings `lookup` and `home`
/// name, the three answers a caller of the adapter host acts on:
/// `Ok(Some(site))` names the operator's site, over the console's own
/// caller socket, at the socket directory this instance's operator is
/// asked at, `Ok(None)` means this instance has no adapter host to ask and
/// the caller reads GitHub directly, as the poll's callers do, and `Err`
/// is the line naming what stands in the way, so a person can act on it.
/// `pin` is the project's id on record as the caller read it, which the
/// site holds its writes to. The rule is the one the reads follow: the gh
/// stub of the suites and a lab build keeps its callers on the gh of their
/// own PATH, whatever the host holds, as every other caller of the adapter
/// host does there; the adapter host is taken only where it is installed
/// and on for this home (`tehas_core::features::adapter_installed_in`, the
/// half the poll's callers check through `adapter_host_in` before them),
/// so a host with no adapter program reads GitHub directly whatever a
/// drop in names; and the socket directory is the one `adapter_sock_dir`
/// settles, from the environment or the plugin part's drop in, its
/// refusals passing through in the drop in's own words. A caller refuses
/// on an `Err` and asks GitHub no other way; on `Ok(None)` its own handle
/// of the direct path answers, and on the adapter branch no runner of gh
/// is made.
pub fn operator_site_in(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
    // The suites and a lab build keep their callers on the gh of their own
    // PATH: under the gh stub the direct path answers, whatever the host
    // holds, as every other caller of the adapter host does there.
    let get = |name: &str| lookup(name).unwrap_or_default();
    if tehas_core::features::gh_stub_in(&get) {
        return Ok(None);
    }
    // The branch is the poll's rule with the directory settled the
    // helper's way: the adapter host is taken only where it is installed
    // and on for this home, the half the poll's callers check through
    // adapter_host_in before them. Where no host is installed, the caller
    // reads GitHub directly whatever a drop in names, as the poll does.
    if !tehas_core::features::adapter_installed_in(lookup, home) {
        return Ok(None);
    }
    match adapter_sock_dir(lookup)? {
        // The instance has an adapter host: the caller asks its operator,
        // and no runner of the direct path is made behind this answer.
        Some(dir) => operator_site(lookup, home, &dir, pin).map(Some),
        // The plugin part never ran for this instance: the caller reads
        // GitHub directly, as the poll's callers do.
        None => Ok(None),
    }
}

/// A tickets handle for a read a person waits on, on the branch the
/// instance holds: the operator's site where `operator_site_in` settles
/// one, asked as the factory by `caller`; `Err` with the reason when there
/// is no handle, the refusal in the words `operator_site_in` gives, or the
/// answer of a site that serves no tickets port, whose own line the
/// refusal carries beside the fixed sentence. The caller refuses on an
/// `Err` and asks GitHub no other way. Where `operator_site_in` answers no
/// site, `direct` is the handle, as on a host before the plugin part and
/// as the poll reads; on the adapter branch it never runs, so no runner of
/// gh is made there.
pub fn operator_tickets(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    caller: &'static str,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
    direct: impl FnOnce() -> Box<dyn tehas_ports::Tickets>,
) -> Result<Box<dyn tehas_ports::Tickets>, String> {
    match operator_site_in(lookup, home, pin)? {
        // The read asks the operator's site, and the caller's maker of a
        // gh handle never runs.
        Some(site) => {
            use tehas_ports::{Actor, Caller, Scope};
            site.tickets(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Tickets>)
                .map_err(|outcome| {
                    format!("no site serves the tickets port: {}", outcome.line())
                })
        }
        None => Ok(direct()),
    }
}

/// The operator's site over the console's own caller socket, asked at the
/// socket directory `sock_dir` the caller settled on, or the reason the
/// site could not be had: the host down or silent, or the project's id on
/// record unreadable, each said as the poll's preflight says its
/// `down.why`. The given directory stands where the environment's own name
/// would have it: the drop in is the witness, not the shell. The id on
/// record names the factory to the host, as the poll's site names it, and
/// the site holds its writes to that id.
fn operator_site(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    sock_dir: &str,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
) -> Result<Box<dyn tehas_ports::Site>, String> {
    // An id on record that cannot be read is refused before the host is
    // asked, in the store's own words: the site holds its writes to a pin
    // it does not have, and a read that cannot say what it pins is no read
    // to answer with the host's silence or health.
    if let Err(why) = pin.as_ref() {
        return Err(why.clone());
    }
    let bot = home.map(|home| tehas_core::accounts::bot(home).1);
    let ask = |name: &str| -> Option<String> {
        if name == tehas_adapter_api::operator::SOCK_DIR {
            Some(sock_dir.to_string())
        } else {
            lookup(name)
        }
    };
    tehas_adapter_api::operator::connect_with(
        &ask,
        tehas_adapter_api::sockets::Socket::Console,
        pin,
        bot.flatten(),
        tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::Console, lookup),
    )
    .map(|site| Box::new(site) as Box<dyn tehas_ports::Site>)
    .map_err(|down| down.why)
}

/// The token of the update's read of tehas's own releases, when the instance
/// names a release repository of its own (TEHAS_RELEASE_REPO, other than the
/// one built in): Contents read on that repository alone, kept in
/// state/github-release with its own installation and login. None when the
/// instance names none, when the settings name no app, or when no token
/// could be had (said on standard error): the read then goes through the gh
/// the host finds, as before, and a private release repository it cannot
/// read says so.
pub fn release_token() -> Option<String> {
    if UpstreamMint::of(&env_lookup, law_resolve()).is_some() {
        // The release read is an App ask: with an upstream named it has
        // no route, and the read goes through the gh the host finds.
        return None;
    }
    if NEEDS
        .iter()
        .any(|name| env::var_os(name).is_none_or(|v| v.is_empty()))
    {
        return None;
    }
    let narrowing = release_narrowing(&env::var("TEHAS_RELEASE_REPO").unwrap_or_default())?;
    let dir = token_dir(TokenDir::Release);
    token(&App::loaded(), &dir, &dir, &narrowing)
}

/// The release read's narrowing for the instance's TEHAS_RELEASE_REPO: None
/// when it is empty or names the repository built in, which is public and
/// read as before, or is not `<owner>/<name>`.
fn release_narrowing(setting: &str) -> Option<Narrowing> {
    if setting.is_empty() || setting.eq_ignore_ascii_case(tehas_core::release::pinned_repo()) {
        return None;
    }
    Narrowing::of(setting, Caller::Release, false)
}

/// Give the gh children of this process the app's credential when the
/// person gave none: the token comes from the one owner `token_env` and
/// goes under the two names gh and the host's shim read, the way `ids
/// record` does. A token of the person's own stands untouched. `Err` is
/// the status `token_env` said its reason for: a host whose gh logs in by
/// itself still works, so the caller keeps its own words.
pub fn give_gh_the_app() -> Result<(), u8> {
    if !env::var("GH_TOKEN").unwrap_or_default().is_empty() {
        return Ok(());
    }
    let token = token_env()?;
    env::set_var("GH_TOKEN", &token);
    env::set_var("TEHAS_GH_TOKEN", &token);
    Ok(())
}

/// The operator's site a law holds for the served session ask, as the
/// cycle's and the dispatcher's verbs hold theirs: a law of the tests
/// beside this module puts its own site here and the served branch asks it
/// instead of connecting, so no socket is opened. Production holds nothing
/// here and connects on the console's own caller socket.
#[cfg(test)]
static SESSION_SITE: std::sync::Mutex<Option<std::sync::Arc<dyn tehas_ports::Site>>> =
    std::sync::Mutex::new(None);

/// A law holds `site` for the served session ask.
#[cfg(test)]
pub(crate) fn hold_the_session_site(site: std::sync::Arc<dyn tehas_ports::Site>) {
    *SESSION_SITE.lock().unwrap_or_else(|e| e.into_inner()) = Some(site);
}

/// The law is done with its site.
#[cfg(test)]
pub(crate) fn clear_the_session_site() {
    *SESSION_SITE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The site a law holds, if one stands held: production never does.
fn held_session_site() -> Option<std::sync::Arc<dyn tehas_ports::Site>> {
    #[cfg(test)]
    {
        SESSION_SITE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    #[cfg(not(test))]
    {
        None
    }
}

// The clock a law sets for the served session ask's expiry check: with one
// set, an answer's expiry is ahead or past by the law's choice alone. The
// command always runs with none, which reads the clock.
#[cfg(test)]
thread_local! {
    static LAW_NOW: std::sync::Mutex<Option<i64>> = const { std::sync::Mutex::new(None) };
}

/// The time the served session ask reads: a law's fixed time where one is
/// set, else the clock.
fn session_now() -> i64 {
    #[cfg(test)]
    {
        if let Some(at) = LAW_NOW.with(|slot| *slot.lock().unwrap_or_else(|e| e.into_inner())) {
            return at;
        }
    }
    time::now()
}

/// A law sets the clock the served session ask reads.
#[cfg(test)]
pub(crate) fn set_law_now(at: i64) {
    LAW_NOW.with(|slot| *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(at));
}

/// The law is done with its clock.
#[cfg(test)]
pub(crate) fn clear_law_now() {
    LAW_NOW.with(|slot| *slot.lock().unwrap_or_else(|e| e.into_inner()) = None);
}

/// The session's token from the GitHub adapter, as the operator's site
/// answers it (tehas-factory #4884), where the instance keeps the adapter
/// host: the operator's site is asked for a token of the session's scope
/// and `Ok(Some(token))` is its answer, kept in the session's directory
/// beside the mount the container reads. `Ok(None)` says no adapter host
/// stands for this home (or its callers run on the gh of their own PATH):
/// the caller's direct helpers run as today. `Err` is the status whose
/// reason was said on standard error: a grant the site refused, an answer
/// with no token or no expiry ahead in it, a drop in that names no usable
/// directory, or a host that cannot be reached. None of them puts anything
/// in the environment. The App key is read nowhere on this branch and no
/// App endpoint is asked. The renewer, which is the App path's own, does
/// not run here either: the answer lives as long as the site's expiry says.
fn adapter_session_token(who: &'static str) -> Result<Option<String>, u8> {
    // Suites and lab builds keep their callers on the gh of their own
    // PATH, as every other caller of the adapter host does there.
    let get = |name: &str| env_lookup(name).unwrap_or_default();
    if tehas_core::features::gh_stub_in(&get) {
        return Ok(None);
    }
    let home = Home::from_env().map(|home| home.root().to_path_buf());
    if !tehas_core::features::adapter_installed_in(&env_lookup, home.as_deref()) {
        return Ok(None);
    }
    let site = match held_session_site() {
        Some(site) => site,
        None => {
            let dir = match adapter_sock_dir(&env_lookup) {
                Ok(Some(dir)) => dir,
                Ok(None) => return Ok(None),
                Err(why) => {
                    eprintln!("tehas: {who}: {why}");
                    return Err(78);
                }
            };
            // The ask writes nothing, so no id is asked for to pin it.
            match operator_site(&env_lookup, home.as_deref(), &dir, Ok(None)) {
                Ok(site) => std::sync::Arc::from(site),
                Err(why) => {
                    eprintln!("tehas: {who}: the adapter is not reachable: {why}");
                    return Err(78);
                }
            }
        }
    };
    use tehas_ports::{Actor, Caller, Scope};
    let answer = match site
        .identity(&Actor::Ours(Scope::Session), Caller::new(who))
        .map(|mut handle| handle.token(Scope::Session))
    {
        Ok(Ok(token)) => token,
        Ok(Err(why)) | Err(why) => {
            eprintln!(
                "tehas: the session's token was not granted by the adapter: {}",
                why.line()
            );
            return Err(1);
        }
    };
    if answer.secret.expose().is_empty() {
        eprintln!(
            "tehas: the session's token was not granted by the adapter: its answer held no token"
        );
        return Err(1);
    }
    // An answer the clock has passed is the refusal it is: no expired
    // token is handed to a container or kept beside its mount.
    let now = session_now();
    if answer.until.secs() <= now {
        eprintln!("tehas: the session's token was not granted by the adapter: its answer held no expiry ahead");
        return Err(1);
    }
    let token = answer.secret.expose().to_string();
    let dir = token_dir(TokenDir::Session);
    if fs::create_dir_all(&dir).is_err() {
        eprintln!(
            "tehas: the session's token directory could not be made in {}",
            dir.display()
        );
        return Err(1);
    }
    // A token of the other path goes before this one, as on every path: no
    // reader ever sees a token beside the upstream's mark, and a mark that
    // will not come down keeps no token.
    let mark = dir.join(UPSTREAM_MARK);
    if fs::symlink_metadata(&mark).is_ok() {
        for name in ["token", "token.expires"] {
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
    if !keep(&dir, &token, answer.until.secs(), Some(read_only::on())) {
        eprintln!(
            "tehas: the adapter's session token could not be kept in {}",
            dir.display()
        );
        return Err(1);
    }
    Ok(Some(token))
}

/// Give this process the two tokens a planning turn's or a dev session's
/// container is started with, the one owner of that pair. Where the
/// operator's site was kept the App is asked nothing and the adapter's
/// answer is all the container is given, the same name as today. With an
/// upstream named the App is asked nothing either: the host's own name
/// comes down and the session's mint through the port is all the container
/// is given. Without one the App's token stands in `GH_TOKEN` and the
/// narrowed one in the container's name. `who` names the asking command
/// in the lines said on standard error; `Err` is the status whose reason
/// was said there.
pub fn give_session_tokens(who: &'static str) -> Result<(), u8> {
    // Where the operator's site was kept, its answer is all the container
    // is given, under the same name as today. A refusal stops here, with
    // nothing of it in the environment.
    if let Some(token) = adapter_session_token(who)? {
        env::remove_var("GH_TOKEN");
        env::remove_var(tehas_core::sandbox::CYCLE_TOKEN);
        env::set_var(tehas_core::sandbox::CYCLE_TOKEN, token);
        return Ok(());
    }
    if names_upstream() {
        // With an upstream named the App is asked nothing: the session's
        // mint below is all the session is given, and the host's ask
        // answers with the cycle's mint alone.
        env::remove_var("GH_TOKEN");
    } else {
        let token = token_env().inspect_err(|_| {
            eprintln!("{who}: no GitHub token for the app");
        })?;
        if token.is_empty() {
            eprintln!("{who}: GH_TOKEN is not set (source ~/tehas/env.sh)");
            return Err(64);
        }
        env::set_var("GH_TOKEN", token);
    }
    // What the container is given instead: the narrowed one, which reads
    // issues. The command keeps the app's own for what it writes itself.
    env::remove_var(tehas_core::sandbox::CYCLE_TOKEN);
    let narrowed = session_token_env().inspect_err(|_| {
        eprintln!("{who}: no narrowed GitHub token for the app");
    })?;
    env::set_var(tehas_core::sandbox::CYCLE_TOKEN, narrowed);
    // The container reads it from its directory for as long as it runs.
    renew_session();
    Ok(())
}

/// The narrowed token of a planning turn's or a dev session's container, kept
/// in state/github-session: the product repository, Contents and Pull
/// requests write, Issues read. The command keeps the app's own token (see
/// `token_env`) for what it writes to the tracker itself.
fn session_token_env() -> Result<String, u8> {
    let mint = UpstreamMint::of(&env_lookup, law_resolve());
    let needs: &[&str] = if mint.is_some() {
        &NEEDS_WITHOUT_APP
    } else {
        &NEEDS
    };
    settings::require(needs)?;
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    let Some(narrowing) = Narrowing::of(&repo, Caller::Cycle, read_only::on()) else {
        eprintln!("tehas: TEHAS_REPO ({repo}) is not <owner>/<name>");
        return Err(78);
    };
    let session = token_dir(TokenDir::Session);
    if let Some(mint) = mint {
        let _ = narrowing;
        return mint
            .token(&session, &env_lookup, read_only::on(), "session token")
            .map_err(|_| 1);
    }
    token(&App::loaded(), &session, &kept_in(false), &narrowing).ok_or(1)
}

/// Keeps state/github-session fresh for the rest of this process, as
/// `tehas-cycle renew` keeps a cycle's token: a thread asks `tehasbot
/// github-token --session` every TEHAS_GITHUB_RENEW_EVERY seconds, as
/// `renew::every` reads it, the first one period after the start, and
/// `renew::RETRY` seconds after a failed ask. A planning turn and a dev session
/// run their container in this process, so the thread ends with them.
fn renew_session() {
    static NEVER: AtomicBool = AtomicBool::new(false);
    let every = renew::every(&env::var("TEHAS_GITHUB_RENEW_EVERY").unwrap_or_default());
    let cmd = home_dir("bin/tehasbot");
    session_renewer(cmd, every, renew::RETRY, &NEVER, renew::epoch_seconds);
}

fn session_renewer(
    cmd: PathBuf,
    every: u64,
    retry: u64,
    stop: &'static AtomicBool,
    now: renew::Now,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        // The command has just made the token: the first ask is one period on.
        renew::stand_still(every, stop, now);
        let args = ["github-token".to_string(), "--session".to_string()];
        renew::renew(&cmd, &args, every, retry, stop, now);
    })
}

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
        let what = if ask.check {
            "--check"
        } else if ask.access {
            "--access"
        } else if ask.release {
            "--release"
        } else if ask.login {
            "--login"
        } else {
            ""
        };
        if !what.is_empty() {
            return no_route(what);
        }
    }
    let needs: &[&str] = if mint.is_some() {
        &NEEDS_WITHOUT_APP
    } else {
        &NEEDS
    };
    if let Err(rc) = settings::require(needs) {
        return rc;
    }
    let repo = env::var("TEHAS_REPO").unwrap_or_default();
    let release = tehas_core::release::repo().unwrap_or_default();
    let (narrowing, dir, lookup) = match chosen(&ask, &repo, &release, read_only::on()) {
        Ok(chosen) => chosen,
        Err(line) => {
            eprintln!("tehas github-token: {line}");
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
            Err(_) => return 1,
        }
    }
    let app = App::loaded();
    if ask.login {
        let Some(login) = app.login(&lookup) else {
            return 1;
        };
        say(&login);
        return 0;
    }
    let Some(token) = token(&app, &dir, &lookup, &narrowing) else {
        return 1;
    };
    if ask.check {
        return check(&app, &dir, &lookup, &token, narrowing.repo());
    }
    say(&token);
    0
}

#[cfg(test)]
mod lend_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use tehas_core::testdir::TestDir;

    /// The process's settings (`TEHAS_GITHUB_API` and the rest) belong to
    /// one law at a time: every law that reads them through a running
    /// `main` or a mint holds this. A law elsewhere that must read the
    /// environment takes a child of the test binary instead, as the laws
    /// of [`crate::holds`] do: nothing crosses this module for it.
    static API: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(test)]
    mod operator_read_tests;
    #[cfg(test)]
    mod served_session_tests;
    #[cfg(test)]
    mod upstream_tests;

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

    /// The cycle's body on `repo`, as it was made before the callers had a
    /// table.
    fn cycle(repo: &str, read_only: bool) -> Option<String> {
        Narrowing::of(repo, Caller::Cycle, read_only).map(|n| n.body())
    }

    /// The host's own token on acme/widget.
    fn writer() -> Narrowing {
        Narrowing::of("acme/widget", Caller::Writer, false).unwrap()
    }

    fn dir(name: &str) -> TestDir {
        TestDir::new(&format!("github-{name}"))
    }

    fn put(d: &TestDir, token: &str, until: &str) {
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
        assert!(keep(d.path(), "ghs_new", 2_000_000_000, None));
        assert_eq!(fs::read_to_string(d.join("token")).unwrap(), "ghs_new\n");
        assert_eq!(
            fs::read_to_string(d.join("token.expires")).unwrap(),
            "2000000000\n"
        );
        assert_ne!(fs::metadata(d.join("token")).unwrap().ino(), old);
        for name in ["token", "token.expires"] {
            let mode = fs::metadata(d.join(name)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
        assert!(!d.join("token.new").exists());
        assert!(!d.join("token.expires.new").exists());
    }

    #[test]
    fn a_token_that_cannot_be_moved_leaves_nothing_beside_it() {
        let d = dir("nomove");
        fs::create_dir(d.join("token")).unwrap();
        assert!(!keep(d.path(), "ghs_new", 2_000_000_000, None));
        assert!(!d.join("token.new").exists());
        assert!(!d.join("token.expires.new").exists());
        assert!(!d.join("token.expires").exists());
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

    /// The pages of one read settle on their own, without a network: the
    /// page that answers ends the read; an unreadable page says nothing even
    /// when a later page would answer, and so do a page the call cannot
    /// make and a full limit of next pages.
    #[test]
    fn the_pages_settle_on_their_answer() {
        assert_eq!(
            settles(vec![Some(Answer::Unreadable), Some(Answer::NotHere)].into_iter()),
            None
        );
        assert_eq!(
            settles(vec![Some(Answer::NextPage), Some(Answer::Found("7".to_string()))].into_iter()),
            Some(true)
        );
        assert_eq!(
            settles(vec![Some(Answer::NotHere)].into_iter()),
            Some(false)
        );
        assert_eq!(settles(vec![None].into_iter()), None);
        assert_eq!(
            settles((0..MAX_PAGES).map(|_| Some(Answer::NextPage))),
            None
        );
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
        assert_eq!(
            words_of(&["--login"]),
            Ok(Ask {
                login: true,
                ..Ask::default()
            })
        );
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

        assert!(keep(d.path(), "ghs_reads", 2_000_000_000, Some(true)));
        assert!(d.join(READ_ONLY_MARK).exists());
        assert_eq!(kept(d.path(), 0, Some(true)).as_deref(), Some("ghs_reads"));
        assert_eq!(kept(d.path(), 0, Some(false)), None);

        assert!(keep(d.path(), "ghs_writes", 2_000_000_000, Some(false)));
        assert!(!d.join(READ_ONLY_MARK).exists());
        assert_eq!(kept(d.path(), 0, Some(true)), None);
        assert_eq!(
            kept(d.path(), 0, Some(false)).as_deref(),
            Some("ghs_writes")
        );
    }

    #[test]
    fn a_cycles_token_is_kept_apart_from_the_apps() {
        assert!(kept_in(true).ends_with("state/github-cycle"));
        assert!(kept_in(false).ends_with("state/github"));
        assert!(token_dir(TokenDir::Session).ends_with("state/github-session"));
    }

    // A turn or a session that runs past one renewal period reads a token
    // made after it started: the stand-in for tehasbot writes a new one each
    // time it is asked, as github-token --session does once the kept one is
    // near its end. It writes the token before it notes the ask, so two asks
    // noted mean the second token is in place. The clock moves a period at
    // every reading, so no wait stands on the wall.
    #[test]
    fn a_session_past_one_renewal_period_reads_a_fresh_token() {
        static STOP: AtomicBool = AtomicBool::new(false);
        static CLOCK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        fn racing() -> u64 {
            CLOCK.fetch_add(1000, std::sync::atomic::Ordering::SeqCst)
        }
        let d = dir("session-renew");
        let kept = Home::new(d.path()).token_dir(TokenDir::Session);
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("token"), "ghs_first\n").unwrap();
        let cmd = d.path().join("tehasbot");
        tehas_core::testing::write_exe(&cmd, format!(
                "#!/bin/sh\n[ \"$*\" = \"github-token --session\" ] || exit 64\nn=$(($(cat '{0}/asked' 2>/dev/null | wc -l) + 1))\nprintf 'ghs_%s\\n' \"$n\" >'{1}/token.new' && mv '{1}/token.new' '{1}/token'\necho \"$*\" >>'{0}/asked'\n",
                d.path().display(),
                kept.display()
            ),
        ).unwrap();
        let thread = session_renewer(cmd, 1, 1, &STOP, racing);
        let until = Instant::now() + Duration::from_secs(10);
        let asked = || fs::read_to_string(d.path().join("asked")).unwrap_or_default();
        while asked().lines().count() < 2 && Instant::now() < until {
            sleep(Duration::from_millis(50));
        }
        STOP.store(true, std::sync::atomic::Ordering::SeqCst);
        thread.join().unwrap();
        assert!(asked().lines().count() >= 2, "{}", asked());
        let token = fs::read_to_string(kept.join("token")).unwrap();
        assert_ne!(token, "ghs_first\n");
        assert_ne!(token, "ghs_1\n");
    }

    // A fake GitHub on a local port: each route is (METHOD path, status,
    // body); every request line it gets is kept, and every request body
    // beside its route.
    struct Fake {
        url: String,
        hits: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        bodies: std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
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
        Fake { url, hits, bodies }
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
        env::set_var("TEHAS_GITHUB_API", &fake.url);
        let out = run();
        env::remove_var("TEHAS_GITHUB_API");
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
                    "tehas: could not find the GitHub App's installation on acme/widget: {}",
                    why.line()
                )
            );
        }
    }

    #[test]
    fn a_manifest_code_is_converted_without_auth() {
        let f = fake(&[(
            "POST /app-manifests/abc123/conversions",
            201,
            r#"{"id":9,"slug":"acme-factory"}"#,
        )]);
        let (made, again) = against(&f, || {
            (convert_manifest("abc123"), convert_manifest("other"))
        });
        assert_eq!(made, Ok(br#"{"id":9,"slug":"acme-factory"}"#.to_vec()));
        assert_eq!(again, Err(Outcome::NotFound.line().to_string()));
        assert_eq!(f.count("POST /app-manifests/abc123/conversions"), 1);
    }

    #[test]
    fn an_account_is_an_organisation_or_a_user() {
        let f = fake(&[
            ("GET /users/acme", 200, r#"{"type":"Organization"}"#),
            ("GET /users/alice", 200, r#"{"type":"User"}"#),
        ]);
        let got = against(&f, || (is_org("acme"), is_org("alice"), is_org("ghost")));
        assert_eq!(
            got,
            (
                Ok(true),
                Ok(false),
                Err(Outcome::NotFound.line().to_string())
            )
        );
    }

    #[test]
    fn reach_and_installations_ask_with_the_apps_jwt() {
        let d = dir("reach");
        let app = app_of(&d);
        let f = fake(&[INSTALLED, ("GET /app/installations", 200, r#"[{"id":77}]"#)]);
        let got = against(&f, || {
            (
                app.reaches("acme/widget"),
                app.reaches("acme/other"),
                app.installations(),
            )
        });
        assert_eq!(
            got,
            (
                Ok(()),
                Err(Outcome::NotFound.line().to_string()),
                Ok(Some(1))
            )
        );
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
        let got = against(&f, || token(&app, &tokens, d.path(), &writer()));
        assert_eq!(got.as_deref(), Some("ghs_new"));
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
        let got = against(&f, || token(&app, &tokens, d.path(), &writer()));
        assert_eq!(got, None);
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
            "TEHAS_GITHUB_APP_ID" => Some("77".to_string()),
            "TEHAS_GITHUB_APP_KEY" => Some(key_at.clone()),
            "TEHAS_ADAPTER_UPSTREAM" => Some("https://adapter.example.org".to_string()),
            _ => None,
        };
        // The app's lender would be made: the upstream path must not
        // reach it.
        assert!(super::lender_with(&lookup, Caller::AdapterRead).is_some());
        let keys = super::lender(&lookup).expect("the gate's lender is made");
        let bound = keys.bound().expect("the gate stamps its read bound");
        assert!(
            bound.iter().all(|(_, level)| level == "read"),
            "the gate is a reader: {bound:?}"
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

    /// The gate's stamp choice and its mint choice read the one
    /// `lookup`: with no upstream named the same settings make the mint,
    /// and no stamping lender answers on the direct path.
    #[test]
    fn the_direct_composition_lends_the_mint_and_the_upstream_one_does_not() {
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
        let base = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_GITHUB_APP_ID" => Some("77".to_string()),
            "TEHAS_GITHUB_APP_KEY" => Some(key_at.clone()),
            _ => None,
        };
        // No upstream named: the mint's lender, not the stamp.
        let direct = |name: &str| {
            if name == "TEHAS_ADAPTER_UPSTREAM" {
                Some("direct".to_string())
            } else {
                base(name)
            }
        };
        let f = fake(&[SLUG, INSTALLED, MINTED]);
        let keys = super::lender(&direct).expect("the settings make the mint's lender");
        assert_eq!(keys.bound(), None, "the direct path stamps nothing");
        let got = against(&f, || keys.lend());
        assert!(got.is_some(), "the direct path keeps the mint's lender");
        assert_eq!(
            f.count(MINTED.0),
            1,
            "the factory's own token still goes through the App"
        );
    }

    /// The gate's real direct composition lends exactly
    /// what main's lender lent it: the App's mint and nothing else. No
    /// bound, and no resolved entry, so a direct frame carries neither
    /// (the bytes themselves are held at the site, in caller_laws). A
    /// wrapper over the mint that stamped or resolved anything of its
    /// own is red here.
    #[test]
    fn the_direct_gate_composition_lends_only_the_mint() {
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
        // The App's id and key are present and no upstream is named:
        // the settings make the direct composition.
        let lookup = |name: &str| match name {
            "TEHAS_HOME" => Some(home.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            "TEHAS_GITHUB_APP_ID" => Some("77".to_string()),
            "TEHAS_GITHUB_APP_KEY" => Some(key_at.clone()),
            "TEHAS_ADAPTER_UPSTREAM" => Some("direct".to_string()),
            _ => None,
        };
        let keys = super::lender(&lookup).expect("the settings make the mint's lender");
        assert_eq!(keys.bound(), None, "the direct composition stamps no bound");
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
        assert!(got.is_some(), "the mint still answers on the direct path");
        assert_eq!(
            f.count(MINTED.0),
            1,
            "the factory's own token still goes through the App"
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
        env::set_var("TEHAS_GITHUB_API", &f.url);
        let tokens = d.join("tokens");
        let got = token(&app, &tokens, d.path(), &writer());
        env::remove_var("TEHAS_GITHUB_API");
        let (bot, wright) = (
            env::var("TEHAS_BOT_LOGIN"),
            env::var("TEHAS_MILLWRIGHT_LOGIN"),
        );
        env::remove_var("TEHAS_BOT_LOGIN");
        env::remove_var("TEHAS_MILLWRIGHT_LOGIN");
        assert_eq!(got.as_deref(), Some("ghs_new"));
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
        let f = fake(&[SLUG, MINTED]);
        let _held = API.lock().unwrap_or_else(|e| e.into_inner());
        env::set_var("TEHAS_BOT_LOGIN", "acme-old[bot]");
        env::set_var("TEHAS_MILLWRIGHT_LOGIN", "someone");
        env::set_var("TEHAS_GITHUB_API", &f.url);
        let got = token(&app, &d.join("tokens"), d.path(), &writer());
        env::remove_var("TEHAS_GITHUB_API");
        let (bot, wright) = (
            env::var("TEHAS_BOT_LOGIN"),
            env::var("TEHAS_MILLWRIGHT_LOGIN"),
        );
        env::remove_var("TEHAS_BOT_LOGIN");
        env::remove_var("TEHAS_MILLWRIGHT_LOGIN");
        assert_eq!(got.as_deref(), Some("ghs_new"));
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
        fs::write(&ids, "acme-old[bot] 4242\n").unwrap();
        // A pair that cannot be written leaves the old login kept: here a
        // directory stands where the new file is written first.
        let tmp = ids.with_extension(format!("tmp{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let f = fake(&[SLUG]);
        let got = against(&f, || app.login_now(&lookup));
        assert_eq!(got.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(fs::read_to_string(&ids).unwrap(), "acme-old[bot] 4242\n");
        assert_eq!(
            fs::read_to_string(lookup.join("login")).unwrap(),
            "acme-old[bot]\n"
        );
        // The next token sees the rename again and records the id first.
        fs::remove_dir_all(&tmp).unwrap();
        let got = against(&f, || app.login_now(&lookup));
        assert_eq!(got.as_deref(), Some("acme-factory[bot]"));
        assert_eq!(
            fs::read_to_string(&ids).unwrap(),
            "code-host acme-factory[bot] 4242\ncode-host acme-old[bot] 4242\n"
        );
        assert_eq!(
            fs::read_to_string(lookup.join("login")).unwrap(),
            "acme-factory[bot]\n"
        );
    }

    #[test]
    fn a_login_github_still_says_is_not_written_again() {
        let d = dir("login-same");
        let app = app_of(&d);
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let before = fs::metadata(d.join("login")).unwrap().ino();
        let f = fake(&[SLUG]);
        let got = against(&f, || app.login_now(d.path()));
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
        let got = against(&f, || app.login_now(d.path()));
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
    // they are written.

    /// The words given, as `words` reads them.
    fn asked(given: &[&str]) -> Ask {
        words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>()).unwrap()
    }

    /// The body a caller's flags choose, with the directories its token is
    /// kept and looked up in.
    fn chosen_of(given: &[&str], read_only: bool) -> (String, TokenDir, TokenDir) {
        let (n, dir, lookup) =
            chosen(&asked(given), "acme/widget", "tehas-co/releases", read_only).unwrap();
        (n.body(), dir, lookup)
    }

    #[test]
    fn the_hosts_own_token_names_the_product_and_the_manifests_permissions() {
        // The dispatcher, the cycle supervisor and the console ask with no
        // flag, through the gh shim, `token_env` and `access`'s console.
        for read_only in [false, true] {
            let (body, dir, lookup) = chosen_of(&[], read_only);
            let body: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(body["repositories"], serde_json::json!(["widget"]));
            assert_eq!(
                body["permissions"],
                serde_json::json!({
                    "contents": "write",
                    "issues": "write",
                    "pull_requests": "write",
                    "metadata": "read",
                    "actions": "read",
                    "checks": "read",
                    "statuses": "write"
                })
            );
            assert_eq!((dir, lookup), (TokenDir::App, TokenDir::App));
        }
        assert_eq!(
            writer().body(),
            r#"{"repositories":["widget"],"permissions":{"contents":"write","issues":"write","pull_requests":"write","metadata":"read","actions":"read","checks":"read","statuses":"write"}}"#
        );
    }

    #[test]
    fn the_hosts_own_token_asks_what_the_manifest_gives_and_no_more() {
        let manifest: Value =
            serde_json::from_str(&crate::setup::manifest::json("f", "u", "r", None)).unwrap();
        let (body, _, _) = chosen_of(&[], false);
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["permissions"], manifest["default_permissions"]);
    }

    #[test]
    fn a_cycles_and_a_sessions_token_are_the_cycles_body_each_in_its_own_directory() {
        for (flag, kept) in [
            ("--cycle", TokenDir::Cycle),
            ("--session", TokenDir::Session),
        ] {
            let (body, dir, lookup) = chosen_of(&[flag], false);
            let body: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                body,
                serde_json::json!({"repositories": ["widget"], "permissions":
                    {"contents": "write", "pull_requests": "write", "issues": "read"}}),
                "{flag}"
            );
            assert_eq!((dir, lookup), (kept, TokenDir::App), "{flag}");
            let (body, _, _) = chosen_of(&[flag], true);
            let body: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                body["permissions"],
                serde_json::json!({"contents": "read", "pull_requests": "read", "issues": "read"}),
                "{flag}"
            );
        }
    }

    #[test]
    fn the_gates_token_reads_the_products_metadata_alone_in_its_own_directory() {
        for read_only in [false, true] {
            let (body, dir, lookup) = chosen_of(&["--access"], read_only);
            let body: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                body,
                serde_json::json!({"repositories": ["widget"], "permissions": {"metadata": "read"}})
            );
            assert_eq!((dir, lookup), (TokenDir::Access, TokenDir::App));
        }
    }

    #[test]
    fn the_release_reads_token_reads_the_release_repositorys_contents_alone() {
        for read_only in [false, true] {
            let (body, dir, lookup) = chosen_of(&["--release"], read_only);
            let body: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(
                body,
                serde_json::json!({"repositories": ["releases"], "permissions": {"contents": "read"}})
            );
            assert!(!body.to_string().contains("widget"));
            assert!(!body.to_string().contains("write"));
            // Its own installation and login: a release repository of another
            // owner never rewrites the app's lookup.
            assert_eq!((dir, lookup), (TokenDir::Release, TokenDir::Release));
        }
        let (n, _, _) = chosen(
            &asked(&["--release"]),
            "acme/widget",
            "tehas-co/releases",
            false,
        )
        .unwrap();
        assert_eq!(n.repo(), "tehas-co/releases");
    }

    #[test]
    fn a_repository_that_is_not_owner_and_name_mints_nothing() {
        let bad = |given: &[&str], repo, release| {
            chosen(&asked(given), repo, release, false).unwrap_err()
        };
        assert!(bad(&[], "widget", "tehas-co/releases").starts_with("TEHAS_REPO (widget)"));
        assert!(bad(&["--access"], "", "tehas-co/releases").starts_with("TEHAS_REPO ()"));
        assert!(bad(&["--release"], "acme/widget", "releases")
            .starts_with("TEHAS_RELEASE_REPO (releases)"));
        assert!(chosen(&asked(&["--release"]), "widget", "tehas-co/releases", false).is_ok());
    }

    #[test]
    fn every_narrowing_names_exactly_one_repository_and_no_more_than_the_manifest() {
        let manifest: Value =
            serde_json::from_str(&crate::setup::manifest::json("f", "u", "r", None)).unwrap();
        let rank = |level: &str| match level {
            "read" => 1,
            "write" => 2,
            _ => 99,
        };
        for caller in [
            Caller::Writer,
            Caller::Cycle,
            Caller::Access,
            Caller::Release,
            Caller::AdapterRead,
        ] {
            for read_only in [false, true] {
                let n = Narrowing::of("acme/widget", caller, read_only).unwrap();
                let body: Value = serde_json::from_str(&n.body()).unwrap();
                let keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
                assert_eq!(keys, ["permissions", "repositories"], "{caller:?}");
                assert_eq!(
                    body["repositories"],
                    serde_json::json!(["widget"]),
                    "{caller:?}"
                );
                let permissions = body["permissions"].as_object().unwrap();
                assert!(!permissions.is_empty(), "{caller:?}");
                for (what, level) in permissions {
                    let most = manifest["default_permissions"][what].as_str().unwrap_or("");
                    assert!(
                        rank(level.as_str().unwrap()) <= rank(most) && !most.is_empty(),
                        "{caller:?} asks {what} {level}, the manifest gives {most}"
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
            assert_eq!(Narrowing::of(bad, Caller::Writer, false), None, "{bad}");
        }
        let n = Narrowing::of("a-b_c.d/e-f_g.h", Caller::Release, false).unwrap();
        let body: Value = serde_json::from_str(&n.body()).unwrap();
        assert_eq!(body["repositories"], serde_json::json!(["e-f_g.h"]));
    }

    #[test]
    fn the_access_and_release_flags_are_arguments_and_one_token_is_named_at_a_time() {
        assert_eq!(
            asked(&["--access", "--check"]),
            Ask {
                access: true,
                check: true,
                ..Ask::default()
            }
        );
        assert_eq!(
            asked(&["--release"]),
            Ask {
                release: true,
                ..Ask::default()
            }
        );
        let words_of =
            |given: &[&str]| words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        for two in [
            ["--access", "--release"],
            ["--release", "--access"],
            ["--access", "--cycle"],
            ["--session", "--access"],
            ["--release", "--cycle"],
            ["--session", "--release"],
            ["--access", "--access"],
            ["--release", "--release"],
        ] {
            assert_eq!(words_of(&two), Err(64), "{two:?}");
        }
    }

    /// The adapter's reads, for the plugin gate's lender alone (10.4); the
    /// MCP server and the other callers lend none. Contents, issues and
    /// pull requests read, nothing written, whatever the instance's
    /// read-only setting.
    #[test]
    fn the_adapter_read_caller_reads_contents_issues_and_pull_requests_alone() {
        for read_only in [false, true] {
            assert_eq!(
                Caller::AdapterRead.permissions(read_only),
                [
                    ("contents", "read"),
                    ("issues", "read"),
                    ("pull_requests", "read")
                ]
            );
            let n = Narrowing::of("acme/widget", Caller::AdapterRead, read_only).unwrap();
            assert_eq!(
                n.body(),
                r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#
            );
        }
    }

    // Recorded request bodies, no network: what each caller's mint sends.
    #[test]
    fn each_callers_mint_sends_its_narrowing_and_nothing_else() {
        let d = dir("mint-bodies");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        const ROUTE: &str = "POST /app/installations/77/access_tokens";
        let f = fake(&[SLUG, MINTED]);
        let callers = [
            (Caller::Writer, false),
            (Caller::Cycle, false),
            (Caller::Cycle, true),
            (Caller::Access, false),
        ];
        let made: Vec<_> = against(&f, || {
            callers
                .iter()
                .enumerate()
                .map(|(i, (caller, read_only))| {
                    let n = Narrowing::of("acme/widget", *caller, *read_only).unwrap();
                    let got = token(&app, &d.join(format!("t{i}")), d.path(), &n);
                    (n, got)
                })
                .collect()
        });
        let sent = f.sent(ROUTE);
        assert_eq!(sent.len(), callers.len(), "{sent:?}");
        for ((n, got), body) in made.iter().zip(&sent) {
            assert_eq!(got.as_deref(), Some("ghs_new"));
            assert_eq!(body, &n.body());
            let body: Value = serde_json::from_str(body).unwrap();
            assert_eq!(body["repositories"], serde_json::json!(["widget"]));
        }
        assert_eq!(f.count(ROUTE), callers.len());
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
            "TEHAS_GITHUB_APP_ID" => Some("5".to_string()),
            "TEHAS_GITHUB_APP_KEY" => Some(key.clone()),
            "TEHAS_REPO" => Some("acme/widget".to_string()),
            _ => None,
        };
        let f = fake(&[MINTED]);
        let lent = against(&f, || {
            lender_with(&settings, Caller::AdapterRead)
                .expect("a lender")
                .lend()
        });
        assert_eq!(lent.expect("a token").secret.expose(), "ghs_new");
        assert_eq!(
            f.sent("POST /app/installations/77/access_tokens"),
            [
                r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#
            ]
        );
    }

    #[test]
    fn the_release_mint_looks_up_its_own_owner_in_its_own_directory() {
        let d = dir("mint-release");
        let app = app_of(&d);
        fs::write(d.join("installation"), "acme 77\n").unwrap();
        fs::write(d.join("login"), "acme-factory[bot]\n").unwrap();
        let release = d.join("release");
        let f = fake(&[
            SLUG,
            (
                "GET /repos/tehas-co/releases/installation",
                200,
                r#"{"id":88}"#,
            ),
            (
                "POST /app/installations/88/access_tokens",
                201,
                r#"{"token":"ghs_rel","expires_at":"2099-01-01T00:00:00Z"}"#,
            ),
        ]);
        let n = Narrowing::of("tehas-co/releases", Caller::Release, false).unwrap();
        let got = against(&f, || token(&app, &release, &release, &n));
        assert_eq!(got.as_deref(), Some("ghs_rel"));
        assert_eq!(
            f.sent("POST /app/installations/88/access_tokens"),
            [r#"{"repositories":["releases"],"permissions":{"contents":"read"}}"#]
        );
        assert_eq!(
            fs::read_to_string(release.join("installation")).unwrap(),
            "tehas-co 88\n"
        );
        // The app's own lookup is left as it was.
        assert_eq!(
            fs::read_to_string(d.join("installation")).unwrap(),
            "acme 77\n"
        );
        assert_eq!(f.count("POST /app/installations/77/access_tokens"), 0);
    }

    #[test]
    fn a_release_token_is_asked_only_for_a_release_repository_of_the_instances_own() {
        let pinned = tehas_core::release::pinned_repo();
        for none in ["", pinned, &pinned.to_uppercase(), "releases"] {
            assert_eq!(release_narrowing(none), None, "{none}");
        }
        let n = release_narrowing("tehas-co/releases").unwrap();
        assert_eq!(n.repo(), "tehas-co/releases");
        assert_eq!(
            n.body(),
            r#"{"repositories":["releases"],"permissions":{"contents":"read"}}"#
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
                "github-token",
                "installation_token",
                "access_tokens",
                ".mint(",
                "github-app.pem",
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
