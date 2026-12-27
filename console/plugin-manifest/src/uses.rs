//! What one view of a plugin reads and may ask to be done: the part of the
//! plugin's asks that the view uses. The names are a proposal of the plugin
//! standard and may change, so this module alone knows what a name means.

use crate::manifest::{Action, Manifest};

/// Who answers a read or takes an act.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    Industry,
    Factory,
    /// The plugin itself: an output of its run, or an action of it.
    Own,
}

impl Source {
    /// The word of `from`.
    pub fn word(self) -> &'static str {
        match self {
            Source::Industry => "industry",
            Source::Factory => "factory",
            Source::Own => "self",
        }
    }
}

/// One entry of a view's `reads` or `acts`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Use {
    pub name: String,
    pub from: Source,
}

/// One act, with the words the plugin gives its button.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Act {
    pub of: Use,
    pub label: String,
}

/// What a view uses.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Uses {
    /// None: the manifest does not say, as number 2 cannot.
    pub reads: Option<Vec<Use>>,
    pub acts: Vec<Act>,
}

/// The ask that covers an act. None: no ask does yet.
fn act_ask(act: &Use) -> Option<String> {
    match act.from {
        Source::Own => Some(format!("action:{}", act.name)),
        Source::Industry | Source::Factory => None,
    }
}

/// What each view of `m` uses at the grants `granted`. A manifest of number
/// 2 ties no action to a view, so every view has every granted action.
pub fn uses(m: &Manifest, granted: &[String]) -> Uses {
    let act = |a: &Action| Act {
        of: Use {
            name: a.id.clone(),
            from: Source::Own,
        },
        label: a.label.clone(),
    };
    let covered = |a: &Act| act_ask(&a.of).is_some_and(|ask| granted.contains(&ask));
    Uses {
        reads: None,
        acts: m.actions.iter().map(act).filter(covered).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{self, Grant};

    fn two_actions() -> Manifest {
        let text = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "timeout": 60, "driver": "dist/driver/main.js",
            "asks": ["view:host", "action:refresh", "action:clear"],
            "views": [{"id": "host", "entry": "dist/view/index.html", "open": "dock"}],
            "actions": {"clear": {"label": "Clear"}, "refresh": {"label": "Refresh"}}}"#;
        crate::manifest::read(text.as_bytes(), "demo").unwrap()
    }

    fn named(granted: &[&str]) -> Vec<(String, Source, String)> {
        let granted: Vec<String> = granted.iter().map(|w| w.to_string()).collect();
        let of = uses(&two_actions(), &granted).acts;
        of.into_iter()
            .map(|a| (a.of.name, a.of.from, a.label))
            .collect()
    }

    /// Not declared is not the same as reads nothing.
    #[test]
    fn number_two_declares_no_reads() {
        assert_eq!(uses(&two_actions(), &[]).reads, None);
    }

    #[test]
    fn number_two_has_each_granted_action_as_an_act_of_its_own() {
        let act = |id: &str, label: &str| (id.to_string(), Source::Own, label.to_string());
        assert_eq!(
            named(&["view:host", "action:clear", "action:refresh"]),
            [act("clear", "Clear"), act("refresh", "Refresh")]
        );
        assert_eq!(
            named(&["view:host", "action:refresh"]),
            [act("refresh", "Refresh")]
        );
        assert_eq!(named(&["view:host", "refresh", "view:refresh"]), []);
    }

    /// The word an act needs is one of the list, and a grants line takes it.
    #[test]
    fn an_act_of_the_plugin_needs_the_ask_of_its_action() {
        let of = |from| Use {
            name: "refresh".to_string(),
            from,
        };
        let ask = act_ask(&of(Source::Own)).unwrap();
        assert_eq!(ask, "action:refresh");
        assert_eq!(words::row(&ask).map(|w| w.grant), Some(Grant::Given));
        assert_eq!(act_ask(&of(Source::Factory)), None);
        assert_eq!(act_ask(&of(Source::Industry)), None);
    }

    #[test]
    fn a_source_is_said_by_its_word() {
        let all = [Source::Industry, Source::Factory, Source::Own];
        assert_eq!(all.map(Source::word), ["industry", "factory", "self"]);
    }
}
