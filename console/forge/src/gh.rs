//! The compatible face: tehas-forge run as `gh`, for the lines of
//! api/forge/subset.toml. It answers as gh 2.107.0 does, but for 64 on a
//! line it does not serve, 10 on one that is not served here, 5 on a list
//! that lacks rows and 0 on a write that a read-only host did not make, which
//! are its own. The one module that writes that command's words.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::exit::{self, End};
use crate::words::{echoed, name, unprinted, words, Call};
use crate::{print_raw, put, Io, FORGE};

use line::{Asks, Job, Line, Stop};

mod api;
mod change;
mod hints;
mod issue;
mod issue_writes;
mod label;
mod label_writes;
mod line;
mod merge;
mod own_comments;
mod pr;
mod pr_writes;
mod repo;
mod run;

/// The name this face is run as.
pub const NAME: &str = "gh";

/// The version of gh this face answers as.
pub const AS: &str = "2.107.0";

/// The two halves of an error of a gh too old for the drivers: pi-rukas
/// probes the program that prints them in a row, so no line of ours does.
pub const OLD: (&str, &str) = ("unknown flag:", "--json");

/// Whether a program run as `argv0` has this face: its file name is exactly
/// [`NAME`].
pub fn is_face(argv0: &OsStr) -> bool {
    Path::new(argv0).file_name() == Some(OsStr::new(NAME))
}

/// The one row that asks nothing.
const VERSION: &[Line] = &[Line {
    id: "version",
    words: &["--version"],
    about: false,
    flags: &[],
    read: Some(|_| {
        let text = format!("gh version {AS} (tehas-forge {FORGE})\n");
        Some(Box::new(|_| Ok(text)))
    }),
}];

/// Every row of api/forge/subset.toml, a noun's reads in the file of its name
/// and its writes in one of their own.
pub fn rows() -> impl Iterator<Item = &'static Line> {
    let reads = [
        VERSION,
        issue::LINES,
        label::LINES,
        pr::LINES,
        repo::LINES,
        run::LINES,
        api::LINES,
        own_comments::LINES,
    ];
    let writes = [issue_writes::LINES, label_writes::LINES, pr_writes::LINES];
    reads.into_iter().chain(writes).flatten()
}

/// Runs a line of this face, its words without the program's own name. A line
/// that no row takes whole is refused, and nothing of it is asked. A question
/// for the help is of no row: the subset is what the drivers type.
pub(crate) fn run(args: &[String], io: &mut Io<'_>) -> u8 {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let [] | ["help" | "--help" | "-h"] = words[..] {
        return print_raw(io, help().as_bytes(), None);
    }
    match rows().find_map(|row| Some((row, row.job(&words)?))) {
        Some((row, job)) => answer(&row.said(&words), job, io),
        None => refuse(args, io),
    }
}

/// The end of a line that is not served, as one with a word that is no text
/// is: to run it with another in its place would ask for something else.
pub(crate) fn refuse(args: &[String], io: &mut Io<'_>) -> u8 {
    let line = outside(args);
    let _ = io.stderr.write_all(line.as_bytes());
    exit::OUTSIDE
}

fn answer(said: &str, job: Job, io: &mut Io<'_>) -> u8 {
    let stdin = std::mem::replace(&mut io.stdin, Box::new(io::empty()));
    let mut asks = Asks::new(io, stdin);
    let done = job(&mut asks);
    let (left_out, notes) = (asks.left_out, asks.notes);
    let (raw, made, ends) = (asks.raw, asks.made, asks.ends);
    let (line, status) = match done {
        Ok(text) => {
            if !left_out.is_empty() {
                let what = left_out.join("; ");
                let line = format!("gh: {}: left out: {what} (tehas-forge)\n", echoed(said));
                let _ = io.stderr.write_all(line.as_bytes());
            }
            for note in notes {
                let line = format!("gh: {}: {note} (tehas-forge)\n", echoed(said));
                let _ = io.stderr.write_all(line.as_bytes());
            }
            let bytes = [text.as_bytes(), &raw].concat();
            let printed = match made {
                Some(call) => print_made(said, &call, &bytes, io),
                None => print_raw(io, &bytes, None),
            };
            return match printed {
                exit::OK => ends,
                unprinted => unprinted,
            };
        }
        Err(Stop::Ended(call, end)) => (line(said, &call, &end), exit::gh(&end, call.kind())),
        Err(Stop::Cannot(name, why)) => (
            format!("gh: {}: {name}: {why} (tehas-forge)\n", echoed(said)),
            exit::FAILED,
        ),
        Err(Stop::Unsupported(why)) => (
            format!(
                "gh: {}: refused unsupported: {why} (tehas-forge)\n",
                echoed(said)
            ),
            exit::UNSUPPORTED,
        ),
    };
    let _ = io.stderr.write_all(line.as_bytes());
    status
}

/// Prints `bytes`, the answer of the write `call`, which is made whether or
/// not its answer goes out. gh does not say so.
fn print_made(said: &str, call: &Call, bytes: &[u8], io: &mut Io<'_>) -> u8 {
    let Err(why) = put(io, bytes) else {
        return exit::OK;
    };
    let words = unprinted(call, &why);
    let line = format!("gh: {}: {words} (tehas-forge)\n", echoed(said));
    let _ = io.stderr.write_all(line.as_bytes());
    exit::unprinted(&why, false)
}

/// The line for the words `said` that this face does not serve, with what to
/// type in their place.
pub fn outside(said: &[String]) -> String {
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let next = hints::next(&words).map_or_else(String::new, |next| format!(" {next}."));
    format!(
        "gh: '{}' is not in tehas-forge's gh subset, and nothing was asked.{next} `gh help` lists the lines it takes\n",
        echoed(&said.join(" "))
    )
}

/// The line on standard error for `end` of `call`, which the words `said`
/// asked.
pub fn line(said: &str, call: &Call, end: &End) -> String {
    format!(
        "gh: {}: {}: {} (tehas-forge)\n",
        echoed(said),
        name(end),
        words(call, end)
    )
}

/// What `tehas-forge help gh` prints.
pub fn help() -> String {
    format!(
        "{}{}",
        include_str!("gh/help.txt"),
        crate::native::statuses(exit::GH)
    )
}

#[cfg(test)]
mod tests;
