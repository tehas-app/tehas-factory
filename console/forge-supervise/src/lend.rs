//! Whose session the supervisor serves, what each admitted call is asked
//! as, and which token it is lent. The frame never picks any of it.
//!
//! The rows:
//!
//! | session | port | token | asked as |
//! | --- | --- | --- | --- |
//! | a cycle | blueprint-writes, ticket-writes | the app's | `Ours(Cycle)` |
//! | a cycle | [`MERGE`] alone | the lender's | `Ours(CycleMerge)` |
//! | a cycle | every other call | the lender's | `Ours(Cycle)` |
//! | a planning turn | every port | the turn's own | `Ours(Session)` |
//! | a dev session on a person's token | the person's methods | the person's own | `Person` |
//! | any | a row that sends nothing (`allow::Row::sends`) | none | the session's own, as above |
//!
//! On the upstream path no token of the factory's is lent and none crosses
//! the socket, a person's own aside, which is lent on either path: the lender
//! names the scope word of each call instead ([`Upstream`]), and
//! the host reads what the word may do on the call's port
//! (`tehas_adapter_api::stamp::bound`), never more than the token of the
//! table above.
//!
//! The app token writes as the cycle, never as `Full`, so the host checks
//! the text of a blueprint or ticket write a second time. A person's
//! session admits only the methods a person's token serves
//! (`tehas_adapter_api::lend::PERSON_METHODS`) and the rows that send
//! nothing, which need no token of theirs; any other is refused at the
//! list, before a token is chosen.

use std::net::IpAddr;
use std::sync::Arc;

use tehas_adapter_api::lend::serves_person;
use tehas_adapter_api::may;
use tehas_adapter_api::site;
use tehas_adapter_api::sockets::Port;
use tehas_ports::{Actor, Outcome, PersonKey, PersonToken, Scope, Token};

use crate::allow;

/// Whose session forge.sock serves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    /// A cycle's container.
    Cycle,
    /// A planning turn's container, on the turn's own token.
    Turn,
    /// A dev session on the person's own token.
    Person(PersonKey),
}

impl Who {
    /// The actor the calls of the session are asked as, a cycle's
    /// [`MERGE`] aside.
    pub fn actor(&self) -> Actor {
        match self {
            Who::Cycle => Actor::Ours(Scope::Cycle),
            Who::Turn => Actor::Ours(Scope::Session),
            Who::Person(key) => Actor::Person(key.clone()),
        }
    }

    /// The scope a call carries, where the session has one.
    pub fn scope(&self) -> Option<Scope> {
        scope_of(&self.actor())
    }
}

/// The scope an actor of the factory's own has.
pub fn scope_of(by: &Actor) -> Option<Scope> {
    match by {
        Actor::Ours(scope) => Some(*scope),
        _ => None,
    }
}

/// The one call a cycle asks under the merge grant: it names the commit, the
/// base and the way, and the host merges at that commit or not at all.
/// `merge`, which names no base, is on no row of the list.
pub const MERGE: &str = "merge-as";

/// Where a call's token comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The App's installation token.
    App,
    /// The token the injected lender lends.
    Lender,
    /// The planning turn's own token.
    Turn,
    /// The person's own token.
    Person,
}

/// One call's lend: where its token comes from, and the actor it is
/// asked as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lent {
    /// None where nothing is lent: the call sends nothing.
    pub from: Option<Source>,
    pub by: Actor,
}

/// Where the tokens come from: injected, so the supervisor holds no way
/// of its own to mint one.
pub trait Lender: Send + Sync {
    /// A token of `from` (never [`Source::Person`]) for one call or one
    /// renewal; None when there is none to give.
    fn token(&self, from: Source) -> Option<Token>;
    /// On the upstream path, the scope word a call asked as `by` carries in
    /// place of a token; None on the direct path, and for a person, whose
    /// own token is lent on either.
    fn stamped(&self, _by: &Actor) -> Option<Scope> {
        None
    }
    /// The person's own token and account, asked at each call and kept past
    /// none; None when there is none to lend, and the call is signed-out.
    fn person(&self) -> Option<PersonToken> {
        None
    }
    /// The addresses core resolved, carried with each call.
    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        Vec::new()
    }
}

/// The lender of the upstream path, for every session on the factory's own
/// credential: a scope word and the upstream's addresses, and no token.
pub struct Upstream {
    /// The upstream's addresses, resolved for each call. Where they give
    /// none the host holds the call.
    pub names: Arc<dyn site::Lender>,
    /// The instance's own setting: its calls name the read scope alone. The
    /// host does not know the setting, so it is said here.
    pub read_only: bool,
}

impl Lender for Upstream {
    fn token(&self, _from: Source) -> Option<Token> {
        None
    }

    fn stamped(&self, by: &Actor) -> Option<Scope> {
        scope_of(by).map(|own| if self.read_only { Scope::Read } else { own })
    }

    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        self.names.resolved(None)
    }
}

/// Why a call is not admitted: before anything is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No row of the list names it.
    Unlisted,
    /// A row under the merge grant, and it is neither a cycle's [`MERGE`]
    /// nor a person's.
    Grant,
    /// A person's session, and a method a person's token does not serve.
    Person,
    /// The scope does not allow it (`tehas_adapter_api::may`).
    Scope,
}

impl Refusal {
    /// What the container is answered: `forbidden`, and for a row of the
    /// list that no person's token serves yet `refused` of `unsupported`,
    /// which its client says as not served.
    pub fn outcome(self) -> Outcome {
        match self {
            Refusal::Person => Outcome::Refused(tehas_ports::Refusal::Unsupported),
            Refusal::Unlisted | Refusal::Grant | Refusal::Scope => Outcome::Forbidden,
        }
    }
}

/// The lend of an admitted call on `port` that may send: total, one row
/// for each session and port.
pub fn choose(who: &Who, port: Port) -> Lent {
    let from = match who {
        Who::Cycle => match port {
            Port::BlueprintWrites | Port::TicketWrites => Source::App,
            _ => Source::Lender,
        },
        Who::Turn => Source::Turn,
        Who::Person(_) => Source::Person,
    };
    Lent {
        from: Some(from),
        by: who.actor(),
    }
}

/// Whether `who` may ask `method` of `port`, and the lend it is asked
/// with: a row of the list, the merge grant for a cycle's [`MERGE`] and no
/// other call, a person's method on a person's session, and the host's scope rule. A row
/// that sends nothing is lent nothing, and on its own port is any session's.
pub fn decide(who: &Who, port: Port, method: &str) -> Result<Lent, Refusal> {
    let row = allow::row_of(port, method).ok_or(Refusal::Unlisted)?;
    // A person's session merges by the person's own token, as a person
    // may; of the factory's sessions a cycle alone, by the one call.
    let merges = row.grant && *who == Who::Cycle && row.method == MERGE;
    if row.grant && !merges && !matches!(who, Who::Person(_)) {
        return Err(Refusal::Grant);
    }
    let own_unsent = !row.sends && row.port == port;
    if matches!(who, Who::Person(_)) && !own_unsent && !serves_person(port.name(), method) {
        return Err(Refusal::Person);
    }
    let mut lent = choose(who, port);
    if merges {
        lent.by = Actor::Ours(Scope::CycleMerge);
    }
    if !row.sends {
        lent.from = None;
    }
    if !may(&lent.by, port, method) {
        return Err(Refusal::Scope);
    }
    Ok(lent)
}

#[cfg(test)]
mod tests;
