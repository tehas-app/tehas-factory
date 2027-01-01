//! The grammar of the plugins' settings: the entries of TEHAS_PLUGINS and
//! what runs of each, the names of TEHAS_PLUGINS_OFF, the edge's names they
//! take, and the component cap of TEHAS_PLUGIN_COMPONENT_MAX.

use tehas_plugin_manifest::caps::{grants, grants_setting, is_name};
use tehas_plugin_manifest::face::version_fits;

/// The default of TEHAS_PLUGINS_MAX: how many plugins a factory may have.
pub const MAX_DEFAULT: usize = 42;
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

/// What an entry of TEHAS_PLUGINS is pinned at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// The whole commit.
    Commit(String),
    /// The tag of a version, with its `v`.
    Version(String),
}

/// One entry of TEHAS_PLUGINS, as the setting says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub url: String,
    pub at: At,
}

impl Entry {
    /// What runs: the entry at its own commit or, of a version, at the one
    /// `granted` names, the commit its grants line starts with. None: a
    /// version that nobody has granted yet, which names no commit to run.
    pub fn pin(&self, granted: Option<&str>) -> Option<Pin> {
        let commit = match &self.at {
            At::Commit(commit) => commit,
            At::Version(_) => granted?,
        };
        Some(Pin {
            name: self.name.clone(),
            url: self.url.clone(),
            commit: commit.to_string(),
        })
    }
}

/// A plugin at the commit that runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub name: String,
    pub url: String,
    pub commit: String,
}

/// An https address of a repository: a host, then a path of the ordinary
/// characters of a URL. No user, password, query or fragment.
pub fn is_url(s: &str) -> bool {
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

/// An entry with what runs of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pinned {
    pub entry: Entry,
    /// None: a version that no grants line names a commit for.
    pub pin: Option<Pin>,
}

impl Pinned {
    /// The tag the entry is pinned at. None: it is pinned at a commit.
    pub fn version(&self) -> Option<&str> {
        match &self.entry.at {
            At::Version(tag) => Some(tag),
            At::Commit(_) => None,
        }
    }

    /// Why nothing of it runs while no grants line names a commit.
    pub fn not_granted(&self) -> String {
        format!(
            "{} is not granted yet: run tehas plugin review {}",
            self.version().unwrap_or("its pin"),
            self.entry.name
        )
    }
}

/// The plugins of the settings `get` gives, each with what runs of it: the
/// one place where an entry and its grants line become a pin.
pub fn pinned_of(get: &dyn Fn(&str) -> String, max: usize) -> Result<Vec<Pinned>, String> {
    let with_pin = |entry: Entry| {
        let granted = grants(&get(&grants_setting(&entry.name))).ok();
        let pin = entry.pin(granted.as_ref().map(|g| g.commit.as_str()));
        Pinned { entry, pin }
    };
    let entries = entries_of(&get("TEHAS_PLUGINS"), max)?;
    Ok(entries.into_iter().map(with_pin).collect())
}

/// The address to write in place of `url`, an address by [`is_url`], when
/// its path has a `.`, `..` or empty part: git asks the host for another
/// path than the one read for the first two, and the host says what the last
/// names. None: the path is plain. One slash at the end is, as git drops it.
/// Some(None): nothing is left of the path, so it names no repository.
fn plain_url(url: &str) -> Option<Option<String>> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    if path.is_empty() {
        return None;
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    let odd = |part: &str| matches!(part, "" | "." | "..");
    if !path.split('/').any(odd) {
        return None;
    }
    // An empty part counts for a `..` after it, as it does for git.
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.retain(|part| !part.is_empty());
    Some((!parts.is_empty()).then(|| format!("https://{host}/{}", parts.join("/"))))
}

/// The one spelling of the address of a repository, for what is kept under
/// it. None: no address that [`entries_of`] takes.
///
/// Two spellings are one address only where that is sure whatever the host:
/// the case of the host's name, https's own port and one slash at the end.
/// All else is another address, the case of the path and an ending `.git`
/// among it. A host may read those as one, and then a plugin whose pin is
/// written the other way starts with nothing kept. The other way round, one
/// repository's plugin would read what another's left.
pub fn repo_spelling(url: &str) -> Option<String> {
    if !is_url(url) || plain_url(url).is_some() {
        return None;
    }
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let host = host.strip_suffix(":443").unwrap_or(host);
    let path = path.strip_suffix('/').unwrap_or(path);
    (!path.is_empty()).then(|| format!("https://{}/{path}", host.to_ascii_lowercase()))
}

/// TEHAS_PLUGINS: `<name>=<url>@<commit>` entries one space apart, or with a
/// version's tag in place of the commit, `v<major>.<minor>.<patch>` and an
/// optional pre-release part (tehas-app/tehas-factory#5803). At `max` of
/// them the value reads, one over it is refused with the bound in the
/// reason. The empty value is no plugin. Err is why, as the load says it.
pub fn entries_of(value: &str, max: usize) -> Result<Vec<Entry>, String> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let mut entries: Vec<Entry> = Vec::new();
    for (at, entry) in value.split(' ').enumerate() {
        let shape = entry
            .split_once('=')
            .and_then(|(name, rest)| rest.rsplit_once('@').map(|(u, c)| (name, u, c)));
        let Some((name, url, pinned)) = shape else {
            return Err(
                "expected <name>=<url>@<commit> entries separated by single spaces".to_string(),
            );
        };
        // A name that keeps its rule can be a password too.
        let word = crate::settings::failed_word(name, &format!("word {}", at + 1));
        if !is_name(name) {
            return Err(format!(
                "{word} is no plugin name: 1 to 12 characters of a-z and 0-9, a letter first"
            ));
        }
        if SECRET_WORDS.contains(&name) {
            return Err(format!(
                "choose another name than {name}, which tehas-industry takes for a secret in a setting's name, so it would refuse TEHAS_PLUGIN_GRANTS_{}",
                name.to_ascii_uppercase()
            ));
        }
        if !is_url(url) {
            return Err(format!(
                "{word}: expected an https:// address with no user, password, query or fragment"
            ));
        }
        if let Some(plain) = plain_url(url) {
            let odd = format!("{word}: the path of its address has an empty, . or .. part");
            return Err(match plain {
                Some(_) => format!(
                    "{odd}, so it can name another repository than it reads as: write it without"
                ),
                None => format!("{odd} and names no repository"),
            });
        }
        let at = if crate::grammar::commit_id(pinned) {
            At::Commit(pinned.to_string())
        } else if version_fits(pinned, None).is_ok() {
            At::Version(pinned.to_string())
        } else {
            return Err(format!(
                "{word}: expected the whole commit, 40 lower-case hex digits, or a version's tag, v<major>.<minor>.<patch>"
            ));
        };
        if entries.iter().any(|e| e.name == name) {
            return Err(format!("{word} is named twice"));
        }
        entries.push(Entry {
            name: name.to_string(),
            url: url.to_string(),
            at,
        });
    }
    if entries.len() > max {
        return Err(format!("at most {max} plugins"));
    }
    Ok(entries)
}

/// TEHAS_PLUGINS_OFF: the plugins the host keeps, names one space apart,
/// held to the same name grammar as [`entries_of`]. A disabled plugin is listed
/// and not served; its state is kept elsewhere. The empty value disables
/// nothing, and no name may stand twice.
pub fn off_list(value: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    if value.is_empty() {
        return Ok(names);
    }
    for (at, name) in value.split(' ').enumerate() {
        let word = crate::settings::failed_word(name, &format!("word {}", at + 1));
        if !is_name(name) {
            return Err(format!(
                "{word} is no plugin name: 1 to 12 characters of a-z and 0-9, a letter first"
            ));
        }
        if names.iter().any(|n| n == name) {
            return Err(format!("{word} is named twice"));
        }
        names.push(name.to_string());
    }
    Ok(names)
}

/// The names of the edge the plugins of `pins` take under `domain`: each
/// view's, then the sign-in's. `one_level` is TEHAS_EDGE_ONE_LEVEL.
pub fn edge_names(entries: &[Entry], domain: &str, one_level: bool) -> Vec<String> {
    let mut names: Vec<String> = entries
        .iter()
        .map(|p| super::edge_name(&format!("plugin-{}", p.name), domain, one_level))
        .collect();
    names.push(super::edge_name("plugins", domain, one_level));
    names
}

/// The first name of `names` that is there twice.
pub fn twice(names: &[String]) -> Option<&str> {
    names
        .iter()
        .enumerate()
        .find(|(i, n)| names[..*i].contains(n))
        .map(|(_, n)| n.as_str())
}

/// The largest component the door compiles when the instance names no
/// other: the default of `TEHAS_PLUGIN_COMPONENT_MAX`. Past the cap the
/// ask is refused. A 12 MB componentize-js driver leaves room under
/// 32 MiB that 16 MiB did not (the probes of 2026-12-16).
pub const COMPONENT_MAX: usize = 32 << 20;

/// The least and the greatest `TEHAS_PLUGIN_COMPONENT_MAX` may name. The
/// least is a run's own module bound; the greatest is what the vetting
/// of a dist module holds a component to (`tehas_ops::plugin`), so the
/// door never caps lower than the factory already does above it.
pub const COMPONENT_MAX_MIN: usize = 1 << 20;
pub const COMPONENT_MAX_MAX: usize = 64 << 20;

/// The component cap the setting's text names: `Some` a whole number of
/// mebibytes within [`COMPONENT_MAX_MIN`] and [`COMPONENT_MAX_MAX`],
/// `None` for text that names no cap. The empty text is the instance
/// leaving the setting out: the default, not a refusal.
pub fn component_max_of(text: &str) -> Option<usize> {
    if text.is_empty() {
        return Some(COMPONENT_MAX);
    }
    // Digits alone, no sign and no leading zero: the grammar of "a
    // whole number". The parse below would take "+33554432" and
    // "033554432" as the same number written otherwise; the setting
    // names one grammar, and anything else names no cap.
    if text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let bytes = text.parse::<usize>().ok()?;
    ((COMPONENT_MAX_MIN..=COMPONENT_MAX_MAX).contains(&bytes)
        && bytes.is_multiple_of(COMPONENT_MAX_MIN))
    .then_some(bytes)
}
