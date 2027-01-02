//! The time now, for the dispatcher: the one place its code reads the clock.
//!
//! It is the host's clock. A build with debug assertions, the tests', starts
//! it at `TEHAS_DISPATCH_TEST_NOW` when that is set, and it runs on from there
//! as the host's runs, so a wait still ends. The program reads it once with
//! [`settle`] before it takes a lock or writes, and a value that is not a
//! Unix time stops it there with 78, as the store stops on
//! `TEHAS_STORE_TEST_NOW`. install.sh builds --release, which has no code
//! that reads the variable.

use crate::decide::iso;
use std::ffi::OsStr;
use std::sync::OnceLock;

/// The tests' clock: the Unix time a poll starts at.
#[cfg(debug_assertions)]
const TEST_NOW: &str = "TEHAS_DISPATCH_TEST_NOW";

/// How far the clock is ahead of the host's, read once.
static AHEAD: OnceLock<i64> = OnceLock::new();

/// Reads the clock's setting once. The error is the line that says the value
/// is no Unix time; the program stops on it with 78.
pub fn settle() -> Result<(), String> {
    let real = tehas_core::time::now();
    let got = ahead(given().as_deref(), real)?;
    let _ = AHEAD.set(got);
    Ok(())
}

/// The variable as the environment gives it.
#[cfg(debug_assertions)]
fn given() -> Option<std::ffi::OsString> {
    std::env::var_os(TEST_NOW)
}

/// A release build reads nothing.
#[cfg(not(debug_assertions))]
fn given() -> Option<std::ffi::OsString> {
    None
}

/// The time now, in Unix seconds.
pub(crate) fn now() -> i64 {
    let real = tehas_core::time::now();
    real + AHEAD.get_or_init(|| ahead(given().as_deref(), real).unwrap_or_else(|e| panic!("{e}")))
}

/// The same as the dispatcher's logs write it.
pub(crate) fn iso_now() -> String {
    iso(now() as u64)
}

/// How far the clock is ahead of the host's, which is `real` now, where the
/// variable gives `given`. A release build is never ahead.
fn ahead(given: Option<&OsStr>, real: i64) -> Result<i64, String> {
    #[cfg(debug_assertions)]
    if let Some(given) = given {
        let at = (given.to_str())
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|t| *t > 0)
            .ok_or_else(|| format!("{TEST_NOW} is not a Unix time"))?;
        return Ok(at - real);
    }
    let _ = (given, real);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_now_is_the_clock_of_the_shell_in_the_cores_format() {
        let before = tehas_core::time::now();
        let at = tehas_core::time::from_iso(&iso_now()).unwrap();
        assert!(before <= at && at <= tehas_core::time::now());
    }

    #[test]
    fn without_the_setting_the_clock_is_the_hosts() {
        assert_eq!(ahead(None, 1_800_000_000), Ok(0));
    }

    /// A host runs a release build: `cargo test --release` shows that the
    /// setting moves nothing there.
    #[test]
    fn the_setting_moves_the_clock_of_a_test_build_alone() {
        let moved = ahead(Some(OsStr::new("1700000000")), 1_700_000_100);
        let want = if cfg!(debug_assertions) { -100 } else { 0 };
        assert_eq!(moved, Ok(want));
    }

    #[test]
    fn a_setting_that_is_no_unix_time_is_refused_not_read_as_the_hosts() {
        for bad in ["", "soon", "-1", "0", "17e8"] {
            let got = ahead(Some(OsStr::new(bad)), 1_700_000_000);
            if cfg!(debug_assertions) {
                let want = "TEHAS_DISPATCH_TEST_NOW is not a Unix time";
                assert_eq!(got, Err(want.to_string()), "{bad:?}");
            } else {
                assert_eq!(got, Ok(0), "{bad:?}");
            }
        }
    }
}
