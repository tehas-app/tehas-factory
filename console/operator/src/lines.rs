//! The operator's real `log` port: the run's log lines. `log.log` answers
//! nothing (part 1.4 gives it no error), so what a run logs is kept as
//! the run's own data and read back by the service. Plugin output is
//! untrusted data (H4): a line is cut to the cap of one output field, and
//! a run logs at most the total of its output fields, both of part 1.4.
//! Each line counts against the total with its separator, so an empty
//! line costs one byte and a flood of them stops at the total too.

use std::sync::{Arc, Mutex, PoisonError};

use tehas_plugin_api::port::Log;

/// The cap on one output field, such as a `log()` line: 16 KiB (part 1.4,
/// H4).
pub const LINE_MAX: usize = 16 << 10;

/// The cap on all the output fields of one run: 1 MiB (part 1.4, H4).
pub const TOTAL_MAX: usize = 1 << 20;

/// The lines a run logged, whole to its caps. The line that would cross
/// the total is cut to what is left of it, and every later line is
/// dropped, so the kept lines never pass the total. A clone is the same lines,
/// so the call that writes and the service that reads need no lock held
/// across either.
#[derive(Clone, Debug, Default)]
pub struct Lines(Arc<Mutex<Kept>>);

#[derive(Debug, Default)]
struct Kept {
    lines: Vec<String>,
    bytes: usize,
}

impl Lines {
    /// No lines yet.
    pub fn new() -> Lines {
        Lines::default()
    }

    /// The lines the run logged, in order.
    pub fn taken(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .lines
            .clone()
    }
}

impl Log for Lines {
    fn log(&mut self, line: String) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let left = TOTAL_MAX.saturating_sub(kept.bytes);
        if left == 0 {
            return;
        }
        // A line costs its bytes and its separator.
        let crosses = line.len().min(LINE_MAX) >= left;
        let mut line = line;
        cut(&mut line, LINE_MAX.min(left - 1));
        // A cut keeps the whole allocation the guest sent, so every kept
        // line gives back what it does not hold: the memory kept is then
        // bounded by the total too.
        line.shrink_to_fit();
        kept.bytes = if crosses {
            TOTAL_MAX
        } else {
            kept.bytes + line.len() + 1
        };
        kept.lines.push(line);
    }
}

/// Cuts `line` to at most `max` bytes, never inside a character.
fn cut(line: &mut String, max: usize) {
    if line.len() > max {
        let mut at = max;
        while !line.is_char_boundary(at) {
            at -= 1;
        }
        line.truncate(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_stay_whole_and_in_order() {
        let mut lines = Lines::new();
        lines.log("hello".into());
        lines.log(String::new());
        lines.log("a\tb\u{7}".into());
        assert_eq!(lines.taken(), ["hello", "", "a\tb\u{7}"]);
    }

    #[test]
    fn a_line_is_cut_to_the_cap_of_one_field() {
        let mut lines = Lines::new();
        let long = "x".repeat(LINE_MAX + 100);
        lines.log(long.clone());
        let kept = lines.taken();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].len(), LINE_MAX);
        assert!(long.starts_with(&kept[0]));
        let exact = "y".repeat(LINE_MAX);
        lines.log(exact.clone());
        assert_eq!(lines.taken()[1], exact, "a line at the cap stays whole");
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        let mut lines = Lines::new();
        let mut long = "é".repeat(LINE_MAX);
        long.push('—');
        lines.log(long);
        let kept = lines.taken();
        assert!(kept[0].len() <= LINE_MAX);
        assert!(kept[0].is_char_boundary(kept[0].len()));
    }

    /// What the kept lines cost against the total: each its bytes and its
    /// separator.
    fn cost(lines: &[String]) -> usize {
        lines.iter().map(|l| l.len() + 1).sum()
    }

    #[test]
    fn a_run_logs_at_most_the_total_of_its_output_fields() {
        let mut lines = Lines::new();
        let big = "z".repeat(LINE_MAX);
        for _ in 0..(TOTAL_MAX / LINE_MAX + 10) {
            lines.log(big.clone());
        }
        let kept = lines.taken();
        let whole = TOTAL_MAX / (LINE_MAX + 1);
        assert_eq!(kept.len(), whole + 1, "the crossing line is cut, not lost");
        assert!(kept[..whole].iter().all(|l| l.len() == LINE_MAX));
        assert_eq!(kept[whole].len(), TOTAL_MAX - whole * (LINE_MAX + 1) - 1);
        assert_eq!(cost(&kept), TOTAL_MAX);
        let mut second = Lines::new();
        second.log("late".into());
        assert_eq!(second.taken(), ["late"], "a fresh run logs");
    }

    #[test]
    fn a_flood_of_empty_lines_stops_at_the_total() {
        let mut lines = Lines::new();
        for _ in 0..TOTAL_MAX + 1000 {
            lines.log(String::new());
        }
        let kept = lines.taken();
        assert_eq!(kept.len(), TOTAL_MAX, "an empty line costs its separator");
        assert_eq!(cost(&kept), TOTAL_MAX);
    }

    /// Fills a run's log to all but `left` bytes of the total.
    fn filled_to(left: usize) -> Lines {
        let mut lines = Lines::new();
        let whole = TOTAL_MAX / LINE_MAX - 1;
        for _ in 0..whole {
            lines.log("f".repeat(LINE_MAX - 1));
        }
        lines.log("g".repeat(LINE_MAX - 1 - left));
        assert_eq!(TOTAL_MAX - cost(&lines.taken()), left);
        lines
    }

    #[test]
    fn the_line_that_crosses_the_total_is_cut_and_later_lines_are_dropped() {
        let mut lines = filled_to(1000);
        let before = lines.taken().len();
        lines.log("c".repeat(1050));
        lines.log("late".into());
        lines.log(String::new());
        let kept = lines.taken();
        assert_eq!(kept.len(), before + 1);
        assert_eq!(kept[before], "c".repeat(999), "cut to what is left");
        assert_eq!(cost(&kept), TOTAL_MAX);
    }

    /// What the kept lines hold in memory: the sum of their capacities.
    fn held(lines: &Lines) -> usize {
        let kept = lines.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.lines.iter().map(String::capacity).sum()
    }

    #[test]
    fn a_flood_of_huge_lines_holds_at_most_the_total() {
        let mut lines = Lines::new();
        // Each line is sent whole, its capacity its length, as the guest's
        // string arrives.
        let huge = "h".repeat(64 * LINE_MAX);
        for _ in 0..200 {
            lines.log(huge.clone());
        }
        assert_eq!(cost(&lines.taken()), TOTAL_MAX);
        assert!(
            held(&lines) <= TOTAL_MAX,
            "the kept lines hold {} bytes",
            held(&lines)
        );
        let mut roomy = String::with_capacity(4 * LINE_MAX);
        roomy.push_str("short");
        let mut fresh = Lines::new();
        fresh.log(roomy);
        assert_eq!(held(&fresh), "short".len(), "a line not cut is kept tight");
    }

    #[test]
    fn a_cut_at_the_total_never_splits_a_character() {
        let mut lines = filled_to(4);
        lines.log("é".repeat(4));
        lines.log("a".into());
        let kept = lines.taken();
        assert_eq!(kept.last().map(String::as_str), Some("é"));
        assert_eq!(cost(&kept), TOTAL_MAX - 1, "the half character is left out");
    }
}
