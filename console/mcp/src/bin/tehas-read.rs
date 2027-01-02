//! tehas-read: the read interface of a factory
//! (docs/specs/2026-12-24-read-interface.md). The first word says which part
//! of it this is: `serve`, inside the container (`mcp::read::program`),
//! `front`, the part on the host (`mcp::read_front`), or `probe`, which asks
//! whether the two answer (`mcp::read::probe`).

use mcp::read::{probe, program, say};
use std::process::ExitCode;

fn main() -> ExitCode {
    // `std::env::args` would print an argument that is no text.
    let args = std::env::args_os().skip(1).map(|a| a.into_string().ok());
    let args: Vec<String> = args.collect::<Option<_>>().unwrap_or_default();
    ExitCode::from(match args.first().map(String::as_str) {
        Some("serve") => program::main(&args[1..]),
        Some("front") => mcp::read_front::main(&args[1..]),
        Some("probe") => probe::main(&args[1..]),
        _ => {
            say("the first argument is no part of this program, or one is no text");
            say(program::USAGE);
            program::BAD_CONFIG
        }
    })
}
