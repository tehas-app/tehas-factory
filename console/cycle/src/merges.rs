//! The factory's journal around a merge a container asks through forge.sock
//! ([`tehas_forge_supervise::merges`]): `Journal::send`, the one path of
//! every journaled write, on the state store of the host. Each store call is
//! ended in time, so a store that hangs costs a merge its row before the
//! send, which is then not made, and after the send nothing but the settle,
//! which the poll makes from a read.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tehas_core::call::{store_failed, store_try};
use tehas_core::journal::{Journal, Journaled};
use tehas_forge_supervise::merges::{Kept, Merges, Sending, ATTEMPT, SETTLE};
use tehas_ports::{Blobs, ChangeNo, Got, NoBlobs, Outcome, Passing, Receipt, Sent, Write, Writes};

use crate::host::{store_value, STORE_BOUND, STORE_GRACE};

/// Who asked for a merge, as its row says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    /// The cycle of an issue: the poll leaves its rows while its lock is
    /// held.
    Cycle { issue: u64, attempt: u64 },
    /// A dev session on this person's own login. No lock is held for it, so
    /// the poll reads its rows from the end of their call on.
    Person(String),
}

/// The look right before a cycle's merge: Ok where nothing holds its work, else
/// why the merge is not made, in plain words. It ends by the time it is given.
pub type Look = Arc<dyn Fn(ChangeNo, Instant) -> Result<(), String> + Send + Sync>;

/// How long a look stands: a merge the journal brings to its send later than
/// this after it is not made. The journal's attempt fits in it.
const STANDS: Duration = Duration::from_secs(ATTEMPT as u64 + 2);

/// The journal of the host at `home` for the merges of one session.
struct Rows {
    said: &'static str,
    home: PathBuf,
    repo: String,
    by: By,
    look: Option<Look>,
    /// The poll's row the session's rows name, and whether it had none.
    poll: Mutex<(i64, bool)>,
}

/// The journal of `home` for the merges `by` asks on `repo`, its lines said
/// as the program `said`. None where the project is not named: its rows
/// would be nobody's, and no merge is sent. A cycle's merge is sent only after
/// `look` found no hold, so a cycle given none merges nothing; a person's is
/// that person's own act.
pub fn journal(
    said: &'static str,
    home: &Path,
    repo: &str,
    by: By,
    look: Option<Look>,
) -> Option<Arc<dyn Merges>> {
    if repo.is_empty() {
        return None;
    }
    Some(Arc::new(Rows {
        said,
        home: home.to_path_buf(),
        repo: repo.to_string(),
        by,
        look,
        poll: Mutex::new((0, false)),
    }))
}

/// The time a merge's store calls end by: moved on once it was sent.
struct Clock {
    by: Cell<Instant>,
    /// When the attempt's calls end, from its first on.
    attempt: Cell<Option<Instant>>,
}

impl Clock {
    /// The time the call of `verb` ends by.
    fn of(&self, verb: &str) -> Instant {
        if verb != "journal-attempt" {
            return self.by.get();
        }
        let own = self.attempt.get().unwrap_or_else(|| after(ATTEMPT));
        self.attempt.set(Some(own));
        own.min(self.by.get())
    }
}

fn after(seconds: i64) -> Instant {
    Instant::now() + Duration::from_secs(u64::try_from(seconds).unwrap_or(0))
}

/// The one send of a merge as the journal's writes.
struct Once<'a> {
    send: Option<Sending<'a>>,
    clock: &'a Clock,
    /// When the look before it ended, for a cycle's merge.
    looked: Option<Instant>,
}

impl Writes for Once<'_> {
    fn send(&mut self, _: &Write, _: &dyn Blobs) -> Got<Receipt> {
        let stale = self.looked.is_some_and(|at| at.elapsed() > STANDS);
        let Some(send) = self.send.take().filter(|_| !stale) else {
            return Err(Outcome::Unavailable {
                why: Passing::Broken,
                sent: Sent::No,
            });
        };
        let got = send();
        self.clock.by.set(after(SETTLE));
        got
    }

    /// The supervisor holds a read-only instance's writes before the
    /// journal.
    fn read_only(&self) -> bool {
        false
    }
}

/// How long after a busy store it is asked again.
const AGAIN: Duration = Duration::from_secs(1);

impl Merges for Rows {
    fn merge(&self, write: &Write, by: Instant, send: Sending<'_>) -> Kept {
        let say = |why: &str| eprintln!("{}: {} was not sent: {why}", self.said, named(write));
        // One merge of the session at a time: one that finds another under
        // way, of whichever pull request, is refused at once.
        let Ok(mut poll) = self.poll.try_lock() else {
            say("another merge of this session is under way");
            return Kept::Unrecorded;
        };
        // The last thing before the row and the send, on the host: every merge
        // a cycle's container can ask of it comes through here.
        let looked = match &self.by {
            By::Person(_) => None,
            By::Cycle { .. } => {
                let held = match (&self.look, change_of(write)) {
                    (Some(look), Some(no)) => look(no, by),
                    _ => Err("whether a hold stands could not be read".to_string()),
                };
                if let Err(why) = held {
                    say(&format!("{why}; the pull request stays open for a person"));
                    return Kept::OnHold;
                }
                Some(Instant::now())
            }
        };
        let (poll_at, row_not_begun) = &mut *poll;
        let clock = Clock {
            by: Cell::new(by),
            attempt: Cell::new(None),
        };
        // A store call has ended by its time, or is not made: one cut short
        // takes its grace too, and the wait for the next try, which finds no
        // time.
        let mut store = |args: &[&str]| {
            let by = clock.of(args.first().copied().unwrap_or_default());
            store_try(3, AGAIN, || {
                let left = by.saturating_duration_since(Instant::now());
                let bound = left.saturating_sub(STORE_GRACE + AGAIN).min(STORE_BOUND);
                if bound.is_zero() {
                    return Err(store_failed(78, "late", "store: late: no time was left"));
                }
                store_value(&self.home, args, bound)
            })
        };
        let (cycle, person) = match &self.by {
            By::Cycle { issue, attempt } => (Some((*issue, *attempt)), None),
            By::Person(login) => (None, Some(login.as_str())),
        };
        let mut journal = Journal {
            repo: &self.repo,
            before: tehas_core::time::now(),
            poll_at,
            row_not_begun,
            cycle,
            person,
        };
        let mut once = Once {
            send: Some(send),
            clock: &clock,
            looked,
        };
        match journal.send(&mut store, write, &mut once, &NoBlobs) {
            Journaled::Answered(_) | Journaled::Unknown { .. } => Kept::Asked,
            Journaled::AnsweredUnrecorded(_) => {
                eprintln!(
                    "{}: {} was made and its row could not be closed: a poll closes it",
                    self.said,
                    named(write)
                );
                Kept::Asked
            }
            Journaled::Held(hold) => {
                say(&format!(
                    "an earlier one may still land, or is made (action {} of the journal); a poll settles it by a read",
                    hold.row
                ));
                Kept::Held
            }
            Journaled::Unrecorded => {
                say("the journal could not record it");
                Kept::Unrecorded
            }
        }
    }
}

/// The change a merge is of.
fn change_of(write: &Write) -> Option<ChangeNo> {
    match write {
        Write::Merge { no, .. } | Write::MergeAs { no, .. } => Some(*no),
        _ => None,
    }
}

/// The merge as a line names it.
fn named(write: &Write) -> String {
    match change_of(write) {
        Some(no) => format!("a container's merge of #{}", no.get()),
        None => format!("a container's {:?}", write.kind()),
    }
}
