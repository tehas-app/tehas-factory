//! `cargo xtask adapter-component --root <dir> --component <file>`: holds
//! a built component to the adapter's world without running it
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.1's check of the
//! built component and 10.2's "Imports, what the host provides, and
//! nothing else").
//!
//! The world first: `world adapter` as api/adapter under `<dir>` resolves
//! it, its http from http.wit. Its imports must be the ones the host's
//! import check allows, `http` among them; else the check and the world
//! disagree, and no component of it is approved.
//!
//! Then the imports, by the host's own check (`tehas_adapter_api::imports`),
//! the one the loader runs before it instantiates a component, so the task
//! and the host's door never hold two rules. A missing http and an extra
//! import are both refused. Then the exports: exactly the world's, the site.
//!
//! Exit: 0 held; 1 a file that does not read (the component, the world);
//! 2 a component or a world it refuses; 64 an argument it does not know.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tehas_adapter_api::imports;
use wasmtime::component::Component;
use wasmtime::Engine;

/// The folder of the adapter's WIT, under the root.
const WIT: &str = "api/adapter";

/// The world a component is held to.
const WORLD: &str = "adapter";

/// Why a component is not approved.
#[derive(Debug)]
enum Refusal {
    /// A file did not read, or the bytes are no component.
    Unread(String),
    /// The component, or the world, is refused.
    Refused(String),
}

impl Refusal {
    fn code(&self) -> u8 {
        match self {
            Refusal::Unread(_) => 1,
            Refusal::Refused(_) => 2,
        }
    }

    fn text(&self) -> &str {
        match self {
            Refusal::Unread(t) | Refusal::Refused(t) => t,
        }
    }
}

/// The root and the component, or None for any argument it does not know.
fn parse(args: &[String]) -> Option<(PathBuf, PathBuf)> {
    let mut root = None;
    let mut component = None;
    let mut rest = args;
    while let Some((first, tail)) = rest.split_first() {
        match (first.as_str(), tail) {
            ("--root", [dir, tail @ ..]) if root.is_none() && !dir.is_empty() => {
                root = Some(PathBuf::from(dir));
                rest = tail;
            }
            ("--component", [file, tail @ ..]) if component.is_none() && !file.is_empty() => {
                component = Some(PathBuf::from(file));
                rest = tail;
            }
            _ => return None,
        }
    }
    Some((root?, component?))
}

/// The task: `args` after its name.
pub fn run(args: &[String]) -> ExitCode {
    let Some((root, file)) = parse(args) else {
        eprintln!("xtask: usage: xtask adapter-component --root <dir> --component <file>");
        return ExitCode::from(64);
    };
    let held = std::fs::read(&file)
        .map_err(|e| Refusal::Unread(format!("{}: {e}", file.display())))
        .and_then(|bytes| check(&root, &bytes));
    match held {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!(
                "xtask: adapter-component: {}: {}",
                file.display(),
                why.text()
            );
            ExitCode::from(why.code())
        }
    }
}

/// The check of `run` for pack-release: why the component `bytes` is not
/// of the world under `root`, if it is not.
pub(crate) fn held(root: &Path, bytes: &[u8]) -> Result<(), String> {
    check(root, bytes).map_err(|why| why.text().to_string())
}

/// Holds the component `bytes` to the world under `root`.
fn check(root: &Path, bytes: &[u8]) -> Result<(), Refusal> {
    let (imported, exported) = world_of(&root.join(WIT))?;
    let mut allowed: Vec<&str> = imports::WORLD.to_vec();
    allowed.sort_unstable();
    if imported != allowed || !allowed.contains(&imports::NEEDED) {
        return Err(Refusal::Refused(format!(
            "the world imports {}, and the host's import check allows {} and needs {}: \
             no component of a world the check does not hold is approved (10.2)",
            imported.join(", "),
            allowed.join(", "),
            imports::NEEDED
        )));
    }
    let engine = Engine::default();
    let component = Component::from_binary(&engine, bytes)
        .map_err(|e| Refusal::Unread(format!("the bytes are no component: {e:#}")))?;
    imports::check(&component, &engine).map_err(|e| Refusal::Refused(e.to_string()))?;
    let want: Vec<String> = exported.iter().map(|e| imports::import_of(e)).collect();
    let ty = component.component_type();
    let mut have: Vec<String> = ty
        .exports(&engine)
        .map(|(name, _)| name.to_string())
        .collect();
    have.sort_unstable();
    let extra: Vec<&str> = have
        .iter()
        .filter(|h| !want.contains(h))
        .map(String::as_str)
        .collect();
    let missing: Vec<&str> = want
        .iter()
        .filter(|w| !have.contains(w))
        .map(String::as_str)
        .collect();
    let mut why = Vec::new();
    if !extra.is_empty() {
        why.push(format!(
            "exports {}, which the world does not name",
            extra.join(", ")
        ));
    }
    if !missing.is_empty() {
        why.push(format!(
            "exports no {}, which the world asks of an adapter",
            missing.join(", ")
        ));
    }
    if why.is_empty() {
        return Ok(());
    }
    Err(Refusal::Refused(format!(
        "the adapter {} (10.2)",
        why.join(", and ")
    )))
}

/// The interfaces `world adapter` imports and exports, each side sorted,
/// as the WIT under `dir` resolves them.
fn world_of(dir: &Path) -> Result<(Vec<String>, Vec<String>), Refusal> {
    let unread = |e: String| Refusal::Unread(format!("{}: {e}", dir.display()));
    let mut resolve = wit_parser::Resolve::default();
    let (package, _) = resolve
        .push_dir(dir)
        .map_err(|e| unread(format!("{e:#}")))?;
    let world = resolve
        .select_world(&[package], Some(WORLD))
        .map_err(|e| unread(format!("{e:#}")))?;
    let w = &resolve.worlds[world];
    let side = |keys: Vec<&wit_parser::WorldKey>| -> Vec<String> {
        let mut out: Vec<String> = keys
            .into_iter()
            .map(|k| match k {
                wit_parser::WorldKey::Interface(id) => {
                    resolve.interfaces[*id].name.clone().unwrap_or_default()
                }
                wit_parser::WorldKey::Name(name) => format!("{name} of its own"),
            })
            .collect();
        out.sort_unstable();
        out
    };
    Ok((
        side(w.imports.keys().collect()),
        side(w.exports.keys().collect()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    // The fixture components, each a file under tests/fixtures named for
    // what it proves, read in as data so their interface words live there.
    const OF_THE_WORLD: &str = include_str!("../tests/fixtures/component-of-the-world.wat");
    const MISSING_HTTP: &str = include_str!("../tests/fixtures/component-missing-http.wat");
    const EXTRA_IMPORT: &str = include_str!("../tests/fixtures/component-extra-import.wat");
    const EXTRA_EXPORT: &str = include_str!("../tests/fixtures/component-extra-export.wat");
    const NO_EXPORT: &str = include_str!("../tests/fixtures/component-no-export.wat");

    /// What the check says of the WAT `text` against the world under `root`.
    fn checked_in(root: &Path, text: &str) -> Result<(), Refusal> {
        let bytes = wat::parse_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        check(root, &bytes)
    }

    fn checked(text: &str) -> Result<(), Refusal> {
        checked_in(&root(), text)
    }

    /// The check refuses `text` with exit 2 and names each of `named`.
    fn refused_naming(text: &str, named: &[&str]) {
        let why = checked(text).expect_err("the check refuses it");
        assert_eq!(why.code(), 2, "{why:?}");
        for name in named {
            assert!(why.text().contains(name), "{why:?} does not name {name}");
        }
    }

    #[test]
    fn the_arguments_are_a_root_and_a_component() {
        assert_eq!(
            parse(&words(&["--root", ".", "--component", "a.wasm"])),
            Some((".".into(), "a.wasm".into()))
        );
        assert_eq!(
            parse(&words(&["--component", "a.wasm", "--root", "."])),
            Some((".".into(), "a.wasm".into()))
        );
        for bad in [
            &[][..],
            &["--root"],
            &["--component"],
            &["--root", "."],
            &["--component", "a.wasm"],
            &["--root", "", "--component", "a.wasm"],
            &["--root", ".", "--root", ".", "--component", "a.wasm"],
            &["--root", ".", "--component", "a.wasm", "more"],
        ] {
            assert_eq!(parse(&words(bad)), None, "{bad:?}");
        }
    }

    #[test]
    fn a_component_of_the_world_passes() {
        checked(OF_THE_WORLD).expect("the world's imports and its site pass");
    }

    #[test]
    fn a_component_missing_http_is_refused() {
        refused_naming(MISSING_HTTP, &["imports no", &imports::import_of("http")]);
    }

    #[test]
    fn a_component_with_an_extra_import_is_refused() {
        refused_naming(EXTRA_IMPORT, &[&imports::import_of("ledger")]);
    }

    #[test]
    fn a_component_with_an_extra_export_is_refused() {
        refused_naming(
            EXTRA_EXPORT,
            &[
                "which the world does not name",
                &imports::import_of("back-door"),
            ],
        );
    }

    #[test]
    fn a_component_with_no_site_is_refused() {
        refused_naming(NO_EXPORT, &["exports no", &imports::import_of("site")]);
    }

    #[test]
    fn bytes_that_are_no_component_do_not_read() {
        let why = check(&root(), b"not a component").expect_err("no component");
        assert_eq!(why.code(), 1, "{why:?}");
    }

    #[test]
    fn the_world_is_the_one_the_import_check_holds() {
        let (imported, exported) = world_of(&root().join(WIT)).unwrap();
        let mut allowed = imports::WORLD.to_vec();
        allowed.sort_unstable();
        assert_eq!(imported, allowed);
        assert_eq!(exported, ["site"]);
    }

    /// The adapter's WIT under a root of its own, with `from` written as
    /// `to` in adapter.wit.
    fn bent(from: &str, to: &str) -> tehas_core::testdir::TestDir {
        let d = tehas_core::testdir::TestDir::new("adapter-component");
        std::fs::create_dir_all(d.join(WIT)).unwrap();
        for e in std::fs::read_dir(root().join(WIT)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "wit") {
                let mut text = std::fs::read_to_string(&p).unwrap();
                if p.file_name().unwrap() == "adapter.wit" {
                    assert_eq!(text.matches(from).count(), 1, "{from}");
                    text = text.replace(from, to);
                }
                std::fs::write(d.join(WIT).join(p.file_name().unwrap()), text).unwrap();
            }
        }
        d
    }

    #[test]
    fn a_world_the_import_check_does_not_hold_approves_no_component() {
        // A world with no http: the site goes too, since the site's sinks
        // name http's request and the world would import it again.
        let d = bent(
            "world adapter {\n  import outcome;\n  import http;\n  import log;\n  import blobs;\n  export site;\n}",
            "world adapter {\n  import outcome;\n  import log;\n}",
        );
        let (imported, _) = world_of(&d.join(WIT)).unwrap();
        assert_eq!(imported, ["log", "outcome"]);
        let why = checked_in(&d, OF_THE_WORLD).expect_err("a world with no http");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(
            why.text().contains("the host's import check allows"),
            "{why:?}"
        );
        // A world that imports one more than the check allows.
        let d = bent(
            "world adapter {\n  import outcome;\n",
            "interface ledger {\n  spend: func();\n}\n\nworld adapter {\n  import ledger;\n  import outcome;\n",
        );
        let why = checked_in(&d, OF_THE_WORLD).expect_err("a world that imports more");
        assert_eq!(why.code(), 2, "{why:?}");
        assert!(why.text().contains("ledger"), "{why:?}");
    }

    #[test]
    fn a_world_that_does_not_resolve_does_not_read() {
        let d = tehas_core::testdir::TestDir::new("adapter-component");
        let why = checked_in(&d, OF_THE_WORLD).expect_err("no world");
        assert_eq!(why.code(), 1, "{why:?}");
    }
}
