//! Grants by label are pinned to the label's identity.
//!
//! A label event names a label by its current name, so an account that may
//! manage the repository's labels could rename another label a person applied
//! to `tehas:ready`, and the person's old application would read as an
//! approval. The pins keep the GitHub node id of each granting `tehas:` label
//! in `$TEHAS_HOME/state/labels`, one `<name>\t<node id>` line each, and an
//! application of a granting label counts only when its label is the pinned
//! one.
//!
//! `tehas labels` makes the labels and then pins each granting one it finds
//! with no pin (`pin_made`), so a host that ran it has a pin for every
//! granting label. The poll never pins and never writes the file: with no
//! file no label grants, and each poll says so until a person runs
//! `tehas labels`.
//!
//! The poll's step here settles the pins and judges the repository's current
//! `tehas:` labels against them: a granting label whose id is not the pinned
//! one, or that has no pin, is refused this poll, and the poll says so. Which
//! application credits an approval is `tehas_core::credit`'s, judged on the
//! pins this step returns: each event's label id against the pin and both
//! reads of the repository's labels.
//!
//! A file that is there and cannot be read (a link, a file tehas may not
//! read, a line of another shape) refuses every granting label each poll
//! until a person repairs it, and the poll never writes over it.
//!
//! A person who deletes and recreates a `tehas:` label removes its line from
//! the file and runs `tehas labels`, which pins the label as it now is.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use tehas_core::credit::PinState;
use tehas_core::label_pins::{granting, load, Pins, Record, FILE, GRANTING};

/// The line of a poll that finds no pins.
const NO_PINS: &str = "no label pins in state/labels: run tehas labels";

/// What judging a poll's current labels found.
#[derive(Debug, Default, PartialEq)]
struct Judged {
    /// The granting labels whose current id is not the pinned one.
    refused: BTreeSet<String>,
    /// One line for each refusal.
    said: Vec<String>,
}

/// Judges the current labels of the snapshot `snap` (`tehas_labels`)
/// against the kept `pins`.
fn judge(pins: &Pins, snap: &Value) -> Judged {
    let mut j = Judged::default();
    let current = snap.get("tehas_labels").and_then(Value::as_array);
    for l in current.into_iter().flatten() {
        let (Some(name), Some(id)) = (
            l.get("name").and_then(Value::as_str),
            l.get("id").and_then(Value::as_str),
        ) else {
            continue;
        };
        if !granting(name) || id.is_empty() {
            continue;
        }
        match pins.get(name) {
            None => {
                j.refused.insert(name.to_string());
                j.said.push(format!(
                    "refused: the label {name} ({id}) has no pin in {FILE}: no application of it counts until a person pins it (see tehas labels)"
                ));
            }
            Some(p) if p != id => {
                j.refused.insert(name.to_string());
                j.said.push(format!(
                    "refused: the label {name} is not the one pinned in {FILE} (pinned {p}, now {id}): no application of it counts"
                ));
            }
            Some(_) => {}
        }
    }
    // A pinned label the read did not name (gone, or pushed off the page by
    // other labels), or every pinned label when the labels could not be
    // read, is refused this poll.
    let named: BTreeSet<&str> = current
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("name").and_then(Value::as_str))
        .collect();
    for name in pins.keys() {
        if granting(name) && !named.contains(name.as_str()) && j.refused.insert(name.clone()) {
            j.said.push(format!(
                "refused: the pinned label {name} was not among the labels this poll read: no application of it counts this poll"
            ));
        }
    }
    j
}

/// The poll's step: judges the current labels against the pins. The lines
/// to log, the labels refused this poll, and the pins as read, which credit
/// judges on. With no pins, or pins that cannot be read, every granting
/// label is refused, and nothing is written.
pub fn settle(home: &Path, snap: &Value) -> (Vec<String>, Vec<String>, PinState) {
    let loaded = load(home);
    let all = || {
        let all: BTreeSet<String> = GRANTING.iter().map(|l| l.to_string()).collect();
        all.into_iter().collect::<Vec<_>>()
    };
    let j = match &loaded {
        Ok(Record::Absent) => {
            return (
                vec![format!("WARN: {NO_PINS}")],
                all(),
                PinState::of(&loaded),
            )
        }
        Err(u) => return (vec![format!("WARN: {u}")], all(), PinState::of(&loaded)),
        Ok(Record::Kept(p)) => judge(p, snap),
    };
    (
        j.said,
        j.refused.into_iter().collect(),
        PinState::of(&loaded),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use tehas_core::home::Home;
    use tehas_core::testdir::TestDir;

    fn snap(labels: Value, events: Value) -> Value {
        json!({"tehas_labels": labels, "issues": {"7": {"events": events}}})
    }

    fn ready(id: &str, by: &str) -> Value {
        json!({"event": "labeled", "label": {"name": "tehas:ready", "id": id},
            "actor": {"login": by}, "created_at": "2026-10-02T00:00:00Z"})
    }

    fn actor(s: &Value) -> &str {
        s.pointer("/issues/7/events/0/actor/login")
            .and_then(Value::as_str)
            .unwrap()
    }

    #[test]
    fn settle_keeps_new_pins_unless_dry_and_reads_them_back() {
        let d = TestDir::new("pins");
        fs::create_dir_all(Home::new(d.path()).state_dir()).unwrap();
        // With no file the poll pins nothing, writes nothing, and every
        // granting label is refused.
        let s = snap(json!([{"name": "tehas:ready", "id": "LA_real"}]), json!([]));
        let (said, refused, _) = settle(d.path(), &s);
        assert_eq!(said, [format!("WARN: {NO_PINS}")]);
        assert_eq!(refused.len(), GRANTING.len());
        assert!(!d.path().join(FILE).exists());
        let kept = Pins::from([("tehas:ready".into(), "LA_real".into())]);
        tehas_core::label_pins::save(d.path(), &kept).unwrap();
        let (said, refused, _) = settle(d.path(), &s);
        assert!(said.is_empty() && refused.is_empty(), "{said:?}");
        assert_eq!(load(d.path()).unwrap().pins()["tehas:ready"], "LA_real");
        let s = snap(json!([{"name": "tehas:ready", "id": "LA_new"}]), json!([]));
        let (said, refused, _) = settle(d.path(), &s);
        assert_eq!(refused, vec!["tehas:ready".to_string()]);
        assert!(said[0].contains("pinned LA_real, now LA_new"));
        assert_eq!(load(d.path()).unwrap().pins()["tehas:ready"], "LA_real");
    }

    #[test]
    fn with_no_file_a_poll_that_read_the_labels_writes_it_even_empty() {
        let d = TestDir::new("pins-empty");
        fs::create_dir_all(Home::new(d.path()).state_dir()).unwrap();
        // Labels read or not, the poll writes no file.
        settle(d.path(), &json!({}));
        assert!(!d.path().join(FILE).exists());
        settle(d.path(), &snap(json!([]), json!([])));
        assert!(!d.path().join(FILE).exists());
        // An empty file: a label that appears is not pinned.
        tehas_core::label_pins::save(d.path(), &Pins::new()).unwrap();
        let s = snap(json!([{"name": "tehas:ready", "id": "LA_late"}]), json!([]));
        let (said, refused, _) = settle(d.path(), &s);
        assert_eq!(refused, vec!["tehas:ready".to_string()]);
        assert!(said[0].contains("has no pin"));
        assert!(load(d.path()).unwrap().pins().is_empty());
    }

    const READY: &str = GRANTING[0];

    /// Each way the file can be there and not be read, made in the state
    /// dir of a home. Permission denied only where a file of mode 000
    /// cannot be read (not root).
    type Case = (&'static str, fn(&Path));

    fn unreadable_cases() -> Vec<Case> {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let mut cases: Vec<Case> = vec![
            ("a dangling link", |h| {
                symlink(h.join("gone"), h.join(FILE)).unwrap()
            }),
            ("a live link", |h| {
                fs::write(h.join("elsewhere"), format!("{READY}\tLA_real\n")).unwrap();
                symlink(h.join("elsewhere"), h.join(FILE)).unwrap();
            }),
            ("a line of another shape", |h| {
                fs::write(h.join(FILE), format!("{READY}\tLA_real\nnot a pin\n")).unwrap()
            }),
        ];
        let probe = TestDir::new("pins-probe");
        let f = probe.path().join("f");
        fs::write(&f, "x").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&f).is_err() {
            cases.push(("permission denied", |h| {
                fs::write(h.join(FILE), format!("{READY}\tLA_real\n")).unwrap();
                fs::set_permissions(h.join(FILE), fs::Permissions::from_mode(0o000)).unwrap();
            }));
        }
        cases
    }

    // CRLF line ends, spaces or tabs after an id and blank lines: the poll
    // reads the same pins, alice's application counts, and the file is left
    // as it is, since a poll that pins nothing writes nothing.
    #[test]
    fn pins_with_trailing_damage_are_used_as_they_are() {
        for text in [
            "{R}\tLA_real\r\n",
            "{R}\tLA_real \t\n",
            "\n\n{R}\tLA_real\n\n",
        ] {
            let text = text.replace("{R}", READY);
            for _ in 0..2 {
                let d = TestDir::new("pins-lenient");
                fs::create_dir_all(d.path().join(FILE).parent().unwrap()).unwrap();
                fs::write(d.path().join(FILE), &text).unwrap();
                let s = snap(
                    json!([{"name": READY, "id": "LA_real"}]),
                    json!([ready("LA_real", "alice")]),
                );
                let (said, refused, _) = settle(d.path(), &s);
                assert!(said.is_empty() && refused.is_empty(), "{text:?}: {said:?}");
                assert_eq!(actor(&s), "alice", "{text:?}");
                assert_eq!(fs::read_to_string(d.path().join(FILE)).unwrap(), text);
            }
        }
    }

    // The label read is the pinned one, and alice's application of it would
    // count: with pins that cannot be read it counts for nothing, every
    // granting label is refused, and the file is as it was.
    #[test]
    fn pins_that_cannot_be_read_refuse_every_granting_label_and_are_not_written() {
        for (why, make) in unreadable_cases() {
            for _ in 0..2 {
                let d = TestDir::new("pins-unreadable");
                fs::create_dir_all(d.path().join(FILE).parent().unwrap()).unwrap();
                make(d.path());
                let link = fs::read_link(d.path().join(FILE)).ok();
                let size = |p: &Path| fs::symlink_metadata(p).unwrap().len();
                let was = (link.clone(), size(&d.path().join(FILE)));
                let s = snap(
                    json!([{"name": READY, "id": "LA_real"}]),
                    json!([ready("LA_real", "alice")]),
                );
                let (said, refused, _) = settle(d.path(), &s);
                let mut all: Vec<String> = GRANTING.iter().map(|l| l.to_string()).collect();
                all.sort();
                assert_eq!(refused, all, "{why}");
                assert_eq!(said.len(), 1, "{why}: {said:?}");
                assert!(
                    said[0]
                        .starts_with(&format!("WARN: the label pins in {FILE} cannot be read (")),
                    "{why}: {said:?}"
                );
                assert!(said[0].contains("run tehas labels"), "{why}");
                let now = (
                    fs::read_link(d.path().join(FILE)).ok(),
                    size(&d.path().join(FILE)),
                );
                assert_eq!(now, was, "{why}");
                assert!(!d.path().join(FILE).with_extension("new").exists(), "{why}");
                if link.is_none() {
                    use std::os::unix::fs::PermissionsExt;
                    let f = d.path().join(FILE);
                    let m = fs::metadata(&f).unwrap().permissions().mode();
                    fs::set_permissions(&f, fs::Permissions::from_mode(0o600)).unwrap();
                    let text = fs::read_to_string(&f).unwrap();
                    fs::set_permissions(&f, fs::Permissions::from_mode(m)).unwrap();
                    assert!(text.starts_with(&format!("{READY}\tLA_real\n")), "{why}");
                }
                if why == "a live link" {
                    assert_eq!(
                        fs::read_to_string(d.path().join("elsewhere")).unwrap(),
                        format!("{READY}\tLA_real\n")
                    );
                }
            }
        }
    }
}
