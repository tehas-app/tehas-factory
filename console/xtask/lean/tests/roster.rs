//! `tehas-lean lean-roster` over a small workspace of its own, built by the
//! real cargo: what the report names, and the status it ends with.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PASSES: &str = "#[test]\nfn passes() {}\n";
const BROKEN: &str = "#[test]\nfn never() { no_such_name }\n";

/// A checkout with two packages, `a` and `b`, and the test files it is given.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str, tests: &[(&str, &str)]) -> Tree {
        let t = Tree(std::env::temp_dir().join(format!("lean-{name}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&t.0);
        t.write(
            "console/Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n",
        );
        let mut lock = String::from("version = 4\n");
        for p in ["a", "b"] {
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
    fn roster(&self, more: &[&str]) -> (Option<i32>, Vec<String>) {
        let report = self.0.join("report.xml");
        let mut c = self.lean("lean-roster");
        let (code, _) = ran(c.arg("--report").arg(&report).args(more));
        let text = fs::read_to_string(&report).unwrap_or_default();
        let mut tests = named(&text);
        tests.sort();
        (code, tests)
    }

    /// `tehas-lean <command> --root <this tree>`, building in the tree.
    fn lean(&self, command: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-lean"));
        c.args([command, "--root"])
            .arg(&self.0)
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .env("PATH", self.path())
            .env("LEAN_TEST_CALLS", self.0.join("calls"))
            .env("CARGO_NET_RETRY", "0");
        c
    }

    /// Gives `a` a dependency that cargo has to fetch: a git repository
    /// beside the workspace, named in the lock. An empty `CARGO_HOME` is then
    /// in `home`.
    fn depend(&self) {
        let far = self.0.join("far");
        self.write(
            "far/Cargo.toml",
            "[package]\nname = \"far\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        self.write("far/src/lib.rs", "");
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "."],
            &["commit", "-q", "-m", "far"],
        ] {
            let mut git = Command::new("git");
            git.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
            assert_eq!(ran(git.args(args).current_dir(&far)).0, Some(0));
        }
        let manifest = self.0.join("console/a/Cargo.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        let far = far.display();
        let text = format!("{text}\n[dependencies]\nfar = {{ git = \"file://{far}\" }}\n");
        fs::write(&manifest, text).unwrap();
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let mut lock = Command::new(cargo);
        lock.args(["generate-lockfile", "--manifest-path"])
            .arg(self.0.join("console/Cargo.toml"))
            .env("CARGO_HOME", self.0.join("other-home"));
        assert_eq!(ran(&mut lock).0, Some(0));
        fs::create_dir(self.0.join("home")).unwrap();
    }

    /// A cargo that notes its arguments and runs the real one, first in PATH.
    fn path(&self) -> String {
        use std::os::unix::fs::PermissionsExt as _;
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        self.write(
            "bin/cargo",
            &format!("#!/bin/sh\necho \"$*\" >>\"$LEAN_TEST_CALLS\"\nexec '{cargo}' \"$@\"\n"),
        );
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
            .filter(|l| l.starts_with("test "))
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
         assert!(std::path::Path::new(env!(\"CARGO_BIN_EXE_{package}\")).is_file());\n}}\n",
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
    let (code, tests) = t.roster(&[]);
    assert_eq!(
        tests,
        [
            "a::ok (build) true",
            "a::ok passes true",
            "a::twin (build) true",
            "a::twin passes true",
            "b::asks (build) true",
            "b::asks finds_its_place true",
            "b::twin (build) true",
            "b::twin deep::panics - should panic true",
        ]
    );
    assert_eq!(code, Some(0));
    assert_eq!(t.builds(), 1, "one build for all");
}

#[test]
fn a_program_that_does_not_build_is_red_by_name_and_hides_no_other() {
    let t = Tree::new(
        "broken",
        &[
            ("a/tests/ok.rs", PASSES),
            ("a/tests/twin.rs", BROKEN),
            ("b/tests/twin.rs", PASSES),
            (
                "b/tests/red.rs",
                "#[test]\nfn fails() { panic!() }\n#[test]\nfn passes() {}\n",
            ),
        ],
    );
    let (code, tests) = t.roster(&[]);
    assert_eq!(
        tests,
        [
            "a::ok (build) true",
            "a::ok passes true",
            "a::twin (build) false",
            "b::red (build) true",
            "b::red fails false",
            "b::red passes true",
            "b::twin (build) true",
            "b::twin passes true",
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
    let (code, tests) = t.roster(&[]);
    assert_eq!(
        tests,
        [
            "a::ok (build) false",
            "b::ok (build) true",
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
    let (code, tests) = t.roster(&[]);
    assert_eq!(
        tests,
        [
            "a::ends (build) true",
            "b::ok (build) true",
            "b::ok passes true"
        ]
    );
    assert_eq!(code, Some(2));
}

/// The hung test starts a child that holds its output open, which must not
/// hold the roster either.
#[test]
fn a_program_that_hangs_is_ended_and_its_unfinished_tests_are_red() {
    let t = Tree::new(
        "hangs",
        &[
            (
                "a/tests/hangs.rs",
                "#[test]\nfn hangs() {\n    \
                 std::process::Command::new(\"sleep\").arg(\"40\").spawn().unwrap();\n    \
                 loop { std::thread::park() }\n}\n\
                 #[test]\nfn passes() {}\n\
                 #[test]\n#[ignore]\nfn slow() {}\n",
            ),
            ("b/tests/ok.rs", PASSES),
        ],
    );
    let begun = Instant::now();
    let (code, mut tests) = t.roster(&["--limit", "3"]);
    assert!(begun.elapsed() < Duration::from_secs(38));
    tests.sort();
    assert_eq!(
        tests,
        [
            "a::hangs (build) true",
            "a::hangs hangs false",
            "a::hangs passes true",
            "b::ok (build) true",
            "b::ok passes true",
        ]
    );
    assert_eq!(code, Some(1));
}

/// A cycle's container starts with an empty registry.
#[test]
fn an_empty_cargo_home_is_filled_first() {
    let t = Tree::new("fetch", &[("a/tests/ok.rs", PASSES)]);
    t.depend();
    let home = t.0.join("home");
    let mut one = t.lean("lean-test");
    let (code, _) = ran(one.arg("console/a/tests/ok.rs").env("CARGO_HOME", &home));
    assert_eq!(code, Some(0));
    fs::remove_dir_all(&home).unwrap();
    let report = t.0.join("report.xml");
    let mut all = t.lean("lean-roster");
    let (code, _) = ran(all.arg("--report").arg(&report).env("CARGO_HOME", &home));
    assert_eq!(
        named(&fs::read_to_string(&report).unwrap()),
        ["a::ok (build) true", "a::ok passes true"]
    );
    assert_eq!(code, Some(0));
}

/// Lean reads a run that names the test's file as red, and a roster with no
/// report as one that did not run.
#[test]
fn a_fetch_that_fails_is_no_red_test() {
    let t = Tree::new("unfetched", &[("a/tests/ok.rs", PASSES)]);
    t.depend();
    fs::remove_dir_all(t.0.join("far")).unwrap();
    let home = t.0.join("home");
    for file in ["console/a/tests/ok.rs", ".lean-runner-probe.test"] {
        let mut one = t.lean("lean-test");
        let (code, said) = ran(one.arg(file).env("CARGO_HOME", &home));
        assert_eq!(code, Some(2), "{file}");
        assert!(!said.contains("ok.rs") && !said.contains("probe"), "{said}");
        assert!(said.contains("could not run"), "{said}");
    }
    t.write("report.xml", "of a run before");
    let report = t.0.join("report.xml");
    let mut all = t.lean("lean-roster");
    let (code, said) = ran(all.arg("--report").arg(&report).env("CARGO_HOME", &home));
    assert_eq!(code, Some(2));
    assert!(said.contains("could not run"), "{said}");
    assert!(!report.exists(), "no report, so no verdict");
}
