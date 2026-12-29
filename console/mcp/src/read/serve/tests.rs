use super::*;
use crate::read::world::{get, World};
use reader::{config, rest, send, status, tls, Tls};
use rustls::crypto::{aws_lc_rs, SupportedKxGroup};
use rustls::NamedGroup;
use std::net::IpAddr;
use std::os::unix::net::UnixListener;
use std::thread::JoinHandle;
use tehas_core::read_folder::ReadFile;
use tehas_core::read_front::SERVER_PLACES;
use tehas_core::read_keys::Right;

#[path = "../../../tests/reader.rs"]
mod reader;

/// Longer than any test needs. It ends one that hangs.
const LONG: Duration = Duration::from_secs(60);

/// The part on the host, whose clients a test makes, and the server behind it.
struct Door {
    world: World,
    listener: UnixListener,
    server: Arc<Server>,
    shown: Vec<u8>,
    runs: JoinHandle<()>,
}

impl Door {
    fn open(name: &str, to_a_key: Duration, to_send: Duration) -> Door {
        let world = World::new(name);
        let (file, shown) = reader::certificate();
        put(&world, &file);
        let at = world.root.join("front.sock");
        let listener = UnixListener::bind(&at).unwrap();
        let factory = Factory {
            dirs: crate::tools::Dirs {
                live: world.factory.dirs.live.clone(),
                sessions: world.factory.dirs.sessions.clone(),
                logs: world.factory.dirs.logs.clone(),
                links: crate::tools::no_links,
            },
            keys: world.factory.keys.clone(),
        };
        let certificate = Certificate::open(world.factory.keys.clone()).unwrap();
        let server = Arc::new(Server {
            to_a_key,
            to_send,
            ..Server::new(factory, certificate)
        });
        let running = Arc::clone(&server);
        let runs = std::thread::spawn(move || running.run(&at));
        Door {
            world,
            listener,
            server,
            shown,
            runs,
        }
    }

    /// The next connection of the server. One that does not come fails the
    /// test, which would wait without end.
    fn next(&self) -> UnixStream {
        let mut fds = [PollFd::new(&self.listener, PollFlags::IN)];
        let wait = Timespec::try_from(LONG).unwrap();
        let ready = poll(&mut fds, Some(&wait)).unwrap();
        assert_eq!(ready, 1, "no connection of the server waits");
        self.listener.accept().unwrap().0
    }

    /// A client from `address`, with nothing sent yet.
    fn client(&self, address: &str) -> UnixStream {
        let mut stream = self.next();
        let address: IpAddr = address.parse().unwrap();
        stream.write_all(&Caller::new(address).line()).unwrap();
        stream.set_read_timeout(Some(LONG)).unwrap();
        stream.set_write_timeout(Some(LONG)).unwrap();
        stream
    }

    fn tls(&self, address: &str) -> Tls {
        tls(
            self.client(address),
            config(&self.shown, None),
            "tehas-read",
        )
    }

    /// The whole answer to `head`.
    fn ask(&self, address: &str, head: &str) -> String {
        let mut tls = self.tls(address);
        send(&mut tls, head).unwrap();
        rest(&mut tls).unwrap()
    }

    /// Waits until the server has `places` connections with a place.
    fn wait_until(&self, places: usize) {
        let since = Instant::now();
        while self.server.table().open.len() != places {
            assert!(since.elapsed() < LONG);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The server ends when its socket is gone.
    fn shut(self) {
        std::fs::remove_file(self.world.root.join("front.sock")).unwrap();
        drop(self.listener);
        self.runs.join().unwrap();
    }
}

fn put(world: &World, file: &str) {
    let locked = world.factory.keys.lock(LONG).unwrap();
    locked.write(ReadFile::Current, file.as_bytes()).unwrap();
}

/// Whether the server has closed the connection whole, and not its own
/// direction alone.
fn is_closed(stream: &UnixStream) -> bool {
    let mut fds = [PollFd::new(stream, PollFlags::empty())];
    poll(&mut fds, Some(&Timespec::default())).unwrap();
    fds[0].revents().contains(PollFlags::HUP)
}

fn wait_until_closed(stream: &UnixStream) {
    let since = Instant::now();
    while !is_closed(stream) {
        assert!(since.elapsed() < LONG);
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_request_over_tls_is_answered_whole_and_a_removed_key_at_the_next_one() {
    let door = Door::open("whole", TO_A_KEY, IO_TIMEOUT);
    let key = door.world.key(1, &[Right::Status]);
    let mut tls = door.tls("192.0.2.1");
    send(&mut tls, &get("/v1/endings", &key)).unwrap();
    // It ends with TLS's own end, without which this is an error.
    let answer = rest(&mut tls).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    let (_, body) = answer.split_once("\r\n\r\n").unwrap();
    assert!(serde_json::from_str::<serde_json::Value>(body).unwrap()["endings"].is_array());
    assert_eq!(tls.conn.tls13_tickets_received(), 0);
    drop(tls);
    door.world.remove(1);
    let answer = door.ask("192.0.2.1", &get("/v1/endings", &key));
    assert_eq!(status(&answer), "401");
    door.wait_until(0);
    door.shut();
}

#[test]
fn the_name_that_a_client_asks_for_is_not_looked_at() {
    let door = Door::open("names", TO_A_KEY, IO_TIMEOUT);
    let key = door.world.key(1, &[Right::Status]);
    // An address in place of a name sends none.
    for name in [
        "tehas-read",
        "192.0.2.9",
        "factory-7.example.com",
        "a_b",
        "x",
    ] {
        for alpn in [vec![], vec![b"http/1.1".to_vec()]] {
            let mut config = config(&door.shown, None);
            config.alpn_protocols = alpn;
            let mut tls = tls(door.client("192.0.2.1"), config, name);
            send(&mut tls, &get("/v1/status", &key)).unwrap();
            assert_eq!(status(&rest(&mut tls).unwrap()), "200", "{name}");
        }
    }
    door.shut();
}

#[test]
fn keys_are_exchanged_in_the_three_named_ways_alone() {
    let door = Door::open("groups", TO_A_KEY, IO_TIMEOUT);
    use aws_lc_rs::kx_group::{MLKEM768, SECP256R1, SECP384R1, X25519, X25519MLKEM768};
    let meet = |groups: Vec<&'static dyn SupportedKxGroup>| {
        let config = config(&door.shown, Some(groups));
        let mut tls = tls(door.client("192.0.2.1"), config, "tehas-read");
        send(&mut tls, "GET / HTTP/1.1\r\nHost: a").ok()?;
        assert_eq!(status(&rest(&mut tls).ok()?), "401");
        Some(tls.conn.negotiated_key_exchange_group()?.name())
    };
    assert_eq!(meet(vec![X25519]), Some(NamedGroup::X25519));
    assert_eq!(meet(vec![SECP256R1]), Some(NamedGroup::secp256r1));
    // It sends a share for each of the first two, and the server takes the one
    // that stands first in its own list.
    let all = vec![X25519MLKEM768, X25519, SECP256R1, SECP384R1];
    assert_eq!(meet(all), Some(NamedGroup::X25519MLKEM768));
    assert_eq!(meet(vec![SECP384R1]), None);
    assert_eq!(meet(vec![MLKEM768]), None);
    door.shut();
}

/// A hello of TLS 1.2, with what any server of it takes.
fn hello_of_1_2(name: &[u8]) -> Vec<u8> {
    let mut named = vec![0, 0, 0, name.len() as u8 + 5, 0, name.len() as u8 + 3, 0];
    named.extend([0, name.len() as u8]);
    named.extend(name);
    let more: [&[u8]; 3] = [
        &named,
        // P-256, and ECDSA with SHA-256.
        &[0, 10, 0, 4, 0, 2, 0, 23],
        &[0, 13, 0, 4, 0, 2, 4, 3],
    ];
    let more = more.concat();
    let mut hello = vec![3, 3];
    hello.extend([7; 32]);
    hello.extend([0, 0, 2, 0xc0, 0x2b, 1, 0, 0, more.len() as u8]);
    hello.extend(more);
    let mut out = vec![
        22,
        3,
        1,
        0,
        hello.len() as u8 + 4,
        1,
        0,
        0,
        hello.len() as u8,
    ];
    out.extend(hello);
    out
}

// Harm: a key goes over the network in the clear, or under an old TLS.
#[test]
fn plain_http_and_tls_1_2_get_an_alert_and_no_http() {
    let door = Door::open("plain", TO_A_KEY, IO_TIMEOUT);
    let key = door.world.key(1, &[Right::Status]);
    let answer = |sent: &[u8]| {
        let mut stream = door.client("192.0.2.1");
        stream.write_all(sent).unwrap();
        let mut got = Vec::new();
        // It may close before it has read all.
        let _ = stream.read_to_end(&mut got);
        got
    };
    let alert = |got: &[u8]| (got.len() == 7 && got[0] == 21).then(|| got[6]);
    let plain = get("/v1/status", &key) + "\r\n\r\n";
    let got = answer(plain.as_bytes());
    assert!(got.is_empty() || alert(&got).is_some(), "{got:?}");
    // 70: the version. 47: a name that is none in DNS, which the library
    // refuses before it looks at the version.
    assert_eq!(alert(&answer(&hello_of_1_2(b"tehas-read"))), Some(70));
    assert_eq!(alert(&answer(&hello_of_1_2(b"no name"))), Some(47));
    door.shut();
}

// Harm: a client that sends a little at a time holds its place for ever.
#[test]
fn a_connection_without_a_good_key_is_closed_when_its_time_is_over() {
    // A good key would give it ten minutes more.
    let door = Door::open("time", Duration::from_millis(400), LONG * 10);
    let key = door.world.key(1, &[Right::Status]);
    let mut silent = door.client("192.0.2.1");
    let mut tls = door.tls("192.0.2.1");
    let head = get("/v1/status", &key) + "\r\n\r\n";
    let mut sent = 0;
    for byte in head.as_bytes() {
        if tls.write_all(&[*byte]).and_then(|()| tls.flush()).is_err() {
            break;
        }
        sent += 1;
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(sent < head.len(), "all of it was taken");
    assert!(rest(&mut tls).is_err(), "it was answered");
    assert_eq!(silent.read(&mut [0; 9]).unwrap(), 0);
    // One that has its refusal and does not end has no more time either.
    let mut refused = door.tls("192.0.2.1");
    if send(&mut refused, "GET / HTTP/1.1\r\nHost: a").is_ok() {
        wait_until_closed(&refused.sock);
    }
    door.wait_until(0);
    door.shut();
}

#[test]
fn a_head_of_over_8_kib_is_refused_and_one_of_8_kib_is_read() {
    let door = Door::open("head", TO_A_KEY, IO_TIMEOUT);
    let key = door.world.key(1, &[Right::Status]);
    let head = get("/v1/status", &key) + "\r\nX: ";
    let most = head.clone() + &"x".repeat(MAX_HEAD - head.len());
    assert_eq!(status(&door.ask("192.0.2.1", &most)), "200");
    assert_eq!(status(&door.ask("192.0.2.1", &(most.clone() + "x"))), "431");
    // The blank line in two pieces is no longer than in one.
    let mut tls = door.tls("192.0.2.1");
    tls.write_all((most + "\r").as_bytes()).unwrap();
    tls.flush().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    tls.write_all(b"\n\r\n").and_then(|()| tls.flush()).unwrap();
    assert_eq!(status(&rest(&mut tls).unwrap()), "200");
    door.shut();
}

/// 500 events of 1000 characters.
fn much(world: &World) {
    let line = format!("2026-10-20T08:40:12Z start #7 {}\n", "x".repeat(970));
    let log = world.factory.dirs.logs.join("dispatch.log");
    std::fs::write(log, line.repeat(500)).unwrap();
}

// Harm: a slow reader gets half an answer. The part on the host drops what is
// left 2 s after the server has closed the connection whole.
#[test]
fn the_server_does_not_close_before_a_slow_reader_has_it_all() {
    let door = Door::open("slow", TO_A_KEY, LONG);
    let key = door.world.key(1, &[Right::Events]);
    much(&door.world);
    for ends_first in [false, true] {
        let mut tls = door.tls("192.0.2.1");
        send(&mut tls, &get("/v1/events?limit=500", &key)).unwrap();
        if ends_first {
            tls.sock.shutdown(Shutdown::Write).unwrap();
        }
        let (mut got, mut chunk) = (Vec::new(), [0; 16 << 10]);
        loop {
            let read = tls.read(&mut chunk).unwrap();
            if read == 0 {
                break;
            }
            got.extend_from_slice(&chunk[..read]);
            std::thread::sleep(Duration::from_millis(5));
            // One that has ended its own direction is closed at both ends.
            assert!(
                ends_first || !is_closed(&tls.sock),
                "closed at {}",
                got.len()
            );
        }
        let got = String::from_utf8(got).unwrap();
        let (head, body) = got.split_once("\r\n\r\n").unwrap();
        assert!(body.len() > 256 << 10, "{}", body.len());
        assert!(head.contains(&format!("\r\nContent-Length: {}\r\n", body.len())));
    }
    door.shut();
}

// Harm: one that reads nothing holds a reader's place for ever.
#[test]
fn a_reader_that_takes_nothing_is_closed_when_its_time_is_over() {
    let door = Door::open("nothing", TO_A_KEY, Duration::from_millis(100));
    let key = door.world.key(1, &[Right::Events]);
    // One answer that the kernel takes whole, and one that it does not.
    let mut small = door.tls("192.0.2.1");
    send(&mut small, &get("/v1/events?limit=1", &key)).unwrap();
    wait_until_closed(&small.sock);
    much(&door.world);
    let mut large = door.tls("192.0.2.1");
    send(&mut large, &get("/v1/events?limit=500", &key)).unwrap();
    wait_until_closed(&large.sock);
    assert!(rest(&mut large).is_err(), "it was sent whole");
    door.wait_until(0);
    door.shut();
}

// Harm: idle connections keep the factory's owner out.
#[test]
fn a_full_pool_makes_room_and_the_server_keeps_16_waiting() {
    let door = Door::open("room", LONG, LONG);
    let key = door.world.key(1, &[Right::Status]);
    let mut idle: Vec<UnixStream> = (1..=32)
        .map(|n| door.client(&format!("192.0.2.{n}")))
        .collect();
    let answer = door.ask("192.0.2.99", &get("/v1/status", &key));
    assert_eq!(status(&answer), "200");
    wait_until_closed(&idle[0]);
    door.wait_until(31);
    // The oldest of the address that has the most, the new one counted.
    let two = [door.client("192.0.2.40"), door.client("192.0.2.40")];
    wait_until_closed(&two[0]);
    assert!(!is_closed(&idle[1]));
    let new = door.client("192.0.2.41");
    wait_until_closed(&idle[1]);
    // The address that a good key came from has places of its own.
    let known: Vec<UnixStream> = (0..17).map(|_| door.client("192.0.2.99")).collect();
    wait_until_closed(&known[0]);
    let open = known[1..].iter().chain(&idle[2..]).chain([&two[1], &new]);
    assert!(open.clone().all(|s| !is_closed(s)));
    assert_eq!(open.count(), 48);
    idle.clear();
    // Those that wait are taken first and do not count.
    let waiting: Vec<UnixStream> = (0..SPARES).map(|_| door.next()).collect();
    door.listener.set_nonblocking(true).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(door.listener.accept().is_err(), "more than {SPARES} wait");
    assert!(waiting.iter().all(|s| !is_closed(s)));
    door.listener.set_nonblocking(false).unwrap();
    drop(waiting);
    door.shut();
}

// Harm: one machine takes the place of every stranger, as it has more IPv6
// addresses than there are places.
#[test]
fn the_addresses_of_one_ipv6_network_push_out_each_other_alone() {
    let door = Door::open("net64", LONG, LONG);
    let other = door.client("2001:db8:9::1");
    let many: Vec<UnixStream> = (1..=60)
        .map(|n| door.client(&format!("2001:db8:0:1::{n:x}")))
        .collect();
    // With the other one 32 are left.
    wait_until_closed(&many[28]);
    door.wait_until(32);
    assert!(!is_closed(&other), "another network was pushed out");
    drop((many, other));
    door.shut();
}

// Harm: a key that has ended is good for as long as a connection was open
// before.
#[test]
fn a_key_that_ends_while_its_request_is_on_its_way_is_refused() {
    let door = Door::open("ends", LONG, LONG);
    let key = door.world.key_until(1, &[Right::Status], now() + 1);
    let head = get("/v1/endings", &key);
    let mut tls = door.tls("192.0.2.1");
    tls.write_all(&head.as_bytes()[..4]).unwrap();
    tls.flush().unwrap();
    std::thread::sleep(Duration::from_millis(2200));
    send(&mut tls, &head[4..]).unwrap();
    assert_eq!(status(&rest(&mut tls).unwrap()), "401");
    door.shut();
}

#[test]
fn a_ninth_of_one_key_is_too_many_and_a_33rd_reader_finds_it_busy() {
    let door = Door::open("many", LONG, LONG);
    // One that has its answer and does not end keeps its place.
    let hold = |n: u8| {
        let key = door.world.key(n, &[Right::Status]);
        let held: Vec<Tls> = (0..8)
            .map(|_| {
                let mut tls = door.tls("192.0.2.1");
                send(&mut tls, &get("/v1/endings", &key)).unwrap();
                assert_eq!(status(&rest(&mut tls).unwrap()), "200");
                tls
            })
            .collect();
        (key, held)
    };
    let (first, mut held) = hold(1);
    let answer = door.ask("192.0.2.1", &get("/v1/x", &first));
    assert_eq!(status(&answer), "429");
    assert!(answer.contains("\r\nRetry-After: 5\r\n"));
    let more: Vec<_> = (2..=4).map(hold).collect();
    let fifth = door.world.key(5, &[Right::Status]);
    let answer = door.ask("192.0.2.1", &get("/v1/endings", &fifth));
    assert_eq!(status(&answer), "503");
    assert!(answer.contains("\r\nRetry-After: 5\r\n") && answer.contains(":busy\""));
    // One ends, and its place is free.
    drop(held.pop());
    let since = Instant::now();
    while status(&door.ask("192.0.2.1", &get("/v1/endings", &fifth))) != "200" {
        assert!(since.elapsed() < LONG);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(door.server.table().open.len() < SERVER_PLACES);
    drop((held, more));
    door.shut();
}

#[test]
fn a_switch_is_shown_at_once_and_a_broken_file_is_not_used() {
    let door = Door::open("switch", TO_A_KEY, IO_TIMEOUT);
    let shows = |shown: &[u8]| {
        let mut tls = tls(door.client("192.0.2.1"), config(shown, None), "tehas-read");
        send(&mut tls, "GET / HTTP/1.1\r\nHost: a").is_ok() && rest(&mut tls).is_ok()
    };
    assert!(shows(&door.shown));
    let (file, next) = reader::certificate();
    put(&door.world, &file);
    assert!(shows(&next) && !shows(&door.shown));
    let (other, _) = reader::certificate();
    let split = |file: &str| file.find("-----BEGIN CERT").unwrap();
    let mixed = file[..split(&file)].to_string() + &other[split(&other)..];
    let two = file.clone() + &other[split(&other)..];
    let broken = [
        "",
        "x",
        &file[..split(&file)],
        &file[split(&file)..],
        &mixed,
        &two,
    ];
    for broken in broken {
        put(&door.world, broken);
        assert!(shows(&next), "{} bytes", broken.len());
        assert!(Certificate::open(door.world.factory.keys.clone()).is_none());
    }
    std::fs::remove_file(door.world.factory.keys.path(ReadFile::Current)).unwrap();
    assert!(shows(&next));
    assert!(Certificate::open(door.world.factory.keys.clone()).is_none());
    door.shut();
}

// Harm: the unit is killed hard, and a container that nobody watches runs on.
#[test]
fn the_server_ends_when_its_socket_is_gone_and_not_when_it_comes_back() {
    let door = Door::open("gone", TO_A_KEY, IO_TIMEOUT);
    let key = door.world.key(1, &[Right::Status]);
    let at = door.world.root.join("front.sock");
    std::fs::remove_file(&at).unwrap();
    let Door {
        listener,
        runs,
        world,
        server,
        shown,
    } = door;
    drop(listener);
    std::thread::sleep(GONE_AFTER / 6);
    let listener = UnixListener::bind(&at).unwrap();
    std::thread::sleep(GONE_AFTER);
    let door = Door {
        listener,
        runs,
        world,
        server,
        shown,
    };
    assert_eq!(
        status(&door.ask("192.0.2.1", &get("/v1/endings", &key))),
        "200"
    );
    let since = Instant::now();
    door.shut();
    assert!(since.elapsed() >= GONE_AFTER);
}
