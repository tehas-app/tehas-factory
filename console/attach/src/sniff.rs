//! What the bytes of a file say it is, read once: its size, its sha256 and
//! the image its first bytes say.

use sha2::{Digest, Sha256};
use std::io::{self, Write};

pub struct Sniffer {
    bytes: u64,
    sha: Sha256,
    head: Vec<u8>,
}

pub struct Sniffed {
    pub bytes: u64,
    pub sha256: String,
    pub image: Option<&'static str>,
}

impl Default for Sniffer {
    fn default() -> Self {
        Sniffer {
            bytes: 0,
            sha: Sha256::new(),
            head: Vec::with_capacity(12),
        }
    }
}

impl Sniffer {
    pub fn feed(&mut self, chunk: &[u8]) {
        self.bytes += chunk.len() as u64;
        self.sha.update(chunk);
        let room = 12 - self.head.len();
        self.head.extend_from_slice(&chunk[..room.min(chunk.len())]);
    }

    pub fn finish(self) -> Sniffed {
        let sha256 = self
            .sha
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Sniffed {
            bytes: self.bytes,
            sha256,
            image: image_type(&self.head),
        }
    }
}

impl Write for Sniffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.feed(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The image the first bytes say, by the extension tehas names it with.
pub fn image_type(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("gif")
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}
