//! The operations of the console, one module per subject. The console in
//! ../src declares none of them and takes each from here.

pub mod account;
pub mod checkout;
pub mod clean;
pub mod config;
pub mod curl;
pub mod disk;
pub mod edge;
pub mod freeze;
pub mod github;
pub mod health;
pub mod holds;
pub mod host_message;
pub mod ids;
mod instance_file;
pub mod mcp;
pub mod operator;
mod own_files;
pub mod plugin;
pub mod poll_timer;
pub mod read_cert;
pub mod read_key;
pub mod read_serve;
pub mod rukas;
pub mod sandbox;
pub mod settings;
pub mod setup;
pub mod shipped;
pub mod slice;
pub mod stop;
pub mod store;
pub mod supervise;
pub mod tidy;
pub mod update;

use tehas_core::jq;

/// The answer for one asset of a signing repository's newest release: its
/// bytes, or the reason there are none. The update's caller brings it, as
/// it brings the network.
type ListFetch = dyn Fn(&str, &str) -> Result<Vec<u8>, NoAsset>;

/// Why an asset did not come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoAsset {
    /// The newest release has no such file.
    NotThere,
    /// Anything else, in its own words.
    Failed(String),
}

/// The answer for a fetched list and bundle against the identities the
/// release allows: nothing, or the check that refused the pair.
type ListCheck =
    dyn Fn(&[u8], &[u8], &[tehas_core::plugin::vetted::AllowedIdentity]) -> Result<(), String>;
