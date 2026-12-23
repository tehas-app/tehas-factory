//! The native face: `tehas-forge <noun> <verb>`, one table of its verbs.
//! Flags stand in the table without their dashes; the parser adds them.

use std::io;

use crate::exit::{self, End};
use crate::words::{echoed, name, words, Call};
use crate::{gh, Io};

mod verbs;

pub use verbs::VERBS;

/// One command.
pub struct Verb {
    pub noun: &'static str,
    pub verb: &'static str,
    /// The one word it takes beside its flags, as the usage names it.
    pub about: Option<&'static str>,
    /// Its flags, in order.
    pub flags: &'static [Flag],
    /// What it does, in a few words.
    pub does: &'static str,
    run: Run,
}

/// Runs a command, and gives its text for standard output.
type Run = fn(&Given<'_>, &mut Io<'_>) -> Result<String, Stop>;

/// A flag of a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flag {
    /// Its name, without the dashes.
    pub name: &'static str,
    /// Its value, as the usage names it. None for a flag that takes none.
    pub value: Option<&'static str>,
    /// Whether the command asks for it.
    pub must: bool,
}

impl Flag {
    const fn bare(name: &'static str) -> Flag {
        Flag {
            name,
            value: None,
            must: false,
        }
    }

    const fn with(name: &'static str, value: &'static str) -> Flag {
        Flag {
            name,
            value: Some(value),
            must: false,
        }
    }

    const fn must(name: &'static str, value: &'static str) -> Flag {
        Flag {
            name,
            value: Some(value),
            must: true,
        }
    }

    fn usage(&self) -> String {
        let value = self.value.map(|v| format!(" {v}")).unwrap_or_default();
        if self.must {
            format!(" --{}{value}", self.name)
        } else {
            format!(" [--{}{value}]", self.name)
        }
    }
}

/// Why a command printed no answer.
enum Stop {
    /// The line, or an input it names, is wrong. Nothing was sent.
    Usage(String),
    /// The call that ended it, and how.
    Ended(Call, End),
}

/// The words given to a command.
struct Given<'a> {
    /// The word of [`Verb::about`], empty where it has none.
    about: &'a str,
    flags: Vec<(&'static str, &'a str)>,
}

impl<'a> Given<'a> {
    /// The words `rest` of `verb`, or what is wrong with them.
    fn read(verb: &Verb, rest: &[&'a str]) -> Result<Given<'a>, String> {
        let mut about = None;
        let mut flags: Vec<(&'static str, &'a str)> = Vec::new();
        let mut rest = rest.iter();
        while let Some(&word) = rest.next() {
            let flag = word
                .strip_prefix("--")
                .and_then(|w| verb.flags.iter().find(|f| f.name == w));
            let Some(flag) = flag else {
                if word.starts_with('-') || verb.about.is_none() || about.is_some() {
                    return Err(format!("unknown argument '{word}'"));
                }
                about = Some(word);
                continue;
            };
            if flags.iter().any(|(name, _)| *name == flag.name) {
                return Err(format!("{word} is given twice"));
            }
            let value = match flag.value {
                None => "",
                Some(what) => rest
                    .next()
                    .ok_or_else(|| format!("{word} needs its {what}"))?,
            };
            flags.push((flag.name, value));
        }
        if let (Some(what), None) = (verb.about, about) {
            return Err(format!("no {what}"));
        }
        let given = Given {
            about: about.unwrap_or_default(),
            flags,
        };
        match verb.flags.iter().find(|f| f.must && !given.has(**f)) {
            Some(flag) => Err(format!("no --{}", flag.name)),
            None => Ok(given),
        }
    }

    fn has(&self, flag: Flag) -> bool {
        self.value(flag).is_some()
    }

    fn value(&self, flag: Flag) -> Option<&'a str> {
        let mut flags = self.flags.iter();
        flags.find(|(name, _)| *name == flag.name).map(|(_, v)| *v)
    }
}

const USAGE: &str = "usage: tehas-forge <noun> <verb> [flags]";

impl Verb {
    /// Its line, without the program's name: what it needs, then the rest.
    fn line(&self) -> String {
        let about = self.about.map(|a| format!(" {a}")).unwrap_or_default();
        let of = |must| -> String {
            let flags = self.flags.iter().filter(|f| f.must == must);
            flags.map(Flag::usage).collect()
        };
        format!(
            "{} {}{about}{}{}",
            self.noun,
            self.verb,
            of(true),
            of(false)
        )
    }

    fn usage(&self) -> String {
        format!("usage: tehas-forge {}", self.line())
    }
}

/// The answer to a line with a word that is no text: to run it with another
/// in its place would ask for something else.
pub(crate) fn no_text(io: &mut Io<'_>) -> u8 {
    wrong(io, "an argument is not UTF-8 text", USAGE)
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
    let said = format!("{} {}", verb.noun, verb.verb);
    let stop = match Given::read(verb, rest) {
        Ok(given) => match (verb.run)(&given, io) {
            Ok(text) => return print(io, &text),
            Err(stop) => stop,
        },
        Err(what) => Stop::Usage(what),
    };
    Ok(match stop {
        Stop::Usage(what) => wrong(io, &format!("{said}: {what}"), &verb.usage()),
        Stop::Ended(call, end) => {
            let _ = io.stderr.write_all(line(&said, &call, &end).as_bytes());
            exit::native(&end, call.kind())
        }
    })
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
        out += &format!("  {}\n      {}\n", verb.line(), verb.does);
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
