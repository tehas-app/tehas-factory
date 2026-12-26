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

/// Whether this process has `secret` in its environment. One that has not runs
/// the case `name` again in a process of its own that does: the mask reads the
/// environment once for a process, and no other case is to meet the value.
// The mark is the module's in lib.rs too; scripts/start-list.py reads it here.
#[cfg(test)]
pub(crate) fn has_secret(name: &str, secret: &str) -> bool {
    const VAR: &str = "MADEUP_CASE_SECRET";
    if std::env::var(VAR).is_ok_and(|v| v == secret) {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", name])
        .env(VAR, secret)
        .env("HOME", "/nonexistent")
        .output()
        .expect("the case runs again");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
    false
}

/// The lock itself, for the laws that name it as the one lock.
pub(crate) fn handle() -> &'static Mutex<()> {
    &ENV
}

/// Whether the case holds the one guard: through one of the helpers
/// that take it.
fn holds_the_guard(body: &str) -> bool {
    body.contains("tokens()")
        || body.contains("fault_env()")
        || body.contains("BotEnv::set(")
        || body.contains("testenv::hold()")
}

/// The cases of `#[test]` of `path`: each name with the text of its
/// body, run to the next item of the same rank.
fn cases(path: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|why| panic!("the tests of {path} are readable: {why}"));
    let lines: Vec<&str> = text.lines().collect();
    let mut found: Vec<(String, String)> = Vec::new();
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
        found.push((name.to_string(), body));
        i += 1;
    }
    found
}

/// The cases of each scanned file of the crate, by file name.
fn the_cases() -> Vec<(String, Vec<(String, String)>)> {
    let root = env!("CARGO_MANIFEST_DIR");
    ["after.rs", "gives.rs", "prepare.rs", "relay.rs", "work.rs"]
        .iter()
        .map(|f| ((*f).to_string(), cases(&format!("{root}/src/{f}"))))
        .collect()
}

/// The names of the process that some case moves by its own word in a
/// set or removal of a literal name.
fn moved_names(files: &[(String, Vec<(String, String)>)]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, cases) in files {
        for (_, body) in cases {
            for verb in ["set_var(\"", "remove_var(\""] {
                let mut rest = body.as_str();
                while let Some(p) = rest.find(verb) {
                    let after = &rest[p + verb.len()..];
                    let Some(end) = after.find('"').filter(|e| *e > 0) else {
                        break;
                    };
                    let name = after[..end].to_string();
                    if !names.contains(&name) {
                        names.push(name);
                    }
                    rest = after;
                }
            }
        }
    }
    names
}

/// The fault guard, the bot guard and the token guard are the one
/// lock: the process environment is held against a single mutex, so no
/// case of one file moves a name under a guard the cases of the others
/// do not see.
#[test]
fn the_fault_guard_and_the_bot_guard_and_the_token_guard_are_the_one_lock() {
    let fault = crate::prepare::tests::fault_handle();
    let bot = crate::prepare::tests::bot_handle();
    let token = crate::work::tests::token_handle();
    assert!(
        std::ptr::eq(fault, token) && std::ptr::eq(bot, token),
        "the process environment stands against one lock, not three"
    );
}

/// The bot guard blocks behind the shared lock: while one case holds
/// the guard, the bot cases cannot reach their two names, and they
/// reach them the moment the guard is let go. A case that set its
/// names under a lock of its own would answer here at once, and the
/// law would say so.
#[test]
fn the_bot_guard_blocks_behind_the_shared_lock() {
    let held = hold();
    let (tx, rx) = std::sync::mpsc::channel();
    let taker = std::thread::spawn(move || {
        let _bot = crate::prepare::tests::bot_take();
        let _ = tx.send(());
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(300))
            .is_err(),
        "the bot cases moved the environment while the shared guard was held"
    );
    drop(held);
    rx.recv_timeout(std::time::Duration::from_secs(60))
        .expect("the bot cases take the shared guard when it is let go");
    let _ = taker.join();
}

/// Every case that moves the process environment holds the guard, and
/// so does every case that reads a name some other case moves: a read
/// answers whoever last moved the name, whichever file that case
/// stands in, so reader and mover alike stand under the one lock.
#[test]
fn every_case_that_moves_the_environment_holds_the_guard() {
    let files = the_cases();
    let moved = moved_names(&files);
    let mut offenders = Vec::new();
    for (file, cases) in &files {
        for (name, body) in cases {
            if holds_the_guard(body) {
                continue;
            }
            let moves = body.contains("set_var(") || body.contains("remove_var(");
            let reads = moved.iter().any(|n| {
                body.contains(&format!("var(\"{n}\"")) || body.contains(&format!("var_os(\"{n}\""))
            });
            if moves || reads {
                offenders.push(format!("{file}::{name}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "cases move the process environment, or read a name another case moves, without the shared guard: {offenders:?}"
    );
}
