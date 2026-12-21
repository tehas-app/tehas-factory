//! The world's minor 3.1.0 under the host. A component built for 3.0.0
//! (the probe of `Kind::Older`) instantiates and serves as it did, and a
//! component of 3.1.0 (the forwarding probe) loads beside it. The host
//! does not ask a component for what 3.1.0 added yet, so under either the
//! code host's `diff` and `merge-ways`, its writes' `set-draft` and
//! `merge-as`, and the runs handle answer `refused` of `unsupported`.

use std::sync::Arc;

use crate::probe::{self, Kind, Lie, MEMORY};
use tehas_adapter_api::imports;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::*;

const C: Caller = Caller::new("test.adapter.minor");

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

/// The version of the world the probe of `kind` imports.
fn version(kind: Kind) -> Option<&'static str> {
    let (engine, component, _) = probe::probe(kind);
    imports::version_of(component, engine)
}

/// The adapter of `kind` over the fake answers what 3.0.0 had and refuses
/// each method 3.1.0 added as unsupported.
fn serves_the_old_and_refuses_the_new(kind: Kind) {
    let w = World::same_item();
    let adapter = probe::made(FakeSite::new(&w), Lie::None, Arc::default(), MEMORY, kind)
        .expect("the component instantiates under this host");
    let unsupported = Err(Outcome::Refused(Refusal::Unsupported));
    assert!(!adapter.realms().is_empty(), "the site answers its realms");
    let mut reads = adapter.code_host(&full(), C).expect("the code host opens");
    assert!(reads.facts().is_ok(), "a read of 3.0.0 is served");
    let no = ChangeNo::new(1).unwrap();
    let mut sink = Vec::new();
    assert_eq!(reads.diff(no, 1000, &mut sink), unsupported);
    assert!(sink.is_empty());
    assert_eq!(
        reads.merge_ways(),
        Err(Outcome::Refused(Refusal::Unsupported))
    );
    let mut writes = adapter
        .code_host_writes(&full(), C)
        .expect("the code host's writes open");
    assert_eq!(writes.set_draft(no, true), unsupported);
    let head = CommitId::new("a".repeat(40)).unwrap();
    assert_eq!(
        writes.merge_as(no, &head, MergeHow::Squash, Some("subject"), true),
        unsupported
    );
    assert_eq!(
        adapter.runs(&full(), C).err(),
        Some(Outcome::Refused(Refusal::Unsupported))
    );
}

#[test]
fn a_component_of_3_0_0_loads_and_refuses_what_3_1_0_added() {
    assert_eq!(version(Kind::Older), Some("3.0.0"));
    serves_the_old_and_refuses_the_new(Kind::Older);
}

#[test]
fn a_component_of_3_1_0_loads_and_the_host_does_not_ask_it_the_new_methods_yet() {
    assert_eq!(version(Kind::Forward), Some(imports::VERSION));
    serves_the_old_and_refuses_the_new(Kind::Forward);
}
