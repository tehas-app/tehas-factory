//! The issue lists of `live/status.json`: the keys `tehasbot status` writes
//! them under, and the shape of a row in them. The health page, the dashboard
//! snapshot, the analytics sampler and the MCP server read the lists by these
//! constants, so a list is renamed in one place, and the queue file's rows
//! are built and read by these names alone.

use crate::jq::{obj, J};

/// `running`: the issues a cycle is working on.
pub const RUNNING: &str = "running";
/// `queued`: the ready issues in line for a cycle.
pub const QUEUED: &str = "queued";
/// `awaiting`: the issues whose pull request waits for review.
pub const AWAITING: &str = "awaiting";
/// `stopped`: the issues that need a person.
pub const STOPPED: &str = "stopped";
/// `planned`: the issues in planning or with a plan.
pub const PLANNED: &str = "planned";
/// `completed`: the issues shipped lately, newest first.
pub const COMPLETED: &str = "completed";

/// Every list, in the order the file writes them.
pub const LISTS: [&str; 6] = [RUNNING, QUEUED, AWAITING, STOPPED, PLANNED, COMPLETED];

/// The fields of an issue in the snapshot's lists, named for the readers
/// that take one of them.
pub const NUMBER: &str = "number";
pub const TITLE: &str = "title";
pub const URL: &str = "url";
pub(crate) const CREATED_AT: &str = "createdAt";
pub const UPDATED_AT: &str = "updatedAt";
pub const CLOSED_AT: &str = "closedAt";

/// The fields of an issue in the snapshot's lists, in their order. The
/// row builders are the outside readers of these names.
pub(crate) const LISTED: [&str; 6] = [NUMBER, TITLE, URL, CREATED_AT, UPDATED_AT, CLOSED_AT];

/// An issue of the snapshot's lists, its fields of `LISTED` in order,
/// given by position.
pub fn listed(values: [J; 6]) -> J {
    obj(LISTED.into_iter().zip(values).collect())
}

/// `{number, title, url, createdAt, updatedAt, closedAt}` of `issue`.
pub fn slim(issue: &J) -> J {
    listed(LISTED.map(|k| issue.get(k).clone()))
}

/// One list row as the dashboard shows it: the number, the title, the
/// address and when the issue last moved, and the closed date of a closed
/// issue. The creation time is not shown. None for a row that cannot be
/// shown or followed.
pub fn dash_row(item: &J, closed: bool) -> Option<J> {
    let shown = |k: &str| item.get(k).as_str().is_some_and(|s| !s.is_empty());
    if !item
        .get(NUMBER)
        .as_f64()
        .is_some_and(|n| n >= 1.0 && n.fract() == 0.0)
        || !shown(TITLE)
        || !shown(UPDATED_AT)
        || !item
            .get(URL)
            .as_str()
            .is_some_and(|u| u.starts_with("https://"))
        || (closed && !shown(CLOSED_AT))
    {
        return None;
    }
    let mut f = vec![
        (NUMBER, item.get(NUMBER).clone()),
        (TITLE, item.get(TITLE).clone()),
        (URL, item.get(URL).clone()),
        (UPDATED_AT, item.get(UPDATED_AT).clone()),
    ];
    if closed {
        f.push((CLOSED_AT, item.get(CLOSED_AT).clone()));
    }
    Some(obj(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The names are the file's wire format: the dashboard and every host's
    // older readers spell them so. A rename here must be deliberate.
    #[test]
    fn the_list_names_are_the_wire_names() {
        assert_eq!(
            LISTS,
            [
                "running",
                "queued",
                "awaiting",
                "stopped",
                "planned",
                "completed"
            ]
        );
    }

    // The positions of `listed` are the order of LISTED: each one is pinned
    // to its field's name here, so a reader may build a row by position.
    #[test]
    fn listed_fields_keep_their_positions() {
        assert_eq!(
            LISTED,
            [NUMBER, TITLE, URL, CREATED_AT, UPDATED_AT, CLOSED_AT]
        );
    }

    fn row(n: f64, title: &str, url: &str, created: J, updated: &str, closed: J) -> J {
        listed([
            J::num(n),
            J::str(title),
            J::str(url),
            created,
            J::str(updated),
            closed,
        ])
    }

    #[test]
    fn a_dash_row_shows_and_follows_an_open_issue() {
        let item = row(
            7.,
            "Fix",
            "https://github.com/t/t/issues/7",
            J::str("2026-10-01T00:00:00Z"),
            "2026-10-02T00:00:00Z",
            J::Null,
        );
        let shown = dash_row(&item, false).unwrap();
        assert_eq!(
            shown.dump(),
            obj(vec![
                (NUMBER, J::num(7.)),
                (TITLE, J::str("Fix")),
                (URL, J::str("https://github.com/t/t/issues/7")),
                (UPDATED_AT, J::str("2026-10-02T00:00:00Z")),
            ])
            .dump()
        );
    }

    #[test]
    fn a_dash_row_keeps_the_close_date_of_a_closed_issue() {
        let item = row(
            4.,
            "Done",
            "https://github.com/t/t/issues/4",
            J::Null,
            "2026-10-03T00:00:00Z",
            J::str("2026-10-04T00:00:00Z"),
        );
        let shown = dash_row(&item, true).unwrap();
        assert_eq!(shown.get(CLOSED_AT).as_str(), Some("2026-10-04T00:00:00Z"));
    }

    #[test]
    fn a_dash_row_drops_what_cannot_be_shown_or_followed() {
        let good = |n: f64, title: &str, url: &str, updated: &str, closed: J| {
            row(n, title, url, J::Null, updated, closed)
        };
        assert!(dash_row(
            &good(7., "Fix", "https://github.com/t/t/issues/7", "", J::Null),
            false
        )
        .is_none());
        assert!(dash_row(
            &good(
                0.,
                "Fix",
                "https://github.com/t/t/issues/7",
                "2026-10-02T00:00:00Z",
                J::Null
            ),
            false
        )
        .is_none());
        assert!(dash_row(
            &good(
                7.,
                "",
                "https://github.com/t/t/issues/7",
                "2026-10-02T00:00:00Z",
                J::Null
            ),
            false
        )
        .is_none());
        assert!(dash_row(
            &good(
                7.,
                "Fix",
                "http://github.com/t/t/issues/7",
                "2026-10-02T00:00:00Z",
                J::Null
            ),
            false
        )
        .is_none());
        assert!(dash_row(
            &good(
                7.,
                "Fix",
                "https://github.com/t/t/issues/7",
                "2026-10-02T00:00:00Z",
                J::str("")
            ),
            true
        )
        .is_none());
        assert!(dash_row(
            &good(
                7.,
                "Fix",
                "https://github.com/t/t/issues/7",
                "2026-10-02T00:00:00Z",
                J::Null
            ),
            true
        )
        .is_none());
    }
}
