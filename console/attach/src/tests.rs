use crate::sniff::{image_type, Sniffer};

// --- Sniffing ------------------------------------------------------------------

fn sniffed(bytes: &[u8]) -> crate::sniff::Sniffed {
    let mut s = Sniffer::default();
    s.feed(bytes);
    s.finish()
}

#[test]
fn an_image_is_known_by_its_first_bytes() {
    assert_eq!(image_type(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
    assert_eq!(image_type(b"\xff\xd8\xff\xe0"), Some("jpg"));
    assert_eq!(image_type(b"GIF87a.."), Some("gif"));
    assert_eq!(image_type(b"GIF89a.."), Some("gif"));
    assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
    assert_eq!(image_type(b"RIFF\0\0\0\0WAVE"), None);
    assert_eq!(image_type(b"\x89PNG"), None);
    assert_eq!(image_type(b"<svg"), None);
    assert_eq!(image_type(b""), None);
}

#[test]
fn an_image_read_byte_by_byte_is_still_that_image_of_that_size() {
    let mut s = Sniffer::default();
    let bytes = b"RIFF\0\0\0\0WEBPVP8 and what follows";
    for b in bytes {
        s.feed(std::slice::from_ref(b));
    }
    let got = s.finish();
    assert_eq!(got.image, Some("webp"));
    assert_eq!(got.bytes, bytes.len() as u64);
}

#[test]
fn the_sha256_and_the_size_are_those_of_every_byte() {
    let got = sniffed(b"abc");
    assert_eq!(got.bytes, 3);
    assert_eq!(
        got.sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let mut s = Sniffer::default();
    s.feed(b"a");
    s.feed(b"bc");
    assert_eq!(s.finish().sha256, got.sha256);
}
