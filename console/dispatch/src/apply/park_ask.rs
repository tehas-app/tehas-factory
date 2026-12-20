//! The question of a cycle that parked on record and could not reach its
//! issue, asked by the poll. The running mark comes off last: while it is on,
//! the next poll goes on from what the store then holds.

use super::{ticket, word, Writer};
use tehas_core::question::{q_typed, question_sum};
use tehas_core::verb::Verb;
use tehas_ports::{Mark, State, Write};

/// What the action carries: the line of the park, the question as `q_render`
/// made it, and the words of its choices.
pub(super) struct ParkAsk<'a> {
    pub first: &'a str,
    pub body: &'a str,
    pub offers: &'a str,
}

impl Writer {
    pub(super) fn park_ask(&mut self, n: u64, a: &ParkAsk, log: &mut Vec<String>) {
        let running = Mark::State(State::Running);
        let there = self.still_marked(n, &running);
        if !self.still_due(n, "its running mark", there, log) {
            return;
        }
        log.push(a.first.to_string());
        if !self.state_mark(n, State::NeedsPerson, true, log) {
            return;
        }
        let Some(id) = self.question_post(n, a.body) else {
            log.push(format!(
                "WARN: the question of #{n}'s park could not be asked; the next poll tries again"
            ));
            return;
        };
        let asked = self.store_try(
            3,
            &Verb::QuestionAsked {
                issue: n,
                id: id.to_string(),
                kind: "park".to_string(),
                body_sha: question_sum(&q_typed(a.body, n).unwrap_or_default().0),
                offers: a.offers.to_string(),
            },
        );
        match asked {
            Ok(v) => {
                self.raise_asked(n, &v.to_string(), log);
                if !self.state_mark(n, State::Question, true, log) {
                    return;
                }
            }
            // Asked again it would stand on the issue twice: the park goes on
            // with no question on record, which holds no new label.
            Err(f) => log.push(format!(
                "WARN: could not record the park question of #{n}, a reply to it will not count ({})",
                word(&f)
            )),
        }
        self.state_mark(n, State::Running, false, log);
    }

    /// One state mark of issue `n` put on or taken off; false, and said, when
    /// it did not go.
    fn state_mark(&mut self, n: u64, state: State, on: bool, log: &mut Vec<String>) -> bool {
        let fail = format!("WARN: label change on #{n} failed");
        let Some(ticket) = ticket(n) else {
            log.push(fail);
            return false;
        };
        let mark = Mark::State(state);
        let write = if on {
            Write::Mark { ticket, mark }
        } else {
            Write::Unmark { ticket, mark }
        };
        let wrote = self.send(n, &write);
        Self::label_landed(n, wrote, &fail, log)
    }
}
