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
    read_tail_len(path, n).map(|(bytes, whole, _)| (bytes, whole))
}

/// `read_tail`, and the length the file had when it was read: the bytes end
/// there, so a reader can name the place of a byte it was given.
pub fn read_tail_len(path: &Path, n: u64) -> Option<(Vec<u8>, bool, u64)> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(n))).ok()?;
    let mut bytes = Vec::with_capacity(n.min(len) as usize);
    f.take(n).read_to_end(&mut bytes).ok()?;
    let start = bytes
        .iter()
        .position(|b| b & 0b1100_0000 != 0b1000_0000)
        .unwrap_or(bytes.len());
    Some((bytes[start..].to_vec(), len <= n, len))
}

/// The bytes of a file from `from` up to `to`, or up to its end when it is
/// shorter. None when the file cannot be opened or read.
pub fn read_range(path: &Path, from: u64, to: u64) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    f.seek(SeekFrom::Start(from)).ok()?;
    let n = to.saturating_sub(from);
    let mut bytes = Vec::with_capacity(n.min(1 << 24) as usize);
    f.take(n).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::{read_range, read_tail, read_tail_len};

    #[test]
    fn the_length_is_where_the_tail_ends_and_a_range_stops_at_the_end() {
        let d = crate::testdir::TestDir::new("core-tail-len");
        let p = d.path().join("some.txt");
        std::fs::write(&p, "one\ntwo\n").expect("write");
        assert_eq!(read_tail_len(&p, 4), Some((b"two\n".to_vec(), false, 8)));
        assert_eq!(read_range(&p, 4, 6), Some(b"tw".to_vec()));
        assert_eq!(read_range(&p, 4, 100), Some(b"two\n".to_vec()));
        assert_eq!(read_range(&p, 9, 100), Some(Vec::new()));
        assert_eq!(read_range(&d.path().join("none.txt"), 0, 1), None);
    }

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
