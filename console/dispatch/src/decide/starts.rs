//! What a poll's own decision says of each issue it could start, for
//! state/starts.json: read back from the lines the rules logged, so no reason
//! is written apart from its rule. A poll with no room for a cycle never asks
//! the rules of a start, so they are asked here, aside, with nothing done.

use super::known::Known;
use super::{blockers, has, newest_marker, End, Poll, Step, BLOCKED, NOT_IN_ORDER};
use crate::snapshot::{Listed, OrderState};
use crate::starts::{code_of, of_issue};
use tehas_core::starts::{code, Edge, Reason, Record};

/// What the ways to a start that need no label say of an issue.
enum Ways {
    /// One of them starts it.
    Starts,
    /// One of them was asked for, and this refuses it.
    Refused(Reason),
    /// Nobody asked for one.
    None,
}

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

    /// The rules are asked of an issue from here on: what was said and dropped
    /// before is no answer of theirs.
    pub(super) fn asks_from_here(&mut self) {
        self.cand_from = Some((self.d.log.len(), self.d.actions.len()));
        self.refresh_dropped = None;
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

    /// What a poll that came to rule 7 says of `n`; `aside` is a poll apart.
    fn verdict(&self, n: u64, aside: &mut Poll) -> Option<Reason> {
        if self.d.picked.contains(&n) {
            return None;
        }
        if let Some(text) = self.line_of(n) {
            return Some(Reason::new(code_of(&text), text));
        }
        let no_room = || {
            Reason::new(
                code::NO_ROOM,
                format!("the poll had no room left when it came to it, so its own holds were not read: {}", self.room_words()),
            )
        };
        Some(if self.d.paused {
            Reason::new(code::PAUSED, "the factory is paused")
        } else if !self.cand_order.contains(&n) {
            aside.unlisted(n).unwrap_or_else(no_room)
        } else if !self.cand_seen.contains(&n) {
            no_room()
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

    /// Why an issue on neither the ready nor the blocked list does not start,
    /// or None when it starts with no label: its cycle or its planning session
    /// took the label off, a retry or a refresh of it is refused, or nobody
    /// asked.
    fn unlisted(&mut self, n: u64) -> Option<Reason> {
        if let Some(why) = self.unread_reason(n) {
            return Some(why);
        }
        let hold = self.hold_of(n);
        if hold.code == code::RUNNING {
            // A refresh asked for waits for the cycle, in its rule's words.
            self.asks_from_here();
            return match self.by_refresh(n) {
                Ok(Some(false)) if self.line_of(n).is_some() => Some(self.refusal(n)),
                _ => Some(hold),
            };
        }
        match self.ways(n) {
            Ways::Starts => None,
            Ways::Refused(why) => Some(why),
            Ways::None if hold.code == code::PLANNING => Some(hold),
            Ways::None => Some(Reason::new(
                code::NOT_READY,
                "no tehas:ready or tehas:blocked of an allowed account and no approval of tehas start: the poll does not list it as ready",
            )),
        }
    }

    /// The ways to a start of `n` that need no label, in the order a poll
    /// takes them: a retry answered on its park, the retry owed after a
    /// provider outage, and a refresh of its pull request.
    fn ways(&mut self, n: u64) -> Ways {
        let mut refused = None;
        for way in 0..3 {
            self.asks_from_here();
            let asked = match way {
                0 => self.by_retry(n),
                1 => self.by_outage(n),
                _ => self.by_refresh(n),
            };
            let why = match asked {
                Ok(Some(true)) => return Ways::Starts,
                Ok(Some(false)) => Some(self.refusal(n)),
                Ok(None) => self.line_of(n).map(|_| self.refusal(n)),
                Err(End(_)) => Some(self.unread_why()),
            };
            refused = refused.or(why);
        }
        refused.map_or(Ways::None, Ways::Refused)
    }

    /// Whether the refresh `n` asks for starts, None when it asks for none.
    fn by_refresh(&mut self, n: u64) -> Step<Option<bool>> {
        if !self.s.refresh_requests.contains(&n) {
            return Ok(None);
        }
        if let Some(held) = self.refresh_held().filter(|h| !h.is_empty()) {
            self.log(format!("hold #{n}: its refresh waits: {held}"));
            return Ok(Some(false));
        }
        if self.c.refresh_slots > 0 && self.lane_free() == 0 {
            self.lane_full(n, 0);
            return Ok(Some(false));
        }
        let bot = self.bot.clone();
        // What the poll said once of its refreshes is said here of this one.
        self.refresh_said = false;
        Ok(Some(self.refresh_ok(n, &bot)?.is_some()))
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
                // A refresh this poll did come to: the lane had room.
                None => match self.line_of(n) {
                    Some(text) => Some(Reason::new(code_of(&text), text)),
                    None => aside.unlisted(n),
                },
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
        if let Some(why) = self.unread_reason(n) {
            return Some(why);
        }
        let o = &self.s.order;
        let out = o.state == OrderState::Ok && o.only && !o.issues.contains(&n);
        self.asks_from_here();
        let refused = if out && !self.running(n) {
            Reason::new(code::NOT_IN_ORDER, NOT_IN_ORDER)
        } else {
            match self.start_of(n, &i.labels) {
                Ok(Some(_)) => return None,
                Ok(None) => self.refusal(n),
                Err(End(_)) => self.unread_why(),
            }
        };
        match self.ways(n) {
            Ways::Starts => None,
            _ => Some(refused),
        }
    }

    /// The reason in the line the rule just asked logged of `n`, or the one with
    /// which it dropped the refresh.
    fn refusal(&self, n: u64) -> Reason {
        if let Some(text) = self.line_of(n) {
            return Reason::new(code_of(&text), text);
        }
        match &self.refresh_dropped {
            Some((of, why)) if *of == n => {
                let text = format!("its refresh was dropped: {why}");
                Reason::new(code_of(&text), text)
            }
            _ => Reason::new(
                code::OTHER,
                "a check of its start holds it and logs no line",
            ),
        }
    }

    /// The reason of an issue this poll could not read.
    fn unread_reason(&self, n: u64) -> Option<Reason> {
        let Known::Unread(why) = self.known(n) else {
            return None;
        };
        let text = format!("it could not be read this poll ({why})");
        Some(Reason::new(code::UNREADABLE, text))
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
            if x.author.doubt.is_some() || (x.edited && x.editor_login() != by) {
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
        let came = self.cand_from.is_some() && !self.no_room;
        let (issues, order) = if !came && !self.d.paused {
            self.without_room(&numbers)
        } else {
            let mut aside = self.aside();
            let decided = numbers.iter().map(|n| (*n, self.verdict(*n, &mut aside)));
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
