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
//! - Whether the project is public is the identity handle of the factory's
//!   account at read scope: the code host's fact, which identity answers so
//!   the gate needs no code host handle (its socket serves identity alone).

use std::sync::Arc;

use tehas_core::access::{AccessSource, AccountId, Permission};
use tehas_core::settings::rules;
use tehas_ports::{
    Account, Actor, Caller, Got, Identity, Login, Outcome, Refusal, Scope, Site, Standing, Unread,
};

use super::Signins;

/// The name the gate's calls are metered under.
const CALLER: Caller = Caller::new("plugin-gate");

/// Who asks a login's permission: the factory's own account.
const ASKER: Actor = Actor::Ours(Scope::Full);

/// Who signs a person in and reads the project's facts: the factory's
/// account at read scope.
const READER: Actor = Actor::Ours(Scope::Read);

/// The gate's questions over `site`. A clone asks the same site.
#[derive(Clone)]
pub struct Ports {
    site: Arc<dyn Site>,
}

impl Ports {
    /// The questions of the gate, asked of `site`.
    pub fn new(site: Arc<dyn Site>) -> Ports {
        Ports { site }
    }
}

/// A standing in the word GitHub names its role by, for the gate's log.
fn word(standing: Standing) -> &'static str {
    match standing {
        Standing::None => "none",
        Standing::Read => "read",
        Standing::Triage => "triage",
        Standing::Write => "write",
        Standing::Maintain => "maintain",
        Standing::Admin => "admin",
    }
}

/// The id of an account the site named: one with none does not read.
fn read_id(account: Account) -> Got<AccountId> {
    account.id.ok_or(Outcome::Unread(Unread::Malformed))
}

impl AccessSource for Ports {
    /// The account `login` names now, and its standing on the project, both
    /// from one identity handle of the factory's account. No account of the
    /// login, an organisation's, or an account gone before its standing was
    /// read, is no access. A login GitHub never gives is `Refused(Invalid)`
    /// before any handle is made.
    fn permission(&self, login: &str) -> Got<Permission> {
        if !rules::is_login(login) {
            return Err(Outcome::Refused(Refusal::Invalid));
        }
        let mut identity = self.site.identity(&ASKER, CALLER)?;
        let account = match identity.account_by_login(&Login::new(login)) {
            Err(Outcome::NotFound) => return Ok(Permission::None),
            other => other?,
        };
        let id = read_id(account)?;
        match identity.standing(&id) {
            Err(Outcome::NotFound) => Ok(Permission::None),
            Err(o) => Err(o),
            Ok(standing) => Ok(Permission::Of(id, standing, word(standing).to_string())),
        }
    }

    /// The code host's own fact, from the identity handle at read scope.
    fn public(&self) -> Got<bool> {
        self.site.identity(&READER, CALLER)?.public()
    }
}

/// Every request's own handle: the identity of the factory's account at
/// read scope. The person's sign-in crosses the credential port, not
/// this handle.
impl Signins for Ports {
    fn handle(&self) -> Got<Box<dyn Identity + Send>> {
        self.site.identity(&READER, CALLER)
    }
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
