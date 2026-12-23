//! What a poll's own decision says of each issue it could start, for
//! state/starts.json: read back from the lines the rules logged, so no reason
//! is written apart from its rule. A poll with no room for a cycle never asks
//! the rules of a start, so they are asked here, aside, with nothing done.

use super::known::Known;
use super::{blockers, has, newest_marker, End, Poll, BLOCKED};
use crate::snapshot::{Listed, OrderState};
use crate::starts::{code_of, of_issue};
use tehas_core::starts::{code, Edge, Reason, Record};

impl Poll<'_> {
    /// The ranked issues, then the rest of rule 7's order, each once.
    fn start_issues(&self) -> Vec<u64> {
        let mut out: Vec<u64> = Vec::new();
        if self.s.order.state == OrderState::Ok {
            out.extend(self.s.order.issues.iter().copied());
        }
        for n in &self.cand_order {
            if !out.contains(n) {
                out.push(*n);
            }
        }
        out
    }

    /// The first line the rules logged of `n`, or the log of an action on it.
    fn line_of(&self, n: u64) -> Option<String> {
        let (line, action) = self.cand_from?;
        let own = self.d.log[line..]
            .iter()
            .find_map(|l| of_issue(l, n).map(str::to_string));
        own.or_else(|| {
            self.d.actions[action..]
                .iter()
                .filter_map(|a| a.issue_log())
                .filter(|(i, _)| *i == n)
                .find_map(|(_, l)| of_issue(l, n).map(str::to_string))
        })
    }

    fn verdict(&self, n: u64) -> Option<Reason> {
        if self.d.picked.contains(&n) {
            return None;
        }
        if let Some(text) = self.line_of(n) {
            return Some(Reason::new(code_of(&text), text));
        }
        Some(if self.d.paused {
            Reason::new(code::PAUSED, "the factory is paused")
        } else if !self.cand_order.contains(&n) {
            self.unlisted(n)
        } else if !self.cand_seen.contains(&n) {
            Reason::new(
                code::NO_ROOM,
                format!("the poll had no room left when it came to it, so its own holds were not read: {}", self.room_words()),
            )
        } else {
            Reason::new(code::OTHER, "the poll held it; the dispatch log says why")
        })
    }

    fn room_words(&self) -> String {
        if self.room_hold.is_empty() {
            "the poll had no room for another cycle".to_string()
        } else {
            self.room_hold.clone()
        }
    }

    /// Why an issue on neither the ready nor the blocked list does not start:
    /// its cycle or its planning session took the label off, or nobody asked.
    fn unlisted(&self, n: u64) -> Reason {
        let hold = self.hold_of(n);
        if [code::RUNNING, code::PLANNING].contains(&hold.code.as_str()) {
            return hold;
        }
        Reason::new(
            code::NOT_READY,
            "no tehas:ready or tehas:blocked of an allowed account and no approval of tehas start: the poll does not list it as ready",
        )
    }

    /// What a poll with no room for a cycle says of `numbers`: the reason the
    /// start path refuses each for, or the room's hold for one it would start.
    /// With them, those of them it lists as ready or blocked.
    fn without_room(&self, numbers: &[u64]) -> (Vec<(u64, Option<Reason>)>, Vec<u64>) {
        let mut aside = self.aside();
        let ready = match aside.ready() {
            Ok(ready) => ready,
            Err(End(_)) => {
                let why = aside.unread_why();
                let all = numbers.iter().map(|n| (*n, Some(why.clone())));
                return (all.collect(), Vec::new());
            }
        };
        let listed = |n: u64| ready.iter().find(|i| i.number == Some(n));
        let issues = numbers.iter().map(|&n| {
            if self.d.picked.contains(&n) {
                return (n, None);
            }
            let refused = match listed(n) {
                Some(i) => aside.judged(n, i),
                None => Some(self.unlisted(n)),
            };
            let why = refused.unwrap_or_else(|| Reason::new(code::HELD, self.room_words()));
            (n, Some(why))
        });
        let issues = issues.collect();
        let order = numbers.iter().copied().filter(|n| listed(*n).is_some());
        (issues, order.collect())
    }

    /// Why the start path refuses the listed issue `i`, `n` by number, or None
    /// when it would start it.
    fn judged(&mut self, n: u64, i: &Listed) -> Option<Reason> {
        if let Known::Unread(why) = self.known(n) {
            return Some(Reason::new(
                code::UNREADABLE,
                format!("it could not be read this poll ({why})"),
            ));
        }
        self.cand_from = Some((self.d.log.len(), self.d.actions.len()));
        match self.start_of(n, &i.labels) {
            Ok(Some(_)) => None,
            Ok(None) => Some(match self.line_of(n) {
                Some(text) => Reason::new(code_of(&text), text),
                None => Reason::new(
                    code::OTHER,
                    "a check of its start holds it and logs no line",
                ),
            }),
            Err(End(_)) => Some(self.unread_why()),
        }
    }

    /// The read that failed, as the last line logged names it.
    fn unread_why(&self) -> Reason {
        let line = self.d.log.last().map_or("", String::as_str);
        Reason::new(
            code::UNREADABLE,
            line.strip_prefix("ERROR: ").unwrap_or(line),
        )
    }

    /// The labels of `n` on the ready and blocked lists.
    fn listed_labels(&self, n: u64) -> Vec<String> {
        [&self.s.ready, &self.s.blocked]
            .into_iter()
            .filter_map(|l| l.0.as_ref())
            .flatten()
            .filter(|i| i.number == Some(n))
            .flat_map(|i| i.labels.clone())
            .collect()
    }

    /// The holds the poll read between issues: the blockers the newest marker
    /// comment names that are not closed, when nobody else edited it, and
    /// the open blocked-by links.
    fn edges(&self, issues: &[u64]) -> Vec<Edge> {
        let mut out = Vec::new();
        for &n in issues {
            let open = self.work(n).map_or(0, |w| w.blocked_by);
            if open > 0 {
                out.push(Edge::Link { issue: n, open });
            }
            if !has(&self.listed_labels(n), BLOCKED) {
                continue;
            }
            let Some(issue) = self.s.issues.get(&n) else {
                continue;
            };
            let Some(nodes) = issue.comments.as_ref().and_then(|c| c.listed()) else {
                continue;
            };
            let Some(x) = newest_marker(nodes, self.c) else {
                continue;
            };
            let by = x.author.login.clone();
            if x.edited && x.editor_login() != by {
                continue;
            }
            let body = x.body_text().unwrap_or("");
            for on in blockers(body).unwrap_or_default() {
                let closed = matches!(
                    issue.blockers.get(&on).map(String::as_str),
                    Some("CLOSED" | "MERGED")
                );
                if !closed {
                    out.push(Edge::Marker {
                        issue: n,
                        on,
                        by: by.clone(),
                    });
                }
            }
        }
        out
    }

    /// What holds a blocker the poll did not decide on, from the lists it read.
    fn hold_of(&self, n: u64) -> Reason {
        let awaiting = self
            .s
            .awaiting
            .as_ref()
            .and_then(|l| l.0.as_ref())
            .is_some_and(|l| l.iter().any(|i| i.number == Some(n)));
        if self.running(n) {
            Reason::new(code::RUNNING, "its cycle is running")
        } else if self
            .s
            .asking
            .iter()
            .flatten()
            .flatten()
            .any(|i| i.number == Some(n))
        {
            Reason::new(
                code::QUESTION,
                "it carries tehas:question: it waits for an answer",
            )
        } else if self.s.planning.as_ref().is_some_and(|p| p.contains(&n)) {
            Reason::new(code::PLANNING, "a planning session is open on it")
        } else if awaiting || self.s.pulls_name.contains_key(&n) {
            Reason::new(
                code::OPEN_PR,
                "an open pull request is on it: it waits for review or merge",
            )
        } else {
            Reason::new(
                code::NO_APPROVAL,
                "it is open, and no allowed account made it ready",
            )
        }
    }

    /// The record of this poll.
    pub(super) fn starts_record(&self) -> Record {
        let numbers = self.start_issues();
        let (issues, order) = if self.cand_from.is_none() && !self.d.paused {
            self.without_room(&numbers)
        } else {
            let decided = numbers.iter().map(|n| (*n, self.verdict(*n)));
            (decided.collect(), self.cand_order.clone())
        };
        let edges = self.edges(&order);
        let mut holds: Vec<(u64, Reason)> = Vec::new();
        for e in &edges {
            if let Edge::Marker { on, .. } = e {
                if !numbers.contains(on) && !holds.iter().any(|(h, _)| h == on) {
                    holds.push((*on, self.hold_of(*on)));
                }
            }
        }
        Record {
            issues,
            edges,
            holds,
        }
    }
}
