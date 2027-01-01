//! tehas setup, after libexec/setup has found or built this console
//! (console/src/usage/setup.txt says what the command does as a whole).
//!
//!   console setup run <libexec dir> <euid> <bash> [options of tehas setup]...
//!
//! First the settings, the checks and the files. Reads what the options leave
//! out from the instance's files, then asks on a terminal. Checks every value
//! and refuses a setting that is there and differs, unless --force, before it
//! calls anything. Then checks the endpoint and the GitHub App, and writes
//! instance.env, models.json, ~/.config/tehas/env,
//! the app's key and its login. The app's token is made by src/github.rs.
//! With an upstream given or kept it writes the upstream's lines to
//! instance.env too. The adapter host's unit and the five files a root
//! run of bootstrap.sh writes for this account are what lets the factory
//! reach GitHub: while one of them is missing the run starts no
//! dispatcher, and the last thing it prints is the command of that root
//! step with the account and the repository filled in. The step is said,
//! not failed, and a dispatcher that runs already is left to run.
//! Nothing is written before every check passed, except what --new-app
//! writes as soon as GitHub made the app (setup/manifest.rs): its key,
//! TEHAS_ADAPTER_APP_ID and the client id and secret of the plugins' sign-in.
//! What this half says goes to standard error.
//!
//! Then the steps: git's helper and identity, the clone, the install, the
//! labels, the sandbox, the units. What they say goes to standard output, a
//! failure to standard error. `<libexec dir>` is where the command stands and
//! `<euid>` and `<bash>` are its shell's, as for `console settings load`.
//!
//! Exit: 0 done; 1 a check or a step failed (a step's own status when it has
//! one); 64 usage: an unknown option, an upstream option given twice or
//! with an empty value, or upstream options that do not go together; 78 a
//! setting is missing,
//! malformed or differs from the one there without --force, the client id
//! is no client id or another App's, the client secret has the form of a
//! client id, or git's config could not be read.

use crate::github::{self, holds_secret_form, is_client_id_form, ClientOf, Named};
use crate::poll_timer;
use crate::settings;
use crate::update::root;
use crate::update::steps;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, BufRead, IsTerminal, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;
use tehas_core::call;
use tehas_core::exit;
use tehas_core::file::runnable;
use tehas_core::git_call::{self, At};
use tehas_core::kept::{self, Folder};
use tehas_core::mask;
use tehas_core::models::{self, CurlModels, NoAnswer};
use tehas_core::settings::load::{self, Vars};
use tehas_core::settings::rules::{check as rule_check, is_login, is_repo};
use tehas_core::verb::Verb;
use tehas_ports::{shown_address, ModelEndpoint, ModelServer, NoModels};

const USAGE: &str = "usage: tehas setup [--repo owner/name] [--labelers \"a b\"] [--new-app [--app-owner login] [--app-name name] | --app-id id --app-key-file f] [--app-client-id id --app-secret-file f] [--endpoint url] [--model id] [--model-key-file f|-] [--provider name] [--upstream url --upstream-spki \"pin[ pin]\" --upstream-cert f --upstream-cert-key f | --upstream direct] [--no-build] [--force]";

/// The host git authenticates to; HELPER_KEY is its helper's config key.
const GIT_HOST: &str = "github.com";

#[derive(Debug)]
enum Fail {
    Usage,
    Bad(String),
    Die(String),
    /// The status, with what there was to say said.
    Stop(u8),
}
use tehas_core::home::{Home, TokenDir};
use Fail::{Bad, Die, Stop};

pub(crate) mod manifest;
mod product;

// What the run said, kept for the laws that drive it: every line of say
// and tell, in order. A production run prints as ever and pays one push
// per line.
thread_local! {
    static SAID: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn record(what: &str) {
    SAID.with(|said| said.borrow_mut().push(what.to_string()));
}

fn recorded(what: &str) -> bool {
    SAID.with(|said| said.borrow().iter().any(|line| line == what))
}

fn say(what: &str) {
    eprintln!("tehas setup: {what}");
    record(what);
}

/// The tree root's step is worded for: the one the update takes for the
/// home the run owns, `from` its setting. Not the folder of the program
/// that runs setup: run again from `~/tehas/bin`, that is `~/tehas`,
/// which names no version.
fn step_tree(tehas_home: PathBuf, from: &str) -> PathBuf {
    let host = crate::update::Host {
        home: tehas_home,
        image: String::new(),
        from: from.to_string(),
    };
    crate::update::release::running_tree(&host)
}

/// The install.sh a run starts, which puts what setup writes in use: the one
/// beside the command, as in `~/tehas/current` and in a checkout, else the
/// one of the tree the host runs, for the installed command has none beside
/// it. `from` is TEHAS_UPDATE_FROM. Err says where none was found.
fn install_script(libexec: &Path, tehas_home: &Path, from: &str) -> Result<PathBuf, Fail> {
    let beside = libexec.parent().unwrap_or(libexec).join("install.sh");
    if runnable(&beside) {
        return Ok(beside);
    }
    let of_the_host = step_tree(tehas_home.to_path_buf(), from).join("install.sh");
    if runnable(&of_the_host) {
        return Ok(of_the_host);
    }
    Err(Bad(format!(
        "no install.sh to run: none beside this command and none at {}. Setup changes nothing without it, since it puts the settings in use; run setup from the release or the checkout this host was installed from: <that folder>/bin/tehas setup",
        of_the_host.display()
    )))
}

/// Whether the instance folder this run takes is the one the factory's units
/// read. They have no TEHAS_INSTANCE_DIR: `~/.config/tehas/instance-dir` names
/// theirs, so a shell that still has the variable from before that file
/// changed would write where no unit looks. A home with neither that file nor
/// settings of its own has no folder yet to differ from. Paths are compared as
/// they resolve.
fn the_units_folder(vars: &Vars) -> Result<(), Fail> {
    let mut units = vars.clone();
    units.unset(b"TEHAS_INSTANCE_DIR");
    let settings_in = |vars: &Vars| settings::instance_dir(vars).file(kept::INSTANCE_ENV);
    let (ours, theirs) = (settings_in(vars), settings_in(&units));
    let pointer = Folder::of_home(Path::new(&vars.text("HOME"))).file(kept::INSTANCE_DIR);
    let folder = |file: &Path| file.parent().unwrap_or(file).to_path_buf();
    let (ours_dir, theirs_dir) = (folder(&ours), folder(&theirs));
    let resolved =
        |dir: &Path| fs::canonicalize(dir).unwrap_or_else(|_| dir.components().collect());
    if resolved(&ours_dir) == resolved(&theirs_dir) || !(pointer.is_file() || theirs.is_file()) {
        return Ok(());
    }
    Err(Bad(format!(
        "TEHAS_INSTANCE_DIR of this shell is {}, and the factory's units read {}: nothing was changed. Run setup again in a new login shell, or after unset TEHAS_INSTANCE_DIR. If the first folder is the right one, write its path in {}",
        tehas_core::settings::folder("TEHAS_INSTANCE_DIR", &ours_dir.to_string_lossy()),
        theirs_dir.display(),
        pointer.display()
    )))
}

/// For a person reading standard output, which may be gone.
fn tell(what: &str) {
    let _ = writeln!(io::stdout(), "tehas setup: {what}");
    record(what);
}

pub fn main(given: &[String]) -> u8 {
    let [verb, libexec, uid, bash, rest @ ..] = given else {
        eprintln!("{USAGE}");
        return 64;
    };
    if verb != "run" {
        eprintln!("{USAGE}");
        return 64;
    }
    let shell = Shell {
        uid,
        bash,
        said: std::cell::RefCell::new(std::collections::BTreeSet::new()),
    };
    let mut vars = settings::this_environment();
    let dir = settings::instance_dir(&vars);
    let done = the_units_folder(&vars)
        .and_then(|()| files(&dir, rest, &Path::new(libexec).join("tehas-adapter"), bash))
        .and_then(|mut written| {
            steps(Path::new(libexec), &shell, &mut vars, &mut written)
                .map(|()| (written.plugins, written.owes.tehas_home))
        });
    match done {
        Ok((plugins, tehas_home)) => {
            // The root step of the adapter host, the last word of the
            // run, from the settings the steps loaded: it is said, not
            // failed.
            if plugins {
                let tree = step_tree(tehas_home, &vars.text("TEHAS_UPDATE_FROM"));
                let step = root::plugins(&tree, &crate::account::name(), &|name| vars.text(name));
                tell(&format!("the last step is root's:\n{step}"));
            }
            0
        }
        Err(Stop(status)) => status,
        Err(Fail::Usage) => {
            eprintln!("{USAGE}");
            64
        }
        Err(Bad(m)) => {
            say(&m);
            78
        }
        Err(Die(m)) => {
            say(&m);
            1
        }
    }
}

#[derive(Default)]
struct Given {
    repo: String,
    labelers: String,
    app_id: String,
    app_key_file: String,
    new_app: bool,
    app_owner: String,
    app_name: String,
    app_client_id: String,
    app_secret_file: String,
    endpoint: String,
    model: String,
    key_file: String,
    provider: String,
    upstream: String,
    upstream_spki: String,
    upstream_cert: String,
    upstream_cert_key: String,
    build: bool,
    force: bool,
}

/// The word of `--upstream` that names no upstream, as the setting's rule
/// holds it.
const UPSTREAM_DIRECT: &str = "direct";

/// The words of an upstream option given with an empty value, as
/// bootstrap.sh refuses one: they name the option.
fn empty_upstream_words(flag: &str) -> String {
    format!("{flag} takes a value, not an empty one")
}

/// Why an option setup once took is now an unknown one.
fn retired(option: &str) -> Option<&'static str> {
    match option {
        "--labellers" => Some("is now --labelers, spelled as TEHAS_ALLOWED_LABELERS"),
        "--token-file" => Some(NO_LONGER_USED),
        "--app-installation" => {
            Some("is no longer used: the app's installation on the repository is looked up")
        }
        _ => None,
    }
}

fn parse(args: &[String]) -> Result<Given, Fail> {
    let mut g = Given {
        build: true,
        ..Given::default()
    };
    let mut args = args.iter();
    let mut control_said = false;
    // The upstream options are each given at most once, as bootstrap.sh
    // takes them.
    let mut upstream_given = [false; 4];
    while let Some(flag) = args.next() {
        let slot = match flag.as_str() {
            "--no-build" => {
                g.build = false;
                continue;
            }
            "--force" => {
                g.force = true;
                continue;
            }
            "--new-app" => {
                g.new_app = true;
                continue;
            }
            "--upstream" | "--upstream-spki" | "--upstream-cert" | "--upstream-cert-key" => {
                let n = match flag.as_str() {
                    "--upstream" => 0,
                    "--upstream-spki" => 1,
                    "--upstream-cert" => 2,
                    _ => 3,
                };
                if upstream_given[n] {
                    say(&format!("{flag} is given once only"));
                    return Err(Fail::Usage);
                }
                upstream_given[n] = true;
                // An empty value is not "not given": bootstrap.sh refuses
                // it as usage, naming the option, and so does setup.
                let value = args.next().ok_or(Fail::Usage)?;
                if value.is_empty() {
                    say(&empty_upstream_words(flag));
                    return Err(Fail::Usage);
                }
                match n {
                    0 => g.upstream = value.clone(),
                    1 => g.upstream_spki = value.clone(),
                    2 => g.upstream_cert = value.clone(),
                    _ => g.upstream_cert_key = value.clone(),
                }
                continue;
            }
            "--app-owner" => &mut g.app_owner,
            "--app-name" => &mut g.app_name,
            "--repo" => &mut g.repo,
            "--labelers" => &mut g.labelers,
            "--app-id" => &mut g.app_id,
            "--app-key-file" => &mut g.app_key_file,
            "--app-client-id" => &mut g.app_client_id,
            "--app-secret-file" => &mut g.app_secret_file,
            "--endpoint" => &mut g.endpoint,
            "--model" => &mut g.model,
            "--model-key-file" => &mut g.key_file,
            "--provider" => &mut g.provider,
            // Kept accepted until 3.0 (api/frozen-2.x.txt): its value goes
            // nowhere, setup makes no control issue.
            "--control-issue" => {
                let v = args.next().ok_or(Fail::Usage)?;
                if !is_number(v) {
                    return Err(Bad(format!(
                        "the control issue is a number, not: {}",
                        typed(v)
                    )));
                }
                if !control_said {
                    control_said = true;
                    say(
                        "--control-issue is ignored: setup makes no control issue, and the flag goes in 3.0",
                    );
                }
                continue;
            }
            other => {
                if let Some(why) = retired(other) {
                    say(&format!("{other} {why}"));
                }
                return Err(Fail::Usage);
            }
        };
        *slot = args.next().ok_or(Fail::Usage)?.clone();
    }
    Ok(g)
}

/// The value a KEY=value file has for a key, quotes taken off; empty when
/// the file or the key is not there. The reading itself is the core's, so
/// `tehas disk` and `tehas setup` take the same value of one file.
fn value_in(file: &Path, key: &str) -> String {
    let Ok(text) = fs::read_to_string(file) else {
        return String::new();
    };
    tehas_core::env_file::value(&text, key).unwrap_or_default()
}

/// A value setup goes on to use, read as the shell that sources the file
/// would leave it: one the shell would expand is refused, not taken as
/// written.
fn used_in(file: &Path, key: &str) -> Result<String, Fail> {
    let text = fs::read_to_string(file).unwrap_or_default();
    tehas_core::env_file::literal(&text, key)
        .map(Option::unwrap_or_default)
        .map_err(|why| Bad(format!("{why} (see {})", file.display())))
}

/// What the load of the steps runs on: the shell instance.env runs in, and the
/// environment this program was given.
struct Loader<'a> {
    bash: &'a str,
    given: Vars,
    /// Where the command stands, beside whose tree its install.sh is.
    libexec: &'a Path,
}

/// The app instance.env names, as the load takes it.
struct KeptApp {
    /// Its ID; empty when the file names no app.
    id: String,
    /// The name the ID stands under: the old one of 2.1 where that line alone
    /// gives it, so that a changed ID goes into the line that is there.
    name: &'static str,
    /// The file the key is read from, when the instance names one.
    key: Option<PathBuf>,
    /// What the load takes otherwise, by a name left in the shell setup runs
    /// in; None where no such name stands there.
    left: Option<LeftInShell>,
}

/// The app as the load takes it with the names left in the shell.
struct LeftInShell {
    /// The names, in one line for `unset`.
    names: String,
    id: String,
    key: String,
}

/// The app `inst` names under the new names or those of 2.1, as the load takes
/// it: the load's own shell runs the file and its answer alone says what is
/// set, whatever line sets it, a file read in by `.` too; the load's own
/// reading of the carried names says its notices. A line of its own that is
/// used and holds a `$` is refused, as every setting setup reads is; the old
/// line is not used where the new name has one. The key's line is no matter to
/// a run behind an upstream, so there a `$` in it does not stop the run.
fn app_in(
    inst: &Path,
    upstream_named: bool,
    home: &Path,
    loader: &Loader<'_>,
) -> Result<KeptApp, Fail> {
    const ID: &str = "TEHAS_ADAPTER_APP_ID";
    const KEY: &str = "TEHAS_ADAPTER_APP_KEY";
    let rows: Vec<_> = tehas_core::carry::rows()
        .into_iter()
        .filter(|row| row.new == ID || row.new == KEY)
        .collect();
    let names: Vec<&str> = rows.iter().flat_map(|row| [row.old, row.new]).collect();
    // The four names as the load has them once the file has run in `env`.
    let after = |mut env: Vars| -> Result<Vars, Fail> {
        env.set("HOME", home.display().to_string());
        let dir = inst.parent().unwrap_or(Path::new("."));
        env.set("TEHAS_INSTANCE_DIR", dir.display().to_string());
        let sourced = if inst.exists() {
            settings::source_of(&inst.display().to_string(), &env, loader.bash).map_err(Bad)?
        } else {
            env
        };
        let mut vars = Vars::new([]);
        for name in names.iter().filter(|name| sourced.is_set(name)) {
            vars.set(name, sourced.text(name));
        }
        Ok(vars)
    };
    let mut bare = loader.given.clone();
    for name in &names {
        bare.unset(name.as_bytes());
    }
    let mut vars = after(bare)?;
    for row in &rows {
        let used = if vars.is_set(row.new) {
            row.new
        } else {
            row.old
        };
        match used_in(inst, used) {
            Err(_) if row.new == KEY && upstream_named => {
                vars.unset(row.old.as_bytes());
                vars.unset(row.new.as_bytes());
            }
            other => {
                other?;
            }
        }
    }
    let name = rows
        .iter()
        .find(|row| row.new == ID && !vars.is_set(ID) && !vars.text(row.old).is_empty())
        .map_or(ID, |row| row.old);
    load::carried_settings(&mut vars, &mut |line| {
        eprintln!("tehas: {line}");
        record(line);
    });
    let standing: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| loader.given.is_set(name))
        .collect();
    let left = if standing.is_empty() {
        None
    } else {
        let mut vars = after(loader.given.clone())?;
        load::carried_settings(&mut vars, &mut |_| {});
        Some(LeftInShell {
            names: standing.join(" "),
            id: vars.text(ID),
            key: vars.text(KEY),
        })
    };
    let key = vars.text(KEY);
    Ok(KeptApp {
        id: vars.text(ID),
        name,
        key: (!key.is_empty()).then(|| PathBuf::from(key)),
        left,
    })
}

/// Drops the tokens kept for the repository `was` once the factory works in
/// `now`: each is for one repository (#5882), and so is the installation.
/// The login is the App's and stays.
fn drop_the_tokens_of(was: &str, now: &str, tehas_home: &Path) {
    if was.is_empty() || was == now {
        return;
    }
    for dir in [
        TokenDir::App,
        TokenDir::Access,
        TokenDir::Release,
        TokenDir::Cycle,
        TokenDir::Session,
        TokenDir::Lend,
        TokenDir::GitRead,
        TokenDir::GitPush,
    ] {
        let kept = Home::new(tehas_home).token_dir(dir);
        for name in ["token", "token.expires", "token.app", "installation"] {
            let _ = fs::remove_file(kept.join(name));
        }
    }
}

fn all(s: &str, ok: impl Fn(char) -> bool) -> bool {
    !s.is_empty() && s.chars().all(ok)
}
fn is_number(s: &str) -> bool {
    all(s, |c| c.is_ascii_digit()) && !s.starts_with('0')
}
/// Logins separated by single spaces, each by the rule the settings load
/// holds `TEHAS_ALLOWED_LABELERS` to, so setup never writes a line the load
/// refuses.
fn is_logins(s: &str) -> bool {
    s.split(' ').all(tehas_core::settings::rules::is_login)
}
fn is_endpoint(s: &str) -> bool {
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"));
    matches!(rest, Some(r) if all(r, |c| !c.is_whitespace()))
}
fn is_provider(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && all(s, |c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'
        })
}
fn is_model(s: &str) -> bool {
    all(s, |c| c.is_ascii_alphanumeric() || "._:/-".contains(c))
}

fn key_name(provider: &str) -> String {
    format!(
        "TEHAS_MODEL_KEY_{}",
        provider.to_ascii_uppercase().replace('-', "_")
    )
}

fn ask(prompt: &str, secret: bool) -> String {
    eprint!("{prompt}: ");
    let quiet = secret && stty("-echo");
    let mut answer = String::new();
    let _ = io::stdin().lock().read_line(&mut answer);
    if quiet {
        stty("echo");
    }
    if secret {
        eprintln!();
    }
    answer.trim_end_matches(['\n', '\r']).to_string()
}

fn stty(mode: &str) -> bool {
    Command::new("stty")
        .arg(mode)
        .stdin(Stdio::inherit())
        .status()
        .is_ok_and(|s| s.success())
}

/// The first line of the file that `option` names, or of standard input for
/// "-". What `option` gives is not said.
fn read_secret(from: &str, what: &str, option: &str) -> Result<String, Fail> {
    let mut line = String::new();
    if from == "-" {
        let _ = io::stdin().lock().read_line(&mut line);
    } else {
        let file = fs::File::open(from).map_err(|e| {
            Bad(format!(
                "cannot read {what} from the file {option} names (not shown): {e}"
            ))
        })?;
        let _ = io::BufReader::new(file).read_line(&mut line);
    }
    let line = line.trim_end_matches('\n').to_string();
    if line.is_empty() {
        let source = if from == "-" {
            "standard input".to_string()
        } else {
            format!("the file {option} names")
        };
        return Err(Bad(format!("{what} in {source} is empty")));
    }
    Ok(line)
}

fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn base_url(models: &Value, provider: &str) -> String {
    models["providers"][provider]["baseUrl"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// The seconds the endpoint may take to list its models.
const LIST_SECONDS: u64 = 30;

/// Whether setup's own sentence says as much as curl's line for this exit: an
/// address curl cannot read, no such host, no connection, an HTTP error, or
/// out of time.
fn said_by_setup(exit: Option<i32>) -> bool {
    matches!(exit, Some(3 | 6 | 7 | 22 | 28))
}

/// Whether `line` holds the key, or the name or the password of the address.
/// Any line may, where one of those two has a sign that ends a host: curl can
/// take a part of it for the host then, and name that part alone.
fn holds_secret(line: &str, endpoint: &str, key: &str) -> bool {
    let login = endpoint.rsplit_once('@').map_or("", |(before, _)| {
        before.split_once("://").map_or(before, |(_, login)| login)
    });
    let (name, password) = login.split_once(':').unwrap_or((login, ""));
    login.contains(['@', '/', '?', '#'])
        || [name, password, key]
            .iter()
            .any(|part| !part.is_empty() && line.contains(part))
}

/// The model server, asked through curl. What curl says is given to `print`
/// where the sentences of [`offered`] say less, unless it holds a secret.
fn model_server<'a>(
    endpoint: &'a str,
    key: &'a str,
    print: impl Fn(&str) + 'a,
) -> impl ModelServer + 'a {
    CurlModels::new(move |args: &[String], input: &str, _| {
        let answer = models::curl(args, input);
        if let Err(NoAnswer::Failed(status, said)) = &answer {
            if !said_by_setup(*status) && !holds_secret(said, endpoint, key) {
                print(said);
            }
        }
        answer
    })
    .list_within(LIST_SECONDS)
}

/// The ids of the models the endpoint lists, or the sentence that says why
/// there are none.
fn offered(server: &dyn ModelServer, endpoint: &str, key: &str) -> Result<Vec<String>, String> {
    let at = if key.is_empty() {
        ModelEndpoint::new(endpoint, "")
    } else {
        ModelEndpoint::holding(endpoint, key)
    };
    let list = format!("{}/models", shown_address(endpoint));
    let refused = |status: u16| format!("{list} refused the request with the status {status}");
    let why = match server.offered(&at) {
        Ok(ids) if !ids.is_empty() => return Ok(ids),
        Ok(_) | Err(NoModels::Empty) => format!("{list} answered with no models"),
        Err(NoModels::NotAsked) => {
            format!("curl could not be started, so {list} was not asked")
        }
        Err(NoModels::KeyRefused(status)) => format!("{}: check the key", refused(status)),
        Err(NoModels::NotThere(status)) => format!("{}: check the address", refused(status)),
        Err(NoModels::Refused(Some(status))) => refused(status),
        Err(NoModels::Refused(None)) => format!("{list} refused the request"),
        Err(NoModels::NoList) => format!("{list} gave no list of models: check the address"),
        Err(NoModels::BadAddress) => {
            format!("curl cannot read the address {list}: check it, its name and password too")
        }
        Err(NoModels::NoHost) => format!("the host of {list} is not known"),
        Err(NoModels::NoConnection) => format!("no connection could be made for {list}"),
        Err(NoModels::Late) => format!("{list} gave no answer in {LIST_SECONDS} s"),
        Err(_) => format!("{list} could not be reached"),
    };
    Err(format!("{why}; nothing was written"))
}

struct Conflicts {
    list: Vec<String>,
    force: bool,
}

impl Conflicts {
    fn differs(&mut self, file: &Path, key: &str, new: &str) {
        let old = value_in(file, key);
        if !old.is_empty() && old != new {
            self.list.push(format!("{key} in {}", file.display()));
        }
    }
    fn refuse(&self) -> Result<(), Fail> {
        if self.list.is_empty() || self.force {
            return Ok(());
        }
        for c in &self.list {
            say(&format!("differs from what is there: {c}"));
        }
        Err(Bad(
            "nothing was changed; run again with --force to replace it".into(),
        ))
    }
}

/// The upstream the instance keeps, for a run that names none on the
/// command line: the four values filled as `fill` fills TEHAS_REPO, and
/// none after `direct`, which takes the other three out. A kept address
/// without one of its three is a half set: the run stops with 78 naming
/// each missing setting, before it calls GitHub or writes anything.
fn kept_upstream(g: &mut Given, inst: &Path) -> Result<(), Fail> {
    if g.upstream.is_empty() {
        g.upstream = used_in(inst, "TEHAS_ADAPTER_UPSTREAM")?;
    }
    if g.upstream.is_empty() || g.upstream == UPSTREAM_DIRECT {
        return Ok(());
    }
    for (value, key) in [
        (&mut g.upstream_spki, "TEHAS_ADAPTER_UPSTREAM_SPKI"),
        (&mut g.upstream_cert, "TEHAS_ADAPTER_UPSTREAM_CERT"),
        (&mut g.upstream_cert_key, "TEHAS_ADAPTER_UPSTREAM_CERT_KEY"),
    ] {
        if value.is_empty() {
            *value = used_in(inst, key)?;
        }
    }
    // The kept set is held to the set rule the given options are held to:
    // an address without one of its three stops the run before it calls
    // GitHub or writes anything, naming each missing setting.
    let mut missing: Vec<&str> = Vec::new();
    for (value, key) in [
        (g.upstream_spki.as_str(), "TEHAS_ADAPTER_UPSTREAM_SPKI"),
        (g.upstream_cert.as_str(), "TEHAS_ADAPTER_UPSTREAM_CERT"),
        (
            g.upstream_cert_key.as_str(),
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
        ),
    ] {
        if value.is_empty() {
            missing.push(key);
        }
    }
    if !missing.is_empty() {
        return Err(Bad(format!(
            "the upstream kept from {} lacks {}; run tehas setup again with --upstream, --upstream-spki, --upstream-cert and --upstream-cert-key",
            inst.display(),
            missing.join(", ")
        )));
    }
    Ok(())
}

/// The upstream's lines as instance.env carries them and `put` writes
/// them: none when no upstream is given or kept, `direct` alone when it
/// names none, and the address with its pins and the two paths otherwise.
/// The order is bootstrap.sh's; the pins are quoted, as the
/// settings line and the unit hold them.
fn upstream_writes(g: &Given) -> Vec<(&'static str, String, bool)> {
    let mut out = Vec::new();
    if g.upstream.is_empty() {
        return out;
    }
    out.push(("TEHAS_ADAPTER_UPSTREAM", g.upstream.clone(), false));
    if g.upstream == UPSTREAM_DIRECT {
        return out;
    }
    for (name, value, quoted) in [
        ("TEHAS_ADAPTER_UPSTREAM_SPKI", &g.upstream_spki, true),
        ("TEHAS_ADAPTER_UPSTREAM_CERT", &g.upstream_cert, false),
        (
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
            &g.upstream_cert_key,
            false,
        ),
    ] {
        if !value.is_empty() {
            out.push((name, value.clone(), quoted));
        }
    }
    out
}

/// The upstream lines a run with `direct` takes out of instance.env: the
/// address's three companions, which `direct` answers none of and
/// `kept_upstream` reads no more. A kept line with no value behind it
/// would answer for the next run, so the run that names `direct` ends
/// with none of the three in the file. `put` replaces only the line it
/// names, so these go out by name.
fn upstream_removals(g: &Given) -> Vec<&'static str> {
    if g.upstream == UPSTREAM_DIRECT {
        return vec![
            "TEHAS_ADAPTER_UPSTREAM_SPKI",
            "TEHAS_ADAPTER_UPSTREAM_CERT",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
        ];
    }
    Vec::new()
}

/// The option an upstream setting's line came from, for the words that
/// name it.
fn upstream_option(name: &str) -> &'static str {
    match name {
        "TEHAS_ADAPTER_UPSTREAM" => "--upstream",
        "TEHAS_ADAPTER_UPSTREAM_SPKI" => "--upstream-spki",
        "TEHAS_ADAPTER_UPSTREAM_CERT" => "--upstream-cert",
        _ => "--upstream-cert-key",
    }
}

pub(crate) const SYSTEMCTL: &str = "systemctl";
/// The unit of the MCP server, by the one name it has on every host.
const MCP_UNIT: &str = "tehas-mcp.service";

/// The four caller units bootstrap.sh writes drop ins for, so the
/// factory's units reach the adapter host through its socket directory
/// (the `plugin_callers` of bootstrap.sh). Their drop ins and the
/// person's own socket file, five files under the account's home, are
/// what a plugins run of bootstrap.sh writes for it: while one of them
/// is missing, every poll of the dispatcher ends at 78.
const PLUGIN_CALLERS: [&str; 4] = [
    "tehas-dispatch.service",
    "tehas-cycle@.service",
    MCP_UNIT,
    "tehas-plugin-gate.service",
];

/// Whether the five files of this account that a plugins run writes all
/// stand. One missing file asks for the run: a run of plugins that died
/// halfway leaves the callers after it without their way.
fn plugins_written(home: &Path) -> bool {
    PLUGIN_CALLERS.iter().all(|caller| {
        home.join(".config/systemd/user")
            .join(format!("{caller}.d/tehas-adapter.conf"))
            .is_file()
    }) && crate::github::adapter_sock_file(home).is_file()
}

/// What the files leave for the steps: the app's login and its user's ID,
/// and the repository's own id as GitHub gave it (#3437).
struct Written {
    build: bool,
    bot: (String, String),
    repo_id: String,
    /// Whether the root step is printed last: the account still owes it, or
    /// this run named an upstream to take onto its unit.
    plugins: bool,
    /// Whether the account still owes the plugins run: one of its five
    /// files is missing, or the adapter host's unit of the instance does
    /// not stand. While one is owed, the steps start no dispatcher.
    plugins_owed: bool,
    /// Whether the adapter host's unit of the instance is what is owed:
    /// its program stands and the unit its record names it by does not,
    /// or the id cannot be made. The adapter check ends 78 saying just
    /// that (#5605): where this run owes the unit, that 78 is the answer
    /// of the step, not a fault of the settings, and the check step
    /// passes so the run can end with root's command.
    unit_owed: bool,
    /// What the three above are decided from.
    owes: Owes,
}

/// What the decision of the root step reads: the two homes, the `etc`
/// the instance's bootstrap wrote its records and units under, the
/// instance, and whether this run named an upstream.
#[derive(Default)]
struct Owes {
    home: PathBuf,
    tehas_home: PathBuf,
    etc: PathBuf,
    instance: PathBuf,
    upstream: bool,
}

impl Written {
    /// The adapter host's unit and the files that lead the programs to it
    /// are root's to write, as install.sh prints its later line. While one
    /// of the account's five files is missing, or the unit of the
    /// instance's adapter host does not stand where its record names it
    /// (install.sh's `plugin_units` asks the same places, honouring
    /// `BOOTSTRAP_ETC`, and decides by the same homes whether an adapter
    /// host belongs to the instance at all), the steps start no dispatcher
    /// and main says the command last, once they are done; a run that
    /// named an upstream says it too, to take it onto the unit. The files
    /// decide it first; the steps decide it again after install.sh, which
    /// fills TEHAS_HOME's libexec that the decision reads, as install.sh's
    /// own `plugin_units` and the later check read it filled.
    fn decide(&mut self) {
        let o = &self.owes;
        let boot = tehas_core::plugin::unit::Bootstrap {
            home: &o.home,
            tehas_home: &o.tehas_home,
            etc: &o.etc,
        };
        self.unit_owed = tehas_core::plugin::unit::adapter_unit_owed(&boot, &o.instance).is_some();
        self.plugins_owed = !plugins_written(&o.home) || self.unit_owed;
        self.plugins = self.plugins_owed || o.upstream;
    }
}

/// The words of a refused way to give the factory an account, as the
/// settings say them.
const NO_LONGER_USED: &str = "is no longer used: the factory acts as the adapter's app. Run tehas setup --new-app or give --app-id and --app-key-file.";

/// Which app the factory acts as.
enum Way {
    /// --app-id and --app-key-file: the key is installed when the checks pass.
    Given { id: String, key: PathBuf },
    /// The app instance.env names, its key installed.
    Configured { id: String },
    /// --new-app: made in the owner's browser.
    New { owner: String, name: String },
}

/// What the run says when App options are given with an upstream named:
/// they are not used, no key is installed and no App is made. None when
/// there is nothing to say: with no upstream the options are acted on as
/// today, and without any of them there is no option to speak of. The
/// sign-in options (--app-client-id, --app-secret-file) are not here:
/// sign-in still uses them with an upstream named.
fn app_options_words(g: &Given, upstream_named: bool) -> Option<&'static str> {
    if !upstream_named || (g.app_id.is_empty() && g.app_key_file.is_empty() && !g.new_app) {
        return None;
    }
    Some(
        "--app-id, --app-key-file and --new-app are not used with an upstream named: no key is installed and no app is made",
    )
}

/// GitHub allows 34 characters in an app's name.
fn is_app_name(s: &str) -> bool {
    s.len() <= 34
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && all(s, |c| c.is_ascii_alphanumeric() || " ._-".contains(c))
}

/// A directory of this run for the app's lookups before its settings are
/// written, removed when the run is done with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch, Fail> {
        let word = manifest::new_state().map_err(|e| Die(format!("no random source: {e}")))?;
        let dir = std::env::temp_dir().join(format!("tehas-setup.{word}"));
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| Die(format!("could not make {}: {e}", dir.display())))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn made_dir(d: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(d)?;
    // chmod follows a link: a link here is refused, not made 700 at its target.
    if fs::symlink_metadata(d)?.file_type().is_symlink() {
        return Err(io::Error::other(format!("{} is a symlink", d.display())));
    }
    fs::set_permissions(d, fs::Permissions::from_mode(0o700))
}

const INSTANCE_HEADER: &str = "# Written by tehas setup: the settings this instance must have. The\n# optional ones are in instances/example/optional.env of the release.\n\n";

/// The app's settings page, where a new key is made.
fn app_settings(owner: &str, is_org: bool, slug: &str) -> String {
    if is_org {
        format!("https://github.com/organizations/{owner}/settings/apps/{slug}")
    } else {
        format!("https://github.com/settings/apps/{slug}")
    }
}

/// The App's client, for the plugins' sign-in: its id and its secret, each in
/// its file beside the key, mode 600.
fn keep_client(config: &Folder, id: &str, secret: &str) -> io::Result<()> {
    manifest::write_client(&config.file(kept::CLIENT_ID), id)?;
    manifest::write_client(&config.file(kept::CLIENT_SECRET), secret)
}

/// The client of --app-client-id and --app-secret-file, each held to its
/// form. An id that is the secret, holds it or is a part of it, or that is
/// in the form of a secret, is refused, and so is a secret in the form of an
/// id. No value is said.
fn given_client(id: &str, file: &str) -> Result<(String, String), Fail> {
    if !tehas_core::plugin::is_client_value(id) {
        return Err(Bad(
            "--app-client-id takes one word of up to 255 printable characters, and what it gives is none (not shown)".into(),
        ));
    }
    let from = "give the Client ID from the app's settings page; nothing was written";
    if holds_secret_form(id) {
        return Err(Bad(format!(
            "what --app-client-id gives is in the form of a client secret, not of a client id (not shown): {from}"
        )));
    }
    let secret = read_secret(file, "the app's client secret", "--app-secret-file")?;
    if !tehas_core::plugin::is_client_value(&secret) {
        return Err(Bad(
            "the app's client secret in the file --app-secret-file names is not one word with no space".into(),
        ));
    }
    if is_client_id_form(&secret) {
        return Err(Bad(
            "what the file --app-secret-file names holds is in the form of a client id, not of a client secret (not shown): give a client secret from the app's settings page; nothing was written".into(),
        ));
    }
    let (low_id, low_secret) = (id.to_ascii_lowercase(), secret.to_ascii_lowercase());
    if low_id.contains(&low_secret) || low_secret.contains(&low_id) {
        return Err(Bad(format!(
            "--app-client-id and --app-secret-file give the same value, or one is a part of the other (not shown): {from}"
        )));
    }
    Ok((id.to_string(), secret))
}

/// The client options name the client of an app made before, so they do not
/// go with a new app, asked for by option or at the prompt.
fn client_with_new_app() -> Fail {
    say(
        "--app-client-id and --app-secret-file name the client of an app made before; --new-app keeps the new app's. Not both",
    );
    Fail::Usage
}

/// The client id to keep for the `given` one, and what to say of it. `named`
/// is what the code host says of the App `app_id`; none where an upstream is
/// named, for the App is the industry's then. Another App's id is refused.
/// The secret is not checked and not sent: the code host takes it only with
/// a sign-in's code.
fn checked_client(
    given: &str,
    app_id: &str,
    named: Option<&Named>,
) -> Result<(String, Option<String>), Fail> {
    let unchecked = |why: &str| {
        let line = format!(
            "the app's client id was not checked: {why}. If it is another app's, the plugins' sign-in fails"
        );
        Ok((given.to_string(), Some(line)))
    };
    let Some(named) = named else {
        return unchecked(
            "with an upstream named the industry holds the app, and setup does not ask it for the client id",
        );
    };
    let slug = named.slug();
    match named.client_of(given) {
        ClientOf::Unknown => unchecked(&format!(
            "the code host's answer for the app {slug} names no client id"
        )),
        ClientOf::Unreadable => unchecked(&format!(
            "the client id in the code host's answer for the app {slug} cannot be read as one"
        )),
        ClientOf::App(own) if own == given => Ok((own, None)),
        ClientOf::App(own) => {
            let line = format!("the client id is kept as the app {slug} spells it: {own}");
            Ok((own, Some(line)))
        }
        ClientOf::Another(own) => {
            let what = if is_client_id_form(given) {
                given
            } else {
                "what --app-client-id gives (not shown: it is in no form of a client id)"
            };
            Err(Bad(format!(
                "{what} is not the client id of the app {slug} (ID {app_id}), which is {own}: it is of another app, or no client id. Take the client id and a client secret from the settings page of {slug}; nothing was written"
            )))
        }
    }
}

/// The one line of a file of the App's client, or none.
fn client_in(file: &Path) -> Option<String> {
    let file = &tehas_core::carry::readable(file).unwrap_or_else(|| file.to_path_buf());
    let text = fs::read_to_string(file).ok()?;
    Some(text.trim_end_matches('\n').to_string())
}

/// The App's client secret as the folder has it, under the name of today or
/// the one of 2.1; empty without one.
fn client_secret_in(config: &Folder) -> String {
    [kept::CLIENT_SECRET, kept::OLD_CLIENT_SECRET]
        .into_iter()
        .find_map(|file| fs::read_to_string(config.file(file)).ok())
        .map(|text| text.trim().to_string())
        .unwrap_or_default()
}

/// A secret this run may have written: what it is, how the one before it is
/// made worthless, and its value before and after the run.
struct Rewritten<'a> {
    what: &'a str,
    drop_the_old: &'a str,
    before: &'a str,
    after: &'a str,
}

/// What a person is told of the secrets this run changed, for the mask of the
/// logs: one the mask leaves bare, the one before that is still valid, and
/// the MCP server, which knows the values of its start. Never a value.
fn say_of_the_secrets(secrets: &[Rewritten], mcp_on: bool) {
    let mut changed = false;
    for s in secrets {
        if s.before == s.after || s.after.is_empty() {
            continue;
        }
        changed = true;
        if mask::stands_bare(s.after) {
            say(&format!(
                "{} is too short for the mask of the logs: a log that prints it alone shows it",
                s.what
            ));
        }
        if !s.before.is_empty() {
            say(&format!(
                "{} was replaced; the one before it is valid until {}, and logs may hold it",
                s.what, s.drop_the_old
            ));
        }
    }
    if changed && mcp_on {
        say(&format!(
            "the MCP server masks the values it had at its start; for the new ones run: {SYSTEMCTL} --user try-restart {MCP_UNIT}"
        ));
    }
}

/// Whether the settings switch the MCP server on: instance.env is read after
/// the credential file, so its line wins.
fn mcp_on(env_file: &Path, inst: &Path) -> bool {
    let set = Some(value_in(inst, "TEHAS_MCP")).filter(|v| !v.is_empty());
    set.unwrap_or_else(|| value_in(env_file, "TEHAS_MCP")) == "1"
}

/// The callback of the plugins' sign-in, when instance.env names a domain.
fn callback(inst: &Path) -> Result<Option<String>, Fail> {
    let domain = used_in(inst, "TEHAS_DOMAIN")?;
    let one_level =
        tehas_core::settings::rules::switch(&used_in(inst, "TEHAS_EDGE_ONE_LEVEL")?) == Some(true);
    Ok((!domain.is_empty()).then(|| tehas_core::plugin::callback_url(&domain, one_level)))
}

/// The lender of a run that lends nothing: the credential calls of the App
/// asks are answered by the child host from its own desk, and this end
/// lends no token to them.
struct NoKeys;

impl tehas_adapter_api::site::Lender for NoKeys {
    fn lend(&self) -> Option<tehas_ports::Token> {
        None
    }
}

/// The opener of the App asks' child host: the shape a law hands its own
/// credential handle over the ports' fake while the real one execs the
/// program, as the labels' opener does their writes. The `holder` signs the
/// host's assertion question where the call needs the App's credential.
type ChildCredentials<'a> = dyn Fn(
        &Path,
        &tehas_ports::RepoName,
        std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
        Option<std::sync::Arc<dyn tehas_ports::CredentialHolder>>,
    ) -> Result<Box<dyn tehas_ports::Credentials + Send>, String>
    + 'a;

/// A credential handle with the child it stands on: the child ends when
/// the run lets go of the handle. Every call of the credential port is
/// one connection that closes when its call ends, so no call stands
/// open under a handle the run has dropped, and the child of the owner
/// question is gone before the run waits for the pasted code.
struct ChildHandle {
    creds: tehas_adapter_api::credential::AdapterCredentials,
    _child: tehas_adapter_api::child::Child,
}

impl tehas_ports::Reports for ChildHandle {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.creds.take_reports()
    }
}

impl tehas_ports::Credentials for ChildHandle {
    fn app(&mut self) -> tehas_ports::Got<tehas_ports::AppFacts> {
        self.creds.app()
    }
    fn is_group(&mut self, name: &tehas_ports::Login) -> tehas_ports::Got<bool> {
        self.creds.is_group(name)
    }
    fn mint(&mut self, scope: tehas_ports::Scope) -> tehas_ports::Got<tehas_ports::Minted> {
        self.creds.mint(scope)
    }
    fn signed_in(
        &mut self,
        code: &tehas_ports::SignInCode,
        back: &tehas_ports::WebLink,
    ) -> tehas_ports::Got<tehas_ports::SignedIn> {
        self.creds.signed_in(code, back)
    }
    fn app_made(
        &mut self,
        code: &tehas_ports::SetupCode,
    ) -> tehas_ports::Got<tehas_ports::AppMade> {
        self.creds.app_made(code)
    }
}

/// The lender the App asks' child dials under: the run's lender kept,
/// wrapped to name the entry's hosts (10.3). An entry that carries none
/// is said in the setup's own word and gives the opener nothing, so no
/// App ask starts a child that dials nameless.
fn credential_lender(
    hosts: Result<Vec<String>, String>,
    keys: std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
) -> Result<std::sync::Arc<dyn tehas_adapter_api::site::Lender>, String> {
    tehas_adapter_api::direct::lender(
        hosts,
        Some(keys),
        &|why| eprintln!("tehas: setup: {why}, so the child dials no host"),
    )
    .ok_or_else(|| {
        "the release's entry names no host for the child to dial, so the app ask stops: nothing was written"
            .to_string()
    })
}

/// The setup's real opener for the App asks: the adapter's program as the
/// child of the instance's repository, bound on the console socket, its
/// credential port asked as the factory. The call lends no token of its
/// own but names the entry's hosts, so a direct run sends; the holder
/// alone answers the host's questions inside the call it opens. The child
/// rides the handle and ends with it.
fn open_credential_child(
    adapter: &Path,
    repo: &tehas_ports::RepoName,
    hosts: Result<Vec<String>, String>,
    keys: std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
    holder: Option<std::sync::Arc<dyn tehas_ports::CredentialHolder>>,
) -> Result<Box<dyn tehas_ports::Credentials + Send>, String> {
    let keys = credential_lender(hosts, keys)?;
    let child = tehas_adapter_api::child::Child::start(
        adapter,
        tehas_adapter_api::sockets::Socket::Console,
        repo,
        None,
        tehas_core::read_folder::sum_of,
    )
    .map_err(|down| down.why)?;
    let dir = child.dir().join(child.folder());
    Ok(Box::new(ChildHandle {
        creds: tehas_adapter_api::credential::AdapterCredentials::new(
            &dir,
            tehas_adapter_api::sockets::Socket::Console,
            keys,
            holder,
        ),
        _child: child,
    }))
}

/// Steps 1 to 6 of "The wizard": the manifest goes to GitHub in the owner's
/// browser, the code comes back pasted, and the conversion gives the
/// app's ID, key and client over the credential port. The key and
/// TEHAS_ADAPTER_APP_ID are written
/// together, as soon as the app is made: a code works once, and a second run
/// then finds the app and only checks it. Then waits for the app to be
/// installed. With a `callback`, the plugins' sign-in returns there.
fn make_app(
    owner: &str,
    name: &str,
    repo: &str,
    callback: Option<&str>,
    paths: (&Folder, &Folder, &Path),
    adapter: &Path,
    open: &ChildCredentials<'_>,
) -> Result<github::App, Fail> {
    let (dir, config, app_key) = paths;
    let repo_name = tehas_ports::RepoName::new(repo)
        .map_err(|_| Die(format!("{repo} is not <owner>/<name>; nothing was written")))?;
    // The owner question rides a child that ends with the ask: no child
    // stands while the person works in the browser. The code lives an
    // hour and the child half of it, so the child of the conversion
    // stands only after the code was pasted.
    let mut probe = open(adapter, &repo_name, std::sync::Arc::new(NoKeys), None).map_err(|why| {
        Die(format!(
            "could not ask the adapter whether {owner} is an organisation: no adapter host answers for {repo} ({why}); nothing was written"
        ))
    })?;
    let is_org = probe
        .is_group(&tehas_ports::Login::new(owner))
        .map_err(|why| {
            Die(format!(
                "could not ask the adapter whether {owner} is an organisation ({}); {}",
                told(&why),
                way_on(&why, "nothing was written")
            ))
        })?;
    drop(probe);
    let owner_url = format!("https://github.com/{owner}");
    let manifest = manifest::json(name, &owner_url, &owner_url, callback);
    let action = manifest::form_url(owner, is_org);
    let state = manifest::new_state().map_err(|e| Die(format!("no random source: {e}")))?;
    made_dir(dir.bare_path())
        .and_then(|_| made_dir(config.bare_path()))
        .map_err(|_| Die(format!("could not make {}", config.bare_path().display())))?;
    manifest::key_can_go(app_key).map_err(|e| {
        Bad(format!(
            "the new app's key cannot go to {} ({e}); no app was made",
            app_key.display()
        ))
    })?;
    let page_file = config.file(kept::NEW_APP_PAGE);
    let page = manifest::page(&manifest, &action, &state);
    let kept_page = manifest::write_page(&page_file, &page);
    if let Err(e) = &kept_page {
        say(&format!("could not write {}: {e}", page_file.display()));
    }
    let account = if is_org {
        "organisation"
    } else {
        "user account"
    };
    eprintln!();
    eprintln!(
        "To make the app {name} for the {account} {owner} on {label}, paste this link into your browser's address bar:",
        label = tehas_core::plugin::adapter_label()
    );
    eprintln!();
    eprintln!("{}", manifest::data_link(&manifest, &action, &state));
    eprintln!();
    if kept_page.is_ok() {
        eprintln!(
            "If the browser will not open it: {} on this host is the same page. Copy it to the machine your browser runs on and open it there.",
            page_file.display()
        );
    }
    eprintln!(
        "{label} shows the app's permissions. Create it, and {label} opens {owner_url}?code=...: copy that address.",
        label = tehas_core::plugin::adapter_label()
    );
    let pasted = ask(
        &format!(
            "The address {} opened, or the code in it",
            tehas_core::plugin::adapter_label()
        ),
        false,
    );
    let code = manifest::checked_code(&pasted, &state).map_err(|why| {
        Bad(format!(
            "{why}; no app was made, run tehas setup --new-app again"
        ))
    })?;
    // The code is pasted and read: only now the child of the conversion
    // stands, so its half hour covers the calls and not the person's
    // browser.
    let mut creds =
        open(adapter, &repo_name, std::sync::Arc::new(NoKeys), None).map_err(|why| {
            Die(format!(
                "could not make the app from the code: no adapter host answers for {repo} ({why}); the code was pasted but never sent, so it may live its hour yet: mend why the host does not answer, run tehas setup --new-app again and paste the fresh link it prints"
            ))
        })?;
    let made = creds
        .app_made(&tehas_ports::SetupCode::new(&code))
        .map_err(|why| {
            // The site's refusal of the conversion is its own answer,
            // given to a code that is spent or was never taken at all.
            // Name both and what each one asks of the person, so the
            // standing app is found rather than a second one made, and a
            // code that was never taken is answered with a new app. A
            // used-up limit and a site that failed say nothing of the
            // code, so its state is told as not known; so is an answer
            // that could not be read, which may be a site that failed, and
            // a refusal, which may have sent nothing. The other faults are
            // of an answer that came: the code is spent, and the row of
            // the conversion drops an answer that carries no client pair,
            // so its key goes with the answer and nothing of it is kept.
            let head = format!(
                "the adapter did not answer the making of the app from the code ({})",
                told(&why)
            );
            if matches!(
                why,
                tehas_ports::Outcome::Unavailable {
                    sent: tehas_ports::Sent::No,
                    ..
                }
            ) {
                return Die(format!(
                    "{head}: nothing left this host, so the code is not spent. The app may stand on {label} already: run tehas setup --new-app again within the code's hour and paste the same code again, making no second app. If the code no longer answers, mend why the host cannot be reached and follow the fresh link the command prints",
                    label = tehas_core::plugin::adapter_label()
                ));
            }
            if why == tehas_ports::Outcome::Forbidden {
                return Die(format!(
                    "{head}: the code is spent or was never taken. If the code was spent, the app may stand: find it among your apps on {label}, make a private key for it and run tehas setup --app-id <id> --app-key-file <key>. If the code was never taken, make the app again",
                    label = tehas_core::plugin::adapter_label()
                ));
            }
            let unknown = matches!(
                why,
                tehas_ports::Outcome::Unread(_) | tehas_ports::Outcome::Refused(_)
            );
            if unknown || why.sites_fault() {
                let when = match why {
                    tehas_ports::Outcome::Spent { .. } => "after that time",
                    _ => "again",
                };
                return Die(format!(
                    "{head}: whether the code is spent is not known. A code lasts one hour and works once: run tehas setup --new-app {when} and paste the code itself, not the address. If it no longer answers, the app may stand: find it among your apps on {label}, make a private key for it and run tehas setup --app-id <id> --app-key-file <key>. If it is not there, make the app again",
                    label = tehas_core::plugin::adapter_label()
                ));
            }
            Die(format!(
            "{head}; a code lasts one hour and works once, and it is spent now: the app may stand. Find it among your apps on {label}, make a private key for it and run tehas setup --app-id <id> --app-key-file <key>. If the adapter's answer carried no client id and secret, the key went with the answer and nothing of it was kept",
            label = tehas_core::plugin::adapter_label()
        ))
        })?;
    let (id, slug) = keep_new_app(&made, dir, config, app_key, |slug| {
        app_settings(owner, is_org, slug)
    })?;
    if kept_page.is_ok() {
        let _ = fs::remove_file(&page_file);
    }
    say(&format!(
        "made the adapter's app {slug}: TEHAS_ADAPTER_APP_ID={id} written to {}, its key to {}",
        dir.file(kept::INSTANCE_ENV).display(),
        app_key.display()
    ));
    let install = format!("https://github.com/apps/{slug}/installations/new");
    eprintln!();
    eprintln!("Install the app on {owner}: {install}");
    eprintln!("All repositories, or pick {repo} and the other repositories the factory works in.");
    eprintln!("Waiting up to 10 minutes for the installation.");
    let app = github::App {
        id: id.clone(),
        key: app_key.to_path_buf(),
    };
    // The wait asks the credential port where the App is installed, the
    // new key its holder for each call alone (tehas-app/tehas-factory#5240).
    // An App the site does not know yet polls on.
    let holder: std::sync::Arc<dyn tehas_ports::CredentialHolder> =
        std::sync::Arc::new(github::App {
            id: id.clone(),
            key: app_key.to_path_buf(),
        });
    let mut waiting = open(adapter, &repo_name, std::sync::Arc::new(NoKeys), Some(holder))
        .map_err(|why| {
            Die(format!(
                "could not wait for the installation of {slug}: no adapter host answers for {repo} ({why}); its ID and its key stand at {} and {}, so you need make no new app: install it at {install} and run tehas setup again: it finds app {id} and checks it",
                dir.file(kept::INSTANCE_ENV).display(),
                app_key.display()
            ))
        })?;
    let started = std::time::Instant::now();
    match wait_for_the_installation(&mut || waiting.app(), &mut std::thread::sleep, &|| {
        started.elapsed()
    }) {
        Ok(true) => {}
        Err(why) => {
            let (clock, when) = match why {
                tehas_ports::Outcome::SignedOut => (
                    "a refused app token often means the host's clock is off. Check it, install",
                    "",
                ),
                tehas_ports::Outcome::Spent { .. } => ("install", " after that time"),
                _ => ("install", ""),
            };
            return Err(Die(format!(
                "the adapter did not say where {slug} is installed ({}); {clock} the app at {install} and run tehas setup again{when}: it finds app {id} and checks it",
                told(&why)
            )));
        }
        Ok(false) => {
            return Err(Die(format!(
                "the app {slug} is not installed after 10 minutes; its ID and its key stand at {} and {}, so you need make no new app: install it at {install} and run tehas setup again: it finds app {id} and checks it",
                dir.file(kept::INSTANCE_ENV).display(),
                app_key.display()
            )));
        }
    }
    drop(waiting);
    say(&format!("the app {slug} is installed"));
    Ok(app)
}

/// The App the credential port answered for the conversion, kept: the key
/// at `app_key` (a new file,
/// mode 600) and TEHAS_ADAPTER_APP_ID in the instance, in one step, then the
/// client beside the key. The key and the secret are never printed. A client
/// that is missing or not written is said, not a failure: the app is made.
/// The app's ID and slug.
fn keep_new_app(
    made: &tehas_ports::AppMade,
    dir: &Folder,
    config: &Folder,
    app_key: &Path,
    settings_page: impl Fn(&str) -> String,
) -> Result<(String, String), Fail> {
    let id = made.app.as_str();
    let slug = made.login.as_str();
    let key = made.key.expose();
    if !is_number(id) || !is_login(slug) || !key.starts_with("-----BEGIN") {
        return Err(Die(format!("the adapter's answer for the new app held no ID, name and key; find the app among your apps on {}, make a private key for it and run tehas setup --app-id <id> --app-key-file <key>", tehas_core::plugin::adapter_label())));
    }
    manifest::write_key(app_key, key).map_err(|e| {
        Die(format!(
            "the app {slug} (ID {id}) was made, but its key could not be written to {}: {e}. Make a new private key at {} and run tehas setup --app-id {id} --app-key-file <key>",
            app_key.display(),
            settings_page(slug)
        ))
    })?;
    let inst = dir.file(kept::INSTANCE_ENV);
    if !inst.exists() {
        write_new(&inst, INSTANCE_HEADER).map_err(|_| {
            Die(format!(
                "could not make {}; the app's ID is {id} and its key stands at {}, so make the file yourself with the line TEHAS_ADAPTER_APP_ID={id} and run tehas setup again: it finds app {id} and checks it",
                inst.display(),
                app_key.display()
            ))
        })?;
    }
    put(&inst, "TEHAS_ADAPTER_APP_ID", id, false).map_err(|_| {
        Die(format!(
            "could not write {}; the app's ID is {id} and its key stands at {}, so write the line TEHAS_ADAPTER_APP_ID={id} yourself and run tehas setup again: it finds app {id} and checks it",
            inst.display(),
            app_key.display()
        ))
    })?;
    let _ = fs::set_permissions(&inst, fs::Permissions::from_mode(0o600));
    let later = format!(
        "the plugins' sign-in needs it: make a client secret at {} and run tehas setup --app-client-id <id> --app-secret-file <file>",
        settings_page(slug)
    );
    match &made.client {
        Some(client)
            if tehas_core::plugin::is_client_value(&client.id)
                && tehas_core::plugin::is_client_value(client.secret.expose()) =>
        {
            let before = client_secret_in(config);
            if let Err(e) = keep_client(config, &client.id, client.secret.expose()) {
                say(&format!(
                    "the app's client could not be written to {} ({e}); {later}",
                    config.bare_path().display()
                ));
            }
            // Said here and not at the run's end: the wait for the
            // installation may end the run first.
            say_of_the_secrets(
                &[Rewritten {
                    what: "the app's client secret",
                    drop_the_old: "you delete it on the settings page of the app it was made for",
                    before: &before,
                    after: &client_secret_in(config),
                }],
                mcp_on(&config.file(kept::ENV), &inst),
            );
        }
        _ => say(&format!(
            "the adapter's answer for the new app held no client id and secret; {later}"
        )),
    }
    Ok((id.to_string(), slug.to_string()))
}

const INSTALL_WAIT: std::time::Duration = std::time::Duration::from_secs(600);
/// Each ask of the wait is one question without a sign-in, and GitHub
/// answers 60 of them an hour for an address: at this pace the whole wait
/// takes about half.
const INSTALL_POLL: std::time::Duration = std::time::Duration::from_secs(20);

/// Asks `app` where the App is installed until it is installed somewhere,
/// with a `pause` of [`INSTALL_POLL`] between two asks. False once
/// [`INSTALL_WAIT`] is over, by the pauses or by `waited`, the time since the
/// first ask, whichever is first: the last ask is at its end. An App the site
/// does not know yet is asked for again; any other failure ends the wait, a
/// used-up limit among them.
fn wait_for_the_installation(
    app: &mut dyn FnMut() -> tehas_ports::Got<tehas_ports::AppFacts>,
    pause: &mut dyn FnMut(std::time::Duration),
    waited: &dyn Fn() -> std::time::Duration,
) -> tehas_ports::Got<bool> {
    for left in (0..=INSTALL_WAIT.as_secs() / INSTALL_POLL.as_secs()).rev() {
        match app() {
            Ok(facts) if !facts.on.is_empty() => return Ok(true),
            Ok(_) | Err(tehas_ports::Outcome::NotFound) => {}
            Err(why) => return Err(why),
        }
        if left == 0 || waited() >= INSTALL_WAIT {
            break;
        }
        pause(INSTALL_POLL);
    }
    Ok(false)
}

/// The words for an answer of the adapter that failed: its line, and for a
/// used-up limit the time it ends, which the line cannot name.
pub(crate) fn told(why: &tehas_ports::Outcome) -> String {
    match why {
        tehas_ports::Outcome::Spent { until, .. } => format!(
            "the limit of {} on requests is used up until {}",
            tehas_core::plugin::adapter_label(),
            tehas_core::time::iso(until.secs())
        ),
        _ => why.line().to_string(),
    }
}

/// The way on after a fault that a person mends, in the words of a new app.
const FIX_IT: &str = "; fix that and run tehas setup again";

/// What stands after a failed answer of the adapter, and the way on: `after`
/// as it is, and for a used-up limit, which nobody can mend, the time to run
/// setup again instead of [`FIX_IT`].
fn way_on(why: &tehas_ports::Outcome, after: &str) -> String {
    match why {
        tehas_ports::Outcome::Spent { .. } => format!(
            "{}; run tehas setup again after that time",
            after.strip_suffix(FIX_IT).unwrap_or(after)
        ),
        _ => after.to_string(),
    }
}

/// The value of an option that is not taken, as the refusal says it.
fn typed(value: &str) -> String {
    tehas_core::settings::failed_word(value, "what was given")
}

/// What is said of the repository instance.env takes its releases from:
/// they are read without an account unless the app is installed on that
/// repository, so it has to be public, or private with the app on it;
/// behind an industry only the public road stands (#5622). Nothing is
/// said where it is the factory's own repository `repo`: the app is
/// needed there.
fn release_repo_words(named: &str, repo: &str) -> Option<String> {
    (is_repo(named) && !named.eq_ignore_ascii_case(repo)).then(|| {
        format!("TEHAS_RELEASE_REPO names {named}: its releases are read without an account unless the app is installed on it, so it has to be public, or private with the app on it; behind an industry it has to be public")
    })
}

/// The app is installed on the repository and may write what the factory
/// writes; a repository the releases come from is named.
/// Lookups are kept in `scratch`, not in the factory's state. What the code
/// host says of the app, its bot's user ID, a token of the installation,
/// which is kept in no file, and the repository's own id as GitHub gives it
/// of its own (#3437).
fn check_app(
    app: &github::App,
    repo: &str,
    inst: &Path,
    scratch: &Path,
    after: &str,
    adapter: &Path,
    open: &ChildCredentials<'_>,
) -> Result<(Named, String, String, String), Fail> {
    let installation = app
        .installation(repo, scratch)
        .ok_or_else(|| Die(format!("the app cannot act on {repo}; {after}")))?;
    let narrowing = github::Narrowing::of(repo, tehas_ports::Scope::Full, false)
        .ok_or_else(|| Die(format!("{repo} is not <owner>/<name>; {after}")))?;
    let mint = app
        .mint(&installation, &narrowing)
        .ok_or_else(|| Die(format!("the app's key could not make a token on {repo} with the permissions the factory needs; {after}")))?;
    let mint: Value = serde_json::from_slice(&mint).unwrap_or_default();
    let token = mint["token"].as_str().unwrap_or_default().to_string();
    if token.is_empty() {
        return Err(Die(format!(
            "the code host's answer for the app's token held no token; {after}"
        )));
    }
    for p in ["contents", "issues", "pull_requests"] {
        if mint["permissions"][p] != "write" {
            return Err(Die(format!(
                "the app's installation may not write {p} (it needs contents, issues and pull_requests: write); {after}"
            )));
        }
    }
    let named = app
        .named()
        .ok_or_else(|| Die(format!("the code host did not say the app's name; {after}")))?;
    let (login, slug) = (named.login(), named.slug());
    say(&format!(
        "the app {slug} is installed on {repo} and may write to it"
    ));
    if let Some(words) = release_repo_words(&value_in(inst, "TEHAS_RELEASE_REPO"), repo) {
        say(&words);
    }
    // The bot's own id rides the credential port with the App's facts:
    // the row of the App call takes the bot account, its login and its id
    // both, and the App's key answers the host's assertion question
    // inside this call alone.
    let holder: std::sync::Arc<dyn tehas_ports::CredentialHolder> =
        std::sync::Arc::new(github::App {
            id: app.id.clone(),
            key: app.key.clone(),
        });
    let repo_name = tehas_ports::RepoName::new(repo)
        .map_err(|_| Die(format!("{repo} is not <owner>/<name>; {after}")))?;
    let mut creds = open(adapter, &repo_name, std::sync::Arc::new(NoKeys), Some(holder))
        .map_err(|why| {
            Die(format!(
                "the adapter did not give the ID of {login}: no adapter host answers for {repo} ({why}); {after}"
            ))
        })?;
    // The port's end rides the line: a read that failed is told with
    // its cause, never dropped as if the answer had come.
    let facts = creds.app().map_err(|why| {
        Die(format!(
            "the adapter did not give the ID of {login} ({}); {}",
            told(&why),
            way_on(&why, after)
        ))
    })?;
    let id = facts
        .account
        .id
        .map(|id| id.as_str().to_string())
        .filter(|id| is_number(id))
        .ok_or_else(|| {
            Die(format!(
                "the adapter's answer held no ID for {login}; {after}"
            ))
        })?;
    let repo_id = github::repository_id(&token, repo)
        .map_err(|why| {
            Die(format!(
                "the code host could not answer the id of {repo} ({why}); {after}"
            ))
        })?
        .ok_or_else(|| {
            Die(format!(
                "the code host's list of the app's repositories does not name {repo}; {after}"
            ))
        })?;
    Ok((named, id, token, repo_id))
}

/// The files half as `tehas setup` runs it: the home the app's files live
/// under is the process's, the tehas home the process's `TEHAS_HOME` names
/// when it names one and the given home's `tehas` otherwise, and the asks
/// are allowed when standard input is a terminal. `TEHAS_HOME` is read
/// here, at the edge of the process, not inside `files_in`: a law gives
/// both homes of its own, so what the test host happens to export cannot
/// move the files a law checks out from under it. The name is held to
/// the load's own rule before anything is swept: an empty value is no
/// name and takes `$HOME/tehas`, and whatever that rule refuses stops
/// the run with 78 naming the setting, with the load's own words for
/// what the value must be. That covers the relative name, a name that
/// holds `..` or a space, and a `tehas` resolved under a `HOME` that is
/// unset, empty or relative: none of them is a home the run loads by,
/// so none of them is swept. The `etc` the instance's bootstrap wrote
/// under comes from the same edge (`BOOTSTRAP_ETC`, `/etc` where unset),
/// and a law gives an `etc` of its own for the same reason.
fn files(dir: &Folder, args: &[String], adapter: &Path, bash: &str) -> Result<Written, Fail> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let tehas_home = match std::env::var_os("TEHAS_HOME") {
        Some(v) if v.is_empty() => home.join("tehas"),
        Some(v) => PathBuf::from(v),
        None => home.join("tehas"),
    };
    // The load's own rule, through its owner: refuse whatever the load
    // would refuse, in the load's own words, before `files_in` sweeps
    // anything. Bytes that are no text are no path.
    let why = match tehas_home.to_str() {
        Some(name) => tehas_core::settings::rules::check("TEHAS_HOME", name).err(),
        None => Some("expected an absolute path".to_string()),
    };
    if let Some(why) = why {
        say(&format!(
            "{} (see the environment)",
            tehas_core::settings::invalid("TEHAS_HOME", &why)
        ));
        return Err(Stop(exit::SETTINGS));
    }
    files_in(
        dir,
        args,
        &tehas_core::plugin::unit::Bootstrap {
            home: &home,
            tehas_home: &tehas_home,
            etc: &tehas_core::plugin::unit::bootstrap_etc(),
        },
        io::stdin().is_terminal(),
        adapter,
        &Loader {
            bash,
            given: settings::this_environment(),
            libexec: adapter.parent().unwrap_or(Path::new("")),
        },
        &|adapter, repo, keys, holder| {
            open_credential_child(
                adapter,
                repo,
                tehas_core::features::release_entry_hosts(),
                keys,
                holder,
            )
        },
    )
}

/// The settings, the checks and the files, with the two homes, the
/// terminal and the host's `etc` given: production takes them through
/// `files` from the process, a law gives homes of its own and false, so
/// no law changes the process's environment and none waits on a
/// question. `tehas_home` is the home the run owns: where the token
/// caches and the store live, the one the cycle's supervisor is
/// later given as `TEHAS_HOME`. Both homes come in `boot`, with the
/// `etc` the instance's bootstrap wrote its records and units under, as
/// install.sh reads it: the three are what the decision about the adapter
/// host's unit reads. `adapter` is the adapter host's program the App's
/// asks open a child of, and `loader` what the load of the steps runs on.
fn files_in(
    dir: &Folder,
    args: &[String],
    boot: &tehas_core::plugin::unit::Bootstrap<'_>,
    is_tty: bool,
    adapter: &Path,
    loader: &Loader<'_>,
    open: &ChildCredentials<'_>,
) -> Result<Written, Fail> {
    let home = boot.home;
    let tehas_home = boot.tehas_home.to_path_buf();
    let mut g = parse(args)?;
    let given_app = !(g.app_id.is_empty() && g.app_key_file.is_empty());
    if given_app && (g.app_id.is_empty() || g.app_key_file.is_empty()) {
        say("--app-id and --app-key-file go together");
        return Err(Fail::Usage);
    }
    if given_app && g.new_app {
        say("--new-app makes an app; --app-id and --app-key-file name one. Not both");
        return Err(Fail::Usage);
    }
    if !g.new_app && !(g.app_owner.is_empty() && g.app_name.is_empty()) {
        say("--app-owner and --app-name go with --new-app");
        return Err(Fail::Usage);
    }
    let has_client = !(g.app_client_id.is_empty() && g.app_secret_file.is_empty());
    if has_client && (g.app_client_id.is_empty() || g.app_secret_file.is_empty()) {
        say("--app-client-id and --app-secret-file go together");
        return Err(Fail::Usage);
    }
    if has_client && g.new_app {
        return Err(client_with_new_app());
    }
    // The upstream options make a whole set, as bootstrap.sh holds it: an
    // address needs the other three, none of the three goes without the
    // address, and direct takes none of them.
    let up_three = !(g.upstream_spki.is_empty()
        && g.upstream_cert.is_empty()
        && g.upstream_cert_key.is_empty());
    if up_three && g.upstream.is_empty() {
        say(
            "--upstream-spki, --upstream-cert and --upstream-cert-key go with --upstream <https address>",
        );
        return Err(Fail::Usage);
    }
    if !g.upstream.is_empty() {
        if g.upstream == UPSTREAM_DIRECT {
            if up_three {
                say("--upstream direct takes out the upstream and takes no other upstream option");
                return Err(Fail::Usage);
            }
        } else if g.upstream_spki.is_empty()
            || g.upstream_cert.is_empty()
            || g.upstream_cert_key.is_empty()
        {
            say(&format!(
                "--upstream {} needs --upstream-spki, --upstream-cert and --upstream-cert-key",
                typed(&g.upstream)
            ));
            return Err(Fail::Usage);
        }
    }

    let config = Folder::of_home(home);
    let env_file = config.file(kept::ENV);
    let inst = dir.file(kept::INSTANCE_ENV);
    let models = dir.file(kept::MODELS);

    // What is asked for: the options, then the files, then the terminal.
    let fill = |v: &mut String, key: &str| -> Result<(), Fail> {
        if v.is_empty() {
            *v = used_in(&inst, key)?;
        }
        Ok(())
    };
    let kept_repo = value_in(&inst, "TEHAS_REPO");
    fill(&mut g.repo, "TEHAS_REPO")?;
    fill(&mut g.labelers, "TEHAS_ALLOWED_LABELERS")?;
    fill(&mut g.provider, "PI_ENSEMBLE_SUBAGENT_PROVIDER")?;
    if g.provider.is_empty() {
        g.provider = "main".into();
    }
    fill(&mut g.model, "PI_ENSEMBLE_SUBAGENT_MODEL")?;
    kept_upstream(&mut g, &inst)?;
    // With an upstream named the factory's tokens come through the adapter
    // host: the run asks no App question, makes no App and checks none. The
    // load's one reading decides, so the run and the load cannot part on
    // what names an upstream.
    let upstream_named = load::names_upstream(&g.upstream);
    if g.endpoint.is_empty() {
        if let Some(m) = read_json(&models) {
            g.endpoint = base_url(&m, &g.provider);
        }
    }
    let KeptApp {
        id: kept_id,
        name: id_name,
        key: kept_key,
        left,
    } = app_in(&inst, upstream_named, home, loader)?;
    // The key is where the factory reads it: the file the instance names, else
    // the one in the config folder. The key a 2.1 host left under the old name
    // answers, with its notice.
    let own_key = config.file(kept::APP_KEY);
    let app_key = kept_key.unwrap_or_else(|| {
        tehas_core::carry::readable(&own_key).unwrap_or_else(|| own_key.clone())
    });
    if !upstream_named {
        let not = if !app_key.is_absolute() {
            Some("an absolute path")
        } else if app_key.exists() && !app_key.is_file() {
            Some("a regular file")
        } else {
            None
        };
        if let Some(not) = not {
            return Err(Bad(format!(
                "the app's key: {} is not {not} (see {})",
                tehas_core::settings::folder("TEHAS_ADAPTER_APP_KEY", &app_key.to_string_lossy()),
                inst.display()
            )));
        }
        // The load of the steps takes a name left in this shell where the file
        // sets none: the run and the factory would part on the app.
        if let Some(left) = left {
            let key_parts = !left.key.is_empty() && Path::new(&left.key) != app_key;
            let id_parts = !kept_id.is_empty() && left.id != kept_id;
            if key_parts || id_parts {
                let taken = if key_parts {
                    format!(
                        "the app's key at {}, not at {}",
                        tehas_core::settings::folder("TEHAS_ADAPTER_APP_KEY", &left.key),
                        app_key.display()
                    )
                } else {
                    format!("the app {}, not {}", typed(&left.id), typed(&kept_id))
                };
                return Err(Bad(format!(
                    "the shell tehas setup runs in has {0} set, and with it the factory would take {taken}: run unset {0} in that shell, then tehas setup again; no app was made and nothing was written",
                    left.names
                )));
            }
        }
    }
    let configured = !kept_id.is_empty() && app_key.exists();
    let sign_in = callback(&inst)?;
    let client_files = [
        config.file(kept::CLIENT_ID),
        config.file(kept::CLIENT_SECRET),
    ];
    let client = if has_client {
        let (id, secret) = given_client(&g.app_client_id, &g.app_secret_file)?;
        // Letter case alone is no difference: the kept spelling stands,
        // unless --force asks for the given one.
        let kept =
            client_in(&client_files[0]).filter(|kept| !g.force && kept.eq_ignore_ascii_case(&id));
        Some((kept.unwrap_or(id), secret))
    } else {
        None
    };
    if g.key_file == "-" && g.new_app {
        return Err(Bad(
            "--new-app reads the code on standard input: give --model-key-file a file".into(),
        ));
    }
    let tty = g.key_file != "-" && is_tty;
    if tty {
        if g.repo.is_empty() {
            g.repo = ask("Product repository (owner/name)", false);
        }
        if g.labelers.is_empty() {
            g.labelers = ask("Logins whose labels count, space separated", false);
        }
        if g.endpoint.is_empty() {
            g.endpoint = ask("Model endpoint, with its /v1", false);
        }
        if !given_app && !g.new_app && !configured && !upstream_named {
            let answer = ask(
                "The adapter's app: new to make one, or the ID of one you have",
                false,
            );
            if answer == "new" {
                if has_client {
                    return Err(client_with_new_app());
                }
                g.new_app = true;
            } else {
                g.app_id = answer;
                g.app_key_file = ask("The path of that app's private key", false);
            }
        }
    }
    if g.repo.is_empty() {
        return Err(Bad("no repository: give --repo owner/name".into()));
    }
    if g.labelers.is_empty() {
        return Err(Bad("no labelers: give --labelers \"<login> ...\"".into()));
    }
    if g.endpoint.is_empty() {
        return Err(Bad("no model endpoint: give --endpoint <url>".into()));
    }

    if !is_repo(&g.repo) {
        return Err(Bad(format!(
            "the repository is owner/name, not: {}",
            typed(&g.repo)
        )));
    }
    if !is_logins(&g.labelers) {
        return Err(Bad(format!(
            "the labelers are logins separated by spaces, not: {}",
            typed(&g.labelers)
        )));
    }
    if !is_endpoint(&g.endpoint) {
        return Err(Bad(format!(
            "the endpoint is an http or https address, not: {}",
            typed(&shown_address(&g.endpoint))
        )));
    }
    if g.endpoint.ends_with('/') {
        g.endpoint.pop();
    }
    if !is_provider(&g.provider) {
        return Err(Bad(format!(
            "the provider is a lowercase name, not: {}",
            typed(&g.provider)
        )));
    }
    if !g.model.is_empty() && !is_model(&g.model) {
        return Err(Bad(format!("not a model id: {}", typed(&g.model))));
    }
    // Each upstream value by the rule its setting holds. The certificate
    // and its key are root's files and setup runs as the person: the two
    // paths are checked as paths, and neither file is opened.
    for (name, value, _) in upstream_writes(&g) {
        if let Err(why) = rule_check(name, &value) {
            return Err(Bad(format!(
                "{} does not take {}: {why}",
                upstream_option(name),
                typed(&value)
            )));
        }
    }

    // Which app. A second app is never made over one the instance has.
    // With an upstream named there is no app to choose: the load needs none.
    let way = if upstream_named {
        None
    } else {
        Some(if !g.app_id.is_empty() {
            Way::Given {
                id: g.app_id.clone(),
                key: PathBuf::from(&g.app_key_file),
            }
        } else if configured {
            if g.new_app {
                say(&format!(
                    "instance.env names the app {} and its key is at {}: it is checked, no new app is made",
                    typed(&kept_id),
                    app_key.display()
                ));
            }
            Way::Configured {
                id: kept_id.clone(),
            }
        } else if !kept_id.is_empty() {
            return Err(Bad(format!(
                "instance.env names the app {}, and its key is not at {}: give --app-id {} --app-key-file <key>",
                typed(&kept_id),
                app_key.display(),
                tehas_core::settings::failed_word(&kept_id, "<id>")
            )));
        } else if app_key.exists() {
            return Err(Bad(format!(
                "a key is at {} and instance.env names no app: give --app-id <id> --app-key-file {}; --new-app does not make a second app",
                app_key.display(),
                app_key.display()
            )));
        } else if g.new_app && app_key != own_key {
            // Its key would go where the factory does not look for it.
            return Err(Bad(format!(
                "{} names the app's key at {}, and no file is there: take that line out and run tehas setup --new-app again, or give --app-id <id> --app-key-file <key>; no app was made",
                inst.display(),
                app_key.display()
            )));
        } else if g.new_app {
            let (repo_owner, repo_name) = g.repo.split_once('/').unwrap_or_default();
            let owner = if g.app_owner.is_empty() {
                repo_owner.to_string()
            } else {
                g.app_owner.clone()
            };
            let name = if g.app_name.is_empty() {
                format!("{repo_name}-factory")
            } else {
                g.app_name.clone()
            };
            if !is_login(&owner) {
                return Err(Bad(format!(
                    "the app's owner is a login, not: {}",
                    typed(&owner)
                )));
            }
            if !is_app_name(&name) {
                return Err(Bad(format!(
                    "the app's name is up to 34 letters, digits, spaces, dots, dashes and underscores, not: {}; give --app-name",
                    typed(&name)
                )));
            }
            Way::New { owner, name }
        } else {
            return Err(Bad(
                "no adapter's app: give --new-app to make one, or --app-id <id> --app-key-file <key>"
                    .into(),
            ));
        })
    };
    // An App given alongside an upstream is dropped with a plain word: the
    // pair would load, but with an upstream named the run has no App step
    // to use it in. The sign-in options are not App options: they are kept.
    if let Some(line) = app_options_words(&g, upstream_named) {
        say(line);
    }
    if let Some(Way::Given { id, key }) = &way {
        if !is_number(id) {
            return Err(Bad(
                "the app ID is a number, and what was given is none (not shown)".into(),
            ));
        }
        let length = regular(key)
            .map_err(|e| {
                Bad(format!(
                    "cannot read the app's key from the file --app-key-file names (not shown): {e}"
                ))
            })?
            .len();
        if length == 0 {
            return Err(Bad(
                "the app's key in the file --app-key-file names is empty".into(),
            ));
        }
    }

    let key_name = key_name(&g.provider);
    let key = if g.key_file.is_empty() {
        used_in(&env_file, &key_name)?
    } else {
        read_secret(&g.key_file, "the model key", "--model-key-file")?
    };
    if key.chars().any(char::is_control) {
        return Err(Bad(
            "the model key has a control character in it, such as a line end; give it without"
                .into(),
        ));
    }

    // Nothing that is there is replaced without --force.
    let mut conflicts = Conflicts {
        list: Vec::new(),
        force: g.force,
    };
    conflicts.differs(&inst, "TEHAS_REPO", &g.repo);
    conflicts.differs(&inst, "TEHAS_ALLOWED_LABELERS", &g.labelers);
    conflicts.differs(&inst, "PI_ENSEMBLE_SUBAGENT_PROVIDER", &g.provider);
    if !g.model.is_empty() {
        conflicts.differs(&inst, "PI_ENSEMBLE_SUBAGENT_MODEL", &g.model);
    }
    for (name, value, _) in upstream_writes(&g) {
        conflicts.differs(&inst, name, &value);
    }
    if let Some(Way::Given { id, key }) = &way {
        if !kept_id.is_empty() && kept_id != *id {
            conflicts
                .list
                .push(format!("{id_name} in {}", inst.display()));
        }
        if app_key.exists() && fs::read(&app_key).ok() != fs::read(key).ok() {
            conflicts
                .list
                .push(format!("the app's key in {}", app_key.display()));
        }
    }
    if !key.is_empty() {
        conflicts.differs(&env_file, &key_name, &key);
    }
    if let Some((id, secret)) = &client {
        for (file, value) in client_files.iter().zip([id, secret]) {
            if client_in(file).is_some_and(|old| old != *value) {
                conflicts
                    .list
                    .push(format!("the app's client in {}", file.display()));
            }
        }
    }
    let old_models = if fs::File::open(&models).is_ok() {
        let m =
            read_json(&models).ok_or_else(|| Bad(format!("{} is not JSON", models.display())))?;
        let old = base_url(&m, &g.provider);
        if !old.is_empty() && old != g.endpoint {
            conflicts.list.push(format!(
                "the baseUrl of {} in {}",
                g.provider,
                models.display()
            ));
        }
        Some(m)
    } else {
        None
    };
    conflicts.refuse()?;
    // Settings no install puts in use would be written for nothing.
    install_script(
        loader.libexec,
        &tehas_home,
        &value_in(&inst, "TEHAS_UPDATE_FROM"),
    )?;

    // The endpoint, before an app is made for a factory that has no model.
    let ids = {
        let server = model_server(&g.endpoint, &key, |said| eprint!("{said}"));
        offered(&server, &g.endpoint, &key).map_err(Die)?
    };
    if g.model.is_empty() {
        g.model = if ids.len() == 1 {
            ids[0].clone()
        } else if tty {
            eprintln!("The endpoint offers:");
            for (n, id) in ids.iter().enumerate() {
                eprintln!("{:>2}. {id}", n + 1);
            }
            let pick = ask("Which one (number)", false);
            if !is_number(&pick) {
                return Err(Bad(format!("not a number from the list: {}", typed(&pick))));
            }
            let n: usize = pick.parse().unwrap_or(usize::MAX);
            ids.get(n - 1)
                .cloned()
                .ok_or_else(|| Bad("no model picked".into()))?
        } else {
            return Err(Bad(format!(
                "the endpoint offers several models, give --model with one of: {}",
                ids.join(" ")
            )));
        };
    }
    if !ids.contains(&g.model) {
        return Err(Die(format!(
            "{} does not offer {}; it offers: {}",
            shown_address(&g.endpoint),
            tehas_core::settings::failed_word(&g.model, "the model given"),
            ids.join(" ")
        )));
    }
    say(&format!("the endpoint offers {}", g.model));

    // The credential child answers the App check, the group question and
    // the made app, as the assignee's check and the labels' road answer
    // beside it: the program it execs must stand before the run asks it.
    // Where no program stands the run ends here, with the advice that
    // names what to install, before anything is written, cloned or asked
    // of GitHub (tehas-app/tehas-factory#5240).
    if way.is_some() && !adapter.is_file() {
        return Err(Bad(format!(
            "no adapter host stands for this instance: the adapter program is not installed at {}; install tehas from a release package, then run tehas setup again",
            adapter.display()
        )));
    }
    // GitHub. A given key is checked where it is: nothing is installed yet.
    // With no app to choose the run asks GitHub nothing and keeps no names.
    let (app, named, bot_id, repo_id) = match &way {
        None => (
            github::App {
                id: String::new(),
                key: PathBuf::new(),
            },
            None,
            String::new(),
            String::new(),
        ),
        Some(way) => {
            let scratch = Scratch::new()?;
            let (app, after) = match way {
                Way::Given { id, key } => (
                    github::App {
                        id: id.clone(),
                        key: key.clone(),
                    },
                    "nothing was written".to_string(),
                ),
                Way::Configured { id } => (
                    github::App {
                        id: id.clone(),
                        key: app_key.clone(),
                    },
                    "nothing was written".to_string(),
                ),
                Way::New { owner, name } => (
                    make_app(
                        owner,
                        name,
                        &g.repo,
                        sign_in.as_deref(),
                        (dir, &config, &own_key),
                        adapter,
                        open,
                    )?,
                    format!("the app's ID and key are written{FIX_IT}"),
                ),
            };
            let (named, bot_id, _, repo_id) =
                check_app(&app, &g.repo, &inst, &scratch.0, &after, adapter, open)?;
            drop(scratch);
            (app, Some(named), bot_id, repo_id)
        }
    };
    // Before anything is written: the client is the App's, or not known.
    let client = match client {
        Some((id, secret)) => {
            let (id, line) = checked_client(&id, &app.id, named.as_ref())?;
            Some((id, secret, line))
        }
        None => None,
    };
    let login = named.map(|named| named.login()).unwrap_or_default();

    // The files.
    made_dir(dir.bare_path())
        .and_then(|_| made_dir(config.bare_path()))
        .map_err(|_| Die(format!("could not make {}", dir.bare_path().display())))?;
    if !inst.exists() {
        write_new(&inst, INSTANCE_HEADER)?;
    }
    let set = |file: &Path, k: &str, v: &str, quoted: bool| -> Result<(), Fail> {
        if put(file, k, v, quoted)
            .map_err(|_| Die(format!("could not write {}", file.display())))?
        {
            // A secret is named, never printed.
            if file == env_file {
                say(&format!("{k} written to {}", file.display()));
            } else {
                say(&format!(
                    "{} written to {}",
                    line(k, v, quoted),
                    file.display()
                ));
            }
        }
        Ok(())
    };
    set(&inst, "TEHAS_REPO", &g.repo, false)?;
    drop_the_tokens_of(&kept_repo, &g.repo, &tehas_home);
    set(&inst, "TEHAS_ALLOWED_LABELERS", &g.labelers, true)?;
    set(&inst, "PI_ENSEMBLE_SUBAGENT_PROVIDER", &g.provider, false)?;
    set(&inst, "PI_ENSEMBLE_SUBAGENT_MODEL", &g.model, false)?;
    for (name, value, quoted) in upstream_writes(&g) {
        set(&inst, name, &value, quoted)?;
    }
    for name in upstream_removals(&g) {
        let went = take_line(&inst, name)
            .map_err(|_| Die(format!("could not write {}", inst.display())))?;
        if went {
            say(&format!("{name} taken out of {}", inst.display()));
        }
    }
    let _ = fs::set_permissions(&inst, fs::Permissions::from_mode(0o600));
    let lookups = Home::new(&tehas_home).token_dir(TokenDir::App);
    if let Some(way) = &way {
        let mut stale: &[&str] = if kept_id == app.id {
            &[]
        } else {
            // The git keeps name the App and the project their token is
            // for, so they go with the rest of what another App made
            // (tehas-app/tehas-factory#5560).
            &[
                "token",
                "token.expires",
                "installation",
                "login",
                "token.app",
            ]
        };
        if let Way::Given { key, .. } = way {
            if fs::read(&app_key).ok() != fs::read(key).ok() {
                install_key(key, &app_key).map_err(|e| {
                    Die(format!(
                        "could not install the app's key at {}: {e}",
                        app_key.display()
                    ))
                })?;
                say(&format!("the app's key installed at {}", app_key.display()));
                if stale.is_empty() {
                    stale = &["token", "token.expires", "token.app"];
                }
            }
        }
        // A key the instance keeps somewhere else has the mode its owner gave.
        if app_key.parent() == own_key.parent() {
            let _ = fs::set_permissions(&app_key, fs::Permissions::from_mode(0o600));
        }
        // What was kept for another app, or made with the key before this one,
        // in the app's own place and in the places of its narrowed reads. The
        // push rides the cycle's folder too, so the sweep takes it.
        for dir in [
            TokenDir::App,
            TokenDir::Access,
            TokenDir::Release,
            TokenDir::Cycle,
            TokenDir::Lend,
            TokenDir::GitRead,
            TokenDir::GitPush,
        ] {
            let kept = Home::new(&tehas_home).token_dir(dir);
            for name in stale {
                let _ = fs::remove_file(kept.join(name));
            }
        }
    }
    // An App configured before the upstream stays in instance.env beside
    // it: nothing on this path mints with it, so what its token cache
    // holds is stale. The sweep runs, as it does for a changed App, over
    // every dir the App filled, the cycle's and the session's places
    // among them, and the kept pair is said in one plain line, naming
    // exactly what goes and where. No login file is a token of that
    // cache: with the TEHAS_BOT_LOGIN line absent the load of every
    // later command answers the bot from state/github/login, and nothing
    // on this path writes it again, so every login file stays.
    if upstream_named && configured {
        let dirs = [
            TokenDir::App,
            TokenDir::Access,
            TokenDir::Release,
            TokenDir::Cycle,
            TokenDir::Session,
            TokenDir::Lend,
            TokenDir::GitRead,
            TokenDir::GitPush,
        ];
        let where_ = dirs
            .iter()
            .map(|dir| dir.relative())
            .collect::<Vec<_>>()
            .join(", ");
        say(&format!(
            "the adapter's app {} configured before stays in instance.env beside the upstream: its cached token, token.expires and installation are swept from {where_}, and state/github/login is kept",
            typed(&kept_id)
        ));
        for dir in dirs {
            let kept = Home::new(&tehas_home).token_dir(dir);
            for name in ["token", "token.expires", "installation", "token.app"] {
                let _ = fs::remove_file(kept.join(name));
            }
        }
    }
    // Read after an app was made: what that changed is said already.
    let kept_client_secret = client_secret_in(&config);
    if let Some((id, secret, line)) = &client {
        let same = client_files
            .iter()
            .zip([id, secret])
            .all(|(file, value)| client_in(file).as_deref() == Some(value.as_str()));
        if !same {
            keep_client(&config, id, secret).map_err(|e| {
                Die(format!(
                    "could not write the app's client to {}: {e}",
                    config.bare_path().display()
                ))
            })?;
            say(&format!(
                "the app's client id and secret written to {} and {}",
                client_files[0].display(),
                client_files[1].display()
            ));
        }
        if let Some(line) = line {
            say(line);
        }
    }
    if !app.id.is_empty() && app.id != kept_id {
        set(&inst, id_name, &app.id, false)?;
    }
    // The first poll knows the bot from this file.
    // check_app has asked GitHub for the login already.
    if !login.is_empty() {
        let kept_login = fs::read(lookups.join("login")).unwrap_or_default();
        if String::from_utf8_lossy(&kept_login).trim_end() != login
            && !github::keep_login(&lookups, &login)
        {
            return Err(Die(format!(
                "could not keep the app's login in {}",
                lookups.display()
            )));
        }
    }
    // The model list first and the key after it: whoever reads the new key
    // finds the list that says where it goes.
    let api_key = if key.is_empty() {
        "unused".to_string()
    } else {
        format!("${key_name}")
    };
    let new = with_provider(
        old_models.clone().unwrap_or_else(|| json!({})),
        &g.provider,
        &g.endpoint,
        &api_key,
        &g.model,
    );
    if old_models.as_ref() != Some(&new) {
        let text = serde_json::to_string_pretty(&new).unwrap_or_default() + "\n";
        replace(&models, &text)
            .map_err(|_| Die(format!("could not write {}", models.display())))?;
        say(&format!(
            "{} names {} at {} with {}",
            models.display(),
            g.provider,
            shown_address(&g.endpoint),
            g.model
        ));
    }

    let kept_key = value_in(&env_file, &key_name);
    if !key.is_empty() {
        set(&env_file, &key_name, &key, false)?;
    }
    say_of_the_secrets(
        &[
            Rewritten {
                what: "the app's client secret",
                drop_the_old: "you delete it on the app's settings page",
                before: &kept_client_secret,
                after: &client_secret_in(&config),
            },
            Rewritten {
                what: &key_name,
                drop_the_old: "it is revoked where the model is served",
                before: &kept_key,
                after: &key,
            },
        ],
        mcp_on(&env_file, &inst),
    );
    if env_file.exists() {
        let _ = fs::set_permissions(&env_file, fs::Permissions::from_mode(0o600));
    }

    // Whether the root step is owed, decided here from what stands now
    // and again by the steps once install.sh has filled TEHAS_HOME's
    // libexec (see `Written::decide`).
    let mut written = Written {
        build: g.build,
        bot: (login, bot_id),
        repo_id,
        plugins: false,
        plugins_owed: false,
        unit_owed: false,
        owes: Owes {
            home: home.to_path_buf(),
            tehas_home: tehas_home.clone(),
            etc: boot.etc.to_path_buf(),
            instance: dir.bare_path().to_path_buf(),
            upstream: !g.upstream.is_empty(),
        },
    };
    written.decide();
    Ok(written)
}

/// The shell of libexec/setup, which a load asks for.
struct Shell<'a> {
    uid: &'a str,
    bash: &'a str,
    /// The load's warning lines this run has said. The steps load twice,
    /// and setup says each word of its own loads at most once; the
    /// install.sh the run starts loads again on its own and says its own.
    said: std::cell::RefCell<std::collections::BTreeSet<String>>,
}

impl Shell<'_> {
    /// tehas_load || exit 78. A load that stops still says the warnings
    /// it collected on the way, each once, before the stop's own line.
    fn load(&self, vars: &mut Vars) -> Result<(), Fail> {
        let mut warned = Vec::new();
        let got = settings::load_keeping_warnings(vars, self.uid, self.bash, &mut warned);
        // The steps load twice: a word the load has said in this run is
        // not said again.
        {
            let mut said = self.said.borrow_mut();
            for line in warned {
                // The run's own reading of instance.env, before the first
                // load, may have said a notice of an old name already.
                if said.insert(line.clone()) && !recorded(&line) {
                    eprintln!("tehas: {line}");
                    record(&line);
                }
            }
        }
        got.map_err(|line| {
            eprintln!("tehas: {line}");
            Stop(78)
        })
    }
}

/// A program under `vars` and nothing else. A name without a slash is looked
/// for on the PATH of `vars`.
fn program(vars: &Vars, name: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(name);
    command.env_clear().envs(
        vars.iter()
            .map(|(k, v)| (OsStr::from_bytes(k), OsStr::from_bytes(v))),
    );
    command
}

/// A git or gh child of the run. With an upstream named the child's
/// HOME is the run's own empty directory, made ready by the hygiene
/// before the run's first child: the `$HOME/.netrc` route and the
/// person's files of the home answer nothing then. The other children
/// of the run keep the person's HOME: `install.sh` writes the units and
/// the shell line of the home.
fn tool(vars: &Vars, name: &str) -> Command {
    let mut command = program(vars, name);
    if load::names_upstream(&vars.text("TEHAS_ADAPTER_UPSTREAM")) {
        command.env(
            "HOME",
            crate::github::git_home(Path::new(&vars.text("TEHAS_HOME"))),
        );
    }
    command
}

/// The status a shell gives what it ran.
fn status_of(done: io::Result<ExitStatus>) -> u8 {
    match done {
        Ok(status) => status
            .code()
            .or_else(|| status.signal().map(|signal| 128 + signal))
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1),
        Err(e) if e.kind() == io::ErrorKind::NotFound => 127,
        Err(_) => 126,
    }
}

/// A step's settings stop setup with 78; any other failure of a step is a
/// failed setup, whatever the step's own status means to that step.
fn step(name: &str, command: &mut Command) -> Result<(), Fail> {
    step_rc(name, status_of(command.status()), false)
}

/// `step`, with two graces. An exit 78 whose cause is a protection of a
/// plugin unit, by the check's own line for it, passes in every run: the
/// token's answers passed, root's step and the ways out stand in what the
/// check said, and no step of setup mends it. And where `owed` is true, an
/// exit 78 that comes
/// with the check's own line of the owed unit is the command's answer
/// that the instance owes the root step of the plugins (the adapter check
/// ends so while the adapter host's unit of the instance is missing,
/// tehas-app/tehas-factory#5605), and this run has said it owes that
/// step. The step then passes: the road leads to the command of the step,
/// which the end of the run says. A 78 without that line is the settings
/// fault it always was, and every other status fails as it does in
/// `step`. To read the line the command's standard output is taken and
/// said again as it came; its standard input and error stay the run's.
fn step_owed(name: &str, command: &mut Command, owed: bool) -> Result<(), Fail> {
    let done = command
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output();
    let said = done
        .as_ref()
        .map(|d| String::from_utf8_lossy(&d.stdout).into_owned())
        .unwrap_or_default();
    let mut out = io::stdout();
    let _ = out.write_all(said.as_bytes());
    let _ = out.flush();
    let unit_said = said
        .lines()
        .any(|line| line.ends_with(github::UNIT_OWED_WORDS));
    let fences_said = said.lines().any(|line| line == github::FENCES_OWED_WORDS);
    let grace = match unit_said {
        true => owed,
        false => fences_said,
    };
    let rc = status_of(done.map(|d| d.status));
    if grace && fences_said && rc == exit::SETTINGS {
        tell("setup goes on; what the plugin units still wait for is said above, and tehas adapter check says it again");
    }
    step_rc(name, rc, grace)
}

/// The end of a step by its status: 0 passes, and so does 78 where
/// `owed_said` is true, the owed unit said by the command itself.
fn step_rc(name: &str, rc: u8, owed_said: bool) -> Result<(), Fail> {
    match rc {
        0 => Ok(()),
        exit::SETTINGS if owed_said => Ok(()),
        rc => {
            say(&failed(name, rc));
            Err(Stop(if rc == exit::SETTINGS {
                exit::SETTINGS
            } else {
                exit::FAILED
            }))
        }
    }
}

/// The status closes the line, as it always has.
fn failed(name: &str, rc: u8) -> String {
    format!("{name} failed (exit {rc}); fix it and run tehas setup again {rc}")
}

/// The command's standard output, whatever its status; standard input and
/// standard error stay the caller's to give.
fn asked(command: &mut Command) -> String {
    let said = command.stdin(Stdio::inherit()).output();
    let said = said.map_or(Vec::new(), |done| done.stdout);
    String::from_utf8_lossy(&said)
        .trim_end_matches('\n')
        .to_string()
}

/// lib/adapter-app.sh, tehas_github_app_env, run by bash on `vars`: the
/// person's GH_TOKEN goes, and git acts as the app through `tehasbot
/// git-credential`. Only what it changes comes back.
fn act_as_the_app(vars: &mut Vars, bash: &str, lib: &Path) -> Result<(), Fail> {
    const SCRIPT: &str = r#". "$0" && tehas_github_app_env && env -0"#;
    let done = program(vars, bash)
        .args(["-c", SCRIPT])
        .arg(lib)
        .env_remove("BASH_ENV")
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output();
    let done = match done {
        Ok(done) if done.status.success() => done,
        _ => return Err(Die(format!("could not run {}", lib.display()))),
    };
    let after = Vars::new(settings::pairs(&done.stdout));
    vars.unset(b"GH_TOKEN");
    for name in [
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_KEY_0",
        "GIT_CONFIG_VALUE_0",
        "GIT_CONFIG_KEY_1",
        "GIT_CONFIG_VALUE_1",
    ] {
        if after.is_set(name) {
            vars.set(name, after.text(name));
        }
    }
    Ok(())
}

/// git's global identity, the two keys the cycle's check reads.
pub(crate) struct GitIdentity {
    name: String,
    email: String,
}

impl GitIdentity {
    /// The two keys as the git `git` makes reads them.
    pub(crate) fn read(git: &dyn Fn() -> Command) -> GitIdentity {
        let global = |key: &str| {
            asked(
                git()
                    .args(["config", "--global", key])
                    .stderr(Stdio::inherit()),
            )
        };
        GitIdentity {
            name: global("user.name"),
            email: global("user.email"),
        }
    }

    /// The key a half-set identity lacks, when only one of the two is set.
    pub(crate) fn missing_half(&self) -> Option<&'static str> {
        match (self.name.is_empty(), self.email.is_empty()) {
            (false, true) => Some("user.email"),
            (true, false) => Some("user.name"),
            _ => None,
        }
    }

    /// Whether it stands: a user.name or a user.email set. One that
    /// stands is kept and said so. The one owner of the kept rule, for
    /// setup and the ids record.
    pub(crate) fn kept(&self) -> bool {
        if self.name.is_empty() && self.email.is_empty() {
            return false;
        }
        tell(&format!(
            "git's identity is kept: {} <{}>",
            self.name, self.email
        ));
        true
    }
}

/// Whether git's global identity stands, read through the git `git`
/// makes, as [`GitIdentity::kept`] says it.
pub(crate) fn git_keeps_its_identity(git: &dyn Fn() -> Command) -> bool {
    GitIdentity::read(git).kept()
}

/// git's global identity of the bot account `login` with the user `id`,
/// through the git `git` makes: an identity that stands is kept. The one
/// owner of the bot's commit identity, for setup and the ids record.
pub(crate) fn give_git_an_identity(
    git: &dyn Fn() -> Command,
    login: &str,
    id: &str,
) -> Result<(), String> {
    if git_keeps_its_identity(git) {
        return Ok(());
    }
    let noreply = tehas_core::accounts::noreply(id, login);
    for (key, value) in [("user.name", login), ("user.email", &noreply)] {
        let set = git().args(["config", "--global", key, value]).status();
        if status_of(set) != 0 {
            return Err("could not set git's identity".into());
        }
    }
    tell(&format!("git commits as {login} <{noreply}>"));
    Ok(())
}

/// git as a child of this process, with its environment and so the
/// person's HOME, as [`the_person_s_git`] makes it.
pub(crate) fn git_here() -> Command {
    let here = std::env::vars_os().map(|(k, v)| (k.into_vec(), v.into_vec()));
    the_person_s_git(&Vars::new(here))
}

/// git under `vars` for the bot's identity: `--global` there means the
/// person's own global file under their HOME, the one the cycle's check
/// reads. The upstream run's hygiene names /dev/null as git's global
/// file and gives git the factory's helper pairs, and install.sh's ids
/// record runs under it: for this git every config the environment
/// names goes, so it neither writes to /dev/null nor reads a pair.
pub(crate) fn the_person_s_git(vars: &Vars) -> Command {
    let mut git = git_call::by(|git| program(vars, git), At::Nowhere);
    for name in [
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
        "GIT_CONFIG_NOSYSTEM",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
    ] {
        git.env_remove(name);
    }
    for (name, _) in vars.iter().filter(|(name, _)| git_config_pair(name)) {
        git.env_remove(OsStr::from_bytes(name));
    }
    git
}

/// Whether `name` is one of git's environment config pairs,
/// `GIT_CONFIG_KEY_<n>` or `GIT_CONFIG_VALUE_<n>`.
fn git_config_pair(name: &[u8]) -> bool {
    ["GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_"].iter().any(|head| {
        let head = head.as_bytes();
        name.len() > head.len()
            && name.starts_with(head)
            && name[head.len()..].iter().all(u8::is_ascii_digit)
    })
}

/// tehas_require_instance_settings, on what the load left: the line for
/// standard error, without its `tehas: `, or nothing when all are good.
fn missing_setting(vars: &Vars) -> Option<String> {
    let line = settings::instance_refusal(vars)?;
    Some(line.trim_start_matches("tehas: ").to_string())
}

/// TEHAS_ASSIGNEE, when set, is a login the site assigns on the
/// repository: the adapter's child host answers it, the same child the
/// labels ride. The account is read first for its stable id, as the port
/// means a setting of logins to be read, and the id is then asked whether
/// it can be assigned. Where no child host stands, the ask refuses and
/// names what to set up: the run starts no gh, and the hygiene has taken
/// the person's credentials away, so a gh of the person's would answer 401
/// to an owner the site assigns.
fn unassignable_owner(vars: &Vars, adapter: &Path) -> Option<String> {
    unassignable_owner_over(vars, adapter, &open_assignee_child)
}

/// `unassignable_owner` with the child host's opener given: the laws of
/// the child road stand their own identity handle in the real opener's
/// place, as the labels' laws do their write handle. The path is judged
/// from the run's own settings alone, so the check needs no upstream
/// word of its own: the same loading that chose everything else chooses
/// the token here.
fn unassignable_owner_over(
    vars: &Vars,
    adapter: &Path,
    open: &ChildIdentity<'_>,
) -> Option<String> {
    let owner = vars.text("TEHAS_ASSIGNEE");
    if owner.is_empty() {
        return None;
    }
    let dir = vars.text("TEHAS_INSTANCE_DIR");
    let look = |name: &str| {
        let v = vars.text(name);
        if name == tehas_core::features::ADAPTER_SOCK_VAR && vars.is_set(name) {
            // A socket directory the load set to no text stays visible
            // as a set setting: the mint road tells a wrong setting from
            // a missing host, and only the load knows which this one is.
            return Some(v);
        }
        (!v.is_empty()).then_some(v)
    };
    let repo = match look("TEHAS_REPO").and_then(|r| tehas_ports::RepoName::new(r).ok()) {
        Some(repo) => repo,
        None => {
            return Some(format!(
                "TEHAS_ASSIGNEE cannot be checked: TEHAS_REPO does not name owner/name, so no adapter host answers it (see {dir}/instance.env)"
            ));
        }
    };
    if !labels_ride_the_child(&look, adapter) {
        // A socket directory set to no text is a wrong setting, not a
        // missing host: the load says so, and the refusal names it.
        if vars.is_set("TEHAS_ADAPTER_SOCK_DIR")
            && vars.text("TEHAS_ADAPTER_SOCK_DIR").trim().is_empty()
        {
            return Some(format!(
                "TEHAS_ASSIGNEE cannot be checked: TEHAS_ADAPTER_SOCK_DIR is set but empty: name the adapter host's socket directory there, or take TEHAS_ASSIGNEE out until the adapter host stands (see {dir}/instance.env)"
            ));
        }
        return Some(format!(
            "TEHAS_ASSIGNEE cannot be checked: no adapter host stands for this instance; install tehas from a release package, or take TEHAS_ASSIGNEE out until the adapter host stands (see {dir}/instance.env)"
        ));
    }
    // The token is had on the run's own road, through the one host
    // function: the token command asked bare answers it, the settings
    // this run loaded answering the ask, never the environment, which
    // holds no App name of a setup run and has had the person's token
    // taken out of it. No token the load left stands for a child.
    let token = match pair_of_the_run(vars) {
        Ok(token) => token,
        Err(why) => {
            return Some(format!(
                "TEHAS_ASSIGNEE cannot be checked: {why} (see {dir}/instance.env)"
            ));
        }
    };
    let keys = std::sync::Arc::new(crate::ids::ChildToken::new(&token));
    let mut who = match open(adapter, &repo, keys) {
        Ok(who) => who,
        Err(why) => {
            return Some(format!(
                "TEHAS_ASSIGNEE cannot be checked: no adapter host answers for {}: {why} (see {dir}/instance.env)",
                repo.as_str()
            ));
        }
    };
    // The sentences below name the repository by its text: the checked
    // name keeps its rule to itself and says nothing of its own.
    let repo = repo.as_str();
    let login = tehas_ports::Login::new(&owner);
    let shown = tehas_core::settings::failed_word(&owner, "the account it names");
    let account = match who.account_by_login(&login) {
        Ok(account) => account,
        Err(tehas_ports::Outcome::NotFound) => {
            return Some(format!(
                "TEHAS_ASSIGNEE is not valid: the site has no account {shown} to assign issues in {repo} (see {dir}/instance.env)"
            ));
        }
        Err(outcome) => {
            return Some(format!(
                "TEHAS_ASSIGNEE cannot be checked: the adapter host answered {line} to the read of {shown} in {repo} (see {dir}/instance.env)",
                line = outcome.line()
            ));
        }
    };
    match account.id.as_ref().map(|id| who.assignable(id)) {
        None => Some(format!(
            "TEHAS_ASSIGNEE is not valid: the site has no stable id for {shown} to ask of {repo} (see {dir}/instance.env)"
        )),
        Some(Ok(true)) => None,
        Some(Ok(false)) => Some(format!(
            "TEHAS_ASSIGNEE is not valid: the site does not say {shown} can be assigned issues in {repo} (see {dir}/instance.env)"
        )),
        Some(Err(outcome)) => Some(format!(
            "TEHAS_ASSIGNEE cannot be checked: the adapter host answered {line} for {shown} in {repo} (see {dir}/instance.env)",
            line = outcome.line()
        )),
    }
}

/// The opener of the assignee ask's child host: the shape a law hands its
/// own identity handle over the ports' fake while the real one execs the
/// program, as the labels' opener does their writes.
type ChildIdentity<'a> = dyn Fn(
        &Path,
        &tehas_ports::RepoName,
        std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
    ) -> Result<Box<dyn tehas_ports::Identity + Send>, String>
    + 'a;

/// The setup's real opener for the assignee ask: the adapter's program as
/// the child of the instance's repository, bound on the console socket,
/// its identity port asked as the factory's read, the same child the
/// labels open for their writes. The lender goes to the child wrapped to
/// name the entry's hosts (10.3).
fn open_assignee_child(
    adapter: &Path,
    repo: &tehas_ports::RepoName,
    keys: std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
) -> Result<Box<dyn tehas_ports::Identity + Send>, String> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    let child = tehas_adapter_api::child::Child::start(
        adapter,
        tehas_adapter_api::sockets::Socket::Console,
        repo,
        None,
        tehas_core::read_folder::sum_of,
    )
    .map_err(|down| down.why)?;
    let site: std::sync::Arc<dyn tehas_ports::Site + Send + Sync> = std::sync::Arc::new(
        child
            .site(Ok(None), entry_lender(keys), None)
            .map_err(|down| down.why)?,
    );
    HELD_CHILDREN
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "the child holds of the run are closed".to_string())?
        .push((child, Some(std::sync::Arc::clone(&site))));
    site.identity(&Actor::Ours(Scope::Read), Caller::new("setup assignee"))
        .map_err(|outcome| outcome.line().to_string())
}

/// Seconds for the fast forward's fetch of origin, as `tehas update`
/// gives its own.
pub const FETCH_LIMIT: &str = "120";

/// How long the look at the product's branch on the host may take, as a fetch.
const PEEK_LIMIT: Duration = Duration::from_secs(120);

/// What [`the_factory_git`] is asked to start. Every git call of setup
/// and init-product that needs a credential comes through it, and so is
/// had the token pair the run lends its children: the clone and the
/// fetches ask the read scope, the push asks contents write, and a pair
/// starts no git.
pub enum FactoryGit<'a> {
    /// The clone of the product into a fresh work directory.
    Clone { repo: &'a str, work: &'a str },
    /// The fast forward's fetch of origin in the product checkout.
    Fetch { work: &'a str },
    /// The push of a branch of a tree to origin.
    Push { tree: &'a str, branch: &'a str },
    /// The head lines of a branch on origin, read before a push would
    /// create one.
    Peek { tree: &'a str, branch: &'a str },
    /// The token pair setup lends its child hosts.
    Pair,
}

/// What [`the_factory_git`] did: the status of the git call, with the
/// words it said on standard output where the ask read them, or the pair
/// had for a child.
pub enum FactoryRan {
    Git { rc: u8, out: String },
    Pair(String),
}

impl FactoryRan {
    /// The status of the git call: 1 where the ask was answered with a
    /// pair, which no git ask is.
    pub fn rc(&self) -> u8 {
        match self {
            FactoryRan::Git { rc, .. } => *rc,
            FactoryRan::Pair(_) => 1,
        }
    }

    /// The words the call said on standard output, trimmed: nothing for
    /// every ask that read none.
    pub fn out(&self) -> String {
        match self {
            FactoryRan::Git { out, .. } => out.clone(),
            FactoryRan::Pair(_) => String::new(),
        }
    }

    /// The pair had for a child: nothing where the ask started a git
    /// call.
    pub fn token(self) -> String {
        match self {
            FactoryRan::Pair(token) => token,
            FactoryRan::Git { .. } => String::new(),
        }
    }
}

/// The one environment of every factory git call, on either road and in
/// init-product (tehas-app/tehas-factory#5560): no system and no global
/// config, no netrc (the HOME of the run alone, so the person's home
/// answers for nothing), no askpass and no prompt, and neither person's
/// token of the load in the call. The read of the checkout's origin goes
/// through this same environment, so the url the guard holds is the url
/// git itself would ride.
///
/// `name` is git, or the program that starts it.
fn neutral_git(vars: &Vars, name: &str) -> Command {
    let mut command = tool(vars, name);
    // First every GIT_ name the load brought in is taken out of the
    // call: whatever the person's run carried under that stem, it
    // answers for nothing of the factory's git, on either road.
    let carried: Vec<std::ffi::OsString> = command
        .get_envs()
        .filter(|(_, value)| value.is_some())
        .map(|(name, _)| name.to_os_string())
        .filter(|name| name.as_encoded_bytes().starts_with(b"GIT_"))
        .collect();
    for name in carried {
        command.env_remove(name);
    }
    // And the call's own names go in: the ones the road stands on.
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env(
            "HOME",
            crate::github::git_home(Path::new(&vars.text("TEHAS_HOME"))),
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("SSH_ASKPASS")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN");
    command
}

/// The checkout's own origin url, read under [`neutral_git`]: no file of
/// the person (global config, netrc, askpass) can answer, and no token
/// of the load rides the read. The read is the one git itself rides,
/// `git remote get-url --all` (with `--push` where a push is meant), so
/// the address the guard holds is the address the call would take: a
/// rewrite of insteadOf, a second url of the same remote or a pushurl
/// kept apart all answer here, not behind the guard's back. Exactly one
/// line is the one address; none is no origin, and more than one is no
/// single address to keep to (tehas-app/tehas-factory#5560).
fn origin_url(vars: &Vars, tree: &str, push: bool) -> Result<String, String> {
    let mut command = git_call::by(|git| neutral_git(vars, git), At::Checkout(tree.as_ref()));
    let mut args: Vec<&str> = vec!["remote", "get-url", "--all"];
    if push {
        args.push("--push");
    }
    args.push("origin");
    let done = command
        .args(&args)
        .output()
        .map_err(|e| format!("git could not read the checkout's origin: {e}"))?;
    if !done.status.success() {
        return Err(format!("the checkout at {tree} names no origin to read"));
    }
    let read = String::from_utf8_lossy(&done.stdout);
    let lines: Vec<&str> = read
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    match lines.as_slice() {
        [one] => Ok((*one).to_string()),
        [] => Err(format!("the checkout at {tree} names no origin to read")),
        many => Err(format!(
            "the checkout at {tree} names {} origins, not one: the factory's git keeps to the one address",
            many.len()
        )),
    }
}

/// The url as a refusal may print it: whatever rides between the scheme
/// and the LAST at sign of the whole address is a secret of the hand
/// that wrote it, so it answers as *** and nothing else of the line
/// moves. The whole address is searched, not the authority alone: a
/// password may itself carry a slash, and then the authority of the
/// first slash would hold no at sign and the address would print whole
/// (tehas-app/tehas-factory#5560).
fn shown_url(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_string();
    };
    let after = &url[scheme_end + 3..];
    match after.rfind('@') {
        Some(at) => format!("{}***@{}", &url[..scheme_end + 3], &after[at + 1..]),
        None => url.to_string(),
    }
}

/// Whether `url` is the one https address of `want`: another host,
/// another project, an ssh address or an address with a login in it all
/// answer no, and the refusal names the two.
fn origin_agrees(url: &str, want: &str) -> bool {
    let url = url.trim();
    if url.contains('@') {
        return false;
    }
    let Some(rest) = url.strip_prefix(&format!("https://{GIT_HOST}/")) else {
        return false;
    };
    !rest.is_empty()
        && format!(
            "https://{GIT_HOST}/{}",
            rest.strip_suffix(".git").unwrap_or(rest)
        ) == want
}

/// The one host function of ops that starts the factory's git: the
/// clone, the fast forward's fetch, init-product's read of origin and
/// its push, and the pair the run lends its children. It FIRST asks the
/// token command for the row of the ask (the read row for the reads, the
/// cycle's for the push, bare for the pair and with an upstream named),
/// and ONLY THEN starts git: the command mints by its own table, held to
/// the record of the project, keeps the token in its own folder, and a
/// run that gets no token starts nothing. Git goes over https with the helper install.sh carries to
/// the home's sandbox directory, named by argument with the one origin,
/// and `TEHAS_CREDENTIAL_DIR` in the call's own environment set to the
/// very folder the token command kept its answer in; the person's
/// askpass programs and environment-level git config go before the
/// start, as `tehas update`'s proof pushes. Where the command gives no
/// token the run refuses with its own line, before anything is made.
pub fn the_factory_git(vars: &Vars, ask: FactoryGit<'_>) -> Result<FactoryRan, String> {
    let look = |name: &str| {
        let v = vars.text(name);
        if name == tehas_core::features::ADAPTER_SOCK_VAR && vars.is_set(name) {
            // A socket directory the load set to no text stays visible
            // as a set setting: the mint road tells a wrong setting from
            // a missing host, and only the load knows which this one is.
            return Some(v);
        }
        (!v.is_empty()).then_some(v)
    };
    // The checkout's origin is held to the one project before git starts:
    // fetch, push and the read of origin go to whatever the checkout
    // calls origin, so a checkout whose origin names another host,
    // another project, an ssh address or an address with a login in it
    // is refused here, with a line naming the two (tehas-app/
    // tehas-factory#5560). The clone builds its own origin from the
    // settings and asks nothing of the checkout.
    if let Some((tree, push)) = match &ask {
        FactoryGit::Fetch { work } => Some((*work, false)),
        FactoryGit::Push { tree, .. } => Some((*tree, true)),
        FactoryGit::Peek { tree, .. } => Some((*tree, false)),
        _ => None,
    } {
        let url = origin_url(vars, tree, push)?;
        let want = format!("https://{GIT_HOST}/{}", vars.text("TEHAS_REPO"));
        if !origin_agrees(&url, &want) {
            return Err(format!(
                "the origin of the checkout is {}, not {want}: the factory's git keeps to the one project",
                shown_url(&url)
            ));
        }
    }
    // The child's credential token, had from the token command: the
    // factory's git asks it with the row of the ask. Nothing of the ask
    // is judged here: the command's table gives the narrowing, the
    // folder kept and the refusal's line, and no token of a load stands
    // in any child of this run.
    let cred = token_of_the_command(vars, &look, &ask)?;
    let origin = format!("https://{GIT_HOST}");
    let helper = format!(
        "credential.helper=!{}/sandbox/tehas-git-credential {origin}",
        vars.text("TEHAS_HOME")
    );
    let clears = ["-c", "credential.helper=", "-c", helper.as_str()];
    let (mut command, reads) = match ask {
        FactoryGit::Clone { repo, work } => {
            if let Some(parent) = Path::new(&work).parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut c = git_call::by(|git| neutral_git(vars, git), At::New);
            c.args(clears)
                .args(["clone", "-q", format!("{origin}/{repo}.git").as_str(), work]);
            (c, false)
        }
        FactoryGit::Fetch { work } => {
            let timed = |git: &str| {
                let mut c = neutral_git(vars, "timeout");
                c.args([FETCH_LIMIT, git]);
                c
            };
            let mut c = git_call::by(timed, At::Checkout(work.as_ref()));
            c.args(clears)
                .args(["fetch", "--quiet", "--prune", "origin"]);
            (c, false)
        }
        FactoryGit::Push { tree, branch } => {
            let mut c = git_call::by(|git| neutral_git(vars, git), At::Checkout(tree.as_ref()));
            c.args(clears).args(["push", "-q", "origin", branch]);
            (c, false)
        }
        FactoryGit::Peek { tree, branch } => {
            let mut c = git_call::by(|git| neutral_git(vars, git), At::Checkout(tree.as_ref()));
            c.args(clears)
                .args(["ls-remote", "--heads", "origin", branch]);
            (c, true)
        }
        FactoryGit::Pair => return Ok(FactoryRan::Pair(cred.0)),
    };
    command.env("TEHAS_CREDENTIAL_DIR", &cred.1);
    if reads {
        peeked(command, PEEK_LIMIT)
    } else {
        Ok(FactoryRan::Git {
            rc: status_of(command.status()),
            out: String::new(),
        })
    }
}

/// What the look at a branch of the host gives. A person waits for it at a
/// terminal, and an empty answer lets the push go on: one that was not read to
/// its end is no answer, and has the status of a call past its limit.
fn peeked(command: Command, limit: Duration) -> Result<FactoryRan, String> {
    let done = call::read_beside(command, limit);
    if done.not_started() {
        return Err(done.err);
    }
    Ok(FactoryRan::Git {
        rc: u8::try_from(done.code()).unwrap_or(exit::FAILED),
        out: done.out.trim_end_matches('\n').to_string(),
    })
}

/// The credential token of the factory's git and of the children it
/// lends, had from the token command: the home's own `tehasbot
/// adapter-token`, each ask with its row's word, no token ever standing
/// in an argument. The reads (clone, fetch, peek) ask `--read` and ride
/// the read row kept in the access folder; the push asks `--cycle` and
/// rides the cycle token; the pair asks bare and the App's folder is
/// named with it. With an upstream named every ask stays bare, as the
/// command refuses `--read` there, and the cycle's folder is named. The
/// folder named back follows the row: it is where the command kept its
/// answer, and the helper reads it from there. The command's own line
/// rides the refusal, its stderr gathered for it: that line holds no
/// token, as the command's laws hold it. A home that never carried the
/// git credential helper says so before the ask, the thing to do named:
/// the install. `Err` is the line to say beside the refusal, never a
/// token.
fn token_of_the_command(
    vars: &Vars,
    look: &dyn Fn(&str) -> Option<String>,
    ask: &FactoryGit,
) -> Result<(String, PathBuf), String> {
    let home = PathBuf::from(vars.text("TEHAS_HOME"));
    if !matches!(ask, FactoryGit::Pair) && !home.as_os_str().is_empty() {
        let helper = home.join("sandbox/tehas-git-credential");
        if !helper.is_file() {
            return Err(format!(
                "the git credential helper is not installed at {}: run the install of this version to carry it before the factory's git signs anything",
                helper.display()
            ));
        }
    }
    // The row follows the ask, and the kept folder follows the row. With
    // an upstream named every ask is the bare one: the read row is no
    // route there, as the command's laws hold it.
    let (row, kept) = if github::names_upstream_with(look) {
        (tehas_core::token_ask::Row::Host, TokenDir::Cycle)
    } else {
        match ask {
            FactoryGit::Push { .. } => (tehas_core::token_ask::Row::Cycle, TokenDir::Cycle),
            FactoryGit::Pair => (tehas_core::token_ask::Row::Host, TokenDir::App),
            _ => (tehas_core::token_ask::Row::Read, TokenDir::Access),
        }
    };
    // The ask goes through the one asker of the token command: the home's
    // bin asked with the row's word, the child's environment cleared and
    // held to the run's vars, the answer one line of a token or a refusal
    // that carries the command's own line: that line holds no token, as
    // the command's laws hold it.
    let token = tehas_core::token_ask::token_of_the_command(
        &tehas_core::token_ask::Program::Home(home.clone()),
        row,
        Some(vars),
    )
    .map_err(|said| format!("the token command gave the factory's git no token: {said}"))?
    .expose()
    .to_string();
    let dir = Home::new(home).token_dir(kept);
    Ok((token, dir))
}

/// The token pair the run lends a child host, had through the one host
/// function so the command's own line is the refusal's line.
fn pair_of_the_run(vars: &Vars) -> Result<String, String> {
    let token = the_factory_git(vars, FactoryGit::Pair)?.token();
    if token.is_empty() {
        return Err("the token road gave the run no pair to lend".to_string());
    }
    Ok(token)
}

fn clone_the_product(vars: &Vars) -> Result<(), Fail> {
    let (repo, work) = (vars.text("TEHAS_REPO"), vars.text("TEHAS_WORK_REPO"));
    if Path::new(&work).join(".git").is_dir() {
        tell(&product::fast_forward(vars, &work));
        return Ok(());
    }
    let dir = vars.text("TEHAS_INSTANCE_DIR");
    let dir = if dir.is_empty() { "?" } else { &dir };
    // The road is asked before anything is made: a clone of a fresh work
    // directory with no token to ride stops with the road's own line.
    match the_factory_git(
        vars,
        FactoryGit::Clone {
            repo: &repo,
            work: &work,
        },
    ) {
        Ok(ran) if ran.rc() == 0 => {
            tell(&format!("cloned {repo} to {work}"));
            Ok(())
        }
        Ok(_) => Err(Die(format!("could not clone {repo} to {work}"))),
        Err(why) => Err(Die(format!(
            "could not clone {repo} to {work}: {why} (see {dir}/instance.env)"
        ))),
    }
}

/// Whether the record of steps owed holds the sandbox build, as install.sh
/// leaves it when the instance's sandbox.Dockerfile or the platform's recipe
/// changed. An unreadable record owes nothing here; tehas update reports it.
fn sandbox_owed(home: &Path) -> bool {
    steps::read_record(home).is_ok_and(|lines| lines.iter().any(|l| steps::is_id(l, "sandbox")))
}

/// Take a step of this id off the record once the run did its work, so
/// tehas update does not run it again. The other lines stay as they were.
fn done_with(home: &str, id: &str) {
    let _ = steps::take_off(Path::new(home), |l| steps::is_id(l, id));
}

/// The follow-ups of these ids the install recorded, run as tehas update
/// runs them, so the run leaves owed only what it did not do.
fn run_the_owed(home: &str, ids: &[&str]) -> Result<(), Fail> {
    crate::update::finish::run_owed(Path::new(home), ids).map_err(Die)
}

fn the_sandbox(vars: &Vars, libexec: &Path, home: &str) -> Result<(), Fail> {
    // --if-moved builds when there is no image or it is not on the commit
    // PI_RUKAS_FOLLOW resolves to or not on the instance's sandbox.Dockerfile,
    // and says so when it is current. It does not see a changed platform
    // recipe, so an owed build runs without it.
    let owed = sandbox_owed(Path::new(home));
    let mut build = program(vars, format!("{home}/sandbox/build.sh"));
    if !owed {
        build.arg("--if-moved");
    }
    step("the sandbox build", &mut build)?;
    done_with(home, "sandbox");
    let check = libexec.join("../bin/tehas");
    if runnable(&check) {
        step(
            "tehas check-product --sandbox",
            program(vars, check).args(["check-product", "--sandbox"]),
        )?;
    } else {
        tell("bin/tehas is not installed, so the product's gates were not run in the sandbox");
    }
    Ok(())
}

/// The upstream run's hygiene on `vars`, for the ids record's laws: the
/// environment setup gives install.sh. Whether it held.
#[cfg(test)]
pub(crate) fn the_upstream_run_s_hygiene(vars: &mut Vars) -> bool {
    take_the_person_s_credentials_from_the_run(vars).is_ok()
}

/// The credential sources of the person that must not reach a child of
/// an upstream run: git reads these before it asks the factory's
/// helper, and an askpass program, an environment-level helper, a file of
/// theirs or the ssh agent answers even when the helper fails closed, so
/// every one of them goes before the run's first child runs. The git
/// config pairs go with their count, so what stands afterwards is only
/// the tehas helper pair lib/adapter-app.sh sets; the file sources
/// go too, so git reads no askpass, no insteadOf and no extra header of
/// the person's, sees no agent, and answers no 401 with the person's
/// netrc login. Against that the run names two places: `NETRC=/dev/null`,
/// an empty netrc for the ones that read that name, and
/// a HOME of the run's own, an empty directory under the run's state made
/// by the same rule as the gh config directory, so the netrc at
/// `$HOME/.netrc` that curl reads by other routes is the run's empty one
/// and not the person's. A `BASH_ENV` of the person's goes as
/// well: bash children would run it and let it set names back in. gh
/// gets a config directory of the run's own, made empty under the run's
/// state, so no hosts file, no git_protocol line and no token of the
/// person's stands behind it. The two prompt settings stop gh and git
/// from asking the person anything at a terminal.
fn take_the_person_s_credentials_from_the_run(vars: &mut Vars) -> Result<(), Fail> {
    let mut names: Vec<&str> = crate::github::GH_NAMES_OF_THE_PERSON.to_vec();
    names.extend([
        "SSH_AUTH_SOCK",
        "GIT_SSH",
        "GIT_SSH_COMMAND",
        "GIT_ASKPASS",
        "SSH_ASKPASS",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "BASH_ENV",
    ]);
    for name in names {
        vars.unset(name.as_bytes());
    }
    let pairs: Vec<Vec<u8>> = vars
        .iter()
        .filter(|(name, _)| git_config_pair(name))
        .map(|(name, _)| name.to_vec())
        .collect();
    for name in pairs {
        vars.unset(&name);
    }
    vars.set("GIT_CONFIG_GLOBAL", "/dev/null");
    vars.set("GIT_CONFIG_NOSYSTEM", "1");
    // git's curl can answer a 401 with a netrc login of its own accord,
    // before any helper is asked: the run names the empty /dev/null as
    // the netrc, and a home with no file for the routes that read $HOME.
    vars.set("NETRC", "/dev/null");
    let home_text = vars.text("TEHAS_HOME");
    let home_dir = Path::new(&home_text);
    let gh_config = crate::github::own_gh_config_dir(home_dir).map_err(|why| {
        Die(format!(
            "the run's gh config directory cannot be made under {}: {why}",
            vars.text("TEHAS_HOME")
        ))
    })?;
    let gh_config = gh_config.display().to_string();
    vars.set("GH_CONFIG_DIR", gh_config.as_str());
    // The git and gh children get this home as their own (see `tool`):
    // an empty directory, so the `$HOME/.netrc` route finds no file of
    // the person's. It is made here, before the run's first child, so a
    // link or a stale file is refused before any child reads it.
    crate::github::own_git_home(home_dir).map_err(|why| {
        Die(format!(
            "the run's own home cannot be made under {}: {why}",
            vars.text("TEHAS_HOME")
        ))
    })?;
    vars.set("GIT_TERMINAL_PROMPT", "0");
    vars.set("GH_PROMPT_DISABLED", "1");
    Ok(())
}

/// The App's helper for the run, on both paths: the run's children never
/// carry a credential of the person's. With an upstream named the
/// factory acts through no App of its own, every credential source of
/// the person's is dropped before any child runs, and the one line it
/// says names the helper its git carries and the mint it is owed through
/// the upstream. The run puts nothing of its own on PATH: it starts no
/// gh. Split from the steps so the law drives this same call the run
/// makes.
fn give_the_run_the_app_helper(
    upstream: bool,
    vars: &mut Vars,
    bash: &str,
    libexec: &Path,
) -> Result<(), Fail> {
    // Both paths give the run the same hygiene: the person's gh token
    // goes, and git's helper for the host is the factory's. The run's own
    // git calls pin the factory's credential helper in their own
    // arguments (the_factory_git), so a helper of the person's answers
    // nothing for them. With an upstream named it is also the fail-closed
    // choice: every credential source of the person's goes before any
    // child runs, so no git login of theirs reaches a command of the run,
    // and git acts only on the token minted through the upstream, of
    // which the run says a plain line.
    if upstream {
        take_the_person_s_credentials_from_the_run(vars)?;
    }
    act_as_the_app(vars, bash, &libexec.join("../lib/adapter-app.sh"))?;
    if upstream {
        tell(
            "no app of the factory's: the run drops the person's gh token, and its git asks the factory's credential helper, on the token minted through the upstream",
        );
    }
    Ok(())
}

/// Why the upstream path makes no labels. The one sentence the run's skip
/// and the update's labels step say, held in this one place; install.sh's
/// first-install line of the same words keeps its own copy, pinned by its
/// shell test.
pub const LABELS_LEFT_OUT: &str = "with an upstream named this release leaves the labels out; industry create and upgrade make the labels";

/// The label set of the repository. The direct run makes them as the App,
/// whose installation carries issues write. With an upstream named this
/// release leaves the labels out: industry create and upgrade make them,
/// so the run makes none and says who does. On a tree that carries the
/// adapter's program beside its other programs the run makes them on the
/// adapter's child host for the instance's repository, asked to prepare
/// the factory's marks with the App's token lent to it; where the tree
/// carries no such program the run asks the host's own labels command, as
/// a checkout run always did. Split from the steps so the law drives this
/// same call the run makes.
fn make_the_labels(upstream: bool, vars: &Vars, home: &str, adapter: &Path) -> Result<(), Fail> {
    make_the_labels_over(upstream, vars, home, adapter, &open_labels_child)
}

/// `make_the_labels` with the child host's opener given: the laws of the
/// child road stand their own write handle in the real opener's place.
fn make_the_labels_over(
    upstream: bool,
    vars: &Vars,
    home: &str,
    adapter: &Path,
    open: &ChildWrites<'_>,
) -> Result<(), Fail> {
    if upstream {
        tell(&format!("no labels made: {LABELS_LEFT_OUT}"));
        return Ok(());
    }
    let look = |name: &str| {
        let v = vars.text(name);
        if name == tehas_core::features::ADAPTER_SOCK_VAR && vars.is_set(name) {
            // A socket directory the load set to no text stays visible
            // as a set setting: the mint road tells a wrong setting from
            // a missing host, and only the load knows which this one is.
            return Some(v);
        }
        (!v.is_empty()).then_some(v)
    };
    if labels_ride_the_child(&look, adapter) {
        return labels_on_child(vars, &look, adapter, open);
    }
    step(
        "tehas labels",
        program(vars, format!("{home}/bin/tehas")).arg("labels"),
    )
}

/// Whether this direct run makes its labels on the adapter's child host:
/// the feature installs the adapter's program and it stands in the tree
/// that runs the setup, and the run is not one of the suites under their
/// gh stub. Where the tree carries no program the labels command answers,
/// as every other caller of the adapter host is asked there.
fn labels_ride_the_child(look: &dyn Fn(&str) -> Option<String>, adapter: &Path) -> bool {
    if tehas_core::features::gh_stub_in(&|n| look(n).unwrap_or_default()) {
        return false;
    }
    let tree = adapter.parent().and_then(Path::parent);
    adapter.is_file() && tehas_core::features::adapter_installed_in(look, tree)
}

/// The opener of the labels' child host: the shape a law hands its own
/// write handle over the ports' fake while the real one execs the program.
type ChildWrites<'a> = dyn Fn(
        &Path,
        &tehas_ports::RepoName,
        std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
    ) -> Result<Box<dyn tehas_ports::TicketWrites + Send>, String>
    + 'a;

/// The lender the setup hands its child hosts: the run's lender kept,
/// wrapped to name the entry's hosts (10.3). An entry that carries none
/// is said in the setup's own word and hands no lender, so a factory
/// without an upstream starts no child that dials nameless.
fn entry_lender(
    keys: std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::direct::lender(
        tehas_core::features::release_entry_hosts(),
        Some(keys),
        &|why| eprintln!("tehas: setup: {why}, so the child dials no host"),
    )
}

/// A child this setup started, with the site it handed over where one
/// took it: the pair the run holds until it ends. A child opened for the
/// credential port hands over no site: its calls ride the socket alone.
type HeldChild = (
    tehas_adapter_api::child::Child,
    Option<std::sync::Arc<dyn tehas_ports::Site + Send + Sync>>,
);

/// The children this setup has started: each stands until the run ends,
/// since dropping one would take its socket away beneath a call still
/// open. A setup makes one for the labels and one for the assignee ask;
/// the children of the App asks ride their handles and end with them.
static HELD_CHILDREN: std::sync::OnceLock<std::sync::Mutex<Vec<HeldChild>>> =
    std::sync::OnceLock::new();

/// The setup's real opener: the adapter's program as the child of the
/// instance's repository, bound on the console socket, its ticket-writes
/// asked as the factory with the App's token lent to each call, the
/// lender wrapped to name the entry's hosts (10.3).
fn open_labels_child(
    adapter: &Path,
    repo: &tehas_ports::RepoName,
    keys: std::sync::Arc<dyn tehas_adapter_api::site::Lender>,
) -> Result<Box<dyn tehas_ports::TicketWrites + Send>, String> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    let child = tehas_adapter_api::child::Child::start(
        adapter,
        tehas_adapter_api::sockets::Socket::Console,
        repo,
        None,
        tehas_core::read_folder::sum_of,
    )
    .map_err(|down| down.why)?;
    let site: std::sync::Arc<dyn tehas_ports::Site + Send + Sync> = std::sync::Arc::new(
        child
            .site(Ok(None), entry_lender(keys), None)
            .map_err(|down| down.why)?,
    );
    HELD_CHILDREN
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "the child holds of the run are closed".to_string())?
        .push((child, Some(std::sync::Arc::clone(&site))));
    site.ticket_writes(&Actor::Ours(Scope::Full), Caller::new("setup labels"))
        .map(|h| h as Box<dyn tehas_ports::TicketWrites + Send>)
        .map_err(|_| "the child host serves no ticket writes port".to_string())
}

/// The factory's labels made on the adapter's child host: the run's own
/// program started for the instance's repository and asked to carry every
/// mark of the table, the App's token lent with each call. The token is
/// had before the child stands: the child that cannot be had, and the
/// prepare that fails, each stop the run naming what there was to say.
/// Once made, the granting labels are pinned as `tehas labels` pins them,
/// from the marks read before and after the prepare.
fn labels_on_child(
    vars: &Vars,
    look: &dyn Fn(&str) -> Option<String>,
    adapter: &Path,
    open: &ChildWrites<'_>,
) -> Result<(), Fail> {
    let repo = match look("TEHAS_REPO")
        .filter(|r| !r.is_empty())
        .and_then(|r| tehas_ports::RepoName::new(r).ok())
    {
        Some(repo) => repo,
        None => {
            say(
                "tehas: the labels need the instance's repository; TEHAS_REPO does not name owner/name",
            );
            return Err(Stop(78));
        }
    };
    // The token is had on the run's own road, the same one the assignee
    // ask takes through the one host function: the token command asked
    // bare, its settings read from the load and never from the
    // environment, which a setup run holds none of the App's names in.
    // No token the load left stands for a child. It is had before the
    // child stands.
    let token = match pair_of_the_run(vars) {
        Ok(token) => token,
        Err(why) => {
            say(&format!("the labels could not be made: {why}"));
            return Err(Stop(exit::SETTINGS));
        }
    };
    let keys = std::sync::Arc::new(crate::ids::ChildToken::new(&token));
    let mut writes = match open(adapter, &repo, keys) {
        Ok(writes) => tehas_core::read_only::held_ticket_writes(look, writes),
        Err(why) => {
            say(&format!(
                "the labels could not be made: no adapter host answers for {}: {why}",
                repo.as_str()
            ));
            return Err(Stop(exit::SETTINGS));
        }
    };
    let before = marks_of(&mut *writes)?;
    match writes.prepare() {
        Ok(()) => {
            tell("made the tehas labels");
            let after = marks_of(&mut *writes)?;
            pin_the_labels(Path::new(&vars.text("TEHAS_HOME")), &before, &after)
        }
        // A read-only instance makes none, and the setup goes on.
        Err(u) if u.why == tehas_ports::Outcome::Refused(tehas_ports::Refusal::ReadOnly) => Ok(()),
        Err(u) => {
            let line = match &u.mark {
                Some(name) => format!(
                    "could not make the label {}: {}",
                    name.as_str(),
                    u.why.line()
                ),
                None => format!("could not make the labels: {}", u.why.line()),
            };
            say(&line);
            Err(Stop(exit::SETTINGS))
        }
    }
}

/// The marks the site holds, read as `tehas labels` reads them; a read the
/// site does not answer stops the run naming it, so no pins are taken from
/// it.
fn marks_of(tickets: &mut dyn tehas_ports::Tickets) -> Result<Vec<tehas_ports::MarkHeld>, Fail> {
    tehas_core::label_pins::site::read(tickets).map_err(|why| {
        say(&format!(
            "the labels could not be pinned: the marks could not be read: {}",
            why.line()
        ));
        Stop(exit::SETTINGS)
    })
}

/// The granting labels the run made, pinned in the home's `state/labels`
/// as `tehas labels` pins them: the dispatcher refuses every granting
/// label with no pin. A label that cannot be pinned stops the run.
fn pin_the_labels(
    home: &Path,
    before: &[tehas_ports::MarkHeld],
    after: &[tehas_ports::MarkHeld],
) -> Result<(), Fail> {
    let (said, whole) =
        tehas_core::label_pins::site::pin_reads(home, before, after).map_err(|u| {
            say(&u.to_string());
            Stop(exit::SETTINGS)
        })?;
    for l in &said {
        if l.starts_with("pinned ") {
            tell(l);
        } else {
            say(l);
        }
    }
    if whole {
        Ok(())
    } else {
        Err(Stop(exit::SETTINGS))
    }
}

/// The one word the upstream path owes a person: what the run writes to
/// the repository acts with the token minted through the upstream, the
/// same mint the cycle's calls act with. Said before the steps that need
/// it. The run makes no labels: the mint carries the cycle's table, and
/// the skip says who makes them.
fn say_the_mint_is_owed(upstream: bool) {
    if upstream {
        tell(
            "the product clone and the repository writes of this run act with the token minted through the upstream",
        );
    }
}

/// Steps 3 to 7 of the text. Each load is this process's, so install.sh still
/// builds and judges its own console.
fn steps(libexec: &Path, shell: &Shell, vars: &mut Vars, done: &mut Written) -> Result<(), Fail> {
    shell.load(vars)?;
    // Whether this run has an upstream to act through, by the load's one
    // reading of the setting the load just carried into the environment.
    let upstream = load::names_upstream(&vars.text("TEHAS_ADAPTER_UPSTREAM"));
    // The socket directory is the host's word, not the shell's: where the
    // settings left the name unset, the file bootstrap.sh wrote beside the
    // credential file gives it, kept in `vars` so it travels to every child
    // the way the other setup environment facts do. The run's first gh is
    // the product clone, whose token the token command mints through the
    // port the host serves: without the name in the child's environment
    // the mint sees no host and the fresh run dies on the clone. A name the settings
    // do set stands as set, empty included, as the pin's own ask holds it.
    if !vars.is_set(crate::github::ADAPTER_SOCK_NAME) {
        if let Some(dir) = crate::github::adapter_sock_from_file() {
            vars.set(crate::github::ADAPTER_SOCK_NAME, dir);
        }
    }
    give_the_run_the_app_helper(upstream, vars, shell.bash, libexec)?;
    give_the_bot_an_identity(vars, &done.bot)?;

    shell.load(vars)?;
    if let Some(line) = missing_setting(vars) {
        eprintln!("tehas: {line}");
        return Err(Stop(78));
    }
    let home = vars.text("TEHAS_HOME");
    let install = install_script(libexec, Path::new(&home), &vars.text("TEHAS_UPDATE_FROM"))?;
    // Whether this is the first install's work, read here, before either
    // run of install.sh below can copy env.sh or take the owed file
    // away, and kept in the environment for both runs: the second must
    // read itself as the first, or the ids deferral of a host that does
    // not answer yet stops the install that has already run once.
    let home_path = Path::new(&home);
    let first_owed =
        Home::new(home_path.to_path_buf()).state(tehas_core::home::State::FirstInstall);
    let first = !home_path.join("env.sh").is_file() || first_owed.is_file();
    if first {
        vars.set("TEHAS_FIRST_INSTALL", "1");
    }
    // The app's helper and the token command are the install's, and the
    // clone below needs them: while the first install is owed it runs
    // once before the clone, and again below, which reads the clone. A
    // home of 2.1 is past its first install and goes on to the update's
    // own refusals (install.sh's running_refusal).
    if first {
        run_the_install(vars, &install)?;
    }
    // The assignee's ask is the factory's to make through the adapter's
    // child host, the same child the labels ride: the run starts no gh,
    // so the ask carries the factory's own word, minted through the host
    // on the upstream road and the App's on the direct one. A gh of the
    // person's would answer 401 to an owner the site assigns, the hygiene
    // having taken their credentials away. A valid TEHAS_ASSIGNEE does
    // not stop a fresh upstream run before the install: the child host
    // answers it. It still runs before the clone, as the shell's law
    // holds it.
    if let Some(line) = unassignable_owner(vars, &libexec.join("tehas-adapter")) {
        eprintln!("tehas: {line}");
        return Err(Stop(78));
    }
    say_the_mint_is_owed(upstream);
    clone_the_product(vars)?;
    the_install(vars, &install, done)?;
    make_the_labels(upstream, vars, &home, &libexec.join("tehas-adapter"))?;
    done_with(&home, "labels");
    if done.build {
        the_sandbox(vars, libexec, &home)?;
    }

    let poll = poll_interval(vars)?;
    step(
        "systemctl --user daemon-reload",
        program(vars, SYSTEMCTL).args(["--user", "daemon-reload"]),
    )?;
    // A unit the copies changed and that already runs restarts at once,
    // which leaves a running unit as it was; none is left owed.
    run_the_owed(&home, &["units"])?;
    // While the account owes the root step of the adapter host its units
    // cannot reach it and every poll ends at 78: the run starts no
    // dispatcher. One that runs already is left to run, not stopped; the
    // command of the step is said last, and the next setup starts it.
    if !done.plugins_owed {
        step(
            "enabling the dispatcher",
            program(vars, "systemctl").args([
                "--user",
                "enable",
                "--now",
                poll_timer::TIMER,
                "tehas-dispatch.path",
            ]),
        )?;
        // enable --now leaves a timer that was already running on its old times.
        if poll.changed() {
            step(
                "restarting the dispatch timer",
                program(vars, "systemctl").args(["--user", "restart", poll_timer::TIMER]),
            )?;
        }
    }
    // A container that runs is renewed on its changed files first; the up
    // below then starts the docs server where it does not run yet.
    run_the_owed(&home, &["docs", "edge"])?;
    let docs = format!("{home}/edge/docs.compose.yaml");
    if fs::File::open(&docs).is_ok() {
        step(
            "the docs server",
            program(vars, "docker").args(["compose", "-f", &docs, "up", "-d"]),
        )?;
    }
    // The units are up and the install has run its two runs: a mint
    // refusal either of them left behind must not hold the pin's own ask
    // off. The refusal of a listening port is written again when the
    // port refuses.
    crate::github::forget_the_mint_refusal(Path::new(&home));
    // One mint, the login and the reach, as every later command sees them.
    let tehasbot = Path::new(&home).join("bin/tehasbot");
    check_the_app_token(vars, done, &tehasbot)?;
    // The upstream's pin asks the same mint the cycle's calls ask and
    // reads GitHub behind that token alone. Both ask the run's loaded
    // settings, not this process's environment: this run never exports
    // what the load read, so a read of the process would name no upstream
    // there and send the pin into the App branch, minting through an App
    // this factory does not have. The lookup is a snapshot of `vars`
    // taken here, where the loads are done.
    let pin = vars.clone();
    // The socket directory is the host's word, not the shell's: where
    // the instance's settings do not name it, the file bootstrap.sh
    // wrote beside the credential file does, the one env.sh exports for
    // a login shell. A name the settings do set stands as set, empty
    // included: the mint then stops on it as a settings fault, naming
    // the setting, and the run stops with it.
    let pin_sock = crate::github::adapter_sock_from_file();
    let pin_lookup = move |name: &str| {
        if name == crate::github::ADAPTER_SOCK_NAME && !pin.is_set(name) {
            return pin_sock.clone();
        }
        Some(pin.text(name))
    };
    let pin_repo = vars.text("TEHAS_REPO");
    the_finish(
        vars,
        done,
        &home,
        upstream,
        &mut || crate::github::token_env_with(&pin_lookup),
        &mut |t| crate::github::repository_id_with(&pin_lookup, t, &pin_repo),
    )
}

/// The run of install.sh the steps make after the clone, and then the
/// decision of the root step again: install.sh has filled TEHAS_HOME's
/// libexec, which the decision reads, and the
/// dispatcher's gate and the check after it read the folder filled, as
/// install.sh's own `plugin_units` does. Split from the steps so the law
/// drives this same call the run makes.
fn the_install(vars: &Vars, install: &Path, done: &mut Written) -> Result<(), Fail> {
    run_the_install(vars, install)?;
    done.decide();
    Ok(())
}

/// install.sh, which puts in use what this run wrote. Where it fails the
/// settings stay written, so the line says that they are not in force and what
/// puts them in force.
fn run_the_install(vars: &Vars, install: &Path) -> Result<(), Fail> {
    let rc = status_of(program(vars, install).status());
    if rc != 0 {
        say(&format!(
            "the settings are written and are not in force yet. Once what install.sh says is fixed, this puts them in force: {}",
            tehas_core::install::quoted(&install.display().to_string())
        ));
    }
    step_rc("install.sh", rc, false)
}

/// The git identity of the bot account, from the login and id GitHub
/// answered for the App. Split from the steps so the law drives this same
/// call the run makes, and a run with no bot looked up fails it. With no
/// bot looked up nothing is written: an identity of an empty login would
/// leave the host unable to commit. The upstream path looks up no bot, so
/// it always ends on the empty-login word here: the ids record gives the
/// identity once the bot's id is on record (`crate::ids`).
fn give_the_bot_an_identity(vars: &mut Vars, bot: &(String, String)) -> Result<(), Fail> {
    let (login, id) = bot;
    if login.is_empty() {
        tell(
            "git's identity comes with the ids record of the install: the TEHAS_BOT_LOGIN line the factory's manager writes, and the id recorded for it",
        );
        return Ok(());
    }
    let git = || git_call::by(|git| tool(vars, git), At::Nowhere);
    give_git_an_identity(&git, login, id).map_err(Die)
}

/// The App's token check, run as every later command on the host will see
/// it. Split from the steps so the law drives this same call the run makes.
/// With no bot looked up there is no App to mint: the check is said off,
/// not run.
fn check_the_app_token(vars: &Vars, done: &Written, tehasbot: &Path) -> Result<(), Fail> {
    if done.bot.0.is_empty() {
        tell(
            "no app token check: with an upstream named there is no app of the factory's to mint one",
        );
        return Ok(());
    }
    if runnable(tehasbot) {
        // The check ends 78 while this instance's adapter host unit is
        // missing (#5605): where this very run owes that unit, that 78
        // says the root step rather than faulting the settings, and the
        // step passes so the run can end with the command. A 78 the run
        // does not owe stays the settings fault it is.
        step_owed(
            "tehas adapter check",
            program(vars, tehasbot).args(["adapter-token", "--check"]),
            done.unit_owed,
        )?;
    } else {
        tell("bin/tehasbot is not installed, so the app's token was not checked");
    }
    Ok(())
}

/// What a run says on a factory that an industry runs, by the two lines it
/// writes in `~/.config/tehas/env`: what setup changed is not there to stay.
/// None on any other factory.
fn managed_words(vars: &Vars) -> Option<String> {
    let env_file = Folder::of_home(Path::new(&vars.text("HOME"))).file(kept::ENV);
    let line = |name: &str| value_in(&env_file, name);
    let (name, version) = (line("TEHAS_MANAGER_NAME"), line("TEHAS_MANAGER_VERSION"));
    if name.is_empty() && version.is_empty() {
        return None;
    }
    let who = match name.as_str() {
        n if n != "industry" && crate::health::name_shape(n) => format!("the industry {n}"),
        _ => "an industry".to_string(),
    };
    Some(format!(
        "{who} runs this factory and writes its own model gateway back at its next upgrade: to keep another endpoint, key or model, change it in the industry's settings too"
    ))
}

/// The end of the run: the record of the repository's id, then the words
/// that send the person to the dashboard. Split from the steps so the law
/// drives this same function the run ends with, and dropping the record
/// from the run fails it (#3437).
fn the_finish(
    vars: &Vars,
    done: &Written,
    home: &str,
    upstream: bool,
    mint: &mut dyn FnMut() -> Result<String, u8>,
    answer: &mut dyn FnMut(&str) -> Result<Option<String>, String>,
) -> Result<(), Fail> {
    if upstream {
        let repo = vars.text("TEHAS_REPO");
        the_upstream_pin(&repo, Path::new(home), mint, answer)?;
    } else if done.repo_id.is_empty() {
        tell(
            "the repository's id is not put on record: an empty id pins nothing, so nothing was recorded",
        );
    } else {
        record_project_id(vars, Path::new(home), &done.repo_id)?;
    }
    if let Some(line) = managed_words(vars) {
        tell(&line);
    }
    let addr = vars.text("TEHAS_HOST_ADDR");
    let addr = if addr.is_empty() { "127.0.0.1" } else { &addr };
    tell(&format!("done. The dashboard is at http://{addr}:8080/"));
    tell(&format!(
        "label a small issue in {} with tehas:ready to start the first cycle",
        vars.text("TEHAS_REPO")
    ));
    Ok(())
}

/// The project pin on the upstream path: the id GitHub answers for the
/// repository through the token minted through the upstream is the id
/// put on record, held to the same cross check the direct path holds its
/// own answered id to. A mint that the port refuses, an answer that
/// names no id for the repository, and an id that differs from the one
/// on record each stop the run with 78 and one plain line: the record
/// pins every later write to one id, so the run does not go on when it
/// cannot name that id with certainty. A mint that never reached a host
/// at all is the setup of a host that is not up yet: the run says so in
/// true words and leaves the pin to the first update, which records it
/// the same way. `mint` is the ask the cycle asks, `answer` the read of
/// GitHub behind that token.
fn the_upstream_pin(
    repo: &str,
    home: &Path,
    mint: &mut dyn FnMut() -> Result<String, u8>,
    answer: &mut dyn FnMut(&str) -> Result<Option<String>, String>,
) -> Result<(), Fail> {
    let token = match mint() {
        Ok(token) => token,
        Err(code) if code == crate::github::MINT_NO_HOST => {
            tell(
                "no adapter host answers yet: the project pin and the ids of the accounts are recorded at the first update, once one does",
            );
            if id_on_record(home).is_none() {
                leave_the_owed_mark(home)?;
            }
            return Ok(());
        }
        Err(_) => {
            return Err(Bad(format!(
                "no token minted through the upstream, so the id of {repo} could not be answered and the project pin was not recorded"
            )));
        }
    };
    let id = match answer(&token) {
        Ok(Some(id)) => id,
        Ok(None) => {
            return Err(Bad(format!(
                "the code host answers no id for {repo} through the token minted through the upstream: the project pin was not recorded"
            )));
        }
        Err(why) => {
            return Err(Bad(format!(
                "the code host could not be asked for the id of {repo} through the token minted through the upstream: {why}"
            )));
        }
    };
    match record_id(home, repo, &id) {
        Ok(changed) => {
            tell(&record_words(repo, &id, changed));
            Ok(())
        }
        // The store's refusal names both ids: on this path it is a stop
        // at 78, the same stop every other failure of the pin takes.
        Err(Die(words)) => Err(Bad(words)),
        Err(other) => Err(other),
    }
}

/// The file of the owed project pin, a mark of its own in state: its
/// presence says an upstream setup could not record the id because no
/// adapter host answered then. Only [`leave_the_owed_mark`] writes it;
/// the first start of the poll that finds an answering host takes it
/// away, once the id is on record.
fn owed_mark(home: &Path) -> PathBuf {
    Home::new(home.to_path_buf()).state(tehas_core::home::State::PinOwed)
}

/// Leaves the mark of the owed pin: written through a temporary name so
/// a half-written file never reads as the mark. Its refusal stops the
/// run: without it the owed pin would be no one's business again.
fn leave_the_owed_mark(home: &Path) -> Result<(), Fail> {
    let at = owed_mark(home);
    let dir = at
        .parent()
        .ok_or_else(|| Bad("the mark of the owed pin names no directory of state".to_string()))?;
    fs::create_dir_all(dir).map_err(|why| {
        Bad(format!(
            "the mark of the owed project pin could not be written in {}: {why}",
            at.display()
        ))
    })?;
    let new = at.with_extension("new");
    fs::write(
        &new,
        "the project pin is owed: no adapter host answered when the ids were recorded\n",
    )
    .and_then(|()| fs::rename(&new, &at))
    .map_err(|why| {
        let _ = fs::remove_file(&new);
        Bad(format!(
            "the mark of the owed project pin could not be written in {}: {why}",
            at.display()
        ))
    })
}

/// What the first start of the poll owes on the upstream road: the mark
/// setup left says the project id was never recorded because no adapter
/// host answered then. With the mark standing and a host answering, the
/// id is asked once, put on record and the mark taken away, before the
/// poll's first mint. `Ok(true)` is the record made now; `Ok(false)` says
/// nothing was owed, or the host still does not answer and the mark
/// stands for the next start; `Err` is the one plain line of a record
/// that refuses: the id GitHub answers is not the id on record, and the
/// poll must not start on it. `mint` and `answer` are the upstream's
/// token and the read of GitHub behind it, given so the rules can hold
/// each step.
fn owed_pin_at(
    home: &Path,
    repo: &str,
    mint: &mut dyn FnMut() -> Result<String, u8>,
    answer: &mut dyn FnMut(&str) -> Result<Option<String>, String>,
) -> Result<bool, String> {
    let mark = owed_mark(home);
    if !mark.exists() {
        return Ok(false);
    }
    let Ok(token) = mint() else {
        return Ok(false);
    };
    let Ok(Some(id)) = answer(&token) else {
        return Ok(false);
    };
    match record_id(home, repo, &id) {
        Ok(changed) => {
            tell(&record_words(repo, &id, changed));
            // Two starts of the poll can race over the mark: the one that
            // gets here second finds it gone, and not found is done, not
            // a refusal.
            if let Err(why) = fs::remove_file(&mark) {
                if why.kind() != std::io::ErrorKind::NotFound {
                    return Err(format!(
                        "the id is on record, but the mark of the owed pin could not be removed from {}: {why}",
                        mark.display()
                    ));
                }
            }
            Ok(true)
        }
        // The record refuses: a foreign id must not poll.
        Err(Die(words)) => Err(words),
        Err(_) => Ok(false),
    }
}

/// The owed project pin at the start of a poll, asked the way
/// `record_the_upstream_pin` asks it and read from the settings this
/// process loaded. See [`owed_pin_at`] for what each answer means. The
/// pin still mints in this process through `token_env` on the upstream
/// road, unlike the programs that ask the token command (plan, dev, the
/// cycle, setup's git and pair, and the gate), until
/// tehas-app/tehas-factory#5638 moves that mint.
pub fn record_the_owed_pin() -> Result<bool, String> {
    crate::github::give_the_process_the_adapter_socket();
    let Some(home) = std::env::var_os("TEHAS_HOME").map(PathBuf::from) else {
        return Ok(false);
    };
    let repo = std::env::var("TEHAS_REPO").unwrap_or_default();
    if repo.is_empty() {
        return Ok(false);
    }
    owed_pin_at(
        &home,
        &repo,
        &mut || crate::github::token_env(),
        &mut |token| crate::github::repository_id(token, &repo),
    )
}

/// The project pin an upstream setup left to the first update, asked
/// the way `the_upstream_pin` asks it and read from the settings this
/// process loaded, only when no pin is on record: a pin on record stands,
/// and GitHub is not asked. The token the ids record minted is kept
/// beside the cycle's: the pin reads GitHub behind it and asks no second
/// mint while it lasts. `Err` is the one plain line naming what could not
/// be had. The pin still mints in this process through `token_env` on the
/// upstream road, unlike the programs that ask the token command (plan,
/// dev, the cycle, setup's git and pair, and the gate), until
/// tehas-app/tehas-factory#5638 moves that mint.
pub(crate) fn record_the_upstream_pin() -> Result<(), String> {
    crate::github::give_the_process_the_adapter_socket();
    let Ok(home) = std::env::var("TEHAS_HOME") else {
        return Err("TEHAS_HOME is not set".to_string());
    };
    if id_on_record(Path::new(&home)).is_some() {
        // The record answers: a mark the host's silence left behind is
        // spent, and nothing is asked of GitHub.
        let _ = fs::remove_file(owed_mark(Path::new(&home)));
        return Ok(());
    }
    let repo = std::env::var("TEHAS_REPO").unwrap_or_default();
    let token = crate::github::token_env().map_err(|code| {
        if code == crate::github::MINT_NO_HOST {
            "no adapter host answers, so the project pin was not recorded".to_string()
        } else {
            "no token minted through the upstream, so the project pin was not recorded".to_string()
        }
    })?;
    let id = crate::github::repository_id(&token, &repo)
        .map_err(|why| format!("the code host could not be asked for the id of {repo}: {why}"))?
        .ok_or_else(|| {
            format!("the code host answers no id for {repo}: the project pin was not recorded")
        })?;
    let changed = record_id(Path::new(&home), &repo, &id).map_err(|fail| match fail {
        Die(words) | Bad(words) => words,
        Stop(rc) => format!("the store refused the record of the pin (exit {rc})"),
        Fail::Usage => "the record of the pin was not asked right".to_string(),
    })?;
    tell(&record_words(&repo, &id, changed));
    let _ = fs::remove_file(owed_mark(Path::new(&home)));
    Ok(())
}

/// The project pin an upgrade puts on record before its next token: a
/// host from 2.1 or an older alpha has none, and from this head every
/// mint is held to the record, so the first update to this version
/// records the id before anything of the new version asks for a token.
/// A record already on store is not asked about again: GitHub is not
/// asked and a mark an earlier silence left behind is spent. No answer
/// is not a stop and owes no mark of its own: the run says it in one
/// line and the host still comes up, a failed run leaves nothing else in
/// state, and the hold is at the mint, which drops every later token
/// that is not for the record once one stands. `Err` is the one plain
/// line of the store refusing the record outright. `mint` is the road's
/// ask, `answer` the read of GitHub behind that token
/// (tehas-app/tehas-factory#5226).
fn pin_at(
    home: &Path,
    repo: &str,
    mint: &mut dyn FnMut() -> Result<String, u8>,
    answer: &mut dyn FnMut(&str) -> Result<Option<String>, String>,
) -> Result<(), String> {
    if id_on_record(home).is_some() {
        // The record answers: no ask of GitHub, and a mark left behind
        // by an earlier silence is spent.
        let _ = fs::remove_file(owed_mark(home));
        return Ok(());
    }
    let owed = |why: &str| -> Result<(), String> {
        tell(&format!(
            "no answer for the project id of {repo} yet: {why} nothing is on record, and every mint is held to the record once one stands"
        ));
        Ok(())
    };
    let Ok(token) = mint() else {
        return owed("no token answered,");
    };
    let id = match answer(&token) {
        Ok(Some(id)) => id,
        // No id, or no read: the same debt as no token.
        _ => return owed("the code host gave none,"),
    };
    let changed = record_id(home, repo, &id).map_err(|fail| match fail {
        Die(words) | Bad(words) => words,
        Stop(rc) => format!("the store refused the record of the pin (exit {rc})"),
        Fail::Usage => "the record of the pin was not asked right".to_string(),
    })?;
    tell(&record_words(repo, &id, changed));
    let _ = fs::remove_file(owed_mark(home));
    Ok(())
}

/// The project pin before the follow-ups of an update run their first
/// step: the gate of the FIRST upgrade ran in the old program, which
/// knew nothing of the record, so the new one puts the id on record
/// before anything of it starts a unit that asks for a token
/// (tehas-app/tehas-factory#5226). The mint follows the settings the
/// caller carries: with an upstream named the adapter host answers it,
/// without one the App's own mint. See [`pin_at`] for the answers. The
/// pin still mints in this process through `token_env` on the upstream
/// road, unlike the programs that ask the token command (plan, dev, the
/// cycle, setup's git and pair, and the gate), until
/// tehas-app/tehas-factory#5638 moves that mint.
pub fn record_the_project_pin() -> Result<(), String> {
    let Ok(home) = std::env::var("TEHAS_HOME") else {
        return Err("TEHAS_HOME is not set".to_string());
    };
    let repo = std::env::var("TEHAS_REPO").unwrap_or_default();
    if repo.is_empty() {
        // No project named: no id to record and nothing to owe.
        return Ok(());
    }
    if crate::github::names_upstream() {
        crate::github::give_the_process_the_adapter_socket();
    }
    pin_at(
        Path::new(&home),
        &repo,
        &mut || crate::github::token_env(),
        &mut |token| crate::github::repository_id(token, &repo),
    )
}

/// The dispatch timer's drop-in for TEHAS_POLL_SECS, before systemd reloads.
fn poll_interval(vars: &Vars) -> Result<poll_timer::Change, Fail> {
    let Some(units) = poll_timer::user_units() else {
        return Err(Die(
            "HOME is not set, so the user units cannot be found".into()
        ));
    };
    let value = vars.text(poll_timer::SETTING);
    let change = poll_timer::sync(&units, Some(&value)).map_err(|why| {
        eprintln!("tehas: {why}");
        Stop(exit::SETTINGS)
    })?;
    match change {
        poll_timer::Change::Written => {
            say(&format!("{} polls every {value} s", poll_timer::TIMER));
        }
        poll_timer::Change::Removed => say(&format!(
            "{} polls every {} s again",
            poll_timer::TIMER,
            poll_timer::DEFAULT
        )),
        poll_timer::Change::Same => {}
    }
    Ok(change)
}

/// Record the repository's own id in the store, the id every write is
/// pinned to (#3437): the id is the one GitHub gave when setup checked the
/// app, and the store keeps the first id it is given. The same id again
/// stands, so a setup that runs again changes nothing. An id that differs
/// from the one on record stops the run: what GitHub answers for the name
/// is not the repository setup recorded, and a write to it must not go.
/// None on record pins nothing, so an instance set up before the pin keeps
/// working until a setup run records the id.
fn record_project_id(vars: &Vars, home: &Path, id: &str) -> Result<(), Fail> {
    let repo = vars.text("TEHAS_REPO");
    let changed = record_id(home, &repo, id)?;
    tell(&record_words(&repo, id, changed));
    Ok(())
}

/// The line the run tells of the record: said when the call put the id on
/// record, and again when the same id stood unchanged (#3437).
fn record_words(repo: &str, id: &str, changed: bool) -> String {
    if changed {
        format!("the id of {repo} is on record: {id}")
    } else {
        format!("the id of {repo} on record is its id: {id}")
    }
}

/// The store half of `record_project_id`: true when the call put the id
/// on record, false when the same id stood. The store's own refusal says
/// both ids, so the person can see which is which; any other refusal
/// stops the run as it came.
fn record_id(home: &Path, repo: &str, id: &str) -> Result<bool, Fail> {
    match crate::store::try_call(home, 3, &Verb::ProjectPin { id: id.to_string() }) {
        Ok(answer) => Ok(answer["changed"].as_bool().unwrap_or(false)),
        Err(no) if no.rc == 1 && no.word == VERB_PROJECT_PIN => {
            // Both ids in the words when the record reads; where the show
            // read fails the words name no id at all, rather than frame a
            // blank where the recorded id should stand.
            let on = match id_on_record(home) {
                Some(on) => format!("not the id on record {on}"),
                None => "not the id on record, which this run could not read".to_string(),
            };
            Err(Die(format!(
                "the code host answers {repo} with id {id}, {on} \
                 (the project was made again under its name, or the name moved)"
            )))
        }
        Err(no) => {
            say(&no.line);
            Err(Stop(no.rc))
        }
    }
}

/// The verb of `store project-pin`, whose word marks its refusal.
const VERB_PROJECT_PIN: &str = "project-pin";

/// The id on record, for the words that stop the run: None where none
/// reads, which the words then leave unnamed.
fn id_on_record(home: &Path) -> Option<String> {
    crate::store::call(home, &Verb::ProjectPinShow)
        .ok()
        .and_then(|v| v["id"].as_str().map(str::to_string))
}

fn line(k: &str, v: &str, quoted: bool) -> String {
    if quoted {
        format!("{k}=\"{v}\"")
    } else {
        format!("{k}={v}")
    }
}

/// Set KEY=value in a file: a new key is added, one with that value is left,
/// another value is replaced, and a second line of the key goes. True when
/// the file changed. Through a link, the file it names is written and the
/// link stays.
fn put(file: &Path, k: &str, v: &str, quoted: bool) -> io::Result<bool> {
    if value_in(file, k) == v {
        return Ok(false);
    }
    let file = &landing(file);
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let out = tehas_core::env_file::with_line(&text, k, &line(k, v, quoted));
    let tmp = file.with_extension("new");
    write_file(&tmp, &out)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, file)?;
    Ok(true)
}

/// Take the line that sets `k` out of `file`: true when a line went.
/// `put` replaces only the line it names; this is the other half, for
/// the lines a run ends with nothing behind.
fn take_line(file: &Path, k: &str) -> io::Result<bool> {
    let file = &landing(file);
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    // Each line keeps its own bytes and its line end: the filter, not a
    // rebuild, decides what goes, and a file that holds no line of `k`
    // comes back byte for byte as it went in.
    let out: String = text
        .split_inclusive('\n')
        .filter(|l| !holds_line(l, k))
        .collect();
    if out == text {
        return Ok(false);
    }
    let tmp = file.with_extension("new");
    write_file(&tmp, &out)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, file)?;
    Ok(true)
}

/// Whether the line sets `k`: the optional `export` word and the value
/// aside, the name before the `=` is what names a line. A shell that
/// sources the file reads `export` followed by a blank, a space or a
/// tab, so a tab counts as much as a space.
fn holds_line(line: &str, k: &str) -> bool {
    let l = line.trim();
    let l = match l.strip_prefix("export") {
        Some(rest) if rest.starts_with([' ', '\t']) => rest.trim_start_matches([' ', '\t']),
        _ => l,
    };
    l.split_once('=').is_some_and(|(key, _)| key.trim() == k)
}

/// The file a write of `file` replaces: the one a link names, even when it
/// is not there yet, so the rename leaves the link in place.
fn landing(file: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(file) {
        return real;
    }
    match fs::read_link(file) {
        Ok(to) => file
            .parent()
            .map_or_else(|| to.clone(), |dir| dir.join(&to)),
        Err(_) => file.to_path_buf(),
    }
}

fn write_new(file: &Path, text: &str) -> Result<(), Fail> {
    write_file(file, text).map_err(|_| Die(format!("could not write {}", file.display())))
}

/// `text` in the place of `file`, whole at every moment: a copy beside it,
/// renamed. Its mode stays, and a link's file is written, not the link.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    let file = &landing(file);
    let mode = fs::metadata(file).map_or(0o600, |m| m.permissions().mode() & 0o777);
    let tmp = file.with_extension("new");
    let _ = fs::remove_file(&tmp);
    let done = write_file(&tmp, text)
        .and_then(|_| fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)))
        .and_then(|_| fs::rename(&tmp, file));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

fn write_file(file: &Path, text: &str) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(file)?
        .write_all(text.as_bytes())
}

/// What is at `path`, when that is a regular file. It is not opened: opening a
/// FIFO waits for its writer.
fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let found = fs::metadata(path)?;
    if !found.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "it is not a regular file",
        ));
    }
    Ok(found)
}

/// The key `from` holds, put at `to`, mode 600. It is read whole before
/// anything is made, written to a file of this run's own beside `to` and then
/// renamed, so `from` may stand anywhere, beside `to` or at it, and what was at
/// `to` stays until the new key is on the disk. No file but its own is removed.
fn install_key(from: &Path, to: &Path) -> io::Result<()> {
    install_key_by(from, to, &|tmp, to| fs::rename(tmp, to))
}

/// [`install_key`] with the rename given: a law makes it fail.
fn install_key_by(
    from: &Path,
    to: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    regular(from)?;
    let key = fs::read(from)?;
    if key.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the given key is empty",
        ));
    }
    // The folder itself, where a link names it.
    let dir = match to.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => fs::canonicalize(dir)?,
        _ => fs::canonicalize(".")?,
    };
    let tmp = dir.join(format!(".tehas-key.{}", manifest::new_state()?));
    let done = manifest::write_key(&tmp, &key).and_then(|()| rename(&tmp, to));
    // A name that was there already is not this run's file.
    if matches!(&done, Err(e) if e.kind() != io::ErrorKind::AlreadyExists) {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// models.json with the provider's four keys install.sh needs; it fills the
/// rest. An apiKey that is there is kept unless a model key was given.
fn with_provider(mut models: Value, p: &str, url: &str, api_key: &str, model: &str) -> Value {
    if !models.is_object() {
        models = json!({});
    }
    if !models["providers"].is_object() {
        models["providers"] = json!({});
    }
    let entry = &mut models["providers"][p];
    if !entry.is_object() {
        *entry = json!({"api": "openai-completions"});
    }
    entry["baseUrl"] = json!(url);
    let missing = entry["apiKey"].is_null() || entry["apiKey"] == false;
    if missing || api_key != "unused" {
        entry["apiKey"] = json!(api_key);
    }
    if !entry["models"].is_array() {
        entry["models"] = json!([]);
    }
    let list = entry["models"].as_array_mut().expect("an array");
    if !list.iter().any(|m| m["id"] == model) {
        list.push(json!({ "id": model }));
    }
    models
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;
    use tehas_core::git_pins::PINS;
    use tehas_core::home::State;
    use tehas_core::sandbox::HELPER_KEY;

    fn scratch(name: &str) -> tehas_core::testdir::TestDir {
        tehas_core::testdir::TestDir::new(&format!("setup-{name}"))
    }

    fn at(dir: &Path) -> Folder {
        Folder::instance(dir)
    }

    /// The load of the laws: bash, and an environment with none of the
    /// factory's names in it.
    fn loader() -> Loader<'static> {
        loader_with(&[])
    }

    /// The same, with `left` standing in the shell that runs setup.
    fn loader_with(left: &[(&str, &str)]) -> Loader<'static> {
        let mut given = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        for (name, value) in left {
            given.set(name, *value);
        }
        Loader {
            bash: "bash",
            given,
            libexec: Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../libexec")),
        }
    }

    /// The App the credential port answers for a made conversion.
    fn made_app(client: Option<(&str, &str)>) -> tehas_ports::AppMade {
        let mut made = tehas_ports::AppMade::new(
            "9".to_string(),
            tehas_ports::Login::new("acme-factory"),
            tehas_ports::Secret::new(
                "-----BEGIN RSA PRIVATE KEY-----\nk\n-----END RSA PRIVATE KEY-----\n",
            ),
        );
        made.client = client.map(|(id, secret)| {
            tehas_ports::Client::new(id.to_string(), tehas_ports::Secret::new(secret))
        });
        made
    }

    /// A key can be typed for a model.
    #[test]
    fn the_long_value_of_an_option_is_not_said() {
        assert_eq!(typed("m 1"), "what was given");
        assert_eq!(typed("hunter2hunter"), "what was given");
        assert_eq!(typed("M1"), "M1");
    }

    #[test]
    fn conversion_writes_key_600_and_id() {
        let d = scratch("conversion");
        let key = d.join("adapter-app.pem");
        let (id, slug) = keep_new_app(&made_app(None), &at(&d), &at(&d), &key, |s| s.to_string())
            .ok()
            .unwrap();
        assert_eq!((id.as_str(), slug.as_str()), ("9", "acme-factory"));
        assert!(fs::read_to_string(&key)
            .unwrap()
            .starts_with("-----BEGIN RSA"));
        assert_eq!(
            fs::metadata(&key).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let inst = d.join("instance.env");
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_APP_ID"), "9");
        assert_eq!(
            fs::metadata(&inst).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!fs::read_to_string(&inst).unwrap().contains("BEGIN"));
        // A secret alone is no client: nothing of it is written.
        assert!(!d.join(tehas_core::plugin::CLIENT_SECRET_FILE).exists());
        // A key that is there is never written over, and no ID is written.
        let other = scratch("conversion-again");
        let there = other.join("adapter-app.pem");
        fs::write(&there, "old key").unwrap();
        let again = keep_new_app(&made_app(None), &at(&other), &at(&other), &there, |s| {
            s.to_string()
        });
        assert!(matches!(again, Err(Die(m)) if !m.contains("BEGIN")));
        assert_eq!(fs::read_to_string(&there).unwrap(), "old key");
        assert!(!other.join("instance.env").exists());
        // An answer whose id is no number, whose slug is no login and
        // whose key is no key names the fault and keeps nothing.
        let no_id = tehas_ports::AppMade::new(
            "nine".to_string(),
            tehas_ports::Login::new("a b"),
            tehas_ports::Secret::new("not a key"),
        );
        assert!(matches!(
            keep_new_app(&no_id, &at(&other), &at(&other), &d.join("x.pem"), |s| s
                .to_string()),
            Err(Die(_))
        ));
    }

    #[test]
    fn conversion_keeps_the_client_beside_the_key_600() {
        let d = scratch("conversion-client");
        let key = d.join("adapter-app.pem");
        keep_new_app(
            &made_app(Some(("Iv23li0123", "0123abcd"))),
            &at(&d),
            &at(&d),
            &key,
            |s| s.to_string(),
        )
        .ok()
        .unwrap();
        for (name, value) in [
            (tehas_core::plugin::CLIENT_ID_FILE, "Iv23li0123\n"),
            (tehas_core::plugin::CLIENT_SECRET_FILE, "0123abcd\n"),
        ] {
            let f = d.join(name);
            assert_eq!(fs::read_to_string(&f).unwrap(), value, "{name}");
            assert_eq!(
                fs::metadata(&f).unwrap().permissions().mode() & 0o777,
                0o600,
                "{name}"
            );
        }
        let inst = fs::read_to_string(d.join("instance.env")).unwrap();
        assert!(!inst.contains("0123abcd"));
        // A client whose values the client rule refuses is said, not
        // kept: the app stands, its client does not.
        let bad = scratch("conversion-bad-client");
        said_reset();
        keep_new_app(
            &made_app(Some(("Iv23li0123", "c s"))),
            &at(&bad),
            &at(&bad),
            &bad.join("adapter-app.pem"),
            |s| s.to_string(),
        )
        .ok()
        .unwrap();
        assert!(!bad.join(tehas_core::plugin::CLIENT_SECRET_FILE).exists());
        assert!(said_lines()
            .iter()
            .any(|l| l.contains("no client id and secret")));
    }

    /// The wait for the installation comes after this and may end the run.
    #[test]
    fn a_new_apps_secret_is_spoken_of_as_soon_as_it_is_written() {
        let d = scratch("conversion-said");
        fs::write(d.join("env"), "TEHAS_MCP=1\n").unwrap();
        fs::write(d.join("adapter-app.client-secret"), "0ld5ecretValue\n").unwrap();
        said_reset();
        keep_new_app(
            &made_app(Some(("Iv23li0123", "n3w5ecretValue"))),
            &at(&d),
            &at(&d),
            &d.join("adapter-app.pem"),
            |s| s.to_string(),
        )
        .ok()
        .unwrap();
        let lines = said_lines();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("was replaced; the one before it is valid until"));
        assert!(lines[1].ends_with("try-restart tehas-mcp.service"));
        assert!(!lines.join("\n").contains("ecretValue"), "{lines:?}");
    }

    #[test]
    fn a_file_replaced_is_whole_at_every_moment_and_keeps_its_mode() {
        let d = scratch("replace");
        let (real, link) = (d.join("real.json"), d.join("models.json"));
        fs::write(&real, "old").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        // Who opened the file before still reads the old text, all of it.
        let mut open = fs::File::open(&link).unwrap();
        replace(&link, "new").unwrap();
        let mut held = String::new();
        io::Read::read_to_string(&mut open, &mut held).unwrap();
        assert_eq!(held, "old");
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&real), 0o640);
        replace(&d.join("fresh.json"), "x").unwrap();
        assert_eq!(mode(&d.join("fresh.json")), 0o600);
        assert_eq!(
            fs::read_dir(d.path()).unwrap().count(),
            3,
            "no copy is left"
        );
    }

    #[test]
    fn the_sign_ins_callback_is_made_from_the_instances_domain() {
        let d = scratch("callback");
        let inst = d.join("instance.env");
        assert_eq!(callback(&inst).ok().unwrap(), None);
        fs::write(&inst, "TEHAS_DOMAIN=example.org\n").unwrap();
        assert_eq!(
            callback(&inst).ok().unwrap().as_deref(),
            Some("https://plugins.example.org/_auth/callback")
        );
        fs::write(
            &inst,
            "TEHAS_DOMAIN=demo.example.org\nTEHAS_EDGE_ONE_LEVEL=on\n",
        )
        .unwrap();
        assert_eq!(
            callback(&inst).ok().unwrap().as_deref(),
            Some("https://plugins-demo.example.org/_auth/callback")
        );
    }

    #[test]
    fn the_client_of_an_app_made_before_is_two_options_together() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let g = parse(&a(&[
            "--app-client-id",
            "Iv1.ab",
            "--app-secret-file",
            "/s",
        ]))
        .ok()
        .unwrap();
        assert_eq!(
            (g.app_client_id.as_str(), g.app_secret_file.as_str()),
            ("Iv1.ab", "/s")
        );
        let none = Path::new("/nonexistent/instance");
        for alone in [
            &["--app-client-id", "Iv1.ab"][..],
            &["--app-secret-file", "/s"],
            &[
                "--new-app",
                "--app-client-id",
                "Iv1.ab",
                "--app-secret-file",
                "/s",
            ],
        ] {
            assert!(
                matches!(files_law(none, &a(alone), &no_home()), Err(Fail::Usage)),
                "{alone:?}"
            );
        }
    }

    /// A malformed entry is told by what is wrong with it, never by its
    /// value, which may hold control characters.
    #[test]
    fn a_malformed_client_entry_is_told_without_its_value() {
        let d = scratch("client-malformed");
        let file = |name: &str, text: &str| {
            let file = d.join(name);
            fs::write(&file, text).unwrap();
            file.to_str().unwrap().to_string()
        };
        let files = [
            file("good", "s3cret\n"),
            file("bad", "two words\n"),
            file("empty", ""),
        ];
        let [good, bad, empty] = files.each_ref().map(String::as_str);
        for (id, secret, app, key, option) in [
            ("Iv1 x\u{1b}[31m", good, "9", good, "--app-client-id"),
            ("Iv1.ab", bad, "9", good, "--app-secret-file"),
            ("Iv1.ab", empty, "9", good, "--app-secret-file"),
            ("Iv1.ab", "no-such-file", "9", good, "--app-secret-file"),
            ("Iv1.ab", good, "not-a-number", good, "the app ID"),
            ("Iv1.ab", good, "9", "no-such-file", "--app-key-file"),
            ("Iv1.ab", good, "9", empty, "--app-key-file"),
        ] {
            let args: Vec<String> = [
                "--repo",
                "a/b",
                "--labelers",
                "alice",
                "--endpoint",
                SILENT,
                "--app-id",
                app,
                "--app-key-file",
                key,
                "--app-client-id",
                id,
                "--app-secret-file",
                secret,
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            let Err(Bad(said)) = files_law(d.path(), &args, d.path()) else {
                panic!("{id:?} {secret} {app} {key} is refused with 78");
            };
            assert!(said.contains(option), "{said:?}");
            let place = d.path().to_str().unwrap();
            for value in ["Iv1", "\u{1b}", "two words", "no-such", "not-a-", place] {
                assert!(!said.contains(value), "{said:?}");
            }
            assert_eq!(
                said.contains("No such file"),
                [secret, key].contains(&"no-such-file"),
                "{said:?}"
            );
        }
    }

    /// The run of the prompt law, in a child whose standard input the law
    /// holds: `files_in` with a terminal. An App's ask leaves `asked`.
    #[test]
    fn the_prompt_law_child() {
        let Some(dir) = std::env::var_os("TEHAS_PROMPT_LAW_DIR").map(PathBuf::from) else {
            return;
        };
        let args: Vec<String> = std::env::var("TEHAS_PROMPT_LAW_ARGS")
            .unwrap()
            .split('\u{1f}')
            .map(str::to_string)
            .collect();
        let done = files_in(
            &at(&dir),
            &args,
            &tehas_core::plugin::unit::Bootstrap {
                home: &dir,
                tehas_home: &dir.join("tehas"),
                etc: Path::new("/nonexistent/etc"),
            },
            true,
            &std::env::current_exe().unwrap(),
            &loader(),
            &|_, _, _, _| {
                fs::write(dir.join("asked"), "").unwrap();
                Err("the law stands no host".to_string())
            },
        );
        std::process::exit(match done {
            Ok(_) => 0,
            Err(Fail::Usage) => 64,
            Err(Bad(_)) => 78,
            Err(_) => 1,
        });
    }

    /// `new` at the App's question is --new-app: with the client options it
    /// is refused as on the command line, before anything is called.
    #[test]
    fn new_at_the_prompt_does_not_go_with_the_client_options() {
        let d = scratch("client-prompt");
        fs::write(d.join("secret"), "s3cret\n").unwrap();
        let (endpoint, secret) = (models_endpoint(), d.join("secret"));
        let args = [
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            &endpoint,
            "--app-client-id",
            "Iv1.ab",
            "--app-secret-file",
            secret.to_str().unwrap(),
        ];
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "setup::tests::the_prompt_law_child",
                "--nocapture",
            ])
            .env("TEHAS_PROMPT_LAW_DIR", d.path())
            .env("TEHAS_PROMPT_LAW_ARGS", args.join("\u{1f}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"new\n").unwrap();
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains("The adapter's app: new to make one"),
            "{said}"
        );
        assert_eq!(out.status.code(), Some(64), "{said}");
        assert!(said.contains("Not both"), "{said}");
        assert!(!d.join("asked").exists(), "the App was asked for");
        assert!(!d.join(".config").exists() && !d.join("instance.env").exists());
    }

    #[test]
    fn a_client_file_is_read_as_its_one_line() {
        let d = scratch("client-in");
        let f = d.join(tehas_core::plugin::CLIENT_ID_FILE);
        assert_eq!(client_in(&f), None);
        keep_client(&at(&d), "Iv1.ab", "s3cret").unwrap();
        assert_eq!(client_in(&f).as_deref(), Some("Iv1.ab"));
        assert_eq!(
            client_in(&d.join(tehas_core::plugin::CLIENT_SECRET_FILE)).as_deref(),
            Some("s3cret")
        );
    }

    #[test]
    fn a_changed_secret_is_said_with_its_rest_and_never_its_value() {
        let (old, new) = ("0ld5ecretValue", "n3w5ecretValue");
        let said = |before: &str, after: &str, on: bool| {
            said_reset();
            let secret = Rewritten {
                what: "the app's client secret",
                drop_the_old: "you delete it on the app's settings page",
                before,
                after,
            };
            say_of_the_secrets(&[secret], on);
            let lines = said_lines();
            for value in [before, after].into_iter().filter(|v| !v.is_empty()) {
                assert!(!lines.join("\n").contains(value), "{lines:?}");
            }
            lines
        };
        let restart = format!("{SYSTEMCTL} --user try-restart tehas-mcp.service");
        let lines = said(old, new, true);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("valid until you delete it on the app's settings page"));
        assert!(lines[1].ends_with(&restart), "{lines:?}");
        // The server is off, nothing changed, nothing was written.
        assert_eq!(said(old, new, false).len(), 1);
        assert!(said(old, old, true).is_empty() && said(old, "", true).is_empty());
        // A first secret has none before it; a running server knows it as little.
        let lines = said("", new, true);
        assert!(
            lines.len() == 1 && lines[0].ends_with(&restart),
            "{lines:?}"
        );
        // Seven characters are under the mask's shortest, eight are not.
        let lines = said("", "Zq7xW2p", false);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("too short for the mask"), "{lines:?}");
        assert!(said("", "Zq7xW2pL", false).is_empty());
    }

    #[test]
    fn the_secret_before_and_the_switch_are_read_from_the_folder() {
        let d = scratch("client-secret-in");
        assert_eq!(client_secret_in(&at(&d)), "");
        fs::write(kept::OLD_CLIENT_SECRET.within(d.path()), "0ld5ecretValue\n").unwrap();
        assert_eq!(client_secret_in(&at(&d)), "0ld5ecretValue");
        keep_client(&at(&d), "Iv1.ab", "n3w5ecretValue").unwrap();
        assert_eq!(client_secret_in(&at(&d)), "n3w5ecretValue");
        let (env, inst) = (d.join("env"), d.join("instance.env"));
        assert!(!mcp_on(&env, &inst));
        fs::write(&env, "TEHAS_MCP=1\n").unwrap();
        assert!(mcp_on(&env, &inst));
        fs::write(&inst, "TEHAS_MCP=0\n").unwrap();
        assert!(!mcp_on(&env, &inst));
    }

    #[test]
    fn an_app_name_is_what_github_takes() {
        assert!(is_app_name("widget-factory") && is_app_name("My factory 2"));
        assert!(!is_app_name("") && !is_app_name("-x") && !is_app_name(&"a".repeat(35)));
        assert!(!is_app_name("a<b") && !is_app_name("a\nb"));
    }

    #[test]
    fn put_adds_keeps_and_replaces_one_line() {
        let d = scratch("put");
        let f = d.join("env");
        assert!(put(&f, "A", "1", false).unwrap());
        assert!(!put(&f, "A", "1", false).unwrap());
        assert!(put(&f, "B", "x y", true).unwrap());
        fs::write(&f, "A=1\n# note\nexport A=2\nB=\"x y\"\n").unwrap();
        assert!(put(&f, "A", "3", false).unwrap());
        assert_eq!(fs::read_to_string(&f).unwrap(), "A=3\n# note\nB=\"x y\"\n");
        assert_eq!(
            fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    /// take_line decides from what matched and keeps every other line's
    /// bytes and line end: a file with CRLF ends, no final newline and
    /// no line of the name comes back byte for byte and says no line
    /// went, and `export` followed by a tab is an assignment a sourcing
    /// shell reads, so that line goes and the others keep their bytes.
    #[test]
    fn take_line_keeps_the_bytes_of_the_lines_that_stay() {
        let d = scratch("take-bytes");
        let f = d.join("env");
        let quiet = "TEHAS_REPO=acme/widget\r\nTEHAS_ADAPTER_UPSTREAM=direct";
        fs::write(&f, quiet).unwrap();
        assert!(
            !take_line(&f, "TEHAS_ADAPTER_UPSTREAM_SPKI").unwrap(),
            "no line of the name went"
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), quiet, "every byte stands");
        fs::write(
            &f,
            "export\tTEHAS_ADAPTER_UPSTREAM_CERT_KEY=/k\r\nkeep=me\r\n",
        )
        .unwrap();
        assert!(
            take_line(&f, "TEHAS_ADAPTER_UPSTREAM_CERT_KEY").unwrap(),
            "export followed by a tab is an assignment"
        );
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "keep=me\r\n",
            "the line that stays keeps its bytes and its line end"
        );
    }

    #[test]
    fn put_leaves_a_file_it_cannot_read_as_text() {
        let d = scratch("put-bytes");
        let f = d.join("env");
        let bytes = b"# caf\xe9\nB=2\n";
        fs::write(&f, bytes).unwrap();
        assert!(put(&f, "A", "1", false).is_err());
        assert_eq!(fs::read(&f).unwrap(), bytes);
        assert!(!d.join("env.new").exists());
    }

    #[test]
    fn put_through_a_link_writes_the_file_it_names_and_keeps_the_link() {
        let d = scratch("put-link");
        fs::create_dir(d.join("real")).unwrap();
        let real = d.join("real/instance.env");
        fs::write(&real, "A=1\n").unwrap();
        let link = d.join("instance.env");
        std::os::unix::fs::symlink("real/instance.env", &link).unwrap();
        assert!(put(&link, "B", "2", false).unwrap());
        assert!(put(&link, "A", "3", false).unwrap());
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            fs::read_link(&link).unwrap(),
            Path::new("real/instance.env")
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "A=3\nB=2\n");
        assert!(!d.join("instance.new").exists());

        let dangling = d.join("env");
        std::os::unix::fs::symlink("real/env", &dangling).unwrap();
        assert!(put(&dangling, "C", "4", false).unwrap());
        assert!(fs::symlink_metadata(&dangling)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(d.join("real/env")).unwrap(), "C=4\n");
    }

    #[test]
    fn a_setup_rerun_keeps_a_line_it_does_not_write() {
        // The update's carry reads TEHAS_CONTROL_ISSUE once on the host's
        // first 2.0 run, before an update has finished. setup writes only
        // its own keys, so the line of a kept instance survives a re-run.
        let d = scratch("keep-control-issue");
        let f = d.join("instance.env");
        fs::write(
            &f,
            "TEHAS_REPO=a/b\nTEHAS_CONTROL_ISSUE=7\nTEHAS_ALLOWED_LABELERS=\"a b\"\n",
        )
        .unwrap();
        assert!(!put(&f, "TEHAS_REPO", "a/b", false).unwrap());
        assert!(put(&f, "TEHAS_REPO", "c/d", false).unwrap());
        assert!(put(&f, "TEHAS_ALLOWED_LABELERS", "a b c", true).unwrap());
        assert!(put(&f, "TEHAS_ADAPTER_APP_ID", "42", false).unwrap());
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "TEHAS_REPO=c/d\nTEHAS_CONTROL_ISSUE=7\nTEHAS_ALLOWED_LABELERS=\"a b c\"\nTEHAS_ADAPTER_APP_ID=42\n"
        );
    }

    #[test]
    fn the_checks_take_what_the_settings_take() {
        assert!(is_repo("acme/widget") && is_repo("a.b_c/d-e"));
        assert!(!is_repo("acme widget") && !is_repo("acme/") && !is_repo("a/b/c"));
        assert!(is_logins("alice bob") && !is_logins("alice  bob") && !is_logins(" alice"));
        assert!(!is_logins("-alice") && !is_logins("alice -bob"));
        assert!(is_endpoint("http://gb1:8086/v1") && !is_endpoint("gb1:8086"));
        assert!(!is_endpoint("http://") && !is_endpoint("https://a b"));
        assert!(is_provider("main") && is_provider("m-2_x") && !is_provider("Main"));
        assert!(is_number("7") && !is_number("07") && !is_number("") && !is_number("x"));
        assert!(is_model("org/m:1.5") && !is_model("a b"));
        assert_eq!(key_name("my-gpu"), "TEHAS_MODEL_KEY_MY_GPU");
    }

    #[test]
    fn options_take_a_value_and_an_unknown_one_is_usage() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let g = parse(&a(&["--repo", "a/b", "--no-build", "--force"]))
            .ok()
            .unwrap();
        assert_eq!(g.repo, "a/b");
        assert!(!g.build && g.force);
        assert!(matches!(parse(&a(&["--repo"])), Err(Fail::Usage)));
        assert!(matches!(parse(&a(&["--bogus"])), Err(Fail::Usage)));
        assert_eq!(
            parse(&a(&["--labelers", "a b"])).ok().unwrap().labelers,
            "a b"
        );
        for old in ["--labellers", "--token-file", "--app-installation"] {
            assert!(matches!(parse(&a(&[old, "x"])), Err(Fail::Usage)), "{old}");
            assert!(retired(old).is_some(), "{old}");
        }
        assert!(retired("--labellers").unwrap().contains("--labelers"));
        assert!(parse(&a(&["--repo", "a/b", "--control-issue", "3", "--no-build"])).is_ok());
        assert!(matches!(parse(&a(&["--control-issue"])), Err(Fail::Usage)));
        assert!(retired("--control-issue").is_none());
    }

    #[test]
    fn a_missing_control_issue_value_is_usage_like_when_the_value_was_taken() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(matches!(
            parse(&a(&["--repo", "a/b", "--control-issue"])),
            Err(Fail::Usage)
        ));
    }

    #[test]
    fn a_control_issue_value_that_is_not_a_number_stops_with_78_like_then() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Bad is the exit 78 of main. The flag keeps the parse it had while
        // the value was used, so --no-build after it is not eaten.
        assert!(matches!(
            parse(&a(&["--repo", "a/b", "--control-issue", "--no-build"])),
            Err(Bad(_))
        ));
    }

    #[test]
    fn a_shell_reads_the_status_of_what_it_ran() {
        let run = |line: &str| status_of(Command::new("sh").args(["-c", line]).status());
        assert_eq!(run("exit 3"), 3);
        assert_eq!(run("kill -TERM $$"), 143);
        assert_eq!(status_of(Command::new("/no/such/program").status()), 127);
        assert_eq!(status_of(Command::new("/").status()), 126);
    }

    /// The App, installed on the accounts `on`.
    fn installed_on(on: &[&str]) -> tehas_ports::AppFacts {
        tehas_ports::AppFacts::new(
            tehas_ports::Account::new(
                tehas_ports::Realm::CodeHost,
                tehas_ports::Login::new("acme-factory[bot]"),
                tehas_ports::AccountKind::Bot,
            ),
            Vec::new(),
            on.iter().map(|l| tehas_ports::Login::new(*l)).collect(),
        )
    }

    /// GitHub answers 60 questions an hour without a sign-in, and each ask of
    /// the wait is one: the whole wait asks 31 times at most, the last time at
    /// the end of its ten minutes.
    #[test]
    fn the_wait_for_the_installation_leaves_half_of_the_unsigned_questions() {
        let (mut asks, mut waited) = (0, std::time::Duration::ZERO);
        let end = wait_for_the_installation(
            &mut || {
                asks += 1;
                Ok(installed_on(&[]))
            },
            &mut |pause| waited += pause,
            &|| std::time::Duration::ZERO,
        );
        assert_eq!(end, Ok(false));
        assert_eq!((asks, waited), (31, INSTALL_WAIT));
    }

    /// Answers that take long do not make the wait longer than its ten
    /// minutes: at 45 seconds an answer the tenth ask ends it.
    #[test]
    fn slow_answers_do_not_make_the_wait_for_the_installation_longer() {
        let clock = std::cell::Cell::new(std::time::Duration::ZERO);
        let on = |by| clock.set(clock.get() + by);
        let mut last = clock.get();
        let end = wait_for_the_installation(
            &mut || {
                last = clock.get();
                on(std::time::Duration::from_secs(45));
                Ok(installed_on(&[]))
            },
            &mut |pause| on(pause),
            &|| clock.get(),
        );
        assert_eq!(end, Ok(false));
        assert_eq!((last.as_secs(), clock.get().as_secs()), (585, 630));
    }

    #[test]
    fn the_wait_goes_on_for_an_app_not_known_yet_and_ends_at_the_installation() {
        let mut answers = vec![
            Ok(installed_on(&["acme"])),
            Ok(installed_on(&[])),
            Err(tehas_ports::Outcome::NotFound),
        ];
        let end = wait_for_the_installation(&mut || answers.pop().unwrap(), &mut |_| {}, &|| {
            std::time::Duration::ZERO
        });
        assert_eq!(end, Ok(true));
        assert!(answers.is_empty());
    }

    #[test]
    fn a_used_up_limit_ends_the_wait_at_its_first_answer() {
        let spent = tehas_ports::Outcome::Spent {
            pool: tehas_ports::Pool::Unknown,
            until: tehas_ports::At::new(1_797_786_000),
        };
        let mut asks = 0;
        let end = wait_for_the_installation(
            &mut || {
                asks += 1;
                Err(spent.clone())
            },
            &mut |_| panic!("a limit is not waited out"),
            &|| std::time::Duration::ZERO,
        );
        assert_eq!((end, asks), (Err(spent), 1));
    }

    #[test]
    fn a_step_that_fails_stops_setup_and_says_its_status_twice() {
        assert_eq!(
            failed("install.sh", 78),
            "install.sh failed (exit 78); fix it and run tehas setup again 78"
        );
        let mut command = Command::new("sh");
        command.args(["-c", "exit 5"]);
        assert!(matches!(step("x", &mut command), Err(Stop(1))));
        let mut command = Command::new("sh");
        command.args(["-c", "exit 3"]);
        assert!(matches!(step("x", &mut command), Err(Stop(1))));
        let mut command = Command::new("sh");
        command.args(["-c", "exit 78"]);
        assert!(matches!(step("x", &mut command), Err(Stop(78))));
        assert!(step("x", &mut Command::new("true")).is_ok());
    }

    #[test]
    fn a_child_has_the_environment_of_the_load_and_no_other() {
        let path = std::env::var_os("PATH").unwrap().into_encoded_bytes();
        let mut vars = Vars::new([(b"PATH".to_vec(), path)]);
        vars.set("A_NAME", "a value");
        let said = asked(
            program(&vars, "sh")
                .args(["-c", "echo \"$A_NAME/${HOME:-none}\""])
                .stderr(Stdio::inherit()),
        );
        assert_eq!(said, "a value/none");
    }

    /// The opener of the App asks falls when the entry names no host, so
    /// a direct run never starts a child that dials nameless: the law
    /// calls the opener itself, and removing the entry wrapping from
    /// `open_credential_child` would turn it red. Where hosts stand, the
    /// lender names their addresses and keeps what its caller lends: the
    /// App ask lends no token of its own.
    #[test]
    fn the_credential_opener_falls_when_the_entry_names_no_host() {
        // The tests' resolver, as the operator's tests set it for the whole
        // process: the answer is the same whichever runs first.
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let repo = tehas_ports::RepoName::new("acme/widget").expect("a repository name");
        let down = match open_credential_child(
            Path::new("/no/program/stands/here"),
            &repo,
            Err("the entry carries no host".to_string()),
            std::sync::Arc::new(NoKeys),
            None,
        ) {
            Ok(_) => panic!("an entry without hosts gives the opener no child"),
            Err(why) => why,
        };
        assert!(down.contains("no host"), "{down}");
        assert!(down.contains("nothing was written"), "{down}");
        let up = credential_lender(
            Ok(vec!["localhost".to_string()]),
            std::sync::Arc::new(NoKeys),
        )
        .expect("an entry with a host gives the opener its lender");
        let named = tehas_adapter_api::site::Lender::resolved(
            &*up,
            Some(std::time::Duration::from_secs(5)),
        );
        let at: IpAddr = tehas_core::testing::RESOLVER.parse().expect("an address");
        assert_eq!(
            named,
            [("localhost".to_string(), vec![at])],
            "the lender names the host's address"
        );
        assert!(
            tehas_adapter_api::site::Lender::lend(&*up).is_none()
                && tehas_adapter_api::site::Lender::scope(&*up).is_none(),
            "the opener lends what its caller does not lend"
        );
    }

    #[test]
    fn the_helper_key_names_the_host() {
        assert_eq!(HELPER_KEY, format!("credential.https://{GIT_HOST}.helper"));
    }

    #[test]
    fn the_app_gets_its_helper_and_loses_a_token_and_the_path_stays() {
        let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/adapter-app.sh");
        let mut vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        vars.set("TEHAS_HOME", "/h");
        vars.set("GH_TOKEN", "old");
        assert!(act_as_the_app(&mut vars, "bash", &lib).is_ok());
        assert!(!vars.is_set("GH_TOKEN"));
        assert_eq!(vars.text("PATH"), "/usr/bin:/bin", "nothing goes on PATH");
        assert_eq!(vars.text("GIT_CONFIG_COUNT"), "2");
        assert_eq!(vars.text("GIT_CONFIG_KEY_0"), HELPER_KEY);
        assert_eq!(vars.text("GIT_CONFIG_VALUE_0"), "");
        assert_eq!(vars.text("GIT_CONFIG_KEY_1"), HELPER_KEY);
        assert_eq!(
            vars.text("GIT_CONFIG_VALUE_1"),
            "!/h/bin/tehasbot git-credential"
        );
        assert!(act_as_the_app(&mut vars, "bash", &lib).is_ok());
        assert_eq!(vars.text("PATH"), "/usr/bin:/bin", "nothing goes on PATH");
    }

    #[test]
    fn an_instance_setting_is_named_when_it_is_unset_or_invalid() {
        let mut vars = Vars::new([]);
        assert_eq!(
            missing_setting(&vars).unwrap(),
            "TEHAS_REPO is not set (see ?/instance.env)"
        );
        vars.set("TEHAS_INSTANCE_DIR", "/i");
        vars.set("TEHAS_REPO", "   ");
        assert_eq!(
            missing_setting(&vars).unwrap(),
            "TEHAS_REPO is not set (see /i/instance.env)"
        );
        vars.set("TEHAS_REPO", "not a repo");
        assert_eq!(
            missing_setting(&vars).unwrap(),
            "TEHAS_REPO is not valid: expected owner/name (see /i/instance.env)"
        );
        vars.set("TEHAS_REPO", "acme/widget");
        vars.set("TEHAS_ALLOWED_LABELERS", "alice");
        vars.set("PI_ENSEMBLE_SUBAGENT_MODEL", "m");
        vars.set("PI_ENSEMBLE_SUBAGENT_PROVIDER", "p");
        assert_eq!(missing_setting(&vars), None);
        vars.set("PI_RUKAS_FOLLOW", "release");
        assert!(missing_setting(&vars)
            .unwrap()
            .starts_with("PI_RUKAS_FOLLOW=release follows "));
        vars.set("PI_RUKAS_FOLLOW", "release:2");
        assert_eq!(missing_setting(&vars), None);
    }

    /// A home with the store where install.sh puts it and a database of
    /// its own, as `store init` lays it: the half `record_id` reads. The
    /// store runs in this process, as it does for every unit.
    fn store_home(name: &str) -> tehas_core::testdir::TestDir {
        let home = scratch(name);
        fs::create_dir_all(home.join("libexec")).unwrap();
        tehas_core::testing::write_exe(crate::store::program(&home), "#!/bin/sh\nexit 1\n")
            .unwrap();
        let made = ::store::call(
            &home,
            &[
                "init",
                "--version",
                "v0.0.0",
                "--commit",
                "0123456789abcdef0123456789abcdef01234567",
                "--instance",
                "instance",
                "--repo",
                "acme/widget",
            ],
            &mut std::io::empty(),
        );
        assert!(made.is_ok(), "{made:?}");
        home
    }

    /// The id on record, read through the store's own verb.
    fn shown_id(home: &Path) -> Option<String> {
        ::store::call(home, &["project-pin", "--show"], &mut std::io::empty())
            .ok()
            .and_then(|line| serde_json::from_str::<Value>(&line).ok())
            .and_then(|v| v["id"].as_str().map(str::to_string))
    }

    /// The record half of a setup run, the whole of what `tehas setup`
    /// does with the id GitHub answered: the first run records it, a run
    /// again keeps an id that stands, and the two sentences the run tells
    /// name which of the two happened (#3437).
    #[test]
    fn a_first_run_records_the_id_and_a_run_again_keeps_it() {
        let home = store_home("pin-again");
        assert!(
            matches!(record_id(&home, "acme/widget", "123456"), Ok(true)),
            "the first run records"
        );
        assert_eq!(shown_id(&home).as_deref(), Some("123456"));
        assert_eq!(
            record_words("acme/widget", "123456", true),
            "the id of acme/widget is on record: 123456"
        );
        assert!(
            matches!(record_id(&home, "acme/widget", "123456"), Ok(false)),
            "a setup that runs again changes nothing"
        );
        assert_eq!(shown_id(&home).as_deref(), Some("123456"));
        assert_eq!(
            record_words("acme/widget", "123456", false),
            "the id of acme/widget on record is its id: 123456"
        );
    }

    /// The whole of what a run does with the id at its end, driven through
    /// the function the run ends with: the id GitHub answered for the
    /// repository is the id the store shows afterwards (#3437). Dropping
    /// the record from the finish, or recording another field than the
    /// repository's id, fails this law.
    #[test]
    fn the_finish_of_a_run_leaves_the_answered_id_on_record() {
        let home = store_home("pin-finish");
        let mut vars = Vars::new([]);
        vars.set("TEHAS_REPO", "acme/widget");
        let done = Written {
            build: false,
            bot: ("acme-factory[bot]".into(), "42".into()),
            repo_id: "123456".into(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        let home_path = home.path().to_str().unwrap().to_string();
        assert!(
            matches!(
                the_finish(
                    &vars,
                    &done,
                    &home_path,
                    false,
                    &mut || panic!("the direct finish asks no mint"),
                    &mut |_| panic!("the direct finish asks GitHub nothing"),
                ),
                Ok(())
            ),
            "the finish ends the run"
        );
        assert_eq!(
            shown_id(&home).as_deref(),
            Some("123456"),
            "the answered id is the id on record"
        );
    }

    #[test]
    fn a_different_id_stops_the_run_naming_both_ids_and_the_record_stands() {
        let home = store_home("pin-differs");
        assert!(matches!(
            record_id(&home, "acme/widget", "123456"),
            Ok(true)
        ));
        let words = match record_id(&home, "acme/widget", "999") {
            Err(Die(words)) => words,
            _ => panic!("another id must stop the run, not stand"),
        };
        assert!(
            words.contains("999") && words.contains("123456"),
            "both ids in the words: {words}"
        );
        assert!(!words.contains("ghs_"), "no token in the words: {words}");
        assert_eq!(
            shown_id(&home).as_deref(),
            Some("123456"),
            "the record stands"
        );
    }

    #[test]
    fn the_refusal_leaves_the_recorded_id_unnamed_when_its_read_fails() {
        let home = store_home("pin-unreadable");
        assert!(matches!(
            record_id(&home, "acme/widget", "123456"),
            Ok(true)
        ));
        // The record refuses the answered id and its own show read
        // answers nothing: the words leave the recorded id unnamed, so
        // no frame stands around a blank id.
        let file = home.join("answers");
        fs::write(
            &file,
            "project-pin 999|1|store: project-pin: the project reached is not the one setup recorded\n\
             project-pin --show|1|store: timeout: the store did not answer\n",
        )
        .unwrap();
        crate::store::testing::plant(&home, &file);
        let words = match record_id(&home, "acme/widget", "999") {
            Err(Die(words)) => words,
            _ => panic!("another id must stop the run, not stand"),
        };
        assert!(
            words.contains("999"),
            "the answered id in the words: {words}"
        );
        assert!(
            !words.contains("123456"),
            "the unread id stays unnamed: {words}"
        );
        assert!(
            words.contains("could not read"),
            "the words tell the read failed: {words}"
        );
        assert!(!words.contains("  "), "no frame around a blank id: {words}");
    }

    #[test]
    fn a_provider_is_added_with_its_four_keys() {
        let m = with_provider(json!({}), "main", "http://e/v1", "unused", "m1");
        assert_eq!(
            m,
            json!({"providers": {"main": {"api": "openai-completions", "baseUrl": "http://e/v1", "apiKey": "unused", "models": [{"id": "m1"}]}}})
        );
        assert_eq!(
            with_provider(m.clone(), "main", "http://e/v1", "unused", "m1"),
            m
        );
    }

    const PIN_A: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    const PIN_B: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";
    const UP_URL: &str = "https://adapter.example.org:8443";
    const UP_CERT: &str = "/etc/tehas/upstream/tehas/adapter.crt";
    const UP_KEY: &str = "/etc/tehas/upstream/tehas/adapter.key";

    /// The upstream's four options with given values.
    fn upstream_args<'a>(url: &'a str, spki: &'a str, cert: &'a str, key: &'a str) -> Vec<&'a str> {
        vec![
            "--upstream",
            url,
            "--upstream-spki",
            spki,
            "--upstream-cert",
            cert,
            "--upstream-cert-key",
            key,
        ]
    }

    /// The last line but one of the root step, from the lines this run writes
    /// in instance.env, which the steps load before the step is said.
    fn printed_run(g: &Given) -> String {
        let lines = upstream_writes(g);
        let step = root::plugins(Path::new("/nonexistent"), "boss", &|name| match name {
            "TEHAS_REPO" => "acme/widget".to_string(),
            _ => lines
                .iter()
                .find(|(k, _, _)| *k == name)
                .map(|(_, v, _)| v.clone())
                .unwrap_or_default(),
        });
        let line = step.lines().rev().nth(1).unwrap_or(&step);
        line.split(" && ").last().unwrap_or(line).to_string()
    }

    /// The printed run with its options. The bare command when none: no
    /// trailing space either.
    fn expected_run(opts: &str) -> String {
        let opts = if opts.is_empty() {
            String::new()
        } else {
            format!(" {opts}")
        };
        format!("sudo /opt/tehas/bootstrap.sh plugins boss --repo acme/widget{opts}")
    }

    /// The home a law that never reaches the app's files gives `files_in`:
    /// a path that is not there, so meeting it is impossible.
    fn no_home() -> PathBuf {
        PathBuf::from("/nonexistent/home")
    }

    /// A model endpoint that answers nothing: no host holds the port, so
    /// the list of models is refused at once and no name is asked of the
    /// machine's resolver.
    const SILENT: &str = "http://127.0.0.1:1/v1";

    /// The run of `files_in` every law drives: the law's own home, and
    /// `is_tty` false, so no law reaches `ask` and none reads the process's
    /// environment.
    fn files_law(dir: &Path, args: &[String], home: &Path) -> Result<Written, Fail> {
        files_law_on(dir, args, home, &loader())
    }

    /// [`files_law`] on a load of the law's own.
    fn files_law_on(
        dir: &Path,
        args: &[String],
        home: &Path,
        loader: &Loader<'_>,
    ) -> Result<Written, Fail> {
        said_reset();
        files_in(
            &at(dir),
            args,
            &tehas_core::plugin::unit::Bootstrap {
                home,
                tehas_home: &home.join("tehas"),
                etc: Path::new("/nonexistent/etc"),
            },
            false,
            Path::new("/nonexistent/libexec/tehas-adapter"),
            loader,
            &|_, _, _, _| panic!("no App ask opens a child in this law"),
        )
    }

    /// One `files` in a child of this test binary with the law's
    /// `TEHAS_HOME` standing in the child's environment and the child's
    /// current directory at `cwd`: the run reads the name from the
    /// process, as on a host, so the law can plant the empty and the
    /// relative value no in-process law may set. `person_home` is the
    /// child's `HOME`, for a law that plants an empty one.
    fn files_home_child(
        d: &tehas_core::testdir::TestDir,
        cwd: &tehas_core::testdir::TestDir,
        tehas_home: &std::ffi::OsStr,
        person_home: Option<&std::ffi::OsStr>,
        args: &[String],
    ) -> (i32, String) {
        let mut run = std::process::Command::new(std::env::current_exe().unwrap());
        run.args([
            "--exact",
            "setup::tests::the_files_home_child",
            "--nocapture",
        ])
        .env("TEHAS_FILES_HOME_CHILD", "1")
        .env("TEHAS_FILES_LAW_DIR", d.path())
        .env("TEHAS_FILES_LAW_ARGS", args.join("\u{1f}"))
        .env("TEHAS_INSTANCE_DIR", d.path())
        .env("TEHAS_HOME", tehas_home)
        .env("PATH", "/usr/bin:/bin")
        .current_dir(cwd.path())
        .stdin(std::process::Stdio::null());
        match person_home {
            Some(home) => run.env("HOME", home),
            None => run.env("HOME", d.path()),
        };
        let out = run.output().expect("the child runs");
        let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
        said.push_str(&String::from_utf8_lossy(&out.stderr));
        (out.status.code().unwrap_or(-1), said)
    }

    /// One `files` in a child of this test binary, at the environment
    /// the driver planted. The marker holds it on; without it the child
    /// test is nothing.
    #[test]
    fn the_files_home_child() {
        if std::env::var("TEHAS_FILES_HOME_CHILD").is_err() {
            return;
        }
        let dir = std::env::var("TEHAS_FILES_LAW_DIR").expect("the law's instance dir");
        let args: Vec<String> = std::env::var("TEHAS_FILES_LAW_ARGS")
            .expect("the law's args")
            .split('\u{1f}')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let rc = match files(
            &Folder::instance(&dir),
            &args,
            // No adapter program there, and this checkout's install.sh beside it.
            Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../libexec/no-adapter"
            )),
            "bash",
        ) {
            Ok(_) => 0,
            Err(Stop(s)) => s,
            Err(Die(_)) => 1,
            Err(Bad(_)) => 2,
            Err(Fail::Usage) => 64,
        };
        std::process::exit(rc as i32);
    }

    /// Start the record of what the run says: the laws ask for the lines
    /// the run itself said, not what a helper returns.
    fn said_reset() {
        SAID.with(|said| said.borrow_mut().clear());
    }

    /// Every line say and tell printed since the reset, in order.
    fn said_lines() -> Vec<String> {
        SAID.with(|said| said.borrow().clone())
    }

    #[test]
    fn the_run_takes_the_home_it_is_given_for_the_app_s_files() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = scratch("given-home");
        // A key of another app planted where the run is told to look. An
        // instance that names no app must stop naming that key: a run that
        // read the process's HOME instead would find no key there and go
        // on to ask GitHub for the model list.
        let config = d.join(".config/tehas");
        fs::create_dir_all(&config).unwrap();
        let planted = config.join("adapter-app.pem");
        fs::write(&planted, "someone else's key").unwrap();
        let args = a(&[
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            "http://e/v1",
        ]);
        match files_law(d.path(), &args, d.path()) {
            Err(Bad(m))
                if m.contains(&planted.display().to_string()) && m.contains("names no app") => {}
            Err(Bad(m)) => panic!("the run must stop at the planted key, not elsewhere: {m}"),
            _ => panic!("the planted key must stop the run with 78"),
        }
    }

    /// A home as 2.1 left it, with `lines` in its instance.env and its key at
    /// `key`, run again with nothing about the app but `more`. The adapter
    /// host's program is missing on purpose: a run that takes the app ends at
    /// that program's words, before it asks GitHub or writes anything.
    fn again_on_2_1(name: &str, lines: &[&str], key: &str, more: &[&str]) -> (String, Vec<String>) {
        again_with(name, lines, key, more, &[])
    }

    /// [`again_on_2_1`] with names `left` in the shell that runs setup.
    fn again_with(
        name: &str,
        lines: &[&str],
        key: &str,
        more: &[&str],
        left: &[(&str, &str)],
    ) -> (String, Vec<String>) {
        let d = scratch(name);
        let place = d.path().to_str().unwrap().to_string();
        let file = d.join(key);
        fs::create_dir_all(d.join(".config/tehas")).unwrap();
        fs::write(&file, "k").unwrap();
        let text = lines.join("\n").replace("@", &place) + "\n";
        fs::write(d.join("instance.env"), &text).unwrap();
        let endpoint = models_endpoint();
        let args: Vec<String> = ["--repo", "a/b", "--labelers", "alice", "--endpoint"]
            .into_iter()
            .chain([endpoint.as_str()])
            .chain(more.iter().copied())
            .map(|arg| arg.replace('@', &place))
            .collect();
        let left: Vec<(&str, String)> = left
            .iter()
            .map(|(k, v)| (*k, v.replace('@', &place)))
            .collect();
        let left: Vec<(&str, &str)> = left.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let Err(Bad(end)) = files_law_on(d.path(), &args, d.path(), &loader_with(&left)) else {
            panic!("{name}: the run ends with 78, at the app or at the missing program");
        };
        // Nothing is renamed and no line is added.
        assert_eq!(fs::read_to_string(d.join("instance.env")).unwrap(), text);
        assert_eq!(fs::read_to_string(&file).unwrap(), "k");
        (end.replace(&place, "@"), said_lines())
    }

    const PAST_THE_APP: &str = "no adapter host stands for this instance";

    fn notice(old: &str) -> String {
        tehas_core::carry::carried(old).unwrap().notice()
    }

    #[test]
    fn a_second_run_on_a_home_of_2_1_finds_its_app_and_its_key() {
        let (id, key) = ("TEHAS_GITHUB_APP_ID", "TEHAS_GITHUB_APP_KEY");
        let line = format!("{key}=@/elsewhere.pem");
        let id_line = format!("{id}=7");
        for (name, lines, file, named) in [
            (
                "old-file",
                vec![id_line.as_str()],
                ".config/tehas/github-app.pem",
                vec![id],
            ),
            (
                "old-key",
                vec![&id_line, &line],
                "elsewhere.pem",
                vec![id, key],
            ),
            (
                "new-key",
                vec![
                    "TEHAS_ADAPTER_APP_ID=7",
                    "TEHAS_ADAPTER_APP_KEY=@/elsewhere.pem",
                ],
                "elsewhere.pem",
                vec![],
            ),
        ] {
            let (end, said) = again_on_2_1(name, &lines, file, &["--new-app"]);
            assert!(end.contains(PAST_THE_APP), "{name}: {end}");
            for old in [id, key] {
                let count = said.iter().filter(|l| **l == notice(old)).count();
                assert_eq!(count, usize::from(named.contains(&old)), "{name}: {said:?}");
            }
            assert!(
                said.iter()
                    .any(|l| l.contains("names the app 7 and its key is at")),
                "{name}: {said:?}"
            );
        }
    }

    #[test]
    fn a_second_run_takes_the_id_the_load_takes_where_the_two_names_differ() {
        let lines = ["TEHAS_GITHUB_APP_ID=7", "TEHAS_ADAPTER_APP_ID=8"];
        let (end, said) = again_on_2_1(
            "two-ids",
            &lines,
            ".config/tehas/adapter-app.pem",
            &["--new-app"],
        );
        assert!(end.contains(PAST_THE_APP), "{end}");
        assert!(
            said.iter().any(|l| l.contains("names the app 8 ")),
            "{said:?}"
        );
        assert!(
            said.iter().any(|l| l.starts_with(
                "TEHAS_GITHUB_APP_ID and TEHAS_ADAPTER_APP_ID are both set and differ: TEHAS_ADAPTER_APP_ID is used;"
            )),
            "{said:?}"
        );
    }

    #[test]
    fn a_home_that_names_no_app_under_either_name_still_ends_with_78() {
        let key = ".config/tehas/github-app.pem";
        let (end, _) = again_on_2_1("no-id", &["TEHAS_REPO=a/b"], key, &[]);
        assert!(end.contains("instance.env names no app"), "{end}");
        let (end, _) = again_on_2_1("no-app", &["TEHAS_REPO=a/b"], "other.pem", &[]);
        assert!(end.contains("no adapter's app: give --new-app"), "{end}");
        // An ID whose key is nowhere is said with the place that was read.
        let lines = ["TEHAS_GITHUB_APP_ID=7", "TEHAS_GITHUB_APP_KEY=@/gone.pem"];
        let (end, _) = again_on_2_1("no-key", &lines, key, &[]);
        assert!(
            end.contains("names the app 7, and its key is not at @/gone.pem"),
            "{end}"
        );
    }

    #[test]
    fn another_app_than_the_one_under_the_old_name_is_refused_by_that_name() {
        let (end, said) = again_on_2_1(
            "other-id",
            &["TEHAS_GITHUB_APP_ID=7"],
            ".config/tehas/github-app.pem",
            &[
                "--app-id",
                "9",
                "--app-key-file",
                "@/.config/tehas/github-app.pem",
            ],
        );
        assert!(end.contains("--force"), "{end}");
        assert!(
            said.iter()
                .any(|l| l.contains("differs from what is there: TEHAS_GITHUB_APP_ID in ")),
            "{said:?}"
        );
    }

    /// The load runs instance.env in a shell, so a path is what a shell
    /// leaves of it: `~`, quotes and a comment behind the value.
    #[test]
    fn the_app_s_lines_are_taken_as_the_load_takes_them() {
        let id = "TEHAS_ADAPTER_APP_ID=7";
        for (name, lines) in [
            ("tilde", [id, "TEHAS_ADAPTER_APP_KEY=~/elsewhere.pem"]),
            ("old-tilde", [id, "TEHAS_GITHUB_APP_KEY=~/elsewhere.pem"]),
            (
                "comment",
                [id, "TEHAS_ADAPTER_APP_KEY=@/elsewhere.pem # ours"],
            ),
            ("double", [id, "TEHAS_ADAPTER_APP_KEY=\"@/elsewhere.pem\""]),
            (
                "single",
                [id, "TEHAS_ADAPTER_APP_KEY='@/elsewhere.pem' # ours"],
            ),
            (
                "id-comment",
                [
                    "TEHAS_ADAPTER_APP_ID=7 # ours",
                    "TEHAS_ADAPTER_APP_KEY=@/elsewhere.pem",
                ],
            ),
        ] {
            let (end, said) = again_on_2_1(name, &lines, "elsewhere.pem", &["--new-app"]);
            assert!(end.contains(PAST_THE_APP), "{name}: {end}");
            let found = "names the app 7 and its key is at ";
            assert!(
                said.iter()
                    .any(|l| l.contains(found) && l.contains("/elsewhere.pem: ")),
                "{name}: {said:?}"
            );
            // The same app given again is no other app.
            let given = ["--app-id", "7", "--app-key-file", "@/elsewhere.pem"];
            let (end, said) = again_on_2_1(name, &lines, "elsewhere.pem", &given);
            assert!(end.contains(PAST_THE_APP), "{name}: {end} {said:?}");
        }
        // In quotes a `~` is no home, for the load too. No key can be put at
        // such a path, so the run says so and does not ask for one.
        let lines = [id, "TEHAS_ADAPTER_APP_KEY=\"~/elsewhere.pem\""];
        let (end, _) = again_on_2_1("quoted-tilde", &lines, "elsewhere.pem", &[]);
        assert!(
            end.contains("TEHAS_ADAPTER_APP_KEY is not an absolute path"),
            "{end}"
        );
    }

    /// The load never reads the old line where the new name has one.
    #[test]
    fn an_old_line_the_new_name_overrides_does_not_stop_the_run() {
        let lines = [
            "TEHAS_ADAPTER_APP_ID=7",
            "TEHAS_ADAPTER_APP_KEY=@/elsewhere.pem",
            "TEHAS_GITHUB_APP_ID=$OLD_ID",
            "TEHAS_GITHUB_APP_KEY=$HOME/old.pem",
        ];
        let (end, _) = again_on_2_1("overridden", &lines, "elsewhere.pem", &["--new-app"]);
        assert!(end.contains(PAST_THE_APP), "{end}");
    }

    /// The new app's key goes to the config folder, so a line that names
    /// another file would leave the factory without it.
    #[test]
    fn a_new_app_beside_a_line_that_names_a_missing_key_is_refused_first() {
        for key in ["TEHAS_ADAPTER_APP_KEY", "TEHAS_GITHUB_APP_KEY"] {
            let line = format!("{key}=@/gone.pem");
            let (end, _) = again_on_2_1("new-app-gone", &[&line], "other.pem", &["--new-app"]);
            assert!(
                end.contains("@/gone.pem") && end.contains("no app was made"),
                "{end}"
            );
        }
        let line = "TEHAS_ADAPTER_APP_KEY=@/.config/tehas/adapter-app.pem";
        let (end, _) = again_on_2_1("new-app-there", &[line], "other.pem", &["--new-app"]);
        assert!(end.contains(PAST_THE_APP), "{end}");
    }

    /// Lines that set the key's path where a search of the text for a line of
    /// its own finds none, or finds another. `@` is the home.
    const PATH_LINES: [&str; 12] = [
        "export\tTEHAS_ADAPTER_APP_KEY=@/far.pem",
        "export X=1 TEHAS_ADAPTER_APP_KEY=@/far.pem",
        "X=1; TEHAS_ADAPTER_APP_KEY=@/far.pem",
        ". @/other.env",
        "declare -x TEHAS_ADAPTER_APP_KEY=@/far.pem",
        "[ -d / ] && TEHAS_ADAPTER_APP_KEY=@/far.pem",
        "TEHAS_GITHUB_APP_KEY=@/old.pem\nexport\tTEHAS_ADAPTER_APP_KEY=@/far.pem",
        "export\tTEHAS_GITHUB_APP_KEY=@/far.pem",
        "TEHAS_ADAPTER_APP_KEY=@/old.pem\nX=1; TEHAS_ADAPTER_APP_KEY=@/far.pem",
        "TEHAS_ADAPTER_APP_KEY=@/far.pem\nunset TEHAS_ADAPTER_APP_KEY",
        "if false; then\nTEHAS_ADAPTER_APP_KEY=@/far.pem\nfi",
        "TEHAS_ADAPTER_APP_KEY=~/far.pem # ours",
    ];

    /// Setup's path of the key held to the load's own, asked of the load.
    #[test]
    fn the_key_s_path_is_the_one_the_load_answers_whatever_line_gives_it() {
        let d = scratch("path-of-the-load");
        let place = d.path().to_str().unwrap().to_string();
        let inst = d.join("instance.env");
        fs::write(
            d.join("other.env"),
            format!("TEHAS_ADAPTER_APP_KEY={place}/far.pem\n"),
        )
        .unwrap();
        let mut far = 0;
        for line in PATH_LINES {
            let text = format!("export\tTEHAS_ADAPTER_APP_ID=7\n{line}\n").replace('@', &place);
            fs::write(&inst, text).unwrap();
            let kept = app_in(&inst, false, d.path(), &loader()).ok().unwrap();
            let mut vars = loader().given;
            vars.set("HOME", place.as_str());
            vars.set("TEHAS_INSTANCE_DIR", place.as_str());
            settings::load_keeping_warnings(&mut vars, "1000", "bash", &mut Vec::new()).unwrap();
            let read = vars.text("TEHAS_ADAPTER_APP_KEY");
            let ours = kept.key.map(|key| key.display().to_string());
            assert_eq!(ours.unwrap_or_default(), read, "{line:?}");
            assert_eq!(kept.id, vars.text("TEHAS_ADAPTER_APP_ID"), "{line:?}");
            far += usize::from(read == format!("{place}/far.pem"));
        }
        assert_eq!(far, PATH_LINES.len() - 2, "the unset and the untaken line");
    }

    /// A new app's key would go where the load does not look, and a given one
    /// over a key the run did not say it found.
    #[test]
    fn a_path_no_line_of_its_own_gives_stops_a_new_app_and_shows_the_old_key() {
        for line in PATH_LINES.iter().filter(|l| !l.contains("other.env")) {
            if line.contains("unset") || line.contains("false") {
                continue;
            }
            let (end, _) = again_on_2_1("odd-new", &[line], "other.pem", &["--new-app"]);
            assert!(
                end.contains("@/far.pem") && end.contains("no app was made"),
                "{line:?}: {end}"
            );
            let given = ["--app-id", "7", "--app-key-file", "@/instance.env"];
            let (end, said) = again_on_2_1("odd-given", &[line], "far.pem", &given);
            assert!(end.contains("--force"), "{line:?}: {end}");
            assert!(
                said.iter()
                    .any(|l| l.contains("the app's key in ") && l.ends_with("/far.pem")),
                "{line:?}: {said:?}"
            );
        }
    }

    /// The load of the steps takes a path left in the shell where the file
    /// sets none, so a run that would part from it stops first.
    #[test]
    fn a_key_path_left_in_the_shell_stops_the_run_before_an_app_is_made() {
        let new = "TEHAS_ADAPTER_APP_KEY";
        let old = "TEHAS_GITHUB_APP_KEY";
        let old_line = format!("{old}=@/file.pem");
        let new_line = format!("{new}=@/file.pem");
        let id = "TEHAS_ADAPTER_APP_ID=7";
        for (lines, left, more) in [
            (vec![], new, vec!["--new-app"]),
            (vec![], old, vec!["--new-app"]),
            (vec![id, old_line.as_str()], new, vec![]),
            (
                vec![],
                new,
                vec!["--app-id", "7", "--app-key-file", "@/file.pem"],
            ),
        ] {
            let left_there = [(left, "@/left.pem")];
            let (end, _) = again_with("left", &lines, "file.pem", &more, &left_there);
            for word in [&format!("unset {left}"), "@/left.pem", "no app was made"] {
                assert!(end.contains(word), "{lines:?} {left} {more:?}: {end}");
            }
        }
        // The ID the same: the new name in the shell wins over the old line.
        let lines = ["TEHAS_GITHUB_APP_ID=7", new_line.as_str()];
        let left_there = [("TEHAS_ADAPTER_APP_ID", "8")];
        let (end, _) = again_with("left-id", &lines, "file.pem", &[], &left_there);
        assert!(end.contains("unset TEHAS_ADAPTER_APP_ID"), "{end}");
        // A line of the file wins over the shell, and the same path is no matter.
        for (line, left, value) in [
            (&new_line, new, "@/left.pem"),
            (&new_line, old, "@/left.pem"),
            (&old_line, old, "@/left.pem"),
            (&old_line, new, "@/file.pem"),
        ] {
            let (end, _) = again_with("left-same", &[id, line], "file.pem", &[], &[(left, value)]);
            assert!(end.contains(PAST_THE_APP), "{line} {left}={value}: {end}");
        }
        let own = [(new, "@/.config/tehas/adapter-app.pem")];
        let (end, _) = again_with("left-own", &[], "file.pem", &["--new-app"], &own);
        assert!(end.contains(PAST_THE_APP), "{end}");
    }

    /// The load runs in many folders: a file that stands under this one is no
    /// place the factory finds.
    #[test]
    fn a_relative_key_path_is_refused_though_a_file_stands_there() {
        assert!(Path::new("Cargo.toml").exists());
        let line = "TEHAS_ADAPTER_APP_KEY=Cargo.toml";
        let given = ["--app-id", "7", "--app-key-file", "@/k.pem"];
        let (end, _) = again_on_2_1("relative", &[line], "k.pem", &given);
        assert!(end.contains("is not an absolute path"), "{end}");
    }

    #[test]
    fn a_key_that_is_no_regular_file_is_refused_at_once() {
        let d = scratch("fifo");
        let place = d.path().to_path_buf();
        fs::create_dir_all(place.join(".config/tehas")).unwrap();
        let fifo = place.join("fifo");
        let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(made.success());
        fs::write(place.join("k.pem"), "k").unwrap();
        let named = format!("TEHAS_ADAPTER_APP_KEY={}\n", fifo.display());
        for (text, given) in [("", "fifo"), (named.as_str(), "k.pem"), ("", ".config")] {
            fs::write(place.join("instance.env"), text).unwrap();
            let args: Vec<String> = [
                "--repo",
                "a/b",
                "--labelers",
                "alice",
                "--endpoint",
                SILENT,
                "--app-id",
                "7",
                "--app-key-file",
                place.join(given).to_str().unwrap(),
            ]
            .map(str::to_string)
            .to_vec();
            let (tell, told) = std::sync::mpsc::channel();
            let home = place.clone();
            std::thread::spawn(move || {
                let end = match files_law(&home, &args, &home) {
                    Err(Bad(why)) => why,
                    _ => "the run did not end with 78".to_string(),
                };
                let _ = tell.send(end);
            });
            let end = told
                .recv_timeout(std::time::Duration::from_secs(20))
                .unwrap_or_else(|_| "the run waits for a writer of the FIFO".to_string());
            assert!(
                end.contains("not a regular file"),
                "{text:?} {given}: {end}"
            );
        }
    }

    /// The old key stands, whole and with its mode, at the moment the new one
    /// is put in its place, and after a rename that failed.
    #[test]
    fn a_rename_that_fails_leaves_the_old_key_whole_and_nothing_else() {
        let d = scratch("install-rename");
        let (to, from) = (d.join("a.pem"), d.join("given"));
        fs::write(&to, "old").unwrap();
        fs::set_permissions(&to, fs::Permissions::from_mode(0o640)).unwrap();
        fs::write(&from, "new").unwrap();
        let old_stands = |when: &str| {
            assert_eq!(
                fs::read_to_string(&to).ok().as_deref(),
                Some("old"),
                "{when}"
            );
            let mode = fs::metadata(&to).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o640, "{when}");
        };
        let done = install_key_by(&from, &to, &|tmp, _| {
            old_stands("before the rename");
            assert_eq!(fs::read_to_string(tmp).unwrap(), "new");
            Err(io::Error::other("no rename"))
        });
        assert!(done.is_err());
        old_stands("after the rename failed");
        assert_eq!(names_in(d.path()), ["a.pem", "given"]);
        // The system's own refusal: a folder stands where the key would go.
        let folder = d.join("folder.pem");
        fs::create_dir(&folder).unwrap();
        assert!(install_key(&from, &folder).is_err());
        assert_eq!(names_in(d.path()), ["a.pem", "folder.pem", "given"]);
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_given_key_beside_the_old_one_is_installed_and_never_lost() {
        for old in [None, Some("old")] {
            let d = scratch("install-beside");
            let (to, from) = (d.join("a.pem"), d.join("a.pem.new"));
            fs::write(&from, "new").unwrap();
            if let Some(old) = old {
                fs::write(&to, old).unwrap();
            }
            install_key(&from, &to).unwrap();
            assert_eq!(fs::read_to_string(&to).unwrap(), "new", "{old:?}");
            assert_eq!(fs::read_to_string(&from).unwrap(), "new", "{old:?}");
            assert_eq!(
                fs::metadata(&to).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(names_in(d.path()), ["a.pem", "a.pem.new"]);
        }
        let d = scratch("install-itself");
        let to = d.join("a.pem");
        fs::write(&to, "k").unwrap();
        install_key(&to, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "k");
        assert_eq!(names_in(d.path()), ["a.pem"]);
    }

    #[test]
    fn a_key_that_cannot_be_installed_takes_nothing_away() {
        let d = scratch("install-none");
        let (to, from) = (d.join("a.pem"), d.join("given.pem"));
        fs::write(&to, "old").unwrap();
        fs::write(d.join("a.pem.new"), "someone's").unwrap();
        // Empty, then not there at all.
        fs::write(&from, "").unwrap();
        for _ in 0..2 {
            assert!(install_key(&from, &to).is_err());
            assert_eq!(fs::read_to_string(&to).unwrap(), "old");
            assert_eq!(
                fs::read_to_string(d.join("a.pem.new")).unwrap(),
                "someone's"
            );
            let _ = fs::remove_file(&from);
        }
        assert_eq!(names_in(d.path()), ["a.pem", "a.pem.new"]);
        // A folder reached through a link takes a key as before.
        let link = d.join("link");
        fs::create_dir(d.join("real")).unwrap();
        std::os::unix::fs::symlink(d.join("real"), &link).unwrap();
        install_key(&to, &link.join("k.pem")).unwrap();
        assert_eq!(names_in(&d.join("real")), ["k.pem"]);
    }

    /// The line a changed ID goes into, and a key's path only a shell knows.
    #[test]
    fn the_app_an_instance_names_is_read_with_the_line_it_stands_on() {
        let (old, new) = ("TEHAS_GITHUB_APP_ID", "TEHAS_ADAPTER_APP_ID");
        let d = scratch("kept-app");
        let inst = d.join("instance.env");
        for (text, id, name) in [
            ("", "", new),
            ("TEHAS_GITHUB_APP_ID=7\n", "7", old),
            ("export TEHAS_GITHUB_APP_ID='7'\n", "7", old),
            ("TEHAS_ADAPTER_APP_ID=8\n", "8", new),
            ("TEHAS_ADAPTER_APP_ID=8\nTEHAS_GITHUB_APP_ID=7\n", "8", new),
            ("# TEHAS_GITHUB_APP_ID=7\n", "", new),
            ("TEHAS_GITHUB_APP_ID=\n", "", new),
        ] {
            fs::write(&inst, text).unwrap();
            let kept = app_in(&inst, false, d.path(), &loader()).ok().unwrap();
            assert_eq!((kept.id.as_str(), kept.name), (id, name), "{text:?}");
            assert_eq!(kept.key, None, "{text:?}");
        }
        fs::write(
            &inst,
            "TEHAS_GITHUB_APP_ID=7\nTEHAS_GITHUB_APP_KEY=$HOME/k\n",
        )
        .unwrap();
        let Err(Bad(why)) = app_in(&inst, false, d.path(), &loader()) else {
            panic!("a path only a shell can tell stops the run");
        };
        assert!(why.contains("TEHAS_GITHUB_APP_KEY holds a $"), "{why}");
        let kept = app_in(&inst, true, d.path(), &loader()).ok().unwrap();
        assert_eq!((kept.id.as_str(), kept.key), ("7", None));
    }

    #[test]
    fn the_upstream_options_take_their_values_into_the_run() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let g = parse(&a(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY)))
            .ok()
            .unwrap();
        assert_eq!(g.upstream, UP_URL);
        assert_eq!(
            g.upstream_spki, pins,
            "the two pins stay one argument with one space"
        );
        assert_eq!(g.upstream_cert, UP_CERT);
        assert_eq!(g.upstream_cert_key, UP_KEY);
        for alone in [
            "--upstream",
            "--upstream-spki",
            "--upstream-cert",
            "--upstream-cert-key",
        ] {
            assert!(
                matches!(parse(&a(&["--repo", "a/b", alone])), Err(Fail::Usage)),
                "{alone} with no value is usage"
            );
        }
    }

    #[test]
    fn an_upstream_given_with_an_empty_value_is_64_naming_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            matches!(parse(&a(&["--upstream", ""])), Err(Fail::Usage)),
            "--upstream given an empty value is usage, not no upstream"
        );
        assert_eq!(
            empty_upstream_words("--upstream"),
            "--upstream takes a value, not an empty one"
        );
    }

    #[test]
    fn an_upstream_spki_given_with_an_empty_value_is_64_naming_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            matches!(parse(&a(&["--upstream-spki", ""])), Err(Fail::Usage)),
            "--upstream-spki given an empty value is usage, not no pins"
        );
        assert_eq!(
            empty_upstream_words("--upstream-spki"),
            "--upstream-spki takes a value, not an empty one"
        );
    }

    #[test]
    fn an_upstream_cert_given_with_an_empty_value_is_64_naming_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            matches!(parse(&a(&["--upstream-cert", ""])), Err(Fail::Usage)),
            "--upstream-cert given an empty value is usage, not no certificate"
        );
        assert_eq!(
            empty_upstream_words("--upstream-cert"),
            "--upstream-cert takes a value, not an empty one"
        );
    }

    #[test]
    fn an_upstream_cert_key_given_with_an_empty_value_is_64_naming_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            matches!(parse(&a(&["--upstream-cert-key", ""])), Err(Fail::Usage)),
            "--upstream-cert-key given an empty value is usage, not no key"
        );
        assert_eq!(
            empty_upstream_words("--upstream-cert-key"),
            "--upstream-cert-key takes a value, not an empty one"
        );
    }

    #[test]
    fn the_upstream_options_go_together_as_bootstrap_holds_them() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let none = Path::new("/nonexistent/instance");
        let pins = format!("{PIN_A} {PIN_B}");
        let full = upstream_args(UP_URL, &pins, UP_CERT, UP_KEY);
        // An address without any one of the other three is usage.
        for cut in [2, 4, 6] {
            let mut args = full.clone();
            args.drain(cut..cut + 2);
            assert!(
                matches!(files_law(none, &a(&args), &no_home()), Err(Fail::Usage)),
                "{args:?}"
            );
        }
        // None of the three goes without --upstream.
        let three: Vec<Vec<&str>> = vec![
            vec!["--upstream-spki", &pins],
            vec!["--upstream-cert", UP_CERT],
            vec!["--upstream-cert-key", UP_KEY],
        ];
        for opt in &three {
            assert!(
                matches!(files_law(none, &a(opt), &no_home()), Err(Fail::Usage)),
                "{opt:?}"
            );
            let mut args = vec!["--upstream", "direct"];
            args.extend_from_slice(opt);
            assert!(
                matches!(files_law(none, &a(&args), &no_home()), Err(Fail::Usage)),
                "{args:?}: direct takes none of the three"
            );
        }
        // Each option is given at most once.
        for twice in [
            &["--upstream", UP_URL, "--upstream", UP_URL][..],
            &["--upstream-spki", PIN_A, "--upstream-spki", PIN_A],
            &["--upstream-cert", UP_CERT, "--upstream-cert", UP_CERT],
            &["--upstream-cert-key", UP_KEY, "--upstream-cert-key", UP_KEY],
        ] {
            assert!(matches!(parse(&a(twice)), Err(Fail::Usage)), "{twice:?}");
        }
        // The whole set, and direct alone, pass the set rule.
        assert!(
            matches!(files_law(none, &a(&full), &no_home()), Err(Bad(m)) if m.contains("no repository")),
            "the whole set must pass the set rule"
        );
        assert!(
            matches!(
                files_law(none, &a(&["--upstream", "direct"]), &no_home()),
                Err(Bad(m)) if m.contains("no repository")
            ),
            "direct alone must pass the set rule"
        );
    }

    #[test]
    fn an_upstream_value_out_of_its_form_is_78_with_the_rule_s_own_reason() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dir = Path::new("/nonexistent/instance-dir");
        let pins = format!("{PIN_A} {PIN_B}");
        let bad_hex = "z".repeat(64);
        let same_twice = format!("{PIN_A} {PIN_A}");
        let base = [
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            "http://e/v1",
        ];
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (
                upstream_args("http://adapter.example.org", &pins, UP_CERT, UP_KEY),
                "expected direct, or an https address",
            ),
            (
                upstream_args("https://192.0.2.4", &pins, UP_CERT, UP_KEY),
                "no IP address",
            ),
            (
                upstream_args("https://adapter.example.org/", &pins, UP_CERT, UP_KEY),
                "nothing after them",
            ),
            (
                upstream_args(UP_URL, &same_twice, UP_CERT, UP_KEY),
                "expected one or two different sha256 pins",
            ),
            (
                upstream_args(UP_URL, &bad_hex, UP_CERT, UP_KEY),
                "64 lower case hex",
            ),
            (
                upstream_args(UP_URL, PIN_A, "adapter.crt", UP_KEY),
                "expected an absolute path",
            ),
            (
                upstream_args(UP_URL, PIN_A, "/etc/../tehas/adapter.crt", UP_KEY),
                "expected an absolute path",
            ),
            (
                upstream_args(UP_URL, PIN_A, "/etc tehas/adapter.crt", UP_KEY),
                "expected an absolute path",
            ),
            (
                upstream_args(UP_URL, PIN_A, "/etc/tehas/adapter\n.crt", UP_KEY),
                "expected an absolute path",
            ),
        ];
        for (up, why) in cases {
            let mut args: Vec<&str> = base.to_vec();
            args.extend_from_slice(&up);
            match files_law(dir, &a(&args), &no_home()) {
                Err(Bad(m)) if m.contains(why) => {}
                Err(Bad(m)) => panic!("the words must hold the rule's reason {why:?}: {m}"),
                _ => panic!("a value out of form must stop with 78, {up:?}"),
            }
        }
    }

    #[test]
    fn the_upstream_lines_are_written_as_the_settings_hold_them() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let g = parse(&a(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY)))
            .ok()
            .unwrap();
        let d = scratch("up-lines");
        let f = d.join("instance.env");
        for (k, v, q) in upstream_writes(&g) {
            assert!(put(&f, k, &v, q).unwrap(), "{k} is new to the file");
        }
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            format!(
                "TEHAS_ADAPTER_UPSTREAM={UP_URL}\nTEHAS_ADAPTER_UPSTREAM_SPKI=\"{pins}\"\nTEHAS_ADAPTER_UPSTREAM_CERT={UP_CERT}\nTEHAS_ADAPTER_UPSTREAM_CERT_KEY={UP_KEY}\n"
            )
        );
        for (k, v, q) in upstream_writes(&g) {
            assert!(
                !put(&f, k, &v, q).unwrap(),
                "a run again with the same values changes nothing: {k}"
            );
        }
        // direct writes the one line only.
        let g = parse(&a(&["--upstream", "direct"])).ok().unwrap();
        let d = scratch("up-direct");
        let f = d.join("instance.env");
        for (k, v, q) in upstream_writes(&g) {
            assert!(put(&f, k, &v, q).unwrap(), "{k}");
        }
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "TEHAS_ADAPTER_UPSTREAM=direct\n"
        );
    }

    #[test]
    fn the_written_upstream_lines_are_what_the_settings_take() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let g = parse(&a(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY)))
            .ok()
            .unwrap();
        let d = scratch("up-load");
        let f = d.join("instance.env");
        for (k, v, q) in upstream_writes(&g) {
            put(&f, k, &v, q).unwrap();
        }
        for (k, _, _) in upstream_writes(&g) {
            let kept = value_in(&f, k);
            tehas_core::settings::rules::check(k, &kept)
                .unwrap_or_else(|why| panic!("{k} as written is no value of the setting: {why}"));
        }
        assert_eq!(
            value_in(&f, "TEHAS_ADAPTER_UPSTREAM_SPKI"),
            pins,
            "the quotes come off as the load reads them"
        );
    }

    #[test]
    fn the_printed_run_takes_the_upstream_in_the_order_install_sh_builds() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let g = parse(&a(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY)))
            .ok()
            .unwrap();
        assert_eq!(
            printed_run(&g),
            expected_run(
                &format!("--upstream {UP_URL} --upstream-spki \"{pins}\" --upstream-cert {UP_CERT} --upstream-cert-key {UP_KEY}")
            ),
            "the pins are one quoted argument, in bootstrap.sh's order"
        );
        let g = parse(&a(&["--upstream", "direct"])).ok().unwrap();
        assert_eq!(printed_run(&g), expected_run("--upstream direct"));
        let g = parse(&a(&[])).ok().unwrap();
        assert_eq!(
            printed_run(&g),
            expected_run(""),
            "no upstream: the bare command, so the owed root step is said too"
        );
    }

    /// The five files a plugins run of bootstrap.sh writes for the
    /// account: the four callers' drop ins and the person's own socket
    /// file. The steps ask none of them and start no dispatcher while one
    /// is missing, so a fresh install is owed the root step and a run of
    /// plugins that died halfway is found too (tehas-app/tehas-factory#5605).
    #[test]
    fn the_five_files_of_the_account_are_what_a_plugins_run_writes() {
        let d = scratch("plugins-written");
        let home = d.path();
        assert!(
            !plugins_written(home),
            "a fresh install writes none of the five"
        );
        for caller in PLUGIN_CALLERS {
            let drop_in = home
                .join(".config/systemd/user")
                .join(format!("{caller}.d/tehas-adapter.conf"));
            fs::create_dir_all(drop_in.parent().unwrap()).unwrap();
            fs::write(&drop_in, "[Service]\n").unwrap();
            assert!(
                !plugins_written(home),
                "the socket file comes with the drop ins: {caller}"
            );
        }
        let sock = crate::github::adapter_sock_file(home);
        fs::create_dir_all(sock.parent().unwrap()).unwrap();
        fs::write(&sock, "TEHAS_ADAPTER_SOCK_DIR=/run/tehas-ad/sock\n").unwrap();
        assert!(plugins_written(home), "the five standing files ask nothing");
        // One missing file of a run that died halfway asks for the run.
        fs::remove_file(
            home.join(".config/systemd/user")
                .join("tehas-plugin-gate.service.d/tehas-adapter.conf"),
        )
        .unwrap();
        assert!(
            !plugins_written(home),
            "the last drop in missing is found too"
        );
    }

    /// Stand the five files a plugins run of bootstrap.sh writes for the
    /// account: the four callers' drop ins and the person's socket file.
    fn stand_the_five_files(home: &Path) {
        for caller in PLUGIN_CALLERS {
            let drop_in = home
                .join(".config/systemd/user")
                .join(format!("{caller}.d/tehas-adapter.conf"));
            fs::create_dir_all(drop_in.parent().unwrap()).unwrap();
            fs::write(&drop_in, "[Service]\n").unwrap();
        }
        let sock = crate::github::adapter_sock_file(home);
        fs::create_dir_all(sock.parent().unwrap()).unwrap();
        fs::write(&sock, "TEHAS_ADAPTER_SOCK_DIR=/run/tehas-ad/sock\n").unwrap();
    }

    /// The adapter host's unit of the instance stands with the five
    /// files, not beside them: the same run of root writes both, under
    /// the `etc` its records name the id by, and install.sh's
    /// `plugin_units` asks for it the same way. While it is missing the
    /// run is owed the root step and the steps start no dispatcher; with
    /// it standing nothing new is asked. Whether an adapter host belongs
    /// to the instance at all is decided from the two homes as
    /// install.sh decides it: the program in ~/tehas/libexec, unless the
    /// run's `TEHAS_HOME` is elsewhere and its libexec holds the program,
    /// where nothing is owed (tehas-app/tehas-factory#5605).
    #[test]
    fn the_adapter_host_unit_is_owed_with_the_five_files_standing() {
        // `tehas_home` is the run's TEHAS_HOME under the law's home, and
        // `programs` the folders under it where the adapter host's
        // program stands.
        let run_world =
            |name: &str, tehas_home: &str, programs: &[&str], record: bool, unit: bool| {
                let d = scratch(name);
                stand_the_five_files(d.path());
                for folder in programs {
                    let adapter = d.join(folder).join("tehas-adapter");
                    fs::create_dir_all(adapter.parent().unwrap()).unwrap();
                    fs::write(&adapter, "#!/bin/sh\n").unwrap();
                    fs::set_permissions(&adapter, fs::Permissions::from_mode(0o755)).unwrap();
                }
                let etc = d.join("etc");
                let records = tehas_core::plugin::unit::records_dir(&etc);
                fs::create_dir_all(&records).unwrap();
                if record {
                    fs::write(
                        records.join("0a1b2c3d"),
                        format!("{}\n", d.path().display()),
                    )
                    .unwrap();
                }
                if unit {
                    let path =
                        tehas_core::plugin::unit::unit_file(&etc, "tehas-ad-0a1b2c3d.service");
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(&path, "[Unit]\n").unwrap();
                }
                let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
                let pins = format!("{PIN_A} {PIN_B}");
                let endpoint = models_endpoint();
                let mut args: Vec<&str> = vec![
                    "--repo",
                    "a/b",
                    "--labelers",
                    "alice",
                    "--endpoint",
                    &endpoint,
                    "--model",
                    "m1",
                ];
                args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
                said_reset();
                match files_in(
                    &at(d.path()),
                    &a(&args),
                    &tehas_core::plugin::unit::Bootstrap {
                        home: d.path(),
                        tehas_home: &d.join(tehas_home),
                        etc: &etc,
                    },
                    false,
                    // The running tree's program, as main gives it: not
                    // the one the decision reads.
                    &d.join("tehas/current/libexec/tehas-adapter"),
                    &loader(),
                    &|_, _, _, _| panic!("no App ask opens a child in this law"),
                ) {
                    Ok(done) => (done.plugins_owed, done.plugins),
                    Err(Fail::Usage) => panic!("the upstream run is not usage"),
                    Err(Bad(m)) => panic!("the run must not stop with 78: {m}"),
                    Err(Die(m)) => panic!("the run must not stop with 1: {m}"),
                    Err(Stop(s)) => panic!("the run must not stop at {s}"),
                }
            };
        let lib = "tehas/libexec";
        let (owed, root) = run_world("unit-gone", "tehas", &[lib], true, false);
        assert!(
            owed,
            "the five files stand and the unit is gone: the run owes the plugins run, and with it the root step said last and no dispatcher started"
        );
        assert!(root, "the command of root's step is said last");
        assert!(
            run_world("unit-noid", "tehas", &[lib], false, false).0,
            "an instance id that cannot be made is owed too, as install.sh's plugin_rid finds none"
        );
        assert!(
            !run_world("unit-standing", "tehas", &[lib], true, true).0,
            "with the unit standing the five files ask nothing new between them"
        );
        assert!(
            !run_world("unit-noprogram", "tehas", &[], true, false).0,
            "a checkout without the program, a lab build, TEHAS_ADAPTER as its rules have it: no host of the adapter belongs to the instance, and nothing new is said"
        );
        assert!(
            !run_world("unit-second", "srv/f2/tehas", &[lib, "srv/f2/tehas/libexec"], false, false).0,
            "a second instance whose TEHAS_HOME's libexec holds the program owes nothing, as install.sh says its later line and returns"
        );
        assert!(
            run_world("unit-reverse", "srv/f2/tehas", &[lib], true, false).0,
            "TEHAS_HOME's libexec lacks the program and ~/tehas/libexec has it: the missing unit is owed, as install.sh owes it"
        );
        assert!(
            !run_world("unit-tree-only", "tehas", &["tehas/current/libexec"], true, false).0,
            "the program of the running tree alone is not the one the plugin units run: nothing is owed"
        );
    }

    /// The files decide the root step before install.sh has run, and
    /// install.sh is what fills TEHAS_HOME's libexec, the folder the
    /// decision reads: the install step decides it again on the folder
    /// filled, the one install.sh's `plugin_units` and the later check
    /// read. A first setup of a second instance is owed nothing once its
    /// own libexec holds the program, and a first setup of the default
    /// one owes the unit once ~/tehas/libexec does: no dispatcher starts
    /// and root's command is said last (tehas-app/tehas-factory#5605).
    /// Root's step at the end of a setup run again from `~/tehas/bin`
    /// names the release the update installed, not the home above the
    /// program that ran (#5605).
    #[test]
    fn the_last_step_names_the_tree_the_update_takes() {
        let d = scratch("step-tree");
        let home = d.join("tehas");
        let current = home.join("versions/v2.2.0");
        fs::create_dir_all(&current).unwrap();
        fs::write(current.join("VERSION"), "v2.2.0\n").unwrap();
        std::os::unix::fs::symlink("versions/v2.2.0", home.join("current")).unwrap();
        assert_eq!(step_tree(home.clone(), ""), home.join("current"));
        let step = root::plugins(&step_tree(home.clone(), ""), "boss", &|_| String::new());
        assert!(
            step.contains("--detach v2.2.0") && !step.contains("VERSION"),
            "{step}"
        );
    }

    #[test]
    fn the_install_a_run_starts_is_the_command_s_own_else_the_host_s() {
        let d = scratch("which-install");
        let home = d.join("tehas");
        let put = |at: &str| {
            let to = d.join(at);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            tehas_core::testing::write_exe(&to, "#!/bin/sh\n").unwrap();
        };
        let installed = home.join("libexec");
        fs::create_dir_all(&installed).unwrap();
        let found = |libexec: &Path, from: &str| install_script(libexec, &home, from);
        match found(&installed, "") {
            Err(Bad(m)) => assert!(m.contains("no install.sh to run"), "{m}"),
            other => panic!("nothing to run is 78: {other:?}"),
        }
        fs::create_dir_all(home.join("platform/.git")).unwrap();
        put("tehas/platform/install.sh");
        assert_eq!(
            found(&installed, "").unwrap(),
            home.join("platform/install.sh")
        );
        put("tehas/versions/v9/install.sh");
        std::os::unix::fs::symlink("versions/v9", home.join("current")).unwrap();
        let current = home.join("current/install.sh");
        assert_eq!(found(&installed, "").unwrap(), current);
        assert_eq!(found(&installed, "release").unwrap(), current);
        let inst = d.join("instance.env");
        fs::write(&inst, "TEHAS_UPDATE_FROM=git\n").unwrap();
        assert_eq!(
            found(&installed, &value_in(&inst, "TEHAS_UPDATE_FROM")).unwrap(),
            home.join("platform/install.sh"),
            "a host that updates from git does not go back to a release"
        );
        put("tree/install.sh");
        let own = d.join("tree/libexec");
        fs::create_dir_all(&own).unwrap();
        assert_eq!(found(&own, "").unwrap(), d.join("tree/install.sh"));
    }

    /// The arguments of a run that names an upstream, and so asks no App, at
    /// an endpoint of the law's own.
    fn upstream_run(d: &Path) -> Vec<String> {
        let (pins, endpoint) = (format!("{PIN_A} {PIN_B}"), models_endpoint());
        let key = d.join("model-key");
        fs::write(&key, "made-up-key\n").unwrap();
        let mut args = vec!["--repo", "a/b", "--labelers", "alice", "--model", "m1"];
        let key = key.display().to_string();
        args.extend(["--endpoint", &endpoint, "--model-key-file", &key]);
        args.extend(upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
        args.into_iter().map(str::to_string).collect()
    }

    #[test]
    fn a_run_with_no_install_to_start_changes_nothing_and_ends_with_78() {
        let d = scratch("no-install");
        let mut loader = loader();
        let bare = d.join("tehas/libexec");
        fs::create_dir_all(&bare).unwrap();
        loader.libexec = &bare;
        let args = upstream_run(d.path());
        match files_law_on(d.path(), &args, d.path(), &loader) {
            Err(Bad(m)) => assert!(m.contains("no install.sh to run"), "{m}"),
            _ => panic!("the run goes on with no install to start"),
        }
        // A host that updates from git has no use for the install.sh of a
        // release that is still there.
        let left = d.join("tehas/versions/v9/install.sh");
        fs::create_dir_all(left.parent().unwrap()).unwrap();
        tehas_core::testing::write_exe(&left, "#!/bin/sh\n").unwrap();
        std::os::unix::fs::symlink("versions/v9", d.join("tehas/current")).unwrap();
        let line = "TEHAS_UPDATE_FROM=git\n";
        fs::write(d.join("instance.env"), line).unwrap();
        assert!(matches!(
            files_law_on(d.path(), &args, d.path(), &loader),
            Err(Bad(m)) if m.contains("no install.sh to run")
        ));
        assert_eq!(fs::read_to_string(d.join("instance.env")).unwrap(), line);
        fs::remove_file(d.join("instance.env")).unwrap();
        for file in ["instance.env", "models.json", ".config/tehas/env"] {
            assert!(!d.join(file).exists(), "{file} was written");
        }
    }

    /// The key cannot be written here, so what stands afterwards is what was
    /// written before it.
    #[test]
    fn the_model_list_is_written_before_the_key_it_names() {
        let d = scratch("list-first");
        fs::create_dir_all(d.join(".config/tehas/env")).unwrap();
        let args = upstream_run(d.path());
        assert!(matches!(
            files_law(d.path(), &args, d.path()),
            Err(Die(m)) if m.contains("could not write")
        ));
        let list = read_json(&d.join("models.json")).expect("the list was written first");
        assert_eq!(list["providers"]["main"]["apiKey"], "$TEHAS_MODEL_KEY_MAIN");
    }

    #[test]
    fn a_factory_an_industry_runs_is_told_that_its_gateway_comes_back() {
        let d = scratch("managed");
        fs::create_dir_all(d.join(".config/tehas")).unwrap();
        let mut vars = Vars::new([]);
        vars.set("HOME", d.path().display().to_string());
        vars.set("TEHAS_REPO", "acme/widget");
        let done = Written {
            build: false,
            bot: Default::default(),
            repo_id: String::new(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        let said = |env: &str| {
            fs::write(d.join(".config/tehas/env"), env).unwrap();
            said_reset();
            let (mut mint, mut answer) = (|| Err(1), |_: &str| Ok(None));
            let home = d.path().display().to_string();
            assert!(the_finish(&vars, &done, &home, false, &mut mint, &mut answer).is_ok());
            said_lines().join("\n")
        };
        for env in [
            "TEHAS_MANAGER_VERSION=v2.3.0\n",
            "TEHAS_MANAGER_NAME=industry\nTEHAS_MANAGER_VERSION=v2.3.0\n",
        ] {
            let all = said(env);
            assert!(all.contains("an industry runs this factory"), "{all}");
            assert!(all.contains("gateway back at its next upgrade"), "{all}");
        }
        assert!(!said("TEHAS_MODEL_KEY_MAIN=made-up\n").contains("industry"));
    }

    #[test]
    fn the_install_step_decides_the_root_step_again_on_the_filled_libexec() {
        // A run of the files with nothing in TEHAS_HOME's libexec yet,
        // then the install step, whose install.sh fills it.
        let run_world = |name: &str, tehas_home: &str| {
            let d = scratch(name);
            stand_the_five_files(d.path());
            if tehas_home != "tehas" {
                // A second instance: the default home's program stands.
                let adapter = d.join("tehas/libexec/tehas-adapter");
                fs::create_dir_all(adapter.parent().unwrap()).unwrap();
                tehas_core::testing::write_exe(&adapter, "#!/bin/sh\n").unwrap();
            }
            let etc = d.join("etc");
            fs::create_dir_all(tehas_core::plugin::unit::records_dir(&etc)).unwrap();
            let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            let pins = format!("{PIN_A} {PIN_B}");
            let endpoint = models_endpoint();
            let mut args: Vec<&str> = vec![
                "--repo",
                "a/b",
                "--labelers",
                "alice",
                "--endpoint",
                &endpoint,
                "--model",
                "m1",
            ];
            args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
            said_reset();
            let Ok(mut done) = files_in(
                &at(d.path()),
                &a(&args),
                &tehas_core::plugin::unit::Bootstrap {
                    home: d.path(),
                    tehas_home: &d.join(tehas_home),
                    etc: &etc,
                },
                false,
                &d.join("tehas/current/libexec/tehas-adapter"),
                &loader(),
                &|_, _, _, _| panic!("no App ask opens a child in this law"),
            ) else {
                panic!("the upstream run of the files does not stop");
            };
            let before = done.plugins_owed;
            let libexec = d.join(tehas_home).join("libexec");
            let install = d.join("install.sh");
            tehas_core::testing::write_exe(
                &install,
                format!(
                    "#!/bin/sh\nmkdir -p {0} && printf '#!/bin/sh\\n' > {0}/tehas-adapter && chmod 755 {0}/tehas-adapter\n",
                    libexec.display()
                ),
            )
            .unwrap();
            let mut vars = Vars::new([]);
            vars.set("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
            assert!(the_install(&vars, &install, &mut done).is_ok());
            assert!(libexec.join("tehas-adapter").is_file(), "install.sh ran");
            (before, done.plugins_owed, done.unit_owed)
        };
        assert_eq!(
            run_world("again-second", "srv/f2/tehas"),
            (true, false, false),
            "a second instance's own libexec, filled by its install step, owes nothing: no root step, no re-login, the dispatcher starts"
        );
        assert_eq!(
            run_world("again-default", "tehas"),
            (false, true, true),
            "the default instance's libexec, filled by its install step, owes the missing unit: no dispatcher, root's command last"
        );
    }

    #[test]
    fn a_differing_upstream_line_stops_without_force_and_is_replaced_with_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let d = scratch("up-conflict");
        let inst = d.join("instance.env");
        let app_key = d.join("adapter-app.pem");
        fs::write(&app_key, "k").unwrap();
        fs::write(&inst, "TEHAS_ADAPTER_UPSTREAM=https://old.example.org\n").unwrap();
        let mut args: Vec<&str> = vec![
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            SILENT,
            "--app-id",
            "9",
            "--app-key-file",
        ];
        args.push(app_key.to_str().unwrap());
        args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
        match files_law(d.path(), &a(&args), d.path()) {
            Err(Bad(m)) if m.contains("--force") => {}
            Err(Bad(m)) => panic!("the conflict must name --force: {m}"),
            _ => panic!("a differing upstream line must stop with 78 before it calls anything"),
        }
        assert_eq!(
            value_in(&inst, "TEHAS_ADAPTER_UPSTREAM"),
            "https://old.example.org",
            "nothing was written"
        );
        // With --force the conflict is taken, and the write replaces the line.
        args.push("--force");
        match files_law(d.path(), &a(&args), d.path()) {
            Err(Die(m)) if m.contains("models") => {}
            Err(Bad(m)) => panic!("--force must take the conflict, not refuse again: {m}"),
            _ => panic!("the run must go on past the conflict, not stop at it"),
        }
        assert!(
            put(&inst, "TEHAS_ADAPTER_UPSTREAM", UP_URL, false).unwrap(),
            "the write replaces the differing line"
        );
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_UPSTREAM"), UP_URL);
    }

    /// A loopback endpoint that offers one model: the check of the
    /// endpoint a files run passes on its way to the writes.
    fn models_endpoint() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                }
                let body = r#"{"data":[{"id":"m1"}]}"#;
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://{addr}/v1")
    }

    /// Each way an endpoint gives no list has its sentence, with the address
    /// and never the key or the password.
    #[test]
    fn an_endpoint_that_lists_nothing_is_said_with_what_to_do() {
        use tehas_ports::fake::FakeModels;
        use tehas_ports::NoModels;
        let url = "http://me:pw@m/v1";
        let said = |server: &FakeModels| offered(server, url, "a-token").unwrap_err();
        for (why, sentence) in [
            (
                NoModels::NotAsked,
                "curl could not be started, so http://m/v1/models was not asked",
            ),
            (
                NoModels::KeyRefused(499),
                "http://m/v1/models refused the request with the status 499: check the key",
            ),
            (
                NoModels::NotThere(498),
                "http://m/v1/models refused the request with the status 498: check the address",
            ),
            (
                NoModels::Refused(Some(497)),
                "http://m/v1/models refused the request with the status 497",
            ),
            (
                NoModels::Refused(None),
                "http://m/v1/models refused the request",
            ),
            (NoModels::Late, "http://m/v1/models gave no answer in 30 s"),
            (NoModels::Silent, "http://m/v1/models could not be reached"),
            (
                NoModels::BadAddress,
                "curl cannot read the address http://m/v1/models: check it, its name and password too",
            ),
            (
                NoModels::NoHost,
                "the host of http://m/v1/models is not known",
            ),
            (
                NoModels::NoConnection,
                "no connection could be made for http://m/v1/models",
            ),
            (
                NoModels::NoList,
                "http://m/v1/models gave no list of models: check the address",
            ),
            (
                NoModels::Empty,
                "http://m/v1/models answered with no models",
            ),
        ] {
            let server = FakeModels::default().fails(url, why);
            assert_eq!(said(&server), format!("{sentence}; nothing was written"));
        }
        // A list whose entries have no name is no list.
        let server = FakeModels::default().offers(url, &[]);
        assert_eq!(
            said(&server),
            "http://m/v1/models answered with no models; nothing was written"
        );
        let server = FakeModels::default().offers(url, &["m1"]);
        assert_eq!(offered(&server, url, ""), Ok(vec!["m1".to_string()]));
    }

    /// curl's own line is left out where setup says as much, and shown for the
    /// rest, such as a certificate curl does not trust.
    #[test]
    fn curls_line_is_shown_only_where_setup_says_less() {
        for exit in [3, 6, 7, 22, 28] {
            assert!(said_by_setup(Some(exit)), "{exit}");
        }
        for exit in [Some(35), Some(60), None] {
            assert!(!said_by_setup(exit), "{exit:?}");
        }
    }

    /// The real curl, asked at addresses whose password has signs of its own:
    /// nothing it says of them is printed, and the sentence shows no password.
    #[test]
    fn what_curl_says_of_an_address_is_printed_without_its_password() {
        let shown = "http://127.0.0.1:1/v1/models";
        let refused = format!("no connection could be made for {shown}; nothing was written");
        for password in ["p[w", "p]w", "p{w", "p}w", "p[1-3]w", "p{a,b}w"] {
            let url = format!("http://me:{password}@127.0.0.1:1/v1");
            let printed = std::cell::RefCell::new(String::new());
            let server = model_server(&url, "a-token", |said| printed.borrow_mut().push_str(said));
            let end = offered(&server, &url, "a-token").unwrap_err();
            assert_eq!(*printed.borrow(), "", "{password}");
            assert_eq!(end, refused, "{password}");
        }
        // A port that is no number is an address curl cannot read.
        let url = "http://me:pw@127.0.0.1:x1/v1";
        let printed = std::cell::RefCell::new(String::new());
        let server = model_server(url, "", |said| printed.borrow_mut().push_str(said));
        assert_eq!(
            offered(&server, url, "").unwrap_err(),
            "curl cannot read the address http://127.0.0.1:x1/v1/models: check it, its name and password too; nothing was written"
        );
        assert_eq!(*printed.borrow(), "");
    }

    /// A line of curl's with the key, the name or the password in it is a
    /// secret's; one about a certificate is not.
    #[test]
    fn a_line_with_a_secret_in_it_is_known() {
        let url = "http://me-name:pw-word@m/v1";
        for line in [
            "at http://me-name:pw-word@m/v1",
            "pw-word",
            "me-name",
            "a-token",
        ] {
            assert!(holds_secret(line, url, "a-token"), "{line}");
        }
        let line = "curl: (60) SSL certificate problem: self-signed certificate";
        assert!(!holds_secret(line, url, "a-token"));
        assert!(!holds_secret(line, "http://m/v1", ""));
        // With one of these in it curl may take a part of it for the host.
        for sign in ["@", "/", "?", "#"] {
            for login in [format!("me:pw{sign}x"), format!("me{sign}x:pw")] {
                let url = format!("http://{login}@m/v1");
                assert!(holds_secret(line, &url, ""), "{url}");
            }
        }
    }

    /// No sentence of a run shows the name and the password of an address:
    /// one that is no address, one nobody answers at, one that lacks the
    /// model, and one that ends in the model list.
    #[test]
    fn no_sentence_shows_the_password_of_an_address() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let up = models_endpoint().replace("http://", "http://me:pw-secret@");
        let run = |name: &str, endpoint: &str, model: &str| {
            let d = scratch(name);
            let mut args = vec!["--repo", "a/b", "--labelers", "alice"];
            args.extend_from_slice(&["--endpoint", endpoint, "--model", model]);
            args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
            let end = match files_law(d.path(), &a(&args), d.path()) {
                Err(Bad(m) | Die(m)) => m,
                _ => String::new(),
            };
            let said = SAID.with(|said| said.borrow().join("\n"));
            format!("{end}\n{said}")
        };
        for (name, endpoint, model, holds) in [
            ("pw-none", "me:pw-secret@m", "m1", "not: m"),
            (
                "pw-silent",
                "http://me:pw-secret@127.0.0.1:1/v1",
                "m1",
                "no connection could be made for http://127.0.0.1:1/v1/models",
            ),
            ("pw-lacks", &up, "m9", "does not offer m9"),
            ("pw-list", &up, "m1", "names main at http://127.0.0.1:"),
        ] {
            let said = run(name, endpoint, model);
            assert!(said.contains(holds), "{name}: {said}");
            assert!(!said.contains("pw-secret"), "{name}: {said}");
        }
    }

    /// A key with a control character in it is refused before anything is
    /// asked, and is not said.
    #[test]
    fn a_model_key_with_a_line_end_in_it_is_refused() {
        let d = scratch("key-line-end");
        let file = d.join("key");
        std::fs::write(&file, "a-token\r\n").unwrap();
        let args = ["--repo", "a/b", "--labelers", "alice", "--endpoint", SILENT];
        let pins = format!("{PIN_A} {PIN_B}");
        let mut args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        args.extend(["--model-key-file".to_string(), file.display().to_string()]);
        args.extend(
            upstream_args(UP_URL, &pins, UP_CERT, UP_KEY)
                .iter()
                .map(|s| s.to_string()),
        );
        match files_law(d.path(), &args, d.path()) {
            Err(Bad(m)) => {
                assert!(m.contains("the model key has a control character"), "{m}");
                assert!(!m.contains("a-token"), "{m}");
            }
            Err(Die(m)) => panic!("the endpoint was asked: {m}"),
            _ => panic!("the key was taken"),
        }
    }

    /// With an upstream named the GitHub App step is skipped: the run
    /// asks no app and makes none, `--new-app` among the options included.
    /// `direct` and no upstream keep the step as it is.
    #[test]
    fn an_upstream_named_run_skips_the_app_step_and_direct_keeps_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let base = ["--repo", "a/b", "--labelers", "alice", "--endpoint", SILENT];
        // The four upstream options with no app of the factory's: the run
        // goes past the App step, to the endpoint that answers nothing.
        let d = scratch("up-past-app");
        let mut args: Vec<&str> = base.to_vec();
        args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
        match files_law(d.path(), &a(&args), d.path()) {
            Err(Die(m)) if m.contains("models") => {}
            Err(Bad(m)) => panic!("the App step must be skipped, not asked: {m}"),
            _ => panic!("the run must reach the endpoint, past the App step"),
        }
        assert!(
            !d.join(".config/tehas/adapter-app.pem").exists(),
            "the skipped step made no app"
        );
        // --new-app among the options makes no app either.
        let d = scratch("up-new-app");
        let mut args: Vec<&str> = base.to_vec();
        args.push("--new-app");
        args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
        match files_law(d.path(), &a(&args), d.path()) {
            Err(Die(m)) if m.contains("models") => {}
            Err(Bad(m)) => panic!("--new-app must be skipped with an upstream: {m}"),
            _ => panic!("the run must reach the endpoint, past the App step"),
        }
        assert!(
            !d.join(".config/tehas/adapter-app.pem").exists(),
            "--new-app made no app"
        );
        // direct and no upstream keep the step: with no app the run stops
        // with its words.
        for up in [vec![], vec!["--upstream", "direct"]] {
            let d = scratch(&format!("up-keep-{}", up.len()));
            let mut args: Vec<&str> = base.to_vec();
            args.extend_from_slice(&up);
            match files_law(d.path(), &a(&args), d.path()) {
                Err(Bad(m))
                    if m.contains("no adapter's app")
                        && m.contains("--new-app")
                        && m.contains("--app-id")
                        && m.contains("--app-key-file") => {}
                Err(Bad(m)) => panic!("the App step stays required with its words: {m}"),
                _ => panic!("no upstream named must still stop at the App step: {up:?}"),
            }
        }
    }

    /// With the upstream options given and no app to make, the run writes
    /// everything else it writes: the instance's lines, the upstream's
    /// four and the models file. It writes no App line and no bot login,
    /// and it makes no app.
    #[test]
    fn an_upstream_named_run_writes_everything_but_the_app() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let endpoint = models_endpoint();
        let d = scratch("up-writes");
        let mut args: Vec<&str> = vec![
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            &endpoint,
            "--model",
            "m1",
        ];
        args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
        let done = match files_law(d.path(), &a(&args), d.path()) {
            Ok(done) => done,
            Err(Fail::Usage) => panic!("the upstream run is not usage"),
            Err(Bad(m)) => panic!("the upstream run must not stop with 78: {m}"),
            Err(Die(m)) => panic!("the upstream run must not stop with 1: {m}"),
            Err(Stop(s)) => panic!("the upstream run must not stop at {s}"),
        };
        assert!(done.bot.0.is_empty(), "no bot was looked up");
        assert!(done.repo_id.is_empty(), "no repository id was looked up");
        let inst = d.join("instance.env");
        assert_eq!(value_in(&inst, "TEHAS_REPO"), "a/b");
        assert_eq!(value_in(&inst, "TEHAS_ALLOWED_LABELERS"), "alice");
        assert_eq!(value_in(&inst, "PI_ENSEMBLE_SUBAGENT_MODEL"), "m1");
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_UPSTREAM"), UP_URL);
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_UPSTREAM_SPKI"), pins);
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_UPSTREAM_CERT"), UP_CERT);
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_UPSTREAM_CERT_KEY"), UP_KEY);
        assert_eq!(value_in(&inst, "TEHAS_ADAPTER_APP_ID"), "", "no App line");
        assert_eq!(
            value_in(&inst, "TEHAS_BOT_LOGIN"),
            "",
            "the bot login is the manager's line, not setup's"
        );
        assert!(
            !d.join(".config/tehas/adapter-app.pem").exists(),
            "no app was made"
        );
        assert!(
            d.join("models.json").is_file(),
            "the models file is written"
        );
    }

    /// The upstream run's steps of the bot account: with no bot looked up
    /// the identity and the token check have nothing to act on, and none
    /// of them runs: no `git config --global` write from an empty login,
    /// and no App token check. Each skip is said in one plain line
    /// naming why. The project pin is no part of them: the rule that the
    /// upstream finish records it through the minted token is held by
    /// the test `the_upstream_finish_records_the_answered_id_through_the_minted_token`
    /// beside the finish.
    #[test]
    fn the_upstream_run_writes_no_identity_and_checks_no_token() {
        let d = scratch("up-no-steps");
        let mut vars = Vars::new([]);
        vars.set("HOME", d.path().to_str().unwrap());
        vars.set("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        let done = Written {
            build: false,
            bot: (String::new(), String::new()),
            repo_id: String::new(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        assert!(
            matches!(
                give_the_bot_an_identity(&mut vars.clone(), &done.bot),
                Ok(())
            ),
            "the skip is not a failure"
        );
        assert!(
            !d.join(".gitconfig").exists(),
            "no git identity is written from an empty login"
        );
        let tehasbot = d.join("tehasbot");
        tehas_core::testing::write_exe(
            &tehasbot,
            format!("#!/bin/sh\n: > {}\n", d.join("asked").display()),
        )
        .unwrap();
        assert!(
            matches!(check_the_app_token(&vars, &done, &tehasbot), Ok(())),
            "the skip is not a failure"
        );
        assert!(
            !d.join("asked").exists(),
            "no App token check without a bot looked up"
        );
    }

    /// The same seams on the direct path, where a bot was looked up: the
    /// identity is written and the token check runs. The guard speaks only
    /// to a run with no bot.
    #[test]
    fn the_direct_run_writes_the_identity_and_checks_the_token() {
        let d = scratch("up-steps-direct");
        let mut vars = Vars::new([]);
        vars.set("HOME", d.path().to_str().unwrap());
        vars.set("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        let done = Written {
            build: false,
            bot: ("acme-factory[bot]".to_string(), "42".to_string()),
            repo_id: "123456".to_string(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        assert!(
            matches!(
                give_the_bot_an_identity(&mut vars.clone(), &done.bot),
                Ok(())
            ),
            "the direct run gives the identity"
        );
        let kept = fs::read_to_string(d.join(".gitconfig")).unwrap_or_default();
        assert!(kept.contains("acme-factory[bot]"), "{kept}");
        let tehasbot = d.join("tehasbot");
        tehas_core::testing::write_exe(
            &tehasbot,
            format!("#!/bin/sh\n: > {}\n", d.join("asked").display()),
        )
        .unwrap();
        assert!(
            matches!(check_the_app_token(&vars, &done, &tehasbot), Ok(())),
            "the direct run checks the token"
        );
        assert!(
            d.join("asked").exists(),
            "the App token check runs with a bot"
        );
    }

    /// The adapter check step of a run that owes the adapter host's unit:
    /// the check ends 78 naming the missing unit
    /// (tehas-app/tehas-factory#5605), which says the root step rather
    /// than faulting the settings. The step passes and the road leads to
    /// the command the end of the run says. A 78 the check ends with
    /// without its line of the owed unit is a settings fault even in a
    /// run that owes the unit, and the same 78 of a run that owes no unit
    /// stays a failed setup: each stop carries the 78.
    #[test]
    fn the_check_step_passes_where_the_run_owes_the_adapter_host_unit() {
        let d = scratch("check-step-owed");
        let mut vars = Vars::new([]);
        vars.set("HOME", d.path().to_str().unwrap());
        vars.set("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        let mut done = Written {
            build: false,
            bot: ("acme-factory[bot]".to_string(), "42".to_string()),
            repo_id: "123456".to_string(),
            plugins: true,
            plugins_owed: true,
            unit_owed: true,
            owes: Owes::default(),
        };
        let tehasbot = d.join("tehasbot");
        let check_ending_78 = |line: &str| {
            tehas_core::testing::write_exe(
                &tehasbot,
                format!(
                    "#!/bin/sh\n: > {}\ncat <<'LINE'\n{line}\nLINE\nexit 78\n",
                    d.join("asked").display()
                ),
            )
            .unwrap();
        };
        check_ending_78(&format!(
            "the adapter host's unit /etc/systemd/system/tehas-ad-0a1b2c3d.service is missing: {}",
            crate::github::UNIT_OWED_WORDS
        ));
        assert!(
            matches!(check_the_app_token(&vars, &done, &tehasbot), Ok(())),
            "the owed unit the check named makes its 78 the step, not a fault"
        );
        assert!(d.join("asked").exists(), "the check still ran");
        check_ending_78("TEHAS_ADAPTER_APP_ID is not set");
        assert!(
            matches!(
                check_the_app_token(&vars, &done, &tehasbot),
                Err(Stop(rc)) if rc == exit::SETTINGS
            ),
            "a 78 of the settings stays the settings fault, though the run owes the unit"
        );
        check_ending_78(&format!(
            "the unit is missing: {}",
            crate::github::UNIT_OWED_WORDS
        ));
        done.unit_owed = false;
        assert!(
            matches!(
                check_the_app_token(&vars, &done, &tehasbot),
                Err(Stop(rc)) if rc == exit::SETTINGS
            ),
            "a 78 the run does not owe stays the settings fault"
        );
        // A protection of a plugin unit is no fault of the settings, in a
        // run that owes nothing too: setup passed there before the check
        // read the units. The missing unit beside it still has to be owed.
        let fences = crate::github::FENCES_OWED_WORDS;
        check_ending_78(&format!("tehas-op-0a1b2c3d.service: a line\n{fences}"));
        assert!(matches!(
            check_the_app_token(&vars, &done, &tehasbot),
            Ok(())
        ));
        let unit = crate::github::UNIT_OWED_WORDS;
        check_ending_78(&format!("the unit is missing: {unit}\n{fences}"));
        assert!(matches!(
            check_the_app_token(&vars, &done, &tehasbot),
            Err(Stop(rc)) if rc == exit::SETTINGS
        ));
    }

    /// With the upstream options given and an App option among them, the
    /// run says in one plain line that the App options are not used: no
    /// key is installed and no App is made. The sign-in options are not
    /// spoken of: sign-in still uses them. Without an upstream, or without
    /// any App option, there is nothing to say.
    #[test]
    fn the_upstream_run_says_the_app_options_are_not_used() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let d = scratch("up-app-opts-said");
        let app_key = d.join("adapter-app.pem");
        fs::write(&app_key, "k").unwrap();
        let endpoint = models_endpoint();
        let mut args: Vec<&str> = vec![
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            &endpoint,
            "--model",
            "m1",
            "--app-id",
            "9",
            "--app-key-file",
        ];
        args.push(app_key.to_str().unwrap());
        args.extend_from_slice(&upstream_args(UP_URL, &pins, UP_CERT, UP_KEY));
        said_reset();
        match files_law(d.path(), &a(&args), d.path()) {
            Ok(_) => {}
            Err(Bad(m)) => panic!("the App step must be skipped, not asked: {m}"),
            Err(Die(m)) => panic!("the run must not stop with 1: {m}"),
            Err(Stop(s)) => panic!("the run must not stop at {s}"),
            Err(Fail::Usage) => panic!("the upstream run with App options is not usage"),
        }
        // What the run itself said, not what the helper returns: dropping
        // the say at the call site fails here.
        let said = said_lines();
        assert!(
            said.iter().any(|l| l.contains("--app-id")
                && l.contains("--app-key-file")
                && l.contains("not used")
                && l.contains("no key is installed")
                && l.contains("no app is made")),
            "the run says the given App options are not used: {said:?}"
        );
        assert!(
            !d.join(".config/tehas/adapter-app.pem").exists(),
            "the given key is not installed"
        );
        let given = |id: &str, key: &str, new: bool, client: &str| Given {
            repo: "a/b".into(),
            labelers: "alice".into(),
            endpoint: "http://e/v1".into(),
            upstream: UP_URL.into(),
            upstream_spki: pins.clone(),
            upstream_cert: UP_CERT.into(),
            upstream_cert_key: UP_KEY.into(),
            app_id: id.into(),
            app_key_file: key.into(),
            new_app: new,
            app_client_id: client.into(),
            ..Default::default()
        };
        let words = app_options_words(&given("9", "k.pem", false, ""), true);
        assert!(words.is_some(), "the given App options are spoken of");
        let line = words.unwrap();
        for part in [
            "--app-id",
            "--app-key-file",
            "--new-app",
            "not used",
            "no key",
            "no app",
        ] {
            assert!(line.contains(part), "{part} missing from: {line}");
        }
        let new =
            app_options_words(&given("", "", true, ""), true).expect("--new-app is spoken of too");
        assert!(new.contains("not used"), "{new}");
        assert_eq!(
            app_options_words(&given("", "", false, ""), true),
            None,
            "nothing to say"
        );
        assert_eq!(
            app_options_words(&given("", "", false, "ci"), true),
            None,
            "the client options are sign-in's"
        );
        assert_eq!(
            app_options_words(&given("9", "k.pem", false, ""), false),
            None,
            "the direct path acts on the options"
        );
    }

    /// The upstream finish records the project pin through the minted
    /// token: the answer given behind the token the run minted through
    /// the upstream is the id put on record, and the run says it. The
    /// mint is asked once, read through alone, and no id of the person's
    /// run is used.
    #[test]
    fn the_upstream_finish_records_the_answered_id_through_the_minted_token() {
        let home = store_home("up-pin-match");
        let mut fvars = Vars::new([]);
        fvars.set("TEHAS_REPO", "acme/widget");
        let done = Written {
            build: false,
            bot: (String::new(), String::new()),
            repo_id: String::new(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        said_reset();
        let mut asks = 0;
        let mut seen = String::new();
        assert!(
            matches!(
                the_finish(
                    &fvars,
                    &done,
                    home.path().to_str().unwrap(),
                    true,
                    &mut || {
                        asks += 1;
                        Ok("ghs_minted_upstream".to_string())
                    },
                    &mut |t| {
                        seen = t.to_string();
                        Ok(Some("123456".to_string()))
                    },
                ),
                Ok(())
            ),
            "the upstream finish records the answered id"
        );
        assert_eq!(asks, 1, "the run asked its one mint");
        assert_eq!(
            seen, "ghs_minted_upstream",
            "GitHub was read behind another token"
        );
        assert_eq!(
            shown_id(home.path()).as_deref(),
            Some("123456"),
            "the answered id is the id on record"
        );
        let said = said_lines();
        assert!(
            said.iter()
                .any(|l| l.contains("the id of acme/widget is on record: 123456")),
            "the record is said: {said:?}"
        );
    }

    /// The cross check of the upstream pin: an answered id that differs
    /// from the one on record stops the run at 78 in one plain line
    /// naming both ids, and the record stands.
    #[test]
    fn a_mismatching_answer_on_the_upstream_path_stops_at_78_naming_both_ids() {
        let home = store_home("up-pin-differs");
        assert!(matches!(
            record_id(&home, "acme/widget", "123456"),
            Ok(true)
        ));
        let mut fvars = Vars::new([]);
        fvars.set("TEHAS_REPO", "acme/widget");
        let done = Written {
            build: false,
            bot: (String::new(), String::new()),
            repo_id: String::new(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        let words = match the_finish(
            &fvars,
            &done,
            home.path().to_str().unwrap(),
            true,
            &mut || Ok("ghs_minted_upstream".to_string()),
            &mut |_| Ok(Some("999".to_string())),
        ) {
            Err(Bad(words)) => words,
            _ => panic!("a mismatched id must stop the run at 78, and it did not"),
        };
        assert!(
            words.contains("999") && words.contains("123456"),
            "both ids in the words: {words}"
        );
        assert!(!words.contains("ghs_"), "no token in the words: {words}");
        assert_eq!(
            shown_id(home.path()).as_deref(),
            Some("123456"),
            "the record stands"
        );
    }

    /// The upstream pin fails closed: no mint, no id answered for the
    /// repository and a failed read of GitHub each stop the run with one
    /// plain line and record nothing.
    #[test]
    fn the_upstream_pin_records_nothing_when_the_token_or_the_answer_fails() {
        let mk = |name: &str| {
            let home = store_home(name);
            let mut fvars = Vars::new([]);
            fvars.set("TEHAS_REPO", "acme/widget");
            (home, fvars)
        };
        let done = Written {
            build: false,
            bot: (String::new(), String::new()),
            repo_id: String::new(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        // The mint itself fails: the line names the upstream, and the
        // App is no fallback.
        let (home, fvars) = mk("up-pin-nomint");
        let words = match the_finish(
            &fvars,
            &done,
            home.path().to_str().unwrap(),
            true,
            &mut || Err(78),
            &mut |_| panic!("GitHub is asked with no token"),
        ) {
            Err(Bad(words)) => words,
            _ => panic!("no mint must stop the run at 78, and it did not"),
        };
        assert!(
            words.contains("minted through the upstream") && words.contains("acme/widget"),
            "the words name the mint and the repository: {words}"
        );
        assert_eq!(shown_id(home.path()), None, "nothing was recorded");
        // The token answers no id for the repository: the token of the
        // cycle reaches no such repository, so nothing is pinned.
        let (home, fvars) = mk("up-pin-noid");
        let words = match the_finish(
            &fvars,
            &done,
            home.path().to_str().unwrap(),
            true,
            &mut || Ok("ghs_minted_upstream".to_string()),
            &mut |_| Ok(None),
        ) {
            Err(Bad(words)) => words,
            _ => panic!("no answered id must stop the run at 78, and it did not"),
        };
        assert!(
            words.contains("no id") && words.contains("acme/widget"),
            "the words name the missing id and the repository: {words}"
        );
        assert_eq!(shown_id(home.path()), None, "nothing was recorded");
        // GitHub could not be asked: the run stops with its reason.
        let (home, fvars) = mk("up-pin-askfail");
        let words = match the_finish(
            &fvars,
            &done,
            home.path().to_str().unwrap(),
            true,
            &mut || Ok("ghs_minted_upstream".to_string()),
            &mut |_| Err(": curl: (7) failed to connect".to_string()),
        ) {
            Err(Bad(words)) => words,
            _ => panic!("a failed read must stop the run at 78, and it did not"),
        };
        assert!(
            words.contains("failed to connect"),
            "the reason is kept: {words}"
        );
        assert_eq!(shown_id(home.path()), None, "nothing was recorded");
    }

    /// The file of the owed pin in a home: its presence is the mark.
    fn owed_mark_at(home: &std::path::Path) -> std::path::PathBuf {
        tehas_core::home::Home::new(home.to_path_buf()).state(State::PinOwed)
    }

    /// The setup that could not record the project id because no adapter
    /// host answered leaves a mark of its own in state and records
    /// nothing; a run whose id already stands on record needs no mark.
    #[test]
    fn the_setup_that_cannot_record_leaves_a_mark_of_its_own() {
        let home = store_home("owed-mark");
        let mut fvars = Vars::new([]);
        fvars.set("TEHAS_REPO", "acme/widget");
        let done = Written {
            build: false,
            bot: (String::new(), String::new()),
            repo_id: String::new(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        the_finish(
            &fvars,
            &done,
            home.path().to_str().unwrap(),
            true,
            &mut || Err(crate::github::MINT_NO_HOST),
            &mut |_| panic!("GitHub is asked with no host"),
        )
        .expect("the run goes on for the first update");
        let mark = owed_mark_at(home.path());
        assert!(mark.is_file(), "the owed pin left no mark of its own");
        assert_eq!(shown_id(home.path()), None, "nothing was recorded");
        // A run whose id stands on record owes nothing: no mark.
        let home = store_home("owed-mark-held");
        assert!(matches!(
            record_id(&home, "acme/widget", "123456"),
            Ok(true)
        ));
        the_finish(
            &Vars::new([]),
            &done,
            home.path().to_str().unwrap(),
            true,
            &mut || Err(crate::github::MINT_NO_HOST),
            &mut |_| panic!("GitHub is asked with no host"),
        )
        .expect("the run goes on with the id on record");
        assert!(
            !owed_mark_at(home.path()).exists(),
            "a pin on record was marked owed"
        );
    }

    /// The first start of the poll with an answering host records the owed
    /// id once and takes the mark away; the start after it asks nothing,
    /// and a host that still does not answer leaves the mark standing.
    #[test]
    fn the_first_poll_records_the_owed_id_once_and_takes_the_mark() {
        let home = store_home("owed-poll");
        leave_the_owed_mark(&home).unwrap();
        let mut asks = 0;
        let got = owed_pin_at(
            &home,
            "acme/widget",
            &mut || {
                asks += 1;
                Ok("ghs_minted_upstream".to_string())
            },
            &mut |_| Ok(Some("123456".to_string())),
        )
        .unwrap();
        assert!(got, "the owed id did not go on record");
        assert_eq!(shown_id(home.path()).as_deref(), Some("123456"));
        let mark = owed_mark_at(home.path());
        assert!(!mark.exists(), "the mark stands after its record");
        assert!(
            said_lines()
                .iter()
                .any(|l| l.contains("the id of acme/widget is on record: 123456")),
            "the record is said"
        );
        // The next start owes nothing: no mark, no ask.
        let got = owed_pin_at(
            &home,
            "acme/widget",
            &mut || panic!("the poll asked GitHub with nothing owed"),
            &mut |_| panic!("the poll asked GitHub with nothing owed"),
        )
        .unwrap();
        assert!(!got);
        assert_eq!(asks, 1, "the owed id was asked twice");
        // A host that still does not answer keeps everything for the next
        // start: the mark stands and nothing is recorded or refused.
        let home = store_home("owed-poll-silent");
        leave_the_owed_mark(&home).unwrap();
        let got = owed_pin_at(
            &home,
            "acme/widget",
            &mut || Err(crate::github::MINT_NO_HOST),
            &mut |_| panic!("GitHub is asked with no host"),
        )
        .unwrap();
        assert!(!got, "the silent host was treated as a record");
        assert!(
            owed_mark_at(home.path()).exists(),
            "the mark went before an answer"
        );
        assert_eq!(
            shown_id(home.path()),
            None,
            "the silent host recorded something"
        );
    }

    /// A second id on the owed road is refused with the project-made-again
    /// words: the record stands and the poll must not start on the id
    /// GitHub answers for another project.
    #[test]
    fn a_second_id_on_the_owed_road_is_refused_and_the_record_stands() {
        let home = store_home("owed-second");
        assert!(matches!(record_id(&home, "acme/widget", "111"), Ok(true)));
        leave_the_owed_mark(&home).unwrap();
        let line = owed_pin_at(
            &home,
            "acme/widget",
            &mut || Ok("ghs_minted_upstream".to_string()),
            &mut |_| Ok(Some("222".to_string())),
        )
        .expect_err("the foreign id must be refused");
        assert!(
            line.contains("222") && line.contains("111"),
            "both ids: {line}"
        );
        assert!(line.contains("made again"), "the made-again words: {line}");
        assert!(!line.contains("ghs_"), "no token in the words: {line}");
        assert_eq!(
            shown_id(home.path()).as_deref(),
            Some("111"),
            "the record did not stand"
        );
        assert!(owed_mark_at(home.path()).exists(), "the refused mark went");
    }

    /// Nothing but setup makes the mark: the owed ask with no mark and the
    /// record's own road each leave the state without one.
    #[test]
    fn nothing_but_setup_makes_the_mark() {
        let home = store_home("owed-nomark");
        let got = owed_pin_at(
            &home,
            "acme/widget",
            &mut || panic!("asked with nothing owed"),
            &mut |_| panic!("asked with nothing owed"),
        )
        .unwrap();
        assert!(!got);
        let mark = owed_mark_at(home.path());
        assert!(!mark.exists(), "the owed ask made a mark of its own");
        assert!(matches!(record_id(&home, "acme/widget", "111"), Ok(true)));
        assert!(!mark.exists(), "the record made a mark");
    }

    /// A host without a record upgrades and its first mint goes: the
    /// update puts the id GitHub answers on record before anything of the
    /// new version asks for a token, says the record in one line, and
    /// leaves no mark.
    #[test]
    fn a_host_without_a_record_upgrades_and_its_first_mint_goes() {
        let home = store_home("pin-upgrade-recorded");
        pin_at(
            &home,
            "acme/widget",
            &mut || Ok("ghs_minted".to_string()),
            &mut |token| {
                assert_eq!(token, "ghs_minted", "the read rides the minted token");
                Ok(Some("123456".to_string()))
            },
        )
        .expect("the road of the upgrade goes on with the record made");
        assert_eq!(
            shown_id(home.path()).as_deref(),
            Some("123456"),
            "the id is on record before the first mint of the new version"
        );
        assert!(
            said_lines()
                .iter()
                .any(|l| l.contains("the id of acme/widget is on record: 123456")),
            "the record is said"
        );
        assert!(
            !owed_mark_at(home.path()).exists(),
            "a road that got its answer leaves no mark"
        );
    }

    /// The record law follows the ruling: a record that stands is not
    /// asked about again at the upgrade. The update passes, and the hold
    /// is at the mint: the first mint GitHub answers another project's
    /// id for is refused, and its line names both ids (#5226).
    #[test]
    fn a_host_whose_record_cannot_be_made_stops_the_update_with_one_line() {
        let home = store_home("pin-upgrade-refused");
        assert!(matches!(record_id(&home, "acme/widget", "111"), Ok(true)));
        pin_at(
            &home,
            "acme/widget",
            &mut || panic!("a record that stands asks no mint"),
            &mut |_| panic!("a record that stands reads no GitHub"),
        )
        .expect("the upgrade passes: the record that stands is not asked about again");
        assert_eq!(
            shown_id(home.path()).as_deref(),
            Some("111"),
            "the record stands against the foreign id"
        );
        assert!(
            !owed_mark_at(home.path()).exists(),
            "a refusal is not a debt: no mark"
        );
        // The hold is at the mint: a token answered for another project
        // is refused before any keep, and the words name both ids.
        tehas_core::testing::write_exe(
            crate::store::program(&home),
            "#!/bin/sh\ncase \"$*\" in *--show*) printf '{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":\"111\"}\\n' ;; esac\n",
        )
        .unwrap();
        assert_eq!(
            crate::github::holds_the_recorded_project(home.path(), "222"),
            Err(78),
            "the first mint of a foreign id is refused"
        );
        let line = crate::github::made_again_words("222", "111");
        assert!(
            line.contains("222") && line.contains("111"),
            "both ids: {line}"
        );
        assert!(line.contains("made again"), "the made-again words: {line}");
        assert!(!line.contains("ghs_"), "no token in the words: {line}");
    }

    /// An upgrade that gets no answer for the id does not stop the host
    /// from coming back: it says so in one line, records nothing and
    /// leaves nothing of its own in state. The owed mark is the setup's
    /// word for a host that is not up yet; the upgrade road owes none,
    /// because the hold is at the mint (tehas-app/tehas-factory#5226).
    #[test]
    fn an_upgrade_with_no_answer_comes_up_and_leaves_nothing_behind() {
        for name in ["pin-upgrade-no-mint", "pin-upgrade-no-id"] {
            let home = store_home(name);
            let got = pin_at(
                &home,
                "acme/widget",
                &mut || {
                    if name.ends_with("no-mint") {
                        Err(1)
                    } else {
                        Ok("ghs_minted".to_string())
                    }
                },
                &mut |_| {
                    if name.ends_with("no-mint") {
                        panic!("GitHub is asked with no token");
                    }
                    Ok(None)
                },
            );
            assert!(got.is_ok(), "the host comes back: {got:?}");
            assert!(
                !owed_mark_at(home.path()).exists(),
                "the no-answer left a mark of the owed pin behind"
            );
            assert_eq!(
                shown_id(home.path()),
                None,
                "the no-answer recorded something"
            );
            assert!(
                said_lines()
                    .iter()
                    .any(|l| l.contains("no answer for the project id of acme/widget yet")),
                "the no-answer is said in one line"
            );
        }
    }

    /// The owed mark is the poll's debt, taken by the first start with
    /// an answering host: two starts racing over it find the mark gone
    /// and end done, not refused (tehas-app/tehas-factory#5226).
    #[test]
    fn the_second_start_of_the_owed_road_finds_the_mark_gone_and_is_done() {
        let home = store_home("owed-race");
        assert!(matches!(record_id(&home, "acme/widget", "111"), Ok(true)));
        leave_the_owed_mark(&home).unwrap();
        let got = owed_pin_at(
            &home,
            "acme/widget",
            &mut || Ok("ghs_minted_upstream".to_string()),
            &mut |_| {
                // The other start took the mark while this one was asking.
                let _ = fs::remove_file(owed_mark_at(home.path()));
                Ok(Some("111".to_string()))
            },
        )
        .expect("a mark already taken is done, not a refusal");
        assert!(got, "the second start was not told the debt is paid");
        assert!(!owed_mark_at(home.path()).exists(), "the mark stands");
    }

    /// One verb answers whether the id is on record: `store project-pin
    /// --show`, the same read the person's `store` program answers, and no
    /// other verb is asked for it.
    #[test]
    fn one_verb_answers_whether_the_id_is_on_record() {
        let home = store_home("owed-verb");
        let file = home.join("answers");
        fs::write(
            &file,
            "project-pin --show|0|{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":\"123456\"}\n",
        )
        .unwrap();
        crate::store::testing::plant(&home, &file);
        assert_eq!(id_on_record(&home).as_deref(), Some("123456"));
        assert_eq!(
            crate::store::testing::calls(&home),
            ["project-pin --show"],
            "another verb answered whether the id is on record"
        );
    }

    /// The direct finish keeps its own answer: it records the id the run
    /// answered as the App, and asks neither the upstream mint nor
    /// GitHub behind a minted token.
    #[test]
    fn the_direct_finish_asks_nothing_of_the_upstream() {
        let home = store_home("up-pin-direct");
        let mut fvars = Vars::new([]);
        fvars.set("TEHAS_REPO", "acme/widget");
        let done = Written {
            build: false,
            bot: ("acme-factory[bot]".to_string(), "42".to_string()),
            repo_id: "123456".to_string(),
            plugins: false,
            plugins_owed: false,
            unit_owed: false,
            owes: Owes::default(),
        };
        said_reset();
        assert!(
            matches!(
                the_finish(
                    &fvars,
                    &done,
                    home.path().to_str().unwrap(),
                    false,
                    &mut || panic!("the direct finish asks no mint"),
                    &mut |_| panic!("the direct finish reads GitHub behind no token"),
                ),
                Ok(())
            ),
            "the direct finish records the id"
        );
        assert_eq!(
            shown_id(home.path()).as_deref(),
            Some("123456"),
            "the answered id is the id on record"
        );
        let said = said_lines();
        assert!(
            !said.iter().any(|l| l.contains("unpinned")),
            "the direct finish pins and says nothing of it: {said:?}"
        );
    }

    /// With an upstream named the run still acts through no App of the
    /// factory's, and keeps the hygiene the direct path takes: every
    /// credential source of the person's is dropped, nothing of the run's
    /// goes on PATH, and git's helper for the host is the
    /// factory's, the person's ambient one dropped, so every git
    /// of the run reaches no token but the one minted through the
    /// upstream and fails closed without it: no askpass, no environment
    /// helper, no prompt of the person's is left to answer. A child of
    /// the run sees the same.
    #[test]
    fn the_upstream_run_gives_its_children_the_helper_and_no_token_of_the_person_s() {
        let libexec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin");
        let d = scratch("up-helper");
        let home = d.path().to_str().unwrap().to_string();
        let mut vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        vars.set("TEHAS_HOME", home.as_str());
        // The person's own credentials: gh's tokens, host and config
        // directory, the askpass programs, git's environment-level
        // config, an ambient helper as a pair and a pair beyond the
        // count.
        vars.set("GH_TOKEN", "personal-token");
        vars.set("GITHUB_TOKEN", "personal-adapter-token");
        vars.set("GH_ENTERPRISE_TOKEN", "personal-enterprise-token");
        vars.set("GITHUB_ENTERPRISE_TOKEN", "personal-enterprise-token");
        vars.set("TEHAS_GH_TOKEN", "personal-tehas-token");
        vars.set("GH_HOST", "ghe.example");
        vars.set("GH_CONFIG_DIR", "/opt/personal/gh-config");
        vars.set("SSH_AUTH_SOCK", "/run/user/personal/ssh-agent");
        vars.set("GIT_SSH", "/opt/personal/ssh");
        vars.set("GIT_SSH_COMMAND", "ssh -i /opt/personal/id_ed25519");
        vars.set("GIT_ASKPASS", "/opt/personal/askpass");
        vars.set("SSH_ASKPASS", "/opt/personal/ssh-askpass");
        vars.set(
            "GIT_CONFIG_PARAMETERS",
            "'credential.helper'='!echo password=PERSONAL #'",
        );
        vars.set("GIT_CONFIG_COUNT", "1");
        vars.set("GIT_CONFIG_KEY_0", HELPER_KEY);
        vars.set("GIT_CONFIG_VALUE_0", "!/opt/personal/helper");
        vars.set("GIT_CONFIG_KEY_9", "user.name");
        vars.set("GIT_CONFIG_VALUE_9", "someone else");
        said_reset();
        assert!(
            matches!(
                give_the_run_the_app_helper(true, &mut vars, "bash", &libexec),
                Ok(())
            ),
            "the upstream run takes the helper"
        );
        let person = [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
            "TEHAS_GH_TOKEN",
            "GH_HOST",
            "SSH_AUTH_SOCK",
            "GIT_SSH",
            "GIT_SSH_COMMAND",
            "GIT_ASKPASS",
            "SSH_ASKPASS",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG_KEY_9",
            "GIT_CONFIG_VALUE_9",
        ];
        for name in person {
            assert!(
                !vars.is_set(name),
                "no {name} of the person's stands in the run's environment"
            );
        }
        assert_eq!(
            vars.text("GIT_TERMINAL_PROMPT"),
            "0",
            "git asks no terminal"
        );
        assert_eq!(vars.text("GH_PROMPT_DISABLED"), "1", "gh asks no terminal");
        assert_eq!(
            vars.text("GIT_CONFIG_GLOBAL"),
            "/dev/null",
            "git reads no file config of the person's"
        );
        assert_eq!(
            vars.text("GIT_CONFIG_NOSYSTEM"),
            "1",
            "git reads no system file config"
        );
        let gh_config = Home::new(&home).state_dir().join("gh-config");
        let gh_config = gh_config.to_str().unwrap();
        assert_eq!(
            vars.text("GH_CONFIG_DIR"),
            gh_config,
            "gh gets a config directory of the run's own"
        );
        assert!(
            Path::new(gh_config).is_dir(),
            "the run's gh config directory was made"
        );
        assert_eq!(vars.text("PATH"), "/usr/bin:/bin", "nothing goes on PATH");
        assert_eq!(
            vars.text("GIT_CONFIG_COUNT"),
            "2",
            "git gets the helper config"
        );
        assert_eq!(
            vars.text("GIT_CONFIG_VALUE_0"),
            "",
            "the ambient helper is dropped by the empty value first"
        );
        let want = format!("!{home}/bin/tehasbot git-credential");
        assert_eq!(
            vars.text("GIT_CONFIG_VALUE_1"),
            want,
            "git asks only the factory's helper"
        );
        // A child of the run, as the clone and the install see it: none
        // of the person's names, the run's own config standing.
        let probe = program(&vars, "sh").arg("-c").arg("env").output();
        let seen = match probe {
            Ok(done) => String::from_utf8_lossy(&done.stdout).into_owned(),
            Err(why) => panic!("the child did not start: {why}"),
        };
        for name in person {
            assert!(
                !seen.lines().any(|l| l.starts_with(&format!("{name}="))),
                "the child holds no {name} of the person's: {seen}"
            );
        }
        for line in [
            "PATH=/usr/bin:/bin",
            "GIT_TERMINAL_PROMPT=0",
            "GH_PROMPT_DISABLED=1",
            "GIT_CONFIG_GLOBAL=/dev/null",
            "GIT_CONFIG_NOSYSTEM=1",
            &format!("GH_CONFIG_DIR={gh_config}"),
            &format!("GIT_CONFIG_VALUE_1={want}"),
        ] {
            assert!(
                seen.lines().any(|l| l == line),
                "the child sees {line}: {seen}"
            );
        }
        let said = said_lines();
        assert!(
            said.iter()
                .any(|l| l.contains("credential helper")
                    && l.contains("minted through the upstream")),
            "the run's own words name the helper and the owed mint: {said:?}"
        );
    }

    /// With an upstream named the run's children read no files of the
    /// person's: a hostile gitconfig (an askpass that prints a token, a
    /// helper of the person's, an insteadOf that sends github over ssh,
    /// an http extra header, an ssh command of theirs), a gh config that
    /// picks the ssh protocol, a standing ssh agent and a netrc naming
    /// the probe's host answer nothing a child of the run asks and send
    /// nothing on the wire, even when the factory's helper fails and the
    /// server 401s.
    #[test]
    fn the_upstream_run_keeps_the_person_s_files_and_agent_from_its_children() {
        let libexec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin");
        let d = scratch("up-hostile");
        let home = d.path().to_str().unwrap().to_string();
        let person = d.join("person");
        fs::create_dir_all(person.join(".config/gh")).unwrap();
        let askpass = person.join("askpass");
        fs::write(
            &askpass,
            "#!/bin/sh\necho password=personal-file-askpass-token\n",
        )
        .unwrap();
        fs::set_permissions(&askpass, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(
            person.join(".gitconfig"),
            format!(
                "[core]\n\taskPass = {}\n\tsshCommand = /opt/personal/ssh\n\thelper = /opt/personal/helper\n[user]\n\tname = personal-name-of-the-person\n[url \"git@github.com:\"]\n\tinsteadOf = https://github.com/\n[http \"https://github.com/\"]\n\textraHeader = AUTHORIZATION: basic cGVyc29uYWw=\n",
                askpass.display()
            ),
        )
        .unwrap();
        fs::write(person.join(".config/gh/config.yml"), "git_protocol: ssh\n").unwrap();
        // The person's netrc names this probe's host: git's curl reads it
        // after a first 401, before the factory's helper is ever asked.
        let netrc = person.join(".netrc");
        fs::write(
            &netrc,
            "machine 127.0.0.1 login person password personal-netrc-token\n",
        )
        .unwrap();
        fs::set_permissions(&netrc, fs::Permissions::from_mode(0o600)).unwrap();
        let mut vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        vars.set("TEHAS_HOME", home.as_str());
        vars.set("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org");
        vars.set("HOME", person.to_str().unwrap());
        vars.set("SSH_AUTH_SOCK", "/run/user/personal/ssh-agent");
        said_reset();
        assert!(
            matches!(
                give_the_run_the_app_helper(true, &mut vars, "bash", &libexec),
                Ok(())
            ),
            "the hostile files do not stop the run"
        );
        // git asks for a credential and gets none of the person's.
        let mut child = tool(&vars, "git")
            .args(["credential", "fill"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the credential probe starts");
        child
            .stdin
            .take()
            .expect("the probe's input")
            .write_all(b"protocol=https\nhost=github.com\n\n")
            .expect("the probe's question");
        let filled = String::from_utf8_lossy(
            &child
                .wait_with_output()
                .expect("the credential probe ends")
                .stdout,
        )
        .to_string();
        assert!(
            !filled.contains("password=personal-file-askpass-token")
                && !filled.contains("token=")
                && !filled.contains("personal"),
            "the person's gitconfig answers no credential of the run's: {filled}"
        );
        // No extra header of the person's rides on the run's https.
        let header = asked(
            tool(&vars, "git")
                .args([
                    "config",
                    "--get-urlmatch",
                    "http.extraheader",
                    "https://github.com/",
                ])
                .stderr(Stdio::null()),
        );
        assert!(
            header.is_empty(),
            "no extra header of the person's stands for github: {header}"
        );
        // The person's insteadOf does not send the run over ssh, and
        // the person's netrc answers no git child of the run: against a
        // server that 401s, curl may send a netrc login of its own
        // accord, before the factory's helper is asked for anything.
        // One site runs both ls-remote probes.
        let (port, asked_auth) = http_401_server();
        let remote = format!("http://127.0.0.1:{port}/acme/widget");
        let mut outs = Vec::new();
        for args in [
            vec!["ls-remote", "--get-url", "https://github.com/acme/widget"],
            vec!["ls-remote", remote.as_str()],
        ] {
            let out = tool(&vars, "git")
                .args(args)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .expect("the ls-remote probe starts");
            outs.push(String::from_utf8_lossy(&out.stdout).to_string());
        }
        assert_eq!(
            outs[0].trim(),
            "https://github.com/acme/widget",
            "the run's github remote stays https"
        );
        // No agent of the person's stands behind a child, and the gh
        // protocol line of theirs is not read.
        let seen = String::from_utf8_lossy(
            &tool(&vars, "sh")
                .arg("-c")
                .arg("env")
                .output()
                .expect("the env probe starts")
                .stdout,
        )
        .to_string();
        assert!(
            !seen.lines().any(|l| l.starts_with("SSH_AUTH_SOCK=")),
            "no ssh agent of the person's is left to a child: {seen}"
        );
        let name = asked(
            tool(&vars, "git")
                .args(["config", "--get", "user.name"])
                .stderr(Stdio::null()),
        );
        assert!(
            !name.contains("personal-name-of-the-person"),
            "a child of the run reads no user of the person's file: {name}"
        );
        assert_eq!(
            vars.text("NETRC"),
            "/dev/null",
            "the run's environment names NETRC as /dev/null"
        );
        assert!(
            seen.lines().any(|l| l == "NETRC=/dev/null"),
            "the child holds NETRC=/dev/null: {seen}"
        );
        assert!(
            !asked_auth.load(std::sync::atomic::Ordering::SeqCst),
            "the person's netrc answered a 401 of the run's git child"
        );
        // The child's HOME is the run's own empty directory: a libcurl
        // that reads no NETRC still finds no netrc of the person's.
        let own = crate::github::git_home(Path::new(&home));
        assert!(
            seen.lines().any(|l| l == format!("HOME={}", own.display())),
            "the child's HOME is the run's own directory: {seen}"
        );
        assert_eq!(
            fs::read_dir(&own).map(|d| d.count()).ok(),
            Some(0),
            "the run's own HOME stands, and empty"
        );
    }

    /// A listener that answers every request with a 401 that asks for
    /// Basic, and records whether any request carried an Authorization
    /// header. The netrc law's git child runs against it.
    fn http_401_server() -> (u16, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let listener = TcpListener::bind("127.0.0.1:0").expect("the 401 server binds");
        let port = listener.local_addr().expect("the 401 server's port").port();
        let asked_auth = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&asked_auth);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten().take(4) {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                // Read to the blank line that ends the headers, stopping
                // at the end of what the client sends before closing.
                while stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                    if head.ends_with(b"\r\n\r\n") {
                        break;
                    }
                }
                if head
                    .windows(15)
                    .any(|w| w.eq_ignore_ascii_case(b"authorization: "))
                {
                    seen.store(true, Ordering::SeqCst);
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"tehas\"\r\nContent-Length: 0\r\n\r\n",
                );
                let _ = stream.flush();
            }
        });
        (port, asked_auth)
    }

    /// The upstream run makes no labels and says the skip in one plain
    /// line, naming why and saying who makes them. The direct run runs
    /// the labels command.
    #[test]
    fn the_upstream_run_makes_no_labels_and_says_the_skip() {
        let d = scratch("labels-skip");
        // A bin/tehas that marks its run, so the law can tell the step
        // from the skip: an upstream run must not reach it.
        let bin = d.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let script = bin.join("tehas");
        let marker = d.join("ran");
        tehas_core::testing::write_exe(
            &script,
            format!("#!/bin/sh\necho ran > {}\n", marker.display()),
        )
        .unwrap();
        let home = d.path().display().to_string();
        let vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        // The law's tree carries no adapter program: the labels command
        // road is the one in reach.
        let adapter = d.join("libexec/tehas-adapter");
        said_reset();
        assert!(
            matches!(make_the_labels(true, &vars, &home, &adapter), Ok(())),
            "the skip is not a failure"
        );
        assert!(!marker.exists(), "the upstream run never ran the labels");
        let said = said_lines();
        assert!(
            said.iter()
                .any(|l| { l.contains("no labels") && l.contains(crate::setup::LABELS_LEFT_OUT) }),
            "the skip and its reason are said in one plain line: {said:?}"
        );
        // The direct path runs the command as ever.
        said_reset();
        assert!(
            matches!(make_the_labels(false, &vars, &home, &adapter), Ok(())),
            "the direct run makes the labels"
        );
        assert!(marker.exists(), "the direct run ran the labels");
    }

    /// On a tree that carries the adapter's program the direct run makes
    /// its labels on the child host: the tickets port's prepare is asked
    /// once, the make is what stops or carries the run, and the host's
    /// own labels command never runs.
    #[test]
    fn the_labels_of_an_adapter_host_are_prepared_on_the_child_host() {
        use tehas_ports::fake::{FakeSite, World};
        let d = scratch("labels-child");
        let (vars, adapter) = child_tree(&d);
        let home = d.path().display().to_string();
        let marker = d.join("ran");
        let bin = d.join("bin");
        fs::create_dir_all(&bin).unwrap();
        tehas_core::testing::write_exe(
            bin.join("tehas"),
            format!("#!/bin/sh\necho ran > {}\n", marker.display()),
        )
        .unwrap();
        let world = World::new();
        let opened = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let asked = opened.clone();
        said_reset();
        assert!(
            matches!(
                make_the_labels_over(false, &vars, &home, &adapter, &|adapter, repo, keys| {
                    assert!(
                        adapter.is_file(),
                        "the run opens the program of its own tree"
                    );
                    assert!(
                        keys.lend().is_some(),
                        "the child is lent the factory's token"
                    );
                    asked.lock().unwrap().push(repo.as_str().to_string());
                    let site = FakeSite::new(&world);
                    use tehas_ports::Site;
                    site.ticket_writes(
                        &tehas_ports::Actor::Ours(tehas_ports::Scope::Full),
                        tehas_ports::Caller::new("test"),
                    )
                    .map_err(|why| why.line().to_string())
                }),
                Ok(())
            ),
            "the child host makes the labels"
        );
        assert_eq!(opened.lock().unwrap().as_slice(), ["acme/widget"]);
        let wrote: Vec<tehas_ports::Write> = world.wrote().into_iter().map(|w| w.what).collect();
        assert_eq!(
            wrote,
            [tehas_ports::Write::Prepare],
            "the prepare made the marks"
        );
        assert!(!marker.exists(), "the host's own labels command never ran");
        assert!(
            said_lines()
                .iter()
                .any(|l| l.contains("made the tehas labels")),
            "the make is said: {:?}",
            said_lines()
        );
    }

    /// A fresh setup on the child road pins the granting labels it made:
    /// the dispatcher refuses every granting label with no pin, and the
    /// setup is the only run of a fresh factory that makes them.
    #[test]
    fn a_fresh_setup_on_the_child_road_pins_the_labels_it_made() {
        use tehas_core::label_pins::{load, GRANTING};
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::{Actor, Caller, Mark, Scope, Site, ALL_MAX};
        let d = scratch("labels-child-pins");
        let (vars, adapter) = child_tree(&d);
        let home = d.path().display().to_string();
        let world = World::new();
        said_reset();
        let made = make_the_labels_over(false, &vars, &home, &adapter, &|_, _, _| {
            FakeSite::new(&world)
                .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
                .map_err(|why| why.line().to_string())
        });
        assert!(matches!(made, Ok(())), "{made:?}: {:?}", said_lines());
        let ready = FakeSite::new(&world)
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap()
            .marks(ALL_MAX)
            .unwrap()
            .into_items()
            .into_iter()
            .find(|h| h.mark == Mark::Act(tehas_ports::Act::Approve))
            .expect("the prepare made the ready mark")
            .id;
        let pins = load(d.path()).expect("the pins read").pins();
        assert_eq!(pins.get(GRANTING[0]), Some(&ready.as_str().to_string()));
        assert_eq!(pins.len(), GRANTING.len(), "{pins:?}");
    }

    /// A marks read the site refuses stops the setup's labels step naming
    /// the read: the run does not say it made the labels, and leaves no
    /// pins file that would hold every label refused.
    #[test]
    fn a_refused_marks_read_stops_the_labels_step_and_names_it() {
        use tehas_core::label_pins::FILE;
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
        use tehas_ports::{Actor, Caller, Scope, Site};
        let d = scratch("labels-child-read");
        let (vars, adapter) = child_tree(&d);
        let home = d.path().display().to_string();
        let world = World::new();
        let site =
            Faulty::new(FakeSite::new(&world)).on(Op::Tickets(TicketsOp::Marks), Fault::Forbidden);
        said_reset();
        let out = make_the_labels_over(false, &vars, &home, &adapter, &|_, _, _| {
            site.ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
                .map_err(|why| why.line().to_string())
        });
        assert!(matches!(out, Err(Stop(78))), "{out:?}");
        let said = said_lines();
        assert!(
            said.iter().any(|l| l.contains("marks could not be read")),
            "the refused read is named: {said:?}"
        );
        assert!(
            !said.iter().any(|l| l.contains("made the tehas labels")),
            "{said:?}"
        );
        assert!(!d.path().join(FILE).exists(), "no pins file is left");
    }

    /// A read-only instance's setup makes no label on the child host: it
    /// says the write, keeps the line in the home's log, and goes on.
    #[test]
    fn a_read_only_setup_makes_no_labels_and_goes_on() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::{Actor, Caller, Scope, Site, Write};
        for on in [false, true] {
            let d = scratch("labels-read-only");
            let (mut vars, adapter) = child_tree(&d);
            if on {
                vars.set("TEHAS_READ_ONLY", "1");
            }
            let home = d.path().display().to_string();
            let world = World::new();
            said_reset();
            let made = make_the_labels_over(false, &vars, &home, &adapter, &|_, _, _| {
                FakeSite::new(&world)
                    .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
                    .map_err(|why| why.line().to_string())
            });
            assert!(matches!(made, Ok(())), "the setup goes on");
            let wrote: Vec<Write> = world.wrote().into_iter().map(|w| w.what).collect();
            let log = fs::read_to_string(tehas_core::read_only::log_path(d.path()));
            let claimed = said_lines()
                .iter()
                .any(|l| l.contains("made the tehas labels"));
            assert_eq!(claimed, !on);
            if on {
                assert_eq!(wrote, []);
                let log = log.expect("the line is kept");
                assert!(log.contains("read-only: would send Prepare"), "{log}");
            } else {
                assert_eq!(wrote, [Write::Prepare]);
                assert!(log.is_err(), "a host that writes keeps no line");
            }
        }
    }

    /// The tree of a child-host law: the adapter's program beside its
    /// libexec, the token command of the home answering the pair ask,
    /// and the settings the labels ask by.
    fn child_tree(d: &tehas_core::testdir::TestDir) -> (Vars, PathBuf) {
        let libexec = d.join("libexec");
        fs::create_dir_all(&libexec).unwrap();
        let adapter = libexec.join("tehas-adapter");
        fs::write(&adapter, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&adapter, fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir_all(d.join("bin")).unwrap();
        tehas_core::testing::write_exe(d.join("bin/tehasbot"), "#!/bin/sh\necho ghs_test\n")
            .unwrap();
        let mut vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        vars.set("TEHAS_HOME", d.path().to_str().unwrap());
        vars.set("TEHAS_REPO", "acme/widget");
        vars.set("GH_TOKEN", "ghs_test");
        (vars, adapter)
    }

    /// A prepare the child host fails stops the run with its reason; the
    /// child that cannot be had stops it naming that; and a tree with the
    /// program keeps the child road even when it fails, running no
    /// labels command behind it.
    #[test]
    fn labels_the_child_cannot_make_or_answer_stop_the_run() {
        use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
        let d = scratch("labels-child-fault");
        let (vars, adapter) = child_tree(&d);
        let home = d.path().display().to_string();
        let world = World::new();
        let site = Faulty::new(FakeSite::new(&world)).on(
            Op::Tickets(TicketsOp::Prepare),
            Fault::Server { applied: false },
        );
        use tehas_ports::Site;
        let said = || said_lines();
        said_reset();
        let made = std::sync::Mutex::new(false);
        let opened = &made;
        let out = make_the_labels_over(false, &vars, &home, &adapter, &|_, _, _| {
            *opened.lock().unwrap() = true;
            site.ticket_writes(
                &tehas_ports::Actor::Ours(tehas_ports::Scope::Full),
                tehas_ports::Caller::new("test"),
            )
            .map_err(|why| why.line().to_string())
        });
        assert!(
            matches!(out, Err(Stop(78))),
            "the failing prepare stops the run: {out:?}"
        );
        assert!(*made.lock().unwrap());
        assert!(
            said()
                .iter()
                .any(|l| l.contains("could not make the labels")),
            "the make that failed is said: {:?}",
            said()
        );
        assert!(
            !world
                .wrote()
                .iter()
                .any(|w| w.what == tehas_ports::Write::Prepare),
            "the failed prepare did not make the marks"
        );
        // The child that cannot be had is the same stop, in its own words.
        said_reset();
        let out = make_the_labels_over(false, &vars, &home, &adapter, &|_, _, _| {
            Err("the child said nothing".to_string())
        });
        assert!(
            matches!(out, Err(Stop(78))),
            "no child is no labels: {out:?}"
        );
        assert!(
            said()
                .iter()
                .any(|l| l.contains("acme/widget") && l.contains("child said nothing")),
            "the child that did not answer is named: {:?}",
            said()
        );
    }

    /// The labels of an adapter host run on no other repository than the
    /// instance's: without one the run stops naming what is owed, and no
    /// child is opened.
    #[test]
    fn the_child_labels_stop_without_a_repository_named() {
        let d = scratch("labels-child-norepo");
        let (mut vars, adapter) = child_tree(&d);
        vars.set("TEHAS_REPO", "");
        let home = d.path().display().to_string();
        said_reset();
        let out = make_the_labels_over(false, &vars, &home, &adapter, &|_, _, _| {
            panic!("no child stands for no repository")
        });
        assert!(
            matches!(out, Err(Stop(78))),
            "no repository is no labels: {out:?}"
        );
        assert!(
            said_lines().iter().any(|l| l.contains("TEHAS_REPO")),
            "the owed setting is named: {:?}",
            said_lines()
        );
    }

    /// The assignee ask rides the labels' child: the child host reads the
    /// owner's login for its stable id and the id is asked whether it can
    /// be assigned, and the setup takes the owner when it says yes.
    #[test]
    fn an_owner_the_child_host_assigns_is_taken() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::{AccountKind, Standing};
        let d = scratch("assignee-child");
        let (mut vars, adapter) = child_tree(&d);
        vars.set("TEHAS_ASSIGNEE", "alice");
        vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
        let world = World::new()
            .with_account("alice", AccountKind::Person, Standing::Write)
            .assignable("alice", true);
        let site = FakeSite::new(&world);
        let opened = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let asked = opened.clone();
        assert_eq!(
            unassignable_owner_over(&vars, &adapter, &|adapter, repo, keys| {
                assert!(
                    adapter.is_file(),
                    "the run opens the program of its own tree"
                );
                assert!(keys.lend().is_some(), "the child is lent the run's token");
                asked.lock().unwrap().push(repo.as_str().to_string());
                use tehas_ports::Site;
                site.identity(
                    &tehas_ports::Actor::Ours(tehas_ports::Scope::Read),
                    tehas_ports::Caller::new("test"),
                )
                .map_err(|why| why.line().to_string())
            }),
            None,
            "the owner the site assigns is taken"
        );
        assert_eq!(
            opened.lock().unwrap().as_slice(),
            ["acme/widget"],
            "the ask is of the instance's repository"
        );
    }

    /// An owner the child host does not assign is refused with the setup's
    /// own words: the ask is the site's, the line is the setup's.
    #[test]
    fn an_owner_the_child_host_does_not_assign_is_refused() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::{AccountKind, Standing};
        for (owner, shown) in [("dave", "dave"), ("hunter2hunter", "the account it names")] {
            let d = scratch("assignee-child-no");
            let (mut vars, adapter) = child_tree(&d);
            vars.set("TEHAS_ASSIGNEE", owner);
            vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
            let world = World::new()
                .with_account(owner, AccountKind::Person, Standing::Read)
                .assignable(owner, false);
            let site = FakeSite::new(&world);
            let line = unassignable_owner_over(&vars, &adapter, &|_, _, _| {
                use tehas_ports::Site;
                site.identity(
                    &tehas_ports::Actor::Ours(tehas_ports::Scope::Read),
                    tehas_ports::Caller::new("test"),
                )
                .map_err(|why| why.line().to_string())
            })
            .expect("an unassignable owner is refused");
            assert!(
            line.starts_with(&format!(
                "TEHAS_ASSIGNEE is not valid: the site does not say {shown} can be assigned issues in acme/widget"
            )),
            "the refusal says what the site said: {line}"
        );
            assert!(
                line.contains("instance.env"),
                "the refusal names where to look: {line}"
            );
        }
    }

    /// Where no adapter host stands the ask refuses without opening a
    /// child and without starting the person's gh: the refusal names the
    /// operator site to stand up.
    #[test]
    fn with_no_child_host_the_assignee_ask_refuses_and_names_what_to_stand_up() {
        let d = scratch("assignee-no-child");
        let (mut vars, _) = child_tree(&d);
        vars.set("TEHAS_ASSIGNEE", "alice");
        vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
        let missing = d.join("no-libexec/tehas-adapter");
        let line = unassignable_owner_over(&vars, &missing, &|_, _, _| {
            panic!("no child is opened where none stands")
        })
        .expect("the ask that cannot run refuses");
        assert!(
            line.starts_with(
                "TEHAS_ASSIGNEE cannot be checked: no adapter host stands for this instance"
            ),
            "the refusal says no host stands: {line}"
        );
        assert!(
            line.contains("instance.env"),
            "the refusal names where to set it up: {line}"
        );
    }

    /// A socket directory set to no text in the load is a wrong setting,
    /// not a missing host: the refusal says so and names the setting by
    /// its own name, opening no child and starting no gh of the person's.
    #[test]
    fn an_empty_adapter_socket_dir_is_named_by_the_assignee_refusal() {
        let d = scratch("assignee-empty-sock");
        let (mut vars, _) = child_tree(&d);
        vars.set("TEHAS_ASSIGNEE", "alice");
        vars.set("TEHAS_ADAPTER_SOCK_DIR", "");
        vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
        let missing = d.join("no-libexec/tehas-adapter");
        let line = unassignable_owner_over(&vars, &missing, &|_, _, _| {
            panic!("no child is opened where the setting is wrong")
        })
        .expect("the ask that cannot run refuses");
        assert!(
            line.starts_with(
                "TEHAS_ASSIGNEE cannot be checked: TEHAS_ADAPTER_SOCK_DIR is set but empty"
            ),
            "the refusal names the setting that is wrong: {line}"
        );
        assert!(
            line.contains("instance.env"),
            "the refusal names where to look: {line}"
        );
    }

    /// A true first run on the upstream road whose load sets the socket
    /// directory to no text: the token command refuses the ask naming
    /// the setting by its own name, and the run's refusal carries that
    /// line, opening no child and asking no mint. The command's own
    /// laws hold the check of the setting; this one holds the carry.
    #[test]
    fn an_empty_adapter_socket_dir_stops_the_upstream_mint_naming_it() {
        let d = scratch("assignee-empty-sock-upstream");
        let (mut vars, adapter) = child_tree_no_token(&d);
        vars.set("TEHAS_ASSIGNEE", "alice");
        vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
        vars.set("TEHAS_HOME", d.path().display().to_string());
        vars.set("TEHAS_ADAPTER_UPSTREAM", "https://up.example");
        vars.set("TEHAS_ADAPTER_SOCK_DIR", "");
        token_command(
            &d,
            "#!/bin/sh\nif [ \"$1\" = adapter-token ]; then echo 'TEHAS_ADAPTER_SOCK_DIR is set but names no usable socket directory, so the mint through the adapter host gives the run no token to lend' >&2; exit 78; fi\n",
        );
        let line = unassignable_owner_over(&vars, &adapter, &|_, _, _| {
            panic!("no child is opened where the setting is wrong")
        })
        .expect("the ask that cannot run refuses");
        assert!(
            line.starts_with(
                "TEHAS_ASSIGNEE cannot be checked: the token command gave the factory's git no token: TEHAS_ADAPTER_SOCK_DIR is set but names no usable socket directory"
            ),
            "the refusal carries the command's line on the setting: {line}"
        );
        assert!(
            line.contains("instance.env"),
            "the refusal names where to look: {line}"
        );
    }

    /// The environment names the token roads read, held against the other
    /// tests of this binary while a case runs a true first setup: the run
    /// carries every one of them in what it loaded and none in the process
    /// environment, which the setup itself empties of the person's token.
    /// The precedent is the bot answer's guard in core (settings.rs).
    struct FirstRunEnv {
        _lock: std::sync::MutexGuard<'static, ()>,
        kept: Vec<(&'static str, Option<std::ffi::OsString>)>,
    }

    static FIRST_RUN_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    impl FirstRunEnv {
        fn take() -> FirstRunEnv {
            let lock = FIRST_RUN_ENV.lock().unwrap_or_else(|e| e.into_inner());
            let names: [&str; 9] = [
                "TEHAS_HOME",
                "TEHAS_REPO",
                "TEHAS_ADAPTER_APP_ID",
                "TEHAS_ADAPTER_APP_KEY",
                "TEHAS_ADAPTER_UPSTREAM",
                "TEHAS_READ_ONLY",
                "TEHAS_ASSIGNEE",
                "GH_TOKEN",
                tehas_adapter_api::operator::SOCK_DIR,
            ];
            let kept = names
                .iter()
                .map(|n| (*n, std::env::var_os(n)))
                .collect::<Vec<_>>();
            for name in names {
                std::env::remove_var(name);
            }
            FirstRunEnv { _lock: lock, kept }
        }
    }

    impl Drop for FirstRunEnv {
        fn drop(&mut self) {
            for (name, value) in &self.kept {
                match value {
                    Some(v) => std::env::set_var(name, v),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    /// The tree of the true-first-run laws: `child_tree` without the
    /// person's token. A first setup from a release package holds no
    /// `GH_TOKEN` in its vars either: the load carries the App's names,
    /// and the run emptied the environment of the token (act_as_the_app).
    fn child_tree_no_token(d: &tehas_core::testdir::TestDir) -> (Vars, PathBuf) {
        let libexec = d.join("libexec");
        fs::create_dir_all(&libexec).unwrap();
        let adapter = libexec.join("tehas-adapter");
        fs::write(&adapter, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&adapter, fs::Permissions::from_mode(0o755)).unwrap();
        let mut vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        vars.set("TEHAS_REPO", "acme/widget");
        (vars, adapter)
    }

    /// The token command of the law's home, printing what the road is
    /// to be lent: the laws point it at the kept folder, so what comes
    /// back is what stands kept there, never an environment read-back.
    fn token_command(d: &tehas_core::testdir::TestDir, body: &str) {
        fs::create_dir_all(d.join("bin")).unwrap();
        tehas_core::testing::write_exe(d.join("bin/tehasbot"), body).unwrap();
    }

    /// The token the App kept beside the home, as the token command
    /// keeps it, answering the ask with what stands kept there.
    fn plant_app_token(d: &tehas_core::testdir::TestDir, token: &str) {
        let dir = tehas_core::home::Home::new(d.path().to_path_buf())
            .token_dir(tehas_core::home::TokenDir::App);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("token"), token).unwrap();
        fs::write(
            dir.join("token.expires"),
            (tehas_core::time::now() + 3600).to_string(),
        )
        .unwrap();
        token_command(
            d,
            &format!("#!/bin/sh\nhead -1 \"{}\"\n", dir.join("token").display()),
        );
    }

    /// The token the upstream mint kept under its own mark, as the cycle
    /// kept it, answering the ask with what stands kept in the cycle's
    /// folder.
    fn plant_upstream_token(d: &tehas_core::testdir::TestDir, token: &str) {
        let dir = tehas_core::home::Home::new(d.path().to_path_buf())
            .token_dir(tehas_core::home::TokenDir::Cycle);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("token"), token).unwrap();
        fs::write(
            dir.join("token.expires"),
            (tehas_core::time::now() + 3600).to_string(),
        )
        .unwrap();
        fs::write(dir.join("token.upstream"), "1").unwrap();
        token_command(
            d,
            &format!("#!/bin/sh\nhead -1 \"{}\"\n", dir.join("token").display()),
        );
    }

    /// A true first run on the direct road ends with a token lent to the
    /// child: the process environment holds no App name and no token,
    /// the vars hold the names, and the ask hands the child the App's own
    /// kept token — never one read back from the environment.
    #[test]
    fn the_check_of_a_true_first_run_lends_the_child_the_apps_kept_token() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::{AccountKind, Standing};
        let _first = FirstRunEnv::take();
        let d = scratch("assignee-first-direct");
        let (mut vars, adapter) = child_tree_no_token(&d);
        vars.set("TEHAS_ASSIGNEE", "alice");
        vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
        vars.set("TEHAS_HOME", d.path().display().to_string());
        vars.set("TEHAS_ADAPTER_APP_ID", "7");
        plant_app_token(&d, "ghs_app_kept");
        let world = World::new()
            .with_account("alice", AccountKind::Person, Standing::Write)
            .assignable("alice", true);
        let site = FakeSite::new(&world);
        assert_eq!(
            unassignable_owner_over(&vars, &adapter, &|_, _, keys| {
                let lent = keys
                    .lend()
                    .expect("the child is lent the run's own token on a first run");
                assert_eq!(
                    lent.secret.expose(),
                    "ghs_app_kept",
                    "the ask hands over the kept App token, not an environment read-back"
                );
                use tehas_ports::Site;
                site.identity(
                    &tehas_ports::Actor::Ours(tehas_ports::Scope::Read),
                    tehas_ports::Caller::new("test"),
                )
                .map_err(|why| why.line().to_string())
            }),
            None,
            "the first run that set no environment name takes the assignable owner"
        );
    }

    /// A true first run on the upstream road ends with a token lent to the
    /// child: the process environment holds no upstream, no App name and
    /// no token, the vars name the upstream, and the ask hands the child
    /// the cycle's token the mint port kept under its mark.
    #[test]
    fn the_check_of_a_true_first_run_lends_the_child_the_upstreams_kept_token() {
        use tehas_ports::fake::{FakeSite, World};
        use tehas_ports::{AccountKind, Standing};
        let _first = FirstRunEnv::take();
        let d = scratch("assignee-first-upstream");
        let (mut vars, adapter) = child_tree_no_token(&d);
        vars.set("TEHAS_ASSIGNEE", "alice");
        vars.set("TEHAS_INSTANCE_DIR", d.path().display().to_string());
        vars.set("TEHAS_HOME", d.path().display().to_string());
        vars.set("TEHAS_ADAPTER_UPSTREAM", "https://up.example");
        plant_upstream_token(&d, "ghs_up_kept");
        let world = World::new()
            .with_account("alice", AccountKind::Person, Standing::Write)
            .assignable("alice", true);
        let site = FakeSite::new(&world);
        assert_eq!(
            unassignable_owner_over(&vars, &adapter, &|_, _, keys| {
                let lent = keys
                    .lend()
                    .expect("the child is lent the run's own token on a first upstream run");
                assert_eq!(
                    lent.secret.expose(),
                    "ghs_up_kept",
                    "the ask hands over the upstream's kept token, not the App's road"
                );
                use tehas_ports::Site;
                site.identity(
                    &tehas_ports::Actor::Ours(tehas_ports::Scope::Read),
                    tehas_ports::Caller::new("test"),
                )
                .map_err(|why| why.line().to_string())
            }),
            None,
            "the first upstream run that set no environment name takes the assignable owner"
        );
    }

    /// The labels of a true first run ride the child on the App's kept
    /// token: with no token and no App name in the process environment
    /// and the load holding the names, the write handle comes with the
    /// planted token and the prepare makes the marks.
    #[test]
    fn the_labels_of_a_true_first_run_ride_the_child_on_the_apps_kept_token() {
        use tehas_ports::fake::{FakeSite, World};
        let _first = FirstRunEnv::take();
        let d = scratch("labels-first-direct");
        let (mut vars, adapter) = child_tree_no_token(&d);
        vars.set("TEHAS_HOME", d.path().display().to_string());
        vars.set("TEHAS_ADAPTER_APP_ID", "7");
        plant_app_token(&d, "ghs_app_kept");
        let home = d.path().display().to_string();
        let world = World::new();
        said_reset();
        assert!(
            matches!(
                make_the_labels_over(false, &vars, &home, &adapter, &|_, _, keys| {
                    let lent = keys
                        .lend()
                        .expect("the write handle came with the planted token");
                    assert_eq!(
                        lent.secret.expose(),
                        "ghs_app_kept",
                        "the labels ride the App's kept token, not an environment read-back"
                    );
                    let site = FakeSite::new(&world);
                    use tehas_ports::Site;
                    site.ticket_writes(
                        &tehas_ports::Actor::Ours(tehas_ports::Scope::Full),
                        tehas_ports::Caller::new("test"),
                    )
                    .map_err(|why| why.line().to_string())
                }),
                Ok(())
            ),
            "the first run makes its labels on the child host"
        );
        let wrote: Vec<tehas_ports::Write> = world.wrote().into_iter().map(|w| w.what).collect();
        assert_eq!(
            wrote,
            [tehas_ports::Write::Prepare],
            "the prepare made the marks"
        );
        assert!(
            said_lines()
                .iter()
                .any(|l| l.contains("made the tehas labels")),
            "the make is said: {:?}",
            said_lines()
        );
    }

    /// On a tree that carries the adapter's program the direct run goes
    /// to the child host and not to the host's labels command, even when
    /// the child cannot be started: the command road stands behind a
    /// tree that has no program, not behind a child that fell.
    #[test]
    fn the_adapter_tree_asks_the_child_even_when_it_falls() {
        let d = scratch("labels-child-down");
        let (vars, adapter) = child_tree(&d);
        let home = d.path().display().to_string();
        let marker = d.join("ran");
        fs::create_dir_all(d.join("bin")).unwrap();
        fs::write(
            d.join("bin/tehas"),
            format!("#!/bin/sh\necho ran > {}\n", marker.display()),
        )
        .unwrap();
        fs::set_permissions(d.join("bin/tehas"), fs::Permissions::from_mode(0o755)).unwrap();
        said_reset();
        let out = make_the_labels(false, &vars, &home, &adapter);
        assert!(
            matches!(out, Err(Stop(78))),
            "the program that is there is tried as a child and stops the run: {out:?}"
        );
        assert!(
            !marker.exists(),
            "the labels command ran behind no failing child"
        );
    }

    /// The direct path keeps the App's steps: the run's git acts as the
    /// App through its helper, and the upstream's word of the run is not said
    /// there. The run's own git calls carry the factory's helper in their
    /// own arguments, so no tell of a helper stands here.
    #[test]
    fn the_direct_steps_act_as_the_app() {
        let libexec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin");
        let mut vars = Vars::new([(b"PATH".to_vec(), b"/usr/bin:/bin".to_vec())]);
        vars.set("TEHAS_HOME", "/h");
        said_reset();
        assert!(
            matches!(
                give_the_run_the_app_helper(false, &mut vars, "bash", &libexec),
                Ok(())
            ),
            "the direct path takes the helper"
        );
        assert_eq!(vars.text("PATH"), "/usr/bin:/bin", "nothing goes on PATH");
        assert_eq!(
            vars.text("GIT_CONFIG_COUNT"),
            "2",
            "git gets the helper config"
        );
        let said = said_lines();
        assert!(
            !said.iter().any(|l| l.contains("no app of the factory's")),
            "the direct path does not say the upstream's word of the run: {said:?}"
        );
    }

    // ---- The laws of the one host function of the factory's git
    // (tehas-app/tehas-factory#5560, tehas-app/tehas-factory#5237): the
    // token command is asked before git starts, the helper and the kept
    // directory travel in the call, and where the command gives no
    // token nothing is made. ----

    /// The stub git and timeout: the git call is recorded with the
    /// environment names the laws read, and nothing else runs. The
    /// checkout's origin answers from `TEHAS_GIT_ORIGIN` (no GIT_ name
    /// survives the neutral call), so a law can plant another host,
    /// another project, an ssh address or one with a login in it. The
    /// read of the origin is recorded as a `GETURL` line, so a law can
    /// see the very form the guard asked with. The home carries the
    /// helper, as install.sh leaves it: a law of the missing helper
    /// takes it away first.
    fn stub_road_git(d: &tehas_core::testdir::TestDir) -> (Vars, PathBuf) {
        use tehas_core::testing::{write_exe, GIT_BIN};
        let bin = d.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let record = d.join("git-calls");
        write_exe(
            bin.join(GIT_BIN),
            "#!/bin/sh\ncase \" $* \" in\n  *\" --version \"*) echo \"git version 2.53.0\"; exit 0;;\n  *\" remote get-url \"*) echo \"GETURL $*\" >>\"$TEHAS_GIT_RECORD\"; if [ -n \"${TEHAS_GIT_ORIGINS-}\" ]; then echo \"$TEHAS_GIT_ORIGINS\" | tr ' ' '\\n'; else echo \"${TEHAS_GIT_ORIGIN-https://github.com/${TEHAS_REPO}.git}\"; fi; exit 0;;\nesac\n{\n  echo \"CALL $*\"\n  echo \"TEHAS_CREDENTIAL_DIR=${TEHAS_CREDENTIAL_DIR-<unset>}\"\n  echo \"GIT_TERMINAL_PROMPT=${GIT_TERMINAL_PROMPT-<unset>}\"\n  echo \"GIT_ASKPASS=${GIT_ASKPASS-<unset>}\"\n  echo \"SSH_ASKPASS=${SSH_ASKPASS-<unset>}\"\n  echo \"GIT_CONFIG_COUNT=${GIT_CONFIG_COUNT-<unset>}\"\n  echo \"GIT_CONFIG_PARAMETERS=${GIT_CONFIG_PARAMETERS-<unset>}\"\n  echo \"GIT_CONFIG_GLOBAL=${GIT_CONFIG_GLOBAL-<unset>}\"\n  echo \"GIT_CONFIG_SYSTEM=${GIT_CONFIG_SYSTEM-<unset>}\"\n  echo \"HOME=${HOME-<unset>}\"\n  echo \"GH_TOKEN=${GH_TOKEN-<unset>}\"\n  echo \"GITHUB_TOKEN=${GITHUB_TOKEN-<unset>}\"\n} >>\"$TEHAS_GIT_RECORD\"\nexit 0\n",
        )
        .unwrap();
        write_exe(
            bin.join("timeout"),
            "#!/bin/sh\necho \"TIMEOUT $*\" >>\"$TEHAS_GIT_RECORD\"\nshift\nexec \"$@\"\n",
        )
        .unwrap();
        let sandbox = d.join("sandbox");
        fs::create_dir_all(&sandbox).unwrap();
        write_exe(
            sandbox.join("tehas-git-credential"),
            "#!/bin/sh\necho helper\n",
        )
        .unwrap();
        // The token command of the law's home: the road's ask of it is
        // the way, so the stub answers bare with a token of the law,
        // records each ask, and refuses when the law says so. The
        // answer's bytes belong to the stub alone: the road never says
        // them anywhere.
        write_exe(
            bin.join("tehasbot"),
            "#!/bin/sh\necho \"$*\" >>\"$TEHAS_TOKEN_RECORD\"\nif [ -n \"${TEHAS_TOKEN_REFUSE-}\" ]; then echo 'the token command of the law refuses' >&2; exit 1; fi\necho ghs_vouched\n",
        )
        .unwrap();
        let mut vars = Vars::new([(
            b"PATH".to_vec(),
            format!("{}:/usr/bin:/bin", bin.display()).into_bytes(),
        )]);
        vars.set("TEHAS_GIT_RECORD", record.to_str().unwrap());
        vars.set(
            "TEHAS_TOKEN_RECORD",
            d.join("token-asked").to_str().unwrap(),
        );
        vars.set("TEHAS_HOME", d.path().to_str().unwrap());
        vars.set("TEHAS_REPO", "acme/widget");
        vars.set("TEHAS_ADAPTER_APP_ID", "77");
        (vars, record)
    }

    /// The asks the road sent to the token command, one line each.
    fn token_asks(d: &tehas_core::testdir::TestDir) -> String {
        fs::read_to_string(d.join("token-asked")).unwrap_or_default()
    }

    /// The git calls of the road, the guard's reads of the origin left
    /// out: where these are empty, no git spoke to anybody.
    fn git_calls(record: &Path) -> String {
        fs::read_to_string(record)
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.starts_with("GETURL "))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The forms the guard asked its origin reads with, one line each.
    fn url_reads(record: &Path) -> String {
        fs::read_to_string(record)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with("GETURL "))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The clone asks the token command bare, carries the helper and
    /// the command's kept directory, and starts nothing until the
    /// command has answered.
    #[test]
    fn the_clone_carries_the_helper_its_origin_and_the_kept_directory() {
        let d = scratch("git-clone-args");
        let (mut vars, record) = stub_road_git(&d);
        // The person's sources, which the call's own environment loses.
        vars.set("GIT_ASKPASS", "/person/askpass");
        vars.set("SSH_ASKPASS", "/person/askpass");
        vars.set("GIT_CONFIG_COUNT", "2");
        vars.set("GIT_CONFIG_KEY_0", "credential.helper");
        vars.set("GIT_CONFIG_VALUE_0", "store");
        vars.set("GIT_CONFIG_PARAMETERS", "'credential.helper'='store'");
        vars.set("GH_TOKEN", "ghs_person");
        vars.set("GITHUB_TOKEN", "ghp_person");
        let work = d.join("repos/widget");
        let ran = the_factory_git(
            &vars,
            FactoryGit::Clone {
                repo: "acme/widget",
                work: work.to_str().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(ran.rc(), 0);
        let said = git_calls(&record);
        for want in [
            "-c credential.helper= ",
            &format!(
                "credential.helper=!{}/sandbox/tehas-git-credential https://github.com clone -q https://github.com/acme/widget.git {}",
                d.path().display(),
                work.display()
            ),
            &format!(
                "TEHAS_CREDENTIAL_DIR={}",
                Home::new(d.path().to_path_buf())
                    .token_dir(TokenDir::Access)
                    .display()
            ),
            "GIT_TERMINAL_PROMPT=0",
            "GIT_ASKPASS=<unset>",
            "SSH_ASKPASS=<unset>",
            "GIT_CONFIG_COUNT=<unset>",
            "GIT_CONFIG_PARAMETERS=<unset>",
            "GIT_CONFIG_GLOBAL=/dev/null",
            "GIT_CONFIG_SYSTEM=/dev/null",
            &format!("HOME={}", crate::github::git_home(d.path()).display()),
            "GH_TOKEN=<unset>",
            "GITHUB_TOKEN=<unset>",
        ] {
            assert!(said.contains(want), "{want} missing from: {said}");
        }
        assert!(work.parent().unwrap().is_dir(), "the parent is made");
        assert_eq!(
            token_asks(&d),
            "adapter-token --read\n",
            "the clone asked the token command for its row, once"
        );
    }

    #[test]
    fn a_fresh_clone_refuses_before_anything_is_made() {
        let d = scratch("git-clone-noroad");
        let (mut vars, record) = stub_road_git(&d);
        vars.set("TEHAS_TOKEN_REFUSE", "1");
        let work = d.join("repos/widget");
        let why = the_factory_git(
            &vars,
            FactoryGit::Clone {
                repo: "acme/widget",
                work: work.to_str().unwrap(),
            },
        )
        .err()
        .expect("the command gives no token: nothing to ride");
        assert!(why.contains("no token"), "the command's own line: {why}");
        assert!(git_calls(&record).is_empty(), "no git started: {why}");
        assert!(
            !d.join("repos").exists(),
            "the fresh work directory was not made"
        );
    }

    fn clone_ask(work: &str) -> FactoryGit<'_> {
        FactoryGit::Clone {
            repo: "acme/widget",
            work,
        }
    }

    fn refused_clone(d: &tehas_core::testdir::TestDir, vars: &Vars, wants: &[&str]) -> String {
        let work = d.join("repos/widget");
        let why = the_factory_git(vars, clone_ask(work.to_str().unwrap()))
            .err()
            .expect("the clone is refused");
        assert!(wants.iter().all(|w| why.contains(w)), "the refusal: {why}");
        assert!(git_calls(&d.join("git-calls")).is_empty(), "no git: {why}");
        why
    }

    // What a kept folder answers for is the command's judgment, not the
    // road's: the road hands the command's refusal up in its own line,
    // and no token of the answer rides it.
    #[test]
    fn the_command_s_refusal_refuses_the_run_and_names_no_token() {
        let d = scratch("git-command-refuses");
        let (mut vars, _) = stub_road_git(&d);
        vars.set("TEHAS_TOKEN_REFUSE", "1");
        let why = refused_clone(&d, &vars, &["no token"]);
        assert!(!why.contains("ghs_"), "no token byte rides the line: {why}");
        assert_eq!(
            token_asks(&d),
            "adapter-token --read\n",
            "the refusal came from the ask of the command"
        );
    }

    #[test]
    fn an_origin_that_is_not_the_one_https_address_is_refused_naming_both() {
        for (bad, shown, prints_raw) in [
            (
                "git@github.com:acme/widget.git",
                "git@github.com:acme/widget.git",
                true,
            ),
            (
                "https://user@github.com/acme/widget.git",
                "https://***@github.com/acme/widget.git",
                false,
            ),
            (
                "https://user:hunter2@github.com/acme/widget.git",
                "https://***@github.com/acme/widget.git",
                false,
            ),
            (
                // A password that carries a slash: the authority of the
                // first slash would hold no at sign, so only a search of
                // the whole address keeps it out of the line.
                "https://user:pa/ss@github.com/acme/widget.git",
                "https://***@github.com/acme/widget.git",
                false,
            ),
            (
                "https://gitlab.com/acme/widget.git",
                "https://gitlab.com/acme/widget.git",
                true,
            ),
            (
                "https://github.com/acme/other.git",
                "https://github.com/acme/other.git",
                true,
            ),
        ] {
            let d = scratch("git-origin-bad");
            let (mut vars, record) = stub_road_git(&d);
            vars.set("TEHAS_GIT_ORIGIN", bad);
            let work = "/work/widget";
            let one = "https://github.com/acme/widget";
            let got = the_factory_git(&vars, FactoryGit::Fetch { work });
            let why = got.err().expect("the fetch is refused");
            assert!(
                why.contains(shown) && why.contains(one),
                "the refusal: {why}"
            );
            assert!(
                prints_raw || !why.contains(bad),
                "no secret rides the refusal: {why}"
            );
            assert!(!why.contains("hunter2"), "the password stays unprinted");
            assert!(git_calls(&record).is_empty(), "no git: {why}");
        }
    }

    /// The guard reads the address git itself would ride, in the form of
    /// the ask: `git remote get-url --all origin`, and the push ask adds
    /// its own `--push`, so a pushurl kept apart from the fetch address
    /// answers the push and nothing else (tehas-app/tehas-factory#5560).
    #[test]
    fn the_guard_reads_the_origin_in_the_form_of_the_ask() {
        let d = scratch("git-origin-form-fetch");
        let (vars, record) = stub_road_git(&d);
        let work = "/work/widget";
        the_factory_git(&vars, FactoryGit::Fetch { work }).ok();
        let reads = url_reads(&record);
        assert!(
            reads.contains(&format!(
                "-C /work/widget {} remote get-url --all origin",
                PINS.join(" ")
            )),
            "the fetch read: {reads}"
        );
        assert!(
            !reads.contains("--push"),
            "the fetch reads the full form: {reads}"
        );
        let d = scratch("git-origin-form-push");
        let (vars, record) = stub_road_git(&d);
        let tree = "/work/widget";
        the_factory_git(
            &vars,
            FactoryGit::Push {
                tree,
                branch: "main",
            },
        )
        .ok();
        let reads = url_reads(&record);
        assert!(
            reads.contains(&format!(
                "-C /work/widget {} remote get-url --all --push origin",
                PINS.join(" ")
            )),
            "the push read: {reads}"
        );
        assert!(
            !git_calls(&record).contains("config --get remote.origin.url"),
            "the raw config answer answers no more: {reads}"
        );
    }

    /// A remote of two addresses is no single address to keep to: the
    /// guard says it is two, with the checkout named, and no git starts
    /// (tehas-app/tehas-factory#5560).
    #[test]
    fn a_remote_of_two_addresses_is_refused_as_two() {
        let d = scratch("git-origin-two");
        let (mut vars, record) = stub_road_git(&d);
        vars.set(
            "TEHAS_GIT_ORIGINS",
            "https://github.com/acme/widget.git https://github.com/acme/other.git",
        );
        let work = "/work/widget";
        let why = the_factory_git(&vars, FactoryGit::Fetch { work })
            .err()
            .expect("two addresses are no one address");
        assert!(
            why.contains("names 2 origins, not one") && why.contains(work),
            "the refusal names the count and the checkout: {why}"
        );
        assert!(git_calls(&record).is_empty(), "no git: {why}");
    }

    /// The helper of the home is held for before the ask: a home that
    /// never carried it gets the thing to do, and no ask of the command
    /// goes out behind it.
    #[test]
    fn a_home_without_the_helper_refuses_with_the_install_line_and_no_call() {
        let d = scratch("git-no-helper");
        let (vars, _) = stub_road_git(&d);
        fs::remove_file(d.join("sandbox/tehas-git-credential")).unwrap();
        refused_clone(&d, &vars, &["run the install of this version"]);
        assert!(token_asks(&d).is_empty(), "no ask behind a missing helper");
    }

    /// The clone asks the command with its row and rides its answer
    /// alone: no token of a load stands in the git it starts, whatever
    /// the load carried.
    #[test]
    fn the_clone_asks_the_command_with_its_row_and_no_load_token_rides_it() {
        let d = scratch("git-clone-no-load");
        let (mut vars, record) = stub_road_git(&d);
        vars.set("GH_TOKEN", "ghs_person");
        let work = d.join("repos/widget");
        let ran = the_factory_git(
            &vars,
            FactoryGit::Clone {
                repo: "acme/widget",
                work: work.to_str().unwrap(),
            },
        )
        .unwrap();
        assert_eq!(ran.rc(), 0);
        assert_eq!(
            token_asks(&d),
            "adapter-token --read\n",
            "the clone had its token from the command, with its row"
        );
        let said = git_calls(&record);
        assert!(said.contains("GH_TOKEN=<unset>"), "no load token: {said}");
    }

    #[test]
    fn a_look_at_the_branch_that_is_late_or_cut_off_is_no_absence() {
        let sh = |script: &str, limit: u64| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            peeked(command, Duration::from_secs(limit)).map(|ran| (ran.rc(), ran.out()))
        };
        let began = std::time::Instant::now();
        assert_eq!(sh("printf 'a\\n'", 20), Ok((0, "a".into())));
        assert_eq!(sh("exit 0", 20), Ok((0, String::new())), "no such branch");
        assert_eq!(sh("exit 128", 20), Ok((128, String::new())));
        assert_eq!(sh("exec sleep 60", 1), Ok((124, String::new())));
        // git is gone, and a helper that it left still holds its output.
        assert_eq!(sh("sleep 60 & exit 0", 1), Ok((124, String::new())));
        assert!(began.elapsed() < Duration::from_secs(40));
        let none = peeked(Command::new("/nonexistent/git"), Duration::from_secs(1));
        assert!(none.err().unwrap().contains("could not be run"));
    }

    /// The push rides the cycle's kept folder, and carries the helper
    /// with the one origin: the ask names the cycle's row, wider than
    /// the reads by pull requests and the reading of issues, and no
    /// in-process mint road stands between.
    #[test]
    fn the_push_rides_the_kept_folder_and_carries_the_helper() {
        let d = scratch("git-push-own");
        let (vars, record) = stub_road_git(&d);
        let ran = the_factory_git(
            &vars,
            FactoryGit::Push {
                tree: d.path().to_str().unwrap(),
                branch: "tehas/init-product",
            },
        )
        .unwrap();
        assert_eq!(ran.rc(), 0);
        let said = git_calls(&record);
        assert!(
            said.contains(&format!(
                "TEHAS_CREDENTIAL_DIR={}",
                Home::new(d.path().to_path_buf())
                    .token_dir(TokenDir::Cycle)
                    .display()
            )),
            "the push rides the cycle's kept folder: {said}"
        );
        assert!(said.contains("push -q origin tehas/init-product"), "{said}");
        assert_eq!(
            token_asks(&d),
            "adapter-token --cycle\n",
            "one ask of the cycle's row: {said}"
        );
    }

    #[test]
    fn the_fetch_carries_the_helper_under_its_time_limit() {
        let d = scratch("git-fetch-args");
        let (vars, record) = stub_road_git(&d);
        let ran = the_factory_git(
            &vars,
            FactoryGit::Fetch {
                work: "/work/widget",
            },
        )
        .unwrap();
        assert_eq!(ran.rc(), 0);
        let said = git_calls(&record);
        assert!(
            said.contains(&format!("TIMEOUT {FETCH_LIMIT} git -C /work/widget")),
            "the fetch runs under the time limit: {said}"
        );
        assert!(
            said.contains(&format!(
                "CALL -C /work/widget {} -c credential.helper= -c credential.helper=!{}/sandbox/tehas-git-credential https://github.com fetch --quiet --prune origin",
                PINS.join(" "),
                d.path().display()
            )),
            "the fetch of origin, with the helper: {said}"
        );
        assert_eq!(
            token_asks(&d),
            "adapter-token --read\n",
            "the fetch asked the token command for its row: {said}"
        );
    }

    /// The pair the run lends its children is the command's answer,
    /// not a token the load carried: no load token stands for a child
    /// of this run, and a pair starts no git.
    #[test]
    fn the_pair_asks_the_command_and_starts_no_git() {
        let d = scratch("git-pair");
        let (mut vars, record) = stub_road_git(&d);
        vars.set("GH_TOKEN", "ghs_load");
        let ran = the_factory_git(&vars, FactoryGit::Pair).unwrap();
        assert_eq!(
            ran.token(),
            "ghs_vouched",
            "the pair is the command's answer, not the load's token"
        );
        assert!(git_calls(&record).is_empty(), "a pair starts no git");
        assert_eq!(
            token_asks(&d),
            "adapter-token\n",
            "the pair asked the command bare"
        );
    }

    #[test]
    fn an_upstream_run_without_an_answer_refuses_the_clone_in_its_own_line() {
        let d = scratch("git-clone-upstream");
        let (mut vars, record) = stub_road_git(&d);
        vars.set("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org");
        vars.set("TEHAS_TOKEN_REFUSE", "1");
        let why = the_factory_git(
            &vars,
            FactoryGit::Clone {
                repo: "acme/widget",
                work: d.join("repos/widget").to_str().unwrap(),
            },
        )
        .err()
        .expect("the command answers nothing: the clone stops first");
        assert!(why.contains("no token"), "its own line: {why}");
        assert!(git_calls(&record).is_empty(), "no git started: {why}");
        assert!(
            !d.join("repos").exists(),
            "the fresh work directory was not made"
        );
    }

    /// With an upstream named the road asks the same bare ask, and the
    /// folder it names for the helper is the cycle's kept folder: the
    /// mint through the port is the command's own to make and keep, as
    /// its laws hold it. The folders stay apart: no other kept folder
    /// is ever named.
    #[test]
    fn an_upstream_run_clones_with_the_cycle_mint_of_the_host() {
        let d = scratch("git-clone-up-mint");
        let (mut vars, record) = stub_road_git(&d);
        vars.set("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org");
        let work = d.join("repos/widget");
        let ran = the_factory_git(&vars, clone_ask(work.to_str().unwrap()));
        assert_eq!(ran.expect("the command answers the ask").rc(), 0);
        let kept = Home::new(d.path().to_path_buf()).token_dir(TokenDir::Cycle);
        let said = git_calls(&record);
        let clone = "clone -q https://github.com/acme/widget.git";
        let cred = format!("TEHAS_CREDENTIAL_DIR={}", kept.display());
        assert!(
            said.contains(clone) && said.contains(&cred),
            "the clone ran on the cycle's kept folder: {said}"
        );
        assert_eq!(token_asks(&d), "adapter-token\n", "one bare ask");
    }

    /// The upstream run says in one plain line that the product clone
    /// and the repository writes act on the token minted through the
    /// upstream. The labels are no part of the claim: the run makes
    /// none. The direct path says nothing of it.
    #[test]
    fn the_upstream_steps_say_the_mint_is_owed_through_the_upstream() {
        said_reset();
        say_the_mint_is_owed(true);
        let said = said_lines();
        assert_eq!(said.len(), 1, "one plain line: {said:?}");
        assert!(
            said[0].contains("clone") && said[0].contains("minted through the upstream"),
            "{}",
            said[0]
        );
        assert!(
            !said[0].contains("labels"),
            "the run claims no labels it does not make: {}",
            said[0]
        );
        said_reset();
        say_the_mint_is_owed(false);
        assert!(
            said_lines().is_empty(),
            "the direct path says nothing of it"
        );
    }

    /// A setup run loads twice, and the load's word is the run's word:
    /// with an upstream named, a kept App era login and no line, the
    /// stderr word of the load appears at most once for the whole run.
    #[test]
    fn the_upstream_run_says_the_app_era_login_once() {
        let d = scratch("up-say-once");
        fs::write(
            d.join("instance.env"),
            format!(
                "TEHAS_REPO=a/b\n\
                 TEHAS_ALLOWED_LABELERS=alice\n\
                 PI_ENSEMBLE_SUBAGENT_MODEL=m1\n\
                 PI_ENSEMBLE_SUBAGENT_PROVIDER=main\n\
                 TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org\n\
                 TEHAS_ADAPTER_UPSTREAM_SPKI=\"{PIN_A} {PIN_B}\"\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key\n"
            ),
        )
        .unwrap();
        let login = d.join("tehas/state/github/login");
        fs::create_dir_all(login.parent().unwrap()).unwrap();
        fs::write(&login, "old-app[bot]\n").unwrap();
        let shell = Shell {
            uid: "1000",
            bash: "/bin/bash",
            said: std::cell::RefCell::new(std::collections::BTreeSet::new()),
        };
        let dir = d.path().as_os_str().as_bytes().to_vec();
        let mut vars = Vars::new([
            (b"HOME".to_vec(), dir.clone()),
            (b"TEHAS_INSTANCE_DIR".to_vec(), dir),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
        ]);
        said_reset();
        // The steps load twice: the same load, the same run.
        assert!(
            matches!(shell.load(&mut vars), Ok(())),
            "the instance loads"
        );
        assert!(
            matches!(shell.load(&mut vars), Ok(())),
            "the load runs again"
        );
        let said = said_lines();
        let named: Vec<&String> = said
            .iter()
            .filter(|l| l.contains("adapter's app login") && l.contains("old-app[bot]"))
            .collect();
        assert_eq!(
            named.len(),
            1,
            "the word of the load is said once per run: {said:?}"
        );
    }

    /// A load that stops still says what it warned of on the way: the
    /// warnings the load collected are said, each once, before the
    /// stop's own line, so a refused load loses none of them.
    #[test]
    fn the_stopped_load_still_says_the_warnings_it_collected() {
        let d = scratch("up-stop-said");
        fs::write(
            d.join("instance.env"),
            format!(
                "TEHAS_REPO=a/b\n\
                 TEHAS_ALLOWED_LABELERS=alice\n\
                 PI_ENSEMBLE_SUBAGENT_MODEL=m1\n\
                 PI_ENSEMBLE_SUBAGENT_PROVIDER=main\n\
                 TEHAS_NOT_A_SETTING=1\n\
                 TEHAS_WORKSTREAMS=2\n\
                 TEHAS_MAX_CYCLES=2\n\
                 TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org\n\
                 TEHAS_ADAPTER_UPSTREAM_SPKI=\"{PIN_A} {PIN_B}\"\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt\n\
                 TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key\n"
            ),
        )
        .unwrap();
        let shell = Shell {
            uid: "1000",
            bash: "/bin/bash",
            said: std::cell::RefCell::new(std::collections::BTreeSet::new()),
        };
        let dir = d.path().as_os_str().as_bytes().to_vec();
        let mut vars = Vars::new([
            (b"HOME".to_vec(), dir.clone()),
            (b"TEHAS_INSTANCE_DIR".to_vec(), dir),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
        ]);
        said_reset();
        assert!(
            matches!(shell.load(&mut vars), Err(Stop(78))),
            "the pair above 1 stops the load"
        );
        let said = said_lines();
        assert!(
            said.iter()
                .any(|l| l.contains("TEHAS_NOT_A_SETTING") && l.contains("no setting tehas reads")),
            "the warning collected before the stop is still said: {said:?}"
        );
    }

    /// An App of the App era kept beside the upstream: its instance.env
    /// line, its installed key, and a stale token cache and a login file
    /// under each token dir the App filled, the dirs an upstream sweep
    /// meets; returns the tehas home.
    fn kept_app(d: &tehas_core::testdir::TestDir) -> PathBuf {
        fs::write(d.join("instance.env"), "TEHAS_ADAPTER_APP_ID=7\n").unwrap();
        let config = d.join(".config/tehas");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("adapter-app.pem"), "k").unwrap();
        let tehas = d.join("tehas");
        for dir in [
            TokenDir::App,
            TokenDir::Access,
            TokenDir::Release,
            TokenDir::Cycle,
            TokenDir::Session,
            TokenDir::Lend,
        ] {
            let kept = Home::new(&tehas).token_dir(dir);
            fs::create_dir_all(&kept).unwrap();
            for name in [
                "token",
                "token.expires",
                "installation",
                "token.app",
                "login",
            ] {
                fs::write(kept.join(name), "stale").unwrap();
            }
        }
        tehas
    }

    /// The arguments of an upstream law: the model endpoint and the
    /// pins each law brings, the four upstream options beside them.
    fn up_law_args<'a>(endpoint: &'a str, pins: &'a str) -> Vec<&'a str> {
        let mut args: Vec<&'a str> = vec![
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            endpoint,
            "--model",
            "m1",
        ];
        args.extend(upstream_args(UP_URL, pins, UP_CERT, UP_KEY));
        args
    }

    /// A factory that had an App keeps it in instance.env beside the
    /// upstream: the run says so in one plain line, naming exactly what
    /// it sweeps, and sweeps the token cache: the token, its expiry and
    /// the installation of each dir the App filled, the cycle's and the
    /// session's places among them, so no later command acts on a stale
    /// token. No login file is part of that cache: with the
    /// TEHAS_BOT_LOGIN line absent the load answers the bot from
    /// state/github/login, and nothing on the upstream path writes it
    /// again, so the run keeps every login file. A fresh upstream run
    /// says and sweeps nothing.
    #[test]
    fn the_upstream_run_sweeps_the_tokens_of_an_app_configured_before() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = scratch("up-sweep");
        let tehas = kept_app(&d);
        let login = Home::new(&tehas).token_dir(TokenDir::App).join("login");
        fs::write(&login, "acme-app[bot]\n").unwrap();
        let pins = format!("{PIN_A} {PIN_B}");
        let endpoint = models_endpoint();
        let args = up_law_args(&endpoint, &pins);
        said_reset();
        match files_law(d.path(), &a(&args), d.path()) {
            Ok(_) => {}
            Err(Bad(m)) => panic!("the kept App must not ask for options: {m}"),
            Err(Die(m)) => panic!("the upstream run must not stop with 1: {m}"),
            Err(Stop(s)) => panic!("the upstream run must not stop at {s}"),
            Err(Fail::Usage) => panic!("the upstream run is not usage"),
        }
        for dir in [
            TokenDir::App,
            TokenDir::Access,
            TokenDir::Release,
            TokenDir::Cycle,
            TokenDir::Session,
            TokenDir::Lend,
        ] {
            let kept = Home::new(&tehas).token_dir(dir);
            for name in ["token", "token.expires", "installation", "token.app"] {
                assert!(
                    !kept.join(name).exists(),
                    "the stale {name} of the kept App is swept from {}",
                    kept.display()
                );
            }
            assert!(
                kept.join("login").exists(),
                "no login file of any token dir is a token of the cache: {}",
                kept.display()
            );
        }
        assert!(
            login.exists(),
            "the login file of the App era is no token of the cache: the load of \
             the next command reads the App era login from there: {}",
            login.display()
        );
        let said = said_lines();
        assert!(
            said.iter().any(|l| l.contains("the adapter's app 7")
                && l.contains("beside the upstream")
                && l.contains("token")
                && l.contains("token.expires")
                && l.contains("installation")
                && l.contains("swept")
                && l.contains("login")
                && l.contains("kept")
                && l.contains(TokenDir::Cycle.relative())
                && l.contains(TokenDir::Session.relative())
                && l.contains(TokenDir::Lend.relative())
                && l.contains(TokenDir::GitRead.relative())
                && l.contains(TokenDir::GitPush.relative())),
            "the kept App and exactly what is swept are said: {said:?}"
        );
        // A fresh upstream factory keeps an App nowhere: nothing is said
        // and nothing is swept.
        let f = scratch("up-sweep-fresh");
        said_reset();
        match files_law(f.path(), &a(&args), f.path()) {
            Ok(_) => {}
            Err(Bad(m)) => panic!("the fresh upstream run must load: {m}"),
            Err(Die(m)) => panic!("the fresh upstream run must load: {m}"),
            Err(Stop(s)) => panic!("the fresh upstream run must not stop at {s}"),
            Err(Fail::Usage) => panic!("the fresh upstream run is not usage"),
        }
        let said = said_lines();
        assert!(
            !said.iter().any(|l| l.contains("swept")),
            "no kept App, no sweep word: {said:?}"
        );
    }

    /// Another repository drops every token kept for the old one, on a host
    /// with no App of its own too, and a line that reads as no plain value is
    /// replaced as before. The same repository drops nothing.
    #[test]
    fn a_run_for_another_repository_drops_the_tokens_of_the_old_one() {
        let pins = format!("{PIN_A} {PIN_B}");
        let endpoint = models_endpoint();
        let mut args: Vec<String> = up_law_args(&endpoint, &pins)
            .iter()
            .map(|s| s.to_string())
            .collect();
        args.push("--force".to_string());
        for (was, stays) in [("a/b", true), ("a/old", false), ("$ORG/b", false)] {
            let d = scratch("another-repository");
            let tehas = kept_app(&d);
            fs::write(d.join("instance.env"), format!("TEHAS_REPO={was}\n")).unwrap();
            assert!(files_law(d.path(), &args, d.path()).is_ok(), "{was}");
            for dir in [TokenDir::App, TokenDir::Cycle, TokenDir::Session] {
                let kept = Home::new(&tehas).token_dir(dir);
                for name in ["token", "token.expires", "token.app", "installation"] {
                    assert_eq!(kept.join(name).exists(), stays, "{was}: {name}");
                }
                assert!(kept.join("login").exists(), "{was}");
            }
        }
    }

    /// The files run resolves its tehas home by the load's rule, not by
    /// whatever the process holds: with `TEHAS_HOME` set to nothing the
    /// run sweeps the cache under the home the load resolves,
    /// `$HOME/tehas`, and nothing of the current directory is met. Red
    /// before the rule: the empty value was taken as a path, and the
    /// sweep emptied the run's current directory while the stale tokens
    /// of the real home stood. With `HOME` empty too there is no
    /// absolute name to resolve: the run stops at 78 naming the
    /// setting, and the current directory is swept by nothing.
    #[test]
    fn the_files_run_of_an_empty_tehas_home_sweeps_the_load_s_home() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = scratch("up-sweep-empty-home");
        let tehas = kept_app(&d);
        let cwd = scratch("up-sweep-empty-home-cwd");
        let decoys: Vec<std::path::PathBuf> = [
            TokenDir::App,
            TokenDir::Access,
            TokenDir::Release,
            TokenDir::Cycle,
            TokenDir::Session,
            TokenDir::Lend,
        ]
        .iter()
        .map(|dir| {
            let kept = Home::new(cwd.path()).token_dir(*dir);
            fs::create_dir_all(&kept).unwrap();
            let file = kept.join("token");
            fs::write(&file, "of the current directory").unwrap();
            file
        })
        .collect();
        let pins = format!("{PIN_A} {PIN_B}");
        let endpoint = models_endpoint();
        let args = a(&up_law_args(&endpoint, &pins));
        let (rc, said) = files_home_child(&d, &cwd, std::ffi::OsStr::new(""), None, &args);
        assert_eq!(rc, 0, "the upstream run loads and writes: {said}");
        for dir in [
            TokenDir::App,
            TokenDir::Access,
            TokenDir::Release,
            TokenDir::Cycle,
            TokenDir::Session,
            TokenDir::Lend,
        ] {
            let kept = Home::new(&tehas).token_dir(dir);
            for name in ["token", "token.expires", "installation"] {
                assert!(
                    !kept.join(name).exists(),
                    "the stale {name} is swept from the home the load resolves: {}",
                    kept.display()
                );
            }
        }
        for file in &decoys {
            assert!(
                file.exists(),
                "nothing outside the run's home is swept: {}",
                file.display()
            );
        }
        // With `HOME` empty there is no home to resolve `tehas` under:
        // the name would be the relative `tehas`, so the run refuses it
        // as the load would, and the current directory is swept by
        // nothing.
        let (rc, said) = files_home_child(
            &d,
            &cwd,
            std::ffi::OsStr::new(""),
            Some(std::ffi::OsStr::new("")),
            &args,
        );
        assert_eq!(
            rc, 78,
            "an empty home leaves no absolute tehas home: {said}"
        );
        assert!(
            said.contains("TEHAS_HOME"),
            "the stop names the setting: {said}"
        );
        for file in &decoys {
            assert!(
                file.exists(),
                "the relative home swept nothing: {}",
                file.display()
            );
        }
    }

    /// A `TEHAS_HOME` the load refuses stops the files run with 78,
    /// naming the setting and what the value must be, before any sweep:
    /// a relative path, an absolute one that holds `..`, and an
    /// absolute one that holds a space are refused as one, for none of
    /// them is a path the run would load by.
    #[test]
    fn the_files_run_refuses_a_relative_tehas_home() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = scratch("up-rel-home");
        let tehas = kept_app(&d);
        let cwd = scratch("up-rel-home-cwd");
        let pins = format!("{PIN_A} {PIN_B}");
        let endpoint = models_endpoint();
        let args = a(&up_law_args(&endpoint, &pins));
        for (bad, made) in [
            ("tehas-rel".to_string(), cwd.path().join("tehas-rel")),
            (
                format!("{}/tehas/../other", d.path().display()),
                d.path().join("other"),
            ),
            (
                format!("{}/my tehas", d.path().display()),
                d.path().join("my tehas"),
            ),
        ] {
            let (rc, said) = files_home_child(&d, &cwd, std::ffi::OsStr::new(&bad), None, &args);
            assert_eq!(
                rc, 78,
                "the load refuses {bad}, so the files run does too: {said}"
            );
            assert!(
                said.contains("TEHAS_HOME"),
                "the stop names the setting: {said}"
            );
            assert!(
                said.contains("absolute"),
                "the stop says what the value must be: {said}"
            );
            let kept = Home::new(&tehas).token_dir(TokenDir::App);
            assert!(
                kept.join("token").exists(),
                "the stop came before any sweep: {}",
                kept.display()
            );
            assert!(
                !made.exists(),
                "nothing was made or swept under {}: a refused home is no home",
                made.display()
            );
        }
    }

    /// The kept App era login answers after the run that kept it: with
    /// no TEHAS_BOT_LOGIN line the load takes state/github/login as the
    /// bot and the millwright, and says once that the factory acts as
    /// that App era login until its manager writes the line.
    #[test]
    fn the_load_answers_the_kept_app_login_after_the_upstream_run() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = scratch("up-sweep-load");
        let tehas = kept_app(&d);
        let login = Home::new(&tehas).token_dir(TokenDir::App).join("login");
        fs::write(&login, "acme-app[bot]\n").unwrap();
        let pins = format!("{PIN_A} {PIN_B}");
        let endpoint = models_endpoint();
        let args = up_law_args(&endpoint, &pins);
        match files_law(d.path(), &a(&args), d.path()) {
            Ok(_) => {}
            Err(Bad(m)) => panic!("the kept App must not ask for options: {m}"),
            Err(Die(m)) => panic!("the upstream run must not stop with 1: {m}"),
            Err(Stop(s)) => panic!("the upstream run must not stop at {s}"),
            Err(Fail::Usage) => panic!("the upstream run is not usage"),
        }
        assert!(login.exists(), "the run kept state/github/login");
        // The load of the next command, over the instance the run wrote.
        let mut vars = Vars::new([
            (b"HOME".to_vec(), d.path().as_os_str().as_bytes().to_vec()),
            (
                b"TEHAS_INSTANCE_DIR".to_vec(),
                d.path().as_os_str().as_bytes().to_vec(),
            ),
            (b"PATH".to_vec(), b"/usr/bin:/bin".to_vec()),
        ]);
        let mut warned = Vec::new();
        settings::load_keeping_warnings(&mut vars, "1000", "/bin/bash", &mut warned)
            .expect("the instance the upstream run wrote loads");
        assert_eq!(
            vars.text("TEHAS_BOT_LOGIN"),
            "acme-app[bot]",
            "the load answers the kept file's login"
        );
        let said: Vec<&String> = warned
            .iter()
            .filter(|l| l.contains("adapter's app login"))
            .collect();
        assert_eq!(said.len(), 1, "the App era login is named once: {warned:?}");
        assert!(
            said[0].contains("acme-app[bot]")
                && said[0].contains("TEHAS_BOT_LOGIN")
                && said[0].contains(State::BotLogin.relative()),
            "{}",
            said[0]
        );
    }

    #[test]
    fn the_certificate_and_its_key_are_taken_as_paths_never_opened() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let d = scratch("up-paths");
        let app_key = d.join("adapter-app.pem");
        fs::write(&app_key, "k").unwrap();
        // Root's files on the host; here a directory that is not even there.
        let cert = d.join("root-only/adapter.crt");
        let cert_key = d.join("root-only/adapter.key");
        assert!(!cert.exists());
        let mut args: Vec<&str> = vec![
            "--repo",
            "a/b",
            "--labelers",
            "alice",
            "--endpoint",
            SILENT,
            "--app-id",
            "9",
            "--app-key-file",
        ];
        args.push(app_key.to_str().unwrap());
        args.extend_from_slice(&upstream_args(
            UP_URL,
            PIN_A,
            cert.to_str().unwrap(),
            cert_key.to_str().unwrap(),
        ));
        match files_law(d.path(), &a(&args), d.path()) {
            Err(Die(m)) if m.contains("models") => {}
            Err(Bad(m)) => panic!("a path to a file that is not there is taken: {m}"),
            _ => panic!("the run must go on, taking the two paths as paths"),
        }
        assert!(
            !cert.exists() && !d.join("root-only").exists(),
            "setup neither opens nor makes them"
        );
    }

    #[test]
    fn a_run_with_no_upstream_option_prints_the_kept_values() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let d = scratch("up-kept");
        let inst = d.join("instance.env");
        fs::write(
            &inst,
            format!("TEHAS_ADAPTER_UPSTREAM={UP_URL}\nTEHAS_ADAPTER_UPSTREAM_SPKI=\"{pins}\"\nTEHAS_ADAPTER_UPSTREAM_CERT={UP_CERT}\nTEHAS_ADAPTER_UPSTREAM_CERT_KEY={UP_KEY}\n"),
        )
        .unwrap();
        let mut g = parse(&a(&[])).ok().unwrap();
        assert!(
            kept_upstream(&mut g, &inst).is_ok(),
            "the kept upstream reads"
        );
        assert_eq!(g.upstream, UP_URL);
        assert_eq!(
            g.upstream_spki, pins,
            "the fill takes the quotes off, as it does for TEHAS_REPO"
        );
        assert_eq!(g.upstream_cert, UP_CERT);
        assert_eq!(g.upstream_cert_key, UP_KEY);
        assert_eq!(
            printed_run(&g),
            expected_run(
                    &format!("--upstream {UP_URL} --upstream-spki \"{pins}\" --upstream-cert {UP_CERT} --upstream-cert-key {UP_KEY}")
                ),
            "a run again prints the line from the kept values"
        );
        // A kept direct prints the run with --upstream direct alone.
        fs::write(&inst, "TEHAS_ADAPTER_UPSTREAM=direct\n").unwrap();
        let mut g = parse(&a(&[])).ok().unwrap();
        assert!(
            kept_upstream(&mut g, &inst).is_ok(),
            "the kept upstream reads"
        );
        assert_eq!(printed_run(&g), expected_run("--upstream direct"));
        // No upstream anywhere: the command is the bare one, and only an
        // owed root step makes the run say it.
        fs::write(&inst, "TEHAS_REPO=a/b\n").unwrap();
        let mut g = parse(&a(&[])).ok().unwrap();
        assert!(
            kept_upstream(&mut g, &inst).is_ok(),
            "the kept upstream reads"
        );
        assert_eq!(printed_run(&g), expected_run(""));
    }

    #[test]
    fn a_half_kept_upstream_set_stops_with_78_naming_what_is_missing() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pins = format!("{PIN_A} {PIN_B}");
        let lines = [
            format!("TEHAS_ADAPTER_UPSTREAM={UP_URL}"),
            format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{pins}\""),
            format!("TEHAS_ADAPTER_UPSTREAM_CERT={UP_CERT}"),
            format!("TEHAS_ADAPTER_UPSTREAM_CERT_KEY={UP_KEY}"),
        ];
        for cut in 1..=3 {
            let d = scratch(&format!("up-half-{cut}"));
            let inst = d.join("instance.env");
            let mut kept: Vec<&str> = vec!["TEHAS_REPO=a/b", "TEHAS_ALLOWED_LABELERS=\"alice\""];
            kept.extend(
                lines
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i == 0 || *i != cut)
                    .map(|(_, l)| l.as_str()),
            );
            fs::write(&inst, format!("{}\n", kept.join("\n"))).unwrap();
            let before = fs::read_to_string(&inst).unwrap();
            match files_law(d.path(), &a(&[]), d.path()) {
                Err(Bad(m)) => {
                    let name = lines[cut].split('=').next().unwrap();
                    assert!(m.contains(name), "the words name {name}: {m}");
                    for opt in [
                        "--upstream",
                        "--upstream-spki",
                        "--upstream-cert",
                        "--upstream-cert-key",
                    ] {
                        assert!(m.contains(opt), "the words say to give {opt}: {m}");
                    }
                    assert!(
                        !m.contains("endpoint") && !m.contains("adapter's app"),
                        "the set rule stops the run before the endpoint and the app: {m}"
                    );
                }
                Err(_) => panic!("a half kept set must stop with 78, cut {cut}"),
                Ok(_) => panic!("a half kept set must stop, not run: cut {cut}"),
            }
            assert_eq!(
                fs::read_to_string(&inst).unwrap(),
                before,
                "nothing was written, cut {cut}"
            );
            assert!(
                !d.join(".config").exists(),
                "the run wrote no app files, cut {cut}"
            );
        }
        // The whole kept set passes the kept set rule: the run goes on to
        // the endpoint it was never given.
        let d = scratch("up-whole-kept");
        let inst = d.join("instance.env");
        fs::write(
            &inst,
            format!(
                "TEHAS_REPO=a/b\nTEHAS_ALLOWED_LABELERS=\"alice\"\n{}\n",
                lines.join("\n")
            ),
        )
        .unwrap();
        assert!(
            matches!(files_law(d.path(), &a(&[]), d.path()), Err(Bad(m)) if m.contains("endpoint")),
            "the whole kept set must pass the kept set rule"
        );
    }

    #[test]
    fn a_provider_that_is_there_keeps_its_key_and_models_and_others() {
        let old = json!({"providers": {
            "main": {"api": "x", "apiKey": "$OLD", "models": [{"id": "m0", "name": "zero"}], "extra": 1},
            "other": {"baseUrl": "http://o"}
        }});
        let m = with_provider(old.clone(), "main", "http://e/v1", "unused", "m1");
        assert_eq!(m["providers"]["main"]["apiKey"], "$OLD");
        assert_eq!(m["providers"]["main"]["api"], "x");
        assert_eq!(m["providers"]["main"]["extra"], 1);
        assert_eq!(
            m["providers"]["main"]["models"],
            json!([{"id": "m0", "name": "zero"}, {"id": "m1"}])
        );
        assert_eq!(m["providers"]["other"], old["providers"]["other"]);
        let k = with_provider(old, "main", "http://e/v1", "$TEHAS_MODEL_KEY_MAIN", "m0");
        assert_eq!(k["providers"]["main"]["apiKey"], "$TEHAS_MODEL_KEY_MAIN");
        assert_eq!(
            k["providers"]["main"]["models"].as_array().unwrap().len(),
            1
        );
    }

    /// The folder where the optimized release's files stand, named by the
    /// proof word. A proof that cannot find its folder says so: nothing
    /// here passes quietly by standing nowhere.
    fn proof_folder() -> PathBuf {
        std::env::var("TEHAS_PROOF_DIR")
            .ok()
            .filter(|given| Path::new(given).is_dir())
            .map(PathBuf::from)
            .expect("the proof stands only with TEHAS_PROOF_DIR naming the folder where the optimized release's files stand")
    }

    /// The release read reaches its host (10.3): over the optimized
    /// builds, a child of the setup opens with the entry's lender, the
    /// read answers through it as nobody, on the addresses the entry
    /// gave and no other. It reaches the network and starts a real child,
    /// so it stands ignored: no chain and no forge runs it. A person runs
    /// it with the word `TEHAS_PROOF_DIR` naming the folder where the
    /// optimized release's files stand, and its log goes with the report.
    #[test]
    #[ignore]
    fn the_release_read_of_a_setups_child_reaches_its_host() {
        use tehas_ports::{Actor, Caller, Site};
        let root = proof_folder();
        let adapter = root.join("libexec").join("tehas-adapter");
        let repo = tehas_ports::RepoName::new(tehas_core::release::repo().expect("a project"))
            .expect("a name");
        let child = tehas_adapter_api::child::Child::start(
            &adapter,
            tehas_adapter_api::sockets::Socket::Console,
            &repo,
            None,
            tehas_core::read_folder::sum_of,
        )
        .expect("the optimized child stands");
        let lender = entry_lender(std::sync::Arc::new(crate::ids::ChildToken::new("a-token")))
            .expect("the entry carries hosts");
        let hosts = tehas_core::features::release_entry_hosts().expect("the entry carries hosts");
        let resolved = lender.resolved(Some(std::time::Duration::from_secs(5)));
        let named: Vec<&str> = resolved.iter().map(|(host, _)| host.as_str()).collect();
        assert_eq!(named, hosts, "the lender names no other host");
        let site = child
            .site(Ok(None), Some(lender), None)
            .expect("the child hands its site over");
        let mut host = site
            .code_host(&Actor::Anonymous, Caller::new("setup proof"))
            .expect("the read answers as nobody");
        let list = host
            .recent_releases(std::num::NonZeroU32::new(10).expect("ten"))
            .expect("the read answers through the entry's lender");
        assert!(!list.items.is_empty(), "the child answered no release");
    }

    /// The component beside the program is the one the release pins: its
    /// bytes read as the pin names. It reads the proof folder, so it
    /// stands ignored beside its sibling: a person runs it with the word
    /// `TEHAS_PROOF_DIR` naming the folder where the optimized release's
    /// files stand, and its log goes with the report.
    #[test]
    #[ignore]
    fn the_component_beside_the_program_is_the_pinned_one() {
        let root = proof_folder();
        let pinned = tehas_core::features::AdapterPin::parse(crate::plugin::RELEASE_PIN)
            .expect("the head's pin reads");
        let bytes = fs::read(
            root.join("libexec")
                .join(tehas_core::features::ADAPTER_COMPONENT),
        )
        .expect("a component stands beside the program");
        assert_eq!(
            tehas_core::sum::sha256_hex(&bytes),
            pinned.component,
            "the component beside the program is not the pinned one"
        );
    }

    /// The App ask leaves the setup's own opener (10.3, the credential
    /// proof): over the optimized builds, `open_credential_child` stands
    /// the child with the entry's lender and nothing else, a made-up
    /// code is asked of the conversion, and the call ends Forbidden,
    /// the component's own table for a site that answered the code with
    /// its refusal. The port counts ends and not requests; what shows a
    /// request left is the control of the earlier proof log, where the
    /// same call with no address lent ended Unavailable with sent no:
    /// here the host had addresses to dial and the end is the site's
    /// answer, so a request left and the site spoke. It reaches the
    /// network and starts a real child, so it stands ignored beside its
    /// siblings: a person runs it with the word `TEHAS_PROOF_DIR` naming
    /// the folder where the optimized release's files stand, and its log
    /// goes with the report. The law lends nothing of its own: the run's
    /// lender keeps none, so the entry's hosts alone name the way out.
    #[test]
    #[ignore]
    fn the_made_up_code_leaves_the_setups_own_opener_and_comes_back_forbidden() {
        let root = proof_folder();
        let adapter = root.join("libexec").join("tehas-adapter");
        let repo = tehas_ports::RepoName::new(tehas_core::release::repo().expect("a project"))
            .expect("a name");
        let mut creds = open_credential_child(
            &adapter,
            &repo,
            tehas_core::features::release_entry_hosts(),
            std::sync::Arc::new(NoKeys),
            None,
        )
        .expect("the setup's own opener stands the child");
        let got = creds.app_made(&tehas_ports::SetupCode::new(
            "a-code-that-was-never-taken-by-any-browser",
        ));
        assert_eq!(
            got.as_ref().err(),
            Some(&tehas_ports::Outcome::Forbidden),
            "the made-up code ended with the component's refusal of the site's answer: {got:?}"
        );
        let reports = creds.take_reports().expect("the take answers");
        let ended = reports
            .iter()
            .find(|r| r.outcome == tehas_ports::Outcome::Forbidden)
            .expect("the port counted the Forbidden end of the call it made");
        assert!(
            ended.calls >= 1,
            "the count of ends says one call left: {reports:?}"
        );
    }
}
