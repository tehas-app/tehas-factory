//! The comments industry's workshop writes for a person's press. A hold opens
//! with the marker [`HOLD`], which a person may write by hand too; the
//! others are known by their whole text. The forms are industry's; here they
//! are only read.

/// The marker's name. The whole name must match.
pub const HOLD: &str = "industry:hold";

/// The presses that carry no marker, one row each: the whole text of the
/// comment, with `LOGIN` for the login of its own author.
const PRESSED: [&str; 2] = [
    "LOGIN released the hold.",
    "LOGIN moved this to the top of the queue.",
];

/// Whether a comment of `author` with the text `text` is a press in the
/// workshop, and so no answer to a question.
pub fn is_press(author: &str, text: &str) -> bool {
    let row = |r: &&str| text.trim() == r.replace("LOGIN", author);
    opens_hold(text) || PRESSED.iter().any(row)
}

/// Whether the first line of `text` that is not blank opens the marker, past
/// a byte order mark and any quote signs and spaces. What follows the name
/// need not read: a person who meant to hold the issue is obeyed.
pub fn opens_hold(text: &str) -> bool {
    let quoted = |c: char| matches!(c, '>' | '\u{feff}') || c.is_whitespace();
    let rest = text
        .trim_start_matches(quoted)
        .strip_prefix("<!--")
        .and_then(|t| t.trim_start().strip_prefix(HOLD));
    rest.is_some_and(|t| t.is_empty() || t.starts_with(char::is_whitespace) || t.starts_with("-->"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_line_that_opens_the_whole_name_holds_whatever_follows() {
        for text in [
            "<!-- industry:hold by=alice -->",
            "<!-- industry:hold by=alice waited_on=3,4 -->\nLater.",
            "\n  \r\n<!-- industry:hold by=alice -->",
            "> <!-- industry:hold by=alice -->",
            " >> \t<!-- industry:hold -->",
            "<!-- industry:hold-->",
            "\u{feff}<!-- industry:hold by=alice -->",
            "<!-- industry:hold",
            "<!-- industry:hold by=",
            "<!-- industry:hold\nby=alice -->",
        ] {
            assert!(opens_hold(text), "{text:?}");
        }
        for text in [
            "",
            "<!-- industry:hold-uncounted by=alice -->",
            "<!-- industry:holds -->",
            "<!-- industry:hold: -->",
            "<!-- industry:asked -->",
            "industry:hold by=alice",
            "Words first.\n<!-- industry:hold by=alice -->",
        ] {
            assert!(!opens_hold(text), "{text:?}");
        }
    }

    /// Every row of the table, as its author's own whole text and no other.
    #[test]
    fn a_press_without_a_marker_is_its_author_s_whole_text() {
        for row in PRESSED {
            let text = row.replace("LOGIN", "alice");
            assert!(is_press("alice", &text), "{text}");
            assert!(is_press("alice", &format!("{text}\n")), "{text}");
            for (author, text) in [
                ("bob", text.clone()),
                ("alice", format!("{text} Adopt all.")),
                ("alice", format!("Yes. {text}")),
                ("alice", row.to_string()),
            ] {
                assert!(!is_press(author, &text), "{author}: {text}");
            }
        }
        assert!(!is_press("alice", "Adopt all."));
    }
}
