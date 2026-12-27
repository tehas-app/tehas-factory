//! The settle rules of a row left unknown (the ports spec, "How a row left
//! unknown is settled", Decided 28): whether a write the site may have taken
//! is there, from the read its kind names. [`read`] makes that read through
//! the ports and hands it to the kind's rule; the rules themselves are pure,
//! so the poll's settle and the cycle's give the same answer. None: the rule
//! cannot tell from this read, because the row is of another kind or its
//! body's sum cannot be had. A read that failed is never given to a rule:
//! the row stays unknown. What a whole read cannot settle is an answer of its
//! own ([`Found::for_person`]).
//!
//! What a read did not find settles a row only after the site's settle time
//! ([`Settles`], tehas-app/tehas-factory#5844): before that the write may
//! still land, or be there and not in the read. So does a state or a text a
//! read did find: a person may have set the same by hand.
//!
//! The kinds a cycle's report sends are here. The poll's other kinds join
//! them at T4.7.

use super::{sha256, undoable, Found, Handles};
use serde_json::json;
use tehas_ports::{
    AccountKind, At, Body, ChangeDigest, ChangeNo, ChangeState, Comment, Depth, TicketState, Write,
};
use tehas_ports::{
    Bound, Got, Marker, MarkerEdit, Outcome, Passing, Ref, Revision, Ticket, TicketKey, Window,
};

/// A comment made this long before the row still counts: the host's clock
/// and the site's may be this far apart, and a write the site took is not
/// sent again for it.
const SKEW: i64 = 60;

/// The most a call still runs, in seconds, once its caller lost the answer
/// by anything but a time-out: the host ends every served call after this
/// (`SERVED_CALL_CAP` of the adapter's caller).
const CALL_LEFT: i64 = 29;

/// The most a call takes from its attempt, in seconds, for a row whose
/// sender died before it could say when the call ended.
pub const CALL_WHOLE: i64 = 60;

/// When the time of a call ends whose `answer` was lost at `now`: a time-out
/// is that end, any other loss leaves the request its whole time.
pub fn ended(answer: &Outcome, now: i64) -> i64 {
    match answer {
        Outcome::Unavailable {
            why: Passing::Timeout,
            ..
        } => now,
        _ => now.saturating_add(CALL_LEFT),
    }
}

/// `ended` as the row keeps it while its end is unknown.
pub(super) fn evidence(ended: i64) -> String {
    json!({ "ended": ended }).to_string()
}

/// When the call of a row attempted at `attempted` ended: as its sender
/// `said` (`evidence.ended` of the row in `journal-open`), else its attempt
/// and the most a call takes.
pub fn ended_of(attempted: i64, said: Option<i64>) -> i64 {
    match said {
        Some(ended) => ended.max(attempted),
        None => attempted.saturating_add(CALL_WHOLE),
    }
}

/// When a read can say that a lost write was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settles {
    /// The end of the settle time.
    end: i64,
}

/// What a read tells of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// It settles the row.
    Settled(Found),
    /// It began too early to settle it: the row stays open and nothing is
    /// sent on it. What it found, for a caller that goes on.
    Early(Found),
}

impl Settles {
    /// For a write whose call ended at `ended`, on a site whose settle time
    /// is `settle` seconds.
    pub fn of(ended: i64, settle: u64) -> Settles {
        let settle = i64::try_from(settle).unwrap_or(i64::MAX);
        Settles {
            end: ended.saturating_add(settle),
        }
    }

    /// The first second a read may begin in and settle the row whatever it
    /// finds: the clocks are whole seconds, so the end's own is too early.
    pub fn from(self) -> i64 {
        self.end.saturating_add(1)
    }

    /// What `found` tells of `write`, by a whole read that began at `began`. A
    /// write that is there settles its row at once, unless it was sent
    /// `twice`, for the read may see one of the two while the other is still
    /// under way, or another write can undo it ([`undoable`]): somebody else
    /// may have made what the read shows, and the row's own write still land.
    /// A settled row says that the state is there, not who set it.
    pub fn told(self, write: &Write, found: Found, began: i64, twice: bool) -> Told {
        let there = matches!(found, Found::Landed | Found::Closed { .. });
        if (there && !twice && !undoable(write)) || began >= self.from() {
            Told::Settled(found)
        } else {
            Told::Early(found)
        }
    }
}

fn found(there: bool) -> Found {
    if there {
        Found::Landed
    } else {
        Found::NotSent
    }
}

/// `Mark`, `Unmark`, `MarkChange` and `UnmarkChange`: the mark is on, or off,
/// among `marks`, the marks of the row's ticket or change as read now.
pub fn by_marks(row: &Write, marks: &[tehas_ports::Mark]) -> Option<Found> {
    let (mark, on) = match row {
        Write::Mark { mark, .. } | Write::MarkChange { mark, .. } => (mark, true),
        Write::Unmark { mark, .. } | Write::UnmarkChange { mark, .. } => (mark, false),
        _ => return None,
    };
    Some(found(marks.contains(mark) == on))
}

/// `Merge` and `MergeAs`: the row's change as read now, `change`, is merged at
/// the row's head, and into the row's base where it names one: a `Merge` names
/// none, so any base is the one it asks for. Whose merge it was is not asked:
/// merged there is what the write asks for. Merged at that head into another
/// branch it may be the row's own merge, made as somebody changed the base:
/// the write stays maybe and is never sent again. Open, closed unmerged or
/// merged at another head, it is not the merge the row asks for, and the
/// caller decides afresh from the same read. A branch the site named is not in
/// the row; the caller that wants it reads the branch.
pub fn by_merge(row: &Write, change: &ChangeDigest) -> Option<Found> {
    let (no, head, base) = match row {
        Write::Merge { no, head, .. } => (no, head, None),
        Write::MergeAs { no, head, base, .. } => (no, head, Some(base)),
        _ => return None,
    };
    if change.no != *no {
        return None;
    }
    let merged = matches!(change.state, ChangeState::Merged { .. });
    if !merged || change.head_commit != *head {
        return Some(Found::NotSent);
    }
    Some(match base.is_none_or(|base| change.base == *base) {
        true => Found::Landed,
        false => Found::Elsewhere,
    })
}

/// `SetDraft`: the row's change as read now, `change`, is a draft, or ready,
/// as the row asks.
pub fn by_draft(row: &Write, change: &ChangeDigest) -> Option<Found> {
    match row {
        Write::SetDraft { no, draft } if change.no == *no => Some(found(change.draft == *draft)),
        _ => None,
    }
}

/// `TicketNote` and `CommentChange`: a comment made at or after `at`, the
/// row's time, whose body (without markers) has the row's sum and whose
/// markers are the row's. `comments` are those of the row's ticket or change
/// as read now. One such comment of the factory's own account (`Ours`) is
/// the row's: landed. One by an account that could be ours but is not
/// vouched for as ours (a bot, an account the site does not type, or none),
/// as a site answers while it is not told the factory's id, cannot tell:
/// `Unvouched`, so the write stays maybe and is never sent again. NotSent only when
/// no comment matches, or only a person's does: a person's copy is not our
/// post.
pub fn by_comments(row: &Write, comments: &[Comment], at: At) -> Option<Found> {
    let (body, markers) = match row {
        Write::TicketNote { body, markers, .. } | Write::CommentChange { body, markers, .. } => {
            (body, markers)
        }
        _ => return None,
    };
    let (sum, len) = sum_of(body)?;
    let from = at.secs().saturating_sub(SKEW);
    let matching: Vec<&Comment> = comments
        .iter()
        .filter(|c| {
            c.created.secs() >= from
                && c.body.len() as u64 == len
                && sha256(&c.body) == sum
                && c.markers == *markers
        })
        .collect();
    let kind = |c: &&Comment| c.author.as_ref().map(|a| a.kind);
    if matching.iter().any(|c| kind(c) == Some(AccountKind::Ours)) {
        return Some(Found::Landed);
    }
    if matching
        .iter()
        .any(|c| kind(c) != Some(AccountKind::Person))
    {
        return Some(Found::Unvouched);
    }
    Some(Found::NotSent)
}

/// An edit whose item reads as what was `sent`, or not, now at `revision`: it
/// was sent at `since`. Neither there nor at that revision, somebody changed
/// the item, and the edit is not sent again over them.
fn edited(sent: bool, revision: &Revision, since: &Revision) -> Found {
    if sent {
        Found::Landed
    } else if revision == since {
        Found::NotSent
    } else {
        Found::Changed
    }
}

/// Whether `body` is the text a row keeps. None when its sum cannot be had.
fn same_text(body: &Body, text: &str) -> Option<bool> {
    let (sum, len) = sum_of(body)?;
    Some(text.len() as u64 == len && sha256(text) == sum)
}

/// Whether `markers` are as `edit` leaves them.
fn markers_kept(edit: &MarkerEdit, markers: &[Marker]) -> bool {
    let set = |m: &Marker| edit.set.contains(m);
    edit.set.iter().all(|m| markers.contains(m))
        && !markers
            .iter()
            .any(|m| !set(m) && edit.drop.contains(&(m.kind(), m.key())))
}

/// `EditTicket` and `Assign`, by the row's ticket as read now with its whole
/// text. No write takes an assignee off, so one who is not there was not put
/// there, or was taken off by a person.
pub fn by_ticket(row: &Write, now: &Ticket) -> Option<Found> {
    match row {
        Write::EditTicket {
            title,
            text,
            markers,
            since,
            ..
        } => {
            let titled = title.as_ref().is_none_or(|t| *t == now.digest.title);
            let written = match text {
                Some(body) => same_text(body, &now.text)?,
                None => true,
            };
            let sent = titled && written && markers_kept(markers, &now.markers);
            Some(edited(sent, &now.digest.revision, since))
        }
        Write::Assign { who, .. } => Some(found(
            now.assignees.iter().any(|a| a.id.as_ref() == Some(who)),
        )),
        _ => None,
    }
}

/// `EditComment`, by the row's comment as read now.
pub fn by_edited_comment(row: &Write, now: &Comment) -> Option<Found> {
    let Write::EditComment {
        id,
        body,
        markers,
        since,
    } = row
    else {
        return None;
    };
    if now.id != *id {
        return None;
    }
    let sent = same_text(body, &now.body)? && markers_kept(markers, &now.markers);
    Some(edited(sent, &now.revision, since))
}

/// The id of the comment among `comments` that is `row`'s by
/// [`by_comments`]: Some(None) when none is, None when the rule cannot tell.
pub fn landed_id(row: &Write, comments: &[Comment], at: At) -> Option<Option<String>> {
    if by_comments(row, comments, at)?.for_person().is_some() {
        return None;
    }
    Some(
        comments
            .iter()
            .find(|c| by_comments(row, std::slice::from_ref(c), at) == Some(Found::Landed))
            .map(|c| c.id.as_str().to_string()),
    )
}

/// The notes of `ticket` as the rules read them: where a ticket is its own
/// blueprint, its blueprint's comments. None when the read failed.
pub fn notes(ticket: &TicketKey, h: &mut Handles, bound: Bound) -> Option<Vec<Comment>> {
    notes_of(ticket, h, bound).ok()
}

fn notes_of(ticket: &TicketKey, h: &mut Handles, bound: Bound) -> Got<Vec<Comment>> {
    Ok(match ticket.same_item() {
        Some(no) => h.blueprints.comments(no, bound)?.items().to_vec(),
        None => {
            let last = std::num::NonZeroU32::new(100).expect("100 is no zero");
            h.tickets.notes(ticket, Window::Last(last))?.items
        }
    })
}

/// The digest of change `no` as read now. Its digest alone: the whole
/// change answers Cut past its bound of files or comments, and its row
/// would never settle.
fn digest(no: ChangeNo, h: &mut Handles, bound: Bound) -> Got<ChangeDigest> {
    let filter = tehas_ports::ChangeFilter {
        states: tehas_ports::ChangeStates::All,
        numbers: vec![no],
        ..Default::default()
    };
    let changes = h.code_host.changes(&filter, bound)?;
    let one = changes.into_items().into_iter().find(|d| d.no == no);
    one.ok_or(Outcome::NotFound)
}

/// The one answer of a batch read of one item.
fn only<K, T>(mut answers: Vec<(K, Got<T>)>) -> Got<T> {
    let none = Err(Outcome::Unread(tehas_ports::Unread::Inconsistent));
    answers.pop().map_or(none, |(_, answer)| answer)
}

/// Whether `write` is there, read through `h` by the rule of its kind,
/// counting what was made at or after `since` (less the rule's slack).
/// `bound`: how many comments a read of a blueprint or change takes. None
/// when the read failed; what no read can settle is
/// [`Found::for_person`].
pub fn read(write: &Write, h: &mut Handles, since: At, bound: Bound) -> Option<Found> {
    match look(write, h, since, bound) {
        Ok(found) => found,
        Err(Outcome::NotFound) => Some(Found::Gone),
        // Its comments past the bound: no later read takes them all either.
        Err(Outcome::Unread(tehas_ports::Unread::Cut))
            if matches!(
                write,
                Write::TicketNote { .. } | Write::CommentChange { .. }
            ) =>
        {
            Some(Found::Crowded)
        }
        Err(_) => None,
    }
}

fn look(write: &Write, h: &mut Handles, since: At, bound: Bound) -> Got<Option<Found>> {
    Ok(match write {
        Write::Mark { ticket, .. } | Write::Unmark { ticket, .. } => {
            let now = only(h.tickets.several(std::slice::from_ref(ticket)))?;
            by_marks(write, &now.marks)
        }
        Write::Close { ticket, .. } => {
            // Closed is the state this write asks for; whose hand moved it
            // is not asked, as the mark rules ask it neither. Open now: not
            // sent, or sent and opened again since, and the row is no more
            // ours to call landed than a mark put back by hand. One read
            // carries the state, the site's time of the close and its
            // reason: the raiser of `ticket.closed` keys on all three.
            let t = h.tickets.ticket(ticket, Depth::Cut { notes: 0 }, None)?;
            Some(match t.digest.state {
                TicketState::Closed(reason) => Found::Closed {
                    at: t.closed,
                    reason,
                },
                TicketState::Open => Found::NotSent,
            })
        }
        Write::TicketNote { ticket, .. } => by_comments(write, &notes_of(ticket, h, bound)?, since),
        Write::MarkChange { no, .. } | Write::UnmarkChange { no, .. } => {
            by_marks(write, &digest(*no, h, bound)?.marks)
        }
        Write::Merge { no, .. } | Write::MergeAs { no, .. } => {
            by_merge(write, &digest(*no, h, bound)?)
        }
        Write::SetDraft { no, .. } => by_draft(write, &digest(*no, h, bound)?),
        Write::CommentChange { no, .. } => {
            let change = h.code_host.change(*no, bound)?;
            by_comments(write, &change.comments, since)
        }
        Write::EditTicket { ticket, .. } | Write::Assign { ticket, .. } => {
            let one = std::num::NonZeroU32::new(1).expect("1 is no zero");
            let depth = Depth::Last { notes: one };
            by_ticket(write, &h.tickets.ticket(ticket, depth, None)?)
        }
        Write::EditComment { id, .. } => {
            let now = only(h.blueprints.comments_by_id(std::slice::from_ref(id)))?;
            by_edited_comment(write, &now)
        }
        Write::AddPart { parent, child } => {
            let now = only(h.tickets.several(std::slice::from_ref(child)))?;
            Some(found(now.parent == Some(Ref::Here(parent.clone()))))
        }
        _ => Some(Found::NoRule),
    })
}

/// The sum of a row's body, as sent or as the store keeps it.
fn sum_of(body: &Body) -> Option<(String, u64)> {
    match body {
        Body::Text(t) => Some((sha256(t), t.len() as u64)),
        Body::Summed(s) => Some((s.sha256.as_str().to_string(), s.len)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU64;
    use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, World, FACTORY};
    use tehas_ports::{
        AccountKind, Actor, BlueprintNo, Bound, Branch, Caller, ChangeNo, CommitId, Mark, Marker,
        MergeHow, NoBlobs, Sha256, Site, Standing, State, Sum, TicketKey,
    };

    fn ticket() -> TicketKey {
        TicketKey::Number(NonZeroU64::new(7).unwrap())
    }

    fn change() -> ChangeNo {
        ChangeNo::new(9).unwrap()
    }

    fn running() -> Mark {
        Mark::State(State::Running)
    }

    /// A lost answer's call ends when it timed out, else after the most a
    /// call still runs; a row whose sender died ends a whole call after its
    /// attempt.
    #[test]
    fn a_call_ends_at_its_time_out_or_after_the_most_it_still_runs() {
        let lost = |why| Outcome::Unavailable {
            why,
            sent: tehas_ports::Sent::Maybe,
        };
        assert_eq!(ended(&lost(Passing::Timeout), 100), 100);
        assert_eq!(ended(&lost(Passing::Server), 100), 129);
        let unread = Outcome::Unread(tehas_ports::Unread::Malformed);
        assert_eq!(ended(&unread, 100), 129);
        assert_eq!(ended_of(90, Some(100)), 100);
        assert_eq!(ended_of(90, Some(80)), 90);
        assert_eq!(ended_of(90, None), 150);
    }

    /// A comment that is there settles at any time. One that is not settles
    /// only by a read that began after the settle time: one second before
    /// it, and in its last second, the read is too early.
    #[test]
    fn what_a_read_did_not_find_settles_only_after_the_settle_time() {
        let settles = Settles::of(100, 60);
        let note = note("Hi.");
        assert_eq!(settles.from(), 161);
        for began in [100, 159, 160, 161, 900] {
            assert_eq!(
                settles.told(&note, Found::Landed, began, false),
                Told::Settled(Found::Landed)
            );
        }
        for gone in [Found::NotSent, Found::Changed] {
            for began in [100, 159, 160] {
                let told = settles.told(&note, gone.clone(), began, false);
                assert_eq!(told, Told::Early(gone.clone()), "{began}");
            }
            for began in [161, 900] {
                let told = settles.told(&note, gone.clone(), began, false);
                assert_eq!(told, Told::Settled(gone.clone()), "{began}");
            }
        }
    }

    /// Of a write sent twice the read may see one while the other is still
    /// under way: what is there settles after the settle time too.
    #[test]
    fn a_write_sent_twice_settles_only_after_the_settle_time_though_found() {
        let settles = Settles::of(100, 60);
        let note = note("Hi.");
        assert_eq!(
            settles.told(&note, Found::Landed, 160, true),
            Told::Early(Found::Landed)
        );
        assert_eq!(
            settles.told(&note, Found::Landed, 161, true),
            Told::Settled(Found::Landed)
        );
    }

    /// A state or a text that is there may be somebody else's: the row waits
    /// for the settle time. A merge and a close stand once they are there.
    #[test]
    fn a_state_that_is_there_settles_only_after_the_settle_time() {
        let settles = Settles::of(100, 60);
        let (mark, no) = (running(), change());
        let edit = Write::EditTicket {
            ticket: ticket(),
            title: Some("T".into()),
            text: None,
            markers: MarkerEdit::default(),
            since: Revision::new("1"),
        };
        for write in [
            Write::Mark {
                ticket: ticket(),
                mark: mark.clone(),
            },
            Write::UnmarkChange { no, mark },
            Write::SetDraft { no, draft: true },
            edit,
        ] {
            let told = |began| settles.told(&write, Found::Landed, began, false);
            assert_eq!(told(160), Told::Early(Found::Landed), "{write:?}");
            assert_eq!(told(161), Told::Settled(Found::Landed), "{write:?}");
        }
        let merge = Write::Merge {
            no,
            head: tehas_ports::CommitId::new("a".repeat(40)).unwrap(),
            how: tehas_ports::MergeHow::Squash,
        };
        for write in [merge, Write::CloseChange { no }] {
            let told = settles.told(&write, Found::Landed, 100, false);
            assert_eq!(told, Told::Settled(Found::Landed), "{write:?}");
        }
    }

    /// An edit is done where its text stands, not sent where the item is
    /// still at the revision it was sent at, and otherwise changed by
    /// somebody. Its row keeps the sum of the text alone.
    #[test]
    fn an_edit_is_read_by_its_text_and_the_revision_it_was_sent_at() {
        let world = World::new().ticket(7, |t| t.text("Old.").comment(FACTORY, "Old note."));
        let mut h = handles(&world);
        let (since, bound) = (world.now(), Bound::new(50).unwrap());
        let whole = Depth::Last {
            notes: std::num::NonZeroU32::new(1).unwrap(),
        };
        let at = h.tickets.ticket(&ticket(), whole, None).unwrap();
        let comment = notes(&world).remove(0);
        let text = |t: &str| Body::Text(t.to_string());
        let of_ticket = |t: &str| Write::EditTicket {
            ticket: ticket(),
            title: None,
            text: Some(text(t)),
            markers: MarkerEdit::default(),
            since: at.digest.revision.clone(),
        };
        let of_comment = |t: &str| Write::EditComment {
            id: comment.id.clone(),
            body: text(t),
            markers: MarkerEdit::default(),
            since: comment.revision.clone(),
        };
        for (edit, other) in [
            (of_ticket("New."), of_ticket("Other.")),
            (of_comment("New note."), of_comment("Other note.")),
        ] {
            let kept = super::super::kept(&edit).unwrap();
            assert_eq!(read(&kept, &mut h, since, bound), Some(Found::NotSent));
            h.writes.send(&edit, &NoBlobs).unwrap();
            assert_eq!(read(&kept, &mut h, since, bound), Some(Found::Landed));
            assert_eq!(read(&other, &mut h, since, bound), Some(Found::Changed));
        }
    }

    /// An edit of markers alone is there when they are as it leaves them.
    #[test]
    fn an_edit_of_markers_is_read_by_the_markers() {
        let edit = |set: Vec<Marker>, drop: Vec<Marker>| MarkerEdit {
            set,
            drop: drop.iter().map(|m| (m.kind(), m.key())).collect(),
        };
        let on = edit(vec![Marker::HoldCleared], vec![]);
        let off = edit(vec![], vec![Marker::HoldCleared]);
        assert!(markers_kept(&on, &[Marker::HoldCleared]));
        assert!(!markers_kept(&on, &[]));
        assert!(markers_kept(&off, &[]));
        assert!(!markers_kept(&off, &[Marker::HoldCleared]));
    }

    /// An assignee and a part are there when the ticket has them.
    #[test]
    fn an_assignee_and_a_part_are_read_on_the_ticket() {
        let world = World::new()
            .with_account("alice", AccountKind::Person, Standing::Write)
            .ticket(7, |t| t)
            .ticket(8, |t| t);
        let mut h = handles(&world);
        let (since, bound) = (world.now(), Bound::new(50).unwrap());
        let who = {
            let site = FakeSite::new(&world);
            let mut i = site
                .identity(&Actor::Operator, Caller::new("test"))
                .unwrap();
            let alice = i.account_by_login(&tehas_ports::Login::new("alice"));
            alice.unwrap().id.unwrap()
        };
        let assign = Write::Assign {
            ticket: ticket(),
            who,
        };
        let part = Write::AddPart {
            parent: ticket(),
            child: TicketKey::Number(NonZeroU64::new(8).unwrap()),
        };
        for write in [assign, part] {
            assert_eq!(read(&write, &mut h, since, bound), Some(Found::NotSent));
            h.writes.send(&write, &NoBlobs).unwrap();
            assert_eq!(read(&write, &mut h, since, bound), Some(Found::Landed));
        }
    }

    /// The notes of ticket 7 as the fake site gives them: on a site where a
    /// ticket is its own blueprint, its blueprint's comments.
    fn notes(world: &World) -> Vec<Comment> {
        let site = FakeSite::new(world);
        let mut b = site
            .blueprints(&Actor::Operator, Caller::new("test"))
            .unwrap();
        b.comments(BlueprintNo::new(7).unwrap(), Bound::new(50).unwrap())
            .unwrap()
            .items()
            .to_vec()
    }

    /// Ticket 7 with a note `body` by `login`, the row sent `ago` seconds
    /// after it: the row's time.
    fn noted(login: &str, body: &str, ago: i64) -> (Vec<Comment>, At) {
        let world = World::new()
            .with_account("other-bot", AccountKind::Bot, Standing::Read)
            .ticket(7, |t| t.comment(login, body));
        world.advance(ago);
        (notes(&world), world.now())
    }

    fn note(body: &str) -> Write {
        Write::TicketNote {
            ticket: ticket(),
            body: Body::Text(body.to_string()),
            markers: vec![],
        }
    }

    #[test]
    fn a_mark_put_on_is_there_when_the_ticket_carries_it() {
        let on = Write::Mark {
            ticket: ticket(),
            mark: running(),
        };
        assert_eq!(by_marks(&on, &[running()]), Some(Found::Landed));
        assert_eq!(by_marks(&on, &[]), Some(Found::NotSent));
    }

    #[test]
    fn a_mark_taken_off_is_there_when_the_ticket_no_longer_carries_it() {
        let off = Write::Unmark {
            ticket: ticket(),
            mark: running(),
        };
        assert_eq!(by_marks(&off, &[]), Some(Found::Landed));
        assert_eq!(by_marks(&off, &[running()]), Some(Found::NotSent));
    }

    #[test]
    fn a_changes_mark_is_read_as_a_tickets_is() {
        let refreshing = Mark::State(State::Refreshing);
        let on = Write::MarkChange {
            no: change(),
            mark: refreshing.clone(),
        };
        let off = Write::UnmarkChange {
            no: change(),
            mark: refreshing.clone(),
        };
        let carried = std::slice::from_ref(&refreshing);
        assert_eq!(by_marks(&on, carried), Some(Found::Landed));
        assert_eq!(by_marks(&off, carried), Some(Found::NotSent));
        assert_eq!(by_marks(&off, &[running()]), Some(Found::Landed));
    }

    #[test]
    fn a_row_of_another_kind_is_not_told_by_these_reads() {
        assert_eq!(by_marks(&note("x"), &[]), None);
        let mark = Write::Mark {
            ticket: ticket(),
            mark: running(),
        };
        assert_eq!(by_comments(&mark, &[], At::new(0)), None);
    }

    #[test]
    fn a_note_of_ours_with_the_rows_text_since_its_time_is_there() {
        let (read, at) = noted(FACTORY, "Hello.", 0);
        assert_eq!(by_comments(&note("Hello."), &read, at), Some(Found::Landed));
        assert_eq!(by_comments(&note("Bye."), &read, at), Some(Found::NotSent));
    }

    #[test]
    fn a_persons_note_with_the_rows_text_is_not_ours() {
        let (read, at) = noted("alice", "Hello.", 0);
        assert_eq!(
            by_comments(&note("Hello."), &read, at),
            Some(Found::NotSent)
        );
    }

    /// While the site is not told the factory's id it answers our own
    /// comments as a bot's: a match it cannot vouch for leaves the row
    /// unknown, never sent again.
    #[test]
    fn a_note_with_the_rows_text_that_could_be_ours_cannot_tell() {
        let (read, at) = noted("other-bot", "Hello.", 0);
        let unvouched = Some(Found::Unvouched);
        assert_eq!(by_comments(&note("Hello."), &read, at), unvouched);
        assert_eq!(landed_id(&note("Hello."), &read, at), None);
        // No match at all is still not sent, whoever wrote other notes.
        assert_eq!(by_comments(&note("Bye."), &read, at), Some(Found::NotSent));
        // An account the site does not type, or none at all.
        let built = |author: Option<tehas_ports::Account>| {
            let mut c = Comment::new(
                tehas_ports::CommentId::new("1"),
                at,
                tehas_ports::Revision::new("r"),
                tehas_ports::WebLink::new("https://site.example/c/1").unwrap(),
            );
            c.author = author;
            c.body = "Hello.".to_string();
            c
        };
        let unknown = tehas_ports::Account::new(
            tehas_ports::Realm::CodeHost,
            tehas_ports::Login::new("someone"),
            AccountKind::Unknown,
        );
        for c in [built(Some(unknown)), built(None)] {
            assert_eq!(
                by_comments(&note("Hello."), std::slice::from_ref(&c), at),
                unvouched,
                "{c:?}"
            );
        }
    }

    #[test]
    fn a_note_older_than_the_row_is_not_it_but_a_minute_of_clock_counts() {
        let (old, at) = noted(FACTORY, "Hello.", 600);
        assert_eq!(by_comments(&note("Hello."), &old, at), Some(Found::NotSent));
        let (skewed, at) = noted(FACTORY, "Hello.", SKEW);
        assert_eq!(
            by_comments(&note("Hello."), &skewed, at),
            Some(Found::Landed)
        );
    }

    #[test]
    fn a_note_whose_markers_differ_is_not_it() {
        let marked = Write::TicketNote {
            ticket: ticket(),
            body: Body::Text("Hello.".into()),
            markers: vec![Marker::HoldCleared],
        };
        let (plain, at) = noted(FACTORY, "Hello.", 0);
        assert_eq!(by_comments(&marked, &plain, at), Some(Found::NotSent));
        let world = World::new().ticket(7, |t| {
            t.comment_marked(FACTORY, "Hello.", vec![Marker::HoldCleared])
        });
        assert_eq!(
            by_comments(&marked, &notes(&world), world.now()),
            Some(Found::Landed)
        );
    }

    #[test]
    fn a_row_kept_by_its_sum_is_read_as_one_kept_with_its_text() {
        let summed = Write::CommentChange {
            no: change(),
            body: Body::Summed(Sum {
                sha256: Sha256::new(sha256("Hello.")).unwrap(),
                len: 6,
            }),
            markers: vec![],
        };
        let (read, at) = noted(FACTORY, "Hello.", 0);
        assert_eq!(by_comments(&summed, &read, at), Some(Found::Landed));
        let (short, at) = noted(FACTORY, "Hello", 0);
        assert_eq!(by_comments(&summed, &short, at), Some(Found::NotSent));
    }

    /// The factory's handles of a fake site holding `world`.
    fn handles(world: &World) -> Handles {
        use tehas_ports::{Scope, Writer};
        let site = FakeSite::new(world);
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("test"));
        Handles {
            writes: Box::new(Writer {
                tickets: site.ticket_writes(&by, c).unwrap(),
                blueprints: site.blueprint_writes(&by, c).unwrap(),
                code_host: site.code_host_writes(&by, c).unwrap(),
            }),
            tickets: site.tickets(&by, c).unwrap(),
            blueprints: site.blueprints(&by, c).unwrap(),
            code_host: site.code_host(&by, c).unwrap(),
            board: site.board(&by, c).unwrap(),
        }
    }

    /// `read` asks the read a row's kind names and hands it to the kind's
    /// rule: a mark by the ticket's marks, a note by its notes, the row as
    /// the journal keeps it with its body summed.
    #[test]
    fn a_row_is_read_by_the_read_its_kind_names() {
        use tehas_ports::{Body, CloseReason, NoBlobs};
        let world = World::new().ticket(7, |t| t.mark(running()));
        let mut h = handles(&world);
        let since = world.now();
        let bound = Bound::new(50).unwrap();
        let mark = |m: Mark| Write::Mark {
            ticket: ticket(),
            mark: m,
        };
        let unmark = Write::Unmark {
            ticket: ticket(),
            mark: running(),
        };
        let attention = Mark::State(State::NeedsPerson);
        assert_eq!(
            read(&mark(running()), &mut h, since, bound),
            Some(Found::Landed)
        );
        assert_eq!(read(&unmark, &mut h, since, bound), Some(Found::NotSent));
        assert_eq!(
            read(&mark(attention), &mut h, since, bound),
            Some(Found::NotSent)
        );

        let note = |text: &str| Write::TicketNote {
            ticket: ticket(),
            body: Body::Text(text.into()),
            markers: Vec::new(),
        };
        let sent = note("Started.");
        assert_eq!(read(&sent, &mut h, since, bound), Some(Found::NotSent));
        h.writes.send(&sent, &NoBlobs).unwrap();
        let kept = sent.summed(|t| Sha256::new(sha256(t)).ok()).unwrap();
        assert_eq!(read(&kept, &mut h, since, bound), Some(Found::Landed));
        assert_eq!(
            read(&note("Stopped."), &mut h, since, bound),
            Some(Found::NotSent)
        );
        let few = Bound::new(1).unwrap();
        h.writes.send(&note("More."), &NoBlobs).unwrap();
        assert_eq!(read(&kept, &mut h, since, few), Some(Found::Crowded));

        // A close is read by the ticket's state: closed is landed, whoever
        // closed it, with the site's time and reason of it in the answer,
        // and open is not sent.
        let close = Write::Close {
            ticket: ticket(),
            reason: CloseReason::Done,
        };
        assert_eq!(read(&close, &mut h, since, bound), Some(Found::NotSent));
        h.writes.send(&close, &NoBlobs).unwrap();
        assert!(
            matches!(
                read(&close, &mut h, since, bound),
                Some(Found::Closed {
                    reason: CloseReason::Done,
                    ..
                })
            ),
            "the close reads landed with the site's reason"
        );

        // A kind no rule reads, and an item that is gone, wait for a person.
        let no_rule = read(&Write::Prepare, &mut h, since, bound);
        assert_eq!(no_rule, Some(Found::NoRule));
        let of_8 = Write::Close {
            ticket: TicketKey::Number(NonZeroU64::new(8).unwrap()),
            reason: tehas_ports::CloseReason::Done,
        };
        assert_eq!(read(&of_8, &mut h, since, bound), Some(Found::Gone));
    }

    /// A merge of change 9 at `head`.
    fn merge(head: &CommitId) -> Write {
        Write::MergeAs {
            no: change(),
            head: head.clone(),
            base: Branch::new("main").unwrap(),
            how: MergeHow::Squash,
            subject: None,
            drop_head: true,
        }
    }

    /// A change merged at the row's head into another branch than the row
    /// names may be the row's own merge, so no read can tell: it settles
    /// neither as landed nor as not sent. For the row that names the branch
    /// it was merged into, it is landed.
    #[test]
    fn a_merge_into_another_base_is_not_the_merge_the_row_asks_for() {
        let world = World::new().change(9, "work", |c| c.title("work"));
        world.push("next", "the next minor", FACTORY);
        let head = world.head("work").unwrap();
        let row = merge(&head);
        world.move_base(9, "next");
        let mut h = handles(&world);
        let (since, bound) = (world.now(), Bound::new(50).unwrap());
        assert_eq!(read(&row, &mut h, since, bound), Some(Found::NotSent));
        world.merge_change(9, FACTORY);
        let merged = digest(change(), &mut h, bound).unwrap();
        assert!(matches!(merged.state, ChangeState::Merged { .. }));
        assert_eq!(merged.head_commit, head);
        assert_eq!(read(&row, &mut h, since, bound), Some(Found::Elsewhere));
        let mut into_next = row;
        if let Write::MergeAs { base, .. } = &mut into_next {
            *base = Branch::new("next").unwrap();
        }
        assert_eq!(read(&into_next, &mut h, since, bound), Some(Found::Landed));
    }

    /// A merge that names no base is read by its change's state at its head
    /// alone: into whichever base it was merged, it is there.
    #[test]
    fn a_merge_that_names_no_base_is_read_at_its_head() {
        let world = World::new().change(9, "work", |c| c.title("work"));
        world.push("next", "the next minor", FACTORY);
        let head = world.head("work").unwrap();
        let of = |head: &CommitId| Write::Merge {
            no: change(),
            head: head.clone(),
            how: MergeHow::Squash,
        };
        let mut h = handles(&world);
        let (since, bound) = (world.now(), Bound::new(50).unwrap());
        assert_eq!(read(&of(&head), &mut h, since, bound), Some(Found::NotSent));
        world.move_base(9, "next");
        world.merge_change(9, FACTORY);
        assert_eq!(read(&of(&head), &mut h, since, bound), Some(Found::Landed));
        let other = of(&CommitId::new("a".repeat(40)).unwrap());
        assert_eq!(read(&other, &mut h, since, bound), Some(Found::NotSent));
    }

    /// A change is a draft, or ready, as the row asks, or it is not.
    #[test]
    fn a_draft_is_read_on_its_change() {
        let world = World::new().change(9, "work", |c| c.title("work"));
        let mut h = handles(&world);
        let (since, bound) = (world.now(), Bound::new(50).unwrap());
        let draft = |draft| Write::SetDraft {
            no: change(),
            draft,
        };
        for on in [true, false] {
            assert_eq!(read(&draft(on), &mut h, since, bound), Some(Found::NotSent));
            h.writes.send(&draft(on), &NoBlobs).unwrap();
            assert_eq!(read(&draft(on), &mut h, since, bound), Some(Found::Landed));
        }
    }

    /// A merge is there when its change is merged at its head, and not
    /// while it is open, nor merged at another; a read that fails, and one
    /// of another change or kind, cannot tell.
    #[test]
    fn a_merge_is_read_by_its_changes_state_at_its_head() {
        let world = World::new().change(9, "work", |c| c.title("work"));
        let mut h = handles(&world);
        let (since, bound) = (world.now(), Bound::new(50).unwrap());
        let head = world.head("work").unwrap();
        let row = merge(&head);
        assert_eq!(read(&row, &mut h, since, bound), Some(Found::NotSent));
        h.writes.send(&row, &NoBlobs).unwrap();
        assert_eq!(read(&row, &mut h, since, bound), Some(Found::Landed));
        let other = merge(&CommitId::new("a".repeat(40)).unwrap());
        assert_eq!(read(&other, &mut h, since, bound), Some(Found::NotSent));
        let merged = digest(change(), &mut h, bound).unwrap();
        assert_eq!(by_merge(&note("x"), &merged), None);
        let of_8 = Write::MergeAs {
            no: ChangeNo::new(8).unwrap(),
            head,
            base: Branch::new("main").unwrap(),
            how: MergeHow::Squash,
            subject: None,
            drop_head: true,
        };
        assert_eq!(by_merge(&of_8, &merged), None);
        let site = Faulty::new(FakeSite::new(&world))
            .on(Op::CodeHost(CodeHostOp::Changes), Fault::Unreachable);
        h.code_host = site
            .code_host(&Actor::Operator, Caller::new("test"))
            .unwrap();
        assert_eq!(read(&row, &mut h, since, bound), None);
    }
}
