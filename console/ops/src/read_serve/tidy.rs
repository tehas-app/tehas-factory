//! How the kept access log is shortened: by age, and by its size in all.
//!
//! By age goes what tells of a key that left 90 days ago, and the counts of
//! strangers of that age, while the clock can be trusted. At the bound the
//! counts go first, then the reads of the oldest days are shrunk to one line for
//! each key and run, and only then lines are dropped, a key's first day last.
//!
//! The log of the keys is not touched here: the line of a removal stays for
//! good. Today's file and yesterday's are the keeper's.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use tehas_core::read_access::{day_of, line_of, KeyId, Line, RunId, Span};
use tehas_core::read_folder::{Access, AccessFile, Lines};

/// The bound of all that is in the folder.
pub(super) const IN_ALL: u64 = 512 << 20;
/// How long it is kept after the key left, and the counts of strangers, in days.
const DAYS: i64 = 90;
/// What a key can add until the next look, a change of the day among it.
const ROOM_OF_A_KEY: u64 = 1 << 20;

/// The keys as the list and their log have them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Stay {
    pub here: BTreeSet<KeyId>,
    /// When each other key was taken out.
    pub left: BTreeMap<KeyId, i64>,
}

impl Stay {
    /// Whether what tells of `key` on `day` has had its time. A key that
    /// nothing is known of keeps its lines.
    fn is_over(&self, key: &KeyId, day: i64, today: i64) -> bool {
        let left = self.left.get(key).filter(|_| !self.here.contains(key));
        left.is_some_and(|left| day_of(*left).max(day) + DAYS < today)
    }
}

pub(super) struct Tidy<'a> {
    pub access: &'a Access,
    pub today: i64,
    /// None when the keys cannot be read: then nothing of a key goes by age.
    pub keys: Option<Stay>,
    /// Whether the clock can be trusted. Nothing goes by age without.
    pub is_clock_good: bool,
    pub bound: u64,
    /// Whether to stop between two files.
    pub is_over: &'a dyn Fn() -> bool,
}

/// The oldest and the latest day of what a line tells, `day` for a count.
fn days(line: &Line, day: i64) -> (i64, i64) {
    match line {
        Line::Read { span, .. } | Line::More { span, .. } => {
            (day_of(span.first), day_of(span.last))
        }
        _ => (day, day),
    }
}

fn bytes(lines: &[Line]) -> u64 {
    lines.iter().map(|line| line_of(line).len() as u64).sum()
}

/// The lines of one key over many days: one for each run, and one for all that
/// is not listed.
#[derive(Default)]
struct Shrunk {
    runs: BTreeMap<RunId, Span>,
    more: Option<Span>,
}

impl Shrunk {
    fn of(lines: Vec<Line>) -> Shrunk {
        let mut all = Shrunk::default();
        for line in lines {
            all.take(line);
        }
        all
    }

    fn take(&mut self, line: Line) {
        match line {
            Line::Read { run, span, .. } => {
                let was = self.runs.entry(run).or_insert(Span { count: 0, ..span });
                was.join(span);
            }
            Line::More { span, .. } => {
                let was = self.more.get_or_insert(Span { count: 0, ..span });
                was.join(span);
            }
            _ => {}
        }
    }

    /// Whether this has what `line` tells. The days are taken in their order, so
    /// a time that is not after the last one is of a day that a cut run took in
    /// and left in its file.
    fn has(&self, line: &Line) -> bool {
        match line {
            Line::Read { run, span, .. } => {
                let was = self.runs.get(run);
                was.is_some_and(|was| was.last >= span.last)
            }
            Line::More { span, .. } => self.more.is_some_and(|was| was.last >= span.last),
            _ => false,
        }
    }

    fn lines(self, key: &KeyId) -> Vec<Line> {
        let runs = self.runs.into_iter().map(|(run, span)| Line::Read {
            key: key.clone(),
            run,
            file: None,
            span,
        });
        let more = self.more.map(|span| Line::More {
            key: key.clone(),
            span,
        });
        runs.chain(more).collect()
    }
}

impl Tidy<'_> {
    pub fn run(&self) -> io::Result<()> {
        if self.is_clock_good {
            self.by_age()?;
        }
        let keys = self.keys.as_ref().map_or(0, |keys| keys.here.len()) as u64;
        let most = self
            .bound
            .saturating_sub((keys + 1) * ROOM_OF_A_KEY.min(self.bound / 100));
        self.by_size(most)
    }

    /// The files that this may change: a day's, the oldest first, then a key's.
    fn files(&self) -> io::Result<Vec<(AccessFile, u64)>> {
        let mut files = self.access.files()?;
        files.retain(|(file, _)| !matches!(file, AccessFile::Day(day) if *day > self.today - 2));
        files.sort();
        Ok(files)
    }

    /// The lines of a file, None for one that cannot be read whole: it stays as
    /// it is, for a person to look at.
    fn lines(&self, file: &AccessFile) -> Option<Vec<Line>> {
        match self.access.read(file) {
            Ok(Some(Lines {
                lines,
                is_damaged: false,
            })) => Some(lines),
            _ => None,
        }
    }

    fn put(&self, file: &AccessFile, lines: &[Line]) -> io::Result<u64> {
        if lines.is_empty() {
            return self.access.remove(file).map(|()| 0);
        }
        self.access.replace(file, lines)
    }

    fn by_age(&self) -> io::Result<()> {
        for (file, _) in self.files()? {
            if (self.is_over)() {
                return Ok(());
            }
            let Some(mut lines) = self.lines(&file) else {
                continue;
            };
            let count = lines.len();
            let day = match file {
                AccessFile::Day(day) => day,
                AccessFile::Key(_) => i64::MIN,
            };
            lines.retain(|line| match (line.key(), &self.keys) {
                (Some(key), Some(keys)) => !keys.is_over(key, days(line, day).1, self.today),
                (Some(_), None) => true,
                (None, _) => day + DAYS >= self.today,
            });
            if lines.len() != count {
                self.put(&file, &lines)?;
            }
        }
        Ok(())
    }

    fn by_size(&self, most: u64) -> io::Result<()> {
        let mut size = self.access.size()?;
        // The counts, one kind after the other.
        let counts: [fn(&Line) -> bool; 3] = [
            |line| matches!(line, Line::Stranger { .. } | Line::Closed { .. }),
            |line| matches!(line, Line::Refused { .. }),
            |line| matches!(line, Line::Route { .. }),
        ];
        for goes in counts {
            for (file, was) in self.files()? {
                if size <= most || (self.is_over)() {
                    return Ok(());
                }
                let Some(mut lines) = self.lines(&file) else {
                    continue;
                };
                let count = lines.len();
                lines.retain(|line| !goes(line));
                if lines.len() != count {
                    size = size - was + self.put(&file, &lines)?;
                }
            }
        }
        for (file, was) in self.files()? {
            if size <= most || (self.is_over)() {
                return Ok(());
            }
            if let (AccessFile::Day(_), Some(lines)) = (&file, self.lines(&file)) {
                size = self.shrink(&file, was, lines, size, most)?;
            }
        }
        // First without the first day of any key, then with it.
        for with_first in [false, true] {
            let mut files = self.files()?;
            files.sort_by_key(|(_, len)| std::cmp::Reverse(*len));
            for (file, was) in files {
                if size <= most || (self.is_over)() {
                    return Ok(());
                }
                if let (AccessFile::Key(key), Some(lines)) = (&file, self.lines(&file)) {
                    let lines = dropped(key, lines, size - most, with_first);
                    size = size - was + self.put(&file, &lines)?;
                }
            }
        }
        Ok(())
    }

    /// Move the reads of the day `file`, which has no counts any more, to the
    /// files of their keys until it is
    /// enough, the key with the most lines first. The size in all after it.
    fn shrink(
        &self,
        file: &AccessFile,
        was: u64,
        lines: Vec<Line>,
        mut size: u64,
        most: u64,
    ) -> io::Result<u64> {
        let mut of: BTreeMap<KeyId, Vec<Line>> = BTreeMap::new();
        let mut rest = Vec::new();
        for line in lines {
            match line.key().cloned() {
                Some(key) => of.entry(key).or_default().push(line),
                None => rest.push(line),
            }
        }
        let mut of: Vec<_> = of.into_iter().collect();
        of.sort_by_key(|(_, lines)| std::cmp::Reverse(lines.len()));
        for (key, mut lines) in of {
            let to = AccessFile::Key(key.clone());
            let old = self.access.read(&to)?.unwrap_or_default();
            if old.is_damaged {
                rest.extend(lines);
                continue;
            }
            let before = bytes(&old.lines);
            let gone = bytes(&lines);
            let mut all = Shrunk::of(old.lines);
            lines.retain(|line| !all.has(line));
            if size <= most {
                rest.extend(lines);
                continue;
            }
            lines.into_iter().for_each(|line| all.take(line));
            // The key's file first: a cut leaves the day in both and in none of
            // them too little.
            let after = self.access.replace(&to, &all.lines(&key))?;
            size = (size + after).saturating_sub(before + gone);
        }
        let left = self.put(file, &rest)?;
        debug_assert!(left <= was);
        self.access.size()
    }
}

/// `lines` of `key` without the oldest ones, until `much` bytes are gone. The
/// key's first day stays unless `with_first`. The last line counts those that
/// are gone.
fn dropped(key: &KeyId, lines: Vec<Line>, much: u64, with_first: bool) -> Vec<Line> {
    let mut all = Shrunk::of(lines);
    let Some(first) = all.runs.values().map(|span| day_of(span.first)).min() else {
        return all.lines(key);
    };
    let mut runs: Vec<(RunId, Span)> = std::mem::take(&mut all.runs).into_iter().collect();
    runs.sort_by_key(|(_, span)| (span.last, span.first));
    let mut gone = 0;
    for (run, span) in runs {
        let is_first = day_of(span.first) == first;
        // The line that counts them takes room too.
        if gone >= much + 200 || (is_first && !with_first) {
            all.runs.insert(run, span);
            continue;
        }
        let line = Line::Read {
            key: key.clone(),
            run,
            file: None,
            span,
        };
        gone += line_of(&line).len() as u64;
        all.take(Line::More {
            key: key.clone(),
            span,
        });
    }
    all.lines(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tehas_core::home::Home;
    use tehas_core::read_access::{Kind, LogWord, RouteWord};
    use tehas_core::read_folder::ReadFolder;
    use tehas_core::testdir::TestDir;

    const DAY: i64 = 86_400;
    const TODAY: i64 = 20_833;

    fn key(n: u32) -> KeyId {
        KeyId::of(&format!("{n:08x}")).unwrap()
    }

    fn run(n: u32) -> RunId {
        RunId::of(&format!("work-{}-1792485967", 1000 + n)).unwrap()
    }

    fn read(of: u32, n: u32, file: Option<&str>, day: i64) -> Line {
        Line::Read {
            key: key(of),
            run: run(n),
            file: file.and_then(LogWord::of),
            span: Span::once(day * DAY + 60),
        }
    }

    fn counts(of: u32) -> [Line; 4] {
        let kind = Kind::of("no-key").unwrap();
        [
            Line::Route {
                key: key(of),
                route: RouteWord::of("read-status").unwrap(),
                count: 3,
            },
            Line::Refused {
                key: key(of),
                kind,
                count: 3,
            },
            Line::Stranger { kind, count: 3 },
            Line::Closed { count: 3 },
        ]
    }

    struct Log {
        dir: TestDir,
        access: Access,
    }

    impl Log {
        fn new(name: &str) -> Log {
            let dir = TestDir::new(name);
            let folder = ReadFolder::of(&Home::new(dir.path()));
            let access = folder.access(Duration::ZERO).unwrap();
            Log { dir, access }
        }

        fn put(&self, day: i64, lines: &[Line]) {
            self.access.replace(&AccessFile::Day(day), lines).unwrap();
        }

        fn lines(&self, file: &AccessFile) -> Vec<Line> {
            self.access.read(file).unwrap().unwrap_or_default().lines
        }

        fn all(&self) -> Vec<Line> {
            let mut files = self.access.files().unwrap();
            files.sort();
            files
                .iter()
                .flat_map(|(file, _)| self.lines(file))
                .collect()
        }

        fn tidy(&self, keys: Option<Stay>, is_clock_good: bool, bound: u64) {
            let tidy = Tidy {
                access: &self.access,
                today: TODAY,
                keys,
                is_clock_good,
                bound,
                is_over: &|| false,
            };
            tidy.run().unwrap();
        }
    }

    fn stay(here: &[u32], left: &[(u32, i64)]) -> Option<Stay> {
        Some(Stay {
            here: here.iter().map(|n| key(*n)).collect(),
            left: left.iter().map(|(n, day)| (key(*n), day * DAY)).collect(),
        })
    }

    #[test]
    fn a_key_that_left_90_days_ago_and_old_strangers_go_and_nothing_else() {
        let log = Log::new("tidy-age");
        let old = TODAY - 400;
        let of = |n: u32| [vec![read(n, 1, Some("err"), old)], counts(n)[..2].to_vec()].concat();
        log.put(
            old,
            &[of(1), of(2), of(3), of(4), counts(1)[2..].to_vec()].concat(),
        );
        let shrunk = AccessFile::Key(key(2));
        log.access
            .replace(&shrunk, &[read(2, 9, None, old)])
            .unwrap();
        // The clock was years behind as this one was taken out.
        log.put(
            TODAY - 80,
            &[vec![read(5, 1, None, TODAY - 80)], counts(5)[2..].to_vec()].concat(),
        );
        let keys = || stay(&[1], &[(2, TODAY - 91), (3, TODAY - 90), (5, 0), (1, 0)]);
        let before = log.all();
        // The harm: a clock that is far ahead deletes the evidence.
        log.tidy(keys(), false, IN_ALL);
        assert_eq!(log.all(), before);
        log.tidy(None, true, IN_ALL);
        assert_eq!(log.all().len(), before.len() - 2, "the strangers' alone");
        log.tidy(keys(), true, IN_ALL);
        // Of 4 nothing is known, so it stays.
        assert_eq!(
            log.lines(&AccessFile::Day(old)),
            [of(1), of(3), of(4)].concat()
        );
        assert!(!log
            .access
            .files()
            .unwrap()
            .iter()
            .any(|(f, _)| *f == shrunk));
        assert_eq!(log.lines(&AccessFile::Day(TODAY - 80)).len(), 3);
    }

    /// One key with the most lines and two with less, over ten days, and what
    /// the keeper has of yesterday and today.
    fn full(name: &str) -> Log {
        let log = Log::new(name);
        for back in 0..12 {
            let day = TODAY - back;
            let mut lines = Vec::new();
            for (of, runs) in [(1, 200), (2, 20), (3, 10)] {
                for n in 0..runs {
                    // Each run is read on two days.
                    let run = 1000 * of + (back as u32 / 2) * 200 + n;
                    lines.extend(["err", "console"].map(|file| read(of, run, Some(file), day)));
                }
                lines.extend(counts(of)[..2].to_vec());
            }
            lines.extend(counts(1)[2..].to_vec());
            log.put(day, &lines);
        }
        std::fs::write(log.dir.join("read-log/keys.log"), "{}\n".repeat(100)).unwrap();
        log
    }

    /// Each key and run that a line names, with its first and last time and the
    /// count.
    fn named(lines: &[Line]) -> BTreeMap<(KeyId, RunId), Span> {
        let mut all: BTreeMap<(KeyId, RunId), Span> = BTreeMap::new();
        for line in lines {
            if let Line::Read { key, run, span, .. } = line {
                all.entry((key.clone(), run.clone()))
                    .and_modify(|was| was.join(*span))
                    .or_insert(*span);
            }
        }
        all
    }

    /// The harm: the disk fills up, or the theft itself is what gets dropped.
    #[test]
    fn at_the_bound_counts_go_first_then_old_days_are_shrunk_and_every_run_stays() {
        let log = full("tidy-shrink");
        let keys_log = std::fs::read(log.dir.join("read-log/keys.log")).unwrap();
        let before = log.all();
        let size = log.access.size().unwrap();
        let is_count = |line: &&Line| !matches!(line, Line::Read { .. } | Line::More { .. });
        // A little too much: the strangers of the oldest days are enough.
        log.tidy(stay(&[1, 2, 3], &[]), true, size);
        let after = log.all();
        assert!(log.access.size().unwrap() <= size);
        assert_eq!(named(&after), named(&before));
        assert!(after.iter().any(|l| matches!(l, Line::Route { .. })));

        let bound = size * 7 / 10;
        log.tidy(stay(&[1, 2, 3], &[]), true, bound);
        let after = log.all();
        assert!(log.access.size().unwrap() <= bound);
        assert_eq!(
            named(&after),
            named(&before),
            "a run, a time or a count is gone"
        );
        // Those of the keeper's two days are left.
        assert_eq!(after.iter().filter(is_count).count(), 2 * 8);
        // The newest days still name the files, the oldest do not.
        let files = log.access.files().unwrap();
        let has = |file: AccessFile| files.iter().any(|(f, _)| *f == file);
        assert!(has(AccessFile::Day(TODAY - 2)) && has(AccessFile::Key(key(1))));
        assert!(!has(AccessFile::Day(TODAY - 11)));
        let now = std::fs::read(log.dir.join("read-log/keys.log")).unwrap();
        assert_eq!(now, keys_log);
        // A second time there is nothing to do.
        log.tidy(stay(&[1, 2, 3], &[]), true, bound);
        assert_eq!(log.all(), after);
    }

    #[test]
    fn lines_are_dropped_last_the_oldest_first_and_a_keys_first_day_after_all() {
        let log = full("tidy-drop");
        let before = named(&log.all());
        let kept = |bound: u64| {
            log.tidy(stay(&[1, 2, 3], &[]), true, bound);
            assert!(log.access.size().unwrap() <= bound);
            let all = log.all();
            let more = all.iter().filter_map(|line| match line {
                Line::More { span, .. } => Some(span.count),
                _ => None,
            });
            (named(&all), more.sum::<u64>())
        };
        let today = 2 * log.access.files().unwrap()[0].1;
        let shrunk = 5 * 200 * 140;
        let (some, more) = kept(today + shrunk / 2);
        let gone: Vec<_> = before.keys().filter(|k| !some.contains_key(k)).collect();
        assert!(!gone.is_empty());
        assert!(
            gone.iter().all(|(of, _)| *of == key(1)),
            "of the largest alone"
        );
        // Each run was read four times.
        assert_eq!(more, 4 * gone.len() as u64);
        let first = |all: &BTreeMap<(KeyId, RunId), Span>| {
            let of = all.values().filter(|span| day_of(span.first) == TODAY - 11);
            of.count()
        };
        assert_eq!(first(&some), first(&before));
        let youngest = gone.iter().map(|k| before[k].last).max();
        let here = some
            .iter()
            .filter(|(k, s)| k.0 == key(1) && day_of(s.first) != TODAY - 11);
        assert!(here.map(|(_, s)| Some(s.last)).min() >= Some(youngest));
        let (few, _) = kept(today + shrunk / 20);
        assert!(first(&few) < first(&before));
    }

    /// The harm: a cut between the two writes of a day counts its reads twice.
    #[test]
    fn a_day_that_was_cut_as_it_was_shrunk_is_not_counted_twice() {
        let log = full("tidy-cut");
        let before = named(&log.all());
        let day = AccessFile::Day(TODAY - 11);
        let lines = log.lines(&day);
        let bound = log.access.size().unwrap() * 7 / 10;
        log.tidy(stay(&[1, 2, 3], &[]), true, bound);
        log.put(TODAY - 11, &lines);
        log.tidy(stay(&[1, 2, 3], &[]), true, bound);
        assert_eq!(named(&log.all()), before);
    }

    #[test]
    fn a_damaged_file_is_left_as_it_is() {
        let log = full("tidy-damaged");
        let path = log
            .dir
            .join("read-log")
            .join(AccessFile::Day(TODAY - 11).name());
        let text = "not a line\n".to_string() + &std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, &text).unwrap();
        log.tidy(
            stay(&[1, 2, 3], &[]),
            true,
            log.access.size().unwrap() * 7 / 10,
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}
