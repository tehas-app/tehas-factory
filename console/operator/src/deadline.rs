//! The deadline of a host call (H2). Epoch and fuel interrupt WebAssembly,
//! not a host function that blocks, so the call runs on a thread of its
//! own and is abandoned at its deadline. The run then goes on, or ends on
//! its own limits. An abandoned call holds its run's slot until it ends,
//! so the cap on runs at once bounds them too, and a run has at most
//! `CALLS` of them. The call's thread knows its deadline ([`until`]), so
//! a port it runs starts no change to the disk once the call's deadline
//! has passed.

use std::cell::Cell;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tehas_plugin_api::bindings::tehas::plugin::types::Error;

use crate::slots::Slot;

/// Each `fs.*` and `wasm.load` call.
pub const FS_CALL: Duration = Duration::from_secs(5);
/// Each `git` operation.
pub const GIT_CALL: Duration = Duration::from_secs(10);
/// Each `model.chat` call, within the run's remaining time.
pub const MODEL_CALL: Duration = Duration::from_secs(300);

/// The calls a run may have running at once: the one it waits on and those
/// abandoned at their deadline. With the run's slot they hold, the
/// operator has at most `RUNS` times as many.
pub const CALLS: usize = 4;

thread_local! {
    static UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The deadline of the call this thread runs for [`call`], past which the
/// call has answered `timeout` or soon will. None outside such a call.
pub(crate) fn until() -> Option<Instant> {
    UNTIL.with(Cell::get)
}

/// A call's own deadline, cut to what is left of the run.
pub(crate) fn within_run(own: Duration, end: Instant, now: Instant) -> Duration {
    own.min(end.saturating_duration_since(now))
}

/// [`call_never_started`] with nothing to run on the paths where the call
/// never starts: the call of the rows that hand nothing, which the tests
/// of the ports and the runs stand on (`crate::files`, the tests here).
#[cfg(test)]
pub(crate) fn call<R: Send + 'static>(
    limit: Duration,
    slot: &Arc<Slot>,
    call: impl FnOnce() -> Result<R, Error> + Send + 'static,
    handed: impl FnOnce(),
) -> Result<R, Error> {
    call_never_started(limit, slot, call, handed, || ())
}

/// `call`'s answer, or `timeout` once `limit` has passed. A call with no
/// time left answers `timeout` and never starts, so nothing it does lands
/// after the run. A call past the run's `CALLS` is `unavailable` and never
/// starts. A call that ends with no answer, as by a panic, is
/// `unavailable`. `slot` is the run's: each call holds it until it ends.
/// The run's thread runs `handed` once it has received the answer inside
/// its deadline, before the answer goes back to the run. A call the run
/// stopped waiting for never runs it: what a caller owes only for an
/// answer its run took, as the model row's settling of the token
/// reservation, belongs there and nowhere else. The run's thread runs
/// `never_started` once instead, on each path that answers without
/// starting the call: no time left, the run's calls past their deadline
/// holding its places, and no thread for the call. The two hooks never
/// both run for one call.
pub(crate) fn call_never_started<R: Send + 'static>(
    limit: Duration,
    slot: &Arc<Slot>,
    call: impl FnOnce() -> Result<R, Error> + Send + 'static,
    handed: impl FnOnce(),
    never_started: impl FnOnce(),
) -> Result<R, Error> {
    if limit.is_zero() {
        never_started();
        return Err(Error::Timeout(
            "the run has no time left for the call".into(),
        ));
    }
    // The run holds one; only its own thread adds more, so the count can
    // only go down while it is read.
    if Arc::strong_count(slot) > CALLS {
        never_started();
        return Err(Error::Unavailable(format!(
            "the run has {CALLS} host calls still running past their deadline"
        )));
    }
    let held = slot.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    // Taken before the wait starts, so it is never later than the answer.
    let until = Instant::now().checked_add(limit);
    if let Err(e) = thread::Builder::new()
        .name("tehas-host-call".into())
        .spawn(move || {
            UNTIL.with(|u| u.set(until));
            let answer = call();
            // Before the answer, so a call that answered holds no place.
            drop(held);
            // The run stopped waiting when this fails.
            let _ = tx.send(answer);
        })
    {
        never_started();
        return Err(Error::Unavailable(format!("no thread for the call: {e}")));
    }
    match rx.recv_timeout(limit) {
        Ok(answer) => {
            handed();
            answer
        }
        Err(RecvTimeoutError::Timeout) => Err(Error::Timeout(format!(
            "the call ran past its deadline of {} ms",
            limit.as_millis()
        ))),
        Err(RecvTimeoutError::Disconnected) => {
            Err(Error::Unavailable("the call ended with no answer".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;
    use crate::slots::{Slot, Slots};

    fn held(slots: &Slots) -> Arc<Slot> {
        Arc::new(slots.take().expect("a slot"))
    }

    #[test]
    fn a_call_is_cut_to_the_runs_end() {
        let now = Instant::now();
        let end = now + Duration::from_secs(3);
        assert_eq!(within_run(FS_CALL, end, now), Duration::from_secs(3));
        assert_eq!(
            within_run(Duration::from_secs(1), end, now),
            Duration::from_secs(1)
        );
        assert_eq!(within_run(FS_CALL, now, end), Duration::ZERO);
    }

    #[test]
    fn a_call_with_no_time_left_answers_timeout_and_never_starts() {
        let slots = Slots::new(1);
        let ran = Arc::new(AtomicBool::new(false));
        let set = ran.clone();
        let answer: Result<(), Error> = call(
            Duration::ZERO,
            &held(&slots),
            move || {
                set.store(true, Ordering::Release);
                Ok(())
            },
            || (),
        );
        assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}");
        thread::sleep(Duration::from_millis(50));
        assert!(!ran.load(Ordering::Acquire), "it ran");
    }

    #[test]
    fn a_call_past_its_deadline_answers_timeout_at_it() {
        let slots = Slots::new(1);
        let start = Instant::now();
        let answer: Result<(), Error> = call(
            Duration::from_millis(100),
            &held(&slots),
            || {
                thread::sleep(Duration::from_secs(3));
                Ok(())
            },
            || (),
        );
        match answer {
            Err(Error::Timeout(why)) => assert!(why.contains("100 ms"), "{why}"),
            other => panic!("not a timeout: {other:?}"),
        }
        let took = start.elapsed();
        assert!(took >= Duration::from_millis(100), "early: {took:?}");
        assert!(
            took < Duration::from_secs(2),
            "the call was waited for: {took:?}"
        );
    }

    #[test]
    fn a_run_has_at_most_its_calls_running_and_the_next_never_starts() {
        let slots = Slots::new(1);
        let slot = held(&slots);
        let release = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicUsize::new(0));
        for _ in 0..CALLS {
            let (release, running) = (release.clone(), running.clone());
            let answer: Result<(), Error> = call(
                Duration::from_millis(10),
                &slot,
                move || {
                    running.fetch_add(1, Ordering::AcqRel);
                    while !release.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(2));
                    }
                    running.fetch_sub(1, Ordering::AcqRel);
                    Ok(())
                },
                || (),
            );
            assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}");
        }
        let ran = Arc::new(AtomicBool::new(false));
        let set = ran.clone();
        let answer: Result<(), Error> = call(
            FS_CALL,
            &slot,
            move || {
                set.store(true, Ordering::Release);
                Ok(())
            },
            || (),
        );
        assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
        // The run ends; its abandoned calls keep its slot.
        drop(slot);
        thread::sleep(Duration::from_millis(50));
        assert!(!ran.load(Ordering::Acquire), "a call past the cap ran");
        assert_eq!(running.load(Ordering::Acquire), CALLS);
        assert_eq!(slots.taken(), 1, "the abandoned calls let the slot go");
        release.store(true, Ordering::Release);
        let start = Instant::now();
        while slots.taken() > 0 && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(slots.taken(), 0, "the calls' end frees the slot");
        assert_eq!(running.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_call_that_answered_holds_no_place() {
        let slots = Slots::new(1);
        let slot = held(&slots);
        for n in 0..(CALLS * 50) {
            let answer = call(FS_CALL, &slot, move || Ok(n), || ());
            assert_eq!(answer, Ok(n));
        }
        drop(slot);
        assert_eq!(slots.taken(), 0, "a call that answered kept the slot");
    }

    #[test]
    fn a_call_that_panics_is_unavailable_and_frees_its_place() {
        let slots = Slots::new(1);
        let slot = held(&slots);
        let answer: Result<(), Error> = call(FS_CALL, &slot, || panic!("a port's bug"), || ());
        assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
        drop(slot);
        assert_eq!(slots.taken(), 0, "a call that panicked kept the slot");
    }

    #[test]
    fn the_hook_runs_only_on_an_answer_the_run_received() {
        let slots = Slots::new(1);
        let ran = Arc::new(AtomicBool::new(false));
        let fired = ran.clone();
        let answer: Result<(), Error> = call(
            FS_CALL,
            &held(&slots),
            || Ok(()),
            || {
                fired.store(true, Ordering::Release);
            },
        );
        assert!(answer.is_ok());
        assert!(
            ran.load(Ordering::Acquire),
            "a delivered answer ran no hook"
        );
        let ran = Arc::new(AtomicBool::new(false));
        let fired = ran.clone();
        let answer: Result<(), Error> = call(
            Duration::from_millis(10),
            &held(&slots),
            || {
                thread::sleep(Duration::from_millis(300));
                Ok(())
            },
            || fired.store(true, Ordering::Release),
        );
        assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}");
        thread::sleep(Duration::from_millis(350));
        assert!(
            !ran.load(Ordering::Acquire),
            "an abandoned call ran the hook"
        );
    }

    #[test]
    fn a_call_with_no_time_left_runs_the_never_started_hook() {
        let slots = Slots::new(1);
        let fired = Arc::new(AtomicUsize::new(0));
        let handed = fired.clone();
        let back = fired.clone();
        let answer: Result<(), Error> = call_never_started(
            Duration::ZERO,
            &held(&slots),
            || unreachable!("a call with no time left ran"),
            move || {
                handed.fetch_add(1, Ordering::Release);
            },
            move || {
                back.fetch_add(2, Ordering::Release);
            },
        );
        assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}");
        // Only the never-started hook ran: it adds two, the handed hook one.
        assert_eq!(fired.load(Ordering::Acquire), 2, "the wrong hook ran");
    }

    #[test]
    fn a_call_the_run_could_not_start_runs_the_never_started_hook() {
        let slots = Slots::new(1);
        let slot = held(&slots);
        let release = Arc::new(AtomicBool::new(false));
        // The run's places, held by its calls past their deadline.
        let started_backs = Arc::new(AtomicUsize::new(0));
        for _ in 0..CALLS {
            let release = release.clone();
            let started_back = started_backs.clone();
            let answer: Result<(), Error> = call_never_started(
                Duration::from_millis(10),
                &slot,
                move || {
                    while !release.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Ok(())
                },
                || (),
                move || {
                    started_back.fetch_add(1, Ordering::Release);
                },
            );
            assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}");
        }
        // A call that started and was abandoned ran neither hook.
        assert_eq!(
            started_backs.load(Ordering::Acquire),
            0,
            "an abandoned call ran the never-started hook"
        );
        let fired = Arc::new(AtomicUsize::new(0));
        let handed = fired.clone();
        let back = fired.clone();
        let answer: Result<(), Error> = call_never_started(
            FS_CALL,
            &slot,
            || unreachable!("the call past the cap started"),
            move || {
                handed.fetch_add(1, Ordering::Release);
            },
            move || {
                back.fetch_add(2, Ordering::Release);
            },
        );
        assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
        assert_eq!(fired.load(Ordering::Acquire), 2, "the wrong hook ran");
        // The run ends; its abandoned calls keep its slot until they end.
        drop(slot);
        release.store(true, Ordering::Release);
        let start = Instant::now();
        while slots.taken() > 0 && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(slots.taken(), 0, "the calls' end freed the slot");
    }

    #[test]
    fn a_failed_call_keeps_its_own_error() {
        let slots = Slots::new(1);
        let answer: Result<(), Error> = call(
            FS_CALL,
            &held(&slots),
            || Err(Error::Missing("x".into())),
            || (),
        );
        assert!(matches!(answer, Err(Error::Missing(_))), "{answer:?}");
    }

    #[test]
    fn a_call_knows_its_deadline_and_no_other_thread_does() {
        assert_eq!(until(), None);
        let slots = Slots::new(1);
        let start = Instant::now();
        let seen = call(FS_CALL, &held(&slots), || Ok(until()), || ())
            .expect("an answer")
            .expect("the call's deadline");
        assert!(seen >= start + FS_CALL && seen <= Instant::now() + FS_CALL);
        assert_eq!(until(), None);
    }

    #[test]
    fn the_defaults_are_part_1_4s() {
        assert_eq!(FS_CALL, Duration::from_secs(5));
        assert_eq!(GIT_CALL, Duration::from_secs(10));
        assert_eq!(MODEL_CALL, Duration::from_secs(300));
        assert_eq!(CALLS, 4);
    }
}
