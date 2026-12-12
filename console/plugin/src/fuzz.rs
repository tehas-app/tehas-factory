//! The fuzz surface (#3352): the body the `gate_paths` target of the
//! workspace in ../../fuzz drives and the fixed-corpus tests at the foot
//! of this module run: the request path of the plugins' gate, normalised,
//! routed, and asked again as a `back` of the hand-off. A normalised path
//! holds no empty, dot or dot-dot segment and no control character; a
//! `File` route is a view path and never a name of the gate; a `back` is
//! one path, whole. The default-off `fuzzing` feature names this module
//! for the fuzz workspace, and `test` for the corpora: a build for
//! shipping leaves it out.

use crate::gate::path::{self, Route};

/// The body of the `gate_paths` target: every part of the request path of
/// the gate over the same bytes.
pub fn gate_paths(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    if let Some(p) = path::normalise(&text) {
        for part in &p.0 {
            assert!(!part.is_empty(), "an empty part: {text:?}");
            assert!(part != "." && part != "..", "a dot step: {text:?}");
            // What the reader holds to: the reader refuses a percent
            // decoded separator ('/' from %2f or %2F) and a backslash, so
            // no accepted part carries a control character, a backslash or
            // a '/', and so it is never empty, "." or "..". The gate tests
            // pin /a%2fb and /a%2Fb as refused.
            assert!(
                !part
                    .chars()
                    .any(|c| c.is_control() || c == '\\' || c == '/'),
                "an un-decodable part: {text:?}"
            );
        }
        match path::route(&p) {
            Route::File(parts) => {
                assert_eq!(parts, p.0, "a file route lost its parts");
                assert!(
                    p.0.first().is_none_or(|first| !first.starts_with('_')),
                    "a gate name read as a file: {text:?}"
                );
            }
            _ => assert!(
                p.0.first().is_some_and(|first| first.starts_with('_')),
                "a view path routed as the gate's own: {text:?}"
            ),
        }
    }
    if let Some(back) = path::back(&text) {
        assert!(back.starts_with('/'), "a back is a path: {back:?}");
        assert!(!back.starts_with("//"), "a back is one authority: {back:?}");
        assert!(!back.contains(['?', '#']), "a back is no query: {back:?}");
    }
    // The query reader must hold on any bytes too; its answer is a value,
    // and nothing else is claimed of it.
    let _ = path::query(&text, "back");
}

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every file
    //! under `fuzz/corpora/gate_paths/` goes through the same body the
    //! cargo-fuzz target drives, so a path that reads as what the gate
    //! refuses fails the gate without a campaign. The long nightly runs
    //! are the fuzz workspace's; this is the floor.

    use super::gate_paths;
    use std::path::PathBuf;

    #[test]
    fn the_gate_paths_corpus_reads_only_gate_paths() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join("gate_paths");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus of gate_paths must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "the corpus of gate_paths holds nothing to run"
        );
        for file in files {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            gate_paths(&bytes);
        }
    }
}
