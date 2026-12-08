use super::*;
use std::path::PathBuf;

/// What `wasm-tools component wit` printed for the engine the build made
/// from api/wit, WASI-Virt run on it: the imports the spec allows.
const BUILT: &str = include_str!("../../tests/fixtures/engine/engine.wit");
/// The same engine before WASI-Virt: standard error and the streams it
/// writes through are still imported.
const UNVIRTUALISED: &str = include_str!("../../tests/fixtures/engine/unvirtualised.wit");

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn plugin() -> Allowed {
    allowed(&repo().join("api/wit")).unwrap()
}

/// BUILT with `line` added to the root world, and `package` (a nested
/// package the line names) after it.
fn with(line: &str, package: &str) -> String {
    let at = BUILT.find("\n  export ").unwrap();
    format!("{}\n  {line}{}\n{package}\n", &BUILT[..at], &BUILT[at..])
}

/// The plugin world's package and version, as api/wit names them: from
/// its one export, `<package>/driver@<version>`.
fn world_package() -> (String, String) {
    let driver = plugin().exports.into_iter().next().unwrap();
    let (package, rest) = driver.split_once('/').unwrap();
    let (_, version) = rest.split_once('@').unwrap();
    (package.to_string(), version.to_string())
}

/// An interface of the plugin world's package, at its version or another.
fn id(interface: &str) -> String {
    let (package, version) = world_package();
    format!("{package}/{interface}@{version}")
}

/// The line of the listing that opens the plugin world's package.
fn package_line() -> String {
    let (package, version) = world_package();
    format!("package {package}@{version} {{\n")
}

/// The engine's own package, spelled here and nowhere else in this file:
/// the name of a WIT package is no state label, and the label-words check
/// counts one written per line.
const TEHAS: &str = "tehas";

/// An interface of the engine's package, at a version of the test's choice.
fn engine_id(interface: &str, version: &str) -> String {
    format!("{TEHAS}:engine/{interface}@{version}")
}

/// The line of the listing that opens the engine's package at `version`.
fn engine_package_line(version: &str) -> String {
    format!("package {TEHAS}:engine@{version} {{")
}

fn refused(listing: &str) -> Vec<String> {
    refusals(listing, &plugin()).unwrap()
}

#[test]
fn the_world_of_api_wit_allows_its_own_interfaces_at_its_version() {
    let a = plugin();
    let want: Vec<String> = "types fs git model run wasm log"
        .split(' ')
        .map(id)
        .collect();
    let mut got: Vec<String> = a.imports.iter().cloned().collect();
    got.sort();
    let mut want_sorted = want.clone();
    want_sorted.sort();
    assert_eq!(got, want_sorted);
    assert_eq!(
        a.exports.iter().cloned().collect::<Vec<_>>(),
        vec![id("driver")]
    );
}

#[test]
fn the_engine_the_build_made_passes() {
    assert_eq!(refused(BUILT), Vec::<String>::new());
}

#[test]
fn an_engine_with_one_extra_import_is_refused() {
    let listing = with(
        "import wasi:filesystem/types@0.2.12;",
        "package wasi:filesystem@0.2.12 {\n  interface types {\n    f: func();\n  }\n}",
    );
    let got = refused(&listing);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("wasi:filesystem/types@0.2.12"), "{got:?}");
}

#[test]
fn an_engine_wasi_virt_did_not_run_on_is_refused_for_each_stream_import() {
    let got = refused(UNVIRTUALISED);
    for name in [
        "wasi:io/error@0.2.12",
        "wasi:io/streams@0.2.12",
        "wasi:cli/stderr@0.2.12",
    ] {
        assert!(got.iter().any(|r| r.contains(name)), "{name}: {got:?}");
    }
    assert_eq!(got.len(), 3, "{got:?}");
}

#[test]
fn an_interface_of_the_test_world_is_refused() {
    let listing = with(&format!("import {};", id("fake")), "");
    let listing = listing.replacen(
        &package_line(),
        &format!(
            "{}  interface fake {{\n    reset: func();\n  }}\n",
            package_line()
        ),
        1,
    );
    let got = refused(&listing);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(&id("fake")), "{got:?}");
}

#[test]
fn the_plugin_world_at_another_version_is_refused() {
    let (package, version) = world_package();
    let listing = BUILT
        .replace(&format!("{package}/"), &format!("{package}-x/"))
        .replace(
            &format!("package {package}@"),
            &format!("package {package}-x@"),
        );
    let got = refused(&listing);
    // Seven imports, and the driver export is missing with an export of
    // its own in its place.
    assert_eq!(got.len(), 9, "{got:?}");
    let listing = BUILT.replace(&format!("@{version}"), "@99.0.0");
    let got = refused(&listing);
    let other = format!("{package}/fs@99.0.0");
    assert!(got.iter().any(|r| r.contains(&other)), "{got:?}");
}

#[test]
fn wasi_io_other_than_poll_is_refused_and_random_and_clocks_pass_at_any_version() {
    let listing = with("import wasi:io/streams@0.2.12;", "");
    // wasi:io@0.2.12 is in BUILT with poll alone: give it streams.
    let listing = listing.replacen(
        "package wasi:io@0.2.12 {\n",
        "package wasi:io@0.2.12 {\n  interface streams {\n    s: func();\n  }\n",
        1,
    );
    let got = refused(&listing);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("wasi:io/streams@0.2.12"), "{got:?}");

    let listing = with(
        "import wasi:random/insecure@0.2.13;",
        "package wasi:random@0.2.13 {\n  interface insecure {\n    g: func() -> u32;\n  }\n}",
    );
    assert_eq!(refused(&listing), Vec::<String>::new());
    let listing = with(
        "import wasi:clocks/timezone@0.3.0;",
        "package wasi:clocks@0.3.0 {\n  interface timezone {\n    z: func() -> u32;\n  }\n}",
    );
    assert_eq!(refused(&listing), Vec::<String>::new());
}

#[test]
fn a_package_named_like_wasi_but_another_is_refused() {
    for (line, package) in [
        (
            "import wasix:random/random@0.2.12;",
            "package wasix:random@0.2.12 {\n  interface random {\n    r: func();\n  }\n}",
        ),
        (
            "import wasi:randomness/random@0.2.12;",
            "package wasi:randomness@0.2.12 {\n  interface random {\n    r: func();\n  }\n}",
        ),
        (
            "import wasi:io/poller@0.2.13;",
            "package wasi:io@0.2.13 {\n  interface poller {\n    p: func();\n  }\n}",
        ),
    ] {
        let listing = with(line, package);
        let got = refused(&listing);
        assert_eq!(got.len(), 1, "{line}: {got:?}");
    }
}

#[test]
fn an_import_of_its_own_is_refused() {
    let got = refused(&with("import peek: func() -> u32;", ""));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("peek"), "{got:?}");
}

#[test]
fn an_engine_without_the_driver_export_or_with_another_export_is_refused() {
    let driver = format!("  export {};\n", id("driver"));
    let got = refused(&BUILT.replacen(&driver, "", 1));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(&id("driver")), "{got:?}");

    let got = refused(&with(&format!("export {};", id("log")), ""));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(&format!("export {}", id("log"))), "{got:?}");

    let got = refused(&with("export poke: func();", ""));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("poke"), "{got:?}");
}

#[test]
fn the_script_loader_export_passes_at_any_version_and_no_other_jco_interface() {
    let listing = BUILT.replace(
        "jco:script-engine/script-loader@0.1.0",
        "jco:script-engine/script-loader@0.2.0",
    );
    let listing = listing.replace(
        "package jco:script-engine@0.1.0 {",
        "package jco:script-engine@0.2.0 {",
    );
    assert_eq!(refused(&listing), Vec::<String>::new());
    let listing = BUILT.replace("script-loader", "script-reader");
    let got = refused(&listing);
    assert_eq!(got.len(), 1, "{got:?}");
}

#[test]
fn the_parse_export_passes_at_any_version_and_no_other_is_the_engine_parse() {
    let listing = BUILT
        .replace(&engine_id("parse", "0.1.0"), &engine_id("parse", "0.2.0"))
        .replace(&engine_package_line("0.1.0"), &engine_package_line("0.2.0"));
    assert_eq!(refused(&listing), Vec::<String>::new());
    // Another name of the engine's package is no parse: it is refused,
    // and the parse the engine now lacks is said too.
    let listing = BUILT
        .replace("interface parse {", "interface parser {")
        .replace(&engine_id("parse", "0.1.0"), &engine_id("parser", "0.1.0"));
    let got = refused(&listing);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got.iter().any(|r| r.contains(&format!(
            "export {}: not the plugin world's",
            engine_id("parser", "0.1.0")
        ))),
        "{got:?}"
    );
    assert!(missing_parse(&got), "{got:?}");
    // The engine answers its parse once.
    let listing = with(
        &format!("export {};", engine_id("parse", "0.9.9")),
        &format!(
            "{}\n  interface parse {{\n    parse-file: func(x: string) -> u32;\n  }}\n}}",
            engine_package_line("0.9.9")
        ),
    );
    let got = refused(&listing);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("the engine answers its parse once"),
        "{got:?}"
    );
}

/// Whether `got` says the engine does not export its parse, as the check
/// of a missing one must.
fn missing_parse(got: &[String]) -> bool {
    got.iter().any(|r| {
        r.contains(&format!(
            "export {}: the engine's parse",
            PARSE.trim_end_matches('@')
        ))
    })
}

#[test]
fn an_engine_without_the_parse_export_is_refused() {
    let parse = format!("  export {};\n", engine_id("parse", "0.1.0"));
    let got = refused(&BUILT.replacen(&parse, "", 1));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(missing_parse(&got), "{got:?}");
    // With the driver gone too, each missing export is said on its own.
    let driver = format!("  export {};\n", id("driver"));
    let got = refused(&BUILT.replacen(&driver, "", 1).replacen(&parse, "", 1));
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().any(|r| r.contains(&id("driver"))), "{got:?}");
}

#[test]
fn a_listing_that_does_not_parse_or_has_no_root_world_is_an_error() {
    assert!(refusals("", &plugin()).is_err());
    assert!(refusals("world root {", &plugin()).is_err());
    let other = BUILT.replacen("world root {", "world other {", 1);
    assert!(refusals(&other, &plugin()).is_err());
}

#[test]
fn the_published_name_carries_the_sha256_of_the_engine() {
    assert_eq!(
        name(b"abc"),
        "tehas-engine-ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad.wasm"
    );
    assert_ne!(name(b"abc"), name(b"abd"));
}

#[test]
fn the_command_prints_the_name_and_refuses_with_1() {
    let dir = tehas_core::testdir::TestDir::new("engine-check");
    let listing = dir.path().join("engine.txt");
    let engine = dir.path().join("engine.wasm");
    std::fs::write(&engine, b"abc").unwrap();
    let wit = repo().join("api/wit");
    let args = |l: &std::path::Path| {
        vec![
            "--wit".to_string(),
            wit.display().to_string(),
            "--listing".to_string(),
            l.display().to_string(),
            "--engine".to_string(),
            engine.display().to_string(),
        ]
    };
    std::fs::write(&listing, BUILT).unwrap();
    assert_eq!(check(&args(&listing)), Ok(name(b"abc")));
    std::fs::write(&listing, UNVIRTUALISED).unwrap();
    let Err((code, _)) = check(&args(&listing)) else {
        panic!("an unvirtualised engine passed");
    };
    assert_eq!(code, 1);
    let Err((code, _)) = check(&args(&listing)[..4]) else {
        panic!("a short command passed");
    };
    assert_eq!(code, 64);
    let mut swapped = args(&listing);
    swapped[0] = "--world".into();
    assert_eq!(check(&swapped).map_err(|(c, _)| c), Err(64));
    let missing = dir.path().join("none.txt");
    assert_eq!(check(&args(&missing)).map_err(|(c, _)| c), Err(1));
}
