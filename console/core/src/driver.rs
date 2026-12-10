//! The driver a cycle runs. One type for `tehas work --driver`, `TEHAS_DRIVER`,
//! the `driver` of an approval record, the labels that choose a driver for one
//! issue and the runner's verb, so these cannot drift apart.

use serde_json::Value;

/// A record's `driver_by` when the host's default chose lean, not a
/// person's label. A label's choice writes no `driver_by`.
pub const BY_DEFAULT: &str = "default";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Classic,
    Lean,
}

impl Driver {
    pub const ALL: [Driver; 2] = [Driver::Classic, Driver::Lean];

    /// The word of `--driver`, `TEHAS_DRIVER` and a record's `driver`.
    pub const fn word(self) -> &'static str {
        match self {
            Driver::Classic => "classic",
            Driver::Lean => "lean",
        }
    }

    /// The driver a word names, exactly as [`Driver::word`] spells it.
    pub fn named(word: &str) -> Option<Driver> {
        Driver::ALL.into_iter().find(|d| d.word() == word)
    }

    /// The runner's verb.
    pub const fn verb(self) -> &'static str {
        match self {
            Driver::Classic => "work-classic",
            Driver::Lean => "work-lean",
        }
    }

    /// The label that chooses this driver for one issue.
    pub const fn label(self) -> &'static str {
        match self {
            Driver::Classic => "tehas:classic",
            Driver::Lean => "tehas:lean",
        }
    }

    /// The flags of a run that this driver's verb never takes, in any release
    /// of the runner. Tehas passing one is a fault of tehas, not of the image.
    pub const fn never_takes(self) -> &'static [&'static str] {
        match self {
            Driver::Classic => &[],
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

    /// The driver a record binds: since 2.2 a record that names none is
    /// lean, and so is a record that is no object. Lean is the only driver,
    /// and every 2.2 start writes its driver: a record that names none is an
    /// old one, and old records run lean now. None for one this tehas does
    /// not know, which never runs as classic. `classic` names Classic
    /// through 2.x as an inert word, kept for the classic start a person can
    /// still ask for.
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
        assert_eq!(Driver::named("classic"), Some(Driver::Classic));
        for bad in ["Lean", "", " lean", "work-lean", "both"] {
            assert_eq!(Driver::named(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_driver_is_a_verb_of_the_runner_and_a_label() {
        assert_eq!(Driver::Classic.verb(), "work-classic");
        assert_eq!(Driver::Lean.verb(), "work-lean");
        assert_eq!(Driver::Classic.label(), "tehas:classic");
        assert_eq!(Driver::Lean.label(), "tehas:lean");
    }

    #[test]
    fn lean_never_takes_a_restart_and_classic_takes_every_flag() {
        assert_eq!(Driver::Lean.never_takes(), &["--restart"]);
        assert!(Driver::Classic.never_takes().is_empty());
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
    fn a_record_with_no_driver_is_lean_and_an_unknown_one_is_none() {
        assert_eq!(
            Driver::of_record(&json!({"driver": "lean"})),
            Some(Driver::Lean)
        );
        assert_eq!(
            Driver::of_record(&json!({"driver": "classic"})),
            Some(Driver::Classic)
        );
        // A record that names none is one from before 2.2 wrote drivers:
        // it runs lean now, the owner's ruling for 2.2.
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
