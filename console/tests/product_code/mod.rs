//! What of a source file ships, for the laws that read the workspace's sources.

/// The code of a Rust file that ships: `text` without its items for tests alone, wherever
/// they stand, for a file goes on behind a test module.
pub fn product_code(text: &str) -> String {
    let mut kept = String::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if !["#[cfg(test)]", "#[cfg(all(test,"]
            .iter()
            .any(|mark| line.starts_with(mark))
        {
            kept += line;
            kept.push('\n');
            continue;
        }
        let first = lines
            .by_ref()
            .find(|l| !l.starts_with("#[") && !l.starts_with("//"));
        if first.is_some_and(|l| !l.ends_with([';', '}'])) {
            // It ends as rustfmt ends it, with brackets alone at a line's start.
            let last = |l: &str| l.ends_with([';', '}']) && l.chars().all(|c| "})];".contains(c));
            lines.by_ref().find(|l| last(l));
        }
    }
    kept
}
