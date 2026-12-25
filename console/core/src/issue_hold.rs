//! The comments industry's workshop writes for a person's press. One that
//! holds an issue opens, in its first line that is not blank, with the marker
//! [`HOLD`], which a person may write by hand too; the others are known by
//! their whole text. The forms are industry's; here they are only read, and
//! whose hold counts is `crate::credit`'s.

use tehas_ports::{Comment, Marker, MarkerKind};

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

/// Whether `c` is a hold comment. What follows the name need not read: a
/// person who meant to hold the issue is obeyed. The text as it was written
/// decides alone: an adapter takes the marker's line out of the body, and may
/// report another name that begins with this one as a broken hold. A comment
/// read without that text goes by its markers and its body.
pub fn is_hold(c: &Comment) -> bool {
    if let Some(raw) = &c.raw {
        return opens_hold(raw);
    }
    let named = c.markers.iter().any(|m| match m {
        Marker::Bare { .. } => false,
        m => matches!(m.kind(), MarkerKind::Project(name) if name.as_str() == HOLD),
    });
    named || opens_hold(&c.body)
}

/// Whether the first line of `text` that is not blank opens the marker, past
/// a byte order mark and any quote signs and spaces.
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
    use tehas_ports::{At, CommentId, MarkName, Revision, WebLink};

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

    /// The shapes the GitHub adapter hands over: the hold's line out of the
    /// body and into the markers, and a longer name as a broken hold.
    #[test]
    fn the_text_as_written_decides_and_the_markers_only_without_it() {
        let broken = || Marker::Unreadable {
            kind: MarkerKind::Project(MarkName::new(HOLD).unwrap()),
        };
        let comment = |raw: Option<&str>, body: &str, markers: Vec<Marker>| {
            let link = WebLink::new("https://site.example/i/7").unwrap();
            let mut c = Comment::new(CommentId::new("1"), At::new(1), Revision::new("r"), link);
            c.raw = raw.map(str::to_string);
            c.body = body.to_string();
            c.markers = markers;
            is_hold(&c)
        };
        let hold = "<!-- industry:hold by=alice -->\nHeld.";
        assert!(comment(Some(hold), "Held.", vec![]));
        assert!(comment(Some("> <!-- industry:hold"), "", vec![broken()]));
        let longer = "<!-- industry:hold-uncounted by=alice -->";
        assert!(!comment(Some(longer), "", vec![broken()]));
        assert!(comment(None, "Held.", vec![broken()]));
        assert!(!comment(None, "Held.", vec![]));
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
