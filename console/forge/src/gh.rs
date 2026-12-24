//! The compatible face: tehas-forge run as `gh`, for the lines of
//! api/forge/subset.toml. It answers as gh 2.107.0 does, but for 64 on a
//! line it does not serve and 0 on a write that a read-only host did not
//! make, which are its own. The one module that writes that command's words.

use std::ffi::OsStr;
use std::path::Path;

use crate::exit::{self, End};
use crate::words::{echoed, name, words, Call};
use crate::{print, Io, FORGE};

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

/// Runs a line of this face, its words without the program's own name.
pub(crate) fn run(args: &[String], io: &mut Io<'_>) -> u8 {
    if let [only] = args {
        if only == "--version" {
            return print(
                io,
                &format!("gh version {AS} (tehas-forge {FORGE})\n"),
                None,
            );
        }
    }
    let _ = io.stderr.write_all(outside(&args.join(" ")).as_bytes());
    exit::OUTSIDE
}

/// The line for the words `said` that this face does not serve.
pub fn outside(said: &str) -> String {
    format!(
        "gh: '{}' is not in tehas-forge's gh subset; this gh is tehas-forge (see: tehas-forge help gh)\n",
        echoed(said)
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
