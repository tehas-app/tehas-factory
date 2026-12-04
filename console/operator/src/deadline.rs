//! The deadline of a host call (H2). Epoch and fuel interrupt WebAssembly,
//! not a host function that blocks, so the call runs on a thread of its
//! own and is abandoned at its deadline. The run then goes on, or ends on
//! its own limits.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use tehas_plugin_api::bindings::tehas::plugin::types::Error;

/// Each `fs.*` and `wasm.load` call.
pub const FS_CALL: Duration = Duration::from_secs(5);
/// Each `git` operation.
pub const GIT_CALL: Duration = Duration::from_secs(10);
/// Each `model.chat` call, within the run's remaining time.
pub const MODEL_CALL: Duration = Duration::from_secs(300);

/// A call's own deadline, cut to what is left of the run.
pub(crate) fn within_run(own: Duration, end: Instant, now: Instant) -> Duration {
    own.min(end.saturating_duration_since(now))
}

/// `call`'s answer, or `timeout` once `limit` has passed. A call with no
/// time left answers `timeout` and never starts, so nothing it does lands
/// after the run. A call that ends with no answer, as by a panic, is
/// `unavailable`.
pub(crate) fn call<R: Send + 'static>(
    limit: Duration,
    call: impl FnOnce() -> Result<R, Error> + Send + 'static,
) -> Result<R, Error> {
    if limit.is_zero() {
        return Err(Error::Timeout(
            "the run has no time left for the call".into(),
        ));
    }
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("tehas-host-call".into())
        .spawn(move || {
            // The run stopped waiting when this fails.
            let _ = tx.send(call());
        })
        .map_err(|e| Error::Unavailable(format!("no thread for the call: {e}")))?;
    match rx.recv_timeout(limit) {
        Ok(answer) => answer,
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
    use super::*;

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
        let ran = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let set = ran.clone();
        let answer: Result<(), Error> = call(Duration::ZERO, move || {
            set.store(true, std::sync::atomic::Ordering::Release);
            Ok(())
        });
        assert!(matches!(answer, Err(Error::Timeout(_))), "{answer:?}");
        thread::sleep(Duration::from_millis(50));
        assert!(!ran.load(std::sync::atomic::Ordering::Acquire), "it ran");
    }

    #[test]
    fn a_call_that_panics_is_unavailable() {
        let answer: Result<(), Error> = call(FS_CALL, || panic!("a port's bug"));
        assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
    }

    #[test]
    fn a_failed_call_keeps_its_own_error() {
        let answer: Result<(), Error> = call(FS_CALL, || Err(Error::Missing("x".into())));
        assert!(matches!(answer, Err(Error::Missing(_))), "{answer:?}");
    }

    #[test]
    fn the_defaults_are_part_1_4s() {
        assert_eq!(FS_CALL, Duration::from_secs(5));
        assert_eq!(GIT_CALL, Duration::from_secs(10));
        assert_eq!(MODEL_CALL, Duration::from_secs(300));
    }
}
