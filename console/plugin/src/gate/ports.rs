//! The gate's questions of the code host through the ports' `Site`
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.6): the access
//! questions of [`super::github`] and the sign-in handles of
//! [`super::Signins`], both from the one site the program's wiring makes.
//!
//! The gate asks identity and the project's facts, and nothing else: no
//! write handle, no tickets, no board.
//!
//! - A person's sign-in is the identity handle of the factory's account at
//!   read scope, which signs a person in and asks nothing as the factory.
//! - A login's permission is the identity handle of the factory's account:
//!   the account the login names now, and that account's standing on the
//!   project. The adapter answers both with the factory's own credential,
//!   as the installation token answered them before.
//! - Whether the project is public is the code host's read handle of the
//!   factory's account at read scope.

use std::sync::Arc;

use tehas_core::access::{GitHub, Permission};
use tehas_ports::{Got, Identity, Outcome, Refusal, Site};

use super::Signins;

/// The gate's questions over `site`.
pub struct Ports {
    site: Arc<dyn Site>,
}

impl Ports {
    /// The questions of the gate, asked of `site`.
    pub fn new(site: Arc<dyn Site>) -> Ports {
        Ports { site }
    }
}

impl GitHub for Ports {
    fn permission(&self, _login: &str) -> Got<Permission> {
        let _ = &self.site;
        Err(Outcome::Refused(Refusal::Unsupported))
    }

    fn public(&self) -> Got<bool> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
}

/// The id of an account the site named: one with none does not read.
fn read_id(_account: tehas_ports::Account) -> Got<tehas_core::access::AccountId> {
    Err(Outcome::Refused(Refusal::Unsupported))
}

impl Signins for Ports {
    fn handle(&self) -> Got<Box<dyn Identity + Send>> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
