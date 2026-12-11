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
    allowed(&repo().join("api/wit"), &repo().join("api/engine")).unwrap()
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
    // The engine answers its parse once. The second copy holds the real
    // shape, so only the count is wrong.
    let listing = with(
        &format!("export {};", engine_id("parse", "0.9.9")),
        &format!("{}\n  {}\n}}", engine_package_line("0.9.9"), parse_block()),
    );
    let got = refused(&listing);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("the engine answers its parse once"),
        "{got:?}"
    );
}

/// The listing's `parse` interface, as the fixture shows it: a second copy
/// with this body differs from the first in nothing but its count.
fn parse_block() -> String {
    let at = BUILT.find("interface parse {").unwrap();
    let end = BUILT[at..].find("\n  }").unwrap() + at + "\n  }".len();
    BUILT[at..end].to_string()
}

#[test]
fn a_parse_export_of_another_shape_is_refused() {
    // The name alone is no parse: a wrong shape would fail only later, at
    // the operator's typed link, so the check says it here.
    let cases = [
        // A function of another signature entirely.
        "    parse-file: func(x: string) -> u32;\n",
        // A missing parameter.
        "    parse-file: func(name: string, source: string) -> result<list<string>, parse-error>;\n",
        // An answer with no error case.
        "    parse-file: func(name: string, source: string, form: form) -> list<string>;\n",
    ];
    for line in cases {
        let wrong = BUILT.replace(
            "    parse-file: func(name: string, source: string, form: form) -> result<list<string>, parse-error>;\n",
            line,
        );
        assert_ne!(wrong, BUILT, "the case does not change the listing");
        let got = refused(&wrong);
        assert_eq!(got.len(), 1, "{line}: {got:?}");
        assert!(
            got[0].contains("its shape is not the parse of the engine's WIT"),
            "{line}: {got:?}"
        );
    }
}

#[test]
fn a_parse_export_whose_types_are_altered_is_refused() {
    // Types count as much as the function line: the names and the cases
    // are what the operator's bindings link against.
    let cases: [(&[(&str, &str)], &str); 4] = [
        // A dropped case of the error variant.
        (&[("      loaded,\n", "")], "a dropped case"),
        // A renamed record field.
        (
            &[("      offset: u32,", "      off: u32,")],
            "a renamed field",
        ),
        // A renamed type, same shape: the name and its uses move together,
        // so only the name tells the two apart.
        (
            &[
                ("    variant parse-error {", "    variant parse-failure {"),
                (
                    "result<list<string>, parse-error>",
                    "result<list<string>, parse-failure>",
                ),
            ],
            "a renamed type",
        ),
        // A case carrying no type where one belongs.
        (
            &[("      syntax(syntax-error),", "      syntax,")],
            "a case without its type",
        ),
    ];
    for (edits, why) in cases {
        let mut wrong = BUILT.to_string();
        for (from, to) in edits {
            let before = wrong.clone();
            wrong = wrong.replacen(from, to, 1);
            assert_ne!(wrong, before, "{from} is not in the listing");
        }
        let got = refused(&wrong);
        assert_eq!(got.len(), 1, "{why}: {got:?}");
        assert!(
            got[0].contains("its shape is not the parse of the engine's WIT"),
            "{why}: {got:?}"
        );
    }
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
    let engine_wit = repo().join("api/engine");
    let args = |l: &std::path::Path| {
        vec![
            "--wit".to_string(),
            wit.display().to_string(),
            "--engine-wit".to_string(),
            engine_wit.display().to_string(),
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
    let Err((code, _)) = check(&args(&listing)[..6]) else {
        panic!("a short command passed");
    };
    assert_eq!(code, 64);
    let mut swapped = args(&listing);
    swapped[0] = "--world".into();
    assert_eq!(check(&swapped).map_err(|(c, _)| c), Err(64));
    let missing = dir.path().join("none.txt");
    assert_eq!(check(&args(&missing)).map_err(|(c, _)| c), Err(1));
}

/// The engine release the operator trusts, by its component's sha256.
const PIN: &str = include_str!("../../../../api/engine/pin");

/// The pin's keys, each once, in this order.
const PIN_KEYS: [&str; 4] = ["tag", "commit", "sha256", "wit_sha256"];

/// The pin's values in the order of PIN_KEYS, or why the text is no pin.
/// Comment lines (`#`) and empty lines may come anywhere.
fn pin(text: &str) -> Result<Vec<&str>, String> {
    // lines() hides a CR before an LF, so a CR has to be refused whole:
    // the pin on disk holds LF endings and no CR anywhere.
    if text.contains('\r') {
        return Err("a carriage return in the pin".to_string());
    }
    let mut values = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or(format!("not a key line: {line:?}"))?;
        let want = PIN_KEYS
            .get(values.len())
            .ok_or(format!("a line after the keys: {line:?}"))?;
        if key != *want {
            return Err(format!("{key:?} where {want:?} goes"));
        }
        let hex = |len: usize| {
            value.len() == len
                && value
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        };
        let good = match key {
            "tag" => engine_tag(value),
            "commit" => hex(40),
            _ => hex(64),
        };
        if !good {
            return Err(format!("{key} is malformed: {value:?}"));
        }
        values.push(value);
    }
    if values.len() < PIN_KEYS.len() {
        return Err(format!("{} is missing", PIN_KEYS[values.len()]));
    }
    Ok(values)
}

/// `engine-componentize-js-X.Y.Z` with an optional `-N`, as engine.yml
/// takes its tags.
fn engine_tag(tag: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some(rest) = tag.strip_prefix("engine-componentize-js-") else {
        return false;
    };
    let (version, rebuild) = rest.split_once('-').unwrap_or((rest, "0"));
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| number(p)) && number(rebuild)
}

#[test]
fn the_pin_names_a_tag_a_commit_and_two_sha256s() {
    let values = pin(PIN).unwrap();
    assert_eq!(values.len(), 4);
}

#[test]
fn the_engine_check_is_tested_on_the_pinned_engines_wit() {
    let values = pin(PIN).unwrap();
    let sum: String = sha2::Sha256::digest(BUILT.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(sum, values[3]);
}

#[test]
fn a_pin_out_of_form_is_refused() {
    let good = "# a comment\n\ntag=engine-componentize-js-0.23.0\ncommit=".to_string()
        + &"a".repeat(40)
        + "\nsha256="
        + &"b".repeat(64)
        + "\nwit_sha256="
        + &"c".repeat(64)
        + "\n";
    assert!(pin(&good).is_ok());
    assert!(pin(&good.replace("0.23.0", "0.23.0-2")).is_ok());
    let line = |key: &str| {
        good.lines()
            .find(|l| l.starts_with(&format!("{key}=")))
            .unwrap()
            .to_string()
    };
    let cases = [
        ("a missing key", good.replace(&(line("sha256") + "\n"), "")),
        (
            "a missing last key",
            good.replace(&(line("wit_sha256") + "\n"), ""),
        ),
        ("a repeated key", good.clone() + &line("wit_sha256") + "\n"),
        (
            "keys out of order",
            good.replace(&line("tag"), "@")
                .replace(&line("commit"), &line("tag"))
                .replace('@', &line("commit")),
        ),
        ("an unknown key", good.replace("commit=", "head=")),
        (
            "upper case hex",
            good.replace(&"b".repeat(64), &"B".repeat(64)),
        ),
        (
            "a short hash",
            good.replace(&"a".repeat(40), &"a".repeat(39)),
        ),
        ("a malformed tag", good.replace("0.23.0", "0.23")),
        ("a malformed rebuild", good.replace("0.23.0", "0.23.0-")),
        ("another tool's tag", good.replace("componentize-js", "jco")),
        (
            "trailing spaces",
            good.replace(&line("tag"), &(line("tag") + "  ")),
        ),
        ("a key with spaces", good.replace("commit=", "commit =")),
        (
            "a line that is no key",
            good.replace("# a comment", "a comment"),
        ),
        ("a blank line of spaces", good.replace("\n\n", "\n \n")),
        ("CRLF endings", good.replace("\n", "\r\n")),
        (
            "a lone CR at the end of a comment line",
            good.replace("# a comment", "# a comment\r"),
        ),
    ];
    for (case, text) in cases {
        assert_ne!(text, good, "{case} does not change the pin");
        assert!(pin(&text).is_err(), "{case} passed");
    }
}
