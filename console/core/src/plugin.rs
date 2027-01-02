//! Plugins, shipped and lifted (docs/specs/2026-11-21-plugins.md):
//! programs from pinned git repositories. Here are the grammar of their
//! settings and the capabilities, which the settings' rules, the manifest's
//! reader and `tehas plugin` share, and the parts that are rules: what a
//! gate makes of a view, the words of a run, the fetch's commands, the state
//! it leaves and the words of a review. Nothing here reaches the network
//! on its own: the core's answers to a run's channel (`channel`,
//! `gitcall`, `modelcall`) read the clone with fixed git commands, through
//! `exec`, and ask the model only through the curl their caller hands in.

#[cfg(feature = "parsers")]
pub mod apart;
pub mod cache;
pub mod channel;
pub mod day;
#[cfg(feature = "parsers")]
pub mod dist;
pub mod door;
pub mod draft;
pub mod enablement;
pub mod exec;
pub mod fences;
pub mod fetch;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod gate;
pub mod gitcall;
pub mod kit;
pub mod modelcall;
pub mod narrow;
#[cfg(feature = "parsers")]
pub mod page;
pub mod requires;
pub mod run;
#[cfg(test)]
mod schema;
pub mod skill;
pub mod state;
pub mod supervise;
pub mod unit;
pub mod verdict;
pub mod version_pin;
pub mod vetted;

use std::sync::OnceLock;
pub use tehas_plugin_manifest::caps::*;
#[cfg(test)]
use tehas_plugin_manifest::shown::unruly;
use tehas_plugin_manifest::shown::{is_key, printed, quoted, shown, Keep};
pub use tehas_plugin_manifest::{grant, hosts, manifest, needs, params, review};

/// The default of TEHAS_PLUGINS_MAX: how many plugins a factory may have.
pub const MAX_DEFAULT: usize = 42;
/// The files of the GitHub App's client beside its key in ~/.config/tehas,
/// mode 600: `tehas setup` writes them, the gate's sign-in reads them.
pub const CLIENT_ID_FILE: &str = crate::kept::CLIENT_ID.name();
pub const CLIENT_SECRET_FILE: &str = crate::kept::CLIENT_SECRET.name();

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
        } else if version_pin::is_tag(pinned) {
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
/// and not served; the state of it is [`state`](state) and
/// [`enablement`](enablement). The empty value disables nothing, and no name
/// may stand twice.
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

    /// The commit pins of `value`, at most `max` of them.
    fn pins_of(value: &str, max: usize) -> Result<Vec<Pin>, String> {
        let entries = entries_of(value, max)?;
        Ok(entries.iter().filter_map(|e| e.pin(None)).collect())
    }

    fn pins(value: &str) -> Result<Vec<Pin>, String> {
        pins_of(value, MAX_DEFAULT)
    }

    /// Two spellings are one address only where no host can tell them apart.
    #[test]
    fn an_address_has_one_spelling() {
        let one = "https://code.example.org/Acme/map";
        for same in [
            one,
            "https://Code.Example.org/Acme/map",
            "https://code.example.org:443/Acme/map",
            "https://code.example.org/Acme/map/",
        ] {
            assert_eq!(repo_spelling(same).as_deref(), Some(one), "{same}");
        }
        for other in [
            "https://code.example.org/acme/map",
            "https://code.example.org/Acme/map.git",
            "https://code.example.org:8443/Acme/map",
            "https://www.code.example.org/Acme/map",
        ] {
            let read = repo_spelling(other);
            assert!(read.is_some() && read.as_deref() != Some(one), "{other}");
        }
        for none in [
            "",
            "map",
            "http://code.example.org/Acme/map",
            "https://code.example.org",
            "https://code.example.org/",
            "https://code.example.org/Acme/../map",
            "https://code.example.org/Acme//map",
            "https://code.example.org/Acme/map?x",
            "https://code.example.org/Acme/map\n",
        ] {
            assert_eq!(repo_spelling(none), None, "{none}");
        }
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
    fn an_entry_is_at_a_commit_or_at_a_versions_tag() {
        let of = |at: &str| entries_of(&format!("a=https://h.example/x@{at}"), 1);
        assert_eq!(of(C).unwrap()[0].at, At::Commit(C.into()));
        for tag in ["v1.2.0", "v0.0.1", "v1.2.0-rc.1", "v10.20.30-alpha"] {
            assert_eq!(of(tag).unwrap()[0].at, At::Version(tag.into()), "{tag}");
        }
        let long = format!("v1.2.3-{}", "a".repeat(80));
        for bad in [
            "main",
            "v1",
            "v1.2",
            "1.2.0",
            "V1.2.0",
            "v01.2.0",
            "v1.2.0.4",
            "v1.2.0+b",
            "v1.2.0-",
            "",
            &C[..39],
            &long,
        ] {
            let why = of(bad).unwrap_err();
            assert!(
                why.starts_with("a: expected the whole commit"),
                "{bad}: {why}"
            );
            assert!(why.contains("v<major>.<minor>.<patch>"), "{why}");
        }
        // The rules of an entry hold for both forms.
        let twice = format!("a=https://h.example/x@{C} a=https://h.example/x@v1.2.0");
        assert_eq!(entries_of(&twice, 2).unwrap_err(), "a is named twice");
        let two = format!("a=https://h.example/x@{C} b=https://h.example/x@v1.2.0");
        assert_eq!(entries_of(&two, 1).unwrap_err(), "at most 1 plugins");
    }

    #[test]
    fn a_version_runs_at_the_granted_commit_and_a_commit_at_its_own() {
        let two = format!("a=https://h.example/x@{C} b=https://h.example/y@v1.2.0");
        let got = entries_of(&two, 2).unwrap();
        assert_eq!(got[0].pin(None).unwrap().commit, C);
        assert_eq!(
            got[0].pin(Some(D)).unwrap().commit,
            C,
            "a grant moves no commit pin"
        );
        assert_eq!(got[1].pin(None), None);
        let pin = got[1].pin(Some(D)).unwrap();
        assert_eq!(
            (pin.name.as_str(), pin.url.as_str()),
            ("b", "https://h.example/y")
        );
        assert_eq!(pin.commit, D);
    }

    #[test]
    fn the_settings_give_each_entry_what_runs_of_it() {
        let of = |b_line: String| {
            let get = move |name: &str| match name {
                "TEHAS_PLUGINS" => {
                    format!("a=https://h.example/x@{C} b=https://h.example/y@v1.2.0")
                }
                // For another commit than the pin's: the readers refuse it,
                // and the pin stays what the setting says.
                "TEHAS_PLUGIN_GRANTS_A" => format!("{D} product"),
                "TEHAS_PLUGIN_GRANTS_B" => b_line.clone(),
                _ => String::new(),
            };
            pinned_of(&get, 2).unwrap()
        };
        let got = of(format!("{D} product"));
        assert_eq!((got[0].version(), got[1].version()), (None, Some("v1.2.0")));
        assert_eq!(got[0].pin.as_ref().unwrap().commit, C);
        assert_eq!(got[1].pin.as_ref().unwrap().commit, D);
        // No grants line, or one that does not read, names no commit.
        for line in [
            String::new(),
            "v1.2.0 product".to_string(),
            D[..39].to_string(),
        ] {
            assert_eq!(of(line.clone())[1].pin, None, "{line}");
        }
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
        let name = "Floor is no plugin name: 1 to 12 characters of a-z and 0-9, a letter first";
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
        let commit = "a: expected the whole commit, 40 lower-case hex digits, or a version's tag, v<major>.<minor>.<patch>";
        for c in ["0123456", &C.to_uppercase(), &format!("{C}0"), "main"] {
            assert_eq!(
                pins(&format!("a=https://h.example/x@{c}")).unwrap_err(),
                commit
            );
        }
        assert_eq!(
            pins(&format!("{} {}", floorplan(), floorplan())).unwrap_err(),
            "word 2 is named twice"
        );
        for word in SECRET_WORDS {
            assert_eq!(
                pins(&format!("{word}=https://h.example/x@{C}")).unwrap_err(),
                format!("choose another name than {word}, which tehas-industry takes for a secret in a setting's name, so it would refuse TEHAS_PLUGIN_GRANTS_{}", word.to_ascii_uppercase())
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
    fn an_address_that_can_name_another_repository_is_refused_and_not_said() {
        for (path, plain) in [
            ("one/../two/plugin", "two/plugin"),
            ("./two/plugin", "two/plugin"),
            ("two/plugin/.", "two/plugin"),
            ("two/plugin/x/..", "two/plugin"),
            ("two/../../../one", "one"),
            ("two//plugin", "two/plugin"),
            ("/two/plugin", "two/plugin"),
            ("two/plugin//", "two/plugin"),
            ("one//../two", "one/two"),
        ] {
            let at = format!("https://h.example:8443/{path}");
            let why = entries_of(&format!("a={at}@{C}"), 1).unwrap_err();
            assert_eq!(why, "a: the path of its address has an empty, . or .. part, so it can name another repository than it reads as: write it without");
            let plain = format!("a=https://h.example:8443/{plain}@{C}");
            assert!(entries_of(&plain, 1).is_ok(), "{plain}");
        }
        for path in ["/", "//", ".", "..", "one/..", "./"] {
            let why = entries_of(&format!("a=https://h.example/{path}@{C}"), 1).unwrap_err();
            assert!(
                why.ends_with(" part and names no repository"),
                "{path}: {why}"
            );
        }
        for path in [
            "",
            "two/plugin",
            "two/plugin/",
            "two/plugin.git",
            "two/...",
            "two/.git",
            "two/.plugin",
            "two/..x",
            "two/x..",
            "~two/a...b",
        ] {
            let url = format!("https://h.example/{path}");
            let got = entries_of(&format!("a={url}@{C}"), 1).unwrap();
            assert_eq!(got[0].url, url, "it stays as it is written");
        }
        assert!(entries_of(&format!("a=https://h.example@{C}"), 1).is_ok());
    }

    #[test]
    fn the_edge_names_are_one_each_and_the_sign_ins() {
        let p = entries_of(&floorplan(), 1).unwrap();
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
