//! The one exception of the vet: the grant `cycle-lend`, which the
//! shipped entry holds by hand because the manifest of the pinned plugin
//! does not ask for it yet. The plugin's own ask is
//! tehas-app/tehas-plugin-github#371. Once a manifest asks for the grant,
//! [`outlived`] fails every vet until this module is taken out.
//!
//! The exception is one exact entry, not a rule that lets things by: the
//! asset's own entry with the grant on the rows of [`ROWS`], bound to the
//! permissions of [`tehas_adapter_api::stamp::lent`]. Any other entry is
//! vetted as if the exception were not here.

use std::collections::BTreeMap;
use tehas_core::plugin::vetted::Entry;
use tehas_ports::{Class, Exact};

const GRANT: &str = "cycle-lend";

/// The ask that ends the exception.
const CURE: &str = "tehas-app/tehas-plugin-github#371";

/// One row that may hold the grant, by its upstream, its verb, its
/// credential and all the port methods it answers.
struct Row {
    origin: &'static str,
    method: &'static str,
    credential: Class,
    methods: &'static [&'static str],
}

/// The two rows of a mint: the read that finds the installation, and the
/// write that makes the token.
const ROWS: [Row; 2] = [
    Row {
        origin: "api",
        method: "GET",
        credential: Class::App,
        methods: &["credentials.mint", "credentials.app"],
    },
    Row {
        origin: "api",
        method: "POST",
        credential: Class::App,
        methods: &["credentials.mint"],
    },
];

impl Row {
    fn is(&self, row: &Exact) -> bool {
        row.origin == self.origin
            && row.method == self.method
            && row.credential == self.credential
            && row.methods == self.methods
    }
}

/// How an entry holds the grant.
pub enum Held {
    /// On no row.
    Not,
    /// On the rows of [`ROWS`] alone, as the factory lends it: the
    /// asset's own entry with the same grant on the same rows.
    AsLent(Box<Entry>),
    /// In any other way.
    Otherwise,
}

/// How `current`, the entry of the list, holds the grant, beside the
/// entry the asset gives.
pub fn held(current: &Entry, own: &Entry) -> Held {
    let holding: Vec<&Exact> = rows(current).iter().filter(|r| holds(r)).collect();
    if holding.is_empty() {
        return Held::Not;
    }
    let lent = lent();
    let as_lent = holding.len() == ROWS.len()
        && ROWS.iter().all(|row| {
            holding
                .iter()
                .any(|r| row.is(r) && r.grants.as_ref().and_then(|g| g.get(GRANT)) == Some(&lent))
        });
    if !as_lent {
        return Held::Otherwise;
    }
    let mut with = own.clone();
    let Some(reach) = &mut with.reach else {
        return Held::Otherwise;
    };
    for row in &ROWS {
        let mut places = reach.exact.iter_mut().filter(|r| row.is(r));
        let (Some(place), None) = (places.next(), places.next()) else {
            return Held::Otherwise;
        };
        let Some(grants) = &mut place.grants else {
            return Held::Otherwise;
        };
        grants.insert(GRANT.to_string(), lent.clone());
    }
    Held::AsLent(Box::new(with))
}

/// The refusal of an exception that is no longer needed: the manifest
/// asks for the grant itself, on whatever row and at whatever level.
pub fn outlived(own: &Entry, tag: &str) -> Option<String> {
    rows(own).iter().any(holds).then(|| {
        format!(
            "the manifest of {} asks for {GRANT} itself, so the exception for that grant must go: \
             take console/xtask/src/adapter_vet/lend.rs and its calls out ({CURE})",
            super::escaped(tag)
        )
    })
}

/// What the log says when the exception was used.
pub fn used(tag: &str) -> String {
    format!(
        "exception used: the entry holds the grant {GRANT}, which the manifest of {} does not ask \
         for yet; it stands on the {} rows of the mint alone, with exactly the permissions the \
         factory lends, until the plugin asks for it itself ({CURE})",
        super::escaped(tag),
        ROWS.len()
    )
}

/// Why `--write` stops at a grant it may not keep and will not delete.
pub fn unkept() -> String {
    format!(
        "entry.reach holds {GRANT} other than the exception allows, on the {} rows of the mint \
         alone and with exactly the permissions the factory lends; nothing was written: mend the \
         grant or take it out by hand ({CURE})",
        ROWS.len()
    )
}

fn rows(entry: &Entry) -> &[Exact] {
    entry.reach.as_ref().map_or(&[], |r| &r.exact)
}

fn holds(row: &Exact) -> bool {
    row.grants.as_ref().is_some_and(|g| g.contains_key(GRANT))
}

/// The grant's permissions, from the factory's own lend table.
fn lent() -> BTreeMap<String, String> {
    tehas_adapter_api::stamp::lent(false)
        .iter()
        .map(|(name, level)| (name.to_string(), level.to_string()))
        .collect()
}
