//! The one lock the tests of this crate hold the process environment
//! against.
//!
//! The environment is one fact of the whole process: a test that sets a
//! name for its own case ends the case of another test that reads the
//! same name, whichever module the two stand in. The fault tests held
//! one lock, the token tests another, and a third set of cases set
//! names under no lock at all, so a start of the dispatch could read
//! its own fixture login through a line another test had just put into
//! the environment (tehas-app/tehas-factory#4878, verify at c1a8d43d).
//! The laws here bind every case that moves the environment to one
//! shared guard; the helpers of each module take it from this place.

use std::sync::{Mutex, MutexGuard};

static ENV: Mutex<()> = Mutex::new(());

/// Take the one lock: one test moves the process environment at a
/// time, crate-wide. A panicked holder is no bar: the guard is taken
/// through the poison, as the two locks it replaces were.
pub(crate) fn hold() -> MutexGuard<'static, ()> {
    ENV.lock().unwrap_or_else(|e| e.into_inner())
}

/// The lock itself, for the laws that name it as the one lock.
pub(crate) fn handle() -> &'static Mutex<()> {
    &ENV
}

/// The name of each test that moves the environment of the process
/// under no shared guard: every case of `#[test]` in the files named
/// whose body calls set_var or remove_var must also hold the guard, by
/// one of the helpers that take it.
fn env_moves_without_the_guard(path: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|why| panic!("the tests of {path} are readable: {why}"));
    let lines: Vec<&str> = text.lines().collect();
    let mut offenders = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let indent = line.len() - line.trim_start().len();
        let body_start = line.trim_start();
        let Some(rest) = body_start.strip_prefix("fn ") else {
            i += 1;
            continue;
        };
        // Only the cases themselves: a name of the module's own shape,
        // asked with no word of its own.
        let Some(lp) = rest.find('(') else {
            i += 1;
            continue;
        };
        let name = &rest[..lp];
        if !rest[lp..].starts_with("()")
            || name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_lowercase() || c.is_ascii_digit() || c == '_')
        {
            i += 1;
            continue;
        }
        // A case is a case: the attribute says so, over its own words
        // and other attributes.
        let mut k = i as isize - 1;
        let mut is_case = false;
        while k >= 0 {
            let back = lines[k as usize].trim_start();
            if back == "#[test]" {
                is_case = true;
                break;
            }
            if back.starts_with("///") || back.is_empty() || back.starts_with("#[") {
                k -= 1;
                continue;
            }
            break;
        }
        if !is_case {
            i += 1;
            continue;
        }
        // The body runs to the next item of the same rank.
        let mut j = i + 1;
        let mut body = String::new();
        while j < lines.len() {
            let next = lines[j];
            let next_indent = next.len() - next.trim_start().len();
            let next_head = next.trim_start();
            if next_indent == indent
                && (next_head.starts_with("fn ")
                    || next_head.starts_with("#[")
                    || next_head.starts_with("impl ")
                    || next_head.starts_with("struct ")
                    || next_head == "}")
            {
                break;
            }
            body.push_str(next);
            body.push('\n');
            j += 1;
        }
        if (body.contains("set_var(") || body.contains("remove_var("))
            && !(body.contains("tokens()")
                || body.contains("fault_env()")
                || body.contains("BotEnv::set(")
                || body.contains("testenv::hold()"))
        {
            offenders.push(format!("{}::{name}", path.rsplit('/').next().unwrap()));
        }
        i += 1;
    }
    offenders
}

/// The fault guard and the token guard are the one lock: the process
/// environment is held against a single mutex, so no case of one file
/// moves a name under a guard the cases of the other do not see.
#[test]
fn the_fault_guard_and_the_token_guard_are_the_one_lock() {
    assert!(
        std::ptr::eq(
            crate::prepare::tests::fault_handle(),
            crate::work::tests::token_handle()
        ),
        "the process environment stands against one lock, not two"
    );
}

/// Every case that moves the process environment holds the guard: no
/// case of this crate sets or removes a name of the process while a
/// case of another file reads one.
#[test]
fn every_case_that_moves_the_environment_holds_the_guard() {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut offenders = Vec::new();
    for file in ["after.rs", "gives.rs", "prepare.rs", "work.rs"] {
        offenders.extend(env_moves_without_the_guard(&format!("{root}/src/{file}")));
    }
    assert!(
        offenders.is_empty(),
        "cases move the process environment without the shared guard: {offenders:?}"
    );
}
