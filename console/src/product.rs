//! The product contract, for `tehas check-product` and `tehas init-product`.
//! The commands load the settings and hand over: this reads TEHAS_HOME,
//! TEHAS_REPO, TEHAS_WORK_REPO, TEHAS_INSTANCE_DIR and PI_ENSEMBLE_IMAGE from
//! the environment `console run` left. What each does is its text,
//! src/usage/check-product.txt and src/usage/init-product.txt.
//!
//!   console check-product [--sandbox]
//!     The checks, one line each, and state/check-product.json. Exit 0 every
//!     check passed, 1 the sandbox could not be run, 3 a check failed, 64
//!     usage, 78 a setting is missing or the slice cannot be used, 141 the
//!     reader went away.
//!   console check-product table
//!     The row of test/sandbox_test.sh's table of runs for the one container
//!     started here, read off the arguments it is started with.
//!   console init-product <branch> [--dry-run]
//!     The missing contract files, on tehas/init-product off origin/<branch>,
//!     pushed with the factory's own token through its credential helper
//!     (the one host function of ops), and proposed in a pull request. Where
//!     the operator's adapter serves the ports the pull request opens
//!     through the code host port and no gh runs; the words it says and the
//!     exits are the same. Exit 0 the pull request is open, or nothing is
//!     missing, 1 git or gh failed, the open was refused, or the branch is
//!     already on origin, 64 usage, 78 <branch> is that branch, a setting is
//!     missing, or the operator's adapter cannot be reached.

use serde_json::Value;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tehas_core::file::{read_regular, write_below, Temp};
use tehas_core::git_call::{self, At};
use tehas_core::home::{Home, State};
use tehas_core::install::{self, Step};
use tehas_core::sandbox::{
    asks_for_merges, cycles_read_the_product_settings, CYCLE_MERGE, WORK_FILE,
};
use tehas_core::settings::load::Vars;
use tehas_core::{call, exit, sandbox, slice, time};
use tehas_ops::setup::{the_factory_git, FactoryGit};

const HEAD: &str = "tehas/init-product";
const COMMIT: &str = "The tehas contract files";
const SETUP: &str = ".pi/worktree-setup";
const SMOKE: &str = ".pi/smoke-cmd";
/// More than the longest name a gate leaves.
const GATE_NAME_MAX: u64 = 32;

const AGENTS: &str = "# AGENTS.md

Rules for agents working in this repository.

## What this is

<What the product is and how the repository is laid out.>

## Rules

- <What never to touch, architecture rules, anything agents get wrong.>
- Open a pull request and stop. Never push to the default branch.

## Verify

`.pi/verify-cmd` is the fast gate. Run it before you say a change is done.

## Commits

<Commit style.>";

const CHECK: &str = "# Guessed by tehas init-product from the repository's files. A person should
# check it: the first line that is not empty or a comment is run.";

const NO_GUESS: &str = "# tehas init-product could not guess a gate from the repository's files.
# Write the command that tests the product on the first line that is not a comment.";

/// Whether a line could not be printed because the reader had gone. The run
/// goes on, so its scratch directory and result file are seen to, and ends 141.
static CLOSED: AtomicBool = AtomicBool::new(false);

fn say(line: &str) {
    if let Err(e) = writeln!(io::stdout(), "{line}") {
        if e.kind() == io::ErrorKind::BrokenPipe {
            CLOSED.store(true, Ordering::Relaxed);
        }
    }
}

/// `rc`, or 141 when the reader went away.
fn or_closed(rc: u8) -> u8 {
    if CLOSED.load(Ordering::Relaxed) {
        exit::CLOSED
    } else {
        rc
    }
}

fn complain(line: &str) {
    let _ = writeln!(io::stderr(), "{line}");
}

fn setting(name: &str) -> Result<String, u8> {
    match std::env::var(name) {
        Ok(value) if !value.is_empty() => Ok(value),
        _ => {
            complain(&format!("tehas: {name} is not set"));
            Err(78)
        }
    }
}

/// The environment this command carries, in the form the ops host
/// function takes it: the settings `console run` left stand.
fn host_vars() -> Vars {
    use std::os::unix::ffi::OsStringExt;
    Vars::new(std::env::vars_os().map(|(k, v)| (k.into_vec(), v.into_vec())))
}

fn git(dir: &str) -> Command {
    git_call::git(At::Checkout(dir.as_ref()))
}

// What a command printed, without its last newlines, when it worked.
fn read(command: &mut Command) -> Option<String> {
    let done = command.stderr(Stdio::null()).output().ok()?;
    done.status.success().then(|| {
        let text = String::from_utf8_lossy(&done.stdout);
        text.trim_end_matches('\n').to_string()
    })
}

fn ran(command: &mut Command) -> bool {
    command.status().is_ok_and(|s| s.success())
}

fn quiet(command: &mut Command) -> bool {
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

// A directory under $TEHAS_HOME/tmp/<product>, so no two products share one.
// It goes when this ends, on a signal too.
struct Scratch(String);

impl Scratch {
    fn new(home: &str, repo: &str, name: &str) -> Option<Scratch> {
        let product = repo.rsplit('/').next().unwrap_or(repo);
        let tmp = format!("{home}/tmp/{product}");
        if let Err(e) = fs::create_dir_all(&tmp) {
            complain(&format!("tehas: {tmp}: {e}"));
            return None;
        }
        let done = Command::new("mktemp")
            .arg("-d")
            .arg(format!("{tmp}/{name}.XXXXXX"))
            .stderr(Stdio::inherit())
            .output()
            .ok()?;
        if !done.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&done.stdout);
        let path = text.trim_end_matches('\n').to_string();
        remove_on_signal(PathBuf::from(&path));
        Some(Scratch(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        // The product's directory goes once nothing else is in it.
        if let Some(parent) = Path::new(&self.0).parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

fn remove_on_signal(path: PathBuf) {
    let Ok(mut signals) = Signals::new([SIGHUP, SIGINT, SIGTERM]) else {
        return;
    };
    std::thread::spawn(move || {
        if let Some(signal) = signals.forever().next() {
            let _ = fs::remove_dir_all(&path);
            if let Some(parent) = path.parent() {
                let _ = fs::remove_dir(parent);
            }
            process::exit(128 + signal);
        }
    });
}

pub fn check(given: &[String]) -> u8 {
    let sandbox = match given {
        [] => false,
        [a] if a == "--sandbox" => true,
        [a] if a == "table" => {
            say(&table());
            return or_closed(0);
        }
        _ => {
            complain("usage: tehas check-product [--sandbox]");
            return 64;
        }
    };
    or_closed(checks(sandbox).unwrap_or_else(|code| code))
}

// One run's lines and the failures among them.
#[derive(Default)]
struct Run {
    failures: Vec<String>,
}

impl Run {
    fn pass(&self, name: &str, words: &str) {
        say(&format!("ok    {name:<8} {words}"));
    }
    /// What a person has to look at: no check, so nothing of it is written.
    fn remark(&self, name: &str, words: &str) {
        say(&format!("note  {name:<8} {words}"));
    }
    fn fail(&mut self, name: &str, words: String) {
        say(&format!("FAIL  {name:<8} {words}"));
        self.failures.push(words);
    }
}

fn checks(sandbox: bool) -> Result<u8, u8> {
    let home = setting("TEHAS_HOME")?;
    let name = setting("TEHAS_REPO")?;
    let repo = setting("TEHAS_WORK_REPO")?;
    let instance = setting("TEHAS_INSTANCE_DIR")?;
    let models_file = format!("{instance}/models.json");
    let bound = if sandbox { verify_bound()? } else { 0 };

    let mut run = Run::default();
    let branch = tehas_core::settings::branch().ok();
    let head = format!(
        "refs/remotes/origin/{}",
        branch.as_deref().unwrap_or("HEAD")
    );
    let head = head.as_str();
    let mut known = false;
    if !Path::new(&repo).join(".git").is_dir() {
        let at = tehas_core::settings::folder("TEHAS_WORK_REPO", &repo);
        run.fail("origin", format!("no product checkout at {at}"));
    } else {
        let url = read(git(&repo).args(["config", "--get", "remote.origin.url"]));
        match origin_mismatch(&repo, &name, url.as_deref().unwrap_or("")) {
            None => run.pass("origin", &format!("{repo} is a clone of {name}")),
            Some(words) => run.fail("origin", words),
        }
        // The commit's own tree, which has no path.
        known = branch.is_some() && in_commit(&repo, head, "");
        match branch.as_deref() {
            Some(name) if known => {
                run.pass("default", &format!("cycles start from origin/{name}"));
            }
            Some(name) => run.fail(
                "default",
                format!("no origin/{name} in {repo}, where cycles start: fetch it there, or correct TEHAS_BRANCH"),
            ),
            None => run.fail(
                "default",
                format!("origin/HEAD is not set: run git -C {repo} remote set-head origin --auto"),
            ),
        }
    }

    let mut sandboxed = None;
    if known {
        let command_of = |path: &str| {
            let file = read(git(&repo).args(["show", &format!("{head}:{path}")]));
            first_command(&file.unwrap_or_default())
        };
        if in_commit(&repo, head, "AGENTS.md") {
            run.pass("agents", "AGENTS.md");
        } else {
            let words = "no AGENTS.md: tehas init-product proposes one";
            run.fail("agents", words.to_string());
        }
        let quick = command_of(".pi/verify-cmd");
        if quick.is_empty() {
            let words = "no command in .pi/verify-cmd: tehas init-product proposes one";
            run.fail("gate", words.to_string());
        } else {
            run.pass("gate", &format!(".pi/verify-cmd: {quick}"));
        }
        let work = in_commit(&repo, head, WORK_FILE).then(|| {
            read(git(&repo).args(["show", &format!("{head}:{WORK_FILE}")])).unwrap_or_default()
        });
        let lean = work.as_deref().map_or(Ok(Vec::new()), lean_checks);
        match &lean {
            Ok(checks) => {
                for check in checks {
                    let words = format!("{WORK_FILE} {}: {}", check.name, check.shown());
                    run.pass("gate", &words);
                }
            }
            Err(words) => run.fail("gate", format!("{WORK_FILE}{words}")),
        }
        let settings = read(git(&repo).args(["show", &format!("{head}:.pi/settings.json")]));
        let models = fs::read_to_string(&models_file).ok();
        match model_check(
            settings.as_deref(),
            models.as_deref(),
            &models_said(&instance),
        ) {
            Ok(words) => run.pass("model", &words),
            Err(words) if cycles_read_the_product_settings(&sandbox::host_settings()) => {
                run.fail("model", words);
            }
            Err(words) => run.remark("model", &format!("{words}. No cycle reads that file, so none is held up: it counts for tehas dev, in a project that a person has trusted")),
        }
        let install = install::steps(&repo, head);
        match &install {
            None => run.fail("install", format!("git could not list the files of {head}")),
            Some(steps) if steps.is_empty() => {
                run.pass(
                    "install",
                    "no lockfile and no .pi/install-cmd: nothing to install",
                );
            }
            Some(steps) => {
                for step in steps {
                    run.pass("install", &step.line());
                }
            }
        }
        let on = std::env::var(CYCLE_MERGE).is_ok_and(|value| value == "1");
        if on && work.as_deref().is_some_and(asks_for_merges) {
            let branch = branch.as_deref().unwrap_or_default();
            run.remark("merge", &format!("a cycle may merge into {branch}: {CYCLE_MERGE} is on and {WORK_FILE} asks for it. Not checked: whether {branch} requires status checks, and tehas looks at none before a merge. The tehas manual has two commands that show them, `/new-project#before-a-cycle-may-merge` on the factory's docs server"));
        }
        // A file lean refuses stops every cycle: no other command stands in for it.
        if let (true, Ok(mut checks)) = (sandbox, lean) {
            if checks.is_empty() {
                let full = command_of(".pi/verify-cmd-full");
                let command = if full.is_empty() { quick } else { full };
                checks.push(Check { name: "", command });
            }
            let gates = Gates {
                checks,
                smoke: command_of(SMOKE),
                install: install.unwrap_or_default(),
                setup: in_commit(&repo, head, ".pi/worktree-setup"),
            };
            sandboxed = in_sandbox(&home, &name, &repo, gates, bound, &mut run)?;
        }
    }

    write_result(&home, &run.failures, sandboxed);
    Ok(if run.failures.is_empty() {
        exit::OK
    } else {
        exit::NO
    })
}

fn in_commit(repo: &str, head: &str, path: &str) -> bool {
    quiet(git(repo).args(["cat-file", "-e", &format!("{head}:{path}")]))
}

// The instance's models.json as a line names it: by the setting where that is no path.
fn models_said(instance: &str) -> String {
    let folder = tehas_core::settings::folder("TEHAS_INSTANCE_DIR", instance);
    format!("{folder}/models.json")
}

// What is wrong with the checkout's origin, the words of tehas_checkout.
fn origin_mismatch(dir: &str, repo: &str, url: &str) -> Option<String> {
    let url = url.strip_suffix('/').unwrap_or(url);
    let url = url.strip_suffix(".git").unwrap_or(url);
    if url.ends_with(&format!("/{repo}")) || url.ends_with(&format!(":{repo}")) {
        return None;
    }
    let found = if url.is_empty() { "nothing" } else { url };
    let found = tehas_core::text::address(found);
    let wanted = if tehas_core::settings::rules::is_repo(repo) {
        repo
    } else {
        "the repository of TEHAS_REPO"
    };
    Some(format!("{dir} is a checkout of {found}, not of {wanted}"))
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

// The first line that is not empty or a comment.
fn first_command(file: &str) -> String {
    file.split('\n')
        .find(|line| {
            let line = line.trim_start_matches(is_space);
            !line.is_empty() && !line.starts_with('#')
        })
        .unwrap_or("")
        .to_string()
}

// A value of .pi/settings.json as a string in jq prints it: false and null
// are the empty word.
fn word(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

// jq's `any(.id == $m)`: it stops at the first match, and an entry before one
// that is neither an object nor null stops the search unlisted.
fn listed_in(models: &Value, model: &str) -> bool {
    let entries: Vec<&Value> = match models {
        Value::Array(list) => list.iter().collect(),
        Value::Object(map) => map.values().collect(),
        _ => return false,
    };
    for entry in entries {
        if !matches!(entry, Value::Object(_) | Value::Null) {
            return false;
        }
        if entry["id"] == model {
            return true;
        }
    }
    false
}

// The model check: the words of a pass, or of a failure.
fn model_check(
    settings: Option<&str>,
    models: Option<&str>,
    models_file: &str,
) -> Result<String, String> {
    let Some(settings) = settings else {
        return Ok("no .pi/settings.json, the instance's model is used".to_string());
    };
    let invalid = || ".pi/settings.json is not valid JSON".to_string();
    let parsed: Value = serde_json::from_str(settings).map_err(|_| invalid())?;
    if !matches!(parsed, Value::Object(_) | Value::Null) {
        return Err(invalid());
    }
    let pm = format!(
        "{}/{}",
        word(&parsed["defaultProvider"]),
        word(&parsed["defaultModel"])
    );
    if pm == "/" {
        return Ok(".pi/settings.json names no model, the instance's is used".to_string());
    }
    let (provider, model) = pm.split_once('/').unwrap_or((&pm, ""));
    let listed = models
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .is_some_and(|models| listed_in(&models["providers"][provider]["models"], model));
    if listed {
        Ok(format!(".pi/settings.json names {pm}"))
    } else {
        Err(format!(
            ".pi/settings.json names {pm}, which {models_file} does not list"
        ))
    }
}

/// The commands of that file a cycle runs, in the order it runs them.
const LEAN_CHECKS: [&str; 2] = ["verify.fast", "verify.full"];

/// One command of the gates.
struct Check {
    /// Its name in `WORK_FILE`, or nothing for a command of a file of its own.
    name: &'static str,
    command: String,
}

impl Check {
    fn shown(&self) -> String {
        shown(&self.command)
    }
}

/// A command as it is shown: on one line, and with no character that moves the
/// cursor of a terminal.
fn shown(command: &str) -> String {
    let plain = command.replace(|c: char| c.is_control(), " ");
    plain.trim().to_string()
}

/// The checks `text`, a `.pi/work.json`, names; none when it names none. Err:
/// what is wrong with the file, to follow its name. Lean holds the file to more
/// than this, and stops a cycle at its start on a file with another version.
fn lean_checks(text: &str) -> Result<Vec<Check>, String> {
    let file: Value = serde_json::from_str(text).map_err(|_| " is not valid JSON".to_string())?;
    let file = file.as_object().ok_or(" is not a JSON object")?;
    if file.get("version").and_then(Value::as_f64) != Some(1.0) {
        return Err(": version is not 1, and lean refuses the file".to_string());
    }
    let Some(verify) = file.get("verify") else {
        return Ok(Vec::new());
    };
    let verify = verify.as_object().ok_or(": verify is not an object")?;
    let mut checks = Vec::new();
    for name in LEAN_CHECKS {
        let key = name.trim_start_matches("verify.");
        match verify.get(key) {
            None => {}
            Some(Value::String(command)) if command.trim().is_empty() => {}
            Some(Value::String(command)) => checks.push(Check {
                name,
                command: command.clone(),
            }),
            Some(_) => return Err(format!(": {name} is not a text")),
        }
    }
    Ok(checks)
}

struct Gates {
    checks: Vec<Check>,
    smoke: String,
    install: Vec<Step>,
    setup: bool,
}

/// The seconds the gates' container may run: TEHAS_VERIFY_TIMEOUT, the bound
/// of one run of the gate in a cycle.
fn verify_bound() -> Result<u64, u8> {
    let text = setting("TEHAS_VERIFY_TIMEOUT")?;
    match text.parse::<u64>() {
        Ok(n) if n > 0 => Ok(n),
        _ => {
            complain(&format!(
                "tehas: {} is not a whole number of seconds",
                tehas_core::settings::named("TEHAS_VERIFY_TIMEOUT", &text)
            ));
            Err(78)
        }
    }
}

// The name of a container of the check: the mktemp suffix of its scratch
// directory and what it runs, so a container that outlives its bound can be
// killed.
fn container_name(dir: &str, what: &str) -> String {
    let base = Path::new(dir)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let id = base.rsplit_once('.').map_or(&*base, |(_, id)| id);
    format!("tehas-check-product-{id}-{what}")
}

// Kill a container of the check by its name. Ending the docker client leaves
// the container running.
fn kill_container(name: &str) {
    quiet(Command::new("docker").args(["kill", name]));
}

/// The limits a cycle's container has on this host, made by the code tehas
/// work makes them with, so the gates run with the memory and CPUs a cycle's
/// gate has. A slice that cannot be used is 78, as it is for tehas work.
fn limits() -> Result<Vec<String>, u8> {
    let who = "tehas check-product";
    let load = slice::Load::from_env();
    match sandbox::take(&slice::Host::here(), &load, who, "the gates") {
        Ok(taken) => Ok(taken.limits),
        Err(line) => {
            complain(&line);
            Err(78)
        }
    }
}

// A container of the check: <dir> mounted at its own path, <at> the directory
// it starts in, bash its entrypoint, <name> its name, <limits> a cycle's.
fn container(
    dir: &str,
    at: &str,
    image: &str,
    user: &str,
    name: &str,
    limits: &[String],
) -> Vec<String> {
    let mut argv: Vec<String> = ["run", sandbox::NEVER_PULL, "--rm", "--name", name]
        .map(String::from)
        .to_vec();
    argv.extend_from_slice(limits);
    argv.extend(
        [
            "--user",
            user,
            "-e",
            "HOME=/home/vscode",
            "-v",
            &format!("{dir}:{dir}"),
            "-w",
            at,
            "--entrypoint",
            "bash",
            image,
        ]
        .map(String::from),
    );
    argv
}

// The arguments of the gates' container. console/tests/check_product.rs pins
// them in order, and table() reads this file's rows of the table of runs off
// them.
// <dir> holds the clone and the worktree of it the gates run in, as a cycle has
// them.
// them. The commands of WORK_FILE leave their name in <dir>/gate as they start,
// so a failure can say which it was.
fn gates_run(dir: &str, image: &str, user: &str, limits: &[String], gates: &Gates) -> Vec<String> {
    let mut script = String::new();
    if gates.setup {
        script.push_str("sh .pi/worktree-setup && ");
    }
    let told = gates.checks.iter().any(|check| !check.name.is_empty());
    let note = |name: &str| match told {
        true => format!("printf %s {name} >../gate && "),
        false => String::new(),
    };
    let steps = gates.checks.iter().zip(1..);
    let mut steps: Vec<String> = steps
        .map(|(check, n)| format!("{}sh -c \"${n}\"", note(check.name)))
        .collect();
    if !gates.smoke.is_empty() {
        let n = gates.checks.len() + 1;
        steps.push(format!("{}sh -c \"${n}\"", note(SMOKE)));
    }
    script.push_str(&steps.join(" && "));
    let name = container_name(dir, "gates");
    let mut argv = container(dir, &format!("{dir}/tree"), image, user, &name, limits);
    argv.extend(["-c", &script, "gates"].map(String::from));
    argv.extend(gates.checks.iter().map(|check| check.command.clone()));
    argv.push(gates.smoke.clone());
    argv
}

// The command that ran last in the gates' container, by the name it left in
// <dir>/gate: the words for it, and the command. Nothing where it left none, or
// where the product's own command put something else there. The folder is the
// product's while its commands run, so what is there is read as a stranger's: a
// few bytes of a plain file, through no link and with no wait at a pipe.
fn last_gate(dir: &str, gates: &Gates) -> Option<(String, String)> {
    let (left, _) = read_regular(&Path::new(dir).join("gate"), GATE_NAME_MAX).ok()?;
    let left = String::from_utf8(left).ok()?;
    if left == SMOKE && !gates.smoke.is_empty() {
        return Some((SMOKE.to_string(), shown(&gates.smoke)));
    }
    let named = |check: &&Check| !check.name.is_empty() && check.name == left;
    let check = gates.checks.iter().find(named)?;
    Some((format!("{} of {WORK_FILE}", check.name), check.shown()))
}

// The container of the product's install, at the root of the clone.
fn install_run(
    dir: &str,
    image: &str,
    user: &str,
    limits: &[String],
    steps: &[Step],
) -> Vec<String> {
    let name = container_name(dir, "install");
    let mut argv = container(dir, &format!("{dir}/clone"), image, user, &name, limits);
    argv.extend(["-c".to_string(), install::script(steps)]);
    argv
}

fn table() -> String {
    let image = "PI_ENSEMBLE_IMAGE";
    let gates = Gates {
        checks: Vec::new(),
        smoke: String::new(),
        install: Vec::new(),
        setup: false,
    };
    let rows = [
        gates_run("", image, "", &[], &gates),
        install_run("", image, "", &[], &[]),
    ];
    let rows = rows.iter().map(|argv| {
        let at = argv.iter().position(|a| a == "--entrypoint");
        let entry = at.map_or("", |i| &argv[i + 1]);
        format!("check-product\t{image}\t{entry}")
    });
    rows.collect::<Vec<_>>().join("\n")
}

// The product's install in the clone, in the image. Ok when it passed; else
// the failures it is said as. Its error stream goes to ours line by line, and
// only the lines that name a missing tool are kept.
fn installed(
    dir: &str,
    image: &str,
    user: &str,
    limits: &[String],
    steps: &[Step],
) -> Result<(), Vec<String>> {
    let wait = install::WAIT.to_string();
    let mut run = Command::new("timeout");
    run.args(["-k", "10", &wait, "docker"])
        .args(install_run(dir, image, user, limits, steps))
        .stdin(Stdio::null())
        .stdout(Stdio::inherit());
    let mut lacking = Vec::new();
    let Ok(rc) = call::errors_until_its_end(&mut run, |line| {
        eprintln!("{line}");
        lacking.extend(install::missing(line));
    }) else {
        return Err(vec![
            "docker could not be started for the install".to_string()
        ]);
    };
    if rc == 0 {
        return Ok(());
    }
    if rc == install::MISSING && !lacking.is_empty() {
        return Err(lacking
            .iter()
            .map(|tool| format!("no {tool} in the sandbox image"))
            .collect());
    }
    if matches!(rc, 124 | 137) {
        return Err(vec![format!("the install did not end within {wait}s")]);
    }
    Err(vec![format!("the install failed in {image} (exit {rc})")])
}

// The gates on a fresh clone in the image, run in a worktree of the clone as a
// cycle runs them, after the product's install at the root of the clone:
// whether they passed, or nothing when there was no gate to run.
fn in_sandbox(
    home: &str,
    name: &str,
    repo: &str,
    gates: Gates,
    bound: u64,
    run: &mut Run,
) -> Result<Option<bool>, u8> {
    let image = setting("PI_ENSEMBLE_IMAGE")?;
    // The depth a cycle's tree has, so the gates run on the history a cycle
    // gives them.
    let depth = tehas_core::depth::from_env().map_err(|line| {
        complain(&line);
        78u8
    })?;
    if gates.checks.iter().all(|check| check.command.is_empty()) {
        run.fail("sandbox", "no gate to run in the sandbox".to_string());
        return Ok(None);
    }
    let limits = limits()?;
    if !quiet(Command::new("docker").args(["image", "inspect", &image])) {
        let build = format!("{home}/sandbox/build.sh");
        complain(&format!(
            "tehas check-product: no sandbox image {image}: build it with {build}"
        ));
        return Err(1);
    }
    let dir = Scratch::new(home, name, "check-product").ok_or(1u8)?;
    let branch = tehas_core::settings::branch().map_err(|line| {
        complain(&line);
        78u8
    })?;
    let branch = branch.as_str();
    // A cycle's gate runs on its work branch, ahead of the branch it started
    // from. An empty commit puts the clone there too, so a gate that diffs
    // against that branch compares a proper ancestor and finds no change.
    let path = format!("{}/clone", dir.0);
    let path = path.as_str();
    let worktree = format!("{}/tree", dir.0);
    if !(sandbox::clone(repo, path, branch, depth)
        && ran(git(path).args(["checkout", "-q", "-b", "tehas/check-product"]))
        && ran(git(path).args([
            "-c",
            "user.name=tehas",
            "-c",
            "user.email=tehas@localhost",
            "commit",
            "-q",
            "--allow-empty",
            "--no-verify",
            "-m",
            "tehas check-product: no change",
        ]))
        && ran(git(path).args(["worktree", "add", "-q", "--detach", &worktree])))
    {
        complain(&format!(
            "tehas check-product: could not clone {repo} into {path}"
        ));
        return Err(1);
    }
    let user = format!(
        "{}:{}",
        read(Command::new("id").arg("-u")).unwrap_or_default(),
        read(Command::new("id").arg("-g")).unwrap_or_default()
    );
    if !gates.install.is_empty() {
        if let Err(failures) = installed(&dir.0, &image, &user, &limits, &gates.install) {
            for words in failures {
                run.fail("install", words);
            }
            return Ok(Some(false));
        }
        run.pass("install", &format!("the install passed in {image}"));
    }
    let argv = gates_run(&dir.0, &image, &user, &limits, &gates);
    let gated = gates_in(&argv, &container_name(&dir.0, "gates"), bound);
    match gated {
        Gated::Passed => run.pass("sandbox", &format!("the gates passed in {image}")),
        Gated::Failed => run.fail(
            "sandbox",
            match last_gate(&dir.0, &gates) {
                Some((name, command)) => format!("{name} failed in {image}: {command}"),
                None => format!("the gates failed in {image}"),
            },
        ),
        Gated::Outlived => run.fail(
            "sandbox",
            match last_gate(&dir.0, &gates) {
                Some((name, command)) => format!("{name} did not end within {bound}s (TEHAS_VERIFY_TIMEOUT, for all the gates together; a cycle gives each command 30 minutes or verify.tierMinutes) in {image}: {command}"),
                None => format!("the gates did not end within {bound}s (TEHAS_VERIFY_TIMEOUT) in {image}"),
            },
        ),
    }
    Ok(Some(gated == Gated::Passed))
}

#[derive(Debug, PartialEq, Eq)]
enum Gated {
    Passed,
    Failed,
    /// Still running at the bound, and killed.
    Outlived,
}

// The gates' container run to its end, for at most `bound` seconds. One still
// running then is killed by its name, so a gate that hangs fails the check
// instead of holding tehas setup.
fn gates_in(argv: &[String], name: &str, bound: u64) -> Gated {
    let Ok(mut child) = Command::new("docker").args(argv).spawn() else {
        return Gated::Failed;
    };
    let began = Instant::now();
    let bound = Duration::from_secs(bound);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Gated::Passed,
            Ok(Some(_)) | Err(_) => return Gated::Failed,
            Ok(None) if began.elapsed() < bound => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(None) => break,
        }
    }
    kill_container(name);
    // The client ends once its container is gone; one that does not is
    // killed after a grace.
    let gone = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if gone.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Gated::Outlived
}

// tehas_core::sandbox::clone: the tip the checkout last fetched,
// with the product's address as origin. Nothing comes from the network.
// One string as jq prints it: serde_json and jq differ on DEL alone.
fn json_string(s: &str) -> String {
    serde_json::to_string(s)
        .unwrap_or_default()
        .replace('\x7f', "\\u007f")
}

// The file as `jq -n` pretty-prints it.
fn result_text(at: &str, failures: &[String], sandbox: Option<bool>) -> String {
    let list = if failures.is_empty() {
        "[]".to_string()
    } else {
        let items: Vec<String> = failures
            .iter()
            .map(|f| format!("    {}", json_string(f)))
            .collect();
        format!("[\n{}\n  ]", items.join(",\n"))
    };
    let sandbox = sandbox.map_or("null".to_string(), |b| b.to_string());
    format!(
        "{{\n  \"v\": 1,\n  \"at\": \"{at}\",\n  \"ok\": {},\n  \"failures\": {list},\n  \"sandbox\": {sandbox}\n}}\n",
        failures.is_empty()
    )
}

fn write_result(home: &str, failures: &[String], sandbox: Option<bool>) {
    let at = Home::new(home);
    let state = at.state_dir();
    let file = at.state(State::CheckProduct);
    let text = result_text(&time::iso(time::now()), failures, sandbox);
    let written = fs::create_dir_all(&state).and_then(|()| {
        tehas_core::file::write_atomic(&file, text.as_bytes(), 0o644, &Temp::Predictable)
    });
    if written.is_err() {
        complain(&format!(
            "tehas check-product: could not write {}",
            file.display()
        ));
    }
}

pub fn init(given: &[String]) -> u8 {
    let (branch, dry) = match given {
        [b] => (b, false),
        [b, d] if d == "--dry-run" => (b, true),
        _ => {
            complain("usage: tehas init-product [--dry-run]");
            return 64;
        }
    };
    if branch == HEAD {
        complain(&format!("tehas init-product: the default branch is {HEAD}"));
        return 78;
    }
    or_closed(propose(branch, dry).unwrap_or_else(|code| code))
}

fn propose(branch: &str, dry: bool) -> Result<u8, u8> {
    let home = setting("TEHAS_HOME")?;
    let name = setting("TEHAS_REPO")?;
    let src = setting("TEHAS_WORK_REPO")?;
    // The direct road signs the factory's git with a token minted from
    // the App: the road says when the run must stop for the setting, and
    // it stops here, naming it, before it makes anything (#4421,
    // tehas-app/tehas-factory#5560).
    if let Some(setting_name) = tehas_ops::github::the_direct_road_app_setting() {
        setting(setting_name)?;
    }

    let scratch = Scratch::new(&home, &name, "init-product").ok_or(1u8)?;
    let tree = scratch.0.as_str();
    // The one address the factory's git keeps to, built from the
    // settings rather than copied from the checkout: the fetch below
    // reads the local checkout by path and the read and the push sign
    // on the product's own address, which is what the road's guard
    // holds every call to (tehas-app/tehas-factory#5560).
    let url = format!("https://github.com/{name}");
    let tip = format!("refs/remotes/origin/{branch}");
    if !(ran(git(tree).args(["init", "-q"]))
        && ran(git(tree).args(["remote", "add", "origin", &url]))
        && ran(git(tree).args(["fetch", "-q", "--no-tags", &src, &tip]))
        && ran(git(tree).args(["checkout", "-q", "-b", HEAD, "FETCH_HEAD"])))
    {
        complain(&format!(
            "tehas init-product: {src} has no origin/{branch} to start from"
        ));
        return Err(1);
    }

    let guessed = guess(Path::new(tree));
    let stack = guessed.stack;
    let mut files = vec![("AGENTS.md", AGENTS.to_string())];
    files.push((
        ".pi/verify-cmd",
        match &guessed.gate {
            Some(gate) => format!("{CHECK}\n# Stack: {stack}.\n{gate}"),
            None => NO_GUESS.to_string(),
        },
    ));
    if let Some(install) = &guessed.install {
        files.push((
            SETUP,
            format!("#!/bin/sh\n{CHECK}\n# Stack: {stack}.\nset -e\n{install}"),
        ));
    }

    let mut wrote = Vec::new();
    for (path, text) in &files {
        if quiet(git(tree).args(["cat-file", "-e", &format!("HEAD:{path}")])) {
            continue;
        }
        wrote.push(*path);
        if dry {
            say(&format!("=== {path}\n{text}"));
            continue;
        }
        // The mode is the one git records for the product's hook; this process
        // never runs it.
        let mode = if *path == SETUP { 0o755 } else { 0o644 };
        let text = format!("{text}\n");
        if let Err(e) = write_below(Path::new(tree), Path::new(path), text.as_bytes(), mode) {
            complain(&format!("tehas init-product: {path}: {e}"));
            return Err(1);
        }
    }

    if wrote.is_empty() {
        say(&format!(
            "tehas init-product: {name} has every file this proposes"
        ));
        return Ok(0);
    }
    let list = wrote.join(" ");
    say(&format!(
        "tehas init-product: stack {stack}; proposing {list}"
    ));
    if dry {
        return Ok(0);
    }
    // A read-only instance (#608): what the push and the pull request would
    // have been is said, and nothing leaves the host.
    if tehas_core::read_only::refuse(&format!("push {HEAD} to {name} and open its pull request")) {
        return Ok(0);
    }

    let vars = host_vars();
    // The read of origin needs the credential too, so it goes through the
    // one host function: it asks the token road first and stops the run
    // with the road's own line where the road gives no token, before a
    // push would create anything.
    let peek = match the_factory_git(&vars, FactoryGit::Peek { tree, branch: HEAD }) {
        Ok(ran) => ran,
        Err(why) => {
            complain(&format!("tehas init-product: {why}"));
            return Err(1);
        }
    };
    // A git call that failed says nothing about what origin holds: an
    // empty answer of a failed read is not an absence, and the run
    // says the exit it got instead of pushing over a branch it never
    // read (tehas-app/tehas-factory#5560).
    if peek.rc() != 0 {
        complain(&format!(
            "tehas init-product: the read of origin failed, git exit {}",
            peek.rc()
        ));
        return Err(1);
    }
    let on_origin = peek.out();
    if !on_origin.is_empty() {
        complain(&format!(
            "tehas init-product: {HEAD} is already on origin: review or close its pull request first"
        ));
        return Err(1);
    }
    let body = format!(
        "The files of the tehas contract that the default branch does not have yet: {list}.\n\n\
         The gate and the install step are guessed from the repository's files (stack: {stack}). \
         Check them, and fill in AGENTS.md, before you merge. \
         `tehas check-product` says what is still missing."
    );
    if !(ran(git(tree).args(["add", "--"]).args(&wrote))
        && ran(git(tree).args(["commit", "-q", "-m", COMMIT])))
    {
        complain(&format!(
            "tehas init-product: could not commit and push {HEAD}"
        ));
        return Err(1);
    }
    // The push asks the contents-write ask of the token road: a clone's
    // read token is kept elsewhere and answers nothing here.
    match the_factory_git(&vars, FactoryGit::Push { tree, branch: HEAD }) {
        Ok(ran) if ran.rc() == 0 => {}
        Ok(_) => {
            complain(&format!(
                "tehas init-product: could not commit and push {HEAD}"
            ));
            return Err(1);
        }
        Err(why) => {
            complain(&format!("tehas init-product: {why}"));
            return Err(1);
        }
    }
    let host_lookup = tehas_core::features::env_lookup;
    let opened = open_proposal(branch, &body, &Ask::of_the_host(&host_lookup));
    if let Some(text) = &opened.out {
        tehas_core::out!("{text}");
    }
    if let Some(line) = &opened.line {
        complain(line);
    }
    Ok(opened.rc)
}

/// The line for a pull request the site did not open: our frame and the
/// outcome's own line, never a host's words (Decided 69). The open asks the
/// site alone, so what stands in the brackets is what the answer gave.
fn not_opened(said: &str) -> String {
    format!("tehas init-product: the pull request of {HEAD} was not opened ({said})")
}

/// What asking for the open gave: the lines the run says on its two streams,
/// and the exit it takes. Every answer fills it, so the words and the exits
/// have one owner.
struct Opened {
    /// What the run says on standard output: where the site opened the
    /// change, the link a person follows.
    out: Option<String>,
    /// What the run says on its error stream when the open failed; None when
    /// it did not.
    line: Option<String>,
    rc: u8,
}

/// What the open is given: the parts of the host the branch settles on, as
/// the plan's writes give theirs, so a law hands its own and sees what each
/// branch asks. `of_the_host` reads them as the command does. The open runs
/// only where a site answers: the parts asked for are the ones the settle
/// needs, and a run that gives no site asks for no process.
struct Ask<'a> {
    lookup: &'a dyn Fn(&str) -> Option<String>,
    home: Option<PathBuf>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
    settle: crate::wiring::Settle,
}

impl<'a> Ask<'a> {
    /// The open of the command as the host gives it: the settings answered
    /// from the environment, the home and the pin of `wiring::home_pin`, and
    /// the operator's site settled by `tehas_ops::operator::operator_site_in`
    /// (the one rule the plan's writes follow).
    fn of_the_host(lookup: &'a dyn Fn(&str) -> Option<String>) -> Ask<'a> {
        let (home, pin) = crate::wiring::home_pin();
        Ask {
            lookup,
            home,
            pin,
            settle: tehas_ops::operator::operator_site_in,
        }
    }
}

/// The open of the proposal's pull request, the one place that decides who
/// answers it: the operator's site where the adapter serves the ports, and a
/// refusal on either answer that gives none. The settle is asked once, before
/// either branch; a refusal stops the run with 78 and starts no process, and
/// the open runs through the site.
fn open_proposal(branch: &str, body: &str, ask: &Ask<'_>) -> Opened {
    match crate::wiring::settle(ask.lookup, ask.home.as_deref(), ask.pin.clone(), ask.settle) {
        crate::wiring::Settled::Site(site) => open_on_site(site, branch, body),
        crate::wiring::Settled::Refused(why) => Opened {
            out: None,
            line: Some(format!("tehas init-product: {why}")),
            rc: 78,
        },
        crate::wiring::Settled::Direct => Opened {
            out: None,
            line: Some(format!(
                "tehas init-product: {}",
                tehas_core::features::no_site("the code host writes")
            )),
            rc: 78,
        },
    }
}

/// The open asked of the operator's site: one `open_change` of the code host
/// writes port, carrying the base, the head, the title and the body the gh
/// line carries today. It says the gh branch's words and takes its exits:
/// the outcome's line through `not_opened` on a refusal, where a person opens
/// the change on an open.
fn open_on_site(site: Box<dyn tehas_ports::Site>, branch: &str, body: &str) -> Opened {
    use tehas_ports::{Actor, Branch, Caller, Scope};
    let (Ok(head), Ok(base)) = (Branch::new(HEAD), Branch::new(branch)) else {
        return Opened {
            out: None,
            line: Some(not_opened("its branches are no branch names")),
            rc: 1,
        };
    };
    let new = tehas_ports::NewChange {
        head,
        base,
        title: COMMIT.to_string(),
        body: tehas_ports::Body::Text(body.to_string()),
        draft: false,
        closes: Vec::new(),
    };
    let (by, c) = (Actor::Ours(Scope::Full), Caller::new("init-product"));
    let asked = match site.code_host_writes(&by, c) {
        Ok(mut writes) => writes.open_change(&new),
        Err(outcome) => Err(outcome),
    };
    match asked {
        Ok(posted) => Opened {
            out: Some(posted.link.as_str().to_string()),
            line: None,
            rc: 0,
        },
        Err(e) => Opened {
            out: None,
            line: Some(not_opened(tehas_adapter_api::caller::said(&e))),
            rc: 1,
        },
    }
}

#[derive(Debug, PartialEq)]
struct Guess {
    stack: &'static str,
    gate: Option<String>,
    install: Option<String>,
}

impl Guess {
    fn of(stack: &'static str, gate: Option<&str>, install: Option<&str>) -> Guess {
        Guess {
            stack,
            gate: gate.map(String::from),
            install: install.map(String::from),
        }
    }
}

// The stack, the gate and the install step, from the tree's files.
fn guess(tree: &Path) -> Guess {
    let has = |name: &str| tree.join(name).is_file();
    if let Some(target) = make_target(tree) {
        return Guess {
            stack: "Makefile",
            gate: Some(format!("make {target}")),
            install: None,
        };
    }
    if has("package.json") {
        let (tool, install) = node_tool(tree);
        let json = fs::read_to_string(tree.join("package.json")).unwrap_or_default();
        let json: Value = serde_json::from_str(&json).unwrap_or(Value::Bool(false));
        let script = ["test", "check", "build"]
            .into_iter()
            .find(|t| !matches!(json["scripts"][t], Value::Null | Value::Bool(false)));
        let gate = script.map(|t| match t {
            "test" => format!("{tool} test"),
            t => format!("{tool} run {t}"),
        });
        return Guess {
            stack: "package.json",
            gate,
            install: Some(install.to_string()),
        };
    }
    if has("Cargo.toml") {
        return Guess::of("Cargo.toml", Some("cargo test"), Some("cargo fetch"));
    }
    if has("go.mod") {
        return Guess::of("go.mod", Some("go test ./..."), Some("go mod download"));
    }
    if has("pyproject.toml") {
        return if has("uv.lock") {
            Guess::of("pyproject.toml", Some("uv run pytest"), Some("uv sync"))
        } else {
            let (test, install) = ("python -m pytest", "pip install -e .");
            Guess::of("pyproject.toml", Some(test), Some(install))
        };
    }
    match workflow_run(tree) {
        Some(run) => Guess {
            stack: "a CI workflow",
            gate: Some(run),
            install: None,
        },
        None => Guess::of("nothing", None, None),
    }
}

// The Makefile's target of these names, by the order of the names.
fn make_target(tree: &Path) -> Option<&'static str> {
    let file = fs::read(tree.join("Makefile")).ok()?;
    let text = String::from_utf8_lossy(&file);
    ["test", "check", "verify"]
        .into_iter()
        .find(|t| text.split('\n').any(|l| l.starts_with(&format!("{t}:"))))
}

// The tool a package.json's lockfile says, and its install command.
fn node_tool(tree: &Path) -> (&'static str, &'static str) {
    let has = |name: &str| tree.join(name).is_file();
    if has("pnpm-lock.yaml") {
        ("pnpm", "pnpm install --frozen-lockfile")
    } else if has("yarn.lock") {
        ("yarn", "yarn install --frozen-lockfile")
    } else if has("bun.lockb") || has("bun.lock") {
        ("bun", "bun install --frozen-lockfile")
    } else if has("package-lock.json") {
        ("npm", "npm ci")
    } else {
        ("npm", "npm install")
    }
}

// The first run step of the CI workflows that tests anything: the .yml files,
// then the .yaml files, each in name order, read as one text.
fn workflow_run(tree: &Path) -> Option<String> {
    let mut names: Vec<PathBuf> = fs::read_dir(tree.join(".github/workflows"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| !path.is_dir())
        .collect();
    names.sort();
    let mut text = Vec::new();
    for extension in ["yml", "yaml"] {
        for path in &names {
            let name = path.file_name().map(|n| n.to_string_lossy());
            let hidden = name.is_some_and(|n| n.starts_with('.'));
            if !hidden && path.extension().is_some_and(|e| e == extension) {
                text.extend(fs::read(path).unwrap_or_default());
            }
        }
    }
    let text = String::from_utf8_lossy(&text);
    text.split('\n').find_map(run_step)
}

fn run_step(line: &str) -> Option<String> {
    let rest = line.trim_start_matches(|c| is_space(c) || c == '-');
    let run = rest.strip_prefix("run:")?.trim_matches(is_space);
    let lower = run.to_ascii_lowercase();
    let tests = ["test", "check", "verify", "lint"]
        .iter()
        .any(|w| lower.contains(w));
    tests.then(|| run.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_pull_request_not_opened_is_said_in_our_words() {
        // Told over the refusal: the open asks the site alone, so what
        // stands in the brackets is an outcome's own line, never what a
        // host printed. The frame is ours and it never shifts.
        assert_eq!(
            not_opened("this actor may not do this"),
            "tehas init-product: the pull request of tehas/init-product was not opened (this actor may not do this)"
        );
        let line = not_opened("timed out; it may have been sent");
        assert!(
            line.ends_with("(timed out; it may have been sent)"),
            "{line}"
        );
    }

    // The files of a tree and what is guessed from them.
    type Case<'a> = (
        &'a [(&'a str, &'a str)],
        &'a str,
        Option<&'a str>,
        Option<&'a str>,
    );

    fn guessed(files: &[(&str, &str)]) -> Guess {
        let dir = tehas_core::testdir::TestDir::new("product");
        for (name, text) in files {
            let file = dir.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        guess(&dir)
    }

    #[test]
    fn one_guess_for_each_stack() {
        let cases: &[Case] = &[
            (
                &[("Makefile", "test:\n")],
                "Makefile",
                Some("make test"),
                None,
            ),
            (
                &[("Makefile", "x:\ncheck: x\n")],
                "Makefile",
                Some("make check"),
                None,
            ),
            (
                &[("Makefile", "verify:\n")],
                "Makefile",
                Some("make verify"),
                None,
            ),
            (
                &[
                    ("package.json", r#"{"scripts":{"test":"x"}}"#),
                    ("package-lock.json", ""),
                ],
                "package.json",
                Some("npm test"),
                Some("npm ci"),
            ),
            (
                &[
                    ("package.json", r#"{"scripts":{"check":"x"}}"#),
                    ("yarn.lock", ""),
                ],
                "package.json",
                Some("yarn run check"),
                Some("yarn install --frozen-lockfile"),
            ),
            (
                &[
                    ("package.json", r#"{"scripts":{"build":"x"}}"#),
                    ("pnpm-lock.yaml", ""),
                ],
                "package.json",
                Some("pnpm run build"),
                Some("pnpm install --frozen-lockfile"),
            ),
            (
                &[("package.json", "{}"), ("bun.lockb", "")],
                "package.json",
                None,
                Some("bun install --frozen-lockfile"),
            ),
            (
                &[("package.json", "not json")],
                "package.json",
                None,
                Some("npm install"),
            ),
            (
                &[("Cargo.toml", "")],
                "Cargo.toml",
                Some("cargo test"),
                Some("cargo fetch"),
            ),
            (
                &[("go.mod", "")],
                "go.mod",
                Some("go test ./..."),
                Some("go mod download"),
            ),
            (
                &[("pyproject.toml", "")],
                "pyproject.toml",
                Some("python -m pytest"),
                Some("pip install -e ."),
            ),
            (
                &[("pyproject.toml", ""), ("uv.lock", "")],
                "pyproject.toml",
                Some("uv run pytest"),
                Some("uv sync"),
            ),
            (
                &[(
                    ".github/workflows/ci.yml",
                    "- run: ./configure\n  - run: ./Run-TESTS.sh  \n",
                )],
                "a CI workflow",
                Some("./Run-TESTS.sh"),
                None,
            ),
            (&[("README", "")], "nothing", None, None),
        ];
        for (files, stack, gate, install) in cases {
            assert_eq!(
                guessed(files),
                Guess::of(stack, *gate, *install),
                "{files:?}"
            );
        }
    }

    #[test]
    fn a_makefile_without_a_target_is_no_stack() {
        let files = [("Makefile", "all:\n xtest:\n"), ("go.mod", "")];
        assert_eq!(guessed(&files).stack, "go.mod");
    }

    #[test]
    fn workflows_read_yml_before_yaml_as_one_text() {
        let files = [
            (".github/workflows/a.yaml", "- run: make lint\n"),
            (".github/workflows/z.yml", "- run: make check\n"),
        ];
        assert_eq!(guessed(&files).gate.as_deref(), Some("make check"));
        let files = [
            (".github/workflows/a.yml", "- ru"),
            (".github/workflows/b.yml", "n: make test\n"),
        ];
        assert_eq!(guessed(&files).gate.as_deref(), Some("make test"));
    }

    #[test]
    fn a_folder_of_the_instance_that_is_no_path_is_not_said() {
        assert_eq!(models_said("/i"), "/i/models.json");
        assert_eq!(
            models_said("hunter2hunter"),
            "TEHAS_INSTANCE_DIR/models.json"
        );
    }

    #[test]
    fn the_origin_compare_is_tehas_checkout() {
        for url in [
            "https://github.com/acme/widget",
            "https://github.com/acme/widget.git",
            "https://github.com/acme/widget/",
            "https://github.com/acme/widget.git/",
            "git@github.com:acme/widget.git",
        ] {
            assert_eq!(origin_mismatch("/r", "acme/widget", url), None, "{url}");
        }
        let said = |url| origin_mismatch("/r", "acme/widget", url).unwrap();
        assert_eq!(
            said("https://x/acme/other.git"),
            "/r is a checkout of https://x/acme/other, not of acme/widget"
        );
        assert_eq!(said(""), "/r is a checkout of nothing, not of acme/widget");
        assert_eq!(
            origin_mismatch("/r", "hunter2hunter", "").unwrap(),
            "/r is a checkout of nothing, not of the repository of TEHAS_REPO"
        );
        assert_eq!(
            said("https://x/notacme/widget2"),
            "/r is a checkout of https://x/notacme/widget2, not of acme/widget"
        );
        assert_eq!(
            said("https://x.y/widget.git.git"),
            "/r is a checkout of https://x.y/widget.git, not of acme/widget"
        );
    }

    #[test]
    fn the_first_command_skips_comments_and_blanks_only() {
        assert_eq!(
            first_command("# one\n\n  \t\n  # two\n  make t \nmore"),
            "  make t "
        );
        assert_eq!(first_command("# only\n"), "");
        assert_eq!(first_command(""), "");
    }

    #[test]
    fn the_model_is_read_as_jq_reads_it() {
        let models = json!({"providers": {"lab": {"models": [{"id": "big"}]}}}).to_string();
        let check = |s: &str| model_check(Some(s), Some(&models), "m.json");
        assert_eq!(
            model_check(None, None, "m.json").unwrap(),
            "no .pi/settings.json, the instance's model is used"
        );
        let none = ".pi/settings.json names no model, the instance's is used";
        assert_eq!(check("{}").unwrap(), none);
        assert_eq!(check("null").unwrap(), none);
        assert_eq!(check(r#"{"defaultModel": false}"#).unwrap(), none);
        for bad in ["", "[1]", "1", "\"x\"", "true", "{"] {
            assert_eq!(
                check(bad).unwrap_err(),
                ".pi/settings.json is not valid JSON"
            );
        }
        assert_eq!(
            check(r#"{"defaultProvider": "lab", "defaultModel": "big"}"#).unwrap(),
            ".pi/settings.json names lab/big"
        );
        assert_eq!(
            check(r#"{"defaultModel": "big"}"#).unwrap_err(),
            ".pi/settings.json names /big, which m.json does not list"
        );
        assert!(model_check(Some(r#"{"defaultModel": "big"}"#), None, "m.json").is_err());
    }

    #[test]
    fn a_malformed_model_before_the_match_stops_the_search() {
        let id = |models: Value| listed_in(&models, "big");
        assert!(id(json!([null, {"id": "big"}])));
        assert!(id(json!({"a": {"id": "big"}})));
        assert!(id(json!([{"id": "big"}, 1])));
        assert!(!id(json!([1, {"id": "big"}])));
        assert!(!id(json!(["x", {"id": "big"}])));
        assert!(!id(json!("big")));
    }

    #[test]
    fn the_result_is_printed_as_jq_prints_it() {
        assert_eq!(
            result_text("T", &[], None),
            "{\n  \"v\": 1,\n  \"at\": \"T\",\n  \"ok\": true,\n  \"failures\": [],\n  \"sandbox\": null\n}\n"
        );
        let failures = ["a \"b\"\u{7f}\n".to_string(), "é".to_string()];
        assert_eq!(
            result_text("T", &failures, Some(false)),
            "{\n  \"v\": 1,\n  \"at\": \"T\",\n  \"ok\": false,\n  \"failures\": [\n    \"a \\\"b\\\"\\u007f\\n\",\n    \"é\"\n  ],\n  \"sandbox\": false\n}\n"
        );
    }

    #[test]
    fn the_container_is_given_what_it_was_given_in_order() {
        let gates = Gates {
            checks: vec![Check {
                name: "",
                command: "g".to_string(),
            }],
            smoke: String::new(),
            install: Vec::new(),
            setup: true,
        };
        let limits = ["--cgroup-parent", "tehas.slice", "--memory", "2048m"].map(String::from);
        let said = gates_run("/t/check-product.AbC123", "img", "1:2", &limits, &gates).join(" ");
        assert_eq!(
            said.replace("/t/check-product.AbC123", "/t"),
            "run --pull=never --rm --name tehas-check-product-AbC123-gates --cgroup-parent tehas.slice --memory 2048m --user 1:2 \
             -e HOME=/home/vscode -v /t:/t -w /t/tree --entrypoint bash img \
             -c sh .pi/worktree-setup && sh -c \"$1\" gates g "
        );
        let said = install_run("/t", "img", "1:2", &limits, &[]).join(" ");
        assert!(said.starts_with(
            "run --pull=never --rm --name tehas-check-product-t-install --cgroup-parent tehas.slice --memory 2048m --user "
        ));
        assert!(said.contains(" -v /t:/t -w /t/clone --entrypoint bash img -c set -e\n"));
        assert_eq!(
            table(),
            "check-product\tPI_ENSEMBLE_IMAGE\tbash\ncheck-product\tPI_ENSEMBLE_IMAGE\tbash"
        );
    }

    // A host of 96 CPUs whose slice is 185 GiB, in four containers: the gates
    // get a cycle's quarter of the memory and the quota of all CPUs but one,
    // and no cpuset, as a cycle has none.
    #[test]
    fn the_gates_have_the_limits_a_cycle_has() {
        let host = slice::Usable {
            max: 185 * 1_073_741_824,
            active: "active".into(),
            ceiling_mb: 185 * 1024 / 4,
            cpus: 96,
            nproc: 96,
        };
        let load = slice::Load {
            reserve: "2g".into(),
            containers: "4".into(),
            cycles: "3".into(),
            slots: "1".into(),
        };
        let limits = slice::limits(&host, &load).unwrap();
        let gates = Gates {
            checks: vec![Check {
                name: "",
                command: "g".to_string(),
            }],
            smoke: String::new(),
            install: Vec::new(),
            setup: false,
        };
        let said = gates_run("/t", "img", "1:2", &limits, &gates).join(" ");
        assert!(said.contains(
            " --cgroup-parent tehas.slice --memory 47360m --memory-swap 47360m \
             --memory-reservation 2g --cpus 95.00 --pids-limit 4096 --cpu-shares 1024 --user 1:2 "
        ));
        assert!(!said.contains("cpuset"));
    }

    // The laws of the open: the proposal's pull request follows the branch
    // the settle gives, over the ports' fake, as the plan's laws hold its
    // writes. A law hands its branch its own lookups, planted world and
    // settle, and the counters below: nothing of the outside world is
    // reached. The open asks the site alone: an answer that gives none is
    // refused, and these laws hold that no law ever sees a process.

    thread_local! {
        /// How often the settle was asked.
        static OPEN_SETTLES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// The world the law's fake site answers from, where the law planted one.
        static OPEN_WORLD: std::cell::RefCell<Option<tehas_ports::fake::World>> =
            const { std::cell::RefCell::new(None) };
        /// The words a law plants for the settle to refuse with, where it
        /// wants the refusal rather than the direct answer.
        static OPEN_REFUSE: std::cell::RefCell<Option<String>> =
            const { std::cell::RefCell::new(None) };
    }

    /// A settle that counts the ask, refuses with the law's planted words
    /// where it gave them, and answers otherwise with the law's fake site
    /// over its world, or with the direct answer where the law planted none.
    fn law_settle(
        _lookup: &dyn Fn(&str) -> Option<String>,
        _home: Option<&std::path::Path>,
        _pin: Result<Option<tehas_ports::ProjectId>, String>,
    ) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
        OPEN_SETTLES.with(|n| n.set(n.get() + 1));
        if let Some(why) = OPEN_REFUSE.with(|r| r.borrow().clone()) {
            return Err(why);
        }
        let world = OPEN_WORLD.with(|w| w.borrow().clone());
        Ok(world.map(|world| {
            Box::new(tehas_ports::fake::FakeSite::new(&world)) as Box<dyn tehas_ports::Site>
        }))
    }

    const LAW_BASE: &str = "main";
    const LAW_BODY: &str =
        "The files of the tehas contract that the default branch does not have yet.";

    /// The open of a proposal, driven with a law's branch: the world to
    /// plant (the served answer), or none (the direct one), and the words
    /// for the settle to refuse with, where the law wants the refusal.
    fn drive(world: Option<tehas_ports::fake::World>, refuse: Option<&str>) -> Opened {
        OPEN_SETTLES.with(|n| n.set(0));
        OPEN_WORLD.with(|w| *w.borrow_mut() = world);
        OPEN_REFUSE.with(|r| *r.borrow_mut() = refuse.map(str::to_string));
        let lookup = |_name: &str| None;
        let ask = Ask {
            lookup: &lookup,
            home: None,
            pin: Ok(None),
            settle: law_settle,
        };
        open_proposal(LAW_BASE, LAW_BODY, &ask)
    }

    fn settles() -> usize {
        OPEN_SETTLES.with(|n| n.get())
    }

    /// The changes the fake opened, in the order it opened them.
    fn opened_changes(world: &tehas_ports::fake::World) -> Vec<tehas_ports::NewChange> {
        world
            .wrote()
            .into_iter()
            .filter_map(|w| match w.what {
                tehas_ports::Write::OpenChange(new) => Some(new),
                _ => None,
            })
            .collect()
    }

    /// A world holding the branch the run pushed, as the command leaves it
    /// before the open.
    fn pushed_world() -> tehas_ports::fake::World {
        let world = tehas_ports::fake::World::new();
        world.push(HEAD, COMMIT, "tehas");
        world
    }

    #[test]
    fn a_served_site_opens_the_change_once_through_the_port() {
        let world = pushed_world();
        let opened = drive(Some(world.clone()), None);
        assert_eq!(
            (opened.rc, opened.line.as_deref()),
            (0, None),
            "the served open was refused"
        );
        let link = opened.out.unwrap_or_default();
        assert!(
            !link.is_empty(),
            "the run said nothing of where the pull request is: {link}"
        );
        let changes = opened_changes(&world);
        assert_eq!(
            changes.len(),
            1,
            "the change was not opened once through the port"
        );
        let new = &changes[0];
        assert_eq!(
            new.base.as_str(),
            LAW_BASE,
            "the base is not the proposal's base"
        );
        assert_eq!(
            new.head.as_str(),
            HEAD,
            "the head is not the branch the run pushed"
        );
        assert_eq!(new.title, COMMIT, "the title is not the proposal's title");
        assert_eq!(
            new.body,
            tehas_ports::Body::Text(LAW_BODY.to_string()),
            "the body is not the proposal's body"
        );
        assert!(!new.draft);
        assert!(new.closes.is_empty());
        assert_eq!(settles(), 1, "the settle was asked more than once");
    }

    /// The proposal's words, told over the refusal: with no site standing
    /// the open stops in the poll's own frame, naming the failure and the
    /// cure, and asks for no process. The words above are the served
    /// answer's: this holds that a run with no site opens nothing at all.
    #[test]
    fn with_no_site_the_open_refuses_in_the_poll_words_and_opens_nothing() {
        let opened = drive(None, None);
        assert_eq!(opened.rc, 78, "an open with no site did not stop at 78");
        let line = opened.line.unwrap_or_default();
        assert_eq!(
            line,
            format!(
                "tehas init-product: {}",
                tehas_core::features::no_site("the code host writes")
            ),
            "the refusal does not say what failed and what to do in the poll's frame"
        );
        assert!(
            line.contains("sudo /opt/tehas/bootstrap.sh plugins <user>"),
            "the refusal names no cure: {line}"
        );
        assert!(
            !line.contains("github"),
            "the refusal names a provider: {line}"
        );
        assert_eq!(opened.out, None, "an open with no site said a link");
        assert_eq!(settles(), 1, "the settle was asked more than once");
    }

    #[test]
    fn a_refusal_says_its_line_and_takes_the_refusal_exit() {
        // The settle's own refusal: the run says its words, whole, and stops
        // with 78 before any ask of a site or a process.
        let opened = drive(None, Some("the instance names no adapter socket"));
        assert_eq!(opened.rc, 78, "a refused settle did not stop the run");
        assert_eq!(
            opened.line.as_deref(),
            Some("tehas init-product: the instance names no adapter socket"),
            "the refusal is not the settle's own line"
        );
        assert_eq!(settles(), 1, "the settle was asked more than once");
    }

    #[test]
    fn the_open_is_asked_once_whatever_the_outcome() {
        // Served and open: one request reached the world, the open.
        let world = pushed_world();
        drive(Some(world.clone()), None);
        assert_eq!(world.sent(), 1, "the served open asked more than once");
        // Served and refused: still one, the outcome's line inside our frame,
        // and no second ask opened anything.
        let world = tehas_ports::fake::World::new();
        let opened = drive(Some(world.clone()), None);
        assert_eq!(opened.rc, 1, "the port refused and the run did not exit 1");
        let line = opened.line.unwrap_or_default();
        assert!(
            line.starts_with("tehas init-product: the pull request of"),
            "the refusal lost our frame: {line}"
        );
        assert!(
            line.ends_with(')'),
            "the outcome's line is not bracketed: {line}"
        );
        assert!(
            !line.contains("github"),
            "the refusal names a provider: {line}"
        );
        assert_eq!(world.sent(), 1, "the refused served open was asked again");
        assert!(opened_changes(&world).is_empty());
    }
}
