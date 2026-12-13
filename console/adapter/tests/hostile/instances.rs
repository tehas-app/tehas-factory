//! A grant, token or socket of one instance reused from another (spec
//! 10.10; row "A grant, token or socket of one instance is used by
//! another"). The per-call death of a token is pinned in
//! `tests/token_handle_laws.rs` and the mint's socket rule in
//! `tests/mint_laws.rs` (`no_other_socket_mints`); the stamp's thread
//! binding in `tests/stamp_laws.rs`
//! (`the_frames_stamp_reaches_the_gate_on_its_thread_alone_and_is_gone_
//! at_the_next_call`). This kit law pins what the in-process gate
//! actually holds: one instance's stamped call sends its request id
//! and its resolved addresses, that send is witnessed first, and the
//! other instance's call with an unformed stamp, on its own host and
//! socket directory, is held unsent while its scripted fake records
//! no byte. The separation the 11.4 row names beyond this form
//! hold, the socket directory, the group and the peer check, is the
//! kernel side of 10.5's laws on a privileged runner: this kit
//! records that half OPEN, owed to the environment decision. The
//! product half landed with the gate's stamp provenance laws
//! (tehas-app/tehas-factory#4854, landed 2026-12-13): the gate holds
//! every stamp to the instance that formed it.

use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{Cause, Decision, Fault};
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_ports::Sent;

use super::supplier::{attack, fine, A};
use super::{open, read_route, stamp_entries, Rig, Turn, INSTANCE_A, INSTANCE_B};

/// Instance A's call of the shared 16 byte id leaves stamped, answered,
/// and its id seen on A's fake: those witnesses are asserted before
/// anything of B exists or happens, so the rig shape is proven able to
/// send. Only then does B, a second host with its own socket directory
/// and its own listening fake, open its port with a stamp that carries
/// the resolved name but no request id: the very same rig shape that
/// sent A's call must hold this one unsent, B's fake must take no
/// connection, and its record must hold no byte. The difference
/// between the two halves is exactly the form of the stamp.
#[test]
fn the_gate_holds_an_unformed_stamp_of_the_other_instance_unsent() {
    // One 16 byte id that A alone makes and sends. A's fake is
    // scripted with an act, so A's request is taken, answered and
    // recorded: the send the witnesses below name.
    let id = [9u8; 16];
    let f_a = attack(A, vec![fine()]);
    let rig_a = Rig::start(
        INSTANCE_A,
        Some(super::client(f_a.port, &["upstream-a"], "client-long")),
    );
    rig_a.turn(Turn {
        credential: Credential::None,
        routes: vec![read_route()],
        ..Default::default()
    });
    let mut conn_a = rig_a.connect(Socket::Dispatch);
    let _ = open(&mut conn_a, Port::Tickets, stamp_entries(Some(id)));
    // The positive witness, asserted before anything of B happens: A
    // opened with that id, its decision is Answered, and A's fake read
    // the request id line, so the id is established as sent material
    // of A. B's stamp below carries the resolved name but no id at
    // all: the form check holds it on the absent entry, and the
    // per-instance carry-over of a formed id is refused by the gate's
    // stamp provenance laws (tehas-app/tehas-factory#4854, landed
    // 2026-12-13): the gate holds every stamp to the instance that
    // formed it. The 10.5 peer laws on the privileged runner keep the
    // kernel half.
    let looks_a = rig_a.looks();
    assert_eq!(looks_a.len(), 1);
    assert_eq!(looks_a[0].decision, Some(Decision::Answered));
    let saw_a = String::from_utf8_lossy(&f_a.plain()).to_lowercase();
    assert!(
        saw_a.contains("tehas-request-id: 09"),
        "A's own id: {saw_a}"
    );
    // Only now does B exist: its own host, its own socket directory,
    // its own fake scripted with an act, so a genuine dial from B is
    // taken, answered and recorded there, as A's half just showed. B's
    // caller brings a stamp without a request id: the gate's form
    // check holds the call unsent. The rest of the row, the kernel
    // side peer check, is recorded OPEN; the product half landed with
    // the gate's stamp provenance laws (tehas-app/tehas-factory#4854,
    // landed 2026-12-13).
    let f_b = attack(A, vec![fine()]);
    let rig_b = Rig::start(
        INSTANCE_B,
        Some(super::client(f_b.port, &["upstream-a"], "client-long")),
    );
    rig_b.turn(Turn {
        credential: Credential::None,
        routes: vec![read_route()],
        ..Default::default()
    });
    let mut conn_b = rig_b.connect(Socket::Dispatch);
    let _ = open(&mut conn_b, Port::Tickets, stamp_entries(None));
    let looks_b = rig_b.looks();
    assert_eq!(looks_b.len(), 1);
    assert_eq!(
        looks_b[0].decision,
        Some(Decision::Failed(Fault::Upstream(Sent::No, Cause::Unformed))),
        "B's stamp lacks the request id: the identical rig shape that sent A's call holds this one unsent"
    );
    assert_eq!(f_b.accepts(), 0, "nothing of B left, held unsent");
    assert!(f_b.plain().is_empty(), "B's fake read no byte");
    // And A's id is in nothing B's path took: B's fake, scripted and
    // waiting, took no connection and read no byte.
    assert!(!f_b.saw("tehas-request-id"));
}
