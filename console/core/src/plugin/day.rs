//! Core's own day book of model tokens: what the runs of one plugin have
//! asked the model today, the UTC day, kept in one JSON file under
//! `state` (`State::PluginDay`, `state/plugin-day.json`). It is a twin of
//! `crate::ledger::FileLedger`: a write holds `state/plugin-day.lock`,
//! reads the file whole, changes it and replaces it atomically.
//!
//! The day of one plugin is 50 times its run's `model:`
//! grant. A run reserves the tokens a chat holds, its prompt's tokens
//! beside its ask, before it is forwarded, and settles them with the
//! answer's tokens after; an unsettled hold is
//! charged whole once it is older than the longest model call plus a
//! margin, when the book is next opened, and a charge is never given
//! back. A day, a lock timeout, a missing state directory and a file
//! that is not whole JSON of this shape each answer the same way: the
//! call is refused as `budget`. Nothing here ever allows on the book's
//! own account, and a file this tehas cannot read is never reset.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::file::{write_atomic, Temp};
use crate::home::{Home, State};
use crate::lock::Held;

/// The version of the file's shape.
const VERSION: u32 = 1;
/// How long a write waits for another to finish.
const WAIT: Duration = Duration::from_secs(5);
/// The pause between two tries of the lock.
const STEP: Duration = Duration::from_millis(10);
/// The day of one plugin, times its run's `model:` grant.
const DAY_MULTIPLE: u64 = 50;
/// The longest a hold may stand open: the longest `model.chat` of part
/// 1.4, plus a minute of margin for the answer on its way back. Past it
/// the run that held it is gone, and the next open charges it whole.
const STALE: Duration = Duration::from_secs(300 + 60);
/// The seconds in a day, for the UTC date of a moment.
const SECS_PER_DAY: i64 = 86_400;

/// The day book of one tehas home. A handle reads and writes the book's
/// file: it holds no spend of its own, so a restart opens the same day
/// again.
#[derive(Debug)]
pub struct DayBook {
    file: PathBuf,
    lock: PathBuf,
    wait: Duration,
}

/// Why the day refused a call. Every refusal refuses as `budget`: the
/// book never lets a call through on its own account, whether the day
/// was passed or the book could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayRefusal {
    why: String,
}

impl DayRefusal {
    fn new(why: impl Into<String>) -> DayRefusal {
        DayRefusal { why: why.into() }
    }
}

impl fmt::Display for DayRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.why)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    version: u32,
    /// The day the counts are of, as a UTC date: `YYYY-MM-DD`.
    day: String,
    /// Settled tokens per plugin.
    spent: BTreeMap<String, u64>,
    /// Chats reserved and not yet settled.
    holds: Vec<HoldRow>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HoldRow {
    key: u64,
    plugin: String,
    tokens: u64,
    /// Seconds since the Unix epoch, when the hold began.
    since: u64,
}

impl DayBook {
    /// The book of `home`, its day rolled and its stale holds charged as
    /// of now.
    pub fn open(home: &Home) -> DayBook {
        DayBook::open_at(home, SystemTime::now())
    }

    /// The book of `home` opened as of `now`: the same, on a caller's
    /// moment, which is what the laws ask and a test clock stands for.
    pub fn open_at(home: &Home, now: SystemTime) -> DayBook {
        let book = DayBook {
            file: home.state(State::PluginDay),
            lock: home.state(State::PluginDayLock),
            wait: WAIT,
        };
        // The roll and the charge are the open's own work; a book that
        // cannot be read now will say so, budget, at the next ask.
        let _ = book.change(&mut |_| ((), false), now);
        book
    }

    /// The same book with a write's wait for the lock of `wait`.
    pub fn with_wait(self, wait: Duration) -> DayBook {
        DayBook { wait, ..self }
    }

    /// Hold `tokens` of one plugin's day for a chat of `key`, before it
    /// is forwarded. The day of a run whose grant is `run_grant` tokens
    /// is 50 times that, charged with what the day holds
    /// already: Ok when the hold fits, a `budget` refusal when the day
    /// would be passed or the book cannot be read.
    pub fn reserve(
        &self,
        plugin: &str,
        run_grant: u32,
        key: u64,
        tokens: u64,
        now: SystemTime,
    ) -> Result<(), DayRefusal> {
        let passed = self.change(
            &mut |kept| {
                let cap = u64::from(run_grant).saturating_mul(DAY_MULTIPLE);
                let mut held = kept.spent.get(plugin).copied().unwrap_or(0);
                for hold in kept.holds.iter().filter(|h| h.plugin == plugin) {
                    held = held.saturating_add(hold.tokens);
                }
                if held.saturating_add(tokens) > cap {
                    return (
                        Some(format!(
                            "the day of {plugin} is passed: {} of its {} tokens are held and this call asks {}",
                            held, cap, tokens
                        )),
                        false,
                    );
                }
                kept.holds.push(HoldRow {
                    key,
                    plugin: plugin.to_string(),
                    tokens,
                    since: secs(now),
                });
                (None, true)
            },
            now,
        )?;
        match passed {
            None => Ok(()),
            Some(why) => Err(DayRefusal::new(why)),
        }
    }

    /// End the hold of `key`: what the answer used replaces the hold.
    /// A hold already charged whole at an open is gone, and a charge
    /// gives nothing back: settling a hold that is no longer there
    /// changes nothing.
    pub fn settle(&self, plugin: &str, key: u64, used: u64, now: SystemTime) {
        let _ = self.change(
            &mut |kept| match kept
                .holds
                .iter()
                .position(|h| h.key == key && h.plugin == plugin)
            {
                None => ((), false),
                Some(at) => {
                    kept.holds.remove(at);
                    let spent = kept
                        .spent
                        .get(plugin)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(used);
                    kept.spent.insert(plugin.to_string(), spent);
                    ((), true)
                }
            },
            now,
        );
    }

    /// What the day holds against one plugin, as the next write would
    /// see it: the book rolled to `now` first, so its settled tokens
    /// beside its open holds on the stored day, and on any other day
    /// the open holds alone, the settled count having started again at
    /// zero. A hold older than its stale margin counts whole here as at
    /// the open that would charge it. A book this tehas cannot read
    /// reads as all spent, never as free.
    pub fn spent_today(&self, plugin: &str, now: SystemTime) -> u64 {
        match self.read() {
            Ok(kept) => {
                let rolled = kept.day != day_name(now);
                let mut spent = if rolled {
                    0
                } else {
                    kept.spent.get(plugin).copied().unwrap_or(0)
                };
                for hold in kept.holds.iter().filter(|h| h.plugin == plugin) {
                    spent = spent.saturating_add(hold.tokens);
                }
                spent
            }
            Err(_) => u64::MAX,
        }
    }

    /// Change the kept file under its lock, rolling the day and charging
    /// stale holds first, and answer what `change` did. A file left as
    /// it was, roll and charge included, is not written.
    fn change<T>(
        &self,
        change: &mut dyn FnMut(&mut Kept) -> (T, bool),
        now: SystemTime,
    ) -> Result<T, DayRefusal> {
        let _held = self.locked()?;
        let mut kept = self.read()?;
        let rolled = roll(&mut kept, now);
        let (answer, changed) = change(&mut kept);
        if !(changed || rolled) {
            return Ok(answer);
        }
        let bytes = serde_json::to_vec(&kept).map_err(|_| unreadable())?;
        write_atomic(&self.file, &bytes, 0o600, &Temp::Pid).map_err(|_| {
            DayRefusal::new(format!(
                "{}: the day book cannot be written",
                self.file.display()
            ))
        })?;
        Ok(answer)
    }

    fn read(&self) -> Result<Kept, DayRefusal> {
        match fs::read(&self.file) {
            Ok(bytes) => serde_json::from_slice::<Kept>(&bytes)
                .ok()
                .filter(|k| k.version == VERSION)
                .ok_or_else(unreadable),
            Err(e) if e.kind() == ErrorKind::NotFound => match self.file.parent() {
                Some(dir) if dir.is_dir() => Ok(Kept {
                    version: VERSION,
                    ..Kept::default()
                }),
                _ => Err(DayRefusal::new(
                    "the day book has no directory to stand in; reinstall tehas",
                )),
            },
            Err(e) => Err(DayRefusal::new(format!("the day book cannot be read: {e}"))),
        }
    }

    /// The lock, held until the value drops; a refusal past the wait.
    fn locked(&self) -> Result<Held, DayRefusal> {
        if !self.lock.parent().is_some_and(|d| d.is_dir()) {
            return Err(DayRefusal::new(
                "the day book has no directory to stand in; reinstall tehas",
            ));
        }
        let mut f = File::create(&self.lock)
            .map_err(|e| DayRefusal::new(format!("the day book's lock cannot be opened: {e}")))?;
        let started = std::time::Instant::now();
        loop {
            match Held::try_take(f) {
                Ok(held) => return Ok(held),
                Err((TryLockError::WouldBlock, back)) if started.elapsed() < self.wait => {
                    f = back;
                    std::thread::sleep(STEP);
                }
                Err(_) => return Err(DayRefusal::new("the day book is locked past its wait")),
            }
        }
    }
}

fn unreadable() -> DayRefusal {
    DayRefusal::new("the day book is not whole JSON of this tehas; remove it and it starts empty")
}

/// Bring the counts to `now`: the UTC date, and the holds gone stale by
/// it. A day that is not today starts the spent counts again at zero and
/// keeps the holds still open: a chat open across the roll counts
/// against the new day while it is open, and its settle charges the new
/// day; a stale hold is still charged whole at the next open, now to the
/// new day. A hold older than [`STALE`] is charged whole. True when
/// anything changed.
fn roll(kept: &mut Kept, now: SystemTime) -> bool {
    let today = day_name(now);
    let rolled = kept.day != today;
    if rolled {
        kept.day = today;
        kept.spent = BTreeMap::new();
    }
    let now = secs(now);
    let stale = STALE.as_secs();
    let mut charged: BTreeMap<String, u64> = BTreeMap::new();
    let before = kept.holds.len();
    kept.holds.retain(|h| {
        if now.saturating_sub(h.since) > stale {
            *charged.entry(h.plugin.clone()).or_insert(0) += h.tokens;
            false
        } else {
            true
        }
    });
    for (plugin, tokens) in charged {
        *kept.spent.entry(plugin).or_insert(0) += tokens;
    }
    rolled || kept.holds.len() != before
}

fn secs(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The UTC date of a moment, `YYYY-MM-DD`, from its days since the
/// epoch: the civil calendar, computed once here and by no one else.
fn day_name(now: SystemTime) -> String {
    let secs = secs(now) as i64;
    let days = secs.div_euclid(SECS_PER_DAY);
    // Days to civil, the civil-from-days of Howard Hinnant: no clock,
    // no table, no crate.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn the_day_name_is_the_utc_date() {
        assert_eq!(day_name(at(0)), "1970-01-01");
        assert_eq!(day_name(at(1_797_033_600)), "2026-12-12");
        assert_eq!(day_name(at(1_797_119_999)), "2026-12-12");
        assert_eq!(day_name(at(1_797_120_000)), "2026-12-13");
        assert_eq!(day_name(at(1_797_033_599)), "2026-12-11");
        // A leap day, and the year a century that is not.
        assert_eq!(day_name(at(1_709_030_400)), "2024-02-27");
        assert_eq!(day_name(at(1_546_300_800)), "2019-01-01");
    }
}
