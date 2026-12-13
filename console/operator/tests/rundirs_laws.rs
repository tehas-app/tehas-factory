//! Laws for the bounds a run's own directories carry: the total of
//! `/out` and `/work` together, the depth and entry bounds a write may
//! build under them, and the sweep of stale run sets when the door
//! starts. The bounds are the cleaning's own (src/rundirs.rs): a write
//! may not build a tree the cleaning would refuse to take, and no run's
//! set may squat on the operator's disk past the end of its invocation.

use std::fs;
use std::path::Path;

use tehas_operator::{Files, Roots, RUN_TOTAL};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grants, RunPath};
use tehas_plugin_api::port::Fs;

/// Bytes well under both the per-file cap and the run's total, so a law
/// crosses the total with its last write only when the total binds.
const SMALL: usize = 1 << 20;

/// The run's `/out` alone: every other root answers `missing`.
fn out_only(op: &Path) -> Roots {
    let out = op.join("out");
    fs::create_dir_all(&out).expect("the run's out");
    Roots::new(out)
}

/// The run's `/out` and `/work`.
fn out_and_work(op: &Path) -> Roots {
    let out = op.join("out");
    let work = op.join("work");
    fs::create_dir_all(&out).expect("the run's out");
    fs::create_dir_all(&work).expect("the run's work");
    Roots {
        work: Some(work),
        ..Roots::new(out)
    }
}

fn port(roots: Roots) -> Files {
    Files::new(roots, Budget::new(&Grants::default()))
}

fn path(text: &str) -> RunPath {
    RunPath::parse(text).expect("a run path")
}

/// Writes `count` files of `SMALL` bytes under `root`, each inside
/// every bound but the total.
fn fill(files: &mut Files, root: &str, count: usize) {
    let data = vec![0u8; SMALL];
    for n in 0..count {
        let p = format!("{root}/f{n}");
        files
            .write(&path(&p), data.clone())
            .unwrap_or_else(|e| panic!("the fill hit {e:?} at {p}, before the total bound"));
    }
}

/// A write that would take the run's `/out` past its total is refused
/// the way a file over the per-file cap is refused; the bytes written
/// before it stand, and the run goes on: a later write that fits under
/// the total still works, and one bigger than what is left is refused
/// the same way.
#[test]
fn the_run_total_refuses_the_crossing_write_and_later_writes_that_fit() {
    let keep = tempfile::tempdir().expect("a place for the run");
    let mut files = port(out_only(keep.path()));
    // Fill to within three SMALLs of the total.
    let filled = RUN_TOTAL / SMALL - 3;
    fill(&mut files, "/out", filled);
    let left = RUN_TOTAL - filled * SMALL;
    let crossed = files.write(&path("/out/over"), vec![0u8; left + 1]);
    assert!(
        matches!(crossed, Err(Error::TooLarge(ref why)) if why.contains("total")),
        "the write that crosses the run's total was not refused: {crossed:?}"
    );
    // Earlier bytes stand: the run reads back what it wrote.
    assert_eq!(
        files
            .read(&path("/out/f0"))
            .expect("an earlier file stands")
            .len(),
        SMALL
    );
    // The run goes on: a write that fits under the total still works.
    let fits = vec![0u8; 1024];
    files
        .write(&path("/out/late-small"), fits.clone())
        .expect("a write that fits under the total goes through");
    assert_eq!(
        files
            .read(&path("/out/late-small"))
            .expect("the late file stands"),
        fits
    );
    // And one bigger than what is left is refused as the first was.
    let over = files.write(&path("/out/late-over"), vec![0u8; left - 1024 + 1]);
    assert!(
        matches!(over, Err(Error::TooLarge(ref why)) if why.contains("total")),
        "a late write over the total was not refused: {over:?}"
    );
}

/// The run's total is its two writable roots together: bytes written to
/// `/work` count against what is left for `/out` and back, and the
/// crossing write is refused under either root.
#[test]
fn the_run_total_counts_out_and_work_together() {
    let keep = tempfile::tempdir().expect("a place for the run");
    let mut files = port(out_and_work(keep.path()));
    // Fill `/out` to within two SMALLs of the total.
    fill(&mut files, "/out", RUN_TOTAL / SMALL - 2);
    // One SMALL of `/work` still fits.
    files
        .write(&path("/work/one"), vec![0u8; SMALL])
        .expect("a /work file inside the total goes through");
    // The next SMALL crosses the one total, from `/work`.
    let crossed = files.write(&path("/work/two"), vec![0u8; SMALL + 1]);
    assert!(
        matches!(crossed, Err(Error::TooLarge(ref why)) if why.contains("total")),
        "the crossing /work write was not refused: {crossed:?}"
    );
    // The same bytes under `/out` are refused too: one total, not one
    // per root.
    let at_out = files.write(&path("/out/at-out"), vec![0u8; SMALL + 1]);
    assert!(
        matches!(at_out, Err(Error::TooLarge(ref why)) if why.contains("total")),
        "a /out write over the shared total was not refused: {at_out:?}"
    );
}
