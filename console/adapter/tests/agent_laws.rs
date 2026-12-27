//! The agent's socket on the host: it stands in the folder of the
//! agent's own alone, where the unit named the uid; the folder and the
//! file are the host's, made to a fixed shape; and the socket holds at
//! most its share of the host's places, so no single account spends the
//! whole host on it. The cycles' socket holds its share too, and so does
//! the plugin gate's, which answers the web; the places kept for the
//! dispatcher, the console and MCP stay theirs whatever the cycles, the
//! agent and the gate ask.

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter::config::Agent;
use tehas_adapter::host::{self, KEPT, KEPT_EACH, MAX_AGENT, MAX_CYCLE, MAX_LIVE, MAX_SHARED};
use tehas_adapter::peer::Peer;
use tehas_adapter_api::site::AdapterSite;
use tehas_adapter_api::sockets::MAX_GATE;
use tehas_adapter_api::sockets::{self, Serve, Socket};
use tehas_ports as p;
use tehas_ports::fake::{FakeSite, World};

pub mod common;
use common::{full, own_uid, temp, test_config, Temp};

/// The host closed this end without an answer: nothing was read, and a
/// caller reads the close as a host that is not there, never as an answer.
fn closed(mut stream: &UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout");
    let mut byte = [0u8; 1];
    let got = stream.read(&mut byte);
    assert!(
        matches!(got, Ok(0)),
        "the host closed the connection unread: {got:?}"
    );
}

/// A connection the host admitted and is answering: it closes nothing,
/// so a read times out rather than reads the close.
fn open(stream: &mut UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .expect("a read timeout");
    let mut byte = [0u8; 1];
    assert!(
        stream.read(&mut byte).is_err(),
        "an admitted connection stays open"
    );
}

/// A served host with this process standing for the agent: the sockets
/// of `sock`, and the agent's socket in `agent_dir` if it is `Some`.
fn serve(sock: &Path, agent_dir: Option<std::path::PathBuf>) -> Vec<std::thread::JoinHandle<()>> {
    serve_group(sock, agent_dir, None)
}

/// As [`serve`], with the instance's group of the id `group`, if given,
/// in place of the socket folder's own.
fn serve_group(
    sock: &Path,
    agent_dir: Option<std::path::PathBuf>,
    group: Option<u32>,
) -> Vec<std::thread::JoinHandle<()>> {
    serve_uids(sock, agent_dir, group, vec![own_uid()])
}

/// As [`serve_group`], with the uids the unit named for the agent.
fn serve_uids(
    sock: &Path,
    agent_dir: Option<std::path::PathBuf>,
    group: Option<u32>,
    uids: Vec<u32>,
) -> Vec<std::thread::JoinHandle<()>> {
    let world = World::same_item();
    let fake = Arc::new(FakeSite::new(&world));
    let mut cfg = test_config("0a1b2c3d", sock, sock.join("absent.wasm"));
    cfg.agent = agent_dir.map(|dir| Agent { uids, dir });
    if let (Some(gid), Peer::Login { group_gid, .. }) = (group, &mut cfg.peer) {
        *group_gid = gid;
    }
    let make = {
        let fake = fake.clone();
        move |_: &_| fake.clone() as Arc<dyn p::Site>
    };
    host::bind_and_serve_with(&cfg, make).expect("the sockets bind")
}

/// Where the unit named the uid, the socket stands in the folder of the
/// agent's own and nowhere else: the folder made 0711, others may pass
/// and list nothing, the file made 0606, its group and mode set before
/// it is reachable, and no stage left behind. Nothing named, nothing
/// stands: no folder, no file, in the socket folder or outside it.
#[test]
fn the_agents_socket_stands_in_the_folder_of_its_own_alone() {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let _threads = serve(&sock, Some(agent.clone()));
    let folder = std::fs::symlink_metadata(&agent).expect("the folder of its own");
    assert!(folder.file_type().is_dir(), "a folder, not a link");
    assert_eq!(
        folder.mode() & 0o7777,
        0o711,
        "others may pass, list nothing"
    );
    let file = std::fs::symlink_metadata(agent.join(sockets::AGENT_NAME)).expect("the file");
    assert_eq!(
        file.mode() & 0o7777,
        0o606,
        "reachable, admitted by the host alone"
    );
    assert!(!agent.join(".b").exists(), "no stage is left");
    assert!(
        !sock.join(sockets::AGENT_NAME).exists(),
        "the agent's socket stands in no other folder"
    );
    // The named uid is the peer of this socket: the connection stands.
    let mut stream = UnixStream::connect(agent.join(sockets::AGENT_NAME)).expect("the connect");
    open(&mut stream);

    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let _threads = serve(&sock, None);
    assert!(
        !run.join("agent").exists() && !sock.join(sockets::AGENT_NAME).exists(),
        "no unit named an agent: no folder and no file stand"
    );
}

/// Over the real socket, this process standing for one user: a list that
/// names its uid, in any place, answers it, and one that names its
/// neighbours alone closes it unread, though the file admits the connect.
#[test]
fn the_agents_socket_answers_each_uid_of_its_list_alone() {
    let own = own_uid();
    let (near, far) = (own.wrapping_add(1), own.wrapping_add(2));
    for (uids, admits) in [
        (vec![own, near], true),
        (vec![near, own], true),
        (vec![near, far, own], true),
        (vec![near, far], false),
        (vec![near], false),
    ] {
        let run = temp();
        let sock = run.join("sock");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&sock)
            .expect("the socket folder");
        let agent = run.join("agent");
        let _threads = serve_uids(&sock, Some(agent.clone()), None, uids.clone());
        let site = AdapterSite::connect(&agent, Serve::Agent, Ok(None));
        // Root is a peer of every socket.
        assert_eq!(site.is_ok(), admits || own == 0, "{uids:?}");
    }
}

/// The folder is the host's: a link is not followed, a directory its
/// group or others may write to is refused, and a live host's file is
/// refused whole; only a stale one, whose process is gone, is unlinked.
#[test]
fn the_agent_folder_is_the_hosts_own_or_nothing_stands() {
    let run = temp();
    let other = run.join("plain");
    fs::create_dir(&other).expect("a plain folder");
    let link = run.join("link");
    std::os::unix::fs::symlink(&other, &link).expect("a link");
    let why = sockets::bind_agent(&link).expect_err("a link is not followed");
    assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{why}");

    let written = run.join("written");
    fs::DirBuilder::new()
        .mode(0o755)
        .create(&written)
        .expect("a folder");
    fs::set_permissions(&written, std::fs::Permissions::from_mode(0o775)).expect("group-writable");
    let why = sockets::bind_agent(&written).expect_err("a written folder is refused");
    assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{why}");

    let own = run.join("own");
    let first = sockets::bind_agent(&own).expect("the host binds");
    let again = sockets::bind_agent(&own).expect_err("a live host answers the file before us");
    assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists, "{again}");
    drop(first);
    // The gone host's file stands where it was: stale, its process is
    // no more, and the next host unlinks it rather than obeying it.
    let stale = sockets::bind_agent(&own).expect("a stale file is unlinked, not obeyed");
    assert!(
        std::fs::symlink_metadata(own.join(sockets::AGENT_NAME))
            .expect("the file stands")
            .file_type()
            .is_socket(),
        "the host bound its own file"
    );
    drop(stale);
}

/// The agent holds at most [`MAX_AGENT`] of the host's places at once:
/// its next connection is closed unread while its places are full, the
/// other sockets keep theirs, and a freed place lets the next agent
/// caller through.
#[test]
fn the_agent_holds_three_of_the_hosts_places_at_most() {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let _threads = serve(&sock, Some(agent.clone()));
    let path = agent.join(sockets::AGENT_NAME);
    let mut held = Vec::new();
    for _ in 0..MAX_AGENT {
        let stream = UnixStream::connect(&path).expect("the agent connects");
        held.push(stream);
        // The accept loop registers a connection before the next connect
        // arrives: the delay is the loop's own work, generously timed.
        std::thread::sleep(Duration::from_millis(50));
    }
    let extra = UnixStream::connect(&path).expect("the file admits the connect");
    closed(&extra);
    // A caller past the bound does not wait: it is turned away, unsent.
    let down = AdapterSite::connect(&agent, Serve::Agent, Ok(None))
        .err()
        .expect("no place is free");
    assert!(down.turned_away, "{down:?}");
    // The other sockets keep their places: the host is not full, only
    // the agent is.
    let mut console =
        UnixStream::connect(sock.join(sockets::Socket::Console.name())).expect("a caller connects");
    open(&mut console);
    // Freeing a place lets the next agent caller through.
    drop(held);
    std::thread::sleep(Duration::from_millis(200));
    let mut next = UnixStream::connect(&path).expect("the agent connects again");
    open(&mut next);
}

/// A cycle that starts during a status poll: the dispatcher, the MCP
/// server, the plugins' gate and the cycle each hold a connection, the
/// cycle's agent holds its own three, and the poll holds its own read.
/// The read of the epics the poll starts beside it is still served, not
/// closed unread (tehas-app/tehas-factory#5719).
#[test]
fn a_status_poll_is_served_while_a_cycle_starts_beside_the_long_lived_callers() {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let _threads = serve(&sock, Some(agent.clone()));
    let mut paths: Vec<std::path::PathBuf> = [
        Socket::Dispatch,
        Socket::Mcp,
        Socket::PluginGate,
        Socket::Cycle,
        Socket::Console,
    ]
    .iter()
    .map(|s| sock.join(s.name()))
    .collect();
    paths.extend((0..MAX_AGENT).map(|_| agent.join(sockets::AGENT_NAME)));
    let mut held = Vec::new();
    for path in &paths {
        let mut stream = UnixStream::connect(path).expect("a caller connects");
        open(&mut stream);
        held.push(stream);
    }
    let mut epics =
        UnixStream::connect(sock.join(Socket::Console.name())).expect("the poll's child connects");
    open(&mut epics);
}

/// The agent's uid may equal the login user's, as it does here: the host
/// starts, a caller of that uid that does not hold the instance's group
/// gets no answer on any of the five sockets, and the agent's answers it.
/// The same caller with the group is answered on the five as ever.
#[test]
fn an_agent_of_the_login_users_uid_is_kept_off_the_five_sockets_by_its_group() {
    let own_gid = rustix::process::getegid().as_raw();
    for (group, holds) in [(own_gid, true), (own_gid.wrapping_add(1), false)] {
        let run = temp();
        let sock = run.join("sock");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&sock)
            .expect("the socket folder");
        let agent = run.join("agent");
        let _threads = serve_group(&sock, Some(agent.clone()), Some(group));
        // Root is a peer of every socket, whatever its group.
        let holds = holds || own_uid() == 0;
        for name in sockets::NAMES {
            let socket = Socket::parse(name).expect("one of the five");
            let site = AdapterSite::connect(&sock, socket, Ok(None));
            assert_eq!(site.is_ok(), holds, "{name}");
        }
        AdapterSite::connect(&agent, Serve::Agent, Ok(None)).expect("the agent's socket answers");
    }
}

/// The shared places [`host_with_agent`] leaves free: what the cycles'
/// bound takes and one more, so the cycles, the agent and the gate, whose
/// bounds together are fewer than [`MAX_SHARED`], contend for them.
const FREE: usize = MAX_CYCLE + 1;

/// What [`host_with_agent`] keeps up beside its folders: the host's
/// threads, and the connections that hold every shared place but
/// [`FREE`].
struct Crowded {
    _threads: Vec<std::thread::JoinHandle<()>>,
    crowd: Vec<UnixStream>,
}

/// A served host with the agent's socket beside the five, every shared
/// place but [`FREE`] held: the run that holds them, the socket folder,
/// the agent's folder, and what keeps it up.
fn host_with_agent() -> (Temp, std::path::PathBuf, std::path::PathBuf, Crowded) {
    let run = temp();
    let sock = run.join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket folder");
    let agent = run.join("agent");
    let threads = serve(&sock, Some(agent.clone()));
    // The console's first connection takes its kept place and the rest the
    // shared ones; the kept place is then given back.
    let mut crowd = connect(
        &sock.join(Socket::Console.name()),
        KEPT_EACH + MAX_SHARED - FREE,
    );
    assert_eq!(held(&mut crowd), KEPT_EACH + MAX_SHARED - FREE);
    drop(crowd.drain(..KEPT_EACH));
    std::thread::sleep(Duration::from_millis(200));
    let crowded = Crowded {
        _threads: threads,
        crowd,
    };
    (run, sock, agent, crowded)
}

/// `n` connections to `path`, each registered by the host before the
/// next arrives, every one kept.
fn connect(path: &Path, n: usize) -> Vec<UnixStream> {
    (0..n)
        .map(|_| {
            let stream = UnixStream::connect(path).expect("the file admits the connect");
            std::thread::sleep(Duration::from_millis(50));
            stream
        })
        .collect()
}

/// Whether the host admitted this connection: one it closed unread
/// reads its end at once, one it admitted stays open and says nothing.
fn admitted(stream: &mut UnixStream) -> bool {
    stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .expect("a read timeout");
    let mut byte = [0u8; 1];
    match stream.read(&mut byte) {
        Ok(0) => false,
        Ok(_) => panic!("the host wrote to a caller that asked nothing"),
        Err(_) => true,
    }
}

/// The connections of `streams` the host admitted.
fn held(streams: &mut [UnixStream]) -> usize {
    streams.iter_mut().map(admitted).filter(|&a| a).count()
}

/// Many cycles at once, more than the whole host holds, with the agent
/// and the plugin gate asking past their share as well: the dispatcher,
/// the console and the MCP server are each served, all three at once,
/// and a further cycle is answered as a host not there, nothing sent.
#[test]
fn past_every_cycle_the_dispatcher_the_console_and_mcp_are_each_served() {
    let (_run, sock, agent, _threads) = host_with_agent();
    let mut cycles = connect(&sock.join(Socket::Cycle.name()), 2 * MAX_LIVE + 1);
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), MAX_AGENT + 1);
    let mut gate = connect(&sock.join(Socket::PluginGate.name()), MAX_LIVE);
    let others = held(&mut cycles) + held(&mut agents) + held(&mut gate);
    assert_eq!(others, FREE, "the three sockets hold their share");
    // Each asks its first question and keeps its connection, so all three
    // are served at once and none counts on a place that one of the others
    // gave back. The console's is the one `host_with_agent` freed.
    let _served: Vec<AdapterSite> = [Socket::Dispatch, Socket::Console, Socket::Mcp]
        .into_iter()
        .map(|socket| {
            AdapterSite::connect(&sock, socket, Ok(None)).unwrap_or_else(|down| {
                let name = socket.name();
                panic!("{name} is served beside the full cycles: {down:?}")
            })
        })
        .collect();
    let late = tehas_adapter_api::operator::site_at(&sock, Socket::Cycle, Ok(None));
    let refused = late.identity(&full(), p::Caller::new("cycle")).map(|_| ());
    assert!(
        matches!(
            refused,
            Err(p::Outcome::Unavailable {
                sent: p::Sent::No,
                ..
            })
        ),
        "a cycle past the bound is answered unsent: {refused:?}"
    );
    assert_eq!(held(&mut cycles), MAX_CYCLE);
}

/// However many cycle connections arrive, the cycles' socket holds
/// [`MAX_CYCLE`] places and no more: the agent finds the rest of the
/// shared places, the gate none past them, and each kept socket its own
/// kept place alone, up to the whole host.
#[test]
fn the_cycles_together_hold_their_bound_and_no_more() {
    let (_run, sock, agent, _threads) = host_with_agent();
    let mut cycles = connect(&sock.join(Socket::Cycle.name()), 2 * MAX_LIVE);
    assert_eq!(held(&mut cycles), MAX_CYCLE);
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), MAX_AGENT);
    assert_eq!(held(&mut agents), FREE - MAX_CYCLE);
    let mut gate = connect(&sock.join(Socket::PluginGate.name()), 2);
    assert_eq!(held(&mut gate), 0, "the shared places are full");
    let mut kept = 0;
    for socket in KEEPERS {
        let mut many = connect(&sock.join(socket.name()), MAX_LIVE);
        assert_eq!(held(&mut many), KEPT_EACH, "{}", socket.name());
        kept += KEPT_EACH;
    }
    assert_eq!(kept, KEPT, "the whole host is full");
    assert_eq!(held(&mut cycles), MAX_CYCLE, "a refusal took no place");
}

/// The agent's bound holds beside the cycles' and composes with it: the
/// agent first holds [`MAX_AGENT`], the cycles the shared places left,
/// the gate none, and the dispatcher, the console and MCP their kept
/// place each; the host holds [`MAX_LIVE`] connections in all and
/// refuses the next of each kept socket.
#[test]
fn the_agents_bound_composes_with_the_cycles_and_the_whole() {
    let (_run, sock, agent, crowded) = host_with_agent();
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), MAX_AGENT + 2);
    let mut cycles = connect(&sock.join(Socket::Cycle.name()), 2 * MAX_LIVE);
    let mut gate = connect(&sock.join(Socket::PluginGate.name()), MAX_LIVE);
    let mut kept = Vec::new();
    for socket in KEEPERS {
        kept.extend(connect(&sock.join(socket.name()), MAX_LIVE));
    }
    let agent_held = held(&mut agents);
    let cycle_held = held(&mut cycles);
    assert_eq!(agent_held, MAX_AGENT);
    assert_eq!(cycle_held, FREE - MAX_AGENT);
    assert_eq!(held(&mut gate), 0);
    assert_eq!(held(&mut kept), KEPT);
    for socket in KEEPERS {
        let mut late = connect(&sock.join(socket.name()), 1);
        assert!(
            !admitted(&mut late[0]),
            "the whole host is full: {}",
            socket.name()
        );
    }
    assert_eq!(
        agent_held + cycle_held + KEPT + crowded.crowd.len(),
        MAX_LIVE
    );
}

/// A place comes back when its connection ends, also one that dies in
/// the middle of a call's frame: every count is whole again, the
/// cycles', the shared and the host's, with nothing kept by the dead.
#[test]
fn a_place_comes_back_when_its_connection_dies_mid_call() {
    let (_run, sock, agent, _threads) = host_with_agent();
    let cycle = sock.join(Socket::Cycle.name());
    let mut cycles = connect(&cycle, 2 * MAX_LIVE);
    assert_eq!(held(&mut cycles), MAX_CYCLE);
    let mut kept: Vec<UnixStream> = KEEPERS
        .iter()
        .flat_map(|s| connect(&sock.join(s.name()), 1))
        .collect();
    assert_eq!(held(&mut kept), KEPT);
    for stream in &mut cycles {
        // The head of a frame of 64 bytes, and three of them: the call
        // is begun and its caller dies before it is whole.
        let _ = stream.write_all(&[0, 0, 0, 64, b'a', b'b', b'c']);
    }
    drop(cycles);
    drop(kept);
    std::thread::sleep(Duration::from_millis(300));
    let mut cycles = connect(&cycle, 2 * MAX_LIVE);
    assert_eq!(held(&mut cycles), MAX_CYCLE, "the cycles' places came back");
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), MAX_AGENT);
    assert_eq!(
        held(&mut agents),
        FREE - MAX_CYCLE,
        "the shared places came back"
    );
    let mut kept: Vec<UnixStream> = KEEPERS
        .iter()
        .flat_map(|s| connect(&sock.join(s.name()), MAX_LIVE))
        .collect();
    assert_eq!(held(&mut kept), KEPT, "the host's places came back");
}

/// The sockets that keep a place, each its own: the dispatcher's, the
/// console's and the MCP server's.
const KEEPERS: [Socket; 3] = sockets::KEEPERS;

/// The readers' case: four cycles and a gate caller hold every shared
/// place, and three cycles run their attachment checker. Where the
/// checker rode the console's socket it took the kept places and locked
/// out the dispatcher and MCP; the console's socket holds its own place
/// alone past the shared ones, and the checker a cycle runs rides the
/// cycles' socket, counted with the cycles (attach's own law). Either
/// way the dispatcher, the console and MCP are each served.
#[test]
fn four_cycles_a_gate_caller_and_three_cycle_checkers_leave_every_kept_socket_served() {
    for checker in [Socket::Console, Socket::Cycle] {
        let (_run, sock, _agent, _threads) = host_with_agent();
        let mut cycles = connect(&sock.join(Socket::Cycle.name()), MAX_CYCLE);
        assert_eq!(held(&mut cycles), MAX_CYCLE, "the four cycles are served");
        let mut gate = connect(&sock.join(Socket::PluginGate.name()), 1);
        assert_eq!(held(&mut gate), 1, "the gate caller is served");
        let mut checkers = connect(&sock.join(checker.name()), 3);
        let checked = held(&mut checkers);
        assert!(checked <= 1, "{} checkers took kept places", checked);
        for socket in KEEPERS {
            if socket == checker {
                continue;
            }
            let mut one = connect(&sock.join(socket.name()), 1);
            assert!(
                admitted(&mut one[0]),
                "{} is served beside the checkers on {}",
                socket.name(),
                checker.name()
            );
        }
    }
}

/// The attacker's case: the cycles hold their bound on the cycles'
/// socket, and two of them end at once, each running its status pass.
/// The pass is a command the cycle starts, so it carries the cycle's mark
/// and picks its socket where every operator's site of the console does:
/// it rides the cycles' socket, is refused there past the cycles' bound,
/// and takes neither the console's kept place nor a shared one. A
/// person's console command and the agent are each still served.
#[test]
fn two_cycles_status_passes_past_the_cycles_bound_leave_the_console_and_the_agent_served() {
    let (_run, sock, agent, _threads) = host_with_agent();
    let mut cycles = connect(&sock.join(Socket::Cycle.name()), MAX_CYCLE);
    assert_eq!(held(&mut cycles), MAX_CYCLE, "the cycles hold their bound");
    let marked =
        |name: &str| (name == sockets::CYCLE_MARK).then(|| Socket::Cycle.name().to_string());
    let status = sockets::console_cycle_or_dispatch(&marked);
    let mut passes = connect(&sock.join(status.name()), 2);
    assert_eq!(
        held(&mut passes),
        0,
        "the status passes count against the cycles' bound, on {}",
        status.name()
    );
    let mut person = connect(&sock.join(Socket::Console.name()), 1);
    assert!(
        admitted(&mut person[0]),
        "the person's console command is served however many cycles run"
    );
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), 1);
    assert!(
        admitted(&mut agents[0]),
        "the agent finds a place while the cycles are full"
    );
}

/// The dispatcher's poll while the cycles hold their bound and the agent
/// a link: every shared place is taken. The dispatcher's own site holds
/// the dispatcher's kept place, so a run on that socket finds no place
/// while it does; the poll lets go of its link before each run it starts.
/// Its status run and then its tidy carry the dispatcher's mark, ride the
/// dispatcher's socket on one link each, and are served, and a person's
/// console command is served beside each of them. After the runs the
/// dispatcher's site takes a link again at its next call.
#[test]
fn the_polls_runs_and_a_persons_command_are_served_while_the_cycles_are_full() {
    use p::Site as _;
    let (_run, sock, agent, _threads) = host_with_agent();
    let dispatcher =
        AdapterSite::connect(&sock, Socket::Dispatch, Ok(None)).expect("the poll's preflight");
    let mut cycles = connect(&sock.join(Socket::Cycle.name()), MAX_CYCLE);
    assert_eq!(held(&mut cycles), MAX_CYCLE, "the cycles hold their bound");
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), 1);
    assert_eq!(held(&mut agents), 1, "the agent holds a link");
    let marked =
        |name: &str| (name == sockets::DISPATCH_MARK).then(|| Socket::Dispatch.name().to_string());
    let runs = sockets::console_cycle_or_dispatch(&marked);
    assert_eq!(runs, Socket::Dispatch, "the poll's runs ride its socket");
    let mut early = connect(&sock.join(runs.name()), 1);
    assert!(
        !admitted(&mut early[0]),
        "a run finds a place while the dispatcher holds its link"
    );
    drop(early);
    dispatcher.let_go_of_link();
    std::thread::sleep(Duration::from_millis(200));
    for run in ["status", "tidy"] {
        let mut link = connect(&sock.join(runs.name()), 1);
        assert!(admitted(&mut link[0]), "the poll's {run} run is served");
        let mut person = connect(&sock.join(Socket::Console.name()), 1);
        assert!(
            admitted(&mut person[0]),
            "a person's console command is served beside the poll's {run} run"
        );
        drop((link, person));
        std::thread::sleep(Duration::from_millis(200));
    }
    let _tickets = dispatcher
        .tickets(&p::Actor::Ours(p::Scope::Full), p::Caller::new("poll"))
        .expect("the dispatcher's site opens a handle on a new link");
    let mut late = connect(&sock.join(runs.name()), 1);
    assert!(
        !admitted(&mut late[0]),
        "the dispatcher's site took its place again"
    );
}

/// However many connections one socket that keeps a place makes while
/// the shared places are full, it holds its own place alone: the kept
/// places of the other two stay theirs, and each of them is served.
#[test]
fn one_kept_socket_cannot_take_anothers_kept_place() {
    for greedy in KEEPERS {
        let (_run, sock, _agent, _threads) = host_with_agent();
        let mut gate = connect(&sock.join(Socket::PluginGate.name()), MAX_LIVE);
        let mut cycles = connect(&sock.join(Socket::Cycle.name()), MAX_LIVE);
        let gate_held = held(&mut gate);
        assert_eq!(gate_held, MAX_GATE, "the gate holds its own bound");
        assert_eq!(
            gate_held + held(&mut cycles),
            FREE,
            "the shared places are full"
        );
        let mut many = connect(&sock.join(greedy.name()), MAX_LIVE);
        assert_eq!(held(&mut many), 1, "{} holds its own place", greedy.name());
        for socket in KEEPERS.into_iter().filter(|s| *s != greedy) {
            let mut one = connect(&sock.join(socket.name()), 1);
            assert!(
                admitted(&mut one[0]),
                "{} keeps its place from {}",
                socket.name(),
                greedy.name()
            );
        }
    }
}

/// Each socket that keeps a place is served while every other socket
/// asks past its bound: the cycles', the agent's, the gate's and the
/// other two kept sockets, all at once. The host then holds its whole,
/// and a further connection of any socket is closed unread.
#[test]
fn each_kept_socket_is_served_while_every_other_socket_is_full() {
    for kept in KEEPERS {
        let (_run, sock, agent, crowded) = host_with_agent();
        let mut others = connect(&sock.join(Socket::Cycle.name()), 2 * MAX_LIVE);
        others.extend(connect(&agent.join(sockets::AGENT_NAME), MAX_AGENT + 1));
        others.extend(connect(&sock.join(Socket::PluginGate.name()), MAX_LIVE));
        for socket in KEEPERS.into_iter().filter(|s| *s != kept) {
            others.extend(connect(&sock.join(socket.name()), MAX_LIVE));
        }
        assert_eq!(
            held(&mut others) + crowded.crowd.len(),
            MAX_LIVE - 1,
            "{} alone is left",
            kept.name()
        );
        let mut own = connect(&sock.join(kept.name()), 1);
        assert!(admitted(&mut own[0]), "{} is served", kept.name());
        for name in sockets::NAMES {
            let mut late = connect(&sock.join(name), 1);
            assert!(!admitted(&mut late[0]), "{name} past the whole host");
        }
    }
}

/// The web's case: however many connections the plugin gate's socket
/// makes, it holds [`MAX_GATE`] places and no more. A cycle and the agent
/// are each still served beside it, and so is each kept socket; a further
/// gate call is answered at once as a host not there, nothing sent and
/// no wait, and the gate's places are still its bound.
#[test]
fn however_many_gate_connections_arrive_a_cycle_the_agent_and_the_kept_sockets_are_served() {
    let (_run, sock, agent, _threads) = host_with_agent();
    let mut gate = connect(&sock.join(Socket::PluginGate.name()), 2 * MAX_LIVE);
    assert_eq!(held(&mut gate), MAX_GATE, "the gate holds its bound");
    let mut cycle = connect(&sock.join(Socket::Cycle.name()), 1);
    assert!(admitted(&mut cycle[0]), "a cycle is served beside the web");
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), 1);
    assert!(
        admitted(&mut agents[0]),
        "the agent is served beside the web"
    );
    for socket in KEEPERS {
        let mut one = connect(&sock.join(socket.name()), 1);
        assert!(
            admitted(&mut one[0]),
            "{} is served beside the web",
            socket.name()
        );
    }
    let asked = std::time::Instant::now();
    let late = tehas_adapter_api::operator::site_at(&sock, Socket::PluginGate, Ok(None));
    let refused = late
        .identity(
            &p::Actor::Ours(p::Scope::Read),
            p::Caller::new("plugin-gate"),
        )
        .map(|_| ());
    assert!(
        matches!(
            refused,
            Err(p::Outcome::Unavailable {
                sent: p::Sent::No,
                ..
            })
        ),
        "a gate call past its bound is answered unsent: {refused:?}"
    );
    assert!(
        asked.elapsed() < Duration::from_secs(4),
        "the refusal comes at once, never a hang: {:?}",
        asked.elapsed()
    );
    assert_eq!(held(&mut gate), MAX_GATE, "a refusal took no place");
}

/// The gate's bound composes with the cycles', the agent's and the
/// whole: the gate first holds [`MAX_GATE`], the cycles what their bound
/// and the shared places left allow, the agent the rest, and the
/// dispatcher, the console and MCP their kept place each; the host holds
/// [`MAX_LIVE`] in all. A gate place comes back when its connection
/// ends, and the gate takes its bound again and no more.
#[test]
fn the_gates_bound_composes_with_the_cycles_the_agents_and_the_whole() {
    let (_run, sock, agent, crowded) = host_with_agent();
    let gate_path = sock.join(Socket::PluginGate.name());
    let mut gate = connect(&gate_path, MAX_LIVE);
    let mut cycles = connect(&sock.join(Socket::Cycle.name()), 2 * MAX_LIVE);
    let mut agents = connect(&agent.join(sockets::AGENT_NAME), MAX_AGENT + 1);
    let mut kept = Vec::new();
    for socket in KEEPERS {
        kept.extend(connect(&sock.join(socket.name()), MAX_LIVE));
    }
    let gate_held = held(&mut gate);
    let cycle_held = held(&mut cycles);
    let agent_held = held(&mut agents);
    assert_eq!(gate_held, MAX_GATE);
    assert_eq!(cycle_held, MAX_CYCLE.min(FREE - MAX_GATE));
    assert_eq!(agent_held, FREE - MAX_GATE - cycle_held);
    assert_eq!(held(&mut kept), KEPT);
    assert_eq!(
        gate_held + cycle_held + agent_held + KEPT + crowded.crowd.len(),
        MAX_LIVE
    );
    drop(gate);
    std::thread::sleep(Duration::from_millis(300));
    let mut again = connect(&gate_path, MAX_LIVE);
    assert_eq!(held(&mut again), MAX_GATE, "the gate's places came back");
}
