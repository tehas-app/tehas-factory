//! The workspace as `cargo metadata` gives it.

use crate::lean::Target;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `cargo metadata` of the tree's workspace. --no-deps needs neither the lock
/// nor the registry, and lists dependencies of every kind.
pub fn cargo_metadata(root: &Path) -> Option<String> {
    let out = Command::new("cargo")
        .args([
            "metadata",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
        ])
        .args(["--manifest-path", "console/Cargo.toml"])
        .current_dir(root)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

/// Whether every crate of the lock is in cargo's registry, fetching what is
/// not there: a cycle's container starts with an empty one, and the builds
/// after this are offline. Asks no network when nothing is missing.
pub fn fetched(root: &Path) -> bool {
    Command::new("cargo")
        .args(["fetch", "--quiet", "--locked", "--target", "host-tuple"])
        .args(["--manifest-path", "console/Cargo.toml"])
        .current_dir(root)
        .status()
        .is_ok_and(|s| s.success())
}

/// Each test target of the workspace, from `cargo_metadata`'s output: its
/// package, its name and its file relative to the checkout.
pub fn test_targets(json: &str) -> Option<Vec<(String, String, String)>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let root = v.get("workspace_root")?.as_str()?;
    let mut out = Vec::new();
    for pkg in v.get("packages")?.as_array()? {
        let package = pkg.get("name")?.as_str()?;
        for t in pkg.get("targets")?.as_array()? {
            if !t.get("kind")?.as_array()?.iter().any(|k| k == "test") {
                continue;
            }
            let src = plain(t.get("src_path")?.as_str()?);
            let rel = src.strip_prefix(root)?.trim_start_matches('/');
            out.push((
                package.to_string(),
                t.get("name")?.as_str()?.to_string(),
                format!("console/{rel}"),
            ));
        }
    }
    out.sort_by(|a, b| a.2.cmp(&b.2));
    Some(out)
}

/// `path` without its `x/..`: a target may lie beside its package's folder, and
/// cargo gives its path as the manifest writes it.
pub fn plain(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            ".." => drop(out.pop()),
            part => out.push(part),
        }
    }
    out.join("/")
}

/// The name of each package of the workspace, from `cargo_metadata`'s output.
pub fn packages(json: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let names = v["packages"].as_array()?.iter();
    names.map(|p| Some(p["name"].as_str()?.into())).collect()
}

/// Each package of the workspace with its folder relative to the checkout, as
/// `console/xtask/lean`, from `cargo_metadata`'s output.
pub fn folders(json: &str) -> Option<Vec<(String, String)>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let root = v.get("workspace_root")?.as_str()?;
    let mut out = Vec::new();
    for pkg in v.get("packages")?.as_array()? {
        let manifest = plain(pkg.get("manifest_path")?.as_str()?);
        let rel = manifest.strip_prefix(root)?.strip_suffix("/Cargo.toml")?;
        out.push((pkg.get("name")?.as_str()?.into(), format!("console{rel}")));
    }
    Some(out)
}

/// The package and the source of each command of the workspace that cargo
/// builds with no feature asked for, from `cargo_metadata`'s output.
pub fn commands(json: &str) -> Option<Vec<(String, PathBuf)>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut out = Vec::new();
    for pkg in v["packages"].as_array()? {
        for t in pkg["targets"].as_array()? {
            if t["kind"].as_array()?.iter().any(|k| k == "bin") && t["required-features"].is_null()
            {
                let src = plain(t["src_path"].as_str()?);
                out.push((pkg["name"].as_str()?.into(), src.into()));
            }
        }
    }
    Some(out)
}

/// The workspace's test targets, in the order of their files.
pub fn targets(root: &Path) -> Option<Vec<Target>> {
    let all = test_targets(&cargo_metadata(root)?)?;
    Some(
        all.into_iter()
            .map(|(package, target, file)| Target {
                package,
                target,
                file,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{commands, test_targets};

    #[test]
    fn commands_are_those_cargo_builds_unasked() {
        let json = r#"{"packages": [{"name": "a", "targets": [
          {"name": "a", "kind": ["lib"], "src_path": "/w/a/src/lib.rs"},
          {"name": "asked", "kind": ["bin"], "src_path": "/w/a/src/bin/asked.rs",
           "required-features": ["more"]},
          {"name": "a", "kind": ["bin"], "src_path": "/w/a/in/../src/main.rs"}]}]}"#;
        assert_eq!(
            commands(json).unwrap(),
            [("a".to_string(), "/w/a/src/main.rs".into())]
        );
        assert!(commands("{}").is_none());
    }

    #[test]
    fn test_targets_are_the_test_kind_with_their_file_from_the_checkout() {
        let json = r#"{"workspace_root": "/w", "packages": [
          {"name": "tehas-mcp", "targets": [
            {"name": "tehas-mcp", "kind": ["lib"], "src_path": "/w/mcp/src/lib.rs"},
            {"name": "mcp", "kind": ["test"], "src_path": "/w/mcp/in/../tests/mcp.rs"}]},
          {"name": "console", "targets": [
            {"name": "surface", "kind": ["test"], "src_path": "/w/tests/surface.rs"},
            {"name": "console", "kind": ["bin"], "src_path": "/w/src/main.rs"}]}]}"#;
        let got = test_targets(json).unwrap();
        let want = [
            ("tehas-mcp", "mcp", "console/mcp/tests/mcp.rs"),
            ("console", "surface", "console/tests/surface.rs"),
        ];
        assert_eq!(got.len(), 2);
        for (p, n, f) in want {
            assert!(
                got.iter()
                    .any(|t| (t.0.as_str(), t.1.as_str(), t.2.as_str()) == (p, n, f)),
                "{p} {n} {f}"
            );
        }
        assert!(test_targets("{}").is_none());
    }
}
