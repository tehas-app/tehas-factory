//! `tehas plugin test <dir> [--filter <text>] [--json]`: runs a plugin's
//! built tests, each component of `dist/test/*.wasm` in its folder, on the
//! operator against the fakes of the host, and says each case by name. The
//! tests run in the operator's own program, `tehas-operator test`, beside
//! this one, so the console links no wasmtime: this command runs it, reads
//! the one object it prints, api/plugin-test.schema.json, and says it.
//! With `--json` it prints that object; the tests of this file hold what
//! it prints to the samples beside it, api/plugin-test.pass.json and
//! api/plugin-test.fail.json.
//!
//! Exit: 0 every case passed; 1 a case failed, or a test did not run, or
//! the operator could not be run or gave no answer that reads; 78 the
//! feature is off, or the folder holds no manifest that reads or no test.

use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use tehas_core::text::coded;
use tehas_core::{exit, features, outln};

/// The operator's program, beside this one.
pub const OPERATOR: &str = "tehas-operator";

/// What the operator answers and `--json` prints.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Answer {
    api: u8,
    tests: Vec<Test>,
    passed: usize,
    failed: usize,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Test {
    file: String,
    cases: Vec<Case>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
}

/// The operator's answer, read as the schema holds it: version 1, each
/// file a `.wasm` of `dist/test`, and counts that are its cases'. A test
/// that did not run counts as failed.
fn read(text: &[u8]) -> Result<Answer, String> {
    // The derived reader takes a struct's values as a bare list too, and the
    // schema wants an object.
    if text.trim_ascii_start().first() != Some(&b'{') {
        return Err("no object".to_string());
    }
    let a: Answer = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    if a.api != 1 {
        return Err(format!("api {}", a.api));
    }
    if let Some(t) = a.tests.iter().find(|t| {
        let name = t.file.strip_prefix("dist/test/").unwrap_or_default();
        name.len() <= ".wasm".len() || !name.ends_with(".wasm") || name.contains('/')
    }) {
        return Err(format!("a test file {}", t.file));
    }
    let failed: usize = a
        .tests
        .iter()
        .map(|t| {
            usize::from(t.failure.is_some())
                + t.cases.iter().filter(|c| c.failure.is_some()).count()
        })
        .sum();
    let passed = a
        .tests
        .iter()
        .flat_map(|t| &t.cases)
        .filter(|c| c.failure.is_none())
        .count();
    if (passed, failed) != (a.passed, a.failed) {
        return Err(format!(
            "counts {} passed, {} failed for {passed} and {failed}",
            a.passed, a.failed
        ));
    }
    Ok(a)
}

/// The lines of the text: each case, a test that did not run, and the
/// count.
fn text(a: &Answer) -> Vec<String> {
    let mut out = Vec::new();
    for t in &a.tests {
        if let Some(why) = &t.failure {
            out.push(format!("fail  {}: did not run: {why}", t.file));
        }
        for c in &t.cases {
            match &c.failure {
                None => out.push(format!("pass  {}  {}", t.file, c.name)),
                Some(why) => out.push(format!("fail  {}  {}: {why}", t.file, c.name)),
            }
        }
    }
    out.push(format!("{} passed, {} failed", a.passed, a.failed));
    out.iter().map(|l| coded(l)).collect()
}

/// What the operator's program at `program` made of the tests: its
/// answer, or the exit to give with nothing printed. Its error lines reach
/// standard error as it wrote them. It fails closed: a program that does
/// not run, ends by a signal or with a status of its own, or answers
/// nothing that reads, or a status its answer does not bear out, is a run
/// that did not succeed.
fn ask(program: &Path, dir: &str, filter: Option<&str>) -> Result<Answer, u8> {
    const WHAT: &str = "tehas plugin test";
    let mut command = Command::new(program);
    command.arg("test").arg(dir);
    if let Some(f) = filter {
        command.arg("--filter").arg(f);
    }
    let out = match command
        .env_clear()
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(out) => out,
        Err(why) => {
            eprintln!("{WHAT}: {} cannot run: {why}", program.display());
            return Err(exit::FAILED);
        }
    };
    let code = out.status.code();
    if code == Some(exit::SETTINGS.into()) {
        return Err(exit::SETTINGS);
    }
    let a = match code {
        Some(0 | 1) => read(&out.stdout).map_err(|why| {
            eprintln!(
                "{WHAT}: {} gave no answer that reads: {}",
                program.display(),
                coded(&why)
            );
            exit::FAILED
        })?,
        _ => {
            eprintln!("{WHAT}: {} ended with {}", program.display(), out.status);
            return Err(exit::FAILED);
        }
    };
    if (a.failed == 0) != (code == Some(0)) {
        eprintln!(
            "{WHAT}: {} ended with {} for {} failed",
            program.display(),
            out.status,
            a.failed
        );
        return Err(exit::FAILED);
    }
    Ok(a)
}

/// Runs the tests of the plugin in `dir` on the operator's program at
/// `program`, None when this program cannot find itself; the feature's
/// switch is read with `get`.
pub fn main(
    dir: &str,
    filter: Option<&str>,
    json: bool,
    get: &dyn Fn(&str) -> String,
    program: Option<&Path>,
) -> u8 {
    const WHAT: &str = "tehas plugin test";
    if let Err(why) = features::needs("plugins", WHAT, get) {
        eprintln!("{WHAT}: {why}");
        return exit::SETTINGS;
    }
    let Some(program) = program else {
        eprintln!("{WHAT}: this program cannot find itself, nor {OPERATOR} beside it");
        return exit::FAILED;
    };
    let a = match ask(program, dir, filter) {
        Ok(a) => a,
        Err(code) => return code,
    };
    if json {
        match serde_json::to_string(&a) {
            Ok(j) => outln!("{j}"),
            Err(why) => {
                eprintln!("{WHAT}: the answer could not be written: {why}");
                return exit::FAILED;
            }
        }
    } else {
        for line in text(&a) {
            outln!("{line}");
        }
    }
    if a.failed == 0 {
        exit::OK
    } else {
        exit::FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sample `name` of api/, as its text.
    fn sample(name: &str) -> String {
        let file = format!("{}/../../api/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(file).unwrap()
    }

    /// The answer and the sample `name` of api/, each as the JSON it says.
    fn same(a: &Answer, name: &str) {
        let want: serde_json::Value = serde_json::from_str(&sample(name)).unwrap();
        assert_eq!(serde_json::to_value(a).unwrap(), want, "{name}");
    }

    /// The feature on, as a debug build reads it: named in the test
    /// variable and switched on.
    fn on(n: &str) -> String {
        match n {
            features::TEST_VAR => "plugins".into(),
            "TEHAS_PLUGIN" => "on".into(),
            _ => String::new(),
        }
    }

    /// A stand in for the operator's program in `d`: a script that writes
    /// `answer` and exits `code`, and the words it was given to `args`.
    fn program(d: &Path, answer: &str, code: i32) -> std::path::PathBuf {
        let path = d.join(OPERATOR);
        std::fs::write(d.join("answer"), answer).unwrap();
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{dir}/args'\ncat '{dir}/answer'\nexit {code}\n",
            dir = d.display()
        );
        tehas_core::testing::write_exe(&path, script).unwrap();
        path
    }

    #[test]
    fn every_case_passed_reads_and_prints_the_pass_sample() {
        let a = read(sample("plugin-test.pass.json").as_bytes()).unwrap();
        same(&a, "plugin-test.pass.json");
        assert_eq!(
            text(&a),
            [
                "pass  dist/test/map.wasm  draws the map",
                "pass  dist/test/map.wasm  keeps the old map",
                "2 passed, 0 failed",
            ]
        );
    }

    #[test]
    fn a_failed_case_and_a_test_that_did_not_run_read_and_print_the_fail_sample() {
        let a = read(sample("plugin-test.fail.json").as_bytes()).unwrap();
        same(&a, "plugin-test.fail.json");
        assert_eq!(a.failed, 2);
        assert_eq!(
            text(&a),
            [
                "pass  dist/test/map.wasm  draws the map",
                "fail  dist/test/map.wasm  keeps the old map: expected 2 rooms, got 3",
                "fail  dist/test/old.wasm: did not run: not a component: a core module",
                "1 passed, 2 failed",
            ]
        );
    }

    #[test]
    fn an_answer_the_schema_does_not_hold_does_not_read() {
        let pass = sample("plugin-test.pass.json");
        for bad in [
            String::new(),
            "{".to_string(),
            "null".to_string(),
            pass.replace(r#""api": 1"#, r#""api": 2"#),
            pass.replace(r#""passed": 2"#, r#""passed": 3"#),
            pass.replace(r#""failed": 0"#, r#""failed": 1"#),
            pass.replace(r#""api": 1"#, r#""api": 1, "more": 1"#),
            pass.replace("dist/test/map.wasm", "dist/test/../map.wasm"),
            pass.replace("dist/test/map.wasm", "dist/map.wasm"),
            pass.replace("dist/test/map.wasm", "dist/test/.wasm"),
        ] {
            assert_ne!(bad, pass);
            assert!(read(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    /// The answer is an object. The same values as a bare list, which a
    /// struct's reader takes too, are no answer, and the run fails.
    #[test]
    fn a_list_of_the_answers_values_is_no_answer() {
        let d = tehas_core::testdir::TestDir::new("plugin-test-list");
        for list in ["[1,[],0,0]", " \n[1,[],0,0]"] {
            let p = program(&d, list, 0);
            assert_eq!(
                main("p", None, false, &on, Some(&p)),
                exit::FAILED,
                "{list:?}"
            );
            assert_eq!(read(list.as_bytes()), Err("no object".to_string()));
        }
        let spaced = format!(" \t\r\n{}", sample("plugin-test.pass.json"));
        assert!(read(spaced.as_bytes()).is_ok(), "an object after spaces");
    }

    #[test]
    fn it_runs_the_operator_with_the_folder_and_the_filter_and_says_its_answer() {
        let d = tehas_core::testdir::TestDir::new("plugin-test-program");
        let p = program(&d, &sample("plugin-test.pass.json"), 0);
        assert_eq!(main("plug in", Some("map"), true, &on, Some(&p)), exit::OK);
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert_eq!(args, "test\nplug in\n--filter\nmap\n");
        let p = program(&d, &sample("plugin-test.fail.json"), 1);
        assert_eq!(main("p", None, false, &on, Some(&p)), exit::FAILED);
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert_eq!(args, "test\np\n");
    }

    #[test]
    fn it_fails_closed_when_the_operator_does_not_answer() {
        let d = tehas_core::testdir::TestDir::new("plugin-test-closed");
        let pass = sample("plugin-test.pass.json");
        let fail = sample("plugin-test.fail.json");
        // No program there.
        assert_eq!(
            main("p", None, false, &on, Some(&d.join(OPERATOR))),
            exit::FAILED
        );
        // A file there that does not run.
        std::fs::write(d.join("plain"), "x").unwrap();
        assert_eq!(
            main("p", None, false, &on, Some(&d.join("plain"))),
            exit::FAILED
        );
        for (answer, code, want) in [
            // The folder refused: its why is the operator's.
            ("", 78, exit::SETTINGS),
            // A status of its own, a bad argument or a crash.
            (pass.as_str(), 2, exit::FAILED),
            (pass.as_str(), 64, exit::FAILED),
            (pass.as_str(), 101, exit::FAILED),
            // An answer that does not read.
            ("", 0, exit::FAILED),
            ("{\"api\":1", 0, exit::FAILED),
            ("not json", 1, exit::FAILED),
            // A status its answer does not bear out.
            (pass.as_str(), 1, exit::FAILED),
            (fail.as_str(), 0, exit::FAILED),
        ] {
            let p = program(&d, answer, code);
            assert_eq!(
                main("p", None, true, &on, Some(&p)),
                want,
                "{code} {answer}"
            );
        }
        // This program cannot find itself.
        assert_eq!(main("p", None, false, &on, None), exit::FAILED);
        // Killed by a signal.
        let p = d.join(OPERATOR);
        tehas_core::testing::write_exe(&p, "#!/bin/sh\nkill -9 $$\n").unwrap();
        assert_eq!(main("p", None, false, &on, Some(&p)), exit::FAILED);
    }

    #[test]
    fn with_the_feature_off_it_exits_78_and_runs_nothing() {
        let d = tehas_core::testdir::TestDir::new("plugin-test-off");
        let p = program(&d, &sample("plugin-test.pass.json"), 0);
        let off = |_: &str| String::new();
        assert_eq!(main(".", None, false, &off, Some(&p)), exit::SETTINGS);
        assert!(!d.join("args").exists());
    }

    #[test]
    fn with_the_feature_on_a_bad_folder_exits_78_from_the_operator() {
        let d = tehas_core::testdir::TestDir::new("plugin-test-bad");
        let p = program(&d, "", 78);
        assert!(features::needs("plugins", "t", &on).is_ok());
        assert_eq!(main("nowhere", None, false, &on, Some(&p)), exit::SETTINGS);
        assert_eq!(
            std::fs::read_to_string(d.join("args")).unwrap(),
            "test\nnowhere\n"
        );
    }

    /// What a plugin's test names itself or says is shown by its codes; the
    /// answer of `--json` keeps it.
    #[test]
    fn a_case_that_hides_a_character_is_shown_by_its_code() {
        let case = |name: &str, why: Option<&str>| Case {
            name: name.into(),
            failure: why.map(Into::into),
        };
        let a = Answer {
            api: 1,
            tests: vec![Test {
                file: "dist/test/a.wasm".into(),
                cases: vec![
                    case("draws\u{1b}[2K", None),
                    case("b", Some("two\u{202e}\nlines")),
                ],
                failure: Some("c\u{200f}".into()),
            }],
            passed: 1,
            failed: 2,
        };
        assert_eq!(
            text(&a)[..3],
            [
                r"fail  dist/test/a.wasm: did not run: c\u{200f}",
                r"pass  dist/test/a.wasm  draws\u{1b}[2K",
                r"fail  dist/test/a.wasm  b: two\u{202e}\nlines",
            ]
        );
        let json = serde_json::to_string(&a).unwrap();
        assert!(json.contains("two\u{202e}\\nlines"), "{json}");
    }
}
