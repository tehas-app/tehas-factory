//! `tehas-lean lean-roster` over a small workspace of its own, built by the
//! real cargo: what the report names, and the status it ends with.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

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
        use std::os::unix::fs::PermissionsExt as _;
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let stub = CARGO
            .replace("TREE", &self.0.display().to_string())
            .replace("REAL", &cargo);
        self.write("bin/cargo", &stub);
        let stub = self.0.join("bin/cargo");
        fs::set_permissions(stub, fs::Permissions::from_mode(0o755)).unwrap();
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
                "#[test]\nfn ends() { std::process::exit(3) }\n",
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
            "a::hangs (tests) true",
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

/// The names are those of the lists in src/lean.rs.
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
             #[test]\nfn one() {{ run() }}\n#[test]\nfn two() {{ run() }}\n",
            format!("{what}<"),
            format!("{what}>")
        )
    };
    let t = Tree::new("order", &[]);
    for (file, what) in [
        ("a/tests/ok.rs", "r"),
        ("a/tests/graphql_laws.rs", "t"),
        ("b/tests/dispatch_taken_off.rs", "f"),
    ] {
        t.write(&format!("console/{file}"), &notes(what, &t.0));
    }
    let (code, tests) = t.roster();
    assert_eq!(code, Some(0), "{tests:?}");
    let log = fs::read_to_string(t.0.join("log")).unwrap();
    assert!(log.starts_with("t<t>t<t>f<f<"), "{log}");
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
        assert_eq!(ran(&mut c).0, Some(code), "at once: {at_once}");
    }
}
