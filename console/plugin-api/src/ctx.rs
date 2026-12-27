//! The run's context: the JSON string `driver.run` is called with
//! (`api/wit/plugin.wit`), under `api/plugin-ctx.schema.json`. The operator
//! builds a `Ctx` and hands the driver its text (`Ctx::text`); `Ctx::read`
//! reads one back as the schema holds it: closed, no member null, each
//! bound kept. The ids are the ports' own types, so a work order is the
//! one `WorkOrderId` rule and a stable id the one `StableId` rule.
//!
//! A trigger word the host does not know reads as `Trigger::Unknown` and
//! keeps its word: a later release may add one, and the schema lets any
//! word through.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tehas_ports::{StableId, WebLink, WorkOrderId};

/// The longest trigger word, zone, login or clock word the schema lets
/// through.
const WORD_MAX: usize = 64;
const CLOCK_WORD_MAX: usize = 128;
/// The bound for building a login (`Viewer::new`): 1 to 39 ASCII
/// letters, digits or `-`, with single inner hyphens only, as the code
/// host's accounts are (operator spec 10.1). A read instead holds a
/// login to the read bound: 1 to 64 characters with no control
/// character, and the `viewer.login` pattern of the schema says the
/// same.
pub const LOGIN_MAX: usize = 39;
/// The longest issue number, as stable ids are.
const NUMBER_MAX: usize = 256;
/// The most due times one clock run stands for.
const MISSED_MAX: u32 = 1000;

/// The run's context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Ctx {
    pub trigger: Trigger,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<Clock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer: Option<Viewer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<Commit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Commit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_order: Option<WorkOrderId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Item>,
}

/// Why the run started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Trigger {
    Clock,
    Press,
    Once,
    Hook,
    Gate,
    Call,
    /// A word this host does not know, kept as it came.
    Unknown(String),
}

impl Trigger {
    pub fn word(&self) -> &str {
        match self {
            Trigger::Clock => "clock",
            Trigger::Press => "press",
            Trigger::Once => "once",
            Trigger::Hook => "hook",
            Trigger::Gate => "gate",
            Trigger::Call => "call",
            Trigger::Unknown(word) => word,
        }
    }
}

impl TryFrom<String> for Trigger {
    type Error = String;
    fn try_from(word: String) -> Result<Trigger, String> {
        bounded("trigger", &word, WORD_MAX)?;
        Ok(match word.as_str() {
            "clock" => Trigger::Clock,
            "press" => Trigger::Press,
            "once" => Trigger::Once,
            "hook" => Trigger::Hook,
            "gate" => Trigger::Gate,
            "call" => Trigger::Call,
            _ => Trigger::Unknown(word),
        })
    }
}

impl From<Trigger> for String {
    fn from(t: Trigger) -> String {
        t.word().to_string()
    }
}

/// The due time a clock run stands for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub word: String,
    /// When the run was due, `YYYY-MM-DDTHH:MM:SSZ`.
    pub due: String,
    /// The same moment as the host's wall time, `YYYY-MM-DDTHH:MM`.
    pub local: String,
    pub zone: String,
    pub missed: u32,
}

/// Who pressed. The login field is private. Every read of a login
/// holds the read bound: 1 to 64 characters and no control character.
/// [`Ctx::read`] holds it, and so does a serde read of a `Viewer` or of
/// a `Ctx` outside `Ctx::read`: an empty login, a control character or
/// a login past 64 characters is refused wherever it is read.
/// [`Viewer::new`] holds the code host's shape on top of the read
/// bound, and is the only way to build a viewer by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ViewerRead")]
pub struct Viewer {
    login: String,
}

/// The plain form a `Viewer` reads through: serde fills its one field
/// from any text, and the `TryFrom` below holds the read bound before a
/// `Viewer` exists.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewerRead {
    login: String,
}

impl TryFrom<ViewerRead> for Viewer {
    type Error = String;
    fn try_from(read: ViewerRead) -> Result<Viewer, String> {
        login_bound("viewer.login", &read.login)?;
        Ok(Viewer { login: read.login })
    }
}

impl Viewer {
    /// A viewer of `login`, held to the code host's own shape: 1 to
    /// [`LOGIN_MAX`] ASCII letters, digits or `-`, with single inner
    /// hyphens only, and no `[bot]` suffix (operator spec 10.1). A bot
    /// has no signed-in session, so a pressed run never carries one.
    /// The shape is narrower than the read bound of a login: every
    /// read of a login, `Ctx::read` and serde alike, holds the read
    /// bound, and a login built here holds it as well.
    pub fn new(login: &str) -> Result<Viewer, String> {
        let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
        let shape = !login.is_empty()
            && login.len() <= LOGIN_MAX
            && !login.starts_with('-')
            && !login.ends_with('-')
            && !login.contains("--")
            && login.bytes().all(ok);
        if shape {
            Ok(Viewer {
                login: login.to_string(),
            })
        } else {
            Err(format!(
                "{login:?} is not a login: 1 to {LOGIN_MAX} ASCII letters, digits or `-` with single inner hyphens, and no `[bot]` suffix (operator spec 10.1)"
            ))
        }
    }

    /// The login, as `Viewer::new` held it or as a ctx read it.
    pub fn login(&self) -> &str {
        &self.login
    }
}

/// A commit, 40 lower-case hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Commit(String);

impl Commit {
    pub fn new(text: impl Into<String>) -> Result<Commit, String> {
        let text = text.into();
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if text.len() == 40 && text.bytes().all(hex) {
            Ok(Commit(text))
        } else {
            Err(format!("{text:?} is not a commit of 40 hex digits"))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Commit {
    type Error = String;
    fn try_from(text: String) -> Result<Commit, String> {
        Commit::new(text)
    }
}

impl From<Commit> for String {
    fn from(c: Commit) -> String {
        c.0
    }
}

/// The issue a hook or a gate run is about, with the ids the adapter's
/// ticket digest gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_id: Option<StableId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<WebLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_stable_id: Option<StableId>,
}

impl Ctx {
    /// A context with its trigger and nothing else.
    pub fn new(trigger: Trigger) -> Ctx {
        Ctx {
            trigger,
            clock: None,
            viewer: None,
            commit: None,
            head: None,
            work_order: None,
            item: None,
        }
    }

    /// A context for a press. `session_login` must be the login of the
    /// checked session of the press's request, never one a message
    /// carries (floating 6.2). The viewer is set only with the grant
    /// `viewer:login`, as `viewer_granted` says; without the grant the
    /// login is not read at all, so a run that may not see it cannot fail
    /// on its shape either. It sets only trigger and viewer: the caller
    /// sets commit and head afterwards.
    pub fn pressed(session_login: &str, viewer_granted: bool) -> Result<Ctx, String> {
        let mut ctx = Ctx::new(Trigger::Press);
        if viewer_granted {
            ctx.viewer = Some(Viewer::new(session_login)?);
        }
        Ok(ctx)
    }

    /// Whether the run's result may become the shared last good output:
    /// a clock run's and a run's by hand, and no other. A press returns
    /// only to the pressing load and a run that holds a viewer returns only
    /// to the view that pressed (floating 6.2 and 6.3). A hook, a gate and
    /// a call answer whoever asked, and a word this host does not know is
    /// never shared. No arm catches all, so a new trigger has to say.
    pub fn output_is_shared(&self) -> bool {
        match self.trigger {
            Trigger::Clock | Trigger::Once => self.viewer.is_none(),
            Trigger::Press
            | Trigger::Hook
            | Trigger::Gate
            | Trigger::Call
            | Trigger::Unknown(_) => false,
        }
    }

    /// Reads a context as the schema holds it, or says why not.
    pub fn read(text: &str) -> Result<Ctx, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        // A member is left out, never null: the first null, by its path.
        let mut todo = vec![(String::from("."), &v)];
        while let Some((at, x)) = todo.pop() {
            match x {
                Value::Null => return Err(format!("{at} is null: a member is left out")),
                Value::Object(m) => todo.extend(m.iter().map(|(k, y)| {
                    let path = if at == "." {
                        k.clone()
                    } else {
                        format!("{at}.{k}")
                    };
                    (path, y)
                })),
                Value::Array(a) => todo.extend(a.iter().map(|y| (at.clone(), y))),
                _ => {}
            }
        }
        let ctx: Ctx = serde_json::from_value(v).map_err(|e| e.to_string())?;
        ctx.bounds()?;
        Ok(ctx)
    }

    /// The text the driver is handed.
    pub fn text(&self) -> String {
        serde_json::to_string(self).expect("a ctx is always JSON")
    }

    /// The bounds serde does not hold.
    fn bounds(&self) -> Result<(), String> {
        if let Some(c) = &self.clock {
            bounded("clock.word", &c.word, CLOCK_WORD_MAX)?;
            bounded("clock.zone", &c.zone, WORD_MAX)?;
            if !is_due(&c.due) {
                return Err(format!("clock.due {:?} is not a UTC time", c.due));
            }
            if !is_local(&c.local) {
                return Err(format!("clock.local {:?} is not a wall time", c.local));
            }
            if !(1..=MISSED_MAX).contains(&c.missed) {
                return Err(format!(
                    "clock.missed {} is not 1 to {MISSED_MAX}",
                    c.missed
                ));
            }
        }
        if let Some(v) = &self.viewer {
            if self.trigger != Trigger::Press {
                return Err("viewer is only on a press".to_string());
            }
            login_bound("viewer.login", v.login())?;
        }
        if let Some(i) = &self.item {
            bounded("item.number", &i.number, NUMBER_MAX)?;
        }
        Ok(())
    }
}

/// The bound every read holds a login to: 1 to `WORD_MAX` characters
/// and no control character, where "control character" is what
/// `char::is_control` means (Unicode category Cc). The serde read of a
/// `Viewer` and `Ctx::read` hold it through this one check, so the two
/// paths agree on every login.
fn login_bound(what: &str, text: &str) -> Result<(), String> {
    bounded(what, text, WORD_MAX)?;
    if text.chars().any(char::is_control) {
        return Err(format!("{what} holds a control character"));
    }
    Ok(())
}

fn bounded(what: &str, text: &str, max: usize) -> Result<(), String> {
    let n = text.chars().count();
    if (1..=max).contains(&n) {
        Ok(())
    } else {
        Err(format!("{what} is {n} characters, not 1 to {max}"))
    }
}

/// `text` against a shape of digits `9` and literal bytes.
fn shaped(text: &str, shape: &str) -> bool {
    text.len() == shape.len()
        && text.bytes().zip(shape.bytes()).all(|(t, s)| match s {
            b'9' => t.is_ascii_digit(),
            _ => t == s,
        })
}

fn is_due(text: &str) -> bool {
    shaped(text, "9999-99-99T99:99:99Z")
}

fn is_local(text: &str) -> bool {
    shaped(text, "9999-99-99T99:99")
}
