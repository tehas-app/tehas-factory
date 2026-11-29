//! Rule 4c (#3551): a lean run the host's default chose, which lean declined
//! before any model call, starts once on classic, on the word of whoever
//! started it. The cycle's report parks such a run as `lean-declined`, and
//! the store lists the park as owed one start until it is spent.

use super::clean::{iso, RUNNING};
use super::retry::{ASKS, ISSUE_MAX, TIME_MAX};
use super::{
    has, or_unknown, unpark, Action, Choice, End, Poll, Room, Spend, Start, StartExtra, Step,
    ATTENTION, HOST, LEAN,
};
use tehas_core::driver::{Driver, LEAN_DECLINED, LEAN_FALLBACK};

/// The label that approves a start, as the pins name it.
const READY: &str = tehas_core::label_pins::GRANTING[0];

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
            if self.running(n) {
                continue;
            }
            let Some(view) = self.owed_view(n)? else {
                continue;
            };
            let have = view.labels;
            if has(&have, READY) {
                continue;
            }
            if self.control_ask(n, "a cycle lean declined asked to start on classic") {
                continue;
            }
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
                _ if !has(&have, ATTENTION) || has(&have, RUNNING) => {
                    Some(format!("its park's `{ATTENTION}` was taken off"))
                }
                _ if self.plan_open(n) => Some("a planning session is open on it".into()),
                // `tehas start` on the host started it: the host's word stands.
                _ if by != HOST && !self.c.allowed(&by) => Some(format!(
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
            let mut remove: Vec<String> = ASKS
                .iter()
                .filter(|l| has(&have, l))
                .map(|l| l.to_string())
                .collect();
            unpark(&mut remove, &have);
            self.act_gates(n);
            self.d.picked.push(n);
            self.act_start(
                n,
                Start {
                    starter: by,
                    verb: "requeued".into(),
                    how: "start of the lean cycle that lean declined before any model call".into(),
                    given_at: iso(started),
                    given_how: LEAN_FALLBACK.into(),
                    remove,
                    extra: StartExtra::default(),
                },
            );
            return Err(End(0));
        }
        Ok(())
    }
}
