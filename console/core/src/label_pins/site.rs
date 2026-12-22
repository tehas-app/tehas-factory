//! The pins taken from the site's marks: the one read of the marks, their
//! ids and their made times that every road which makes the labels pins
//! from (`tehas labels`, and the setup that makes them on the adapter's
//! child host), and the table that names each granting label's mark.

use std::collections::BTreeMap;
use std::path::Path;

use tehas_ports::{Colour, Mark, MarkHeld, MarkName, MarkSpec, Outcome, Tickets, ALL_MAX};

use super::{pin_made, Seen, Unreadable, GRANTING};

/// The factory's own table, the one owner of the rows.
const THE_TABLE: &str = include_str!("../../../../host/labels.tsv");

/// One row of the table: the mark's name, the colour and the text it asks
/// the site for where the row gives them, and the port word naming the
/// mark the row stands for.
pub struct Row {
    pub name: MarkName,
    pub colour: Option<Colour>,
    pub about: Option<String>,
    pub word: String,
}

impl Row {
    /// The row as `ensure_mark` takes it.
    pub fn spec(&self) -> MarkSpec {
        MarkSpec {
            name: self.name.clone(),
            colour: self.colour.clone(),
            about: self.about.clone(),
        }
    }
}

/// The table's rows, in the table's order.
pub fn rows() -> Vec<Row> {
    THE_TABLE
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() == 4).then_some(Row {
                name: MarkName::new(c[0]).ok()?,
                colour: (!c[1].is_empty()).then(|| Colour::new(c[1]).ok()).flatten(),
                about: (!c[2].is_empty()).then(|| c[2].to_string()),
                word: c[3].to_string(),
            })
        })
        .collect()
}

/// The port word of a mark, as the table's last column spells it. A
/// project's own mark is named by nothing but its name.
fn word(mark: &Mark) -> String {
    match mark {
        Mark::Act(a) => format!("Act::{a:?}"),
        Mark::State(s) => format!("State::{s:?}"),
        Mark::Choice(c) => format!("Choice::{c:?}"),
        Mark::Epic => "Mark::Epic".to_string(),
        _ => String::new(),
    }
}

/// Whether the read holds the row's mark: the mark its port word names,
/// or a project's own mark of the row's name, as `ensure_mark` leaves it.
pub fn holds(held: &MarkHeld, row: &Row) -> bool {
    held.mark == Mark::Project(row.name.clone()) || word(&held.mark) == row.word
}

/// The marks the site holds, each with its id and its made time, or why
/// the site could not say.
pub fn read(tickets: &mut dyn Tickets) -> Result<Vec<MarkHeld>, Outcome> {
    tickets.marks(ALL_MAX).map(|whole| whole.into_items())
}

/// The id the site's read gives the mark the table names `name`: the mark
/// its port word names, or the project's own mark of that name.
fn id_of(held: &[MarkHeld], name: &str) -> Option<String> {
    let row = rows().into_iter().find(|r| r.name.as_str() == name)?;
    held.iter()
        .find(|h| holds(h, &row))
        .map(|h| h.id.as_str().to_string())
}

/// When each held id's mark was made, in Unix seconds, as the site says;
/// an id the site gives no time for is not in the map.
fn made_times(held: &[MarkHeld]) -> BTreeMap<String, i64> {
    held.iter()
        .filter_map(|h| h.created.map(|at| (h.id.as_str().to_string(), at.secs())))
        .collect()
}

/// [`pin_made`] over the labels of [`GRANTING`]: `before` each one's id
/// before the labels were made, `id_of` asking the site for each one's id
/// now, and `made` when each id's label was created.
pub fn pin_seen(
    home: &Path,
    before: Vec<Option<String>>,
    id_of: &mut dyn FnMut(&str) -> Option<String>,
    made: &BTreeMap<String, i64>,
) -> Result<(Vec<String>, bool), Unreadable> {
    let seen: Vec<Seen> = GRANTING
        .iter()
        .zip(before)
        .map(|(n, before)| {
            let after = id_of(n);
            let created = after.as_ref().and_then(|id| made.get(id).copied());
            Seen {
                name: n,
                before,
                after,
                created,
            }
        })
        .collect();
    pin_made(home, &seen)
}

/// [`pin_seen`] from two reads of the site's marks, `before` the labels
/// were made and `after`.
pub fn pin_reads(
    home: &Path,
    before: &[MarkHeld],
    after: &[MarkHeld],
) -> Result<(Vec<String>, bool), Unreadable> {
    let was = GRANTING.iter().map(|n| id_of(before, n)).collect();
    pin_seen(home, was, &mut |n| id_of(after, n), &made_times(after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use tehas_ports::{At, MarkId};

    fn held(id: &str, at: Option<i64>, name: &str) -> MarkHeld {
        let mut h = MarkHeld::new(Mark::Project(MarkName::new(name).unwrap()), MarkId::new(id));
        h.created = at.map(At::new);
        h
    }

    #[test]
    fn the_creation_times_are_read_by_id() {
        let times = made_times(&[
            held("LA_r", Some(1_760_000_001), "row-0"),
            held("LA_n", None, "row-1"),
            held("LA_y", Some(1_760_000_003), "row-2"),
            held("LA_c", Some(1_760_000_009), "row-3"),
        ]);
        assert_eq!(times.len(), 3);
        assert_eq!(times["LA_c"] - times["LA_r"], 8);
        assert!(!times.contains_key("LA_n"));
    }

    /// Each granting label the read holds, as a project's own mark of its
    /// name, is pinned to the id the read gives it.
    #[test]
    fn the_reads_pin_each_granting_label_to_its_id() {
        let d = TestDir::new("label-pins-site");
        let after: Vec<MarkHeld> = GRANTING
            .iter()
            .enumerate()
            .map(|(i, n)| held(&format!("LA_{i}"), None, n))
            .collect();
        let (_, whole) = pin_reads(d.path(), &[], &after).unwrap();
        assert!(whole);
        let pins = super::super::load(d.path()).unwrap().pins();
        assert_eq!(pins[GRANTING[0]], "LA_0");
        assert_eq!(pins.len(), GRANTING.len());
    }
}
