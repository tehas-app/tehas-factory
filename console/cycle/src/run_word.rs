//! The step and the status of a run as the report has them: a word that only
//! the rule makes, from whichever file names it.

use crate::runner;
use std::fmt;
use std::ops::Deref;

/// The most characters of one. The store's record cuts at the same.
const MOST: usize = 40;

/// A step or a status, through [`runner::word`]. Every text that becomes one
/// goes through it, so a comment, the record of the end and the signature of a
/// park have the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunWord(String);

impl From<&str> for RunWord {
    fn from(raw: &str) -> Self {
        let keep = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
        RunWord(runner::word(raw, keep, MOST))
    }
}

impl Deref for RunWord {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RunWord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialEq<&str> for RunWord {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}
