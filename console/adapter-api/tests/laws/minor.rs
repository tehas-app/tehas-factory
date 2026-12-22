//! The world's minor 3.1.0 under the host. A component built for 3.0.0
//! (the probe of `Kind::Older`) instantiates and serves as it did, and is
//! sent nothing of what 3.1.0 added: the code host's `diff` and
//! `merge-ways`, its writes' `set-draft` and `merge-as`, and the runs
//! handle answer `refused` of `unsupported` before anything reaches the
//! site, the pin's question of the project's facts among it. A component
//! of 3.1.0 (the forwarding probe) loads beside it and answers the code
//! host's four through the host; the host does not ask it the runs yet,
//! so under it the runs handle answers `refused` of `unsupported` until
//! the host serves it.

use std::sync::Arc;

use crate::probe::{self, HostGives, Kind, Lie, MEMORY};
use tehas_adapter_api::imports;
use tehas_adapter_api::shim::Adapter;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::*;

const C: Caller = Caller::new("test.adapter.minor");

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn unsupported<T>() -> Got<T> {
    Err(Outcome::Refused(Refusal::Unsupported))
}

/// The version of the world the probe of `kind` imports.
fn version(kind: Kind) -> Option<&'static str> {
    let (engine, component, _) = probe::probe(kind);
    imports::version_of(component, engine)
}

/// The adapter of `kind` over the fake of `w`, its writes pinned to the
/// world's own project: a write that asked the pin's question would send
/// a read of the project's facts.
fn pinned(w: &World, kind: Kind) -> Adapter<probe::Host> {
    let gives = HostGives {
        pin: Some(w.project_id()),
        ..HostGives::new(Arc::new(SameItem))
    };
    probe::made_linked(
        FakeSite::new(w),
        Lie::None,
        Arc::default(),
        MEMORY,
        kind,
        gives,
    )
    .expect("the component instantiates under this host")
}

/// The adapter answers what 3.0.0 had.
fn serves_the_old(adapter: &Adapter<probe::Host>) {
    assert!(!adapter.realms().is_empty(), "the site answers its realms");
    let mut reads = adapter.code_host(&full(), C).expect("the code host opens");
    assert!(reads.facts().is_ok(), "a read of 3.0.0 is served");
}

/// The code host's reads 3.1.0 added, each refused as unsupported.
fn code_host_refuses(adapter: &Adapter<probe::Host>, no: ChangeNo) {
    let mut reads = adapter.code_host(&full(), C).expect("the code host opens");
    let mut sink = Vec::new();
    assert_eq!(reads.diff(no, 1000, &mut sink), unsupported());
    assert!(sink.is_empty(), "no byte of a diff was written");
    assert_eq!(reads.merge_ways(), unsupported());
}

/// The code host's writes 3.1.0 added, each refused as unsupported, the
/// merges that drop the head among them.
fn code_host_writes_refuse(adapter: &Adapter<probe::Host>, no: ChangeNo) {
    let mut writes = adapter
        .code_host_writes(&full(), C)
        .expect("the code host's writes open");
    assert_eq!(writes.set_draft(no, true), unsupported());
    let head = CommitId::new("a".repeat(40)).unwrap();
    for (subject, drop_head) in [(Some("subject"), true), (None, true), (None, false)] {
        assert_eq!(
            writes.merge_as(no, &head, MergeHow::Squash, subject, drop_head),
            unsupported(),
            "merge-as with subject {subject:?} and drop_head {drop_head}"
        );
    }
}

/// The code host's reads 3.1.0 added, answered through the component:
/// the diff a sink the host sends, the merge ways the project's.
fn code_host_answers(adapter: &Adapter<probe::Host>, w: &World, no: ChangeNo) {
    let mut reads = adapter.code_host(&full(), C).expect("the code host opens");
    let mut sink = Vec::new();
    reads.diff(no, 1000, &mut sink).expect("the diff is sent");
    let mut want = Vec::new();
    let mut direct = FakeSite::new(w).code_host(&full(), C).unwrap();
    direct.diff(no, 1000, &mut want).unwrap();
    assert_eq!(sink, want, "the diff is the site's, whole");
    assert!(!sink.is_empty(), "the change has a diff");
    let ways = reads.merge_ways().expect("the merge ways are read");
    assert_eq!(ways, direct.merge_ways().unwrap());
}

/// The code host's writes 3.1.0 added, made through the component: a
/// draft made and undone, and a merge that drops the head.
fn code_host_writes_answer(adapter: &Adapter<probe::Host>, w: &World, no: ChangeNo) {
    let mut writes = adapter
        .code_host_writes(&full(), C)
        .expect("the code host's writes open");
    writes.set_draft(no, true).expect("a draft is made");
    assert!(writes.change(no, ALL_MAX).unwrap().digest.draft);
    writes.set_draft(no, false).expect("and undone");
    let head = w.head("work").expect("the change's head");
    writes
        .merge_as(no, &head, MergeHow::Squash, Some("Land the work"), true)
        .expect("the change merges");
    assert_eq!(w.head("work"), None, "its head was dropped");
}

/// The runs handle 3.1.0 added, refused as unsupported.
fn runs_refuse(adapter: &Adapter<probe::Host>) {
    assert_eq!(
        adapter.runs(&full(), C).err(),
        Some(Outcome::Refused(Refusal::Unsupported))
    );
}

#[test]
fn a_component_of_3_0_0_loads_and_refuses_what_3_1_0_added() {
    assert_eq!(version(Kind::Older), Some("3.0.0"));
    let w = World::same_item();
    let adapter = pinned(&w, Kind::Older);
    serves_the_old(&adapter);
    let no = ChangeNo::new(1).unwrap();
    let (sent, meter, wrote) = (w.sent(), adapter.meter(), w.wrote());
    code_host_refuses(&adapter, no);
    code_host_writes_refuse(&adapter, no);
    runs_refuse(&adapter);
    assert_eq!(w.sent(), sent, "no request reached the site");
    assert_eq!(adapter.meter(), meter, "the meter did not move");
    assert_eq!(w.wrote(), wrote, "nothing was written");
}

#[test]
fn a_component_of_3_1_0_answers_the_code_hosts_new_methods_and_not_the_runs_yet() {
    assert_eq!(version(Kind::Forward), Some(imports::VERSION));
    let w = World::same_item().change(50, "work", |c| c.title("work"));
    w.put_file("work", "notes.txt", b"the work");
    let adapter = pinned(&w, Kind::Forward);
    serves_the_old(&adapter);
    let no = ChangeNo::new(50).unwrap();
    code_host_answers(&adapter, &w, no);
    code_host_writes_answer(&adapter, &w, no);
    runs_refuse(&adapter);
}
