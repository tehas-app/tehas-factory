//! Logs should hold no secret. This is for the day one does: what has the shape
//! of a token is not recorded and not uploaded. The store and the mask share
//! the one list of shapes, so what the mask hides and what the check refuses
//! are the same tokens. The rule of which setting names hold a secret is here
//! too, for the same reason.

/// The words a setting's name holds, in any case, when its value is a secret.
pub const NAME_WORDS: [&str; 6] = ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "KEY", "CREDENTIAL"];

/// The time-and-speaker columns of a console entry line: the width the
/// formatter pads the first line to and indents the further lines by, and
/// the floor of the prefix the mask strips before it judges a body line.
/// The one owner of the layout's width, accepted by name in review. #4030.
pub const ENTRY_PREFIX_COLUMNS: usize = 20;

/// Whether a setting's name says its value is a secret. The one rule: the
/// mask and anything else that asks use this.
pub fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    NAME_WORDS.iter().any(|w| name.contains(w))
}

fn run_of(b: &[u8], from: usize, keep: impl Fn(u8) -> bool) -> usize {
    b.get(from..)
        .map_or(0, |t| t.iter().take_while(|&&c| keep(c)).count())
}

fn alnum(c: u8) -> bool {
    c.is_ascii_alphanumeric()
}

fn base64url(c: u8) -> bool {
    alnum(c) || c == b'_' || c == b'-'
}

/// The type words and the end of a private key's header or footer whose words
/// start at `from`, just past its opening dashes: the words, then
/// `PRIVATE KEY-----`, or the armor of a PGP key, which repeats the words and
/// adds `BLOCK`; the old armor says `SECRET` for `PRIVATE`. #4111.
fn key_line(b: &[u8], from: usize) -> Option<(&[u8], usize)> {
    let end = from + run_of(b, from, |c| c.is_ascii_uppercase() || c == b' ');
    let words = &b[from..end];
    let closed = words.ends_with(b"PRIVATE KEY")
        || words.ends_with(b"PRIVATE KEY BLOCK")
        || words.ends_with(b"SECRET KEY BLOCK");
    (closed && b[end..].starts_with(b"-----")).then_some((words, end + 5))
}

/// The type words and the end of a live private key header at `i`, unless the
/// mask has already hidden the block behind it.
fn key_header(b: &[u8], i: usize) -> Option<(&[u8], usize)> {
    let (words, keep) = key_line(b, i + 11)?;
    (!b[keep..].starts_with(b"***")).then_some((words, keep))
}

/// The end of the footer of the block whose header carried these type words:
/// the first footer marker at or after `from`, when its words are the
/// header's own. A marker whose words make no footer is no footer, and a
/// footer of another type is no footer either: either way the block runs on,
/// to the end if nothing of its own type closes it. The one scan behind the
/// whole-string rule and the line rule. #4056: an EC header closed by an RSA
/// footer was the hole, the key after that footer the leak.
fn block_footer(b: &[u8], from: usize, words: &[u8]) -> Option<usize> {
    (from..b.len())
        .find(|&j| b[j..].starts_with(b"-----END "))
        .and_then(|j| key_line(b, j + 9))
        .filter(|(foot, _)| *foot == words)
        .map(|(_, end)| end)
}

/// A line as the mask reads it, without its format characters: the line
/// rule decides a block on it, for every reader that reads line by line.
#[cfg(feature = "mask")]
fn as_read(s: &str) -> std::borrow::Cow<'_, str> {
    if s.chars().any(crate::mask::is_format) {
        s.chars().filter(|c| !crate::mask::is_format(*c)).collect()
    } else {
        s.into()
    }
}

/// Whether `s` holds a private key header whose footer is not in it: a line
/// that opens a block continuing past itself. The question of
/// [`open_block_label`], asked without its words.
#[cfg(feature = "mask")]
pub fn open_block(s: &str) -> bool {
    open_block_label(s).is_some()
}

/// The type words of the header that opens a block on `s`: a header whose
/// footer of its own words is not on the line. A footer of another type does
/// not close it, as the whole-string rule agrees: the block of #4056. A
/// header the whole-string rule has already hidden behind stars opens a block
/// when the stars end the line: the mask at write time saw only its entry,
/// and the key may go on in a later one. Stars with text after them are a key
/// the rule closed within its entry, and open nothing. A key the rule closed
/// whole inside one entry is stored as a header and stars just like a
/// header-only entry, so it opens a block as well: the line rule cannot tell
/// it from a key that goes on, and the extra muting is the conservative
/// direction. The shape stays here, beside the whole-string rule of `at`.
/// #4019. The events answer of the MCP server carries a block from line to
/// line with it. #4110.
#[cfg(feature = "mask")]
pub fn open_block_label(s: &str) -> Option<String> {
    let s = as_read(s);
    let b = s.as_bytes();
    (0..b.len())
        .find_map(|i| {
            if !b[i..].starts_with(b"-----BEGIN ") {
                return None;
            }
            let (words, keep) = key_line(b, i + 11)?;
            match b[keep..].strip_prefix(b"***") {
                Some(rest) if rest.iter().all(u8::is_ascii_whitespace) => Some(words),
                Some(_) => None,
                None if block_footer(b, keep, words).is_some() => None,
                None => Some(words),
            }
        })
        .map(|words| String::from_utf8_lossy(words).into_owned())
}

/// The type words of the first footer marker on `s`, when the marker is a
/// footer and no live header stands before it on the line: the reader asks
/// whether these are the words of the block it found open. A marker whose
/// words make no footer is no footer at all, a footer of another type is no
/// footer of this block, and a footer sharing its line with a live header
/// belongs to that header's own line: either way the open block runs on, as
/// the whole-string rule's scan answers the same. The footer of a block the
/// reader did not find open answers through [`block_end`], which has no
/// header's words to compare with. #4056.
#[cfg(feature = "mask")]
pub fn line_footer(s: &str) -> Option<String> {
    let s = as_read(s);
    let b = s.as_bytes();
    let j = (0..b.len()).find(|&j| b[j..].starts_with(b"-----END "))?;
    let (words, _) = key_line(b, j + 9)?;
    let live_before =
        (0..j).any(|k| b[k..].starts_with(b"-----BEGIN ") && key_header(b, k).is_some());
    (!live_before).then_some(String::from_utf8_lossy(words).into_owned())
}

/// Whether `s` holds the footer of a private key block. A footer with a
/// live header before it on the line belongs to that block's own line, the
/// whole-string rule's; only an orphan footer answers true here. #4019. The
/// events answer of the MCP server carries a block from line to line with
/// it. #4110. The end of a footer after the mask's stars is a footer too:
/// the stars stand where its start was.
#[cfg(feature = "mask")]
pub fn block_end(s: &str) -> bool {
    let s = as_read(s);
    let b = s.as_bytes();
    let whole = (0..b.len()).any(|i| {
        b[i..].starts_with(b"-----END ")
            && key_line(b, i + 9).is_some()
            && !(0..i).any(|j| b[j..].starts_with(b"-----BEGIN ") && key_header(b, j).is_some())
    });
    whole
        || s.rfind("***")
            .is_some_and(|at| footer_end(s[at + 3..].trim_end()))
}

/// Whether `s` is the end of a footer marker, from one of its closing
/// dashes back to the whole marker: the dashes alone, or type words that
/// end as a key's do and the five dashes, after what is left of `-----END `.
#[cfg(feature = "mask")]
fn footer_end(s: &str) -> bool {
    let words = s.trim_end_matches('-');
    let dashes = s.len() - words.len();
    if words.is_empty() {
        return (1..=5).contains(&dashes);
    }
    let bare = words.trim_start_matches('-');
    let words = match words.len() - bare.len() {
        0 => bare,
        1..=5 => match bare.strip_prefix("END ") {
            Some(w) => w,
            None => return false,
        },
        _ => return false,
    };
    let ends = ["PRIVATE KEY", "PRIVATE KEY BLOCK", "SECRET KEY BLOCK"];
    dashes == 5
        && words.bytes().all(|c| c.is_ascii_uppercase() || c == b' ')
        && ends
            .iter()
            .any(|e| e.ends_with(words) || words.ends_with(e))
}

/// Whether `s` looks like a private key's body line: the base64 alphabet
/// with its padding, nothing else, and at least sixteen of them: a body
/// line of a key is long, an ordinary short word is not. Leading blanks,
/// the console line's time-and-speaker prefix, and trailing blanks are
/// taken off first, so an entry's own first line with its time and speaker,
/// an indented further line, and a CR-terminated file line all read as
/// body. A window that starts inside a key leads with lines like these,
/// and a plain line ends the run. #4019.
/// A line number a tool printed before the line is taken off too. A key's
/// own header lines, Proc-Type and DEK-Info, are lines of its body. After a
/// body line, `after_body`, a shorter line that ends in the padding is the
/// body's last line.
#[cfg(feature = "mask")]
pub(crate) fn key_body_line(s: &str, after_body: bool) -> bool {
    let s = without_line_number(strip_console_prefix(s.trim_start())).trim_end();
    let b = s.as_bytes();
    let base64 = !b.is_empty()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='));
    base64 && (b.len() >= 16 || after_body && s.ends_with('='))
        || s.starts_with("Proc-Type: ")
        || s.starts_with("DEK-Info: ")
}

/// `s` without a line number a tool printed before it: digits, then a tab,
/// or a colon and at most one space.
#[cfg(feature = "mask")]
fn without_line_number(s: &str) -> &str {
    let t = s.trim_start();
    let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() == t.len() {
        return s;
    }
    rest.strip_prefix('\t')
        .or_else(|| rest.strip_prefix(": "))
        .or_else(|| rest.strip_prefix(':'))
        .unwrap_or(s)
}

/// `s` with the console entry line's time and speaker taken off: the line
/// must open like the formatter writes one, two columns of digits with
/// colons and a space. The formatter pads the time-and-speaker field with
/// spaces to one short of its columns and writes its one space there, so
/// the text of every speaker it writes stands at the columns and is judged
/// from them: the indented speakers, "  result" and "  ! error", open with
/// spaces and their first space is no separator. A non-blank at the
/// columns is a speaker over its column, which stands past them with its
/// text: the text is judged after the first space past the columns, so a
/// long speaker leaves nothing in front of it. Stripping can only mute
/// more, never less: the formatter's own body lines are always judged
/// whole, and a time-shaped line is no body line of its own, ':' being no
/// base64. A line that does not open so is returned as it came: a plain
/// log line stays plain. #4030.
#[cfg(feature = "mask")]
fn strip_console_prefix(s: &str) -> &str {
    let b = s.as_bytes();
    let time = b.len() >= 9
        && b[..2].iter().all(u8::is_ascii_digit)
        && b[2] == b':'
        && b[3..5].iter().all(u8::is_ascii_digit)
        && b[5] == b':'
        && b[6..8].iter().all(u8::is_ascii_digit)
        && b[8] == b' ';
    if !time {
        return s;
    }
    if b.get(ENTRY_PREFIX_COLUMNS - 1) == Some(&b' ') {
        return &s[ENTRY_PREFIX_COLUMNS..];
    }
    let after_speaker = b[9..]
        .iter()
        .position(|c| *c == b' ')
        .map_or(b.len(), |p| 9 + p);
    let text = b[after_speaker..]
        .iter()
        .position(|c| *c != b' ')
        .map_or(b.len(), |p| after_speaker + p);
    if text >= ENTRY_PREFIX_COLUMNS {
        &s[text..]
    } else {
        s
    }
}

/// The runs `at` has read in one scan of a text, the last one for each place
/// in `at` that reads a run: where it starts and where it ends. A scan asks
/// from left to right, so a run is read once however many tokens start
/// inside it, and a scan stays linear in the length of the text.
#[derive(Default)]
struct Runs([Option<(usize, usize)>; 9]);

impl Runs {
    /// The length of the run of `keep` at `from`, as `run_of` gives it, read
    /// for the place `site` of `at`.
    fn of(&mut self, b: &[u8], site: usize, from: usize, keep: impl Fn(u8) -> bool) -> usize {
        self.read(site, from, || run_of(b, from, keep))
    }

    /// The length of the run of a provider key's alphabet at `from`, for
    /// the place of `sk-`, and the first key's row in it, for the place of
    /// the glued body: one pass reads the rows up to that row and the run
    /// on from it.
    fn key(&mut self, b: &[u8], from: usize) -> usize {
        let mut row = None;
        let n = self.read(2, from, || {
            let r = to_key_row(b, from);
            row = Some(r);
            r + run_of(b, from + r, base64url)
        });
        if let Some(r) = row {
            self.0[8] = Some((from, from + r));
        }
        n
    }

    /// The distance from `from` to the place `read` finds from it, for the
    /// place `site` of `at`. A place `read` finds from `from` it finds from
    /// each place up to it, so an ask from there is answered without reading.
    fn read(&mut self, site: usize, from: usize, read: impl FnOnce() -> usize) -> usize {
        match self.0[site] {
            Some((start, end)) if start <= from && from <= end => end - from,
            _ => {
                let n = read();
                self.0[site] = Some((from, from + n));
                n
            }
        }
    }
}

/// The distance from `from` to the start of the first key's row at or after
/// it, or to the end of the run of a provider key's alphabet when none stands
/// there. A key's row is a row of letters and digits that a provider key's
/// body holds and a word does not: at least 21 long, or at least 12 long with
/// a capital and a digit in it. Each byte is read once, and a row is a key's
/// as soon as the part read of it is.
fn to_key_row(b: &[u8], from: usize) -> usize {
    let t = b.get(from..).unwrap_or_default();
    let (mut row, mut upper, mut digit) = (0, false, false);
    for (k, &c) in t.iter().enumerate() {
        if !alnum(c) {
            if !base64url(c) {
                return k;
            }
            (row, upper, digit) = (k + 1, false, false);
            continue;
        }
        upper |= c.is_ascii_uppercase();
        digit |= c.is_ascii_digit();
        let n = k + 1 - row;
        if n >= 21 || (n >= 12 && upper && digit) {
            return row;
        }
    }
    t.len()
}

/// The token that starts at `i`: where its kept prefix ends and where it ends.
/// A GitHub token, a provider key (`sk-`), a Slack token, an AWS key id, a JWT
/// and a private key block. A token is a token whatever comes before it, as a
/// URL-encoded one follows a letter or a digit. A provider key glued to a
/// letter or a digit is one when its body, the run of its alphabet after
/// `sk-` or after `sk-proj-`, is a key's: at least 20 long, holding a key's
/// row, as `to_key_row` reads one. Another body ends words such as task- and
/// risk-free, and stays.
fn at(b: &[u8], i: usize, runs: &mut Runs) -> Option<(usize, usize)> {
    let t = &b[i..];
    let token = |keep: usize, n: usize, least: usize| (n >= least).then_some((keep, keep + n));
    if t.len() >= 4 && t.starts_with(b"gh") && b"pousr".contains(&t[2]) && t[3] == b'_' {
        return token(i + 4, runs.of(b, 0, i + 4, alnum), 16);
    }
    if t.starts_with(b"github_pat_") {
        let n = runs.of(b, 1, i + 11, |c| alnum(c) || c == b'_');
        return token(i + 11, n, 16);
    }
    if t.starts_with(b"sk-") {
        let n = runs.key(b, i + 3);
        if i == 0 || !alnum(b[i - 1]) {
            return token(i + 3, n, 20);
        }
        let end = i + 3 + n;
        let body = if t[3..].starts_with(b"proj-") {
            i + 8
        } else {
            i + 3
        };
        // The first key's row at or after the body, mostly found by the read
        // of the run. The body starts after a `-`, so its rows are whole.
        let row = body + runs.read(8, body, || to_key_row(b, body));
        return (end >= body + 20 && row < end).then_some((i + 3, end));
    }
    if t.len() >= 5 && t.starts_with(b"xox") && b"abprs".contains(&t[3]) && t[4] == b'-' {
        let n = runs.of(b, 3, i + 5, |c| alnum(c) || c == b'-');
        return token(i + 5, n, 10);
    }
    if t.starts_with(b"AKIA") {
        let n = runs.of(b, 4, i + 4, |c| {
            c.is_ascii_digit() || c.is_ascii_uppercase()
        });
        return token(i + 4, n, 16);
    }
    if t.starts_with(b"eyJ") {
        // A header and a payload, each a JSON object in base64url, and the
        // signature when there is one.
        let head = runs.of(b, 5, i + 3, base64url);
        let dot = i + 3 + head;
        if head < 8 || !b[dot..].starts_with(b".eyJ") {
            return None;
        }
        let body = runs.of(b, 6, dot + 4, base64url);
        if body < 8 {
            return None;
        }
        let mut end = dot + 4 + body;
        if b.get(end) == Some(&b'.') {
            end += 1 + runs.of(b, 7, end + 1, base64url);
        }
        return Some((i + 3, end));
    }
    if t.starts_with(b"-----BEGIN ") {
        // The block to its footer, or to the end of the text when no footer
        // of the header's own words is in it: a footer of another type does
        // not close it, and the key behind that footer hides too. #4056. A
        // header followed by `***` is one the mask has already hidden.
        let (words, keep) = key_header(b, i)?;
        let end = block_footer(b, keep, words).unwrap_or(b.len());
        return Some((keep, end));
    }
    None
}

/// Each token in `b`, in order and apart: where it starts, where its kept
/// prefix ends and where it ends. The key blocks are found first, by a scan
/// of their own, and the other shapes in the text between them.
pub fn tokens(b: &[u8]) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while i < b.len() {
        let block = b[i..]
            .starts_with(b"-----BEGIN ")
            .then(|| at(b, i, &mut Runs::default()))
            .flatten();
        match block {
            Some((keep, end)) => {
                found.extend(shapes(&b[..i], from));
                found.push((i, keep, end));
                from = end.max(i + 1);
                i = from;
            }
            None => i += 1,
        }
    }
    found.extend(shapes(b, from));
    found
}

// The tokens of the other shapes in `b` from `from`, which ends where the
// next key block starts. A token takes every token that starts inside it and
// ends past it, so tokens glued to one another are hidden whole.
fn shapes(b: &[u8], from: usize) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    let mut runs = Runs::default();
    let mut i = from;
    while i < b.len() {
        match at(b, i, &mut runs) {
            Some((keep, mut end)) => {
                let mut j = i + 1;
                while j < end {
                    if let Some((_, e)) = at(b, j, &mut runs) {
                        end = end.max(e);
                    }
                    j += 1;
                }
                found.push((i, keep, end));
                i = end.max(i + 1);
            }
            None => i += 1,
        }
    }
    found
}

/// Whether `b` holds a token of one of the shapes.
pub fn secret(b: &[u8]) -> bool {
    let mut runs = Runs::default();
    (0..b.len()).any(|i| at(b, i, &mut runs).is_some())
}

/// `s` with each token written as its prefix and `***`.
pub fn hide(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut from = 0;
    for (_, keep, end) in tokens(s.as_bytes()) {
        // Every shape starts and ends at an ASCII byte, so both are character
        // boundaries.
        out.push_str(&s[from..keep]);
        out.push_str("***");
        from = end;
    }
    out.push_str(&s[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";

    #[test]
    fn the_shapes_are_seen() {
        for shape in [
            format!("push with ghp_{} failed", "a".repeat(36)),
            format!("github_pat_{}", "a".repeat(22)),
            format!("{{\"apiKey\":\"sk-{}\"}}", "b".repeat(24)),
            format!("xoxb-{}", "1".repeat(10)),
            "AKIAABCDEFGH12345678".to_string(),
            "-----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
            "-----BEGIN PGP PRIVATE KEY BLOCK-----".to_string(),
            "-----BEGIN PGP SECRET KEY BLOCK-----".to_string(),
            format!("jwt {JWT} expired"),
        ] {
            assert!(secret(shape.as_bytes()), "{shape}");
        }
    }

    #[test]
    fn a_word_at_the_start_of_a_line_counts_as_grep_counts_it() {
        assert!(secret(format!("x\nsk-{}", "b".repeat(20)).as_bytes()));
    }

    #[test]
    fn an_ordinary_log_is_not_taken_for_a_secret() {
        for line in [
            "the ghp_ prefix and sk-short are words here",
            "check disk-usage-of-the-container-first",
            r#"{"branch":"task-1234-add-the-login-page"}"#,
            "eyJhbGciOiJIUzI1NiJ9.e30.abc",
            "-----BEGIN PUBLIC KEY-----",
        ] {
            assert!(!secret(line.as_bytes()), "{line}");
        }
    }

    #[test]
    fn hide_keeps_the_prefix_and_the_text_around() {
        assert_eq!(
            hide("slack xoxb-1234-abcdefgh said no"),
            "slack xoxb-*** said no"
        );
        assert_eq!(
            hide("aws AKIAABCDEFGHIJKLMNOP denied"),
            "aws AKIA*** denied"
        );
        assert_eq!(hide(&format!("jwt {JWT} expired")), "jwt eyJ*** expired");
        assert_eq!(hide("é ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ é"), "é ghp_*** é");
    }

    #[test]
    fn hide_takes_a_private_key_block_whole() {
        let block =
            "key -----BEGIN RSA PRIVATE KEY-----\nMIIBOgIBAAJB\n-----END RSA PRIVATE KEY----- after";
        assert_eq!(hide(block), "key -----BEGIN RSA PRIVATE KEY-----*** after");
        let cut = "-----BEGIN PRIVATE KEY-----\nMIIBOgIBAAJB\nmore";
        assert_eq!(hide(cut), "-----BEGIN PRIVATE KEY-----***");
    }

    #[test]
    fn hide_takes_a_pgp_private_key_block_whole() {
        // The armor of a PGP secret key: its label ends in `PRIVATE KEY
        // BLOCK`, and the block closes at the footer of the same words. The
        // body is built here, not written out: it is base64 of no shape the
        // mask knows on its own. #4111.
        let body = format!("xcLGBF8{}", "aB3kQ7rT".repeat(8));
        let block = format!(
            "key -----BEGIN PGP PRIVATE KEY BLOCK-----\n\n{body}\n=z9kL\n-----END PGP PRIVATE KEY BLOCK----- after"
        );
        assert!(secret(block.as_bytes()));
        let hidden = hide(&block);
        assert_eq!(hidden, "key -----BEGIN PGP PRIVATE KEY BLOCK-----*** after");
        // Stars close the block: the hidden text holds no token shape again.
        assert!(!secret(hidden.as_bytes()));
        // A block whose footer is not in the text masks to its end.
        let cut = format!("-----BEGIN PGP PRIVATE KEY BLOCK-----\n{body}");
        assert_eq!(hide(&cut), "-----BEGIN PGP PRIVATE KEY BLOCK-----***");
    }

    #[test]
    fn hide_takes_a_pgp_secret_key_block_whole() {
        // The old PGP armor names the block SECRET, not PRIVATE: the same
        // shape, the same hiding. #4111 round 2.
        let body = format!("mQEMA1{}", "aB3kQ7rT".repeat(8));
        let block = format!(
            "key -----BEGIN PGP SECRET KEY BLOCK-----\n\n{body}\n=z9kL\n-----END PGP SECRET KEY BLOCK----- after"
        );
        assert!(secret(block.as_bytes()));
        let hidden = hide(&block);
        assert_eq!(hidden, "key -----BEGIN PGP SECRET KEY BLOCK-----*** after");
        assert!(!secret(hidden.as_bytes()));
    }

    #[cfg(feature = "mask")]
    #[test]
    fn a_pgp_private_key_block_mutes_its_whole_window() {
        // The line rule of the tail readers over the armor: the header
        // opens the block, and the blank line, the base64 body and the
        // checksum line mute through the footer's line. #4111 round 2.
        let body = format!("xcLGBF8{}", "aB3kQ7rT".repeat(8));
        let lines = [
            "-----BEGIN PGP PRIVATE KEY BLOCK-----".to_string(),
            String::new(),
            body,
            "=z9kL".to_string(),
            "-----END PGP PRIVATE KEY BLOCK-----".to_string(),
        ];
        let out = crate::mask::mask_lines(&lines).0;
        assert_eq!(out[0], "-----BEGIN PGP PRIVATE KEY BLOCK-----***");
        assert!(out[1..].iter().all(|l| l == "***"), "{out:?}");
        let joined = out.join("\n");
        assert!(!joined.contains("xcLGBF8"), "{joined}");
        assert!(!joined.contains("=z9kL"), "{joined}");
    }

    #[test]
    fn a_pgp_public_key_block_stands() {
        // The armor's label says PUBLIC: the block is no secret, and the
        // mask leaves every line of it as it came.
        let body = format!("mQINBF4{}", "aB3kQ7rT".repeat(8));
        let block = format!(
            "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\n{body}\n=z9kL\n-----END PGP PUBLIC KEY BLOCK-----"
        );
        assert!(!secret(block.as_bytes()));
        assert_eq!(hide(&block), block);
    }

    #[test]
    fn a_first_footer_that_is_malformed_is_no_footer_at_all() {
        // The whole-string rule reads the first footer marker; if its words
        // are not a footer, there is no footer and the block runs to the
        // end. The line rule must answer the same: no partial second copy.
        let text =
            "-----BEGIN RSA PRIVATE KEY-----\n-----END x\n-----END RSA PRIVATE KEY-----\nMHcCAQEE";
        assert_eq!(hide(text), "-----BEGIN RSA PRIVATE KEY-----***");
    }

    #[test]
    fn a_footer_of_another_type_closes_nothing_and_the_key_hides_on() {
        // #4056. A footer whose type words differ from the header's is no
        // footer of that block: the whole-string rule takes the block to its
        // own footer, or to the end when nothing of its type closes it. A
        // rule that let the RSA words close an EC block printed what stood
        // after that footer: the hole of #4056.
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        for (head, foot) in [
            (
                "-----BEGIN EC PRIVATE KEY-----",
                "-----END RSA PRIVATE KEY-----",
            ),
            (
                "-----BEGIN RSA PRIVATE KEY-----",
                "-----END EC PRIVATE KEY-----",
            ),
            (
                "-----BEGIN PGP PRIVATE KEY BLOCK-----",
                "-----END OPENSSH PRIVATE KEY-----",
            ),
            (
                "-----BEGIN OPENSSH PRIVATE KEY-----",
                "-----END PGP SECRET KEY BLOCK-----",
            ),
        ] {
            let block = format!("key {head}\n{body}\n{foot} after");
            assert!(secret(block.as_bytes()), "{block}");
            let hidden = hide(&block);
            assert_eq!(hidden, format!("key {head}***"));
            // Body, mismatched footer and the text after it all stand behind
            // the stars, and the hidden text keeps no token shape again.
            assert!(!hidden.contains(body), "{hidden}");
            assert!(!hidden.contains("-----END"), "{hidden}");
            assert!(!secret(hidden.as_bytes()), "{hidden}");
            // A footer of the header's own words closes as it always did.
            let matched = format!(
                "key {head}\n{body}\n{}\n{foot} after",
                head.replace("BEGIN", "END")
            );
            assert_eq!(hide(&matched), format!("key {head}***\n{foot} after"));
        }
    }

    #[cfg(feature = "mask")]
    #[test]
    fn the_line_rule_pairs_the_header_and_the_footer_of_an_open_block() {
        // The line rule's questions for a block the reader found open: the
        // header of either type opens, a footer of the open header's own
        // words closes, and a footer of another type does not. #4056.
        assert!(open_block("-----BEGIN EC PRIVATE KEY-----"));
        assert!(open_block("-----BEGIN RSA PRIVATE KEY-----\nMHcCAQEE"));
        // The same header with a footer of other words on its line opens
        // too: that footer closes nothing, and the key may go on below.
        assert!(open_block(
            "-----BEGIN EC PRIVATE KEY----------END RSA PRIVATE KEY-----"
        ));
        assert_eq!(
            open_block_label("-----BEGIN EC PRIVATE KEY-----").as_deref(),
            Some("EC PRIVATE KEY")
        );
        assert_eq!(
            line_footer("-----END RSA PRIVATE KEY-----").as_deref(),
            Some("RSA PRIVATE KEY")
        );
        assert_eq!(
            line_footer("-----END PGP SECRET KEY BLOCK-----").as_deref(),
            Some("PGP SECRET KEY BLOCK")
        );
        // The footer of a block the reader did not find open: an orphan, of
        // any words, still answers through block_end.
        assert!(block_end("-----END RSA PRIVATE KEY-----"));
        assert!(block_end("-----END EC PRIVATE KEY-----"));
        assert!(block_end("-----END PGP PRIVATE KEY BLOCK-----"));
        // A footer that shares its line with a live header belongs to that
        // header's block, of any pair of types: the whole-string rule's own
        // line, not a closing footer and not an orphan.
        assert!(!block_end(
            "-----BEGIN EC PRIVATE KEY----------END RSA PRIVATE KEY-----"
        ));
        assert_eq!(
            line_footer("-----BEGIN EC PRIVATE KEY----------END RSA PRIVATE KEY-----"),
            None
        );
        assert!(!block_end(
            "-----BEGIN RSA PRIVATE KEY-----\nMHcCAQEE\n-----END EC PRIVATE KEY-----"
        ));
    }

    #[cfg(feature = "mask")]
    #[test]
    fn the_end_of_a_footer_after_the_mask_stars_is_a_footer() {
        for line in [
            "Zq9xLm2Pw8RtYb4K***ND RSA PRIVATE KEY-----",
            "Zq9xLm2Pw8RtYb4K***D RSA PRIVATE KEY-----",
            "***-END OPENSSH PRIVATE KEY-----",
            "x***--END RSA PRIVATE KEY-----",
            "***EY-----",
            "x***-",
            "x***-----",
            "12:00:00 log        x***E KEY BLOCK-----",
        ] {
            assert!(block_end(line), "{line}");
        }
        for line in [
            "TOKEN=***",
            "x*** done",
            "x***------",
            "x***ND RSA PUBLIC KEY-----",
            "x***ND RSA PRIVATE KEY----",
            "x-----",
        ] {
            assert!(!block_end(line), "{line}");
        }
    }

    #[cfg(feature = "mask")]
    #[test]
    fn a_masked_header_opens_a_block_a_closed_key_does_not() {
        // Stars at the line's end: the mask at write time saw only this
        // entry, and the key may go on in a later one. The time-and-speaker
        // prefix and an indent stand before the header, not after the stars.
        assert!(open_block("-----BEGIN EC PRIVATE KEY-----***"));
        assert!(open_block(
            "00:00:01 agent      -----BEGIN EC PRIVATE KEY-----***"
        ));
        assert!(open_block(
            "                    -----BEGIN EC PRIVATE KEY-----***\r"
        ));
        // Stars with text after them are the whole-string rule closing a
        // key it saw whole, footer and all, inside its entry.
        assert!(!open_block("-----BEGIN EC PRIVATE KEY-----*** after it"));
        // A live header and footer on one line is the whole-string rule's.
        assert!(!open_block(
            "-----BEGIN EC PRIVATE KEY-----\nMHcCAQEE\n-----END EC PRIVATE KEY-----"
        ));
        // A live header with no footer opens, as it did before.
        assert!(open_block("-----BEGIN EC PRIVATE KEY-----\nMHcCAQEE"));
    }

    #[cfg(feature = "mask")]
    #[test]
    fn a_key_body_line_is_base64_alone() {
        let body_line = key_body_line;
        let key_body_line = |s: &str| body_line(s, false);
        assert!(key_body_line(
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        assert!(key_body_line(
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY="
        ));
        assert!(!key_body_line("the cycle is running"));
        assert!(!key_body_line("-----END EC PRIVATE KEY-----"));
        assert!(!key_body_line(""));
        assert!(!key_body_line("key: MHcCAQEE"));
        // A short ordinary word is not a body: sixteen is the floor, and a
        // body line of a key is far longer.
        assert!(!key_body_line("one"));
        assert!(!key_body_line(&"a".repeat(15)));
        // A console file indents the further lines of an entry, and a file
        // can end a line with a CR: neither hides a body line.
        assert!(key_body_line(
            "                    MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        assert!(key_body_line(
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=\r"
        ));
        assert!(!key_body_line("  the cycle is running"));
        assert!(!key_body_line(&(" ".repeat(20) + &"a".repeat(15))));
        // The first line of an entry carries the time and the speaker, the
        // formatter's columns: the text is judged after them, so a body
        // line that opens its entry still reads as body. The speaker can
        // stand over its column, and the strip reaches past the columns.
        assert!(key_body_line(
            "00:00:01 agent      MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        assert!(key_body_line(
            "00:00:01 a-speaker-longer-than-the-columns MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        // The transcript's indented speakers open with spaces: the text
        // stands at the columns for them as for any speaker the formatter
        // writes, and the strip judges it there. #4030 round 3.
        assert!(key_body_line(
            "00:00:09   result   MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        assert!(key_body_line(
            "00:00:09   ! error  MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        assert!(!key_body_line("00:00:09   result   the cycle is running"));
        // A plain line that merely starts like the time is still plain, and
        // a short time-and-word run below the columns is no formatter prefix.
        assert!(!key_body_line("00:00:01 agent      the cycle is running"));
        assert!(!key_body_line(
            "00:00:01 a MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        ));
        // A trailing space or tab is no shape of its own either.
        assert!(key_body_line(
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0= \t"
        ));
        assert!(key_body_line(
            "00:00:01 agent      MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=\t"
        ));
        // A tool's line number before the line, and the key's own lines.
        for line in [
            "     2\tMHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "2: MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "12:MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "Proc-Type: 4,ENCRYPTED",
            "00:00:01 agent      DEK-Info: AES-128-CBC,3F2A9C0D5E8B7A6F",
        ] {
            assert!(key_body_line(line), "{line}");
        }
        assert!(!key_body_line("2: the cycle is running"));
        assert!(!key_body_line("12:00:00 the cycle is running"));
        // A short line that ends in the padding, after a body line only.
        assert!(!key_body_line("Yd8Sx1Tn6Ce="));
        assert!(body_line("Yd8Sx1Tn6Ce=", true));
        assert!(body_line("                    Yd8Sx1Tn6Ce=", true));
        assert!(!body_line("done", true));
    }

    #[test]
    fn every_token_seen_is_hidden() {
        let text = format!(
            "a ghp_{} b sk-{} c AKIA{} d",
            "A".repeat(20),
            "x".repeat(20),
            "B".repeat(16)
        );
        assert!(secret(text.as_bytes()));
        let hidden = hide(&text);
        assert_eq!(hidden, "a ghp_*** b sk-*** c AKIA*** d");
        assert!(!secret(hidden.as_bytes()));
    }

    #[test]
    fn tokens_glued_to_one_another_are_hidden_whole() {
        let body = "A1b2".repeat(9);
        let mut hosts = vec![format!("sk-{body}"), JWT.to_string()];
        hosts.push(JWT[..JWT.rfind('.').unwrap()].to_string());
        for kind in ["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-"] {
            hosts.push(format!("{kind}1234567890"));
        }
        let github = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"];
        for prefix in github {
            hosts.push(format!("{prefix}{body}"));
        }
        let mut glued: Vec<String> = github.iter().map(|p| format!("{p}{body}")).collect();
        glued.push(JWT.to_string());
        glued.push("xoxb-1234567890".to_string());
        let mut shown = Vec::new();
        for host in &hosts {
            let keep = host.find(['-', '_', 'J']).unwrap() + 1;
            let keep = if host.starts_with("github_pat_") {
                11
            } else {
                keep
            };
            for tail in &glued {
                let text = format!("log {host}{tail} end");
                let read = hide(&text);
                if read != format!("log {}*** end", &host[..keep]) || secret(read.as_bytes()) {
                    shown.push(read);
                }
            }
        }
        assert!(shown.is_empty(), "{shown:#?}");
    }

    /// Provider keys' bodies as keys have them, built from parts: mixed case
    /// and digits, lowercase hex, lowercase letters, and lowercase letters
    /// and digits, at least 20 of each.
    fn key_bodies() -> [String; 4] {
        [
            ["Zq9x", "Lm2P", "w8Rt", "Yb4K", "c7Vn", "Hd3J"].concat(),
            [
                "9f3a", "c07e", "b1d4", "5a8f", "e2c6", "7d09", "4b3e", "a6f1",
            ]
            .concat(),
            ["qzvw", "mrtp", "hjxn", "gfyl", "bvcz", "wmud"].concat(),
            ["q7zv", "w3mr", "tp9h", "jx2n", "gf5y", "lb8w"].concat(),
        ]
    }

    #[test]
    fn a_provider_key_glued_to_any_shape_is_hidden_whole() {
        let mut keys = Vec::new();
        for body in key_bodies() {
            keys.push(format!("sk-{body}"));
            keys.push(format!("sk-proj-{body}"));
            keys.push(format!("sk-proj-{body}{}", ["_aB3", "-kQ7"].concat()));
        }
        let befores = [
            format!("ghp_{}", "A1b2".repeat(9)),
            format!("github_pat_{}", "A1b2".repeat(6)),
            format!("AKIA{}", "B".repeat(16)),
            "token".to_string(),
            "x".to_string(),
            "7".to_string(),
            JWT.to_string(),
            "xoxb-1234567890".to_string(),
        ];
        let mut shown = Vec::new();
        for key in &keys {
            let key_body = &key[3..];
            for before in &befores {
                let text = format!("log {before}{key} end");
                let read = hide(&text);
                let leaks = key_body
                    .as_bytes()
                    .windows(4)
                    .any(|w| read.as_bytes().windows(4).any(|r| r == w));
                if leaks || !read.ends_with("*** end") || secret(read.as_bytes()) {
                    shown.push(read);
                }
            }
        }
        assert!(shown.is_empty(), "{shown:#?}");
        // The key starts at its own `s`, also where a GitHub token's run took
        // the letters of `sk` before it, and a word before it stands.
        for body in key_bodies() {
            assert_eq!(
                hide(&format!("ghp_{}sk-{body} end", "A1b2".repeat(9))),
                "ghp_*** end"
            );
            assert_eq!(hide(&format!("tokensk-proj-{body}")), "tokensk-***");
            assert_eq!(
                hide(&format!("AKIA{}sk-{body}", "B".repeat(16))),
                "AKIA***sk-***"
            );
            assert_eq!(hide(&format!("7sk-{body}")), "7sk-***");
        }
        // A key's row at its least: 21 letters and digits, or 12 with a
        // capital and a digit, anywhere in a body of 20 or more.
        let rows = [
            "a".repeat(21),
            ["notes-", &"a".repeat(21)].concat(),
            ["Zq9xLm2Pw8Rt", "-notes-v2"].concat(),
            ["notes-v2-", "zqxlmpw8rtZb"].concat(),
        ];
        for row in rows {
            for proj in ["", "proj-"] {
                let line = format!("branch tasksk-{proj}{row} done");
                assert_eq!(hide(&line), "branch tasksk-*** done");
                assert!(secret(line.as_bytes()), "{line}");
            }
        }
    }

    #[test]
    fn words_with_sk_inside_that_are_no_keys_stay_whole() {
        let words = [
            ["ta", "sk-12"].concat(),
            ["ri", "sk-free"].concat(),
            ["ri", "sk-assessment-of-the-whole-plan"].concat(),
            ["ta", "sk-1234-add-the-login-page"].concat(),
            ["di", "sk-usage-of-the-container-first"].concat(),
            ["ri", "sk-Assessment-Of-The-Whole-Plan"].concat(),
            ["ta", "sk-2026-12-21-release-notes-for-the-team"].concat(),
            // A long body with no capital and digit both, and no 20 letters
            // and digits in a row.
            [
                "ri",
                "sk-",
                &"abcdefghij".repeat(2)[1..],
                "-",
                &"klmnopqrst".repeat(2)[1..],
            ]
            .concat(),
            ["ta", "sk-", &"7".repeat(19), "_", &"8".repeat(19)].concat(),
            // Words whose capital and digit sit in different parts, rows of
            // capitals and digits under 12, and a word of 20 letters.
            ["ta", "sk-Login-factor-v2-JIRA1234-of-the-team"].concat(),
            ["dama", "sk-v2-Login-factor-worker"].concat(),
            ["ri", "sk-Review-PR-rc1-x86-Login-v2-notes"].concat(),
            ["ta", "sk-JIRA1234-JIRA1234-JIRA1234"].concat(),
            ["ta", "sk-", "Zq9xLm2Pw8R", "-", &"a".repeat(19)].concat(),
            ["ta", "sk-internationalization"].concat(),
            ["ta", "sk-notes-", &"abcdefghij".repeat(2)].concat(),
            ["x", "sk-", &"a".repeat(20)].concat(),
            // sk- with a short body, of any characters.
            ["fla", "sk-Zq9xLm2Pw8RtYb4Kc7V"].concat(),
            ["fla", "sk-proj-Zq9xLm2Pw8Rt"].concat(),
            ["fla", "sk-", &"abcdefghij".repeat(2)[1..]].concat(),
            ["fla", "sk-proj-", &"0123456789".repeat(2)[1..]].concat(),
            // sk- with a body of other characters.
            ["de", "sk-Zq9x.Lm2P/w8Rt+Yb4K=c7Vn"].concat(),
        ];
        for word in words {
            let line = format!("branch {word} done");
            assert_eq!(hide(&line), line);
            assert!(!secret(line.as_bytes()), "{line}");
        }
    }

    #[test]
    fn a_long_run_of_token_starts_is_read_in_time() {
        let n = 100_000;
        let texts = [
            "eyJ".repeat(n),
            format!("xoxb-{}", "eyJ".repeat(n)),
            format!("ghp_{}", "AKIA".repeat(n)),
            "github_pat_".repeat(n / 4),
            format!("sk-{}.eyJzdWIiOiIxIn0", "eyJhbGciOiJ".repeat(n / 4)),
            format!("{}Zq9xLm2Pw8Rt", "9sk-".repeat(n)),
            format!("{}{}", "Xsk-".repeat(n), "a".repeat(21)),
            format!("{}{}", "9sk-".repeat(n), "a".repeat(20)),
            format!("{}Zq9xLm2Pw8R", "ask-".repeat(n)),
        ];
        let words = [texts[7].clone(), texts[8].clone()];
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let read: Vec<(String, bool)> = texts
                .iter()
                .map(|t| (hide(t), secret(t.as_bytes())))
                .collect();
            tx.send(read).ok();
        });
        let read = rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("the scan ends within its bound");
        let hidden: Vec<&str> = read.iter().map(|(h, _)| h.as_str()).collect();
        assert_eq!(
            hidden,
            [
                "eyJ".repeat(n).as_str(),
                "xoxb-***",
                "ghp_***",
                "github_pat_***",
                "sk-***",
                "9sk-***",
                "Xsk-***",
                words[0].as_str(),
                words[1].as_str()
            ]
        );
        let seen: Vec<bool> = read.iter().map(|(_, s)| *s).collect();
        assert_eq!(
            seen,
            [false, true, true, true, true, true, true, false, false]
        );
    }

    #[test]
    fn a_setting_name_says_whether_its_value_is_secret() {
        for name in [
            "GH_TOKEN",
            "TEHAS_MCP_KEYS",
            "PI_ENSEMBLE_API_KEY",
            "PI_ENSEMBLE_API_KEY_MAIN",
            "TEHAS_MODEL_KEY_B200",
            "db_password",
            "SMTP_PASSWD",
            "AWS_SECRET_ACCESS_KEY",
            "PI_ENSEMBLE_CREDENTIALS",
        ] {
            assert!(secret_name(name), "{name}");
        }
        for name in [
            "PI_ENSEMBLE_MODEL_CODE_REVIEW_SPECIALIST",
            "TEHAS_REPO",
            "HOME",
            "",
        ] {
            assert!(!secret_name(name), "{name}");
        }
    }
}
