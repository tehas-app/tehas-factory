//! An issue that links what the cycle is not given.

mod work;

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::home::Home;
use tehas_ports::fake::{BlueprintsOp, Op};
use work::{git_out, has, lacks, World, A, F, GIF, PNG, WANT};

fn world(name: &str) -> World {
    World::new(&format!("files-{name}"))
}

fn there(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// jq `flag` `filter` of the manifest the host keeps, or what jq says.
fn kept(w: &World, flag: &str, filter: &str) -> String {
    let mut c = Command::new("jq");
    let out = c.args([flag, filter]).arg(&w.kept).output().unwrap();
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    s.trim_end_matches('\n').to_string()
}

/// The issue and its approval: one image at `A/1111`.
fn one_image(w: &World) {
    let l = format!("{A}/1111");
    let body = format!("![shot]({l})");
    w.issue_is(&body, "NONE", "");
    w.record_is("alice", &body, &[&l]);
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

const NONE_GIVEN: &str = "tehas work: the approval record of issue 7 (approved 2026-10-14T00:00:00Z by alice) lists 2 attachments and this instance gives a cycle none";

#[test]
fn with_nothing_given_the_links_of_the_approval_record_are_said_and_kept_and_only_the_issues_text_is_asked_for(
) {
    let w = world("nothing-given");
    w.stub_curl();
    w.images_off();
    let (l1, l2) = (format!("{A}/1111"), format!("{F}/31/spec.md"));
    let body = format!("![shot]({l1}) [spec.md]({l2})");
    w.record_is("alice", &body, &[&l1, &l2]);
    w.issue_is(&body, "NONE", "");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    let asked: Vec<Op> = w.site_asked().iter().map(|c| c.op).collect();
    assert_eq!(asked, [Op::Blueprints(BlueprintsOp::Blueprint)]);
    assert_eq!(w.calls("curl"), "");
    assert!(!there(&w.imgs));
    let mounts = w.mounts_off().lines().map(String::from).collect();
    assert_eq!(sorted(w.after("-v")), sorted(mounts));
    let given = w
        .after("-e")
        .iter()
        .map(|e| e.split('=').next().unwrap().to_string())
        .collect();
    assert_eq!(
        sorted(given),
        sorted(WANT.lines().map(String::from).collect())
    );
    has(&r.out, NONE_GIVEN);
    assert_eq!(gapline(&w), format!("{NONE_GIVEN} (TEHAS_WORK_IMAGES=0): no directory is mounted and PI_ENSEMBLE_EXTRA_IMAGE_DIRS is not set"));
    assert_eq!(
        kept(&w, "-c", "{images, approval}"),
        r#"{"images":[],"approval":{"at":"2026-10-14T00:00:00Z","by":"alice","how":"approved"}}"#
    );
    assert_eq!(
        kept(&w, "-c", "[.leftOut[] | [.link, .source]]"),
        format!("[[\"{l1}\",\"body\"],[\"{l2}\",\"body\"]]")
    );
    has(
        &kept(&w, "-r", ".leftOut[0].reason"),
        "no images (TEHAS_WORK_IMAGES=0)",
    );
    assert_eq!(kept(&w, "-r", ".linksUnavailable"), "This instance gives a cycle none (TEHAS_WORK_IMAGES=0): no directory is mounted and PI_ENSEMBLE_EXTRA_IMAGE_DIRS is not set.");
    assert_eq!(kept_manifests(&w), 1);
}

#[test]
fn one_link_is_said_as_one_attachment() {
    let w = world("one-link");
    w.images_off();
    one_image(&w);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "lists 1 attachment and this instance gives a cycle none",
    );
    assert_eq!(kept(&w, "-c", ".leftOut | length"), "1");
}

#[test]
fn an_approval_that_links_nothing_says_nothing_and_keeps_no_manifest_with_the_images_off() {
    let w = world("no-links");
    w.images_off();
    w.record_is("alice", "Plain words.", &[]);
    w.issue_is("Plain words.", "NONE", "");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    lacks(&r.out, "gives a cycle none");
    assert_eq!(gapline(&w), "");
    assert_eq!(kept_manifests(&w), 0);
}

#[test]
fn what_the_body_gained_since_the_approval_is_not_counted_as_attachments_the_start_stops_and_nothing_is_said_about_a_cycle_given_none(
) {
    let w = world("body-gained");
    w.stub_curl();
    w.images_off();
    let l = format!("{A}/1111");
    w.record_is("alice", &format!("![shot]({l})"), &[&l]);
    w.issue_is(
        &format!("![shot]({l}) ![added since]({A}/2222)"),
        "NONE",
        "",
    );
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    let why = "the issue's text is not the text that was approved: it changed after the approval";
    has(&r.out, why);
    assert_eq!(docker_runs(&w), 0);
    assert_eq!(gapline(&w), "");
    assert_eq!(kept_manifests(&w), 0);
    // The issue is told why, and the link it gained is neither asked for nor said.
    has(&w.notes(), why);
    lacks(&format!("{:?}{:?}", w.site_asked(), w.writes()), "2222");
    assert_eq!(w.site_calls(Op::Blueprints(BlueprintsOp::Fetch)), 0);
    assert_eq!(w.calls("curl"), "");
}

#[test]
fn a_manifest_path_that_is_a_link_is_not_written_through_and_the_cycle_starts() {
    let w = world("manifest-link");
    w.images_off();
    one_image(&w);
    fs::create_dir_all(w.kept.parent().unwrap()).unwrap();
    let elsewhere = w.path("elsewhere");
    let held = r#"{"images": [], "leftOut": []}"#;
    fs::write(&elsewhere, held).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &w.kept).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    lacks(&r.out, "gives a cycle none");
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), held);
    let mut new = w.kept.clone().into_os_string();
    new.push(".new");
    assert!(!there(Path::new(&new)));
}

#[test]
fn a_manifest_kept_for_the_issue_that_is_not_json_says_so_once_and_the_cycle_starts() {
    let w = world("manifest-bad");
    w.images_off();
    one_image(&w);
    fs::create_dir_all(w.kept.parent().unwrap()).unwrap();
    fs::write(&w.kept, "{images\n").unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    lacks(&r.out, "gives a cycle none");
    has(
        &r.out,
        "the approval record of issue 7, or the manifest kept for it, could not be read",
    );
    assert_eq!(gapline(&w), "tehas work: the approval record of issue 7, or the manifest kept for it, could not be read (attach: left-out exited 1): nothing is said about what this cycle was not given");
    assert_eq!(kept_manifests(&w), 1);
}

#[test]
fn the_manifest_of_a_cycle_given_nothing_does_not_hold_a_later_cycle_that_is_given_the_image() {
    let w = world("gap-then-image");
    w.images_off();
    one_image(&w);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    let gap = fs::read(&w.kept).unwrap();
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    one_image(&w);
    fs::write(&w.kept, &gap).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest(".images | map(.link)"),
        format!("[\"{A}/1111\"]")
    );
}

#[test]
fn the_manifest_of_a_cycle_given_nothing_keeps_what_an_earlier_cycle_of_the_same_approval_recorded()
{
    let w = world("gap-keeps");
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    one_image(&w);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    let give1 = fs::read(&w.kept).unwrap();
    w.images_off();
    fs::create_dir_all(w.kept.parent().unwrap()).unwrap();
    fs::write(&w.kept, &give1).unwrap();
    one_image(&w);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "lists 1 attachment and this instance gives a cycle none",
    );
    assert_eq!(
        kept(&w, "-c", "[.images[] | [.file, .link, .sha256]]"),
        format!(
            "[[\"image-1.png\",\"{A}/1111\",\"{:x}\"]]",
            Sha256::digest(PNG)
        )
    );
    assert_eq!(
        kept(&w, "-c", "[.leftOut[].link]"),
        format!("[\"{A}/1111\"]")
    );
    let gap = fs::read(&w.kept).unwrap();
    // The bytes an earlier cycle fetched are still held against this approval:
    // a cycle given the image again is stopped when the link serves other bytes.
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), GIF);
    one_image(&w);
    w.writes_to_site();
    fs::write(&w.kept, &gap).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    let why = format!("{A}/1111 gave other bytes than when this approval was first fetched");
    has(&r.out, &why);
    has(&w.notes(), &why);
    assert_eq!(docker_runs(&w), 0);
    assert_eq!(fs::read(&w.kept).unwrap(), gap);
}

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
    // Nor its clone: nothing of a start that is refused stays.
    assert!(!there(&w.ws));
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
