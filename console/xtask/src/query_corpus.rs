//! query-corpus: the corpus of the GraphQL documents the GitHub adapter
//! sends, written to a file or held against it. Each document is one named
//! query, fixed text with its variables; the file names each operation, its
//! exact text and the sha256 of that text (#3341).
//!
//! `xtask query-corpus --out <file>` writes the corpus; with `--check` it
//! writes nothing and says whether the file holds it, byte for byte.
//!
//! Exit: 0 written, or held; 1 the file is not the corpus (`--check`), or
//! it could not be read or written; 2 the adapter's documents make no
//! corpus; 64 an argument it does not know.

use std::path::{Path, PathBuf};

/// What the task is asked to do.
#[derive(Debug, PartialEq)]
pub struct Args {
    pub out: PathBuf,
    pub check: bool,
}

/// The arguments, or None for any it does not know.
pub fn parse(args: &[String]) -> Option<Args> {
    let mut out = None;
    let mut check = false;
    let mut rest = args;
    while let Some((first, tail)) = rest.split_first() {
        match (first.as_str(), tail) {
            ("--check", _) if !check => {
                check = true;
                rest = tail;
            }
            ("--out", [file, tail @ ..]) if out.is_none() && !file.is_empty() => {
                out = Some(PathBuf::from(file));
                rest = tail;
            }
            _ => return None,
        }
    }
    Some(Args { out: out?, check })
}

/// Runs the task over `rendered`, the corpus as the adapter renders it.
pub fn run(args: &Args, rendered: Result<String, String>) -> u8 {
    let corpus = match rendered {
        Ok(c) => c,
        Err(why) => {
            eprintln!("query-corpus: the documents make no corpus: {why}");
            return 2;
        }
    };
    if args.check {
        return check(&args.out, &corpus);
    }
    match std::fs::write(&args.out, corpus) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("query-corpus: {}: {e}", args.out.display());
            1
        }
    }
}

fn check(file: &Path, corpus: &str) -> u8 {
    match std::fs::read(file) {
        Ok(held) if held == corpus.as_bytes() => 0,
        Ok(_) => {
            eprintln!(
                "query-corpus: {} is not the corpus the adapter sends; write it again with xtask query-corpus --out {}",
                file.display(),
                file.display()
            );
            1
        }
        Err(e) => {
            eprintln!("query-corpus: {}: {e}", file.display());
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_arguments_are_a_file_and_maybe_a_check() {
        assert_eq!(
            parse(&words(&["--out", "c.json"])),
            Some(Args {
                out: "c.json".into(),
                check: false
            })
        );
        assert_eq!(
            parse(&words(&["--check", "--out", "c.json"])),
            Some(Args {
                out: "c.json".into(),
                check: true
            })
        );
        assert_eq!(
            parse(&words(&["--out", "c.json", "--check"])).map(|a| a.check),
            Some(true)
        );
        for bad in [
            &[][..],
            &["--check"],
            &["--out"],
            &["--out", ""],
            &["--out", "a", "--out", "b"],
            &["--check", "--check", "--out", "a"],
            &["--out", "a", "more"],
        ] {
            assert_eq!(parse(&words(bad)), None, "{bad:?}");
        }
    }

    #[test]
    fn a_write_then_a_check_holds_and_a_changed_byte_does_not() {
        let dir = std::env::temp_dir().join(format!("xtask-corpus-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("corpus.json");
        let write = Args {
            out: file.clone(),
            check: false,
        };
        let check = Args {
            out: file.clone(),
            check: true,
        };
        assert_eq!(run(&write, Ok("{\"corpus\":1}\n".into())), 0);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"corpus\":1}\n");
        assert_eq!(run(&check, Ok("{\"corpus\":1}\n".into())), 0);
        assert_eq!(run(&check, Ok("{\"corpus\":1}".into())), 1);
        assert_eq!(run(&check, Ok("{\"corpus\":2}\n".into())), 1);
        assert_eq!(run(&check, Err("two documents named A".into())), 2);
        assert_eq!(run(&write, Err("two documents named A".into())), 2);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"corpus\":1}\n");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(run(&check, Ok("{\"corpus\":1}\n".into())), 1);
        std::fs::remove_dir(&dir).unwrap();
    }
}
