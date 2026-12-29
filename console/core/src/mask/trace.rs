//! A text on its way through the passes of the mask, and what each piece of it
//! stood for in the text as it came. The mask replaces step by step, and a
//! later pass reads what an earlier one wrote: the trace tells the places that
//! all of them hide in the raw text. What is found there apart from them is
//! hidden beside those places, once and at the end, so it takes nothing from
//! any pass.
//!
//! Only the places that were replaced are kept, not one for each byte.

use std::ops::Range;

/// A piece of the text that a pass wrote, and what it stands for.
#[derive(Clone)]
struct Cut {
    at: Range<usize>,
    of: Range<usize>,
    // A marker that stands as the mask writes it: it hides nothing, and
    // nothing hides it.
    marker: bool,
}

/// The text of a stretch of the raw text, as the passes left it so far.
#[derive(Clone)]
pub(super) struct Trace {
    text: String,
    // In order and apart. Between them the text is as it came.
    cuts: Vec<Cut>,
    // Where the stretch starts in the raw text.
    from: usize,
}

impl Trace {
    /// `s` as it came, which starts at `from` in the raw text.
    pub(super) fn of(s: &str, from: usize) -> Trace {
        Trace {
            text: s.to_string(),
            cuts: Vec::new(),
            from,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    #[cfg(test)]
    pub(super) fn into_text(self) -> String {
        self.text
    }

    /// The stretch of the raw text that `r` stands for. A piece of a cut
    /// stands for all that the cut does.
    pub(super) fn raw(&self, r: &Range<usize>) -> Range<usize> {
        let start = self.place(self.cuts.partition_point(|c| c.at.end <= r.start), r.start);
        let after = self.cuts.partition_point(|c| c.at.start < r.end);
        let end = match after.checked_sub(1).map(|i| &self.cuts[i]) {
            Some(cut) if r.end <= cut.at.end => cut.of.end,
            _ => self.place(after, r.end),
        };
        // An empty piece stands behind what is left out at its place.
        start..end.max(start)
    }

    // The raw place of `at`, with `cut` the first that ends behind it.
    fn place(&self, cut: usize, at: usize) -> usize {
        match self.cuts.get(cut) {
            Some(cut) if cut.at.start <= at => return cut.of.start,
            _ => {}
        }
        match cut.checked_sub(1).map(|i| &self.cuts[i]) {
            Some(before) => before.of.end + (at - before.at.end),
            None => self.from + at,
        }
    }

    /// The raw stretches that were replaced, in order; a marker is none.
    pub(super) fn places(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.cuts.iter().filter(|c| !c.marker).map(|c| c.of.clone())
    }

    /// The raw stretches where a marker stands, in order.
    pub(super) fn markers(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        let stand = self.cuts.iter().filter(|c| c.marker && !c.at.is_empty());
        stand.map(|c| c.of.clone())
    }

    /// The text after this one, which stands behind it in the raw text too.
    pub(super) fn push(&mut self, next: &Trace) {
        self.push_part(next, 0..next.text.len());
    }

    /// A piece of `other` after this text. What was left out of the raw text
    /// at either end of the piece goes with it.
    fn push_part(&mut self, other: &Trace, r: Range<usize>) {
        let left_out = |c: &Cut, at: usize| c.at.is_empty() && c.at.start == at;
        let before = |c: &Cut| c.at.end <= r.start && !left_out(c, r.start);
        let first = other.cuts.partition_point(before);
        if self.text.is_empty() && self.cuts.is_empty() {
            let cut = other.cuts.get(first).filter(|c| left_out(c, r.start));
            self.from =
                cut.map_or_else(|| other.raw(&(r.start..r.start)).start, |cut| cut.of.start);
        }
        let start = self.text.len();
        self.text.push_str(&other.text[r.clone()]);
        for cut in other.cuts[first..]
            .iter()
            .take_while(|c| c.at.start < r.end || left_out(c, r.end))
        {
            // Nothing is left out twice, before an empty cut and behind it.
            let twice = |last: &Cut| last.of.end >= cut.of.end;
            if cut.at.is_empty() && self.cuts.last().is_some_and(twice) {
                continue;
            }
            let from = cut.at.start.max(r.start) - r.start;
            let to = cut.at.end.min(r.end) - r.start;
            self.cuts.push(Cut {
                at: start + from..start + to,
                ..cut.clone()
            });
        }
    }

    /// `text` in place of the raw stretch `of`, after this text.
    pub(super) fn push_cut(&mut self, text: &str, of: Range<usize>, marker: bool) {
        if self.text.is_empty() && self.cuts.is_empty() {
            self.from = of.start;
        }
        let at = self.text.len();
        self.text.push_str(text);
        self.cuts.push(Cut {
            at: at..self.text.len(),
            of,
            marker,
        });
    }

    /// The piece `r` of the text, as a trace of its own.
    pub(super) fn part(&self, r: Range<usize>) -> Trace {
        let mut out = Trace::of("", 0);
        out.push_part(self, r);
        out
    }

    /// Each stretch of the text replaced by the text beside it. They are in
    /// order and apart.
    pub(super) fn replace<T: AsRef<str>>(&mut self, edits: &[(Range<usize>, T)]) {
        self.write(
            edits
                .iter()
                .map(|(r, text)| (r.clone(), text.as_ref(), false)),
        );
    }

    /// The same for markers, which hide nothing.
    pub(super) fn put_markers(&mut self, edits: &[(Range<usize>, &str)]) {
        self.write(edits.iter().map(|(r, text)| (r.clone(), *text, true)));
    }

    /// The text of `next`, which more passes made of this one's, traced to the
    /// raw text of this one.
    pub(super) fn then(&self, next: &Trace) -> Trace {
        let mut out = Trace::of("", self.from);
        let mut from = 0;
        for cut in &next.cuts {
            // Two pieces of one cut stand for the same stretch.
            if from <= cut.of.start {
                out.push_part(self, from..cut.of.start);
            }
            let text = &next.text[cut.at.clone()];
            out.push_cut(text, self.raw(&cut.of), cut.marker);
            from = from.max(cut.of.end);
        }
        out.push_part(self, from..self.text.len());
        debug_assert_eq!(out.text, next.text);
        out
    }

    /// Each of the stretches left out. They hide nothing.
    pub(super) fn leave_out(&mut self, places: Vec<Range<usize>>) {
        self.write(places.into_iter().map(|r| (r, "", true)));
    }

    /// A marker inside one of `places`, which are in order and apart, is
    /// hidden with it like any other text.
    pub(super) fn unmark(&mut self, places: &[Range<usize>]) {
        for cut in &mut self.cuts {
            let first = places.partition_point(|p| p.end < cut.of.end);
            let inside = places.get(first).is_some_and(|p| p.start <= cut.of.start);
            cut.marker &= !inside;
        }
    }

    fn write<'a>(&mut self, edits: impl Iterator<Item = (Range<usize>, &'a str, bool)>) {
        let mut edits = edits.peekable();
        if edits.peek().is_none() {
            return;
        }
        let mut out = Trace::of("", self.from);
        out.text.reserve(self.text.len());
        let mut from = 0;
        for (r, text, marker) in edits {
            out.push_part(self, from..r.start);
            out.push_cut(text, self.raw(&r), marker);
            from = r.end;
        }
        out.push_part(self, from..self.text.len());
        *self = out;
    }

    /// The text with `more` of the raw text hidden: each stretch of `raw` that
    /// a pass replaced or `more` names is written once. A marker stands.
    pub(super) fn hiding(self, raw: &str, more: Vec<Range<usize>>) -> String {
        if more.is_empty() {
            return self.text;
        }
        let mut shown: Vec<(Range<usize>, Option<&str>)> = Vec::new();
        for cut in &self.cuts {
            shown.push((cut.of.clone(), Some(&self.text[cut.at.clone()])));
        }
        let markers: Vec<&Range<usize>> = self
            .cuts
            .iter()
            .filter(|c| c.marker && !c.at.is_empty())
            .map(|c| &c.of)
            .collect();
        for r in more {
            let mut from = r.start;
            let first = markers.partition_point(|m| m.end <= r.start);
            for m in markers[first..].iter().take_while(|m| m.start < r.end) {
                if from < m.start {
                    shown.push((from..m.start, None));
                }
                from = from.max(m.end);
            }
            if from < r.end {
                shown.push((from..r.end, None));
            }
        }
        shown.sort_by_key(|(r, _)| r.start);
        let mut out = String::with_capacity(self.text.len());
        let mut pos = self.from;
        let mut i = 0;
        while i < shown.len() {
            let start = shown[i].0.start;
            let (mut end, mut j) = (shown[i].0.end, i + 1);
            while j < shown.len() && shown[j].0.start < end {
                end = end.max(shown[j].0.end);
                j += 1;
            }
            out.push_str(&raw[pos..start]);
            if shown[i..j].iter().any(|(_, text)| text.is_none()) {
                out.push_str("***");
            } else {
                out.extend(shown[i..j].iter().filter_map(|(_, text)| *text));
            }
            pos = end;
            i = j;
        }
        out.push_str(&raw[pos..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Trace;

    /// A stretch left out moves no place, wherever the text beside it is cut.
    #[test]
    fn a_stretch_left_out_moves_no_place() {
        let raw = "-ab-cd-ef-";
        let without = || {
            let mut text = Trace::of(raw, 0);
            text.leave_out(vec![0..1, 3..4, 6..7, 9..10]);
            assert_eq!(text.text(), "abcdef");
            text
        };
        for (edits, places, want) in [
            ([(0..2, "*"), (2..4, "+")], [1..3, 4..6], "*+ef"),
            ([(0..2, "*"), (4..6, "+")], [1..3, 7..9], "*cd+"),
            ([(1..3, "*"), (5..6, "+")], [2..5, 8..9], "a*de+"),
        ] {
            let mut text = without();
            text.replace(&edits);
            // The same as the passes on a text of its own make them.
            let mut next = Trace::of("abcdef", 0);
            next.replace(&edits);
            for text in [text, without().then(&next)] {
                assert_eq!(text.places().collect::<Vec<_>>(), places);
                assert_eq!(text.clone().hiding(raw, vec![0..0; 1]), want);
                assert_eq!(text.hiding(raw, vec![0..10; 1]), "***");
            }
        }
        // An edit of nothing, as a key's header with no body behind it is one.
        let edits = [(2..2, "*"), (6..6, "+")];
        let mut text = without();
        text.replace(&edits);
        let mut next = Trace::of("abcdef", 0);
        next.replace(&edits);
        for text in [text, without().then(&next)] {
            assert_eq!(text.text(), "ab*cdef+");
            assert_eq!(text.places().collect::<Vec<_>>(), [4..4, 10..10]);
            assert_eq!(text.hiding(raw, vec![0..0; 1]), "ab*cdef+");
        }
    }
}
