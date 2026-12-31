//! What a cycle puts on an issue can be read by everybody who can read the repository. A
//! whole start, a refresh that conflicts and a cycle that parks, each with each setting
//! holding a made-up secret that its rule takes, a path too: nothing that they post has it.

mod secret_settings;
mod work;

use secret_settings::{over_all, SECRET};
use serde_json::json;
use std::fs;
use tehas_core::home::Home;
use tehas_ports::State as Is;
use work::{body_sha256, epoch, git_out, World};

/// #7 on the site, running, with `line` in instance.env.
fn world(label: &str, line: &str) -> World {
    let w = World::new(label);
    w.caps_continue();
    w.issue_is("Words.", "", "");
    w.writes_to_site();
    w.marked(&[Is::Running]);
    fs::create_dir_all(Home::new(&w.home).cycles_dir()).unwrap();
    w.minimal(&[line]);
    // The supervisor has the loaded settings in its environment, as bin/tehasbot starts it.
    if let Some((name, value)) = line.split_once('=') {
        w.env(name, value);
    }
    w
}

/// Everything that `tehasbot cycle` of #7 posts.
fn posted(w: &World) -> String {
    w.cycle7();
    format!("{}\n{:?}", w.notes(), w.site_wrote())
}

fn start(label: &str, line: &str) -> String {
    let w = world(label, line);
    w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
    posted(&w)
}

/// A cycle whose runner stops at a cap: it parks, and the issue is asked.
fn park(label: &str, line: &str) -> String {
    let w = world(label, line);
    w.container("progress cycle; says failed max-rounds; exit 10");
    w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
    posted(&w)
}

/// A refresh of pull request 50, which conflicts with a main that moved on.
fn refresh(label: &str, line: &str) -> String {
    let w = world(label, line);
    w.ended(7, "alice", "approved", &["--status", "handoff"]);
    git_out(&w.upstream, &["checkout", "-q", "-b", "feature/x"]);
    w.commit_upstream("the pull request", Some(("x.txt", "a line of its own")));
    let head = git_out(&w.upstream, &["rev-parse", "HEAD"]);
    git_out(&w.upstream, &["checkout", "-q", "main"]);
    w.commit_upstream("main moves", Some(("x.txt", "main moved on")));
    w.fetched();
    w.refreshing_50("feature/x");
    let input = w.path("refresh-input.json");
    let of = json!({"pr": 50, "head_sha": head, "branch": "main"});
    fs::write(&input, json!({"links": [], "refresh_of": of}).to_string()).unwrap();
    let (sum, input) = (body_sha256("Words."), input.to_string_lossy().into_owned());
    let more = ["--body-sha", &sum, "--input-file", &input];
    let of = ["--refresh-pr", "50", "--refresh-head", &head];
    let at = epoch("2026-10-02T00:00:00Z");
    w.approve(7, "alice", "refresh", at, &[more, of].concat());
    posted(&w)
}

#[test]
fn a_cycle_posts_no_secret_that_a_rule_takes() {
    over_all("a_cycle_posts_no_secret_that_a_rule_takes", start);
}

#[test]
fn a_park_posts_no_secret_that_a_rule_takes() {
    over_all("a_park_posts_no_secret_that_a_rule_takes", park);
}

#[test]
fn a_refresh_posts_no_secret_that_a_rule_takes() {
    over_all("a_refresh_posts_no_secret_that_a_rule_takes", refresh);
}

/// The start whose scratch cannot be made is told on the issue, by the name of its setting:
/// the law above looks at real words, and not at an empty page.
#[test]
fn a_start_with_no_scratch_names_its_setting_on_the_issue() {
    let line = format!("TEHAS_SCRATCH_DIR=/services/T0A/{SECRET}");
    let said = start("ssc-one", &line);
    let wants = "below `TEHAS_SCRATCH_DIR` could not be";
    assert!(said.contains(wants), "{said}");
    assert!(!said.contains(SECRET), "{said}");
}

/// The two other laws come to the end that they are for.
#[test]
fn a_park_and_a_refresh_are_told_on_the_issue() {
    let said = park("ssc-park", "");
    assert!(said.contains("Tehas cycle stopped"), "{said}");
    let said = refresh("ssc-refresh", "");
    assert!(said.contains("x.txt"), "{said}");
}
