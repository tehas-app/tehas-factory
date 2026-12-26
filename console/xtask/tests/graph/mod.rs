//! A commit of a checkout that seems to have another parent than it was made
//! with: what is left behind in a `.git` can say so in three ways.

use std::fs;
use std::path::Path;
use std::process::Command;
use tehas_core::testing::GIT_BIN;

pub const WAYS: [&str; 3] = ["a replaced object", "a graft", "the commit graph"];

/// Makes `child` seem to have `parent` for its one parent, `by` one of WAYS.
pub fn other_parent(checkout: &Path, by: &str, child: &str, parent: &str) {
    let git = |args: &[&str]| {
        let out = Command::new(GIT_BIN)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "commitGraph.generationVersion=1"])
            .args(args)
            .current_dir(checkout)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    let dir = checkout.join(".git");
    match by {
        "a replaced object" => git(&["replace", "--graft", child, parent]),
        "a graft" => {
            fs::create_dir_all(dir.join("info")).unwrap();
            fs::write(dir.join("info/grafts"), format!("{child} {parent}\n")).unwrap();
        }
        _ => {
            git(&["commit-graph", "write", "--reachable"]);
            let file = dir.join("objects/info/commit-graph");
            let graph = rewritten(fs::read(&file).unwrap(), child, parent);
            fs::remove_file(&file).unwrap();
            fs::write(&file, graph).unwrap();
        }
    }
}

/// The commit graph with `parent` in the place of the parents of `child`, and
/// no generation number for any commit, so git walks by the parents alone.
/// The form is git's own (gitformat-commit-graph): a header of 8 bytes, a table
/// of chunks, the sorted ids, and for each commit its tree, the places of two
/// parents and its generation and date.
fn rewritten(mut graph: Vec<u8>, child: &str, parent: &str) -> Vec<u8> {
    const NO_PARENT: u32 = 0x7000_0000;
    let chunk = |graph: &[u8], name: &[u8]| -> (usize, usize) {
        let row = (0..usize::from(graph[6]))
            .map(|n| 8 + 12 * n)
            .find(|at| &graph[*at..at + 4] == name)
            .unwrap();
        let place = |at: usize| u64::from_be_bytes(graph[at..at + 8].try_into().unwrap());
        (place(row + 4) as usize, place(row + 16) as usize)
    };
    let (ids, end) = chunk(&graph, b"OIDL");
    let (data, _) = chunk(&graph, b"CDAT");
    let commits: Vec<String> = graph[ids..end]
        .chunks(20)
        .map(|id| id.iter().map(|b| format!("{b:02x}")).collect())
        .collect();
    let place = |id: &str| commits.iter().position(|c| c == id).unwrap();
    for n in 0..commits.len() {
        // The upper 30 bits of the last 8 bytes; the lower 34 are the date.
        let at = data + 36 * n + 28;
        graph[at..at + 3].fill(0);
        graph[at + 3] &= 3;
    }
    let at = data + 36 * place(child) + 20;
    graph[at..at + 4].copy_from_slice(&(place(parent) as u32).to_be_bytes());
    graph[at + 4..at + 8].copy_from_slice(&NO_PARENT.to_be_bytes());
    graph
}
