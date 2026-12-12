//! The fuzz surface (#3352): the body the `grant_paths` target of the
//! workspace in ../../fuzz drives and the fixed-corpus tests at the foot
//! of this module run. These are the argument parsers of the world's host
//! functions (the issue's "a fuzz target per host function", the argument
//! side): the first byte chooses the parser, so one target reaches all six.
//! Each accepted argument is whole to the rule of `crate::grant`, and
//! every refusal is `refused`: these parsers grant nothing and miss
//! nothing. The default-off `fuzzing` feature names this module for the
//! fuzz workspace, and `test` for the corpora: a build for shipping leaves
//! it out.

use crate::bindings::tehas::plugin::types::Error;
use crate::grant::{EntryPath, Name, RepoPath, Rev, RunPath, Sha};

/// The longest path or revision a call may pass, as `crate::grant` holds it.
const TEXT_MAX: usize = 4096;

/// One argument, by the first byte of the fuzzed bytes: 0 `RunPath`,
/// 1 `RepoPath`, 2 `Rev`, 3 `Sha`, 4 `EntryPath`, 5 `Name` (mod 6, so any
/// byte reaches any parser). The rest of the bytes are the text, as lossy
/// text: a parse takes `&str`, and the lossy read is part of what the
/// target feeds it.
pub fn grant_paths(bytes: &[u8]) {
    let Some((kind, rest)) = bytes.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(rest);
    match kind % 6 {
        0 => check(RunPath::parse(&text), |_| {
            assert!(text.starts_with('/'), "{text:?} is not absolute");
            assert!(text.len() <= TEXT_MAX, "{text:?} is over the cap");
            for part in text[1..].split('/') {
                assert!(!part.is_empty() && part != "." && part != "..", "{text:?}");
                assert!(!part.chars().any(char::is_control), "{text:?}");
            }
        }),
        1 => check(RepoPath::parse(&text), |path| {
            assert!(!text.starts_with('/'), "{text:?} is not in the product");
            if text.is_empty() {
                assert!(path.as_rel().parts().is_empty(), "the root is no parts");
            } else {
                for part in text.split('/') {
                    assert!(!part.is_empty() && part != "." && part != "..", "{text:?}");
                }
            }
        }),
        2 => check(Rev::parse(&text), |rev| {
            assert_eq!(rev.as_str(), &*text);
            assert!(!text.is_empty() && text.len() <= 255, "{text:?}");
            assert!(
                !text.starts_with('-') && !text.contains("..") && !text.contains("//"),
                "{text:?}"
            );
            assert!(
                text.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._/-~^".contains(&b)),
                "{text:?}"
            );
        }),
        3 => check(Sha::parse(&text), |sha| {
            assert_eq!(sha.as_str(), &*text);
            assert!(text.len() == 40 || text.len() == 64, "{text:?}");
            assert!(
                text.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{text:?}"
            );
        }),
        4 => check(EntryPath::parse(&text), |_| {
            assert!(!text.is_empty() && !text.starts_with('/'), "{text:?}");
            for part in text.split('/') {
                assert!(!part.is_empty() && part != "." && part != "..", "{text:?}");
            }
        }),
        _ => check(Name::parse(&text), |name| {
            assert_eq!(name.as_str(), &*text);
            assert!(!text.is_empty() && text.len() <= 64, "{text:?}");
            assert!(!text.starts_with('.'), "{text:?}");
            assert!(
                text.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b)),
                "{text:?}"
            );
        }),
    }
}

/// What one parser answered: an accepted argument is whole to `shape`,
/// and a refusal is `refused` and nothing else, for no grant is at stake
/// in a parse and nothing of it is missing.
fn check<T>(answer: Result<T, Error>, shape: impl FnOnce(&T)) {
    match answer {
        Ok(parsed) => shape(&parsed),
        Err(e) => assert!(
            matches!(e, Error::Refused(_)),
            "a parse refused with {}: {e:?}",
            match e {
                Error::NotGranted(_) => "not-granted",
                Error::Missing(_) => "missing",
                Error::Budget(_) => "budget",
                Error::TooLarge(_) => "too-large",
                Error::Timeout(_) => "timeout",
                Error::Unavailable(_) => "unavailable",
                Error::Refused(_) => "refused",
            }
        ),
    }
}

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every file
    //! under `fuzz/corpora/grant_paths/` goes through the same body the
    //! cargo-fuzz target drives, so a parse that accepts what the spec
    //! refuses fails the gate without a campaign. The long nightly runs
    //! are the fuzz workspace's; this is the floor.

    use super::grant_paths;
    use std::path::PathBuf;

    #[test]
    fn the_grant_paths_corpus_accepts_only_whole_arguments() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join("grant_paths");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus of grant_paths must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "the corpus of grant_paths holds nothing to run"
        );
        for file in files {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            grant_paths(&bytes);
        }
    }
}
