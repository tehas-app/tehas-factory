//! The last trusted hop, as one piece of code for both roads: the
//! gateway where there is one, the adapter host where there is none.
//! Four steps at that hop, on one row at a time: [`Exact::render`]
//! fills the row's path and body from the call's values and what the
//! call has taken, [`Exact::take`] reads a 2xx answer with the ports'
//! strict reader, proves it, adds it to the call's [`Taken`] and gives
//! the component what it may see. Only a 2xx answer takes anything;
//! any other status is shown by `show` alone and takes nothing.
//!
//! Nothing here reaches the component that was not shown, and nothing
//! the component said is trusted as a credential: the token is proved
//! against the list that was **sent**, the project against the call's
//! own, the grant against this call's answer about our repository's
//! installation, never the component's `app` and never a kept one. The
//! `Debug` of every type here prints names alone, secrets are the
//! ports' [`Secret`], and no returned text ever holds a value.
//!
//! To the caller an [`Unproved`] answer is `Unread(Inconsistent)`; to
//! the component it is `refused-after-send(secret)`. The mapping is the
//! gate's, not this module's.

use super::{Exact, Reach, Member, is_client_value, is_code, is_link, level_rank};
use crate::json::{self, Number, Word};
use crate::{Scope, Secret};
use std::collections::BTreeMap;
use std::fmt;

/// The long-lived value of the App's client, as its holder gives it:
/// the id in the clear, the secret a [`Secret`]. The plugin never holds
/// either; the hop fills them into the row's body.
#[derive(Clone)]
pub struct Client {
    /// The client's id.
    pub id: String,
    /// The client's secret.
    pub secret: Secret,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Client { id, secret }")
    }
}

/// The values of one credential call, from its caller and its holder.
/// One call, one project, one connection: nothing here is kept between
/// two. `Debug` prints names alone.
pub struct Values {
    /// The call's project, `owner/name`: the only repository a token
    /// of this call may name, in any case.
    pub project: String,
    /// The scope asked, on a mint alone. Every scope but `full` is
    /// asked whole or refused; `full` is fitted to the grant (3.8).
    pub scope: Option<Scope>,
    /// The code, a sign-in's or a setup's, from the caller. Never the
    /// component's, and never in a record.
    pub code: Option<Secret>,
    /// The caller's own callback, checked by the caller before it dials.
    pub back: Option<String>,
    /// An account's name, for the row that reads one.
    pub name: Option<String>,
    /// The App's client, from the holder, for an exchange alone.
    pub client: Option<Client>,
}

impl fmt::Debug for Values {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Values { project, scope, code, back, name, client }")
    }
}

/// One value the call took out of an answer. `Debug` prints the shape
/// alone: a secret is a secret is a secret.
#[derive(Clone)]
pub enum Val {
    /// Text.
    Text(String),
    /// A positive whole number.
    Number(u64),
    /// A secret: a token, a key, the client's secret.
    Secret(Secret),
    /// Names to words: `granted`, `permissions`.
    Map(BTreeMap<String, String>),
}

impl fmt::Debug for Val {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Val::Text(_) => f.write_str("Text(..)"),
            Val::Number(_) => f.write_str("Number(..)"),
            Val::Secret(_) => f.write_str("Secret(..)"),
            Val::Map(_) => f.write_str("Map(..)"),
        }
    }
}

/// What the call's answers gave so far, and which rows were sent. The
/// component holds no `Taken` and can make no value: only [`Exact::take`]
/// puts one here, from an answer the hop read itself. `Debug` prints
/// names alone.
#[derive(Default)]
pub struct Taken {
    vals: BTreeMap<String, Val>,
    rows: Vec<String>,
}

impl Taken {
    /// The text the call took under `name`.
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.vals.get(name) {
            Some(Val::Text(t)) => Some(t),
            _ => None,
        }
    }

    /// The number the call took under `name`, as text or number.
    pub fn number(&self, name: &str) -> Option<u64> {
        match self.vals.get(name) {
            Some(Val::Number(n)) => Some(*n),
            _ => None,
        }
    }

    /// The secret the call took under `name`, for the caller alone.
    pub fn secret(&self, name: &str) -> Option<&Secret> {
        match self.vals.get(name) {
            Some(Val::Secret(s)) => Some(s),
            _ => None,
        }
    }

    /// The map the call took under `name`: the grant, the permissions.
    pub fn map(&self, name: &str) -> Option<&BTreeMap<String, String>> {
        match self.vals.get(name) {
            Some(Val::Map(m)) => Some(m),
            _ => None,
        }
    }

    /// Whether the call took `name` at all.
    pub fn has(&self, name: &str) -> bool {
        self.vals.contains_key(name)
    }

    /// Mark the row sent, answering whether it was sent before (H18).
    fn sent(&mut self, row: &Exact) -> bool {
        let key = format!("{} {}", row.method, row.path);
        if self.rows.iter().any(|k| k == &key) {
            return true;
        }
        self.rows.push(key);
        false
    }

    fn set(&mut self, name: &str, val: Val) {
        self.vals.insert(name.to_string(), val);
    }
}

impl fmt::Debug for Taken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.vals.keys().map(|k| k.as_str()).collect();
        write!(f, "Taken {names:?}")
    }
}

/// A row rendered for sending: the filled path, and the body the host
/// fills, or none. The path of a row whose path holds a code is held
/// by no record: a row of `credentials.*` is recorded by its template,
/// [`Exact::record`], never by this path. `Debug` prints names alone.
#[derive(Clone)]
pub struct Rendered {
    /// The path as it will go out.
    pub path: String,
    /// The body as it will go out, or none.
    pub body: Option<Vec<u8>>,
}

impl fmt::Debug for Rendered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Rendered { path, body }")
    }
}

/// An answer the hop would not take, named by what failed. The words
/// are the host's, never the answer's: no variant's text holds a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unproved {
    /// The answer is not the shape the row reads.
    Shape,
    /// The answer names another project, or not one alone.
    Project,
    /// The answer is wider than the list that was sent.
    Wider,
    /// The answer's end is past, or more than a day ahead.
    Expired,
    /// A secret of the answer is not a secret's shape.
    Secret,
}

/// The scope as the entry words it, or None for one this copy does not
/// know: a scope with no word, and no row, is refused.
fn scope_word(scope: Scope) -> Option<&'static str> {
    match scope {
        Scope::Full => Some("full"),
        Scope::Cycle => Some("cycle"),
        Scope::CycleMerge => Some("cycle-merge"),
        Scope::Session => Some("session"),
        Scope::Read => Some("read"),
        Scope::Files => Some("files"),
        Scope::Agent => Some("agent"),
        Scope::Unknown => None,
    }
}

/// A token's text: not empty, and every byte printable ASCII beside
/// it, so no space, no CR, no LF and no non-ASCII byte crosses.
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// A key's text: a PEM of ours begins as a key does, and none is held
/// past sixteen kibibytes.
fn is_key(text: &str) -> bool {
    text.starts_with("-----BEGIN") && text.len() < 16 * 1024
}

/// The seconds of a `YYYY-MM-DDTHH:MM:SSZ`, its parts read as the
/// calendar takes them; None for any other text.
fn expiry(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 20 {
        return None;
    }
    let shape = b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && b[19] == b'Z';
    let digits = (0..19)
        .filter(|i| !matches!(i, 4 | 7 | 10 | 13 | 16))
        .all(|i| b[i].is_ascii_digit());
    if !shape || !digits {
        return None;
    }
    let part = |a: usize, z: usize| text[a..z].parse::<u32>().ok();
    let (year, month, day, hour, minute, second) = (
        part(0, 4)?,
        part(5, 7)?,
        part(8, 10)?,
        part(11, 13)?,
        part(14, 16)?,
        part(17, 19)?,
    );
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60 {
        Some(
            days_from_civil(year, month, day) * 86400 + (hour * 3600 + minute * 60 + second) as i64,
        )
    } else {
        None
    }
}

/// Days since the epoch of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: u32, month: u32, day: u32) -> i64 {
    let year = if month <= 2 {
        year as i64 - 1
    } else {
        year as i64
    };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = (year - era * 400) as u32;
    let month_of_era = (month + 9) % 12;
    let day_of_year = (153 * month_of_era + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era as i64 - 719468
}

/// Most names in a `granted`, and the longest shown scalar.
const GRANTED_MAX: usize = 64;
const SHOWN_MAX: usize = 200;

impl Exact {
    /// The row's name for the record: `METHOD path`, the template, never
    /// the filled path. A row of `credentials.*` is recorded by this
    /// alone, in the host and in the gateway, so a setup code that rode
    /// a path lands in no record (3.6).
    pub fn record(&self) -> String {
        format!("{} {}", self.method, self.path)
    }

    /// Whether this is one of the credential rows (H15): the gate uses
    /// the row's own class, and records by the template, for these.
    pub fn is_credential(&self) -> bool {
        super::is_credential_row(self)
    }

    /// Render the row for sending: fill the path's segments and the
    /// body's markers from the call's values and what the call has
    /// taken. For the scope `full` alone the permission list is fitted
    /// to the grant this call read (3.8), so an App that was given less
    /// still mints; every other scope is asked whole. A body of a token
    /// row always names the repository: there is no empty mint body.
    /// A refusal is one of the host's words, never a value's.
    pub fn render(
        &self,
        reach: &Reach,
        v: &Values,
        t: &Taken,
    ) -> Result<Rendered, &'static str> {
        let _ = reach;
        let mut path = String::new();
        for seg in super::segments(&self.path) {
            path.push('/');
            match seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                Some(name) => path.push_str(&self.fill(name, v, t, true)?),
                None => path.push_str(seg),
            }
        }
        let body = match &self.body {
            None => None,
            Some(shape) => {
                let word = self.fill_body(shape, v, t)?;
                let bytes = json::write(&word);
                // The repository is always named: a token row whose
                // body would go out without one is not rendered.
                if self.takes_token() && !names_a_repository(&word) {
                    return Err("a mint would name no repository");
                }
                Some(bytes)
            }
        };
        Ok(Rendered { path, body })
    }

    /// Read a 2xx answer, prove it, add it to `t`, and give what the
    /// component may see. Any other status is shown by `show` alone and
    /// takes nothing. A row sent before takes nothing again (H18).
    pub fn take(
        &self,
        reach: &Reach,
        v: &Values,
        t: &mut Taken,
        now: i64,
        status: u16,
        body: &[u8],
    ) -> Result<Vec<u8>, Unproved> {
        let _ = reach;
        let answer = json::read(body).ok_or(Unproved::Shape)?;
        if !no_name_twice(&answer) {
            return Err(Unproved::Shape);
        }
        let entries = match &answer {
            Word::Object(entries) => entries,
            _ => return Err(Unproved::Shape),
        };
        if t.sent(self) {
            return Err(Unproved::Shape);
        }
        let shown = |answer: &Word| self.shown(answer, body);
        if !(200..=299).contains(&status) {
            return Ok(shown(&answer));
        }
        let Some(answer_def) = &self.answer else {
            // A row with nothing to take shows its answer whole.
            return Ok(shown(&answer));
        };
        for (member, want) in &answer_def.equal {
            match entries.iter().find(|(k, _)| k == member) {
                Some((_, Word::Text(have))) if have == want => {}
                _ => return Err(Unproved::Shape),
            }
        }
        let mut got: Vec<(String, Val)> = Vec::new();
        for (word, path) in &answer_def.take {
            let value = walk(entries, path)?;
            let val = self.prove(word, value, v, t, now)?;
            got.push((word.clone(), val));
        }
        for (word, val) in got {
            t.set(&word, val);
        }
        Ok(shown(&answer))
    }

    /// The bytes the component may see: for a row that takes a secret,
    /// a new object of the shown members alone, scalars of at most 200
    /// bytes and a longer one left out; another row shows its answer
    /// whole.
    fn shown(&self, answer: &Word, raw: &[u8]) -> Vec<u8> {
        let Some(show) = self.answer.as_ref().and_then(|a| a.show.as_ref()) else {
            return raw.to_vec();
        };
        let Word::Object(entries) = answer else {
            return json::write(&Word::Object(Vec::new()));
        };
        let mut members: Vec<(String, Word)> = Vec::new();
        for name in show {
            if let Some((_, value)) = entries.iter().find(|(k, _)| k == name) {
                if is_shown_scalar(value) {
                    members.push((name.clone(), value.clone()));
                }
            }
        }
        json::write(&Word::Object(members))
    }

    /// Whether the row takes a token: the row that mints.
    fn takes_token(&self) -> bool {
        self.answer
            .as_ref()
            .is_some_and(|a| a.take.contains_key("token"))
    }

    /// One variable's value for this row, from the call alone. The
    /// kind is taken at its word: a `code` is a code, a `link` an
    /// https address, a `client` a client value (3.2's defs).
    fn fill(&self, name: &str, v: &Values, t: &Taken, in_path: bool) -> Result<String, &'static str> {
        let var = self.vars.get(name).ok_or("no variable names this part")?;
        if in_path && var.ty.strip_suffix('?').unwrap_or(&var.ty) == "scope" {
            return Err("a scope becomes the object of permissions, never a path part");
        }
        let raw = match var.source {
            super::Source::Instance => match name {
                "repo" => v.project.clone(),
                "owner" => v
                    .project
                    .split_once('/')
                    .filter(|(o, n)| !o.is_empty() && !n.is_empty())
                    .map(|(o, _)| o.to_string())
                    .ok_or("the call names no project of owner and name")?,
                "name" => v
                    .project
                    .split_once('/')
                    .filter(|(o, n)| !o.is_empty() && !n.is_empty())
                    .map(|(_, n)| n.to_string())
                    .ok_or("the call names no project of owner and name")?,
                _ => return Err("no instance word but the owner and the name"),
            },
            super::Source::Argument => match name {
                "code" => v
                    .code
                    .as_ref()
                    .map(|c| c.expose().to_string())
                    .ok_or("the call gave no code")?,
                "back" => v.back.clone().ok_or("the call gave no callback")?,
                "name" => v.name.clone().ok_or("the call gave no name")?,
                _ => {
                    if var.ty == "scope" {
                        return Err("a scope becomes the object of permissions, never a string");
                    }
                    return Err("the call gave no argument for this part");
                }
            },
            super::Source::Taken => match t.text(name) {
                Some(x) => x.to_string(),
                None => match t.number(name) {
                    Some(n) => n.to_string(),
                    None => return Err("the call has taken no value for this part"),
                },
            },
            super::Source::Holder => match v.client.as_ref() {
                None => return Err("the holder gave no client, and the row is not sent"),
                Some(c) if matches!(name, "client-id" | "client_id") => c.id.clone(),
                Some(c) if matches!(name, "client-secret" | "client_secret") => {
                    c.secret.expose().to_string()
                }
                Some(_) => return Err("the holder gives the client alone"),
            },
            super::Source::Intent | super::Source::Adapter => {
                return Err("the host fills no intent and no adapter's word here");
            }
        };
        let ty = var.ty.strip_suffix('?').unwrap_or(&var.ty);
        let takes = match ty {
            "code" => is_code(&raw),
            "link" => is_link(&raw),
            "client" => is_client_value(&raw),
            "word" => super::is_word(&raw),
            _ => true,
        };
        if !takes {
            return Err("a filled value is not of the kind its row declared");
        }
        Ok(match &var.after {
            Some(a) => format!("{raw}{a}"),
            None => raw,
        })
    }

    /// Fill the body template: text that is one whole `{word}` becomes
    /// that variable's value, and one of kind `scope` the object of the
    /// scope's permissions; every other value goes as it came.
    fn fill_body(
        &self,
        shape: &super::Shape,
        v: &Values,
        t: &Taken,
    ) -> Result<Word, &'static str> {
        use super::Shape;
        match shape {
            Shape::Bool(b) => {
                if !b {
                    return Err("a body the host fills holds no untruth");
                }
                Ok(Word::Bool)
            }
            Shape::Number(n) => Ok(Word::Number(if *n > 0 {
                Number::Pos(*n)
            } else {
                Number::Other
            })),
            Shape::Text(t_) => {
                if t_.starts_with('{') && t_.ends_with('}') && t_.len() > 2 {
                    let name = &t_[1..t_.len() - 1];
                    let is_var = self.vars.contains_key(name);
                    if !is_var && !super::is_scope(t_) {
                        return Err("a body holds a brace it does not close");
                    }
                    // A variable of kind `scope`, or a marker the row
                    // declares no variable for, becomes the object of
                    // the asked scope's permissions (3.2's def).
                    let is_scope = if is_var {
                        self.vars[name].ty == "scope"
                    } else {
                        super::is_scope(t_)
                    };
                    if is_scope {
                        return self.scope_object(v, t);
                    }
                    return Ok(Word::Text(self.fill(name, v, t, false)?));
                }
                Ok(Word::Text(t_.clone()))
            }
            Shape::List(list) => {
                let mut out = Vec::with_capacity(list.len());
                for x in list {
                    out.push(self.fill_body(x, v, t)?);
                }
                Ok(Word::Array(out))
            }
            Shape::Map(map) => {
                let mut out = Vec::with_capacity(map.len());
                for (k, x) in map {
                    out.push((k.clone(), self.fill_body(x, v, t)?));
                }
                Ok(Word::Object(out))
            }
        }
    }

    /// The object of the asked scope's permissions: for `full` alone
    /// fitted to the grant this call read, for every other scope whole.
    fn scope_object(&self, v: &Values, t: &Taken) -> Result<Word, &'static str> {
        let grants = self.grants.as_ref().ok_or("a mint is unsupported without grants")?;
        let app = self.app.as_ref().ok_or("a mint is unsupported without the app")?;
        let word = scope_word(v.scope.ok_or("no scope was asked")?)
            .ok_or("this copy has no word for the scope")?;
        let perms = grants
            .get(word)
            .ok_or("the scope has no row here, and is refused")?;
        let sent: Vec<(String, String)> = if word == "full" {
            let granted = t
                .map("granted")
                .ok_or("the grant of this call was never read")?;
            let mut sent = Vec::new();
            for (name, level) in perms {
                let asked = match level_rank(&app.levels, level) {
                    Some(r) => r,
                    None => return Err("full names no level of the app"),
                };
                // The lower of full's level and the level in granted;
                // a name not granted is left out.
                if let Some(g) = granted.get(name).and_then(|g| level_rank(&app.levels, g)) {
                    sent.push((name.clone(), app.levels[asked.min(g)].clone()));
                }
            }
            sent
        } else {
            perms.clone().into_iter().collect()
        };
        // A name of needs below its level: the token row is not sent.
        if let Some(needs) = &self.needs {
            for (name, level) in needs {
                let want = match level_rank(&app.levels, level) {
                    Some(r) => r,
                    None => return Err("needs names no level of the app"),
                };
                let below = !sent
                    .iter()
                    .any(|(n, l)| n == name && level_rank(&app.levels, l).is_some_and(|r| r >= want));
                if below {
                    return Err("a write that needs holds is not granted");
                }
            }
        }
        Ok(Word::Object(
            sent.into_iter()
                .map(|(n, l)| (n, Word::Text(l)))
                .collect(),
        ))
    }

    /// The permissions list a token is proved against: the one that
    /// was **sent**, which for `full` is the fit of the grant and for
    /// every other scope the whole table. None when there is none: the
    /// row should never have been sent.
    fn sent_perms(&self, v: &Values, t: &Taken) -> Option<Vec<(String, String)>> {
        let grants = self.grants.as_ref()?;
        let word = scope_word(v.scope?)?;
        let perms = grants.get(word)?;
        if word != "full" {
            return Some(perms.clone().into_iter().collect());
        }
        let app = self.app.as_ref()?;
        let granted = t.map("granted")?;
        let mut sent = Vec::new();
        for (name, level) in perms {
            let asked = level_rank(&app.levels, level)?;
            if let Some(g) = granted.get(name).and_then(|g| level_rank(&app.levels, g)) {
                sent.push((name.clone(), app.levels[asked.min(g)].clone()));
            }
        }
        Some(sent)
    }

    /// Prove one taken word and give its value, or why the answer is
    /// no answer. The words of the proofs are this module's alone.
    fn prove(
        &self,
        word: &str,
        value: &Word,
        v: &Values,
        t: &Taken,
        now: i64,
    ) -> Result<Val, Unproved> {
        match word {
            "token" => match value {
                Word::Text(text) if is_token(text) => Ok(Val::Secret(Secret::new(text.clone()))),
                Word::Text(_) => Err(Unproved::Secret),
                _ => Err(Unproved::Shape),
            },
            "key" => match value {
                Word::Text(text) if is_key(text) => Ok(Val::Secret(Secret::new(text.clone()))),
                Word::Text(_) => Err(Unproved::Secret),
                _ => Err(Unproved::Shape),
            },
            "client-secret" => match value {
                Word::Text(text) if is_client_value(text) => {
                    Ok(Val::Secret(Secret::new(text.clone())))
                }
                Word::Text(_) => Err(Unproved::Secret),
                _ => Err(Unproved::Shape),
            },
            "client-id" => match value {
                Word::Text(text) if is_client_value(text) => Ok(Val::Text(text.clone())),
                _ => Err(Unproved::Shape),
            },
            "until" => match value {
                // Of the calendar form, and between now and a day ahead.
                Word::Text(text) => match expiry(text) {
                    Some(secs) if secs > now && secs <= now + 86_400 => {
                        Ok(Val::Text(text.clone()))
                    }
                    Some(_) => Err(Unproved::Expired),
                    None => Err(Unproved::Shape),
                },
                _ => Err(Unproved::Shape),
            },
            "lasts" => match value {
                Word::Number(Number::Pos(n)) if *n > 0 && *n <= 86_400 => Ok(Val::Number(*n)),
                Word::Number(Number::Pos(n)) if *n > 86_400 => Err(Unproved::Expired),
                _ => Err(Unproved::Shape),
            },
            "project" => match value {
                Word::Text(text) if text.eq_ignore_ascii_case(&v.project) => {
                    Ok(Val::Text(text.clone()))
                }
                Word::Text(_) => Err(Unproved::Project),
                _ => Err(Unproved::Shape),
            },
            "project-id" => match value {
                Word::Number(Number::Pos(id)) => Ok(Val::Number(*id)),
                _ => Err(Unproved::Shape),
            },
            "grant" | "account-id" => match value {
                Word::Number(Number::Pos(n)) => Ok(Val::Number(*n)),
                _ => Err(Unproved::Shape),
            },
            "permissions" => {
                let perms = object_of_text(value)?;
                let app = self.app.as_ref().ok_or(Unproved::Shape)?;
                let sent = self.sent_perms(v, t).ok_or(Unproved::Shape)?;
                // Every permission is one that was asked at its level
                // or lower, or one of beside exactly. The list it is
                // proved against is the one that was sent.
                for (name, level) in &perms {
                    let asked = level_rank(&app.levels, level).ok_or(Unproved::Wider)?;
                    match sent.iter().find(|(n, _)| n == name) {
                        Some((_, sent_level)) => {
                            let top = level_rank(&app.levels, sent_level).ok_or(Unproved::Wider)?;
                            if asked > top {
                                return Err(Unproved::Wider);
                            }
                        }
                        None if app.beside.get(name).map(String::as_str) == Some(level.as_str()) => {}
                        None => return Err(Unproved::Wider),
                    }
                }
                Ok(Val::Map(perms))
            }
            "granted" => {
                let granted = object_of_text(value)?;
                if granted.len() > GRANTED_MAX {
                    return Err(Unproved::Shape);
                }
                let levels = self
                    .app
                    .as_ref()
                    .map(|a| a.levels.as_slice())
                    .unwrap_or_default();
                // A level that is not a word of levels counts as not
                // granted: it is left out, and names alone remain.
                let kept: BTreeMap<String, String> = granted
                    .iter()
                    .filter(|(_, level)| level_rank(levels, level).is_some())
                    .map(|(n, l)| (n.clone(), l.clone()))
                    .collect();
                Ok(Val::Map(kept))
            }
            _ => match value {
                Word::Text(text) => Ok(Val::Text(text.clone())),
                Word::Number(Number::Pos(n)) => Ok(Val::Number(*n)),
                _ => Err(Unproved::Shape),
            },
        }
    }
}

/// Walk a take path through an answer: a word into an object, `0` into
/// the only element of a list of one. The reader has already refused a
/// name that came twice, so a member found is found once.
fn walk<'a>(entries: &'a [(String, Word)], path: &[Member]) -> Result<&'a Word, Unproved> {
    let mut current: Option<&'a Word> = None;
    for step in path {
        match (step, current) {
            (Member::Word(w), None) => {
                let (_, value) = entries.iter().find(|(k, _)| k == w).ok_or(Unproved::Shape)?;
                current = Some(value);
            }
            (Member::Word(w), Some(Word::Object(members))) => {
                let (_, value) = members.iter().find(|(k, _)| k == w).ok_or(Unproved::Shape)?;
                current = Some(value);
            }
            (Member::Zero(0), Some(Word::Array(list))) if list.len() == 1 => {
                current = Some(&list[0]);
            }
            _ => return Err(Unproved::Shape),
        }
    }
    current.ok_or(Unproved::Shape)
}

/// An object of names to text, or Shape: the shape `granted` and
/// `permissions` must have.
fn object_of_text(value: &Word) -> Result<BTreeMap<String, String>, Unproved> {
    match value {
        Word::Object(entries) => {
            let mut out = BTreeMap::new();
            for (k, v) in entries {
                match v {
                    Word::Text(t) => {
                        out.insert(k.clone(), t.clone());
                    }
                    _ => return Err(Unproved::Shape),
                }
            }
            Ok(out)
        }
        _ => Err(Unproved::Shape),
    }
}

/// Whether every object of the answer names each member once. The
/// strict reader keeps duplicate keys in order rather than dropping
/// one, so the edge is what refuses an answer with a name twice: the
/// second reading of a word could disagree with the first, and a
/// secret is never proved against an answer that says it twice.
fn no_name_twice(word: &Word) -> bool {
    match word {
        Word::Object(entries) => {
            for (i, (name, value)) in entries.iter().enumerate() {
                if entries[..i].iter().any(|(other, _)| other == name) {
                    return false;
                }
                if !no_name_twice(value) {
                    return false;
                }
            }
            true
        }
        Word::Array(list) => list.iter().all(no_name_twice),
        _ => true,
    }
}

/// Whether a value is a shown scalar: text of 200 bytes at most, a
/// number, a truth. An object or a list is no scalar and is left out.
fn is_shown_scalar(value: &Word) -> bool {
    match value {
        Word::Text(t) => t.len() <= SHOWN_MAX,
        Word::Number(_) | Word::Bool => true,
        _ => false,
    }
}

/// Whether a rendered body names a repository: some text of it is not
/// empty. The mint is never sent on an empty body.
fn names_a_repository(word: &Word) -> bool {
    match word {
        Word::Text(t) => !t.is_empty(),
        Word::Array(list) => list.iter().any(names_a_repository),
        Word::Object(entries) => entries.iter().any(|(_, v)| names_a_repository(v)),
        _ => false,
    }
}
