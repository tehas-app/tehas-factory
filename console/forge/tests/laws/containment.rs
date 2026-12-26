//! Guards on what the program can reach: one socket, connected to in one
//! place, files opened in one place and to be read, no network, no environment, no
//! process, no token's folder, no file written, and the dependencies it says
//! it has.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The program's source, its tests left out.
pub fn source() -> Vec<(String, String)> {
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

/// Words that stand nowhere in the source: names of what the program must
/// not touch, and reaches that need no path of std.
const NEVER: &[&str] = &[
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
    "print!",
    "println!",
    "command held",
    "UnixListener",
    "UnixDatagram",
    "File::create",
    "OpenOptions",
    "fs::write",
    "fs::read",
    "extern crate",
];

/// All that the program takes of std, in full: a module here is taken whole.
/// `File` and `UnixStream` reach further than their one use, see [`USES`].
const STD: &[&str] = &[
    "std::collections::BTreeMap",
    "std::env::args_os",
    "std::env::current_dir",
    "std::ffi::OsStr",
    "std::ffi::OsString",
    "std::fs::File",
    "std::io",
    "std::io::Error",
    "std::io::ErrorKind",
    "std::io::Read",
    "std::io::Write",
    "std::marker::PhantomData",
    "std::mem::replace",
    "std::num::NonZeroU32",
    "std::num::NonZeroU64",
    "std::os::unix::net::UnixStream",
    "std::path::Path",
    "std::path::PathBuf",
    "std::process::ExitCode",
    "std::sync::mpsc",
    "std::thread::Builder",
    "std::thread::sleep",
    "std::time::Duration",
    "std::time::Instant",
];

/// The two types with effects, and the one function called of each, once.
const USES: [(&str, &str); 2] = [("File", "open"), ("UnixStream", "connect")];

/// The words and signs of the code, its comments left out.
fn tokens(text: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let mut word = false;
        for c in line.chars() {
            let part = c.is_alphanumeric() || c == '_';
            match all.last_mut() {
                Some(last) if part && word => last.push(c),
                Some(last) if c == ':' && last.as_str() == ":" => last.push(c),
                _ if c.is_whitespace() => {}
                _ => all.push(c.to_string()),
            }
            word = part;
        }
    }
    all
}

/// Every path into std, each group taken apart and each other name kept
/// with its path.
fn std_paths(text: &str) -> BTreeSet<String> {
    /// The paths from `at` on, which `before` leads to; gives where they end.
    fn walk(all: &[String], mut at: usize, before: &str, out: &mut BTreeSet<String>) -> usize {
        let token = |at: usize| all.get(at).map_or("", String::as_str);
        if token(at) == "{" {
            at += 1;
            while !["}", ""].contains(&token(at)) {
                at = walk(all, at, before, out);
                if token(at) == "," {
                    at += 1;
                }
            }
            return at + 1;
        }
        let path = match (before, token(at)) {
            ("", name) => name.to_string(),
            (_, "self") => before.to_string(),
            (_, name) => format!("{before}::{name}"),
        };
        match token(at + 1) {
            "::" => walk(all, at + 2, &path, out),
            "as" => {
                out.insert(format!("{path} as {}", token(at + 2)));
                at + 3
            }
            _ => {
                out.insert(path);
                at + 1
            }
        }
    }
    let all = tokens(text);
    let mut out = BTreeSet::new();
    for at in 0..all.len() {
        if all[at] == "std" {
            walk(&all, at, "", &mut out);
        }
    }
    out
}

/// What is done with the type `name` where the code says it: the function
/// called of it, `<>::` before one called of it in angle brackets, `=` or `as`
/// where it is given another name, else nothing.
fn uses(text: &str, name: &str) -> Vec<String> {
    let all = tokens(text);
    let named = (0..all.len()).filter(|at| all[*at] == name);
    named
        .filter_map(|at| match (all.get(at + 1)?.as_str(), at.checked_sub(1)) {
            ("::", _) => all.get(at + 2).cloned(),
            // `<Name>::called`, and `Name as` another name or a trait.
            (">", _) if all.get(at + 2).is_some_and(|t| t == "::") => {
                Some(format!("<>::{}", all.get(at + 3)?))
            }
            ("as", _) => Some("as".to_string()),
            (_, Some(before)) if all[before] == "=" => Some("=".to_string()),
            _ => None,
        })
        .collect()
}

/// What `text` reaches that the program may not.
fn outside(text: &str) -> Vec<String> {
    let words = NEVER.iter().filter(|word| text.contains(**word));
    let mut all: Vec<String> = words.map(|w| w.to_string()).collect();
    let paths = std_paths(text);
    all.extend(paths.into_iter().filter(|p| !STD.contains(&p.as_str())));
    for (name, one) in USES {
        let other = uses(text, name).into_iter().filter(|did| did != one);
        all.extend(other.map(|did| format!("{name} {did}")));
    }
    all
}

#[test]
fn the_program_reaches_nothing_it_should_not() {
    let mut taken = BTreeSet::new();
    for (path, text) in source() {
        assert_eq!(outside(&text), [""; 0], "{path}");
        taken.extend(std_paths(&text));
    }
    let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
    assert_eq!(taken, STD, "the list holds what is taken and no more");
}

/// The check sees what it is there for.
#[test]
fn a_reach_in_other_words_is_seen() {
    for text in [
        "use std::{net, process};",
        "use std::{io, net::{self, TcpStream as T}};",
        "use std::net as n;",
        "use std::process as p;",
        "use std as s;",
        "extern crate std as s;",
        "use std::{fs::File as F, io};",
        "use std::fs::{self};",
        "use std::fs::*;",
        "fn f() { std::fs::copy(a, b); }",
        "fn f() { std::fs::rename(a, b); }",
        "fn f() { std::fs::remove_file(a); }",
        "use std::\n    fs::{copy, rename, remove_file};",
        "fn f() { File::options().write(true).open(a); }",
        "fn f() { File::create_new(a); }",
        "type F = File;",
        "fn f() { <File>::create(a); }",
        "fn f() { <File as Any>::create(a); }",
        "fn f() { <UnixStream>::connect(a); }",
        "use self::File as G;",
        "type S = UnixStream;",
        "fn f() { UnixStream::pair(); }",
        "fn f() { print!(\"x\"); }",
    ] {
        assert!(!outside(text).is_empty(), "{text}");
    }
    let good = "use std::{fs::File, io::{self, Read}};\nfn f() { File::open(a); }";
    assert_eq!(outside(good), [""; 0]);
    let twice = "fn f() { File::open(a); File::open(b); }";
    assert_eq!(uses(twice, "File"), ["open", "open"]);
}

#[test]
fn the_program_connects_and_opens_a_file_in_one_place_each() {
    for ((name, one), file) in USES.into_iter().zip(["file.rs", "client.rs"]) {
        let mut places = Vec::new();
        for (path, text) in source() {
            places.extend(uses(&text, name).into_iter().map(|did| (path.clone(), did)));
        }
        let [(path, did)] = &places[..] else {
            panic!("not one place: {places:?}")
        };
        assert!(path.ends_with(&format!("src/{file}")), "{path}");
        assert_eq!(did, one);
    }
}

/// The program waits in one place alone, the pause before a read is asked
/// again.
#[test]
fn the_program_sleeps_in_one_place() {
    let mut places = Vec::new();
    for (path, text) in source() {
        let words = tokens(&text).into_iter().filter(|word| word == "sleep");
        places.extend(words.map(|_| path.clone()));
    }
    // What it is taken by, and the one call.
    assert_eq!(places.len(), 2, "{places:?}");
    assert!(places.iter().all(|path| path.ends_with("src/client.rs")));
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
            "tehas_core::sandbox::{FORGE_DIR, FORGE_RELEASE, FORGE_SOCKET}",
            "tehas_core::text::hidden",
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

/// The sources that name the repository's word for a merge, each with why it
/// may. One reads it to decide: the start of a cycle, on the branch the cycle
/// starts from and before a container runs. One reads it to warn: an update,
/// of an instance that has not allowed what its product asks. Two only write
/// of it: the options a cycle's container is given, in their comment, and what
/// `gh` says to a merge refused for want of it.
const NAME_IT: [&str; 4] = [
    "core/src/sandbox.rs",
    "cycle/src/prepare.rs",
    "forge/src/words.rs",
    "ops/src/update/findings.rs",
];

/// The word of `.pi/work.json` by which a repository asks that a cycle may
/// merge its own pull request is named by these sources and no other, and each
/// of them names it. It decides nothing alone: the instance's setting is
/// needed too (tehas-app/tehas-factory#5945).
#[test]
fn no_source_of_the_console_names_the_repositorys_word_for_a_merge() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut dirs = vec![console.join("src")];
    for member in fs::read_dir(&console).unwrap() {
        dirs.push(member.unwrap().path().join("src"));
    }
    dirs.retain(|dir| dir.is_dir());
    assert!(dirs.len() > 10, "{dirs:?}");
    let (mut read, mut named) = (0, Vec::new());
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                // The laws of a source may name it.
                if path.file_name().unwrap() != "tests" {
                    dirs.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                read += 1;
                let text = fs::read_to_string(&path).unwrap().to_lowercase();
                if text.contains("automerge") || text.contains("auto_merge") {
                    named.push(path);
                }
            }
        }
    }
    assert!(read > 100, "{read} files");
    let mut named: Vec<String> = named
        .iter()
        .map(|path| path.strip_prefix(&console).unwrap().display().to_string())
        .collect();
    named.sort();
    assert_eq!(named, NAME_IT);
}
