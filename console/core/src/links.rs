//! `mcp/links.json`: where a person opens the issues and the changes that the
//! sessions snapshot beside it names. The host writes it, for the read interface,
//! whose server has no way to the code host's adapter. A number that is not in it
//! has no link.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FILE: &str = "links.json";
/// The most bytes of the file that are read.
pub const BOUND: u64 = 4 << 20;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Links {
    /// The repository, `owner/name`, that the links are of.
    pub repo: String,
    pub issues: BTreeMap<u64, String>,
    pub changes: BTreeMap<u64, String>,
}

impl Links {
    /// What the file holds, None for one that does not read whole.
    pub fn read(text: &[u8]) -> Option<Links> {
        serde_json::from_slice(text).ok()
    }

    pub fn text(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("links serialise")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The harm: half a file is taken for a whole one, and links are missing that no
    /// one misses.
    #[test]
    fn a_file_that_lacks_a_part_does_not_read() {
        let of = |n: u64| BTreeMap::from([(n, format!("https://good.test/{n}"))]);
        let links = Links {
            repo: "acme/widget".to_string(),
            issues: of(7),
            changes: of(8),
        };
        let text = links.text();
        assert_eq!(Links::read(&text), Some(links));
        assert_eq!(Links::read(&text[..text.len() - 1]), None);
        for part in ["repo", "issues", "changes"] {
            let mut all: serde_json::Value = serde_json::from_slice(&text).unwrap();
            all.as_object_mut().unwrap().remove(part).unwrap();
            assert_eq!(Links::read(all.to_string().as_bytes()), None, "{part}");
        }
    }
}
