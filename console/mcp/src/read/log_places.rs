//! Who reads a log, and how many log answers are in memory ("A slow reader
//! holds nobody back" in the specification). To read and mask a log there is
//! one turn, which goes round by key and is given back before the answer is
//! sent. An answer is counted from its turn until its last byte is sent. Who masks
//! a log for its size alone takes a turn too, but has no such answer.
//!
//! A turn can take longer than a read waits. So a key that is sent away with
//! `busy` has a claim: it stays in the line for a while, and a key that had its
//! turn later does not get the next one meanwhile. A claim that runs out counts
//! as a turn, so nobody holds the others off with claims.

use super::refusal::Refusal;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Log answers in memory at once.
const ANSWERS: usize = 8;
/// Of these for one key.
const OF_ONE_KEY: usize = 2;
/// How long a read waits for its turn.
const WAIT: Duration = Duration::from_secs(3);
/// How long a claim holds: the 5 s of `Retry-After`, and as long as a read
/// waits to connect again.
const CLAIM: Duration = Duration::from_secs(5 + WAIT.as_secs());
/// The keys that are remembered: as many as there can be.
const KEYS: usize = 64;

pub struct LogPlaces {
    state: Mutex<State>,
    /// A turn was given back, or another one is the next.
    changed: Condvar,
    wait: Duration,
}

/// Each key by its id.
#[derive(Default)]
struct State {
    is_masking: bool,
    /// The key of each answer in memory.
    answers: Vec<String>,
    /// The keys that want a turn, each once, the first that came first.
    line: Vec<Wants>,
    /// The keys that had a turn, the latest last.
    had: Vec<String>,
}

struct Wants {
    id: String,
    /// When its claim runs out. None while a read of it waits.
    claim: Option<Instant>,
}

/// The turn to read and mask a log. Dropped, it is the next one's.
pub(super) struct Turn<'a>(&'a LogPlaces);

/// The place of an answer in memory, to keep until its last byte is sent.
pub(super) struct Held<'a> {
    places: &'a LogPlaces,
    id: String,
}

impl Default for LogPlaces {
    fn default() -> LogPlaces {
        LogPlaces::new(WAIT)
    }
}

impl State {
    fn has_room(&self, id: &str) -> Result<(), Refusal> {
        if self.answers.iter().filter(|one| *one == id).count() >= OF_ONE_KEY {
            Err(Refusal::TooMany)
        } else if self.answers.len() >= ANSWERS {
            Err(Refusal::Busy)
        } else {
            Ok(())
        }
    }

    /// A read of the key `id` comes and waits, or is refused at once. A key
    /// waits with one read at a time.
    fn come(&mut self, id: &str, answers: bool, now: Instant) -> Result<(), Refusal> {
        self.end_claims(now);
        // Before the room: a claim over the read that waits would let in a third.
        if self
            .line
            .iter()
            .any(|one| one.id == id && one.claim.is_none())
        {
            return Err(Refusal::TooMany);
        }
        if let Some(why) = self.has_room(id).err().filter(|_| answers) {
            return Err(self.send_away(id, why, now));
        }
        match self.line.iter_mut().find(|one| one.id == id) {
            Some(one) => one.claim = None,
            None => self.line.push(Wants {
                id: id.to_string(),
                claim: None,
            }),
        }
        Ok(())
    }

    /// What becomes of the waiting read of `id`; None while it is to wait on.
    fn turn(&mut self, id: &str, answers: bool, now: Instant) -> Option<Result<(), Refusal>> {
        self.end_claims(now);
        if self.is_masking || self.next() != Some(id) {
            return None;
        }
        // Others had their turns since this one came.
        if let Some(why) = self.has_room(id).err().filter(|_| answers) {
            return Some(Err(self.send_away(id, why, now)));
        }
        self.is_masking = true;
        if answers {
            self.answers.push(id.to_string());
        }
        self.line.retain(|one| one.id != id);
        self.has_had(id);
        Some(Ok(()))
    }

    /// The read of `id` is refused. Only `busy` gives a claim: the other is
    /// for what the key itself has open.
    fn send_away(&mut self, id: &str, why: Refusal, now: Instant) -> Refusal {
        let claim = Some(now + CLAIM);
        let at = self.line.iter().position(|one| one.id == id);
        match (&why, at) {
            (Refusal::Busy, Some(at)) => self.line[at].claim = claim,
            (Refusal::Busy, None) if self.line.len() < KEYS => {
                let id = id.to_string();
                self.line.push(Wants { id, claim });
            }
            _ => {}
        }
        why
    }

    /// A claim that has run out was its key's turn.
    fn end_claims(&mut self, now: Instant) {
        let is_over = |one: &mut Wants| one.claim.is_some_and(|until| until <= now);
        let over: Vec<Wants> = self.line.extract_if(.., is_over).collect();
        for one in over {
            self.has_had(&one.id);
        }
    }

    fn has_had(&mut self, id: &str) {
        self.had.retain(|one| one != id);
        self.had.push(id.to_string());
        if self.had.len() > KEYS {
            self.had.remove(0);
        }
    }

    /// Of those in the line, the key that had its turn longest ago. One that
    /// had none is before all that had one.
    fn next(&self) -> Option<&str> {
        let last = |one: &&Wants| self.had.iter().position(|id| *id == one.id);
        self.line.iter().min_by_key(last).map(|one| one.id.as_str())
    }

    /// When the first claim runs out.
    fn first_end(&self) -> Option<Instant> {
        self.line.iter().filter_map(|one| one.claim).min()
    }
}

impl LogPlaces {
    fn new(wait: Duration) -> LogPlaces {
        LogPlaces {
            state: Mutex::default(),
            changed: Condvar::new(),
            wait,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A turn for the key `id`, waited for, and the place of its answer.
    pub(super) fn take(&self, id: &str) -> Result<(Turn<'_>, Held<'_>), Refusal> {
        let turn = self.wait_for(id, true)?;
        let id = id.to_string();
        Ok((turn, Held { places: self, id }))
    }

    /// A turn for the key `id` whose answer holds nothing of the log.
    pub(super) fn take_for_size(&self, id: &str) -> Result<Turn<'_>, Refusal> {
        self.wait_for(id, false)
    }

    /// `answers` says whether the log is in the answer, so that it needs room.
    fn wait_for(&self, id: &str, answers: bool) -> Result<Turn<'_>, Refusal> {
        let until = Instant::now() + self.wait;
        let mut state = self.state();
        state.come(id, answers, Instant::now())?;
        let said = loop {
            let now = Instant::now();
            if let Some(said) = state.turn(id, answers, now) {
                break said;
            }
            if now >= until {
                break Err(state.send_away(id, Refusal::Busy, now));
            }
            // Nobody wakes this one when a claim before it runs out.
            let wake = state.first_end().map_or(until, |end| end.min(until));
            let woken = self.changed.wait_timeout(state, wake - now);
            state = woken.unwrap_or_else(PoisonError::into_inner).0;
        };
        // Without this one another may be the next.
        self.changed.notify_all();
        said.map(|()| Turn(self))
    }

    /// The answers in memory and the keys that wait.
    #[cfg(test)]
    pub(super) fn counts(&self) -> (usize, usize) {
        let state = self.state();
        let waiting = state.line.iter().filter(|one| one.claim.is_none());
        (state.answers.len(), waiting.count())
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.state().is_masking = false;
        self.0.changed.notify_all();
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut state = self.places.state();
        if let Some(at) = state.answers.iter().position(|one| *one == self.id) {
            state.answers.swap_remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    const LONG: Duration = Duration::from_secs(60);

    fn refused(places: &LogPlaces, id: &str) -> Option<Refusal> {
        places.take(id).err()
    }

    /// Waits until this many keys wait for a turn.
    fn wait_until(places: &LogPlaces, waiting: usize) {
        let since = Instant::now();
        while places.counts().1 != waiting {
            assert!(since.elapsed() < LONG);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // Harm: slow readers fill the memory of the container, or one key takes
    // every place.
    #[test]
    fn a_key_has_two_answers_in_memory_and_all_keys_have_eight() {
        let places = LogPlaces::default();
        let mut held = Vec::new();
        for id in ["a", "b", "c", "d"] {
            for _ in 0..OF_ONE_KEY {
                // The turn is given back at once, the answer is kept.
                held.push(places.take(id).ok().unwrap().1);
            }
            assert_eq!(refused(&places, id), Some(Refusal::TooMany));
        }
        assert_eq!(held.len(), ANSWERS);
        assert_eq!(refused(&places, "e"), Some(Refusal::Busy));
        drop(held.remove(2));
        assert_eq!(places.counts(), (ANSWERS - 1, 0));
        assert_eq!(refused(&places, "a"), Some(Refusal::TooMany));
        held.push(places.take("e").ok().unwrap().1);
        assert_eq!(refused(&places, "b"), Some(Refusal::Busy));
        held.clear();
        assert_eq!(places.counts(), (0, 0));
    }

    // Harm: the places that were free when a read came are gone when its turn
    // comes, and there are more answers in memory than the bound.
    #[test]
    fn the_places_are_counted_again_when_the_turn_comes() {
        let places = LogPlaces::new(LONG);
        let mut held: Vec<_> = ["a", "a", "b", "b", "c", "c"]
            .map(|id| places.take(id).ok().unwrap().1)
            .into();
        let (turn, last) = places.take("d").ok().unwrap();
        held.push(last);
        std::thread::scope(|all| {
            let waits = ["e", "f"].map(|id| {
                let places = &places;
                all.spawn(move || places.take(id).map(|(_, held)| held))
            });
            wait_until(&places, 2);
            drop(turn);
            let got = waits.map(|one| one.join().unwrap());
            assert_eq!(got.iter().filter(|one| one.is_ok()).count(), 1);
            let refused = got.iter().find_map(|one| one.as_ref().err());
            assert_eq!(refused, Some(&Refusal::Busy));
            assert_eq!(places.counts(), (ANSWERS, 0));
        });
    }

    // Harm: a key that asks again at once keeps the logs from all others.
    #[test]
    fn the_turn_goes_to_the_key_that_had_it_longest_ago() {
        let places = LogPlaces::new(LONG);
        // "a" had its turn after "b", and "c" had none.
        drop(places.take("b"));
        drop(places.take("a"));
        let (turn, held) = places.take("d").ok().unwrap();
        drop(held);
        let (order, had) = mpsc::channel();
        std::thread::scope(|all| {
            for (n, id) in ["d", "a", "b", "c"].into_iter().enumerate() {
                let (places, order) = (&places, order.clone());
                all.spawn(move || {
                    let turn = places.take(id).ok().unwrap();
                    order.send(id).unwrap();
                    drop(turn);
                });
                // So "d", which has the turn, is the first that waits.
                wait_until(places, n + 1);
            }
            drop(turn);
        });
        drop(order);
        assert_eq!(had.iter().collect::<Vec<_>>(), ["c", "b", "a", "d"]);
    }

    // Harm: one key queues with many reads and has a turn for each.
    #[test]
    fn a_key_waits_with_one_read_and_not_for_ever() {
        let places = LogPlaces::new(Duration::from_millis(300));
        let (turn, held) = places.take("a").ok().unwrap();
        std::thread::scope(|all| {
            let since = Instant::now();
            let waits = all.spawn(|| refused(&places, "b"));
            wait_until(&places, 1);
            assert_eq!(refused(&places, "b"), Some(Refusal::TooMany));
            assert_eq!(waits.join().unwrap(), Some(Refusal::Busy));
            assert!(since.elapsed() >= Duration::from_millis(300));
        });
        assert_eq!(places.counts(), (1, 0));
        drop((turn, held));
        assert!(places.take("b").is_ok());
    }

    /// The line under a clock of the test's own, in seconds, with a mask that
    /// takes as long as the test says.
    struct Line {
        state: State,
        start: Instant,
    }

    impl Line {
        fn new() -> Line {
            Line {
                state: State::default(),
                start: Instant::now(),
            }
        }

        fn at(&self, second: u64) -> Instant {
            self.start + Duration::from_secs(second)
        }

        fn come(&mut self, id: &str, second: u64) -> Result<(), Refusal> {
            self.state.come(id, true, self.at(second))
        }

        fn turn(&mut self, id: &str, second: u64) -> Option<Result<(), Refusal>> {
            self.state.turn(id, true, self.at(second))
        }

        /// It comes and has the turn at once.
        #[track_caller]
        fn takes(&mut self, id: &str, second: u64) {
            assert_eq!(self.come(id, second), Ok(()), "{id}");
            assert_eq!(self.turn(id, second), Some(Ok(())), "{id}");
        }

        /// The mask is done and the answer is sent.
        fn done(&mut self) {
            self.state.is_masking = false;
            self.state.answers.clear();
        }

        /// It comes, waits its time and is refused.
        #[track_caller]
        fn waits_for_nothing(&mut self, id: &str, second: u64) {
            assert_eq!(self.come(id, second), Ok(()), "{id}");
            let end = second + WAIT.as_secs();
            for now in second..=end {
                assert_eq!(self.turn(id, now), None, "{id} at {now}");
            }
            let at = self.at(end);
            self.state.send_away(id, Refusal::Busy, at);
        }
    }

    /// Each of `polite` reads as a reader should: it waits, comes back 5 s
    /// after a refusal, and reads again 5 s after an answer. Each of `greedy`
    /// asks again at once, also while its read before is masked, and each of
    /// `idle` asks as soon as it has no claim and never comes back for one. The
    /// tries that every answer of the polite ones took, in 1000 seconds.
    fn tries(polite: &[&str], greedy: &[&str], idle: &[&str], mask: u64) -> Vec<Vec<u32>> {
        let mut line = Line::new();
        let mut ends = None;
        let all: Vec<&str> = [greedy, idle, polite].concat();
        // Since when each waits, when it comes again, and its tries so far.
        let mut since = vec![None; all.len()];
        let mut again = vec![0; all.len()];
        let mut tried = vec![0; all.len()];
        let mut answered = vec![Vec::new(); all.len()];
        for now in 0..1000 {
            if ends == Some(now) {
                line.done();
                ends = None;
            }
            for (n, id) in all.iter().enumerate() {
                if since[n].is_none() && again[n] <= now {
                    tried[n] += 1;
                    line.come(id, now).unwrap();
                    since[n] = Some(now);
                }
            }
            for (n, id) in all.iter().enumerate() {
                let Some(from) = since[n] else { continue };
                let pause = if polite.contains(id) { 5 } else { 0 };
                if let Some(said) = line.turn(id, now) {
                    said.unwrap();
                    ends = Some(now + mask);
                    answered[n].push(std::mem::take(&mut tried[n]));
                    let masked = if greedy.contains(id) { 0 } else { mask };
                    (since[n], again[n]) = (None, now + masked + pause);
                } else if now - from >= WAIT.as_secs() {
                    let at = line.at(now);
                    line.state.send_away(id, Refusal::Busy, at);
                    let pause = if idle.contains(id) {
                        CLAIM.as_secs()
                    } else {
                        pause
                    };
                    (since[n], again[n]) = (None, now + pause);
                }
            }
        }
        answered.split_off(greedy.len() + idle.len())
    }

    // Harm: one reader keeps the logs from all others, when a log takes longer
    // to mask than a read waits.
    #[test]
    fn beside_a_greedy_key_a_second_one_is_answered_within_three_tries() {
        for mask in 1..=16 {
            let answered = &tries(&["b"], &["a"], &[], mask)[0];
            assert!(answered.len() > 20, "{mask} s: {answered:?}");
            assert!(answered.iter().all(|n| *n <= 3), "{mask} s: {answered:?}");
        }
    }

    // Harm: two keys that are both refused keep the turn from each other.
    #[test]
    fn two_keys_that_were_both_refused_are_both_answered() {
        for mask in [1, 4, 7, 10] {
            for answered in tries(&["b", "c"], &["a"], &[], mask) {
                assert!(answered.len() > 15, "{mask} s: {answered:?}");
                assert!(answered.iter().all(|n| *n <= 4), "{mask} s: {answered:?}");
            }
        }
    }

    // Harm: a key that asks and never comes back holds the others off.
    #[test]
    fn a_key_that_leaves_its_claims_holds_the_others_off_for_one_turn_each() {
        for mask in [1, 4, 7, 10] {
            for answered in tries(&["b", "c"], &["a"], &["m"], mask) {
                assert!(answered.len() > 10, "{mask} s: {answered:?}");
                assert!(answered.iter().all(|n| *n <= 6), "{mask} s: {answered:?}");
            }
        }
    }

    #[test]
    fn a_claim_holds_until_its_key_can_be_back_and_no_longer() {
        let mut line = Line::new();
        line.takes("a", 0);
        line.waits_for_nothing("b", 1);
        line.done();
        // Refused in second 4, it may come until second 12.
        assert_eq!(line.come("a", 5), Ok(()));
        assert_eq!(line.turn("a", 11), None);
        assert_eq!(line.state.first_end(), Some(line.at(12)));
        assert_eq!(line.turn("a", 12), Some(Ok(())));
        line.done();
        // It was its turn: "c", which had none, and "a" are before it now.
        line.come("b", 13).unwrap();
        line.come("c", 13).unwrap();
        assert_eq!(line.turn("b", 13), None);
        assert_eq!(line.turn("c", 13), Some(Ok(())));
    }

    // Harm: the key that asks at once has the turn before the refused one is
    // back.
    #[test]
    fn a_read_that_was_refused_has_the_next_turn_when_it_comes_back() {
        let places = LogPlaces::new(Duration::from_millis(100));
        let (turn, held) = places.take("a").ok().unwrap();
        assert_eq!(refused(&places, "b"), Some(Refusal::Busy));
        drop((turn, held));
        assert_eq!(refused(&places, "a"), Some(Refusal::Busy));
        assert!(places.take("b").is_ok());
        assert!(places.take("a").is_ok());
    }

    // Harm: a key whose slow reader holds its answers is told no run, or the size of a
    // log is taken while another log is masked.
    #[test]
    fn a_size_needs_a_turn_and_no_room() {
        let places = LogPlaces::new(Duration::from_millis(100));
        let full = [0; ANSWERS].map(|_| "a".to_string());
        places.state().answers.extend(full.clone());
        let sized = places.take_for_size("a").ok().unwrap();
        assert_eq!(places.state().answers, full);
        let second = places.take_for_size("b").map(drop);
        assert_eq!(second, Err(Refusal::Busy));
        drop(sized);
        assert!(places.take_for_size("b").is_ok());
        assert_eq!(refused(&places, "a"), Some(Refusal::TooMany));
    }

    #[test]
    fn a_claim_is_for_one_turn() {
        let mut line = Line::new();
        line.takes("a", 0);
        line.waits_for_nothing("b", 1);
        line.done();
        line.takes("b", 9);
        assert!(line.state.line.is_empty());
        line.done();
        line.takes("a", 10);
    }

    // Harm: with the memory full, the keys that hold it take each place that
    // comes free.
    #[test]
    fn a_key_refused_for_the_memory_has_a_claim_and_one_with_too_many_has_none() {
        let mut line = Line::new();
        for id in ["a", "a", "c", "c", "d", "d", "e", "e"] {
            line.takes(id, 0);
            line.state.is_masking = false;
        }
        assert_eq!(line.come("a", 1), Err(Refusal::TooMany));
        assert!(line.state.line.is_empty());
        assert_eq!(line.come("b", 1), Err(Refusal::Busy));
        line.state.answers.remove(0);
        assert_eq!(line.come("a", 2), Ok(()));
        assert_eq!(line.turn("a", 2), None);
        line.takes("b", 3);
    }

    // Harm: keys that are made and removed fill the memory with claims.
    #[test]
    fn there_are_no_more_claims_than_keys() {
        let mut line = Line::new();
        line.state.answers = vec!["a".to_string(); ANSWERS];
        for n in 0..3 * KEYS {
            assert_eq!(line.come(&format!("{n}"), 0), Err(Refusal::Busy));
        }
        assert_eq!(line.state.line.len(), KEYS);
        line.state.answers.clear();
        line.takes("a", CLAIM.as_secs());
        assert_eq!(line.state.line.len(), 0);
        assert_eq!(line.state.had.len(), KEYS);
    }

    // Harm: a read that waits behind a claim sleeps on when it has run out.
    #[test]
    fn a_read_that_waits_has_its_turn_when_the_claim_before_it_runs_out() {
        let places = LogPlaces::new(LONG);
        drop(places.take("a"));
        let soon = Instant::now() + Duration::from_millis(200);
        places.state().line.push(Wants {
            id: "b".to_string(),
            claim: Some(soon),
        });
        assert!(places.take("a").is_ok());
        let late = Instant::now();
        assert!(late >= soon && late < soon + LONG / 2);
    }

    // Harm: a read that stops in the middle ends all reads of logs.
    #[test]
    fn a_turn_and_a_place_come_back_from_a_thread_that_panics() {
        let places = LogPlaces::new(Duration::from_millis(100));
        std::thread::scope(|all| {
            let stops = all.spawn(|| {
                let _both = places.take("a").ok().unwrap();
                std::panic::resume_unwind(Box::new("stops"));
            });
            assert!(stops.join().is_err());
        });
        assert_eq!(places.counts(), (0, 0));
        assert!(places.take("a").is_ok());
    }

    // Harm: with the memory full a key waits with two reads and more, and each
    // is one that others wait for.
    #[test]
    fn a_second_read_of_a_key_is_too_many_also_while_there_is_no_room() {
        let mut line = Line::new();
        for id in ["a", "a", "c", "c", "d", "d", "e"] {
            line.takes(id, 0);
            line.state.is_masking = false;
        }
        line.takes("e", 0);
        assert_eq!(line.come("b", 1), Err(Refusal::Busy));
        line.state.answers.pop();
        assert_eq!(line.come("b", 1), Ok(()));
        line.state.answers.push("e".to_string());
        assert_eq!(line.come("b", 1), Err(Refusal::TooMany));
        line.state.answers.pop();
        assert_eq!(line.come("b", 1), Err(Refusal::TooMany));
    }
}
