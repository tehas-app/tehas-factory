//! tehas-forge, the client of forge.sock (tehas-app/tehas-factory#5666): one
//! program with two faces, its own and the compatible one of `gh`.
//!
//! - `native`: the face of `tehas-forge <noun> <verb>`, and its verb table.
//! - `gh`: the compatible face, chosen by the name the program is run as.
//!   The one module that knows that command's words.
//! - `calls`: the calls the commands make, each with the type of its answer.
//! - `client`: the connection to forge.sock, and the one reader of replies.
//! - `exit`: how a call ended, and each face's exit status for it.
//! - `words`: the words for how a call ended.
//!
//! The library prints to the streams it is given and nowhere else, never
//! ends the process, and reads no variable of the environment.

use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::time::Duration;

mod calls;
mod client;
pub mod exit;
pub mod gh;
pub mod native;
pub mod words;

/// The version of what the program prints and how it exits, apart from the
/// version of the crate.
pub const FORGE: &str = "0.1";

/// How long the program waits for each frame of an answer: the supervisor
/// answers inside 110 seconds, and this leaves it the way back.
pub const WAIT: Duration = Duration::from_secs(120);

/// All that a run reaches: its three streams, the socket it asks, and how
/// long it waits for each frame of an answer.
pub struct Io<'a> {
    pub stdin: Box<dyn Read + Send>,
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
    pub socket: &'a Path,
    pub wait: Duration,
}

/// Runs the command line `args`, the program's own name first, and gives its
/// exit status. A failed write to `stderr` changes nothing.
pub fn run(args: impl IntoIterator<Item = OsString>, io: &mut Io<'_>) -> u8 {
    let mut args = args.into_iter();
    let compatible = args.next().is_some_and(|name| gh::is_face(&name));
    let args: Vec<OsString> = args.collect();
    let text = args.iter().all(|a| a.to_str().is_some());
    let args: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if !compatible && !text {
        native::no_text(io)
    } else if compatible {
        gh::run(&args, io)
    } else {
        native::run(&args, io)
    }
}

/// Prints `text` whole to standard output, and gives the status of that.
fn print(io: &mut Io<'_>, text: &str) -> u8 {
    let printed = io.stdout.write_all(text.as_bytes());
    let Err(why) = printed.and_then(|()| io.stdout.flush()) else {
        return exit::OK;
    };
    if why.kind() == ErrorKind::BrokenPipe {
        return exit::CLOSED;
    }
    let _ = writeln!(
        io.stderr,
        "tehas-forge: cannot write standard output: {why}"
    );
    exit::FAILED
}
