//! The law of `ops/src/own_files.rs`: a look that failed is a doubt with its reason, and
//! keeps the folder. The words that turn a failure into "nothing there" stand in none of
//! its answers, and nothing else makes or removes build output.

use std::fs;
use std::path::Path;
use tehas_core::testing::product_code;

fn code(file: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let own = product_code(&fs::read_to_string(root.join(file)).unwrap());
    let lines = own.lines().filter(|l| !l.trim_start().starts_with("//"));
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn a_look_that_failed_is_never_read_as_nothing() {
    let all = code("ops/src/own_files.rs");
    // The folder of the question itself is no look at the tree.
    let (looks, _) = all.split_once("struct Empty(").unwrap();
    let swallow = [
        ".ok()",
        ".is_ok",
        ".is_err",
        "unwrap_or_default",
        ".flatten()",
        ".exists()",
        ".is_dir())",
        "let Ok(",
        "let _ =",
        "Err(_) =>",
    ];
    let found: Vec<&str> = looks
        .lines()
        .filter(|l| swallow.iter().any(|w| l.contains(w)))
        .map(str::trim)
        .collect();
    // Of a sorted list, of the type that a look gave, and of a folder that is shut for git
    // too, which warns where it has to look in.
    let known = [
        "if !root.is_absolute() || !kind(root)?.is_some_and(|t| t.is_dir()) {",
        "Err(_) => None,",
        "let Ok(entries) = fs::read_dir(&dir) else {",
        "let is_dir = |p: &Path| Ok::<_, String>(kind(p)?.is_some_and(|t| t.is_dir()));",
    ];
    assert_eq!(found, known);
}

#[test]
fn build_output_is_made_and_removed_in_one_place() {
    assert_eq!(
        code("ops/src/own_files.rs").matches("BuildOutput(").count(),
        2
    );
    let clean = code("ops/src/clean.rs");
    assert_eq!(clean.matches("BuildOutput(").count(), 0);
    let removed: Vec<&str> = clean
        .lines()
        .filter(|l| l.contains("right.remove("))
        .map(str::trim)
        .collect();
    let others = ["tmp", "&cache", "&p"].map(|p| format!("right.remove({p}"));
    let alien = |l: &&str| !others.iter().any(|o| l.contains(o)) && !l.contains("Path::new(tmp)");
    let alien: Vec<&str> = removed.into_iter().filter(alien).collect();
    assert!(alien.is_empty(), "{alien:#?}");
}
