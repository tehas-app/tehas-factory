//! tehas-forge, the client of forge.sock (tehas-app/tehas-factory#5666): one
//! program with two faces, its own and the compatible one of `gh`.
//!
//! - `native`: the face of `tehas-forge <noun> <verb>`, and its verb table.
//! - `gh`: the compatible face, chosen by the name the program is run as.
//!   The one module that knows that command's words.
//! - `calls`: the calls the commands make, each with the type of its answer.
//! - `client`: the connection to forge.sock, and the one reader of replies.
//! - `file`: the one place that opens a file.
//! - `head`: the branch that is checked out in a folder.
//! - `limit`: a limit on a wait that has none of its own.
//! - `exit`: how a call ended, and each face's exit status for it.
//! - `words`: the words for how a call ended.
//!
//! The library prints to the streams it is given and nowhere else, never
//! ends the process, and reads no variable of the environment.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use crate::words::Call;

mod calls;
mod client;
pub mod exit;
mod file;
pub mod gh;
mod head;
mod limit;
pub mod native;
pub mod words;

/// The version of what the program prints and how it exits, apart from the
/// release it is of.
pub const FORGE: &str = "0.1";

/// How long the program waits for each thing it waits for: the end of a body,
/// the connection, and each frame. The supervisor answers inside 110 seconds,
/// and this leaves it the way back.
pub const WAIT: Duration = Duration::from_secs(120);

/// All that a run reaches: its three streams, the socket it asks, the folder
/// it is run in, and how long it waits each time.
pub struct Io<'a> {
    pub stdin: Box<dyn Read + Send>,
    pub stdout: &'a mut dyn Write,
    pub stderr: &'a mut dyn Write,
    pub socket: &'a Path,
    /// Empty where the folder is gone.
    pub folder: &'a Path,
    /// The file that names the release this program is of.
    pub release: &'a Path,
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
    match (compatible, text) {
        (true, true) => gh::run(&args, io),
        (true, false) => gh::refuse(&args, io),
        (false, true) => native::run(&args, io),
        (false, false) => native::no_text(io),
    }
}

/// Prints `text` whole to standard output, and gives the status of that.
/// `made` is the write that `text` answers, with the command that asked it:
/// it is made whether or not its answer goes out.
fn print(io: &mut Io<'_>, text: &str, made: Option<(&str, &Call)>) -> u8 {
    print_raw(io, text.as_bytes(), made)
}

/// The same of what need not be text.
fn print_raw(io: &mut Io<'_>, bytes: &[u8], made: Option<(&str, &Call)>) -> u8 {
    let Err(why) = put(io, bytes) else {
        return exit::OK;
    };
    let status = exit::unprinted(&why, made.is_some());
    let line = match made {
        Some((said, call)) => native::unprinted(said, call, &why),
        None if status == exit::CLOSED => String::new(),
        None => format!("tehas-forge: cannot write standard output: {why}\n"),
    };
    let _ = io.stderr.write_all(line.as_bytes());
    status
}

fn put(io: &mut Io<'_>, bytes: &[u8]) -> io::Result<()> {
    io.stdout.write_all(bytes)?;
    io.stdout.flush()
}
