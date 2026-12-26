//! The session's token road of the program side: what a planning turn and
//! a dev session are started with.
//!
//! The token comes from the token command alone, `console tehasbot
//! adapter-token --session`, asked exactly as the cycle road asks
//! `--cycle` at `tehas-cycle work`: the one asker of the token command,
//! the same bounded shape, the same expiry reading at the command, the
//! command's own line carried to the refusal. No token is
//! minted in this process: the command makes it, holds it to the project
//! on record, and keeps it in the session's own folder,
//! `state/adapter-session`, apart from every other kept folder as the
//! TokenDir table divides them. What the container reads is that folder;
//! the cycle token's environment name still carries the session's token
//! to the children, as before, and the App's own token stands in no name
//! here.
//!
//! The kept folder stays fresh as a cycle's does: the thread below asks
//! `bin/tehasbot adapter-token --session` every
//! TEHAS_ADAPTER_RENEW_EVERY seconds, as `tehas-cycle renew` keeps a
//! cycle's token, the first ask one period after the start that made the
//! token and `tehas-cycle renew`'s retry after a failed one. A planning
//! turn and a dev session run their container in this process, so the
//! thread ends with them.

use std::env;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use tehas_core::sandbox;
use tehas_core::token_ask::Refused;

/// The session's token, had from the command through the one asker of the
/// token command: the console's `tehasbot adapter-token` asked with the
/// session's row, its standard input closed and the ask bounded. Err is
/// the command's own line, which the caller says with the refusal.
fn app_token(program: &tehas_core::token_ask::Program) -> Result<String, Refused> {
    tehas_core::token_ask::token_or_refused(program, tehas_core::token_ask::Row::Session, None)
        .map(|secret| secret.expose().to_string())
}

/// The word for the path the token command takes: read through the one
/// reader of the upstream setting, so nothing else decides it.
fn mint_path() -> &'static str {
    if tehas_adapter_api::stamp::Stamped::of(
        tehas_adapter_api::sockets::Socket::Cycle,
        &|name| std::env::var(name).ok(),
        None,
    )
    .is_some()
    {
        "the upstream"
    } else {
        "the app"
    }
}

/// The line of a failed session mint: it names the path the token was
/// asked along and never the token.
fn no_session_token(who: &str, from: &str) -> String {
    format!("{who}: no session token from {from}, not starting")
}

/// Give this process the tokens of a planning turn's or a dev session's
/// container: the session's narrowed token, had from the token command,
/// in the name the container's git asks through. The App's own token
/// stands in no name here: the gh of a child asks the token command for
/// the host's own when it needs one. `who` names the asking command in
/// the lines said on standard error; `Err` is the status whose reason was
/// said there.
pub fn tokens(who: &'static str) -> Result<(), u8> {
    tokens_of(who, None)
}

/// [`tokens`] for a start that no person watches: where the command says
/// that the upstream is busy, and there alone, `wait` is run and the token
/// asked for once more. An `Err` of `wait` ends the start with its status,
/// the reason said by it.
pub fn tokens_after(who: &'static str, wait: &mut dyn FnMut() -> Result<(), u8>) -> Result<(), u8> {
    tokens_of(who, Some(wait))
}

fn tokens_of(
    who: &'static str,
    wait: Option<&mut dyn FnMut() -> Result<(), u8>>,
) -> Result<(), u8> {
    // Before any thread: the process is still single-threaded.
    env::remove_var(sandbox::CYCLE_TOKEN);
    env::remove_var("GH_TOKEN");
    // The console whose command carries the token: the one the load names,
    // else the console that stands beside this command, else the home's own
    // bin. The one finding of the core program names it for every asked
    // command of the run alike.
    let program = tehas_core::token_ask::Program::of_this_host(&|name| env::var(name).ok());
    let console = match &program {
        tehas_core::token_ask::Program::Console(console) => console.clone(),
        tehas_core::token_ask::Program::Home(home) if !home.as_os_str().is_empty() => {
            home.join("bin/tehasbot")
        }
        tehas_core::token_ask::Program::Home(_) => PathBuf::new(),
    };
    if console.as_os_str().is_empty() || !tehas_core::file::runnable(&console) {
        eprintln!(
            "{who}: no console beside this command at {}, so no session token; run install.sh",
            console.display()
        );
        return Err(78);
    }
    let mut got = app_token(&program);
    let waits = wait.is_some();
    if let (Err(Refused::Busy(_)), Some(wait)) = (&got, wait) {
        wait()?;
        got = app_token(&program);
    }
    match got {
        Ok(token) => env::set_var(sandbox::CYCLE_TOKEN, token),
        Err(why) => {
            eprintln!("{}\n{}", no_session_token(who, mint_path()), why.line());
            if !waits && matches!(why, Refused::Busy(_)) {
                eprintln!("{who}: run it again in a minute");
            }
            return Err(1);
        }
    }
    // The container reads it from its directory for as long as it runs.
    renew_session();
    Ok(())
}

/// Keep `state/adapter-session` fresh for the rest of this process, as
/// `tehas-cycle renew` keeps a cycle's token: a thread asks `bin/tehasbot
/// adapter-token --session` every TEHAS_ADAPTER_RENEW_EVERY seconds, the
/// first one period after the start, and the renewer's retry after a
/// failed ask.
fn renew_session() {
    static NEVER: AtomicBool = AtomicBool::new(false);
    let every =
        tehas_cycle::renew::every(&env::var("TEHAS_ADAPTER_RENEW_EVERY").unwrap_or_default());
    let cmd = PathBuf::from(env::var_os("TEHAS_HOME").unwrap_or_default()).join("bin/tehasbot");
    std::thread::spawn(move || {
        // The command has just made the token: the first ask is one period on.
        tehas_cycle::renew::stand_still(every, &NEVER, tehas_cycle::renew::epoch_seconds);
        let args = ["adapter-token".to_string(), "--session".to_string()];
        tehas_cycle::renew::renew(
            &cmd,
            &args,
            every,
            tehas_cycle::renew::RETRY,
            &NEVER,
            tehas_cycle::renew::epoch_seconds,
        );
    });
}
