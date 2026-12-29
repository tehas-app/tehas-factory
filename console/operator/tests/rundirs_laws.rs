//! Laws for the bounds a run's own directories carry: the total of
//! `/out` and `/work` together, the depth and entry bounds a write may
//! build under them, and the sweep of stale run sets when the door
//! starts. The bounds are the cleaning's own (src/rundirs.rs): a write
//! may not build a tree the cleaning would refuse to take, and no run's
//! set may squat on the operator's disk past the end of its invocation.

use std::fs;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicU64;
use std::thread;
use std::time::{Duration, Instant};

use tehas_operator::rundirs::{sweep_stale_sets, RunDirs};
// made_dirs is the door's own name maker, driven here as the next ask
// of a plugin would reach it after the door's start sweep.
use tehas_operator::service::cred_of;
use tehas_operator::service::made_dirs;
use tehas_operator::{Files, Roots, RUN_TOTAL};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grants, RunPath};
use tehas_plugin_api::port::Fs;

/// The repository a law's plugin is of.
const REPO: &str = "https://code.example.org/acme/plugh";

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
                assert!(
                    why.contains("entries"),
                    "the refusal named no entry bound: {why}"
                );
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

/// The port's entry bound and the cleaning's bound are one number
/// judged on one basis: the fullest set a run may build through the
/// port is a set the cleaning takes. The cleaning counts every entry
/// of the set from the set's own directory, its top level included;
/// a write judged on what `/out` and `/work` hold alone could stand a
/// set past the number the walk admits, and such a set never comes
/// away: the walk reports it, the removal that follows finds the
/// directory not empty, and the set blocks its name under the runs
/// directory for good. The control cleans what it fills: the run is
/// driven to the entry refusal and the set that stands goes under the
/// cleaning of the run's end.
#[test]
fn a_run_written_to_the_entry_bound_still_cleans() {
    let keep = tempfile::tempdir().expect("a place for the operator's var");
    let set = RunDirs::fresh(keep.path(), "bound", 0, false).expect("a fresh set");
    let mut files = port(set.roots());
    // Chains of fifty-one entries each, the way the wide fill builds
    // them: one hundred ninety-five chains fill `/out` with nine
    // thousand nine hundred forty-five entries.
    for j in 0..195 {
        let chain: Vec<String> = (0..50).map(|p| format!("b{p}")).collect();
        let p = format!("/out/k{j}/{}", chain.join("/"));
        files
            .write(&path(&p), b"x".to_vec())
            .unwrap_or_else(|e| panic!("the fill hit {e:?} at chain {j}"));
    }
    // The write at the bound: fifty-four directories and the file,
    // fifty-five entries, taking the contents of `/out` and `/work` to
    // exactly the number the cleaning walks while the set itself, top
    // level included, stands past it. Either answer is honest only if
    // the set that stands afterwards goes under the cleaning: refused,
    // nothing of it stands; admitted, the walk must still take it.
    let fat: Vec<String> = (0..54).map(|p| format!("f{p}")).collect();
    match files.write(
        &path(&format!("/out/last/{}", fat.join("/"))),
        b"x".to_vec(),
    ) {
        Ok(()) => {}
        Err(Error::TooLarge(ref why)) if why.contains("entries") => {}
        Err(e) => panic!("the write at the bound answered {e:?}, not the entry bound"),
    }
    // The set the run leaves is the fullest a run may build, and the
    // cleaning takes it: nothing stands under the runs directory.
    let base = set.path().to_path_buf();
    drop(set);
    assert!(
        !base.exists(),
        "a set built to the entry bound stands under the operator's runs directory for good"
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

/// This process's uid, as the door reads a peer's: the login user the
/// door's program is told to admit.
fn login_uid() -> u32 {
    let (_ours, theirs) = UnixStream::pair().expect("a connection");
    cred_of(&theirs).expect("the kernel reads its peer").uid
}

/// The door's own program, started the way its command is started: the
/// listening socket handed on its standard input, the login user named
/// to it. The law waits until the door answers a connect, which is
/// past the sweep of the door's start.
fn start_door(keep: &Path) -> Child {
    let sock = keep.join("var/sock/op.sock");
    fs::create_dir_all(sock.parent().expect("a sock directory")).expect("the sock directory");
    let op = keep.join("var/op");
    fs::create_dir_all(&op).expect("the operator's directory");
    fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("the door's own 0700");
    let listener = UnixListener::bind(&sock).expect("the door's socket");
    let held = keep.join("process");
    tehas_core::testing::held_process(&held);
    let door = Command::new(env!("CARGO_BIN_EXE_tehas-operator"))
        .arg("service")
        .env("TEHAS_TEST_OPERATOR_PROCESS", &held)
        .stdin(Stdio::from(OwnedFd::from(
            listener.try_clone().expect("the law keeps its own end"),
        )))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env("TEHAS_OPERATOR_LOGIN_UID", login_uid().to_string())
        .spawn()
        .expect("the door's program starts");
    drop(listener);
    // A bound socket lets a connect in before the door ever accepts:
    // the law waits for the door's own answer to a call, which is only
    // possible once its serve loop runs, past the sweep of its start.
    let start = Instant::now();
    loop {
        if let Ok(mut asker) = UnixStream::connect(&sock) {
            let _ = asker.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = asker.write_all(b"these are no door frame at all");
            if tehas_operator::service::read_answer(&mut asker).is_ok() {
                break;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the door never answered on its socket"
        );
        thread::sleep(Duration::from_millis(100));
    }
    door
}

/// The pair the sweep belongs to: a stale `runs/<plugin>_<n>` set, the
/// door restarts, and the next ask of that plugin finds a free name.
/// The door's program sweeps when it starts, and the door's name
/// counter starts again at zero with it: with the stale names gone the
/// next run of the plugin is made at once, and the stale bytes are off
/// the operator's disk.
#[test]
fn the_door_start_sweeps_stale_sets_and_the_next_ask_finds_a_name() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let op = keep.path().join("var/op");
    let runs = op.join("runs");
    // The sets a killed door left: eight of them, as many names as the
    // run's name maker tries before it answers that none is free.
    for n in 0..8 {
        fs::create_dir_all(runs.join(format!("plugh_{n}/out"))).expect("a stale set");
        fs::write(runs.join(format!("plugh_{n}/out/left")), b"stale").expect("stale bytes");
    }
    let mut door = start_door(keep.path());
    // The door listens: its start is past the sweep, and the stale
    // sets are gone.
    let start = Instant::now();
    while fs::read_dir(&runs).is_ok_and(|d| d.count() > 0) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the door start swept nothing away: the stale sets stand"
        );
        thread::sleep(Duration::from_millis(100));
    }
    // The ask finds a free name: the new door names each run from
    // zero, and with the stale names gone the next run of the plugin
    // is made at once.
    let made = AtomicU64::new(0);
    let dirs = made_dirs(&made, &op, "plugh")
        .expect("the next ask of the plugin finds a free name after the door start");
    assert_eq!(
        dirs.path()
            .file_name()
            .expect("a set name")
            .to_str()
            .expect("a name"),
        "plugh_0",
        "the ask after a door start did not land on the next free name"
    );
    drop(dirs);
    let _ = door.kill();
    let _ = door.wait();
}

/// An operator that stopped between putting a removed plugin's files away and
/// deleting them left them aside. The next one deletes them at its start, and
/// nobody asks for it again.
#[test]
fn the_door_start_deletes_what_a_forget_left_aside() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let op = keep.path().join("var/op");
    fs::create_dir_all(&op).expect("the operator's directory");
    let kept = RunDirs::plugin_state(&op, "plugh", REPO).expect("the kept files' place");
    fs::create_dir(kept.join("deep")).expect("a tree");
    fs::write(kept.join("deep/kept.txt"), b"kept").expect("a file");
    let aside = op.join("forgotten");
    fs::create_dir(&aside).expect("the place aside");
    let aside = aside.join(kept.file_name().expect("its name"));
    fs::rename(&kept, &aside).expect("the first step was done");
    let other = RunDirs::plugin_state(&op, "other", REPO).expect("it opens");
    fs::write(other.join("kept.txt"), b"theirs").expect("a file");
    // It answers only once its start is past the sweep.
    let mut door = start_door(keep.path());
    let left = aside.exists();
    let _ = door.kill();
    let _ = door.wait();
    assert!(!left, "the start left it: {}", aside.display());
    assert_eq!(
        fs::read(other.join("kept.txt")).expect("it stands"),
        b"theirs"
    );
}

/// A set the sweep cannot take never stops the door from starting: the
/// door listens over it, the set stands where it is, and the sweep
/// says which one it could not take.
#[test]
fn a_set_the_sweep_cannot_take_never_stops_the_door_from_starting() {
    let keep = tempfile::tempdir().expect("the instance's place");
    let runs = keep.path().join("var/op/runs");
    fs::create_dir_all(runs.join("held_0/inside")).expect("the held set");
    fs::set_permissions(runs.join("held_0"), fs::Permissions::from_mode(0o000))
        .expect("the shut mode");
    let mut door = start_door(keep.path());
    // The door listened (start_door waited for it) over a set it could
    // not take, and that set stands.
    assert!(
        runs.join("held_0").exists(),
        "the door start removed a set by force"
    );
    let _ = door.kill();
    let out = door.wait_with_output().expect("the door ended");
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(
        why.contains("held_0"),
        "the sweep did not report the set it could not take: {why}"
    );
    fs::set_permissions(runs.join("held_0"), fs::Permissions::from_mode(0o700))
        .expect("open the held set");
}
