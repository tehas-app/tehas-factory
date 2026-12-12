//! The fuzz surface (#3352): the bodies the cargo-fuzz targets of the
//! workspace in ../../fuzz drive and the fixed-corpus tests at the foot of
//! this module run, one per reader on the plugin path this build reaches:
//! the origins of 10.1's vetting and the admin `frame:` words, the reader
//! of a gate answer, and the page and JavaScript readers of vetting. Each
//! body holds the property of its reader, so the target, the corpus and
//! the law have one owner. The default-off `fuzzing` feature names this
//! module for the fuzz workspace, and `test` for the corpora: a build for
//! shipping leaves it out.

use serde_json::Value;

use crate::plugin::gate::{gated, Gated, NoAnswer, Reply};
#[cfg(feature = "mask")]
use crate::plugin::page::{self, Budget, ERRORS_KEPT, MOST_ELEMENTS};

/// The most bytes of a gate answer that are read: the cap `gate` holds
/// its reader to (part 1.2).
const ANSWER_MAX: usize = 4096;

/// The rules `origin_fault` names, which the target must never widen.
const FAULTS: [&str; 10] = [
    "not https",
    "a path",
    "a query",
    "a fragment",
    "user information",
    "an IP literal",
    "no host",
    "a port",
    "a trailing dot",
    "not a lowercase A-label",
];

/// The body of the `origins` target: `origin_fault` over the bytes as
/// text, and the same bytes as the URL of an admin `frame:` word. What
/// `origin_fault` lets through is an exact https origin, every refusal
/// is one of its own rules, and what `frame_page` lets through is a
/// browser origin of a name, never an address.
pub fn origins(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let fault = crate::plugin::manifest::origin_fault(&text);
    match fault {
        Some(fault) => assert!(FAULTS.contains(&fault), "unknown fault {fault:?}"),
        None => {
            let host = text
                .strip_prefix("https://")
                .expect("an accepted origin is https");
            assert!(
                !host.is_empty() && !host.contains(['/', '?', '#', '@', ':']),
                "{host:?} is no host"
            );
            assert!(!host.ends_with('.'), "{host:?} ends in a dot");
            for label in host.split('.') {
                assert!(!label.is_empty() && label.len() <= 63, "{label:?}");
                assert!(
                    label.starts_with(|c: char| c.is_ascii_lowercase())
                        && label.ends_with(|c: char| c.is_ascii_alphanumeric())
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                    "{label:?} is no A-label"
                );
            }
        }
    }
    assert_eq!(
        crate::plugin::manifest::origin_fault(&text).is_some(),
        fault.is_some(),
        "the same text read twice answered twice"
    );

    // The same bytes as a `frame:` URL of a fixed id and domain: what
    // reads is an origin as a browser writes it, printable ASCII with no
    // character an attribute could end at, and never the machine's own.
    let word = format!("frame:ab={text}");
    if let Ok(page) = crate::plugin::grant::frame_page(&word, "tehas.test") {
        assert!(page.origin.starts_with("https://"), "{}", page.origin);
        assert!(
            page.origin
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b'\\' && !b"\"'<>`".contains(&b)),
            "{}",
            page.origin
        );
        assert!(!page.origin.contains("localhost"), "{}", page.origin);
    }
}

/// The body of the `gate_answer` target: the reader of a gate answer. No
/// answer holds the act less firmly than no answer, and nothing allows
/// unless the bytes are exactly an allow answer of this api (part 1.2).
pub fn gate_answer(bytes: &[u8]) {
    for no in NoAnswer::ALL {
        assert!(
            gated(Reply::NoAnswer(no)).holds(),
            "no answer allowed: {no:?}"
        );
    }
    let gate = gated(Reply::Returned(bytes));
    if gate == Gated::Allow {
        assert!(
            is_answer(bytes, "allow"),
            "allowed by no allow: {:?}",
            String::from_utf8_lossy(bytes)
        );
    }
    if gate.refused() {
        assert!(
            is_answer(bytes, "refuse"),
            "refused by no refusal: {:?}",
            String::from_utf8_lossy(bytes)
        );
    }
    if !matches!(gate, Gated::Allow) {
        assert!(gate.holds(), "an act went free without an allow");
    }
}

/// The oracle of an answer of this api: a closed object of `api` 1, the
/// word `answer`, and a `why` that is a one-line text of at most 140
/// characters, which a refusal must have and an allow may have. The
/// words `crate::plugin::gate` reads, written beside its reader.
fn is_answer(bytes: &[u8], want: &str) -> bool {
    let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    let why = match o.get("why") {
        None => want == "allow",
        Some(Value::String(w)) => crate::text::one_line(w, 140),
        Some(_) => false,
    };
    bytes.len() <= ANSWER_MAX
        && o.keys()
            .all(|k| ["api", "answer", "why"].contains(&k.as_str()))
        && o.get("api").and_then(Value::as_u64) == Some(1)
        && o.get("api").is_some_and(|a| !a.is_f64())
        && o.get("answer") == Some(&Value::String(want.to_string()))
        && why
}

/// The body of the `page_js` target: the page reader of vetting and the
/// JavaScript reader of `dist/`. Both finish on any bytes, and a page
/// read holds no more than its budget allows. The readers are the mask's
/// (their crates are its dependencies), so the body is too.
#[cfg(feature = "mask")]
pub fn page_js(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    // Parts: at most one per element, one wide, large or deep line, the
    // kept errors, and one count of the rest.
    const MOST_PARTS: usize = MOST_ELEMENTS + ERRORS_KEPT + 2;
    let parts = page::parts_within(&text, true, &Budget::default());
    assert!(
        parts.len() <= MOST_PARTS,
        "{} parts from one page",
        parts.len()
    );
    let _ = page::parts_within(&text, false, &Budget::default());
    let _ = crate::plugin::dist::js::read(&text);
    let _ = crate::plugin::dist::js::read_view(&text);
}

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every
    //! file under `fuzz/corpora/<target>/` goes through the same fuzz
    //! body the cargo-fuzz target of the fuzz workspace drives, so a
    //! crash or a reader that allows what the spec refuses fails the
    //! gate without a campaign. The long nightly runs are the fuzz
    //! workspace's; this is the floor.

    use super::{gate_answer, origins};
    use std::path::PathBuf;

    /// The files of one corpus, in name order.
    fn corpus(target: &str) -> Vec<PathBuf> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join(target);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus of {target} must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "the corpus of {target} holds nothing to run"
        );
        files
    }

    fn run(target: &str, body: impl Fn(&[u8])) {
        for file in corpus(target) {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            body(&bytes);
        }
    }

    #[test]
    fn the_origins_corpus_reads_only_whole_origins() {
        run("origins", origins);
    }

    #[test]
    fn the_gate_answer_corpus_allows_nothing_but_an_allow() {
        run("gate_answer", gate_answer);
    }

    #[cfg(feature = "mask")]
    #[test]
    fn the_page_and_js_corpus_reads_and_never_runs_long() {
        run("page_js", super::page_js);
    }
}
