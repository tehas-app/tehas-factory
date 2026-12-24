//! A merge a container asks for, `merge` or `merge-as`, with a row of the
//! factory's journal around it. This crate holds no store: the journal
//! stands behind [`Merges`], which the program that runs the supervisor
//! fills, and an edge given none sends no merge.
//!
//! The line between a merge not sent and one that may be made is drawn here
//! and nowhere else ([`Sending`]). Until the journal calls the send it was
//! given, every failure is a merge not sent. From there the site's own
//! answer, kept beside the journal, is what the container is told, whatever
//! becomes of the row.

use std::time::{Duration, Instant};

use tehas_adapter_api::caller::{End, GRACE};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::decode;
use tehas_core::journal::settle::CALL_WHOLE;
use tehas_ports::{
    Branch, ChangeNo, CommitId, Got, MergeHow, Outcome, Passing, Receipt, Sent, Unread, Write,
};

use crate::rules::{ANSWER_BY, LEAST};
use crate::wire::Cause;

/// The seconds a merge's send may take, its connection and the project's pin
/// among them, a call's grace too: the poll takes a call for ended
/// [`CALL_WHOLE`] after its attempt, so the send ends before that.
pub const SEND: i64 = 50;

/// The seconds kept after the send for the journal's settle, so that a store
/// that hangs there holds the site's answer up no longer than the
/// container waits for it.
pub const SETTLE: i64 = 10;

/// The seconds the journal's attempt may take: the row's time is taken
/// inside it, and [`SEND`] is counted from its end.
pub const ATTEMPT: i64 = 8;

// What is left of a write once its row stands holds the send and the
// settle, and a row's call has ended when the poll takes it for ended.
const _: () = assert!(SEND + SETTLE <= LEAST);
const _: () = assert!(ATTEMPT + SEND <= CALL_WHOLE);
// The container's client waits 120 seconds.
const _: () = assert!(LEAST < ANSWER_BY && ANSWER_BY < 120);

/// The journal a container's merges go through.
pub trait Merges: Send + Sync {
    /// Records `write`, by `by` at the latest, then calls `send`, once, and
    /// settles the row by what it answers, within [`SETTLE`] of that. It
    /// calls `send` for nothing it did not record, and for no merge of a
    /// change that has another whose end is not known.
    fn merge(&self, write: &Write, by: Instant, send: Sending<'_>) -> Kept;
}

/// The one send of a merge.
pub type Sending<'a> = Box<dyn FnOnce() -> Got<Receipt> + 'a>;

/// What the journal did with a merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// It called the send.
    Asked,
    /// It did not: an earlier merge of the change may still land, or is made.
    Held,
    /// It did not: the row could not be recorded, or the open rows not read.
    Unrecorded,
}

impl Kept {
    /// What the container is told where nothing was sent. An earlier merge
    /// whose end is not known is `maybe`: of the change it is true, and
    /// `not sent` would read as nothing merged.
    pub fn refused(self) -> (Outcome, Cause) {
        let unavailable = |sent| Outcome::Unavailable {
            why: Passing::Timeout,
            sent,
        };
        match self {
            Kept::Held => (unavailable(Sent::Maybe), Cause::EarlierMerge),
            Kept::Asked | Kept::Unrecorded => (unavailable(Sent::No), Cause::NotRecorded),
        }
    }
}

/// Whether `method` of `port` merges a change.
pub fn is_merge(port: Port, method: &str) -> bool {
    port == Port::CodeHostWrites && matches!(method, "merge" | "merge-as")
}

/// The merge `method` asks with `args`, as its row keeps it.
pub fn write_of(method: &str, args: &Item) -> Option<Write> {
    if method == "merge" {
        let (no, head, how) = decode(args).ok()?;
        return Some(Write::Merge { no, head, how });
    }
    let (no, head, base, how, subject, drop_head): (
        ChangeNo,
        CommitId,
        Branch,
        MergeHow,
        Option<String>,
        bool,
    ) = decode(args).ok()?;
    Some(Write::MergeAs {
        no,
        head,
        base,
        how,
        subject,
        drop_head,
    })
}

/// What the row settles by: the call's end `got`, or, where no frame of the
/// merge was written (`rode`), that it was not sent.
pub fn receipt(method: &str, got: &Result<End, Outcome>, rode: bool) -> Got<Receipt> {
    if !rode {
        return Err(Outcome::Unavailable {
            why: Passing::Broken,
            sent: Sent::No,
        });
    }
    let malformed = |_| Outcome::Unread(Unread::Malformed);
    match got {
        Ok(End::Answer(item)) if method == "merge" => decode::<Got<()>>(item)
            .map_err(malformed)?
            .map(|()| Receipt::Done),
        Ok(End::Answer(item)) => decode::<Got<Option<Branch>>>(item)
            .map_err(malformed)?
            .map(Receipt::Merged),
        Ok(End::Outcome(outcome, _)) | Err(outcome) => Err(outcome.clone()),
    }
}

/// When the row of a write whose calls end at `until` must stand.
pub fn record_by(until: i64, now: i64) -> Instant {
    let left = until.saturating_sub(LEAST).saturating_sub(now);
    Instant::now() + Duration::from_secs(u64::try_from(left).unwrap_or(0))
}

/// The deadline of a send that begins at `now`: a call is waited for its
/// grace longer.
pub fn send_by(now: i64) -> i64 {
    now.saturating_add(SEND - GRACE.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of a merge fit in the time of a write, and one that
    /// begins with the least time a write may have has none for its row.
    #[test]
    fn the_parts_of_a_merge_fit_in_the_time_of_a_write() {
        let (until, now) = (1000 + ANSWER_BY, 1000);
        let record = record_by(until, now).saturating_duration_since(Instant::now());
        let record = i64::try_from(record.as_secs()).unwrap() + 1;
        assert!(record + SEND + SETTLE <= ANSWER_BY, "{record}");
        assert!(record >= 40, "{record}: no time for the journal");
        let grace = i64::try_from(GRACE.as_secs()).unwrap();
        assert_eq!(send_by(now) + grace, now + SEND);
        // Begun as late as a write may be, its row has no time left.
        assert!(record_by(now + LEAST, now) <= Instant::now());
    }
}
