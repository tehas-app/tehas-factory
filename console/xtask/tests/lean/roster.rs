//! `tehas-lean lean-roster` over a small workspace of its own, built by the
//! real cargo: what the report names, and the status it ends with.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tehas_core::testing;

const PASSES: &str = "#[test]\nfn passes() {}\n";
const RED: &str = "#[test]\nfn fails() { panic!() }\n#[test]\nfn passes() {}\n";
const BROKEN: &str = "#[test]\nfn never() { no_such_name }\n";

const CARGO: &str = r#"#!/bin/sh
cd 'TREE' || exit 1
echo "$*" >>calls
case $1 in
  fetch) [ ! -e no-network ] || { echo "error: failed to download" >&2; exit 101; }; : >fetched ;;
  test) [ -e fetched ] || { echo "error: --offline was specified" >&2; exit 101; } ;;
esac
exec 'REAL' "$@"
"#;

/// A checkout with the packages `a`, `b` and `c`, which has no tests, and the
/// test files it is given.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str, tests: &[(&str, &str)]) -> Tree {
        let t = Tree(std::env::temp_dir().join(format!("lean-{name}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&t.0);
        t.write(
            "console/Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\", \"c\"]\nresolver = \"2\"\n",
        );
        let mut lock = String::from("version = 4\n");
        for p in ["a", "b", "c"] {
            t.write(
                &format!("console/{p}/Cargo.toml"),
                &format!("[package]\nname = \"{p}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
            );
            t.write(&format!("console/{p}/src/main.rs"), "fn main() {}\n");
            lock += &format!("\n[[package]]\nname = \"{p}\"\nversion = \"0.1.0\"\n");
        }
        t.write("console/Cargo.lock", &lock);
        for (file, text) in tests {
            t.write(&format!("console/{file}"), text);
        }
        t
    }

    fn write(&self, file: &str, text: &str) {
        let to = self.0.join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, text).unwrap();
    }

    /// The roster's status, and each test of its report with whether it
    /// passed, as `a::ok passes true`.
    fn roster(&self) -> (Option<i32>, Vec<String>) {
        let report = self.0.join("report.xml");
        let mut c = self.lean("lean-roster");
        let (code, _) = ran(c.arg("--report").arg(&report));
        let text = fs::read_to_string(&report).unwrap_or_default();
        let mut tests = named(&text);
        tests.retain(|t| t != "lean-roster::scratch (nothing left) true");
        tests.sort();
        (code, tests)
    }

    /// `tehas-lean <command> --root <this tree>`, building in the tree.
    fn lean(&self, command: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-lean"));
        c.args([command, "--root"])
            .arg(&self.0)
            .env("PATH", self.path());
        c
    }

    /// The real cargo, first in PATH, as a cycle's container has it: with an
    /// empty registry, so nothing builds offline before a fetch, and with no
    /// network where the tree holds `no-network`. It notes its arguments.
    fn path(&self) -> String {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let stub = CARGO
            .replace("TREE", &self.0.display().to_string())
            .replace("REAL", &cargo);
        fs::create_dir_all(self.0.join("bin")).unwrap();
        testing::write_exe(self.0.join("bin/cargo"), stub).unwrap();
        format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        )
    }

    fn builds(&self) -> usize {
        fs::read_to_string(self.0.join("calls"))
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("test ") || l.starts_with("build "))
            .count()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The status of `c` and what it wrote.
fn ran(c: &mut Command) -> (Option<i32>, String) {
    let out = c.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    eprintln!("{said}");
    (out.status.code(), said.into_owned())
}

fn named(report: &str) -> Vec<String> {
    report
        .lines()
        .filter_map(|l| {
            let (class, rest) = l
                .strip_prefix("<testcase classname=\"")?
                .split_once("\" name=\"")?;
            let (name, rest) = rest.split_once('"')?;
            Some(format!("{class} {name} {}", rest == "/>"))
        })
        .collect()
}

/// What the tests of a workspace may ask cargo for.
fn asks(package: &str, root: &Path) -> String {
    format!(
        "#[test]\nfn finds_its_place() {{\n    \
         let dir = std::path::Path::new({:?});\n    \
         assert_eq!(std::env::current_dir().unwrap(), dir);\n    \
         assert_eq!(std::env::var_os(\"CARGO_MANIFEST_DIR\").unwrap(), dir);\n    \
         assert_eq!(std::env::var(\"CARGO_PKG_NAME\").unwrap(), {package:?});\n    \
         assert!(std::env::var_os(\"CARGO_BIN_EXE_{package}\").is_some());\n    \
         let own = std::path::Path::new(env!(\"CARGO_BIN_EXE_{package}\"));\n    \
         assert!(own.is_file());\n    \
         assert!(own.with_file_name(\"c\").is_file(), \"the command of a package without tests\");\n}}\n",
        root.join("console").join(package)
    )
}

#[test]
fn a_clean_workspace_is_built_in_one_go_and_every_test_named_but_the_ignored() {
    let t = Tree::new(
        "clean",
        &[
            ("a/tests/ok.rs", PASSES),
            (
                "a/tests/twin.rs",
                "#[test]\nfn passes() {}\n#[test]\n#[ignore = \"slow\"]\nfn slow() {}\n",
            ),
            (
                "b/tests/twin.rs",
                "mod deep { #[test]\n#[should_panic]\nfn panics() { panic!() } }\n",
            ),
        ],
    );
    let root = fs::canonicalize(&t.0).unwrap();
    t.write("console/b/tests/asks.rs", &asks("b", &root));
    let (code, tests) = t.roster();
    assert_eq!(
        tests,
        [
            "a::ok (build) true",
            "a::ok (tests) true",
            "a::ok passes true",
            "a::twin (build) true",
            "a::twin (tests) true",
            "a::twin passes true",
            "b::asks (build) true",
            "b::asks (tests) true",
            "b::asks finds_its_place true",
            "b::twin (build) true",
            "b::twin (tests) true",
            "b::twin deep::panics - should panic true",
        ]
    );
    assert_eq!(code, Some(0));
    assert_eq!(t.builds(), 2, "one build and one run for all");
}

#[test]
fn a_program_that_does_not_build_is_red_by_name_and_hides_no_other() {
    let t = Tree::new(
        "broken",
        &[
            ("a/tests/ok.rs", PASSES),
            ("a/tests/twin.rs", BROKEN),
            ("b/tests/twin.rs", PASSES),
            ("b/tests/red.rs", RED),
            ("b/tests/zed.rs", PASSES),
        ],
    );
    let (code, tests) = t.roster();
    assert_eq!(
        tests,
        [
            "a::ok (build) true",
            "a::ok (tests) true",
            "a::ok passes true",
            "a::twin (build) false",
            "b::red (build) true",
            "b::red (tests) true",
            "b::red fails false",
            "b::red passes true",
            "b::twin (build) true",
            "b::twin (tests) true",
            "b::twin passes true",
            "b::zed (build) true",
            "b::zed (tests) true",
            "b::zed passes true",
        ]
    );
    assert_eq!(code, Some(1));
}

#[test]
fn a_package_that_does_not_build_leaves_the_others_their_tests() {
    let t = Tree::new(
        "package",
        &[
            ("a/src/main.rs", "fn main() { no_such_name }\n"),
            ("a/tests/ok.rs", PASSES),
            ("b/tests/ok.rs", PASSES),
        ],
    );
    let (code, tests) = t.roster();
    assert_eq!(
        tests,
        [
            "a::ok (build) false",
            "b::ok (build) true",
            "b::ok (tests) true",
            "b::ok passes true"
        ]
    );
    assert_eq!(code, Some(1));
}

#[test]
fn a_program_that_ends_badly_with_no_failing_test_is_no_verdict() {
    let t = Tree::new(
        "ends",
        &[
            (
                "a/tests/ends.rs",
                "extern \"C\" {\n    fn atexit(f: extern \"C\" fn()) -> i32;\n    \
                 fn _exit(code: i32) -> !;\n}\n\
                 extern \"C\" fn three() { unsafe { _exit(3) } }\n\
                 #[test]\nfn passes() { unsafe { atexit(three) }; }\n",
            ),
            ("b/tests/ok.rs", PASSES),
        ],
    );
    let (code, tests) = t.roster();
    assert_eq!(
        tests,
        [
            "a::ends (build) true",
            "a::ends (tests) true",
            "a::ends passes true",
            "b::ok (build) true",
            "b::ok (tests) true",
            "b::ok passes true"
        ]
    );
    assert_eq!(code, Some(2));
}

/// The hung test starts a child that holds its output open, which must not
/// hold the roster either. One thread, so that tests after it never start.
#[test]
fn a_program_that_hangs_is_ended_and_its_unfinished_tests_are_red() {
    let t = Tree::new(
        "hangs",
        &[
            (
                "a/tests/hangs.rs",
                "#[test]\nfn early() {}\n\
                 #[test]\nfn hangs() {\n    \
                 std::process::Command::new(\"sleep\").arg(\"40\").spawn().unwrap();\n    \
                 loop { std::thread::park() }\n}\n\
                 #[test]\nfn late() {}\n\
                 #[test]\n#[ignore]\nfn slow() {}\n",
            ),
            ("b/tests/ok.rs", PASSES),
        ],
    );
    let begun = Instant::now();
    let report = t.0.join("report.xml");
    let mut c = t.lean("lean-roster");
    c.arg("--report").arg(&report).args(["--limit", "3"]);
    let (code, _) = ran(c.env("RUST_TEST_THREADS", "1"));
    assert!(begun.elapsed() < Duration::from_secs(38));
    assert_eq!(
        named(&fs::read_to_string(&report).unwrap()),
        [
            "a::hangs (build) true",
            "a::hangs (tests) false",
            "a::hangs early true",
            "a::hangs hangs false",
            "a::hangs late false",
            "b::ok (build) true",
            "b::ok (tests) true",
            "b::ok passes true",
            "lean-roster::scratch (nothing left) true",
        ]
    );
    assert_eq!(code, Some(1));
}

#[test]
fn what_stays_in_the_tests_scratch_is_red() {
    let keeps = "#[test]\nfn keeps() {\n    \
                 let dir = std::env::temp_dir();\n    \
                 std::fs::create_dir(dir.join(\"kept-by-a-test\")).unwrap();\n}\n";
    let t = Tree::new("leaves", &[("a/tests/keeps.rs", keeps)]);
    let report = t.0.join("report.xml");
    let (code, said) = ran(t.lean("lean-roster").arg("--report").arg(&report));
    assert_eq!(
        named(&fs::read_to_string(&report).unwrap()),
        [
            "a::keeps (build) true",
            "a::keeps (tests) true",
            "a::keeps keeps true",
            "lean-roster::scratch (nothing left) false",
        ]
    );
    assert_eq!(code, Some(1));
    assert!(said.contains("kept-by-a-test"), "{said}");
}

/// A test that is red may be so for what it left, and nothing says it is not.
#[test]
fn what_stays_beside_a_red_test_is_not_called_gone() {
    let text = "#[test]\nfn red() {\n    \
                std::fs::write(std::env::temp_dir().join(\"kept-by-a-test\"), \"\").unwrap();\n    \
                panic!()\n}\n";
    let t = Tree::new("both", &[("a/tests/red.rs", text)]);
    let report = t.0.join("report.xml");
    let (code, said) = ran(t.lean("lean-roster").arg("--report").arg(&report));
    assert_eq!(code, Some(1));
    let tests = named(&fs::read_to_string(&report).unwrap());
    assert!(
        tests.contains(&"lean-roster::scratch (nothing left) false".to_string()),
        "{tests:?}"
    );
    assert!(said.contains("kept-by-a-test"), "{said}");
}

#[test]
fn one_file_runs_from_an_empty_registry() {
    let t = Tree::new("one", &[("a/tests/ok.rs", PASSES), ("b/tests/red.rs", RED)]);
    let (code, _) = ran(t.lean("lean-test").arg("console/a/tests/ok.rs"));
    assert_eq!(code, Some(0));
    let (code, said) = ran(t.lean("lean-test").arg("console/b/tests/red.rs"));
    assert_eq!(code, Some(101));
    assert!(
        said.contains("red.rs"),
        "lean reads the file's name: {said}"
    );
}

/// Built by its package alone, `a::gated` would hold no test: `b` asks for the
/// feature. A green run of no test would prove nothing.
#[test]
fn one_file_has_the_workspace_s_features_and_a_test_or_is_not_green() {
    let gated = "#![cfg(feature = \"mask\")]\n#[test]\nfn masks() { panic!() }\n";
    let t = Tree::new(
        "features",
        &[
            ("a/tests/gated.rs", gated),
            ("a/tests/bare.rs", "fn no_test() {}\n"),
            ("a/tests/twin.rs", PASSES),
            ("b/tests/twin.rs", RED),
            ("a/src/lib.rs", ""),
            ("b/src/lib.rs", "pub use a as _;\n"),
        ],
    );
    for (p, more) in [
        ("a", "[features]\nmask = []\n"),
        (
            "b",
            "[dependencies]\na = { path = \"../a\", features = [\"mask\"] }\n",
        ),
    ] {
        let at = t.0.join(format!("console/{p}/Cargo.toml"));
        fs::write(&at, fs::read_to_string(&at).unwrap() + more).unwrap();
    }
    let lock = t.0.join("console/Cargo.lock");
    let text = fs::read_to_string(&lock).unwrap();
    let b = "name = \"b\"\nversion = \"0.1.0\"\n";
    fs::write(
        &lock,
        text.replace(b, &format!("{b}dependencies = [\n \"a\",\n]\n")),
    )
    .unwrap();

    let one = |file: &str| ran(t.lean("lean-test").arg(format!("console/{file}")));
    let (code, said) = one("a/tests/gated.rs");
    assert_eq!(code, Some(101), "{said}");
    let (code, said) = one("a/tests/bare.rs");
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("names no test") && !said.contains("bare"),
        "{said}"
    );
    assert_eq!(one("a/tests/twin.rs").0, Some(0), "its twin in b is red");
    assert_eq!(one("b/tests/twin.rs").0, Some(101));
}

/// Lean reads a run that names the test's file as red, and a roster with no
/// report as one that did not run.
#[test]
fn a_fetch_that_fails_is_no_red_test() {
    let t = Tree::new("unfetched", &[("a/tests/ok.rs", PASSES)]);
    t.write("no-network", "");
    for file in ["console/a/tests/ok.rs", ".lean-runner-probe.test"] {
        let (code, said) = ran(t.lean("lean-test").arg(file));
        assert_eq!(code, Some(2), "{file}");
        assert!(!said.contains("ok.rs") && !said.contains("probe"), "{said}");
        assert!(said.contains("could not run"), "{said}");
    }
    t.write("report.xml", "of a run before");
    let (code, tests) = t.roster();
    assert_eq!((code, tests), (Some(2), vec![]));
    assert!(!t.0.join("report.xml").exists(), "no report, so no verdict");
}

/// A file that a missing feature empties compiles, and passes with nothing run.
#[test]
fn a_program_that_names_no_test_is_red_and_one_of_ignored_tests_is_not() {
    let t = Tree::new(
        "empty",
        &[
            ("a/tests/bare.rs", "fn no_test() {}\n"),
            (
                "a/tests/gated.rs",
                "#![cfg(feature = \"mask\")]\n#[test]\nfn masks() {}\n",
            ),
            (
                "b/tests/slow.rs",
                "#[test]\n#[ignore = \"slow\"]\nfn slow() {}\n",
            ),
        ],
    );
    let (code, tests) = t.roster();
    assert_eq!(
        tests,
        [
            "a::bare (build) true",
            "a::bare (tests) false",
            "a::gated (build) true",
            "a::gated (tests) false",
            "b::slow (build) true",
            "b::slow (tests) true",
        ]
    );
    assert_eq!(code, Some(1));
}

/// As console/adapter-api/build.rs: a recipe that writes into the tree and has
/// cargo watch it. The program of `a` would see its command built again.
#[test]
fn a_recipe_that_writes_into_the_tree_does_not_build_all_twice() {
    let recipe = "fn main() {\n    \
                  println!(\"cargo:rerun-if-changed=made\");\n    \
                  if !std::path::Path::new(\"made\").exists() {\n        \
                  std::thread::sleep(std::time::Duration::from_millis(50));\n        \
                  std::fs::write(\"made\", \"\").unwrap();\n    }\n    \
                  let at = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap() + \"/runs\";\n    \
                  let runs = std::fs::read_to_string(&at).unwrap_or_default();\n    \
                  std::fs::write(at, runs + \"x\").unwrap();\n}\n";
    let t = Tree::new(
        "recipe",
        &[
            ("a/build.rs", recipe),
            ("a/tests/early.rs", PASSES),
            ("a/tests/ok.rs", PASSES),
            ("b/tests/other.rs", PASSES),
        ],
    );
    for file in ["console/a/Cargo.toml", "console/Cargo.lock"] {
        let at = t.0.join(file);
        let text = fs::read_to_string(&at).unwrap();
        fs::write(&at, text.replace("\"a\"", "\"tehas-adapter-api\"")).unwrap();
    }
    let (code, tests) = t.roster();
    assert_eq!(code, Some(0), "{tests:?}");
    // Once for the target ahead of the rest, and once as its file was new.
    let runs = fs::read_to_string(t.0.join("console/a/runs")).unwrap();
    assert_eq!(runs, "xx");
    let calls = fs::read_to_string(t.0.join("calls")).unwrap();
    let first = calls.lines().find(|l| l.contains("--no-run")).unwrap();
    assert!(first.contains("early"), "{calls}");
}

/// The names are those of the lists in src/lean.rs and src/timed.rs.
#[test]
fn timed_laws_run_alone_and_the_longest_starts_before_the_rest() {
    let notes = |what: &str, root: &Path| {
        let log = root.join("log");
        format!(
            "fn note(w: &str) {{\n    use std::io::Write as _;\n    \
             let f = std::fs::File::options().append(true).create(true).open({log:?});\n    \
             f.unwrap().write_all(w.as_bytes()).unwrap();\n}}\n\
             fn run() {{\n    note({:?});\n    \
             std::thread::sleep(std::time::Duration::from_millis(300));\n    note({:?});\n}}\n\
             #[test]\nfn one() {{ run() }}\n#[test]\nfn two() {{ run() }}\n\
             #[test]\nfn three() {{ run() }}\n",
            format!("{what}<"),
            format!("{what}>")
        )
    };
    let t = Tree::new("order", &[]);
    for (file, what) in [
        ("a/tests/ok.rs", "r"),
        ("a/tests/graphql_laws.rs", "t"),
        ("a/tests/page_bound.rs", "p"),
        ("b/tests/gate_bound.rs", "g"),
        ("b/tests/dispatch_taken_off.rs", "f"),
    ] {
        t.write(&format!("console/{file}"), &notes(what, &t.0));
    }
    let mut c = t.lean("lean-roster");
    c.arg("--report").arg(t.0.join("report.xml"));
    // The laws one at a time, the longest as many as the places, the others as
    // the caller says.
    c.args(["--at-once", "3"]).env("RUST_TEST_THREADS", "2");
    let (code, said) = ran(&mut c);
    assert_eq!(code, Some(0));
    let words = "lean-roster: laws on time, one after another with no other test:\n";
    assert!(said.contains(words), "{said}");
    for what in ["took longest", "ended last"] {
        assert!(said.contains(what), "{said}");
    }
    // Two tests at a time where a third waits: 600 ms.
    let report = fs::read_to_string(t.0.join("report.xml")).unwrap();
    let suite = report.lines().find(|l| l.contains("\"a::ok\"")).unwrap();
    let time = suite.split("time=\"").nth(1).unwrap();
    let time: f64 = time.split('"').next().unwrap().parse().unwrap();
    assert!((0.6..20.0).contains(&time), "{suite}");
    let log = fs::read_to_string(t.0.join("log")).unwrap();
    // Three programs of three laws, and no law begins before the last has ended.
    let laws = log.split_at(log.find("f<").unwrap()).0;
    let one_by_one = "t<t>".repeat(3) + &"p<p>".repeat(3) + &"g<g>".repeat(3);
    assert_eq!(laws, one_by_one, "{log}");
    // The rest runs beside the longest, so each by its own notes.
    let of = |what: char| -> String {
        let notes: Vec<char> = log.chars().collect();
        let own = notes.chunks(2).filter(|n| n[0] == what);
        own.map(|n| n[1]).collect()
    };
    assert!(of('f').starts_with("<<<"), "{log}");
    assert!(of('r').starts_with("<<>"), "{log}");
}

/// Lean leaves the base out when the head's roster is green, so a test that
/// has no verdict must not be passed over.
#[test]
fn a_program_that_ends_before_its_tests_are_done_is_red() {
    let ends = "#[test]\nfn a_ends() { std::process::exit(0) }\n#[test]\nfn b_red() { panic!() }\n";
    // Between a test's name and its verdict, or before the name.
    let child = "#[test]\nfn says() {\n    \
                 std::process::Command::new(\"printf\").arg(\"hi\").status().unwrap();\n}\n\
                 #[test]\nfn z() {}\n";
    let last = "#[test]\nfn ends() {\n    \
                std::process::Command::new(\"printf\").arg(\"\\ntest ends ... ok\\n\").status().unwrap();\n    \
                std::process::exit(0)\n}\n";
    let t = Tree::new(
        "short",
        &[
            ("a/tests/ends.rs", ends),
            ("a/tests/child.rs", child),
            ("b/tests/last.rs", last),
            ("b/tests/ok.rs", PASSES),
        ],
    );
    // Beside each other, the second may have its verdict before the end.
    for threads in ["1", "4"] {
        let report = t.0.join("report.xml");
        let mut c = t.lean("lean-roster");
        c.arg("--report").arg(&report);
        let (code, said) = ran(c.env("RUST_TEST_THREADS", threads));
        assert_eq!(code, Some(1), "{threads}");
        let tests = named(&fs::read_to_string(&report).unwrap());
        for program in ["a::ends", "a::child", "b::last"] {
            let red = format!("{program} (tests) false");
            assert!(tests.contains(&red), "{threads}: {tests:?}");
        }
        assert!(
            tests.contains(&"b::ok (tests) true".to_string()),
            "{tests:?}"
        );
        assert!(
            said.contains("a::ends names 2 tests and gave no verdict of "),
            "{said}"
        );
        assert!(
            said.contains("b::last ended before its last line"),
            "{said}"
        );
    }
    for (file, code) in [
        ("a/tests/ends.rs", 1),
        ("a/tests/child.rs", 1),
        ("b/tests/ok.rs", 0),
    ] {
        let file = format!("console/{file}");
        let (ended, said) = ran(t.lean("lean-test").arg(&file).env("RUST_TEST_THREADS", "1"));
        assert_eq!(ended, Some(code), "{file}");
        assert!(
            code == 0 || said.contains(&format!("lean-test: {file}: ")),
            "{said}"
        );
    }
}

/// As the tests of this crate, whose children are test programs too. The child
/// writes a second later, when the verdict of `z` stands: libtest writes a
/// verdict in three pieces, and a child's words between them would tear it.
#[test]
fn a_verdict_that_a_child_writes_is_none_of_the_program_s() {
    let text = "#[test]\nfn own() {\n    \
                std::thread::sleep(std::time::Duration::from_secs(1));\n    \
                std::process::Command::new(\"printf\").arg(\"\\ntest inner ... ok\\n\")\n        \
                .status().unwrap();\n}\n#[test]\nfn z() {}\n";
    let t = Tree::new("foreign", &[("a/tests/own.rs", text)]);
    let report = t.0.join("report.xml");
    let mut c = t.lean("lean-roster");
    c.arg("--report").arg(&report);
    let (code, said) = ran(c.env("RUST_TEST_THREADS", "2"));
    assert_eq!(code, Some(0), "{said}");
    let all = [
        "a::own (build) true",
        "a::own (tests) true",
        "a::own own true",
        "a::own z true",
    ];
    let mut tests = named(&fs::read_to_string(&report).unwrap());
    tests.retain(|t| t.starts_with("a::"));
    tests.sort();
    assert_eq!(tests, all);
}

/// What a red test prints is shown after the verdicts, and may look like some.
#[test]
fn the_words_of_a_red_test_are_no_verdicts() {
    let red = "#[test]\nfn red() { println!(\"test red ... ok\"); panic!() }\n";
    let (code, tests) = Tree::new("inner", &[("a/tests/red.rs", red)]).roster();
    let all = [
        "a::red (build) true",
        "a::red (tests) true",
        "a::red red false",
    ];
    assert_eq!((code, &*tests), (Some(1), &all.map(String::from)[..]));
}

/// As this very crate's: cargo gives the path of such a target with its `..`.
#[test]
fn a_target_beside_its_package_is_run_like_any_other() {
    let t = Tree::new(
        "beside",
        &[("tests/of-a/far.rs", RED), ("b/tests/ok.rs", PASSES)],
    );
    let at = t.0.join("console/a/Cargo.toml");
    let text = fs::read_to_string(&at).unwrap();
    let far = "[[bin]]\nname = \"a\"\npath = \"../bins/a.rs\"\n\
               [[test]]\nname = \"far\"\npath = \"../tests/of-a/far.rs\"\n";
    fs::write(&at, text + far).unwrap();
    t.write("console/bins/a.rs", "fn main() {}\n");
    let far = |tests: &[String]| -> Vec<String> {
        let own = tests.iter().filter(|t| t.starts_with("a::"));
        own.cloned().collect()
    };
    let want = [
        "a::far (build) true",
        "a::far (tests) true",
        "a::far fails false",
        "a::far passes true",
    ];
    assert_eq!(far(&t.roster().1), want);
    // Beside a program that does not build, where each command must have.
    t.write("console/b/tests/broken.rs", BROKEN);
    assert_eq!(far(&t.roster().1), want);
}

/// Lean shows what the roster writes to standard error, and nothing of cargo's.
#[test]
fn the_words_of_a_failed_test_are_on_standard_error() {
    let red = "#[test]\nfn fails() { panic!(\"why it fails\") }\n\
               #[test]\nfn passes() { println!(\"of no use\") }\n";
    let t = Tree::new("words", &[("a/tests/red.rs", red)]);
    let mut c = t.lean("lean-roster");
    let out = c.arg("--report").arg(t.0.join("report.xml")).output();
    let said = String::from_utf8(out.unwrap().stderr).unwrap();
    assert!(said.contains("lean-roster: a::red\nfailures:"), "{said}");
    assert!(said.contains("why it fails"), "{said}");
    assert!(!said.contains("of no use"), "{said}");
    assert!(
        said.contains("CPUs for ") && said.contains("free memory "),
        "{said}"
    );
}

/// A service and a container start with 1,024, and the programs of many tests
/// need more.
#[test]
fn the_tests_get_a_higher_limit_of_open_files_than_a_container_starts_with() {
    let of = |text: &str| -> Vec<u64> {
        let line = text.lines().find(|l| l.starts_with("Max open files"));
        let words = line.unwrap().split_whitespace().skip(3).take(2);
        words.map(|w| w.parse().unwrap_or(u64::MAX)).collect()
    };
    let hard = of(&fs::read_to_string("/proc/self/limits").unwrap())[1];
    let t = Tree::new("files", &[]);
    let seen = t.0.join("seen");
    let copies = format!(
        "#[test]\nfn copies() {{ std::fs::copy(\"/proc/self/limits\", {seen:?}).unwrap(); }}\n"
    );
    t.write("console/a/tests/limit.rs", &copies);
    // The hard limit falls with the soft one where neither is named.
    for (limit, soft) in [
        ("ulimit -Sn 1024", hard.min(65_536)),
        ("ulimit -n 1024", 1024),
    ] {
        let report = t.0.join("report.xml");
        for args in [
            vec![
                "lean-roster".as_ref(),
                "--root".as_ref(),
                t.0.as_os_str(),
                "--report".as_ref(),
                report.as_os_str(),
            ],
            vec![
                "lean-test".as_ref(),
                "--root".as_ref(),
                t.0.as_os_str(),
                "console/a/tests/limit.rs".as_ref(),
            ],
        ] {
            let _ = fs::remove_file(&seen);
            let mut c = Command::new("sh");
            c.args([
                "-c",
                &format!("{limit} && exec \"$0\" \"$@\""),
                env!("CARGO_BIN_EXE_tehas-lean"),
            ]);
            let (code, said) = ran(c.args(&args).env("PATH", t.path()));
            assert_eq!(code, Some(0), "{said}");
            assert_eq!(
                of(&fs::read_to_string(&seen).unwrap())[0],
                soft,
                "{limit}: {args:?}"
            );
            let low = said.contains(&format!("the hard limit of open files is {soft}"));
            assert_eq!(low, soft < 65_536, "{said}");
        }
    }
}

/// Each waits until both run: one after another they would wait for ever.
#[test]
fn two_programs_run_at_once_and_no_more_than_asked() {
    let meets = |own: &str, other: &str, root: &Path| {
        format!(
            "#[test]\nfn meets() {{\n    std::fs::write({:?}, \"\").unwrap();\n    \
             while !std::path::Path::new({:?}).exists() {{ std::thread::yield_now() }}\n}}\n",
            root.join(own),
            root.join(other)
        )
    };
    for (at_once, code) in [("2", 0), ("1", 1)] {
        let t = Tree::new("pool", &[]);
        t.write("console/a/tests/m.rs", &meets("one", "two", &t.0));
        t.write("console/b/tests/m.rs", &meets("two", "one", &t.0));
        let mut c = t.lean("lean-roster");
        c.arg("--report").arg(t.0.join("report.xml"));
        c.args(["--limit", "3", "--at-once", at_once]);
        let (ended, said) = ran(&mut c);
        assert_eq!(ended, Some(code), "at once: {at_once}");
        let words = format!("{at_once} programs at once (as asked)");
        assert!(said.contains(&words), "{said}");
    }
}

/// The program of a target whose name a broken one has too is built by its
/// package, with other features. Lean puts the shared file's older text back,
/// and then the newer one with its old time.
#[test]
fn a_target_run_by_its_package_is_built_again_after_an_older_text() {
    const SHARED: &str = "console/a/tests/common/mod.rs";
    let reads = "mod common;\n#[test]\nfn it() { assert_eq!(common::W, 1) }\n";
    let t = Tree::new(
        "older",
        &[
            ("a/tests/twin.rs", reads),
            ("b/tests/twin.rs", BROKEN),
            ("a/src/lib.rs", ""),
        ],
    );
    for (p, more) in [
        ("a", "[features]\nmask = []\n"),
        (
            "b",
            "[dependencies]\na = { path = \"../a\", features = [\"mask\"] }\n",
        ),
    ] {
        let at = t.0.join(format!("console/{p}/Cargo.toml"));
        fs::write(&at, fs::read_to_string(&at).unwrap() + more).unwrap();
    }
    let lock = t.0.join("console/Cargo.lock");
    let b = "name = \"b\"\nversion = \"0.1.0\"\n";
    let text = fs::read_to_string(&lock).unwrap();
    let with = format!("{b}dependencies = [\n \"a\",\n]\n");
    fs::write(&lock, text.replace(b, &with)).unwrap();

    t.write(SHARED, "pub const W: u8 = 2;\n");
    let time = fs::metadata(t.0.join(SHARED)).unwrap().modified().unwrap();
    let red = "a::twin it false".to_string();
    assert!(t.roster().1.contains(&red), "the newer text is red");
    t.write(SHARED, "pub const W: u8 = 1;\n");
    let (code, said) = ran(t.lean("lean-test").arg(SHARED));
    assert_eq!(code, Some(0), "{said}");
    t.write(SHARED, "pub const W: u8 = 2;\n");
    let file = fs::File::options().append(true).open(t.0.join(SHARED));
    file.unwrap().set_modified(time).unwrap();
    let (_, tests) = t.roster();
    assert!(tests.contains(&red), "of the older text: {tests:?}");
}

/// A `lean-test` of this crate's own files builds the very program that runs,
/// and one that is killed leaves it in the mark.
#[test]
fn a_mark_that_names_the_running_program_stops_nothing() {
    let t = Tree::new("own", &[("a/tests/ok.rs", PASSES)]);
    let own = t.0.join("console/target/debug/tehas-lean");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    testing::copy_exe(env!("CARGO_BIN_EXE_tehas-lean"), &own).unwrap();
    let mark = format!("program {}\n", own.display());
    t.write("console/target/lean-test.mark", &mark);
    let mut c = Command::new(&own);
    c.args(["lean-roster", "--root"]).arg(&t.0);
    c.arg("--report").arg(t.0.join("report.xml"));
    let (code, said) = ran(c.env("PATH", t.path()));
    assert_eq!(code, Some(0), "{said}");
    assert!(!own.exists(), "the mark is cleared");
}

/// Lean kills a command that takes too long, and a tmpfs is memory.
#[test]
fn the_folder_of_a_killed_command_goes_with_the_next_one() {
    let t = Tree::new("dead", &[("a/tests/ok.rs", PASSES)]);
    let temp = t.0.join("temp");
    // Above the largest pid Linux gives.
    fs::create_dir_all(temp.join("tehas-lean-4999999/in")).unwrap();
    fs::create_dir_all(temp.join("tehas-lean-other")).unwrap();
    let mut c = t.lean("lean-roster");
    c.arg("--report").arg(t.0.join("report.xml"));
    assert_eq!(ran(c.env("TMPDIR", &temp)).0, Some(0));
    let left = fs::read_dir(&temp).unwrap();
    let left: Vec<_> = left.map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["tehas-lean-other"]);
}

/// `git` in `dir`, which must succeed.
fn git(dir: &Path, args: &[&str]) {
    let out = testing::git()
        .args(["-c", "user.name=lean", "-c", "user.email=lean@localhost"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// A tree whose packages `a` and `b` have a test each, with `files` beside
/// them, committed as the target branch `origin/main`.
fn committed(name: &str, files: &[(&str, &str)]) -> Tree {
    let t = Tree::new(
        name,
        &[("a/tests/ok.rs", PASSES), ("b/tests/ok.rs", PASSES)],
    );
    let ignored = "/console/target/\n/bin/\n/calls\n/fetched\n/report.xml\n/base/\n";
    t.write(".gitignore", ignored);
    for (file, text) in files {
        t.write(file, text);
    }
    git(&t.0, &["init", "-q", "-b", "main"]);
    git(&t.0, &["add", "-A"]);
    git(&t.0, &["commit", "-q", "-m", "base"]);
    git(&t.0, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    t
}

/// [`committed`], then a commit that touches `b`'s source.
fn changed_in_b(name: &str) -> Tree {
    let t = committed(name, &[]);
    t.write("console/b/src/main.rs", "fn main() { println!() }\n");
    git(&t.0, &["commit", "-q", "-am", "head"]);
    t
}

/// The roster of `dir`, a checkout of `t`'s repository, against `base`.
fn roster_at(t: &Tree, dir: &Path, base: &str) -> (Option<i32>, Vec<String>) {
    let report = dir.join("report.xml");
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-lean"));
    c.args(["lean-roster", "--root"]).arg(dir);
    c.arg("--report").arg(&report).args(["--base", base]);
    let (code, _) = ran(c.env("PATH", t.path()));
    let mut tests = named(&fs::read_to_string(&report).unwrap_or_default());
    tests.retain(|t| t != "lean-roster::scratch (nothing left) true");
    (code, tests)
}

const B_OK: [&str; 3] = [
    "b::ok (build) true",
    "b::ok (tests) true",
    "b::ok passes true",
];

const A_OK: [&str; 3] = [
    "a::ok (build) true",
    "a::ok (tests) true",
    "a::ok passes true",
];

/// Lean runs the roster at the head, then at the base, and compares the two:
/// the base, which has no change of its own, runs what the head chose.
#[test]
fn a_roster_runs_the_tests_of_the_crates_the_change_touched_and_the_base_the_same() {
    let t = changed_in_b("light");
    assert_eq!(
        roster_at(&t, &t.0, "origin/main"),
        (Some(0), B_OK.map(String::from).to_vec())
    );
    let base = t.0.join("base");
    let at = base.display().to_string();
    git(
        &t.0,
        &["worktree", "add", "-q", "--detach", &at, "origin/main"],
    );
    assert_eq!(
        roster_at(&t, &base, "origin/main"),
        (Some(0), B_OK.map(String::from).to_vec())
    );
}

/// Lean runs the roster at its base when a test failed at the head, and takes
/// a test that failed only at the head for the head's. The base runs what
/// the head chose and passes, so the head's red stands: the base is no
/// checkout that the roster refuses, and could not excuse it if it were, for
/// lean reads a roster with no report as none.
#[test]
fn the_base_after_a_red_head_runs_the_head_s_choice_and_passes() {
    let t = committed("red-head", &[]);
    t.write("console/b/tests/ok.rs", RED);
    git(&t.0, &["commit", "-q", "-am", "red"]);
    let (code, tests) = roster_at(&t, &t.0, "origin/main");
    assert_eq!(code, Some(1), "{tests:?}");
    assert!(
        tests.contains(&"b::ok fails false".to_string()),
        "{tests:?}"
    );
    let base = t.0.join("base");
    let at = base.display().to_string();
    git(
        &t.0,
        &["worktree", "add", "-q", "--detach", &at, "origin/main"],
    );
    assert_eq!(
        roster_at(&t, &base, "origin/main"),
        (Some(0), B_OK.map(String::from).to_vec())
    );
}

/// A file that moves from `a` to `b` changed both crates: git's diff takes
/// it for a rename and names the new place alone, unless told not to.
#[test]
fn a_file_that_moves_from_one_crate_to_another_runs_the_tests_of_both() {
    let t = committed("moved", &[("console/a/src/moved.rs", "pub fn f() {}\n")]);
    git(
        &t.0,
        &["mv", "console/a/src/moved.rs", "console/b/src/moved.rs"],
    );
    git(&t.0, &["commit", "-q", "-m", "moved"]);
    let (code, mut tests) = roster_at(&t, &t.0, "origin/main");
    tests.sort();
    let want: Vec<String> = A_OK.iter().chain(&B_OK).map(|t| t.to_string()).collect();
    assert_eq!((code, tests), (Some(0), want));
}

/// A name that is not ASCII, which git quotes unless asked for `-z`, is in
/// its crate, and not the change of no crate.
#[test]
fn a_file_whose_name_is_not_ascii_is_in_its_crate() {
    let t = committed("not-ascii", &[]);
    t.write("console/b/src/m\u{e4}\u{e4}r\u{e4}.rs", "pub fn f() {}\n");
    git(&t.0, &["add", "-A"]);
    git(&t.0, &["commit", "-q", "-m", "head"]);
    assert_eq!(
        roster_at(&t, &t.0, "origin/main"),
        (Some(0), B_OK.map(String::from).to_vec())
    );
}

#[test]
fn a_roster_with_no_merge_base_runs_every_target() {
    let t = changed_in_b("whole");
    let (code, tests) = roster_at(&t, &t.0, "origin/none");
    assert_eq!(code, Some(0));
    assert_eq!(tests.len(), 6, "{tests:?}");
}

/// A rerun at the same commit with a change not yet committed runs that
/// change's crates as well as those the commit chose.
#[test]
fn a_rerun_with_a_change_not_committed_runs_its_crate_too() {
    let t = changed_in_b("dirty");
    assert_eq!(roster_at(&t, &t.0, "origin/main").1, B_OK);
    t.write("console/a/src/main.rs", "fn main() { println!() }\n");
    let (code, mut tests) = roster_at(&t, &t.0, "origin/main");
    tests.sort();
    let mut want = vec![
        "a::ok (build) true",
        "a::ok (tests) true",
        "a::ok passes true",
    ];
    want.extend(B_OK);
    let want: Vec<String> = want.into_iter().map(String::from).collect();
    assert_eq!((code, tests), (Some(0), want));
}

/// The workspace's manifest builds every crate, so a change to it runs every
/// target, not only those of the crate changed beside it.
#[test]
fn a_change_to_the_workspace_manifest_runs_every_target() {
    let t = changed_in_b("manifest");
    let manifest = fs::read_to_string(t.0.join("console/Cargo.toml")).unwrap();
    t.write("console/Cargo.toml", &(manifest + "# a change\n"));
    git(&t.0, &["commit", "-q", "-am", "manifest"]);
    let (code, tests) = roster_at(&t, &t.0, "origin/main");
    assert_eq!(code, Some(0));
    assert_eq!(tests.len(), 6, "{tests:?}");
}

/// A target that is not chosen and does not build, with the name of one that
/// is: the chosen one runs by its package and passes.
#[test]
fn a_chosen_target_beside_a_broken_twin_it_did_not_choose_passes() {
    let t = changed_in_b("twin");
    t.write("console/a/tests/ok.rs", BROKEN);
    git(&t.0, &["commit", "-q", "-am", "broken"]);
    git(&t.0, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    t.write("console/b/src/main.rs", "fn main() { print!(\"\") }\n");
    git(&t.0, &["commit", "-q", "-am", "head"]);
    assert_eq!(
        roster_at(&t, &t.0, "origin/main"),
        (Some(0), B_OK.map(String::from).to_vec())
    );
}

/// A head whose choice cannot be made, here for `cargo metadata` fails after
/// the targets were listed, runs every target and leaves that for the base,
/// not the smaller choice an earlier run at the same commit left.
#[test]
fn a_head_that_cannot_choose_leaves_every_target_for_the_base() {
    let t = changed_in_b("unchosen");
    assert_eq!(roster_at(&t, &t.0, "origin/main").1, B_OK);
    let wrap = t.0.join("bin/wrap");
    fs::create_dir_all(&wrap).unwrap();
    // The second `cargo metadata` fails, the one that chooses; the first
    // listed the targets, and those after it answer.
    let n = t.0.join("bin/metadata-calls");
    let stub = format!(
        "#!/bin/sh\nif [ \"$1\" = metadata ]; then\n  \
         echo >>'{n}'\n  [ \"$(wc -l <'{n}')\" -eq 2 ] && exit 101\nfi\n\
         exec '{cargo}' \"$@\"\n",
        n = n.display(),
        cargo = t.0.join("bin/cargo").display(),
    );
    testing::write_exe(wrap.join("cargo"), stub).unwrap();
    let report = t.0.join("report.xml");
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-lean"));
    c.args(["lean-roster", "--root"]).arg(&t.0);
    c.arg("--report")
        .arg(&report)
        .args(["--base", "origin/main"]);
    let path = format!("{}:{}", wrap.display(), t.path());
    let (code, said) = ran(c.env("PATH", path));
    assert!(said.contains("cargo metadata failed"), "{said}");
    assert_eq!(code, Some(0));
    let mut head = named(&fs::read_to_string(&report).unwrap());
    head.retain(|t| t != "lean-roster::scratch (nothing left) true");
    assert_eq!(head.len(), 6, "{head:?}");
    let base = t.0.join("base");
    let at = base.display().to_string();
    git(
        &t.0,
        &["worktree", "add", "-q", "--detach", &at, "origin/main"],
    );
    let (code, tests) = roster_at(&t, &base, "origin/main");
    assert_eq!(code, Some(0));
    assert_eq!(tests.len(), 6, "{tests:?}");
}

/// What the roster of `t` against `base` said, its code, and whether it
/// wrote a report.
fn refused_at(t: &Tree, base: &str) -> (Option<i32>, String, bool) {
    let report = t.0.join("report.xml");
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-lean"));
    c.args(["lean-roster", "--root"]).arg(&t.0);
    c.arg("--report").arg(&report).args(["--base", base]);
    let (code, said) = ran(c.env("PATH", t.path()));
    (code, said, report.exists())
}

/// A base that is HEAD itself, the change committed and nothing else: the
/// work is in the base, nothing is compared, and the roster refuses.
#[test]
fn a_base_that_is_head_with_the_change_committed_is_refused() {
    let t = changed_in_b("at-head");
    let (code, said, report) = refused_at(&t, "HEAD");
    assert_eq!((code, report), (Some(2), false), "{said}");
    let why = "refused: the work is already in HEAD: nothing differs from the merge base \
               with it, so there is nothing to compare";
    assert!(said.contains(why), "{said}");
}

/// A target branch that holds the head's work already, and more after it.
#[test]
fn a_base_branch_that_holds_the_work_already_is_refused() {
    let t = changed_in_b("held");
    t.write("console/a/src/main.rs", "fn main() { println!() }\n");
    git(&t.0, &["commit", "-q", "-am", "more"]);
    git(&t.0, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&t.0, &["checkout", "-q", "HEAD~1"]);
    let (code, said, report) = refused_at(&t, "origin/main");
    assert_eq!((code, report), (Some(2), false), "{said}");
    assert!(
        said.contains("the work is already in origin/main"),
        "{said}"
    );
}

/// A change not yet committed, against a base that is HEAD, is the change.
#[test]
fn a_change_not_committed_against_a_base_that_is_head_runs_its_crate() {
    let t = changed_in_b("by-hand");
    t.write("console/a/src/main.rs", "fn main() { println!() }\n");
    let want = [
        "a::ok (build) true",
        "a::ok (tests) true",
        "a::ok passes true",
    ];
    let want = want.map(String::from).to_vec();
    assert_eq!(roster_at(&t, &t.0, "HEAD"), (Some(0), want));
}
