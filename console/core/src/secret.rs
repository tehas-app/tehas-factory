//! Logs should hold no secret. This is for the day one does: what has the shape
//! of a token is not recorded and not uploaded. The store and the mask share
//! the one list of shapes, so what the mask hides and what the check refuses
//! are the same tokens. The rule of which setting names hold a secret is here
//! too, for the same reason.
//!
//! The prefixes of the code host's tokens come from the adapter's entry among
//! the release's default entries (crate::plugin::token_shapes). The shapes
//! that are no adapter's are written here, and so is where a token that holds
//! a JWT ends: an entry may add to what is hidden, never take from it.

use crate::plugin::token_shapes;
use crate::plugin::vetted::{TokenRest, TokenShape};

/// The words a setting's name holds, in any case, when its value is a secret.
pub const NAME_WORDS: [&str; 6] = ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "KEY", "CREDENTIAL"];

/// The fewest characters of a value that the mask hides by itself: a shorter one would
/// mask ordinary words. It stands here for the programs that are built without the mask.
pub(crate) const SHORTEST_SECRET: usize = 8;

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

/// How a key of the read interface begins: `tehasr_<id>_<secret>`. The key is
/// kept nowhere, so its shape is all that the mask can find it by.
pub const READ_KEY_PREFIX: &str = "tehasr_";

/// Whether a key of the read interface starts at the start of `t`: the prefix,
/// the eight hexadecimal digits of its id, a `_` and one more byte of a key at
/// least. A key that was cut is hidden as a whole one is.
fn read_key(t: &[u8]) -> bool {
    t.strip_prefix(READ_KEY_PREFIX.as_bytes())
        .is_some_and(|rest| {
            rest.len() > 9
                && rest[..8].iter().all(u8::is_ascii_hexdigit)
                && rest[8] == b'_'
                && base64url(rest[9])
        })
}

fn run_of(b: &[u8], from: usize, keep: impl Fn(u8) -> bool) -> usize {
    b.get(from..)
        .map_or(0, |t| t.iter().take_while(|&&c| keep(c)).count())
}

const fn alnum(c: u8) -> bool {
    c.is_ascii_alphanumeric()
}

const fn base64url(c: u8) -> bool {
    alnum(c) || c == b'_' || c == b'-'
}

/// The least length of a provider key's body, past `sk-`, or past
/// `sk-proj-` where it has that.
const KEY_BODY_LEAST: usize = 20;

/// The unbroken run of letters and digits that makes a provider key's body
/// glued behind a word a key's without a capital and a digit: longer than the
/// least body, as a hex or lowercase key's is, and longer than the run of a
/// word.
const KEY_RUN_LEAST: usize = KEY_BODY_LEAST + 1;

/// The unbroken run of letters and digits that makes a provider key's body
/// glued behind a word a key's when the run holds a capital and a digit:
/// longer than a name such as JIRA1234 or Login2.
const KEY_MIXED_LEAST: usize = 12;

/// What the run of a key's alphabet holds from `from`, where it was first
/// read, to its end: where the last unbroken run of letters and digits in it
/// that is at least [`KEY_RUN_LEAST`] long starts, and where the last one
/// that is at least [`KEY_MIXED_LEAST`] long and holds a capital and a digit
/// starts. A run starts at `from`, or past a `-` or `_`.
#[derive(Clone, Copy)]
struct Body {
    from: usize,
    end: usize,
    long: Option<usize>,
    mixed: Option<usize>,
}

impl Body {
    fn read(b: &[u8], from: usize) -> Body {
        let mut body = Body {
            from,
            end: from,
            long: None,
            mixed: None,
        };
        let (mut start, mut upper, mut digit) = (from, false, false);
        while body.end < b.len() && base64url(b[body.end]) {
            let (k, c) = (body.end, b[body.end]);
            if alnum(c) {
                upper |= c.is_ascii_uppercase();
                digit |= c.is_ascii_digit();
                let n = k + 1 - start;
                if n >= KEY_RUN_LEAST {
                    body.long = Some(start);
                }
                if n >= KEY_MIXED_LEAST && upper && digit {
                    body.mixed = Some(start);
                }
            } else {
                (start, upper, digit) = (k + 1, false, false);
            }
            body.end += 1;
        }
        body
    }

    /// Whether the run from `s`, at or past where it was read and where a
    /// run of letters and digits starts, is a key's body behind a letter or
    /// digit.
    fn key(&self, s: usize) -> bool {
        let at = |p: Option<usize>| p.is_some_and(|p| p >= s);
        self.end - s >= KEY_BODY_LEAST && (at(self.long) || at(self.mixed))
    }
}

/// Where a provider key starts: an `sk-` at the start of a word, or behind a
/// letter or digit when its body, the run of a key's alphabet after `sk-` or
/// `sk-proj-`, is one: at least [`KEY_BODY_LEAST`] bytes that hold an
/// unbroken run of [`KEY_RUN_LEAST`] letters and digits, or one of
/// [`KEY_MIXED_LEAST`] that holds a capital and a digit. So a key is a key
/// wherever it stands, also glued to a word, a number or another token, and
/// a word such as task-1234-add-login, risk-free-run or one whose capitals
/// and digits stand in short parts, as damask-v2-Login-worker, stays a word.
/// A body starts past the `-` of `sk-`, so where a run starts. The
/// length of a whole key is asked where its end is read. A scan asks from the
/// start of the text on, and the run it read last is kept: each byte of a run
/// is read once, so a scan stays linear, and nothing grows with the text.
#[derive(Default)]
struct Keys {
    last: std::cell::Cell<Option<Body>>,
}

impl Keys {
    /// Whether a provider key starts at `i`.
    fn at(&self, b: &[u8], i: usize) -> bool {
        let t = &b[i..];
        if !t.starts_with(b"sk-") {
            return false;
        }
        if i == 0 || !alnum(b[i - 1]) {
            return true;
        }
        let s = i + if t.starts_with(b"sk-proj-") { 8 } else { 3 };
        let body = match self.last.get() {
            Some(body) if body.from <= s && s < body.end => body,
            _ => {
                let body = Body::read(b, s);
                self.last.set(Some(body));
                body
            }
        };
        body.key(s)
    }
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
pub(crate) fn key_header(b: &[u8], i: usize) -> Option<(&[u8], usize)> {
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
pub(crate) fn block_footer(b: &[u8], from: usize, words: &[u8]) -> Option<usize> {
    (from..b.len())
        .find(|&j| b[j..].starts_with(b"-----END "))
        .and_then(|j| key_line(b, j + 9))
        .filter(|(foot, _)| *foot == words)
        .map(|(_, end)| end)
}

/// A line as the mask reads it, without its format characters: the line
/// rule decides a block on it, for every reader that reads line by line.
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

/// The tokens that start at each place of `b` from `from`, of the entry's
/// shapes and of the host's own, as tables made once per scan from the end of
/// the text back. The place `k` stands at `k - from` in each. So a scan reads
/// each place a bounded number of times, however the tokens chain.
struct Found {
    from: usize,
    host: Vec<Option<(usize, usize)>>,
    entry: Vec<Option<(usize, usize)>>,
}

impl Found {
    fn of(b: &[u8], from: usize, entry: &[TokenShape]) -> Found {
        let host = host_tokens(b, from);
        let entry = entry_tokens(b, from, entry, &host);
        Found { from, host, entry }
    }

    /// The token that starts at `i`: where its kept prefix ends and where it
    /// ends. One of the entry's shapes or one of the host's own; where more
    /// than one fits, the one that ends last. A token is a token whatever
    /// comes before it, as a URL-encoded one follows a letter or a digit; a
    /// provider key behind a letter or digit has a body long enough to be
    /// one, as [`Keys`] reads it.
    fn at(&self, i: usize) -> Option<(usize, usize)> {
        let k = i - self.from;
        self.entry[k]
            .into_iter()
            .chain(self.host[k])
            .max_by_key(|(_, end)| *end)
    }
}

/// How far the bytes that `keep` holds run from each place of `b` from
/// `from`, at `k - from`, read once from the end back. The end of the text
/// has a run too, an empty one.
fn runs(b: &[u8], from: usize, keep: impl Fn(u8) -> bool) -> Vec<usize> {
    let mut run = vec![0; b.len() + 1 - from];
    for k in (from..b.len()).rev() {
        if keep(b[k]) {
            run[k - from] = run[k + 1 - from] + 1;
        }
    }
    run
}

/// The token of the entry's shapes that starts at each place of `b` from
/// `from`, where `host` holds the host's. A token ends past any token that
/// starts inside it, which is always further on: so they are found from the
/// end of the text back, and each is read once, also in a chain of prefixes
/// each in the run of the one before. The runs of the shapes' rests and the
/// places of the JWTs are read once for the whole text.
fn entry_tokens(
    b: &[u8],
    from: usize,
    entry: &[TokenShape],
    host: &[Option<(usize, usize)>],
) -> Vec<Option<(usize, usize)>> {
    let mut rests: Vec<(TokenRest, Vec<usize>)> = Vec::new();
    for shape in entry {
        if rests.iter().all(|(rest, _)| *rest != shape.rest) {
            rests.push((shape.rest, runs(b, from, |c| shape.rest.holds(c))));
        }
    }
    let read = Read {
        b,
        from,
        host,
        rests,
        jwt: jwt_starts(b, from),
        worded: worded_ends(b, from),
    };
    let mut found = vec![None; b.len() - from];
    for i in (from..b.len()).rev() {
        found[i - from] = entry
            .iter()
            .filter_map(|shape| entry_token(&read, i, shape, &found))
            .max_by_key(|(_, end)| *end);
    }
    found
}

/// The tables an entry's token is read from, each at `k - from`: the host's
/// tokens, the runs of each rest of the entry's shapes, where the first JWT at
/// or past each place starts, and where the letters of the run of base64url
/// and dots from each place end.
struct Read<'a> {
    b: &'a [u8],
    from: usize,
    host: &'a [Option<(usize, usize)>],
    rests: Vec<(TokenRest, Vec<usize>)>,
    jwt: Vec<usize>,
    worded: Vec<usize>,
}

/// Where the first `eyJ` at each place of `b` from `from` or past it starts;
/// the end of the text where none does.
fn jwt_starts(b: &[u8], from: usize) -> Vec<usize> {
    let mut next = vec![b.len(); b.len() + 1 - from];
    for k in (from..b.len()).rev() {
        if b[k..].starts_with(b"eyJ") {
            next[k - from] = k;
        } else {
            next[k - from] = next[k + 1 - from];
        }
    }
    next
}

/// Where the run of base64url and dots from each place of `b` from `from`
/// ends without the dots at its end: past its last byte that is no dot, or
/// at the place itself where it has none.
fn worded_ends(b: &[u8], from: usize) -> Vec<usize> {
    let mut end: Vec<usize> = (from..=b.len()).collect();
    for k in (from..b.len()).rev() {
        let next = end[k + 1 - from];
        if base64url(b[k]) {
            end[k - from] = next.max(k + 1);
        } else if b[k] == b'.' && next > k + 1 {
            end[k - from] = next;
        }
    }
    end
}

/// The token of the entry's `shape` that starts at `i`, where `found` holds
/// the entry's tokens past `i`. The entry's least length counts the whole
/// token, its prefix too.
fn entry_token(
    read: &Read,
    i: usize,
    shape: &TokenShape,
    found: &[Option<(usize, usize)>],
) -> Option<(usize, usize)> {
    let b = read.b;
    let prefix = shape.prefix.as_bytes();
    // Asked at every byte of a log: the first byte alone turns most away.
    if b.get(i) != prefix.first() || !b[i..].starts_with(prefix) {
        return None;
    }
    let (_, rest) = read.rests.iter().find(|(rest, _)| *rest == shape.rest)?;
    let keep = i + prefix.len();
    let run = keep + rest[keep - read.from];
    let end = entry_token_end(read, i, keep, run, found);
    (end - i >= usize::from(shape.least)).then_some((keep, end))
}

/// Where the token ends that starts at `i`, whose rest starts at `from` and
/// whose entry's run ends at `run`: the furthest of that run and of any token
/// that starts inside it, of the host's shapes or the entry's. Each start is
/// asked: a token inside may stop inside a later one, and a short run may take
/// the prefix of the next. A token of the entry's already ends past all that
/// starts inside it, so the scan goes on at its end; past the start of a
/// host's token, at the next place. An installation token may be
/// `ghs_<app id>_<JWT>`, and the entry's word for the rest describes the older
/// form, letters and digits. So a JWT in the run, or behind the `_` that ends
/// it, goes whole over its dots, also one cut off in any of its parts. A full
/// stop behind it stays, unless the JWT's own shape takes it: the dot behind
/// a payload with no signature yet.
fn entry_token_end(
    read: &Read,
    i: usize,
    from: usize,
    run: usize,
    found: &[Option<(usize, usize)>],
) -> usize {
    let (b, at) = (read.b, |k: usize| k - read.from);
    let joined = run + usize::from(b.get(run) == Some(&b'_'));
    let mut end = run;
    let jwt = read.jwt[at(from)];
    if jwt < b.len() && jwt <= joined {
        end = end.max(read.worded[at(jwt)]);
    }
    let mut j = i + 1;
    while j < end {
        if let Some((_, e)) = read.host[at(j)] {
            end = end.max(e);
        }
        match found[at(j)] {
            Some((_, e)) => {
                end = end.max(e);
                j = e.max(j + 1);
            }
            None => j += 1,
        }
    }
    end
}

/// The token of a shape that is no adapter's that starts at each place of `b`
/// from `from`: a provider key (`sk-`), a Slack token, an AWS key id, a key of
/// the read interface, a JWT and a private key block. The runs they rest on are read once for the whole
/// text, from its end back.
fn host_tokens(b: &[u8], from: usize) -> Vec<Option<(usize, usize)>> {
    let word = runs(b, from, base64url);
    let slack = runs(b, from, |c| alnum(c) || c == b'-');
    let aws = runs(b, from, |c| c.is_ascii_digit() || c.is_ascii_uppercase());
    let keys = Keys::default();
    let run = |run: &[usize], k: usize| run[k - from];
    let token = |keep: usize, n: usize, least: usize| (n >= least).then_some((keep, keep + n));
    let at = |i: usize| {
        // Asked at every byte of a log: the first byte alone turns most away.
        if !b"sxAet-".contains(&b[i]) {
            return None;
        }
        let t = &b[i..];
        if keys.at(b, i) {
            return token(i + 3, run(&word, i + 3), KEY_BODY_LEAST);
        }
        if t.len() >= 5 && t.starts_with(b"xox") && b"abprs".contains(&t[3]) && t[4] == b'-' {
            return token(i + 5, run(&slack, i + 5), 10);
        }
        if t.starts_with(b"AKIA") {
            return token(i + 4, run(&aws, i + 4), 16);
        }
        if read_key(t) {
            let keep = i + READ_KEY_PREFIX.len();
            return token(keep, run(&word, keep), 1);
        }
        if t.starts_with(b"eyJ") {
            // A header and a payload, each a JSON object in base64url, and
            // the signature when there is one.
            let head = run(&word, i + 3);
            let dot = i + 3 + head;
            if head < 8 || !b[dot..].starts_with(b".eyJ") {
                return None;
            }
            let body = run(&word, dot + 4);
            if body < 8 {
                return None;
            }
            let mut end = dot + 4 + body;
            if b.get(end) == Some(&b'.') {
                end += 1 + run(&word, end + 1);
            }
            return Some((i + 3, end));
        }
        key_block(b, i)
    };
    (from..b.len()).map(at).collect()
}

/// The private key block whose header starts at `i`: to its footer, or to the
/// end of the text when no footer of the header's own words is in it: a
/// footer of another type does not close it, and the key behind that footer
/// hides too. #4056. A header followed by `***` is one the mask has already
/// hidden.
fn key_block(b: &[u8], i: usize) -> Option<(usize, usize)> {
    if !b[i..].starts_with(b"-----BEGIN ") {
        return None;
    }
    let (words, keep) = key_header(b, i)?;
    let end = block_footer(b, keep, words).unwrap_or(b.len());
    Some((keep, end))
}

/// Each private key block in `b`, in order and apart, as [`tokens`] tells a
/// token.
pub(crate) fn key_blocks(b: &[u8]) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match key_block(b, i) {
            Some((keep, end)) => {
                found.push((i, keep, end));
                i = end.max(i + 1);
            }
            None => i += 1,
        }
    }
    found
}

/// Each token in `b`, in order and apart: where it starts, where its kept
/// prefix ends and where it ends. The key blocks are found first, by a scan
/// of their own, and the other shapes in the text between them. Where the
/// entry cannot be read, the host's own shapes alone.
pub fn tokens(b: &[u8]) -> Vec<(usize, usize, usize)> {
    tokens_with(b, token_shapes().unwrap_or_default())
}

fn tokens_with(b: &[u8], entry: &[TokenShape]) -> Vec<(usize, usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    for (i, keep, end) in key_blocks(b) {
        found.extend(shapes(&b[..i], from, entry));
        found.push((i, keep, end));
        from = end.max(i + 1);
    }
    found.extend(shapes(b, from, entry));
    found
}

/// The longest word the tables of a scan are made for. A token lies inside
/// one word, a run of the bytes a token holds, so the text is read word by
/// word and no table is longer than this.
const WORD_MOST: usize = 1 << 16;

/// The bytes a token of the host's own shapes holds, and a dot. Made when the
/// program is built: each line of a log is a scan, and a short one costs less
/// than its tables.
const HOST_HELD: [bool; 256] = {
    let mut held = [false; 256];
    let mut c = 0;
    while c < held.len() {
        held[c] = base64url(c as u8) || c as u8 == b'.';
        c += 1;
    }
    held
};

/// The first bytes of the prefixes of the host's own shapes.
const HOST_FIRST: [bool; 256] = {
    let mut first = [false; 256];
    let bytes = b"sxAet";
    let mut i = 0;
    while i < bytes.len() {
        first[bytes[i] as usize] = true;
        i += 1;
    }
    first
};

/// The bytes of a word: what a token of any shape holds, its prefix too; the
/// first bytes of the prefixes; and the provider keys, asked word by word.
struct Words<'a> {
    entry: &'a [TokenShape],
    held: [bool; 256],
    first: [bool; 256],
    keys: Keys,
}

impl Words<'_> {
    fn of(entry: &[TokenShape]) -> Words<'_> {
        let mut held = HOST_HELD;
        let mut first = HOST_FIRST;
        for shape in entry {
            for c in shape.prefix.bytes() {
                held[usize::from(c)] = true;
            }
            if let Some(c) = shape.prefix.bytes().next() {
                first[usize::from(c)] = true;
            }
        }
        Words {
            entry,
            held,
            first,
            keys: Keys::default(),
        }
    }

    /// The length of the shortest prefix of a shape that starts at `i`.
    fn prefix(&self, b: &[u8], i: usize) -> Option<usize> {
        if !self.first[usize::from(b[i])] {
            return None;
        }
        let t = &b[i..];
        let key = self.keys.at(b, i);
        let slack =
            t.len() >= 5 && t.starts_with(b"xox") && b"abprs".contains(&t[3]) && t[4] == b'-';
        let host = if key || t.starts_with(b"eyJ") {
            Some(3)
        } else if t.starts_with(b"AKIA") {
            Some(4)
        } else if read_key(t) {
            Some(READ_KEY_PREFIX.len())
        } else {
            slack.then_some(5)
        };
        let entry = self.entry.iter().map(|s| s.prefix.as_bytes());
        host.into_iter()
            .chain(entry.filter(|p| t.starts_with(p)).map(<[u8]>::len))
            .min()
    }
}

// The tokens of the other shapes in `b` from `from`, which ends where the
// next key block starts: word by word, and in a word only where a prefix
// stands. A word longer than the tables' bound is hidden from the end of its
// first prefix to its own end.
fn shapes(b: &[u8], from: usize, entry: &[TokenShape]) -> Vec<(usize, usize, usize)> {
    shapes_within(b, from, entry, WORD_MOST)
}

fn shapes_within(
    b: &[u8],
    from: usize,
    entry: &[TokenShape],
    most: usize,
) -> Vec<(usize, usize, usize)> {
    let words = Words::of(entry);
    let mut found = Vec::new();
    let mut start = from;
    while start < b.len() {
        let end = start + run_of(b, start, |c| words.held[usize::from(c)]);
        let mut prefixes = (start..end).filter_map(|i| Some((i, i + words.prefix(&b[..end], i)?)));
        if end - start > most {
            // The least end of a prefix: a prefix that starts past it ends past it.
            let mut first: Option<(usize, usize)> = None;
            for (i, keep) in prefixes {
                if first.is_some_and(|(_, least)| i >= least) {
                    break;
                }
                if first.is_none_or(|(_, least)| keep < least) {
                    first = Some((i, keep));
                }
            }
            found.extend(first.map(|(i, keep)| (i, keep, end)));
        } else if prefixes.next().is_some() {
            found.extend(in_word(&b[..end], start, entry));
        }
        start = end.max(start + 1);
    }
    found
}

#[cfg(test)]
thread_local! {
    /// The longest text a scan's tables were made for on this thread.
    static TABLE_MOST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// The tokens of the other shapes in the word of `b` from `from` to its end.
// A token that starts inside another and ends past it is hidden with it, as
// one token.
fn in_word(b: &[u8], from: usize, entry: &[TokenShape]) -> Vec<(usize, usize, usize)> {
    #[cfg(test)]
    TABLE_MOST.with(|most| most.set(most.get().max(b.len() - from)));
    let of = Found::of(b, from, entry);
    let mut found = Vec::new();
    let mut i = from;
    while i < b.len() {
        match of.at(i) {
            Some((keep, mut end)) => {
                let mut j = i + 1;
                while j < end {
                    if let Some((_, e)) = of.at(j) {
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

/// Whether `b` holds a token of one of the shapes. Where the entry cannot be
/// read, any text may hold one. A key block is one: the first live header
/// ends the scan, before the tables of the other shapes are made.
pub fn secret(b: &[u8]) -> bool {
    secret_with(b, token_shapes())
}

fn secret_with(b: &[u8], entry: Option<&[TokenShape]>) -> bool {
    entry.is_none_or(|entry| {
        let header = |i: usize| b[i..].starts_with(b"-----BEGIN ") && key_header(b, i).is_some();
        (0..b.len()).any(header) || !shapes(b, 0, entry).is_empty()
    })
}

/// What [`hide`] answers for a text when the entry cannot be read: the whole
/// text goes, not the text with fewer shapes hidden.
const UNREAD: &str = "*** (the token shapes could not be read)";

/// `s` with each token written as its prefix and `***`.
pub fn hide(s: &str) -> String {
    hide_with(s, token_shapes())
}

fn hide_with(s: &str, entry: Option<&[TokenShape]>) -> String {
    let Some(entry) = entry else {
        return if s.is_empty() { "" } else { UNREAD }.to_string();
    };
    let mut out = String::with_capacity(s.len());
    let mut from = 0;
    for (_, keep, end) in tokens_with(s.as_bytes(), entry) {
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
    use crate::plugin::token_shapes_of;
    use crate::plugin::vetted::TokenRest;

    const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";

    /// A key of the read interface is hidden from its prefix on, wherever it
    /// stands and also when it was cut. A word that only begins alike stays.
    #[test]
    fn a_key_of_the_read_interface_is_hidden_whole_and_cut() {
        let secret = "aB3_-".repeat(9)[..43].to_string();
        let key = format!("tehasr_0a1b2c3d_{secret}");
        for (text, hidden) in [
            (format!("key {key} end"), "key tehasr_*** end"),
            (format!("{{\"key\":\"{key}\"}}"), "{\"key\":\"tehasr_***\"}"),
            (format!("Bearer {key}, sent"), "Bearer tehasr_***, sent"),
            (format!("x{key}"), "xtehasr_***"),
            (format!("cut {}", &key[..30]), "cut tehasr_***"),
            (format!("cut {}", &key[..17]), "cut tehasr_***"),
            (format!("{key} {key}"), "tehasr_*** tehasr_***"),
        ] {
            assert!(secret_in(&text), "{text}");
            assert_eq!(hide(&text), hidden);
            assert!(!secret_in(&hide(&text)), "{hidden}");
        }
        for word in [
            "tehasr_",
            "tehasr_0a1b2c3d",
            "tehasr_0a1b2c3d_",
            "tehasr_<id>_<secret>",
        ] {
            assert_eq!(hide(word), word);
        }
    }

    fn secret_in(text: &str) -> bool {
        super::secret(text.as_bytes())
    }

    /// A token inside a key block is hidden with it, once: what is found of a
    /// text is in order and apart, and the tokens around the block are found.
    #[test]
    fn a_token_inside_a_key_block_is_hidden_with_the_block() {
        let token = format!("ghp_{}", "a".repeat(36));
        let (head, foot) = (
            "-----BEGIN RSA PRIVATE KEY-----",
            "-----END RSA PRIVATE KEY-----",
        );
        for end in ["\n", " "] {
            let block = [head, &token, "x", &token, foot].join(end);
            for (text, hidden) in [
                (block.clone(), format!("{head}***")),
                (
                    format!("{token} {block} {token}"),
                    format!("ghp_*** {head}*** ghp_***"),
                ),
            ] {
                let found = tokens(text.as_bytes());
                assert!(
                    found.windows(2).all(|two| two[0].2 <= two[1].0),
                    "{found:?}"
                );
                assert_eq!(hide(&text), hidden);
            }
        }
    }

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

    fn shape(prefix: &str, rest: TokenRest) -> TokenShape {
        TokenShape {
            prefix: prefix.to_string(),
            rest,
            least: 16,
            person: false,
        }
    }

    #[test]
    fn the_shipped_entry_names_every_token_shape_the_mask_knew() {
        // The prefixes the mask held before the entry named them: an entry
        // pinned anew may add one, and none of these may go.
        for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"] {
            let text = format!("a {prefix}{} b", "A1b2".repeat(4));
            assert_eq!(hide(&text), format!("a {prefix}*** b"));
            assert!(secret(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn a_shape_of_the_entry_is_hidden_and_one_it_lacks_is_not() {
        let entry = [shape("fix_", TokenRest::Alnum)];
        let held = format!("a fix_{} b", "x".repeat(12));
        let lacked = format!("a ghp_{} b", "x".repeat(36));
        assert_eq!(hide_with(&held, Some(&entry)), "a fix_*** b");
        assert!(secret_with(held.as_bytes(), Some(&entry)));
        assert_eq!(hide_with(&lacked, Some(&entry)), lacked);
        assert!(!secret_with(lacked.as_bytes(), Some(&entry)));
        // The least length counts the whole token.
        let short = format!("a fix_{} b", "x".repeat(11));
        assert_eq!(hide_with(&short, Some(&entry)), short);
    }

    #[test]
    fn an_installation_token_of_either_form_is_hidden_whole() {
        // The older form is letters and digits, the newer one the App's id
        // and a JWT. The shipped entry describes the older one; an entry that
        // gives the rest more letters must not open what the first one hides.
        let older = format!("ghs_{}", "A1b2".repeat(9));
        let newer = format!("ghs_1234567_{JWT}");
        let long_id = format!("ghs_12345678901234567890_{JWT}");
        let wider = [shape("ghs_", TokenRest::Word)];
        let shipped = token_shapes().expect("the shipped entry is read");
        for entry in [shipped, &wider[..]] {
            for token in [&older, &newer, &long_id] {
                for (before, after) in [
                    ("", ""),
                    ("\"", "\""),
                    ("'", "'"),
                    ("{\\\"token\\\":\\\"", "\\\"}"),
                    ("https://x-access-token:", "@github.com/a/b.git"),
                    ("https://api.example/x?t=", "&page=2"),
                    ("the line ends in ", "\nand the next one stands"),
                    ("it was ", ". The next sentence stands."),
                ] {
                    let text = format!("{before}{token}{after}");
                    assert_eq!(
                        hide_with(&text, Some(entry)),
                        format!("{before}ghs_***{after}"),
                        "{text}"
                    );
                    assert!(secret_with(text.as_bytes(), Some(entry)), "{text}");
                }
            }
            // In the older form a dot ends the token: the rest is text.
            assert_eq!(
                hide_with(&format!("{older}.txt"), Some(entry)),
                "ghs_***.txt"
            );
        }
    }

    #[test]
    fn an_installation_token_cut_off_anywhere_shows_none_of_its_parts() {
        let token = format!("ghs_1234567_{JWT}");
        for cut in "ghs_1234567_eyJh".len()..=token.len() {
            // A cut just behind the header's dot leaves the dot, as a full
            // stop. The dot behind the payload is the JWT's, whose signature
            // is not there yet, and goes with it as the host's shape has it.
            let cut = &token[..cut];
            let stop = if cut.ends_with('.') && cut.matches('.').count() == 1 {
                "."
            } else {
                ""
            };
            assert_eq!(hide(&format!("log {cut}")), format!("log ghs_***{stop}"));
        }
        let text = "log ghs_1234567_eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0. end";
        assert_eq!(hide(text), "log ghs_*** end");
    }

    #[test]
    fn a_word_is_hidden_to_the_furthest_end_of_a_token_in_it() {
        // Hidden from the first token's prefix to the furthest end of any
        // token in the word.
        let first = format!("ghp_{}", "A".repeat(20));
        let second = ["xoxb", "123456789012", "tail"].join("-");
        let text = format!("{first}{second} end");
        assert_eq!(hide(&text), "ghp_*** end");
        // A key block keeps its header, and nothing of its body stands.
        let first = format!("github_pat_{}", "A".repeat(20));
        let block = "-----BEGIN PRIVATE KEY-----\nMIIBOgIBAAJB\n-----END PRIVATE KEY-----";
        let text = format!("{first}{block} end");
        assert_eq!(
            hide(&text),
            "github_pat_***-----BEGIN PRIVATE KEY-----*** end"
        );
    }

    #[test]
    fn a_token_glued_behind_a_short_one_shows_none_of_its_body() {
        // The run of the first takes the letters of the second's prefix.
        let body = "A1b2".repeat(9);
        let text = format!("log gho_123456789012ghs_{body} end");
        assert_eq!(hide(&text), "log gho_*** end");
        let text = format!("log ghp_{}ghp_{body} end", "A".repeat(9));
        assert_eq!(hide(&text), "log ghp_*** end");
    }

    #[test]
    fn a_token_glued_behind_another_shows_none_of_its_body() {
        // Each token of the first list, and each token of the second list
        // straight behind it.
        let shipped = token_shapes().expect("the shipped entry is read");
        let own = [
            shape("fix_", TokenRest::Alnum),
            shape("FIX_", TokenRest::Alnum),
        ];
        let entry: Vec<TokenShape> = shipped.iter().cloned().chain(own).collect();
        let first = tokens_of("A1b2", "ABCDEFGH12345678", JWT, "1234567");
        let other = "eyJhbGciOiJIUzI1NiJ9.eyJpc3MiOiJ0d28ifQ.c2Vjb25kc2ln";
        let second = tokens_of("Q7r5", "QRSTUVWX87654321", other, "7654321");
        let mut shown = Vec::new();
        for (lead, _) in &first {
            for (token, parts) in &second {
                let read = hide_with(&format!("log {lead}{token} end"), Some(&entry));
                let piece = |part: &String| {
                    let n = part.len().min(8);
                    (0..=part.len() - n).any(|i| read.contains(&part[i..i + n]))
                };
                if parts.iter().any(piece) {
                    shown.push(read);
                }
            }
        }
        assert!(shown.is_empty(), "{shown:#?}");
    }

    #[test]
    fn a_provider_key_glued_to_a_word_shows_none_of_its_body() {
        // A key is hidden wherever it stands: behind a token of each shape,
        // a plain word, a letter or a digit, with `sk-` or `sk-proj-`, and a
        // body of capitals, small letters and digits with `-` and `_`, of
        // small letters alone or of hex, of 32 bytes and more.
        let bodies = [
            ["Zq4", "W9x", "-mK2", "_vT8", "pL3n"].concat().repeat(3),
            ["qwhz", "nrtk", "plmv", "bxsd"].concat().repeat(3),
            ["3f9a", "c41e", "07bd", "62e8"].concat().repeat(4),
            ["qwhz", "nrtk", "plmv", "bxsd"].concat().repeat(2),
            ["3f9a", "c41e", "07bd", "62e8"].concat().repeat(2),
            ["Zq4W", "9xmK", "2vT8", "pL3n"].concat().repeat(3),
        ];
        let leads = [
            ["ghp", "_", &"A".repeat(36)].concat(),
            ["ghp", "_", &"A".repeat(4)].concat(),
            ["github", "_pat_", &"B7".repeat(11)].concat(),
            ["AKIA", "BCDEFGH123456789"].concat(),
            "word".to_string(),
            "ta".to_string(),
            "x".to_string(),
            "7".to_string(),
            JWT.to_string(),
            ["xoxb", "-", &"1".repeat(12)].concat(),
        ];
        let mut shown = Vec::new();
        for body in &bodies {
            for lead in &leads {
                for proj in ["-", "-proj-"] {
                    let text = format!("log {lead}sk{proj}{body} end");
                    let read = hide(&text);
                    let piece = (0..=body.len() - 6).any(|i| read.contains(&body[i..i + 6]));
                    if piece
                        || !read.ends_with("*** end")
                        || !secret(text.as_bytes())
                        || secret(read.as_bytes())
                    {
                        shown.push(read);
                    }
                }
            }
        }
        assert!(shown.is_empty(), "{shown:#?}");
        // The run of a GitHub token ends nowhere inside the key, also where
        // that run takes the letters of `sk`.
        let text = format!("log ghp_{}sk-{} end", "A".repeat(36), bodies[1]);
        assert_eq!(hide(&text), "log ghp_*** end");
        let text = format!("log word{}{} end", ["sk", "-proj-"].concat(), bodies[2]);
        assert_eq!(hide(&text), "log wordsk-*** end");
        for body in &bodies {
            assert_eq!(
                hide(&format!("AKIA{}sk-{body}", "B".repeat(16))),
                "AKIA***sk-***"
            );
            assert_eq!(hide(&format!("7sk-{body}")), "7sk-***");
        }
        // A run of 21 letters and digits after a word part is a key's.
        for proj in ["", "proj-"] {
            let line = format!("branch tasksk-{proj}notes-{} done", "a".repeat(21));
            assert_eq!(hide(&line), "branch tasksk-*** done");
            assert!(secret(line.as_bytes()), "{line}");
        }
    }

    #[test]
    fn a_word_with_sk_inside_that_is_no_key_stays_whole() {
        // Glued to a letter or digit, sk- is a key only with a body of at
        // least 20 bytes of a key's alphabet that holds an unbroken run of
        // more than 20 letters and digits, or one of at least 12 that holds a
        // capital and a digit.
        let short = "a".repeat(19);
        let mixed = ["Login", "2", "Revie"].concat();
        let parted = [
            ["damask", "-v2-", "Login", "-factor-", "worker"].concat(),
            ["task", "-", "Login", "-factor-", "v2", "-for-the-team"].concat(),
            ["task", "-", "JIRA", "1234", "-fix-the-login-page"].concat(),
            ["task", "-", "Login", "-v2-", "authentication", "-fix"].concat(),
            [
                "task", "-", "PR", "-Review", "-v2-", "rc1", "-x86-", "build",
            ]
            .concat(),
            ["risk", "-", &mixed, "-and-more-words"].concat(),
            ["task", "-", "2026-12-21", "-release-notes-for-the-team"].concat(),
            ["task", "-", "inter", "nationali", "zation"].concat(),
            ["task", "-", "inter", "nationali", "zation", "-of-the-app"].concat(),
            ["x", "sk-", &"a".repeat(20)].concat(),
            // A run of 12 with no capital or no digit, and a mixed run of 12
            // in a body under 20.
            ["task", "-", "abcdefghijk1", "-xxxxxxxx"].concat(),
            ["task", "-", "ABCDEFGHIJKL", "-xxxxxxxx"].concat(),
            ["task", "-", &mixed, "e-", &"a".repeat(6)].concat(),
            ["x", "sk-proj-", "Abcdefghijk1", "-zz"].concat(),
            ["fla", "sk-", "Zq9xLm2Pw8RtYb4Kc7V"].concat(),
            ["fla", "sk-proj-", "Zq9xLm2Pw8Rt"].concat(),
            // Digit runs of 19 joined by `_`.
            ["ta", "sk-", &"7".repeat(19), "_", &"8".repeat(19)].concat(),
        ];
        for text in parted {
            let text = format!("log {text} end");
            assert_eq!(hide(&text), text);
            assert!(!secret(text.as_bytes()), "{text}");
        }
        // One part more and the run is a key's.
        for (lead, rest) in [
            ("risk", [&mixed, "e", "-and-more-words"].concat()),
            (
                "task",
                ["inter", "nationali", "zations", "-of-the-app"].concat(),
            ),
            ("task", [&mixed, "e-", &"a".repeat(7)].concat()),
        ] {
            let text = format!("log {lead}-{rest} end");
            assert_eq!(hide(&text), format!("log {lead}-*** end"));
            assert!(secret(text.as_bytes()), "{text}");
        }
        for text in [
            "a task-12 and a risk-free run".to_string(),
            "the disk-usage-first check".to_string(),
            "branch task-1234-add-login".to_string(),
            ["task", "-", "1234-add-the-login-page-for-all"].concat(),
            ["risk", "-", "free-runs-of-the-whole-fleet-today"].concat(),
            ["Task", "-", "Add-The-Login-Page-For-Admins"].concat(),
            ["subtask", "-", "Fix1-x"].concat(),
            ["ask", "-", &short].concat(),
            ["ask", "-", &"a".repeat(20)].concat(),
            ["7sk", "-", &short].concat(),
            ["ask", "-proj-", &short].concat(),
            ["ask", "-", &"a.b/".repeat(10)].concat(),
            ["risk", "-", &"é".repeat(24)].concat(),
            "the sk-short word".to_string(),
        ] {
            assert_eq!(hide(&text), text);
            assert!(!secret(text.as_bytes()), "{text}");
        }
    }

    /// A token of each shape, made of the parts given, and the parts of it
    /// that are its own: what the mask may not show.
    fn tokens_of(body: &str, upper: &str, jwt: &str, id: &str) -> Vec<(String, Vec<String>)> {
        let body = body.repeat(9);
        let signed: Vec<String> = jwt.split('.').skip(1).map(String::from).collect();
        let prefixes = [
            "ghp_",
            "gho_",
            "ghu_",
            "ghr_",
            "github_pat_",
            "fix_",
            "sk-",
            "sk-proj-",
            "xoxb-",
        ];
        let mut made: Vec<(String, Vec<String>)> = prefixes
            .iter()
            .map(|prefix| (format!("{prefix}{body}"), vec![body.clone()]))
            .collect();
        let mut installation = vec![id.to_string()];
        installation.extend(signed.iter().cloned());
        made.push((format!("ghs_{id}_{jwt}"), installation));
        made.push((format!("AKIA{upper}"), vec![upper.to_string()]));
        made.push((format!("FIX_{upper}"), vec![upper.to_string()]));
        made.push((jwt.to_string(), signed));
        made
    }

    #[test]
    fn a_host_shape_inside_an_entrys_run_does_not_cut_a_later_token() {
        // The Slack token stops at the JWT's first dot, inside the JWT.
        let text = format!("log ghp_{}xoxb-{JWT} end", "A".repeat(16));
        assert_eq!(hide(&text), "log ghp_*** end");
        let text = format!("log ghp_{}xoxb-{JWT}. end", "A".repeat(16));
        assert_eq!(hide(&text), "log ghp_***. end");
    }

    /// The processor time the thread at `task`, a /proc/<pid>/task/<tid>,
    /// has used: the first field of its schedstat. The time it waited for a
    /// processor is the second, so a loaded machine does not add to it. None
    /// once the thread has ended.
    fn processor_time(task: &std::path::Path) -> Option<std::time::Duration> {
        let stat = std::fs::read_to_string(task.join("schedstat")).ok()?;
        let nanos = stat.split_whitespace().next()?.parse().ok()?;
        Some(std::time::Duration::from_nanos(nanos))
    }

    /// What `work` answers, done on a thread of its own. It fails once the
    /// thread has used `bound` of processor time: the waits of a loaded
    /// machine are not in it, and a thread that never ends uses it up. One
    /// that waits for ever uses none, so the wait for it ends too, far past
    /// what a loaded machine adds.
    fn within_processor_time<T: Send + 'static>(
        bound: std::time::Duration,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        let (at, task) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let me = std::fs::canonicalize("/proc/thread-self").expect("a thread is in /proc");
            at.send(me.clone()).ok();
            let done = work();
            tx.send((done, processor_time(&me))).ok();
        });
        let task = task.recv().expect("the scan's thread names itself");
        let began = std::time::Instant::now();
        let within = |used: Option<std::time::Duration>| {
            let used = used.expect("the scan's processor time is read");
            assert!(used < bound, "the scan took {used:?} of processor time");
        };
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok((done, used)) => {
                    within(used);
                    return done;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // A thread that has just ended sent its answer first.
                    if let Some(used) = processor_time(&task) {
                        within(Some(used));
                    }
                    assert!(began.elapsed() < WAIT_MOST, "the scan did not end");
                }
                Err(e) => panic!("the scan ended without an answer: {e}"),
            }
        }
    }

    /// The longest wait for a thread that uses no processor time.
    const WAIT_MOST: std::time::Duration = std::time::Duration::from_secs(300);

    /// The processor time one text of a chain may take. In a debug build a
    /// linear scan takes at most a tenth of a second for each, and one that
    /// reads a place again for each token around it takes 11 seconds for the
    /// text it is done with first. An optimised build is many times faster,
    /// so there [`reads_at_its_length`] is what catches such a scan.
    const CHAIN_BOUND: std::time::Duration = std::time::Duration::from_secs(2);

    /// Holds the scan of a chain to its length: `text(n)` is a chain of `n`
    /// parts, and one of `most` parts may take no more than three times as
    /// long for each part as one of an eighth of them. Both are read as often
    /// as makes the same number of parts, so a linear scan takes about as long
    /// for the one as for the other, and one that reads a place again for each
    /// token around it about eight times as long. A share of the same build on
    /// the same machine, it holds in an optimised build and in a slow one.
    /// The least of some rounds of each is taken, which a busy machine
    /// disturbs least.
    fn reads_at_its_length(most: usize, text: impl Fn(usize) -> String) {
        const PARTS: usize = 8;
        const ROUNDS: usize = 5;
        let (short, long) = (text(most / PARTS), text(most));
        let what: String = long.chars().take(24).collect();
        let (short, long) = within_processor_time(CHAIN_BOUND * 30, move || {
            let me = std::fs::canonicalize("/proc/thread-self").expect("a thread is in /proc");
            let used = || processor_time(&me).expect("the scan's processor time is read");
            let read = |text: &str, times: usize| {
                let began = used();
                for _ in 0..times {
                    std::hint::black_box((hide(text), secret(text.as_bytes())));
                }
                used() - began
            };
            // As often as takes the clock some 20 ms, or once.
            let mut times = 1;
            while times < 1024 && read(&short, times * PARTS).as_millis() < 20 {
                times *= 2;
            }
            let least = |text: &str, times: usize| {
                (0..ROUNDS)
                    .map(|_| read(text, times))
                    .min()
                    .expect("a round")
            };
            (least(&short, times * PARTS), least(&long, times))
        });
        eprintln!("{what}: {most} parts {long:?}, as many in eighths {short:?}");
        assert!(
            long < short * 3,
            "{what}: {most} parts took {long:?}, as many in eighths {short:?}"
        );
    }

    #[test]
    fn a_chain_of_prefixes_is_read_in_time() {
        // Each prefix of the chain stands in the run of the one before it.
        let text = format!("log {} end", "github_pat_".repeat(64));
        let read = hidden_in_time(text);
        assert_eq!(read, ("log github_pat_*** end".to_string(), true));
    }

    /// `text` hidden and asked whether it holds a secret, within a bound of
    /// processor time: a scan that reads a place again for each token around
    /// it does not end in time on a long chain.
    fn hidden_in_time(text: String) -> (String, bool) {
        within_processor_time(CHAIN_BOUND, move || (hide(&text), secret(text.as_bytes())))
    }

    #[test]
    fn a_long_chain_of_prefixes_is_read_in_time() {
        // Each github_pat_ stands in the run of the one before it.
        let text = format!("log {} end", "github_pat_".repeat(30_000));
        let read = hidden_in_time(text);
        assert_eq!(read, ("log github_pat_*** end".to_string(), true));
        // The Slack token starts in the run of the ghp_ token and reads the
        // prefix of each Slack token after it.
        let text = format!("log ghp_{} end", "xoxb-".repeat(60_000));
        let read = hidden_in_time(text);
        assert_eq!(read, ("log ghp_*** end".to_string(), true));
        // The same chains within the tables' bound.
        let text = format!("log {} end", "github_pat_".repeat(WORD_MOST / 11));
        let read = hidden_in_time(text);
        assert_eq!(read, ("log github_pat_*** end".to_string(), true));
        let text = format!("log ghp_{} end", "xoxb-".repeat(WORD_MOST / 5 - 1));
        let read = hidden_in_time(text);
        assert_eq!(read, ("log ghp_*** end".to_string(), true));
        reads_at_its_length(WORD_MOST / 11, |n| {
            format!("log {} end", "github_pat_".repeat(n))
        });
        reads_at_its_length(WORD_MOST / 5 - 1, |n| {
            format!("log ghp_{} end", "xoxb-".repeat(n))
        });
    }

    #[test]
    fn a_long_chain_of_glued_sk_is_read_in_time() {
        // Each glued sk- has a body that runs to the end of the word: of a
        // word, and of a key.
        let words = [
            (60_000, WORD_MOST / 5 - 1, ["ta", "sk-"].concat()),
            (50_000, WORD_MOST / 6 - 1, ["a", "sk-", "Q7"].concat()),
        ];
        for (many, most, part) in words {
            for n in [many, most] {
                let text = format!("log {} end", part.repeat(n));
                let read = hidden_in_time(text.clone());
                assert_eq!(read, (text, false));
            }
            reads_at_its_length(most, |n| format!("log {} end", part.repeat(n)));
        }
        let keys = [
            (
                25_000,
                WORD_MOST / 13 - 1,
                ["a", "sk-", "Q7rT5vW9x"].concat(),
            ),
            (
                15_000,
                WORD_MOST / 22 - 1,
                ["a", "sk-", &"b".repeat(18)].concat(),
            ),
        ];
        for (many, most, part) in keys {
            for n in [many, most] {
                let text = format!("log {} end", part.repeat(n));
                let read = hidden_in_time(text);
                assert_eq!(read, ("log ask-*** end".to_string(), true));
            }
            reads_at_its_length(most, |n| format!("log {} end", part.repeat(n)));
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
        // A linear scan of these texts takes about half a second of processor
        // time in a debug build. A scan that reads the run again for each
        // token start takes many minutes of it. The bound stands far above the
        // one and far below the other.
        let bound = std::time::Duration::from_secs(10);
        let read = within_processor_time(bound, move || {
            let hidden = texts.iter().map(|t| (hide(t), secret(t.as_bytes())));
            hidden.collect::<Vec<(String, bool)>>()
        });
        let hidden: Vec<&str> = read.iter().map(|(h, _)| h.as_str()).collect();
        assert_eq!(
            hidden,
            [
                // Text 0 is one word longer than WORD_MOST, hidden after its first prefix.
                "eyJ***",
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
            [true, true, true, true, true, true, true, false, false]
        );
    }

    #[test]
    fn a_long_text_is_read_in_tables_of_a_bounded_length() {
        // A token stands across each multiple of the bound, among plain
        // lines, or a word longer than the bound that ends in a token.
        let body = "A1b2".repeat(9);
        let tokens = [
            format!("ghp_{body}"),
            format!("github_pat_{body}-x_y"),
            format!("ghs_1234567_{JWT}"),
            format!("sk-{body}"),
            format!("xoxb-{body}"),
            format!("AKIA{}", "B7".repeat(8)),
            JWT.to_string(),
        ];
        let line = "12:00:00 agent      the cycle reads a file\n";
        let plain = "Q".repeat(WORD_MOST + 1);
        let mut text = format!("{plain}\n");
        let mut placed = 0;
        for k in (2..64).filter(|k| k % 5 != 4) {
            let token = &tokens[k % tokens.len()];
            let long = k % 5 == 0;
            let start = k * WORD_MOST - token.len() / 2 - if long { WORD_MOST } else { 0 };
            while text.len() + line.len() < start {
                text.push_str(line);
            }
            text.push_str(&" ".repeat(start - text.len()));
            if long {
                text.push_str(&"x".repeat(WORD_MOST - 1));
                text.push('.');
            }
            text.push_str(token);
            text.push('\n');
            placed += 1;
        }
        TABLE_MOST.with(|most| most.set(0));
        let hidden = hide(&text);
        assert!(secret(text.as_bytes()));
        let most = TABLE_MOST.with(std::cell::Cell::get);
        assert!(most <= WORD_MOST, "tables made for {most} bytes");
        for part in [
            body.as_str(),
            "-x_y",
            "B7B7B7B7",
            "eyJzdWIi",
            "c2lnbmF0dXJl",
        ] {
            assert!(!hidden.contains(part), "{part}");
        }
        assert_eq!(hidden.matches("***").count(), placed);
        assert!(hidden.starts_with(&format!("{plain}\n")));
        let long = format!("{}.ghp_***\n", "x".repeat(WORD_MOST - 1));
        assert!(hidden.contains(&long));
    }

    #[test]
    fn with_no_entry_to_read_nothing_is_shown() {
        let shipped = include_str!("../../../api/plugins-default");
        let read: serde_json::Value = serde_json::from_str(shipped).unwrap();
        let mut no_shapes = read.clone();
        for of in no_shapes["entries"].as_array_mut().unwrap() {
            of["entry"].as_object_mut().unwrap().remove("token_shapes");
        }
        let mut none = read;
        none["entries"] = serde_json::json!([]);
        assert!(token_shapes_of(shipped.as_bytes()).is_some());
        for bytes in ["not json", &no_shapes.to_string(), &none.to_string()] {
            let entry = token_shapes_of(bytes.as_bytes());
            assert_eq!(entry, None);
            assert_eq!(hide_with("a plain line", entry.as_deref()), UNREAD);
            assert_eq!(hide_with("", entry.as_deref()), "");
            assert!(secret_with(b"a plain line", entry.as_deref()));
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
