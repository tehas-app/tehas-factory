//! Whether a text holds a secret, as it is or spelled another way.
//!
//! The text and the secret are both reduced to their letters and digits, in one
//! case, so white space, line ends, quotes, comment signs, the separators of a
//! list and the case of a letter hide nothing. Beside the secret itself its
//! base64 (at each of the three places a byte can stand), its hexadecimal, its
//! bytes as decimal and as octal numbers and all of these reversed are looked for. Percent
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
        // As `73 6b`, `\x73`, `0x73`, `\u{73}`, `\u0073` and `\U00000073`.
        for lead in ["", "x", "0x", "u", "u00", "u000000"] {
            let coded = bytes.iter().map(|b| format!("{lead}{b:02x}"));
            out.push(coded.collect::<String>().into_bytes());
        }
        let numbers = bytes.iter().map(u8::to_string);
        out.push(numbers.collect::<String>().into_bytes());
        let octal = bytes.iter().map(|b| format!("{b:03o}"));
        out.push(octal.collect::<String>().into_bytes());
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

    /// Add a private key by the text of its block: its body counts, without the
    /// lines around it. No piece of the first line does, since every key of a
    /// kind starts alike.
    pub fn private_key(&mut self, block: &str) -> bool {
        let lines = block.lines().map(str::trim);
        let body: Vec<&str> = lines
            .filter(|l| !l.is_empty() && !l.starts_with("-----") && !l.contains(':'))
            .collect();
        match body.split_first() {
            Some((_, rest)) if !rest.is_empty() => self.key(&rest.concat()),
            _ => self.key(&body.concat()),
        }
    }

    /// Add a text of a file of settings that the run was not given. It can be a
    /// name as well as a key, so it counts whole alone, and one that is too short
    /// is left out. A long part of an address behind its host, or behind a space,
    /// can only be a key and counts as one.
    pub fn literal(&mut self, text: &str) {
        let text = text.trim();
        if squash(text.as_bytes()).len() < SHORTEST {
            return;
        }
        for s in spellings(text.as_bytes()) {
            self.add_whole(s);
        }
        let parts: Vec<&str> = match text.split_once("://") {
            Some((_, rest)) => {
                let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
                let account = host.rsplit_once('@').map_or("", |(a, _)| a);
                account
                    .split(':')
                    .chain(path.split(['/', '?', '#', '&', '=']))
                    .collect()
            }
            None if text.contains(' ') => text.split(' ').collect(),
            None => vec![],
        };
        for part in parts {
            if squash(part.as_bytes()).len() >= PIECE {
                self.key(part);
            }
        }
    }

    fn add_whole(&mut self, spelled: Vec<u8>) {
        let first = spelled[..SHORTEST].to_vec();
        self.whole.entry(first).or_default().insert(spelled);
    }

    /// How often they stand in a text, as far as `most`: a count that grows with
    /// each, for a text that may have been there before. `go_on` is asked every so
    /// often, and an error of it ends the search.
    pub fn times<E>(
        &self,
        text: &Read,
        most: usize,
        go_on: &dyn Fn() -> Result<(), E>,
    ) -> Result<usize, E> {
        let mut found = 0;
        for form in &text.0 {
            for (at, first) in form.windows(SHORTEST).enumerate() {
                if at % LOOK == 0 {
                    go_on()?;
                }
                let piece = form.get(at..at + PIECE);
                let whole = self.whole.get(first);
                let hit = piece.is_some_and(|p| self.pieces.contains(p))
                    || whole.is_some_and(|of| of.iter().any(|s| form[at..].starts_with(s)));
                found += usize::from(hit);
                if found == most {
                    return Ok(found);
                }
            }
        }
        Ok(found)
    }
}

/// How many signs are searched between two questions whether to go on.
const LOOK: usize = 1 << 16;

/// A text as it is searched: squashed, as it is and with its percent signs
/// decoded.
pub struct Read([Vec<u8>; 2]);

impl Read {
    pub fn new(text: &str) -> Read {
        let bytes = text.as_bytes();
        Read([squash(bytes), squash(&percent_decoded(bytes))])
    }
}

#[cfg(test)]
impl Secrets {
    pub fn stand_in(&self, text: &str) -> bool {
        let on = || Ok::<(), ()>(());
        self.times(&Read::new(text), 1, &on) == Ok(1)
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
            ("long unicode", each(|b| format!("\\U{b:08x}"), "")),
            ("unicode of Rust", each(|b| format!("\\u{{{b:x}}}"), "")),
            ("html", each(|b| format!("&#x{b:x};"), "")),
            ("octal", each(|b| format!("\\{b:03o}"), "")),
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
    fn a_short_key_is_said_and_a_literal_counts_whole() {
        let mut s = Secrets::default();
        assert!(!s.key("sk-a-b-c"));
        s.literal("A name of some model");
        s.literal("short");
        s.literal("https://made-up-host.example/v1?key=made-up-0123456789");
        s.literal("Bearer other-0123456789abcdef");
        for text in ["name of some model", "short", "made-up-host.example/v2"] {
            assert!(!s.stand_in(text), "{text}");
        }
        for text in [
            "a-name-of-some-model",
            "up-0123456789",
            "other-0123456789abcd",
        ] {
            let long = text.len() > PIECE || text.starts_with("a-");
            assert_eq!(s.stand_in(text), long, "{text}");
        }
        assert!(s.stand_in("made-up-0123456789"));
    }

    #[test]
    fn eight_signs_are_enough_and_seven_are_not() {
        let mut s = Secrets::default();
        assert!(!s.key("a1b2c3d"));
        assert!(s.key("a1b2c3d4"));
        assert!(s.stand_in("it is a1b2-c3d4"));
        assert!(!s.stand_in("it is a1b2c3d5"));
        let times = |text: &str| s.times(&Read::new(text), 99, &|| Ok::<(), ()>(()));
        // Each text is read in two forms.
        assert_eq!(times("a1b2c3d4"), Ok(2));
        assert_eq!(times("a1b2c3d4 and a1b2c3d4, a1b2c3d"), Ok(4));
        // An error of the question ends the search.
        assert_eq!(
            s.times(&Read::new("a long text"), 1, &|| Err("over")),
            Err("over")
        );
    }

    #[test]
    fn a_private_key_is_known_by_its_body() {
        let first = "MadeUpFirstLineThatEveryKeyShares000";
        let rest = "MadeUpSecondLine11112222\nMadeUpThirdLine33334444";
        let mut s = Secrets::default();
        assert!(s.private_key(&format!(
            "-----BEGIN RSA PRIVATE KEY-----\n{first}\n{rest}\n-----END RSA PRIVATE KEY-----"
        )));
        assert!(s.stand_in(rest));
        assert!(s.stand_in("Line3333 4444") || s.stand_in("UpThirdLine33334444"));
        assert!(!s.stand_in(first));
        assert!(!s.stand_in("-----BEGIN RSA PRIVATE KEY-----"));
    }
}
