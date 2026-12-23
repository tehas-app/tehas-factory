//! The programs of this build, for the tests that run a real one beside the
//! console's.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

/// The program of a package of the workspace, named as the package: above the
/// harness when the workspace built it, built once here otherwise.
pub fn built(package: &str, once: &Once) -> PathBuf {
    let above = || {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .skip(1)
            .map(|dir| dir.join(package))
            .find(|p| p.is_file())
    };
    if let Some(found) = above() {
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
    above().unwrap_or_else(|| panic!("{package} of this build is above the test binary"))
}
