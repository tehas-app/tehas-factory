//! The proofs K1 to K6. Each property is a function of a few small
//! inputs: under Kani a harness hands it every input, and the unit tests
//! at the foot walk the same domain, so a property that fails is seen
//! in the gate's tests too.

use tehas_adapter_api::frame::{Kind, MAX_FRAME};
use tehas_adapter_api::lend::serves_person;
use tehas_adapter_api::may;
use tehas_adapter_api::sockets::Port;
use tehas_ports::PersonKey;

use crate::allow::{reads_of, ROWS};
use crate::lend::{choose, decide, Source, Who};
use crate::wire::{admits_len, exact, passes, FORGE_MAX, MEMBERS, OWN_MAX};

/// Every port word names.
pub(crate) const PORTS: [Port; 12] = [
    Port::Site,
    Port::Tickets,
    Port::TicketWrites,
    Port::Blueprints,
    Port::BlueprintWrites,
    Port::CodeHost,
    Port::CodeHostWrites,
    Port::Identity,
    Port::Board,
    Port::Runs,
    Port::Mint,
    Port::Credential,
];

/// Every method word of the list, and words beside it that no row names.
pub(crate) const WORDS: [&str; 40] = [
    "blueprint",
    "comments",
    "search",
    "ticket",
    "recent",
    "marks",
    "open-blueprint",
    "edit",
    "comment",
    "mark",
    "unmark",
    "ensure-mark",
    "facts",
    "change",
    "changes",
    "reviews",
    "conversation",
    "checks",
    "diff",
    "merge-ways",
    "propose",
    "open-change",
    "edit-change",
    "comment-change",
    "set-draft",
    "merge",
    "merge-as",
    "list-runs",
    "run",
    "me",
    "open",
    "drop",
    "edit-comment",
    "mark-change",
    "tag",
    "realms",
    "work-item",
    "file",
    "merge_as",
    "",
];

/// The member words a frame's keys are taken from.
pub(crate) const KEYS: [&str; 8] = [
    "port", "method", "args", "scope", "token", "person", "Port", "handle",
];

/// Every kind of frame the host sends.
pub(crate) const KINDS: [Kind; 6] = [
    Kind::Call,
    Kind::Chunk,
    Kind::Ack,
    Kind::Cancel,
    Kind::Callback,
    Kind::End,
];

/// The session `i` names, of the four.
pub(crate) fn who(i: u8) -> Who {
    match i % 4 {
        0 => Who::Cycle,
        1 => Who::CycleMerge,
        2 => Who::Turn,
        _ => Who::Person(PersonKey::new("person")),
    }
}

fn port(i: u8) -> Port {
    PORTS[usize::from(i) % PORTS.len()]
}

fn word(i: u8) -> &'static str {
    WORDS[usize::from(i) % WORDS.len()]
}

/// K1: a length is admitted iff it is more than none and at most
/// `FORGE_MAX`, and the supervisor's own members fit beside the most a
/// container may send.
pub(crate) fn k1(len: u32) {
    let fits = len > 0 && u64::from(len) <= FORGE_MAX as u64;
    assert_eq!(admits_len(len), fits);
    const { assert!(FORGE_MAX + OWN_MAX <= MAX_FRAME) };
}

/// K2: the members are accepted iff they are exactly port, method and
/// args, each once.
pub(crate) fn k2(n: u8, a: u8, b: u8, c: u8, d: u8) {
    let picked = [a, b, c, d].map(|i| KEYS[usize::from(i) % KEYS.len()]);
    let keys = &picked[..usize::from(n % 5)];
    let has = |m: &str| keys.contains(&m);
    let want = keys.len() == 3 && has(MEMBERS[0]) && has(MEMBERS[1]) && has(MEMBERS[2]);
    assert_eq!(exact(keys), want);
}

/// K3: only a row of the list is admitted, its own port's or, on a write
/// port, its read port's; and a row under the grant for the merge grant
/// and a person's own token alone.
pub(crate) fn k3(w: u8, p: u8, m: u8) {
    let (who, port, method) = (who(w), port(p), word(m));
    if decide(&who, port, method).is_ok() {
        let row = ROWS
            .iter()
            .find(|r| (r.port == port || Some(r.port) == reads_of(port)) && r.method == method);
        let Some(row) = row else {
            panic!("an unlisted call was admitted");
        };
        assert!(!row.grant || matches!(who, Who::CycleMerge | Who::Person(_)));
    }
}

/// K4: an admitted call is one the host's scope rule allows its actor,
/// the session's own; and a person's is one of a person's methods.
pub(crate) fn k4(w: u8, p: u8, m: u8) {
    let (who, port, method) = (who(w), port(p), word(m));
    if let Ok(lent) = decide(&who, port, method) {
        assert_eq!(lent.by, who.actor());
        assert!(may(&lent.by, port, method));
        if matches!(who, Who::Person(_)) {
            assert!(serves_person(port.name(), method));
        }
    }
}

/// K5: the lend is total: every admitted call has its row, and the row is
/// the table's for the session and the port.
pub(crate) fn k5(w: u8, p: u8, m: u8) {
    let (who, port, method) = (who(w), port(p), word(m));
    let Ok(lent) = decide(&who, port, method) else {
        return;
    };
    assert_eq!(lent, choose(&who, port));
    let want = match who {
        Who::Cycle | Who::CycleMerge => {
            if matches!(port, Port::BlueprintWrites | Port::TicketWrites) {
                Source::App
            } else {
                Source::Lender
            }
        }
        Who::Turn => Source::Turn,
        Who::Person(_) => Source::Person,
    };
    assert_eq!(lent.from, want);
}

/// K6: only the end, and a chunk of a call asked as a stream, gives the
/// container anything.
pub(crate) fn k6(k: u8, stream: bool) {
    let kind = KINDS[usize::from(k) % KINDS.len()];
    let want = kind == Kind::End || (kind == Kind::Chunk && stream);
    assert_eq!(passes(kind, stream), want);
}

#[cfg(kani)]
mod harnesses {
    #[kani::proof]
    fn k1_length() {
        super::k1(kani::any());
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn k2_members() {
        super::k2(
            kani::any(),
            kani::any(),
            kani::any(),
            kani::any(),
            kani::any(),
        );
    }

    #[kani::proof]
    #[kani::unwind(40)]
    fn k3_only_rows() {
        super::k3(kani::any(), kani::any(), kani::any());
    }

    #[kani::proof]
    #[kani::unwind(40)]
    fn k4_within_the_scopes() {
        super::k4(kani::any(), kani::any(), kani::any());
    }

    #[kani::proof]
    #[kani::unwind(40)]
    fn k5_lend_total() {
        super::k5(kani::any(), kani::any(), kani::any());
    }

    #[kani::proof]
    fn k6_end_and_stream_alone() {
        super::k6(kani::any(), kani::any());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k1_holds_at_the_edges_and_between() {
        let max = u32::try_from(FORGE_MAX).expect("FORGE_MAX fits a frame head");
        for len in [0, 1, max - 1, max, max + 1, u32::MAX] {
            k1(len);
        }
        let mut seed = crate::fuzz::Seeded::new(11);
        for _ in 0..10_000 {
            k1(seed.u32());
        }
    }

    #[test]
    fn k2_holds_for_every_key_set() {
        for n in 0..5 {
            for a in 0..8 {
                for b in 0..8 {
                    for c in 0..8 {
                        for d in 0..8 {
                            k2(n, a, b, c, d);
                        }
                    }
                }
            }
        }
    }

    /// Every session, port and word.
    fn every(check: fn(u8, u8, u8)) {
        for w in 0..4 {
            for p in 0..PORTS.len() as u8 {
                for m in 0..WORDS.len() as u8 {
                    check(w, p, m);
                }
            }
        }
    }

    #[test]
    fn k3_holds_for_every_call() {
        every(k3);
    }

    #[test]
    fn k4_holds_for_every_call() {
        every(k4);
    }

    #[test]
    fn k5_holds_for_every_call() {
        every(k5);
    }

    #[test]
    fn k6_holds_for_every_kind() {
        for k in 0..6 {
            k6(k, false);
            k6(k, true);
        }
    }

    /// The words of the proofs hold every row of the list, so the proofs
    /// reach each.
    #[test]
    fn the_words_of_the_proofs_name_every_row() {
        for row in ROWS {
            assert!(WORDS.contains(&row.method), "{}", row.method);
        }
    }
}
