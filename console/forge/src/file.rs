//! The one place that opens a file: to read it, and no more of it than is
//! asked for.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use tehas_forge_supervise::wire::FORGE_MAX;

use crate::client::too_large;
use crate::limit::within;

/// The bytes of the file at `path`, as [`taken`] takes them.
pub fn read(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    taken(File::open(path)?, most)
}

/// The bytes of `from` to its end, but no further than one past `most`.
pub fn taken(from: impl Read, most: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The text of the body file `path`, `-` for `stdin`, read to its end but no
/// further than one byte past what a frame can hold, and within `wait`; or
/// why it cannot be sent.
pub fn body(path: &str, stdin: Box<dyn Read + Send>, wait: Duration) -> Result<String, String> {
    let most = u64::try_from(FORGE_MAX).unwrap_or(u64::MAX);
    let named = path.to_string();
    let got = within(wait, move || match named.as_str() {
        "-" => taken(stdin, most),
        _ => read(Path::new(&named), most),
    });
    let bytes = match got {
        Some(Ok(bytes)) => bytes,
        Some(Err(why)) => return Err(format!("cannot read the body file '{path}': {why}")),
        None => {
            return Err(format!(
                "the body file '{path}' did not end within {wait:?}; nothing was sent"
            ))
        }
    };
    if bytes.len() > FORGE_MAX {
        return Err(too_large(bytes.len()));
    }
    String::from_utf8(bytes).map_err(|_| format!("the body file '{path}' is not UTF-8 text"))
}
