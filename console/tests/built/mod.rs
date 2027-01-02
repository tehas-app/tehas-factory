//! The programs of this build, for the tests that run a real one beside the
//! console's.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::Duration;

/// The program of a package of the workspace, named as the package: above the
/// harness when the workspace built it, built once here otherwise. One above that is
/// older than the harness is taken, and a test that fails says so ([`older_by`]).
pub fn built(package: &str, once: &Once) -> PathBuf {
    let above = || {
        let exe = std::env::current_exe().unwrap();
        let found = (exe.ancestors().skip(1))
            .map(|dir| dir.join(package))
            .find(|p| p.is_file())?;
        Some((exe, found))
    };
    if let Some((test, found)) = above() {
        if let Some(by) = older_by(&found, &test) {
            eprintln!(
                "{} is {} minutes older than this test: where {package} was changed since, name it in the run too, with -p, or take --workspace",
                found.display(),
                by.as_secs() / 60
            );
        }
        return found;
    }
    once.call_once(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target"));
        let out = Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--offline",
                "--quiet",
                "--manifest-path",
            ])
            .arg(&manifest)
            .arg("--target-dir")
            .arg(&target)
            .args(["-p", package])
            .args((!cfg!(debug_assertions)).then_some("--release"))
            .output()
            .expect("cargo");
        assert!(
            out.status.success(),
            "{package} did not build: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    let built =
        above().unwrap_or_else(|| panic!("{package} of this build is above the test binary"));
    built.1
}

/// How much older than `test`, which runs, `program` is. That alone is no fault: a run that has only
/// a test to build leaves the program as it is. But cargo builds the program of a package
/// only in a run that names it, so a kept build folder can hold one of another day, and
/// nothing beside it says from which sources it is.
fn older_by(program: &Path, test: &Path) -> Option<Duration> {
    let built = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let by = built(test)?.duration_since(built(program)?).ok()?;
    // One run writes the two some seconds apart.
    (by >= Duration::from_secs(60)).then_some(by)
}
