//! `tehas phase lift <issue>`: the person's lift of a gate hold
//! (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2). A gate
//! holds a cycle start for want of an answer from the plugin operator; the
//! held issue stands in the kept book beside the gate code until the
//! operator answers again or a person lifts the hold. The lift takes the
//! issue out of that book and touches nothing else: it asks no question of
//! the door — the door's socket is never opened, so a lift works with the
//! operator down or not — and it moves no other file of the home.

use std::env;
use std::path::{Path, PathBuf};

use tehas_core::plugin::gate;

pub fn main(given: &[String]) -> u8 {
    match given {
        [sub, issue] if sub == "lift" => {
            let Ok(issue) = issue.parse::<u64>() else {
                return usage();
            };
            if issue == 0 {
                return usage();
            }
            let Some(here) = home() else {
                eprintln!("tehas phase: neither TEHAS_HOME nor HOME is set");
                return 64;
            };
            lift(&here, issue)
        }
        _ => usage(),
    }
}

/// Mark the issue's entry in the kept book lifted: the entry stands, but
/// it names no hold, and the next poll lets the start by with the door
/// never asked, so the lift works with the operator down or not. The lift
/// is spent once it has carried its start, and a later no-answer may book
/// the issue again. Nothing stands to lift: nothing moves, and the command
/// says so.
fn lift(home: &Path, issue: u64) -> u8 {
    let (_held, mut entries) = gate::read_book_file(home);
    if !gate::lift(&mut entries, issue) {
        tehas_core::outln!("nothing holds #{issue}");
        return 0;
    }
    if gate::write_book(home, &entries).is_err() {
        eprintln!("tehas phase: the kept book could not be written");
        return 1;
    }
    tehas_core::outln!("#{issue} is no longer held");
    0
}

fn usage() -> u8 {
    eprintln!("usage: tehas phase lift <issue>");
    64
}

fn home() -> Option<PathBuf> {
    let from = |name: &str| match env::var_os(name) {
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => None,
    };
    from("TEHAS_HOME").or_else(|| from("HOME"))
}
