//! `tehas-forge`: the real streams and the socket of a container, given to
//! the library, and its status given back.

use std::io;
use std::path::Path;
use std::process::ExitCode;

use tehas_core::sandbox::{FORGE_DIR, FORGE_RELEASE, FORGE_SOCKET};
use tehas_forge::{run, Io, WAIT};

fn main() -> ExitCode {
    ExitCode::from(run(
        std::env::args_os(),
        &mut Io {
            stdin: Box::new(io::stdin()),
            stdout: &mut io::stdout().lock(),
            stderr: &mut io::stderr().lock(),
            socket: &Path::new(FORGE_DIR).join(FORGE_SOCKET),
            folder: &std::env::current_dir().unwrap_or_default(),
            release: Path::new(FORGE_RELEASE),
            wait: WAIT,
        },
    ))
}
