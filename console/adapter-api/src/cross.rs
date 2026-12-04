//! Each port type to the world's (`to`) and back (`from`). The world's
//! types are written from the ports', so each crossing is case by case;
//! what the ports check when a value is made, `from` checks again, and an
//! answer that does not keep the rule is `Unread(Malformed)`, never a value
//! (10.2, "the shim checks every answer").

/// The ports' types as the world writes them.
pub mod to {
    use crate::bindings::tehas::adapter::outcome as w;
    use tehas_ports as p;

    pub fn realm(r: p::Realm) -> w::Realm {
        match r {
            p::Realm::CodeHost => w::Realm::CodeHost,
            p::Realm::Issues => w::Realm::Issues,
            p::Realm::Tickets => w::Realm::Tickets,
        }
    }

    pub fn scope(s: p::Scope) -> w::Scope {
        match s {
            p::Scope::Full => w::Scope::Full,
            p::Scope::Cycle => w::Scope::Cycle,
            p::Scope::CycleMerge => w::Scope::CycleMerge,
            p::Scope::Session => w::Scope::Session,
            p::Scope::Read => w::Scope::Read,
            p::Scope::Files => w::Scope::Files,
            p::Scope::Agent => w::Scope::Agent,
            _ => w::Scope::Unknown,
        }
    }

    pub fn actor(a: &p::Actor) -> w::Actor {
        match a {
            p::Actor::Ours(s) => w::Actor::Ours(scope(*s)),
            p::Actor::Person(k) => w::Actor::Person(k.as_str().to_string()),
            p::Actor::Operator => w::Actor::Operator,
            p::Actor::Deploy(k) => w::Actor::Deploy(k.as_str().to_string()),
            p::Actor::Given(k) => w::Actor::Given(k.as_str().to_string()),
            p::Actor::Anonymous => w::Actor::Anonymous,
        }
    }

    pub fn account_kind(k: p::AccountKind) -> w::AccountKind {
        match k {
            p::AccountKind::Ours => w::AccountKind::Ours,
            p::AccountKind::Bot => w::AccountKind::Bot,
            p::AccountKind::Person => w::AccountKind::Person,
            p::AccountKind::Unknown => w::AccountKind::Unknown,
        }
    }

    pub fn account(a: &p::Account) -> w::Account {
        w::Account {
            realm: realm(a.realm),
            login: a.login.as_str().to_string(),
            id: a.id.as_ref().map(|i| i.as_str().to_string()),
            kind: account_kind(a.kind),
        }
    }

    pub fn standing(s: p::Standing) -> w::Standing {
        match s {
            p::Standing::None => w::Standing::None,
            p::Standing::Read => w::Standing::Read,
            p::Standing::Triage => w::Standing::Triage,
            p::Standing::Write => w::Standing::Write,
            p::Standing::Maintain => w::Standing::Maintain,
            p::Standing::Admin => w::Standing::Admin,
        }
    }

    pub fn pool(x: p::Pool) -> w::Pool {
        match x {
            p::Pool::Calls => w::Pool::Calls,
            p::Pool::Priced => w::Pool::Priced,
            p::Pool::Search => w::Pool::Search,
            p::Pool::Writes => w::Pool::Writes,
            _ => w::Pool::Unknown,
        }
    }

    pub fn outcome(o: &p::Outcome) -> w::Outcome {
        match o {
            p::Outcome::NotFound => w::Outcome::NotFound,
            p::Outcome::Conflict(l) => w::Outcome::Conflict(match l {
                p::Lost::Changed => w::Lost::Changed,
                p::Lost::Gone => w::Lost::Gone,
                p::Lost::HeadMoved => w::Lost::HeadMoved,
                p::Lost::Elsewhere => w::Lost::Elsewhere,
            }),
            p::Outcome::Refused(r) => w::Outcome::Refused(match r {
                p::Refusal::Invalid => w::Refusal::Invalid,
                p::Refusal::Cycle => w::Refusal::Cycle,
                p::Refusal::NotMergeable => w::Refusal::NotMergeable,
                p::Refusal::Exists => w::Refusal::Exists,
                p::Refusal::Unsupported => w::Refusal::Unsupported,
                p::Refusal::ReadOnly => w::Refusal::ReadOnly,
                _ => w::Refusal::Unknown,
            }),
            p::Outcome::Forbidden => w::Outcome::Forbidden,
            p::Outcome::SignedOut => w::Outcome::SignedOut,
            p::Outcome::Spent { pool: x, until } => w::Outcome::Spent(w::OutcomeSpent {
                pool: pool(*x),
                until: until.secs(),
            }),
            p::Outcome::Unavailable { why, sent } => {
                w::Outcome::Unavailable(w::OutcomeUnavailable {
                    why: match why {
                        p::Passing::Timeout => w::Passing::Timeout,
                        p::Passing::Unreachable => w::Passing::Unreachable,
                        p::Passing::Server => w::Passing::Server,
                        p::Passing::Broken => w::Passing::Broken,
                    },
                    sent: match sent {
                        p::Sent::No => w::Sent::No,
                        p::Sent::Maybe => w::Sent::Maybe,
                    },
                })
            }
            p::Outcome::Unread(u) => w::Outcome::Unread(match u {
                p::Unread::Cut => w::Unread::Cut,
                p::Unread::Inconsistent => w::Unread::Inconsistent,
                p::Unread::TooLarge => w::Unread::TooLarge,
                p::Unread::Malformed => w::Unread::Malformed,
                _ => w::Unread::Unknown,
            }),
        }
    }

    pub fn port_name(n: p::PortName) -> w::PortName {
        match n {
            p::PortName::Tickets => w::PortName::Tickets,
            p::PortName::Blueprints => w::PortName::Blueprints,
            p::PortName::CodeHost => w::PortName::CodeHost,
            p::PortName::Identity => w::PortName::Identity,
            p::PortName::Board => w::PortName::Board,
            _ => w::PortName::Unknown,
        }
    }

    pub fn report(r: &p::Report) -> w::Report {
        w::Report {
            port: port_name(r.port),
            outcome: outcome(&r.outcome),
            calls: r.calls,
        }
    }
}

/// The world's types read as the ports'.
pub mod from {
    use crate::bindings::tehas::adapter::outcome as w;
    use tehas_ports as p;

    /// What an answer that does not keep a port's rule is.
    pub const MALFORMED: p::Outcome = p::Outcome::Unread(p::Unread::Malformed);

    pub fn realm(r: w::Realm) -> p::Realm {
        match r {
            w::Realm::CodeHost => p::Realm::CodeHost,
            w::Realm::Issues => p::Realm::Issues,
            w::Realm::Tickets => p::Realm::Tickets,
        }
    }

    pub fn scope(s: w::Scope) -> p::Scope {
        match s {
            w::Scope::Full => p::Scope::Full,
            w::Scope::Cycle => p::Scope::Cycle,
            w::Scope::CycleMerge => p::Scope::CycleMerge,
            w::Scope::Session => p::Scope::Session,
            w::Scope::Read => p::Scope::Read,
            w::Scope::Files => p::Scope::Files,
            w::Scope::Agent => p::Scope::Agent,
            w::Scope::Unknown => p::Scope::Unknown,
        }
    }

    pub fn actor(a: w::Actor) -> p::Actor {
        match a {
            w::Actor::Ours(s) => p::Actor::Ours(scope(s)),
            w::Actor::Person(k) => p::Actor::Person(p::PersonKey::new(k)),
            w::Actor::Operator => p::Actor::Operator,
            w::Actor::Deploy(k) => p::Actor::Deploy(p::PersonKey::new(k)),
            w::Actor::Given(k) => p::Actor::Given(p::PersonKey::new(k)),
            w::Actor::Anonymous => p::Actor::Anonymous,
        }
    }

    pub fn account_kind(k: w::AccountKind) -> p::AccountKind {
        match k {
            w::AccountKind::Ours => p::AccountKind::Ours,
            w::AccountKind::Bot => p::AccountKind::Bot,
            w::AccountKind::Person => p::AccountKind::Person,
            w::AccountKind::Unknown => p::AccountKind::Unknown,
        }
    }

    pub fn account(a: w::Account) -> p::Account {
        let mut out = p::Account::new(realm(a.realm), p::Login::new(a.login), account_kind(a.kind));
        out.id = a.id.map(p::AccountId::new);
        out
    }

    pub fn standing(s: w::Standing) -> p::Standing {
        match s {
            w::Standing::None => p::Standing::None,
            w::Standing::Read => p::Standing::Read,
            w::Standing::Triage => p::Standing::Triage,
            w::Standing::Write => p::Standing::Write,
            w::Standing::Maintain => p::Standing::Maintain,
            w::Standing::Admin => p::Standing::Admin,
        }
    }

    pub fn pool(x: w::Pool) -> p::Pool {
        match x {
            w::Pool::Calls => p::Pool::Calls,
            w::Pool::Priced => p::Pool::Priced,
            w::Pool::Search => p::Pool::Search,
            w::Pool::Writes => p::Pool::Writes,
            w::Pool::Unknown => p::Pool::Unknown,
        }
    }

    pub fn outcome(o: w::Outcome) -> p::Outcome {
        match o {
            w::Outcome::NotFound => p::Outcome::NotFound,
            w::Outcome::Conflict(l) => p::Outcome::Conflict(match l {
                w::Lost::Changed => p::Lost::Changed,
                w::Lost::Gone => p::Lost::Gone,
                w::Lost::HeadMoved => p::Lost::HeadMoved,
                w::Lost::Elsewhere => p::Lost::Elsewhere,
            }),
            w::Outcome::Refused(r) => p::Outcome::Refused(match r {
                w::Refusal::Invalid => p::Refusal::Invalid,
                w::Refusal::Cycle => p::Refusal::Cycle,
                w::Refusal::NotMergeable => p::Refusal::NotMergeable,
                w::Refusal::Exists => p::Refusal::Exists,
                w::Refusal::Unsupported => p::Refusal::Unsupported,
                w::Refusal::ReadOnly => p::Refusal::ReadOnly,
                w::Refusal::Unknown => p::Refusal::Unknown,
            }),
            w::Outcome::Forbidden => p::Outcome::Forbidden,
            w::Outcome::SignedOut => p::Outcome::SignedOut,
            w::Outcome::Spent(s) => p::Outcome::Spent {
                pool: pool(s.pool),
                until: p::At::new(s.until),
            },
            w::Outcome::Unavailable(u) => p::Outcome::Unavailable {
                why: match u.why {
                    w::Passing::Timeout => p::Passing::Timeout,
                    w::Passing::Unreachable => p::Passing::Unreachable,
                    w::Passing::Server => p::Passing::Server,
                    w::Passing::Broken => p::Passing::Broken,
                },
                sent: match u.sent {
                    w::Sent::No => p::Sent::No,
                    w::Sent::Maybe => p::Sent::Maybe,
                },
            },
            w::Outcome::Unread(u) => p::Outcome::Unread(match u {
                w::Unread::Cut => p::Unread::Cut,
                w::Unread::Inconsistent => p::Unread::Inconsistent,
                w::Unread::TooLarge => p::Unread::TooLarge,
                w::Unread::Malformed => p::Unread::Malformed,
                w::Unread::Unknown => p::Unread::Unknown,
            }),
        }
    }

    pub fn port_name(n: w::PortName) -> p::PortName {
        match n {
            w::PortName::Tickets => p::PortName::Tickets,
            w::PortName::Blueprints => p::PortName::Blueprints,
            w::PortName::CodeHost => p::PortName::CodeHost,
            w::PortName::Identity => p::PortName::Identity,
            w::PortName::Board => p::PortName::Board,
            w::PortName::Unknown => p::PortName::Unknown,
        }
    }

    pub fn report(r: w::Report) -> p::Report {
        let mut out = p::Report::new(port_name(r.port), outcome(r.outcome));
        out.calls = r.calls;
        out
    }

    /// A link, if it keeps `WebLink`'s rule.
    pub fn web_link(text: String) -> p::Got<p::WebLink> {
        p::WebLink::new(text).map_err(|_| MALFORMED)
    }
}

#[cfg(test)]
mod tests {
    use super::{from, to};
    use tehas_ports as p;

    /// Each case of a port type crosses to the world's and back as itself.
    #[test]
    fn every_case_crosses_both_ways_as_itself() {
        let scopes = [
            p::Scope::Full,
            p::Scope::Cycle,
            p::Scope::CycleMerge,
            p::Scope::Session,
            p::Scope::Read,
            p::Scope::Files,
            p::Scope::Agent,
            p::Scope::Unknown,
        ];
        for s in scopes {
            assert_eq!(from::scope(to::scope(s)), s);
        }
        let key = || p::PersonKey::new("k1");
        let mut actors: Vec<p::Actor> = scopes.iter().map(|s| p::Actor::Ours(*s)).collect();
        actors.extend([
            p::Actor::Person(key()),
            p::Actor::Operator,
            p::Actor::Deploy(key()),
            p::Actor::Given(key()),
            p::Actor::Anonymous,
        ]);
        for a in actors {
            assert_eq!(from::actor(to::actor(&a)), a);
        }
        for r in [p::Realm::CodeHost, p::Realm::Issues, p::Realm::Tickets] {
            assert_eq!(from::realm(to::realm(r)), r);
        }
        for k in [
            p::AccountKind::Ours,
            p::AccountKind::Bot,
            p::AccountKind::Person,
            p::AccountKind::Unknown,
        ] {
            let mut a = p::Account::new(p::Realm::Issues, p::Login::new("a"), k);
            assert_eq!(from::account(to::account(&a)), a);
            a.id = Some(p::AccountId::new("1"));
            assert_eq!(from::account(to::account(&a)), a);
        }
        for s in [
            p::Standing::None,
            p::Standing::Read,
            p::Standing::Triage,
            p::Standing::Write,
            p::Standing::Maintain,
            p::Standing::Admin,
        ] {
            assert_eq!(from::standing(to::standing(s)), s);
        }
        for n in [
            p::PortName::Tickets,
            p::PortName::Blueprints,
            p::PortName::CodeHost,
            p::PortName::Identity,
            p::PortName::Board,
            p::PortName::Unknown,
        ] {
            let mut r = p::Report::new(n, p::Outcome::NotFound);
            r.calls = 3;
            assert_eq!(from::report(to::report(&r)), r);
        }
    }
}
