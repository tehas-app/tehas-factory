//! The operator's `testing` feature stays off for everything that
//! ships: the hooks behind it belong to the laws alone, so no ordinary
//! or build dependency of any workspace crate and no default feature of
//! any crate may turn it on. The one sanctioned way is the crate's own
//! dev-dependency on itself, whose features cargo keeps out of a
//! non-test build. The test asks cargo's own resolver: the inverse
//! feature tree of a build without dev-dependencies
//! (`-e features,normal,build`) must not name the feature. A second
//! tree with the dev edges in (`-e features`) must name it, so the
//! words searched for stay the words cargo prints.

use std::path::{Path, PathBuf};
use std::process::Command;

const OPERATOR: &str = "tehas-operator";
const TESTING: &str = "tehas-operator feature \"testing\"";

fn console() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The inverse feature tree of the operator over the given cargo edge
/// set, as `cargo tree` prints it.
fn tree(edges: &str) -> String {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args(["tree", "--locked", "--offline", "--workspace", "-e"])
        .arg(edges)
        .args(["-i", OPERATOR, "--manifest-path"])
        .arg(console().join("Cargo.toml"))
        .output()
        .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "cargo tree -e {edges} -i {OPERATOR} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn nothing_but_a_dev_dependency_turns_on_the_operators_testing_feature() {
    let shipped = tree("features,normal,build");
    assert!(
        shipped.contains(OPERATOR),
        "the tree of a build without dev-dependencies does not name \
         {OPERATOR} at all, so the query cannot prove the law:\n{shipped}"
    );
    assert!(
        !shipped.lines().any(|line| line.contains(TESTING)),
        "a build without dev-dependencies turns on {OPERATOR}'s \"testing\" \
         feature: its hooks belong to the laws, and the programs must build \
         without them. Take the feature out of whatever dependency or default \
         feature turns it on; the sanctioned way is the crate's own \
         dev-dependency on itself.\n{shipped}"
    );
    let with_dev = tree("features");
    assert!(
        with_dev.lines().any(|line| line.contains(TESTING)),
        "the tree with dev-dependencies does not name the feature, so cargo \
         no longer prints the words the check above searches for and it would \
         pass silently:\n{with_dev}"
    );
}
