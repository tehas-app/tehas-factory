//! The commands `.pi/work.json` gives pi-rukas's lean driver: `lean-test` runs
//! one test target's file, `lean-roster` runs every test target of the
//! workspace and writes a JUnit report of each test, which lean compares
//! between the head and the base of a run, and `lean-format` formats one
//! submitted test before lean freezes it.
//!
//! Lean freezes tests as files, so only a file that is a test target of its
//! own counts. Each target runs on its own: cargo prints which target runs on
//! stderr and the results on stdout, so one run per target is what ties a
//! result to its target.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A test target: `cargo test -p <package> --test <target>` runs `file`.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Target {
    pub package: String,
    pub target: String,
    /// Relative to the checkout, as console/dispatch/tests/poll.rs.
    pub file: String,
}

/// The target whose file is `file`. A module of another target's file is not
/// one: lean's test there would not run on its own.
pub fn target<'a>(all: &'a [Target], file: &str) -> Result<&'a Target, String> {
    all.iter()
        .find(|t| t.file == file)
        .ok_or_else(|| format!("{file}: not a test target of the workspace"))
}

/// A `mod x;` line, with the `#[path]` above it.
#[derive(Debug, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub path: Option<String>,
}

impl Module {
    /// Its file, where there is one: its path from `beside`, the folder of the
    /// file that declares it, or `x.rs` or `x/mod.rs` in `dir`.
    fn file(&self, beside: &Path, dir: &Path) -> Option<PathBuf> {
        let at = match &self.path {
            Some(p) => vec![beside.join(p)],
            None => vec![
                dir.join(format!("{}.rs", self.name)),
                dir.join(&self.name).join("mod.rs"),
            ],
        };
        at.into_iter().find(|f| f.is_file())
    }
}

/// The modules `src` declares in files of their own.
pub fn modules(src: &str) -> Vec<Module> {
    let mut out = Vec::new();
    let mut path = None;
    for l in src.lines().map(str::trim) {
        if let Some(p) = l.strip_prefix("#[path = \"") {
            path = p.split('"').next().map(str::to_string);
            continue;
        }
        // Another attribute or a comment may stand between the two.
        if l.is_empty() || l.starts_with("#[") || l.starts_with("//") {
            continue;
        }
        let path = path.take();
        let l = match l.strip_prefix("pub") {
            Some(p) if p.starts_with('(') => p.split_once(") ").map_or(l, |(_, m)| m),
            Some(p) => p.trim_start(),
            None => l,
        };
        // A comment may follow on the line.
        let name = l.strip_prefix("mod ").and_then(|m| m.split_once(';'));
        let Some((name, _)) = name else { continue };
        let name = name.trim();
        if !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()) {
            out.push(Module {
                name: name.to_string(),
                path,
            });
        }
    }
    out
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Outcome {
    Passed,
    Failed,
    Ignored,
}

/// One test as libtest reported it.
#[derive(Debug, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub outcome: Outcome,
}

/// The `test <name> ... ok|FAILED|ignored` lines of one target's run.
pub fn cases(stdout: &str) -> Vec<Case> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let Some(rest) = line.trim().strip_prefix("test ") else {
            continue;
        };
        let Some((name, verdict)) = rest.rsplit_once(" ... ") else {
            continue;
        };
        let outcome = match verdict.split([' ', ',']).next() {
            Some("ok") => Outcome::Passed,
            Some("FAILED") => Outcome::Failed,
            Some("ignored") => Outcome::Ignored,
            _ => continue,
        };
        out.push(Case {
            name: name.to_string(),
            outcome,
        });
    }
    out
}

/// A JUnit report. Each test is named `<package>::<target>` and its libtest
/// path, the same in any checkout, so the head's run and the base's name it
/// alike. An ignored test is left out, since lean reads a skipped one as
/// passing.
pub fn report(runs: &[(Target, Vec<Case>)]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n");
    for (t, cases) in runs {
        let ran: Vec<&Case> = cases
            .iter()
            .filter(|c| c.outcome != Outcome::Ignored)
            .collect();
        let class = esc(&format!("{}::{}", t.package, t.target));
        let failures = ran.iter().filter(|c| c.outcome == Outcome::Failed).count();
        let _ = writeln!(
            s,
            "<testsuite name=\"{class}\" tests=\"{}\" failures=\"{failures}\">",
            ran.len()
        );
        for c in ran {
            let _ = write!(
                s,
                "<testcase classname=\"{class}\" name=\"{}\"",
                esc(&c.name)
            );
            if c.outcome == Outcome::Failed {
                s.push_str("><failure message=\"failed\"/></testcase>\n");
            } else {
                s.push_str("/>\n");
            }
        }
        s.push_str("</testsuite>\n");
    }
    s.push_str("</testsuites>\n");
    s
}

fn esc(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The name of the test that stands for a target's build: passing when the
/// target built, failing when not. A Rust test path holds no parentheses, so
/// it names no real test. A build that breaks at the head and not at the base
/// is then a test that newly fails, which the builder can fix.
pub const BUILD: &str = "(build)";

/// Whether a target's run reached its tests: libtest's `running <n> tests`.
pub fn built(stdout: &str) -> bool {
    stdout
        .lines()
        .any(|l| l.trim_start().starts_with("running "))
}

/// The target directory of the checkout whose `.git` this tree shares, so
/// that lean's run at the base, in a fresh worktree, builds on the head's
/// build. None when `CARGO_TARGET_DIR` is set or git cannot say.
fn shared_target(root: &Path) -> Option<PathBuf> {
    if std::env::var_os("CARGO_TARGET_DIR").is_some() {
        return None;
    }
    let out = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let common = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim());
    Some(common.parent()?.join("console/target"))
}

fn cargo_test(root: &Path, t: &Target) -> Command {
    let mut c = Command::new("cargo");
    c.args(["test", "--locked", "--offline", "--manifest-path"])
        .arg(root.join("console/Cargo.toml"))
        .args(["-p", &t.package, "--test", &t.target])
        .current_dir(root);
    if let Some(dir) = shared_target(root) {
        c.env("CARGO_TARGET_DIR", dir);
    }
    c
}

/// The empty file lean hands `verify.test` once before a run, to ask whether
/// the runner starts at all. Exit 0 answers yes.
pub const PROBE: &str = ".lean-runner-probe.test";

/// Whether `file` is lean's runner probe, in any directory.
pub fn is_probe(file: &str) -> bool {
    Path::new(file).file_name().and_then(|n| n.to_str()) == Some(PROBE)
}

/// `lean-test`: run the one file. Its status is cargo's. Lean's probe gets 0:
/// the workspace's targets were read, so the runner started.
pub fn run_test(root: &Path, all: &[Target], file: &str) -> u8 {
    if is_probe(file) {
        return 0;
    }
    let t = match target(all, file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("lean-test: {e}");
            return 64;
        }
    };
    let path = root.join(file);
    let missing = std::fs::read_to_string(&path)
        .map(|src| missing_modules(&src, path.parent().unwrap_or(root)))
        .unwrap_or_default();
    if !missing.is_empty() {
        // Not the file's name: lean reads an exit that names the file as a
        // red test, and a test red for want of its own module is no proof.
        eprintln!(
            "lean-test: the test declares modules with no file: {}",
            missing.join(", ")
        );
        return 1;
    }
    match cargo_test(root, t).status() {
        Ok(s) => s.code().map_or(1, |c| u8::try_from(c).unwrap_or(1)),
        Err(e) => {
            eprintln!("lean-test: cargo: {e}");
            1
        }
    }
}

/// `lean-roster`: run every target and write the report. 0 when every test
/// passed, 1 when one failed or a target did not build, 2 when a built target
/// failed with no failing test or the report could not be written: lean
/// reads that as a broken bench, not a verdict.
pub fn run_roster(root: &Path, all: &[Target], report_to: &Path) -> u8 {
    let mut runs = Vec::new();
    let mut status = 0;
    for t in all {
        let out = match cargo_test(root, t).output() {
            Ok(o) => o,
            Err(e) => {
                eprintln!("lean-roster: cargo: {e}");
                return 2;
            }
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut cases = cases(&stdout);
        let ok = built(&stdout);
        cases.insert(
            0,
            Case {
                name: BUILD.to_string(),
                outcome: if ok { Outcome::Passed } else { Outcome::Failed },
            },
        );
        if !ok {
            eprintln!(
                "lean-roster: {}::{} did not build\n{}",
                t.package,
                t.target,
                String::from_utf8_lossy(&out.stderr)
            );
        }
        if cases.iter().any(|c| c.outcome == Outcome::Failed) {
            status = status.max(1);
        } else if !out.status.success() {
            eprintln!(
                "lean-roster: {}::{} failed with no failing test\n{}",
                t.package,
                t.target,
                String::from_utf8_lossy(&out.stderr)
            );
            status = 2;
        }
        runs.push((t.clone(), cases));
    }
    if let Err(e) = std::fs::write(report_to, report(&runs)) {
        eprintln!("lean-roster: {}: {e}", report_to.display());
        return 2;
    }
    status
}

/// The modules that `src`, a file in `dir`, declares and that have no file.
pub fn missing_modules(src: &str, dir: &Path) -> Vec<String> {
    modules(src)
        .into_iter()
        .filter(|m| m.file(dir, dir).is_none())
        .map(|m| m.name)
        .collect()
}

/// rustfmt calls standard input `<stdin>`; lean needs the file named.
pub fn name_stdin(stderr: &str, file: &str) -> String {
    stderr.replace("<stdin>", file)
}

/// `lean-format`: format `file` in place. rustfmt reads it on standard input,
/// so it does not follow the file's `mod x;` lines: a test naming a module it
/// has not written yet still formats, and no other file is written. 0
/// formatted, 1 rustfmt refused it (its errors on stderr, naming the file).
pub fn run_format(file: &Path) -> u8 {
    use std::io::Write as _;
    use std::process::Stdio;
    let src = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("lean-format: {}: {e}", file.display());
            return 64;
        }
    };
    let child = Command::new("rustfmt")
        .args(["--edition", "2021", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            eprintln!("lean-format: rustfmt: {e}");
            return 1;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(e) = stdin.write_all(&src) {
            eprintln!("lean-format: rustfmt: {e}");
            return 1;
        }
    }
    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("lean-format: rustfmt: {e}");
            return 1;
        }
    };
    let name = file.display().to_string();
    eprint!(
        "{}",
        name_stdin(&String::from_utf8_lossy(&out.stderr), &name)
    );
    if !out.status.success() {
        return 1;
    }
    if out.stdout != src {
        if let Err(e) = std::fs::write(file, &out.stdout) {
            eprintln!("lean-format: {name}: {e}");
            return 1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    fn t(package: &str, target: &str, file: &str) -> Target {
        Target {
            package: package.into(),
            target: target.into(),
            file: file.into(),
        }
    }

    fn all() -> Vec<Target> {
        vec![
            t("console", "surface", "console/tests/surface.rs"),
            t("tehas-dispatch", "poll", "console/dispatch/tests/poll.rs"),
            t("tehas-mcp", "mcp", "console/mcp/tests/mcp.rs"),
        ]
    }

    #[test]
    fn a_target_is_found_by_its_file() {
        let all = all();
        assert_eq!(
            target(&all, "console/dispatch/tests/poll.rs").unwrap(),
            &all[1]
        );
    }

    #[test]
    fn lean_s_runner_probe_passes_in_any_directory() {
        for f in [".lean-runner-probe.test", "console/.lean-runner-probe.test"] {
            assert!(is_probe(f), "{f}");
            assert_eq!(run_test(Path::new("/nonexistent"), &all(), f), 0, "{f}");
        }
        for f in [
            "console/tests/surface.rs",
            "lean-runner-probe.test",
            "x.lean-runner-probe.test",
        ] {
            assert!(!is_probe(f), "{f}");
        }
    }

    #[test]
    fn a_file_that_is_no_target_is_refused() {
        for f in [
            "console/dispatch/src/decide.rs",
            "console/mcp/tests/tools.rs",
            "console/dispatch/tests/poll",
            "poll.rs",
        ] {
            assert!(target(&all(), f).is_err(), "{f}");
        }
    }

    const OUT: &str = "
running 3 tests
test a_poll_reads ... ok
test a_poll_fails ... FAILED
test slow ... ignored, needs network
test result: FAILED. 1 passed; 1 failed; 1 ignored
";

    #[test]
    fn cases_are_the_test_lines() {
        let got: Vec<(String, Outcome)> = cases(OUT)
            .into_iter()
            .map(|c| (c.name, c.outcome))
            .collect();
        assert_eq!(
            got,
            [
                ("a_poll_reads".to_string(), Outcome::Passed),
                ("a_poll_fails".to_string(), Outcome::Failed),
                ("slow".to_string(), Outcome::Ignored),
            ]
        );
    }

    #[test]
    fn the_report_names_tests_by_package_and_target_and_leaves_out_ignored() {
        let r = report(&[(all()[1].clone(), cases(OUT))]);
        assert!(r.starts_with("<?xml"));
        assert!(r.contains("name=\"tehas-dispatch::poll\" tests=\"2\" failures=\"1\""));
        assert!(r.contains("<testcase classname=\"tehas-dispatch::poll\" name=\"a_poll_reads\"/>"));
        assert!(r.contains(
            "<testcase classname=\"tehas-dispatch::poll\" name=\"a_poll_fails\"><failure"
        ));
        assert!(!r.contains("slow"));
        assert!(
            !r.contains("console/"),
            "no path, so head and base name a test alike"
        );
    }

    #[test]
    fn a_target_built_when_libtest_ran() {
        assert!(built(OUT));
        assert!(!built("error[E0425]: cannot find value `x`\n"));
        assert!(!built(""));
        let broken = vec![Case {
            name: BUILD.into(),
            outcome: Outcome::Failed,
        }];
        assert!(report(&[(t("p", "a", "f"), broken)])
            .contains("<testcase classname=\"p::a\" name=\"(build)\"><failure"));
    }

    #[test]
    fn a_module_the_test_names_must_exist() {
        let dir = std::env::temp_dir().join(format!("lean-mods-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("common")).unwrap();
        std::fs::write(dir.join("common/mod.rs"), "").unwrap();
        std::fs::write(dir.join("helper.rs"), "").unwrap();
        let src =
            "mod common;\npub mod helper;\nmod setup_dry;\nmod inline {}\n// mod commented;\n";
        assert_eq!(missing_modules(src, &dir), ["setup_dry"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn m(name: &str, path: Option<&str>) -> Module {
        Module {
            name: name.into(),
            path: path.map(str::to_string),
        }
    }

    #[test]
    fn a_module_is_read_with_its_path_and_whoever_may_see_it() {
        let src = "#[path = \"plan/mod.rs\"]\n// Why.\n#[allow(dead_code)]\nmod plan;\n\
            pub(crate) mod seen; // so\npub mod open;\nmod inline {\n}\n\
            #[path = \"x.rs\"]\nfn f() {}\nmod after;\n";
        assert_eq!(
            modules(src),
            [
                m("plan", Some("plan/mod.rs")),
                m("seen", None),
                m("open", None),
                m("after", None),
            ]
        );
    }

    #[test]
    fn a_module_with_a_path_is_looked_for_at_it() {
        let d = TestDir::new("lean-path");
        write(&d, "taken/epic.rs", "");
        let src = "#[path = \"taken/epic.rs\"]\nmod epic;\n#[path = \"taken/no.rs\"]\nmod no;\n";
        assert_eq!(missing_modules(src, &d), ["no"]);
    }

    /// Every test target of this workspace, so that a new way to name a module
    /// shows itself here and not in a lean run.
    #[test]
    fn no_test_target_of_the_workspace_is_refused_for_its_modules() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let json = crate::select::cargo_metadata(&root).expect("cargo metadata answers");
        let all = crate::select::test_targets(&json).expect("the test targets are read");
        assert!(all.len() > 200, "{} targets", all.len());
        let mut with_path = 0;
        let mut refused = Vec::new();
        for (_, _, file) in &all {
            let at = root.join(file);
            let src = std::fs::read_to_string(&at).unwrap();
            with_path += usize::from(src.contains("\n#[path = "));
            let missing = missing_modules(&src, at.parent().unwrap());
            if !missing.is_empty() {
                refused.push(format!("{file}: {}", missing.join(", ")));
            }
        }
        assert!(with_path > 0, "no target names a module by its path");
        assert!(refused.is_empty(), "{}", refused.join("\n"));
    }

    fn write(dir: &Path, file: &str, text: &str) {
        let at = dir.join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    #[test]
    fn a_format_error_names_the_file_not_stdin() {
        let e = "error: unclosed delimiter\n --> <stdin>:1:9\n";
        assert_eq!(
            name_stdin(e, "console/tests/AC1.rs"),
            "error: unclosed delimiter\n --> console/tests/AC1.rs:1:9\n"
        );
    }

    #[test]
    fn a_missing_file_is_a_usage_error() {
        assert_eq!(run_format(Path::new("/nonexistent/lean-format.rs")), 64);
    }

    #[test]
    fn names_are_escaped() {
        let c = vec![Case {
            name: "x<\"&\">".into(),
            outcome: Outcome::Passed,
        }];
        assert!(report(&[(t("p", "a", "f"), c)]).contains("name=\"x&lt;&quot;&amp;&quot;&gt;\""));
    }
}
