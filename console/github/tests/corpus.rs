//! The GraphQL corpus as the extractor writes it (#3341): the file in this
//! crate is what `xtask query-corpus` makes of the adapter's documents,
//! byte for byte, and every document in it is one named query whose
//! sha256 is that of its exact text.

use tehas_github::corpus;

/// Where the corpus file is kept.
fn file() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("query-corpus.json")
}

#[test]
fn the_corpus_file_is_what_the_extractor_writes_of_the_documents() {
    let held = std::fs::read_to_string(file()).expect("the corpus file");
    let made = corpus::render().expect("a corpus");
    assert!(
        held == made,
        "console/github/query-corpus.json is not the corpus the adapter sends: write it again with `cargo run -p tehas-xtask -- query-corpus --out console/github/query-corpus.json` from console/"
    );
}

#[test]
fn every_document_of_the_file_is_one_named_query_with_the_sum_of_its_text() {
    let held: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file()).unwrap()).unwrap();
    assert_eq!(held["corpus"], 1);
    let ops = held["operations"].as_array().unwrap();
    assert!(ops.len() > 50, "{} operations", ops.len());
    let mut names = Vec::new();
    for op in ops {
        let text = op["text"].as_str().unwrap();
        let name = op["name"].as_str().unwrap();
        assert_eq!(corpus::operation(text).as_deref(), Ok(name), "{text}");
        assert_eq!(op["type"], "query", "{name}");
        assert_eq!(
            op["sha256"].as_str().unwrap(),
            tehas_core::sum::sha256_hex(text.as_bytes()),
            "{name}"
        );
        assert!(text.starts_with(&format!("query {name}")), "{name}");
        assert!(
            !text.contains("mutation") && !text.contains("subscription"),
            "{name}"
        );
        names.push(name.to_string());
    }
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(names, sorted, "each name once, in order");
}

/// No document holds a value a call is given: the numbers, labels, ids,
/// milestones and page sizes of a call are variables. What stays in the
/// text is fixed by the adapter: page sizes of its own, enum words of the
/// fields it asks.
#[test]
fn no_document_holds_a_value_of_a_call() {
    for op in corpus::operations().unwrap() {
        let t = &op.text;
        for given in [
            "number: 1",
            "number: 2",
            "number: 3",
            "number: 4",
            "number: 5",
            "number: 6",
            "number: 7",
            "number: 8",
            "number: 9",
            ", labels: [",
            "(labels: [",
            "(ids: [",
            "milestoneNumber: 1",
            "milestoneNumber: 2",
            "milestoneNumber: 3",
            "milestoneNumber: 4",
            "milestoneNumber: 5",
            "milestoneNumber: 6",
            "milestoneNumber: 7",
            "milestoneNumber: 8",
            "milestoneNumber: 9",
            "query: \"",
        ] {
            assert!(!t.contains(given), "{}: {given}: {t}", op.name);
        }
        for k in 0..10 {
            if t.contains(&format!("$n{k}")) {
                assert!(
                    t.contains(&format!("$n{k}: Int!, $use{k}: Boolean!")),
                    "{}",
                    op.name
                );
            }
        }
    }
}
