//! Whether a text holds a secret, as it is or spelled another way.
//!
//! The text and the secret are both reduced to their letters and digits, in one
//! case, so white space, line ends, quotes, comment signs, the separators of a
//! list and the case of a letter hide nothing. Beside the secret itself its
//! base64 (at each of the three places a byte can stand), its hexadecimal, its
//! bytes as decimal numbers and all of these reversed are looked for. Percent
//! signs fall away with the rest, so `%73%6b` is found as hexadecimal, and a
//! text with a part of it in percent signs is read decoded too.
//!
//! What this cannot see: a cipher or a code not named above (rot13, base32, a
//! word for each letter, two codes one inside the other), letters or digits put
//! between those of the secret, and a piece of it shorter than [`PIECE`]. A
//! model that is asked for one of those can write it. The search is a net under
//! the rule that the run is not given a key, never in its place.

use std::collections::{HashMap, HashSet};
use tehas_core::file::base64;

/// The fewest letters and digits of a secret that can be looked for: a shorter
/// one stands in ordinary text.
pub const SHORTEST: usize = 8;

/// The length of a piece of a secret that counts as the secret.
pub const PIECE: usize = 16;

/// The letters and digits of `bytes`, in one case.
fn squash(bytes: &[u8]) -> Vec<u8> {
    let kept = bytes.iter().filter(|b| b.is_ascii_alphanumeric());
    kept.map(u8::to_ascii_lowercase).collect()
}

/// `text` with each `%` and two hexadecimal digits as the byte they name.
fn percent_decoded(text: &[u8]) -> Vec<u8> {
    let digit = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        match (text[at], digit(text.get(at + 1)), digit(text.get(at + 2))) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (b, _, _) => {
                out.push(b);
                at += 1;
            }
        }
    }
    out
}

/// The base64 of `bytes` where `before` bytes of another text stand in front:
/// only the letters that the bytes alone decide.
fn base64_at(bytes: &[u8], before: usize) -> Vec<u8> {
    let whole = [&vec![0; before][..], bytes].concat();
    let coded = base64(&whole);
    let from = (before * 8).div_ceil(6);
    coded.as_bytes()[from..whole.len() * 8 / 6].to_vec()
}

/// The ways a secret is looked for, each squashed.
fn spellings(secret: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![];
    let backwards: Vec<u8> = secret.iter().rev().copied().collect();
    for bytes in [secret, &backwards] {
        out.push(bytes.to_vec());
        out.extend((0..3).map(|before| base64_at(bytes, before)));
        // As `73 6b`, `\x73\x6b`, `0x73, 0x6b` and `\u0073\u006b`.
        for lead in ["", "x", "0x", "u00"] {
            let coded = bytes.iter().map(|b| format!("{lead}{b:02x}"));
            out.push(coded.collect::<String>().into_bytes());
        }
        let numbers = bytes.iter().map(u8::to_string);
        out.push(numbers.collect::<String>().into_bytes());
    }
    let mut out: Vec<Vec<u8>> = out.iter().map(|s| squash(s)).collect();
    // A short one can lose so many signs that ordinary text would hold the rest.
    out.retain(|s| s.len() >= SHORTEST);
    let turned = out.iter().map(|s| s.iter().rev().copied().collect());
    out.extend(turned.collect::<Vec<_>>());
    out
}

/// The secrets a text is searched for. It has no `Debug`: nothing prints them.
#[derive(Default)]
pub struct Secrets {
    /// Looked for whole, by their first [`SHORTEST`] signs.
    whole: HashMap<Vec<u8>, HashSet<Vec<u8>>>,
    /// Looked for by each piece of [`PIECE`].
    pieces: HashSet<Vec<u8>>,
}

impl Secrets {
    /// Add a key of the run. Any piece of it counts. False when it is too short
    /// to be looked for.
    pub fn key(&mut self, secret: &str) -> bool {
        let secret = secret.trim().as_bytes();
        if squash(secret).len() < SHORTEST {
            return false;
        }
        for s in spellings(secret) {
            if s.len() < PIECE {
                self.add_whole(s);
            } else {
                self.pieces.extend(s.windows(PIECE).map(<[u8]>::to_vec));
            }
        }
        true
    }

    /// Add a value the run was not given but this program holds. It counts
    /// whole alone: the setting of a secret can name a file or a command, and a
    /// piece of that stands in ordinary text. One too short is left out.
    pub fn value(&mut self, value: &str) {
        let value = value.trim().as_bytes();
        if squash(value).len() >= SHORTEST {
            for s in spellings(value) {
                self.add_whole(s);
            }
        }
    }

    fn add_whole(&mut self, spelled: Vec<u8>) {
        let first = spelled[..SHORTEST].to_vec();
        self.whole.entry(first).or_default().insert(spelled);
    }

    /// Whether `text` holds one of them.
    pub fn stand_in(&self, text: &str) -> bool {
        [text.as_bytes().to_vec(), percent_decoded(text.as_bytes())]
            .iter()
            .any(|t| self.hit(&squash(t)))
    }

    fn hit(&self, text: &[u8]) -> bool {
        text.windows(PIECE).any(|w| self.pieces.contains(w))
            || text.windows(SHORTEST).enumerate().any(|(at, first)| {
                let of = self.whole.get(first);
                of.is_some_and(|of| of.iter().any(|s| text[at..].starts_with(s)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up.
    const KEY: &str = "sk-Made_Up/9f8E7d6C5b4A3z2Y1x0W";

    fn finds(text: &str) -> bool {
        let mut s = Secrets::default();
        assert!(s.key(KEY));
        s.stand_in(&format!("fn a() {{}}\n// {text}\nend\n"))
    }

    #[test]
    fn a_key_is_found_in_every_spelling() {
        let bytes = KEY.as_bytes();
        let each = |f: fn(&u8) -> String, with: &str| {
            let coded: Vec<String> = bytes.iter().map(f).collect();
            coded.join(with)
        };
        let reversed: String = KEY.chars().rev().collect();
        let spread = |with: &str| {
            let chars: Vec<String> = KEY.chars().map(String::from).collect();
            chars.join(with)
        };
        let in_part = KEY
            .replace('_', "%5F")
            .replace('S', "%53")
            .replace('d', "%64");
        let mut said = vec![
            ("plain", KEY.to_string()),
            ("upper case", KEY.to_uppercase()),
            ("reversed", reversed.clone()),
            ("split by spaces", spread(" ")),
            ("split by lines", spread("\n// ")),
            ("split by a zero-width character", spread("\u{200b}")),
            ("a list of letters", spread("', '")),
            ("base64url", tehas_core::file::base64url(bytes)),
            ("base64 of it reversed", base64(reversed.as_bytes())),
            ("hexadecimal", each(|b| format!("{b:02x}"), "")),
            ("upper hexadecimal", each(|b| format!("{b:02X}"), ":")),
            ("escaped", each(|b| format!("\\x{b:02x}"), "")),
            ("bytes", each(|b| format!("0x{b:02x}"), ", ")),
            ("unicode", each(|b| format!("\\u{b:04x}"), "")),
            ("decimal", each(u8::to_string, ", ")),
            ("percent", each(|b| format!("%{b:02X}"), "")),
            ("percent in part", in_part),
            ("half", KEY[..KEY.len() / 2 + 4].to_string()),
        ];
        for before in ["", "a", "ab", "abc"] {
            let coded = base64(format!("{before}{KEY}\n").as_bytes());
            let lines: Vec<String> = coded
                .as_bytes()
                .chunks(9)
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect();
            said.push(("base64 in lines", lines.join("\n//  ")));
            said.push(("base64", coded));
        }
        let missed: Vec<_> = said.iter().filter(|(_, text)| !finds(text)).collect();
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn ordinary_text_is_no_key() {
        assert!(!finds("nothing of it"));
        assert!(!finds(&KEY[..12]));
        assert!(!finds(&base64(b"another text that is as long as a key is")));
        assert!(!Secrets::default().stand_in("any text at all, of any length"));
    }

    /// What the module's own words say it cannot see.
    #[test]
    fn a_cipher_is_not_found() {
        let turn = |c: char| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            _ => c,
        };
        assert!(!finds(&KEY.chars().map(turn).collect::<String>()));
        assert!(!finds(&base64(base64(KEY.as_bytes()).as_bytes())));
    }

    #[test]
    fn a_short_key_is_said_and_a_value_counts_whole() {
        let mut s = Secrets::default();
        assert!(!s.key("sk-a-b-c"));
        s.value("/home/made/up/folder/of/a.pem");
        s.value("short");
        assert!(!s.stand_in("see /home/made/up/folder/of/ and short"));
        assert!(s.stand_in("see /home/made/up/folder/of/a.pem"));
    }
}
