//! Guards on what the program can reach: one socket, connected to in one
//! place, no network, no environment, no process, no token's folder, no
//! file written, and the dependencies it says it has.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The program's source, its tests left out.
fn source() -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.file_name().unwrap() != "tests.rs" {
                let text = fs::read_to_string(&path).unwrap();
                all.push((path.display().to_string(), text));
            }
        }
    }
    assert!(all.len() > 5, "{all:?}");
    all
}

#[test]
fn the_program_reaches_nothing_it_should_not() {
    let never = [
        "std::net",
        "TcpStream",
        "UdpSocket",
        "ToSocketAddrs",
        "env::var",
        "var_os(",
        "option_env!",
        "Command::new",
        "std::process::Command",
        "process::exit",
        "ADAPTER_DIR",
        "/run/tehas",
        "println!",
        "command held",
        "UnixListener",
        "UnixDatagram",
        "File::create",
        "OpenOptions",
        "fs::write",
        "fs::read",
    ];
    for (path, text) in source() {
        for word in never {
            assert!(!text.contains(word), "{path} has {word}");
        }
    }
}

#[test]
fn the_program_connects_in_one_place() {
    let named: Vec<(String, usize)> = source()
        .into_iter()
        .filter(|(_, text)| text.contains("UnixStream"))
        .map(|(path, text)| (path, text.matches("UnixStream::connect").count()))
        .collect();
    let [(path, 1)] = &named[..] else {
        panic!("not one place: {named:?}")
    };
    assert!(path.ends_with("src/client.rs"), "{path}");
}

/// Each path into another crate of the workspace: up to its end, or to the
/// end of its braces.
fn reaches(text: &str, krate: &str) -> Vec<String> {
    let code: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect();
    let code = code.join(" ");
    let mut all = Vec::new();
    for (at, _) in code.match_indices(krate) {
        let rest = &code[at..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || "_:".contains(c)))
            .unwrap_or(rest.len());
        let end = if rest[end..].starts_with('{') {
            end + rest[end..].find('}').unwrap() + 1
        } else {
            end
        };
        let words: Vec<&str> = rest[..end].split_whitespace().collect();
        all.push(words.join(" "));
    }
    all
}

/// The crates it depends on open sockets, start programs and read variables:
/// `Connection::connect` of the adapter's caller, and much of tehas-core. So
/// the program names what it takes of them one by one, and that is all here.
/// tehas-ports has no effect of its own (ports-effects).
#[test]
fn the_program_takes_only_these_things_of_the_crates_that_reach_further() {
    let mut taken = BTreeSet::new();
    for (_, text) in source() {
        for krate in ["tehas_core", "tehas_adapter_api", "tehas_forge_supervise"] {
            taken.extend(reaches(&text, krate));
        }
    }
    let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
    assert_eq!(
        taken,
        [
            "tehas_adapter_api::VERSION",
            "tehas_adapter_api::caller::HOST_NOT_MERGEABLE",
            "tehas_adapter_api::sockets::Port",
            "tehas_adapter_api::typed::{decode, encode}",
            "tehas_core::exit::CLOSED",
            "tehas_core::sandbox::{FORGE_DIR, FORGE_SOCKET}",
            "tehas_core::time::iso",
            "tehas_forge_supervise::allow::row_of",
            "tehas_forge_supervise::rules::writes_on",
            "tehas_forge_supervise::wire::Cause",
            "tehas_forge_supervise::wire::FORGE_MAX",
            "tehas_forge_supervise::wire::{self, Reply, FORGE_MAX}",
        ]
    );
    // The check sees what it is there for.
    let hidden = "use tehas_adapter_api::caller::Connection;\ntehas_core::call::run();";
    assert_eq!(
        reaches(hidden, "tehas_adapter_api"),
        ["tehas_adapter_api::caller::Connection"]
    );
    assert_eq!(reaches(hidden, "tehas_core"), ["tehas_core::call::run"]);
}

#[test]
fn the_program_has_the_dependencies_named_here_and_no_other() {
    let manifest = include_str!("../../Cargo.toml");
    // No table for a build, for tests or for one target.
    let tables: Vec<&str> = manifest.lines().filter(|l| l.starts_with('[')).collect();
    assert_eq!(tables, ["[package]", "[[bin]]", "[dependencies]"]);
    assert!(!Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("build.rs")
        .exists());
    let (_, deps) = manifest.split_once("[dependencies]\n").unwrap();
    let names: Vec<&str> = deps
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split_once(" = ").unwrap().0)
        .collect();
    assert_eq!(
        names,
        [
            "serde",
            "serde_json",
            "tehas-adapter-api",
            "tehas-core",
            "tehas-forge-supervise",
            "tehas-ports"
        ]
    );
    assert!(deps.contains(r#"path = "../adapter-api", default-features = false"#));
}
