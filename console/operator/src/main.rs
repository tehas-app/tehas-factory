//! tehas-operator: the program that runs plugins on wasmtime
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, part 1). So far it
//! has one command, which `tehas plugin test` runs it for, so the console
//! links no wasmtime of its own:
//!
//!   tehas-operator test <dir> [--filter <text>]
//!
//! `test` runs the built tests of the plugin in `dir` (`cases::folder`)
//! and prints one object, api/plugin-test.schema.json, which `tehas plugin
//! test` reads and says. Its error lines go to standard error.
//!
//! It has one command no person runs, the way `test` is one `tehas plugin
//! test` runs: `tehas-operator vet <dir>` answers the vetting of part 3
//! (`vet::folder`) for `tehas plugin check` and `tehas plugin review`:
//! the engine parse of each JavaScript file of `dist/` and part 1.1's
//! audit of each module, as one JSON object on standard output.
//!
//! Exit, test: 0 every case passed; 1 a case failed, or a test did not
//! run; 64 usage; 78 the folder holds no manifest that reads or no test.
//! Exit, vet: 0 every file kept; 1 a file was refused; 64 usage; 78 the
//! folder holds no manifest that reads.
//! Exit, service: 77 its own protections are not in force or cannot be seen,
//! at its start or before a job, so it takes none; 78 a setting it cannot read.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::json;
use tehas_core::plugin::fences;
use tehas_core::text::coded;
use tehas_core::{exit, outln};
use tehas_operator::cases::{self, Ran};

const USAGE: &str = "usage: tehas-operator test <dir> [--filter <text>]";

fn main() -> ExitCode {
    if let Some(rc) = tehas_core::plugin::apart::asked() {
        return ExitCode::from(rc);
    }
    let given: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = given.iter().map(String::as_str).collect();
    let code = match words[..] {
        ["test", dir] if !dir.is_empty() => test(dir, None),
        ["test", dir, "--filter", filter] if !dir.is_empty() && !filter.is_empty() => {
            test(dir, Some(filter))
        }
        // The one command no person runs: `tehas plugin check` and
        // `tehas plugin review` run it, the way `tehas plugin test` runs
        // `test`. USAGE names none of it, as it names no part of `test`
        // that belongs to a person.
        ["vet", dir] if !dir.is_empty() => vet(dir),
        // `service` is the door, which the instance's operator unit
        // (host/plugins/tehas-op.service) starts: it listens on the
        // socket given on its standard input and answers every ask of a
        // run through `tehas_operator::service`. USAGE names none of it,
        // as it names no part of `vet` that belongs to a person.
        ["service"] => service(),
        _ => {
            eprintln!("{USAGE}");
            exit::USAGE
        }
    };
    ExitCode::from(code)
}

/// The tests' stand-in for the kernel's folder of this process, for a law
/// that starts the door on a host whose tests share the host's network. Only
/// a build with debug assertions reads it, so no release does.
#[cfg(debug_assertions)]
const TEST_PROCESS: &str = "TEHAS_TEST_OPERATOR_PROCESS";

/// The kernel's folder of this process.
fn own_process() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(given) = std::env::var_os(TEST_PROCESS) {
        return PathBuf::from(given);
    }
    Path::new(fences::PROC).join("self")
}

/// `service`: the door on the socket handed on its standard input. Before
/// anything else it looks at its own protections, at each start: systemd
/// starts a service without its own network where the host gives none, and
/// plugins do not run in such a process. It looks again before each job:
/// at the start of a container its network may not be there yet. It ends
/// with [`fences::NOT_HELD`] then, which its unit does not start again. Its
/// settings are that socket and the login user named to it; either one
/// wrong or missing stops the command before it listens (exit 78, the
/// exit for a setting it cannot read). Once listening it serves until an
/// accept fault it cannot pass.
fn service() -> u8 {
    let held = || match fences::own(&own_process()) {
        Ok(()) => true,
        Err(why) => {
            eprintln!("tehas-operator: {why}");
            false
        }
    };
    if !held() {
        return fences::NOT_HELD;
    }
    // The whole process ends, and with it each run in the same network.
    let before_each = move || {
        if !held() {
            std::process::exit(fences::NOT_HELD.into());
        }
    };
    match tehas_operator::service::door_from_env(Box::new(before_each)) {
        // The engine takes many seconds to compile, so the door answers
        // beside it: until it is there an ask of a script is no answer.
        Ok((service, listener)) => std::thread::scope(|scope| {
            scope.spawn(|| {
                if let Err(why) = engine_path().and_then(|path| service.open_engine(&path)) {
                    eprintln!("tehas-operator: no plugin's JavaScript runs: {why}");
                }
            });
            match service.serve(&listener) {
                Ok(()) => exit::OK,
                Err(why) => {
                    eprintln!("tehas-operator: the door stopped: {why}");
                    exit::FAILED
                }
            }
        }),
        Err(why) => {
            eprintln!("tehas-operator: {why}");
            exit::SETTINGS
        }
    }
}

/// Where a release puts the engine: `engine/engine.wasm` beside this
/// program.
fn engine_path() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|e| format!("this program has no path: {e}"))?;
    Ok(program.with_file_name("engine").join("engine.wasm"))
}

/// `vet`: the answer on standard output, and its exit.
fn vet(dir: &str) -> u8 {
    let answer = match tehas_operator::vet::folder(Path::new(dir)) {
        Ok(answer) => answer,
        Err(why) => {
            eprintln!("tehas-operator: {}", coded(&why));
            return exit::SETTINGS;
        }
    };
    let (text, failed) = answer.json();
    outln!("{text}");
    if failed == 0 {
        exit::OK
    } else {
        exit::FAILED
    }
}

/// `test`: the answer on standard output, and its exit.
fn test(dir: &str, filter: Option<&str>) -> u8 {
    let ran = match cases::folder(Path::new(dir), filter) {
        Ok(ran) => ran,
        Err(why) => {
            eprintln!("tehas-operator: {}", coded(&why));
            return exit::SETTINGS;
        }
    };
    let (text, failed) = answer(&ran);
    outln!("{text}");
    if failed == 0 {
        exit::OK
    } else {
        exit::FAILED
    }
}

/// The answer's JSON text, api/plugin-test.schema.json, and how many
/// failed. A test that did not run counts as failed.
fn answer(ran: &[Ran]) -> (String, usize) {
    let failed: usize = ran
        .iter()
        .map(|r| {
            usize::from(r.failure.is_some())
                + r.cases.iter().filter(|c| c.failure.is_some()).count()
        })
        .sum();
    let passed = ran
        .iter()
        .flat_map(|r| &r.cases)
        .filter(|c| c.failure.is_none())
        .count();
    let tests: Vec<_> = ran
        .iter()
        .map(|r| {
            let cases: Vec<_> = r
                .cases
                .iter()
                .map(|c| match &c.failure {
                    Some(why) => json!({"name": c.name, "failure": why}),
                    None => json!({"name": c.name}),
                })
                .collect();
            match &r.failure {
                Some(why) => json!({"file": r.file, "cases": cases, "failure": why}),
                None => json!({"file": r.file, "cases": cases}),
            }
        })
        .collect();
    let text = json!({"api": 1, "tests": tests, "passed": passed, "failed": failed}).to_string();
    (text, failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_operator::cases::Case;

    /// The answer's text and the sample `name` of api/, each as the JSON
    /// it says.
    fn same(text: &str, name: &str) {
        let file = format!("{}/../../api/{name}", env!("CARGO_MANIFEST_DIR"));
        let want: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let got: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(got, want, "{name}");
    }

    fn case(name: &str, failure: Option<&str>) -> Case {
        Case {
            name: name.into(),
            failure: failure.map(str::to_string),
        }
    }

    fn ran(file: &str, cases: Vec<Case>, failure: Option<&str>) -> Ran {
        Ran {
            file: format!("dist/test/{file}"),
            cases,
            failure: failure.map(str::to_string),
        }
    }

    #[test]
    fn every_case_passed_answers_the_pass_sample() {
        let (text, failed) = answer(&[ran(
            "map.wasm",
            vec![case("draws the map", None), case("keeps the old map", None)],
            None,
        )]);
        same(&text, "plugin-test.pass.json");
        assert_eq!(failed, 0);
    }

    #[test]
    fn a_failed_case_and_a_test_that_did_not_run_answer_the_fail_sample() {
        let (text, failed) = answer(&[
            ran(
                "map.wasm",
                vec![
                    case("draws the map", None),
                    case("keeps the old map", Some("expected 2 rooms, got 3")),
                ],
                None,
            ),
            ran("old.wasm", vec![], Some("not a component: a core module")),
        ]);
        same(&text, "plugin-test.fail.json");
        assert_eq!(failed, 2);
    }
}
