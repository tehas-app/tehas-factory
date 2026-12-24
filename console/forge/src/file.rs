//! The one place that opens a file: to read it, and no more of it than is
//! asked for.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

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
