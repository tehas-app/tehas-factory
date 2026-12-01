//! The one-shot carry of a live pause from the old control issue, for a
//! host whose instance still sets `TEHAS_CONTROL_ISSUE`.
//!
//! 2.0 makes pause the host flag alone: `tehas pause` and `tehas resume`.
//! A pause mark left on the control issue holds no cycle of itself, so
//! install.sh reads that issue once, before any unit starts, and carries a
//! live pause into the host flag: the mark on the issue, its last pause
//! event one that left the host paused, or a read which cannot be answered
//! (fail closed: a bad minute cannot silently un-pause a factory). The
//! flag is carried once: a flag already there holds every start, and a
//! name beside it, the marker of the carry, says the carry has run once on
//! this host: a person who resumed made their choice, and a later run
//! reads nothing. `tehas resume` lifts what the carry wrote. A flag or a
//! marker which cannot be written ends install.sh with 69, before it
//! enables a unit and before the update's finish runs a follow-up: a
//! pause must never be dropped silently, and the next run carries again.
//!
//! install.sh runs this by `console update carry`, the newly installed
//! console and not the one the update started from: on a host's first
//! update onto this code the console in the home is the old one, which
//! knows no carry, while the script is always the new one. The setting is
//! read raw, from the environment or the instance file: the load's rules
//! stop knowing the name when the setting is retired, and the carry must
//! work before that and after it.

use super::{say, tell};
use std::env;
use std::fs;
use std::num::NonZeroU64;
use std::path::Path;
use tehas_core::events::pause_holds_marks;
use tehas_core::file::Temp;
use tehas_core::home::{Home, State};
use tehas_core::pause::read as read_flag;
use tehas_core::time::{iso, now};
use tehas_ports::{Act, HappenedKind, Mark, TicketKey, Tickets, Window, ALL_MAX};

/// Who writes the carried flag.
const BY: &str = "tehas update";

/// Why the carry holds, from the reads of the control issue.
#[derive(Debug, PartialEq, Eq)]
pub enum Why {
    /// The pause mark is on the issue now.
    On,
    /// The last pause event took the mark off, and `who` may not authorise
    /// work here. Empty when the event names nobody.
    RemovedBy(String),
    /// The last pause event applied the mark: nothing took it back.
    Applied,
    /// The issue, or its events, could not be read.
    Read,
}

/// What the reads of the control issue say about pausing: `Some` when the
/// host is held and the flag must be carried, `None` when nothing pauses.
/// Who lifted the mark decides (AGENTS.md rule 5), through
/// [`pause_holds_marks`]; an answer which cannot be read, and an issue
/// which is not there, hold the host. A `control` of no number names no
/// issue to read and returns `None` of itself: the setting is judged
/// before the ask, by [`run`]'s `judge`.
pub fn decide(
    tickets: &mut dyn Tickets,
    control: u64,
    allowed: &dyn Fn(&str) -> bool,
) -> Option<Why> {
    let key = NonZeroU64::new(control).map(TicketKey::Number)?;
    let pause = Mark::Act(Act::Pause);
    let Some((_, Ok(digest))) = tickets.several(std::slice::from_ref(&key)).pop() else {
        return Some(Why::Read);
    };
    if digest.marks.contains(&pause) {
        return Some(Why::On);
    }
    let kinds = [HappenedKind::Marked, HappenedKind::Unmarked];
    let Ok(read) = tickets.history(&key, Window::Whole(ALL_MAX), Some(&kinds)) else {
        return Some(Why::Read);
    };
    let (lifted, by) = pause_holds_marks(&read.items, allowed)?;
    Some(if lifted {
        Why::RemovedBy(by)
    } else {
        Why::Applied
    })
}

/// The carry, run by install.sh under the update's lock before any unit
/// starts. `tickets` reads the control issue, or is `None` when the
/// instance names no repository to ask: a live pause is then as
/// unanswerable as a read which failed, and carries. Nothing pauses, no
/// control issue is named, a flag is there already and the marker of an
/// earlier carry all keep the run as it was; a setting of no number
/// carries like a read which failed. Err says a flag which cannot be
/// written: the caller ends the run, so a pause is never dropped silently.
pub fn run(home: &Path, tickets: Option<Box<dyn Tickets>>) -> Result<(), String> {
    let home = Home::new(home);
    let file = home.state(State::Pause);
    let marker = home.state(State::PauseCarried);
    if marker.exists() || read_flag(&file).state != "none" {
        return Ok(());
    }
    let Some(raw) = control_setting() else {
        return Ok(());
    };
    let (name, control) = judge(&raw);
    let why = match control {
        Some(control) => {
            let list = env::var("TEHAS_ALLOWED_LABELERS").unwrap_or_default();
            let allowed = |who: &str| tehas_core::events::allowed_in(&list, who);
            match tickets {
                Some(mut tickets) => match decide(&mut *tickets, control, &allowed) {
                    Some(why) => why,
                    None => return Ok(()),
                },
                // No repository to ask: the issue cannot be read, which is
                // as good as a read which failed.
                None => Why::Read,
            }
        }
        // A setting of no number is as good as a read which failed.
        None => Why::Read,
    };
    write_flag(&file, &marker, &name, why)
}

/// `console update carry`: the one call install.sh makes before it enables
/// a unit, by the newly installed console. 69 says the flag of a live
/// pause could not be written, or the host's own settings are refused:
/// install.sh stops there, before the first install enables anything and
/// before the update's finish runs a follow-up, and the next run carries
/// again. 0 says this host needed no carry, or got one.
pub(crate) fn verb(tickets: &dyn Fn() -> Option<Box<dyn Tickets>>) -> u8 {
    let host = match super::host_or_refuse() {
        Ok(host) => host,
        Err(rc) => return rc,
    };
    match run(&host.home, tickets()) {
        Ok(()) => 0,
        Err(e) => {
            tell(&format!("update carry: {e}"));
            69
        }
    }
}

/// The setting as the carry judges it: the name to speak and the number to
/// ask, or `None` when the value names no issue to read.
fn judge(raw: &str) -> (String, Option<u64>) {
    match raw.parse::<u64>() {
        Ok(control) if control > 0 => (control.to_string(), Some(control)),
        _ => (String::from("?"), None),
    }
}

/// The flag, its bytes, the marker which says the carry has run, and the
/// words which say it is there. Err is the words of the failure for the
/// caller: the flag and the marker are written before anything is said, so
/// what is said is what is true.
fn write_flag(file: &Path, marker: &Path, name: &str, why: Why) -> Result<(), String> {
    let at = iso(now());
    // The word of the label belongs to the adapter's table (R1): the
    // reason of the ruling quotes it, so this builds it from its halves.
    let reason = format!("carried from tehas:{} on control issue #{name}", "pause");
    let doc = crate::holds::flag_bytes(BY, &at, &reason);
    let Some(dir) = file.parent() else {
        return Err(format!(
            "could not find the directory of {}",
            file.display()
        ));
    };
    if let Err(e) = fs::create_dir_all(dir) {
        return Err(format!(
            "could not create {}: {e}; the pause is not carried",
            dir.display()
        ));
    }
    if let Err(e) = tehas_core::file::write_atomic(file, doc.as_bytes(), 0o600, &Temp::Predictable)
    {
        return Err(format!(
            "could not write {}: {e}; the pause is not carried",
            file.display()
        ));
    }
    if let Err(e) = tehas_core::file::write_atomic(marker, b"", 0o600, &Temp::Predictable) {
        // The flag holds the host already; a lost marker would let a later
        // update carry again, which is the lesser harm and is said too.
        return Err(format!(
            "could not write {}: {e}; the host is held by the flag written, tehas resume lifts it",
            marker.display()
        ));
    }
    match why {
        Why::On => say(&format!(
            "update: the pause mark is on issue #{name}, which no longer pauses: the pause is carried to the host flag; tehas resume lifts it"
        )),
        Why::RemovedBy(_) | Why::Applied => say(&format!(
            "update: the last pause event on issue #{name} leaves it paused: the pause is carried to the host flag; tehas resume lifts it"
        )),
        Why::Read => tell(&format!(
            "update: issue #{name} could not be read: the pause is carried to the host flag so nothing starts; tehas resume lifts it"
        )),
    }
    say(&format!(
        "no new cycle starts on this host: {}",
        file.display()
    ));
    Ok(())
}

/// The raw `TEHAS_CONTROL_ISSUE`: what the load left in the environment,
/// else the line of the instance file, which the load may drop without
/// the carry losing its read. A name no file sets, or a value of spaces
/// only, is no setting.
fn control_setting() -> Option<String> {
    if let Ok(given) = env::var("TEHAS_CONTROL_ISSUE") {
        let given = given.trim();
        return (!given.is_empty()).then(|| given.to_string());
    }
    let dir = crate::settings::instance_dir(&crate::settings::this_environment());
    let text = fs::read_to_string(format!("{dir}/instance.env")).ok()?;
    setting_line(&text, "TEHAS_CONTROL_ISSUE")
}

/// The value `name` holds in an instance file, as its shell would: the
/// last line which sets it, its `export `, its trailing comment and one
/// pair of quotes off. A value of spaces only is no value.
fn setting_line(text: &str, name: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let Some(rest) = line.strip_prefix(name).and_then(|r| r.strip_prefix('=')) else {
            continue;
        };
        let value = rest.split('#').next().unwrap_or(rest).trim();
        let quoted = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')));
        let value = quoted.unwrap_or(value).trim();
        if !value.is_empty() {
            found = Some(value.to_string());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{judge, setting_line};

    const NAME: &str = "TEHAS_CONTROL_ISSUE";

    #[test]
    fn the_line_reads_as_its_shell_would() {
        let got = |text: &str| setting_line(text, NAME);
        assert_eq!(got("TEHAS_CONTROL_ISSUE=7\n").as_deref(), Some("7"));
        assert_eq!(got("export TEHAS_CONTROL_ISSUE=7\n").as_deref(), Some("7"));
        assert_eq!(
            got("  export  TEHAS_CONTROL_ISSUE=7\n").as_deref(),
            Some("7")
        );
        assert_eq!(got("TEHAS_CONTROL_ISSUE=\"7\"\n").as_deref(), Some("7"));
        assert_eq!(got("TEHAS_CONTROL_ISSUE='7'\n").as_deref(), Some("7"));
        assert_eq!(
            got("TEHAS_CONTROL_ISSUE=7 # the control issue\n").as_deref(),
            Some("7")
        );
        assert_eq!(
            got("# TEHAS_CONTROL_ISSUE=9\nTEHAS_CONTROL_ISSUE=7\n").as_deref(),
            Some("7")
        );
        // The last line wins, as the shell which runs the file has it.
        assert_eq!(
            got("TEHAS_CONTROL_ISSUE=1\nTEHAS_CONTROL_ISSUE=7\n").as_deref(),
            Some("7")
        );
        assert_eq!(got("TEHAS_REPO=acme/widget\n").as_deref(), None);
        assert_eq!(got("TEHAS_CONTROL_ISSUE=\n").as_deref(), None);
        assert_eq!(got("TEHAS_CONTROL_ISSUE=   \n").as_deref(), None);
        // A value which is no number is still the value the run judges.
        assert_eq!(got("TEHAS_CONTROL_ISSUE=7x\n").as_deref(), Some("7x"));
    }

    #[test]
    fn a_value_of_no_number_judges_like_a_read_which_failed() {
        assert_eq!(judge("7"), (String::from("7"), Some(7)));
        assert_eq!(judge("0"), (String::from("?"), None));
        assert_eq!(judge("7x"), (String::from("?"), None));
        assert_eq!(judge(" "), (String::from("?"), None));
    }
}
