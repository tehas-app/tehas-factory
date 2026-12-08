//! Whether the host serves a plugin, kept as its own state beside the
//! fetch's: `~/tehas/plugins/<name>/enablement.json`, read by the plugins'
//! gate. A plugin is listed in `TEHAS_PLUGINS` and named, or not, in
//! `TEHAS_PLUGINS_OFF`; this file is the host's record of that, so a
//! disabled plugin's files stay on the host and nothing of it is served.
//! Nothing here reaches the network.

use serde::Serialize;
use serde_json::Value;

/// `enablement.json` as it is written.
#[derive(Serialize)]
struct EnablementFile<'a> {
    api: u8,
    enabled: bool,
    why: Option<&'a str>,
}

/// The host's record of one plugin: whether the gate serves it, and why not
/// when it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enablement {
    pub enabled: bool,
    pub why: Option<String>,
}

impl Enablement {
    pub fn on() -> Enablement {
        Enablement {
            enabled: true,
            why: None,
        }
    }

    /// Off, with the reason a person reads.
    pub fn off(why: impl Into<String>) -> Enablement {
        Enablement {
            enabled: false,
            why: Some(why.into()),
        }
    }

    /// The file's text.
    pub fn json(&self) -> String {
        let file = EnablementFile {
            api: 1,
            enabled: self.enabled,
            why: self.why.as_deref(),
        };
        serde_json::to_string(&file).unwrap_or_default()
    }

    /// The file's text. None: not an enablement this writes, which a reader
    /// takes for none.
    pub fn read(text: &str) -> Option<Enablement> {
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
        Some(Enablement {
            enabled: v.get("enabled")?.as_bool()?,
            why: text_or_null("why")?,
        })
    }
}

/// Whether the text of `enablement.json` says the plugin is served. Only a
/// record that reads as enabled serves: a missing file, a file dropped to
/// nothing readable, and a record of off each hold the plugin, so the state
/// of it is never taken for served on the strength of being unreadable.
pub fn serves(text: Option<String>) -> bool {
    text.and_then(|t| Enablement::read(&t))
        .is_some_and(|e| e.enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enablement_reads_back_as_it_was_written() {
        let on = Enablement::on();
        assert_eq!(Enablement::read(&on.json()), Some(on));
        let off = Enablement::off("named in TEHAS_PLUGINS_OFF");
        assert_eq!(Enablement::read(&off.json()), Some(off.clone()));
        assert_eq!(off.why.as_deref(), Some("named in TEHAS_PLUGINS_OFF"));
    }

    #[test]
    fn a_file_of_another_shape_is_no_enablement() {
        for bad in [
            "",
            "{}",
            r#"{"api":2,"enabled":true,"why":null}"#,
            r#"{"api":1,"enabled":"yes","why":null}"#,
            r#"{"api":1,"why":null}"#,
            r#"{"api":1,"enabled":true,"why":1}"#,
        ] {
            assert_eq!(Enablement::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_record_of_on_serves_the_plugin() {
        assert!(serves(Some(Enablement::on().json())));
        assert!(!serves(Some(Enablement::off("off").json())));
        // Dropped: no file, an empty one, and one of another shape each
        // hold the plugin.
        assert!(!serves(None));
        assert!(!serves(Some(String::new())));
        assert!(!serves(Some("not json".to_string())));
    }
}
