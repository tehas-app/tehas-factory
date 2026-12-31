//! The `epic` label for an open issue whose title starts with the epic marker
//! (text::epic_marker). The label is for people: what makes an epic for the
//! dispatcher and the epics panel stays GitHub's sub-issue links. tehas only
//! adds it, and a removal by any account but the bot's is final.

use super::{Action, LabelChange, Poll};
use crate::text::EPIC;
use tehas_core::accounts::account;
use tehas_core::events::{label_state, Events, LabelState};

const WHY: &str = "its title starts with an epic marker";

impl Poll<'_> {
    pub(super) fn epic_titles(&mut self) {
        for n in self.s.epic_titled.clone() {
            if self.unread(n) {
                continue;
            }
            let events = self.s.issues.get(&n).map(|i| &i.events);
            let state = match events {
                Some(Events::Read(ev)) => label_state(ev, EPIC),
                _ => {
                    self.log(format!(
                        "WARN: the label events of #{n} could not be read: it is not labelled {EPIC} this poll"
                    ));
                    continue;
                }
            };
            match state {
                LabelState::Absent => {}
                LabelState::Unlabeled { actor, .. } if account(&actor) == account(&self.bot) => {}
                // A person took it off, or the timeline says it is on while
                // the issue does not carry it: either way not this poll's.
                _ => continue,
            }
            self.act_as(
                Action::Label(
                    LabelChange::new(n, &[], Self::label_fail(n, &[], &[EPIC]))
                        .put_on(&[EPIC])
                        .log(format!("label #{n} {EPIC}: {WHY}")),
                ),
                format!("would put {EPIC} on #{n}: {WHY}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::snapshot::Snapshot;
    use serde_json::json;

    #[test]
    fn an_unread_epic_title_takes_no_action_beside_a_readable_one() {
        let v = json!({
            "epic_titled": [1, 2],
            "issues": {"1": {"events": []}, "2": {"events": []}},
            "unread": {"1": "no read"},
            "known": {"2": "open"}
        });
        let c = Settings::parse(&json!({
            "TEHAS_REPO": "acme/widget",
            "TEHAS_BOT_LOGIN": "tehas-bot",
            "TEHAS_ALLOWED_LABELERS": "alice",
        }));
        let credits = crate::case_credits::of_snapshot(
            &v.to_string(),
            &crate::case_credits::Who {
                allowed: &c.allowed,
                bot: &c.bot_login,
                millwright: &c.millwright,
            },
            &Default::default(),
        );
        let snap = Snapshot::parse(&v);
        let mut p = Poll::new(&snap, &c, &credits, false);
        p.epic_titles();
        p.net();
        assert_eq!(p.d.exit, 0);
        let acted: Vec<_> = p.d.actions.iter().filter_map(Action::issue).collect();
        assert_eq!(acted, [2]);
    }
}
