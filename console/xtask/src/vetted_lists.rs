//! `cargo xtask vetted-lists --lists <dir> (--last <dir> | --first)`: the
//! check of the job that signs the vetted list, run before it signs
//! (tehas-app/tehas-factory#5911). `<dir>` holds `plugins-v2.json` and
//! `plugins.json`, of the release to be made and of the last one; `--first`
//! says there is no last one. The rules are `tehas_core`'s
//! `plugin::vetted::pair::check_release`: hosts of 2.1 and 2.2 read every
//! entry of `plugins.json`, what one file takes off or blocks the other does
//! too, and both have one serial above the last.
//!
//! Exit: 0 the two may be signed, with their serial on stdout; 2 they may
//! not, each reason on stderr; 64 usage; 78 a file it cannot read.

use std::path::Path;
use std::process::ExitCode;
use tehas_core::outln;
use tehas_core::plugin::vetted::pair::{check_release, Files, LIST_FILE, OLDER_LIST_FILE};

const USAGE: &str = "xtask: usage: xtask vetted-lists --lists <dir> (--last <dir> | --first)";

pub fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (lists, last) = match args[..] {
        ["--lists", lists, "--last", last] => (lists, Some(last)),
        ["--lists", lists, "--first"] => (lists, None),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(64);
        }
    };
    let both = read(lists).and_then(|now| Ok((now, last.map(read).transpose()?)));
    let (now, last) = match both {
        Ok(both) => both,
        Err(why) => {
            eprintln!("vetted-lists: {why}");
            return ExitCode::from(78);
        }
    };
    match check_release(files(&now), last.as_ref().map(files)) {
        Ok(serial) => {
            outln!("{LIST_FILE} and {OLDER_LIST_FILE} agree at serial {serial}");
            ExitCode::SUCCESS
        }
        Err(whys) => {
            for why in whys {
                eprintln!("vetted-lists: {why}");
            }
            ExitCode::from(2)
        }
    }
}

/// The bytes of [`LIST_FILE`] and [`OLDER_LIST_FILE`].
type Read = (Vec<u8>, Vec<u8>);

fn read(dir: &str) -> Result<Read, String> {
    let of = |name: &str| {
        let at = Path::new(dir).join(name);
        std::fs::read(&at).map_err(|e| format!("{}: {e}", at.display()))
    };
    Ok((of(LIST_FILE)?, of(OLDER_LIST_FILE)?))
}

fn files((list, older): &Read) -> Files<'_> {
    Files { list, older }
}
