//! What the lines of this face share: a row, the strict reading of its
//! words, the calls of a run, and how a run stops.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tehas_ports::{Outcome, Unread};

use crate::calls::Made;
use crate::client::Client;
use crate::exit::{End, Form};
use crate::words::Call;
use crate::Io;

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
    /// Whether it takes a value.
    pub value: bool,
    /// Whether the row asks for it.
    pub must: bool,
    /// Whether it may stand more than once.
    pub many: bool,
}

impl Flag {
    /// A flag with a value, once at the most.
    pub(super) const fn with(name: &'static str) -> Flag {
        Flag {
            name,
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
            let flag = self.flags.iter().find(|f| f.name == name)?;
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

    pub(super) fn limit(&self) -> Option<NonZeroU32> {
        let n = digits(self.value("--limit")?)?;
        NonZeroU32::new(u32::try_from(n).ok()?)
    }
}

fn digits(said: &str) -> Option<u64> {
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
    /// The adapter's interface has no answer to the line yet, and nothing was
    /// asked.
    Unsupported(&'static str),
}

impl Stop {
    /// The answer of `call` does not agree with itself.
    pub(super) fn inconsistent(call: Call) -> Stop {
        Stop::Ended(
            call,
            End::Outcome {
                outcome: Outcome::Unread(Unread::Inconsistent),
                cause: None,
                form: Form::Typed,
            },
        )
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
    /// What the answer lacks because the adapter gave none: said on standard
    /// error beside it.
    pub left_out: Option<&'static str>,
}

impl<'r, 'io> Asks<'r, 'io> {
    pub(super) fn new(io: &'r Io<'io>) -> Self {
        Asks {
            io,
            client: None,
            left_out: None,
        }
    }

    /// The answer of one call, and the call.
    pub(super) fn told<T: DeserializeOwned>(&mut self, made: Made<T>) -> Result<(T, Call), Stop> {
        let ask = made.map_err(|why| Stop::Cannot("usage", why))?;
        let ended = |end| Stop::Ended(ask.call, end);
        let client = match &mut self.client {
            Some(client) => client,
            none => none.insert(Client::connect(self.io.socket, self.io.wait).map_err(ended)?),
        };
        Ok((client.ask(&ask).map_err(ended)?, ask.call))
    }

    pub(super) fn ask<T: DeserializeOwned>(&mut self, made: Made<T>) -> Result<T, Stop> {
        self.told(made).map(|(answer, _)| answer)
    }
}

/// An object of `--json`: its members in the order of their names, as gh
/// prints them.
pub(super) type Object = BTreeMap<&'static str, Value>;

#[cfg(test)]
mod tests;
