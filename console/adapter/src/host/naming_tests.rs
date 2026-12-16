//! The host names the one repository an instance serves (tehas-app/
//! tehas-factory#4899): the site gains one configuration, the words of
//! the repository the instance's setting gives, and the host names them
//! to the component once, before the first handle of that instance
//! opens. A copy built before the naming, which gives no such export,
//! keeps instantiating and serving as it did: the host names nothing
//! for that, and holds nothing. And a host with no repository in its
//! settings names none and loads, as it did with no routes file.
//!
//! The naming kind of the laws' fixture records what the site was told,
//! in order against the opening of its first handle, and answers that
//! record as the word of a mark: an `N` and the words per naming, an
//! `O` and a `;` per opened handle.

use std::fs;

use tehas_adapter_api::lend::Desk;
use tehas_ports::{self as p, Site};

use super::sent_tests::common::{component, component_built_before, full, temp, Kind, C};
use super::table_tests::REPO;
use super::{instance, limits, Runtime};

/// The instance names the served repository to the site once, with the
/// words the instance setting gives, and the naming stands before the
/// first handle opens: the log of the naming kind reads one `N` of
/// `owner/name` and then the opening of the handle, and a second handle
/// opens under that one naming rather than a second one.
#[test]
fn the_instance_names_the_served_repository_once_before_the_first_handle() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Names)).expect("the component is written");
    let rt = Runtime::open_for(&wasm, "p", "i", &[], Some(REPO), None).expect("the engine starts");
    assert_eq!(rt.held(), None);
    let adapter = instance(&rt, &Desk::new(limits().renew), None).expect("the instance opens");
    let _first = adapter.tickets(&full(), C).expect("the first handle opens");
    assert_eq!(
        adapter.mark_name(&p::Mark::Epic),
        format!("N{REPO};O;"),
        "the naming names the served repository once, with the words the \
         instance setting gives, before the first handle opens"
    );
    let _second = adapter.tickets(&full(), C).expect("a second handle opens");
    assert_eq!(
        adapter.mark_name(&p::Mark::Epic),
        format!("N{REPO};O;O;"),
        "the instance was named once: the second handle opens under the one naming"
    );
}

/// A copy built before the naming carries no such export at all: its
/// own type names none and its module gives none. It still instantiates
/// and serves as it did: the host names it nothing for the absence and
/// holds nothing for that.
#[test]
fn a_component_built_before_the_naming_still_loads_and_serves() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component_built_before(Kind::Freed)).expect("the component is written");
    let rt = Runtime::open_for(&wasm, "p", "i", &[], Some(REPO), None).expect("the engine starts");
    assert_eq!(rt.held(), None);
    let adapter = instance(&rt, &Desk::new(limits().renew), None)
        .expect("a component without the naming instantiates, and none is held for that");
    let mut h = adapter.tickets(&full(), C).expect("and opens a handle");
    assert_eq!(
        h.count(&p::Filter::default()),
        Ok(0),
        "and serves exactly as it did"
    );
}

/// With no repository in the settings, `TEHAS_REPO` unset and no routes
/// file installed, the host names none and loads: the pass runs, a
/// handle opens and serves, and the naming kind was never named.
#[test]
fn a_host_with_no_repository_names_none_and_loads() {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, component(Kind::Names)).expect("the component is written");
    let rt = Runtime::open_for(&wasm, "p", "i", &[], None, None).expect("the engine starts");
    assert_eq!(rt.held(), None);
    let adapter = instance(&rt, &Desk::new(limits().renew), None).expect("the instance opens");
    let _first = adapter.tickets(&full(), C).expect("a handle opens");
    assert_eq!(
        adapter.mark_name(&p::Mark::Epic),
        "O;",
        "with no repository in the settings the host names none"
    );
}
