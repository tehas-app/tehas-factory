//! tehas-gh: every gh call of tehas, on the host and in a container, through
//! one program (tehas-app/tehas-factory#4860).
//!
//!   tehas-gh host <real gh> <log> [words]   the host's gh (host/shim/gh),
//!                                           as `console gh` does it
//!   tehas-gh sandbox [words]                the container's gh
//!                                           (host/sandbox/gh-shim)
//!
//! On the host, a call of the wrapper's table (`tehas_github::gh_shapes`)
//! that `routed` takes is first made through the port: the home's
//! `libexec/tehas-cycle gh-port`, with the call's words. Its answer is the
//! wrapper's, unless it is 75, the port did not take the call and nothing
//! was sent; then, and when tehas-cycle cannot be started, the call goes on
//! to gh as below. A port call is not in the write log, which counts gh's
//! calls against GitHub's limits.
//!
//! Exit: the mode's own; 64 no mode named.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: tehas-gh host <real gh> <log> [words] | tehas-gh sandbox [words]";

fn main() -> ExitCode {
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    let code = match given.split_first() {
        Some((mode, rest)) if mode == "host" => match to_port(rest) {
            Some(code) => code,
            None => tehas_github::gh_shim::main(rest),
        },
        Some((mode, rest)) if mode == "sandbox" => tehas_github::gh_sandbox::main(rest),
        _ => {
            eprintln!("{USAGE}");
            64
        }
    };
    ExitCode::from(code)
}

/// The port's answer to a host call `routed` takes, or None for gh to make
/// it. `rest` is the host mode's words: the real gh, the log, then gh's.
fn to_port(rest: &[OsString]) -> Option<u8> {
    let words: Vec<String> = rest
        .get(2..)?
        .iter()
        .map(|w| w.to_str().map(String::from))
        .collect::<Option<_>>()?;
    let home = std::env::var_os("TEHAS_HOME").map(PathBuf::from);
    let lookup = tehas_core::features::env_lookup;
    if !tehas_github::gh_shapes::routed(
        &words,
        &lookup,
        home.as_deref(),
        tehas_core::read_only::on(),
    ) {
        return None;
    }
    let status = Command::new(home?.join("libexec/tehas-cycle"))
        .arg("gh-port")
        .args(&words)
        .status()
        .ok()?;
    match status.code() {
        Some(75) => None,
        Some(c) => Some(u8::try_from(c).unwrap_or(1)),
        // Stopped by a signal: a write may have gone out, so gh does not
        // make it again.
        None => Some(1),
    }
}
