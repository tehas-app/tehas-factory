//! Rule 2's clean-ups: what a poll stops, clears and removes before it
//! decides any start, a paused poll too. A quiet cycle, a finished one, a
//! mark with no cycle, a tehas:refreshing with no refresh, and what an old
//! cycle left on this host.

use super::known::{change_ended, Known, Reason};
use super::{
    ended, has, issue_unread, or_unknown, Action, LabelChange, Poll, QuietDue, Step, ATTENTION,
};
#[cfg(test)]
use crate::snapshot::own_branch;
use crate::snapshot::{BotPr, Cycle, Ended, Labels, Marked, Work};
use regex::Regex;
#[cfg(test)]
use serde_json::json;
use tehas_core::accounts::account;
use tehas_core::events::{label_actor, label_state, Events, LabelState};
use tehas_core::log_line;
use tehas_core::units;

pub(crate) const RUNNING: &str = "tehas:running";
pub(super) const PLANNING: &str = "tehas:planning";
const AWAITING: &str = super::flow::IN_FLOW[1];

/// How long after its cycle's end a lost running mark may still land, in
/// seconds: the longest settle time a site may name, and a call.
const LATE: i64 = 660;

pub(crate) const QUIET_BOUND: u64 = 1200;
const QUIET_RETRY: u64 = 600;
pub(crate) const QUIET_ASKS: u64 = 6;

/// The last epoch seconds the dispatcher renders: an 11-digit value, so the
/// stamp below is a 4-digit year. Past it, `date -u -d @<secs> +%FT%TZ`
/// refuses, and so do we.
const MAX_SECS: u64 = 99_999_999_999;

/// date -u -d @<secs> +%FT%TZ, or an empty stamp for seconds a reader cannot
/// date. Every consumer (`is_instant`, `epoch`) already treats an empty
/// stamp as no instant, which is what a refused `date` prints.
pub(crate) fn iso(secs: u64) -> String {
    if secs > MAX_SECS {
        return String::new();
    }
    tehas_core::time::iso(secs as i64)
}

/// What the poll does now about a quiet cycle's episode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Due {
    /// First ask: stop it.
    Stop,
    /// The wait since the last ask has not passed.
    Wait,
    /// Ask it to stop again.
    Again,
    /// Asked enough: say it needs a person, and ask no more.
    Line,
}

/// What is due for an episode asked about `times` times, last at `asked`.
/// Both halves of a poll judge on the snapshot's `now`.
pub(crate) fn quiet_due(times: u64, asked: u64, now: u64) -> Due {
    let next = if times <= QUIET_ASKS {
        asked + QUIET_RETRY
    } else {
        asked + QUIET_RETRY * QUIET_ASKS
    };
    if times == 0 {
        Due::Stop
    } else if now + 1 < next {
        Due::Wait
    } else if times < QUIET_ASKS {
        Due::Again
    } else {
        Due::Line
    }
}

/// Why a cycle is quiet, as both halves of a poll say it.
pub(crate) fn quiet_why(n: u64, heard: u64) -> String {
    format!("the cycle for #{n} holds its lock but has not been heard from since {}, more than {QUIET_BOUND}s", iso(heard))
}

impl Poll<'_> {
    pub(super) fn clean_up(&mut self, bot: &str) -> Step {
        self.say_unread();
        let running: Vec<u64> = self.s.running.iter().map(|(n, _)| *n).collect();
        if !running.is_empty() {
            if let Err(e) = &self.s.cycles {
                let rc = if e.rc == 1 { 1 } else { 78 };
                let word = e.word.clone();
                return Err(self.fail(
                    format!("ERROR: the state store could not list the running cycles ({word})"),
                    rc,
                ));
            }
        }
        self.quiet(&running);
        self.lost();
        self.finished(&running)?;
        self.marked()?;
        self.planning();
        self.refreshing(bot)?;
        self.sweep();
        Ok(())
    }

    fn cycle(&self, n: u64) -> Cycle {
        self.s
            .cycles
            .as_ref()
            .ok()
            .and_then(|c| c.get(&n).cloned())
            .unwrap_or_default()
    }

    /// An open record whose lock no process holds: the cycle died without a
    /// word. The store ends it as lost, with its line of history, and only
    /// while the lock is still free (T11.3).
    fn lost(&mut self) {
        for (n, attempt) in self.s.lost.clone() {
            if self.unread(n) {
                continue;
            }
            self.act_as(
                Action::Lost { issue: n, attempt },
                format!("would end #{n} as lost: its record is open and no cycle holds its lock"),
            );
        }
    }

    /// A cycle that holds its lock and has not been heard from for 20
    /// minutes is stopped, and asked again, spaced, until it is a person's.
    fn quiet(&mut self, running: &[u64]) {
        for &n in running {
            if self.unread(n) {
                continue;
            }
            let r = self.cycle(n);
            let heard = r.heard.max(r.took);
            if heard == 0 {
                continue;
            }
            let Some(now) = self.s.now else {
                self.need("now");
                return;
            };
            if now.saturating_sub(heard) <= QUIET_BOUND {
                continue;
            }
            let why = quiet_why(n, heard);
            if r.took == 0 {
                self.log(format!("WARN: {why}, and the state store has no open record of it, so the poll does not stop it: if it stays, a person can, with tehas stop {n} or systemctl --user stop tehas-cycle@{n}.service"));
                continue;
            }
            let asks = if r.said_for == heard.to_string() && r.asked >= r.quiet_at {
                r.times
            } else {
                0
            };
            let due = quiet_due(asks, r.asked, now);
            let unit = units::cycle(n);
            let would = match due {
                Due::Stop => Some(format!("would stop {unit}: {why}")),
                Due::Again => Some(format!("would ask {unit} to stop again: {why}")),
                Due::Line => Some(format!(
                    "would say that {unit} needs a person and ask no more: {why}"
                )),
                Due::Wait => None,
            };
            // The line is the one the store's answer is expected to give:
            // apply decides from the answer, as the bash does, and logs that,
            // on this poll's clock.
            let due = match due {
                Due::Stop => QuietDue::Stop {
                    log: format!("WARN: {why}: stopping {unit}"),
                },
                Due::Again => QuietDue::Again {
                    log: format!("WARN: {why}: the poll asks {unit} to stop again"),
                },
                Due::Line => QuietDue::Line {
                    log: format!("WARN: {why}: the poll asked {QUIET_ASKS} times to stop {unit} and asks no more: it needs a person, who can stop it with systemctl --user stop {unit}"),
                    said_only: asks != QUIET_ASKS,
                },
                Due::Wait => QuietDue::Wait,
            };
            let quiet = Action::Quiet {
                issue: n,
                said_for: heard,
                now,
                due,
            };
            match would {
                Some(line) => self.act_as(quiet, line),
                None => self.act(quiet),
            }
        }
    }

    /// The bot's pull requests, or no list at all when it could not be read:
    /// only the stops for a pull request need it, so a failed or unreadable
    /// list is said once and the poll goes on, as a failed history of
    /// refreshes is in `refreshing`. The words of the failed call are left out:
    /// the poll says them at its end, and would say them twice here.
    fn bot_prs(&mut self) -> Vec<BotPr> {
        match &self.s.bot_prs {
            None => {
                self.need("bot_prs");
                Vec::new()
            }
            Some(Some(a)) => a.clone(),
            Some(None) => {
                self.log("WARN: the bot's pull requests could not be read, so no cycle is stopped for its pull request this poll".to_string());
                Vec::new()
            }
        }
    }

    /// A running cycle whose issue its own read answered closed this poll,
    /// or whose pull request opened since it began is merged or closed, is
    /// stopped, and its slot is free. An issue in no list is not closed. With
    /// no list of pull requests, only the stops for an issue are made.
    fn finished(&mut self, running: &[u64]) -> Step {
        if running.is_empty() {
            return Ok(());
        }
        let prs = self.bot_prs();
        let url_ok = Regex::new("^https://[A-Za-z0-9./_-]+$").unwrap();
        for &n in running {
            let took = self.cycle(n).took;
            if took == 0 || self.unread(n) {
                continue;
            }
            let known = self.known(n);
            // A read of the issue the snapshot holds and could not use, with
            // nothing read of it this poll, ends the poll.
            if known == Known::Missing && self.s.issues.get(&n).is_some_and(|i| i.work.is_none()) {
                return Err(self.fail(issue_unread(n, "to see whether its cycle is done"), 1));
            }
            let (why, text) = if let Known::Closed(r) = known {
                (Reason::IssueClosed(r), "its issue is closed".to_string())
            } else {
                let since = iso(took);
                let mut mine: Vec<&BotPr> = prs
                    .iter()
                    .filter(|p| p.created >= since && p.own_branch(n))
                    .collect();
                mine.sort_by_key(|p| &p.created);
                let last = mine.last();
                let url = last
                    .map(|p| p.url.as_str())
                    .filter(|u| url_ok.is_match(u))
                    .unwrap_or("");
                let Some(ended) = change_ended(last.map_or("", |p| p.state.as_str()), url) else {
                    continue;
                };
                let why = Reason::ChangeEnded(ended);
                let text = match why.word() {
                    "merged" => format!("its pull request {url} is merged"),
                    _ => format!("its pull request {url} was closed without a merge"),
                };
                (why, text)
            };
            self.log_done(format!("stop #{n}: {text}"));
            self.act_as(
                Action::StopDone { issue: n, why },
                format!("would stop tehas-cycle@{n}.service: {text}"),
            );
            self.stopped.push(n);
        }
        Ok(())
    }

    /// An issue marked tehas:running with no cycle behind it: a closed one
    /// loses the mark, an open one is handed to a person.
    fn marked(&mut self) -> Step {
        let Some(marked) = &self.s.marked else {
            self.need("marked");
            return Ok(());
        };
        let mut list = match marked {
            Marked::Failed => {
                return Err(self.fail("ERROR: the issues marked as running could not be read", 1))
            }
            Marked::Listed(a) => a.clone(),
            Marked::Unreadable => {
                return Err(self.fail("ERROR: unreadable list of issues marked as running", 1))
            }
        };
        list.sort_by_key(|i| i.number);
        for i in list {
            let n = i.number;
            if self.running(n) || self.stopped.contains(&n) || self.unread(n) {
                continue;
            }
            self.act(Action::Reap {
                name: format!("tehas-work-{n}"),
                why: format!("no cycle holds the lock of #{n}"),
                lock: n,
            });
            if i.closed {
                // The closed list may be cut: the mark comes off only an
                // issue its own read answered closed, and apply reads the
                // mark again before it takes it off.
                if !matches!(self.known(n), Known::Closed(_)) {
                    continue;
                }
                let line = format!(
                    "clear #{n}: it is closed, marked tehas:running, and no cycle holds its lock"
                );
                let would = format!("would {line}");
                self.act_as(
                    Action::Label(
                        LabelChange::new(
                            n,
                            &[RUNNING],
                            format!("WARN: label change on #{n} failed"),
                        )
                        .reread(RUNNING, Some(line)),
                    ),
                    would,
                );
                continue;
            }
            let Some(work) = self.s.issues.get(&n).and_then(|i| i.work.clone()) else {
                return Err(self.fail(issue_unread(n, "before it is parked"), 1));
            };
            let labels = match &work {
                Work::Unreadable => None,
                Work::Issue(w) => match &w.labels {
                    Labels::Absent | Labels::Null => Some(Vec::new()),
                    Labels::Names(a) => Some(a.clone()),
                    Labels::Unreadable => None,
                },
            };
            let Some(labels) = labels else {
                return Err(self.fail(
                    format!("ERROR: the adapter's answer for #{n} could not be read"),
                    1,
                ));
            };
            if !has(&labels, RUNNING) {
                self.log(log_line::skip(
                    n,
                    "tehas:running is gone from it since the list was read",
                ));
                continue;
            }
            if let Some(change) = self.waits_for_merge(n, &labels) {
                self.act_as(
                    Action::Label(change),
                    format!(
                        "would clear #{n}: its cycle ended and its pull request waits for a merge"
                    ),
                );
                continue;
            }
            let line = format!("park #{n}: it is marked tehas:running and no cycle holds its lock");
            let would = format!("would {line}");
            let Some(host) = self.s.hostname.clone() else {
                self.need("hostname");
                continue;
            };
            let Ok(ended) = self.ended(n) else {
                self.log(log_line::skip(n, "how its cycle ended could not be read from the store, so the next poll parks it"));
                continue;
            };
            // The issue is read again just before the park: a cycle that
            // ended since the list was read took tehas:running off. The line
            // is logged once that read says the park is still due.
            let change =
                LabelChange::new(n, &[RUNNING], format!("WARN: label change on #{n} failed"));
            let look = format!("Look for a pull request it may have opened. The run log is `~/tehas/logs/dispatch-work-{n}.log` there.");
            // Nobody else names them where the cycle died with its host.
            let look = match self.s.trees.get(&n) {
                Some(trees) => format!("{look} What its cycles left is at {trees}."),
                None => look,
            };
            let retry = "To retry, apply `tehas:ready`. If it is on the issue already, nothing more is needed.";
            let unclaimed = self.s.issues.get(&n).is_some_and(|i| i.unclaimed_comment);
            if unclaimed && ended.is_none() {
                self.act_as(
                    Action::Label(change.put_on(&[ATTENTION]).reread(RUNNING, Some(line))),
                    would,
                );
                self.tell_ready(n, super::comment_gone::UNCLAIMED);
                continue;
            }
            let Some(end) = ended else {
                self.act_as(
                    Action::Label(
                        change
                            .put_on(&[ATTENTION])
                            .reread(RUNNING, Some(line))
                            .say(format!("Tehas found this issue marked `tehas:running` with no cycle behind it on `{host}`: the cycle ended without changing the label, or never started. {look} {retry}")),
                    ),
                    would,
                );
                continue;
            };
            let said = format!("{} {look}", ended::said(&end.line, &host));
            let park = match &end.park {
                // Its question stands on the issue and says the end.
                Some(p) if p.question.is_some() => Action::Label(
                    change
                        .put_on(&[ATTENTION, super::retry::ASKS[0]])
                        .reread(RUNNING, Some(line)),
                ),
                Some(_) => ended::ask(n, line, &said, end.comments, end.line.at),
                None => Action::Label(
                    change
                        .put_on(&[ATTENTION])
                        .reread(RUNNING, Some(line))
                        .say(format!("{said} {retry}")),
                ),
            };
            self.act_as(park, would);
        }
        Ok(())
    }

    /// The change of marks a cycle left owed on `n` whose pull request waits
    /// for its merge by the end on record: its running mark may still be on
    /// for a lost write that held the take-off, or that landed late, and its
    /// new mark may not have gone on. No park, on record or by the end's own
    /// word: the work is done.
    fn waits_for_merge(&self, n: u64, labels: &[String]) -> Option<LabelChange> {
        let end = self.s.issues.get(&n)?.ended.clone()?.ok()??;
        let waits = end.line.waits_for_merge() && end.park.is_none() && !has(labels, ATTENTION);
        // Without the new mark the running one has to be of that very cycle.
        let there = has(labels, AWAITING);
        let since = self.running_since(n);
        let own = since.is_some_and(|t| t <= end.line.at + if there { LATE } else { 0 });
        if !waits || !own {
            return None;
        }
        let change = LabelChange::new(n, &[RUNNING], format!("WARN: label change on #{n} failed"))
            .reread(RUNNING, None)
            .log(format!(
                "clear #{n}: its cycle ended and its pull request waits for a merge"
            ));
        Some(match there {
            true => change,
            false => change.put_on(&[AWAITING]),
        })
    }

    /// When the running mark of `n` went on, where its history says.
    fn running_since(&self, n: u64) -> Option<i64> {
        match &self.s.issues.get(&n)?.events {
            Events::Read(ev) => match label_state(ev, RUNNING) {
                LabelState::Labeled { at, .. } => tehas_core::time::from_iso(&at),
                _ => None,
            },
            _ => None,
        }
    }

    /// The end on record of the cycle that left the running mark on `n`.
    /// None when there is none, or when the mark went on after it, or its
    /// time is not known: the end is then not known to be of the cycle the
    /// mark is for. Err when the store could not say.
    fn ended(&self, n: u64) -> Result<Option<Ended>, ()> {
        let Some(issue) = self.s.issues.get(&n) else {
            return Ok(None);
        };
        let Some(end) = issue.ended.clone().transpose()?.flatten() else {
            return Ok(None);
        };
        let since = self.running_since(n);
        Ok(since.is_some_and(|t| t <= end.line.at).then_some(end))
    }

    /// An open issue marked tehas:planning with no session on record: a mark
    /// GitHub made and answered as failed, so the turn was taken back, or a
    /// session that ended without taking the mark off. Handed to a person.
    fn planning(&mut self) {
        let (Some(marked), Ok(open)) = (self.s.planning.clone(), &self.s.plan_open) else {
            return;
        };
        let open = open.clone();
        for n in marked {
            if open.contains(&n) || self.running(n) || self.unread(n) {
                continue;
            }
            let line = format!(
                "park #{n}: it is marked tehas:planning and no planning session is open on it"
            );
            let would = format!("would {line}");
            let Some(host) = self.s.hostname.clone() else {
                self.need("hostname");
                continue;
            };
            self.act_as(Action::Label(
                LabelChange::new(n, &[PLANNING], format!("WARN: label change on #{n} failed"))
                    .put_on(&[ATTENTION])
                    .reread(PLANNING, Some(line))
                    .say(format!("Tehas found this issue marked `tehas:planning` with no planning session behind it on `{host}`: the session never started, or it ended without taking the label off. The log is `~/tehas/logs/dispatch.log` there. To plan it, apply `tehas:plan`.")),
            ), would);
        }
    }

    /// A pull request marked tehas:refreshing whose refresh is not running,
    /// or whose mark the bot did not apply, loses the mark. Only clearing the
    /// mark needs the list of marked pull requests, so a failed or unreadable
    /// one is said once and the poll goes on, as the failed history of
    /// refreshes is below, and a failed list of the bot's pull requests is in
    /// `bot_prs`.
    fn refreshing(&mut self, bot: &str) -> Step {
        let history = match &self.s.refresh_history {
            None => {
                self.need("refresh_history");
                return Ok(());
            }
            Some(Ok(h)) => h.clone(),
            Some(Err(e)) => {
                let word = e.word.clone();
                self.log(format!("WARN: the history of refreshes could not be read ({word}), so no pull request is cleared of tehas:refreshing this poll"));
                return Ok(());
            }
        };
        let mut from = history;
        from.extend(
            self.s
                .running
                .iter()
                .filter(|(_, how)| how == "refresh")
                .map(|(n, _)| *n),
        );
        from.sort_unstable();
        from.dedup();
        if from.is_empty() && !self.refresh_waits() {
            return Ok(());
        }
        let mut prs = match &self.s.refreshing {
            None => {
                self.need("refreshing");
                return Ok(());
            }
            Some(Some(a)) => a.clone(),
            Some(None) => {
                self.log("WARN: the pull requests marked tehas:refreshing could not be read, so no pull request is cleared of tehas:refreshing this poll".to_string());
                return Ok(());
            }
        };
        let mut owner = std::collections::BTreeMap::new();
        if !prs.is_empty() {
            for &n in &from {
                let Some(current) = self.s.issues.get(&n).and_then(|i| i.current.clone()) else {
                    self.need("current");
                    return Ok(());
                };
                match current {
                    Err(e) => {
                        self.log(format!("WARN: the approval of #{n} could not be read ({}), so no pull request is cleared of tehas:refreshing this poll", e.word));
                        prs.clear();
                        break;
                    }
                    Ok(Some(pr)) => {
                        owner.insert(pr, n);
                    }
                    Ok(None) => {}
                }
            }
        }
        for pr in prs {
            let why = match owner.get(&pr) {
                None => "no refresh on this host names it".to_string(),
                // An owner that could not be read is held: its mark stays.
                Some(&o) if self.unread(o) => continue,
                Some(&o) if !self.running(o) => format!("no cycle runs on #{o}"),
                Some(_) => {
                    // A long pull request's events may not come whole: its
                    // refresh runs, so its mark stays, and the poll goes on.
                    let Some(ev) = self.change_events(pr) else {
                        self.log(format!("WARN: the label events of #{pr} could not be read, so its mark of a refresh stays this poll"));
                        continue;
                    };
                    let (who, _) = label_actor(&ev, super::action::REFRESHING);
                    if account(&who) == account(bot) {
                        continue;
                    }
                    format!("it was applied by '{}', not by tehas", or_unknown(&who))
                }
            };
            self.act_as(
                Action::Unmark {
                    pr,
                    log: format!("clear pull request #{pr}: tehas:refreshing off, {why}"),
                },
                format!("would take tehas:refreshing off pull request #{pr}: {why}"),
            );
        }
        Ok(())
    }

    /// What a cycle left for an issue goes once the issue's own read says
    /// closed, or once the issue was read open and nothing has used what it
    /// left for TEHAS_WORKSPACE_KEEP_DAYS days, three issues a poll at most.
    /// An issue missing from every list, or unread, keeps what it left and
    /// spends none of the three. A cycle this poll stops keeps it until a
    /// later poll.
    fn sweep(&mut self) {
        let mut seen = Vec::new();
        let mut count = 0;
        let Some(leftovers) = self.s.leftovers.clone() else {
            self.need("leftovers");
            return;
        };
        for l in leftovers {
            let n = l.issue;
            if seen.contains(&n) {
                continue;
            }
            seen.push(n);
            if count >= 3 {
                return;
            }
            if !l.lock_ok {
                self.log(format!(
                    "WARN: the lock of #{n} is no lock file, so nothing of it was removed"
                ));
                continue;
            }
            if self.s.running.iter().any(|(r, _)| *r == n) {
                continue;
            }
            // Nothing of it would go. The poll and `tehas status` say why, and one with
            // nothing in the way has the turn.
            if self.s.docker_silent || self.s.container_left.contains_key(&n) {
                continue;
            }
            let days = self.c.keep_days;
            let (why, whole, line) = match self.known(n) {
                Known::Closed(r) => (
                    Reason::IssueClosed(r),
                    l.rest,
                    format!("what #{n} left on this host: its issue is closed"),
                ),
                Known::Open(read) => (
                    Reason::Aged { read, days },
                    l.rest && !l.young,
                    format!("what #{n} left on this host: no cycle has run on it for {days} days"),
                ),
                _ => continue,
            };
            // An issue that keeps trees aside and has nothing due takes no turn of
            // those that have.
            if !whole && !l.due {
                continue;
            }
            let line = match whole {
                true => line,
                false => format!(
                    "what starts of #{n} set aside {days} days ago or more, and clones they did not use"
                ),
            };
            count += 1;
            self.act_as(
                Action::Sweep {
                    issue: n,
                    log: format!("removed {line}"),
                    why,
                    whole,
                    days,
                },
                format!("would remove {line}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_is_date_u() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_761_436_800), "2025-10-26T00:00:00Z");
        assert_eq!(iso(951_782_400 + 3661), "2000-02-29T01:01:01Z");
        assert_eq!(iso(MAX_SECS), "5138-11-16T09:46:39Z");
    }

    #[test]
    fn iso_refuses_seconds_it_cannot_date() {
        // A corrupt store value must not read as the newest instant.
        assert_eq!(iso(MAX_SECS + 1), "");
        assert_eq!(iso(u64::MAX), "");
    }

    #[test]
    fn only_a_pull_request_of_the_issues_branch_is_its_own() {
        let pr = |head: &str, body: &str| json!({"headRefName": head, "body": body});
        assert!(own_branch(&pr("feature/issue-9", ""), 9));
        assert!(own_branch(&pr("feature/issue-9-x", ""), 9));
        assert!(own_branch(&pr("lean/issue-9", ""), 9));
        assert!(!own_branch(&pr("lean/issue-91", ""), 9));
        assert!(!own_branch(&pr("lean/issue-8", "Fixes #9"), 9));
        assert!(!own_branch(&pr("feature/issue-91", ""), 9));
        assert!(!own_branch(&pr("x/feature/issue-9", ""), 9));
        // A body that closes the issue, from another branch, is not its own.
        assert!(!own_branch(&pr("feature/issue-8-x", "Fixes #9"), 9));
        assert!(!own_branch(&pr("", "Closes #8 and #9"), 9));
        assert!(!own_branch(&json!({"body": "Fixes #9"}), 9));
    }
}
