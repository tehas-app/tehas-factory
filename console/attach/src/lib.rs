//! The attachment library: the taking of the files the site lists
//! ([`take`]) and the versioned manifest.json of a cycle's files
//! ([`manifest`]). The attach program (src/main.rs), the dispatcher, the
//! console and the cycle supervisor write manifests through it. Which links
//! a text holds is the site's own word, asked on the blueprints port; this
//! library holds no link rule and fetches nothing on its own word.
//!
//! Kept for the 2.1 plugins as well: the lab and `given` plugins take it
//! (host/docs/contract.md, the Kept table).

pub mod comments;
pub mod given;
pub mod manifest;
pub mod plugin_files;
pub mod sniff;
pub mod take;
pub mod unpack;
pub mod zip;

#[cfg(test)]
mod given_tests;
#[cfg(test)]
mod take_tests;
#[cfg(test)]
mod tests;
