//! Plugins, shipped and lifted (docs/specs/2026-11-21-plugins.md):
//! programs from pinned git repositories. Here are the grammar of their
//! settings and the capabilities, which the settings' rules, the manifest's
//! reader and `tehas plugin` share, and the parts that are rules: what a
//! gate makes of a view, the words of a run, the fetch's commands, the state
//! it leaves and the words of a review. Nothing here reaches the network
//! on its own: the core's answers to a run's channel (`channel`,
//! `gitcall`, `modelcall`) read the clone with fixed git commands, through
//! `exec`, and ask the model only through the curl their caller hands in.

pub mod cache;
pub mod channel;
pub mod day;
#[cfg(feature = "mask")]
pub mod dist;
pub mod door;
pub mod draft;
pub mod enablement;
pub mod exec;
pub mod fetch;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod gate;
pub mod gitcall;
pub mod grant;
pub mod hosts;
pub mod kit;
pub mod manifest;
pub mod modelcall;
pub mod narrow;
pub mod needs;
#[cfg(feature = "mask")]
pub mod page;
pub mod params;
pub mod requires;
pub mod review;
pub mod run;
#[cfg(test)]
mod schema;
pub mod skill;
pub mod state;
pub mod supervise;
pub mod unit;
pub mod verdict;
pub mod vetted;

use std::sync::OnceLock;
use tehas_ports::events::{Name, When};

/// The most characters a text copied into a refusal prints as between its
/// quotes, its escapes and the mark of a cut counted. It is one bound for
/// every reader, so a reason that copies a text twice still fits.
const SHOWN_MAX: usize = 48;

/// Text from a file or a caller as a refusal shows it: as it is only when
/// it passed a grammar check (`plain`), as a well formed key, name, word,
/// id, ask or dist path, and is at most [`SHOWN_MAX`] characters; else
/// quoted as [`cut`] prints its start, so a broken or hostile value cannot
/// shape the reason. The manifest, a skill's frontmatter, the vetted list
/// and its defaults, the vouched set, the annex package, dist vetting and
/// a review's changes show the text they copy so, a parser's or serde's
/// message among it. The plugin commands of tehas-ops hold a copy of the
/// rule.
fn shown(text: &str, plain: bool) -> String {
    if plain && text.chars().count() <= SHOWN_MAX {
        return text.to_string();
    }
    quoted(text, Keep::Head)
}

/// A JSON value, given as its text, as a refusal shows it: a string
/// quoted, cut and escaped, anything else as JSON, quoted and cut too when
/// it is long or does not print.
fn json_shown(json: String) -> String {
    use serde_json::Value;
    match serde_json::from_str::<Value>(&json) {
        Ok(Value::String(s)) => shown(&s, false),
        Ok(Value::Number(_) | Value::Bool(_) | Value::Null) => shown(&json, true),
        _ => shown(&json, false),
    }
}

/// The shape of an ask, which a refusal shows bare whether or not it is a
/// grant: a word of `a-z`, `0-9` and `-`, then after a colon `a-z`, `0-9`
/// and `._-:@,=/`.
fn is_ask_shape(s: &str) -> bool {
    let (front, value) = s.split_once(':').unwrap_or((s, ""));
    !front.is_empty()
        && front
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-:@,=/".contains(&b))
}

/// A key of a file's shape: an ASCII letter, then ASCII letters, digits,
/// `_` and `-`. A refusal shows such a key bare, known or not.
fn is_key(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `text` quoted, as [`cut`] prints the part `keep` names.
fn quoted(text: &str, keep: Keep) -> String {
    format!("\"{}\"", cut(text, keep))
}

/// The part of a text a cut keeps.
#[derive(Clone, Copy)]
enum Keep {
    /// The start, as [`shown`] keeps it: a path of a package index too.
    Head,
    /// The end, where the key or the entry at fault is in a path.
    Tail,
    /// From a little before the byte offset given, where a fault lies:
    /// at most [`LEAD_MAX`] printed characters, so the fault and the text
    /// after it always show. A text that fits whole shows whole.
    Near(usize),
}

/// The most characters [`Keep::Near`] prints before the fault: a third of
/// the room, counted as printed, escapes and all.
const LEAD_MAX: usize = SHOWN_MAX / 3;

/// `text` as it prints between quotes: every character that does not print
/// escaped, cut to the part `keep` names so that at most [`SHOWN_MAX`]
/// characters print, a `…` standing for each end cut away. The annex walk
/// of the update holds a copy of this rule for the head and the tail.
fn cut(text: &str, keep: Keep) -> String {
    match keep {
        Keep::Head => {
            let (pieces, over) = fit(text.chars(), SHOWN_MAX);
            pieces.concat() + if over { "…" } else { "" }
        }
        Keep::Tail => {
            let (mut pieces, over) = fit(text.chars().rev(), SHOWN_MAX);
            pieces.reverse();
            String::from(if over { "…" } else { "" }) + &pieces.concat()
        }
        Keep::Near(at) => {
            if !fit(text.chars(), SHOWN_MAX).1 {
                return cut(text, Keep::Head);
            }
            let mut from = at;
            let mut lead = 0;
            for (i, c) in text[..at].char_indices().rev() {
                lead += printed(c).chars().count();
                if lead > LEAD_MAX {
                    break;
                }
                from = i;
            }
            if from == 0 {
                return cut(text, Keep::Head);
            }
            let (pieces, over) = fit(text[from..].chars(), SHOWN_MAX - 1);
            format!("…{}{}", pieces.concat(), if over { "…" } else { "" })
        }
    }
}

/// The printed form of each of `chars` while they fit in `room`, and
/// whether any is left out; when one is, they fit in `room - 1`, which
/// leaves a place for the mark.
fn fit(chars: impl Iterator<Item = char>, room: usize) -> (Vec<String>, bool) {
    let mut pieces = Vec::new();
    let mut n = 0;
    for c in chars {
        let p = printed(c);
        n += p.chars().count();
        pieces.push(p);
        if n > room {
            while n >= room {
                n -= pieces.pop().map_or(0, |p| p.chars().count());
            }
            return (pieces, true);
        }
    }
    (pieces, false)
}

/// One character as a refusal prints it: escaped when it does not print
/// (controls, C1 controls, line and paragraph separators, format
/// characters such as bidi overrides, a combining mark, and what [`blank`]
/// names), else as it is.
fn printed(c: char) -> String {
    if !c.is_ascii() && (crate::text::hidden(c) || blank(c)) {
        c.escape_unicode().to_string()
    } else {
        c.escape_debug().to_string()
    }
}

/// A character std may take for printable that prints blank: a space
/// other than U+0020, the zero width space and joiners, the Hangul
/// fillers, the Mongolian vowel separator and the braille blank.
fn blank(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '\u{200b}'
                ..='\u{200d}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{3164}'
                    | '\u{ffa0}'
                    | '\u{180e}'
                    | '\u{2800}'
        )
}

/// Why `reason` breaks the rule of a copied text, or None when it keeps
/// it: a character that does not print shows only escaped, a quoted text
/// holds at most [`SHOWN_MAX`] characters, one ends with the mark of a
/// cut, and no run of the words outside the quotes is longer than that.
#[cfg(test)]
fn unruly(reason: &str) -> Option<String> {
    if let Some(c) = reason
        .chars()
        .find(|&c| c != ' ' && !c.is_ascii_graphic() && printed(c) != c.to_string())
    {
        return Some(format!("{c:?} prints raw: {reason:?}"));
    }
    let (mut quoted, mut outside) = (Vec::new(), String::new());
    let mut chars = reason.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            outside.push(c);
            continue;
        }
        let mut inner = String::new();
        loop {
            match chars.next() {
                None => return Some(format!("a quote is left open: {reason:?}")),
                Some('"') => break,
                Some('\\') => {
                    inner.push('\\');
                    inner.extend(chars.next());
                }
                Some(d) => inner.push(d),
            }
        }
        outside.push(' ');
        quoted.push(inner);
    }
    if quoted.iter().any(|q| q.chars().count() > SHOWN_MAX) {
        return Some(format!("a quoted text over the cut: {reason:?}"));
    }
    if !quoted.iter().any(|q| q.ends_with('…')) {
        return Some(format!("no mark of a cut: {reason:?}"));
    }
    if outside.split(' ').any(|w| w.chars().count() > SHOWN_MAX) {
        return Some(format!("a bare run over the cut: {reason:?}"));
    }
    None
}

/// The front of the grants settings, one per plugin:
/// `TEHAS_PLUGIN_GRANTS_<NAME>`, the name in upper case.
pub const GRANTS: &str = "TEHAS_PLUGIN_GRANTS_";
/// The default of TEHAS_PLUGINS_MAX: how many plugins a factory may have.
pub const MAX_DEFAULT: usize = 42;
/// The longest plugin name.
pub const NAME_MAX: usize = 12;
/// The longest action id.
pub const ACTION_MAX: usize = 16;
/// The files of the GitHub App's client beside its key in ~/.config/tehas,
/// mode 600: `tehas setup` writes them, the gate's sign-in reads them.
pub const CLIENT_ID_FILE: &str = "adapter-app.client-id";
pub const CLIENT_SECRET_FILE: &str = "adapter-app.client-secret";

/// The words tehas-industry refuses as a part of a variable's name, since it
/// takes such a variable for a secret when it pushes an instance. A plugin's
/// name is one part of its grants setting's name.
pub const SECRET_WORDS: [&str; 12] = [
    "key",
    "keys",
    "token",
    "tokens",
    "secret",
    "secrets",
    "private",
    "privates",
    "password",
    "passwords",
    "passwd",
    "passwds",
];

/// Why a grant or an ask of a later tehas is refused.
const V2: &str = "is reserved for plugins v2";

/// One entry of TEHAS_PLUGINS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub name: String,
    pub url: String,
    pub commit: String,
}

/// A plugin's name: `a-z` and `0-9`, a letter first, 1 to 12 characters.
pub fn is_name(s: &str) -> bool {
    (1..=NAME_MAX).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// An action's, a skill's or a tool's id: `a-z` and `-`, 1 to 16 characters.
pub fn is_action_id(s: &str) -> bool {
    (1..=ACTION_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

/// The grants setting of the plugin `name`.
pub fn grants_setting(name: &str) -> String {
    format!("{GRANTS}{}", name.to_ascii_uppercase())
}

/// An https address of a repository: a host, then a path of the ordinary
/// characters of a URL. No user, password, query or fragment.
fn is_url(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (name, port) = host.split_once(':').unwrap_or((host, ""));
    let host_ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && port.bytes().all(|b| b.is_ascii_digit())
        && (port.is_empty() == !host.contains(':'));
    host_ok
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._~/-".contains(&b))
}

/// TEHAS_PLUGINS: `<name>=<url>@<commit>` entries one space apart, at most
/// [`MAX_DEFAULT`] of them, which is what [`pins_of`] holds the bound to when
/// no setting gives one. The empty value is no plugin. Err is why, as the
/// load says it.
pub fn pins(value: &str) -> Result<Vec<Pin>, String> {
    pins_of(value, MAX_DEFAULT)
}

/// [`pins`] with the bound the instance names on TEHAS_PLUGINS_MAX. The two
/// bounds hold: at the bound the value loads, one over it refuses with the
/// bound in the reason.
pub fn pins_of(value: &str, max: usize) -> Result<Vec<Pin>, String> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let mut pins: Vec<Pin> = Vec::new();
    for entry in value.split(' ') {
        let shape = entry
            .split_once('=')
            .and_then(|(name, rest)| rest.rsplit_once('@').map(|(u, c)| (name, u, c)));
        let Some((name, url, commit)) = shape else {
            return Err(
                "expected <name>=<url>@<commit> entries separated by single spaces".to_string(),
            );
        };
        if !is_name(name) {
            return Err(format!(
                "{name:?} is no plugin name: 1 to 12 characters of a-z and 0-9, a letter first"
            ));
        }
        if SECRET_WORDS.contains(&name) {
            return Err(format!(
                "{name} is a word tehas-industry takes for a secret in a setting's name, so it would refuse TEHAS_PLUGIN_GRANTS_{}: choose another name",
                name.to_ascii_uppercase()
            ));
        }
        if !is_url(url) {
            return Err(format!(
                "{name}: expected an https:// address with no user, password, query or fragment"
            ));
        }
        if !crate::grammar::commit_id(commit) {
            return Err(format!(
                "{name}: expected the whole commit, 40 lower-case hex digits"
            ));
        }
        if pins.iter().any(|p| p.name == name) {
            return Err(format!("{name} is named twice"));
        }
        pins.push(Pin {
            name: name.to_string(),
            url: url.to_string(),
            commit: commit.to_string(),
        });
    }
    if pins.len() > max {
        return Err(format!("at most {max} plugins"));
    }
    Ok(pins)
}

/// TEHAS_PLUGINS_OFF: the plugins the host keeps, names one space apart,
/// held to the same name grammar as [`pins`]. A disabled plugin is listed
/// and not served; the state of it is [`state`](state) and
/// [`enablement`](enablement). The empty value disables nothing, and no name
/// may stand twice.
pub fn off_list(value: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    if value.is_empty() {
        return Ok(names);
    }
    for name in value.split(' ') {
        if !is_name(name) {
            return Err(format!(
                "{name:?} is no plugin name: 1 to 12 characters of a-z and 0-9, a letter first"
            ));
        }
        if names.iter().any(|n| n == name) {
            return Err(format!("{name} is named twice"));
        }
        names.push(name.to_string());
    }
    Ok(names)
}

/// A capability, as a grant or an ask names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cap {
    View,
    Product,
    Model,
    Action(String),
    /// A hook on an event, `hook:<when>:<event>`. 2.0 takes one,
    /// [`Cap::HOOK`].
    Hook {
        when: When,
        name: Name,
    },
    /// A skill's text in the chats, read from the pinned commit.
    Skill(String),
    /// Another plugin this one needs, and its skills (the v3 part).
    Needs(String),
    /// Image parts in the run's model requests (the v3 part).
    ModelImages,
    /// A tool the chats may call, a run of its own each call.
    Tool(String),
    /// One view of `views`, by its id (the v2 menu part).
    ViewOf(String),
    /// Its views in the plugins menu (the v2 menu part).
    Menu,
}

impl Cap {
    /// The one hook 2.0 takes, `hook:after:change.offered`: after a cycle
    /// offered a change.
    pub const HOOK: Cap = Cap::Hook {
        when: When::After,
        name: Name::ChangeOffered,
    };

    /// The word of an ask: `model` without its tokens.
    pub fn ask(&self) -> String {
        match self {
            Cap::View => "view".to_string(),
            Cap::Product => "product".to_string(),
            Cap::Model => "model".to_string(),
            Cap::Action(id) => format!("action:{id}"),
            Cap::Hook { when, name } => format!("hook:{}", point(*when, *name)),
            Cap::Skill(id) => format!("skill:{id}"),
            Cap::Needs(name) => format!("needs:{name}"),
            Cap::ViewOf(id) => format!("view:{id}"),
            Cap::Menu => "menu".to_string(),
            Cap::ModelImages => "model:images".to_string(),
            Cap::Tool(id) => format!("tool:{id}"),
        }
    }

    /// Whether the capability needs a run, and so an image. A skill is text
    /// tehas reads from the commit, and a need is a relation between plugins.
    pub fn needs_run(&self) -> bool {
        !matches!(self, Cap::Skill(_) | Cap::Needs(_))
    }
}

/// The word of a side of an event, as a hook's grant and `at` write it.
pub fn side(when: When) -> &'static str {
    match when {
        When::After => "after",
        When::Before => "before",
    }
}

/// A hook's point, as a manifest's `at` names it: `after:change.offered`.
pub fn point(when: When, name: Name) -> String {
    format!("{}:{}", side(when), name.as_str())
}

/// The 1.x word of the one hook, refused with no alias.
const OLD_HOOK: &str = "hook:after:work";

/// The merge: a gate whose only policy in 2.x is a person. A later release
/// may open it behind an explicit owner setting.
const MERGE: &str = "merge";

/// Whether a word is a capability of a later tehas. `answer:<kind>` comes in
/// 2.1: one plugin per kind, and a person's answer wins. `phase:<id>` is the
/// other held grant family of vetted `held`: its policy is pass or hold, and
/// it is no word of a manifest.
fn reserved(word: &str) -> bool {
    ["gate:", "net:", "hook:", "answer:", "phase:"]
        .iter()
        .any(|front| word.starts_with(front))
        || matches!(word, "factory-read" | "factory-sessions" | MERGE)
}

/// The capability of one word. `granted` is whether it is a grant, which
/// names the model's tokens, or an ask, which does not. Ok holds the tokens
/// of a model grant.
fn cap(word: &str, granted: bool) -> Result<(Cap, Option<u64>), String> {
    let plain = match word {
        "view" => Some(Cap::View),
        "menu" => Some(Cap::Menu),
        "product" => Some(Cap::Product),
        w if w == Cap::HOOK.ask() => Some(Cap::HOOK),
        _ => None,
    };
    if let Some(cap) = plain {
        return Ok((cap, None));
    }
    if word == "model" {
        return if granted {
            Err("model is granted with its tokens a run, as model:<tokens>".to_string())
        } else {
            Ok((Cap::Model, None))
        };
    }
    if word == "model:images" {
        return Ok((Cap::ModelImages, None));
    }
    if let Some(tokens) = word.strip_prefix("model:") {
        if !granted {
            return Err(format!(
                "{word}: a manifest asks for model; the tokens are the grant's"
            ));
        }
        let n = tokens
            .parse::<u64>()
            .ok()
            .filter(|_| crate::settings::rules::is_count(tokens) && tokens != "0");
        return match n {
            Some(n) => Ok((Cap::Model, Some(n))),
            None => Err(format!(
                "{word}: the tokens are a whole number from 1 to 999999999"
            )),
        };
    }
    if let Some(id) = word.strip_prefix("action:") {
        return if is_action_id(id) {
            Ok((Cap::Action(id.to_string()), None))
        } else {
            Err(format!(
                "{word}: an action's id is 1 to 16 characters of a-z and -"
            ))
        };
    }
    if let Some(id) = word.strip_prefix("view:") {
        return if is_action_id(id) {
            Ok((Cap::ViewOf(id.to_string()), None))
        } else {
            Err(format!(
                "{word}: a view's id is 1 to 16 characters of a-z and -"
            ))
        };
    }
    if let Some(id) = word.strip_prefix("skill:") {
        return if is_action_id(id) {
            Ok((Cap::Skill(id.to_string()), None))
        } else {
            Err(format!(
                "{word}: a skill's id is 1 to 16 characters of a-z and -"
            ))
        };
    }
    if let Some(id) = word.strip_prefix("tool:") {
        return if is_action_id(id) {
            Ok((Cap::Tool(id.to_string()), None))
        } else {
            Err(format!(
                "{word}: a tool's id is 1 to 16 characters of a-z and -"
            ))
        };
    }
    if let Some(name) = word.strip_prefix("needs:") {
        return if is_name(name) {
            Ok((Cap::Needs(name.to_string()), None))
        } else {
            Err(format!(
                "{word}: a plugin's name is 1 to 12 characters of a-z and 0-9, a letter first"
            ))
        };
    }
    if word == OLD_HOOK {
        return Err(format!("{word}: the word is now {}", Cap::HOOK.ask()));
    }
    if word == MERGE {
        return Err(format!(
            "{word} is reserved: the merge is a person's, and no plugin is granted it in this release"
        ));
    }
    let shown = shown(word, is_ask_shape(word));
    if reserved(word) {
        return Err(format!("{shown} {V2}"));
    }
    Err(format!("{shown} is no capability of plugins v1"))
}

/// The capability an ask names, or why the word is refused.
pub fn ask(word: &str) -> Result<Cap, String> {
    cap(word, false).map(|(cap, _)| cap)
}

/// The capability an ask of a 2.2 manifest names. Its model ask carries the
/// token budget of a run (`model:<tokens>`, standard §5 `:220`), where the
/// 1.x parser knows the tokens only on a grant: the ask names the budget,
/// the grant gives it. Every other word, `model:images` among them, keeps
/// the meaning the 1.x parser gives it.
pub fn ask_v2(word: &str) -> Result<Cap, String> {
    if let Some(tokens) = word.strip_prefix("model:") {
        if !tokens.is_empty() && tokens.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(Cap::Model);
        }
    }
    ask(word)
}

/// A grants line: the commit it is for and what it grants there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grants {
    pub commit: String,
    pub caps: Vec<Cap>,
    /// The tokens a run of `model:<tokens>`.
    pub tokens: Option<u64>,
    /// The words as the line gave them.
    pub words: Vec<String>,
}

/// `TEHAS_PLUGIN_GRANTS_<NAME>`: the commit, then the grants, one space
/// apart. Err is why, as the load says it.
pub fn grants(value: &str) -> Result<Grants, String> {
    let mut words = value.split(' ');
    let commit = words.next().unwrap_or_default();
    if !crate::grammar::commit_id(commit) {
        return Err(
            "expected the plugin's whole commit, 40 lower-case hex digits, then its grants separated by single spaces"
                .to_string(),
        );
    }
    let mut out = Grants {
        commit: commit.to_string(),
        caps: Vec::new(),
        tokens: None,
        words: Vec::new(),
    };
    for word in words {
        if word.is_empty() {
            return Err("expected grants separated by single spaces".to_string());
        }
        let (cap, tokens) = cap(word, true)?;
        if out.caps.contains(&cap) {
            return Err(format!("{} is granted twice", cap.ask()));
        }
        out.caps.push(cap);
        out.tokens = out.tokens.or(tokens);
        out.words.push(word.to_string());
    }
    Ok(out)
}

/// What a manifest's asks come to against a plugin's grants and its pin.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Compared {
    /// The grants are for a commit other than the pin's, so they grant
    /// nothing.
    pub other_commit: bool,
    /// Asks of v1 that are not granted.
    pub missing: Vec<String>,
    /// Asks of a later tehas, each with why.
    pub reserved: Vec<String>,
    /// Asks that are no capability at all, each with why.
    pub unknown: Vec<String>,
    /// Grants the manifest does not ask for, which give nothing.
    pub unasked: Vec<String>,
}

impl Compared {
    /// Whether the plugin may run: every ask granted, nothing reserved.
    pub fn granted(&self) -> bool {
        !self.other_commit
            && self.missing.is_empty()
            && self.reserved.is_empty()
            && self.unknown.is_empty()
    }

    /// Each reason the plugin is refused, in the words `tehas plugin` says.
    pub fn refusals(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.other_commit {
            out.push("the grants are for another commit".to_string());
        }
        out.extend(self.reserved.iter().cloned());
        out.extend(self.unknown.iter().cloned());
        out.extend(
            self.missing
                .iter()
                .map(|a| format!("{a} is asked and not granted")),
        );
        out
    }
}

/// The asks of a manifest, as words, against a plugin's grants (None: no
/// grants line) at the commit `pin`.
pub fn compare(asks: &[String], grants: Option<&Grants>, pin: &str) -> Compared {
    let mut out = Compared::default();
    let given: &[Cap] = match grants {
        Some(g) if g.commit == pin => &g.caps,
        Some(_) => {
            out.other_commit = true;
            &[]
        }
        None => &[],
    };
    let mut asked = Vec::new();
    for word in asks {
        match ask_v2(word) {
            Ok(cap) => {
                if !given.contains(&cap) {
                    out.missing.push(cap.ask());
                }
                asked.push(cap);
            }
            Err(why) if reserved(word) => out.reserved.push(why),
            Err(why) => out.unknown.push(why),
        }
    }
    if let Some(g) = grants.filter(|g| g.commit == pin) {
        for (cap, word) in g.caps.iter().zip(&g.words) {
            if !asked.contains(cap) {
                out.unasked.push(word.clone());
            }
        }
    }
    out
}

/// The names of the edge the plugins of `pins` take under `domain`: each
/// view's, then the sign-in's. `one_level` is TEHAS_EDGE_ONE_LEVEL.
pub fn edge_names(pins: &[Pin], domain: &str, one_level: bool) -> Vec<String> {
    let mut names: Vec<String> = pins
        .iter()
        .map(|p| crate::settings::edge_name(&format!("plugin-{}", p.name), domain, one_level))
        .collect();
    names.push(crate::settings::edge_name("plugins", domain, one_level));
    names
}

/// A value of the App's client, the one line of its file: printable ASCII
/// with no space, up to 255 characters.
pub fn is_client_value(s: &str) -> bool {
    (1..=255).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}

/// The address of a plugin's view.
pub fn view_url(name: &str, domain: &str, one_level: bool) -> String {
    format!(
        "https://{}/",
        crate::settings::edge_name(&format!("plugin-{name}"), domain, one_level)
    )
}

/// The address GitHub sends a person back to after the plugins' sign-in, the
/// GitHub App's callback URL.
pub fn callback_url(domain: &str, one_level: bool) -> String {
    format!(
        "https://{}/_auth/callback",
        crate::settings::edge_name("plugins", domain, one_level)
    )
}

/// The first name of `names` that is there twice.
pub fn twice(names: &[String]) -> Option<&str> {
    names
        .iter()
        .enumerate()
        .find(|(i, n)| names[..*i].contains(n))
        .map(|(_, n)| n.as_str())
}

/// The release's own default entries, `api/plugins-default`, compiled
/// in: install.sh installs no api/, so a program has no copy of them
/// to read.
const DEFAULT_ENTRIES: &[u8] = include_bytes!("../../../api/plugins-default");

/// The name of the release's adapter plugin as a person knows it: the
/// `label` of the release's default entry, compiled in, so it answers
/// before any host runs. The answer is the entry's own label under the
/// reader's rule, held on first call: this file keeps no word of its
/// own and asks no host and no socket, so it is there in setup, in a
/// failure and on a page. It is a name, never a comparison: nothing
/// branches on its value. An entry with no usable label answers
/// nothing: the call is refused with the reader's reason words, since
/// the host's take and the vetting tool refuse such an entry and no
/// fallback word stands in.
pub fn adapter_label() -> &'static str {
    static LABEL: OnceLock<String> = OnceLock::new();
    LABEL
        .get_or_init(|| {
            vetted::default_adapter_label(DEFAULT_ENTRIES).unwrap_or_else(|why| panic!("{why}"))
        })
        .as_str()
}

/// The shapes of the adapters' tokens in the release's default entries,
/// held on first call. None where the entries cannot be read, which a
/// reader takes as "any text may hold one", never as "no shapes". It does
/// not panic as [`adapter_label`] does: the mask asks it, and a mask that
/// panicked once would panic on every line after.
pub(crate) fn token_shapes() -> Option<&'static [vetted::TokenShape]> {
    static SHAPES: OnceLock<Option<Vec<vetted::TokenShape>>> = OnceLock::new();
    SHAPES
        .get_or_init(|| token_shapes_of(DEFAULT_ENTRIES))
        .as_deref()
}

/// The token shapes of every adapter entry in `bytes`, whatever its state
/// or its pin: a token outlives both. None when the entries do not parse,
/// when none is an adapter's, or when an adapter's names no shapes.
pub(crate) fn token_shapes_of(bytes: &[u8]) -> Option<Vec<vetted::TokenShape>> {
    let shapes = vetted::parse_defaults(bytes)
        .ok()?
        .entries
        .into_iter()
        .filter(|d| vetted::policy_is_adapter(&d.entry.policy))
        .map(|d| d.entry.token_shapes)
        .collect::<Option<Vec<_>>>()?
        .concat();
    (!shapes.is_empty()).then_some(shapes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";
    const D: &str = "89abcdef0123456789abcdef0123456789abcdef";

    fn floorplan() -> String {
        format!("floorplan=https://github.com/tehas-app/tehas-plugin-floorplan@{C}")
    }

    #[test]
    fn the_views_and_the_callback_are_names_of_the_edge() {
        assert_eq!(
            view_url("floorplan", "example.org", false),
            "https://plugin-floorplan.example.org/"
        );
        assert_eq!(
            view_url("floorplan", "demo.example.org", true),
            "https://plugin-floorplan-demo.example.org/"
        );
        assert_eq!(
            callback_url("example.org", false),
            "https://plugins.example.org/_auth/callback"
        );
        assert_eq!(
            callback_url("demo.example.org", true),
            "https://plugins-demo.example.org/_auth/callback"
        );
    }

    #[test]
    fn a_value_of_the_client_is_one_printable_word() {
        assert!(is_client_value("Iv23li0123456789abcd"));
        assert!(is_client_value(&"f".repeat(40)));
        for bad in ["", "a b", "a\nb", "a\tb", "\u{e9}"] {
            assert!(!is_client_value(bad), "{bad:?}");
        }
        assert!(!is_client_value(&"a".repeat(256)));
    }

    #[test]
    fn a_name_is_a_letter_then_letters_and_digits_up_to_twelve() {
        for good in ["a", "floorplan", "a1", "abcdefghijkl"] {
            assert!(is_name(good), "{good}");
        }
        for bad in [
            "",
            "1a",
            "Floorplan",
            "floor-plan",
            "abcdefghijklm",
            "a_b",
            "ä",
        ] {
            assert!(!is_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_pins_are_name_url_and_whole_commit() {
        assert_eq!(pins(""), Ok(vec![]));
        let got = pins(&floorplan()).unwrap();
        assert_eq!(
            got,
            [Pin {
                name: "floorplan".into(),
                url: "https://github.com/tehas-app/tehas-plugin-floorplan".into(),
                commit: C.into(),
            }]
        );
        let two = format!("{} b=https://git.example:8443/x/y.git@{D}", floorplan());
        assert_eq!(pins(&two).unwrap().len(), 2);
    }

    #[test]
    fn a_pin_that_breaks_a_rule_is_refused_with_why() {
        let shape = "expected <name>=<url>@<commit> entries separated by single spaces";
        for bad in [
            "floorplan".to_string(),
            format!("a=https://h.example/x {C}"),
            format!("{}  b=https://h.example/x@{C}", floorplan()),
            format!("{} ", floorplan()),
        ] {
            assert!(pins(&bad).is_err(), "{bad}");
        }
        assert_eq!(pins("floorplan").unwrap_err(), shape);
        let name = "\"Floor\" is no plugin name: 1 to 12 characters of a-z and 0-9, a letter first";
        assert_eq!(
            pins(&format!("Floor=https://h.example/x@{C}")).unwrap_err(),
            name
        );
        let url = "a: expected an https:// address with no user, password, query or fragment";
        for u in [
            "http://h.example/x",
            "https://user@h.example/x",
            "https://user:pw@h.example/x",
            "https://h.example/x?ref=main",
            "https://h.example/x#top",
            "https:///x",
            "https://h.example:/x",
            "https://h.example/x\"",
            "ssh://h.example/x",
            "file:///x",
        ] {
            assert_eq!(pins(&format!("a={u}@{C}")).unwrap_err(), url, "{u}");
        }
        let commit = "a: expected the whole commit, 40 lower-case hex digits";
        for c in ["0123456", &C.to_uppercase(), &format!("{C}0"), "main"] {
            assert_eq!(
                pins(&format!("a=https://h.example/x@{c}")).unwrap_err(),
                commit
            );
        }
        assert_eq!(
            pins(&format!("{} {}", floorplan(), floorplan())).unwrap_err(),
            "floorplan is named twice"
        );
        for word in SECRET_WORDS {
            assert_eq!(
                pins(&format!("{word}=https://h.example/x@{C}")).unwrap_err(),
                format!("{word} is a word tehas-industry takes for a secret in a setting's name, so it would refuse TEHAS_PLUGIN_GRANTS_{}: choose another name", word.to_ascii_uppercase())
            );
        }
        assert!(pins(&format!("keyring=https://h.example/x@{C}")).is_ok());
        let five: Vec<String> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|n| format!("{n}=https://h.example/{n}@{C}"))
            .collect();
        assert_eq!(pins(&five.join(" ")).unwrap().len(), 5);
        assert_eq!(pins_of(&five[..2].join(" "), 2).unwrap().len(), 2);
        assert_eq!(
            pins_of(&five.join(" "), 2).unwrap_err(),
            "at most 2 plugins"
        );
    }

    #[test]
    fn the_bound_of_the_default_holds_at_it_and_one_over_refuses() {
        let many: Vec<String> = (0..MAX_DEFAULT + 1)
            .map(|n| format!("p{n}=https://h.example/{n}@{C}"))
            .collect();
        assert_eq!(
            pins(&many[..MAX_DEFAULT].join(" ")).unwrap().len(),
            MAX_DEFAULT
        );
        assert_eq!(
            pins(&many.join(" ")).unwrap_err(),
            format!("at most {MAX_DEFAULT} plugins")
        );
    }

    #[test]
    fn a_grants_line_is_a_commit_then_the_grants_of_v1() {
        let g = grants(&format!(
            "{C} view product model:2000000 action:refresh hook:after:change.offered"
        ))
        .unwrap();
        assert_eq!(g.commit, C);
        assert_eq!(
            g.caps,
            [
                Cap::View,
                Cap::Product,
                Cap::Model,
                Cap::Action("refresh".into()),
                Cap::HOOK
            ]
        );
        assert_eq!(g.tokens, Some(2_000_000));
        assert_eq!(grants(C).unwrap().caps, []);
    }

    #[test]
    fn a_grants_line_that_breaks_a_rule_is_refused_with_why() {
        let commit = "expected the plugin's whole commit, 40 lower-case hex digits, then its grants separated by single spaces";
        for bad in [
            "",
            "view",
            "0123456 view",
            &format!("{} view", C.to_uppercase()),
        ] {
            assert_eq!(grants(bad).unwrap_err(), commit, "{bad:?}");
        }
        let cases = [
            (
                "view  product",
                "expected grants separated by single spaces",
            ),
            ("view ", "expected grants separated by single spaces"),
            ("view view", "view is granted twice"),
            ("model:1 model:2", "model is granted twice"),
            (
                "model",
                "model is granted with its tokens a run, as model:<tokens>",
            ),
            (
                "model:0",
                "model:0: the tokens are a whole number from 1 to 999999999",
            ),
            (
                "model:01",
                "model:01: the tokens are a whole number from 1 to 999999999",
            ),
            (
                "model:1000000000",
                "model:1000000000: the tokens are a whole number from 1 to 999999999",
            ),
            (
                "action:Refresh",
                "action:Refresh: an action's id is 1 to 16 characters of a-z and -",
            ),
            (
                "action:",
                "action:: an action's id is 1 to 16 characters of a-z and -",
            ),
            ("secrets", "secrets is no capability of plugins v1"),
            ("View", "\"View\" is no capability of plugins v1"),
        ];
        for (line, why) in cases {
            assert_eq!(grants(&format!("{C} {line}")).unwrap_err(), why, "{line}");
        }
    }

    #[test]
    fn model_images_is_its_own_grant_beside_the_tokens() {
        let g = grants(&format!("{C} model:2000000 model:images")).unwrap();
        assert_eq!(g.caps, [Cap::Model, Cap::ModelImages]);
        assert_eq!(g.tokens, Some(2_000_000));
        assert_eq!(ask("model:images"), Ok(Cap::ModelImages));
        assert_eq!(Cap::ModelImages.ask(), "model:images");
        assert!(Cap::ModelImages.needs_run());
        assert!(grants(&format!("{C} model:images model:images")).is_err());
    }

    #[test]
    fn a_skill_is_granted_and_asked_by_its_id_and_needs_no_run() {
        let g = grants(&format!("{C} skill:grill skill:to-spec")).unwrap();
        assert_eq!(
            g.caps,
            [Cap::Skill("grill".into()), Cap::Skill("to-spec".into())]
        );
        assert_eq!(ask("skill:grill"), Ok(Cap::Skill("grill".into())));
        assert_eq!(Cap::Skill("grill".into()).ask(), "skill:grill");
        for bad in [
            "skill:",
            "skill:Grill",
            "skill:a_b",
            "skill:abcdefghijklmnopq",
        ] {
            assert_eq!(
                ask(bad).unwrap_err(),
                format!("{bad}: a skill's id is 1 to 16 characters of a-z and -")
            );
        }
        assert!(!Cap::Skill("grill".into()).needs_run());
        for cap in [
            Cap::View,
            Cap::Product,
            Cap::Model,
            Cap::Action("refresh".into()),
            Cap::HOOK,
        ] {
            assert!(cap.needs_run(), "{cap:?}");
        }
    }

    #[test]
    fn a_tool_is_granted_and_asked_by_its_id_and_needs_a_run() {
        let g = grants(&format!("{C} tool:find-doc tool:grep")).unwrap();
        assert_eq!(
            g.caps,
            [Cap::Tool("find-doc".into()), Cap::Tool("grep".into())]
        );
        assert_eq!(ask("tool:find-doc"), Ok(Cap::Tool("find-doc".into())));
        assert_eq!(Cap::Tool("find-doc".into()).ask(), "tool:find-doc");
        assert!(Cap::Tool("find-doc".into()).needs_run());
        for bad in ["tool:", "tool:Find", "tool:a_b", "tool:abcdefghijklmnopq"] {
            assert_eq!(
                ask(bad).unwrap_err(),
                format!("{bad}: a tool's id is 1 to 16 characters of a-z and -")
            );
        }
        assert_eq!(
            grants(&format!("{C} tool:grep tool:grep")).unwrap_err(),
            "tool:grep is granted twice"
        );
        let got = compare(&words(&["tool:grep"]), Some(&g), C);
        assert!(got.granted(), "{got:?}");
        assert_eq!(got.unasked, ["tool:find-doc"]);
    }

    #[test]
    fn a_grant_of_a_later_tehas_is_refused_naming_the_word() {
        for word in [
            "gate:verify",
            "hook:before:work",
            "hook:after:merge",
            "net:api.example.org",
            "factory-read",
            "factory-sessions",
        ] {
            assert_eq!(
                grants(&format!("{C} view {word}")).unwrap_err(),
                format!("{word} is reserved for plugins v2")
            );
        }
    }

    #[test]
    fn the_merge_is_no_grant_and_an_answer_waits_for_2_1() {
        let merge = "merge is reserved: the merge is a person's, and no plugin is granted it in this release";
        assert_eq!(grants(&format!("{C} view merge")).unwrap_err(), merge);
        assert_eq!(ask("merge").unwrap_err(), merge);
        for word in ["answer:park", "answer:plan"] {
            assert_eq!(
                grants(&format!("{C} {word}")).unwrap_err(),
                format!("{word} is reserved for plugins v2")
            );
        }
        let got = compare(&words(&["merge", "answer:park"]), None, C);
        assert_eq!(
            got.reserved,
            [merge, "answer:park is reserved for plugins v2"]
        );
        assert!(got.unknown.is_empty());
        assert!(!got.granted());
    }

    #[test]
    fn a_phase_word_is_reserved_like_the_answer_family() {
        // The other held grant family of vetted `held` reads alike on the
        // manifest paths, whatever follows the front.
        for word in ["phase:review", "phase:1"] {
            assert_eq!(
                grants(&format!("{C} {word}")).unwrap_err(),
                format!("{word} is reserved for plugins v2")
            );
            assert_eq!(
                ask(word).unwrap_err(),
                format!("{word} is reserved for plugins v2")
            );
        }
        let got = compare(&words(&["phase:review", "phase:1"]), None, C);
        assert_eq!(
            got.reserved,
            [
                "phase:review is reserved for plugins v2",
                "phase:1 is reserved for plugins v2"
            ]
        );
        assert!(got.unknown.is_empty());
        assert!(!got.granted());
    }

    fn words(asks: &[&str]) -> Vec<String> {
        asks.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn every_ask_granted_at_the_pin_runs() {
        let g = grants(&format!(
            "{C} view product model:2000000 action:refresh hook:after:change.offered"
        ))
        .unwrap();
        let asks = words(&[
            "view",
            "product",
            "model",
            "action:refresh",
            "hook:after:change.offered",
        ]);
        let got = compare(&asks, Some(&g), C);
        assert!(got.granted(), "{got:?}");
        assert_eq!(got, Compared::default());
    }

    #[test]
    fn an_ask_not_granted_is_missing_and_a_grant_not_asked_gives_nothing() {
        let g = grants(&format!("{C} view model:10")).unwrap();
        let got = compare(&words(&["view", "product", "action:refresh"]), Some(&g), C);
        assert_eq!(got.missing, ["product", "action:refresh"]);
        assert_eq!(got.unasked, ["model:10"]);
        assert!(!got.granted());
        assert_eq!(
            got.refusals(),
            [
                "product is asked and not granted",
                "action:refresh is asked and not granted"
            ]
        );
        let none = compare(&words(&["view"]), None, C);
        assert_eq!(none.missing, ["view"]);
        assert!(compare(&[], None, C).granted());
    }

    #[test]
    fn grants_for_another_commit_grant_nothing() {
        let g = grants(&format!("{D} view")).unwrap();
        let got = compare(&words(&["view"]), Some(&g), C);
        assert!(got.other_commit);
        assert_eq!(got.missing, ["view"]);
        assert!(got.unasked.is_empty());
        assert_eq!(got.refusals()[0], "the grants are for another commit");
        assert!(!compare(&[], Some(&g), C).granted());
    }

    /// An ask a manifest may write up to 69 characters long shows quoted
    /// and cut when it is reserved or unknown.
    #[test]
    fn a_long_ask_is_shown_cut() {
        let long = "a".repeat(64);
        let got = compare(
            &words(&[&format!("phase:{long}"), &format!("feed:{long}")]),
            None,
            C,
        );
        let mut bad: Vec<String> = got
            .reserved
            .iter()
            .chain(&got.unknown)
            .filter_map(|w| unruly(w))
            .collect();
        if got.reserved.is_empty() || got.unknown.is_empty() {
            bad.push(format!("{got:?}"));
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn an_ask_of_a_later_tehas_is_reserved_and_an_unknown_one_said() {
        let got = compare(&words(&["gate:verify", "factory-read", "nope"]), None, C);
        assert_eq!(
            got.reserved,
            [
                "gate:verify is reserved for plugins v2",
                "factory-read is reserved for plugins v2"
            ]
        );
        assert_eq!(got.unknown, ["nope is no capability of plugins v1"]);
        assert!(!got.granted());
    }

    #[test]
    fn the_one_hook_is_named_by_its_event_and_the_1x_word_is_refused() {
        assert_eq!(ask("hook:after:change.offered"), Ok(Cap::HOOK));
        assert_eq!(Cap::HOOK.ask(), "hook:after:change.offered");
        let old = "hook:after:work";
        let why = "hook:after:work: the word is now hook:after:change.offered";
        assert_eq!(ask(old).unwrap_err(), why);
        assert_eq!(grants(&format!("{C} {old}")).unwrap_err(), why);
        let got = compare(&words(&[old, "hook:after:cycle.ended"]), None, C);
        assert_eq!(
            got.reserved,
            [why, "hook:after:cycle.ended is reserved for plugins v2"]
        );
        assert!(!got.granted());
    }

    #[test]
    fn an_ask_names_the_model_without_its_tokens() {
        assert_eq!(ask("model"), Ok(Cap::Model));
        assert_eq!(
            ask("model:10").unwrap_err(),
            "model:10: a manifest asks for model; the tokens are the grant's"
        );
    }

    /// A 2.2 manifest names the budget on the ask, so the reviewer matches
    /// `model:2000000` to a grant's `Cap::Model`; `model:images` keeps its
    /// own meaning, and a budget that is not a number is refused.
    #[test]
    fn a_2_x_ask_names_the_model_with_its_budget() {
        assert_eq!(ask_v2("model:2000000"), Ok(Cap::Model));
        assert_eq!(ask_v2("model:images"), Ok(Cap::ModelImages));
        assert_eq!(ask_v2("model"), Ok(Cap::Model));
        assert!(ask_v2("model:many").is_err());
        assert!(ask_v2("model:").is_err());
    }

    #[test]
    fn the_edge_names_are_one_each_and_the_sign_ins() {
        let p = pins(&floorplan()).unwrap();
        assert_eq!(
            edge_names(&p, "example.org", false),
            ["plugin-floorplan.example.org", "plugins.example.org"]
        );
        assert_eq!(
            edge_names(&p, "demo.example.org", true),
            [
                "plugin-floorplan-demo.example.org",
                "plugins-demo.example.org"
            ]
        );
        assert_eq!(twice(&edge_names(&p, "demo.example.org", true)), None);
        let same = ["a".to_string(), "b".to_string(), "a".to_string()];
        assert_eq!(twice(&same), Some("a"));
    }

    #[test]
    fn the_grants_setting_names_the_plugin_in_upper_case() {
        assert_eq!(
            grants_setting("floorplan2"),
            "TEHAS_PLUGIN_GRANTS_FLOORPLAN2"
        );
    }

    /// Hostile texts and how a refusal prints each between its quotes.
    /// The annex walk of the update holds the same table against its copy
    /// of the rule, so the two copies cannot drift unseen.
    fn printed_cases() -> Vec<(String, String)> {
        let n = |s: &str, k: usize| s.repeat(k);
        vec![
            ("dist/a.js".into(), "dist/a.js".into()),
            ("x;actions[y]:ok".into(), "x;actions[y]:ok".into()),
            ("a\u{1b}[2J\u{202e}b".into(), r"a\u{1b}[2J\u{202e}b".into()),
            ("a\"b\\c".into(), r#"a\"b\\c"#.into()),
            (n("a", 48), n("a", 48)),
            (n("a", 49), format!("{}…", n("a", 47))),
            (n("\u{1b}", 10), format!("{}…", n(r"\u{1b}", 7))),
            (n("\u{202e}", 60), format!("{}…", n(r"\u{202e}", 5))),
            (n("\u{10ffff}", 200), format!("{}…", n(r"\u{10ffff}", 4))),
            (n("\u{200b}", 64), format!("{}…", n(r"\u{200b}", 5))),
            (
                "a\u{2800}\u{3164}\u{a0}\u{2003}b".into(),
                r"a\u{2800}\u{3164}\u{a0}\u{2003}b".into(),
            ),
        ]
    }

    #[test]
    fn a_copied_text_prints_as_the_annex_walk_prints_it() {
        let got: Vec<String> = printed_cases()
            .into_iter()
            .filter(|(t, want)| shown(t, false) != format!("\"{want}\""))
            .map(|(t, want)| {
                format!(
                    "{} gives {}, not \"{want}\"",
                    t.escape_debug(),
                    shown(&t, false)
                )
            })
            .collect();
        assert!(got.is_empty(), "{got:#?}");
    }

    /// A copied text prints in at most 48 characters between its quotes,
    /// its escapes counted, and a cut one ends with the mark of a cut.
    #[test]
    fn one_bound_holds_every_shown_text() {
        let mut got = Vec::new();
        for (t, want) in printed_cases() {
            let s = shown(&t, false);
            let inner = s.chars().count() - 2;
            if inner > 48 || want.ends_with('…') != s.ends_with("…\"") {
                got.push(format!("{}: {inner} characters, {s}", t.escape_debug()));
            }
        }
        assert!(got.is_empty(), "{got:#?}");
    }

    /// Paths cut to keep their end, and how each prints between its
    /// quotes: the same table the annex walk holds against its copy.
    fn tail_cases() -> Vec<(String, String)> {
        let n = |s: &str, k: usize| s.repeat(k);
        vec![
            ("dist/a.js".into(), "dist/a.js".into()),
            (
                format!("{}/x.js", n("a", 60)),
                format!("…{}/x.js", n("a", 42)),
            ),
            (
                format!("{}x.js", n("\u{202e}", 60)),
                format!("…{}x.js", n(r"\u{202e}", 5)),
            ),
        ]
    }

    #[test]
    fn a_copied_path_keeps_its_end_as_the_annex_walk_keeps_it() {
        let got: Vec<String> = tail_cases()
            .into_iter()
            .map(|(t, want)| (quoted(&t, Keep::Tail), format!("\"{want}\"")))
            .filter(|(got, want)| got != want)
            .map(|(got, want)| format!("{got}, not {want}"))
            .collect();
        assert!(got.is_empty(), "{got:#?}");
    }

    /// The characters that print blank or stack on the one before them
    /// are escaped too: spaces other than U+0020, the Hangul fillers, the
    /// braille blank, and a combining mark.
    #[test]
    fn a_blank_looking_character_is_shown_escaped() {
        let got: Vec<String> = [
            '\u{a0}', '\u{1680}', '\u{2000}', '\u{2007}', '\u{200a}', '\u{202f}', '\u{205f}',
            '\u{3000}', '\u{115f}', '\u{1160}', '\u{3164}', '\u{ffa0}', '\u{2800}', '\u{180e}',
            '\u{336}',
        ]
        .into_iter()
        .filter(|c| shown(&format!("a{c}b"), false) != format!("\"a{}b\"", c.escape_unicode()))
        .map(|c| format!("{}", c.escape_unicode()))
        .collect();
        assert!(got.is_empty(), "raw: {got:?}");
    }

    /// The adapter's label for people's words is the compiled default
    /// entry's own label and nothing else: the answer is read over the
    /// compiled bytes, so it is the entry's label when the entry names
    /// a usable one, and the reader's own refusal, naming the entry,
    /// when it names none. There is no word of this file in the answer.
    #[test]
    fn the_label_is_the_shipped_entry_s() {
        let read =
            vetted::parse_defaults(DEFAULT_ENTRIES).expect("the shipped default entries read");
        let entries: Vec<&vetted::DefaultEntry> = read
            .entries
            .iter()
            .filter(|d| vetted::policy_is_adapter(&d.entry.policy))
            .collect();
        assert_eq!(
            entries.len(),
            1,
            "the compiled file gives one adapter entry"
        );
        match vetted::default_adapter_label(DEFAULT_ENTRIES) {
            Ok(label) => assert_eq!(
                Some(label.as_str()),
                entries[0].entry.label.as_deref(),
                "the answer is the compiled entry's own label"
            ),
            Err(why) => {
                assert!(
                    entries[0].entry.label.is_none(),
                    "only an entry with no label is refused: {why}"
                );
                assert!(why.contains("names no label"), "{why}");
            }
        }
    }
}
