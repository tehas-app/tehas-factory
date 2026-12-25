//! The proofs K1 to K6. Each property is a function of a few small
//! inputs: under Kani a harness hands it every input, and the unit tests
//! at the foot walk the same domain, so a property that fails is seen
//! in the gate's tests too.

use tehas_adapter_api::frame::{Kind, MAX_FRAME};
use tehas_adapter_api::lend::{serves_person, PERSON_METHODS};
use tehas_adapter_api::may;
use tehas_adapter_api::sockets::Port;
use tehas_ports::{Actor, PersonKey, Scope};

use crate::allow::{reads_of, ROWS};
use crate::lend::{choose, decide, Source, Who, MERGE};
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
pub(crate) const WORDS: [&str; 44] = [
    "blueprint",
    "comments",
    "search",
    "ticket",
    "recent",
    "marks",
    "label-names",
    "untold",
    "link",
    "read-page",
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
    "runs",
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

/// The session `i` names, of the three.
pub(crate) fn who(i: u8) -> Who {
    match i % 3 {
        0 => Who::Cycle,
        1 => Who::Turn,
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
/// port, its read port's; and a row under the grant for a cycle's one merge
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
        let merges = is_cycles_merge(&who, port, method);
        assert!(!row.grant || merges || matches!(who, Who::Person(_)));
    }
}

/// Whether the call is the one a cycle asks under the merge grant.
fn is_cycles_merge(who: &Who, port: Port, method: &str) -> bool {
    *who == Who::Cycle && port == Port::CodeHostWrites && method == MERGE
}

/// The actor of an admitted call: the merge grant for a cycle's one merge,
/// and the session's own for every other.
fn actor(who: &Who, port: Port, method: &str) -> Actor {
    if is_cycles_merge(who, port, method) {
        Actor::Ours(Scope::CycleMerge)
    } else {
        who.actor()
    }
}

/// K4: an admitted call is one the host's scope rule allows its actor,
/// the merge grant for a cycle's one merge and the session's own for every
/// other; and a person's is one of a person's methods, or
/// a row that sends nothing, asked on its own port.
pub(crate) fn k4(w: u8, p: u8, m: u8) {
    let (who, port, method) = (who(w), port(p), word(m));
    if let Ok(lent) = decide(&who, port, method) {
        assert_eq!(lent.by, actor(&who, port, method));
        assert!(may(&lent.by, port, method));
        if matches!(who, Who::Person(_)) {
            let unsent = ROWS
                .iter()
                .any(|r| r.port == port && r.method == method && !r.sends);
            assert!(unsent || serves_person(port.name(), method));
        }
    }
}

/// K5: the lend is total: every admitted call has its row, and the row is
/// the table's for the session and the port, or none for a call that sends
/// nothing.
pub(crate) fn k5(w: u8, p: u8, m: u8) {
    let (who, port, method) = (who(w), port(p), word(m));
    let Ok(lent) = decide(&who, port, method) else {
        return;
    };
    let sends = ROWS
        .iter()
        .find(|r| (r.port == port || Some(r.port) == reads_of(port)) && r.method == method)
        .is_none_or(|r| r.sends);
    if !sends {
        assert_eq!(lent.from, None);
        return;
    }
    assert_eq!(lent.from, choose(&who, port).from);
    assert_eq!(lent.by, actor(&who, port, method));
    let want = match who {
        Who::Cycle => {
            if matches!(port, Port::BlueprintWrites | Port::TicketWrites) {
                Source::App
            } else {
                Source::Lender
            }
        }
        Who::Turn => Source::Turn,
        Who::Person(_) => Source::Person,
    };
    assert_eq!(lent.from, Some(want));
}

/// K6: only the end, and a chunk of a call asked as a stream, gives the
/// container anything.
pub(crate) fn k6(k: u8, stream: bool) {
    let kind = KINDS[usize::from(k) % KINDS.len()];
    let want = kind == Kind::End || (kind == Kind::Chunk && stream);
    assert_eq!(passes(kind, stream), want);
}

/// `serves_person` without the `String` that `method.replace('_', "-")`
/// allocates, which no Kani run of K3, K4 or K5 on a person's session
/// gets through: the K3, K4 and K5 harnesses stub it in. It is the same function
/// on every input, not only on the proofs' domain: `'_'` and `'-'` are
/// one byte each, and no other character's UTF-8 holds the byte of `'_'`,
/// so the replace maps byte by byte and keeps the length.
/// `the_model_of_serves_person_is_serves_person` checks the two equal on
/// every port word and method word the proofs ask, and more.
pub(crate) fn serves_person_model(port: &str, method: &str) -> bool {
    // The table's own word for a blueprint's open.
    let method = if port == "blueprint-writes" && method == "open" {
        "open-blueprint"
    } else {
        method
    };
    let hyphened = |m: &str| {
        m.len() == method.len()
            && m.bytes()
                .zip(method.bytes())
                .all(|(a, b)| a == if b == b'_' { b'-' } else { b })
    };
    let fits = |m: &str| m == method || hyphened(m);
    PERSON_METHODS.iter().any(|(p, m)| *p == port && fits(m))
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

    // K3, K4 and K5, split. The original harness of each handed `k3`,
    // `k4` or `k5` three `kani::any()` u8 that `who`, `port` and `word`
    // take modulo 3, 12 and 44: their domain is every (session, port,
    // word) of `who(0..3)` x `PORTS` x `WORDS`, 1584 calls, and no Kani
    // run of it ended (K3: 42 minutes at 43 GB; K4 and K5: over 35 minutes
    // at 20 to 40 GB). Here each of the 36 pairs (session, port) has a
    // harness of its own for K3, one for K4 and one for K5,
    // with the session and the port concrete and the word symbolic,
    // `any_word()`: any index below `WORDS.len()`, which `word` maps onto
    // itself, so the harness asks every word of the list. The 36 pairs
    // are all of `0..3` x `0..PORTS.len()`, each once: the unit test
    // `the_split_names_every_pair_once_by_its_name` fails if one is missing,
    // named twice or under another's name. A `const` assertion here would not
    // do: Kani builds and proves past one that fails.
    // So the 36 harnesses of a property ask exactly the 1584 calls the
    // original did, no fewer and none outside them, and assert all it
    // asserted. A u8 of the
    // original at or above 3, 12 or 44 asks the same call as its residue,
    // since `who`, `port` and `word` read nothing but the residue; and
    // `any_word()` assumes only that the index is below `WORDS.len()`,
    // which leaves out no word. For K3 that is: on every session, port and
    // word, an admitted call has its row, its own port's or its read
    // port's, and a row under the grant is admitted to a cycle's one merge
    // and a person's session alone.
    //
    // A person's session asks `serves_person`, whose `method.replace`
    // allocates a `String`: with a symbolic word Kani does not get through
    // it (one pair ran past 15 minutes). Every split harness stubs it with
    // `serves_person_model`, the same function without the allocation;
    // the unit test `the_model_of_serves_person_is_serves_person` holds
    // the two equal on every port word and word of the proofs, and the
    // model's doc comment says why they are equal on every input. A
    // harness of the cycle's or the turn's session
    // never reaches it (`decide` and `k4` ask it of a person's alone).
    // K3 asks it only through `decide`, and asserts nothing of it, so
    // the same equality carries K3 over to `serves_person`.
    //
    // Unwind 42: the longest loop these calls run is a person's search of
    // the 41 of `PERSON_METHODS`, which needs 41 passes and the exit test.
    // The others are shorter: a search of the 35 rows of `ROWS`, `row_of`'s
    // and the ones K3, K4 and K5 make themselves, the 19 ticket write
    // words of `may`, and the byte compares of words of at most 16 bytes
    // (`code-host-writes`). Kani checks the bound (unwinding assertions),
    // so one too small fails the proof rather than passing it.

    /// Any index of `WORDS`.
    fn any_word() -> u8 {
        let m: u8 = kani::any();
        kani::assume(usize::from(m) < super::WORDS.len());
        m
    }

    /// A K3, a K4 and a K5 harness for each (session, port) named.
    macro_rules! split {
        ($($k3:ident $k4:ident $k5:ident = $w:literal, $p:literal;)*) => {
            $(
                #[kani::proof]
                #[kani::unwind(42)]
                #[kani::stub(tehas_adapter_api::lend::serves_person, super::serves_person_model)]
                fn $k3() {
                    super::k3($w, $p, any_word());
                }

                #[kani::proof]
                #[kani::unwind(42)]
                #[kani::stub(tehas_adapter_api::lend::serves_person, super::serves_person_model)]
                fn $k4() {
                    super::k4($w, $p, any_word());
                }

                #[kani::proof]
                #[kani::unwind(42)]
                #[kani::stub(tehas_adapter_api::lend::serves_person, super::serves_person_model)]
                fn $k5() {
                    super::k5($w, $p, any_word());
                }
            )*
        };
    }

    split! {
        k3_cycle_site k4_cycle_site k5_cycle_site = 0, 0;
        k3_cycle_tickets k4_cycle_tickets k5_cycle_tickets = 0, 1;
        k3_cycle_ticket_writes k4_cycle_ticket_writes k5_cycle_ticket_writes = 0, 2;
        k3_cycle_blueprints k4_cycle_blueprints k5_cycle_blueprints = 0, 3;
        k3_cycle_blueprint_writes k4_cycle_blueprint_writes k5_cycle_blueprint_writes = 0, 4;
        k3_cycle_code_host k4_cycle_code_host k5_cycle_code_host = 0, 5;
        k3_cycle_code_host_writes k4_cycle_code_host_writes k5_cycle_code_host_writes = 0, 6;
        k3_cycle_identity k4_cycle_identity k5_cycle_identity = 0, 7;
        k3_cycle_board k4_cycle_board k5_cycle_board = 0, 8;
        k3_cycle_runs k4_cycle_runs k5_cycle_runs = 0, 9;
        k3_cycle_mint k4_cycle_mint k5_cycle_mint = 0, 10;
        k3_cycle_credential k4_cycle_credential k5_cycle_credential = 0, 11;
        k3_turn_site k4_turn_site k5_turn_site = 1, 0;
        k3_turn_tickets k4_turn_tickets k5_turn_tickets = 1, 1;
        k3_turn_ticket_writes k4_turn_ticket_writes k5_turn_ticket_writes = 1, 2;
        k3_turn_blueprints k4_turn_blueprints k5_turn_blueprints = 1, 3;
        k3_turn_blueprint_writes k4_turn_blueprint_writes k5_turn_blueprint_writes = 1, 4;
        k3_turn_code_host k4_turn_code_host k5_turn_code_host = 1, 5;
        k3_turn_code_host_writes k4_turn_code_host_writes k5_turn_code_host_writes = 1, 6;
        k3_turn_identity k4_turn_identity k5_turn_identity = 1, 7;
        k3_turn_board k4_turn_board k5_turn_board = 1, 8;
        k3_turn_runs k4_turn_runs k5_turn_runs = 1, 9;
        k3_turn_mint k4_turn_mint k5_turn_mint = 1, 10;
        k3_turn_credential k4_turn_credential k5_turn_credential = 1, 11;
        k3_person_site k4_person_site k5_person_site = 2, 0;
        k3_person_tickets k4_person_tickets k5_person_tickets = 2, 1;
        k3_person_ticket_writes k4_person_ticket_writes k5_person_ticket_writes = 2, 2;
        k3_person_blueprints k4_person_blueprints k5_person_blueprints = 2, 3;
        k3_person_blueprint_writes k4_person_blueprint_writes k5_person_blueprint_writes = 2, 4;
        k3_person_code_host k4_person_code_host k5_person_code_host = 2, 5;
        k3_person_code_host_writes k4_person_code_host_writes k5_person_code_host_writes = 2, 6;
        k3_person_identity k4_person_identity k5_person_identity = 2, 7;
        k3_person_board k4_person_board k5_person_board = 2, 8;
        k3_person_runs k4_person_runs k5_person_runs = 2, 9;
        k3_person_mint k4_person_mint k5_person_mint = 2, 10;
        k3_person_credential k4_person_credential k5_person_credential = 2, 11;
    }

    #[kani::proof]
    fn k6_end_and_stream_alone() {
        super::k6(kani::any(), kani::any());
    }
}

/// The rows of the table of `call!` in the text of a source file, sorted. The
/// tables are built under Kani alone, so a test reads them from the source.
#[cfg(test)]
pub(crate) fn rows<'a>(source: &'a str, call: &str) -> Vec<&'a str> {
    let (_, table) = source
        .split_once(&format!("\n    {call}! {{\n"))
        .expect("the table begins");
    let (table, _) = table.split_once("\n    }\n").expect("the table ends");
    let mut rows: Vec<&str> = table.lines().map(str::trim).collect();
    rows.sort_unstable();
    rows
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
        for w in 0..3 {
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

    /// The model the K3, K4 and K5 harnesses stub in for `serves_person` is
    /// `serves_person` on every port word and every word of the proofs,
    /// on each method word of a person and its underscored spelling, on
    /// the open, and on words that are near misses.
    #[test]
    fn the_model_of_serves_person_is_serves_person() {
        let mut ports: Vec<&str> = PORTS.iter().map(|p| p.name()).collect();
        ports.extend(["", "code_host", "code-host-write", "tickets ", "Identity"]);
        let mut methods: Vec<String> = WORDS.iter().map(|w| w.to_string()).collect();
        for (_, m) in PERSON_METHODS {
            methods.push(m.to_string());
            methods.push(m.replace('-', "_"));
            methods.push(format!("{m}-"));
            methods.push(m[..m.len() - 1].to_string());
        }
        methods.extend(
            [
                "open",
                "open_",
                "_",
                "-",
                "merge-_as",
                "merge__as",
                "me_",
                "é",
                "merge_é",
            ]
            .map(String::from),
        );
        let mut served = 0;
        for port in &ports {
            for method in &methods {
                let want = serves_person(port, method);
                assert_eq!(serves_person_model(port, method), want, "{port} {method}");
                served += usize::from(want);
            }
        }
        // The check is not empty on either side.
        assert!(served > 0 && served < ports.len() * methods.len());
    }

    /// The table of `split!` has a row for every session and port, once, and
    /// the names of a row say its session and its port.
    #[test]
    fn the_split_names_every_pair_once_by_its_name() {
        let mut want = Vec::new();
        for (w, session) in ["cycle", "turn", "person"].iter().enumerate() {
            let named = match who(w as u8) {
                Who::Cycle => "cycle",
                Who::Turn => "turn",
                _ => "person",
            };
            assert_eq!(*session, named);
            for (p, port) in PORTS.iter().enumerate() {
                let at = format!("{session}_{}", port.name().replace('-', "_"));
                want.push(format!("k3_{at} k4_{at} k5_{at} = {w}, {p};"));
            }
        }
        want.sort_unstable();
        assert_eq!(rows(include_str!("proofs.rs"), "split"), want);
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
