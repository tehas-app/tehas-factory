//! What the server says of its requests ("The access log" in the
//! specification). It has no file to write into. Each log that it is about to
//! give goes to the part on the host as a line of its standard output, and the
//! answer waits until a line of its standard input says that this is on the
//! disk. All else is counted here and said once a minute, so a stranger's
//! requests make no line each.
//!
//! No address, header or parameter of a client is in a line: the words are those
//! of [`tehas_core::read_access`].

use super::refusal::Refusal;
use super::routes::Route;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tehas_core::read_access::{line_of, Kept, KeyId, Kind, LogWord, RouteWord, RunId, Seen, Told};

/// How long an answer waits for the host's word.
const KEPT_WITHIN: Duration = Duration::from_secs(5);
/// How long the counts are gathered.
const EVERY: Duration = Duration::from_secs(60);
/// The logs of one key that are counted each on its own in a minute. The host
/// writes no more of them to the journal.
const LOGS_OF_A_KEY: usize = 64;
/// The logs that wait to be said.
const WAITING: usize = 64;

impl Route {
    /// The word for it in a line.
    pub(super) fn said(self) -> Option<RouteWord> {
        RouteWord::of(self.schema())
    }
}

impl Refusal {
    /// Of a request with no good key.
    pub(super) fn seen(&self) -> Seen {
        Seen {
            status: self.status(),
            refused: Kind::of(self.kind()),
            ..Seen::default()
        }
    }
}

/// Says that a log is about to be given, and whether that is on the disk.
type Keep = Box<dyn Fn(&KeyId, &RunId, LogWord) -> bool + Send + Sync>;

/// The requests of a minute, those that are alike as one with their count and
/// the longest in milliseconds.
#[derive(Default)]
struct Tally {
    alike: BTreeMap<Seen, (u64, u64)>,
    closed: u64,
}

impl Tally {
    fn add(&mut self, mut seen: Seen, longest: u64) {
        if seen.log.is_some() && !self.alike.contains_key(&seen) {
            let same = |one: &&Seen| one.key == seen.key && one.log.is_some();
            if self.alike.keys().filter(same).count() >= LOGS_OF_A_KEY {
                seen.log = None;
            }
        }
        let of = self.alike.entry(seen).or_default();
        *of = (of.0 + 1, of.1.max(longest));
    }

    /// The lines of it, those without a run first: the host keeps the first ones
    /// of a key.
    fn lines(self) -> Vec<Told> {
        let count = |(seen, (count, longest))| Told::Count {
            seen,
            count,
            longest,
        };
        let (named, plain): (Vec<_>, Vec<_>) = self
            .alike
            .into_iter()
            .partition(|(seen, _)| seen.log.is_some());
        let mut lines: Vec<Told> = plain.into_iter().chain(named).map(count).collect();
        lines.extend((self.closed > 0).then_some(Told::Closed { count: self.closed }));
        lines
    }
}

pub struct AccessLog {
    tally: Arc<Mutex<Tally>>,
    keep: Keep,
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AccessLog {
    /// One that asks `keep` of each log.
    #[cfg(test)]
    pub(super) fn of(
        keep: impl Fn(&KeyId, &RunId, LogWord) -> bool + Send + Sync + 'static,
    ) -> Self {
        AccessLog {
            tally: Arc::default(),
            keep: Box::new(keep),
        }
    }

    /// The one that says it to the host.
    pub fn to_the_host(
        says: impl Write + Send + 'static,
        hears: impl BufRead + Send + 'static,
    ) -> std::io::Result<AccessLog> {
        AccessLog::with(says, hears, EVERY, KEPT_WITHIN)
    }

    fn with(
        says: impl Write + Send + 'static,
        hears: impl BufRead + Send + 'static,
        every: Duration,
        within: Duration,
    ) -> std::io::Result<AccessLog> {
        let tally = Arc::new(Mutex::new(Tally::default()));
        let waiting = Arc::new(Waiting::default());
        let (tell, told) = mpsc::sync_channel(WAITING);
        let start = |name: &str| std::thread::Builder::new().name(name.to_string());
        let (counts, answers) = (Arc::clone(&tally), Arc::clone(&waiting));
        start("says").spawn(move || say(says, &told, &counts, every))?;
        start("hears").spawn(move || answers.hear(hears))?;
        let next = AtomicU64::new(0);
        let keep = move |key: &KeyId, run: &RunId, file: LogWord| {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let (key, run) = (key.clone(), run.clone());
            waiting.ask(&tell, Told::Read { n, key, run, file }, n, within)
        };
        Ok(AccessLog {
            tally,
            keep: Box::new(keep),
        })
    }

    /// Whether the log that is about to be given is on the disk.
    pub(super) fn keeps(&self, key: &KeyId, run: &RunId, file: LogWord) -> bool {
        (self.keep)(key, run, file)
    }

    /// Count a request that had an answer.
    pub(super) fn add(&self, seen: Seen, took: Duration) {
        let took = u64::try_from(took.as_millis()).unwrap_or(u64::MAX);
        locked(&self.tally).add(seen, took);
    }

    /// Count a connection that is closed with no answer.
    pub(super) fn closed(&self) {
        locked(&self.tally).closed += 1;
    }

    #[cfg(test)]
    pub(super) fn lines(&self) -> Vec<Told> {
        std::mem::take(&mut *locked(&self.tally)).lines()
    }
}

/// The logs that wait for the host's word, by their number. None once the host
/// says nothing more.
struct Waiting(Mutex<Option<HashMap<u64, Sender<bool>>>>);

impl Default for Waiting {
    fn default() -> Waiting {
        Waiting(Mutex::new(Some(HashMap::new())))
    }
}

impl Waiting {
    fn ask(&self, tell: &SyncSender<Told>, told: Told, n: u64, within: Duration) -> bool {
        let (word, heard) = mpsc::channel();
        match &mut *locked(&self.0) {
            Some(all) => all.insert(n, word),
            None => return false,
        };
        let is_kept = tell.try_send(told).is_ok() && heard.recv_timeout(within) == Ok(true);
        if let Some(all) = &mut *locked(&self.0) {
            all.remove(&n);
        }
        is_kept
    }

    fn hear(&self, hears: impl BufRead) {
        for line in hears.lines() {
            let Ok(line) = line else { break };
            let Ok(Kept { n, kept }) = serde_json::from_str(&line) else {
                continue;
            };
            let word = locked(&self.0).as_mut().and_then(|all| all.remove(&n));
            if let Some(word) = word {
                let _ = word.send(kept);
            }
        }
        *locked(&self.0) = None;
    }
}

/// Say each log as it comes, and the counts once in `every`. It ends when nobody
/// takes its lines, and then no log is given.
fn say(mut says: impl Write, told: &Receiver<Told>, tally: &Mutex<Tally>, every: Duration) {
    let mut next = Instant::now() + every;
    let mut put = |told: &Told| says.write_all(&line_of(told)).and_then(|()| says.flush());
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        let done = match told.recv_timeout(wait) {
            Ok(told) => put(&told),
            Err(RecvTimeoutError::Timeout) => Ok(()),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if done.is_err() {
            return;
        }
        if Instant::now() >= next {
            let lines = std::mem::take(&mut *locked(tally)).lines();
            if lines.iter().try_for_each(&mut put).is_err() {
                return;
            }
            next = Instant::now() + every;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, PipeReader, PipeWriter};

    const LONG: Duration = Duration::from_secs(60);

    fn key(n: u32) -> KeyId {
        KeyId::of(&format!("{n:08x}")).unwrap()
    }

    fn run(n: u32) -> RunId {
        RunId::of(&format!("work-{}-1792485967", 1000 + n)).unwrap()
    }

    fn err() -> LogWord {
        LogWord::of("err").unwrap()
    }

    fn told(line: &str) -> Told {
        serde_json::from_str(line).unwrap()
    }

    /// The server's end with the times given, and the host's: what it reads and
    /// what it writes.
    fn both(every: Duration, within: Duration) -> (AccessLog, BufReader<PipeReader>, PipeWriter) {
        let (reads, says) = std::io::pipe().unwrap();
        let (hears, writes) = std::io::pipe().unwrap();
        let log = AccessLog::with(says, BufReader::new(hears), every, within).unwrap();
        (log, BufReader::new(reads), writes)
    }

    fn next(reads: &mut impl BufRead) -> Told {
        let mut line = String::new();
        reads.read_line(&mut line).unwrap();
        told(&line)
    }

    // Harm: the log is given before it is written down who read it, or on the
    // word that another one is.
    #[test]
    fn a_log_waits_for_its_own_word_of_the_host() {
        let (log, mut reads, mut writes) = both(LONG, LONG);
        std::thread::scope(|all| {
            let one = all.spawn(|| log.keeps(&key(1), &run(1), err()));
            let first = next(&mut reads);
            let two = all.spawn(|| log.keeps(&key(2), &run(2), err()));
            let second = next(&mut reads);
            let of = |told: &Told| match told {
                Told::Read { n, key, .. } => (*n, key.clone()),
                other => panic!("{other:?}"),
            };
            let ((a, of_one), (b, of_two)) = (of(&first), of(&second));
            assert_eq!((of_one, of_two), (key(1), key(2)));
            writes.write_all(b"yes\n\n").unwrap();
            for (n, kept) in [(99, true), (b, true)] {
                writes.write_all(&line_of(&Kept { n, kept })).unwrap();
            }
            assert!(two.join().unwrap());
            assert!(!one.is_finished());
            writes
                .write_all(&line_of(&Kept { n: a, kept: false }))
                .unwrap();
            assert!(!one.join().unwrap());
        });
    }

    #[test]
    fn a_host_that_says_nothing_or_is_gone_keeps_no_log() {
        let (log, reads, writes) = both(LONG, Duration::from_millis(50));
        assert!(!log.keeps(&key(1), &run(1), err()));
        drop(writes);
        let (log, _reads, writes) = both(LONG, LONG);
        std::thread::scope(|all| {
            let waits = all.spawn(|| log.keeps(&key(1), &run(1), err()));
            drop(writes);
            assert!(!waits.join().unwrap());
        });
        assert!(!log.keeps(&key(1), &run(1), err()));
        drop(reads);
    }

    // Harm: a stranger fills the disk with a line for each request.
    #[test]
    fn what_is_alike_in_a_minute_is_one_line_with_a_count() {
        let (log, mut reads, _writes) = both(Duration::from_millis(500), LONG);
        for n in 0..10_000 {
            log.add(Refusal::NoKey.seen(), Duration::from_millis(n % 7));
            log.add(Refusal::BadRequest.seen(), Duration::ZERO);
        }
        for _ in 0..3 {
            log.closed();
        }
        // All of it was counted within one period, or it is in more lines.
        let mut counts = BTreeMap::new();
        let mut lines = 0;
        while counts.values().sum::<u64>() < 20_003 {
            lines += 1;
            match next(&mut reads) {
                Told::Count { seen, count, .. } => {
                    *counts.entry(seen.refused).or_default() += count
                }
                Told::Closed { count } => *counts.entry(None).or_default() += count,
                other => panic!("{other:?}"),
            }
        }
        assert!(lines <= 9, "{lines} lines");
        let of = |word| counts[&Kind::of(word)];
        assert_eq!(
            (of("no-key"), of("bad-request"), counts[&None]),
            (10_000, 10_000, 3)
        );
    }

    // Harm: a key that asks for every log fills the memory of the container.
    #[test]
    fn the_logs_of_a_key_that_are_counted_apart_have_a_bound() {
        let mut tally = Tally::default();
        let seen = |of: u32, n: u32| Seen {
            key: Some(key(of)),
            route: Route::Log.said(),
            log: Some((run(n), err())),
            status: 200,
            refused: None,
        };
        for n in 0..500 {
            tally.add(seen(1, n), 1);
            tally.add(seen(1, 0), u64::from(n));
        }
        tally.add(seen(2, 1), 1);
        let lines = tally.lines();
        assert_eq!(lines.len(), LOGS_OF_A_KEY + 2);
        // First the rest of them, which names no run.
        let Told::Count {
            seen: first, count, ..
        } = &lines[0]
        else {
            panic!("{:?}", lines[0]);
        };
        assert_eq!((&first.log, *count), (&None, 500 - LOGS_OF_A_KEY as u64));
        let zero = lines.iter().find(
            |line| matches!(line, Told::Count { seen, .. } if seen.log == Some((run(0), err()))),
        );
        let Some(Told::Count { count, longest, .. }) = zero else {
            panic!("no line of the first");
        };
        assert_eq!((*count, *longest), (501, 499));
    }

    // Harm: a new route or refusal is in no line, or in a wrong one.
    #[test]
    fn the_words_of_the_routes_the_refusals_and_the_logs_are_the_servers_own() {
        let routes = Route::ALL.map(Route::schema);
        assert_eq!(RouteWord::ALL, routes);
        assert_eq!(LogWord::ALL, crate::logs::WORDS);
        let document = include_str!("../../../../api/read-problem.schema.json");
        let kinds: Vec<&str> = document
            .split('"')
            .filter_map(|text| Some(text.split_once(":factory:")?.1))
            // The first is the form of them all.
            .skip(1)
            .collect();
        assert_eq!(kinds, Kind::ALL);
    }
}
