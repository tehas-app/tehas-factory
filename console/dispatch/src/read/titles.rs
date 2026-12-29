//! The open issues that may need the `epic` label for their title. They carry
//! no mark that puts them in the queue, so a poll takes them from what changed
//! since the poll before: a new issue and a new title are both a change. The
//! place it has read to is one line of `State::TitlesRead`. A page a poll is
//! enough, for the next poll goes on where this one ended; the first ones after
//! an update read the project's older issues that way.

use std::fs;
use std::path::Path;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_ports::{Bound, Cursor, Got, Mark, TicketKey, TicketState, Tickets};

/// The changes one poll reads.
const PAGE: u32 = 100;
/// The labels one poll may write for titles. A project whose old issues are
/// all titled as epics stays far below what a code host lets an app write in
/// an hour; the rest wait for the next polls.
const MOST: usize = 10;

/// Up to where the titles were read, and the issues found there that a later
/// poll still has to look at.
#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    from: Cursor,
    waiting: Vec<u64>,
}

/// What [`keep`] wrote: the waiting issues on the first line, the cursor after it.
fn kept(home: &Path) -> Option<Place> {
    let text = fs::read_to_string(Home::new(home).state(State::TitlesRead)).ok()?;
    let (waiting, from) = text.split_once('\n')?;
    let numbers: Result<Vec<u64>, _> = waiting.split_whitespace().map(str::parse).collect();
    Some(Place {
        from: Cursor::new(from),
        waiting: numbers.ok()?,
    })
}

/// The open issues that lack the epic mark and whose title starts with the
/// marker, at most [`MOST`], and the place to [`keep`] once this poll may
/// label. What waits goes first, and nothing is asked of the site meanwhile.
pub fn changed(tickets: &mut dyn Tickets, home: &Path) -> Got<(Vec<u64>, Place)> {
    let mut place = match kept(home) {
        Some(place) if !place.waiting.is_empty() => place,
        before => {
            let bound = Bound::new(PAGE).expect("a page is a bound");
            let delta = tickets.delta(before.as_ref().map(|p| &p.from), bound)?;
            let titled = delta.tickets.iter().filter_map(|t| {
                let d = &t.digest;
                let lacks = d.state == TicketState::Open
                    && crate::text::epic_marker(&d.title)
                    && !d.marks.contains(&Mark::Epic);
                match &d.key {
                    TicketKey::Number(n) if lacks => Some(n.get()),
                    _ => None,
                }
            });
            Place {
                waiting: titled.collect(),
                from: delta.next,
            }
        }
    };
    let rest = place.waiting.split_off(place.waiting.len().min(MOST));
    let now = std::mem::replace(&mut place.waiting, rest);
    Ok((now, place))
}

/// Keeps the place for the next poll. One that cannot be kept is read again,
/// which costs a page and labels nothing twice.
pub fn keep(home: &Path, place: &Place) -> std::io::Result<()> {
    let file = Home::new(home).state(State::TitlesRead);
    let waiting: Vec<String> = place.waiting.iter().map(u64::to_string).collect();
    let text = format!("{}\n{}", waiting.join(" "), place.from.as_str());
    write_atomic(&file, text.as_bytes(), 0o600, &Temp::Unique)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{Actor, Caller, CloseReason, Scope, Site};

    fn read(site: &FakeSite, home: &Path) -> Vec<u64> {
        let mut tickets = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        let (found, next) = changed(tickets.as_mut(), home).unwrap();
        keep(home, &next).unwrap();
        found
    }

    /// The first poll reads what stands, page by page, and a later one what
    /// changed since: a title is found once for each time its issue changes.
    #[test]
    fn a_poll_reads_the_titles_of_what_changed_since_the_one_before() {
        let dir = TestDir::new("titles");
        fs::create_dir_all(Home::new(dir.path()).state_dir()).unwrap();
        let epic = "EPIC: Billing rework";
        let world = (1..=150).fold(World::new(), |w, n| w.ticket(n, |t| t.title("Words")));
        let world = world
            .ticket(151, |t| t.title(epic))
            .ticket(152, |t| t.title(epic).closed(CloseReason::Done));
        let site = FakeSite::new(&world);
        assert_eq!(read(&site, dir.path()), [0u64; 0], "the first page");
        assert_eq!(read(&site, dir.path()), [151]);
        assert_eq!(read(&site, dir.path()), [0u64; 0], "nothing changed");
        let key = TicketKey::Number(151.try_into().unwrap());
        world.edit_elsewhere(&key, "Other words", "alice");
        assert_eq!(read(&site, dir.path()), [151]);
    }

    /// After an update the older issues are read too. On 771 of them the polls
    /// ask for eight pages, and label ten at most each, even where every title
    /// is an epic's; one that has the label is not looked at.
    #[test]
    fn the_older_issues_of_a_project_are_labelled_ten_a_poll_at_most() {
        for (titled, polls) in [(0, 8), (23, 10), (771, 78)] {
            let dir = TestDir::new("titles-old");
            fs::create_dir_all(Home::new(dir.path()).state_dir()).unwrap();
            let world = (1..=771).fold(World::new(), |w, n| {
                w.ticket(n, |t| {
                    t.title(if n <= titled { "EPIC: Old" } else { "Words" })
                })
            });
            let world = world.ticket(772, |t| t.title("EPIC: Has it").mark(Mark::Epic));
            let site = FakeSite::new(&world);
            let mut found = Vec::new();
            for _ in 0..polls {
                let now = read(&site, dir.path());
                assert!(now.len() <= 10, "{now:?}");
                found.extend(now);
            }
            assert_eq!(found, (1..=titled).collect::<Vec<u64>>());
            assert_eq!(read(&site, dir.path()), [0u64; 0], "{titled}: all read");
        }
    }
}
