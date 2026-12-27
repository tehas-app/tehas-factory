//! The port of the server the agents' models answer from: which models an
//! endpoint offers, and whether one of them reads a picture.
//!
//! A plugin's `model.chat` call still asks the same server beside this
//! port, in the core's `plugin::modelcall`, with a body and limits of its
//! own. It is to follow, as a method here.

use std::fmt;

/// One address models answer at.
#[derive(Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ModelEndpoint {
    /// The base address, as the host's model list writes it.
    pub url: String,
    /// The key as the list writes it: a word, or the name of the variable
    /// that holds the token. The adapter reads the variable, so no token
    /// passes through the port.
    pub key: String,
}

impl ModelEndpoint {
    /// The endpoint at `url`, asked with `key`.
    pub fn new(url: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            key: key.into(),
        }
    }
}

/// The address alone: a key written as a word is shown nowhere.
impl fmt::Debug for ModelEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelEndpoint")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// Why an endpoint gave no list of its models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NoModels {
    /// The program that asks could not be started.
    NotAsked,
    /// The server refused the request, with the HTTP status where it is known.
    Refused(Option<u16>),
    /// No answer in time, or none at all.
    Silent,
    /// It answered, and offers no model.
    Empty,
}

/// The server the agents' models answer from.
pub trait ModelServer {
    /// The names of the models `at` offers. An entry with no name is left
    /// out, so the list may be empty.
    fn offered(&self, at: &ModelEndpoint) -> Result<Vec<String>, NoModels>;

    /// Whether `model` answers a request that holds a picture. False for
    /// every failure.
    fn reads_image(&self, at: &ModelEndpoint, model: &str) -> bool;
}
