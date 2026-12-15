//! Rule 4c (#3551): a lean run the host's default chose, which lean declined
//! before any model call, starts once on classic, on the word of the account
//! whose label approved it. The cycle's report parks such a run as
//! `lean-declined`, and the store lists the park as owed one start until it
//! is spent. A host start lean declines is owed none: it waits for a person.

use super::clean::{iso, RUNNING};
use super::retry::{asks_on, ISSUE_MAX, READY, TIME_MAX};
use super::{
    has, or_unknown, unpark, Action, Choice, End, Poll, Room, Spend, Start, StartExtra, Step,
    ATTENTION, LEAN,
};
use tehas_core::driver::{Driver, LEAN_DECLINED, LEAN_FALLBACK};

impl Poll<'_> {
    /// Rule 4c. A start holds when a person chose since: an allowed account's
    /// `tehas:lean`, a stranger's driver label, the park's label taken off, a
    /// planning session, an approver no longer allowed, or a text changed
    /// since the lean cycle began. A hold spends the start and says one line;
    /// a person's `tehas:ready` is left to the start it asks for.
    pub(super) fn fallback(&mut self, room: &Room) -> Step {
        if room.want <= 0 {
            return Ok(());
        }
        let Some(owed) = self.owed_parks()? else {
            return Ok(());
        };
        for p in owed
            .into_iter()
            .filter(|p| p.reason.text_or_empty() == LEAN_DECLINED)
        {
            let Some(n) = p.issue.filter(|n| (1..=ISSUE_MAX).contains(n)) else {
                self.log(format!(
                    "WARN: a park lean declined names no issue tehas can read (issue={})",
                    p.issue_said
                ));
                continue;
            };
            let spend = Action::ParkRetry {
                issue: n,
                how: Spend::Fallback,
            };
            let Some(started) = p.started_at.filter(|t| *t <= TIME_MAX) else {
                self.log(format!(
                    "skip #{n}: its classic start after lean declined is not started: its park record has no time its cycle began (started_at={})",
                    p.started_said
                ));
                if !self.dry {
                    self.act(spend);
                }
                continue;
            };
            let by = p.started_by.text_or_empty().to_string();
            let Some(view) = self.owed_park_view(n)? else {
                continue;
            };
            let have = view.labels;
            let choice = self.label_choice(n, &have)?;
            let held = match &choice {
                Some(Choice::Wait) => continue,
                Some(Choice::Stranger(s)) => {
                    self.lean_deny(n, s);
                    Some(s.said())
                }
                Some(Choice::Run(Driver::Lean, _)) => Some(format!(
                    "an allowed account's `{LEAN}` asks for the lean driver on it"
                )),
                _ if view.state.as_deref() != Some("OPEN") => Some("it is not open".into()),
                _ if has(&have, RUNNING) => Some(format!("it carries `{RUNNING}`")),
                _ if !has(&have, ATTENTION) => {
                    Some(format!("its park's `{ATTENTION}` was taken off"))
                }
                _ if self.plan_open(n) => Some("a planning session is open on it".into()),
                _ if !self.c.allowed(&by) => Some(format!(
                    "`{}`, who started its lean cycle, may not approve a start in this factory",
                    or_unknown(&by)
                )),
                _ => None,
            };
            let held = match held {
                Some(why) => Some(why),
                None if !self.unchanged_since(
                    n,
                    &iso(started),
                    &by,
                    "its lean cycle began",
                    &format!("apply {READY}"),
                )? =>
                {
                    Some("its text changed after its lean cycle began".into())
                }
                None => None,
            };
            if let Some(why) = held {
                self.log(format!(
                    "skip #{n}: its classic start after lean declined is not started; it waits for a person"
                ));
                if !self.dry {
                    self.act(spend);
                    self.act(Action::Say {
                        issue: n,
                        say: format!("Tehas did not run this issue on classic: {why}. Apply `{READY}` to start it again."),
                        markers: Vec::new(),
                    });
                }
                continue;
            }
            if self.dry {
                self.log(format!(
                    "would run a cycle for #{n} on classic (lean declined it, started by {by})"
                ));
                return Err(End(0));
            }
            let mut remove = asks_on(&have);
            unpark(&mut remove, &have);
            self.act_gates(n);
            self.d.picked.push(n);
            // The row rests on the approval the declined cycle ran on, as an
            // outage's retry rests on its own: the writer reads that row
            // from the store and binds the record to this park's attempt, so
            // a stale decision starts nothing.
            let extra = StartExtra {
                rests_attempt: p.attempt,
                ..Default::default()
            };
            self.act_start(
                n,
                Start {
                    starter: by,
                    verb: "requeued".into(),
                    how: "start of the lean cycle that lean declined before any model call".into(),
                    given_at: iso(started),
                    given_how: LEAN_FALLBACK.into(),
                    remove,
                    extra,
                },
            );
            return Err(End(0));
        }
        Ok(())
    }
}
