//! What a person's approval of an epic covers of its parts: the ones open at
//! that moment, each with the title and the text it had then
//! (tehas-app/tehas-factory#5821).

use tehas_core::events::{
    changed_after, claimed, edit_holds_of, first_unallowed_rename, reopened_since, EditRecord,
    Event, Stamp,
};
use tehas_core::time::from_iso;

/// Why an approval of the epic at `since` does not cover the part of `edit`
/// and `events`, None when it does. Nobody's change is excused, the
/// approver's own account included: an agent's session may write as that
/// account. A change in the second of `since` counts as after it, and a time
/// that was not read covers nothing.
pub(super) fn uncovered(edit: &EditRecord, events: &[Event], since: &str) -> Option<String> {
    let nobody = |_: &str| false;
    if from_iso(&edit.created_at).is_none() {
        return Some("when it was written could not be read".into());
    }
    if changed_after(&edit.created_at, "", since, "") {
        return Some("it was written after that approval".into());
    }
    let unread = match &edit.last_edited {
        Stamp::Never => false,
        Stamp::At(at) => from_iso(at).is_none(),
        Stamp::Unread => true,
    };
    if unread {
        return Some("when its text was last changed could not be read".into());
    }
    if let Some(who) = edit_holds_of(edit, since, "", &nobody) {
        return Some(format!(
            "its text was changed by {} after that approval",
            claimed(&who)
        ));
    }
    if let Some(who) = first_unallowed_rename(events, since, "", &nobody) {
        return Some(format!(
            "its title was changed by {} after that approval",
            claimed(&who)
        ));
    }
    // It was closed at the approval, or since: not one the person approved.
    reopened_since(events, since).then(|| "it was opened again after that approval".into())
}

#[cfg(test)]
mod tests {
    use super::uncovered;
    use tehas_core::events::{EditRecord, Event, Stamp};

    const BEFORE: &str = "2026-09-30T23:59:59Z";
    const SINCE: &str = "2026-10-01T00:00:00Z";
    const AFTER: &str = "2026-10-01T00:00:01Z";

    /// The answer for a part written at `created`, last edited at `edited`
    /// and renamed at each of `renamed`, all by the approver.
    fn why(created: &str, edited: Stamp, renamed: &[Option<&str>]) -> String {
        why_after(created, edited, "renamed", renamed)
    }

    /// The answer for a part with an `event` at each of `times`.
    fn why_after(created: &str, edited: Stamp, event: &str, times: &[Option<&str>]) -> String {
        let edit = EditRecord {
            empty: false,
            created_at: created.into(),
            author: "alice".into(),
            last_edited: edited,
            editor: "alice".into(),
            ..EditRecord::default()
        };
        let events: Vec<Event> = times
            .iter()
            .map(|at| Event {
                event: event.into(),
                label: String::new(),
                actor: "alice".into(),
                at: at.map(str::to_string),
            })
            .collect();
        uncovered(&edit, &events, SINCE).unwrap_or_default()
    }

    #[test]
    fn a_part_unchanged_since_before_the_approval_is_covered() {
        assert_eq!(why(BEFORE, Stamp::Never, &[]), "");
        assert_eq!(why(BEFORE, Stamp::At(BEFORE.into()), &[Some(BEFORE)]), "");
    }

    #[test]
    fn a_part_written_in_the_second_of_the_approval_or_later_is_not() {
        for at in [SINCE, AFTER] {
            let said = why(at, Stamp::Never, &[]);
            assert_eq!(said, "it was written after that approval", "{at}");
        }
    }

    #[test]
    fn a_making_time_that_was_not_read_covers_nothing() {
        for at in ["", "1 October"] {
            let said = why(at, Stamp::Never, &[]);
            assert_eq!(said, "when it was written could not be read", "{at}");
        }
    }

    #[test]
    fn the_approver_s_own_change_of_the_text_counts() {
        for at in [SINCE, AFTER] {
            let said = why(BEFORE, Stamp::At(at.into()), &[]);
            assert_eq!(said, "its text was changed by alice after that approval");
        }
    }

    /// The issue is told these words, so they name the login and never the id.
    #[test]
    fn another_account_of_a_login_is_named_with_no_id() {
        let edit = EditRecord {
            created_at: BEFORE.into(),
            author: "alice".into(),
            last_edited: Stamp::At(AFTER.into()),
            editor: "alice#999".into(),
            ..EditRecord::default()
        };
        let said = uncovered(&edit, &[], SINCE).unwrap();
        assert_eq!(said, "its text was changed by alice after that approval");
        let edit = EditRecord {
            last_edited: Stamp::Never,
            ..edit
        };
        let renamed = Event {
            event: "renamed".into(),
            label: String::new(),
            actor: "alice#999".into(),
            at: Some(AFTER.into()),
        };
        let said = uncovered(&edit, &[renamed], SINCE).unwrap();
        assert_eq!(said, "its title was changed by alice after that approval");
    }

    #[test]
    fn a_change_whose_time_was_not_read_covers_nothing() {
        for at in [
            Stamp::Unread,
            Stamp::At("".into()),
            Stamp::At("1 October".into()),
        ] {
            let said = why(BEFORE, at.clone(), &[]);
            assert_eq!(
                said, "when its text was last changed could not be read",
                "{at:?}"
            );
        }
    }

    #[test]
    fn the_approver_s_own_change_of_the_title_counts_and_so_does_one_with_no_time() {
        for at in [Some(SINCE), Some(AFTER), None] {
            let said = why(BEFORE, Stamp::Never, &[Some(BEFORE), at]);
            assert_eq!(said, "its title was changed by alice after that approval");
        }
    }

    #[test]
    fn a_part_opened_again_before_the_approval_is_covered_and_no_other_is() {
        let why = |times: &[Option<&str>]| why_after(BEFORE, Stamp::Never, "reopened", times);
        assert_eq!(why(&[Some(BEFORE), Some(BEFORE)]), "");
        for at in [Some(SINCE), Some(AFTER), Some(""), Some("1 October"), None] {
            for times in [vec![at], vec![Some(BEFORE), at], vec![at, Some(BEFORE)]] {
                let said = why(&times);
                assert_eq!(said, "it was opened again after that approval", "{times:?}");
            }
        }
    }
}
