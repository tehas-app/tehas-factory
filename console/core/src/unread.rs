//! The fields of the read interface's status that the factory could not read.
//! Whoever finds a field empty also knows whether its source was read: the
//! health run writes the names under `checks.unknown` of `live/health.json`,
//! and the read server leaves a named field out. Without the name, an empty
//! list of cycles reads as an idle factory.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The key of the health file's checks: a list of [`Field`], there only when
/// it is not empty.
pub const KEY: &str = "unknown";

/// A field that would say none, nought or an old value when its source could
/// not be read. A field that has a word of its own for that, such as `limit`,
/// is not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Field {
    Output,
    Queue,
    Cycles,
    Demand,
    Harness,
    Manager,
    Hold,
    Held,
}

/// Each name once, in the order above.
pub type Unread = BTreeSet<Field>;
