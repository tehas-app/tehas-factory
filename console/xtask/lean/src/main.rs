//! tehas-lean: the test commands of `.pi/work.json`, behind the scripts in
//! scripts/ that exec it: src/lean.rs says what each does.
//!
//! Usage:
//!   tehas-lean lean-test --root <dir> <file>
//!   tehas-lean lean-roster --root <dir> --report <file>
//!   tehas-lean lean-format <file>
//!
//! Exit: what the command says; 64 a command or an argument it does not know.

use std::path::PathBuf;
use std::process::ExitCode;
use tehas_lean::{lean, workspace::targets};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lean-test") => lean_test(&args[1..]),
        Some("lean-roster") => lean_roster(&args[1..]),
        Some("lean-format") => lean_format(&args[1..]),
        _ => {
            eprintln!("tehas-lean: usage: tehas-lean lean-test --root <dir> <file>");
            eprintln!("       tehas-lean lean-roster --root <dir> --report <file>");
            eprintln!("       tehas-lean lean-format <file>");
            ExitCode::from(64)
        }
    }
}

fn lean_test(args: &[String]) -> ExitCode {
    let [flag, root, file] = args else {
        eprintln!("tehas-lean: usage: tehas-lean lean-test --root <dir> <file>");
        return ExitCode::from(64);
    };
    if flag != "--root" {
        eprintln!("tehas-lean: usage: tehas-lean lean-test --root <dir> <file>");
        return ExitCode::from(64);
    }
    let root = PathBuf::from(root);
    let Some(all) = targets(&root) else {
        eprintln!("lean-test: cargo metadata failed in {}", root.display());
        return ExitCode::from(1);
    };
    let prefix = format!("{}/", root.display());
    let file = file.strip_prefix(&prefix).unwrap_or(file);
    ExitCode::from(lean::run_test(&root, &all, file))
}

fn lean_format(args: &[String]) -> ExitCode {
    let [file] = args else {
        eprintln!("tehas-lean: usage: tehas-lean lean-format <file>");
        return ExitCode::from(64);
    };
    ExitCode::from(lean::run_format(std::path::Path::new(file)))
}

fn lean_roster(args: &[String]) -> ExitCode {
    let [f1, root, f2, report] = args else {
        eprintln!("tehas-lean: usage: tehas-lean lean-roster --root <dir> --report <file>");
        return ExitCode::from(64);
    };
    if f1 != "--root" || f2 != "--report" {
        eprintln!("tehas-lean: usage: tehas-lean lean-roster --root <dir> --report <file>");
        return ExitCode::from(64);
    }
    let root = PathBuf::from(root);
    let Some(all) = targets(&root) else {
        eprintln!("lean-roster: cargo metadata failed in {}", root.display());
        return ExitCode::from(2);
    };
    ExitCode::from(lean::run_roster(&root, &all, std::path::Path::new(report)))
}
