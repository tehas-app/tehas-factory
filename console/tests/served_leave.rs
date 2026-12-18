//! The socket folders of the served runs belong to the world: they leave
//! with it, on the passing path as on the panicking one, so a full run
//! ends with nothing under the temporary directory (#5480).

mod common;

use common::*;
use std::path::PathBuf;

/// A law's pair of folders: the served hosts one world stands under its
/// runs, and their addresses while the world lives.
fn served_under(world: &World) -> Vec<PathBuf> {
    world.sites_from_fixtures();
    let _run = world.tehas("status", &[]);
    let dirs = world.served_dirs();
    assert!(!dirs.is_empty(), "the served case stands a folder");
    assert!(
        dirs.iter().all(|d| d.exists()),
        "the folder stands while the world lives"
    );
    dirs
}

#[test]
fn the_served_folders_leave_with_the_world() {
    let world = World::new("served-leave");
    let dirs = served_under(&world);
    drop(world);
    assert!(
        dirs.iter().all(|d| !d.exists()),
        "the world took its served folders on the way out"
    );
}

#[test]
fn a_failing_case_still_takes_its_served_folders() {
    // The addresses ride outside the panic: the world is made inside it,
    // so its guard runs on the way out of the failing case alone.
    let held: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    let boom = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let world = World::new("served-panic");
        let dirs = served_under(&world);
        *held.lock().unwrap() = dirs;
        panic!("the case fails on purpose");
    }));
    assert!(boom.is_err(), "the case panics on purpose");
    let dirs = held.into_inner().expect("the addresses reached the law");
    assert!(
        dirs.iter().all(|d| !d.exists()),
        "the folders left with the panicking world"
    );
}
