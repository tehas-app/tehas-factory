//! The host names the one repository an instance serves (tehas-app/
//! tehas-factory#4899): the site gains one configuration, the words of
//! the repository the instance's setting gives, and the host names them
//! to the component once, before the first handle of that instance
//! opens. A copy built before the naming, which gives no such export,
//! keeps instantiating and serving as it did: the host names nothing
//! for that, and holds nothing. And a host with no repository in its
//! settings names none and loads, as it did with no routes file.
//!
//! The naming export is also the line the remote answer draws on
//! (tehas-app/tehas-factory#5412): a copy that carries it promises the
//! confinement of its code host remote, so when the setting names no
//! repository, absent, malformed, or one that splits to nothing, the
//! host refuses that remote with the named reason, the pass still
//! loading and serving. A copy built before the naming made no such
//! promise: its remote passage stays vacuous, unchanged, as documented.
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
use super::{instance, limits, live_calls_lock, Runtime};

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
    let rt = Runtime::open_plain(&wasm, "i", &[], Some(REPO)).expect("the engine starts");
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
    let rt = Runtime::open_plain(&wasm, "i", &[], Some(REPO)).expect("the engine starts");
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
    let rt = Runtime::open_plain(&wasm, "i", &[], None).expect("the engine starts");
    assert_eq!(rt.held(), None);
    let adapter = instance(&rt, &Desk::new(limits().renew), None).expect("the instance opens");
    let _first = adapter.tickets(&full(), C).expect("a handle opens");
    assert_eq!(
        adapter.mark_name(&p::Mark::Epic),
        "O;",
        "with no repository in the settings the host names none"
    );
}

// The remote laws (tehas-app/tehas-factory#5412): the naming export on
// the component is the line the host draws at the remote answer. Each
// law opens its own pass, takes a code host handle, and asks the fetch
// remote; the pass that is not refused loads and serves as it did.

/// The site's one host in these laws, and the remote the fixture
/// answers of it: the instance's own project under that host, so the
/// host confinement holds of any remote these laws see and a refusal
/// can only be the unnamed project's.
const HOST: &str = "good.example";
const GOOD: &str = "https://good.example/acme/widgets.git";

/// The fetch remote of the code host handle of a pass opened on
/// `bytes` for `repository`, with [`HOST`] as the site's one host: the
/// URL the fixture answers, or the refusal that ended it.
fn remote_of(bytes: Vec<u8>, repository: Option<&str>) -> Result<String, p::Outcome> {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, bytes).expect("the component is written");
    let rt = Runtime::open_plain(&wasm, "i", &[HOST.to_string()], repository)
        .expect("the engine starts");
    let adapter = instance(&rt, &Desk::new(limits().renew), None).expect("the instance opens");
    adapter
        .code_host(&full(), C)
        .expect("the handle opens")
        .remote(p::Access::Fetch)
        .map(|remote| remote.url.as_str().to_string())
}

/// A copy built before the naming carries no naming export and made no
/// confinement promise, so the line does not reach it: with the setting
/// absent it instantiates, opens its code host handle, and the remote
/// answers as it did the day before the promise, held to nothing.
#[test]
fn an_old_copy_answers_the_remote_with_no_project_named() {
    assert_eq!(
        remote_of(component_built_before(Kind::Remote(GOOD)), None),
        Ok(GOOD.to_string()),
        "the remote passage of a copy without the naming export is unchanged"
    );
}

/// A copy that carries the naming export promised the confinement, so
/// it cannot rest on a forgotten setting: with the setting absent the
/// code host remote is refused, the pass still loaded and serving. The
/// refusal ends as every refused remote ends, on the ports' invalid,
/// which the console programs answer on the configuration error; the
/// fixture asks the gate nothing, so nothing was sent.
#[test]
fn the_setting_absent_refuses_the_remote_of_a_naming_copy() {
    assert_eq!(
        remote_of(component(Kind::Remote(GOOD)), None).err(),
        Some(p::Outcome::Refused(p::Refusal::Invalid)),
        "a naming-capable copy whose setting names no repository is refused the remote"
    );
}

/// A malformed setting and one that splits to nothing are the absence:
/// each is named none, and the remote of a naming-capable copy is
/// refused the same way.
#[test]
fn a_setting_that_names_nothing_refuses_the_remote_of_a_naming_copy() {
    for setting in [
        "not-a-repo",
        "not owner/name",
        "/",
        "acme/",
        "acme/two/slashes",
    ] {
        assert_eq!(
            remote_of(component(Kind::Remote(GOOD)), Some(setting)).err(),
            Some(p::Outcome::Refused(p::Refusal::Invalid)),
            "the setting {setting:?} names no repository and the remote is refused"
        );
    }
}

/// The regression law: with a well named project the remote answers as
/// before, held to the instance's own words as it was before these laws.
#[test]
fn a_named_project_answers_the_remote_as_before() {
    assert_eq!(
        remote_of(component(Kind::Remote(GOOD)), Some(REPO)),
        Ok(GOOD.to_string()),
        "a remote of the named project answers as before"
    );
}

// The record of served calls holds a line for the naming too: it goes
// over no socket, so the host writes it at mount.

/// The record's text after one mount of `bytes` for `repository`, with
/// the record on or off: None where no file was made. The mount runs
/// with the laws' lock on the word held alone, so no other test's mount
/// or served call reads the word set here, and none of this binary's
/// other laws sets it meanwhile.
fn recorded(bytes: Vec<u8>, repository: Option<&str>, on: bool) -> Option<String> {
    let dir = temp();
    let wasm = dir.0.join("adapter.wasm");
    fs::write(&wasm, bytes).expect("the component is written");
    let file = dir.0.join("calls.tsv");
    let word = live_calls_lock::set(on.then_some(file.as_path()));
    let rt = Runtime::open_plain(&wasm, "i", &[], repository).expect("the engine starts");
    let _adapter = instance(&rt, &Desk::new(limits().renew), None).expect("the instance opens");
    drop(word);
    fs::read_to_string(&file).ok()
}

/// A mount that names the repository writes one line: port `site`,
/// method `configure-instance`, caller `mount`, outcome `ok`, no request.
#[test]
fn the_naming_at_mount_writes_one_line_of_the_record() {
    let text = recorded(component(Kind::Names), Some(REPO), true).expect("the record was made");
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(lines.len(), 1, "one line: {text:?}");
    assert_eq!(
        lines[0][1..],
        ["site", "configure-instance", "mount", "ok", "0"],
        "{text:?}"
    );
    assert!(lines[0][0].parse::<i64>().is_ok_and(|t| t > 0), "{text:?}");
}

/// With the record off a mount writes nothing: no file is made.
#[test]
fn the_naming_with_the_record_off_writes_nothing() {
    assert_eq!(recorded(component(Kind::Names), Some(REPO), false), None);
}

/// A setting that names no repository names nothing, so no line.
#[test]
fn a_mount_that_names_no_repository_writes_no_line() {
    assert_eq!(recorded(component(Kind::Names), None, true), None);
}

/// A copy built before the naming hears nothing, so no line.
#[test]
fn a_copy_built_before_the_naming_writes_no_line() {
    assert_eq!(
        recorded(component_built_before(Kind::Freed), Some(REPO), true),
        None
    );
}
