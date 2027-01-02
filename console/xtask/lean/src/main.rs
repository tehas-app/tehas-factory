//! tehas-lean: the test commands of `.pi/work.json`, behind the scripts in
//! scripts/ that exec it: src/lean.rs says what each does.
//!
//! Usage:
//!   tehas-lean lean-test --root <dir> <file>
//!   tehas-lean lean-roster --root <dir> --report <file> [--limit <seconds>]
//!         [--at-once <programs>] [--base <branch>]
//!   tehas-lean lean-format <file>
//!
//! Cargo runs each test program of a roster as `tehas-lean run-program`.
//!
//! Exit: what the command says; 2 nothing could run; 64 a command or an argument it does not know.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tehas_lean::lean::Limits;
use tehas_lean::{
    choose, files, lean, program,
    workspace::{fetched, targets},
};

fn main() -> ExitCode {
    // Cargo gives the program's path, taken as bytes.
    let os: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if os.first().is_some_and(|a| a == program::COMMAND) {
        return ExitCode::from(program::hand_over(&os[1..]));
    }
    if os.first().is_some_and(|a| a == program::WATCH) {
        return ExitCode::from(program::watch(&os[1..]));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lean-test") => lean_test(&args[1..]),
        Some("lean-roster") => lean_roster(&args[1..]),
        Some("lean-format") => lean_format(&args[1..]),
        _ => {
            eprintln!("tehas-lean: usage: tehas-lean lean-test --root <dir> <file>");
            eprintln!(
                "       tehas-lean lean-roster --root <dir> --report <file> [--limit <seconds>] [--base <branch>]"
            );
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
    if let Some(why) = files::raise() {
        eprintln!("lean-test: {why}");
    }
    let root = PathBuf::from(root);
    let Some(all) = targets(&root) else {
        eprintln!("lean-test: cargo metadata failed in {}", root.display());
        return ExitCode::from(1);
    };
    // Lean's probe too: it asks whether tests can run here at all.
    if !fetched(&root) {
        // Not the file's name: lean reads a status but 0 that names it as a red
        // test, and any other as unclear.
        eprintln!("lean-test: could not run: cargo fetch failed");
        return ExitCode::from(2);
    }
    let _held = match lean::hold(&root) {
        Ok(held) => held,
        Err(e) => {
            eprintln!("lean-test: could not run: {e}");
            return ExitCode::from(2);
        }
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
    ExitCode::from(lean::run_format(Path::new(file)))
}

fn lean_roster(args: &[String]) -> ExitCode {
    const USAGE: &str = "tehas-lean: usage: tehas-lean lean-roster --root <dir> --report <file> \
                         [--limit <seconds>] [--at-once <programs>] [--base <branch>]";
    let mut limits = Limits::default();
    let mut base = None;
    let (args, more) = args.split_at(args.len().min(4));
    let known = more.chunks(2).all(|pair| match pair {
        [flag, n] if flag == "--limit" => n.parse().map(|n| limits.seconds = n).is_ok(),
        [flag, n] if flag == "--at-once" => n
            .parse::<std::num::NonZeroUsize>()
            .map(|n| limits.at_once = Some(n.get()))
            .is_ok(),
        [flag, branch] if flag == "--base" => {
            base = Some(branch.as_str());
            true
        }
        _ => false,
    });
    let ([f1, root, f2, report], true) = (args, known) else {
        eprintln!("{USAGE}");
        return ExitCode::from(64);
    };
    if f1 != "--root" || f2 != "--report" {
        eprintln!("{USAGE}");
        return ExitCode::from(64);
    }
    if let Some(why) = files::raise() {
        eprintln!("lean-roster: {why}");
    }
    let root = PathBuf::from(root);
    let Some(all) = targets(&root) else {
        eprintln!("lean-roster: cargo metadata failed in {}", root.display());
        return ExitCode::from(2);
    };
    // No report of a run before: without one lean reads that nothing ran.
    let _ = std::fs::remove_file(report);
    if !fetched(&root) {
        eprintln!("lean-roster: could not run: cargo fetch failed");
        return ExitCode::from(2);
    }
    let _held = match lean::hold(&root) {
        Ok(held) => held,
        Err(e) => {
            eprintln!("lean-roster: could not run: {e}");
            return ExitCode::from(2);
        }
    };
    let asked = match choose::roster(&root, &all, base) {
        Ok(asked) => asked,
        Err(why) => {
            eprintln!("lean-roster: refused: {why}");
            return ExitCode::from(2);
        }
    };
    ExitCode::from(lean::run_roster(
        &root,
        &all,
        &asked,
        Path::new(report),
        limits,
    ))
}
