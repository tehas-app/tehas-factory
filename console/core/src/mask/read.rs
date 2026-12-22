//! The mask of a text read in pieces, as `console --mask` reads its input:
//! what is written is what mask() writes for the whole text, until MOST or
//! more is left uncut. Less than twice MOST bytes of the input are
//! held at once: less than MOST is kept from one piece to the next, and one
//! line of at most MOST is read before the reader looks again.
//!
//! A piece ends only at a line end the mask holds nothing open across: no
//! key block runs over it, no secret value hidden is cut by it, and no kept
//! marker, which never holds a line end. The shapes and the private names
//! are read within a line. Where something is open the piece grows to its
//! end. An end is cut only once the text is read `reach` past it, which
//! grows with the square of the longest value when a value of several lines
//! is held. With a reach past MOST, an end can be cut only behind a long
//! line.
//!
//! When MOST or more is left uncut, a key block open at its end is written
//! as the whole text writes it and hidden to its footer, and the text after
//! goes on. Anything else, a secret value, a line longer than MOST, or text
//! whose ends are not read far enough past, is hidden with the rest of the
//! input. So with a reach past MOST, an input of short lines longer than
//! MOST is hidden whole.

use super::{
    guard_markers, key_blocks, mask_by, sums, without_format, Values, ENV_SECRETS, MARKER_GAP,
    PRIVATE, SUMS, UNBUILT,
};
use std::io::{self, BufRead, Write};

/// The text a piece is read to before the reader looks for its end.
const LEAST: usize = 1 << 20;
/// The most of the input kept from one piece to the next, and the longest
/// line read whole.
const MOST: usize = 4 << 20;

/// What `from` holds, masked as mask() masks the whole text, to `to`, read
/// in pieces of less than twice MOST bytes.
pub fn mask_stream(from: &mut dyn BufRead, to: &mut dyn Write) -> io::Result<()> {
    let names = PRIVATE.get().and_then(Option::as_ref);
    Reader {
        values: &ENV_SECRETS.whole,
        sums: SUMS.get(),
        reach: ENV_SECRETS.reach,
        // The sums are not followed through the passes, nor a private name
        // of several lines through the shapes: with either, no end is cut.
        every_end: SUMS.get().is_some() || names.is_some_and(|n| n.as_str().contains('\n')),
        least: LEAST,
        most: MOST,
    }
    .read(from, to)
}

struct Reader<'a> {
    values: &'a Values,
    sums: Option<&'a sums::Sums>,
    reach: usize,
    every_end: bool,
    least: usize,
    most: usize,
}

#[derive(PartialEq)]
enum Read {
    Line,
    Full,
    End,
}

impl Reader<'_> {
    fn read(&self, from: &mut dyn BufRead, to: &mut dyn Write) -> io::Result<()> {
        if matches!(self.values, Values::Unbuilt) {
            to.write_all(UNBUILT.as_bytes())?;
            return drain(from);
        }
        let mut held: Vec<u8> = Vec::new();
        let mut next = self.least;
        loop {
            #[cfg(test)]
            HELD_MOST.with(|most| most.set(most.get().max(held.len())));
            // With MOST or more left uncut, the rest is hidden.
            if held.len() >= self.most {
                match self.past_most(from, to, std::mem::take(&mut held))? {
                    Some(rest) => {
                        held = rest;
                        next = self.least;
                        continue;
                    }
                    None => return Ok(()),
                }
            }
            // Less than MOST is held here, so one more line of at most MOST
            // keeps what is held under twice MOST.
            let most = held.len() + self.most;
            let read = read_line(from, &mut held, most)?;
            #[cfg(test)]
            HELD_MOST.with(|most| most.set(most.get().max(held.len())));
            if read == Read::End {
                return self.write(to, &held);
            }
            if held.len() < next {
                continue;
            }
            if let Some(cut) = self.cut(&held) {
                self.write(to, &held[..cut])?;
                held.drain(..cut);
                next = (2 * held.len()).max(self.least).min(self.most);
            } else {
                next = (2 * held.len()).min(self.most);
            }
        }
    }

    fn write(&self, to: &mut dyn Write, piece: &[u8]) -> io::Result<()> {
        #[cfg(test)]
        PIECE_MOST.with(|most| most.set(most.get().max(piece.len())));
        #[cfg(test)]
        PIECES.with(|n| n.set(n.get() + 1));
        let text = String::from_utf8_lossy(piece);
        to.write_all(mask_by(self.values, self.sums, &text, false).as_bytes())
    }

    /// The latest place in `held` just past a line end the mask holds
    /// nothing open across, with the text read far enough past it to tell.
    fn cut(&self, held: &[u8]) -> Option<usize> {
        if self.every_end || self.reach == usize::MAX {
            return None;
        }
        let text = without_format(&String::from_utf8_lossy(held));
        let open = open_ends(self.values, self.reach > 0, &text);
        let ends = text.rmatch_indices('\n').map(|(at, _)| at);
        let (n, _) = (0..open.len())
            .rev()
            .zip(ends)
            .find(|(n, at)| !open[*n] && text.len() - (at + 1) >= self.reach)?;
        let at = held.iter().enumerate().filter(|(_, b)| **b == b'\n').nth(n);
        at.map(|(at, _)| at + 1)
    }

    /// The text held, MOST or more, with no end to cut at. A key block open
    /// at its end is written as the whole text writes it, and then hides to
    /// its footer, the first `-----END ` behind its header: a footer of its
    /// own words ends it and the text after goes on, any other runs it to the
    /// end of the input. Anything else is hidden to the end of the input.
    fn past_most(
        &self,
        from: &mut dyn BufRead,
        to: &mut dyn Write,
        held: Vec<u8>,
    ) -> io::Result<Option<Vec<u8>>> {
        let text = without_format(&String::from_utf8_lossy(&held));
        let block = key_blocks(&text)
            .last()
            .filter(|(_, _, end)| *end == text.len())
            .and_then(|(start, _, _)| crate::secret::key_header(text.as_bytes(), *start));
        let Some((words, keep)) = block else {
            to.write_all(b"***")?;
            return drain(from).map(|()| None);
        };
        self.write(to, &held)?;
        // A footer split by the end of what was read could not be told.
        if !held.ends_with(b"\n") || text[keep..].contains("-----END ") {
            return drain(from).map(|()| None);
        }
        let words = words.to_vec();
        drop((text, held));
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = read_line(from, &mut line, self.most)?;
            if read == Read::Full {
                return drain(from).map(|()| None);
            }
            let text = without_format(&String::from_utf8_lossy(&line));
            if let Some(at) = text.find("-----END ") {
                return match crate::secret::block_footer(text.as_bytes(), at, &words) {
                    Some(end) => Ok(Some(line[raw_end(&line, end)..].to_vec())),
                    None => drain(from).map(|()| None),
                };
            }
            if read == Read::End {
                return Ok(None);
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The longest piece masked at once on this thread, and how many were.
    static PIECE_MOST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PIECES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The most of the input held at once on this thread.
    static HELD_MOST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One line of `from` added to `held`, its end too, unless `held` reaches
/// `most` first or the input ends.
fn read_line(from: &mut dyn BufRead, held: &mut Vec<u8>, most: usize) -> io::Result<Read> {
    loop {
        let room = most.saturating_sub(held.len());
        if room == 0 {
            return Ok(Read::Full);
        }
        let given = match from.fill_buf() {
            Ok(given) => given,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if given.is_empty() {
            return Ok(Read::End);
        }
        let given = &given[..given.len().min(room)];
        let line = given.iter().position(|b| *b == b'\n').map(|at| at + 1);
        let n = line.unwrap_or(given.len());
        held.extend_from_slice(&given[..n]);
        from.consume(n);
        if line.is_some() {
            return Ok(Read::Line);
        }
    }
}

/// The place in `raw` just past the first `at` bytes of its text as the mask
/// reads it, where an invalid sequence is a U+FFFD of three bytes and the
/// format characters are left out. What follows it in `raw` is no longer
/// than `raw`; the rest of that text could be three times as long.
fn raw_end(raw: &[u8], at: usize) -> usize {
    let (mut read, mut end) = (0, 0);
    for chunk in raw.utf8_chunks() {
        for c in chunk.valid().chars() {
            if read >= at {
                return end;
            }
            if !super::is_format(c) {
                read += c.len_utf8();
            }
            end += c.len_utf8();
        }
        if read >= at {
            return end;
        }
        if !chunk.invalid().is_empty() {
            read += char::REPLACEMENT_CHARACTER.len_utf8();
        }
        end += chunk.invalid().len();
    }
    end
}

/// The rest of `from` read and left out.
fn drain(from: &mut dyn BufRead) -> io::Result<()> {
    loop {
        let n = match from.fill_buf() {
            Ok(given) => given.len(),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if n == 0 {
            return Ok(());
        }
        from.consume(n);
    }
}

/// Each line end of `text`, in order, and whether the mask holds something
/// open across it: a key block, or with `values` asked, a secret value
/// hidden over it. `text` is as the mask reads it, without its format
/// characters.
fn open_ends(values: &Values, values_asked: bool, text: &str) -> Vec<bool> {
    let ends = |s: &str| s.bytes().filter(|b| *b == b'\n').count();
    let mut open = vec![false; ends(text)];
    let piece = |piece: &str, first: usize, open: &mut [bool]| {
        if values_asked {
            let mut ids: Vec<usize> = (first..first + ends(piece)).collect();
            values.hide_holding(&guard_markers(piece).0, Some((&mut ids, open)));
        }
    };
    let (mut from, mut first) = (0, 0);
    for (start, _, end) in key_blocks(text) {
        piece(&text[from..start], first, &mut open);
        first += ends(&text[from..start]);
        let n = ends(&text[start..end]);
        open[first..first + n].fill(true);
        first += n;
        from = end;
    }
    piece(&text[from..], first, &mut open);
    open
}

/// The line ends of `s` inside one of `found`, sorted and apart, marked in
/// `held`; `ids` names each end of `s` in turn and is left naming the others.
pub(super) fn hold_ends(
    s: &str,
    found: &[std::ops::Range<usize>],
    ids: &mut Vec<usize>,
    held: &mut [bool],
) {
    let mut spans = found.iter().peekable();
    let mut kept = Vec::with_capacity(ids.len());
    for ((at, _), id) in s.match_indices('\n').zip(ids.iter()) {
        while spans.next_if(|r| r.end <= at).is_some() {}
        if spans.peek().is_some_and(|r| r.start <= at) {
            held[*id] = true;
        } else {
            kept.push(*id);
        }
    }
    *ids = kept;
}

/// How far past a line end the text must be read before the mask can tell
/// whether a value of `list` is hidden over that end: 0 when no value holds
/// a line end. A value hidden over an end is read whole within its length of
/// it. Each pass of `values` may choose another value near the end of what
/// was read, within its longest value of the text it is given, whose `***`
/// may each stand for a value of the longest. A value of several lines that
/// holds a `*` may be met in the stars of a value before it, and a gap
/// stands for a marker of any length: with either, never far enough.
pub(super) fn reach(list: &[String], values: &Values) -> usize {
    let lines = list.iter().filter(|v| v.contains('\n'));
    let Some(longest_lines) = lines.clone().map(String::len).max() else {
        return 0;
    };
    let gap = list.iter().any(|v| v.contains(MARKER_GAP));
    if gap || lines.clone().any(|v| v.contains('*')) {
        return usize::MAX;
    }
    let longest = list.iter().map(String::len).max().unwrap_or(0);
    let passes = match values {
        Values::Steps(steps) => steps.len(),
        Values::Unbuilt => 0,
    };
    let pass = longest.saturating_mul(longest.div_ceil(3) + 1);
    longest_lines.saturating_add(passes.saturating_mul(pass))
}

#[cfg(test)]
mod tests;
