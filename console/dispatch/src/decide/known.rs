//! What one poll knows of an issue, for a step that ends something. An
//! issue is read open or closed this poll, unread, or missing: in no list
//! and not read by itself. "Not in the list" is never "closed".

/// An issue read open this poll, by the queue's page or by its own read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadOpen {
    issue: u64,
    /// When the question mark last came off it, where its own history,
    /// read this poll, says that was the newest change of that mark.
    question_off: Option<String>,
}

/// An issue its own read answered closed this poll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadClosed {
    issue: u64,
    /// The marks the one read saw on it. The clear of a parked issue rests
    /// on these alone: the poll asks the site no second read for them.
    marks: Vec<String>,
}

impl ReadOpen {
    pub fn issue(&self) -> u64 {
        self.issue
    }

    /// When the question mark came off, as the issue's history read this
    /// poll says: None when it did not say so.
    pub fn question_off(&self) -> Option<&str> {
        self.question_off.as_deref()
    }
}

impl ReadClosed {
    pub fn issue(&self) -> u64 {
        self.issue
    }

    /// True when the named mark stood on the issue at that one read.
    pub fn has_mark(&self, name: &str) -> bool {
        self.marks.iter().any(|m| m == name)
    }
}

/// What this poll knows of one issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Known {
    Open(ReadOpen),
    Closed(ReadClosed),
    /// In no list, and no read of it was made this poll.
    Missing,
    /// The queue named it and could not give it, or its own read failed:
    /// the line says why.
    Unread(String),
}

/// A pull request of the bot's that ended, merged or closed, as the whole
/// list of this poll gave it: a list the code host could not give whole
/// gives none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadChange {
    merged: bool,
    url: String,
}

/// The pull request the list gave in `state` (`MERGED` or `CLOSED`) at
/// `url`, as one that ended; any other state is none.
pub(crate) fn change_ended(state: &str, url: &str) -> Option<ReadChange> {
    let merged = match state {
        "MERGED" => true,
        "CLOSED" => false,
        _ => return None,
    };
    Some(ReadChange {
        merged,
        url: url.to_string(),
    })
}

/// Why an ending action is due, from what this poll read. Only a read
/// makes one, so an action that takes one cannot be built on an absence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The issue's own read answered closed.
    IssueClosed(ReadClosed),
    /// The bot's pull request for it ended.
    ChangeEnded(ReadChange),
    /// The issue was read open this poll, and nothing it left has been
    /// used for `days` days.
    Aged { read: ReadOpen, days: u64 },
    /// The issue was read open this poll, and its history says the
    /// question mark came off at `at` and did not go on again.
    QuestionOff { read: ReadOpen, at: String },
}

impl Reason {
    /// The word the action and the cycle's note say: `closed`, `merged`,
    /// `pr-closed`, `aged` or `question-off`.
    pub fn word(&self) -> &'static str {
        match self {
            Reason::IssueClosed(_) => "closed",
            Reason::ChangeEnded(c) if c.merged => "merged",
            Reason::ChangeEnded(_) => "pr-closed",
            Reason::Aged { .. } => "aged",
            Reason::QuestionOff { .. } => "question-off",
        }
    }

    /// The issue the read was of, for a read of an issue.
    pub fn issue(&self) -> Option<u64> {
        match self {
            Reason::IssueClosed(r) => Some(r.issue),
            Reason::Aged { read, .. } | Reason::QuestionOff { read, .. } => Some(read.issue),
            Reason::ChangeEnded(_) => None,
        }
    }

    /// The pull request's address, for an ended one.
    pub fn url(&self) -> Option<&str> {
        match self {
            Reason::ChangeEnded(c) => Some(&c.url),
            _ => None,
        }
    }

    /// When the mark came off, for a question taken off.
    pub fn at(&self) -> Option<&str> {
        match self {
            Reason::QuestionOff { at, .. } => Some(at),
            _ => None,
        }
    }

    /// The days unused, for an aged one.
    pub fn days(&self) -> Option<u64> {
        match self {
            Reason::Aged { days, .. } => Some(*days),
            _ => None,
        }
    }
}

/// The word the snapshot writes for an answer, `open` or `closed`, as
/// known of issue `n`. Any other word is no answer.
#[cfg(test)]
pub(crate) fn read(n: u64, word: &str) -> Option<Known> {
    read_entry(n, word, None, &[])
}

/// `read`, for a closed issue: the marks its one read saw on it.
#[cfg(test)]
pub(crate) fn read_closed(n: u64, marks: &[&str]) -> Option<Known> {
    read_entry(
        n,
        "closed",
        None,
        &marks.iter().map(|m| m.to_string()).collect::<Vec<String>>(),
    )
}

/// `read`, with when the question mark came off an open issue, as its
/// history read this poll says, and the marks its read saw on a closed one.
/// A time on any other word is no answer.
pub(crate) fn read_entry(
    n: u64,
    word: &str,
    question_off: Option<&str>,
    marks: &[String],
) -> Option<Known> {
    match (word, question_off) {
        ("open", off) => Some(Known::Open(ReadOpen {
            issue: n,
            question_off: off.map(str::to_string),
        })),
        ("closed", None) => Some(Known::Closed(ReadClosed {
            issue: n,
            marks: marks.to_vec(),
        })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_read_carries_the_marks_it_saw() {
        let k = read_closed(9, &["tehas:running"]).unwrap();
        match k {
            Known::Closed(r) => {
                assert!(r.has_mark("tehas:running"));
                assert!(!r.has_mark("tehas:ready"));
            }
            other => panic!("not the closed word: {other:?}"),
        }
    }

    #[test]
    fn only_the_two_words_of_a_read_are_an_answer() {
        assert_eq!(
            read(4, "open"),
            Some(Known::Open(ReadOpen {
                issue: 4,
                question_off: None
            }))
        );
        assert_eq!(
            read(4, "closed"),
            Some(Known::Closed(ReadClosed {
                issue: 4,
                marks: vec![],
            }))
        );
        assert_eq!(read(4, "CLOSED"), None);
        assert_eq!(read(4, ""), None);
    }
}
