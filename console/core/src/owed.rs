//! The notes a cycle's report sent and got no answer for, and could not wait
//! for: each with its whole text, for the journal keeps only its sum
//! (tehas-app/tehas-factory#5844). The report writes them, the poll looks for
//! each and sends one that is not there again after the site's settle time.
//!
//! The file is `state/cycles/<issue>.owed.json`, for its owner alone: a JSON
//! list of the notes of one cycle.

use crate::cycle_notes::Note;
use crate::home::Home;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use tehas_ports::Write;

/// One note whose answer was lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owed {
    /// The cycle that wrote it.
    pub attempt: u64,
    /// When that cycle started, as the store has it. None where the record
    /// was not read, and in a note of 2.3.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<i64>,
    /// The note, a `TicketNote` or a `CommentChange`.
    pub note: Write,
    /// When it was first sent.
    pub since: i64,
    /// When the time of its last call ended.
    pub ended: i64,
    /// The words of the choices of a park's question; None for a note that
    /// asks nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offers: Option<String>,
    /// What is known of its last send, kept before that send's row closes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known: Option<Known>,
    /// Since when each poll was refused it, or read whole and could not tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried_since: Option<i64>,
}

impl Owed {
    /// Whether another cycle than the one on record, which has the same number
    /// and started at `started`, wrote this note: the numbers of an issue come
    /// again once an older store is put back.
    ///
    /// The start tells it whatever a clock did. A note that names none has
    /// its own time alone, and a clock put back while its cycle ran gives a
    /// true note a time before the start. A clock is not put back by more
    /// than [`PUT_BACK`] then, so up to that the note is kept: an old one is
    /// said once too often rather than a true one lost.
    pub fn of_another(&self, started: i64) -> bool {
        match self.started {
            Some(own) => own != started,
            None => started.saturating_sub(self.since) > PUT_BACK,
        }
    }
}

/// How the last send of a note ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// The journal's row it was read from; 0 for an answer of the site.
    pub row: u64,
    pub made: bool,
    /// The id of its comment; empty where it is not known.
    #[serde(default)]
    pub id: String,
    /// A person said so.
    #[serde(default)]
    pub person: bool,
}

/// How long a note is tried that the site refuses, or that no read can tell
/// of: a day, in seconds.
pub const TRIED: i64 = 86_400;

/// The most a clock is taken to be put back while a cycle runs, in seconds.
const PUT_BACK: i64 = 86_400;

pub fn path(home: &Path, issue: u64) -> PathBuf {
    Home::new(home).cycle_note(issue, Note::Owed)
}

/// The notes owed on `issue`: none where there is no file. Err for a file
/// that does not read.
pub fn read(home: &Path, issue: u64) -> Result<Vec<Owed>, String> {
    let p = path(home, issue);
    let bad = |why: String| format!("{}: {why}", p.display());
    match fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Err(bad("not a plain file".into())),
        Err(_) => return Ok(Vec::new()),
    }
    let text = fs::read_to_string(&p).map_err(|e| bad(e.to_string()))?;
    serde_json::from_str(&text).map_err(|_| bad("not a list of notes".into()))
}

/// The issues with notes owed, in order.
pub fn issues(home: &Path) -> Vec<u64> {
    let mut all: Vec<u64> = fs::read_dir(Home::new(home).cycles_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".owed.json")?.parse().ok()
        })
        .collect();
    all.sort_unstable();
    all
}

/// Keeps `notes` as those owed on `issue`; none removes the file.
pub fn keep(home: &Path, issue: u64, notes: &[Owed]) -> Result<(), String> {
    let p = path(home, issue);
    let new = p.with_extension("json.new");
    let gone = |p: &Path| match fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove {}: {e}", p.display()))
        }
        _ => Ok(()),
    };
    if notes.is_empty() {
        return gone(&p);
    }
    gone(&new)?;
    let written = serde_json::to_string(notes)
        .map_err(std::io::Error::other)
        .and_then(|text| {
            let mut opts = fs::OpenOptions::new();
            let mut f = opts.write(true).create_new(true).mode(0o600).open(&new)?;
            f.write_all(text.as_bytes())?;
            fs::rename(&new, &p)
        });
    written.map_err(|e| {
        let _ = fs::remove_file(&new);
        format!("cannot write {}: {e}", p.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::os::unix::fs::PermissionsExt;

    /// A note names its cycle by its start, whatever a clock did since. One of
    /// 2.3.0 has its own time alone: it is another's only more than a day
    /// before the start.
    #[test]
    fn a_note_is_of_the_cycle_whose_start_it_names() {
        let of = |started: Option<i64>, since: i64| {
            let mut v = serde_json::json!({"attempt": 2, "note": Write::Prepare,
                "since": since, "ended": since});
            if let Some(at) = started {
                v["started"] = at.into();
            }
            serde_json::from_value::<Owed>(v).unwrap()
        };
        for since in [0, 999_999, 1_000_000, 1_000_001] {
            assert!(!of(Some(1_000_000), since).of_another(1_000_000), "{since}");
            assert!(of(Some(999_999), since).of_another(1_000_000), "{since}");
        }
        for (before, another) in [(-5, false), (0, false), (86_400, false), (86_401, true)] {
            let note = of(None, 1_000_000 - before);
            assert_eq!(note.of_another(1_000_000), another, "{before}");
        }
    }

    #[test]
    fn owed_notes_come_back_whole_and_are_their_owners_alone() {
        let d = TestDir::new("owed");
        fs::create_dir_all(Home::new(d.path()).cycles_dir()).unwrap();
        assert_eq!(read(d.path(), 7), Ok(vec![]));
        let one = Owed {
            attempt: 2,
            started: Some(5),
            note: Write::TicketNote {
                ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
                body: tehas_ports::Body::Text("The cycle stopped.".into()),
                markers: vec![],
            },
            since: 10,
            ended: 20,
            offers: Some("retry,leave".into()),
            known: None,
            tried_since: None,
        };
        keep(d.path(), 7, std::slice::from_ref(&one)).unwrap();
        assert_eq!(read(d.path(), 7), Ok(vec![one]));
        assert_eq!(issues(d.path()), [7]);
        let mode = fs::metadata(path(d.path(), 7)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600);
        fs::write(path(d.path(), 7), "{").unwrap();
        assert!(read(d.path(), 7).is_err());
        keep(d.path(), 7, &[]).unwrap();
        assert_eq!(issues(d.path()), [0; 0]);
    }
}
