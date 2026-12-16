//! The commands of `bin/tehas` and `bin/tehasbot` that are verbs of this
//! program. src/front.rs chooses them.
//!
//!   console tehas status [--json]
//!   console tehas disk [...]
//!   console tehas state pack|unpack ... | check [--json]
//!   console tehas limit [--json] | set ... | clear
//!   console tehas config set NAME=VALUE...
//!   console tehas blockers [--json]
//!   console tehas preview [--json]
//!   console tehas pause [--reason TEXT]
//!   console tehas analytics copy --to <file> [--json]
//!   console tehas top [--once | --json] [--every <seconds>]
//!   console tehas api [--json]
//!   console tehas labels
//!   console tehas host-message [list] [--json] | set <id> ... | clear <id>
//!   console tehas resume
//!   console tehas drain [--wait SECONDS] [--json]
//!   console tehas history [--json] [--after CURSOR] [--issue N]
//!   console tehas export [--json] --after CURSOR <dir>
//!   console tehas stop <issue> [--keep-workspace]
//!   console tehas freeze <issue> [--reason TEXT] [--json]
//!   console tehas thaw <issue> [--json]
//!   console tehas wake [--json]
//!   console tehas epics [--json]
//!   console tehas dev <arguments>
//!   console tehas dev-login "Name <email>" [-- <pi arguments>]
//!   console tehas github writes
//!   console tehas plugin [--json]
//!   console tehas remote offers|take|download|token|check-in|result|stopped ...
//!   console tehas|tehasbot mcp serve|key
//!   console tehasbot health
//!   console tehasbot status
//!   console tehasbot github-token [--cycle | --session | --access | --release] [--check]
//!   console tehasbot github-writes
//!
//! status, disk, top and mcp key need no settings, and dev loads its own. The
//! rest run under `console run` (src/run.rs), which first asks [`check`] with the
//! same words: an argument that cannot be right is 64 with the usage, whatever
//! the settings hold, and only then are they loaded. [`required`] then names the
//! settings the command cannot run without.
//!
//!   console usage <command>
//!
//! The text of `tehas help <command>`, from src/usage/<command>.txt.
//!
//! Exit: the status of the command; 64 usage.

use crate::{
    answer, api, blockers, clean, console, dev, disk, epics, export, freeze, github, health,
    history, holds, host_message, labels, mcp, order, preview, question, queue, remote, start,
    state, status, stop, top, wake,
};
use std::env;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tehas_core::exit;
use tehas_core::settings::INSTANCE_SETTINGS;

/// The CLI's `--json` flag word, one owner. `console`, `api`, `blockers`
/// and `epics` ask for it with [`json_only`], and their tests build their
/// words from it. The verbs and test files that still spell the flag
/// follow in #4005.
pub const JSON_FLAG: &str = "--json";

/// Whether the arguments ask for `--json` and nothing else, or 64. The
/// caller prints its own usage on the error.
pub fn json_only(given: &[String]) -> Result<bool, u8> {
    match given {
        [] => Ok(false),
        [flag] if flag == JSON_FLAG => Ok(true),
        _ => Err(64),
    }
}

fn strings(words: &[&str], rest: &[String]) -> Vec<String> {
    words
        .iter()
        .map(|w| w.to_string())
        .chain(rest.iter().cloned())
        .collect()
}

/// `tehas limit` as the words of `console flags`.
fn limit_words(given: &[String]) -> Result<Vec<String>, u8> {
    let first = given.first().map(String::as_str);
    match (first, given.len()) {
        (None | Some(""), _) | (Some("--json"), 1) => Ok(strings(&["limit", "show"], given)),
        (Some("clear"), 1) => Ok(strings(&["limit", "clear"], &[])),
        (Some("set"), _) => Ok(strings(&["limit", "set"], &given[1..])),
        _ => {
            eprintln!("usage: tehas limit [--json] | set --cycles N [--plan on|off] [--for SECONDS | --until TIME] [--reason TEXT] [--json] | clear");
            Err(64)
        }
    }
}

/// `tehas pause` as the words of `console flags`. The flag makes the reason
/// one line; an empty one is none.
fn pause_words(given: &[String]) -> Result<Vec<String>, u8> {
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    match words[..] {
        [] | ["--reason", ""] => Ok(strings(&["pause", "set"], &[])),
        ["--reason", _] => Ok(strings(&["pause", "set"], given)),
        [word] if !word.starts_with('-') => {
            eprintln!("tehas pause: the reason is given as --reason TEXT");
            Err(64)
        }
        _ => {
            eprintln!("usage: tehas pause [--reason TEXT]");
            Err(64)
        }
    }
}

fn analytics_words(given: &[String]) -> Result<(), u8> {
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    let file_ok = |f: &str| !f.is_empty() && !f.starts_with('-');
    let good = match words[..] {
        ["copy", "--to", file]
        | ["copy", "--to", file, "--json"]
        | ["copy", "--json", "--to", file] => file_ok(file),
        ["export", ..] => {
            eprintln!(
                "tehas analytics: export is now copy: tehas analytics copy --to <file> [--json]"
            );
            return Err(64);
        }
        _ => false,
    };
    if !good {
        eprintln!("usage: tehas analytics copy --to <file> [--json]");
        return Err(64);
    }
    Ok(())
}

/// The analytics program answers, with nothing on its standard input. Its own
/// statuses are internal: the command passes on 0, 64, 78 and 141, and any
/// other is a failure, 1. Analytics switched off is a setting, 78.
fn analytics(given: &[String]) -> u8 {
    if let Err(rc) = analytics_words(given) {
        return rc;
    }
    if env::var("TEHAS_ANALYTICS").as_deref() != Ok("on") {
        eprintln!(
            "tehas analytics: analytics is off on this host (TEHAS_ANALYTICS=off); nothing is recorded"
        );
        return exit::SETTINGS;
    }
    let home = PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default());
    let bin = home.join("libexec/analytics");
    let not_installed = || {
        eprintln!(
            "tehas analytics: {} is not installed; install.sh builds it",
            bin.display()
        );
        exit::FAILED
    };
    if !tehas_core::file::runnable(&bin) {
        return not_installed();
    }
    let ran = Command::new(&bin)
        .args(given)
        .stdin(Stdio::null())
        .env("TEHAS_HOME", &home)
        .status();
    match ran {
        Ok(status) => analytics_status(status.code(), status.signal()),
        Err(_) => not_installed(),
    }
}

/// The command's status for the program's exit code or the signal that ended
/// it.
fn analytics_status(code: Option<i32>, signal: Option<i32>) -> u8 {
    let pipe = i32::from(exit::CLOSED) - 128;
    match (code, signal) {
        (Some(0), _) => exit::OK,
        (Some(64), _) => exit::USAGE,
        (Some(78), _) => exit::SETTINGS,
        (Some(141), _) => exit::CLOSED,
        (None, Some(sig)) if sig == pipe => exit::CLOSED,
        _ => exit::FAILED,
    }
}

/// The plugins' operator program that `tehas plugin test` runs, beside this
/// one in the same directory, as the dispatcher finds the programs of
/// libexec beside itself. None when this program cannot find itself.
fn plugin_operator() -> Option<PathBuf> {
    let me = env::current_exe().ok()?;
    Some(me.parent()?.join(tehas_ops::plugin::OPERATOR))
}

pub fn tehas(given: &[String]) -> u8 {
    let Some((command, rest)) = given.split_first() else {
        eprintln!("console tehas: which command?");
        return 64;
    };
    let flag = |words: Result<Vec<String>, u8>| match words {
        Ok(words) => holds::main(&words),
        Err(rc) => rc,
    };
    match command.as_str() {
        "status" => status::print(rest),
        "disk" => disk::main(rest),
        "state" => state::main(rest),
        "limit" => flag(limit_words(rest)),
        "order" => order::main(rest),
        "blockers" => blockers::main(rest),
        "preview" => preview::print(rest),
        "start" => start::main(rest, start_tickets),
        "phase" => crate::phase::main(rest),
        "answer" => answer::main(rest),
        "question" => question::main(rest),
        "pause" => flag(pause_words(rest)),
        "analytics" => analytics(rest),
        "top" => top::view(rest),
        "console" => console::main(rest),
        "api" => api::main(rest),
        "labels" => labels::main(rest),
        "plugin" => tehas_ops::plugin::main(rest, plugin_operator().as_deref()),
        "host-message" => host_message::main(rest),
        "remote" => remote::main(rest),
        "resume" => holds::resume(rest),
        "drain" => holds::drain(rest),
        "history" => history::main(rest),
        "export" => export::main(rest),
        "stop" => stop::main(rest, path_tickets),
        "freeze" => freeze::freeze(rest),
        "thaw" => freeze::thaw(rest),
        "dev" => dev::start(rest),
        "dev-login" => dev::login(rest),
        "mcp" => mcp::main(rest),
        "github" => github_verb(rest),
        "wake" => wake::main(rest),
        "epics" => epics::command(rest),
        _ => {
            eprintln!("console tehas: no such command: {command}");
            64
        }
    }
}

const GITHUB: &str = include_str!("usage/github.txt");

/// `tehas github writes`. `tehas github check` runs under the settings as
/// `tehasbot github-token --check` (src/front.rs), so it is not met here.
fn github_verb(given: &[String]) -> u8 {
    match given {
        [verb] if verb == "writes" => crate::wiring::github_writes(&[]),
        _ => {
            eprint!("{GITHUB}");
            64
        }
    }
}

pub fn tehasbot(given: &[String]) -> u8 {
    match given.first().map(String::as_str) {
        Some("health") => health::loaded(),
        Some("status") => queue::main(),
        Some("mcp") => mcp::main(&given[1..]),
        Some("github-token") => github::main(&given[1..]),
        Some("github-writes") => crate::wiring::github_writes(&given[1..]),
        _ => {
            eprintln!(
                "console tehasbot: usage: health | status | mcp | github-token [--cycle | --session | --access | --release] [--check] | github-writes"
            );
            64
        }
    }
}

/// What `check` ends with when it was the whole answer, as a help text met
/// among the arguments is: `console run` then ends 0 and loads nothing.
pub const ANSWERED: u8 = 99;

const DISPATCH: &str = include_str!("usage/dispatch.txt");

/// A poll starts only from an argument it knows: a typo such as --dryrun is no
/// poll. At most one argument: a second is refused, never combined with the
/// first, so --dry-run --help cannot be read as two intents at once. An empty
/// argument is an argument too.
fn dispatch_words(given: &[String]) -> Result<(), u8> {
    let first = given.first().map(String::as_str);
    let help = matches!(first, Some("-h" | "--help"));
    let unknown = match (first, given.get(1)) {
        (Some(word), _) if !help && !matches!(word, "--dry-run" | "--once" | "--soon") => {
            Some(word)
        }
        (_, Some(second)) => Some(second.as_str()),
        _ => None,
    };
    if let Some(word) = unknown {
        eprint!("tehas dispatch: unknown argument: {word}\n{DISPATCH}");
        return Err(64);
    }
    if help {
        say(DISPATCH);
        return Err(ANSWERED);
    }
    Ok(())
}

fn clean_words(given: &[String]) -> Result<(), u8> {
    match given {
        [] => Ok(()),
        [word] if word.is_empty() || word == "--dry-run" => Ok(()),
        _ => Err(match clean::usage(given) {
            0 => ANSWERED,
            rc => rc,
        }),
    }
}

fn product_words(given: &[String], flag: &str, usage: &str) -> Result<(), u8> {
    match given {
        [] => Ok(()),
        [word] if word == flag => Ok(()),
        _ => {
            eprintln!("usage: {usage}");
            Err(64)
        }
    }
}

/// Only the first word counts, as it always has.
fn preview_words(given: &[String]) -> Result<(), u8> {
    match given.first().map(String::as_str) {
        None | Some("" | "--sweep") => Ok(()),
        _ => {
            eprintln!("usage: tehasbot preview [--sweep]");
            Err(64)
        }
    }
}

/// What can be said of the arguments before the settings are loaded. A
/// command with no check here passes.
pub fn check(given: &[String]) -> u8 {
    let words: Vec<&str> = given.iter().take(2).map(String::as_str).collect();
    let rest = given.get(2..).unwrap_or_default();
    let said = match words[..] {
        ["tehas", "limit"] => limit_words(rest).map(|_| ()),
        ["tehas", "config"] => tehas_ops::config::words(rest).map(|_| ()),
        ["tehas", "order"] => order::words(rest).map(|_| ()),
        ["tehas", "blockers"] => blockers::words(rest).map(|_| ()),
        ["tehas" | "tehasbot", "mcp"] => mcp::words(rest).map(|_| ()),
        ["tehas", "start"] => start::words(rest).map(|_| ()),
        ["tehas", "answer"] => answer::words(rest).map(|_| ()),
        ["tehas", "question"] => question::words(rest).map(|_| ()),
        ["tehas", "pause"] => pause_words(rest).map(|_| ()),
        ["tehas", "analytics"] => analytics_words(rest),
        ["tehas", "api"] => api::words(rest).map(|_| ()),
        ["tehas", "wake"] => wake::words(rest).map(|_| ()),
        ["tehas", "epics"] => epics::words(rest).map(|_| ()),
        ["tehas", "labels"] => labels::words(rest),
        ["tehas", "plugin"] => tehas_ops::plugin::words(rest).map(|_| ()),
        ["tehas", "remote"] => remote::words(rest).map(|_| ()),
        ["tehas", "host-message"] => host_message::words(rest).map(|_| ()),
        ["tehas", "resume"] => holds::resume_words(rest),
        ["tehas", "drain"] => holds::drain_words(rest).map(|_| ()),
        ["tehas", "history"] => history::words(rest).map(|_| ()),
        ["tehas", "export"] => export::words(rest).map(|_| ()),
        ["tehas", "stop"] => match stop::parse(rest) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(ANSWERED),
            Err(rc) => Err(rc),
        },
        ["tehas", verb @ ("freeze" | "thaw")] => match freeze::words(rest, verb == "freeze") {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(ANSWERED),
            Err(rc) => Err(rc),
        },
        ["tehas", "check-product"] => {
            product_words(rest, "--sandbox", "tehas check-product [--sandbox]")
        }
        ["tehas", "init-product"] => {
            product_words(rest, "--dry-run", "tehas init-product [--dry-run]")
        }
        ["tehas", "plan"] => crate::plan::turn_words(rest).map(|_| ()),
        ["tehas", "work"] => issue_words(
            rest.first(),
            "usage: tehas work <issue-number> [--restart] [--driver lean|classic]",
        ),
        ["tehas", "index"] => match rest {
            [] => Ok(()),
            [w] if w == "--before-cycle" => Ok(()),
            _ => {
                eprintln!("usage: tehas index [--before-cycle]");
                Err(64)
            }
        },
        ["tehasbot", "cycle"] => match rest {
            [n] => issue_words(Some(n), "usage: tehasbot cycle <issue>"),
            _ => issue_words(None, "usage: tehasbot cycle <issue>"),
        },
        ["tehasbot", "clean"] => clean_words(rest),
        ["tehasbot", "dispatch"] => dispatch_words(rest),
        ["tehasbot", "github-token"] => github::words(rest).map(|_| ()),
        ["tehasbot", "preview"] => preview_words(rest),
        _ => Ok(()),
    };
    said.err().unwrap_or(0)
}

/// An issue's number, as the factory writes one: no sign, no leading zero.
fn issue_words(word: Option<&String>, usage: &str) -> Result<(), u8> {
    let number = word.is_some_and(|w| {
        !w.is_empty() && !w.starts_with('0') && w.bytes().all(|b| b.is_ascii_digit())
    });
    if number {
        return Ok(());
    }
    eprintln!("{usage}");
    Err(64)
}

/// The settings a command cannot run without.
pub fn required(given: &[String]) -> &'static [&'static str] {
    let words: Vec<&str> = given.iter().take(2).map(String::as_str).collect();
    match words[..] {
        ["tehas", "api" | "check-product" | "epics" | "export" | "history" | "index" | "init-product"
        | "labels" | "question"]
        | ["tehasbot", "cycle" | "preview"] => &["TEHAS_REPO"],
        // What writes or calls GitHub stops on the two before it does.
        ["tehas", "resume"]
        | ["tehasbot", "status"]
        | ["tehas", "start" | "answer" | "limit" | "order" | "blockers" | "host-message" | "freeze"
        | "thaw" | "pause" | "drain" | "wake"] => &["TEHAS_REPO", "TEHAS_ALLOWED_LABELERS"],
        ["tehasbot", "clean" | "dispatch" | "refresh" | "plugin-gate"] => &INSTANCE_SETTINGS,
        ["tehas", "plan" | "work"] => &[
            "TEHAS_REPO",
            "PI_ENSEMBLE_SUBAGENT_MODEL",
            "PI_ENSEMBLE_SUBAGENT_PROVIDER",
        ],
        _ => &[],
    }
}

/// 141 when the reader has gone, as in every command.
fn say(text: &str) {
    tehas_core::out!("{text}");
}

pub fn text(command: &str) -> Option<&'static str> {
    Some(match command {
        "analytics" => include_str!("usage/analytics.txt"),
        "api" => include_str!("usage/api.txt"),
        "blockers" => include_str!("usage/blockers.txt"),
        "check-product" => include_str!("usage/check-product.txt"),
        "config" => include_str!("usage/config.txt"),
        "console" => include_str!("usage/console.txt"),
        "disk" => include_str!("usage/disk.txt"),
        "dispatch" => DISPATCH,
        "drain" => include_str!("usage/drain.txt"),
        "epics" => include_str!("usage/epics.txt"),
        "export" => include_str!("usage/export.txt"),
        "freeze" => freeze::FREEZE_USAGE,
        "github" => GITHUB,
        "history" => include_str!("usage/history.txt"),
        "host-message" => include_str!("usage/host-message.txt"),
        "index" => include_str!("usage/index.txt"),
        "init-product" => include_str!("usage/init-product.txt"),
        "labels" => include_str!("usage/labels.txt"),
        "limit" => include_str!("usage/limit.txt"),
        "mcp" => include_str!("usage/mcp.txt"),
        "order" => include_str!("usage/order.txt"),
        "start" => include_str!("usage/start.txt"),
        "answer" => include_str!("usage/answer.txt"),
        "question" => include_str!("usage/question.txt"),
        "dev" => dev::USAGE,
        "plugin" => include_str!("usage/plugin.txt"),
        "pause" => include_str!("usage/pause.txt"),
        "phase" => include_str!("usage/phase.txt"),
        "plan" => include_str!("usage/plan.txt"),
        "preview" => include_str!("usage/preview.txt"),
        // The dispatcher's own text, which `tehasbot refresh --help` prints.
        "refresh" => include_str!("../dispatch/src/usage/refresh.txt"),
        "remote" => include_str!("usage/remote.txt"),
        "resume" => include_str!("usage/resume.txt"),
        "setup" => include_str!("usage/setup.txt"),
        "state" => include_str!("usage/state.txt"),
        "status" => include_str!("usage/status.txt"),
        "stop" => stop::USAGE,
        "thaw" => freeze::THAW_USAGE,
        "top" => include_str!("usage/top.txt"),
        "update" => include_str!("usage/update.txt"),
        "wake" => include_str!("usage/wake.txt"),
        "work" => include_str!("usage/work.txt"),
        _ => return None,
    })
}

pub fn usage(given: &[String]) -> u8 {
    match given {
        [command] if text(command).is_some() => {
            say(text(command).unwrap_or_default());
            0
        }
        _ => {
            eprintln!("console usage: usage: <command>");
            64
        }
    }
}

/// A tickets handle on `repo` that asks with gh of `PATH`, each call in
/// `bound`, or the operator's handle where the instance has a site.
/// `host/env.sh` puts the GitHub App shim first there on every host, so
/// the handle asks as the factory's App: it fails with no App, and under
/// `TEHAS_READ_ONLY=1` it does nothing yet reports success (known issue
/// #3653). A person's shell that never sourced it asks with their own gh.
fn path_tickets(
    repo: &str,
    bound: std::time::Duration,
) -> Result<Box<dyn tehas_ports::TicketWrites>, String> {
    crate::wiring::tickets(repo, crate::wiring::host_gh(), bound, "stop")
}

/// A tickets read handle on `repo` for the approval read of `tehas start`.
/// The adapter host's directory comes from `TEHAS_ADAPTER_SOCK_DIR` or the
/// dispatcher's drop in, and only where the adapter host is installed and
/// on for this home; a drop in that gives no usable directory is refused
/// by name, and the start refuses on a refusal: it does not ask GitHub
/// another way. With no directory named the start reads GitHub directly,
/// as the poll does: the built-in handle asks with gh of `PATH`, where
/// `host/env.sh` puts the GitHub App shim first, so the read asks as the
/// factory's App. The bound of one call is the read's own READ_BOUND,
/// named in the opener a law drives; `bound` is the same constant as
/// `start::main` hands.
fn start_tickets(
    repo: &str,
    bound: std::time::Duration,
) -> Result<Box<dyn tehas_ports::Tickets>, String> {
    start_opener(
        &tehas_core::features::env_lookup,
        crate::wiring::home_pin,
        crate::wiring::host_gh(),
    )(repo, bound)
    .0
}

/// The opener the command hands `start::main`, with its parts given: the
/// environment `lookup`, the read of the instance home and the project's
/// `pin` (`home_pin`), and the `program` of the direct path. The repository
/// comes when `start::main` calls it; the bound of one call is the read's
/// own READ_BOUND, named once in the read's chain below and not by the
/// caller, so a law driving this very opener pins the constant the
/// production read runs under.
fn start_opener<'a>(
    lookup: &'a dyn Fn(&str) -> Option<String>,
    home_pin: impl FnOnce() -> (
            Option<std::path::PathBuf>,
            Result<Option<tehas_ports::ProjectId>, String>,
        ) + 'a,
    program: &'a str,
) -> impl FnOnce(&str, std::time::Duration) -> (Result<Box<dyn tehas_ports::Tickets>, String>, Handed) + 'a
{
    move |repo, _bound| start_tickets_over(lookup, home_pin, program, repo)
}

/// The read driven with its parts given: the environment `lookup`, the
/// read of the instance home and the project's `pin` (`home_pin`), the
/// `program` of the direct path and the repository. The bound of one call
/// is the read's own READ_BOUND, the one constant in the opener's chain,
/// so no caller can hand another. The answer is the read's, pair included.
fn start_tickets_over(
    lookup: &dyn Fn(&str) -> Option<String>,
    home_pin: impl FnOnce() -> (
        Option<std::path::PathBuf>,
        Result<Option<tehas_ports::ProjectId>, String>,
    ),
    program: &str,
    repo: &str,
) -> (Result<Box<dyn tehas_ports::Tickets>, String>, Handed) {
    let (home, pin) = home_pin();
    start_read(
        lookup,
        home.as_deref(),
        pin,
        repo,
        program,
        crate::start::READ_BOUND,
    )
}

/// What the direct path handed its runner: the program and the bound of
/// one call, given back whatever the answer, so a law reads from the pair
/// that a refusal made no runner.
type Handed = Option<(String, std::time::Duration)>;

/// The branch of the start's read as one function a law can drive: the
/// environment `lookup`, the instance `home` and the project's `pin` on
/// record as the caller read them, the repository, the `program` of the
/// direct path and the `bound` of one call all come from the caller, so a
/// law names the host and sees what the command would do. The answer is
/// the handle or the reason there is none, and always what the direct path
/// handed its runner: a refusal must have handed nothing, or no gh was
/// made behind it.
fn start_read(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
    repo: &str,
    program: &str,
    bound: std::time::Duration,
) -> (Result<Box<dyn tehas_ports::Tickets>, String>, Handed) {
    // The branch itself is ops' one composition; what is kept here is what
    // the direct path hands its runner, given back whatever the answer so
    // a law can read it without a gh ever running.
    let handed = std::cell::RefCell::new(None);
    let answer = tehas_ops::operator::operator_tickets(lookup, home, "start", pin, || {
        let runner = tehas_core::forge::Bounded::new(program, bound);
        *handed.borrow_mut() = Some((runner.program.clone(), runner.bound));
        crate::wiring::plain_tickets(repo, Box::new(runner))
    });
    (answer, handed.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(given: &[&str]) -> Vec<String> {
        given.iter().map(|w| w.to_string()).collect()
    }

    /// A lookup over fixed pairs, as the host's units leave them.
    fn fixed(pairs: &[(String, String)]) -> impl Fn(&str) -> Option<String> {
        let owned = pairs.to_vec();
        move |name| {
            owned
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    fn pair(name: &str, value: &str) -> (String, String) {
        (name.to_string(), value.to_string())
    }

    /// A home as a release install leaves it, with the adapter host's
    /// program put beside the console: the operator's road is taken only
    /// where this program stands.
    fn adapter_home(name: &str) -> std::path::PathBuf {
        let home = temp_home(name);
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        home
    }

    /// A temporary home of its own for one law.
    fn temp_home(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("cmd-{}-{name}", std::process::id()))
    }

    /// The drop in `bootstrap.sh plugins` leaves for the dispatcher's
    /// unit, planted under a person's home.
    fn plant_drop_in(person: &std::path::Path, text: &str) {
        let path = person
            .join(".config/systemd/user/tehas-dispatch.service.d")
            .join("tehas-adapter.conf");
        std::fs::create_dir_all(path.parent().expect("the directory has a parent"))
            .expect("the directory is made");
        std::fs::write(&path, text).expect("the drop in is written");
    }

    /// A release host where the plugin part never ran: the adapter
    /// program stands in `libexec` because every release install puts it
    /// there, the person's home holds no drop in and the environment names
    /// no socket directory. The start reads GitHub directly, as the poll
    /// does, over the program and bound of the direct path.
    #[test]
    fn the_start_of_a_release_host_without_a_drop_in_reads_directly() {
        let home = adapter_home("noplug");
        let person = temp_home("person-noplug");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        answer.expect("a host without the plugin part reads GitHub directly");
        assert_eq!(
            handed,
            Some(("gh-under-law".to_string(), crate::start::READ_BOUND)),
            "the direct path made the runner, with the start's own bound"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// A `TEHAS_ADAPTER_SOCK_DIR` of spaces names no directory: a blank
    /// value counts as unset, and with no drop in the start reads GitHub
    /// directly over the program and bound of the direct path, instead of
    /// asking an operator at a directory no word names.
    #[test]
    fn a_whitespace_only_socket_directory_in_the_environment_reads_directly() {
        let home = adapter_home("blank");
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair(tehas_core::features::ADAPTER_SOCK_VAR, "   "),
        ];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        answer.expect("a blank value names nothing and leaves the read direct");
        assert_eq!(
            handed,
            Some(("gh-under-law".to_string(), crate::start::READ_BOUND)),
            "the direct path made the runner, with the start's own bound"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The plugin part left its drop in and gave no usable directory: the
    /// read refuses by name, naming the file and the setting, and the gh
    /// program of the direct path never becomes a runner.
    #[test]
    fn a_drop_in_without_a_usable_directory_refuses_without_a_runner() {
        let home = adapter_home("badplug");
        let person = temp_home("person-badplug");
        plant_drop_in(&person, "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\n");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        let Err(why) = answer else {
            panic!("the start ran gh where its drop in names no directory");
        };
        assert!(why.contains("TEHAS_ADAPTER_SOCK_DIR"), "{why}");
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        assert_eq!(handed, None, "a refusal makes no gh runner, none handed");
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// The drop in stands where it should be but nothing of it can be
    /// read, the directory holding it giving no search: that is the refusal
    /// naming the file and the setting, never the direct path. A run of
    /// root reads a directory closed to everyone else: the law then prints
    /// its reason and steps aside.
    #[test]
    fn a_drop_in_under_an_unsearchable_directory_refuses_without_a_runner() {
        use std::os::unix::fs::PermissionsExt;
        let home = adapter_home("noperm");
        let person = temp_home("person-noperm");
        plant_drop_in(
            &person,
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=/var/lib/tehas/x/sock\n",
        );
        let dir = person.join(".config/systemd/user/tehas-dispatch.service.d");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000))
            .expect("the directory is closed");
        if std::fs::read_dir(&dir).is_ok() {
            eprintln!(
                "skipped: this run reads a directory closed to others, so no refusal can stand"
            );
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
                .expect("the directory opens again");
            let _ = std::fs::remove_dir_all(&home);
            let _ = std::fs::remove_dir_all(&person);
            return;
        }
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        let Err(why) = answer else {
            panic!("the start ran gh where its drop in cannot be read");
        };
        assert!(why.contains("cannot be read"), "{why}");
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        assert_eq!(handed, None, "a refusal makes no gh runner, none handed");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
            .expect("the directory opens again");
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// tehas-adapter.conf is a link whose target is gone: the entry stands
    /// where the drop in should be and its read fails, so the start gives
    /// the refusal naming the file and the setting, and makes no runner.
    #[test]
    fn a_drop_in_that_is_a_link_to_nothing_refuses_without_a_runner() {
        let home = adapter_home("dangle");
        let person = temp_home("person-dangle");
        let dir = person.join(".config/systemd/user/tehas-dispatch.service.d");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        std::os::unix::fs::symlink(
            "/nonexistent/tehas-adapter.conf",
            dir.join("tehas-adapter.conf"),
        )
        .expect("the link is made");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        let Err(why) = answer else {
            panic!("the start ran gh beside a drop in that cannot be read");
        };
        assert!(why.contains("cannot be read"), "{why}");
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        assert_eq!(handed, None, "a refusal makes no gh runner, none handed");
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// The adapter branch with a socket directory that holds no answering
    /// host: the branch goes to the operator, the refusal is by name, and
    /// the gh program never becomes a runner: nothing of the direct path
    /// is handed to anything.
    #[test]
    fn an_adapter_host_that_stands_silent_refuses_without_a_runner() {
        let home = adapter_home("silent");
        let silent = std::env::temp_dir().join(format!("cmd-{}-dir", std::process::id()));
        std::fs::create_dir_all(&silent).expect("the directory is made");
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair(
                tehas_core::features::ADAPTER_SOCK_VAR,
                silent.to_str().unwrap(),
            ),
        ];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        let Err(why) = answer else {
            panic!("the start ran gh beside a silent operator host");
        };
        assert!(why.contains("does not answer"), "{why}");
        assert_eq!(handed, None, "a refusal makes no gh runner, none handed");
        let _ = std::fs::remove_dir_all(&silent);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The gh stub keeps the caller on the host's own gh, as the suites
    /// and a lab leave it: the direct handle is made over the program
    /// given, under exactly the bound the start names for one call,
    /// READ_BOUND. The read's own law holds READ_BOUND at twenty seconds.
    #[test]
    fn the_direct_read_hands_its_runner_the_program_and_the_bound() {
        let home = adapter_home("stubbed");
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair(tehas_core::features::GH_STUB_VAR, "1"),
        ];
        let (answer, handed) = start_read(
            &fixed(&pairs),
            Some(&home),
            Ok(None),
            "acme/widget",
            "gh-under-law",
            crate::start::READ_BOUND,
        );
        answer.expect("the direct path answers a handle");
        assert_eq!(
            handed,
            Some(("gh-under-law".to_string(), crate::start::READ_BOUND)),
            "the runner of the direct read is the given program under the given bound"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The opener the command hands `start::main` is the read driven with
    /// the environment, the home and pin, and the host's gh: a law sees the
    /// program and the bound the direct path is handed, the read's own
    /// READ_BOUND. Nothing here runs a gh: the direct path only records
    /// what it would hand its runner.
    #[test]
    fn the_opener_hands_the_direct_path_the_program_and_the_bound() {
        let home = adapter_home("opener");
        let person = temp_home("person-opener");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_opener(
            &fixed(&pairs),
            || (Some(home.clone()), Ok(None)),
            "gh-under-law",
        )("acme/widget", crate::start::READ_BOUND);
        answer.expect("the direct path answers a handle");
        assert_eq!(
            handed,
            Some(("gh-under-law".to_string(), crate::start::READ_BOUND)),
            "the direct path of the opener is handed the given program under the read's own bound"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// The opener goes through the read and its branch: on a host with the
    /// adapter program installed whose drop in names no usable directory it
    /// answers the refusal, not a gh handle, and hands nothing to any
    /// runner.
    #[test]
    fn the_opener_refuses_where_the_read_refuses_and_hands_nothing() {
        let home = adapter_home("bareplug");
        let person = temp_home("person-bareplug");
        plant_drop_in(&person, "[Service]\n");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_opener(
            &fixed(&pairs),
            || (Some(home.clone()), Ok(None)),
            "gh-under-law",
        )("acme/widget", crate::start::READ_BOUND);
        let Err(why) = answer else {
            panic!("the opener built a gh handle where the read refuses");
        };
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        assert_eq!(
            handed, None,
            "the refusal built no runner through the opener"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// The direct path of the opener runs under the read's own bound,
    /// READ_BOUND, whatever bound the caller hands the opener: the constant
    /// is owned by the opener's chain, so a law driving the very opener the
    /// command hands `start::main` catches a wrong bound there.
    #[test]
    fn the_opener_builds_the_direct_runner_under_the_read_s_own_bound() {
        let home = adapter_home("bound");
        let person = temp_home("person-bound");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let (answer, handed) = start_opener(
            &fixed(&pairs),
            || (Some(home.clone()), Ok(None)),
            "gh-under-law",
        )("acme/widget", std::time::Duration::from_secs(3));
        answer.expect("the direct path answers a handle");
        assert_eq!(
            handed,
            Some(("gh-under-law".to_string(), crate::start::READ_BOUND)),
            "the runner of the direct path carries the read's own bound, not the caller's"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// A directory named with spaces about it names the same directory:
    /// ` <dir> ` answers as `<dir>` does, in the environment's value and
    /// in the drop in's alike. The value is trimmed before it joins the
    /// socket path, so the refusal a silent host gives names
    /// `<dir>/console.sock`, not a path with spaces in it, and no runner
    /// of gh is made behind it.
    #[test]
    fn a_padded_socket_directory_answers_as_the_trimmed_one_does() {
        // The environment's value, padded on both sides.
        let dir = temp_home("padsock");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        let padded = format!(" {} ", dir.display());
        let home = adapter_home("padded");
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair(tehas_core::features::ADAPTER_SOCK_VAR, &padded),
        ];
        let (answer, handed) = start_opener(
            &fixed(&pairs),
            || (Some(home.clone()), Ok(None)),
            "gh-under-law",
        )("acme/widget", crate::start::READ_BOUND);
        let Err(why) = answer else {
            panic!("a padded socket directory answered a handle");
        };
        assert!(
            why.contains(&format!("{}/console.sock", dir.display())),
            "the refusal names the trimmed path, as the trimmed value does: {why}"
        );
        assert_eq!(handed, None, "a refusal makes no gh runner, none handed");

        // The drop in's value, quoted and padded inside the quotes.
        let person2 = temp_home("person-padplug");
        plant_drop_in(
            &person2,
            &format!(
                "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\" {} \"\n",
                dir.display()
            ),
        );
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair("HOME", person2.to_str().unwrap()),
        ];
        let (answer, handed) = start_opener(
            &fixed(&pairs),
            || (Some(home.clone()), Ok(None)),
            "gh-under-law",
        )("acme/widget", crate::start::READ_BOUND);
        let Err(why) = answer else {
            panic!("a padded drop in value answered a handle");
        };
        assert!(
            why.contains(&format!("{}/console.sock", dir.display())),
            "the refusal names the trimmed path, as the trimmed value does: {why}"
        );
        assert_eq!(handed, None, "a refusal makes no gh runner, none handed");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person2);
    }

    #[test]
    fn the_analytics_program_s_own_statuses_are_a_failure() {
        for (code, want) in [
            (0, 0),
            (64, 64),
            (78, 78),
            (141, 141),
            (65, 1),
            (70, 1),
            (73, 1),
        ] {
            assert_eq!(analytics_status(Some(code), None), want, "{code}");
        }
        assert_eq!(analytics_status(None, Some(13)), 141);
        assert_eq!(analytics_status(None, Some(9)), 1);
    }

    #[test]
    fn the_blocked_rule_names_the_millwright_the_reader_accepts() {
        // newest_marker and order_stands accept an allowed account or
        // TEHAS_MILLWRIGHT_LOGIN; the printed rule must name the same two.
        let text = DISPATCH.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(!text.contains("or the fixer"), "{text}");
        assert!(text
            .contains("<!-- tehas:blocked by=12,34 --> by an allowed account or the millwright"));
        assert!(text.contains("is by an allowed account or the millwright."));
    }

    #[test]
    fn limit_keeps_what_follows_its_action() {
        assert_eq!(limit_words(&[]), Ok(words(&["limit", "show"])));
        assert_eq!(
            limit_words(&words(&["--json"])),
            Ok(words(&["limit", "show", "--json"]))
        );
        assert_eq!(
            limit_words(&words(&["clear"])),
            Ok(words(&["limit", "clear"]))
        );
        assert_eq!(
            limit_words(&words(&["set", "--cycles", "1"])),
            Ok(words(&["limit", "set", "--cycles", "1"]))
        );
    }

    #[test]
    fn an_empty_first_word_of_limit_is_the_flags_to_refuse() {
        assert_eq!(
            limit_words(&words(&["", "x"])),
            Ok(words(&["limit", "show", "", "x"]))
        );
    }

    #[test]
    fn limit_refuses_any_other_shape() {
        for bad in [
            &["--json", "x"][..],
            &["clear", "x"],
            &["show"],
            &["read"],
            &["--help", "x"],
        ] {
            assert_eq!(limit_words(&words(bad)), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn pause_takes_a_reason_flag_and_an_empty_one_is_none() {
        assert_eq!(pause_words(&[]), Ok(words(&["pause", "set"])));
        assert_eq!(
            pause_words(&words(&["--reason", ""])),
            Ok(words(&["pause", "set"]))
        );
        assert_eq!(
            pause_words(&words(&["--reason", "a b"])),
            Ok(words(&["pause", "set", "--reason", "a b"]))
        );
        for bad in [
            &["a b"][..],
            &[""],
            &["a", "b"],
            &["--reason"],
            &["--reason", "a", "b"],
            &["--why", "a"],
            &["-h", "x"],
        ] {
            assert_eq!(pause_words(&words(bad)), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn analytics_takes_copy_alone() {
        for good in [
            &["copy", "--to", "a"][..],
            &["copy", "--to", "a", "--json"],
            &["copy", "--json", "--to", "a"],
        ] {
            assert_eq!(analytics_words(&words(good)), Ok(()), "{good:?}");
        }
        for bad in [
            &[][..],
            &["report"],
            &["report", "--json"],
            &["copy"],
            &["copy", "a"],
            &["copy", "--to"],
            &["copy", "--to", ""],
            &["copy", "--to", "--json"],
            &["copy", "--to", "-o"],
            &["copy", "--to", "a", "--yaml"],
            &["copy", "--to", "a", "--json", "now"],
            &["export", "a"],
            &["export", "a", "--json"],
            &["prune"],
            &["run", "7"],
        ] {
            assert_eq!(analytics_words(&words(bad)), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn check_judges_a_person_s_command_and_passes_any_other() {
        assert_eq!(check(&words(&["tehas", "limit", "show"])), 64);
        assert_eq!(check(&words(&["tehas", "pause", "a", "b"])), 64);
        assert_eq!(check(&words(&["tehas", "pause", "a"])), 64);
        assert_eq!(check(&words(&["tehas", "pause", "--reason", "a"])), 0);
        assert_eq!(check(&words(&["tehas", "analytics"])), 64);
        assert_eq!(check(&words(&["tehas", "api", "--jsn"])), 64);
        assert_eq!(check(&words(&["tehas", "api", "--json"])), 0);
        assert_eq!(check(&words(&["tehas", "labels", "--force"])), 64);
        assert_eq!(check(&words(&["tehas", "host-message", "show"])), 64);
        assert_eq!(
            check(&words(&["tehas", "host-message", "list", "--json"])),
            0
        );
        assert_eq!(check(&words(&["tehas", "resume", "7"])), 64);
        assert_eq!(check(&words(&["tehas", "drain", "--wait"])), 64);
        assert_eq!(check(&words(&["tehas", "drain", "--wait", "1"])), 0);
        assert_eq!(check(&words(&["tehas", "history", "--jsn"])), 64);
        assert_eq!(check(&words(&["tehas", "history", "--after", "1-1"])), 0);
        assert_eq!(check(&words(&["tehas", "export", "--after", "1-1"])), 64);
        assert_eq!(
            check(&words(&["tehas", "export", "--after", "1-1", "/a"])),
            0
        );
        assert_eq!(check(&words(&["tehas", "limit", "set", "--bad"])), 0);
        assert_eq!(check(&words(&["tehas", "config"])), 64);
        assert_eq!(
            check(&words(&["tehas", "config", "set", "TEHAS_REPO=a/b"])),
            64
        );
        assert_eq!(
            check(&words(&["tehas", "config", "set", "TEHAS_MAX_CYCLES=4"])),
            0
        );
        assert_eq!(check(&words(&["tehas", "state", "bogus"])), 0);
        assert_eq!(check(&words(&["tehasbot", "health"])), 0);
        assert_eq!(check(&words(&["tehasbot", "github-token", "--check"])), 0);
        assert_eq!(check(&words(&["tehasbot", "github-token", "--print"])), 64);
        assert_eq!(
            check(&words(&["tehasbot", "github-token", "--cycle", "--check"])),
            0
        );
        assert_eq!(check(&[]), 0);
    }

    #[test]
    fn check_judges_each_command_that_had_a_script_before_the_settings() {
        let says = |given: &[&str]| check(&words(given));
        for good in [
            &["tehas", "check-product"][..],
            &["tehas", "check-product", "--sandbox"],
            &["tehas", "init-product"],
            &["tehas", "init-product", "--dry-run"],
            &["tehasbot", "clean"],
            &["tehasbot", "clean", ""],
            &["tehasbot", "clean", "--dry-run"],
            &["tehasbot", "dispatch"],
            &["tehasbot", "dispatch", "--dry-run"],
            &["tehasbot", "dispatch", "--soon"],
            &["tehasbot", "dispatch", "--once"],
            &["tehasbot", "preview"],
            &["tehasbot", "preview", ""],
            &["tehasbot", "preview", "--sweep"],
            &["tehasbot", "preview", "--sweep", "kept"],
            &["tehasbot", "refresh", "--help"],
        ] {
            assert_eq!(says(good), 0, "{good:?}");
        }
        for bad in [
            &["tehas", "check-product", ""][..],
            &["tehas", "check-product", "--sandbox", "x"],
            &["tehas", "check-product", "--help"],
            &["tehas", "init-product", ""],
            &["tehas", "init-product", "--dry-run", "x"],
            &["tehasbot", "clean", "--bad"],
            &["tehasbot", "clean", "--dry-run", "x"],
            &["tehasbot", "clean", "", "x"],
            &["tehasbot", "dispatch", ""],
            &["tehasbot", "dispatch", "--dryrun"],
            &["tehasbot", "dispatch", "--dry-run", "--help"],
            &["tehasbot", "dispatch", "--help", "--dry-run"],
            &["tehasbot", "dispatch", "--soon", "--dry-run"],
            &["tehasbot", "dispatch", "--dry-run", "--soon"],
            &["tehasbot", "dispatch", "--once", "--dry-run"],
            &["tehasbot", "dispatch", "--dry-run", "--once"],
            &["tehasbot", "preview", "--help"],
        ] {
            assert_eq!(says(bad), 64, "{bad:?}");
        }
        for help in [
            &["tehasbot", "clean", "-h"][..],
            &["tehasbot", "clean", "--help"],
            &["tehasbot", "dispatch", "-h"],
            &["tehasbot", "dispatch", "--help"],
        ] {
            assert_eq!(says(help), ANSWERED, "{help:?}");
        }
    }

    #[test]
    fn a_command_names_the_settings_it_cannot_run_without() {
        assert_eq!(required(&words(&["tehas", "api"])), ["TEHAS_REPO"]);
        assert_eq!(required(&words(&["tehas", "labels"])), ["TEHAS_REPO"]);
        assert_eq!(required(&words(&["tehas", "history"])), ["TEHAS_REPO"]);
        assert_eq!(required(&words(&["tehas", "export"])), ["TEHAS_REPO"]);
        assert_eq!(required(&words(&["tehas", "epics"])), ["TEHAS_REPO"]);
        assert_eq!(
            required(&words(&["tehas", "resume"])),
            ["TEHAS_REPO", "TEHAS_ALLOWED_LABELERS"]
        );
        assert_eq!(
            required(&words(&["tehasbot", "status"])),
            required(&words(&["tehas", "resume"]))
        );
        for writer in [
            "start",
            "answer",
            "limit",
            "order",
            "host-message",
            "freeze",
            "thaw",
            "pause",
            "drain",
            "wake",
        ] {
            assert_eq!(
                required(&words(&["tehas", writer])),
                required(&words(&["tehas", "resume"])),
                "{writer}"
            );
        }
        assert!(required(&words(&["tehasbot", "health"])).is_empty());
        assert!(required(&words(&["tehasbot", "github-token"])).is_empty());
        for repo in [
            &["tehas", "check-product"][..],
            &["tehas", "init-product"],
            &["tehasbot", "preview"],
        ] {
            assert_eq!(required(&words(repo)), ["TEHAS_REPO"], "{repo:?}");
        }
        for all in ["clean", "dispatch", "refresh", "plugin-gate"] {
            assert_eq!(
                required(&words(&["tehasbot", all])),
                INSTANCE_SETTINGS,
                "{all}"
            );
        }
    }

    #[test]
    fn work_index_and_cycle_refuse_a_bad_word_before_the_settings() {
        for ok in [
            &["tehas", "work", "7"][..],
            &["tehas", "work", "7", "--restart"],
            &["tehas", "index"],
            &["tehas", "index", "--before-cycle"],
            &["tehasbot", "cycle", "12"],
        ] {
            assert_eq!(check(&words(ok)), 0, "{ok:?}");
        }
        for bad in [
            &["tehas", "work"][..],
            &["tehas", "work", "07"],
            &["tehas", "work", "-7"],
            &["tehas", "index", "--now"],
            &["tehas", "index", "--before-cycle", "x"],
            &["tehasbot", "cycle"],
            &["tehasbot", "cycle", ""],
            &["tehasbot", "cycle", "abc"],
            &["tehasbot", "cycle", "07"],
            &["tehasbot", "cycle", "0"],
            &["tehasbot", "cycle", "7", "8"],
            &["tehasbot", "cycle", "7x"],
            &["tehasbot", "cycle", "-7"],
        ] {
            assert_eq!(check(&words(bad)), 64, "{bad:?}");
        }
        assert_eq!(required(&words(&["tehas", "index"])), ["TEHAS_REPO"]);
        assert_eq!(
            required(&words(&["tehasbot", "cycle", "7"])),
            ["TEHAS_REPO"]
        );
        assert_eq!(
            required(&words(&["tehas", "work", "7"])),
            required(&words(&["tehas", "plan"]))
        );
    }

    #[test]
    fn every_command_has_a_text_that_names_it() {
        for command in [
            "analytics",
            "api",
            "check-product",
            "disk",
            "dispatch",
            "drain",
            "export",
            "history",
            "host-message",
            "index",
            "init-product",
            "labels",
            "limit",
            "pause",
            "resume",
            "setup",
            "state",
            "status",
            "update",
            "work",
        ] {
            let text = text(command).unwrap();
            assert!(text.contains(&format!("tehas {command}")), "{command}");
            assert!(text.ends_with('\n'), "{command}");
        }
        assert_eq!(text("bogus"), None);
        assert_eq!(usage(&words(&["bogus"])), 64);
        assert_eq!(usage(&[]), 64);
    }
}
