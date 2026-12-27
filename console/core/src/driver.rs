//! The driver a cycle runs. One type for `tehas work --driver`, `TEHAS_DRIVER`,
//! the `driver` of an approval record, the label that chooses a driver for one
//! issue and the runner's verb, so these cannot drift apart. Lean has been
//! the only driver since 2.4; the old driver keeps its name in the rules file,
//! the contract and the labels as an inert word, refused wherever it is read.

use serde_json::Value;

/// A record's `driver_by` when the host's default chose lean, not a
/// person's label. A label's choice writes no `driver_by`.
pub const BY_DEFAULT: &str = "default";

/// The word of the driver that was, kept through 2.x as an inert name in the
/// rules file and the usage. A `TEHAS_DRIVER` line, a `--driver` flag or a
/// record that names it is refused with the line that lean is the only driver.
pub const CLASSIC_WORD: &str = "classic";

/// The label that carried that word, kept as an inert name through 2.x: the
/// poll reads it only to refuse it, so that `tehas labels` leaves it alone and
/// a live issue carrying it says why nothing starts.
pub const CLASSIC_LABEL: &str = "tehas:classic";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Lean,
}

impl Driver {
    pub const ALL: [Driver; 1] = [Driver::Lean];

    /// The word of `--driver`, `TEHAS_DRIVER` and a record's `driver`.
    pub const fn word(self) -> &'static str {
        match self {
            Driver::Lean => "lean",
        }
    }

    /// The driver a word names, exactly as [`Driver::word`] spells it. The
    /// inert [`CLASSIC_WORD`] names none.
    pub fn named(word: &str) -> Option<Driver> {
        Driver::ALL.into_iter().find(|d| d.word() == word)
    }

    /// The runner's verb.
    pub const fn verb(self) -> &'static str {
        match self {
            Driver::Lean => "work-lean",
        }
    }

    /// The label that chooses this driver for one issue.
    pub const fn label(self) -> &'static str {
        match self {
            Driver::Lean => "tehas:lean",
        }
    }

    /// The flags this driver's verb is never to be given by tehas. The runner
    /// has taken --restart since 2.0, but it supersedes a record that a fresh
    /// clone never holds, so tehas passing one is a fault of tehas, not of the
    /// image.
    pub const fn never_takes(self) -> &'static [&'static str] {
        match self {
            Driver::Lean => &["--restart"],
        }
    }

    /// The instance's default driver, of the value of `TEHAS_DRIVER`: lean,
    /// whatever it is. An explicit line of classic is refused by both the
    /// core load and the dispatcher's settings, so this can no longer be
    /// given one; what reaches it is an unset value, an empty one, and the
    /// word lean, and all resolve to lean.
    pub const fn default_of(_setting: &str) -> Driver {
        Driver::Lean
    }

    /// The driver a record binds: since 2.4 a record that names none is
    /// lean, and so is a record that is no object. Lean is the only driver,
    /// and every start since 2.4 writes its driver: a record that names none is an
    /// old one, and old records run lean now. None for one this tehas does
    /// not know, and for the inert [`CLASSIC_WORD`] too: a record that names
    /// the old driver runs nothing, and the reader of the record refuses it
    /// with that line.
    pub fn of_record(record: &Value) -> Option<Driver> {
        match record.get("driver") {
            None | Some(Value::Null) | Some(Value::Bool(false)) => Some(Driver::Lean),
            Some(Value::String(s)) if s.is_empty() => Some(Driver::Lean),
            Some(Value::String(s)) => Driver::named(s),
            Some(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_driver_is_named_by_its_word_only() {
        for d in Driver::ALL {
            assert_eq!(Driver::named(d.word()), Some(d));
        }
        assert_eq!(Driver::named("lean"), Some(Driver::Lean));
        // The old driver's word is inert: it names nothing, and a reader of
        // a setting or a record refuses the line that carries it.
        assert_eq!(Driver::named(CLASSIC_WORD), None);
        for bad in ["Lean", "", " lean", "work-lean", "both"] {
            assert_eq!(Driver::named(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_driver_is_a_verb_of_the_runner_and_a_label() {
        assert_eq!(Driver::Lean.verb(), "work-lean");
        assert_eq!(Driver::Lean.label(), "tehas:lean");
    }

    #[test]
    fn the_driver_never_takes_a_restart() {
        assert_eq!(Driver::Lean.never_takes(), &["--restart"]);
    }

    #[test]
    fn the_default_resolves_to_lean_for_every_value_the_setting_can_have() {
        // An explicit line of classic never reaches here: both settings
        // loads refuse it. Every value left is lean.
        for value in ["", "lean", "classic", "Lean", "work-lean"] {
            assert_eq!(Driver::default_of(value), Driver::Lean, "{value}");
        }
    }

    #[test]
    fn a_record_with_no_driver_is_lean_and_an_old_or_unknown_one_is_none() {
        assert_eq!(
            Driver::of_record(&json!({"driver": "lean"})),
            Some(Driver::Lean)
        );
        // The old driver's word is inert: a record that names it runs
        // nothing, and the reader of the record refuses it with the line of the only driver.
        assert_eq!(Driver::of_record(&json!({"driver": CLASSIC_WORD})), None);
        // A record that names none is of a start from before 2.4, when
        // each start began to name its driver: it runs lean now.
        for no in [
            json!({}),
            json!({"driver": null}),
            json!({"driver": false}),
            json!({"driver": ""}),
        ] {
            assert_eq!(Driver::of_record(&no), Some(Driver::Lean), "{no}");
        }
        for odd in [
            json!({"driver": "other"}),
            json!({"driver": "Lean"}),
            json!({"driver": 1}),
            json!({"driver": true}),
        ] {
            assert_eq!(Driver::of_record(&odd), None, "{odd}");
        }
    }

    #[test]
    fn a_record_of_an_odd_shape_is_read_as_before() {
        // A record that is no object names no driver, and a record that names
        // none is lean; a driver of no word is none, and never runs.
        for no in [json!(null), json!(["lean"]), json!("lean"), json!(7)] {
            assert_eq!(Driver::of_record(&no), Some(Driver::Lean), "{no}");
        }
        for odd in [
            json!({"driver": 0}),
            json!({"driver": []}),
            json!({"driver": {"word": "lean"}}),
            json!({"driver": 1.5}),
        ] {
            assert_eq!(Driver::of_record(&odd), None, "{odd}");
        }
        assert_eq!(
            Driver::of_record(&json!({"driver": "lean", "how": 7})),
            Some(Driver::Lean)
        );
    }
}
