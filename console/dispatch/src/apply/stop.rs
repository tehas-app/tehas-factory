//! The stops of a decision, as the bash dispatcher did them: a cycle that has
//! not been heard from (the quiet loop), a cycle whose work is done, and the
//! workspaces of issues no cycle has run on for 7 days.

use super::{text, word, Writer};
use crate::decide::{quiet_due, quiet_why, Due, QUIET_ASKS};
use crate::read::host::held;
use crate::read::run::run_quiet;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;
use tehas_core::issue_folders::{self, Folders, Ground, Wait, Went};
use tehas_core::log_line;
use tehas_core::tree_ages::Ages;
use tehas_core::units;
use tehas_core::verb::Verb;

/// What a stop does next.
pub(super) enum Then {
    Go,
    /// The store cannot be used: the poll ends with 78.
    End,
}

impl Writer {
    /// quiet_store_usable: a store that refused (1) leaves the poll going;
    /// any other failure ends it.
    fn usable(f: &Value, log: &mut Vec<String>) -> Then {
        if f.get("rc") == Some(&serde_json::json!(1)) {
            return Then::Go;
        }
        log.push(format!(
            "ERROR: the state store cannot be used: {}",
            text(f, "line")
        ));
        Then::End
    }

    /// The quiet loop for one cycle: the episode on record first, then what
    /// the record's answer says is due.
    pub(super) fn quiet(&mut self, n: u64, a: &Value, log: &mut Vec<String>) -> Then {
        let said_for = match a.get("said_for") {
            Some(Value::Number(x)) => x.to_string(),
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        let heard: u64 = said_for.parse().unwrap_or(0);
        let why = quiet_why(n, heard);
        let unit = units::cycle(n);
        let note = match self.calls.store(&Verb::CycleNote {
            issue: n,
            said_for: said_for.clone(),
        }) {
            Ok(v) => v,
            Err(f) => {
                if let Then::End = Self::usable(&f, log) {
                    return Then::End;
                }
                match word(&f).as_str() {
                    "ended" | "nocycle" => log.push(format!("WARN: {why}, and the state store has no open record of it, so the poll does not stop it: if it stays, a person can, with tehas stop {n} or systemctl --user stop {unit}")),
                    w => log.push(format!("WARN: {why}, but the state store could not record it ({w}), so the poll asks nothing this time")),
                }
                return Then::Go;
            }
        };
        let number = |k: &str, max: u32| match note.get(k) {
            None | Some(Value::Null) if k == "stop_asked_at" => Some(0),
            Some(Value::Number(x)) => x.as_u64().filter(|v| v.to_string().len() <= max as usize),
            _ => None,
        };
        let (Some(times), Some(asked)) = (number("times", 6), number("stop_asked_at", 12)) else {
            log.push(format!("WARN: {why}, but the state store's record of it does not read as one, so the poll asks nothing this time"));
            return Then::Go;
        };
        // The poll's own instant, the one its decision was made on; the wall
        // clock only for an action that does not carry it.
        let now = a
            .get("now")
            .and_then(Value::as_u64)
            .unwrap_or_else(|| tehas_core::time::now() as u64);
        match quiet_due(times, asked, now) {
            Due::Wait => return Then::Go,
            Due::Stop => log.push(format!("WARN: {why}: stopping {unit}")),
            Due::Again => log.push(format!("WARN: {why}: the poll asks {unit} to stop again")),
            Due::Line => {
                log.push(format!("WARN: {why}: the poll asked {QUIET_ASKS} times to stop {unit} and asks no more: it needs a person, who can stop it with systemctl --user stop {unit}"));
                if let Err(f) = self.calls.store(&Verb::CycleStopAsked {
                    issue: n,
                    said_only: times != QUIET_ASKS,
                }) {
                    if let Then::End = Self::usable(&f, log) {
                        return Then::End;
                    }
                    log.push(format!(
                        "WARN: the state store did not record that the poll asks no more of {unit} ({})",
                        word(&f)
                    ));
                }
                return Then::Go;
            }
        }
        if let Err(f) = self.calls.store(&Verb::CycleStopAsked {
            issue: n,
            said_only: false,
        }) {
            if let Then::End = Self::usable(&f, log) {
                return Then::End;
            }
            log.push(format!(
                "WARN: the state store did not record the stop of {unit} ({}): the poll asks again",
                word(&f)
            ));
        }
        // The reason the dispatcher stopped it, for the cycle to put in its
        // comment and its end record; as stop_done leaves its own.
        let done = Home::new(&self.home).cycle_note(n, Note::Done);
        if std::fs::write(&done, "quiet\n").is_err() {
            log.push(format!("WARN: could not write the reason for #{n}"));
        }
        // Without waiting for it: the cycle reports as it stops.
        self.changed = true;
        let rc = match &self.host.stop_cmd {
            Some(cmd) => run_quiet(cmd, &[n.to_string()], None, Duration::from_secs(30)),
            None => run_quiet(
                &self.host.systemctl,
                &[
                    "--user".into(),
                    "--no-block".into(),
                    "stop".into(),
                    unit.clone(),
                ],
                None,
                Duration::from_secs(30),
            ),
        };
        if rc != Some(0) {
            log.push(format!(
                "WARN: could not stop {unit} (exit {}): it holds its slot, and the poll asks again",
                rc.unwrap_or(124)
            ));
        }
        Then::Go
    }

    /// A cycle whose work is done: told why in <issue>.done, the word of the
    /// reason this poll read, stopped, and waited for until it lets its lock
    /// go.
    pub(super) fn stop_done(&mut self, n: u64, a: &Value, log: &mut Vec<String>) {
        self.changed = true;
        let done = Home::new(&self.home).cycle_note(n, Note::Done);
        let why = a.pointer("/reason/kind").and_then(Value::as_str);
        if std::fs::write(&done, format!("{}\n", why.unwrap_or_default())).is_err() {
            log.push(format!("WARN: could not write the reason for #{n}"));
        }
        let unit = units::cycle(n);
        let rc = match &self.host.stop_cmd {
            Some(cmd) => run_quiet(cmd, &[n.to_string()], None, self.host.done_wait),
            None => run_quiet(
                &self.host.systemctl,
                &["--user".into(), "stop".into(), unit.clone()],
                None,
                self.host.done_wait,
            ),
        };
        if rc != Some(0) {
            log.push(format!("WARN: could not stop {unit}"));
        }
        let lock = Home::new(&self.home).cycle_note(n, Note::Lock);
        for _ in 0..20 {
            if !held(&lock) {
                return;
            }
            std::thread::sleep(self.host.lock_poll);
        }
        if held(&lock) {
            log.push(format!(
                "WARN: the cycle for #{n} still holds its lock after its stop"
            ));
        }
    }

    /// The folders of the issue. None where no start of tehas made the place they
    /// are in.
    fn folders(&self, n: u64) -> Option<Folders> {
        let works = Path::new(&self.host.work_dir).parent()?;
        let scratch = std::env::var("TEHAS_SCRATCH_DIR").unwrap_or_default();
        works
            .join(".tehas-workspaces")
            .is_file()
            .then(|| Folders::of(&self.host.work_dir, &scratch, n))
    }

    /// What an issue has beside its folders: its transcripts and its console.
    fn leftovers(&self, n: u64) -> Vec<PathBuf> {
        let runs = Path::new(&self.host.user_home).join(".pi/agent/ensemble-runs");
        vec![
            runs.join(format!("issue-{n}")),
            runs.join(format!("plan-{n}")),
            Home::new(&self.home).live_console(n),
        ]
    }

    /// The folders that killed finishes of the issue left beside its workspace.
    fn killed_finishes(&self, n: u64) -> Vec<tehas_core::finish_folder::Left> {
        let work = Path::new(&self.host.work_dir);
        let (Some(works), Some(base)) = (work.parent(), work.file_name()) else {
            return Vec::new();
        };
        if !works.join(".tehas-workspaces").is_file() {
            return Vec::new();
        }
        let mut left = tehas_core::finish_folder::left(works, &base.to_string_lossy());
        left.retain(|l| l.issue == n);
        left
    }

    /// sweep_workspaces for one issue the decision found unused: its names
    /// removed under its lock, the first that cannot be ending it. A sweep
    /// for a closed issue reads the issue again first: open now, or not
    /// read, nothing is removed.
    pub(super) fn sweep(&mut self, n: u64, a: &Value, closed: bool, log: &mut Vec<String>) {
        if closed {
            match self.issue_state(n) {
                Some(tehas_ports::TicketState::Closed(_)) => {}
                Some(tehas_ports::TicketState::Open) => {
                    log.push(log_line::skip(
                        n,
                        "its issue reads open now, so nothing of it was removed",
                    ));
                    return;
                }
                None => {
                    log.push(format!(
                        "WARN: the state of #{n} could not be read before its sweep, so nothing of it was removed; the next poll tries again"
                    ));
                    return;
                }
            }
        }
        let lock = Home::new(&self.home).cycle_note(n, Note::Lock);
        // The lock of #3798 again: given back by unlocking, so a child
        // another thread forked while it was taken cannot keep it held.
        let taken = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&lock)
            .ok()
            .and_then(|f| tehas_core::lock::Held::try_take(f).ok());
        let Some(_held) = taken else {
            log.push(format!(
                "WARN: could not take the lock of #{n}, so nothing of it was removed"
            ));
            return;
        };
        let whole = a.get("whole").and_then(Value::as_bool) != Some(false);
        let days = a.get("keep_days").or(a.pointer("/reason/days"));
        let days = days
            .and_then(Value::as_u64)
            .unwrap_or(u64::MAX / 86_400 / 2);
        // What a killed finish left goes with the rest, and one in use stays.
        let killed = self.killed_finishes(n);
        for run in &killed {
            run.end_container(&self.docker);
        }
        let folders = self
            .folders(n)
            .unwrap_or_else(|| Folders::of(&self.host.work_dir, "", n));
        // A free lock says that the cycle is gone, not that its container is.
        let right = match issue_folders::ask(&self.docker, &folders, &lock, Wait::USUAL) {
            Ok(right) => right,
            Err(why) => {
                log.push(format!(
                    "WARN: {why}, so nothing of #{n} was removed; the next poll tries again"
                ));
                return;
            }
        };
        let ages = Ages::read(&self.home);
        let old = |path: &Path, at| ages.is_old(path, at, days, tehas_core::time::now());
        let mut all: Vec<(PathBuf, Option<Ground>)> = Vec::new();
        if self.folders(n).is_some() {
            let (aside, starting) = (folders.aside(), folders.starting());
            if let Some(e) = aside.as_ref().err().or(starting.as_ref().err()) {
                log.push(format!(
                    "WARN: the folders of #{n} could not be listed ({e})"
                ));
                return;
            }
            let aside = aside.unwrap_or_default().into_iter();
            let aside = aside.filter(|a| old(&a.path, a.at));
            all.extend(aside.map(|a| (a.path, Some(Ground::Aged))));
            all.extend(starting.unwrap_or_default().into_iter().map(|p| (p, None)));
            let ws = folders.workspace().to_path_buf();
            // A cycle by hand may have made it anew since this poll looked.
            if whole && (closed || !ws.exists() || old(&ws, None)) {
                let ground = if closed { Ground::Closed } else { Ground::Aged };
                all.push((ws, Some(ground)));
                let beside = [Some(folders.images()), Some(folders.state())];
                let scratch = folders.scratch().map(Path::to_path_buf);
                all.extend(
                    beside
                        .into_iter()
                        .chain([scratch])
                        .flatten()
                        .map(|p| (p, None)),
                );
            }
        }
        if whole {
            all.extend(killed.iter().map(|k| (k.path.clone(), None)));
        }
        let mut said = false;
        for (e, ground) in all {
            let gone = match ground {
                Some(ground) => right.remove_tree(&e, ground).map(|went| match went {
                    Went::Aside(at) => {
                        let shown = at.strip_prefix(&self.home).unwrap_or(&at).display();
                        log.push(format!(
                            "the workspace of #{n} is not on record as the one of its last cycle, so it may be earlier work: it is kept at {shown} and goes by its age"
                        ));
                        false
                    }
                    went => went == Went::Gone,
                }),
                None => right.remove(&e),
            };
            match gone {
                Ok(gone) => said |= gone,
                Err(why) => {
                    let shown = e.strip_prefix(&self.home).unwrap_or(&e).display();
                    log.push(format!("WARN: could not remove {shown} of #{n} ({why})"));
                    return;
                }
            }
        }
        let names = if whole { self.leftovers(n) } else { Vec::new() };
        for e in &names {
            let shown = e.strip_prefix(&self.home).unwrap_or(e);
            let m = match std::fs::symlink_metadata(e) {
                Ok(m) => m,
                Err(x) if x.kind() == std::io::ErrorKind::NotFound => continue,
                // A name that cannot be looked at may still be there.
                Err(x) => {
                    log.push(format!(
                        "WARN: could not look at {} of #{n} ({x})",
                        shown.display()
                    ));
                    said = false;
                    break;
                }
            };
            let gone = if m.is_dir() {
                std::fs::remove_dir_all(e)
            } else {
                std::fs::remove_file(e)
            };
            if gone.is_ok() {
                said = true;
            } else {
                log.push(format!(
                    "WARN: could not remove {} of #{n}",
                    shown.display()
                ));
                said = false;
                break;
            }
        }
        if said {
            if let Some(line) = a.get("log").and_then(Value::as_str) {
                log.push(line.to_string());
            }
        }
    }
}
