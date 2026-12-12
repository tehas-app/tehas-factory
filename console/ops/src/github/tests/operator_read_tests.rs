//! The laws of the branch of a read handle a person waits on: the
//! operator's site over the console's own caller socket where the adapter
//! host is on, and the caller's own handle where it is not. The counter of
//! the caller's maker pins the rule that the adapter branch runs no
//! built-in handle, gh runner included.

use super::super::operator_tickets;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{Actor, Caller, Item, Realm, Scope, Site, Tickets};

/// A lookup over fixed pairs: what the host's units leave in the
/// environment for the branch.
fn lookup(pairs: &[(String, String)]) -> impl Fn(&str) -> Option<String> {
    let owned = pairs.to_vec();
    move |name| {
        owned
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

/// The pairs of an adapter run: the adapter named and the socket directory
/// of the served host.
fn adapter(sock_dir: &str) -> Vec<(String, String)> {
    vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_adapter_api::operator::SOCK_DIR, sock_dir),
    ]
}

/// A home where install.sh put no adapter host's program: the host before
/// the adapter, the one that reads GitHub directly.
fn not_installed() -> PathBuf {
    temp("nohost")
}

/// A home where install.sh put the adapter host's program.
fn installed() -> PathBuf {
    let home = temp("home");
    std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
    std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
    home
}

/// A temporary directory with a short name, so a socket bound under it
/// stays within the kernel's limit for a socket path.
fn temp(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "op-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        name
    ));
    std::fs::create_dir_all(&dir).expect("the directory is made");
    dir
}

/// The world of the reads: #12, open, with a title and a text.
fn world() -> World {
    World::new().ticket(12, |t| t.title("A title").text("Why."))
}

/// The direct path: no adapter host installed, the caller's maker runs and
/// its handle is the answer.
#[test]
fn no_adapter_named_runs_the_callers_maker_alone() {
    let site = FakeSite::new(&world());
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let home = not_installed();
    let mut handle = operator_tickets(&lookup(&[]), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    })
    .expect("the direct path answers a handle");
    assert!(matches!(
        handle.what_is(NonZeroU64::new(12).unwrap()),
        Ok(Item::Ticket(_))
    ));
    assert_eq!(made.load(Ordering::Relaxed), 1);
    let _ = std::fs::remove_dir_all(&home);
}

/// The adapter host installed and on with no socket directory in the
/// environment, as a login shell leaves it: the start refuses by name, and
/// the caller's maker never runs, so no gh is asked on the host the poll
/// asks through. The line names the variable the units' drop in sets and
/// the directory it gives there, so a person can set it and run again.
#[test]
fn an_adapter_installed_without_a_socket_directory_refuses_by_name() {
    let site = FakeSite::new(&World::new());
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let home = installed();
    let pairs = vec![pair(tehas_core::features::TEST_VAR, "adapter")];
    let handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    });
    let Err(why) = handle else {
        panic!("an adapter host with no socket directory answers no handle");
    };
    assert!(
        why.contains("TEHAS_ADAPTER_SOCK_DIR"),
        "the line names the variable: {why}"
    );
    assert!(
        why.contains("/var/lib/tehas/<id>/sock"),
        "the line names where the units take it: {why}"
    );
    assert!(why.contains("drop in"), "the line names the drop in: {why}");
    assert_eq!(
        made.load(Ordering::Relaxed),
        0,
        "the direct maker never runs on an adapter host, gh runner included"
    );
    let _ = std::fs::remove_dir_all(&home);
}

/// The adapter branch: the reads go to the served operator over the
/// console's caller socket, and the caller's maker never runs.
#[test]
fn the_adapter_branch_reads_the_operator_and_runs_no_maker() {
    let world = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
    let pairs = adapter(served.dir().to_str().unwrap());
    let home = installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let empty = FakeSite::new(&World::new());
    let mut handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        empty
            .tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    })
    .expect("the operator serves the tickets port");
    let found = handle.what_is(NonZeroU64::new(12).unwrap());
    assert!(
        matches!(found, Ok(Item::Ticket(_))),
        "the operator answers the read over the socket"
    );
    assert_eq!(
        made.load(Ordering::Relaxed),
        0,
        "the adapter branch makes no built-in handle, gh runner included"
    );
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
}

/// The adapter branch on a host that serves no tickets port: the reason
/// says no site serves the tickets port, and the caller's maker never runs,
/// so the start refuses by name and no gh is asked.
#[test]
fn an_operator_that_serves_no_tickets_port_answers_no_handle() {
    let world = world();
    let served =
        Served::temp(Arc::new(FakeSite::realm(&world, Realm::CodeHost))).expect("the sockets bind");
    let pairs = adapter(served.dir().to_str().unwrap());
    let home = installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let site = FakeSite::new(&world);
    let handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    });
    let Err(why) = handle else {
        panic!("a site with no tickets port answers no handle");
    };
    assert!(why.contains("no site serves the tickets port"), "{why}");
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
}

/// The adapter branch on a host that does not answer at all: the reason is
/// the host's own down reason, as the poll's preflight prints it, and no gh
/// runner is made.
#[test]
fn an_operator_that_does_not_answer_answers_no_handle() {
    let silent = temp("silent");
    let pairs = adapter(silent.to_str().unwrap());
    let home = installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let site = FakeSite::new(&World::new());
    let handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    });
    let Err(why) = handle else {
        panic!("a host that does not answer serves no port");
    };
    assert!(why.contains("does not answer"), "{why}");
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    let _ = std::fs::remove_dir_all(&silent);
    let _ = std::fs::remove_dir_all(&home);
}

/// The adapter branch with the socket directory set but empty: the reason
/// says the directory is empty, as the poll's preflight stops on it, and no
/// gh runner is made.
#[test]
fn an_empty_socket_directory_says_its_own_reason() {
    let pairs = adapter("");
    let home = installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let site = FakeSite::new(&World::new());
    let handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    });
    let Err(why) = handle else {
        panic!("a socket directory set but empty answers no handle");
    };
    assert!(why.contains("empty"), "{why}");
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    let _ = std::fs::remove_dir_all(&home);
}

/// The adapter branch with the project's id on record unreadable: the
/// reason carries the record's own words, not the site's, and no gh runner
/// is made. A served host answers, so only the pin can be the reason.
#[test]
fn an_unreadable_project_pin_is_said_by_name() {
    let world = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
    let pairs = adapter(served.dir().to_str().unwrap());
    let home = installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let site = FakeSite::new(&World::new());
    let handle = operator_tickets(
        &lookup(&pairs),
        Some(&home),
        "start",
        Err("the store did not answer the id".to_string()),
        move || {
            counter.fetch_add(1, Ordering::Relaxed);
            site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
                .ok()
                .map(|h| h as Box<dyn Tickets>)
                .expect("the caller's site serves the port")
        },
    );
    let Err(why) = handle else {
        panic!("an unreadable project pin answers no handle");
    };
    assert!(
        why.contains("the store did not answer the id"),
        "the reason carries the record's words: {why}"
    );
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
}
