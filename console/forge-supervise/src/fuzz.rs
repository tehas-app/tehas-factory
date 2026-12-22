//! The fuzz body of the `forge_frame` target of the fuzz workspace
//! (fuzz/specs/forge_frame.toml), the seeded generator the property tests
//! draw from, and the fixed corpus of fuzz/corpora/forge_frame run as a
//! unit test.

#[cfg(test)]
use tehas_adapter_api::frame::Item;
use tehas_ports::PersonKey;

use crate::args::{retyped, Unsent};
use crate::lend::{decide, Who};
use crate::wire::{self, Refused, FORGE_MAX};

/// A frame of a container, read whole: never a panic, a length past
/// `FORGE_MAX` refused before its body, and what is admitted holds
/// exactly the three members, survives its own encoder, and is asked of
/// the host only on a row of the list, its arguments read as the row's
/// types.
pub fn forge_frame(bytes: &[u8]) {
    let declared = bytes
        .get(..4)
        .map(|h| u32::from_be_bytes([h[0], h[1], h[2], h[3]]));
    let got = wire::decode(bytes);
    if let Some(len) = declared {
        assert_eq!(
            matches!(got, Err(Refused::Length)),
            !wire::admits_len(len),
            "the length {len} was judged after its body",
        );
    }
    let Ok(ask) = got else {
        return;
    };
    assert!(declared.is_some_and(|len| (len as usize) <= FORGE_MAX));
    let again = wire::decode(&wire::encode(&ask)).expect("an admitted frame reads again");
    assert_eq!(again, ask, "an admitted frame changed through its encoder");
    let person = Who::Person(PersonKey::new("person"));
    for who in [Who::Cycle, Who::CycleMerge, Who::Turn, person] {
        let admitted = decide(&who, ask.port, &ask.method).is_ok();
        let listed = crate::allow::row_of(ask.port, &ask.method).is_some();
        assert!(!admitted || listed, "{who:?} was admitted off the list");
        if admitted {
            let sent = retyped(ask.port, &ask.method, &ask.args);
            assert_ne!(
                sent,
                Err(Unsent::Unlisted),
                "a listed call has no arguments"
            );
        }
    }
}

/// A small seeded generator (xorshift64*): the property tests draw from
/// it, so a failure is the same failure on every run.
#[cfg(test)]
pub(crate) struct Seeded(u64);

#[cfg(test)]
impl Seeded {
    pub(crate) fn new(seed: u64) -> Seeded {
        Seeded(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(crate) fn u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub(crate) fn u32(&mut self) -> u32 {
        (self.u64() >> 32) as u32
    }

    /// A number below `n`, which is more than none.
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.u64() % n as u64) as usize
    }

    pub(crate) fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }

    pub(crate) fn bytes(&mut self, most: usize) -> Vec<u8> {
        let n = self.below(most + 1);
        (0..n).map(|_| self.u64() as u8).collect()
    }

    /// An item of the profile, nested at most `depth` deep, its maps'
    /// keys each once.
    pub(crate) fn item(&mut self, depth: u32) -> Item {
        let top = if depth == 0 { 5 } else { 7 };
        match self.below(top) {
            0 => Item::Int(self.u64() as i64),
            1 => Item::Bool(self.u64() & 1 == 1),
            2 => Item::Null,
            3 => Item::Bytes(self.bytes(8)),
            4 => Item::Text(
                self.pick(&["", "a", "port", "token", "é", "x y"])
                    .to_string(),
            ),
            5 => Item::List((0..self.below(4)).map(|_| self.item(depth - 1)).collect()),
            _ => {
                let mut entries: Vec<(String, Item)> = Vec::new();
                for _ in 0..self.below(4) {
                    let key = self
                        .pick(&["a", "b", "scope", "token", "port", "x"])
                        .to_string();
                    if entries.iter().all(|(k, _)| *k != key) {
                        let value = self.item(depth - 1);
                        entries.push((key, value));
                    }
                }
                Item::Map(entries)
            }
        }
    }
}

#[cfg(test)]
mod corpora {
    //! The fixed corpus of the `forge_frame` target, run as ordinary
    //! tests: every file under fuzz/corpora/forge_frame goes through the
    //! body the fuzz target drives.

    use super::forge_frame;
    use std::path::PathBuf;

    #[test]
    fn the_forge_frame_corpus_admits_only_the_three_members_on_the_list() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join("forge_frame");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(files.len() >= 10, "the corpus holds too little to run");
        let mut admitted = 0;
        for file in files {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            forge_frame(&bytes);
            admitted += usize::from(crate::wire::decode(&bytes).is_ok());
        }
        assert!(admitted >= 2, "the corpus admits too few frames");
    }
}
