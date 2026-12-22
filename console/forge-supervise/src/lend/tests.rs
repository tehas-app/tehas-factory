use tehas_adapter_api::lend::{serves_person, PERSON_METHODS};
use tehas_adapter_api::sockets::Port;
use tehas_ports::{Actor, PersonKey, Scope};

use super::*;
use crate::allow::ROWS;
use crate::proofs::{PORTS, WORDS};

fn person() -> Who {
    Who::Person(PersonKey::new("person"))
}

fn lent(from: Source, by: Actor) -> Result<Lent, Refusal> {
    Ok(Lent { from, by })
}

#[test]
fn a_cycle_writes_blueprints_and_tickets_on_the_app_token_as_the_cycle() {
    for (who, scope) in [
        (Who::Cycle, Scope::Cycle),
        (Who::CycleMerge, Scope::CycleMerge),
    ] {
        let by = Actor::Ours(scope);
        for method in ["open-blueprint", "edit", "comment", "blueprint"] {
            assert_eq!(
                decide(&who, Port::BlueprintWrites, method),
                lent(Source::App, by.clone()),
                "{method}"
            );
        }
        // The app token is never lent as Full.
        assert_ne!(
            choose(&who, Port::BlueprintWrites).by,
            Actor::Ours(Scope::Full)
        );
        assert_eq!(choose(&who, Port::TicketWrites).from, Source::App);
        for (port, method) in [
            (Port::CodeHost, "change"),
            (Port::CodeHostWrites, "propose"),
            (Port::CodeHostWrites, "set-draft"),
            (Port::CodeHostWrites, "change"),
            (Port::Blueprints, "search"),
            (Port::Runs, "list-runs"),
            (Port::Identity, "me"),
        ] {
            assert_eq!(
                decide(&who, port, method),
                lent(Source::Lender, by.clone()),
                "{method}"
            );
        }
    }
}

#[test]
fn the_merges_stand_under_the_merge_grant() {
    for method in ["merge", "merge-as"] {
        assert_eq!(
            decide(&Who::CycleMerge, Port::CodeHostWrites, method),
            lent(Source::Lender, Actor::Ours(Scope::CycleMerge))
        );
        assert_eq!(
            decide(&Who::Cycle, Port::CodeHostWrites, method),
            Err(Refusal::Grant)
        );
        assert_eq!(
            decide(&Who::Turn, Port::CodeHostWrites, method),
            Err(Refusal::Grant)
        );
    }
}

#[test]
fn a_cycle_is_held_to_its_scopes_writes() {
    // On the list, and no write of a cycle's scope.
    for method in ["mark", "unmark", "ensure-mark"] {
        assert_eq!(
            decide(&Who::Cycle, Port::TicketWrites, method),
            Err(Refusal::Scope)
        );
    }
    assert_eq!(
        decide(&Who::Cycle, Port::CodeHostWrites, "tag"),
        Err(Refusal::Unlisted)
    );
    assert_eq!(
        decide(&Who::Cycle, Port::Board, "work-item"),
        Err(Refusal::Unlisted)
    );
    assert_eq!(
        decide(&Who::Cycle, Port::Mint, "cycle"),
        Err(Refusal::Unlisted)
    );
}

#[test]
fn a_planning_turn_asks_on_its_own_token_as_the_session() {
    let by = Actor::Ours(Scope::Session);
    for (port, method) in [
        (Port::CodeHost, "diff"),
        (Port::CodeHostWrites, "propose"),
        (Port::CodeHostWrites, "open-change"),
        (Port::CodeHostWrites, "set-draft"),
        (Port::Blueprints, "blueprint"),
        (Port::Tickets, "recent"),
        (Port::Runs, "run"),
    ] {
        assert_eq!(
            decide(&Who::Turn, port, method),
            lent(Source::Turn, by.clone()),
            "{method}"
        );
    }
    for method in ["open-blueprint", "edit", "comment"] {
        assert_eq!(
            decide(&Who::Turn, Port::BlueprintWrites, method),
            Err(Refusal::Scope)
        );
    }
    assert_eq!(
        decide(&Who::Turn, Port::TicketWrites, "mark"),
        Err(Refusal::Scope)
    );
}

#[test]
fn a_persons_session_admits_the_persons_methods_alone_on_the_persons_token() {
    let who = person();
    let by = who.actor();
    let mut admitted = Vec::new();
    for port in PORTS {
        for method in WORDS {
            match decide(&who, port, method) {
                Ok(l) => {
                    assert_eq!(
                        l,
                        Lent {
                            from: Source::Person,
                            by: by.clone()
                        }
                    );
                    assert!(serves_person(port.name(), method), "{port:?} {method}");
                    admitted.push((port.name(), method));
                }
                Err(_) => assert!(
                    crate::allow::row_of(port, method).is_none()
                        || !serves_person(port.name(), method),
                    "{port:?} {method} refused"
                ),
            }
        }
    }
    admitted.sort();
    assert_eq!(
        admitted,
        vec![
            ("code-host", "diff"),
            ("code-host", "facts"),
            ("code-host", "merge-ways"),
            ("code-host-writes", "merge"),
            ("code-host-writes", "merge-as"),
            ("code-host-writes", "propose"),
            ("code-host-writes", "set-draft"),
            ("identity", "me"),
        ]
    );
    // Each admitted method is one of the seventeen.
    for (port, method) in &admitted {
        assert!(PERSON_METHODS.contains(&(*port, *method)));
    }
    assert_eq!(decide(&who, Port::CodeHost, "change"), Err(Refusal::Person));
    assert_eq!(
        decide(&who, Port::CodeHostWrites, "open-change"),
        Err(Refusal::Person)
    );
}

/// Every session has a lend for every port of the list: the row table
/// is total, and its token source is the session's own.
#[test]
fn the_lend_is_total_over_every_session_and_port() {
    for who in [Who::Cycle, Who::CycleMerge, Who::Turn, person()] {
        for row in ROWS {
            let l = choose(&who, row.port);
            assert_eq!(l.by, who.actor());
            let want = match (&who, row.port) {
                (Who::Cycle | Who::CycleMerge, Port::BlueprintWrites | Port::TicketWrites) => {
                    Source::App
                }
                (Who::Cycle | Who::CycleMerge, _) => Source::Lender,
                (Who::Turn, _) => Source::Turn,
                (Who::Person(_), _) => Source::Person,
            };
            assert_eq!(l.from, want);
        }
    }
    assert_eq!(person().scope(), None);
    assert_eq!(Who::Turn.scope(), Some(Scope::Session));
}
