//! Reading the end of a file that only grows, without reading the whole of
//! it. The one reader of its kind: `tehas top`, `tehas console` and the
//! MCP's `factory_console` all take their tail of a console file from here,
//! and each keeps and masks what it read in its own way.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The last `n` bytes of a file, cut forward to the start of a character, and
/// whether they are the whole file. Only those bytes are read: a console only
/// grows. None when the file cannot be opened or read.
pub fn read_tail(path: &Path, n: u64) -> Option<(Vec<u8>, bool)> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(n))).ok()?;
    let mut bytes = Vec::with_capacity(n.min(len) as usize);
    f.take(n).read_to_end(&mut bytes).ok()?;
    let start = bytes
        .iter()
        .position(|b| b & 0b1100_0000 != 0b1000_0000)
        .unwrap_or(bytes.len());
    Some((bytes[start..].to_vec(), len <= n))
}

#[cfg(test)]
mod tests {
    use super::read_tail;

    #[test]
    fn a_window_that_reaches_the_start_is_the_whole_file() {
        let d = crate::testdir::TestDir::new("core-tail-whole");
        let p = d.path().join("all.txt");
        std::fs::write(&p, "hello\n").expect("write");
        assert_eq!(read_tail(&p, 4096), Some((b"hello\n".to_vec(), true)));
    }

    #[test]
    fn a_shorter_window_is_the_last_bytes_and_not_the_whole() {
        let d = crate::testdir::TestDir::new("core-tail-window");
        let p = d.path().join("big.txt");
        std::fs::write(&p, "aaaaXYZ").expect("write");
        assert_eq!(read_tail(&p, 3), Some((b"XYZ".to_vec(), false)));
    }

    #[test]
    fn a_window_cut_mid_character_is_cut_forward_to_its_start() {
        let d = crate::testdir::TestDir::new("core-tail-utf8");
        let p = d.path().join("utf8.txt");
        // aaaa é bb: the three last bytes start inside the two-byte é.
        std::fs::write(&p, "aaaaébb").expect("write");
        assert_eq!(read_tail(&p, 3), Some((b"bb".to_vec(), false)));
    }

    #[test]
    fn an_empty_file_reads_empty_and_whole() {
        let d = crate::testdir::TestDir::new("core-tail-empty");
        let p = d.path().join("none.txt");
        std::fs::write(&p, "").expect("write");
        assert_eq!(read_tail(&p, 4096), Some((Vec::new(), true)));
    }

    #[test]
    fn a_file_that_is_not_there_is_no_answer() {
        let d = crate::testdir::TestDir::new("core-tail-missing");
        assert_eq!(read_tail(&d.path().join("gone.txt"), 16), None);
    }
}
