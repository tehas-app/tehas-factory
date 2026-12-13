//! Laws for the bounds a run's own directories carry: the total of
//! `/out` and `/work` together, the depth and entry bounds a write may
//! build under them, and the sweep of stale run sets when the door
//! starts. The bounds are the cleaning's own (src/rundirs.rs): a write
//! may not build a tree the cleaning would refuse to take, and no run's
//! set may squat on the operator's disk past the end of its invocation.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tehas_operator::rundirs::sweep_stale_sets;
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

/// A `/out` or `/work` write may not build a tree deeper than the
/// cleaning walks, nor one that would take the set past the cleaning's
/// entry bound: past either the cleaning refuses, the set stands under
/// the operator's runs directory for good, so the write is refused
/// before anything is created. The bounds are the cleaning's own, not
/// looser numbers of the port's.
#[test]
fn a_write_builds_no_tree_the_cleaning_cannot_walk() {
    let keep = tempfile::tempdir().expect("a place for the run");
    let mut files = port(out_only(keep.path()));
    // The deepest allowed chain is CLEAN_DEPTH_MAX parts below `/out`:
    // one part more is refused before anything is made.
    let deep: Vec<String> = (0..tehas_operator::rundirs::CLEAN_DEPTH_MAX + 1)
        .map(|i| format!("d{i}"))
        .collect();
    let deep_path = format!("/out/{}", deep.join("/"));
    let refused = files.write(&path(&deep_path), b"deep".to_vec());
    assert!(
        matches!(refused, Err(Error::TooLarge(_))),
        "a write deeper than the cleaning walks was not refused: {refused:?}"
    );
    assert!(
        !keep.path().join("out").join(&deep[0]).exists(),
        "the refused deep write made a directory anyway"
    );
    // A chain as deep as the cleaning walks still writes.
    let ok: Vec<String> = (0..tehas_operator::rundirs::CLEAN_DEPTH_MAX)
        .map(|i| format!("o{i}"))
        .collect();
    files
        .write(&path(&format!("/out/{}", ok.join("/"))), b"ok".to_vec())
        .expect("a write as deep as the cleaning walks goes through");
    // The entry bound: each write below is a chain of fifty directories
    // and a file, fifty-one entries. The write that would take the set
    // past the number of entries the cleaning can walk is refused, and
    // none of it stands behind.
    let mut built = 0usize;
    let mut refusal = None;
    for j in 0..400 {
        let chain: Vec<String> = (0..50).map(|p| format!("p{p}")).collect();
        let p = format!("/out/c{j}/{}", chain.join("/"));
        match files.write(&path(&p), b"x".to_vec()) {
            Ok(()) => built += 1,
            Err(Error::TooLarge(why)) => {
                assert!(why.contains("entries"), "the refusal named no entry bound: {why}");
                refusal = Some(j);
                break;
            }
            Err(e) => panic!("the wide fill hit {e:?} at chain {j}, not an entry refusal"),
        }
    }
    let refused_at = refusal.expect("no write was ever refused by the entry bound");
    // The bound is the cleaner's own and no looser number: a hundred
    // chains of fifty-one entries are inside it, and the set that
    // stands does not pass it.
    assert!(
        built > 100,
        "the entry bound refused too early, after {built} chains"
    );
    assert!(
        built * 51 <= tehas_operator::rundirs::CLEAN_ENTRIES_MAX,
        "the set stands past the entry bound the cleaning walks: {built} chains"
    );
    assert!(
        !keep
            .path()
            .join("out")
            .join(format!("c{refused_at}"))
            .exists(),
        "the refused wide write made a directory anyway"
    );
}

/// The sweep of runs/ at the door's start takes the sets a killed or
/// crashed run left standing, the way the drop of a run takes its own.
/// A set the sweep cannot take is reported as the cleaning reports and
/// stands: it never stops the sweep, and a runs directory not there is
/// no news at all.
#[test]
fn the_sweep_takes_stale_sets_and_reports_what_it_cannot_take() {
    let keep = tempfile::tempdir().expect("a place for the operator's var");
    let runs = keep.path().join("runs");
    fs::create_dir_all(runs.join("stale_0/out")).expect("a stale set with bytes");
    fs::write(runs.join("stale_0/out/data"), vec![0u8; 1234]).expect("stale bytes");
    fs::create_dir_all(runs.join("stale_1/work")).expect("another stale set");
    // A set the sweep cannot take: its own directory refuses the
    // opening, so it stands and is reported.
    let held = runs.join("held_0");
    fs::create_dir_all(held.join("inside")).expect("the held set");
    fs::set_permissions(&held, fs::Permissions::from_mode(0o000)).expect("the shut mode");
    let mut reports = Vec::new();
    let swept = sweep_stale_sets(&runs, &mut |why| reports.push(why));
    fs::set_permissions(&held, fs::Permissions::from_mode(0o700)).expect("open the held set");
    assert_eq!(swept, 2, "the sweep did not take the two stale sets");
    assert!(
        !runs.join("stale_0").exists(),
        "a stale set still squats on the operator's disk"
    );
    assert!(
        !runs.join("stale_1").exists(),
        "a stale set still squats on the operator's disk"
    );
    assert!(
        runs.join("held_0").exists(),
        "the sweep took a set it could not open"
    );
    assert!(
        reports.iter().any(|r| r.contains("held_0")),
        "the sweep did not report the set it could not take: {reports:?}"
    );
    // A runs directory not there holds no set: nothing taken, nothing
    // said, and the door starts.
    let mut quiet = Vec::new();
    assert_eq!(
        sweep_stale_sets(&keep.path().join("no-runs"), &mut |why| quiet.push(why)),
        0,
        "a runs directory not there is no set"
    );
    assert!(
        quiet.is_empty(),
        "a runs directory not there was reported: {quiet:?}"
    );
}
