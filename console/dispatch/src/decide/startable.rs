//! What the start path would start on an issue's approval, read with no
//! line and no action. Rule 6 starts on these answers and the demand counts
//! them, so the issues the demand calls waiting are the ones a cycle would
//! start: a host approval and an approval comment as much as a label
//! (#5713).

use super::clean::iso;
use super::{has, when, EpicStands, Poll, BLOCKED, READY};
use crate::snapshot::{HostStart, Listed};
use crate::text;
use tehas_core::credit::{Credit, Credited, Ended, Proof, Why as Refused};
use tehas_core::events::{label_state, Events};

/// What asks for the start of an issue.
pub(super) enum Ask {
    /// `tehas start` on the host approved it.
    Host(HostStart),
    /// A label asks: `tehas:ready`, or `tehas:blocked` with no ready on.
    Label(&'static str),
    /// Its labels were not read whole, so no label starts it this poll.
    Unknown,
}

/// The host's approval against the title and text the poll read.
pub(super) enum HostText {
    Same,
    /// Changed since the host approved it: the host must approve it again.
    Changed,
    Unread,
}

/// What the approval comments say of a start.
pub(super) enum ByComment {
    /// A comment credits it.
    Go(Credited),
    /// A read failed: the issue waits for a later poll.
    Wait(Refused),
    /// No comment credits it; the refusal a person may be told, if any.
    No(Option<Refused>),
}

impl Poll<'_> {
    /// The issues that ask for a start, by number: those labelled
    /// `tehas:ready`, those labelled `tehas:blocked` in no other flow, and
    /// those `tehas start` approved. None when the ready or the blocked list
    /// was not read. With the host's approvals unread, none of them asks.
    pub(super) fn asking(&self) -> Option<Vec<Listed>> {
        let mut all = self.s.ready.0.clone()?;
        let blocked = self.s.blocked.0.clone()?;
        all.extend(blocked.into_iter().filter(|i| !super::in_flow(&i.labels)));
        if let Some(hosts) = &self.s.host_starts {
            all.extend(hosts.iter().filter_map(|h| {
                Some(Listed {
                    number: Some(h.issue?),
                    labels: h.labels.clone(),
                    state: "OPEN".into(),
                })
            }));
        }
        all.sort_by_key(|i| i.number);
        all.dedup_by_key(|i| i.number);
        Some(all)
    }

    /// What asks for the start of `n`, which carries `labels`: the host's
    /// approval first, then the labels.
    pub(super) fn ask(&self, n: u64, labels: &[String]) -> Ask {
        if let Some(h) = self.host_start(n) {
            return Ask::Host(h);
        }
        // Blocked counts only from a whole list of labels with no ready.
        if self.credits.start_credit(n) == Credit::Not(Refused::CarriedUnknown) {
            return Ask::Unknown;
        }
        Ask::Label(if has(labels, READY) { READY } else { BLOCKED })
    }

    /// The host's approval binds the title and the text it was given on.
    pub(super) fn host_text(&self, n: u64, h: &HostStart) -> HostText {
        let t = self.text(n);
        let Some(raw) = t.raw.text() else {
            return HostText::Unread;
        };
        let body = h.body_sha256.as_deref() == Some(&text::body_sum(raw));
        let title = match h.title_sha256.as_deref() {
            Some(sum) => text::title_sum(t.title.as_deref()).as_deref() == Some(sum),
            None => true,
        };
        if body && title {
            HostText::Same
        } else {
            HostText::Changed
        }
    }

    /// The comment approval of `n`, when the setting is on, from this
    /// poll's credits. A label that credits the start leaves the comments
    /// out.
    pub(super) fn by_comment(&self, n: u64) -> ByComment {
        if !self.c.comment_approval {
            return ByComment::No(None);
        }
        match self.credits.start_credit(n) {
            Credit::Credited(c) if c.proof() == Proof::Comment => ByComment::Go(c),
            Credit::Credited(_) => ByComment::No(None),
            Credit::Not(
                why @ (Refused::CommentUnread
                | Refused::CommentMarkUnread
                | Refused::CommentCapped
                | Refused::HoldUnread),
            ) => ByComment::Wait(why),
            Credit::Not(why) => ByComment::No(Some(why)),
        }
    }

    /// When the approval a start of `n` rests on was given, read in the
    /// order rule 6 reads it: the host's approval, a plan's record, an
    /// approval comment, then the label. None when that reading starts
    /// nothing: a host approval whose text changed or whose issue had its
    /// approval taken off, a comment read that
    /// failed, a label no allowed account applied. The checks after it
    /// (blockers, pull requests, size, image) hold a start a while; this
    /// says whether there is one to hold. The millwright's ready counts: the
    /// epic rule grants it on a person's ready on the epic, unless a removal
    /// of the label or a hold ended that approval for the issue.
    pub(super) fn credited_at(&self, n: u64, ask: &Ask) -> Option<String> {
        let label = match ask {
            Ask::Unknown => return None,
            Ask::Host(h) => {
                return match self.host_text(n, h) {
                    HostText::Changed => None,
                    _ if self.credits.approval_kept(n).is_err() || self.host_held(n) => None,
                    HostText::Same | HostText::Unread => h.at.map(iso),
                }
            }
            Ask::Label(l) => *l,
        };
        if label == READY && self.planned(n) {
            return Some(self.applied_at(n, READY));
        }
        let ended = match self.by_comment(n) {
            ByComment::Go(c) => return Some(when(&c)),
            ByComment::Wait(_) => return None,
            ByComment::No(why) => {
                matches!(why, Some(Refused::CommentTakenOff | Refused::CommentHeld))
            }
        };
        match self.standing(n, label) {
            Credit::Credited(c) => Some(when(&c)),
            Credit::Not(Refused::Millwright) if label == READY && self.epic_counts(n, ended) => {
                Some(self.applied_at(n, READY))
            }
            Credit::Not(_) => None,
        }
    }

    /// Whether a comment is known to hold a host approval of `n`. One that
    /// this poll did not read leaves it counted: no read is made for a count.
    fn host_held(&self, n: u64) -> bool {
        !self.own_ready(n) && matches!(self.credits.unheld(n, 0), Err(Ended::Held(_)))
    }

    /// Whether the millwright's ready on `n` counts as a start to come: not
    /// where a removal of the label or a hold ended the approval of its epic,
    /// or its comment's (`ended`) and no approved epic stands over it.
    pub(super) fn epic_counts(&self, n: u64, ended: bool) -> bool {
        let epic = self.work(n).and_then(|w| w.parent);
        match epic.map(|p| self.epic_stands(p)) {
            Some(EpicStands::By(_, at)) => {
                let held = epic.is_some_and(|p| self.epic_known_held(n, p, &at));
                self.epic_outlasts(n, &at).is_ok() && !held
            }
            _ => !ended,
        }
    }

    /// Whether `tehas:blocked` holds `n`, as `blocked_ok` reads it: an
    /// allowed account's or the millwright's label, with a marker that names
    /// a blocker still open, or no marker. None when its events or comments
    /// were not read.
    pub(super) fn blocked_holds(&self, n: u64) -> Option<bool> {
        let issue = self.s.issues.get(&n)?;
        let Events::Read(ev) = &issue.events else {
            return None;
        };
        if !self.order_stands(n, BLOCKED, &label_state(ev, BLOCKED)) {
            return Some(false);
        }
        let nodes = issue.comments.as_ref()?.listed()?;
        Some(!self.marker_hold(n, nodes).is_empty())
    }
}
