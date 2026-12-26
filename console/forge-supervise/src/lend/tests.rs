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
    Ok(Lent {
        from: Some(from),
        by,
    })
}

#[test]
fn a_cycle_writes_blueprints_and_tickets_on_the_app_token_as_the_cycle() {
    let (who, by) = (Who::Cycle, Actor::Ours(Scope::Cycle));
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
    assert_eq!(choose(&who, Port::TicketWrites).from, Some(Source::App));
    for (port, method) in [
        (Port::CodeHost, "change"),
        (Port::CodeHostWrites, "propose"),
        (Port::CodeHostWrites, "set-draft"),
        (Port::CodeHostWrites, "change"),
        (Port::Blueprints, "search"),
        (Port::Runs, "recent"),
        (Port::Identity, "me"),
    ] {
        assert_eq!(
            decide(&who, port, method),
            lent(Source::Lender, by.clone()),
            "{method}"
        );
    }
}

/// Of every call of the list a cycle asks one under the merge grant, the
/// merge that names its commit and its base, on the lender's token; every
/// other goes as the cycle. A turn asks none, and neither does a cycle by
/// `merge`.
#[test]
fn a_cycles_one_merge_alone_stands_under_the_merge_grant() {
    let grant = Actor::Ours(Scope::CycleMerge);
    let mut under = Vec::new();
    for port in PORTS {
        for method in WORDS {
            for who in [Who::Cycle, Who::Turn] {
                match decide(&who, port, method) {
                    Ok(lent) if lent.by == grant => under.push((who, port, method, lent.from)),
                    Ok(lent) => assert_eq!(lent.by, who.actor(), "{who:?} {method}"),
                    Err(_) => {}
                }
            }
        }
    }
    let one = (
        Who::Cycle,
        Port::CodeHostWrites,
        MERGE,
        Some(Source::Lender),
    );
    assert_eq!(under, [one]);
    for (who, method) in [
        (Who::Cycle, "merge"),
        (Who::Turn, "merge"),
        (Who::Turn, MERGE),
    ] {
        assert_eq!(
            decide(&who, Port::CodeHostWrites, method),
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
                    // A row that sends nothing is lent nothing, and an
                    // address needs no place on the list of the person's
                    // token.
                    let address = ["link", "read-page"].contains(&method);
                    let unsent = address || method == "untold";
                    let from = (!unsent).then_some(Source::Person);
                    let by = by.clone();
                    assert_eq!(l, Lent { from, by });
                    assert_eq!(serves_person(port.name(), method), !address, "{method}");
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
    // Every row of the supervisor's list, on its own port.
    let mut rows: Vec<(&str, &str)> = ROWS
        .iter()
        .map(|row| (row.port.name(), row.method))
        .collect();
    rows.sort();
    assert_eq!(admitted, rows);
    // Each admitted method is on the list a person's token serves.
    admitted.retain(|(_, method)| !["link", "read-page"].contains(method));
    for (port, method) in &admitted {
        assert!(PERSON_METHODS.contains(&(*port, *method)));
    }
    // A row added later that no person's token serves is told as not served.
    let unsupported = tehas_ports::Outcome::Refused(tehas_ports::Refusal::Unsupported);
    assert_eq!(Refusal::Person.outcome(), unsupported);
}

/// The permissions of the token the direct path lends a call from `source`:
/// the host's own for an issue write of a cycle, the lend's row for the rest.
fn direct(source: Source) -> &'static [(&'static str, &'static str)] {
    use tehas_adapter_api::stamp::{lent, permissions};
    match source {
        Source::App => permissions(Scope::Full, false),
        Source::Lender | Source::Turn => lent(false),
        Source::Person => &[],
    }
}

fn covers(wide: &[(&str, &str)], one: &(&str, &str)) -> bool {
    wide.iter()
        .any(|w| w.0 == one.0 && (w.1 == one.1 || w.1 == "write"))
}

/// The bound the host writes on the upstream path and the token the direct
/// path lends say the same for every session and port: where the lend is the
/// app's, the bound has the issues and no code; where it is the lend's row,
/// the bound is that row; and no bound holds what the token does not. A
/// read-only instance's word is its lend's own reads.
#[test]
fn the_upstreams_bound_is_the_direct_lend_or_less_for_every_session_and_port() {
    use tehas_adapter_api::stamp::{bound, lent};
    let mut seen = [0, 0];
    for who in [Who::Cycle, Who::Turn] {
        let scope = who.scope().expect("a scope");
        for row in ROWS {
            let from = choose(&who, row.port).from.expect("a source");
            if row.port == Port::Site {
                // It is asked of no handle, and with no scope.
                continue;
            }
            let got = bound(scope, Some(row.port));
            let at = format!("{who:?} {:?}", row.port);
            assert!(!got.is_empty(), "{at}");
            for one in got {
                assert!(covers(direct(from), one), "{at}: {one:?}");
            }
            if from == Source::App {
                assert_eq!(got, [("issues", "write"), ("metadata", "read")], "{at}");
                seen[0] += 1;
            } else {
                assert_eq!(got, direct(from), "{at}");
                seen[1] += 1;
            }
            let mut reads = bound(Scope::Read, Some(row.port)).to_vec();
            let mut own = lent(true).to_vec();
            reads.sort_unstable();
            own.sort_unstable();
            assert_eq!(reads, own, "{at} read-only");
        }
    }
    assert!(seen.iter().all(|n| *n > 0), "{seen:?}");
}

/// The upstream's lender lends no token, names the session's own scope, or
/// the read one on a read-only instance, and names none for a person.
#[test]
fn the_upstreams_lender_names_a_scope_and_lends_no_token() {
    struct At7;
    impl site::Lender for At7 {
        fn lend(&self) -> Option<Token> {
            panic!("the upstream path asks no token")
        }
        fn resolved(&self, _within: Option<std::time::Duration>) -> Vec<(String, Vec<IpAddr>)> {
            vec![("up.example".to_string(), vec![IpAddr::from([192, 0, 2, 7])])]
        }
    }
    for read_only in [false, true] {
        let l = Upstream {
            names: Arc::new(At7),
            read_only,
        };
        for from in [Source::App, Source::Lender, Source::Turn, Source::Person] {
            assert!(l.token(from).is_none(), "{from:?}");
        }
        for who in [Who::Cycle, Who::Turn] {
            let want = if read_only {
                Some(Scope::Read)
            } else {
                who.scope()
            };
            assert_eq!(l.stamped(&who.actor()), want, "{who:?}");
        }
        assert_eq!(l.stamped(&person().actor()), None);
        assert!(l.person().is_none());
        assert_eq!(l.resolved().len(), 1);
    }
}

/// Every session has a lend for every port of the list: the row table
/// is total, and its token source is the session's own.
#[test]
fn the_lend_is_total_over_every_session_and_port() {
    for who in [Who::Cycle, Who::Turn, person()] {
        for row in ROWS {
            let l = choose(&who, row.port);
            assert_eq!(l.by, who.actor());
            let want = match (&who, row.port) {
                (Who::Cycle, Port::BlueprintWrites | Port::TicketWrites) => Source::App,
                (Who::Cycle, _) => Source::Lender,
                (Who::Turn, _) => Source::Turn,
                (Who::Person(_), _) => Source::Person,
            };
            assert_eq!(l.from, Some(want));
        }
    }
    assert_eq!(person().scope(), None);
    assert_eq!(Who::Turn.scope(), Some(Scope::Session));
}

/// Every session may ask the two addresses, as itself and lent nothing; on
/// another port than its own a session is held as for any other read.
#[test]
fn the_addresses_are_lent_nothing_to_any_session() {
    for who in [Who::Cycle, Who::Turn, person()] {
        let none = Ok(Lent {
            from: None,
            by: who.actor(),
        });
        assert_eq!(decide(&who, Port::Tickets, "link"), none, "{who:?}");
        assert_eq!(decide(&who, Port::Site, "read-page"), none, "{who:?}");
    }
    let on_writes = |who: &Who| decide(who, Port::TicketWrites, "link");
    assert_eq!(on_writes(&Who::Cycle).map(|l| l.from), Ok(None));
    assert_eq!(on_writes(&Who::Turn), Err(Refusal::Scope));
    assert_eq!(on_writes(&person()), Err(Refusal::Person));
}
