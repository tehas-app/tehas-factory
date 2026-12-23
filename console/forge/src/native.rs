//! The native face: `tehas-forge <noun> <verb>`, one table of its verbs.
//! Flags stand in the table without their dashes; the parser adds them.

use std::io;

use tehas_adapter_api::VERSION as ADAPTER;

use crate::exit::{self, End};
use crate::words::{echoed, name, words, Call};
use crate::{gh, Io, FORGE};

/// One command.
pub struct Verb {
    pub noun: &'static str,
    pub verb: &'static str,
    /// Its flags, in order, without their dashes.
    pub flags: &'static [&'static str],
    /// What it does, in a few words.
    pub does: &'static str,
    /// Runs it with the flags that were given.
    run: fn(&[&'static str], &mut Io<'_>) -> io::Result<u8>,
}

const JSON: &str = "json";

/// Every command there is, in the order of api/forge/commands.txt.
pub const VERBS: &[Verb] = &[Verb {
    noun: "site",
    verb: "version",
    flags: &[JSON],
    does: "the versions of this program, of its answers and of the adapter's world",
    run: site_version,
}];

const USAGE: &str = "usage: tehas-forge <noun> <verb> [flags]";

impl Verb {
    fn usage(&self) -> String {
        let flags: String = self.flags.iter().map(|f| format!(" [--{f}]")).collect();
        format!("usage: tehas-forge {} {}{flags}", self.noun, self.verb)
    }
}

/// Runs a line of this face, its words without the program's own name.
pub(crate) fn run(args: &[String], io: &mut Io<'_>) -> io::Result<u8> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        ["--help" | "-h" | "help"] => print(io, &help()),
        ["help", face] if face == gh::NAME => print(io, &gh::help()),
        ["--version"] => print(io, &format!("tehas-forge {}\n", env!("CARGO_PKG_VERSION"))),
        [] => Ok(wrong(io, "no command", USAGE)),
        [noun, verb, ref rest @ ..] => {
            match VERBS.iter().find(|v| v.noun == noun && v.verb == verb) {
                Some(found) => one(found, rest, io),
                None => Ok(unknown(io, &format!("{noun} {verb}"))),
            }
        }
        [word] => Ok(unknown(io, word)),
    }
}

fn one(verb: &Verb, rest: &[&str], io: &mut Io<'_>) -> io::Result<u8> {
    if let ["--help" | "-h"] = rest {
        return print(io, &format!("{}\n\n{}\n", verb.usage(), verb.does));
    }
    let mut given = Vec::new();
    for word in rest {
        let flag = word
            .strip_prefix("--")
            .and_then(|w| verb.flags.iter().find(|f| **f == w));
        match flag {
            Some(flag) => given.push(*flag),
            None => {
                let what = format!("{} {}: unknown argument '{word}'", verb.noun, verb.verb);
                return Ok(wrong(io, &what, &verb.usage()));
            }
        }
    }
    (verb.run)(&given, io)
}

fn print(io: &mut Io<'_>, text: &str) -> io::Result<u8> {
    io.stdout.write_all(text.as_bytes())?;
    Ok(exit::OK)
}

fn unknown(io: &mut Io<'_>, said: &str) -> u8 {
    wrong(io, &format!("unknown command '{said}'"), USAGE)
}

/// Wrong usage: what is wrong, then how it is used.
fn wrong(io: &mut Io<'_>, what: &str, usage: &str) -> u8 {
    let _ = writeln!(io.stderr, "tehas-forge: {}\n{usage}", echoed(what));
    exit::USAGE
}

/// The line on standard error for `end` of `call`, which the command `said`
/// asked.
pub fn line(said: &str, call: &Call, end: &End) -> String {
    format!(
        "tehas-forge: {}: {}: {}\n",
        echoed(said),
        name(end),
        words(call, end)
    )
}

/// What `tehas-forge help` prints.
pub fn help() -> String {
    let mut out = format!("{USAGE}\n\nCommands:\n");
    for verb in VERBS {
        let flags: String = verb.flags.iter().map(|f| format!(" [--{f}]")).collect();
        out += &format!(
            "  {} {}{flags}\n      {}\n",
            verb.noun, verb.verb, verb.does
        );
    }
    out += &format!(
        "\n  help, --help, -h   this text\n  help {}            the face of that name\n  --version          the version of this program\n\nExit statuses:\n{}",
        gh::NAME,
        statuses(exit::NATIVE)
    );
    out
}

/// A table of statuses as the help prints it.
pub(crate) fn statuses(table: &[(u8, &str)]) -> String {
    table
        .iter()
        .map(|(code, when)| format!("  {code:>3}  {when}\n"))
        .collect()
}

fn site_version(flags: &[&'static str], io: &mut Io<'_>) -> io::Result<u8> {
    let own = env!("CARGO_PKG_VERSION");
    let text = if flags.contains(&JSON) {
        let answer = serde_json::json!({
            "forge": FORGE,
            "ok": true,
            "data": {"tehas-forge": own, "forge": FORGE, "adapter": ADAPTER},
        });
        format!("{answer}\n")
    } else {
        format!("tehas-forge {own}\nforge {FORGE}\nadapter {ADAPTER}\n")
    };
    print(io, &text)
}
