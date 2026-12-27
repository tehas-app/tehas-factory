use super::*;

#[test]
fn a_search_takes_words_and_no_syntax() {
    for words in [
        "two words",
        "feat(forge): the first reads",
        "std::net and https://example.test/7",
        "a - b",
        "tehas-forge",
        "12:30",
        "and or not",
    ] {
        assert!(only_words(words), "{words}");
    }
    for query in [
        "",
        " ",
        "in:title words",
        "words is:pr",
        "-label:bug",
        "-word",
        "\"two words\"",
        "sub-issue:a/b#7",
        "a OR b",
        "a AND b",
        "NOT a",
    ] {
        assert!(!only_words(query), "{query}");
    }
}
