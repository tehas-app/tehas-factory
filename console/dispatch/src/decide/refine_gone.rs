//! `tehas:refine` starts nothing. An issue that carries it is told so once,
//! and holds the start of a cycle by a label or by `tehas start`, and the start
//! again after an outage, until a person takes the label off. A session that
//! refines an issue ends once its running turn is over.

use super::{has, Action, Poll, BLOCKED, READY};
use crate::snapshot::PlanList;
use tehas_core::log_line;

/// The label. It is of no table: an issue may carry it all the same.
pub(crate) const REFINE: &str = "tehas:refine";

/// What to do instead, in the comment of the label and of a session's end.
pub(crate) const INSTEAD: &str = "To plan this issue, an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:plan`. If it is too large for one cycle, split it into smaller issues.";

impl Poll<'_> {
    /// Tells each open issue with the label once, whoever put it on.
    pub(super) fn refine_told(&mut self) {
        let Some(PlanList::Read(list)) = self.s.refines.clone() else {
            return;
        };
        for n in list.iter().filter_map(|i| i.number) {
            if self.unread(n) || self.s.refine_told.contains(&n) {
                continue;
            }
            let say = format!("`{REFINE}` starts nothing. {INSTEAD} While `{REFINE}` is on this issue, no cycle starts here by `tehas:ready`, `tehas:blocked` or `tehas start`, and none is started again after an outage of the model's provider. Leave it on where no cycle is wanted here. Once it is off, what waits starts, but nothing on an approval by a comment.");
            self.act(Action::RefineSaid { issue: n, say });
        }
    }

    /// Whether the label holds the start of `n`, which carries `labels`.
    pub(super) fn refine_holds(&mut self, n: u64, labels: &[String]) -> bool {
        let holds = has(labels, REFINE);
        if holds {
            self.log(log_line::skip(n, format!("it carries {REFINE}, so until a person takes the label off no cycle starts on it by {READY}, {BLOCKED} or tehas start, or again after an outage"
            )));
        }
        holds
    }

    /// The end of a session that refines `n`, whose turn is over.
    pub(super) fn refine_over(&mut self, n: u64) {
        self.act_as(
            Action::PlanPost(n),
            format!("would end the planning session that refines #{n}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_unread_issue_is_not_told_of_the_label_beside_a_readable_one() {
        let labelled = |n: u64| json!({"number": n, "labels": [{"name": REFINE}]});
        let v = json!({
            "refines": [labelled(1), labelled(2)],
            "unread": {"1": "no read"},
            "known": {"2": "open"}
        });
        let (snap, c, credits) = super::super::read_for_test(&v.to_string());
        let mut p = Poll::new(&snap, &c, &credits, false);
        p.refine_told();
        p.net();
        assert_eq!(p.d.exit, 0);
        let told: Vec<_> = p.d.actions.iter().filter_map(Action::issue).collect();
        assert_eq!(told, [2]);
    }
}
