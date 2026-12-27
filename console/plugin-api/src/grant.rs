//! What a run may reach: its grants, and the rules a host function holds
//! its arguments to before any work (the floating file's part 5, and the
//! normative part 5 for `git.*`). `crate::host::Host` applies them in front
//! of every port, so the operator and the fakes answer alike.
//!
//! - A path is absolute, with no empty part, no `.`, no `..`, and no link
//!   on the way (the last checked against the port, `Host`).
//! - Each root is tied to its grant: `/product` to `product`, `/state` to
//!   `keep`, `/feed/<n>.json` to `feed:<n>`, `/live/<n>.json` to
//!   `live:<n>`, `/given/<issue>/...` to `files:<n>`. `/out` and `/work`
//!   are always the run's own: `/out` is read back when the run ends,
//!   `/work` is scratch and is not. Only `/out`, `/work` and `/state` take
//!   writes.
//! - A call its grants do not cover fails `not-granted`; a call no grant
//!   could allow fails `refused`.
//! - A listing of `/given` names the issues and nothing under them
//!   (`Host`): a file's name is read under its issue, which counts against
//!   `files:<n>`.

use std::collections::BTreeSet;
use std::fmt;

use crate::bindings::tehas::plugin::types::Error;
use crate::ctx::Ctx;
use tehas_core::plugin::channel::Allowed;

/// The longest path or revision a call may pass.
const TEXT_MAX: usize = 4096;

/// One grant of a run, typed. The words are read and vetted by core
/// (`tehas_core::plugin::grant`); this is what they give a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Grant {
    Product,
    History,
    Keep,
    /// `model:<tokens>`, the run's token budget.
    Model {
        tokens: u32,
    },
    /// `feed:<name>`, `feed:advisories` among them.
    Feed(Name),
    Live(Live),
    /// `files:<n>`: the given files of at most `issues` issues a run.
    Files {
        issues: u32,
    },
    /// A WebAssembly module the manifest lists, for `wasm.load`.
    Module(Name),
}

/// The closed list of `live:<name>` (floating part 5.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Live {
    Status,
    Running,
    Analytics,
    Plugins,
}

impl Live {
    pub const ALL: [Live; 4] = [Live::Status, Live::Running, Live::Analytics, Live::Plugins];

    pub fn word(self) -> &'static str {
        match self {
            Live::Status => "status",
            Live::Running => "running",
            Live::Analytics => "analytics",
            Live::Plugins => "plugins",
        }
    }

    fn from_word(word: &str) -> Option<Live> {
        Live::ALL.into_iter().find(|l| l.word() == word)
    }
}

/// A name that is one part of a path: lower-case letters, digits and
/// `._-`, not starting with a dot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    pub fn parse(s: &str) -> Result<Name, Error> {
        let ok = !s.is_empty()
            && s.len() <= 64
            && !s.starts_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
        if ok {
            Ok(Name(s.to_string()))
        } else {
            Err(refused(format!("{s:?} is not a name")))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A run's grants.
#[derive(Clone, Debug, Default)]
pub struct Grants {
    product: bool,
    history: bool,
    keep: bool,
    model: Option<u32>,
    feeds: BTreeSet<Name>,
    live: BTreeSet<Live>,
    files: Option<u32>,
    modules: BTreeSet<Name>,
}

impl Grants {
    pub fn new(grants: impl IntoIterator<Item = Grant>) -> Grants {
        let mut g = Grants::default();
        for grant in grants {
            match grant {
                Grant::Product => g.product = true,
                Grant::History => g.history = true,
                Grant::Keep => g.keep = true,
                Grant::Model { tokens } => g.model = Some(tokens),
                Grant::Feed(name) => {
                    g.feeds.insert(name);
                }
                Grant::Live(live) => {
                    g.live.insert(live);
                }
                Grant::Files { issues } => g.files = Some(issues),
                Grant::Module(name) => {
                    g.modules.insert(name);
                }
            }
        }
        g
    }

    /// The grants a run with this ctx actually holds: with `ctx.viewer`
    /// it has no `keep` and no `model`, whatever else it is granted
    /// (floating 6.2), so nothing that could hold the login is kept or
    /// sent to a model. The other withholdings, `record`, the `issue:*`
    /// words, `http` and the `net:` words, give nothing this type holds
    /// and are core's word-level rule
    /// (`tehas_core::plugin::grant::withheld_from_viewer`).
    /// Everything else is left as it is.
    pub fn for_ctx(self, ctx: &Ctx) -> Grants {
        let mut g = self;
        if ctx.viewer.is_some() {
            g.keep = false;
            g.model = None;
        }
        g
    }

    /// The run's token budget, when it has `model:`.
    pub fn tokens(&self) -> Option<u32> {
        self.model
    }

    /// Whether the run may keep files in `/state`.
    pub fn keeps(&self) -> bool {
        self.keep
    }

    /// How many issues' given files a run may read, when it has `files:`.
    pub fn given_issues(&self) -> Option<u32> {
        self.files
    }

    pub fn has_live(&self, live: Live) -> bool {
        self.live.contains(&live)
    }

    pub fn has_feed(&self, name: &str) -> bool {
        self.feeds.iter().any(|f| f.as_str() == name)
    }

    /// `git.*` needs `product` or `history`.
    pub fn git(&self) -> Result<(), Error> {
        if self.product || self.history {
            Ok(())
        } else {
            Err(not_granted("git needs product or history"))
        }
    }

    pub fn model(&self) -> Result<u32, Error> {
        self.model
            .ok_or_else(|| not_granted("model.chat needs model:<tokens>"))
    }

    pub fn module(&self, name: &str) -> Result<Name, Error> {
        let name = Name::parse(name)?;
        if self.modules.contains(&name) {
            Ok(name)
        } else {
            Err(not_granted(format!(
                "wasm.load: the manifest lists no module {}",
                name.as_str()
            )))
        }
    }

    /// Whether a run may read or write `path`, checked before any work.
    pub fn fs(&self, path: &RunPath, access: Access) -> Result<(), Error> {
        let write = access == Access::Write;
        let read_only = |root: &str| Err(refused(format!("{root} is read-only")));
        let granted = |yes: bool, grant: &str| {
            if yes {
                Ok(())
            } else {
                Err(not_granted(format!("{path} needs {grant}")))
            }
        };
        match &path.root {
            Root::Out(_) | Root::Work(_) => Ok(()),
            Root::State(_) => granted(self.keep, "keep"),
            Root::Product(_) if write => read_only("/product"),
            Root::Product(_) => granted(self.product, "product"),
            Root::Feed(_) if write => read_only("/feed"),
            Root::Feed(None) => granted(!self.feeds.is_empty(), "a feed: grant"),
            Root::Feed(Some(n)) => granted(self.feeds.contains(n), &format!("feed:{}", n.as_str())),
            Root::Live(_) if write => read_only("/live"),
            Root::Live(None) => granted(!self.live.is_empty(), "a live: grant"),
            Root::Live(Some(l)) => granted(self.live.contains(l), &format!("live:{}", l.word())),
            Root::Given(_) if write => read_only("/given"),
            Root::Given(_) => granted(self.files.is_some(), "files:<n>"),
        }
    }
}

/// A run's grants read across to the core's side of the run's socket:
/// the git calls run on a product or history grant, and a chat on the
/// model grant. This reads the grants as given and does not apply the
/// context rule: the caller passes grants already narrowed with
/// `Grants::for_ctx`, and a viewer's grants must be narrowed there
/// first, so a viewer's read-across gives no model to the core side.
impl From<&Grants> for Allowed {
    fn from(g: &Grants) -> Allowed {
        Allowed {
            git: g.product || g.history,
            tokens: g.model,
        }
    }
}

/// What an `fs.*` call does to its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// `read`, `list`, `stat`.
    Read,
    /// `write`, `remove`.
    Write,
}

/// A path of the run, parsed: absolute, under one root, with no empty part,
/// no `.` and no `..`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunPath {
    text: String,
    root: Root,
}

/// A root of the run's paths (the 1.x mount names, floating part 5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Root {
    Product(Rel),
    Out(Rel),
    /// The run's scratch: writable, never read back.
    Work(Rel),
    State(Rel),
    /// `/feed`, or `/feed/<name>.json`.
    Feed(Option<Name>),
    /// `/live`, or `/live/<name>.json`.
    Live(Option<Live>),
    /// `/given`, or `/given/<issue>/...`.
    Given(Option<(u32, Rel)>),
}

impl RunPath {
    pub fn parse(text: &str) -> Result<RunPath, Error> {
        let Some(rest) = text.strip_prefix('/') else {
            return Err(refused(format!("{text:?} is not an absolute path")));
        };
        let parts = parts(rest, text)?;
        let (first, tail) = parts.split_first().expect("parts are never empty");
        let outside = || refused(format!("{text} is outside the run's roots"));
        let root = match *first {
            "product" => Root::Product(Rel(owned(tail))),
            "out" => Root::Out(Rel(owned(tail))),
            "work" => Root::Work(Rel(owned(tail))),
            "state" => Root::State(Rel(owned(tail))),
            "feed" => Root::Feed(match tail {
                [] => None,
                [file] => Some(Name::parse(json_stem(file).ok_or_else(outside)?)?),
                _ => return Err(outside()),
            }),
            "live" => Root::Live(match tail {
                [] => None,
                [file] => Some(
                    json_stem(file)
                        .and_then(Live::from_word)
                        .ok_or_else(|| refused(format!("{text} names no live state")))?,
                ),
                _ => return Err(outside()),
            }),
            "given" => Root::Given(match tail {
                [] => None,
                [issue, rest @ ..] => {
                    Some((issue_number(issue).ok_or_else(outside)?, Rel(owned(rest))))
                }
            }),
            _ => return Err(outside()),
        };
        Ok(RunPath {
            text: text.to_string(),
            root,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn root(&self) -> &Root {
        &self.root
    }

    /// The paths a link could hide behind: each one below the root, down to
    /// this one. A root itself is the host's own.
    pub fn below_root(&self) -> Vec<RunPath> {
        let parts: Vec<&str> = self.text[1..].split('/').collect();
        (2..=parts.len())
            .map(|n| {
                RunPath::parse(&format!("/{}", parts[..n].join("/")))
                    .expect("a prefix of a path parses")
            })
            .collect()
    }
}

impl fmt::Display for RunPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// A path relative to a root or to the product's tree, as its parts. The
/// product's root is no parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rel(Vec<String>);

impl Rel {
    pub fn parts(&self) -> &[String] {
        &self.0
    }

    pub fn joined(&self) -> String {
        self.0.join("/")
    }
}

/// A path in the product's tree, for `git.*`: relative, with no empty part,
/// no `.` and no `..`, and never a pathspec magic (a leading `:`), so git
/// reads it as the path it is. `""` is the root, where a call takes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoPath(Rel);

impl RepoPath {
    pub fn parse(text: &str) -> Result<RepoPath, Error> {
        if text.is_empty() {
            return Ok(RepoPath(Rel(Vec::new())));
        }
        if text.starts_with('/') {
            return Err(refused(format!("{text} is not a path in the product")));
        }
        if text.starts_with(':') {
            return Err(refused(format!("{text:?} is a pathspec magic, not a path")));
        }
        Ok(RepoPath(Rel(owned(&parts(text, text)?))))
    }

    pub fn as_rel(&self) -> &Rel {
        &self.0
    }
}

/// An entry of the plugin's own `dist/`, for `run.module`: relative to
/// `dist/`, with no empty part, no `.` and no `..`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryPath(Rel);

impl EntryPath {
    pub fn parse(text: &str) -> Result<EntryPath, Error> {
        if text.is_empty() || text.starts_with('/') {
            return Err(refused(format!("{text:?} is not an entry of dist/")));
        }
        Ok(EntryPath(Rel(owned(&parts(text, text)?))))
    }

    pub fn as_rel(&self) -> &Rel {
        &self.0
    }
}

/// A revision for `git.*`: a name or a hash with `~` and `^`, never an
/// option (`-`), a range (`..`), a path (`:`) or a reflog (`@{`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rev(String);

impl Rev {
    pub fn parse(text: &str) -> Result<Rev, Error> {
        let ok = !text.is_empty()
            && text.len() <= 255
            && !text.starts_with('-')
            && !text.contains("..")
            && !text.contains("//")
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._/-~^".contains(&b));
        if ok {
            Ok(Rev(text.to_string()))
        } else {
            Err(refused(format!("{text:?} is not a revision")))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A blob's hash: 40 or 64 lower-case hex digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sha(String);

impl Sha {
    pub fn parse(text: &str) -> Result<Sha, Error> {
        let ok = (text.len() == 40 || text.len() == 64)
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if ok {
            Ok(Sha(text.to_string()))
        } else {
            Err(refused(format!("{text:?} is not a hash")))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub fn not_granted(why: impl Into<String>) -> Error {
    Error::NotGranted(why.into())
}

pub fn refused(why: impl Into<String>) -> Error {
    Error::Refused(why.into())
}

/// The parts of `rest`, each a plain name: no empty part, no `.`, no `..`,
/// no control character.
fn parts<'a>(rest: &'a str, text: &str) -> Result<Vec<&'a str>, Error> {
    if text.len() > TEXT_MAX {
        return Err(refused(format!("a path is over {TEXT_MAX} bytes")));
    }
    if text.chars().any(char::is_control) {
        return Err(refused(format!("{text:?} holds a control character")));
    }
    let parts: Vec<&str> = rest.split('/').collect();
    for part in &parts {
        match *part {
            "" => return Err(refused(format!("{text:?} has an empty part"))),
            "." | ".." => return Err(refused(format!("{text:?} holds {part}"))),
            _ => {}
        }
    }
    Ok(parts)
}

fn owned(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

fn json_stem(file: &str) -> Option<&str> {
    file.strip_suffix(".json")
}

fn issue_number(part: &str) -> Option<u32> {
    if part.starts_with('0') || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}
