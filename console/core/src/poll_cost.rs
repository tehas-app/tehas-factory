//! What a poll asked of the site, as its cost records it: the calls, and
//! the writes the site took, by kind. The dispatcher counts its own; the
//! tidy it runs is a program of its own and says its count in a file, the
//! tally, one line for each call.

use crate::grammar::digits;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::str::FromStr;
use tehas_ports::WriteKind;

/// The writes the site took, by the kinds of the poll's record.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Writes {
    pub label: i64,
    pub comment: i64,
    pub edit: i64,
    pub other: i64,
}

/// The kind of the record a write counts under.
fn word(kind: WriteKind) -> &'static str {
    use WriteKind as K;
    match kind {
        K::Mark | K::Unmark | K::MarkChange | K::UnmarkChange | K::EnsureMark | K::Prepare => {
            "label"
        }
        K::TicketNote | K::Comment | K::CommentChange => "comment",
        K::EditTicket | K::EditBlueprint | K::EditChange | K::EditComment => "edit",
        _ => "other",
    }
}

impl Writes {
    /// One more write of `kind`.
    pub fn add(&mut self, kind: WriteKind) {
        self.add_word(word(kind));
    }

    /// One more write of the kind `word` names; false for no kind's word.
    fn add_word(&mut self, word: &str) -> bool {
        let n = match word {
            "label" => &mut self.label,
            "comment" => &mut self.comment,
            "edit" => &mut self.edit,
            "other" => &mut self.other,
            _ => return false,
        };
        *n += 1;
        true
    }

    pub fn total(&self) -> i64 {
        self.label + self.comment + self.edit + self.other
    }
}

impl std::ops::AddAssign for Writes {
    fn add_assign(&mut self, more: Writes) {
        self.label += more.label;
        self.comment += more.comment;
        self.edit += more.edit;
        self.other += more.other;
    }
}

/// `<label>,<comment>,<edit>,<other>`, as `store poll-record` takes them.
impl std::fmt::Display for Writes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Writes {
            label,
            comment,
            edit,
            other,
        } = self;
        write!(f, "{label},{comment},{edit},{other}")
    }
}

impl FromStr for Writes {
    type Err = ();
    fn from_str(s: &str) -> Result<Writes, ()> {
        let of: Option<Vec<i64>> = s.split(',').map(|n| digits(n, 9, true)).collect();
        match of.as_deref() {
            Some(&[label, comment, edit, other]) => Ok(Writes {
                label,
                comment,
                edit,
                other,
            }),
            _ => Err(()),
        }
    }
}

/// The tally a program writes for the poll that runs it: a line as each
/// call ends, so that one stopped at its bound has said what it did. With
/// no file it counts for nobody.
#[derive(Debug, Default)]
pub struct Tally(Option<File>);

/// The line of a call that wrote nothing.
const CALL: &str = "call";

impl Tally {
    /// The tally in `path`, made new.
    pub fn at(path: &Path) -> std::io::Result<Tally> {
        let file = OpenOptions::new().create_new(true).append(true).open(path);
        file.map(|f| Tally(Some(f)))
    }

    /// One call ended: a read, or a write the site did not take.
    pub fn call(&mut self) {
        self.line(CALL);
    }

    /// One write of `kind` ended, taken by the site or not.
    pub fn write(&mut self, kind: WriteKind, taken: bool) {
        self.line(if taken { word(kind) } else { CALL });
    }

    fn line(&mut self, word: &str) {
        if let Some(f) = &mut self.0 {
            // A count that cannot be written stops no tidy.
            let _ = f.write_all(format!("{word}\n").as_bytes());
        }
    }
}

/// The calls and the writes of a tally's text.
pub fn read_tally(text: &str) -> (u32, Writes) {
    let (mut calls, mut writes) = (0, Writes::default());
    for line in text.lines() {
        if writes.add_word(line) || line == CALL {
            calls += 1;
        }
    }
    (calls, writes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    #[test]
    fn a_tally_reads_back_as_the_calls_and_the_writes_the_site_took() {
        let dir = TestDir::new("tally");
        let path = dir.join("t");
        let mut t = Tally::at(&path).unwrap();
        t.call();
        t.write(WriteKind::Unmark, true);
        t.write(WriteKind::Mark, false);
        t.write(WriteKind::TicketNote, true);
        let (calls, writes) = read_tally(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(calls, 4);
        assert_eq!(writes.to_string(), "1,1,0,0");
        assert_eq!(writes.total(), 2);
    }

    #[test]
    fn the_four_counts_are_read_strictly() {
        let w = Writes {
            label: 4,
            comment: 0,
            edit: 10,
            other: 1,
        };
        assert_eq!("4,0,10,1".parse(), Ok(w));
        assert_eq!(w.to_string().parse(), Ok(w));
        for bad in [
            "",
            "1",
            "1,2,3",
            "1,2,3,4,5",
            "1,,3,4",
            "1,2,3,-4",
            "01,2,3,4",
        ] {
            assert_eq!(bad.parse::<Writes>(), Err(()), "{bad}");
        }
    }
}
