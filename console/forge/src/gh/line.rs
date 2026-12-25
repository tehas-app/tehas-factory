//! What the lines of this face share: a row, the strict reading of its
//! words, the calls of a run, and how a run stops.

use std::collections::BTreeMap;
use std::io;
use std::num::NonZeroU32;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tehas_ports::{Branch, Facts, Outcome, Unread};

use crate::calls::{self, Made};
use crate::client::Client;
use crate::exit::{self, End, Form, Kind};
use crate::limit::within;
use crate::words::{name, words, Call};
use crate::Io;
use crate::{file, head};

/// One row of api/forge/subset.toml.
pub struct Line {
    /// The row's id.
    pub id: &'static str,
    /// The words it begins with.
    pub(super) words: &'static [&'static str],
    /// Whether it takes one word beside its flags.
    pub(super) about: bool,
    pub(super) flags: &'static [Flag],
    /// Takes a line of these words and flags, or says that it is not of
    /// this row. None for a row that is not served yet.
    pub(super) read: Option<Read>,
}

pub(super) type Read = fn(&Given<'_>) -> Option<Job>;

/// What a line asks and prints, once it is read whole.
pub(super) type Job = Box<dyn FnOnce(&mut Asks<'_, '_>) -> Result<String, Stop>>;

/// A row that is not served yet: its line is refused as one of no row is.
pub(super) const fn later(id: &'static str) -> Line {
    Line {
        id,
        words: &[],
        about: false,
        flags: &[],
        read: None,
    }
}

/// A flag of a row.
#[derive(Clone, Copy)]
pub(super) struct Flag {
    /// Its name, with its dashes.
    pub name: &'static str,
    /// Its other name, if it has one.
    pub also: Option<&'static str>,
    /// Whether it takes a value.
    pub value: bool,
    /// Whether the row asks for it.
    pub must: bool,
    /// Whether it may stand more than once.
    pub many: bool,
}

impl Flag {
    /// The project that a line names beside its number.
    pub(super) const REPO: Flag = Flag {
        also: Some("--repo"),
        ..Flag::with("-R")
    };

    /// A flag with a value, once at the most.
    pub(super) const fn with(name: &'static str) -> Flag {
        Flag {
            name,
            also: None,
            value: true,
            must: false,
            many: false,
        }
    }

    pub(super) const fn must(name: &'static str) -> Flag {
        Flag {
            must: true,
            ..Flag::with(name)
        }
    }

    /// A flag without a value.
    pub(super) const fn bare(name: &'static str) -> Flag {
        Flag {
            value: false,
            ..Flag::with(name)
        }
    }
}

/// The words given to a row.
pub(super) struct Given<'a> {
    pub about: &'a str,
    flags: Vec<(&'static str, &'a str)>,
}

impl Line {
    pub fn served(&self) -> bool {
        self.read.is_some()
    }

    /// The job of the line `said`, if it is of this row.
    pub(super) fn job(&self, said: &[&str]) -> Option<Job> {
        let read = self.read?;
        read(&self.given(said.strip_prefix(self.words)?)?)
    }

    /// How the line `said` of this row is named in what this program says of it.
    /// A merge is named without its flags: the drivers look in a failed merge
    /// for the flag of its pin, and take one that has it for a moved head.
    pub(super) fn said(&self, said: &[&str]) -> String {
        let given = said.strip_prefix(self.words).and_then(|w| self.given(w));
        match given {
            Some(given) if self.words == super::pr_writes::MERGE => {
                format!("{} {}", self.words.join(" "), given.about)
            }
            _ => said.join(" "),
        }
    }

    /// The words `rest`, or None where one is not of this row. A flag with a
    /// value takes the next word whatever it is, as gh does.
    fn given<'a>(&self, rest: &[&'a str]) -> Option<Given<'a>> {
        let mut about = None;
        let mut flags: Vec<(&'static str, &'a str)> = Vec::new();
        let mut rest = rest.iter();
        while let Some(&word) = rest.next() {
            if !word.starts_with('-') {
                if !self.about || about.replace(word).is_some() {
                    return None;
                }
                continue;
            }
            let (name, joined) = match word.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value)),
                _ => (word, None),
            };
            let named = |f: &&Flag| f.name == name || f.also == Some(name);
            let flag = self.flags.iter().find(named)?;
            if !flag.many && flags.iter().any(|(name, _)| *name == flag.name) {
                return None;
            }
            let value = match (flag.value, joined) {
                (false, None) => "",
                (false, Some(_)) => return None,
                (true, Some(value)) => value,
                (true, None) => rest.next()?,
            };
            flags.push((flag.name, value));
        }
        let has = |f: &Flag| flags.iter().any(|(name, _)| *name == f.name);
        if self.about != about.is_some() || self.flags.iter().any(|f| f.must && !has(f)) {
            return None;
        }
        Some(Given {
            about: about.unwrap_or_default(),
            flags,
        })
    }
}

impl<'a> Given<'a> {
    pub(super) fn value(&self, name: &str) -> Option<&'a str> {
        let mut flags = self.flags.iter();
        flags.find(|(said, _)| *said == name).map(|(_, v)| *v)
    }

    /// Every value of a flag that may stand more than once.
    pub(super) fn values(&self, name: &'static str) -> impl Iterator<Item = &'a str> + '_ {
        let flags = self.flags.iter().filter(move |(said, _)| *said == name);
        flags.map(|(_, v)| *v)
    }

    /// The fields of `--json`, or None where one of them is not in `known`.
    pub(super) fn fields(&self, known: &[&'static str]) -> Option<Vec<&'static str>> {
        let said = self.value("--json")?.split(',');
        said.map(|f| known.iter().find(|k| **k == f).copied())
            .collect()
    }

    /// The number the line is about, in digits alone.
    pub(super) fn number(&self) -> Option<u64> {
        digits(self.about)
    }

    /// The project of [`Flag::REPO`], where the line has one, or None where
    /// what it has is none.
    pub(super) fn repo(&self) -> Option<Option<String>> {
        match self.value(Flag::REPO.name) {
            None => Some(None),
            Some(said) => project(said).map(|p| Some(p.to_string())),
        }
    }

    pub(super) fn limit(&self) -> Option<NonZeroU32> {
        let n = digits(self.value("--limit")?)?;
        NonZeroU32::new(u32::try_from(n).ok()?)
    }
}

/// `said`, if it is a project's owner and name. gh takes a host before them
/// and an address too, which no line of the subset has.
pub(super) fn project(said: &str) -> Option<&str> {
    let (owner, name) = said.split_once('/')?;
    let whole = !owner.is_empty() && !name.is_empty() && !name.contains(['/', '?', '#']);
    whole.then_some(said)
}

pub(super) fn digits(said: &str) -> Option<u64> {
    let digits = said.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| said.parse().ok()).flatten()
}

/// Why a line printed no answer.
pub(super) enum Stop {
    /// The call that ended it, and how.
    Ended(Call, End),
    /// What came is not enough for what gh prints, or a call cannot be made:
    /// the end by its name, and why.
    Cannot(&'static str, String),
    /// The adapter, or its interface, has no answer to the line yet, and
    /// nothing was asked of the code host.
    Unsupported(&'static str),
}

impl Stop {
    /// The answer of `call` does not agree with itself.
    pub(super) fn inconsistent(call: Call) -> Stop {
        Stop::outcome(call, Outcome::Unread(Unread::Inconsistent))
    }

    /// What the answer of `call` comes to, though it was an answer.
    pub(super) fn outcome(call: Call, outcome: Outcome) -> Stop {
        Stop::Ended(
            call,
            End::Outcome {
                outcome,
                cause: None,
                form: Form::Typed,
            },
        )
    }

    /// Whether the host said that this may not be done here.
    pub(super) fn forbidden(&self) -> bool {
        let Stop::Ended(_, End::Outcome { outcome, .. }) = self else {
            return false;
        };
        *outcome == Outcome::Forbidden
    }

    /// The end by its name, and the words for it.
    pub(super) fn said(&self) -> String {
        match self {
            Stop::Ended(call, end) => format!("{}: {}", name(end), words(call, end)),
            Stop::Cannot(name, why) => format!("{name}: {why}"),
            Stop::Unsupported(why) => format!("refused unsupported: {why}"),
        }
    }

    /// The answer came whole, and what gh prints of it is not known.
    pub(super) fn unread(why: &str) -> Stop {
        Stop::Cannot("unread", why.to_string())
    }
}

/// The calls of a run: one connection, made for the first of them.
pub(super) struct Asks<'r, 'io> {
    io: &'r Io<'io>,
    client: Option<Client>,
    /// Standard input, until a body is read from it.
    stdin: Box<dyn io::Read + Send>,
    /// The write that was answered as made.
    pub made: Option<Call>,
    /// What the answer lacks because the adapter gave none, each once: said
    /// on standard error beside it.
    pub left_out: Vec<&'static str>,
    /// What else a reader has to know of a line that ends 0, each a line on
    /// standard error.
    pub notes: Vec<String>,
    /// An answer that need not be text, printed after the job's own.
    pub raw: Vec<u8>,
    /// The status once the answer is printed.
    pub ends: u8,
}

impl<'r, 'io> Asks<'r, 'io> {
    pub(super) fn new(io: &'r Io<'io>, stdin: Box<dyn io::Read + Send>) -> Self {
        Asks {
            io,
            client: None,
            stdin,
            made: None,
            left_out: Vec::new(),
            notes: Vec::new(),
            raw: Vec::new(),
            ends: exit::OK,
        }
    }

    /// The answer of one call, and the call.
    pub(super) fn told<T: DeserializeOwned>(&mut self, made: Made<T>) -> Result<(T, Call), Stop> {
        let ask = made.map_err(|why| Stop::Cannot("usage", why))?;
        let ended = |end| Stop::Ended(ask.call, end);
        let answer = self.client().and_then(|client| client.ask(&ask));
        let answer = answer.map_err(ended)?;
        if ask.call.kind() != Kind::Read {
            self.made = Some(ask.call);
        }
        Ok((answer, ask.call))
    }

    /// What one call streams, at most `most` bytes and whole.
    pub(super) fn stream(&mut self, made: Made<()>, most: usize) -> Result<Vec<u8>, Stop> {
        let ask = made.map_err(|why| Stop::Cannot("usage", why))?;
        let bytes = self.client().and_then(|client| client.stream(&ask, most));
        bytes.map_err(|end| Stop::Ended(ask.call, end))
    }

    fn client(&mut self) -> Result<&mut Client, End> {
        Ok(match &mut self.client {
            Some(client) => client,
            none => none.insert(Client::connect(self.io.socket, self.io.wait)?),
        })
    }

    /// The text of the body file `path`, `-` for standard input. It is read
    /// whole before the first call: the supervisor gives a frame seconds to
    /// arrive.
    pub(super) fn body(&mut self, path: &str) -> Result<String, Stop> {
        let stdin = std::mem::replace(&mut self.stdin, Box::new(io::empty()));
        file::body(path, stdin, self.io.wait).map_err(|why| Stop::Cannot("usage", why))
    }

    pub(super) fn ask<T: DeserializeOwned>(&mut self, made: Made<T>) -> Result<T, Stop> {
        self.told(made).map(|(answer, _)| answer)
    }

    /// Leaves the connection: the next call makes a new one. After a lost
    /// answer the old one may be shut, or still hold that answer.
    pub(super) fn again(&mut self) {
        self.client = None;
    }

    pub(super) fn leave_out(&mut self, what: &'static str) {
        if !self.left_out.contains(&what) {
            self.left_out.push(what);
        }
    }

    /// The facts of the project `asked`, which has to be the container's: the
    /// port answers for no other.
    pub(super) fn own(&mut self, asked: &str) -> Result<Facts, Stop> {
        let facts = self.ask(calls::facts())?;
        if facts.name.as_str().eq_ignore_ascii_case(asked) {
            return Ok(facts);
        }
        Err(Stop::Cannot(
            "refused",
            "it is not this container's project, and no other is served".to_string(),
        ))
    }

    /// Goes on where the line names no project, or the container's own.
    pub(super) fn here(&mut self, repo: Option<&str>) -> Result<(), Stop> {
        repo.map_or(Ok(()), |asked| self.own(asked).map(|_| ()))
    }

    /// The branch that is checked out in the folder of the run.
    pub(super) fn branch(&self) -> Result<Branch, Stop> {
        let folder = self.io.folder.to_path_buf();
        let read = within(self.io.wait, move || Ok(head::branch(&folder)));
        let branch = match read {
            Some(Ok(branch)) => branch,
            Some(Err(why)) => Err(why.to_string()),
            None => Err("git's files could not be read in time".to_string()),
        };
        branch.map_err(|why| Stop::Cannot("no-branch", why))
    }
}

/// An object of `--json`: its members in the order of their names, as gh
/// prints them.
pub(super) type Object = BTreeMap<&'static str, Value>;

#[cfg(test)]
mod tests;
