//! The start list of the shipped programs: `scripts/start-list.py` reads
//! the constructions that can start a process outside the tests, the
//! xtask and the scripts outside the release, and names every file that
//! holds one against the pinned table `.tehas/start-list.toml`, which
//! carries one line of why each. A place that appears without its line,
//! and a line whose place starts nothing any more, both fail here. The
//! words of the check are the script's; this is the wire that makes the
//! suite say them.

#[test]
fn the_start_list_holds_every_place_that_can_start_a_process() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|console| console.parent())
        .expect("the workspace root stands above the core");
    let said = std::process::Command::new("python3")
        .args(["-I", "scripts/start-list.py"])
        .current_dir(root)
        .output()
        .expect("python3 runs the start list check");
    assert!(
        said.status.success(),
        "the start list says: {}",
        String::from_utf8_lossy(&said.stderr)
    );
}
