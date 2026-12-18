//! An issue that links what the cycle is not given.

mod work;

use std::fs;
use std::path::{Path, PathBuf};
use tehas_core::home::Home;
use work::{git_out, has, lacks, World, A};

fn world(name: &str) -> World {
    World::new(&format!("files-{name}"))
}

fn there(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// The error lines of the run logs of #7.
fn gapline(w: &World) -> String {
    let Ok(d) = fs::read_dir(w.home.join("logs")) else {
        return String::new();
    };
    let mut files: Vec<PathBuf> = d
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            n.starts_with("work-7-") && n.ends_with(".jsonl.err")
        })
        .collect();
    files.sort();
    let all: String = files
        .iter()
        .map(|p| fs::read_to_string(p).unwrap_or_default())
        .collect();
    all.trim_end_matches('\n').to_string()
}

/// The manifests kept for #7 under the cycles' state, any suffix.
fn kept_manifests(w: &World) -> usize {
    fn walk(dir: &Path, n: &mut usize) {
        let Ok(d) = fs::read_dir(dir) else { return };
        for e in d.flatten() {
            let p = e.path();
            if e.file_name()
                .to_string_lossy()
                .starts_with("7.manifest.json")
            {
                *n += 1;
            }
            if p.is_dir() && !p.is_symlink() {
                walk(&p, n);
            }
        }
    }
    let mut n = 0;
    walk(&Home::new(&w.home).cycles_dir(), &mut n);
    n
}

fn docker_runs(w: &World) -> usize {
    fs::read_dir(w.path("calls"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
                .count()
        })
        .unwrap_or(0)
}

// --- An issue that links what the cycle is not given -------------------------

#[test]
fn an_issue_never_dispatched_has_no_record_so_nothing_is_said_nothing_is_written_and_the_run_says_it_is_its_own_approval(
) {
    let w = world("never-dispatched");
    w.images_off();
    w.issue_is(&format!("![shot]({A}/1111)"), "OWNER", "");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    lacks(&r.out, "gives a cycle none");
    has(
        &r.out,
        "tehas work: no approval is recorded on this host for #7; a run by hand is its own approval",
    );
    assert_eq!(gapline(&w), "");
    assert_eq!(kept_manifests(&w), 0);
    assert_eq!(w.calls("curl"), "");
    // Nothing was said: the site holds no write of the start.
    assert!(w.writes().is_empty(), "the start wrote: {:?}", w.writes());
}

#[test]
fn an_approval_the_store_cannot_read_starts_no_cycle_exit_4_nothing_kept_and_the_issue_is_told() {
    let w = world("store-busy");
    w.images_off();
    let l = format!("{A}/1111");
    let body = format!("![shot]({l})");
    w.record_is("alice", &body, &[&l]);
    w.store_answers(
        "approval-view",
        1,
        "store: busy #7: the database is locked",
        0,
    );
    w.issue_is(&body, "NONE", "");
    // The refusal is said to the issue as a note the site took.
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    lacks(&r.out, "gives a cycle none");
    has(
        &r.out,
        "tehas work: the approval of this issue could not be read, not starting a cycle",
    );
    has(
        &w.notes(),
        "Tehas started no cycle: the approval of this issue could not be read.",
    );
    assert_eq!(docker_runs(&w), 0);
    assert_eq!(gapline(&w), "");
    assert_eq!(kept_manifests(&w), 0);
}

#[test]
fn a_cycle_the_push_check_stopped_leaves_no_copy_of_the_index_beside_its_workspace() {
    let w = world("push-stopped");
    w.images_on(&[]);
    w.issue_is("Words only.", "", "");
    // The start writes to the site, as on a served host.
    w.writes_to_site();
    let _ = fs::remove_dir_all(&w.hostindex);
    fs::create_dir_all(&w.hostindex).unwrap();
    fs::write(w.hostindex.join("widget.db"), "index\n").unwrap();
    w.env("PUSH_RC", "1");
    let r = w.work7();
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "cannot push to origin");
    assert!(there(&w.ws));
    assert!(!there(&w.state));
}

// --- pi-rukas's own state in the clone ---------------------------------------

#[test]
fn the_clone_keeps_pi_rukass_state_files_out_of_git_so_the_product_needs_no_gitignore_lines() {
    let w = world("exclude");
    w.images_off();
    w.issue_is("a plain issue", "NONE", "");
    w.work7();
    let exclude = fs::read_to_string(w.ws.join(".git/info/exclude")).unwrap();
    let want = [
        "/.pi/work-state/",
        "/.pi/permissions.json",
        "/.pi/decisions.json",
    ];
    assert_eq!(exclude.lines().filter(|l| want.contains(l)).count(), 3);
    fs::create_dir_all(w.ws.join(".pi/work-state")).unwrap();
    for f in [
        ".pi/work-state/7.json",
        ".pi/permissions.json",
        ".pi/decisions.json",
    ] {
        fs::write(w.ws.join(f), "").unwrap();
    }
    assert_eq!(git_out(&w.ws, &["status", "--porcelain"]), "");
}
