// The program of the read interface, tehas-read serve, behind a part on the
// host that a test stands in for (src/read/serve/tests.rs has the server's
// own tests).

use crate::common::SESSIONS_SHAPE;
use crate::reader::{certificate, config, rest, send, status, tls};
use crate::serve::{post_raw, Server};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::{CertifiedKey, SingleCertAndKey};
use rustls::{ServerConnection, StreamOwned};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tehas_core::home::Home;
use tehas_core::mask::sums_line_of;
use tehas_core::read_access::{line_of, Kept, Told};
use tehas_core::read_folder::{Before, ReadFile, ReadFolder};
use tehas_core::read_front::Caller;
use tehas_core::read_keys::{self, Right};
use tehas_core::testdir::TestDir;
use tehas_core::time::{iso, now};

const LONG: Duration = Duration::from_secs(60);
/// A host's own words: one the mask knows by its sum, one by its name.
const VALUE: &str = "Hq7vNc3Xs9Jd2Wr5TbLp";
const NAME: &str = "models.lan";

/// A home with a certificate and no key.
struct Host {
    root: TestDir,
    home: Home,
    read: ReadFolder,
    shown: Vec<u8>,
}

impl Host {
    fn new() -> Host {
        // It has a socket.
        let root = TestDir::short();
        let home = Home::new(root.path());
        for dir in [home.live_dir(), root.join("mcp"), root.join("logs")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let read = ReadFolder::of(&home);
        let (file, shown) = certificate();
        let host = Host {
            root,
            home,
            read,
            shown,
        };
        host.put(ReadFile::Current, &file);
        host
    }

    fn put(&self, file: ReadFile, text: &str) {
        let locked = self.read.lock(LONG).unwrap();
        let done = match file {
            ReadFile::Keys => locked.replace_keys(text.as_bytes(), &Before::Any),
            _ => locked.write(file, text.as_bytes()),
        };
        done.unwrap();
    }

    fn key(&self) -> String {
        let [key] = self.keys([7]);
        key
    }

    /// The one list of keys, each with an id of its number.
    fn keys<const N: usize>(&self, numbers: [u8; N]) -> [String; N] {
        let life = (0, now() + 86_400);
        let mut store = read_keys::Store::default();
        let keys = numbers.map(|n| {
            let made = read_keys::make([n; 4], [n + 2; 32], "reader", &Right::ALL, life);
            let (item, key) = made.unwrap();
            store.items.push(item);
            key
        });
        read_keys::save(&self.read.lock(LONG).unwrap(), &mut store).unwrap();
        keys
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tehas-read"));
        command
            .env("HOME", self.root.path())
            .env("TEHAS_HOME", self.root.path())
            .env("TEHAS_MCP_MASK", sums_line_of(&[VALUE.into()], &[3; 16]))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn start(&self) -> Program {
        let socket = self.root.join("front.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let mut command = self.command();
        command.arg("serve").arg("--home").arg(self.root.path());
        command.arg("--front").arg(&socket);
        let mut child = command.args(["--private", NAME]).spawn().unwrap();
        let (says, hears) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
        Program {
            child,
            says: std::thread::spawn(|| keeps_all(says, hears)),
            listener,
            socket,
            shown: self.shown.clone(),
        }
    }
}

/// The part on the host that writes down who read which log: it says of each
/// that it is done. All that the program said.
fn keeps_all(says: ChildStdout, mut hears: ChildStdin) -> Vec<u8> {
    let mut all = Vec::new();
    for line in BufReader::new(says).split(b'\n') {
        let line = line.unwrap();
        if let Ok(Told::Read { n, .. }) = serde_json::from_slice(&line) {
            hears.write_all(&line_of(&Kept { n, kept: true })).unwrap();
        }
        all.extend(line);
        all.push(b'\n');
    }
    all
}

struct Program {
    child: Child,
    says: JoinHandle<Vec<u8>>,
    listener: UnixListener,
    socket: PathBuf,
    shown: Vec<u8>,
}

impl Program {
    fn client(&self) -> UnixStream {
        let (mut stream, _) = self.listener.accept().unwrap();
        let from = Caller::new("192.0.2.7".parse().unwrap());
        stream.write_all(&from.line()).unwrap();
        stream.set_read_timeout(Some(LONG)).unwrap();
        stream
    }

    /// The whole answer to `head`, over TLS.
    fn ask(&self, head: &str) -> String {
        let mut tls = tls(self.client(), config(&self.shown, None), "tehas-read");
        send(&mut tls, head).unwrap();
        rest(&mut tls).unwrap()
    }

    /// Takes the socket away, which ends the program, and gives all that it
    /// said.
    fn end(self) -> Output {
        drop(self.listener);
        std::fs::remove_file(self.socket).unwrap();
        let mut out = self.child.wait_with_output().unwrap();
        out.stdout = self.says.join().unwrap();
        out
    }
}

fn get(address: &str, key: &str) -> String {
    format!("GET {address} HTTP/1.1\r\nHost: tehas-read\r\nAuthorization: Bearer {key}")
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

// Harm: the server starts and shows what the host hides, or a word that was
// given in the wrong place, which could be a key, goes to the unit's journal.
#[test]
fn a_start_without_all_that_it_needs_is_78_and_repeats_no_word() {
    let host = Host::new();
    let run = |command: &mut Command| {
        let out = command.output().unwrap();
        let text = said(&out);
        assert_eq!(out.status.code(), Some(78), "{text}");
        assert!(!text.contains("Zq"), "a word came back");
        text
    };
    let home = host.root.path().to_str().unwrap();
    let words: [&[&str]; 14] = [
        &["probe"],
        &["probe", "--home", home, "--at", "Zq"],
        &["probe", "--at", "127.0.0.1:1", "--home", home],
        &[],
        &["Zq"],
        &["--home", home, "--front", "/x"],
        &["serve"],
        &["serve", "--home", home],
        &["serve", "--front", "/x"],
        &["serve", "--home", home, "--front", "/x", "Zq"],
        &["serve", "--home", home, "--front", "/x", "--Zq", "Zq"],
        &["serve", "--home", home, "--front", "/x", "--front", "Zq"],
        &["serve", "--home", home, "--front", "/x", "--private"],
        &["serve", "--home", home, "--front", "/x", "--listen", "Zq"],
    ];
    for words in words {
        assert!(run(host.command().args(words)).contains("usage: tehas-read"));
    }
    use std::os::unix::ffi::OsStrExt;
    let no_text = std::ffi::OsStr::from_bytes(b"Zq\xff");
    run(host.command().arg("serve").arg(no_text));
    let good = ["serve", "--home", home, "--front", "/x"];
    let text = run(host.command().args(good).env_remove("TEHAS_MCP_MASK"));
    assert!(text.contains("TEHAS_MCP_MASK"), "{text}");
    let text = run(host.command().args(good).env("TEHAS_MCP_MASK", "Zq 9:zz"));
    assert!(text.contains("TEHAS_MCP_MASK"), "{text}");
    let cannot = ["--private", "mo*Zq"];
    assert!(run(host.command().args(good).args(cannot)).contains("--private"));
    for broken in ["", "Zq"] {
        host.put(ReadFile::Current, broken);
        assert!(run(host.command().args(good)).contains("current.pem"));
        assert_eq!(
            std::fs::read(host.read.path(ReadFile::Current)).unwrap(),
            broken.as_bytes()
        );
    }
    std::fs::remove_file(host.read.path(ReadFile::Current)).unwrap();
    assert!(run(host.command().args(good)).contains("current.pem"));
}

/// The exit of the health run's question to `at` for the server of `host`, and what
/// it says.
fn probed(host: &Host, at: SocketAddr) -> (Option<i32>, String) {
    let out = probe(host, at);
    let why = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.code(), why)
}

fn probe(host: &Host, at: SocketAddr) -> Output {
    let mut asks = host.command();
    asks.arg("probe").arg("--home").arg(host.root.path());
    asks.args(["--at", &at.to_string()]).output().unwrap()
}

/// A port, and who takes the one that comes there.
fn port(takes: impl FnOnce(TcpStream) + Send + 'static) -> (SocketAddr, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    (
        at,
        std::thread::spawn(move || takes(listener.accept().unwrap().0)),
    )
}

/// The port of the part on the host, for one client.
fn joined(tcp: TcpStream, server: UnixStream) {
    let (mut from, mut to) = (tcp.try_clone().unwrap(), server.try_clone().unwrap());
    std::thread::spawn(move || std::io::copy(&mut from, &mut to));
    let _ = std::io::copy(&mut &server, &mut &tcp);
}

// Harm: the server is gone, stuck, or another program has its port, and the health
// file says that all is well.
#[test]
fn a_probe_takes_a_401_of_the_factorys_own_certificate_and_nothing_else() {
    let host = Host::new();
    let other = Host::new();
    let program = host.start();
    for (asks, code, why) in [
        (&host, 0, ""),
        (&other, 1, "has not this factory's certificate and its key"),
    ] {
        let server = program.client();
        let (at, ended) = port(move |tcp| joined(tcp, server));
        let (is, said) = probed(asks, at);
        assert_eq!(is, Some(code), "{said}");
        assert!(said.contains(why) && said.lines().count() < 2, "{said}");
        ended.join().unwrap();
    }
    // Its own certificate, and another answer.
    let file = std::fs::read(host.read.path(ReadFile::Current)).unwrap();
    let (at, ended) = port(move |tcp| {
        let shown = vec![CertificateDer::from_pem_slice(&file).unwrap()];
        let key = PrivateKeyDer::from_pem_slice(&file).unwrap();
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(shown, key);
        let server = ServerConnection::new(Arc::new(config.unwrap())).unwrap();
        let mut tls = StreamOwned::new(server, tcp);
        let _ = tls.read(&mut [0; 1024]).unwrap();
        tls.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
    });
    let (is, said) = probed(&host, at);
    assert_eq!(is, Some(1));
    assert!(said.contains("as no read server does"), "{said}");
    ended.join().unwrap();
    // Its certificate, which anybody can have, from one without its private key.
    let own = std::fs::read(host.read.path(ReadFile::Current)).unwrap();
    let others = std::fs::read(other.read.path(ReadFile::Current)).unwrap();
    let (at, ended) = port(move |tcp| {
        let shown = vec![CertificateDer::from_pem_slice(&own).unwrap()];
        let key = PrivateKeyDer::from_pem_slice(&others).unwrap();
        let key = rustls::crypto::aws_lc_rs::sign::any_supported_type(&key).unwrap();
        let thief = SingleCertAndKey::from(CertifiedKey::new(shown, key));
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(thief));
        let mut server = ServerConnection::new(Arc::new(config)).unwrap();
        assert!(server.complete_io(&mut &tcp).is_err());
    });
    let out = probe(&host, at);
    let [why, said] = [&out.stdout, &out.stderr].map(|t| String::from_utf8_lossy(t));
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        why.trim(),
        "who answers has not this factory's certificate and its key"
    );
    assert!(said.contains("BadSignature"), "{said}");
    ended.join().unwrap();
    // One that takes the connection and says nothing, and nobody.
    let (at, ended) = port(|mut tcp| {
        let _ = tcp.read_to_end(&mut Vec::new());
    });
    let from = Instant::now();
    assert_eq!(
        probed(&host, at),
        (Some(1), "no answer within 2 s".to_string())
    );
    // The health run waits for it. Far more than 2 s, for a busy machine.
    assert!(from.elapsed() < Duration::from_secs(12));
    ended.join().unwrap();
    let (is, said) = probed(&host, at);
    assert_eq!(is, Some(1));
    assert_eq!(said, "nobody listens there");
    std::fs::remove_file(host.read.path(ReadFile::Current)).unwrap();
    let (is, said) = probed(&host, at);
    assert_eq!(is, Some(1));
    assert!(said.contains("current.pem is missing"), "{said}");
    program.end();
}

// Harm: the industry switches the server on before any key is made, and it
// does not start, or opens to anyone.
#[test]
fn a_new_factory_without_a_key_is_served_and_refuses_all() {
    let host = Host::new();
    let program = host.start();
    for address in ["/v1/status", "/v1/events", "/v1/issues/7/stop", "/v1/x"] {
        let bare = format!("GET {address} HTTP/1.1\r\nHost: a");
        let answer = program.ask(&bare);
        assert_eq!(status(&answer), "401");
        assert!(answer.contains(":no-key\""), "{answer}");
    }
    let out = program.end();
    // The socket was away for 3 s.
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
}

/// The answer of a tool of tehas-mcp with the same mask over the same files.
fn by_mcp(server: &Server, tool: &str, args: &str) -> String {
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{args},"_meta":{{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}}}}"#
    );
    let headers = [
        ("MCP-Protocol-Version", "2026-07-28"),
        ("Mcp-Method", "tools/call"),
        ("Mcp-Name", tool),
        ("Connection", "close"),
    ];
    let auth = format!("Bearer {MCP_KEY}");
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
    stream.set_read_timeout(Some(LONG)).unwrap();
    let request = post_raw("POST", "/mcp", Some(&auth), &headers, &body);
    stream.write_all(&request).unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out.split_once("\r\n\r\n").unwrap().1.to_string()
}

const MCP_KEY: &str = "abcdefghijklmnopqrstuvwxyz012345";

// Harm: the one door shows what the other hides.
#[test]
fn both_doors_mask_the_same_words_of_the_host() {
    let host = Host::new();
    let logs = host.root.join("logs");
    let live = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/live");
    for file in ["health.json", "status.json"] {
        std::fs::copy(live.join(file), host.home.live_dir().join(file)).unwrap();
    }
    let bare = format!("asked {NAME} with {VALUE} for it");
    // As old as the health file of the fixture says that it is.
    let hold = json!({"time": "2026-01-01T00:00:00Z", "why": "red", "hold": bare});
    std::fs::write(host.home.live_dir().join("dispatch.json"), hold.to_string()).unwrap();
    // Far from the age at which a door calls it stale, as the two are asked in turn.
    let t = iso(now() - 300);
    std::fs::write(logs.join("dispatch.log"), format!("{t} skip #7: {bare}\n")).unwrap();
    let file = "work-7-261029-085206.jsonl.result.json";
    let result = json!({"issues": [{"issue": 7, "causeReason": bare, "userAction": bare,
        "failure": {"message": bare, "evidence": format!("FAIL: {bare}")}}]});
    std::fs::write(logs.join(file), format!("{result}\n")).unwrap();
    let head = json!({"api": 1, "days": 30, "generatedAt": t, "sessions": SESSIONS_SHAPE});
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7, "started": t,
        "outcome": "parked", "lastStep": "develop", "parkReason": bare,
        "logs": [{"word": "result", "name": file, "bytes": 1}]});
    let snapshot = host.root.join("mcp").join("sessions.jsonl");
    std::fs::write(snapshot, format!("{head}\n{run}\n")).unwrap();

    let key = host.key();
    let program = host.start();
    let path = |dir: PathBuf| dir.display().to_string();
    let sums = sums_line_of(&[VALUE.into()], &[3; 16]);
    let mcp = Server::start_full(
        &path(host.home.live_dir()),
        &path(host.root.join("mcp")),
        &path(logs),
        &["--private", NAME],
        MCP_KEY,
        None,
        Some(("TEHAS_MCP_MASK", &sums)),
    );
    for (address, tool, args) in [
        ("/v1/status", "factory_status", "{}"),
        ("/v1/events", "factory_events", "{}"),
        ("/v1/decisions", "factory_decisions", "{}"),
        ("/v1/issues/7/stop", "factory_park", r#"{"issue":7}"#),
        (
            "/v1/runs/work-7-1792485967/logs/result",
            "factory_log",
            r#"{"id":"work-7-1792485967","file":"result"}"#,
        ),
    ] {
        let answer = program.ask(&get(address, &key));
        assert_eq!(status(&answer), "200", "{address}: {answer}");
        let ours: Value = serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
        let theirs: Value = serde_json::from_str(&by_mcp(&mcp, tool, args)).unwrap();
        assert_eq!(ours, theirs["result"]["structuredContent"], "{address}");
        let text = ours.to_string();
        assert!(
            text.contains("asked [private name] with *** for it"),
            "{address}: {text}"
        );
        assert!(
            !text.contains(NAME) && !text.contains(VALUE),
            "{address}: {text}"
        );
    }
    mcp.stop();
    program.end();
}

#[test]
fn both_doors_hide_a_value_that_a_result_writes_with_escapes() {
    let host = Host::new();
    let logs = host.root.join("logs");
    let live = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/live");
    for file in ["health.json", "status.json"] {
        std::fs::copy(live.join(file), host.home.live_dir().join(file)).unwrap();
    }
    let bare = format!("asked {NAME} with {VALUE} for it");
    // As old as the health file of the fixture says that it is.
    let hold = json!({"time": "2026-01-01T00:00:00Z", "why": "red", "hold": bare});
    std::fs::write(host.home.live_dir().join("dispatch.json"), hold.to_string()).unwrap();
    // Far from the age at which a door calls it stale, as the two are asked in turn.
    let t = iso(now() - 300);
    std::fs::write(logs.join("dispatch.log"), format!("{t} skip #7: {bare}\n")).unwrap();
    let file = "work-7-261029-085206.jsonl.result.json";
    let result = json!({"issues": [{"issue": 7, "causeReason": bare, "userAction": bare,
        "failure": {"message": bare, "evidence": format!("FAIL: {bare}")}}]});
    let by_number: String = VALUE
        .chars()
        .map(|c| format!("\\u{:04x}", c as u32))
        .collect();
    let result = result.to_string().replace(VALUE, &by_number);
    assert!(result.contains(&by_number));
    std::fs::write(logs.join(file), result).unwrap();
    let head = json!({"api": 1, "days": 30, "generatedAt": t, "sessions": SESSIONS_SHAPE});
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7, "started": t,
        "outcome": "parked", "lastStep": "develop", "parkReason": bare,
        "logs": [{"word": "result", "name": file, "bytes": 1}]});
    let snapshot = host.root.join("mcp").join("sessions.jsonl");
    std::fs::write(snapshot, format!("{head}\n{run}\n")).unwrap();

    let key = host.key();
    let program = host.start();
    let path = |dir: PathBuf| dir.display().to_string();
    let sums = sums_line_of(&[VALUE.into()], &[3; 16]);
    let mcp = Server::start_full(
        &path(host.home.live_dir()),
        &path(host.root.join("mcp")),
        &path(logs),
        &["--private", NAME],
        MCP_KEY,
        None,
        Some(("TEHAS_MCP_MASK", &sums)),
    );
    for (address, tool, args) in [
        ("/v1/status", "factory_status", "{}"),
        ("/v1/events", "factory_events", "{}"),
        ("/v1/decisions", "factory_decisions", "{}"),
        ("/v1/issues/7/stop", "factory_park", r#"{"issue":7}"#),
        (
            "/v1/runs/work-7-1792485967/logs/result",
            "factory_log",
            r#"{"id":"work-7-1792485967","file":"result"}"#,
        ),
    ] {
        let answer = program.ask(&get(address, &key));
        assert_eq!(status(&answer), "200", "{address}: {answer}");
        let ours: Value = serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
        let theirs: Value = serde_json::from_str(&by_mcp(&mcp, tool, args)).unwrap();
        assert_eq!(ours, theirs["result"]["structuredContent"], "{address}");
        let text = ours.to_string();
        assert!(!text.contains("u0"), "{address}: {text}");
        assert!(
            tool == "factory_log" || text.contains("asked [private name] with *** for it"),
            "{address}: {text}"
        );
        assert!(
            !text.contains(NAME) && !text.contains(VALUE),
            "{address}: {text}"
        );
    }
    mcp.stop();
    program.end();
}

// Harm: a new door breaks the old one: what one server has to do, or its restart,
// changes what the other says of the same factory, the links of a run among it.
#[test]
fn neither_servers_load_nor_its_restart_changes_an_answer_of_the_other() {
    let host = Host::new();
    let link = |kind: &str, n: u64| format!("https://fake.test/acme/widget/{kind}/{n}");
    let repo = json!({"repo": "acme/widget", "generatedAt": iso(now())}).to_string();
    std::fs::write(host.home.live_dir().join("status.json"), repo).unwrap();
    let links = json!({"repo": "acme/widget", "issues": {"7": link("b", 7)}, "changes": {"21": link("c", 21)}});
    let sessions = host.root.join("mcp");
    std::fs::write(sessions.join("links.json"), links.to_string()).unwrap();
    let t = iso(now() - 600);
    let head = json!({"api": 1, "days": 30, "generatedAt": t, "sessions": SESSIONS_SHAPE});
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7, "started": t,
        "outcome": "merged", "change": 21});
    std::fs::write(sessions.join("sessions.jsonl"), format!("{head}\n{run}\n")).unwrap();

    let keys = host.keys([1, 2, 3, 4, 5]);
    let path = |dir: PathBuf| dir.display().to_string();
    let start_mcp = || {
        let (live, logs) = (path(host.home.live_dir()), path(host.root.join("logs")));
        Server::start_full(
            &live,
            &path(host.root.join("mcp")),
            &logs,
            &[],
            MCP_KEY,
            None,
            None,
        )
    };
    let ours = |program: &Program, key: &str| {
        let answer = program.ask(&get("/v1/runs/work-7-1792485967", key));
        assert_eq!(status(&answer), "200", "{answer}");
        let body = answer.split_once("\r\n\r\n").unwrap().1;
        serde_json::from_str::<Value>(body).unwrap()["run"].clone()
    };
    let theirs = |mcp: &Server| {
        let said = by_mcp(mcp, "factory_session", r#"{"id":"work-7-1792485967"}"#);
        let said: Value = serde_json::from_str(&said).unwrap();
        said["result"]["structuredContent"]["session"].clone()
    };

    let (program, mcp) = (host.start(), start_mcp());
    let run = ours(&program, &keys[0]);
    assert_eq!(run["issueUrl"], link("b", 7), "{run}");
    assert_eq!(run["prUrl"], link("c", 21), "{run}");
    assert_eq!(theirs(&mcp), run);

    // The load: four readers of the one that ask on while the other is asked.
    std::thread::scope(|all| {
        let load: Vec<_> = (keys[1..].iter())
            .map(|key| all.spawn(|| (0..25).for_each(|_| assert_eq!(ours(&program, key), run))))
            .collect();
        (0..25).for_each(|_| assert_eq!(theirs(&mcp), run));
        load.into_iter().for_each(|one| one.join().unwrap());
    });
    std::thread::scope(|all| {
        let load =
            [(); 4].map(|()| all.spawn(|| (0..25).for_each(|_| assert_eq!(theirs(&mcp), run))));
        (0..25).for_each(|_| assert_eq!(ours(&program, &keys[0]), run));
        load.into_iter().for_each(|one| one.join().unwrap());
    });

    // Each is away, and there again, beside the other.
    mcp.stop();
    assert_eq!(ours(&program, &keys[0]), run, "with the MCP server away");
    let mcp = start_mcp();
    assert_eq!(ours(&program, &keys[0]), run, "with a new MCP server");
    program.end();
    assert_eq!(theirs(&mcp), run, "with the read server away");
    let program = host.start();
    assert_eq!(theirs(&mcp), run, "with a new read server");
    assert_eq!(ours(&program, &keys[0]), run);
    mcp.stop();
    program.end();
}

// Harm: a key that a client, or a person, put in the wrong place stands in the
// unit's journal or in an answer, whole or in part.
#[test]
fn a_planted_key_is_in_no_answer_and_in_no_word_of_the_program() {
    let host = Host::new();
    let key = host.key();
    let program = host.start();
    let mut all = String::new();
    for head in [
        get("/v1/endings", &key),
        get(&format!("/v1/{key}"), &key),
        get(&format!("/v1/issues/{key}/stop"), &key),
        get(&format!("/v1/runs/{key}/logs/err"), &key),
        get(&format!("/v1/runs/work-7-1792485967/logs/{key}"), &key),
        get(&format!("/v1/status?{key}={key}"), &key),
        get(&format!("/v1/events?after={key}"), &key),
        get("/v1/status", &key).replacen("GET", &key, 1),
        get("/v1/status", &key) + &format!("\r\nOrigin: {key}"),
        get("/v1/status", &key) + &format!("\r\n{key}"),
        get("/v1/status", &format!("{key}{key}")),
        get(&format!("/{}", key.repeat(150)), &key),
    ] {
        let answer = program.ask(&head);
        assert_ne!(status(&answer), "200");
        all += &answer;
    }
    // In the clear, and in the name that TLS sends in the clear.
    let mut plain = program.client();
    plain.write_all(get("/v1/status", &key).as_bytes()).unwrap();
    let mut got = Vec::new();
    let _ = plain.read_to_end(&mut got);
    all += &String::from_utf8_lossy(&got);
    let mut named = tls(program.client(), config(&host.shown, None), &key);
    send(&mut named, &get("/v1/x", &key)).unwrap();
    all += &rest(&mut named).unwrap();
    // In a file of the factory that does not read.
    host.put(ReadFile::Current, &key);
    host.put(ReadFile::Keys, &format!("{{\"{key}\": 1}}"));
    std::fs::write(host.home.live_dir().join("status.json"), &key).unwrap();
    let answer = program.ask(&get("/v1/status", &key));
    assert_eq!(status(&answer), "503");
    all += &answer;
    all += &said(&program.end());
    assert!(
        all.contains("current.pem"),
        "the program said nothing: {all}"
    );
    let (id, secret) = (&key[7..15], &key[16..]);
    for part in [id, &secret[..12], &secret[secret.len() - 12..]] {
        assert!(!all.contains(part), "a part of the key is there");
    }
    let hash = tehas_core::sum::sha256_hex(secret.as_bytes());
    assert!(!all.contains(&hash[..12]), "a part of its hash is there");
}

// Harm: while the certificate's file is broken each stranger's connection
// writes a line, and pushes the lines of before out of the log.
#[test]
fn a_certificate_that_breaks_is_said_once() {
    let host = Host::new();
    let program = host.start();
    let bare = "GET /v1/status HTTP/1.1\r\nHost: a";
    assert_eq!(status(&program.ask(bare)), "401");
    host.put(ReadFile::Current, "x");
    for _ in 0..5 {
        assert_eq!(status(&program.ask(bare)), "401");
    }
    let text = said(&program.end());
    assert_eq!(text.matches("current.pem").count(), 1, "{text}");
}

// Harm: strangers that say nothing hold their places for minutes. The page
// says 5 seconds; the server's own tests give it times of their own.
#[test]
fn the_program_closes_a_silent_client_within_seconds() {
    let host = Host::new();
    let program = host.start();
    let mut silent = program.client();
    silent
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    assert_eq!(silent.read(&mut [0; 9]).unwrap(), 0);
    program.end();
}

// Harm: readers of logs fill the container's memory, and the kernel ends the
// server. Each answer is as large as one can be, for JSON makes six bytes of
// one, and the last read masks a log as large as one can be.
#[test]
fn as_many_log_answers_as_there_can_be_stay_inside_the_containers_memory() {
    let host = Host::new();
    let err = "work-7-261021-100000.jsonl.err";
    let log = host.root.join("logs").join(err);
    let line = "\u{1}".repeat(1023) + "\n";
    std::fs::write(&log, line.repeat(1024)).unwrap();
    let t = iso(now() - 600);
    let head = json!({"api": 1, "days": 30, "generatedAt": t, "sessions": SESSIONS_SHAPE});
    let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7, "started": t,
        "logs": [{"word": "err", "name": err, "bytes": 1}]});
    let snapshot = host.root.join("mcp").join("sessions.jsonl");
    std::fs::write(snapshot, format!("{head}\n{run}\n")).unwrap();
    let keys = host.keys([1, 2, 3, 4]);
    let program = host.start();
    let ask = |key: &str| {
        let mut tls = tls(program.client(), config(&host.shown, None), "tehas-read");
        send(&mut tls, &get("/v1/runs/work-7-1792485967/logs/err", key)).unwrap();
        // The first byte comes when the whole answer is in memory.
        let mut start = [0; 12];
        tls.read_exact(&mut start).unwrap();
        (String::from_utf8_lossy(&start[9..]).into_owned(), tls)
    };
    let mut slow = Vec::new();
    for at in 0..7 {
        slow.push(ask(&keys[at / 2]));
    }
    std::fs::write(&log, line.repeat((16 << 10) - 1)).unwrap();
    slow.push(ask(&keys[3]));
    // With these all places of readers are taken, and none is given back.
    let refused: Vec<_> = keys.iter().cycle().take(24).map(|key| ask(key)).collect();
    assert!(refused.iter().all(|(code, _)| code == "429"));
    let status = std::fs::read_to_string(format!("/proc/{}/status", program.child.id())).unwrap();
    let most = status.lines().find_map(|l| l.strip_prefix("VmHWM:"));
    let most: u64 = most
        .and_then(|l| l.trim().strip_suffix(" kB"))
        .and_then(|l| l.parse().ok())
        .unwrap();
    eprintln!(
        "{most} KiB at most, with {} connections open",
        refused.len() + slow.len()
    );
    drop(refused);
    for (code, mut tls) in slow {
        assert_eq!(code, "200");
        let body = rest(&mut tls).unwrap();
        assert!(body.len() > 6_200_000, "{}", body.len());
    }
    assert!(most < 256 << 10, "{most} KiB");
    program.end();
}
