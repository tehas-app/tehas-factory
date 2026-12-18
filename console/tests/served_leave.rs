//! The served preview belongs to the law that asked it: its entry in the
//! rig's process table, and the socket folder that entry holds, leave with
//! the world, on the passing path as on the panicking one, so a full run
//! ends with nothing under the temporary directory (#5480).

mod common;
#[path = "preview/mod.rs"]
mod preview;

use common::*;

/// A law's served preview, standing: the world and the address of the
/// folder its sockets are answered at.
fn stood(name: &str) -> (World, std::path::PathBuf) {
    let w = preview::served(name);
    let dir = preview::served_dir(&w).expect("the served preview stands");
    assert!(dir.exists(), "the folder stands while the world lives");
    (w, dir)
}

#[test]
fn the_served_preview_leaves_with_the_world() {
    let (w, dir) = stood("preview-leave");
    drop(w);
    assert!(!dir.exists(), "the served preview left with its world");
}

#[test]
fn a_failing_law_gives_back_its_served_preview() {
    // The address rides outside the panic: the world is made inside it, so
    // only the guard of the failing case can take the folder back.
    let held: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);
    let boom = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (_w, dir) = stood("preview-panic");
        *held.lock().unwrap() = Some(dir);
        panic!("the case fails on purpose");
    }));
    assert!(boom.is_err(), "the case panics on purpose");
    let dir = held
        .into_inner()
        .expect("the address reached the law")
        .expect("the law made a folder");
    assert!(!dir.exists(), "the folder left with the panicking world");
}
