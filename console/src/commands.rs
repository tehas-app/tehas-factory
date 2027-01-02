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
//!   console tehas version
//!   console tehas wake [--json]
//!   console tehas epics [--json]
//!   console tehas dev <arguments>
//!   console tehas dev-login "Name <email>" [-- <pi arguments>]
//!   console tehas plugin [--json]
//!   console tehas read-key make|list|remove ...
//!   console tehas read-cert show|make|switch ...
//!   console tehas read confirm
//!   console tehas remote offers|take|download|token|check-in|result|stopped ...
//!   console tehas|tehasbot mcp serve|key
//!   console tehasbot read serve
//!   console tehasbot health
//!   console tehasbot status
//!   console tehasbot adapter-token [--cycle | --session | --lend | --read | --release] [--check]
//!   console tehasbot git-credential get|store|erase
//!
//! status, disk and mcp key need no settings, and dev loads its own. The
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
    history, holds, host_message, labels, mcp, order, preview, question, queue, read_cert, remote,
    start, state, status, stop, wake,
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
            eprintln!("usage: tehas limit [--json] | set --cycles N [--plan on|off] [--for SECONDS | --until TIME] [--reason TEXT] [--if-set TIME|none] [--json] | clear");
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

/// `tehas plugin`, with what this program brings to it.
pub(crate) fn plugin(rest: &[String], uid: &str, bash: &str) -> u8 {
    tehas_ops::plugin::main(
        rest,
        &tehas_ops::plugin::Caller {
            operator: plugin_operator().as_deref(),
            uid,
            bash,
            fetch: &crate::wiring::vetted_asset,
            check: &crate::vetted_check,
        },
    )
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
        "console" => console::main(rest),
        "api" => api::main(rest),
        "labels" => labels::main(rest),
        // The verbs that need no settings; the others come by `run`.
        "plugin" => plugin(rest, "", "bash"),
        "host-message" => host_message::main(rest),
        "read-cert" => read_cert::main(rest),
        "read-key" => tehas_ops::read_key::main(rest),
        "read" => read_cert::confirm::main(rest),
        "remote" => remote::main(rest),
        "resume" => holds::resume(rest),
        "drain" => holds::drain(rest),
        "history" => history::main(rest),
        "export" => export::main(rest),
        "stop" => stop::main(rest, stop_tickets),
        "freeze" => freeze::freeze(rest),
        "thaw" => freeze::thaw(rest),
        "dev" => dev::start(rest),
        "dev-login" => dev::login(rest),
        "mcp" => mcp::main(rest),
        "version" | "--version" => crate::version::main(rest),
        "wake" => wake::main(rest),
        "epics" => epics::command(rest),
        // The dead writes verb keeps its frozen answer under the old group:
        // the plain words, 1 (api/frozen-2.x.txt).
        "github" if rest.first().map(String::as_str) == Some("writes") => refuses_writes(),
        // The dead screen keeps its name, whatever words follow it.
        "top" => shows_nothing(),
        _ => {
            eprintln!("console tehas: no such command: {command}");
            64
        }
    }
}

const GITHUB: &str = include_str!("usage/adapter.txt");

/// The plain words the dead writes verb answers with, as the frozen list
/// promises: the command went with the built in code host, and the
/// operator's adapter makes the writes (api/frozen-2.x.txt, exit 1).
const WRITES_REFUSAL: &str = "the factory no longer keeps a list of the writes of a gh shim: the operator adapter makes them";

fn refuses_writes() -> u8 {
    eprintln!("tehas: {WRITES_REFUSAL}");
    exit::FAILED
}

/// The line `tehas top` answers with, as the frozen list promises: the
/// command draws nothing, and says what shows the same (api/frozen-2.x.txt,
/// exit 0).
const TOP_NOTICE: &str = "this command shows nothing any more, and its name goes in 3.0: tehas status shows the factory, its queue and its cycles, tehas console <issue> one cycle, and the system's own top the load of the host";

pub fn shows_nothing() -> u8 {
    eprintln!("tehas top: {TOP_NOTICE}");
    exit::OK
}

pub fn tehasbot(given: &[String]) -> u8 {
    match given.first().map(String::as_str) {
        Some("health") => health::loaded(),
        Some("status") => queue::main(),
        Some("mcp") => mcp::main(&given[1..]),
        Some("read") => tehas_ops::read_serve::main(&given[1..]),
        Some("adapter-token") => github::main(&given[1..]),
        Some("git-credential") => github::git_credential(&given[1..]),
        // The 2.1 word answers as the new verb does; the route said its notice (front.rs).
        Some("github-token") => github::main(&given[1..]),
        // The dead writes verb keeps its frozen answer: the plain words, 1.
        Some("github-writes") => refuses_writes(),
        _ => {
            eprintln!(
                "console tehasbot: usage: health | status | mcp | read | adapter-token [--cycle | --session | --lend | --read | --release] [--check] | git-credential get|store|erase"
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
        ["tehasbot", "read"] => tehas_ops::read_serve::words(rest),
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
        ["tehasbot", "push-probe"] => match rest {
            [] => Ok(()),
            [w] if w == "--clean" => Ok(()),
            _ => {
                eprintln!("usage: tehasbot push-probe [--clean]");
                Err(64)
            }
        },
        ["tehasbot", "clean"] => clean_words(rest),
        ["tehasbot", "dispatch"] => dispatch_words(rest),
        ["tehasbot", "adapter-token"] => github::words(rest).map(|_| ()),
        ["tehasbot", "github-token"] => github::words(rest).map(|_| ()),
        // git stores and erases after most calls: both end here, with no settings.
        ["tehasbot", "git-credential"] => match github::credential_words(rest) {
            Ok(true) => Ok(()),
            Ok(false) => Err(ANSWERED),
            Err(rc) => Err(rc),
        },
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
        | ["tehasbot", "cycle" | "preview" | "push-probe"] => &["TEHAS_REPO"],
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
        "github" | "adapter" => GITHUB,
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
        "read" => include_str!("usage/read.txt"),
        "read-cert" => include_str!("usage/read-cert.txt"),
        "read-key" => include_str!("usage/read-key.txt"),
        "remote" => include_str!("usage/remote.txt"),
        "resume" => include_str!("usage/resume.txt"),
        "setup" => include_str!("usage/setup.txt"),
        "state" => include_str!("usage/state.txt"),
        "status" => include_str!("usage/status.txt"),
        "stop" => stop::USAGE,
        "thaw" => freeze::THAW_USAGE,
        "update" => include_str!("usage/update.txt"),
        "version" => include_str!("usage/version.txt"),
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

/// The write handle of `tehas stop`, from the operator's site: the
/// repository and the bound of one call are the site's own.
fn stop_tickets(
    _repo: &str,
    _bound: std::time::Duration,
) -> Result<Box<dyn tehas_ports::TicketWrites>, String> {
    crate::wiring::tickets("stop")
}

/// The tickets read handle of the approval read of `tehas start`, from the
/// operator's site. The adapter host's directory comes from
/// `TEHAS_ADAPTER_SOCK_DIR` or the dispatcher's drop in, and only where the
/// adapter host is installed and on for this home; a drop in that gives no
/// usable directory is refused by name, and the start refuses on a refusal
/// and where no site stands: it says the reason and records nothing, and
/// GitHub is asked no other way. The repository and the bound of one call are
/// the site's own.
fn start_tickets(
    _repo: &str,
    _bound: std::time::Duration,
) -> Result<Box<dyn tehas_ports::Tickets>, String> {
    let (home, pin) = crate::wiring::home_pin();
    start_read(&tehas_core::features::env_lookup, home.as_deref(), pin)
}

/// The start's read as one function a law can drive: the environment
/// `lookup`, the instance `home` and the project's `pin` on record as the
/// caller read them, so a law names the host and sees what the command
/// would do. The answer is the handle of the operator's site or the reason
/// there is none.
fn start_read(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
) -> Result<Box<dyn tehas_ports::Tickets>, String> {
    crate::wiring::tickets_read(
        lookup,
        home,
        pin,
        "start",
        tehas_ops::operator::operator_site_in,
    )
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

    /// The plugin part left its drop in and gave no usable directory: the
    /// read refuses by name, naming the file and the setting.
    #[test]
    fn a_drop_in_without_a_usable_directory_refuses() {
        let home = adapter_home("badplug");
        let person = temp_home("person-badplug");
        plant_drop_in(&person, "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\n");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("the start read where its drop in names no directory");
        };
        assert!(why.contains("TEHAS_ADAPTER_SOCK_DIR"), "{why}");
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// The drop in stands where it should be but nothing of it can be
    /// read, the directory holding it giving no search: that is the refusal
    /// naming the file and the setting, never the direct path. A run of
    /// root reads a directory closed to everyone else: the law then prints
    /// its reason and steps aside.
    #[test]
    fn a_drop_in_under_an_unsearchable_directory_refuses() {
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
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("the start read where its drop in cannot be read");
        };
        assert!(why.contains("cannot be read"), "{why}");
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
            .expect("the directory opens again");
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// tehas-adapter.conf is a link whose target is gone: the entry stands
    /// where the drop in should be and its read fails, so the start gives
    /// the refusal naming the file and the setting.
    #[test]
    fn a_drop_in_that_is_a_link_to_nothing_refuses() {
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
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("the start read beside a drop in that cannot be read");
        };
        assert!(why.contains("cannot be read"), "{why}");
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// The adapter branch with a socket directory that holds no answering
    /// host: the branch goes to the operator, and the refusal is by name.
    #[test]
    fn an_adapter_host_that_stands_silent_refuses() {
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
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("the start read beside a silent operator host");
        };
        assert!(why.contains("does not answer"), "{why}");
        let _ = std::fs::remove_dir_all(&silent);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A drop in that does not name the setting at all refuses too, naming
    /// the file.
    #[test]
    fn a_drop_in_that_names_no_directory_refuses() {
        let home = adapter_home("bareplug");
        let person = temp_home("person-bareplug");
        plant_drop_in(&person, "[Service]\n");
        let pairs = vec![pair("HOME", person.to_str().unwrap())];
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("the start read where its drop in names no directory");
        };
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }

    /// A directory named with spaces about it names the same directory:
    /// ` <dir> ` answers as `<dir>` does, in the environment's value and
    /// in the drop in's alike. The value is trimmed before it joins the
    /// socket path, so the refusal a silent host gives names
    /// `<dir>/console.sock`, not a path with spaces in it.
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
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("a padded socket directory answered a handle");
        };
        assert!(
            why.contains(&format!("{}/console.sock", dir.display())),
            "the refusal names the trimmed path, as the trimmed value does: {why}"
        );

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
        let answer = start_read(&fixed(&pairs), Some(&home), Ok(None));
        let Err(why) = answer else {
            panic!("a padded drop in value answered a handle");
        };
        assert!(
            why.contains(&format!("{}/console.sock", dir.display())),
            "the refusal names the trimmed path, as the trimmed value does: {why}"
        );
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
        assert_eq!(check(&words(&["tehasbot", "adapter-token", "--check"])), 0);
        assert_eq!(check(&words(&["tehasbot", "adapter-token", "--read"])), 0);
        assert_eq!(check(&words(&["tehasbot", "adapter-token", "--lend"])), 0);
        assert_eq!(
            check(&words(&["tehasbot", "adapter-token", "--access"])),
            64
        );
        assert_eq!(
            check(&words(&["tehasbot", "adapter-token", "--release"])),
            0
        );
        assert_eq!(check(&words(&["tehasbot", "adapter-token", "--login"])), 64);
        assert_eq!(check(&words(&["tehasbot", "adapter-token", "--print"])), 64);
        assert_eq!(check(&words(&["tehasbot", "github-token", "--print"])), 64);
        assert_eq!(check(&words(&["tehasbot", "github-token", "--check"])), 0);
        for (op, rc) in [("get", 0), ("store", ANSWERED), ("erase", ANSWERED)] {
            assert_eq!(check(&words(&["tehasbot", "git-credential", op])), rc);
        }
        assert_eq!(check(&words(&["tehasbot", "git-credential"])), 64);
        assert_eq!(
            check(&words(&["tehasbot", "adapter-token", "--cycle", "--check"])),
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
        assert!(required(&words(&["tehasbot", "adapter-token"])).is_empty());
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
            &["tehasbot", "push-probe"],
            &["tehasbot", "push-probe", "--clean"],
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
            &["tehasbot", "push-probe", "7"],
            &["tehasbot", "push-probe", "--clean", "7"],
            &["tehasbot", "push-probe", "--help"],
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

    /// The adapter examples in the plugin help name the release's pin.
    #[test]
    fn the_plugin_usage_adapter_examples_follow_the_release_pin() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the console crate has a repository parent");
        let pin_text = std::fs::read_to_string(root.join(tehas_core::features::ADAPTER_PIN_FILE))
            .expect("the release carries its adapter pin");
        let pin =
            tehas_core::features::AdapterPin::parse(&pin_text).expect("the adapter pin parses");
        let usage = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/usage/plugin.txt"),
        )
        .expect("the plugin usage is readable");
        assert_eq!(text("plugin"), Some(usage.as_str()));

        let json = usage
            .lines()
            .find(|line| line.trim_start().starts_with("{\"api\":"))
            .expect("the usage carries its JSON example");
        let listed: serde_json::Value =
            serde_json::from_str(json.trim()).expect("the JSON example parses");
        let adapter = listed["plugins"]
            .as_array()
            .expect("the JSON example lists plugins")
            .iter()
            .find(|plugin| plugin["kind"] == "adapter")
            .expect("the JSON example has an adapter row");
        assert_eq!(adapter["tag"].as_str(), Some(pin.tag.as_str()));
        assert_eq!(adapter["commit"].as_str(), Some(pin.commit.as_str()));
        assert_eq!(adapter["asset_sha256"].as_str(), Some(pin.asset.as_str()));
        assert_eq!(
            adapter["component_sha256"].as_str(),
            Some(pin.component.as_str())
        );

        let row = usage
            .lines()
            .find(|line| line.trim_start().starts_with("github") && line.contains(" adapter "))
            .expect("the usage carries its adapter row");
        assert!(
            row.contains(&format!("adapter {}@{}", pin.tag, pin.commit)),
            "the adapter row names another release: {row}"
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
            "version",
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
