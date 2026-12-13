//! The cases of which entry runs, built only at the seam (plugin spec
//! 2.0.0, part 4.1; tehas-app/tehas-factory#4497): the gate's blessed
//! answer is the release's own, answered by the source at
//! [`WhichCase::with_blessing`], and the immutable id the gate passes is
//! the code host's own answer for the repository every entry of the
//! plugin names, derived at the code host by the gate itself, never
//! taken from the plugin, the manifest or the vetted list's text. Where
//! the host cannot ask the code host it passes none, and the seam
//! answers not blessed: a guess is never an answer, and a case built by
//! hand is never a way in. `WhichCase`'s fields are private, the seam is
//! its only constructor, and this module builds its case there and
//! nowhere else:
//!
//! ```compile_fail,E0451
//! use std::collections::BTreeMap;
//! use tehas_core::plugin::vetted::{Defaults, Pin, VettedList, WhichCase};
//!
//! fn hand_built<'a>(
//!     list: &'a VettedList,
//!     defaults: &'a Defaults,
//!     pins: &'a BTreeMap<String, Option<Pin>>,
//!     grants_given: &'a [String],
//! ) -> WhichCase<'a> {
//!     WhichCase {
//!         list,
//!         defaults,
//!         plugin: "review",
//!         blessed: true,
//!         pins,
//!         grants_given,
//!     }
//! }
//! ```
//!
//! So a hand built case does not compile, and the decision of
//! [`which_entry`] is reached from [`which`] alone. No program calls
//! `which` yet: the switch's caller of it arrives with the rest of the
//! plugin line (tehas-app/tehas-factory#4479); the laws of this module
//! hold the path that caller will run.

use std::collections::BTreeMap;
use tehas_core::plugin::vetted::{
    which_entry, AcceptedRecord, Blessing, Defaults, HoldReason, Pin, Policy, RepositoryAnswer,
    Running, VettedList, WhichCase,
};

/// The gate's read of the code host: the text the code host answers to
/// its repository read for the repository `asked`, owner and name; None
/// is what a host answers that cannot ask the code host. The answer's id
/// is read from this text alone, through
/// [`RepositoryAnswer::from_code_host`]: nothing a plugin, a manifest or
/// the vetted list says carries an id, and no other field of an answer
/// gives one.
pub type Host<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// What the host holds of a plugin when the switch opens: the list and
/// the defaults as the host holds them, the pins and the grants the
/// factory gave, and the release's [`Blessing`] source. The one bundle
/// [`which`] takes, so the case's every input arrives at the seam in one
/// hand and the gate's path keeps its inputs few.
#[derive(Clone, Debug)]
pub struct Held {
    /// The vetted list as the host holds it.
    pub list: VettedList,
    /// The release defaults as the host holds them.
    pub defaults: Defaults,
    /// The pins the host keeps, by plugin.
    pub pins: BTreeMap<String, Option<Pin>>,
    /// The grants the factory gave the plugin.
    pub grants_given: Vec<String>,
    /// The release's blessed list, the source of the mark.
    pub blessing: Blessing,
}

/// The repository the plugin's entries name: the vetted entry of the
/// list first, the release's default entries beside it. 4.1's one
/// repository per plugin makes them one; should they ever disagree, the
/// seam takes no blessed mark for a repository an entry of the plugin
/// does not name. None: the host holds no entry of the plugin, so there
/// is no repository to ask the code host for.
fn named<'a>(list: &'a VettedList, defaults: &'a Defaults, plugin: &str) -> Option<&'a str> {
    list.plugins
        .iter()
        .filter(|p| p.name == plugin)
        .filter_map(|p| p.vetted.as_ref())
        .map(|e| e.repo.as_str())
        .chain(
            defaults
                .entries
                .iter()
                .filter(|d| d.plugin == plugin)
                .map(|d| d.entry.repo.as_str()),
        )
        .next()
}

/// The immutable id the gate passes for a plugin: the gate's own read of
/// the code host for the repository the plugin's entries name, read by
/// [`RepositoryAnswer::from_code_host`] alone, which ties the id to the
/// repository asked and to the code host's own name for it. None when
/// the host holds no entry to name a repository, when it cannot ask the
/// code host, or when the answer it gets does not read: the seam then
/// says not blessed, and a guess is never an answer.
pub fn answer(held: &Held, plugin: &str, host: &Host<'_>) -> Option<RepositoryAnswer> {
    let asked = named(&held.list, &held.defaults, plugin)?;
    let text = host(asked)?;
    RepositoryAnswer::from_code_host(asked, &text).ok()
}

/// The gate's decision of which entry runs (4.1, the one rule read at
/// the seam): the case is built by [`WhichCase::with_blessing`], the
/// only constructor, from [`Held`] — the list and the defaults as the
/// host holds them, the pins and the grants the factory gave, the
/// release's [`Blessing`] source — and the code host's
/// [`RepositoryAnswer`] for the
/// repository the entries name — or none, when the host cannot ask. This
/// is the only place in the gate a case is built, and the only way the
/// decision of [`which_entry`] is reached: `blessed` is set by the
/// source there and never written here, so a hand built case cannot
/// reach the decision — the fields are private and the literal above
/// this module does not compile. `revoked`, `supports` and `accepted`
/// are the core's inputs, as the rule takes them.
pub fn which(
    held: &Held,
    plugin: &str,
    host: &Host<'_>,
    revoked: &dyn Fn(&str, &str) -> bool,
    supports: &dyn Fn(&Policy) -> bool,
    accepted: &AcceptedRecord,
) -> Result<Running, HoldReason> {
    let repository = answer(held, plugin, host);
    let case = WhichCase::with_blessing(
        &held.list,
        &held.defaults,
        plugin,
        repository.as_ref(),
        &held.pins,
        &held.grants_given,
        &held.blessing,
    );
    which_entry(&case, revoked, supports, accepted)
}

#[cfg(test)]
#[path = "entries_tests.rs"]
mod tests;
