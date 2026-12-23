//! `tehas-forge`: the real streams and the socket of a container, given to
//! the library, and its status given back.

use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

use tehas_core::sandbox::{FORGE_DIR, FORGE_SOCKET};
use tehas_forge::{exit, run, Io, WAIT};

fn main() -> ExitCode {
    let status = run(
        std::env::args_os(),
        &mut Io {
            stdin: &mut io::stdin().lock(),
            stdout: &mut io::stdout().lock(),
            stderr: &mut io::stderr().lock(),
            socket: &Path::new(FORGE_DIR).join(FORGE_SOCKET),
            wait: WAIT,
        },
    );
    ExitCode::from(status.unwrap_or_else(|why| {
        if why.kind() == ErrorKind::BrokenPipe {
            return exit::CLOSED;
        }
        let _ = writeln!(
            io::stderr(),
            "tehas-forge: cannot write standard output: {why}"
        );
        exit::FAILED
    }))
}
