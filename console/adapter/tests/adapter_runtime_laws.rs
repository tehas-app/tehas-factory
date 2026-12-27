//! The runtime laws of the adapter host (plugin spec 10.9, tehas-factory
//! #3339): nothing of a component's run is unbounded. The engine has
//! epoch interruption on and a ticker advances it, and the shim arms
//! every entry that lets guest code run, so an export that loops is cut
//! at the bound of its call and answered as the ports' timeout; the
//! store's bounds cut what a component may hold, so one that grows its
//! memories past the bound summed over all of them is trapped and
//! answered; the place of any ended call comes back while the others
//! still run; and a call cut at its deadline says what it sent (10.10):
//! nothing where the gate made no request, maybe where it did.
//!
//! The components these laws run are made by the shared fixture
//! (`common`), from the world's own WIT under `api/adapter`.
//!
//! With its subject taken out (the epoch off, an entry's arm taken, the
//! summed bound let through, the place not freed, the remote check let
//! through) each law fails at its own assertion.

pub mod common;

use std::fs;
use std::num::NonZeroU64;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{
    bound, component, full, rig, runtime, runtime_hosts, secs, shim, temp, test_config, Entered,
    Kind, Seen, ShimData, ASKED, C, TIMEOUT, TIMEOUT_MAYBE,
};
use tehas_adapter::host;
use tehas_adapter_api::bindings::tehas::adapter::{
    blobs as wb, http as wh, log as wl, outcome as w,
};
use tehas_adapter_api::blobs::{Files, Given};
use tehas_adapter_api::operator;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::{
    self as p, Access, At, Blobs, Body, Branch, CommitId, FileName, NewChange, Outcome, Proposal,
    Site, TagName, Takeover,
};
use wasmtime::{ResourceLimiter, StoreLimits, StoreLimitsBuilder};

/// The socket and the actor of the `n`th of the host's
/// [`host::MAX_LIVE`] places: the dispatcher's takes its kept place and
/// every shared one, the console's and MCP's their kept places, so
/// `0..MAX_LIVE` fills the whole host. MCP's socket answers reads alone.
fn place(n: usize) -> (Socket, p::Actor) {
    let dispatch = host::KEPT_EACH + host::MAX_SHARED;
    if n < dispatch {
        (Socket::Dispatch, full())
    } else if n == dispatch {
        (Socket::Console, full())
    } else {
        (Socket::Mcp, p::Actor::Ours(p::Scope::Read))
    }
}

/// A file list no `Blobs` is asked of: the proposal of the given entry
/// carries no files, and its sums are read before the adapter is entered.
struct NoFiles;

impl Blobs for NoFiles {
    fn open(&self, _: &p::Sum) -> Option<Box<dyn std::io::Read + '_>> {
        None
    }
}

fn proposal() -> Proposal {
    Proposal {
        base: CommitId::new("abc1234").expect("a commit"),
        branch: Branch::new("arm").expect("a branch"),
        files: Vec::new(),
        message: "Arm the entry.".to_string(),
        change: NewChange {
            head: Branch::new("arm").expect("a branch"),
            base: Branch::new("main").expect("a branch"),
            title: "Arm".to_string(),
            body: Body::Text("Arm the entry.".to_string()),
            draft: false,
            closes: vec![],
        },
        takeover: Takeover::Never,
    }
}

// The laws.

#[test]
fn a_looping_export_is_cut_at_its_deadline_and_answered_as_timeout() {
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Loop)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    // A view of two seconds: the list enters before it and the epoch
    // cuts it there, so the answer is the ports' timeout, unsent.
    let view = site.until(At::new(secs() + 2));
    let mut h = view
        .tickets(&full(), C)
        .expect("the handle opens before the deadline");
    let at = Instant::now();
    let got = h.list(&p::Filter::default(), bound(4));
    let took = at.elapsed();
    assert_eq!(got.err(), Some(TIMEOUT), "the cut call answers the timeout");
    assert!(
        took < Duration::from_secs(5),
        "the loop ran to its deadline and no further: {took:?}"
    );
    // The place it held came back with it: the next connection opens a
    // handle and is served.
    drop(h);
    drop(site);
    let next = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert!(
        next.tickets(&full(), C).is_ok(),
        "a further connection is served after the cut"
    );
}

#[test]
fn a_paging_component_with_nothing_granted_is_cut_at_its_deadline_unsent() {
    // The host's own gate begins each entry with its deadline and grants
    // no origin yet: a component that pages asks and asks, nothing leaves,
    // and the epoch cuts it at its deadline with the timeout, sent no.
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Pages)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    let view = site.until(At::new(secs() + 2));
    let mut h = view.tickets(&full(), C).expect("the handle opens");
    let at = Instant::now();
    let got = h.list(&p::Filter::default(), bound(4));
    assert_eq!(got.err(), Some(TIMEOUT), "nothing left, so sent no");
    assert!(at.elapsed() < Duration::from_secs(5), "cut at its deadline");
}

#[test]
fn after_a_full_host_of_looping_calls_every_place_comes_back_and_one_more_is_served() {
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Loop)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let full_host: Vec<_> = (0..host::MAX_LIVE)
        .map(|n| {
            let sock = sock.0.clone();
            std::thread::spawn(move || {
                let (socket, by) = place(n);
                let site = operator::site_at(&sock, socket, Ok(None));
                let view = site.until(At::new(secs() + 2));
                let mut h = view
                    .tickets(&by, C)
                    .expect("the handle opens before the deadline");
                assert_eq!(h.list(&p::Filter::default(), bound(4)).err(), Some(TIMEOUT));
            })
        })
        .collect();
    for thread in full_host {
        thread.join().expect("every looping call came back cut");
    }
    // All of them held a place while they ran; each came back with its
    // cut. The place frees when the connection's thread ends, a moment
    // after the caller let go of it, so wait it out to a bound the host
    // itself never crosses.
    let mut served = false;
    let mut last = None;
    for _ in 0..100 {
        let next = operator::site_at(&sock, Socket::Dispatch, Ok(None));
        match next.tickets(&full(), C) {
            Ok(_) => {
                served = true;
                break;
            }
            Err(o) => last = Some(o),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(served, "the next call finds its places free: {last:?}");
    let next = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert!(!next.realms().is_empty(), "the realm the fixture serves");
}

#[test]
fn a_component_past_its_memory_bound_is_answered_and_frees_its_place() {
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Grow)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    let mut h = site.tickets(&full(), C).expect("the handle opens");
    let got = h.list(&p::Filter::default(), bound(4));
    // The two growths are each of one memory alone: only a bound summed
    // over the instance's memories refuses the second, and only then
    // does the export find itself trapped where it asked.
    assert!(
        matches!(
            got.as_ref().err(),
            Some(Outcome::Unavailable {
                why: p::Passing::Server,
                ..
            })
        ),
        "the growth past the summed bound answers the adapter's own fault: {got:?}"
    );
    drop(h);
    drop(site);
    let next = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert!(
        next.tickets(&full(), C).is_ok(),
        "the place of the trapped call came back"
    );
}

#[test]
fn every_entry_that_lets_guest_code_run_is_armed() {
    // Each entry of the pass is run alone, after an entry of its own has
    // armed the pass late (the plain site's own call, with no view: to
    // the cap of a served call, some 29 seconds hence). Unarmed, the
    // entry would inherit that late arm and its law's own two-second
    // bound would never cut it; the law of each entry therefore asserts
    // its call came back within ten seconds, and armed, each comes back
    // cut at about two.
    let cut = Duration::from_secs(10);

    // The open of a handle, the site's own call, the raw call of `list`
    // and the write call of `propose`: the maker, the site export, the
    // method and the given entry each loop in turn. The release of a
    // handle is the shim's own and runs in process, beside the making
    // and the cap.
    for (kind, entry) in [
        (Kind::LoopIn("open"), "open"),
        (Kind::Loop, "list"),
        (Kind::LoopIn("propose"), "propose"),
    ] {
        let sock = temp();
        fs::write(sock.join("adapter.wasm"), component(kind.clone())).expect("the bytes go");
        let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
        let rt = runtime(&cfg);
        let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
        let plain = operator::site_at(&sock, Socket::Dispatch, Ok(None));
        let view = plain.until(At::new(secs() + 2));
        match entry {
            "open" => {
                plain.meter(); // the late arm
                let at = Instant::now();
                let got = view.tickets(&full(), C);
                let took = at.elapsed();
                assert_eq!(got.err(), Some(TIMEOUT), "{entry} answers the timeout");
                assert!(took < cut, "{entry} ran past its bound: {took:?}");
            }
            "list" => {
                let late = plain.tickets(&full(), C).expect("the maker answers");
                let mut h = view.tickets(&full(), C).expect("the handle opens");
                plain.meter(); // the late arm, after the early open
                let at = Instant::now();
                let got = h.list(&p::Filter::default(), bound(4));
                let took = at.elapsed();
                assert_eq!(got.err(), Some(TIMEOUT), "{entry} answers the timeout");
                assert!(took < cut, "{entry} ran past its bound: {took:?}");
                drop(late);
            }
            "propose" => {
                let late = plain.tickets(&full(), C).expect("the maker answers");
                let mut w = view
                    .code_host_writes(&full(), C)
                    .expect("the write handle opens");
                plain.meter(); // the late arm, after the early open
                let at = Instant::now();
                let got = w.propose(&proposal(), &NoFiles);
                let took = at.elapsed();
                let stopped = got.expect_err("{entry} stops, it does not answer");
                let why = stopped.stopped.expect("the branch says why");
                assert_eq!(why.1, TIMEOUT, "{entry} answers the timeout");
                assert!(took < cut, "{entry} ran past its bound: {took:?}");
                drop(late);
            }
            _ => unreachable!("the four entries above are the matrix"),
        }
        drop(plain);
    }
}

/// The shim names the port method each call enters, and the call's typed
/// values, to the store's data, which begins the gate with that method's
/// call: `what_is` is `tickets.what_is` with the number it was given, and
/// `count` is `tickets.count`, its filter giving no value; the making of
/// the instance and of a handle are no port method's call.
#[test]
fn the_shim_names_each_port_method_it_enters() {
    let data = ShimData::new();
    let named = Arc::clone(&data.named);
    let (_engine, adapter) = shim(data, Kind::Persisted("BoardOnePull"));
    let mut h = adapter.tickets(&full(), C).expect("the handle opens");
    let _ = h.what_is(NonZeroU64::new(7).expect("a number"));
    let _ = h.count(&p::Filter::default());
    let what_is = ("tickets.what_is".to_string(), Some(vec!["7".to_string()]));
    let count = ("tickets.count".to_string(), None);
    assert_eq!(
        *named.lock().unwrap_or_else(|p| p.into_inner()),
        vec![None, None, Some(what_is), Some(count)]
    );
}

/// The shim names the words a composite argument fills
/// (tehas-app/tehas-factory#4569): a
/// ticket's history names its key as the route's `number`, and a call
/// whose argument no word carries, a change filter carrying a mark, is
/// held: it enters as no port method's call, so its every request is
/// refused. More numbers than the ten aliases are no such call: the read
/// asks them part by part (tehas-app/tehas-factory#5604).
#[test]
fn the_shim_names_a_historys_number_and_holds_what_no_word_carries() {
    let data = ShimData::new();
    let named = Arc::clone(&data.named);
    let (_engine, adapter) = shim(data, Kind::Graphql("IssueEvents"));
    let mut t = adapter.tickets(&full(), C).expect("the handle opens");
    let seven = p::TicketKey::Number(NonZeroU64::new(7).expect("a number"));
    let _ = t.history(&seven, p::Window::Whole(bound(100)), None);
    let mut c = adapter.code_host(&full(), C).expect("the handle opens");
    let held = p::ChangeFilter {
        carrying: vec![p::Mark::Epic],
        ..p::ChangeFilter::default()
    };
    let _ = c.changes(&held, bound(100));
    let history = ("tickets.history".to_string(), Some(vec!["7".to_string()]));
    assert_eq!(
        *named.lock().unwrap_or_else(|p| p.into_inner()),
        vec![
            None,
            None,
            Some(history),
            None,
            // The identity handle the code host's maker opens softly
            // beside it: an entry of the store like every open, with
            // no port method's name and no request of its own.
            None,
            // What the code host's reads do not tell, asked before the
            // first of them: no port method's call either.
            None,
            None,
        ]
    );
}

#[test]
fn the_making_of_an_instance_is_armed() {
    // The making asks the adapter's `realms` once, and that export
    // loops. The making arms the pass before it enters the component, so
    // it ends at the cap of a call, some 29 seconds hence; taken that
    // arm, the store's first deadline (zero ticks, wasmtime's own) cuts
    // the making at once, and the time is what the law shows.
    let (_engine, component, linker, store) = rig(ShimData::new(), Kind::Boot);
    let at = Instant::now();
    let got = tehas_adapter_api::Adapter::new(
        store,
        &component,
        &linker,
        std::sync::Arc::new(p::SameItem),
        None,
        std::sync::Arc::new(None),
    );
    let took = at.elapsed();
    assert!(got.is_err(), "the instance was never made");
    assert!(
        took >= Duration::from_secs(25) && took < Duration::from_secs(60),
        "the making ran to the cap of a call and no further: {took:?}"
    );
}

#[test]
fn the_site_its_own_call_is_armed() {
    // The site's own export runs as any other entry: the view's call arms
    // the pass before it enters, and the loop is cut there. The pass was
    // last armed by the making, at the cap of a call (some 29 seconds):
    // taken that arm, the call would run on it and the time would show
    // it. In process, not over the wire: the served site calls the export
    // under the connection's own view, and the frame's time reaches the
    // pre-check and the opening, not the export.
    let (_engine, adapter) = shim(ShimData::new(), Kind::LoopIn("mark-name"));
    let view = adapter.until(At::new(secs() + 2));
    let at = Instant::now();
    let _name = view.mark_name(&p::Mark::Epic); // the export loops: the bound ends it
    let took = at.elapsed();
    assert!(
        took < Duration::from_secs(10),
        "the site call ran to its bound and no further: {took:?}"
    );
}

#[test]
fn the_releasing_of_a_handle_is_armed() {
    // The release of a handle runs the adapter's destructor: the pass is
    // armed for it too, to the handle's own bound. A late arm sits
    // between the opening and the release (the plain site's own call, at
    // the cap of a served call): unarmed, the destructor would run on
    // that late arm, some 29 seconds, and the release would show it.
    let (_engine, adapter) = shim(ShimData::new(), Kind::LoopIn("dtor"));
    let view = adapter.until(At::new(secs() + 2));
    let h = view.tickets(&full(), C).expect("the handle opens");
    adapter.meter(); // the late arm, after the opening
    let at = Instant::now();
    drop(h);
    let took = at.elapsed();
    assert!(
        took < Duration::from_secs(10),
        "the release ran to the handle's bound and no further: {took:?}"
    );
}

#[test]
fn the_releasing_of_a_handle_tells_the_store_its_bound() {
    // The store's data is armed for the release as for any entry: its
    // gate holds a request the destructor makes to the handle's bound,
    // not to the late arm before it (the plain site's own call, some 29
    // seconds), and counts what it sends from nothing.
    let data = ShimData::new();
    let armed = data.armed.clone();
    let (_engine, adapter) = shim(data, Kind::Loop);
    let view = adapter.until(At::new(secs() + 2));
    let h = view.tickets(&full(), C).expect("the handle opens");
    adapter.meter(); // the late arm, after the opening
    let late = armed
        .lock()
        .expect("the record reads")
        .expect("the late arm");
    assert!(late.secs() > secs() + 20, "the late arm is the cap's");
    drop(h);
    let end = armed
        .lock()
        .expect("the record reads")
        .expect("the release arms");
    assert!(
        end.secs() <= secs() + 2,
        "the release told the store the handle's bound, not the late arm's: {} past now",
        end.secs() - secs()
    );
}

#[test]
fn a_sink_tells_the_store_its_handles_bound_before_it_sends() {
    // A sink's request is the host's own, made after the adapter's call
    // answered: the store is armed for it again, to the sink handle's
    // own bound, so its gate holds the request there and counts it from
    // nothing. The handle's bound is short of the cap of a served call,
    // so an arm to the cap alone is told apart from it.
    let data = ShimData::new();
    let seen = data.seen.clone();
    let (_engine, adapter) = shim(data, Kind::Sink);
    let until = At::new(secs() + 12);
    let mut h = adapter
        .until(until)
        .blueprints(&full(), C)
        .expect("the handle opens");
    let from = seen.lock().expect("the record reads").len();
    let mut into = Vec::new();
    let sent = h.fetch(&p::AttachmentId::new("a1"), 16, &mut into);
    assert!(sent.is_err(), "the fixture's gate lets no request out");
    let seen = seen.lock().expect("the record reads")[from..].to_vec();
    let Some([Seen::Armed(armed), Seen::Asked { end, made }]) =
        seen.get(seen.len().saturating_sub(2)..)
    else {
        panic!("the sink was not armed between the adapter's request and its own: {seen:?}");
    };
    assert!(
        matches!(seen.first(), Some(Seen::Armed(_))) && seen.len() == 5,
        "what the handle does not tell and the fetch each armed the store, the fetch asked one \
         request, and the sink armed it again: {seen:?}"
    );
    assert_eq!(
        *armed, until,
        "the sink was armed to its handle's own bound, not the cap of a served call"
    );
    assert_eq!(*end, Some(*armed), "the sink's request is held to its arm");
    assert!(
        !made,
        "the sink's request is counted from nothing, not after the adapter's own"
    );
}

// The three roads that stream a file, and the road given files: each
// enters bare on the handle of nobody, so the gate sends its request with
// no credential and holds its writes. The mark is told at the one place
// (`bound_end`), and the gate's own laws keep the promise it makes: the
// host bares and holds a stranger's call
// (`host::a_strangers_call_begins_bare_and_writes_nothing`), a stranger's
// read of the token row leaves bare
// (`host::table_tests::a_strangers_read_of_the_token_row_leaves_the_host_bare`),
// and a stranger holding a lent token reaches no dialing with it
// (`egress::direct`). The shim's rule, and nothing else, keeps the mark
// off the request; these laws stand where that rule could leave it out.

/// The attached file: the fetch of an attachment on the handle of nobody
/// enters with the mark of the handle, so the request the sink sends is a
/// stranger's and the gate sends it with no credential. With the mark
/// taken out of the streamed road, the arms of this entry say false and
/// the law falls (tehas-app/tehas-factory#5588).
#[test]
fn on_the_handle_of_nobody_the_attached_file_enters_bare() {
    let data = ShimData::new();
    let marks = data.marks.clone();
    let (_engine, adapter) = shim(data, Kind::Sink);
    let mut h = adapter
        .until(At::new(secs() + 12))
        .blueprints(&p::Actor::Anonymous, C)
        .expect("the handle opens");
    let opened = marks.lock().expect("the record reads").len();
    let mut into = Vec::new();
    let sent = h.fetch(&p::AttachmentId::new("a1"), 16, &mut into);
    assert!(sent.is_err(), "the fixture's gate lets no request out");
    let marks = marks.lock().expect("the record reads")[opened..].to_vec();
    assert!(
        marks.len() == 2 && marks.iter().all(|m| *m),
        "the fetch of the attachment armed twice on the mark of nobody's handle: {marks:?}"
    );
}

/// The release file: the download of a release file on the handle of
/// nobody enters with the mark, as the seen case of the ticket was.
#[test]
fn on_the_handle_of_nobody_the_release_file_enters_bare() {
    let data = ShimData::new();
    let marks = data.marks.clone();
    let (_engine, adapter) = shim(data, Kind::Sink);
    let mut h = adapter
        .until(At::new(secs() + 12))
        .code_host(&p::Actor::Anonymous, C)
        .expect("the handle opens");
    let opened = marks.lock().expect("the record reads").len();
    let mut into = Vec::new();
    let sent = h.download(
        &TagName::new("v2.2.0-alpha.14").expect("a tag"),
        &FileName::new("ball.tgz").expect("a file"),
        16,
        &mut into,
    );
    assert!(sent.is_err(), "the fixture's gate lets no request out");
    let marks = marks.lock().expect("the record reads")[opened..].to_vec();
    assert!(
        marks.len() == 2 && marks.iter().all(|m| *m),
        "the download of the release file armed twice on the mark of nobody's handle: {marks:?}"
    );
}

/// The archive: the tarball fetch on the handle of nobody enters with the
/// mark, as its two roads beside it.
#[test]
fn on_the_handle_of_nobody_the_archive_enters_bare() {
    let data = ShimData::new();
    let marks = data.marks.clone();
    let (_engine, adapter) = shim(data, Kind::Sink);
    let mut h = adapter
        .until(At::new(secs() + 12))
        .code_host(&p::Actor::Anonymous, C)
        .expect("the handle opens");
    let opened = marks.lock().expect("the record reads").len();
    let mut into = Vec::new();
    let sent = h.archive(&CommitId::new("abc1234").expect("a commit"), 16, &mut into);
    assert!(sent.is_err(), "the fixture's gate lets no request out");
    let marks = marks.lock().expect("the record reads")[opened..].to_vec();
    assert!(
        marks.len() == 2 && marks.iter().all(|m| *m),
        "the archive armed twice on the mark of nobody's handle: {marks:?}"
    );
}

/// A call given files on the handle of nobody writes nothing: the mark
/// rides the entry as the files are given for the call, the gate holds
/// every write of a stranger's call, and the proposal that never started
/// applies nothing, stopped at its first part.
#[test]
fn on_the_handle_of_nobody_a_given_call_writes_nothing() {
    let data = ShimData::new();
    let marks = data.marks.clone();
    let (_engine, adapter) = shim(data, Kind::LoopIn("propose"));
    let view = adapter.until(At::new(secs() + 2));
    let mut w = view
        .code_host_writes(&p::Actor::Anonymous, C)
        .expect("the write handle opens");
    let opened = marks.lock().expect("the record reads").len();
    let stopped = w
        .propose(&proposal(), &NoFiles)
        .expect_err("the given road of nobody applies nothing");
    let why = stopped.stopped.expect("stopped at the branch");
    assert_eq!(why.1, TIMEOUT, "the given entry was cut at its bound");
    let marks = marks.lock().expect("the record reads")[opened..].to_vec();
    assert!(
        marks.len() == 1 && marks[0],
        "the given entry armed on the mark of nobody's handle: {marks:?}"
    );
}

/// The release of a handle is an entry like every other: dropping the
/// handle of nobody arms its store on the handle's mark too, so no road
/// of a stranger's handle leaves the data without it.
#[test]
fn the_release_of_a_handle_of_nobody_enters_bare() {
    let data = ShimData::new();
    let marks = data.marks.clone();
    let (_engine, adapter) = shim(data, Kind::Loop);
    let view = adapter.until(At::new(secs() + 2));
    let h = view
        .tickets(&p::Actor::Anonymous, C)
        .expect("the handle opens");
    let opened = marks.lock().expect("the record reads").len();
    drop(h);
    let marks = marks.lock().expect("the record reads")[opened..].to_vec();
    assert_eq!(
        marks,
        vec![true],
        "the release of the handle of nobody armed on its mark"
    );
}

#[test]
fn a_cite_cut_at_its_deadline_is_no_fault_of_the_adapter() {
    // A cite has no outcome to answer, but its fault is read as every
    // other call's is: a call the epoch cut at its deadline is the
    // ports' timeout, not a trap of the adapter's, so the handle's
    // reports count no trap for it.
    let (_engine, adapter) = shim(ShimData::new(), Kind::LoopIn("cite"));
    let view = adapter.until(At::new(secs() + 2));
    let mut h = view.tickets(&full(), C).expect("the handle opens");
    let at = Instant::now();
    let named = h.cite(&p::Cite::Account(p::Login::new("someone")));
    let took = at.elapsed();
    assert_eq!(named, "", "the cut cite names nothing");
    assert!(
        took >= Duration::from_secs(1),
        "the cite ran to its deadline: {took:?}"
    );
    assert!(took < Duration::from_secs(10), "the loop ran on: {took:?}");
    // The fixture's own take of reports traps, so any report here is
    // the handle's own count of a fault.
    let reports = h.take_reports().unwrap();
    assert!(
        reports.is_empty(),
        "a cite cut at its deadline is counted as a fault: {reports:?}"
    );
}

#[test]
fn a_far_deadline_is_cut_at_the_cap_of_a_served_call() {
    // The poll's bound is the cap of the call it caused (10.9): a view
    // made an hour hence still ends its call at the cap, some 29
    // seconds after it entered, and not at the hour. The answer is the
    // ports' timeout, unsent: the call made no request, and the cap is
    // the bound of the poll that caused it, not a fault of the adapter.
    let (_engine, adapter) = shim(ShimData::new(), Kind::Loop);
    let view = adapter.until(At::new(secs() + 3600));
    let mut h = view
        .tickets(&full(), C)
        .expect("the handle opens before the deadline");
    let at = Instant::now();
    let got = h.list(&p::Filter::default(), bound(4));
    let took = at.elapsed();
    assert_eq!(
        got.err(),
        Some(TIMEOUT),
        "the capped call answers the timeout"
    );
    assert!(
        took >= Duration::from_secs(25) && took < Duration::from_secs(45),
        "the loop ran to the cap of a served call and no further: {took:?}"
    );
}

#[test]
fn a_trapped_call_frees_its_place_while_the_others_run() {
    // Looping calls hold every place but one, and the last holds a call
    // that traps on its own: its place must come back at once, while the
    // others still run, for one more connection to be served.
    // The calls are spread over the sockets that fill the whole host, and
    // the last, the trapped one, takes the last place free: MCP's kept
    // place, which the one more then finds again.
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::GrowBoard)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let held: Vec<_> = (0..host::MAX_LIVE - 1)
        .map(|n| {
            let sock = sock.0.clone();
            std::thread::spawn(move || {
                let (socket, by) = place(n);
                let site = operator::site_at(&sock, socket, Ok(None));
                let view = site.until(At::new(secs() + 12));
                let got = view.board(&by, C);
                assert!(got.is_err(), "the board's maker loops");
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(300)); // the others are in
    let (last_socket, by) = place(host::MAX_LIVE - 1);
    let site = operator::site_at(&sock, last_socket, Ok(None));
    let mut h = site.tickets(&by, C).expect("the handle opens");
    let got = h.list(&p::Filter::default(), bound(4));
    assert!(
        matches!(
            got.as_ref().err(),
            Some(Outcome::Unavailable {
                why: p::Passing::Server,
                ..
            })
        ),
        "the trapped call is answered: {got:?}"
    );
    drop(h);
    drop(site);
    // The trapped call's place came back while the others still loop: one
    // more is served inside a bound well short of their own twelve.
    let mut served = false;
    let mut last = None;
    for _ in 0..40 {
        let next = operator::site_at(&sock, last_socket, Ok(None));
        match next.tickets(&by, C) {
            Ok(_) => {
                served = true;
                break;
            }
            Err(o) => last = Some(o),
        }
        std::thread::sleep(Duration::from_millis(75));
    }
    assert!(
        served,
        "the place of the trapped call came back while the others ran: {last:?}"
    );
    for thread in held {
        thread.join().expect("every looping call came back cut");
    }
}

#[test]
fn a_remote_crosses_only_for_a_host_the_site_names() {
    // The site names `good.example`; the gate's own origin rule judges
    // the host of the URL the adapter answers, and nothing of a remote
    // of another host leaves the host. The path is the laws' own project,
    // the instance's word: a remote of another project is refused by the
    // naming's rule, not this one.
    let good = "https://good.example/acme/widgets.git";
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Remote(good))).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime_hosts(&cfg, &["good.example"]);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    let mut h = site.code_host(&full(), C).expect("the handle opens");
    let got = h.remote(Access::Fetch);
    assert_eq!(
        got.as_ref().map(|r| r.url.as_str()).ok(),
        Some(good),
        "a remote of a host the site names crosses: {got:?}"
    );
    drop(h);
    drop(site);

    let sock = temp();
    fs::write(
        sock.join("adapter.wasm"),
        component(Kind::Remote("https://evil.example/acme/widgets.git")),
    )
    .expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime_hosts(&cfg, &["good.example"]);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    let mut h = site.code_host(&full(), C).expect("the handle opens");
    let got = h.remote(Access::Fetch);
    assert_eq!(
        got.err(),
        Some(Outcome::Refused(p::Refusal::Invalid)),
        "a remote of a host none names is refused"
    );
}

// The sent laws (plugin spec 10.10): what a late call says about what it
// sent. A call the cut at its deadline answers the ports' timeout with
// `sent no` where the gate made no request in it, and `sent maybe` where
// it did, so a caller never retries a call that may already have sent
// its request. The store's own count is what the shim reads, set as the
// call enters and kept across the requests of that call alone. The
// fixture runs the asking component directly over the shim, without a
// served socket: its store answers the component's one request after a
// pause, the way a gate that lets bytes out does.

/// The store's data of one pass: the count the shim reads when a late
/// call says what it sent, and the files the shim gives a write call.
struct AskData {
    files: Files,
    limits: StoreLimits,
    /// Whether the gate made a request in the call in flight.
    asked: bool,
    /// The time the call in flight was armed to end by.
    end: Option<At>,
}

impl wh::Host for AskData {
    /// The one request of the call: it leaves the host, and the answer
    /// comes after a pause long enough that the asking call is cut while
    /// its request is the last thing the call made.
    fn request(&mut self, req: wh::Outbound) -> Result<wh::Answer, wh::Error> {
        assert_eq!(
            (req.origin.as_str(), req.method.as_str(), req.path.as_str()),
            ASKED,
            "the fixture asks the request it names"
        );
        self.asked = true;
        std::thread::sleep(Duration::from_millis(1500));
        Ok(wh::Answer {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
        })
    }
}

/// A sink asked of this data reads its answer whole, as the host's fake
/// answers do.
impl tehas_adapter_api::shim::Sinks for AskData {}

impl wb::Host for AskData {
    fn read(&mut self, file: w::Sum, at: u32, len: u32) -> Result<Vec<u8>, w::Outcome> {
        wb::Host::read(&mut self.files, file, at, len)
    }
}

impl wl::Host for AskData {
    fn log(&mut self, _line: String) {}
}

impl Given for AskData {
    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    /// The count is the call's own: it begins clean at every entry.
    fn bounded(&mut self, end: At, _call: Entered<'_>) {
        self.asked = false;
        self.end = Some(end);
    }

    fn made_request(&self) -> bool {
        self.asked
    }

    fn ends_by(&self) -> Option<At> {
        self.end
    }
}

impl AsMut<dyn ResourceLimiter> for AskData {
    fn as_mut(&mut self) -> &mut (dyn ResourceLimiter + 'static) {
        &mut self.limits
    }
}

#[test]
fn a_late_call_reports_whether_the_gate_sent() {
    let (_engine, adapter) = shim(
        AskData {
            files: Files::default(),
            limits: StoreLimitsBuilder::new().build(),
            asked: false,
            end: None,
        },
        Kind::Ask,
    );
    let view = adapter.until(At::new(secs() + 4));
    let mut h = view.tickets(&full(), C).expect("the handle opens");
    // A read that asked and answered: the call itself is in time, and
    // the gate's request is what later calls are counted against.
    assert!(
        h.count(&p::Filter::default()).is_ok(),
        "the asking read answers"
    );
    // The call cut past its deadline made its own request: what left the
    // host is known, its answer is not, and the retry risk is the
    // caller's to see.
    let at = Instant::now();
    let got = h.list(&p::Filter::default(), bound(4));
    let took = at.elapsed();
    assert_eq!(
        got.err(),
        Some(TIMEOUT_MAYBE),
        "the cut call that sent answers maybe"
    );
    assert!(took < Duration::from_secs(8), "the loop ran on: {took:?}");
    // The next call makes no request and enters past its deadline: the
    // entry itself answers it as the call that sent nothing, and the
    // caller may retry it.
    let at = Instant::now();
    let got = h.what_is(NonZeroU64::new(1).expect("one"));
    let took = at.elapsed();
    assert_eq!(
        got.err(),
        Some(TIMEOUT),
        "the call past its deadline at the entry answers no"
    );
    assert!(took < Duration::from_secs(8), "the loop ran on: {took:?}");
    // The same answer from a call cut while it ran: it enters in time,
    // its guest loops past the deadline, and the fault reads the store's
    // own count, cleared as the call entered. A pass of its own: the
    // calls cut above leave their instance trapped, and a view of the
    // fresh pass finds its deadline ahead.
    let (_engine2, adapter2) = shim(
        AskData {
            files: Files::default(),
            limits: StoreLimitsBuilder::new().build(),
            asked: false,
            end: None,
        },
        Kind::Ask,
    );
    let view = adapter2.until(At::new(secs() + 3));
    let mut h = view
        .tickets(&full(), C)
        .expect("the handle of the second pass opens");
    let at = Instant::now();
    let got = h.what_is(NonZeroU64::new(1).expect("one"));
    let took = at.elapsed();
    assert_eq!(
        got.err(),
        Some(TIMEOUT),
        "the call cut inside the component that sent nothing answers no"
    );
    assert!(
        took >= Duration::from_secs(1),
        "the call should have run to its deadline, not answered at the entry: {took:?}"
    );
    assert!(took < Duration::from_secs(8), "the loop ran on: {took:?}");
}

#[test]
fn a_dropped_handle_frees_its_place_and_the_adapters_resource() {
    // The host serves one connection's handles to its bound (#4447): a
    // handle the caller lets go of is removed from the served map and
    // its resource in the instance is released with it, the adapter's
    // destructor run, so the next open is served on the freed place.
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Freed)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    let mut held = Vec::new();
    let refused = loop {
        match site.tickets(&full(), C) {
            Ok(h) => held.push(h),
            Err(o) => break o,
        }
        assert!(held.len() <= 64, "the host bounds the handles it serves");
    };
    assert_eq!(held.len(), 32, "the bound is thirty two handles held");
    assert_eq!(
        refused,
        Outcome::Unavailable {
            why: p::Passing::Server,
            sent: p::Sent::No,
        }
    );
    assert_eq!(
        held[0].count(&p::Filter::default()),
        Ok(0),
        "no resource freed yet"
    );
    drop(held.pop());
    let mut next = site.tickets(&full(), C).expect("the freed place is served");
    assert_eq!(
        next.count(&p::Filter::default()),
        Ok(1),
        "the adapter's own resource was released with the handle"
    );
}
