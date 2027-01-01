//! A component or a module padded to a size, for the laws of the sizes.

/// Pad `b` to `len` bytes with a custom section: id 0, its size in
/// LEB128, a short name, then zeros. A decoder reads it in a module and
/// in a component alike, so the audit keeps the bytes it pads.
pub fn pad(b: &mut Vec<u8>, len: usize) {
    const NAME: &[u8] = b"vet-pad";
    fn leb(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let mut byte = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if n == 0 {
                return out;
            }
        }
    }
    let name = leb(NAME.len() as u64);
    for size_len in 1..=5 {
        // The size covers the name's length, the name and the zeros:
        // the section content whole, not the zeros alone.
        let Some(content) = len.checked_sub(b.len() + 1 + size_len) else {
            continue;
        };
        if content < name.len() + NAME.len() {
            continue;
        }
        if leb(content as u64).len() != size_len {
            continue;
        }
        b.push(0);
        b.extend(leb(content as u64));
        b.extend(name.clone());
        b.resize(len, 0);
        return;
    }
    unreachable!("no custom section reaches {len}");
}
