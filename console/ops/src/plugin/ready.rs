//! A plugin as a chat's skills take it: pinned, granted at the pin, ready
//! as `tehas update` left it, and its
//! manifest read again from the commit and still the one update read.

use super::exec::Exec;
use super::prepare::{self, Reading, Unread};
use std::path::Path;
use tehas_core::plugin::manifest::Manifest;
use tehas_core::plugin::state::Word;
use tehas_core::plugin::{self, Grants, Pin};

pub(crate) struct Ready {
    pub pin: Pin,
    /// The grants, at the pin.
    pub grants: Grants,
    pub manifest: Manifest,
}

/// How the manifest is read again from the commit.
type Read = fn(&mut dyn Exec, &Path, &str, &str) -> Result<Reading, Unread>;

/// The plugin `name`, ready, or why not.
pub(crate) fn ready(
    x: &mut dyn Exec,
    home: &Path,
    get: &dyn Fn(&str) -> String,
    name: &str,
) -> Result<Ready, String> {
    ready_by(prepare::read, x, home, get, name)
}

/// [`ready`] by the manifest alone, for a caller that takes nothing else of
/// the commit: that the rest keeps the rules stands on the read of `tehas
/// update`, whose sha256 of the manifest is held here too.
pub(crate) fn declared(
    x: &mut dyn Exec,
    home: &Path,
    get: &dyn Fn(&str) -> String,
    name: &str,
) -> Result<Ready, String> {
    ready_by(copy_of, x, home, get, name)
}

/// The manifest of a commit that `tehas update` read, so what keeps it from
/// being read now is the copy. The words are our own: git's name a folder of
/// the host, and a page may show them.
fn copy_of(x: &mut dyn Exec, home: &Path, name: &str, commit: &str) -> Result<Reading, Unread> {
    prepare::read_manifest(x, home, name, commit).map_err(|why| match why {
        Unread::No(_) => {
            Unread::No("this host's copy of it is missing or damaged: run tehas update".into())
        }
        other => other,
    })
}

fn ready_by(
    read: Read,
    x: &mut dyn Exec,
    home: &Path,
    get: &dyn Fn(&str) -> String,
    name: &str,
) -> Result<Ready, String> {
    let pinned = plugin::pinned_of(get, super::allowed(get))
        .unwrap_or_default()
        .into_iter()
        .find(|p| p.entry.name == name)
        .ok_or("TEHAS_PLUGINS names no such plugin")?;
    let not_granted = pinned.not_granted();
    let pin = pinned.pin.ok_or(not_granted)?;
    let grants = plugin::grants(&get(&plugin::grants_setting(name)))
        .ok()
        .filter(|g| g.commit == pin.commit)
        .ok_or("the grants are not for the pin")?;
    let state = prepare::read_state(home, name)
        .filter(|s| s.commit == pin.commit)
        .ok_or("it is unbuilt at its pin: run tehas update")?;
    // A plugin the host keeps off lends nothing to a chat either, by the
    // same rule as the gate: only a record that reads as enabled serves.
    if !prepare::read_enablement(home, name).is_some_and(|e| e.enabled) {
        return Err(
            "this host keeps it off: its enablement.json does not read as enabled".to_string(),
        );
    }
    if state.state != Word::Ready {
        let word = state.state.word();
        return Err(match &state.refusal {
            Some(why) => format!("it is {word}: {why}"),
            None => format!("it is {word}"),
        });
    }
    let r = read(x, home, name, &pin.commit)?;
    if r.manifest_sha256_differs(state.manifest_sha256.as_deref()) {
        return Err("the manifest is not the one tehas update read: run tehas update".into());
    }
    if !r.refusals.is_empty() {
        return Err(r.refusals.join("; "));
    }
    let manifest = r.manifest.ok_or("the manifest could not be read")?;
    Ok(Ready {
        pin,
        grants,
        manifest,
    })
}

#[cfg(test)]
mod tests {
    use super::super::prepare::tests::{good, manifest, C, URL};
    use super::*;
    use std::fs;
    use tehas_core::plugin::enablement::Enablement;
    use tehas_core::plugin::state::State;

    fn settings(grants: &str) -> impl Fn(&str) -> String {
        let grants = grants.to_string();
        move |k: &str| match k {
            "TEHAS_PLUGINS" => format!("floorplan={URL}@{C}"),
            "TEHAS_PLUGIN_GRANTS_FLOORPLAN" => grants.clone(),
            _ => String::new(),
        }
    }

    #[test]
    fn a_plugin_is_ready_only_pinned_granted_built_and_unchanged() {
        let m = manifest(r#""product""#);
        let (home, mut x) = good("ready", &[("tehas-plugin.json", &m)]);
        let get = settings(&format!("{C} product"));
        let why = |x: &mut dyn Exec, get: &dyn Fn(&str) -> String| {
            ready(x, &home, get, "floorplan").err().unwrap_or_default()
        };
        assert_eq!(
            why(&mut x, &get),
            "it is unbuilt at its pin: run tehas update"
        );
        let mut s = State::new(Word::Ready, C);
        s.manifest_sha256 = Some(prepare::sha256(m.as_bytes()));
        prepare::write_state(&home, "floorplan", &s).unwrap();
        prepare::write_enablement(&home, "floorplan", &Enablement::on()).unwrap();
        let r = ready(&mut x, &home, &get, "floorplan").unwrap();
        assert_eq!(r.pin.commit, C);
        assert_eq!(r.manifest.label, "Floorplan");
        assert_eq!(
            why(&mut x, &settings(&format!("{} product", "f".repeat(40)))),
            "the grants are not for the pin"
        );
        assert_eq!(
            ready(&mut x, &home, &get, "other").err().as_deref(),
            Some("TEHAS_PLUGINS names no such plugin")
        );
        s.manifest_sha256 = Some("0".repeat(64));
        prepare::write_state(&home, "floorplan", &s).unwrap();
        assert!(why(&mut x, &get).starts_with("the manifest is not the one"));
        let held = State::refused(C, "the disk");
        prepare::write_state(&home, "floorplan", &held).unwrap();
        assert_eq!(why(&mut x, &get), "it is refused: the disk");
    }

    #[test]
    fn a_version_is_ready_at_its_granted_commit_and_not_without_one() {
        let m = manifest(r#""product""#);
        let (home, mut x) = good("ready-version", &[("tehas-plugin.json", &m)]);
        let mut s = State::new(Word::Ready, C);
        s.manifest_sha256 = Some(prepare::sha256(m.as_bytes()));
        prepare::write_state(&home, "floorplan", &s).unwrap();
        prepare::write_enablement(&home, "floorplan", &Enablement::on()).unwrap();
        let at = |grants: String| {
            move |k: &str| match k {
                "TEHAS_PLUGINS" => format!("floorplan={URL}@v1.2.0"),
                "TEHAS_PLUGIN_GRANTS_FLOORPLAN" => grants.clone(),
                _ => String::new(),
            }
        };
        let r = ready(&mut x, &home, &at(format!("{C} product")), "floorplan").unwrap();
        assert_eq!(r.pin.commit, C);
        let why = ready(&mut x, &home, &at(String::new()), "floorplan").err();
        assert_eq!(
            why.as_deref(),
            Some("v1.2.0 is not granted yet: run tehas plugin review floorplan")
        );
    }

    /// The record is the guard that keeps an off plugin's skills out of a
    /// chat: an off record, a dropped file and a file of another shape each
    /// refuse, and only a record of on lets the chat read it.
    #[test]
    fn only_a_record_that_reads_as_enabled_leaves_the_chat_ready() {
        let m = manifest(r#""product""#);
        let (home, mut x) = good("ready-records", &[("tehas-plugin.json", &m)]);
        let get = settings(&format!("{C} product"));
        let why = |x: &mut dyn Exec, get: &dyn Fn(&str) -> String| {
            ready(x, &home, get, "floorplan").err().unwrap_or_default()
        };
        let mut s = State::new(Word::Ready, C);
        s.manifest_sha256 = Some(prepare::sha256(m.as_bytes()));
        prepare::write_state(&home, "floorplan", &s).unwrap();
        let record = prepare::dir(&home, "floorplan").join("enablement.json");
        let keeps = "this host keeps it off: its enablement.json does not read as enabled";
        // No record at all: not taken for served.
        assert_eq!(why(&mut x, &get), keeps);
        // An off record, as the update step writes one for an off name.
        prepare::write_enablement(
            &home,
            "floorplan",
            &Enablement::off("named in TEHAS_PLUGINS_OFF"),
        )
        .unwrap();
        assert_eq!(why(&mut x, &get), keeps);
        // A file dropped to something unreadable: the same.
        fs::write(&record, "{ not a record\n").unwrap();
        assert_eq!(why(&mut x, &get), keeps);
        // And the record of on lets the chat read it again.
        prepare::write_enablement(&home, "floorplan", &Enablement::on()).unwrap();
        assert!(ready(&mut x, &home, &get, "floorplan").is_ok());
    }
}
