//! The limit of open files that the test programs get. A service and a
//! container start with a soft limit of 1,024 under a much higher hard one, and
//! programs of many tests need more: a host that a test serves in its own
//! process keeps its sockets until the process ends, so the files grow with the
//! tests that have run, not with those that run at once.

use rustix::process::{getrlimit, setrlimit, Resource, Rlimit};

/// The highest number of a file seen in one program was 9,687, after 197 tests.
const NEED: u64 = 65_536;

/// Raises this process's soft limit, which all it starts take over, to what
/// the tests need or to the hard limit. Gives the words for a hard limit that
/// is too low.
pub fn raise() -> Option<String> {
    let now = getrlimit(Resource::Nofile);
    if let Some(soft) = higher(now.current, now.maximum) {
        let limit = Rlimit {
            current: Some(soft),
            ..now
        };
        if let Err(why) = setrlimit(Resource::Nofile, limit) {
            return Some(format!("the limit of open files stays as it is: {why}"));
        }
    }
    now.maximum.filter(|hard| *hard < NEED).map(|hard| {
        format!(
            "the hard limit of open files is {hard} and the tests need {NEED}: a program of many \
             tests can be red for that alone, and fewer at once do not help"
        )
    })
}

/// The soft limit to set, None where it is high enough or cannot rise. A limit
/// of None is no limit.
fn higher(soft: Option<u64>, hard: Option<u64>) -> Option<u64> {
    let goal = hard.map_or(NEED, |h| h.min(NEED));
    (soft? < goal).then_some(goal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_soft_limit_rises_to_the_need_or_the_hard_one_and_never_falls() {
        assert_eq!(higher(Some(1024), Some(524_288)), Some(NEED));
        assert_eq!(higher(Some(1024), None), Some(NEED));
        assert_eq!(higher(Some(1024), Some(4096)), Some(4096));
        assert_eq!(higher(Some(4096), Some(4096)), None);
        assert_eq!(higher(Some(524_288), Some(524_288)), None);
        assert_eq!(higher(None, None), None);
    }
}
