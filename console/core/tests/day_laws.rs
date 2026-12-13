//! The laws of core's own day book: the model tokens of one plugin's
//! runs today, kept as one JSON file under the home's state directory.
//! The book is a twin of `crate::ledger::FileLedger`: a write reads the
//! file, changes it and replaces it whole, under a lock of its own.
//! These laws stand at the surface a host program uses: reserve before a
//! chat is forwarded, settle with what the answer used, and read what the
//! day has spent. Every refusal is a budget refusal: the book never lets
//! a call through on its own account, and a file it cannot read is never
//! reset.

use std::fs;
use std::fs::File;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tehas_core::home::{Home, State};
use tehas_core::plugin::day::DayBook;
use tehas_core::testdir::TestDir;

/// The first second of 2026-12-12 UTC. The laws work from noon, so none
/// of their steps rolls the day by accident.
const DAY_START: u64 = 1_797_033_600;
const NOON: u64 = DAY_START + 43_200;

fn noon() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(NOON)
}

/// A home with its `state` made, as a running factory's always has.
fn home(name: &str) -> (TestDir, Home) {
    let d = TestDir::new(name);
    let h = Home::new(d.path());
    fs::create_dir_all(h.state_dir()).expect("the state dir");
    (d, h)
}

/// Law: the day of one plugin is 50 times its run's model grant, and the
/// book keeps it across handles and threads: of many runs of one plugin
/// reserving at once, exactly the ones the day still holds get through.
/// The grant of 200 makes the day 10000, so of twelve reserves of 2000
/// exactly five succeed, and the day stands at its cap.
#[test]
fn concurrent_runs_of_one_plugin_never_pass_the_day() {
    let (_d, h) = home("day-race");
    let now = noon();
    let runs = 12;
    let root = Arc::new(h.root().to_path_buf());
    // A write is a read, a change and an atomic replace with fsyncs: on
    // a slow disk a queue of twelve can outlast the 5 s of a normal
    // wait, which the lock law holds by itself. The race tests the day.
    const RACE_WAIT: Duration = Duration::from_secs(120);
    let won = thread::scope(|s| {
        let tries: Vec<_> = (0..runs)
            .map(|at| {
                let root = Arc::clone(&root);
                s.spawn(move || {
                    let book =
                        DayBook::open_at(&Home::new((*root).clone()), now).with_wait(RACE_WAIT);
                    book.reserve("calc", 200, at as u64 + 1, 2000, now)
                })
            })
            .collect();
        tries
            .into_iter()
            .map(|t| t.join().expect("the try ends"))
            .collect::<Vec<_>>()
    });
    assert_eq!(
        won.iter().filter(|w| w.is_ok()).count(),
        5,
        "of {runs} reserves of 2000 in a day of 10000: {won:?}"
    );
    assert!(won.iter().all(|w| w.is_ok() || w.is_err()), "{won:?}");
    let book = DayBook::open_at(&h, now);
    assert_eq!(
        book.spent_today("calc", now),
        10_000,
        "the day of open holds stands at its cap"
    );
}

/// Law: the day survives an operator restart: what one handle reserved
/// and settled the next handle, opened on the same home after the first
/// was dropped, still counts. The book is core's own file, not memory.
#[test]
fn the_day_survives_an_operator_restart() {
    let (_d, h) = home("day-restart");
    let now = noon();
    {
        let book = DayBook::open_at(&h, now);
        assert!(book.reserve("calc", 200, 1, 500, now).is_ok());
        book.settle("calc", 1, 300, now);
    }
    let again = DayBook::open_at(&h, now);
    assert_eq!(again.spent_today("calc", now), 300, "the spend was lost");
    // The day kept is spendable too: the rest of the day fits.
    assert!(again.reserve("calc", 200, 2, 9700, now).is_ok());
    assert!(
        again.reserve("calc", 200, 3, 1, now).is_err(),
        "the day passed"
    );
}

/// Law: the day is the UTC date: at the boundary the spend of the old
/// day stands outside the new one, which opens whole again.
#[test]
fn a_day_rolls_over_at_the_boundary() {
    let (_d, h) = home("day-rollover");
    let last_second = UNIX_EPOCH + Duration::from_secs(DAY_START + 86_399);
    let book = DayBook::open_at(&h, last_second);
    assert!(
        book.reserve("calc", 2, 1, 100, last_second).is_ok(),
        "the day of 100 fits"
    );
    assert_eq!(book.spent_today("calc", last_second), 100);
    assert!(
        book.reserve("calc", 2, 2, 1, last_second).is_err(),
        "the day passed"
    );
    // Close yesterday's chat: a hold still open stands into the new
    // day, which is what a_day_roll_keeps_the_holds_still_open holds.
    book.settle("calc", 1, 100, last_second);
    let next = last_second + Duration::from_secs(1);
    assert_eq!(
        book.spent_today("calc", next),
        0,
        "yesterday's spend was kept"
    );
    assert!(
        book.reserve("calc", 2, 3, 100, next).is_ok(),
        "the new day is not whole"
    );
}

/// Law: a roll keeps the holds still open: a chat reserved before
/// midnight and not yet settled counts against the new day's cap while
/// it is open, and its settle charges the new day. The spent counts
/// start again at zero, and what yesterday settled does not bind the
/// new day.
#[test]
fn a_day_roll_keeps_the_holds_still_open() {
    let (_d, h) = home("day-roll-holds");
    let late = UNIX_EPOCH + Duration::from_secs(DAY_START + 86_399);
    let next = late + Duration::from_secs(1);
    let book = DayBook::open_at(&h, late);
    // The grant of 2 makes the day 100: one reserve of 100 fills it.
    assert!(
        book.reserve("calc", 2, 1, 100, late).is_ok(),
        "the day of 100 fits"
    );
    // On the new day the open hold still counts against the cap.
    assert!(
        book.reserve("calc", 2, 2, 1, next).is_err(),
        "the open hold did not count against the new day"
    );
    // Its settle charges the new day, not the old day's zero.
    book.settle("calc", 1, 40, next);
    assert_eq!(
        book.spent_today("calc", next),
        40,
        "the settle charged neither day"
    );
    // The rest of the new day stands: of its 100, 40 are spent.
    assert!(
        book.reserve("calc", 2, 3, 60, next).is_ok(),
        "the new day came up short"
    );
    assert!(
        book.reserve("calc", 2, 4, 1, next).is_err(),
        "the new day had room"
    );
}

/// Law: a read of the day across a roll sees what the next write would:
/// a chat reserved before midnight and still open just after it shows
/// in `spent_today` before any write has rolled the book, and a reserve
/// that the open hold makes too big is refused: the read and the
/// reserve agree. What a settled chat of the old day left does not
/// stand into the new one: the settled count starts again at zero.
#[test]
fn spent_today_reads_the_open_holds_across_a_roll() {
    let (_d, h) = home("day-roll-read");
    let late = UNIX_EPOCH + Duration::from_secs(DAY_START + 86_399);
    let next = late + Duration::from_secs(1);
    let book = DayBook::open_at(&h, late);
    // The grant of 2 makes the day 100: two chats hold 95, and one
    // settled chat of 5 spends the old day whole beside them.
    assert!(book.reserve("calc", 2, 1, 55, late).is_ok());
    assert!(book.reserve("calc", 2, 2, 40, late).is_ok());
    assert!(book.reserve("calc", 2, 3, 5, late).is_ok());
    book.settle("calc", 3, 5, late);
    // Just after midnight, before any write has rolled the book: the
    // open holds show, and yesterday's settled 5 does not stand in.
    assert_eq!(
        book.spent_today("calc", next),
        95,
        "the read lost the holds open across the roll"
    );
    // A reserve that the holds make too big is refused: the day reads
    // full to the reserve too, the two agreeing.
    assert!(
        book.reserve("calc", 2, 4, 6, next).is_err(),
        "the read saw the holds and the reserve did not"
    );
}

/// Law: a hold older than the longest model call plus a minute of margin
/// is charged whole when the book is next opened, and a charge never
/// gives anything back. A hold within the margin is still a hold and
/// settles as usual.
#[test]
fn a_stale_hold_is_charged_not_refunded() {
    let (_d, h) = home("day-stale");
    let now = noon();
    let book = DayBook::open_at(&h, now);
    assert!(book.reserve("dead", 200, 7, 4000, now).is_ok());
    // The live run started two seconds later: 359 s old at the reopen,
    // inside the 360 s margin.
    assert!(book
        .reserve("live", 200, 8, 4000, now + Duration::from_secs(2))
        .is_ok());
    drop(book);
    let late = now + Duration::from_secs(361);
    let again = DayBook::open_at(&h, late);
    assert_eq!(
        again.spent_today("dead", late),
        4000,
        "the stale hold was not charged"
    );
    // Charged whole means nothing comes back, not even a settle of none.
    again.settle("dead", 7, 0, late);
    assert_eq!(
        again.spent_today("dead", late),
        4000,
        "the charge gave tokens back"
    );
    // The margin holds: the young hold is not a charge, and its settle
    // gives all of it back.
    again.settle("live", 8, 0, late);
    assert_eq!(
        again.spent_today("live", late),
        0,
        "the young hold was charged"
    );
}

/// Law: a book whose lock is held past its wait refuses, as nothing is
/// ever allowed on the book's own account; the same book works again
/// once the lock is free, and a home without its `state` refuses too.
#[test]
fn a_lock_timeout_reads_as_budget_never_allow() {
    let (_d, h) = home("day-lock");
    let held = File::create(h.state(State::PluginDayLock)).expect("the lock file");
    held.lock().expect("the lock");
    let book = DayBook::open_at(&h, noon()).with_wait(Duration::ZERO);
    assert!(
        book.reserve("calc", 200, 1, 100, noon()).is_err(),
        "the lock timeout allowed"
    );
    held.unlock().expect("the unlock");
    assert!(
        book.reserve("calc", 200, 1, 100, noon()).is_ok(),
        "the book stayed shut"
    );
    // A home with no state directory has no book to write: it refuses.
    let bare = TestDir::new("day-nostate");
    let bare = Home::new(bare.path());
    let book = DayBook::open_at(&bare, noon());
    assert!(
        book.reserve("calc", 200, 1, 100, noon()).is_err(),
        "the missing dir allowed"
    );
}

/// Law: a book that is not whole JSON of this shape is a budget refusal
/// and is never reset: it stands byte for byte until a person removes
/// it, and the spend of an unreadable day reads as all spent.
#[test]
fn a_corrupt_book_is_budget_and_is_never_reset() {
    for text in [
        "not json",
        "{\"version\":1,\"day\":",
        r#"{"version":2,"day":"2026-12-12","spent":{},"holds":[]}"#,
        r#"{"version":1,"day":"2026-12-12","spent":{},"holds":[],"more":1}"#,
    ] {
        let (_d, h) = home("day-corrupt");
        fs::write(h.state(State::PluginDay), text).expect("the seed");
        let book = DayBook::open_at(&h, noon());
        assert!(
            book.reserve("calc", 200, 1, 100, noon()).is_err(),
            "{text}: allowed"
        );
        assert_eq!(
            book.spent_today("calc", noon()),
            u64::MAX,
            "{text}: an unreadable day reads free"
        );
        assert_eq!(
            fs::read_to_string(h.state(State::PluginDay)).expect("the book"),
            text,
            "{text}: the book was reset"
        );
    }
}
