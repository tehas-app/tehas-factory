//! The laws that read our own sources take the tests out of a file by one function,
//! `tehas_core::testing::product_code`. A cut at the first `#[cfg(test)]` leaves the
//! code behind it unread, and the law is green over it (tehas-app/tehas-factory#6141).

use quote::ToTokens;
use regex::Regex;
use std::path::Path;
use syn::Item;
use tehas_core::testing::product_code;

/// Each Rust file of the workspace, by its path from the root, with its text.
fn sources() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut todo = vec![root.join("console")];
    let mut out = Vec::new();
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy();
            if path.is_dir() {
                if !["target", "node_modules"].contains(&&*name) {
                    todo.push(path);
                }
            } else if name.ends_with(".rs") {
                let file = path.strip_prefix(&root).unwrap().display().to_string();
                out.push((file, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// Whether an item's attributes leave it out of every build but a test's.
fn tests_only(item: &Item) -> bool {
    let attrs = match item {
        Item::Const(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::ExternCrate(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::ForeignMod(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Union(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        _ => return false,
    };
    attrs.iter().any(|a| {
        let word = a.to_token_stream().to_string().replace(' ', "");
        word == "#[cfg(test)]" || word.starts_with("#[cfg(all(test,")
    })
}

/// The items of `text` for `keep`, as the parser reads them.
fn items(file: &str, text: &str, keep: impl Fn(&Item) -> bool) -> Vec<String> {
    let parsed = syn::parse_file(text).unwrap_or_else(|e| panic!("{file}: {e}"));
    let kept = parsed.items.iter().filter(|i| keep(i));
    kept.map(|i| i.to_token_stream().to_string()).collect()
}

#[test]
fn the_product_code_of_each_file_is_what_a_parser_leaves() {
    let (mut files, mut behind) = (0, 0);
    for (file, text) in sources() {
        // A file of tests is no product: the laws do not read it.
        if file.contains("/tests/") || file.ends_with("tests.rs") {
            continue;
        }
        files += 1;
        if !text.contains("#[cfg(") {
            assert!(product_code(&text) == text, "{file}: it has no test item");
            continue;
        }
        let ours = items(&file, &product_code(&text), |_| true);
        let theirs = items(&file, &text, |i| !tests_only(i));
        let other = ours.iter().zip(&theirs).find(|(a, b)| a != b);
        assert!(
            other.is_none() && ours.len() == theirs.len(),
            "{file}: product_code gives {} items and the parser {}; the first other: {other:?}",
            ours.len(),
            theirs.len()
        );
        let first = text.split("\n#[cfg(test)]\n").next().unwrap();
        behind += usize::from(items_lines(&product_code(&text)) > items_lines(first));
    }
    assert!(files > 500, "only {files} files read");
    assert!(behind > 0, "no file has code behind a test item any more");
}

fn items_lines(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty()).count()
}

/// Who may name a cut at the tests' attribute: the owner, a law that asserts the
/// tests of its one file stand once and last, and this file, for its samples.
const MAY: [&str; 3] = [
    "console/core/src/testing.rs",
    "console/tests/it/store_paths.rs",
    "console/xtask/tests/product_code.rs",
];

/// Whether `text` takes a text apart at the tests' attribute.
fn cuts(text: &str) -> bool {
    if !text.contains("cfg(test)") {
        return false;
    }
    let cut = r##"(split\w*|r?find|r?match_indices|position|strip_\w+|starts_with)\((\d+,)?&?"(\\n)*#\[cfg\(test\)\]|==&?"#\[cfg\(test\)\]"|"#\[cfg\(test\)\]"=="##;
    let dense: String = text.split_whitespace().collect();
    Regex::new(cut).unwrap().is_match(&dense)
}

#[test]
fn no_law_cuts_a_source_at_its_tests_by_itself() {
    let found: Vec<String> = sources()
        .into_iter()
        .filter(|(file, text)| !MAY.contains(&&**file) && cuts(text))
        .map(|(file, _)| file)
        .collect();
    assert!(
        found.is_empty(),
        "{found:?}: code behind a test item is never read; take tehas_core::testing::product_code"
    );
    // The forms that stood in the laws before.
    let mark = "#[cfg(test)]";
    for form in [
        format!("text.split(\"{mark}\")"),
        format!("text\n    .split(\"\\n{mark}\\nmod \")"),
        format!("text.split_once(\"\\n{mark}\\nmod tests {{\")"),
        format!("&text[..text.find(\"{mark}\").unwrap()]"),
        format!("text.match_indices(\"{mark}\")"),
        format!("w[0].trim() == \"{mark}\""),
    ] {
        assert!(cuts(&form), "{form}");
    }
    assert!(!cuts(&format!("let text = \"{mark}\";")));
}
