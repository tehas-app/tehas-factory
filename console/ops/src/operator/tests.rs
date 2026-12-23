//! The laws of the branch of a read handle a person waits on: the
//! operator's site over the console's own caller socket where the plugin
//! part serves the instance, and the caller's own handle where it does
//! not. The branch is the drop in `bootstrap.sh plugins` leaves for the
//! dispatcher's unit, and the environment's name for the socket directory;
//! the adapter host's program alone is in every release install and is no
//! evidence. The counter of the caller's maker pins the rule that the
//! adapter branch runs no built-in handle, gh runner included.

use super::{operator_site_in, operator_tickets};
use std::num::NonZeroU64;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::serve::{self, Served};
use tehas_adapter_api::sockets::{Socket, CYCLE_MARK};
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

/// A home where install.sh put the adapter host's program, as every
/// release install does. The branch takes the operator's road only where
/// this program stands. This process asks the direct path's names
/// itself, so it takes the tests' resolver and never asks the machine's.
fn installed() -> PathBuf {
    std::env::set_var(
        tehas_adapter_api::names::TEST_RESOLVER,
        tehas_core::testing::RESOLVER,
    );
    let home = temp("home");
    std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
    std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
    home
}

/// Where the drop in of the dispatcher's unit goes under a person's home.
fn drop_in_path(person: &std::path::Path) -> PathBuf {
    person
        .join(".config/systemd/user/tehas-dispatch.service.d")
        .join("tehas-adapter.conf")
}

/// The drop in `bootstrap.sh plugins` would have left for the dispatcher's
/// unit, with `text` as its body.
fn plant_drop_in(person: &std::path::Path, text: &str) -> PathBuf {
    let path = drop_in_path(person);
    std::fs::create_dir_all(path.parent().expect("the directory has a parent"))
        .expect("the directory is made");
    std::fs::write(&path, text).expect("the drop in is written");
    path
}

/// A person's home with nothing under it: a login shell's, no drop in.
fn person_home(name: &str) -> PathBuf {
    temp(name)
}

/// The pair naming a person's home to the lookup, whose drop in the branch
/// reads.
fn home_pair(person: &std::path::Path) -> (String, String) {
    pair("HOME", person.to_str().expect("the path is plain text"))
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

/// A release host where the plugin part never ran: the adapter's program
/// stands in libexec because every release install puts it there, the
/// person's home holds no drop in and the environment names no socket
/// directory. That program alone is no evidence of an adapter host: the
/// start reads GitHub directly, as the poll's callers do, and the caller's
/// maker runs.
#[test]
fn a_release_host_that_left_no_drop_in_reads_directly() {
    let site = FakeSite::new(&world());
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let home = installed();
    let person = person_home("noplug");
    let pairs = vec![home_pair(&person)];
    let mut handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    })
    .expect("a host without the plugin part reads GitHub directly");
    assert!(matches!(
        handle.what_is(NonZeroU64::new(12).unwrap()),
        Ok(Item::Ticket(_))
    ));
    assert_eq!(
        made.load(Ordering::Relaxed),
        1,
        "the direct maker runs where no plugin part serves the instance"
    );
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
}

/// The plugin part left its drop in naming a directory on a home that has
/// no adapter host's program, an install from a checkout: no host stands
/// where the file points, the poll reads GitHub directly there, and so
/// does the start. A directory named in a file is no host where no host
/// is installed: the caller's maker runs and its handle answers.
#[test]
fn a_drop_in_beside_a_home_without_the_adapter_program_reads_directly() {
    let world = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
    let person = person_home("nohostplug");
    plant_drop_in(
        &person,
        &format!(
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR={}\n",
            served.dir().display()
        ),
    );
    let pairs = vec![home_pair(&person)];
    let home = not_installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let site = FakeSite::new(&world);
    let mut handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    })
    .expect("a home without the adapter program reads GitHub directly");
    assert!(matches!(
        handle.what_is(NonZeroU64::new(12).unwrap()),
        Ok(Item::Ticket(_))
    ));
    assert_eq!(
        made.load(Ordering::Relaxed),
        1,
        "the caller's maker runs where no adapter program stands in libexec"
    );
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
}

/// The plugin part's own evidence: the dispatcher's drop in is there and
/// its Environment line names the socket directory. With nothing in the
/// environment the read asks the operator host at that directory, and the
/// caller's maker never runs.
#[test]
fn a_drop_in_naming_a_directory_asks_the_operator_there() {
    let world = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
    let person = person_home("plugged");
    plant_drop_in(
        &person,
        &format!(
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR={}\n",
            served.dir().display()
        ),
    );
    let pairs = vec![home_pair(&person)];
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
    .expect("the drop in's directory serves the tickets port");
    let found = handle.what_is(NonZeroU64::new(12).unwrap());
    assert!(
        matches!(found, Ok(Item::Ticket(_))),
        "the operator answers the read at the directory the drop in names"
    );
    assert_eq!(
        made.load(Ordering::Relaxed),
        0,
        "the adapter branch makes no built-in handle, gh runner included"
    );
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
}

/// A drop in that is there and gives no directory to ask: it cannot be
/// read, names no `TEHAS_ADAPTER_SOCK_DIR`, or names a blank one, empty or
/// only spaces. The run is refused by name, and the line names the file
/// itself and the setting it should hold, with the directory the units
/// take there, and says which of the two the file is missing, so a person
/// can fix that file; the caller's maker never runs, gh runner included.
#[test]
fn a_drop_in_that_names_no_usable_directory_is_refused_by_name() {
    for (body, said) in [
        ("[Service]\n", "names no TEHAS_ADAPTER_SOCK_DIR"),
        (
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\n",
            "names a blank TEHAS_ADAPTER_SOCK_DIR",
        ),
        (
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\"   \"\n",
            "names a blank TEHAS_ADAPTER_SOCK_DIR",
        ),
        (
            "[Service]\nEnvironment=TEHAS_REPO=acme/widget\n",
            "names no TEHAS_ADAPTER_SOCK_DIR",
        ),
    ] {
        let person = person_home("badplug");
        plant_drop_in(&person, body);
        let pairs = vec![home_pair(&person)];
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
            panic!("a drop in that names no directory answers no handle: {body:?}");
        };
        assert!(
            why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
            "the line names the drop in that stands in the way: {why}"
        );
        assert!(
            why.contains(said),
            "the line says what the file lacks ({body:?}): {why}"
        );
        assert!(
            why.contains(tehas_core::features::ADAPTER_SOCK_VAR),
            "the line names the setting the file should hold: {why}"
        );
        assert!(
            why.contains("/var/lib/tehas/<id>/sock"),
            "the line names the directory the units take there: {why}"
        );
        assert!(
            !why.contains("unset it"),
            "the line sends the person to the file, not to the environment: {why}"
        );
        assert_eq!(
            made.load(Ordering::Relaxed),
            0,
            "no gh runner is made behind a drop in that names no directory"
        );
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
    }
    // One that stands where it cannot be read says so too.
    use std::os::unix::fs::PermissionsExt;
    let person = person_home("unreadplug");
    let path = plant_drop_in(
        &person,
        "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=/run/sock\n",
    );
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))
        .expect("the drop in is shut");
    let pairs = vec![home_pair(&person)];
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
        panic!("a drop in that cannot be read answers no handle");
    };
    assert!(why.contains("cannot be read"), "{why}");
    assert!(
        why.contains(tehas_core::features::ADAPTER_SOCK_VAR),
        "{why}"
    );
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
}

/// The environment's name for the socket directory wins over the drop in:
/// an empty environment value is no name and the drop in's directory is
/// asked; a name that is not empty settles the question, and a drop in
/// naming another directory is not read at all.
#[test]
fn the_environment_s_value_wins_over_the_drop_in() {
    // The empty value names nothing: the drop in's directory is asked.
    let world1 = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world1))).expect("the sockets bind");
    let person = person_home("emptyenv");
    plant_drop_in(
        &person,
        &format!(
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR={}\n",
            served.dir().display()
        ),
    );
    let pairs = vec![
        home_pair(&person),
        pair(tehas_adapter_api::operator::SOCK_DIR, ""),
    ];
    let home = installed();
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let empty_site = FakeSite::new(&World::new());
    let mut handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        empty_site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    })
    .expect("an empty environment value leaves the question to the drop in");
    assert!(matches!(
        handle.what_is(NonZeroU64::new(12).unwrap()),
        Ok(Item::Ticket(_))
    ));
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    drop(served);
    let _ = std::fs::remove_dir_all(&person);

    // A name that is there settles the question: the operator is asked at
    // the environment's directory, and the drop in naming a silent one
    // stands unread.
    let world2 = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world2))).expect("the sockets bind");
    let person = person_home("envwins");
    plant_drop_in(
        &person,
        "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=/var/lib/tehas/gone/sock\n",
    );
    let pairs = vec![
        home_pair(&person),
        pair(
            tehas_adapter_api::operator::SOCK_DIR,
            served.dir().to_str().unwrap(),
        ),
    ];
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let empty_site = FakeSite::new(&World::new());
    let mut handle = operator_tickets(&lookup(&pairs), Some(&home), "start", Ok(None), move || {
        counter.fetch_add(1, Ordering::Relaxed);
        empty_site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
            .ok()
            .map(|h| h as Box<dyn Tickets>)
            .expect("the caller's site serves the port")
    })
    .expect("the environment's directory is asked, whatever the drop in says");
    assert!(matches!(
        handle.what_is(NonZeroU64::new(12).unwrap()),
        Ok(Item::Ticket(_))
    ));
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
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

/// A command a cycle runs, its status pass first, carries the cycle's
/// mark, and its operator's site rides the cycles' socket, where it
/// counts with the cycles' and takes no place the host keeps for the
/// console: here the console's socket is gone, and the marked site still
/// answers. The same command run by no cycle, or under a mark of any
/// other word, rides the console's socket and is not answered.
#[test]
fn a_command_a_cycle_runs_rides_the_cycles_socket_and_no_other_does() {
    let world = world();
    let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
    std::fs::remove_file(served.dir().join(Socket::Console.name()))
        .expect("the console's socket taken away");
    let home = installed();
    let with = |word: Option<&str>| {
        let mut pairs = adapter(served.dir().to_str().unwrap());
        pairs.push(pair(
            "TEHAS_ADAPTER_UPSTREAM",
            "https://adapter.example.org",
        ));
        if let Some(word) = word {
            pairs.push(pair(CYCLE_MARK, word));
        }
        pairs
    };
    let marked = with(Some(Socket::Cycle.name()));
    let site = operator_site_in(&lookup(&marked), Some(&home), Ok(None))
        .expect("the cycles' socket answers")
        .expect("the adapter host stands");
    let mut handle = site
        .tickets(&Actor::Operator, Caller::new("status"))
        .expect("the cycles' socket serves the read");
    assert!(
        matches!(
            handle.what_is(NonZeroU64::new(12).unwrap()),
            Ok(Item::Ticket(_))
        ),
        "a cycle's command is answered on the cycles' socket"
    );
    for word in [
        None,
        Some("console.sock"),
        Some("dispatch.sock"),
        Some("cycle"),
    ] {
        assert!(
            operator_site_in(&lookup(&with(word)), Some(&home), Ok(None)).is_err(),
            "{word:?}: the command rode no socket but the console's"
        );
    }
    drop(served);
    let _ = std::fs::remove_dir_all(&home);
}

/// A host that holds all its places closes a fresh connection unread, as
/// when a cycle starts during a status poll: the console asks it once
/// more after a pause, and the place that came free serves the read
/// (tehas-app/tehas-factory#5719).
#[test]
fn a_connection_the_host_turned_away_is_asked_once_more() {
    let dir = temp("full");
    let listener = UnixListener::bind(dir.join(Socket::Console.name())).expect("the socket binds");
    let asked = Arc::new(AtomicU32::new(0));
    let count = Arc::clone(&asked);
    let site = Arc::new(FakeSite::new(&world()));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            // The first comes while every place is held.
            if count.fetch_add(1, Ordering::Relaxed) == 0 {
                drop(stream);
                continue;
            }
            let site = Arc::clone(&site);
            std::thread::spawn(move || {
                let desk = Desk::new(std::time::Duration::from_secs(60));
                serve::answer(stream, Socket::Console, site.as_ref(), &desk);
            });
        }
    });
    let home = installed();
    let pairs = adapter(dir.to_str().unwrap());
    let site = operator_site_in(&lookup(&pairs), Some(&home), Ok(None))
        .expect("the host answers the second ask")
        .expect("the operator's site stands");
    let mut handle = site
        .tickets(&Actor::Ours(Scope::Full), Caller::new("epics"))
        .expect("the operator serves the tickets port");
    assert!(
        matches!(
            handle.what_is(NonZeroU64::new(12).unwrap()),
            Ok(Item::Ticket(_))
        ),
        "the read is answered"
    );
    assert_eq!(
        asked.load(Ordering::Relaxed),
        2,
        "one ask more and no other"
    );
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&dir);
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

/// The start's branch never sends the person to unset a value it needs: an
/// empty `TEHAS_ADAPTER_SOCK_DIR` names nothing, the drop in that stands
/// where the directory should be named gives no directory of its own, and
/// the refusal is the start's own words. It names the setting, names the
/// file, and names the directory the units take there; it never says to
/// unset anything, which on this branch is no way to read GitHub.
#[test]
fn an_empty_socket_directory_on_the_start_refuses_in_its_own_words() {
    let person = person_home("emptydir");
    let path = plant_drop_in(&person, "[Service]\n");
    let pairs = vec![
        home_pair(&person),
        pair(tehas_adapter_api::operator::SOCK_DIR, ""),
    ];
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
        panic!("an empty socket directory behind a mute drop in answers no handle");
    };
    assert!(
        why.contains(tehas_core::features::ADAPTER_SOCK_VAR),
        "the line names the setting: {why}"
    );
    assert!(
        why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
        "the line names the file: {why}"
    );
    assert!(
        why.contains("/var/lib/tehas/<id>/sock"),
        "the line names the directory the units use: {why}"
    );
    assert!(
        !why.contains("unset it"),
        "the start never tells the person to unset what it needs: {why}"
    );
    assert_eq!(made.load(Ordering::Relaxed), 0, "no gh runner is made");
    assert!(path.exists());
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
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

/// The settle of the operator's site answers `Ok(None)`, the direct path's
/// answer, wherever the caller reads GitHub directly: under the gh stub,
/// whatever the host holds and whatever a drop in names; where install.sh
/// left no adapter host's program, whatever a drop in names; and where
/// neither the environment nor a drop in names a directory.
#[test]
fn the_settle_answers_no_site_where_the_caller_reads_directly() {
    // Under the gh stub the caller stays on the gh of its own PATH, even
    // beside an installed adapter host and a drop in naming a directory.
    let person = person_home("stubnone");
    plant_drop_in(
        &person,
        "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=/var/lib/tehas/x/sock\n",
    );
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::GH_STUB_VAR, "1"),
        home_pair(&person),
    ];
    let home = installed();
    assert!(
        matches!(
            operator_site_in(&lookup(&pairs), Some(&home), Ok(None)),
            Ok(None)
        ),
        "the gh stub keeps the caller on its own gh"
    );
    // No adapter host's program in the home: the drop in alone is no
    // evidence, and the caller reads GitHub directly.
    let none_home = not_installed();
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        home_pair(&person),
    ];
    assert!(
        matches!(
            operator_site_in(&lookup(&pairs), Some(&none_home), Ok(None)),
            Ok(None)
        ),
        "a host with no adapter program has no operator to ask"
    );
    let _ = std::fs::remove_dir_all(&none_home);
    // The adapter host stands in the home, but neither the environment nor
    // a drop in names a directory: there is no operator to ask there.
    let bare = person_home("nobadir");
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        home_pair(&bare),
    ];
    assert!(
        matches!(
            operator_site_in(&lookup(&pairs), Some(&home), Ok(None)),
            Ok(None)
        ),
        "no directory named is no operator to ask"
    );
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
    let _ = std::fs::remove_dir_all(&bare);
}

/// The settle passes the drop in's refusal through in the drop in's own
/// words: the file it stands in, the setting it should hold, the directory
/// the units take there, and which of the two it lacks.
#[test]
fn the_settle_passes_the_drop_in_refusal_through() {
    let person = person_home("passthrough");
    let path = plant_drop_in(&person, "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\n");
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        home_pair(&person),
    ];
    let home = installed();
    let Err(why) = operator_site_in(&lookup(&pairs), Some(&home), Ok(None)) else {
        panic!("a drop in that names a blank directory is refused");
    };
    assert!(
        why.contains(tehas_core::features::ADAPTER_SOCK_VAR),
        "the line names the setting the file should hold: {why}"
    );
    assert!(
        why.contains("tehas-dispatch.service.d/tehas-adapter.conf"),
        "the line names the drop in that stands in the way: {why}"
    );
    assert!(
        why.contains("names a blank TEHAS_ADAPTER_SOCK_DIR"),
        "the line says what the file lacks: {why}"
    );
    assert!(
        why.contains("/var/lib/tehas/<id>/sock"),
        "the line names the directory the units take there: {why}"
    );
    assert!(
        why.contains(&path.display().to_string()),
        "the line names the file itself: {why}"
    );
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&person);
}

/// The console of the laws: under `libexec` as install.sh puts it, it
/// records each ask and keeps the token and its true end in the host
/// row's folder beside its own home.
fn law_console(home: &std::path::Path, record: &std::path::Path) -> PathBuf {
    let bin = home.join("libexec/console");
    std::fs::create_dir_all(bin.parent().expect("the folder of the console")).expect("made");
    let kept = tehas_core::home::Home::new(home.to_path_buf())
        .token_dir(tehas_core::token_ask::Row::Host.kept_dir());
    std::fs::create_dir_all(&kept).expect("the row's folder stands");
    let until = tehas_core::time::now() + 86400;
    tehas_core::testing::write_exe(
        &bin,
        format!(
            "#!/bin/sh\nmkdir -p '{k}'\necho \"$0 $*\" >> '{}'\nprintf '%s\\n' 'ghs_law_line' > '{k}/token'\nprintf '%s\\n' '{until}' > '{k}/token.expires'\nprintf '%s\\n' 'ghs_law_line'",
            record.display(),
            k = kept.display()
        ),
    )
    .expect("the law's console stands");
    bin
}

/// What the shipped files of a factory that stands alone give a plain
/// shell: the adapter host's program installed, the dispatcher's drop in
/// under the person's home naming the served host, the console of the laws
/// keeping the token beside its home, and the instance's own file naming
/// no upstream. The environment carries no name of its own.
struct Alone {
    pairs: Vec<(String, String)>,
    home: PathBuf,
    person: PathBuf,
    law_home: PathBuf,
    record: PathBuf,
    served: Served,
}

fn standing_alone(name: &str) -> Alone {
    let served = Served::temp(Arc::new(FakeSite::new(&world()))).expect("the sockets bind");
    let home = installed();
    let person = person_home(name);
    plant_drop_in(
        &person,
        &format!(
            "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR={}\n",
            served.dir().display()
        ),
    );
    let law_home = temp(&format!("law-{name}"));
    std::fs::write(law_home.join("instance.env"), "TEHAS_REPO=acme/widget\n")
        .expect("the instance's file stands");
    let record = law_home.join("asked");
    let bin = law_console(&law_home, &record);
    Alone {
        pairs: vec![
            home_pair(&person),
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair(
                "TEHAS_INSTANCE_DIR",
                law_home.to_str().expect("the path is plain text"),
            ),
            pair(
                "TEHAS_CONSOLE_CMD",
                bin.to_str().expect("the name is plain text"),
            ),
        ],
        home,
        person,
        law_home,
        record,
        served,
    }
}

impl Alone {
    /// Take the world's folders away.
    fn down(self) {
        drop(self.served);
        for dir in [self.home, self.person, self.law_home] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// The connect of `caller`: the served host answers the read, so the
    /// healthy host is not answered unavailable, and the token command of
    /// this host was asked once for the host row bare: the connect
    /// carries the addresses and the token.
    fn rode(self, caller: &'static str) {
        let mut handle = operator_tickets(
            &lookup(&self.pairs),
            Some(&self.home),
            caller,
            Ok(None),
            || -> Box<dyn Tickets> {
                panic!("the adapter branch makes no built-in handle, gh runner included")
            },
        )
        .expect("a factory that stands alone is answered by its healthy host");
        assert!(
            matches!(
                handle.what_is(NonZeroU64::new(12).unwrap()),
                Ok(Item::Ticket(_))
            ),
            "a healthy host is not answered unavailable"
        );
        let asked = std::fs::read_to_string(&self.record)
            .expect("the connect asked the token command of the host");
        let bin = self.law_home.join("libexec/console");
        assert_eq!(
            asked.trim(),
            format!("{} tehasbot adapter-token", bin.display()),
            "the host's own row, asked once"
        );
        self.down();
    }
}

#[test]
fn the_labels_connect_carries_the_addresses_and_the_token() {
    standing_alone("labels").rode("labels");
}

#[test]
fn the_stop_connect_carries_the_addresses_and_the_token() {
    standing_alone("stop").rode("stop");
}

#[test]
fn the_epics_connect_carries_the_addresses_and_the_token() {
    standing_alone("epics").rode("epics");
}

#[test]
fn the_start_connect_carries_the_addresses_and_the_token() {
    standing_alone("start").rode("start");
}

#[test]
fn the_plan_connect_carries_the_addresses_and_the_token() {
    standing_alone("plan").rode("plan");
}

#[test]
fn the_preview_connect_carries_the_addresses_and_the_token() {
    standing_alone("preview").rode("preview");
}

#[test]
fn the_tidy_connect_carries_the_addresses_and_the_token() {
    standing_alone("tidy").rode("tidy");
}

#[test]
fn the_carry_connect_carries_the_addresses_and_the_token() {
    standing_alone("carry").rode("update carry");
}

/// The one lender of the operator's connect, both paths: with an upstream
/// named it stamps the Console socket's scope and lends no token; with the
/// files naming none it is the entry's lender over the host row's kept
/// token, stamping no scope and asking no name past its time.
#[test]
fn the_operator_lender_follows_the_path() {
    let upstream = vec![pair(
        "TEHAS_ADAPTER_UPSTREAM",
        "https://adapter.example.org",
    )];
    let keys = super::operator_lender(Socket::Console, &lookup(&upstream))
        .expect("an upstream named is no refusal")
        .expect("the stamp lends");
    assert!(keys.lend().is_none(), "the upstream path lends no token");
    assert_eq!(
        keys.scope(),
        Some(Scope::Full),
        "the Console socket's scope"
    );
    let w = standing_alone("lender");
    let keys = super::operator_lender(Socket::Console, &lookup(&w.pairs))
        .expect("the file names no upstream")
        .expect("the entry's lender stands");
    assert_eq!(
        keys.lend().expect("the kept token rides").secret.expose(),
        "ghs_law_line",
        "the token the console of the laws kept"
    );
    assert_eq!(keys.scope(), None, "the direct arm stamps no scope");
    assert!(
        keys.resolved(Some(std::time::Duration::ZERO)).is_empty(),
        "past its time no name is asked"
    );
    w.down();
}

/// A plain shell that knows nothing: the factory stands behind an
/// industry and the shell knows nothing of it. The instance's own file names the
/// upstream and the environment holds no name: the command refuses with a
/// sentence of its own, never calls the well host down, runs no gh runner.
#[test]
fn behind_an_industry_the_shell_that_knows_nothing_is_refused_by_name() {
    let w = standing_alone("behind");
    std::fs::write(
        w.law_home.join("instance.env"),
        "TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_UPSTREAM=https://industry.example\n",
    )
    .expect("the file names the industry");
    let made = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&made);
    let site = FakeSite::new(&World::new());
    let handle = operator_tickets(
        &lookup(&w.pairs),
        Some(&w.home),
        "start",
        Ok(None),
        move || {
            counter.fetch_add(1, Ordering::Relaxed);
            site.tickets(&Actor::Ours(Scope::Full), Caller::new("start"))
                .ok()
                .map(|h| h as Box<dyn Tickets>)
                .expect("the caller's site serves the port")
        },
    );
    let Err(why) = handle else {
        panic!("a factory behind an industry answered a direct handle");
    };
    assert!(
        why.contains("TEHAS_ADAPTER_UPSTREAM"),
        "the line names what is missing: {why}"
    );
    assert!(why.contains("env.sh"), "the line names the cure: {why}");
    assert!(
        !why.contains("does not answer"),
        "the host is well and is not called down: {why}"
    );
    assert_eq!(
        made.load(Ordering::Relaxed),
        0,
        "no gh runner behind a refusal"
    );
    w.down();
}
