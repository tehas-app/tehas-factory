//! The secret values of the host, for a program that is given their sums and
//! not the values: the MCP server's container. A value is hidden wherever its
//! bytes stand in the text, as the host's mask hides it.
//!
//! The line the host gives is the salt, then one word per value:
//! `<bytes>:<filter>:<sum>`, `<bytes>:<filter>:<sum>:line` for a line of a
//! value of several lines, which only the mask of a log's lines hides, and
//! `<bytes>:<filter>:<sum>:form` for a value of several lines with other line
//! ends or as JSON writes it, which is searched for apart from the values. The
//! sum is SHA-256 of the salt and the value. The filter is 16 bits of a
//! rolling hash of the value, so the text is read once per length and only a
//! window that passes the filter is summed.

use sha2::{Digest, Sha256};
use std::collections::HashSet;

const SALT_BYTES: usize = 16;
// More values than a host has settings and model keys. Each value is one,
// and so is each line of a value of several lines; its other forms are in the
// line only while they fit. line writes every value, and parse refuses a line
// of more, so the program it is given to does not start.
pub(super) const MOST_SUMS: usize = 512;
// The kernel's bound on one environment string (MAX_ARG_STRLEN): no setting
// is longer.
pub(super) const LONGEST_VALUE: usize = 131_072;

pub struct Sums {
    salt: Vec<u8>,
    base: u64,
    // The longest first, so a value that holds another is hidden whole.
    lengths: Vec<Length>,
}

struct Length {
    bytes: usize,
    filter: Box<[u64; 1024]>,
    sums: HashSet<[u8; 32]>,
    // The sums of the lines of values of several lines.
    lines: HashSet<[u8; 32]>,
    // The sums of the other forms of the values.
    forms: HashSet<[u8; 32]>,
}

// What is looked for: the values, the values and their lines, or their forms.
#[derive(Clone, Copy)]
enum Of {
    Whole,
    Lines,
    Forms,
}

impl Length {
    fn may_hold(&self, fp: u16) -> bool {
        self.filter[usize::from(fp >> 6)] & (1 << (fp & 63)) != 0
    }

    fn holds(&self, s: &[u8; 32], of: Of) -> bool {
        match of {
            Of::Whole => self.sums.contains(s),
            Of::Lines => self.sums.contains(s) || self.lines.contains(s),
            Of::Forms => self.forms.contains(s),
        }
    }

    fn has(&self, of: Of) -> bool {
        match of {
            Of::Whole => !self.sums.is_empty(),
            Of::Lines => !self.sums.is_empty() || !self.lines.is_empty(),
            Of::Forms => !self.forms.is_empty(),
        }
    }
}

// The base of the rolling hash comes from the salt, so the filter of a value
// differs from one start of the server to the next. Odd, so no byte is lost.
fn base_of(salt: &[u8]) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&salt[..8]);
    u64::from_le_bytes(b) | 1
}

fn roll(base: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |h, b| {
        h.wrapping_mul(base).wrapping_add(u64::from(*b))
    })
}

fn filter(h: u64) -> u16 {
    (h >> 48) as u16
}

fn sum(salt: &[u8], bytes: &[u8]) -> [u8; 32] {
    let mut s = Sha256::new();
    s.update(salt);
    s.update(bytes);
    s.finalize().into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// The line of the values for a program that must not hold them. Every value
/// is written: a value over the longest, or more values than the most, make
/// a line that parse refuses, and a program refused its line does not start.
#[cfg(test)]
pub fn line(values: &[String], lines: &[String], salt: &[u8]) -> String {
    line_with(values, lines, &[], salt)
}

/// The same with the other forms of the values, which count alike.
pub fn line_with(values: &[String], lines: &[String], forms: &[String], salt: &[u8]) -> String {
    let base = base_of(salt);
    let mut words = vec![hex(salt)];
    let marked = values
        .iter()
        .map(|v| (v, ""))
        .chain(lines.iter().map(|v| (v, LINE_MARK)))
        .chain(forms.iter().map(|v| (v, FORM_MARK)));
    for (v, mark) in marked.filter(|(v, _)| !v.is_empty()) {
        let b = v.as_bytes();
        words.push(format!(
            "{}:{:04x}:{}{mark}",
            b.len(),
            filter(roll(base, b)),
            hex(&sum(salt, b))
        ));
    }
    words.join(" ")
}

// The end of the word of a line of a value of several lines, which only the
// mask of a log's lines hides.
const LINE_MARK: &str = ":line";
// The end of the word of another form of a value, which is searched for apart
// from the values.
const FORM_MARK: &str = ":form";

/// How many whole values the line has, beside the lines of values of several.
pub fn values_in(line: &str) -> usize {
    let words = line.split(' ').skip(1);
    words.filter(|word| !word.ends_with(LINE_MARK)).count()
}

/// The line read back. It names what is wrong and never echoes a word.
pub fn parse(line: &str) -> Result<Sums, String> {
    let mut words = line.split(' ');
    let salt = words
        .next()
        .and_then(unhex)
        .filter(|s| s.len() == SALT_BYTES)
        .ok_or("the salt is not 32 hex digits")?;
    let base = base_of(&salt);
    let mut lengths: Vec<Length> = Vec::new();
    for (i, word) in words.enumerate() {
        if i == MOST_SUMS {
            return Err(format!("more than {MOST_SUMS} values"));
        }
        let bad = || format!("value {} is not <bytes>:<filter>:<sum>[:line|:form]", i + 1);
        let mut parts = word.split(':');
        let (Some(n), Some(fp), Some(s), mark, None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(bad());
        };
        let of = match mark {
            None => Of::Whole,
            Some(m) if m == &LINE_MARK[1..] => Of::Lines,
            Some(m) if m == &FORM_MARK[1..] => Of::Forms,
            Some(_) => return Err(bad()),
        };
        let bytes = n
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=LONGEST_VALUE).contains(n))
            .ok_or_else(bad)?;
        let fp = Some(fp)
            .filter(|f| f.len() == 4)
            .and_then(|f| u16::from_str_radix(f, 16).ok())
            .ok_or_else(bad)?;
        let s: [u8; 32] = unhex(s).and_then(|s| s.try_into().ok()).ok_or_else(bad)?;
        let at = match lengths.iter().position(|l| l.bytes == bytes) {
            Some(at) => at,
            None => {
                lengths.push(Length {
                    bytes,
                    filter: Box::new([0; 1024]),
                    sums: HashSet::new(),
                    lines: HashSet::new(),
                    forms: HashSet::new(),
                });
                lengths.len() - 1
            }
        };
        let l = &mut lengths[at];
        l.filter[usize::from(fp >> 6)] |= 1 << (fp & 63);
        match of {
            Of::Whole => l.sums.insert(s),
            Of::Lines => l.lines.insert(s),
            Of::Forms => l.forms.insert(s),
        };
    }
    lengths.sort_by_key(|l| std::cmp::Reverse(l.bytes));
    Ok(Sums {
        salt,
        base,
        lengths,
    })
}

impl Sums {
    /// The bytes of the longest value, in any form.
    pub fn longest(&self) -> usize {
        self.lengths.iter().map(|l| l.bytes).max().unwrap_or(0)
    }

    /// The bytes of the longest value as it was given.
    pub fn longest_given(&self) -> usize {
        let given = self.lengths.iter().filter(|l| l.has(Of::Lines));
        given.map(|l| l.bytes).max().unwrap_or(0)
    }

    /// The byte windows of the text whose sums it was given: every window
    /// whose sums match, of every length, the longer values' windows first,
    /// so the text rebuilt from them hides a value that holds another
    /// whole. A window may start inside an earlier window of its own length:
    /// the hide that reads these windows merges overlapping ones into their
    /// union. The text must have its format characters stripped first, as
    /// mask_with does: a value is summed without them. `lines` names the
    /// lines of values of several lines among the windows too, as the mask
    /// of a log's lines does.
    pub fn spans(&self, text: &str, lines: bool) -> Vec<std::ops::Range<usize>> {
        self.of(text, if lines { Of::Lines } else { Of::Whole })
    }

    /// The same for the other forms of the values, and nothing else.
    pub fn form_spans(&self, text: &str) -> Vec<std::ops::Range<usize>> {
        self.of(text, Of::Forms)
    }

    fn of(&self, text: &str, of: Of) -> Vec<std::ops::Range<usize>> {
        let mut spans = Vec::new();
        for l in self.lengths.iter().filter(|l| l.has(of)) {
            self.windows(l, text, of, &mut spans);
        }
        spans
    }

    fn windows(&self, l: &Length, text: &str, of: Of, spans: &mut Vec<std::ops::Range<usize>>) {
        let b = text.as_bytes();
        let n = l.bytes;
        if b.len() < n {
            return;
        }
        let top = self.base.wrapping_pow((n - 1) as u32);
        let mut h = roll(self.base, &b[..n]);
        let mut i = 0;
        loop {
            // The bytes of a value are whole characters, so a window that
            // starts or ends inside one is no value; the check keeps a slice
            // of the text from panicking all the same.
            if l.may_hold(filter(h))
                && text.is_char_boundary(i)
                && text.is_char_boundary(i + n)
                && l.holds(&sum(&self.salt, &b[i..i + n]), of)
            {
                spans.push(i..i + n);
            }
            if i + n >= b.len() {
                break;
            }
            h = h
                .wrapping_sub(u64::from(b[i]).wrapping_mul(top))
                .wrapping_mul(self.base)
                .wrapping_add(u64::from(b[i + n]));
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hex, line, parse, values_in};

    // The sums' hide the mask builds from the spans, so these laws pin the
    // text the production sums' hide writes.
    trait Hide {
        fn hide(&self, text: &str, lines: bool) -> String;
    }

    impl Hide for super::Sums {
        fn hide(&self, text: &str, lines: bool) -> String {
            crate::mask::hide_sums(self, text, lines)
        }
    }

    const SALT: [u8; 16] = *b"0123456789abcdef";

    fn values(given: &[&str]) -> Vec<String> {
        given.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn a_value_is_hidden_wherever_it_stands_and_its_line_does_not_hold_it() {
        let value = "Zq9xLm2Pw8RtYb4K";
        let given = line(&values(&[value]), &[], &SALT);
        assert!(!given.contains(value));
        let sums = parse(&given).unwrap();
        assert_eq!(sums.hide(value, false), "***");
        assert_eq!(
            sums.hide(&format!("key {value}\tx{value}y {value}{value}"), false),
            "key ***\tx***y ***"
        );
        assert_eq!(sums.hide("Zq9xLm2Pw8RtYb4", false), "Zq9xLm2Pw8RtYb4");
        assert_eq!(sums.hide("", false), "");
        assert_eq!(sums.hide("é ü Zq9xLm2Pw8RtYb4K é", false), "é ü *** é");
    }

    #[test]
    fn the_spans_of_a_sum_are_the_windows_of_its_values() {
        let sums = parse(&line(
            &values(&["Zq9xLm2Pw8RtYb4K", "Kq9xWm2Pw8RtYb5L"]),
            &[],
            &SALT,
        ))
        .unwrap();
        let text = "key Zq9xLm2Pw8RtYb4K and Kq9xWm2Pw8RtYb5L end";
        let spans = sums.spans(text, false);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_eq!(&text[spans[0].clone()], "Zq9xLm2Pw8RtYb4K");
        assert_eq!(&text[spans[1].clone()], "Kq9xWm2Pw8RtYb5L");
        // The rebuilt hide writes each window as a star run, the text
        // beside them as it came.
        assert_eq!(sums.hide(text, false), "key *** and *** end");
    }

    #[test]
    fn a_line_of_a_value_is_hidden_by_the_mask_of_lines_alone() {
        let given = line(
            &values(&["Zq9xLm2Pw8RtYb4K"]),
            &values(&["Wn3Hd7Fs1Gc5Jv8T"]),
            &SALT,
        );
        let sums = parse(&given).unwrap();
        let text = "a Zq9xLm2Pw8RtYb4K b Wn3Hd7Fs1Gc5Jv8T c";
        assert_eq!(sums.hide(text, false), "a *** b Wn3Hd7Fs1Gc5Jv8T c");
        assert_eq!(sums.hide(text, true), "a *** b *** c");
        let (_, word) = given.rsplit_once(' ').unwrap();
        let other = word.replace(":line", ":lines");
        assert!(parse(&format!("{} {other}", hex(&SALT))).is_err());
    }

    #[test]
    fn the_longer_of_two_values_is_hidden_whole() {
        let sums = parse(&line(&values(&["abcdefgh", "abcdefghijkl"]), &[], &SALT)).unwrap();
        assert_eq!(sums.hide("<abcdefghijkl> <abcdefgh>", false), "<***> <***>");
    }

    #[test]
    fn a_line_of_another_salt_hides_nothing() {
        let mut other = SALT;
        other[0] ^= 1;
        let given = line(&values(&["Zq9xLm2Pw8RtYb4K"]), &[], &other);
        let words: Vec<&str> = given.split(' ').collect();
        let forged = format!("{} {}", super::hex(&SALT), words[1]);
        let sums = parse(&forged).unwrap();
        assert_eq!(sums.hide("Zq9xLm2Pw8RtYb4K", false), "Zq9xLm2Pw8RtYb4K");
    }

    #[test]
    fn no_values_is_a_salt_alone_and_hides_nothing() {
        let given = line(&[], &[], &SALT);
        assert_eq!(given.len(), 32);
        assert_eq!(parse(&given).unwrap().hide("text", false), "text");
    }

    /// The harm: a start that hides nothing reads as one that hides something.
    #[test]
    fn the_values_of_a_line_are_counted_without_the_salt_and_the_marked_ones() {
        assert_eq!(values_in(&line(&[], &[], &SALT)), 0);
        let (two, one) = (values(&["Zq9xLm2Pw8RtYb4K", "Hq7vNc3Xs9Jd2Wr5"]), 1);
        assert_eq!(values_in(&line(&two, &two[..one], &SALT)), 2);
    }

    #[test]
    fn a_bad_line_is_refused_and_named_without_its_words() {
        let good = line(&values(&["Zq9xLm2Pw8RtYb4K"]), &[], &SALT);
        let (salt, word) = good.split_once(' ').unwrap();
        assert!(parse("").is_err());
        assert!(parse("abc").is_err());
        assert!(parse(&salt[..30]).is_err());
        for bad in [
            "x".to_string(),
            "16:zzzz:00".to_string(),
            format!("0{}", &word[2..]),
            format!("{word}:1"),
            format!("131073:{}", word.split_once(':').unwrap().1),
        ] {
            let said = parse(&format!("{salt} {bad}")).map(|_| ()).unwrap_err();
            assert_eq!(said, "value 1 is not <bytes>:<filter>:<sum>[:line|:form]");
        }
        let many = vec![word; 513].join(" ");
        assert!(parse(&format!("{salt} {many}")).is_err());
    }

    // A value of `n` bytes, the first ones its own.
    fn value(n: usize, own: usize) -> String {
        format!("{own:06}{}", "Kd7Wq2Lm9Xs4".repeat(n / 12 + 1))[..n].to_string()
    }

    #[test]
    fn a_value_up_to_the_longest_is_sent_and_hidden() {
        for n in [10_000, 131_072] {
            let v = value(n, 1);
            let sums = parse(&line(std::slice::from_ref(&v), &[], &SALT)).unwrap();
            assert_eq!(sums.hide(&format!("<{v}>"), false), "<***>", "{n}");
        }
    }

    #[test]
    fn more_values_than_the_most_are_all_written_and_refused() {
        let many: Vec<String> = (0..600).map(|n| value(40, n)).collect();
        let given = line(&many, &[], &SALT);
        assert_eq!(given.split(' ').count(), 601);
        assert_eq!(
            parse(&given).map(|_| ()).unwrap_err(),
            "more than 512 values"
        );
    }

    #[test]
    fn a_value_over_the_longest_is_written_and_refused() {
        let given = line(&[value(131_073, 1)], &[], &SALT);
        assert_eq!(given.split(' ').count(), 2);
        assert_eq!(
            parse(&given).map(|_| ()).unwrap_err(),
            "value 1 is not <bytes>:<filter>:<sum>[:line|:form]"
        );
    }
}
