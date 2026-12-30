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

/// Why a plugin is refused. The reason can hold a text of the plugin or of
/// git, so it is masked as it is made, and one that is read back from the file
/// again: there is no way to the words as they came.
#[derive(Clone, PartialEq, Eq)]
pub struct Refusal(String);

impl Refusal {
    pub fn of(why: impl AsRef<str>) -> Refusal {
        Refusal(crate::text::masked_seen(why.as_ref()))
    }
}

impl std::ops::Deref for Refusal {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self)
    }
}

impl std::fmt::Debug for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub state: Word,
    pub refusal: Option<Refusal>,
    pub commit: String,
    pub manifest_sha256: Option<String>,
    /// The parts of a ready plugin that this tehas does not run, such as
    /// "driver and views".
    pub waits: Option<String>,
    /// Whether they are all it has: then nothing of it works yet.
    pub idle: bool,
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
        }
    }

    pub fn refused(commit: &str, why: impl AsRef<str>) -> State {
        State {
            refusal: Some(Refusal::of(why)),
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
            refusal: text_or_null("refusal")?.map(Refusal::of),
            commit: commit.to_string(),
            manifest_sha256: text_or_null("manifest_sha256")?,
            // A tehas before 2.3 wrote none.
            waits: text_or_null("waits").flatten(),
            idle: v.get("idle") == Some(&Value::Bool(true)),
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
        match &self.waits {
            None => String::new(),
            Some(_) if self.idle => format!(", but not working: {WHY}"),
            Some(parts) => format!(", except its {parts}: {WHY}"),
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
        assert_eq!(State::read(&w.json()), Some(w));
        let r = State::refused(C, "the fetch failed");
        assert_eq!(State::read(&r.json()), Some(r));
    }

    /// A refusal is masked however it came: made here, read from a file that
    /// holds the words as they were, and written again.
    #[cfg(feature = "mask")]
    #[test]
    fn a_refusal_has_no_way_to_the_words_as_they_came() {
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        let why = format!("git says {token} here");
        let made = State::refused(C, &why);
        let file = State::refused(C, "git says WORD here").json();
        let file = file.replace("WORD", &token);
        assert!(file.contains(&token), "a file of before: {file}");
        let read = State::read(&file).expect("a state");
        for state in [made, read] {
            let refusal = state.refusal.clone().expect("refused");
            assert_eq!(&*refusal, "***");
            assert_eq!(refusal.to_string(), "***");
            assert_eq!(format!("{refusal:?}"), "\"***\"");
            let shown = format!("{refusal} {refusal:?} {state:?} {}", state.json());
            assert!(!shown.contains(&token[4..20]), "{shown}");
        }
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
