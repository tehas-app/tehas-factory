//! The kept access log of one day in memory: which key read which log of which
//! run, and counts of all else. It writes nothing. [`super::keeper`] has it on
//! the disk.
//!
//! One key adds at most [`OF_A_KEY`] of lines for the files it read, then as
//! much again of one line for each run, and then a single line with a count.

use std::collections::BTreeMap;

use tehas_core::read_access::{line_of, KeyId, Kind, Line, LogWord, RouteWord, RunId, Span};

/// The bytes of lines that a key has in a day with the files named, and again
/// as many without them.
pub(super) const OF_A_KEY: u64 = 256 << 10;
/// What the digits of a count may add to a line.
const COUNT_ROOM: u64 = 6;

/// Where a read is counted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Run(RunId, Option<LogWord>),
    More,
}

#[derive(Default)]
struct OfKey {
    reads: BTreeMap<(RunId, Option<LogWord>), Span>,
    /// The bytes of the lines with a file, and of those without.
    bytes: [u64; 2],
    more: Option<Span>,
    routes: BTreeMap<RouteWord, u64>,
    refused: BTreeMap<Kind, u64>,
}

pub(super) struct Book {
    pub day: i64,
    keys: BTreeMap<KeyId, OfKey>,
    strangers: BTreeMap<Kind, u64>,
    closed: u64,
    /// Whether it has something that the file has not.
    pub is_changed: bool,
}

fn cost(line: &Line) -> u64 {
    line_of(line).len() as u64 + COUNT_ROOM
}

fn add(to: &mut u64, count: u64) {
    *to = to.saturating_add(count);
}

fn read_line(key: &KeyId, run: &RunId, file: Option<LogWord>, span: Span) -> Line {
    Line::Read {
        key: key.clone(),
        run: run.clone(),
        file,
        span,
    }
}

impl Book {
    /// The day `day`, of which the file has `lines`.
    pub fn of(day: i64, lines: Vec<Line>) -> Book {
        let mut book = Book {
            day,
            keys: BTreeMap::new(),
            strangers: BTreeMap::new(),
            closed: 0,
            is_changed: false,
        };
        for line in lines {
            match line {
                Line::Read {
                    key,
                    run,
                    file,
                    span,
                } => book.join(&key, Place::Run(run, file), span),
                Line::More { key, span } => book.join(&key, Place::More, span),
                Line::Route { key, route, count } => book.answered(&key, route, count),
                Line::Refused { key, kind, count } => book.refused(Some(&key), kind, count),
                Line::Stranger { kind, count } => book.refused(None, kind, count),
                Line::Closed { count } => book.closed(count),
            }
        }
        book.is_changed = false;
        book
    }

    /// Where a read of `file` of `run` by `key` belongs, and the line that must
    /// be on the disk before it is given. None for one that is there already.
    pub fn place(
        &self,
        key: &KeyId,
        run: &RunId,
        file: LogWord,
        now: i64,
    ) -> (Place, Option<Line>) {
        let none = OfKey::default();
        let of = self.keys.get(key).unwrap_or(&none);
        for file in [Some(file), None] {
            if of.reads.contains_key(&(run.clone(), file)) {
                return (Place::Run(run.clone(), file), None);
            }
            let line = read_line(key, run, file, Span::once(now));
            if of.bytes[usize::from(file.is_none())] + cost(&line) <= OF_A_KEY {
                return (Place::Run(run.clone(), file), Some(line));
            }
        }
        let line = of.more.is_none().then(|| Line::More {
            key: key.clone(),
            span: Span::once(now),
        });
        (Place::More, line)
    }

    /// Count a read that is on the disk.
    pub fn join(&mut self, key: &KeyId, place: Place, span: Span) {
        self.is_changed = true;
        let of = self.keys.entry(key.clone()).or_default();
        match place {
            Place::Run(run, file) => {
                let bytes = &mut of.bytes[usize::from(file.is_none())];
                let cost = cost(&read_line(key, &run, file, span));
                of.reads
                    .entry((run, file))
                    .and_modify(|was| was.join(span))
                    .or_insert_with(|| {
                        *bytes += cost;
                        span
                    });
            }
            Place::More => match &mut of.more {
                Some(was) => was.join(span),
                none => *none = Some(span),
            },
        }
    }

    pub fn answered(&mut self, key: &KeyId, route: RouteWord, count: u64) {
        self.is_changed = true;
        let of = self.keys.entry(key.clone()).or_default();
        add(of.routes.entry(route).or_default(), count);
    }

    /// Refusals of a key, or of nobody who showed a good one.
    pub fn refused(&mut self, key: Option<&KeyId>, kind: Kind, count: u64) {
        self.is_changed = true;
        let counts = match key {
            Some(key) => &mut self.keys.entry(key.clone()).or_default().refused,
            None => &mut self.strangers,
        };
        add(counts.entry(kind).or_default(), count);
    }

    pub fn closed(&mut self, count: u64) {
        self.is_changed = true;
        add(&mut self.closed, count);
    }

    /// The whole file of the day.
    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for (key, of) in &self.keys {
            let reads = of.reads.iter();
            lines.extend(reads.map(|((run, file), span)| read_line(key, run, *file, *span)));
            lines.extend(of.more.map(|span| Line::More {
                key: key.clone(),
                span,
            }));
            lines.extend(of.routes.iter().map(|(route, count)| Line::Route {
                key: key.clone(),
                route: *route,
                count: *count,
            }));
            lines.extend(of.refused.iter().map(|(kind, count)| Line::Refused {
                key: key.clone(),
                kind: *kind,
                count: *count,
            }));
        }
        lines.extend(self.strangers.iter().map(|(kind, count)| Line::Stranger {
            kind: *kind,
            count: *count,
        }));
        lines.extend((self.closed > 0).then_some(Line::Closed { count: self.closed }));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn key(n: u32) -> KeyId {
        KeyId::of(&format!("{n:08x}")).unwrap()
    }

    fn run(n: u32) -> RunId {
        RunId::of(&format!("work-{}-1792485967", 1000 + n)).unwrap()
    }

    /// A read as the keeper makes it. The line that was asked for first.
    fn reads(book: &mut Book, key: &KeyId, run: &RunId, file: &str, now: i64) -> Option<Line> {
        let (place, line) = book.place(key, run, LogWord::of(file).unwrap(), now);
        book.join(key, place, Span::once(now));
        line
    }

    /// The harm: a thief wipes out the trace of what he read, or fills the disk.
    #[test]
    fn a_key_that_reads_without_end_keeps_its_first_lines_and_a_bound() {
        let mut book = Book::of(0, vec![]);
        let (honest, thief) = (key(1), key(2));
        assert!(reads(&mut book, &honest, &run(0), "err", NOW).is_some());
        let mut asked = 0;
        for n in 0..4000 {
            for file in ["err", "console"] {
                asked += u64::from(reads(&mut book, &thief, &run(n), file, NOW + 1).is_some());
                assert!(reads(&mut book, &thief, &run(n), file, NOW + 2).is_none());
            }
        }
        let lines = book.lines();
        let of = |key: &KeyId| {
            let of = lines.iter().filter(|l| l.key() == Some(key));
            of.cloned().collect::<Vec<_>>()
        };
        assert_eq!(of(&honest).len(), 1);
        let of = of(&thief);
        assert_eq!(asked, of.len() as u64);
        let (mut named, mut bare, mut more, mut count) = (0, 0, 0, 0);
        for line in &of {
            match line {
                Line::Read { file, span, .. } => {
                    *(if file.is_some() {
                        &mut named
                    } else {
                        &mut bare
                    }) += 1;
                    count += span.count;
                }
                Line::More { span, .. } => {
                    more += 1;
                    count += span.count;
                    assert!(span.count > 1);
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!((more, count), (1, 16_000));
        assert!((1700..2100).contains(&named), "{named}");
        assert!(bare > 1700, "{bare}");
        let bytes: usize = of.iter().map(|l| line_of(l).len()).sum();
        assert!(bytes as u64 <= 2 * OF_A_KEY + 200, "{bytes}");
        // The first run with both its files, and each run of the first ones.
        for file in ["err", "console"] {
            assert_eq!(reads(&mut book, &thief, &run(0), file, NOW), None);
        }
        for n in 0..(named + bare) / 2 {
            let is_named = |l: &Line| matches!(l, Line::Read { run: r, .. } if *r == run(n));
            assert!(of.iter().any(is_named), "{n}");
        }
    }

    #[test]
    fn a_day_reads_back_as_it_was_and_counts_on() {
        let mut book = Book::of(0, vec![]);
        reads(&mut book, &key(1), &run(1), "err", NOW);
        reads(&mut book, &key(1), &run(1), "err", NOW + 9);
        let status = RouteWord::of("read-status").unwrap();
        let kind = |word| Kind::of(word).unwrap();
        book.answered(&key(1), status, 3);
        book.refused(Some(&key(1)), kind("busy"), 2);
        book.refused(None, kind("no-key"), 400);
        book.closed(5);
        let mut book = Book::of(0, book.lines());
        assert!(!book.is_changed);
        assert_eq!(reads(&mut book, &key(1), &run(1), "err", NOW + 20), None);
        assert!(book.is_changed);
        book.answered(&key(1), status, 1);
        book.refused(None, kind("no-key"), 1);
        book.closed(1);
        let span = Span {
            first: NOW,
            last: NOW + 20,
            count: 3,
        };
        let want = [
            read_line(&key(1), &run(1), LogWord::of("err"), span),
            Line::Route {
                key: key(1),
                route: status,
                count: 4,
            },
            Line::Refused {
                key: key(1),
                kind: kind("busy"),
                count: 2,
            },
            Line::Stranger {
                kind: kind("no-key"),
                count: 401,
            },
            Line::Closed { count: 6 },
        ];
        assert_eq!(book.lines(), want);
    }
}
