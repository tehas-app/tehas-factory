//! The memory a compile frees goes back to the system when the host opens
//! its component (tehas-app/tehas-factory#5897). One law, alone in its
//! binary: it reads the memory of its own process, which no other law may
//! move meanwhile. The figure on the pinned component is held by
//! `child_bin_laws.rs`.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

pub mod common;
mod own_memory;

use common::{component, runtime, temp, test_config, Kind};

/// Freed memory the allocator kept is gone after the open. The fixture's
/// own compile is small, so the law frees 64 MB itself before it, under one
/// piece that stays: by itself glibc gives back only what lies above the
/// last piece.
#[test]
fn opening_the_component_gives_freed_memory_back() {
    let dir = temp();
    let file = dir.join("adapter.wasm");
    std::fs::write(&file, component(Kind::Loop)).expect("the component goes");
    let cfg = test_config("ab12cd34", &dir, file);
    let mut pieces: Vec<Vec<u8>> = (0..8192).map(|_| vec![1u8; 8192]).collect();
    let last = pieces.pop();
    drop(pieces);
    let kept = own_memory::mb(std::process::id());
    assert!(kept >= 60, "the allocator kept {kept} MB, the law needs 60");
    let rt = runtime(&cfg);
    let left = own_memory::mb(std::process::id());
    assert_eq!(rt.held(), None);
    assert!(
        left < 40,
        "{left} MB are left of the {kept} MB before the open"
    );
    drop(last);
}
