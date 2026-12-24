//! The request for a refresh of a pull request, `state/refresh/<issue>.json`.
//! `tehas refresh --pr` writes one, the dispatcher reads it and starts the
//! refresh, and a refresh that ran nothing writes its own again.

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

/// The pull request a request names: its head when it was asked, and the
/// commit of its base then.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub pr: u64,
    pub head: String,
    pub base: String,
}

impl Request {
    /// The request in the field order and layout the dispatcher's readers and
    /// a person have always seen, `asked` last.
    pub fn text(&self, at: &str) -> String {
        format!(
            "{{\n  \"at\": {},\n  \"pr\": {},\n  \"head_sha\": {},\n  \"base_sha\": {},\n  \"asked\": \"pr\"\n}}\n",
            json!(at),
            self.pr,
            json!(self.head),
            json!(self.base)
        )
    }
}

/// Write a request whole or not at all.
pub fn put(path: &Path, text: &str) -> std::io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    let wrote = fs::write(&new, text).and_then(|()| fs::rename(&new, path));
    if wrote.is_err() {
        let _ = fs::remove_file(&new);
    }
    wrote
}
