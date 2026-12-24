//! What the fetch of a plugin came to, kept in
//! `~/tehas/plugins/<name>/state.json` and read by `tehas plugin`: the state,
//! why it was refused, the commit it is of and the manifest's sha256.

use serde::Serialize;
use serde_json::Value;

/// `state.json` as it is written.
#[derive(Serialize)]
struct StateFile<'a> {
    api: u8,
    state: &'a str,
    refusal: Option<&'a str>,
    commit: &'a str,
    manifest_sha256: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    waits: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    idle: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    holds: bool,
}

/// The states of a plugin. `unbuilt` has no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Unbuilt,
    Ready,
    Refused,
}

impl Word {
    pub fn word(self) -> &'static str {
        match self {
            Word::Unbuilt => "unbuilt",
            Word::Ready => "ready",
            Word::Refused => "refused",
        }
    }

    fn of(s: &str) -> Option<Word> {
        [Word::Unbuilt, Word::Ready, Word::Refused]
            .into_iter()
            .find(|w| w.word() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub state: Word,
    pub refusal: Option<String>,
    pub commit: String,
    pub manifest_sha256: Option<String>,
    /// The parts of a ready plugin that this tehas does not run, such as
    /// "driver and views".
    pub waits: Option<String>,
    /// Whether they are all it has: then nothing of it works yet.
    pub idle: bool,
    /// Whether it has a start hook, which the dispatcher asks all the same:
    /// with no answer every cycle start is held.
    pub holds: bool,
}

impl State {
    pub fn new(state: Word, commit: &str) -> State {
        State {
            state,
            refusal: None,
            commit: commit.to_string(),
            manifest_sha256: None,
            waits: None,
            idle: false,
            holds: false,
        }
    }

    pub fn refused(commit: &str, why: impl Into<String>) -> State {
        State {
            refusal: Some(why.into()),
            ..State::new(Word::Refused, commit)
        }
    }

    /// The file's text.
    pub fn json(&self) -> String {
        let file = StateFile {
            api: 1,
            state: self.state.word(),
            refusal: self.refusal.as_deref(),
            commit: &self.commit,
            manifest_sha256: self.manifest_sha256.as_deref(),
            waits: self.waits.as_deref(),
            idle: self.idle,
            holds: self.holds,
        };
        serde_json::to_string(&file).unwrap_or_default()
    }

    /// The file's text. None: not a state this writes, which a reader takes
    /// for none.
    pub fn read(text: &str) -> Option<State> {
        let v: Value = serde_json::from_str(text).ok()?;
        if v.get("api")? != 1 {
            return None;
        }
        let text_or_null = |k: &str| -> Option<Option<String>> {
            match v.get(k)? {
                Value::Null => Some(None),
                Value::String(s) => Some(Some(s.clone())),
                _ => None,
            }
        };
        let commit = v.get("commit")?.as_str()?;
        if !crate::grammar::commit_id(commit) {
            return None;
        }
        Some(State {
            state: Word::of(v.get("state")?.as_str()?)?,
            refusal: text_or_null("refusal")?,
            commit: commit.to_string(),
            manifest_sha256: text_or_null("manifest_sha256")?,
            // A tehas before 2.3 wrote none.
            waits: text_or_null("waits").flatten(),
            idle: v.get("idle") == Some(&Value::Bool(true)),
            holds: v.get("holds") == Some(&Value::Bool(true)),
        })
    }

    /// The state as a person is told it; a program reads the word.
    pub fn told(&self) -> String {
        let word = if self.idle { "on" } else { self.state.word() };
        format!("{word}{}", self.waiting())
    }

    /// What does not work of a plugin that is on, or nothing.
    pub fn waiting(&self) -> String {
        const WHY: &str = "this tehas does not run a plugin's code yet";
        const HOLDS: &str = "; its start hook holds every cycle start until a person lifts it: tehas phase lift <issue>";
        let held = if self.holds { HOLDS } else { "" };
        match &self.waits {
            None => String::new(),
            Some(_) if self.idle => format!(", but not working: {WHY}{held}"),
            Some(parts) => format!(", except its {parts}: {WHY}{held}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn a_state_reads_back_as_it_was_written() {
        let mut s = State::new(Word::Ready, C);
        s.manifest_sha256 = Some("b".repeat(64));
        assert_eq!(State::read(&s.json()), Some(s));
        let mut w = State::new(Word::Ready, C);
        assert!(!w.json().contains("waits") && w.waiting().is_empty());
        assert_eq!(w.told(), "ready");
        w.waits = Some("driver and views".to_string());
        assert!(w.told().starts_with("ready, except its driver and views: "));
        w.idle = true;
        assert!(w.told().starts_with("on, but not working: "));
        assert!(!w.told().contains("start hook"));
        w.holds = true;
        assert!(w
            .told()
            .contains("; its start hook holds every cycle start"));
        assert_eq!(State::read(&w.json()), Some(w));
        let r = State::refused(C, "the fetch failed");
        assert_eq!(State::read(&r.json()), Some(r));
    }

    #[test]
    fn a_file_of_another_shape_is_no_state() {
        for bad in [
            "",
            "{}",
            r#"{"api":2,"state":"ready","refusal":null,"commit":"x","manifest_sha256":null}"#,
            &format!(
                r#"{{"api":1,"state":"done","refusal":null,"commit":"{C}","manifest_sha256":null}}"#
            ),
            &format!(
                r#"{{"api":1,"state":"ready","refusal":1,"commit":"{C}","manifest_sha256":null}}"#
            ),
        ] {
            assert_eq!(State::read(bad), None, "{bad}");
        }
    }
}
