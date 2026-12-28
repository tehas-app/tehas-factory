//! What a comment asks of the dispatcher by its text alone: the approval
//! of a start, the blockers of a `tehas:blocked`, the retry of a park. The
//! dispatcher reads each with the functions named here, the approval in a
//! release before 2.4 alone, and forge.sock's
//! supervisor refuses, by the same ones, a comment of a dev session on a
//! person's own login that holds one: the person is on the list, and the
//! dispatcher could not tell who typed it.

use crate::approval::approval_line;
use crate::label_pins::BLOCKED_MARKER;
use crate::question::asks_retry;

/// What a comment's text could start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    /// The line that approves a start on a release before 2.4, refused until
    /// 3.0 for a host that runs one, or a marker that names blockers.
    Start,
    /// A retry's word or label and nothing more.
    Retry,
}

/// What `text`, posted as a comment, could ask of the dispatcher, by its
/// form alone: no issue, sum, setting or open question is read. It takes
/// more than the dispatcher does: a control character and an HTML comment
/// count as not there, since a site or a reader may drop them, and the
/// marker's opening counts whatever the space or the case in it.
pub fn of_comment(text: &str) -> Option<Asks> {
    let squeezed = |t: &str| -> String {
        let kept = t.chars().filter(|c| !c.is_whitespace() && !c.is_control());
        kept.flat_map(char::to_lowercase).collect()
    };
    if text.contains(BLOCKED_MARKER) || squeezed(text).contains(&squeezed(BLOCKED_MARKER)) {
        return Some(Asks::Start);
    }
    let plain: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect();
    let shown = uncommented(&plain);
    let forms = [text, plain.as_str(), shown.as_str()];
    if forms.iter().any(|t| approval_line(t).is_some()) {
        return Some(Asks::Start);
    }
    forms.iter().any(|t| asks_retry(t)).then_some(Asks::Retry)
}

/// `text` without its HTML comments, one left open taken to the end.
fn uncommented(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<!--") {
        out.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::question::{Choice, BOX_PARKED, CHOICES, RETRY_LABELS};

    const SUM: &str = "0f1e";

    #[test]
    fn an_approval_line_asks_a_start_whatever_it_names() {
        for text in [
            format!("Start #7 on {SUM}"),
            format!("\r\n  sTaRt\t#12  ON {SUM}.  \n\n"),
            format!("Start #7 on {SUM}\n<!-- a note -->"),
            format!("Sta\u{1}rt #7 on {SUM}"),
        ] {
            assert_eq!(of_comment(&text), Some(Asks::Start), "{text:?}");
        }
    }

    /// Whatever the credit reads as an approval of an issue has the form,
    /// and what is none of any issue passes.
    #[test]
    fn every_line_that_approves_an_issue_asks_a_start() {
        for lead in ["", " ", "   ", "    ", "\t", "> ", "\n\n"] {
            for word in ["Start", "start", "START", "Starts"] {
                for end in ["", ".", "..", " ", "\t\r\n", "\n\nmore"] {
                    let text = format!("{lead}{word} #7 \ton {SUM}{end}");
                    if crate::approval::names_approval(&text, 7, SUM) {
                        assert_eq!(of_comment(&text), Some(Asks::Start), "{text:?}");
                    }
                }
            }
        }
        assert!(crate::approval::names_approval(
            &format!("Start #7 on {SUM}"),
            7,
            SUM
        ));
    }

    #[test]
    fn a_blocked_marker_asks_a_start_wherever_it_stands() {
        for text in [
            format!("{BLOCKED_MARKER} by=3 -->"),
            format!("Waiting.\n\n> {BLOCKED_MARKER}"),
            format!("{BLOCKED_MARKER} by=3 -->").replacen(' ', "\n", 1),
            format!("{BLOCKED_MARKER} by=3 -->").replacen(' ', "", 1),
            BLOCKED_MARKER.to_uppercase(),
        ] {
            assert_eq!(of_comment(&text), Some(Asks::Start), "{text:?}");
        }
    }

    #[test]
    fn a_retry_alone_asks_a_retry() {
        let words = [Choice::Retry.word(), Choice::RetryText.word()];
        for word in words.into_iter().chain(RETRY_LABELS) {
            for text in [
                word.to_string(),
                format!("\n {}. ", word.to_uppercase()),
                format!("{word}\n<!-- a note -->"),
            ] {
                assert_eq!(of_comment(&text), Some(Asks::Retry), "{text:?}");
            }
        }
    }

    /// What starts nothing passes, the other choices of a question among
    /// it, and words that only hold a retry or a start.
    #[test]
    fn every_other_text_passes() {
        let others = CHOICES
            .into_iter()
            .filter(|c| !matches!(c, Choice::Retry | Choice::RetryText))
            .map(Choice::word);
        for text in others.chain([
            "",
            "1",
            "option:2",
            BOX_PARKED,
            "Please retry this one.",
            "I would start #7 on Monday.",
            "Start #7 on the new branch",
            "Blocked by #3",
            "<!-- a note -->",
        ]) {
            assert_eq!(of_comment(text), None, "{text:?}");
        }
    }
}
