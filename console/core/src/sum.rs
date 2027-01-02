//! The sums of bytes as tehas writes them, in lower-case hex digits.

use sha2::{Digest, Sha256};

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The SHA-1 of bytes, which git ends its files with. None for bytes made to collide.
pub fn sha1_hex(bytes: &[u8]) -> Option<String> {
    let mut hasher = sha1dc::Hasher::default();
    hasher.update(bytes);
    hasher.finalize().map(|digest| format!("{digest:x}")).ok()
}

/// The sha256 of what a reader holds, streamed in pieces: the bytes are
/// never all of them in memory at once, the way a program's whole image
/// is tagged without the tagger carrying it. None when the read fails
/// partway; a half read tags nothing.
pub fn sha256_hex_read(reader: &mut dyn std::io::Read) -> Option<String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return None,
        }
    }
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The streamed read answers what the bytes answer whole, byte for
    /// byte and empty for empty: the tag of a file read in pieces is
    /// the tag of the same bytes in hand.
    #[test]
    fn a_streamed_read_tags_as_the_same_bytes_tag_whole() {
        for bytes in [&b""[..], b"a", &vec![7u8; 200_000][..]] {
            let mut reader = bytes;
            assert_eq!(
                sha256_hex_read(&mut reader),
                Some(sha256_hex(bytes)),
                "{} bytes tagged differently",
                bytes.len()
            );
        }
        // A read that fails partway tags nothing.
        struct Fails;
        impl std::io::Read for Fails {
            fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("no"))
            }
        }
        assert_eq!(sha256_hex_read(&mut Fails), None);
    }
}
