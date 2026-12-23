//! Guards on what the program can reach: no network, no environment, no
//! process, no token, and the dependencies it says it has.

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
        // No socket is asked yet.
        "UnixStream",
    ];
    for (path, text) in source() {
        for word in never {
            assert!(!text.contains(word), "{path} has {word}");
        }
    }
}

#[test]
fn the_program_has_the_dependencies_named_here_and_no_other() {
    let manifest = include_str!("../../Cargo.toml");
    let (_, deps) = manifest.split_once("[dependencies]\n").unwrap();
    let names: Vec<&str> = deps
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split_once(" = ").unwrap().0)
        .collect();
    assert_eq!(
        names,
        [
            "serde_json",
            "tehas-adapter-api",
            "tehas-core",
            "tehas-forge-supervise",
            "tehas-ports"
        ]
    );
    assert!(deps.contains(r#"path = "../adapter-api", default-features = false"#));
}
