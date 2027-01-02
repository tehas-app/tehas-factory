//! What goes on by itself on an issue once its open session is over and
//! `needs-human-attention` is on it. The end of a session of `tehas:refine`
//! names each of them and takes it away before that label goes on: nobody
//! asked for it at that moment. What is asked for after the end goes on as on
//! any other issue.

use super::refine_end::TO_START;
use super::{word, Writer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::ErrorKind::{NotADirectory, NotFound};
use std::time::UNIX_EPOCH;
use tehas_core::end_fault::{self, Due};
use tehas_core::file::read_regular;
use tehas_core::home::Home;
use tehas_core::owed;
use tehas_core::verb::Verb;

/// One of them. `decide/retry.rs`, `auto_finish.rs` and `apply/owed.rs` are
/// where each would go on.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub(super) enum Waits {
    /// The start again after an outage of the model's provider.
    Retry,
    /// A refresh of its pull request that was asked for.
    Refresh,
    /// The finish of a cycle whose push or pull request the site failed.
    Finish,
    /// The question of its park, which got no answer from the site.
    Question,
}

impl Writer {
    /// What waits on issue `n`. A refresh asked for after `said`, when the
    /// comment on the end was made, is a new one and not among it. None where
    /// one could not be looked at.
    pub(super) fn waits_on(
        &mut self,
        n: u64,
        said: i64,
        log: &mut Vec<String>,
    ) -> Option<Vec<Waits>> {
        let home = self.home.clone();
        let retry = match self.calls.store(&Verb::ParkShow { issue: n }) {
            Ok(v) => v.pointer("/park/automatic") == Some(&json!(true)),
            Err(f) => {
                log.push(format!(
                    "WARN: the park of #{n} could not be read ({}), so its session is not ended yet",
                    word(&f)
                ));
                return None;
            }
        };
        let refresh = match std::fs::symlink_metadata(Home::new(&home).refresh_request(n)) {
            Ok(m) => {
                let asked = m.modified().ok();
                let asked = asked.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                m.is_file() && asked.is_none_or(|t| t.as_secs() as i64 <= said)
            }
            Err(e) if matches!(e.kind(), NotFound | NotADirectory) => false,
            Err(e) => {
                log.push(format!(
                    "WARN: whether a refresh of #{n} was asked for could not be read ({e}), so its session is not ended yet"
                ));
                return None;
            }
        };
        let now = tehas_core::time::now();
        let finish = end_fault::read(&home, n);
        let finish = finish.is_some_and(|r| !matches!(r.due(now), Due::Never(_)));
        // Notes that do not read are dropped by the poll itself.
        let notes = owed::read(&home, n).unwrap_or_default();
        let all = [
            (Waits::Retry, retry),
            (Waits::Refresh, refresh),
            (Waits::Finish, finish),
            (Waits::Question, notes.iter().any(|o| o.offers.is_some())),
        ];
        let on = all.into_iter().filter(|(_, on)| *on);
        Some(on.map(|(waits, _)| waits).collect())
    }

    /// What the comment says of `waits`: that it does not go on, and how a
    /// person has it all the same.
    pub(super) fn waits_said(&self, n: u64, waits: Waits) -> String {
        let home = &self.home;
        match waits {
            Waits::Retry => format!("An outage of the model's provider stopped the last cycle of this issue, and that cycle does not go on by itself. To start it, {TO_START}"),
            Waits::Refresh => {
                let asked = read_regular(
                    &Home::new(home).refresh_request(n),
                    crate::read::host::REQUEST_BOUND,
                );
                let asked = asked.ok().and_then(|(b, _)| serde_json::from_slice(&b).ok());
                let pr = asked.and_then(|v: Value| v.get("pr")?.as_u64());
                let (which, pr) = match pr {
                    Some(pr) => (format!("pull request #{pr}"), pr.to_string()),
                    None => ("its pull request".into(), "<number>".into()),
                };
                format!("A refresh of {which} was asked for and waited. It is not made any more. To have it made, ask again on the host: `tehas refresh --pr {pr}`. None is made on an approval by a comment: there a person resolves the conflict.")
            }
            Waits::Finish => {
                let why = end_fault::read(home, n).map_or(String::new(), |r| {
                    format!("The last cycle of this issue stopped because {}. ", r.failure())
                });
                format!("{why}Tehas does not finish that cycle by itself. To have it finished, write a comment that starts with the millwright's finish marker for this issue, the reason after it, and apply `{}`: {}.", crate::finish::LABEL, crate::finish::ASK_FORM)
            }
            Waits::Question => format!("The question that the last cycle of this issue left is not asked any more. To start the issue again, {TO_START}"),
        }
    }

    /// Takes `waits` of issue `n` away. True too where it is gone.
    pub(super) fn waits_end(&mut self, n: u64, waits: Waits, log: &mut Vec<String>) -> bool {
        let home = self.home.clone();
        let (what, done) = match waits {
            Waits::Retry => (
                "the retry after a provider outage",
                match self.store_try(1, &Verb::ParkRetry { issue: n }) {
                    Err(f) if word(&f) != "unparked" => Err(word(&f).to_string()),
                    _ => Ok(()),
                },
            ),
            Waits::Refresh => (
                "the request of a refresh",
                match std::fs::remove_file(Home::new(&home).refresh_request(n)) {
                    Err(e) if e.kind() != NotFound => Err(e.to_string()),
                    _ => Ok(()),
                },
            ),
            Waits::Finish => (
                "the finish of its failed end",
                end_fault::read(&home, n).map_or(Ok(()), |mut r| {
                    r.stopped = "the planning session of the issue was ended".into();
                    r.said = true;
                    end_fault::write(&home, &r)
                }),
            ),
            Waits::Question => (
                "the question of its park",
                owed::read(&home, n).and_then(|mut notes| {
                    notes.retain(|o| o.offers.is_none());
                    owed::keep(&home, n, &notes)
                }),
            ),
        };
        if let Err(why) = &done {
            log.push(format!(
                "WARN: {what} of #{n} could not be taken away ({why}), so its session is not ended yet"
            ));
        }
        done.is_ok()
    }
}
