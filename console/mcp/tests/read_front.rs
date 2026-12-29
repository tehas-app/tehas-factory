//! `tehas-read front` between clients on the loopback and a server that the
//! test plays, with no container. Each test names the harm it guards against
//! (docs/specs/2026-12-24-read-interface.md, "Tests that each guard against
//! one harm").

use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, IoSlice, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use mcp::read_front::{bind_port, bind_socket, Ended, Front};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::net::{
    recvmsg, sendmsg, sockopt, AddressFamily, RecvAncillaryBuffer, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, SocketFlags, SocketType,
};
use rustix::process::{pidfd_getfd, pidfd_open, Pid, PidfdFlags, PidfdGetfdFlags, Signal};
use tehas_core::read_front::{Caller, FRONT_PLACES, LINE, SOCKET, WAITING_MOST};
use tehas_core::testdir::TestDir;

const BIN: &str = env!("CARGO_BIN_EXE_tehas-read");
/// For what must come: long, so that a busy machine is no failure.
const COMES: Duration = Duration::from_secs(20);
/// For what must not come.
const QUIET: Duration = Duration::from_millis(300);
const HOME: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn folder(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("front-{name}"));
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

/// The front as a program, ended with the value.
struct Running {
    child: Child,
    dir: TestDir,
    said: Receiver<String>,
    port: Option<u16>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn front_in(dir: TestDir, command: &mut Command) -> Running {
    let mut child = command
        .args(["front", "--listen", "127.0.0.1:0", "--folder"])
        .arg(dir.path())
        .args(["--parent", &std::process::id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (tell, said) = channel();
    let lines = BufReader::new(child.stderr.take().unwrap()).lines();
    thread::spawn(move || {
        for line in lines.map_while(Result::ok) {
            let _ = tell.send(line);
        }
    });
    let front = Running {
        child,
        dir,
        said,
        port: None,
    };
    until("the socket", || {
        front.dir.join(SOCKET).exists().then_some(())
    });
    front
}

fn front(name: &str) -> Running {
    front_in(folder(name), &mut Command::new(BIN))
}

fn until<T>(what: &str, mut seen: impl FnMut() -> Option<T>) -> T {
    let from = Instant::now();
    loop {
        if let Some(found) = seen() {
            return found;
        }
        assert!(from.elapsed() < COMES, "{what} did not come");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A connection of the server that waits.
fn door(dir: &Path) -> UnixStream {
    // Its name is there a moment before it listens.
    let connect = || UnixStream::connect(dir.join(SOCKET)).ok();
    let stream = until("the front's socket", connect);
    stream.set_read_timeout(Some(COMES)).unwrap();
    stream.set_write_timeout(Some(COMES)).unwrap();
    stream
}

fn line_at(server: &mut UnixStream) -> [u8; LINE] {
    let mut line = [0; LINE];
    server.read_exact(&mut line).unwrap();
    line
}

fn client_to(port: u16) -> TcpStream {
    let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    client.set_read_timeout(Some(COMES)).unwrap();
    client.set_write_timeout(Some(COMES)).unwrap();
    client
}

/// A client with an address of its own, and a receive buffer when one is said.
fn client_from(from: IpAddr, port: u16, buffer: Option<usize>) -> TcpStream {
    let socket = rustix::net::socket_with(
        AddressFamily::INET,
        SocketType::STREAM,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    if let Some(bytes) = buffer {
        sockopt::set_socket_recv_buffer_size(&socket, bytes).unwrap();
    }
    rustix::net::bind(&socket, &SocketAddr::new(from, 0)).unwrap();
    rustix::net::connect(&socket, &SocketAddr::new(HOME, port)).unwrap();
    let client = TcpStream::from(socket);
    client.set_read_timeout(Some(COMES)).unwrap();
    client
}

impl Running {
    fn door(&self) -> UnixStream {
        door(self.dir.path())
    }

    /// The port, once the front says that it is open.
    fn port(&mut self) -> u16 {
        if let Some(port) = self.port {
            return port;
        }
        let line = self.said.recv_timeout(COMES).unwrap();
        let port = line
            .strip_prefix("tehas-read front: port ")
            .and_then(|rest| rest.strip_suffix(" is open"))
            .unwrap_or_else(|| panic!("{line}"))
            .parse()
            .unwrap();
        self.port = Some(port);
        port
    }

    /// A client and the server's end of its connection, the line read.
    fn pair(&mut self) -> (TcpStream, UnixStream) {
        let mut server = self.door();
        let client = client_to(self.port());
        line_at(&mut server);
        (client, server)
    }

    /// A client is served whole now.
    fn serves(&mut self) {
        let server = self.door();
        self.serves_by(vec![server]);
    }

    /// By one of these. Clients left in the queue may have the others.
    fn serves_by(&mut self, mut waiting: Vec<UnixStream>) {
        let own: IpAddr = "127.0.0.9".parse().unwrap();
        let mut client = client_from(own, self.port(), None);
        client.write_all(b"ask").unwrap();
        let mut server = until("the client's server", || {
            let at = waiting.iter().position(told)?;
            let mut server = waiting.remove(at);
            let from = Caller::read(&line_at(&mut server)).unwrap();
            (from.address() == own).then_some(server)
        });
        let mut asked = [0; 3];
        server.read_exact(&mut asked).unwrap();
        assert_eq!(&asked, b"ask");
        server.write_all(b"answer").unwrap();
        drop(server);
        assert_eq!(rest_of(&mut client), b"answer");
    }

    /// Its exit status, and the last thing it said.
    fn ended(&mut self) -> (i32, String) {
        let status = until("the front's end", || self.child.try_wait().unwrap());
        let mut last = String::new();
        while let Ok(line) = self.said.recv_timeout(COMES) {
            last = line;
        }
        (status.code().unwrap_or(-1), last)
    }

    fn pid(&self) -> Pid {
        Pid::from_child(&self.child)
    }
}

fn rest_of(source: &mut impl Read) -> Vec<u8> {
    let mut got = Vec::new();
    source.read_to_end(&mut got).unwrap();
    got
}

/// Bytes that show a gap, a turn and a double.
fn numbered(bytes: usize) -> Vec<u8> {
    (0u32..)
        .flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes())
        .take(bytes)
        .collect()
}

/// Whether the stream is closed for its peer: None while nothing has come.
fn closed(stream: &mut (impl Read + AsFd)) -> Option<bool> {
    let mut fds = [PollFd::new(stream, PollFlags::IN)];
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if poll(&mut fds, Some(&now)).unwrap() == 0 {
        return None;
    }
    Some(match stream.read(&mut [0; 1]) {
        Ok(n) => n == 0,
        Err(e) => match e.kind() {
            ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => true,
            _ => panic!("{e}"),
        },
    })
}

fn refuses(port: u16) -> bool {
    match TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
        Ok(_) => false,
        Err(e) => e.kind() == ErrorKind::ConnectionRefused,
    }
}

// --- what goes through -----------------------------------------------------

#[test]
fn the_server_is_told_the_address_before_the_clients_first_byte() {
    let mut front = front("line");
    let mut server = front.door();
    // The client says a line too, of another address.
    let forged = Caller::new("192.0.2.7".parse().unwrap()).line();
    let mut client = client_from("127.0.0.9".parse().unwrap(), front.port(), None);
    client.write_all(&forged).unwrap();
    let told = Caller::read(&line_at(&mut server)).unwrap();
    assert_eq!(told.address(), "127.0.0.9".parse::<IpAddr>().unwrap());
    // It comes after, as bytes.
    assert_eq!(line_at(&mut server), forged);
}

#[test]
fn three_megabytes_go_through_whole_each_way() {
    let mut front = front("whole");
    let (client, server) = front.pair();
    let sent = numbered(3 << 20);
    thread::scope(|scope| {
        let mut up = client.try_clone().unwrap();
        let mut down = server.try_clone().unwrap();
        let question = &sent[..];
        scope.spawn(move || {
            up.write_all(question).unwrap();
        });
        scope.spawn(move || {
            down.write_all(question).unwrap();
            down.shutdown(Shutdown::Write).unwrap();
        });
        let (mut client, mut server) = (client, server);
        let asked = scope.spawn(move || {
            let mut got = vec![0; 3 << 20];
            server.read_exact(&mut got).unwrap();
            (got, server)
        });
        let answer = rest_of(&mut client);
        let (question_seen, _server) = asked.join().unwrap();
        assert!(answer == sent, "{} bytes of the answer", answer.len());
        assert!(question_seen == sent);
    });
}

/// The harm: a slow reader gets a part of an answer that the server has sent
/// whole. 40,000 bytes a second, and little room at the client, or all of them
/// are on their way before a wrong clock has run out.
fn a_slow_reader(name: &str, bytes: usize, ends_first: bool) {
    let mut front = front(name);
    let mut server = front.door();
    let mut client = client_from(HOME, front.port(), Some(16 * 1024));
    line_at(&mut server);
    let _others = front.door();
    client.write_all(b"ask").unwrap();
    if ends_first {
        client.shutdown(Shutdown::Write).unwrap();
    }
    let sent = numbered(bytes);
    let answer = sent.clone();
    let serving = thread::spawn(move || {
        server.read_exact(&mut [0; 3]).unwrap();
        server.write_all(&answer).unwrap();
        server.shutdown(Shutdown::Write).unwrap();
        // The server's own limit for the client's end.
        thread::sleep(Duration::from_secs(12));
    });
    let mut got = Vec::new();
    let mut part = [0; 4_000];
    loop {
        match client.read(&mut part) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&part[..n]),
            Err(e) => panic!("cut after {} bytes: {e}", got.len()),
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(got == sent, "{} bytes", got.len());
    drop(front);
    serving.join().unwrap();
}

#[test]
fn a_slow_reader_gets_every_byte() {
    a_slow_reader("slow", 400_000, false);
}

/// It takes longer than the kernel may offer the last bytes, and the front has
/// closed its end when they are still on their way.
#[test]
fn a_slow_reader_that_ended_its_own_direction_gets_every_byte() {
    a_slow_reader("slow-ended", 640_000, true);
}

/// The harm: a reader that stands still for a moment loses the rest of an
/// answer that has ended. Only a close of the server starts the two seconds.
#[test]
fn a_client_that_pauses_after_the_answers_end_gets_every_byte() {
    let mut front = front("pauses");
    let mut server = front.door();
    // It has no room for all of it, so the rest waits at the front's side.
    let mut client = client_from(HOME, front.port(), Some(4096));
    line_at(&mut server);
    // With none left the front would end, and the kernel then sends the rest.
    let _others = front.door();
    let sent = numbered(40_000);
    server.write_all(&sent).unwrap();
    server.shutdown(Shutdown::Write).unwrap();
    thread::sleep(Duration::from_secs(3));
    let got = rest_of(&mut client);
    assert!(got == sent, "{} bytes", got.len());
}

/// The harm: the server cannot tell a client's end from a close of the front.
#[test]
fn the_clients_own_end_is_not_passed_to_the_server() {
    let mut front = front("own-end");
    let (mut client, mut server) = front.pair();
    client.shutdown(Shutdown::Write).unwrap();
    thread::sleep(QUIET);
    assert_eq!(closed(&mut server), None);
    server.write_all(b"answer").unwrap();
    server.shutdown(Shutdown::Write).unwrap();
    assert_eq!(rest_of(&mut client), b"answer");
    // Both have ended: now the place is free.
    assert_eq!(rest_of(&mut server), b"");
}

// --- who decides that it is over -------------------------------------------

/// Write until the front takes no more, and how many bytes it took.
fn fill(server: &mut UnixStream) -> usize {
    server
        .set_write_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let (mut taken, part) = (0, [7; 16 * 1024]);
    loop {
        match server.write(&part) {
            Ok(n) => taken += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => return taken,
            Err(e) => panic!("{e}"),
        }
        assert!(taken < 64 << 20, "it takes without end");
    }
}

/// Whether the connection was reset, with no byte read.
fn is_reset(client: &TcpStream) -> bool {
    let mut fds = [PollFd::new(client, PollFlags::empty())];
    poll(&mut fds, Some(&Timespec::default())).unwrap();
    fds[0].revents().contains(PollFlags::ERR)
}

/// The harm: a client that takes nothing keeps its place for ever, because the
/// front looks for the server's end only when it can write.
#[test]
fn a_client_that_takes_nothing_is_out_two_seconds_after_the_server() {
    let mut front = front("late");
    let (client, mut server) = front.pair();
    let _others = front.door();
    fill(&mut server);
    let from = Instant::now();
    drop(server);
    until("the end", || is_reset(&client).then_some(()));
    let took = from.elapsed();
    assert!(took >= Duration::from_millis(1_900), "{took:?}");
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn what_the_server_left_is_given_within_the_two_seconds() {
    let mut front = front("left");
    let (mut client, mut server) = front.pair();
    let _others = front.door();
    let sent = numbered(200_000);
    server.write_all(&sent).unwrap();
    drop(server);
    assert!(rest_of(&mut client) == sent);
}

/// The harm: one that reads nothing fills the memory of the host.
#[test]
fn little_is_held_for_a_client_that_reads_nothing() {
    let mut front = front("held");
    let (_client, mut server) = front.pair();
    let taken = fill(&mut server);
    assert!(taken < 1 << 20, "{taken} bytes");
}

/// The harm: the place is given back, but the kernel offers the last bytes to
/// a client that takes none, for as long as it answers.
#[test]
fn the_kernel_offers_the_last_bytes_for_ten_seconds() {
    let mut front = front("last");
    let mut server = front.door();
    let client = client_from(HOME, front.port(), Some(4096));
    line_at(&mut server);
    let _others = front.door();
    // More than the client has room for, less than the front's side takes.
    server.write_all(&[7; 40_000]).unwrap();
    server.shutdown(Shutdown::Write).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    assert_eq!(rest_of(&mut server), b"");
    let (own, its) = (front.port(), client.local_addr().unwrap().port());
    let held = || {
        let ends = format!("0100007F:{own:04X} 0100007F:{its:04X} ");
        fs::read_to_string("/proc/net/tcp").unwrap().contains(&ends)
    };
    assert!(held(), "nothing was left to offer");
    let from = Instant::now();
    until("the end of the connection", || (!held()).then_some(()));
    assert!(from.elapsed() < Duration::from_secs(18));
}

// --- when the port is open -------------------------------------------------

/// A front of this process, on a port whose number is known before it opens.
fn front_here(dir: &TestDir, account: u32) -> (u16, thread::JoinHandle<Ended>) {
    let port = bind_port(SocketAddr::new(HOME, 0)).unwrap();
    let number = rustix::net::getsockname(&port).unwrap();
    let number = SocketAddr::try_from(number).unwrap().port();
    let front = Front::new(bind_socket(dir.path()).unwrap(), port, account);
    (number, thread::spawn(move || front.run()))
}

fn own_account() -> u32 {
    rustix::process::geteuid().as_raw()
}

#[test]
fn the_port_opens_with_the_first_connection_of_the_server_and_shuts_with_the_last() {
    let dir = folder("opens");
    let (port, ended) = front_here(&dir, own_account());
    thread::sleep(QUIET);
    assert!(refuses(port), "it was open with nobody behind it");
    let server = door(dir.path());
    until("the open port", || (!refuses(port)).then_some(()));
    drop(server);
    // The tries took a waiting one; none is left now.
    let ended = ended.join().unwrap();
    assert_eq!(ended.status, 1, "{}", ended.why);
    assert!(refuses(port));
}

/// The harm: a port that takes connections with nobody behind it, for as long
/// as one client takes nothing.
#[test]
fn the_port_shuts_when_the_server_is_gone_under_a_client_that_takes_nothing() {
    let mut front = front("gone");
    let (_client, mut server) = front.pair();
    let waiting = front.door();
    fill(&mut server);
    drop((server, waiting));
    let port = front.port();
    let (status, said) = front.ended();
    assert_eq!(status, 1, "{said}");
    assert!(
        said.contains("no connection of the server is left"),
        "{said}"
    );
    assert!(refuses(port));
}

/// The harm: anyone who reaches the port ends the read server, by coming and
/// leaving with as many clients as connections wait. For a moment there is
/// then no connection of the server at all, until it has made new ones.
#[test]
fn clients_that_come_and_leave_together_do_not_end_it() {
    let mut front = front("together");
    let mut waiting: Vec<UnixStream> = (0..16).map(|_| front.door()).collect();
    let port = front.port();
    for _ in 0..3 {
        let clients: Vec<TcpStream> = (0..40).map(|_| client_to(port)).collect();
        // A reset, so that nothing of them stays.
        for client in &clients {
            sockopt::set_socket_linger(client, Some(Duration::ZERO)).unwrap();
        }
        drop(clients);
        // Like the server: it makes new ones only when these are used up.
        until("a client for each that waits", || {
            let more = client_to(port);
            sockopt::set_socket_linger(&more, Some(Duration::ZERO)).unwrap();
            waiting.iter().all(told).then_some(())
        });
        for server in &mut waiting {
            rest_of(server);
        }
        // Clients of the burst can still be in the port's queue and would use
        // up the new ones. One that came after them all is turned away last.
        let mut last = client_to(port);
        until("the end of the queue", || closed(&mut last));
        waiting = (0..16).map(|_| front.door()).collect();
    }
    front.serves_by(waiting);
}

/// Whether something has come, which it leaves there.
fn told(server: &UnixStream) -> bool {
    let mut fds = [PollFd::new(server, PollFlags::IN)];
    poll(&mut fds, Some(&Timespec::default())).unwrap() == 1
}

/// The harm: a client waits in a queue that nobody answers.
#[test]
fn a_client_for_whom_nothing_waits_is_closed_at_once() {
    let mut front = front("nobody");
    let (_held, _server) = front.pair();
    let mut second = client_to(front.port());
    until("the close", || closed(&mut second));
    front.serves();
}

// --- what the container can do ---------------------------------------------

/// The harm: the front runs out of descriptors, or serves nobody.
#[test]
fn nine_hundred_connections_of_the_container_are_thirty_two() {
    let mut front = front("many");
    let (mut client, mut server) = front.pair();
    let mut held: Vec<UnixStream> = Vec::new();
    for _ in 0..18 {
        held.extend((0..50).map(|_| front.door()));
        // The one it was connected before is still served.
        client.write_all(b"ask").unwrap();
        server.read_exact(&mut [0; 3]).unwrap();
        server.write_all(b"yes").unwrap();
        client.read_exact(&mut [0; 3]).unwrap();
        until("the close of the others", || {
            held.retain_mut(|stream| closed(stream).is_none());
            (held.len() <= WAITING_MOST).then_some(())
        });
    }
    thread::sleep(QUIET);
    held.retain_mut(|stream| closed(stream).is_none());
    assert_eq!(held.len(), WAITING_MOST);
}

/// The harm: a container that connects without end keeps the front at its door,
/// and no client is served.
#[test]
fn a_container_that_connects_without_end_stops_nobody() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut front = front("endless");
    let (mut client, mut server) = front.pair();
    let door = front.dir.join(SOCKET);
    let done = AtomicBool::new(false);
    let answered = thread::scope(|s| {
        for _ in 0..12 {
            s.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let _ = UnixStream::connect(&door);
                }
            });
        }
        let within = Some(Duration::from_secs(4));
        client.set_read_timeout(within).unwrap();
        server.set_read_timeout(within).unwrap();
        let mut turn = || {
            client.write_all(b"ask")?;
            server.read_exact(&mut [0; 3])?;
            server.write_all(b"yes")?;
            client.read_exact(&mut [0; 3])
        };
        let from = Instant::now();
        let mut answered = Ok(());
        while answered.is_ok() && from.elapsed() < Duration::from_secs(1) {
            answered = turn();
        }
        done.store(true, Ordering::Relaxed);
        answered
    });
    answered.unwrap();
}

/// The harm: a container ends its answer, reads nothing and waits. A client
/// that has sent and gone then keeps the front busy for as long as it likes,
/// on the host and past the container's own bound of processors.
#[test]
fn a_client_that_is_gone_after_the_answer_keeps_nothing_busy() {
    let mut front = front("busy");
    let mut held = Vec::new();
    for size in [250_000, 300_000] {
        let server = front.door();
        let mut client = client_to(front.port());
        client.write_all(&vec![b'x'; size]).unwrap();
        server.shutdown(Shutdown::Write).unwrap();
        until("the end of the answer", || closed(&mut client));
        drop(client);
        held.push(server);
    }
    thread::sleep(QUIET);
    let before = processor_time(front.pid());
    thread::sleep(Duration::from_secs(1));
    let used = processor_time(front.pid()) - before;
    assert!(used < Duration::from_millis(300), "{used:?} of a second");
}

/// The harm: a client that sent more than its question, ended its direction and
/// still reads loses the end of an answer that the server sent whole.
#[test]
fn a_client_that_sent_much_and_ended_its_direction_gets_every_byte() {
    for size in [300, 250_000, 300_000] {
        let mut front = front("much");
        let mut server = front.door();
        let mut client = client_from(HOME, front.port(), Some(4096));
        line_at(&mut server);
        client.write_all(&vec![b'x'; size]).unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        thread::sleep(QUIET);
        let sent = numbered(40_000);
        let mut got = Vec::new();
        thread::scope(|s| {
            // As the read server: the answer, its end, and only then the rest.
            s.spawn(|| {
                server.read_exact(&mut [0; 300]).unwrap();
                server.write_all(&sent).unwrap();
                server.shutdown(Shutdown::Write).unwrap();
                thread::sleep(Duration::from_millis(50));
                let _ = io::copy(&mut server, &mut io::sink());
            });
            thread::sleep(QUIET);
            client.read_to_end(&mut got).unwrap();
        });
        assert!(got == sent, "{size}: {} of {} bytes", got.len(), sent.len());
    }
}

/// The harm: bytes of the container that no client asked for stand before the
/// answer of the next one.
#[test]
fn a_waiting_connection_that_speaks_is_closed() {
    let mut front = front("speaks");
    let mut speaks = front.door();
    front.port();
    speaks.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
    until("the close", || closed(&mut speaks));
    front.serves();
}

/// The harm: the container connects anew what it was given, and reaches the
/// host's own ports.
#[test]
fn the_container_is_given_no_descriptor_and_can_connect_nothing_anew() {
    let mut front = front("given");
    let server = front.door();
    let mut client = client_to(front.port());
    client.write_all(b"ask").unwrap();
    let mut seen = 0;
    while seen < LINE + 3 {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(8))];
        let mut given = RecvAncillaryBuffer::new(&mut space);
        let mut bytes = [0; 256];
        let got = recvmsg(
            &server,
            &mut [IoSliceMut::new(&mut bytes)],
            &mut given,
            RecvFlags::empty(),
        )
        .unwrap();
        assert!(got.bytes > 0);
        seen += got.bytes;
        assert_eq!(given.drain().count(), 0, "a descriptor came");
    }
    let host = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    host.set_nonblocking(true).unwrap();
    let _ = rustix::net::connect_unspec(&server);
    assert!(rustix::net::connect(&server, &host.local_addr().unwrap()).is_err());
    thread::sleep(QUIET);
    assert_eq!(host.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}

/// The harm: the container fills the front with descriptors.
#[test]
fn a_descriptor_that_the_container_sends_is_not_kept() {
    let mut front = front("sent");
    let (mut client, server) = front.pair();
    let (mut end, held) = io::pipe().unwrap();
    let fds = [held.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut given = SendAncillaryBuffer::new(&mut space);
    assert!(given.push(SendAncillaryMessage::ScmRights(&fds)));
    sendmsg(
        &server,
        &[IoSlice::new(b"yes")],
        &mut given,
        SendFlags::empty(),
    )
    .unwrap();
    client.read_exact(&mut [0; 3]).unwrap();
    drop(held);
    // The last holder of the pipe's other end is gone.
    until("the end of the pipe", || closed(&mut end));
}

/// The harm: whoever is in the container copies the listening port out of the
/// front. This process is the front's parent, which Yama lets trace it.
#[test]
fn no_descriptor_can_be_copied_out_of_the_front() {
    if own_account() == 0 {
        eprintln!("SKIPPED: root may trace every process");
        return;
    }
    let mut front = front("copied");
    let _pair = front.pair();
    let handle = pidfd_open(front.pid(), PidfdFlags::empty()).unwrap();
    let copied: Vec<OwnedFd> = (0..64)
        .filter_map(|fd| pidfd_getfd(&handle, fd, PidfdGetfdFlags::empty()).ok())
        .collect();
    assert_eq!(copied.len(), 0);
}

/// The harm: another account takes the readers' connections, or opens the port
/// with no server behind it.
#[test]
fn a_connection_of_another_account_is_closed() {
    let dir = folder("account");
    let (port, _runs_on) = front_here(&dir, own_account() + 1);
    let mut server = door(dir.path());
    until("the close", || closed(&mut server));
    thread::sleep(QUIET);
    assert!(refuses(port), "the port opened for it");
}

// --- places ----------------------------------------------------------------

/// The harm: one address shuts out the others. All places are taken, most of
/// them by one address, and the oldest of all is another's.
#[test]
fn a_full_front_closes_the_oldest_of_the_address_with_the_most() {
    let mut front = front("places");
    let mut first = front.door();
    let port = front.port();
    let greedy: IpAddr = "127.0.0.66".parse().unwrap();
    let mut servers = Vec::new();
    let mut open = |from: IpAddr, server: UnixStream| {
        let client = client_from(from, port, None);
        let mut server = server;
        line_at(&mut server);
        servers.push(server);
        client
    };
    let mut clients = Vec::new();
    for at in 0..FRONT_PLACES {
        let from = if (1..100).contains(&at) { greedy } else { HOME };
        let server = std::mem::replace(&mut first, front.door());
        clients.push(open(from, server));
    }
    let gone = |clients: &mut Vec<TcpStream>| -> Vec<usize> {
        (0..clients.len())
            .filter(|at| closed(&mut clients[*at]).is_some())
            .collect()
    };
    assert!(gone(&mut clients).is_empty());
    let new: IpAddr = "127.0.0.77".parse().unwrap();
    let server = std::mem::replace(&mut first, front.door());
    clients.push(open(new, server));
    until("the room", || closed(&mut clients[1]));
    clients.remove(1);
    assert!(gone(&mut clients).is_empty());

    // One that the server has closed goes before all others.
    drop(servers.remove(0));
    until("the end of the answer", || closed(&mut clients[0]));
    let ended = clients.remove(0);
    let _others = front.door();
    clients.push(client_from(new, port, None));
    line_at(&mut first);
    until("the room", || is_reset(&ended).then_some(()));
    assert!(gone(&mut clients).is_empty());
}

/// The harm: with no descriptor left the loop turns without a pause and takes
/// a whole processor, or the front ends.
#[test]
fn with_no_descriptor_left_it_rests_and_goes_on() {
    let mut command = Command::new("sh");
    command.args(["-c", "ulimit -n 24; exec \"$0\" \"$@\"", BIN]);
    let mut front = front_in(folder("few"), &mut command);
    // Two for each client, one for each that waits, and five of its own.
    let waiting: Vec<UnixStream> = (0..16).map(|_| front.door()).collect();
    let port = front.port();
    let clients: Vec<TcpStream> = (0..8).map(|_| client_to(port)).collect();
    thread::sleep(QUIET);
    let before = processor_time(front.pid());
    thread::sleep(Duration::from_secs(3));
    let used = processor_time(front.pid()) - before;
    assert!(used < Duration::from_millis(600), "{used:?} in 3 s");
    drop((clients, waiting));
    let waiting = (0..10).map(|_| front.door()).collect();
    front.serves_by(waiting);
}

/// The processor time a process has had, in the hundredths that the kernel
/// tells.
fn processor_time(pid: Pid) -> Duration {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let after = stat.rsplit(')').next().unwrap();
    let ticks: u64 = after
        .split_whitespace()
        .skip(11)
        .take(2)
        .map(|n| n.parse::<u64>().unwrap())
        .sum();
    Duration::from_millis(ticks * 10)
}

// --- start and end ---------------------------------------------------------

/// Ended with the value, by its own id.
struct Orphan(Pid);

impl Drop for Orphan {
    fn drop(&mut self) {
        let _ = rustix::process::kill_process(self.0, Signal::KILL);
    }
}

/// The harm: a port that takes connections and that nobody watches.
#[test]
fn it_ends_when_its_parent_is_killed() {
    let dir = folder("parent");
    let told = dir.path().with_extension("pid");
    let mut parent = Command::new("sh")
        .args([
            "-c",
            "\"$0\" front --listen 127.0.0.1:0 --folder \"$1\" --parent $$ & echo $! >\"$2.new\"; mv \"$2.new\" \"$2\"; wait",
            BIN,
        ])
        .arg(dir.path())
        .arg(&told)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = until("its id", || fs::read_to_string(&told).ok());
    let _ = fs::remove_file(&told);
    let front = Orphan(Pid::from_raw(pid.trim().parse().unwrap()).unwrap());
    until("the socket", || dir.join(SOCKET).exists().then_some(()));
    let mut server = door(dir.path());
    let ends = pidfd_open(front.0, PidfdFlags::empty()).unwrap();
    parent.kill().unwrap();
    parent.wait().unwrap();
    until("its end", || {
        let mut fds = [PollFd::new(&ends, PollFlags::IN)];
        poll(&mut fds, Some(&Timespec::default())).unwrap();
        (!fds[0].revents().is_empty()).then_some(())
    });
    // One that the front had not taken yet is reset, and that is an end too.
    let mut rest = Vec::new();
    if let Err(e) = server.read_to_end(&mut rest) {
        assert_eq!(e.kind(), ErrorKind::ConnectionReset);
    }
    assert_eq!(rest, b"");
}

/// The exit status of a front that does not start, and what it says.
fn refused(args: &[&str]) -> (i32, String) {
    let mut child = Command::new(BIN)
        .arg("front")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let from = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if from.elapsed() > COMES {
            child.kill().unwrap();
        }
        thread::sleep(Duration::from_millis(5));
    }
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    (out.status.code().unwrap_or(-1), said)
}

fn refused_in(folder: &Path, listen: &str, parent: u32) -> (i32, String) {
    let folder = folder.to_str().unwrap();
    let parent = parent.to_string();
    refused(&["--listen", listen, "--folder", folder, "--parent", &parent])
}

#[test]
fn it_does_not_start_for_a_parent_that_is_gone() {
    let dir = folder("wrong-parent");
    let (status, said) = refused_in(dir.path(), "127.0.0.1:0", 1);
    assert_eq!(status, 1, "{said}");
    assert!(said.contains("is gone"), "{said}");
    assert!(!dir.join(SOCKET).exists());
}

#[test]
fn a_folder_that_others_can_enter_or_that_holds_something_is_78() {
    let own = std::process::id();
    let refuses = |folder: &Path, why: &str| {
        let (status, said) = refused_in(folder, "127.0.0.1:0", own);
        assert_eq!(status, 78, "{said}");
        assert!(said.contains(why), "{said}");
    };
    let dir = folder("folders");
    for mode in [0o755, 0o710, 0o1700, 0o500] {
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
        refuses(dir.path(), "its mode must be 0700");
    }
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let at: PathBuf = dir.join("in");
    refuses(&at, "in: ");
    fs::write(&at, "").unwrap();
    refuses(&at, "it is not a folder");
    refuses(dir.path(), "it must be empty and holds in");
    fs::remove_file(&at).unwrap();
    let real = folder("folders-real");
    symlink(real.path(), &at).unwrap();
    refuses(&at, "it is not a folder");
    if own_account() != 0 {
        refuses(Path::new("/"), "it belongs to another account");
    }
}

#[test]
fn a_port_that_is_taken_is_78_before_a_socket_is_there() {
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let dir = folder("taken");
    let (status, said) = refused_in(dir.path(), &format!("127.0.0.1:{port}"), std::process::id());
    assert_eq!(status, 78, "{said}");
    assert!(
        said.contains(&format!("could not take port {port}")),
        "{said}"
    );
    assert!(!dir.join(SOCKET).exists());
}

#[test]
fn other_words_are_78_with_the_usage() {
    let whole = ["--listen", "127.0.0.1:0", "--folder", "/", "--parent", "1"];
    let mut bad: Vec<Vec<&str>> = vec![
        vec![],
        whole[..5].to_vec(),
        whole[..4].to_vec(),
        whole[2..].to_vec(),
        [&whole[..], &["--more", "x"]].concat(),
    ];
    for (at, value) in [(1, "localhost:1"), (1, "127.0.0.1"), (5, "0"), (5, "x")] {
        let mut words = whole.to_vec();
        words[at] = value;
        bad.push(words);
    }
    for words in bad {
        let (status, said) = refused(&words);
        assert_eq!(status, 78, "{words:?}: {said}");
        assert!(
            said.contains("usage: tehas-read front"),
            "{words:?}: {said}"
        );
    }
}
