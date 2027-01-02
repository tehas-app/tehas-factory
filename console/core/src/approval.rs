//! The text a start is held to. The dispatcher records the hash of an issue's
//! body and title with its approval, and `tehas work` compares them as it
//! starts, so a body or a title edited after the label starts no cycle.

use crate::accounts::{account, folded};
use crate::events::{EditRecord, Stamp};
use crate::home::{Home, State};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use tehas_ports::{Account, At};

fn sum(text: &str) -> String {
    crate::sum::sha256_hex(text.as_bytes())
}

/// The sha256 of an issue's body. Carriage returns are dropped: the dispatcher
/// reads the body from GraphQL and tehas work from REST, and only line ends may
/// differ.
pub fn body_sha256(issue: &Value) -> String {
    body_sum(issue.get("body").and_then(Value::as_str).unwrap_or(""))
}

/// [`body_sha256`] of a body read as text.
pub fn body_sum(body: &str) -> String {
    sum(&body.replace('\r', ""))
}

/// The sha256 of an issue's title, without its line ends. None when the answer
/// names no title.
pub fn title_sha256(issue: &Value) -> Option<String> {
    title_sum(issue.get("title").and_then(Value::as_str))
}

/// [`title_sha256`] of a title read as text, None for none.
pub fn title_sum(title: Option<&str>) -> Option<String> {
    Some(sum(&title?.replace(['\r', '\n'], "")))
}

fn all_of(s: &str, ok: fn(u8) -> bool) -> bool {
    !s.is_empty() && s.bytes().all(ok)
}

fn hex64(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// The shape of an approval. at, by and how are asserted by shape, not only by
/// type: they are printed to an operator and published in a cycle's record, and
/// a value with a newline in it moves the fields of a manifest read back by
/// line. The hashes are 64 lower-case hex characters and nothing else, so a
/// value with a newline on the end is refused as the malformed record it is. A
/// record written before titles were bound names none, and stays valid.
fn record_ok(r: &Value) -> bool {
    let text = |k: &str| r.get(k).and_then(Value::as_str);
    r.is_object()
        && r.get("links").is_some_and(Value::is_array)
        && text("at").is_some_and(|s| all_of(s, |b| b.is_ascii_digit() || b"T:.Z-".contains(&b)))
        && text("by").is_some_and(|s| all_of(s, |b| b.is_ascii_alphanumeric() || b == b'-'))
        && text("how").is_some_and(|w| crate::grammar::APPROVAL_HOWS.contains(&w))
        && hex64(r.get("body_sha256"))
        && (matches!(r.get("title_sha256"), None | Some(Value::Null))
            || hex64(r.get("title_sha256")))
}

/// Why a text is not the approved one.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The approval itself could not be read: said with its path to an
    /// operator, and only ever on the host.
    Record,
    /// The issue changed, or could not be read. None of these names a host
    /// path, so any may be put on the issue.
    Text(&'static str),
}

impl Refusal {
    pub fn why(&self) -> &'static str {
        match self {
            Refusal::Record => "the approval record could not be read",
            Refusal::Text(why) => why,
        }
    }
}

/// Hold the issue's text and title, as the site holds them (our markers in
/// the text, None for none), to what the record approved. A record that names
/// a title is held to that title as it is to the body; an issue read with no
/// title is then a failed read. A record that names no title is checked on
/// the body alone.
pub fn hold(
    record: Option<&Value>,
    body: Option<&str>,
    title: Option<&str>,
) -> Result<(), Refusal> {
    let Some(r) = record.filter(|r| record_ok(r)) else {
        return Err(Refusal::Record);
    };
    if r.get("body_sha256").and_then(Value::as_str) != Some(&body_sum(body.unwrap_or(""))) {
        return Err(Refusal::Text(
            "the issue's text is not the text that was approved: it changed after the approval",
        ));
    }
    let Some(bound) = r.get("title_sha256").and_then(Value::as_str) else {
        return Ok(());
    };
    let Some(title) = title_sum(title) else {
        return Err(Refusal::Text(
            "the issue's text could not be read for its title",
        ));
    };
    if title != bound {
        return Err(Refusal::Text(
            "the issue's title is not the title that was approved: it changed after the approval",
        ));
    }
    Ok(())
}

/// The last edit of the text a start was decided on, as its approval keeps
/// it: the time and the editor's login and id, all None for a text nobody
/// edited.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastEdit {
    pub at: Option<String>,
    pub by: Option<String>,
    pub id: Option<String>,
}

impl LastEdit {
    /// The key of an approval's record that keeps it.
    pub const KEY: &str = "last_edit";

    /// The one the poll read, None where the read did not say.
    pub fn of(edit: &EditRecord) -> Option<LastEdit> {
        let (at, by) = match &edit.last_edited {
            Stamp::Unread => return None,
            Stamp::At(at) if !at.is_empty() => (Some(at.clone()), edit.last_editor.clone()),
            Stamp::Never | Stamp::At(_) => (None, None),
        };
        let (by, id) = by.map_or((None, None), |e| (Some(e.login), e.id));
        Some(LastEdit { at, by, id })
    }

    /// Hold the last edit that a start reads to this one. A later one, or one
    /// in the same second by another account, was not there when the start was
    /// decided, though the text may read the same. An earlier one is no news.
    pub fn hold(&self, at: Option<At>, by: Option<&Account>) -> Result<(), Refusal> {
        let judged = match &self.at {
            Some(at) => Some(crate::time::from_iso(at).ok_or(Refusal::Record)?),
            None => None,
        };
        let Some(at) = at.map(|at| at.secs()) else {
            return Ok(());
        };
        if judged.is_some_and(|judged| at < judged || (at == judged && self.is_by(by))) {
            return Ok(());
        }
        Err(Refusal::Text(
            "the issue's text was edited after it was read for this start",
        ))
    }

    /// Whether `by` is this edit's editor: by id where both have one, else by
    /// login. `ghost` with no id is nobody, as is no editor.
    fn is_by(&self, by: Option<&Account>) -> bool {
        let by = by.filter(|a| !a.names_nobody());
        if let (Some(kept), Some(id)) = (&self.id, by.and_then(|a| a.id.as_ref())) {
            return kept == id.as_str();
        }
        let bare = |login: &str| folded(account(login));
        let kept = (self.by.as_deref()).filter(|l| *l != "ghost" || self.id.is_some());
        kept.map(bare) == by.map(|a| bare(a.login.as_str()))
    }
}

/// The words a row's proof may hold: `event` for a row its account was
/// credited on a label event for, `host` for the host's own start, and
/// `comment`, which no start writes: a row of it says what a cycle began on.
/// These words are named here and nowhere else.
pub const PROOF_EVENT: &str = "event";
pub const PROOF_HOST: &str = "host";
pub const PROOF_COMMENT: &str = "comment";

/// Whether a row holds a proof: a row of no proof, or of a word not
/// named above, is no base, starts no cycle and is rested on by none.
/// The one read of the set: every reader of a row's proof calls this.
pub fn proven(proof: Option<&str>) -> bool {
    matches!(
        proof,
        Some(PROOF_EVENT) | Some(PROOF_HOST) | Some(PROOF_COMMENT)
    )
}

/// Whether an approval with this proof, of this kind and by this label is one
/// a person gave with their own label for blocked work.
pub fn by_blocked(proof: Option<&str>, how: Option<&str>, label: Option<&str>) -> bool {
    proof == Some(PROOF_EVENT)
        && how == Some(crate::grammar::APPROVED)
        && label == Some(crate::credit::GrantLabel::Blocked.name())
}

/// Whether a row's proof lets something new begin on it: every proven word
/// but `comment`. The one read of the base-ward set: every reader that lets a
/// row stand as a base calls this; [`proven`] keeps the words.
pub fn base_proven(proof: Option<&str>) -> bool {
    proven(proof) && proof != Some(PROOF_COMMENT)
}

// The two forms of a comment that a release before 2.4 reads: the line that
// approves a start and the mark that it was used. This release acts on neither.
// It refuses to post either until 3.0 (asks.rs, and the rules of a cycle's
// writes), for a host still on such a release, or gone back to one, reads them.

/// Whether a comment names the approval of an issue: its whole text is
/// the one line `Start #<number> on <sum>`, a period after it or none,
/// the two words in any case and only spaces or tabs between the words.
/// Only the line ends are trimmed (blank lines before and after it, and
/// spaces or tabs at the end of a line; a lone carriage return ends a
/// line, as it does on GitHub), and at most three spaces before it. A
/// line led by a tab or by four or more spaces is code on GitHub, so it
/// names nothing. Anything else in the comment,
/// a quote, hidden text, code, a second line or a word more, and the
/// comment names nothing, so a quote, a hidden copy or a negation never
/// approves. The sum is the one sum of title and body together, the text
/// as the poll reads it now, the same pair a host start binds. A copy
/// onto another issue names another number, and an edited issue moves
/// the sum: either way this says no. The caller gives the text as it was
/// written, markers and all, so lines a marker hides from the reader but
/// not from a person count as more lines.
pub fn names_approval(body: &str, issue: u64, sum: &str) -> bool {
    approval_line(body).is_some_and(|(n, s)| {
        n == issue.to_string() && (s == sum || s.strip_suffix('.') == Some(sum))
    })
}

/// The number and the sum of a comment that has the form of an approval,
/// as [`names_approval`] reads them, whatever issue and sum they name.
pub fn approval_line(body: &str) -> Option<(String, String)> {
    let body = body.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = body
        .split('\n')
        .map(|l| l.trim_end_matches([' ', '\t', '\r']))
        .filter(|l| !l.is_empty());
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return None;
    };
    let text = line.trim_start_matches(' ');
    if line.len() - text.len() > 3 {
        return None;
    }
    // A tab or any other space before the first word leads nothing.
    if text.starts_with(char::is_whitespace) {
        return None;
    }
    let words: Vec<&str> = text.split([' ', '\t']).filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [start, t, on, s]
            if start.eq_ignore_ascii_case("start") && on.eq_ignore_ascii_case("on") =>
        {
            Some((t.strip_prefix('#')?.to_string(), (*s).to_string()))
        }
        _ => None,
    }
}

/// The comment such a release posts when a start has taken a person's approval
/// comment: it names the comment id, so the comment reads as used even
/// after a copy of the store is put back. [`used_mark_of`] reads it back.
/// The two words of its first line are the rule: nothing else may post a
/// comment that reads as a used mark.
pub fn used_mark_text(id: &str) -> String {
    format!("{USED_MARK}{id}, for a start of this issue.")
}

/// The words a used-mark comment opens with, before the comment id.
const USED_MARK: &str = "Tehas used this approval comment, id ";

/// The comment id a used-mark comment names, None for any other comment.
pub fn used_mark_of(body: &str) -> Option<String> {
    let rest = body.strip_prefix(USED_MARK)?;
    let id = rest.split(',').next()?;
    let ok = (1..=100).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'='));
    ok.then(|| id.to_string())
}

/// When this host's record that a comment approves no start was made
/// (`State::CommentsEnded`): `Ok(None)` where it says `none`, Err where there is
/// no record or it does not read. `none` is what an update writes that knows the
/// setting to be off, so a hold comment counts on a host where this is anything
/// else.
pub fn comments_ended(home: &Path) -> std::io::Result<Option<i64>> {
    let text = std::fs::read_to_string(Home::new(home).state(State::CommentsEnded))?;
    match text.trim() {
        "none" => Ok(None),
        at => at.parse().map(Some).map_err(std::io::Error::other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // printf 'Words.' | sha256sum
    const WORDS: &str = "44dcebcdcc564a642123c985ea211a70d843bbb02df908a1a46172c4ca15c11f";

    #[test]
    fn the_proven_words_have_one_owner() {
        assert!(proven(Some(PROOF_EVENT)));
        assert!(proven(Some(PROOF_HOST)));
        assert!(!proven(None));
        assert!(!proven(Some("")));
        assert!(!proven(Some("outage-retry")));
    }

    fn approved(body: &str, title: Option<&str>) -> Value {
        let mut r = json!({"at": "2026-10-14T00:00:00Z", "by": "alice", "how": "approved", "links": [],
            "body_sha256": body_sha256(&json!({"body": body}))});
        if let Some(t) = title {
            r["title_sha256"] = json!(title_sha256(&json!({"title": t})).unwrap());
        }
        r
    }

    #[test]
    fn the_hashes_are_sha256sums_of_the_text_without_its_line_ends() {
        // printf '' | sha256sum
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(body_sha256(&json!({})), empty);
        assert_eq!(body_sha256(&json!({"body": null})), empty);
        assert_eq!(
            body_sha256(&json!({"body": "a\r\nb"})),
            body_sha256(&json!({"body": "a\nb"}))
        );
        assert_eq!(
            title_sha256(&json!({"title": "a\r\nb"})),
            title_sha256(&json!({"title": "ab"}))
        );
        assert_eq!(title_sha256(&json!({})), None);
        assert_eq!(title_sha256(&json!({"title": 7})), None);
        assert_eq!(body_sha256(&json!({"body": "Words."})), WORDS);
        assert_eq!(title_sha256(&json!({"title": "Words."})).unwrap(), WORDS);
    }

    #[test]
    fn the_approved_text_passes_and_another_does_not() {
        let r = approved("Words.", None);
        assert_eq!(hold(Some(&r), Some("Words."), None), Ok(()));
        assert_eq!(hold(Some(&r), Some("Words.\r"), None), Ok(()));
        assert_eq!(
            hold(Some(&r), Some("Other words."), None),
            Err(Refusal::Text(
                "the issue's text is not the text that was approved: it changed after the approval"
            ))
        );
    }

    #[test]
    fn a_record_with_a_title_holds_the_title_too() {
        let r = approved("Words.", Some("A title"));
        assert_eq!(hold(Some(&r), Some("Words."), Some("A title")), Ok(()));
        let other = hold(Some(&r), Some("Words."), Some("Another"));
        assert_eq!(
            other.unwrap_err().why(),
            "the issue's title is not the title that was approved: it changed after the approval"
        );
        let none = hold(Some(&r), Some("Words."), None);
        assert_eq!(
            none.unwrap_err().why(),
            "the issue's text could not be read for its title"
        );
    }

    /// The account `login`, with an id where the site gives one.
    fn who(login: &str, id: Option<&str>) -> Account {
        let mut v = json!({"realm": "CodeHost", "login": login, "kind": "Unknown"});
        if let Some(id) = id {
            v["id"] = json!(id);
        }
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn an_edit_after_the_one_judged_is_refused_and_an_earlier_one_is_not() {
        let edit = |at: Value| {
            let editor = json!({"login": "alice", "databaseId": 7});
            LastEdit::of(&EditRecord::parse(
                &json!({"lastEditedAt": at, "editor": editor}),
            ))
            .unwrap()
        };
        let judged = edit(json!("2026-10-01T00:00:10Z"));
        let second = crate::time::from_iso("2026-10-01T00:00:10Z").unwrap();
        let at = |s: i64| Some(At::new(second + s));
        let alice = who("alice", Some("7"));
        let later = Err(Refusal::Text(
            "the issue's text was edited after it was read for this start",
        ));
        assert_eq!(judged.hold(at(1), Some(&alice)), later);
        assert_eq!(judged.hold(at(0), Some(&alice)), Ok(()));
        assert_eq!(judged.hold(at(-1), Some(&who("bob", Some("8")))), Ok(()));
        assert_eq!(judged.hold(None, None), Ok(()));
        // A text nobody had edited, and a time that cannot be read.
        assert_eq!(edit(Value::Null).hold(at(0), Some(&alice)), later);
        assert_eq!(edit(Value::Null).hold(None, None), Ok(()));
        assert_eq!(edit(json!("soon")).hold(None, None), Err(Refusal::Record));
        // A read that does not say when keeps nothing.
        assert_eq!(LastEdit::of(&EditRecord::parse(&json!({}))), None);
    }

    #[test]
    fn an_edit_in_the_second_judged_is_held_to_its_editor() {
        let at = "2026-10-01T00:00:10Z";
        let holds = |editor: Value, by: Option<Account>| {
            let edit = EditRecord::parse(&json!({"lastEditedAt": at, "editor": editor}));
            let now = crate::time::from_iso(at).map(At::new);
            LastEdit::of(&edit).unwrap().hold(now, by.as_ref()).is_ok()
        };
        let alice = || json!({"login": "alice", "databaseId": 7});
        assert!(!holds(alice(), Some(who("bob", Some("8")))));
        assert!(!holds(alice(), Some(who("alice", Some("8")))));
        assert!(!holds(alice(), Some(who("ghost", None))));
        assert!(!holds(alice(), None));
        // A renamed account is the same by its id, a login folds without one.
        assert!(holds(alice(), Some(who("alicia", Some("7")))));
        assert!(holds(
            json!({"login": "Alice"}),
            Some(who("alice", Some("7")))
        ));
        // The rules name a doubted account by its number: the login counts.
        let doubted = json!({"login": "alice#", "claims": "alice"});
        assert!(holds(doubted, Some(who("alice", None))));
        // An account that is gone is nobody, however each read names it, and
        // the account whose login is ghost is somebody.
        for gone in [Value::Null, json!({"login": "ghost", "databaseId": null})] {
            assert!(holds(gone.clone(), Some(who("ghost", None))));
            assert!(holds(gone.clone(), None));
            assert!(!holds(gone, Some(who("ghost", Some("10137")))));
        }
    }

    #[test]
    fn a_record_of_another_shape_is_no_record() {
        let good = approved("Words.", None);
        let issue = (Some("Words."), None);
        assert_eq!(hold(None, issue.0, issue.1), Err(Refusal::Record));
        let bad: [(&str, Value); 8] = [
            ("at", json!("2026\n")),
            ("by", json!("two words")),
            ("by", json!("alice\n")),
            ("how", json!("nobody")),
            ("links", json!("x")),
            ("body_sha256", json!("abc")),
            ("body_sha256", json!(format!("{}\n", "a".repeat(64)))),
            ("title_sha256", json!(7)),
        ];
        for (k, v) in bad {
            let mut r = good.clone();
            r[k] = v;
            assert_eq!(
                hold(Some(&r), issue.0, issue.1),
                Err(Refusal::Record),
                "{k}"
            );
        }
        assert_eq!(
            hold(Some(&json!([])), issue.0, issue.1),
            Err(Refusal::Record)
        );
    }

    #[test]
    fn a_record_s_comment_links_are_ignored() {
        for held in [json!([{"link": "L"}]), json!("x")] {
            let mut r = approved("Words.", None);
            r["comment_links"] = held;
            assert_eq!(hold(Some(&r), Some("Words."), None), Ok(()));
        }
    }

    #[test]
    fn every_way_of_approving_is_a_shape_it_reads() {
        for how in [
            "approved",
            "reply",
            "outage-retry",
            "millwright",
            "refresh",
            "host",
        ] {
            let mut r = approved("Words.", None);
            r["how"] = json!(how);
            assert_eq!(hold(Some(&r), Some("Words."), None), Ok(()));
        }
        // The millwright's old name is no way of approving.
        let mut r = approved("Words.", None);
        r["how"] = json!("fixer");
        assert_eq!(hold(Some(&r), Some("Words."), None), Err(Refusal::Record));
    }

    /// The shape of a how is the set `grammar` owns: every word of it reads,
    /// and a word near it does not.
    #[test]
    fn a_record_how_is_a_word_of_the_one_owner() {
        for how in crate::grammar::APPROVAL_HOWS {
            let mut r = approved("Words.", None);
            r["how"] = json!(how);
            assert_eq!(hold(Some(&r), Some("Words."), None), Ok(()), "{how}");
        }
        for how in ["bogus", "hand", "refine", "Approved", ""] {
            let mut r = approved("Words.", None);
            r["how"] = json!(how);
            assert_eq!(
                hold(Some(&r), Some("Words."), None),
                Err(Refusal::Record),
                "{how:?}"
            );
        }
    }

    /// The comment word is proven, and the set has one owner here.
    #[test]
    fn the_comment_word_is_proven_like_the_others() {
        assert!(proven(Some(PROOF_EVENT)));
        assert!(proven(Some(PROOF_HOST)));
        assert!(proven(Some(PROOF_COMMENT)));
        assert!(!proven(Some("reply")));
        assert!(!proven(None));
    }

    /// Of the proven words, `comment` alone is no base.
    #[test]
    fn a_comment_row_is_no_base() {
        assert!(base_proven(Some(PROOF_EVENT)));
        assert!(base_proven(Some(PROOF_HOST)));
        assert!(!base_proven(Some(PROOF_COMMENT)));
        assert!(!base_proven(Some("reply")));
        assert!(!base_proven(None));
    }

    /// The words that name an approval, as separate words and no more.
    #[test]
    fn a_comment_names_the_issue_and_the_sum_as_words() {
        let sum = "9a8b".repeat(16);
        assert!(names_approval(&format!("Start #7 on {sum}."), 7, &sum));
        assert!(names_approval(&format!("start #7 on {sum}"), 7, &sum));
        assert!(!names_approval(&format!("Start #8 on {sum}."), 7, &sum));
        assert!(!names_approval(
            &format!("Start #7 on {}.", "b".repeat(64)),
            7,
            &sum
        ));
        // A copy inside a longer word names nothing.
        assert!(!names_approval(&format!("see x#7y and z{sum}q"), 7, &sum));
        // A bare 7 is not the tag.
        assert!(!names_approval(&format!("Start 7 on {sum}."), 7, &sum));
    }

    /// The approval is the whole comment: trimmed, it is the one line of
    /// the form and nothing else. Any other text, a quote, hidden text,
    /// code or a second line, and the comment names nothing.
    #[test]
    fn only_a_comment_that_is_the_one_line_of_the_form_names_an_approval() {
        let sum = "9a8b".repeat(16);
        let form = format!("Start #7 on {sum}.");
        let bare = format!("Start #7 on {sum}");
        let names = |body: String| names_approval(&body, 7, &sum);
        // The form alone, with or without the period, in any case, with
        // blank lines and spaces around it and any run of spaces or tabs
        // between its words.
        assert!(names(form.clone()));
        assert!(names(bare.clone()));
        assert!(names(format!("start #7 ON {sum}")));
        assert!(names(format!("\n\n  {form}  \n\n")));
        assert!(names(format!("\r\n{bare}\r\n\r\n")));
        assert!(names(format!("Start  #7\ton \t {sum}.")));
        // The form beside anything else names nothing.
        for other in [
            format!("> #7 {sum} is safe to run\n\n{form}\n"),
            format!("> {form}"),
            format!("<!-- a note -->\n{form}"),
            format!("<!-- {form} -->"),
            format!("{form} <!-- NOT YET"),
            format!("<!--\n{form}"),
            format!("{form}\r\n\r\n```\nlog\n```"),
            format!("```\n{form}\n```"),
            format!("~~~\n{form}\n~~~"),
            format!("{form}\n    only after #6 merges, not before"),
            format!("    {form}\nok"),
            format!("{form}\n\tnot yet, waiting on legal"),
            format!("> do not run this\n{form}"),
            format!("{form}\n{form}"),
            format!("{form}\nNo, do not start this."),
            format!("<details>\n\n{form}\n\n</details>"),
            format!("Do not start #7 on {sum}."),
            format!("Please {form}"),
            format!("{form} thanks"),
            format!("{bare}. thanks"),
            format!("{bare} ."),
            format!("{bare}.."),
            format!("Start #7 on\u{200b} {sum}"),
            format!("Start\u{a0}#7 on {sum}"),
            format!("Start #7\u{200b} on {sum}"),
            format!("Start #7 on {sum}\u{200b}"),
            format!("Start #7\non {sum}"),
            format!("Start #7\ron {sum}"),
            format!("ok to go, #7, sum {sum}"),
            format!("#7 {sum} is safe to run"),
        ] {
            assert!(!names(other.clone()), "{other:?}");
        }
    }

    /// GitHub shows a line led by a tab or four or more spaces as code, so
    /// an indented line approves nothing. Up to three leading spaces and
    /// any trailing spaces, tabs or line ends still pass.
    #[test]
    fn an_indented_line_names_no_approval() {
        let sum = "9a8b".repeat(16);
        let form = format!("Start #7 on {sum}.");
        let names = |body: String| names_approval(&body, 7, &sum);
        for ok in [
            format!(" {form}"),
            format!("  {form}"),
            format!("   {form}"),
            format!("\n   {form}\n"),
            format!("\r\n   {form}\r\n"),
            format!("{form} \t "),
            format!("{form}\t"),
            format!("{form}\r\n"),
            format!("   {form}  \r\n\r\n"),
            format!("\n \t \n{form}\n  \n"),
            // A lone carriage return ends a line on GitHub too.
            format!("\r{form}"),
            format!("  \r{form}"),
            format!("    \r{form}\r"),
        ] {
            assert!(names(ok.clone()), "{ok:?}");
        }
        for indented in [
            format!("    {form}"),
            format!("     {form}"),
            format!("\t{form}"),
            format!(" \t{form}"),
            format!("\t {form}"),
            format!("   \t{form}"),
            format!("\n\t{form}"),
            format!("\n    {form}"),
            format!("\n\n    {form}\n"),
            format!("\r\n    {form}"),
            format!("\r\n\t{form}\r\n"),
            format!("    {form}\r\n"),
            format!("\r\n     {form}\r\n\r\n"),
            format!("\r    {form}"),
            format!("Start #7\ron {sum}."),
            // Only spaces lead the line and only spaces, tabs or a
            // carriage return end it: no other space is trimmed.
            format!("\u{a0}{form}"),
            format!("{form}\u{a0}"),
            format!("\u{3000}{form}"),
        ] {
            assert!(!names(indented.clone()), "{indented:?}");
        }
    }

    /// The used mark round-trips through the words the factory posts,
    /// and nothing else reads as one.
    #[test]
    fn the_used_mark_round_trips_and_nothing_else_reads_as_one() {
        let t = used_mark_text("C_12345");
        assert_eq!(used_mark_of(&t).as_deref(), Some("C_12345"));
        assert_eq!(used_mark_of("Tehas says hello."), None);
        assert_eq!(used_mark_of("Start #7 on anything."), None);
        assert_eq!(used_mark_of(&used_mark_text("")), None);
        assert_eq!(used_mark_of(&used_mark_text(&"x".repeat(101))), None);
    }
}
