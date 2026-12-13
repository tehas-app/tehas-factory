//! The Idempotency-Key the factory never sends (spec 10.10): today the
//! word is pinned in unit only, at `adapter-api/src/http/rules.rs`
//! (`headers_go_by_allow_list`: the name is on no grant's list and no
//! extra can name it) and in the mint's request law beside the wire.
//! These laws prove it end to end: through the served host and the
//! gate, the fake supplier records every byte, and no request of the
//! factory ever carries the header; a replayed key, and a key that
//! rides a different body, reach it neither. The upstream has no
//! idempotency store (10.4): the factory must not create one, and what
//! the fake reads is the proof.

use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Rule};
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::Decision;
use tehas_adapter_api::sockets::{Port, Socket};

use super::supplier::{attack, fine, A};
use super::Host;
use super::{
    begin, chain, form, get, items, open, read_route, stamp_entries, Rig, Turn, INSTANCE_A,
};

/// The gate refuses the header the grant never named, and the wire
/// refuses it even from a full `Outgoing`: nothing with that name ever
/// reaches the supplier, whatever the adapter asks.
#[test]
fn an_idempotency_key_the_adapter_asks_is_refused_before_the_wire() {
    let f = attack(A, vec![fine()]);
    let mut c = items(f);
    let req = tehas_adapter_api::bindings::tehas::adapter::http::Outbound {
        headers: vec![("idempotency-key".to_string(), "replay-1".to_string())],
        ..get()
    };
    assert_eq!(
        c.gate.request(req).map(|_| ()),
        Err(Error::Refused(Rule::Header))
    );
    assert_eq!(c.last(), Decision::Refused(Rule::Header));
    assert_eq!(c.supplier.accepts(), 0, "the fake read nothing");
}

/// No grant can name the header: the allow list is closed against it,
/// so the wire's refusal is beyond reach by grant alone.
#[test]
fn no_grant_names_the_idempotency_key() {
    let grant = tehas_adapter_api::http::grant::Grant::new(
        vec![super::api_origin()],
        &["idempotency-key"],
        &[],
    );
    assert!(
        grant.is_err(),
        "a grant that names the key is no grant at all"
    );
}

/// A replayed key, and a key carried by a different body, never reach
/// the supplier: three asks of the same key over one chain, and the
/// fake takes no connection at all. The upstream keeps no idempotency
/// store, and the factory sends no word that would need one.
#[test]
fn a_replayed_key_never_reaches_the_supplier() {
    let f = attack(A, vec![fine(), fine(), fine()]);
    let mut c = chain(f, super::Plan::default());
    begin(
        &mut c,
        "ticket-writes.add_comment",
        Credential::None,
        vec![super::read_route(), super::write_route()],
        2,
    );
    let key = tehas_adapter_api::bindings::tehas::adapter::http::Outbound {
        headers: vec![("Idempotency-Key".to_string(), "same-key-twice".to_string())],
        ..get()
    };
    // The same key, once on a read and twice on bodies that differ.
    for body in [
        None,
        Some(b"{\"a\":1}".to_vec()),
        Some(b"{\"b\":2}".to_vec()),
    ] {
        let req = tehas_adapter_api::bindings::tehas::adapter::http::Outbound {
            body: body.clone(),
            ..key.clone()
        };
        assert_eq!(
            c.gate.request(req).map(|_| ()),
            Err(Error::Refused(Rule::Header))
        );
    }
    assert_eq!(c.supplier.accepts(), 0, "no connection, no replay");
    assert!(!c.supplier.saw("idempotency"), "no byte of the word");
}

/// End to end, through the served adapter host: the caller opens its
/// call on the plugin gate's socket, the request goes out through the
/// host's own client, and every byte the fake supplier read is checked
/// for the word. It is in none of them: the factory sends its own
/// headers, never an idempotency key.
#[test]
fn the_factory_never_sends_an_idempotency_key_end_to_end() {
    let f = attack(A, vec![fine(), fine()]);
    let up = super::client(f.port, &["upstream-a"], "client-long");
    let rig = Rig::start(INSTANCE_A, Some(up));
    // The gate holds every stamp to the instance that formed it, so A
    // forms the two ids it will present before either call goes.
    let (id_read, id_write) = ([17u8; 16], [18u8; 16]);
    form(INSTANCE_A, id_read);
    form(INSTANCE_A, id_write);
    // One read turn, one write turn: both go out, neither rides a key.
    rig.turn(Turn {
        credential: Credential::None,
        routes: vec![read_route()],
        ..Default::default()
    });
    rig.turn(Turn {
        method: "POST",
        body: Some(b"{}".to_vec()),
        credential: Credential::None,
        routes: vec![super::write_route()],
        writes: 1,
        ..Default::default()
    });
    let mut conn = rig.connect(Socket::PluginGate);
    let _ = open(&mut conn, Port::Identity, stamp_entries(Some(id_read)));
    let _ = open(&mut conn, Port::Identity, stamp_entries(Some(id_write)));
    let looks = rig.looks();
    assert_eq!(looks.len(), 2);
    for look in &looks {
        assert_eq!(
            look.sent.map(|_| ()),
            Ok(()),
            "the request went: {:?}",
            look.decision
        );
        assert_eq!(look.decision, Some(Decision::Answered));
    }
    let saw = String::from_utf8_lossy(&f.plain()).to_lowercase();
    assert!(
        !saw.contains("idempotency"),
        "the word never went out: {saw}"
    );
    assert!(
        !saw.contains("authorization"),
        "no credential either: {saw}"
    );
    assert!(saw.contains("tehas-request-id"), "its own id did: {saw}");
}
