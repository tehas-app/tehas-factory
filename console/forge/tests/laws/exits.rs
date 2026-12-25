//! Both exit tables over every end, in both forms, for a read and a write.

use std::collections::BTreeSet;

use tehas_adapter_api::sockets::Port;
use tehas_forge::exit::{gh, native, End, Kind, NoForge, GH, NATIVE};
use tehas_forge_supervise::allow::ROWS;
use tehas_ports::{Outcome, Refusal, Sent};

use crate::common::{answered, failures};

const KINDS: [Kind; 3] = [Kind::Read, Kind::Write, Kind::Unlisted];

#[test]
fn only_an_answer_ends_0_but_for_the_compatible_faces_read_only_write() {
    for kind in KINDS {
        assert_eq!((native(&End::Ok, kind), gh(&End::Ok, kind)), (0, 0));
        for end in failures() {
            assert_ne!(native(&end, kind), 0, "{end:?}");
            let read_only = matches!(
                end,
                End::Outcome {
                    outcome: Outcome::Refused(Refusal::ReadOnly),
                    ..
                }
            );
            let spared = read_only && kind == Kind::Write;
            assert_eq!(gh(&end, kind) == 0, spared, "{end:?} {kind:?}");
        }
    }
}

#[test]
fn the_native_statuses_are_the_ruled_ones() {
    for kind in KINDS {
        for end in answered() {
            let End::Outcome { outcome, .. } = &end else {
                unreachable!()
            };
            let code = match outcome {
                Outcome::NotFound | Outcome::Conflict(_) => 1,
                Outcome::Refused(Refusal::Unsupported) => 10,
                Outcome::Refused(Refusal::ReadOnly) | Outcome::Forbidden => 9,
                Outcome::Refused(_) => 1,
                Outcome::SignedOut => 4,
                Outcome::Unread(_) => 5,
                Outcome::Unavailable { sent: Sent::No, .. } => 6,
                Outcome::Unavailable { .. } => 7,
                Outcome::Spent { .. } => 8,
            };
            assert_eq!(native(&end, kind), code, "{end:?} {kind:?}");
        }
    }
    assert_eq!(native(&End::NoReply, Kind::Read), 5);
    assert_eq!(native(&End::NoReply, Kind::Write), 7);
    assert_eq!(native(&End::NoReply, Kind::Unlisted), 7);
}

#[test]
fn the_compatible_statuses_are_the_ruled_ones() {
    for kind in KINDS {
        for end in failures() {
            let code = match &end {
                End::Outcome { outcome, .. } => match outcome {
                    Outcome::SignedOut => 4,
                    Outcome::Refused(Refusal::Unsupported) => 10,
                    Outcome::Refused(Refusal::ReadOnly) if kind == Kind::Write => 0,
                    _ => 1,
                },
                _ => 1,
            };
            assert_eq!(gh(&end, kind), code, "{end:?} {kind:?}");
        }
    }
}

#[test]
fn no_forge_is_11_and_1() {
    for why in [NoForge::Missing, NoForge::Silent, NoForge::NoRight] {
        let end = End::NoForge {
            why,
            socket: "/x".into(),
        };
        for kind in KINDS {
            assert_eq!((native(&end, kind), gh(&end, kind)), (11, 1));
        }
    }
}

#[test]
fn no_connection_in_time_is_6_and_1() {
    let socket = "/x".into();
    let end = End::NotConnected { socket };
    for kind in KINDS {
        assert_eq!((native(&end, kind), gh(&end, kind)), (6, 1));
    }
}

/// 3 is another word in tehas's own commands and 78 is for settings, which
/// this program has none of.
#[test]
fn each_table_lists_its_statuses_once_and_every_status_is_listed() {
    let codes = |table: &[(u8, &str)]| -> Vec<u8> { table.iter().map(|(c, _)| *c).collect() };
    let (own, compatible) = (codes(NATIVE), codes(GH));
    assert_eq!(own, [0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 130, 141]);
    assert_eq!(compatible, [0, 1, 4, 5, 8, 10, 64, 141]);
    for kind in KINDS {
        for end in failures() {
            assert!(own.contains(&native(&end, kind)));
            assert!(compatible.contains(&gh(&end, kind)));
        }
    }
}

#[test]
fn a_call_writes_where_its_row_is_on_a_write_port() {
    let writes: BTreeSet<&str> = ROWS
        .iter()
        .filter(|r| Kind::of(r.port, r.method) == Kind::Write)
        .map(|r| r.port.name())
        .collect();
    assert_eq!(
        writes.into_iter().collect::<Vec<_>>(),
        ["blueprint-writes", "code-host-writes", "ticket-writes"]
    );
    // A read asked on a write port reads, and a method of no row is neither.
    assert_eq!(Kind::of(Port::BlueprintWrites, "blueprint"), Kind::Read);
    assert_eq!(Kind::of(Port::Blueprints, "no-such"), Kind::Unlisted);
}
