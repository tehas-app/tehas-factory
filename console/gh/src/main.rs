//! tehas-gh: every gh call of tehas, on the host and in a container, through
//! one program (tehas-app/tehas-factory#4860).
//!
//!   tehas-gh host <real gh> <log> [words]   the host's gh (host/shim/gh),
//!                                           as `console gh` does it
//!   tehas-gh sandbox [words]                the container's gh
//!                                           (host/sandbox/gh-shim)
//!
//! Exit: the mode's own; 64 no mode named.

use std::ffi::OsString;
use std::process::ExitCode;

const USAGE: &str = "usage: tehas-gh host <real gh> <log> [words] | tehas-gh sandbox [words]";

fn main() -> ExitCode {
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    let code = match given.split_first() {
        Some((mode, rest)) if mode == "host" => tehas_github::gh_shim::main(rest),
        Some((mode, rest)) if mode == "sandbox" => tehas_github::gh_sandbox::main(rest),
        _ => {
            eprintln!("{USAGE}");
            64
        }
    };
    ExitCode::from(code)
}
