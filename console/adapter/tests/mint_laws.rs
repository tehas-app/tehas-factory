//! #4421 G2a: the adapter host answers core's cycle mint through the
//! upstream.
//!
//! A cycle asks its host to mint its code-host token, and where the
//! instance names an upstream the host asks `/v1/mint/cycle` of it
//! through the very client the G1 stamp and the PR-D gate made, and
//! hands core the token and nothing else. These laws are the host side:
//! a frame whose port is `mint` on the sockets the ruling names, over
//! the served host, against the loopback upstream of the fixture key.
//! They read the bytes that left as the loopback read them, the end
//! that came back, and every line the host logged.

pub mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{aws_lc_rs, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, DigitallySignedStruct, ServerConfig, ServerConnection, SignatureScheme,
    StreamOwned,
};
use sha2::{Digest, Sha256};
use tehas_adapter::egress::config;
use tehas_adapter::egress::config::Upstream;
use tehas_adapter::host;
use tehas_adapter::host::CycleMint;
use tehas_adapter_api::caller::{Connection, End};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_adapter_api::stamp::Caller;
use tehas_adapter_api::typed::encode;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, Site};

use common::{full, temp, test_config, C};

/// The name the fixture's certificate names itself by, and the loopback
/// it stands at.
const NAME: &str = "upstream.test";
/// The factory's repository, as the host's config names it.
const REPO: &str = "acme/web";
/// The token an answer carries, bytes no line of the host may hold.
const TOKEN: &str = "ghs-PLANTED-ANSWER-BYTES";
/// A minted expiry, far enough ahead that the run's clock cannot reach it.
const FUTURE: &str = "2999-12-31T23:59:59Z";
/// The frame's own deadline, far ahead of every run's now and of the
/// host's request limit: the mint's header must carry the capped one.
const UNTIL: i64 = 2_000_000_000;
/// The seconds of the minted expiry the answer carries, and the `until`
/// the end hands core: the token's own, not the frame's.
const MINTED: i64 = 32_503_679_999;
/// The request id a stamped frame carries, and its header text.
const REQ: [u8; 16] = [9; 16];
const REQ_HEX: &str = "09090909090909090909090909090909";

/// A fixture of `tests/fixtures/upstream`.
fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/upstream")
        .join(name);
    fs::read(&path).unwrap_or_else(|_| panic!("the fixture {name} reads"))
}

/// A fixture's pin, as the setting writes it: 64 lower case hex.
fn spki(name: &str) -> String {
    String::from_utf8(fixture(&format!("{name}.spki")))
        .expect("a pin is text")
        .trim()
        .to_string()
}

fn pin(name: &str) -> [u8; 32] {
    let text = spki(name);
    let mut pin = [0u8; 32];
    for (at, pair) in pin.iter_mut().zip(text.as_bytes().chunks(2)) {
        *at = u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("hex");
    }
    pin
}

/// The sha256 of the certificate's subject public key, as the pins are kept.
fn sha_of(end_entity: &[u8]) -> Option<[u8; 32]> {
    use x509_cert::der::{Decode, Encode};
    let cert = x509_cert::Certificate::from_der(end_entity).ok()?;
    let der = cert.tbs_certificate.subject_public_key_info.to_der().ok()?;
    Some(Sha256::digest(der).into())
}

/// The upstream's verifier of the factory's client certificate: the pins
/// of the two client fixtures, no root and no chain.
#[derive(Debug)]
struct ClientPins(Vec<[u8; 32]>, WebPkiSupportedAlgorithms);

impl ClientCertVerifier for ClientPins {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        match sha_of(end_entity.as_ref()) {
            Some(pin) if self.0.contains(&pin) => Ok(ClientCertVerified::assertion()),
            _ => Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.1)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.1)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.supported_schemes()
    }
}

/// The upstream on key a, taking the two client fixtures' keys,
/// `http/1.1` alone.
fn server() -> Arc<ServerConfig> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let chain = CertificateDer::pem_slice_iter(&fixture("upstream-a.pem"))
        .collect::<Result<Vec<_>, _>>()
        .expect("a certificate");
    let key = PrivateKeyDer::from_pem_slice(&fixture("upstream-a-key.pem")).expect("a key");
    let clients = Arc::new(ClientPins(
        vec![pin("client-long"), pin("client-short")],
        provider.signature_verification_algorithms,
    ));
    let mut tls = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .expect("the versions")
        .with_client_cert_verifier(clients)
        .with_single_cert(chain, key)
        .expect("the server's certificate");
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(tls)
}

/// The loopback upstream and what it saw: every request, lower cased as
/// it was read, and every connection it took.
struct Loopback {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
    accepts: Arc<AtomicUsize>,
}

impl Loopback {
    /// The upstream the host's client is pointed at, answering each
    /// connection with the next of `answers` in order, the last again
    /// past the end. The client is the settings of a host whose instance
    /// names this loopback.
    fn start(answers: Vec<Vec<u8>>) -> (Upstream, Loopback) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listens");
        let port = listener.local_addr().expect("a port").port();
        let creds = temp();
        fs::write(creds.0.join("upstream-cert"), fixture("client-long.pem")).expect("a file");
        fs::write(creds.0.join("upstream-key"), fixture("client-long-key.pem")).expect("a file");
        let cfg = server();
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let reading = seen.clone();
        let accepts = Arc::new(AtomicUsize::new(0));
        let taking = accepts.clone();
        std::thread::spawn(move || {
            for taken in listener.incoming() {
                let Ok(tcp) = taken else { return };
                taking.fetch_add(1, Ordering::SeqCst);
                let answer = answers[reading
                    .lock()
                    .expect("one lock")
                    .len()
                    .min(answers.len() - 1)]
                .clone();
                let stream = match ServerConnection::new(cfg.clone()) {
                    Ok(conn) => StreamOwned::new(conn, tcp),
                    Err(_) => return,
                };
                serve_one(stream, &reading, &answer);
            }
        });
        let up = config::load(&|name| match name {
            "TEHAS_ADAPTER_UPSTREAM" => Some(format!("https://{NAME}:{port}")),
            "TEHAS_ADAPTER_UPSTREAM_SPKI" => Some(spki("upstream-a")),
            "CREDENTIALS_DIRECTORY" => Some(creds.0.display().to_string()),
            _ => None,
        })
        .expect("the settings build the client")
        .expect("an upstream is named");
        (
            up,
            Loopback {
                port,
                seen,
                accepts,
            },
        )
    }

    /// Every request the loopback has read, lower cased as it was read.
    fn requests(&self) -> Vec<String> {
        self.seen.lock().expect("one lock").clone()
    }

    /// The one request, once it has settled: the laws wait for the write.
    fn only_request(&self) -> String {
        let at = Instant::now();
        loop {
            let saw = self.requests();
            if !saw.is_empty() || at.elapsed() > Duration::from_secs(10) {
                assert!(!saw.is_empty(), "no request came");
                break saw[0].clone();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn accepts(&self) -> usize {
        self.accepts.load(Ordering::SeqCst)
    }
}

/// One connection: read the request, answer, let go.
fn serve_one(
    mut stream: StreamOwned<ServerConnection, TcpStream>,
    seen: &Arc<Mutex<Vec<String>>>,
    answer: &[u8],
) {
    let mut plain: Vec<u8> = Vec::new();
    let mut buf = [0u8; 16 << 10];
    loop {
        if plain.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => plain.extend_from_slice(&buf[..n]),
        }
    }
    seen.lock()
        .expect("one lock")
        .push(String::from_utf8_lossy(&plain).to_lowercase());
    let _ = stream.write_all(answer);
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

fn answer_bytes(status: u16, headers: &[(&str, &str)], body: &str) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        503 => "Service Unavailable",
        _ => "Here",
    };
    let mut text = format!("HTTP/1.1 {status} {reason}\r\n");
    for (k, v) in headers {
        text.push_str(&format!("{k}: {v}\r\n"));
    }
    text.push_str(&format!("content-length: {}\r\n\r\n{body}", body.len()));
    text.into_bytes()
}

fn mint_body(token: &str, expiry: &str, read_only: bool) -> String {
    let perms = if read_only {
        r#""permissions":{"contents":"read","pull_requests":"read","issues":"read"}"#
    } else {
        r#""permissions":{"contents":"write","pull_requests":"write","issues":"read"}"#
    };
    format!(
        r#"{{"token":"{token}","expires_at":"{expiry}",{perms},"repositories":[{{"id":7,"name":"web","full_name":"acme/web"}}]}}"#
    )
}

fn good_answer(read_only: bool) -> Vec<u8> {
    answer_bytes(200, &[], &mint_body(TOKEN, FUTURE, read_only))
}

/// The bound the caller table gives a cycle, as the request's header
/// must hold it: the words of `Caller::permissions`, joined by one space.
fn bound_words(read_only: bool) -> String {
    Caller::Cycle
        .permissions(read_only)
        .iter()
        .map(|(n, l)| format!("{n}:{l}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The stamp entries a frame carries for a call that may go upstream:
/// the mint's own request id and core's resolved addresses.
fn stamped() -> Vec<(String, Item)> {
    vec![
        ("request".to_string(), Item::Bytes(REQ.to_vec())),
        (
            "resolved".to_string(),
            Item::Map(vec![(
                NAME.to_string(),
                Item::List(vec![Item::Text("127.0.0.1".to_string())]),
            )]),
        ),
    ]
}

/// The host of a law: its sockets served on the world's fake site, the
/// mint of `upstream` and `repo` answering the mint port, and every line
/// the host logged, in order.
struct Rig {
    sock: common::Temp,
    log: Arc<Mutex<Vec<String>>>,
}

impl Rig {
    fn start(upstream: Option<Upstream>, repo: Option<&str>) -> Rig {
        let sock = temp();
        let mut cfg = test_config("minted", &sock, sock.join("absent.wasm"));
        cfg.repo = repo.map(str::to_string);
        cfg.upstream = upstream.clone();
        let log = Arc::new(Mutex::new(Vec::new()));
        let capture = {
            let log = log.clone();
            move |line: String| log.lock().expect("one lock").push(line)
        };
        let mint = Arc::new(CycleMint::new(upstream, repo.map(str::to_string)).logged(capture));
        let fake = Arc::new(FakeSite::new(&World::same_item()));
        let make = move |_desk: &Desk| fake.clone() as Arc<dyn Site>;
        let _threads = host::bind_and_serve_minting(&cfg, make, mint).expect("the sockets bind");
        Rig { sock, log }
    }

    /// Every line the host logged, in order.
    fn lines(&self) -> Vec<String> {
        self.log.lock().expect("one lock").clone()
    }
}

/// One call of the mint port: `method` with the read-only ask, `extra`
/// beside the stamp entries, and the frame's own deadline.
fn mint_call(
    sock: &std::path::Path,
    socket: Socket,
    method: &str,
    read_only: bool,
    extra: Vec<(String, Item)>,
    until: Option<i64>,
) -> Result<End, p::Outcome> {
    let mut args = vec![(
        "args".to_string(),
        encode(&(read_only,)).expect("a bool encodes"),
    )];
    for (k, v) in stamped() {
        if !extra.iter().any(|(e, _)| e == &k) {
            args.push((k, v));
        }
    }
    args.extend(extra);
    let mut conn = Connection::connect(sock, socket).expect("the host is up");
    conn.call(
        Port::Mint,
        method,
        args,
        until.map(p::At::new),
        None,
        &mut |_| None,
    )
}

/// One `mint cycle` frame as a cycle sends it.
fn mint_frame(
    sock: &std::path::Path,
    socket: Socket,
    read_only: bool,
    extra: Vec<(String, Item)>,
    until: Option<i64>,
) -> Result<End, p::Outcome> {
    mint_call(sock, socket, "cycle", read_only, extra, until)
}

/// A frame's permission entries as the wire carries them.
fn levels(pairs: &[(&str, &str)]) -> Item {
    Item::Map(
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), Item::Text(v.to_string())))
            .collect(),
    )
}

/// The token and expiry a good answer's end carries.
fn token_of(end: &End) -> Option<(String, i64)> {
    match end {
        End::Answer(Item::Map(fields)) => {
            let mut token = None;
            let mut until = None;
            for (k, v) in fields {
                match (k.as_str(), v) {
                    ("token", Item::Text(t)) => token = Some(t.clone()),
                    ("until", Item::Int(n)) => until = Some(*n),
                    _ => return None,
                }
            }
            Some((token?, until?))
        }
        _ => None,
    }
}

fn settled(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

/// Whether the request's deadline header stands where the host's own
/// request limit puts it: at or after now, and no farther ahead than
/// the limit plus its slack. A frame naming a far deadline, or none,
/// must find its request bounded here.
fn deadline_capped(saw: &str) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a clock")
        .as_secs() as i64;
    (now..now + 40)
        .map(|s| tehas_core::time::iso(s).to_lowercase())
        .any(|iso| saw.contains(&format!("tehas-deadline: {iso}\r\n")))
}

// --- the port is the cycle's and the console's, and no other's ---------

/// The mint is answered on the two sockets a cycle works on, and what
/// comes back is the token and its expiry alone. The frame carries no
/// token handle: the mint is the host's own port, asked with no lender.
#[test]
fn the_mint_is_answered_where_a_cycle_works() {
    let (up, f) = Loopback::start(vec![good_answer(false), good_answer(true)]);
    let rig = Rig::start(Some(up), Some(REPO));
    for socket in [Socket::Cycle, Socket::Console] {
        let end = mint_frame(&rig.sock, socket, false, Vec::new(), Some(UNTIL))
            .expect("the frame is answered");
        assert_eq!(
            token_of(&end),
            Some((TOKEN.to_string(), MINTED)),
            "the token and its expiry, and nothing else, on the {socket:?}: {end:?}"
        );
    }
    settled(150);
    assert_eq!(f.accepts(), 2, "each mint crossed once");
}

/// The mint is served by no other socket: the dispatch, mcp and plugin
/// gate sockets answer Forbidden before any byte goes upstream.
#[test]
fn no_other_socket_mints() {
    let (up, f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    for socket in [Socket::Dispatch, Socket::Mcp, Socket::PluginGate] {
        let end = mint_frame(&rig.sock, socket, false, Vec::new(), Some(UNTIL))
            .expect("the frame is answered");
        assert_eq!(
            end,
            End::Outcome(p::Outcome::Forbidden, None),
            "the {socket:?} socket does not serve the mint"
        );
    }
    settled(150);
    assert_eq!(f.accepts(), 0, "a refused mint never dials");
}

/// The mint is no site method and no handle: the site knows no such
/// name, and no method opens or mints anything on the mint port.
#[test]
fn the_mint_is_no_site_method_and_no_handle() {
    let (up, f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let mut conn = Connection::connect(&rig.sock, Socket::Cycle).expect("the host is up");
    for method in ["mint", "cycle"] {
        let end = conn
            .call(Port::Site, method, Vec::new(), None, None, &mut |_| None)
            .expect("the frame is answered");
        assert_eq!(
            end,
            End::Outcome(p::Outcome::Refused(p::Refusal::Unsupported), None),
            "the site knows no {method:?}"
        );
    }
    for method in ["open", "token", "close", "cycle ", ""] {
        let end = mint_call(
            &rig.sock,
            Socket::Cycle,
            method,
            false,
            Vec::new(),
            Some(UNTIL),
        )
        .expect("the frame is answered");
        assert_eq!(
            end,
            End::Outcome(p::Outcome::Refused(p::Refusal::Unsupported), None),
            "the mint port answers no {method:?}"
        );
    }
    settled(150);
    assert_eq!(f.accepts(), 0, "no refusal of a name dials either");
}

// --- the request the upstream sees --------------------------------------

/// The host asks the mint of the upstream alone, with the caller table's
/// bound: the route, the frame's own id, the frame's deadline, and the
/// permissions the table gives a cycle. No authority rides beside them.
#[test]
fn the_host_asks_the_upstream_with_the_tables_bound_alone() {
    for read_only in [false, true] {
        let (up, f) = Loopback::start(vec![good_answer(read_only)]);
        let rig = Rig::start(Some(up), Some(REPO));
        let end = mint_frame(&rig.sock, Socket::Cycle, read_only, Vec::new(), Some(UNTIL))
            .expect("the frame is answered");
        assert!(
            token_of(&end).is_some(),
            "a good answer ends with the token"
        );
        let saw = f.only_request();
        assert!(
            saw.starts_with(&format!(
                "post /v1/mint/cycle http/1.1\r\nhost: {NAME}:{}\r\n",
                f.port
            )),
            "the mint's own route: {saw}"
        );
        assert!(
            saw.contains(&format!(
                "tehas-permissions: {}\r\n",
                bound_words(read_only)
            )),
            "the table's bound alone, read_only {read_only}: {saw}"
        );
        assert!(
            saw.contains(&format!("tehas-request-id: {REQ_HEX}\r\n")),
            "the frame's own id: {saw}"
        );
        assert!(
            deadline_capped(&saw),
            "the host's own limit bounds the frame's far deadline: {saw}"
        );
        for absent in [
            "authorization",
            "idempotency-key",
            "tehas-port-method",
            "cookie",
        ] {
            assert!(!saw.contains(absent), "{absent} rides with no mint: {saw}");
        }
    }
}

/// The frame's own permission entries bind nothing: a mint asks what the
/// table gives, byte for byte, whatever names the frame brings beside it.
#[test]
fn the_frames_own_entries_cannot_widen_a_mint() {
    let (up, f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let extra = vec![(
        "permissions".to_string(),
        levels(&[("actions", "read"), ("admin", "write")]),
    )];
    let end = mint_frame(&rig.sock, Socket::Cycle, false, extra, Some(UNTIL))
        .expect("the frame is answered");
    assert!(token_of(&end).is_some(), "odd valid entries are no refusal");
    let saw = f.only_request();
    assert!(
        deadline_capped(&saw),
        "the request's deadline is the host's own bound: {saw}"
    );
    // The one line the cap moves is the deadline: every other byte of
    // the head is the table's bound alone, in the client's own order.
    let headless: Vec<&str> = saw
        .lines()
        .filter(|l| !l.starts_with("tehas-deadline: "))
        .collect();
    assert_eq!(
        headless.join("\r\n") + "\r\n",
        format!(
            "post /v1/mint/cycle http/1.1\r\nhost: {NAME}:{}\r\ntehas-request-id: {REQ_HEX}\r\n\
             tehas-permissions: {}\r\n\
             user-agent: tehas-adapter\r\naccept-encoding: gzip\r\nconnection: close\r\n\
             content-length: 0\r\n\r\n",
            f.port,
            bound_words(false)
        ),
        "the table's bound alone, in the client's own header order"
    );
}

/// A stamp entry the wire cannot read refuses the call before the
/// upstream is asked: the mint's authority is read, not guessed. A
/// bound of seventeen names is one past the sixteen the wire reads,
/// and refuses like the rest, with nothing dialed.
#[test]
fn an_unreadable_stamp_refuses_before_the_upstream_is_asked() {
    let wide: Vec<(String, Item)> = {
        let names: Vec<String> = (0..17u8)
            .map(|n| format!("perm{}", (b'a' + n) as char))
            .collect();
        let pairs: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "read")).collect();
        vec![("permissions".to_string(), levels(&pairs))]
    };
    let cases: Vec<Vec<(String, Item)>> = vec![
        vec![("permissions".to_string(), levels(&[("a,b", "read")]))],
        vec![("permissions".to_string(), levels(&[("Name", "read")]))],
        vec![("request".to_string(), Item::Bytes(vec![9; 17]))],
        wide,
    ];
    for extra in cases {
        let (up, f) = Loopback::start(vec![good_answer(false)]);
        let rig = Rig::start(Some(up), Some(REPO));
        let end = mint_frame(&rig.sock, Socket::Cycle, false, extra.clone(), Some(UNTIL))
            .expect("the frame is answered");
        assert_eq!(
            end,
            End::Outcome(p::Outcome::Refused(p::Refusal::Invalid), None),
            "an unreadable stamp refuses: {extra:?}"
        );
        settled(100);
        assert_eq!(f.accepts(), 0, "a refused stamp never dials");
    }
}

// --- the answer, the refusal, and the log ---------------------------------

/// A good answer hands core the token, and no line the host logs holds
/// the token or an answer's bytes.
#[test]
fn a_good_answer_hands_the_token_and_no_line_keeps_it() {
    let (up, f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(UNTIL))
        .expect("the frame is answered");
    assert_eq!(token_of(&end), Some((TOKEN.to_string(), MINTED)));
    let lines = rig.lines();
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("PLANTED") && !l.contains("ghs-")),
        "no line holds the token or an answer's bytes: {lines:?}"
    );
    assert_eq!(f.accepts(), 1, "one mint, one crossing");
}

/// A refusal comes back as the upstream named it: the frame ends
/// unavailable with the cause's words, once, and the log holds only
/// those words.
#[test]
fn a_refusal_comes_back_as_the_upstream_named_it() {
    let answer = answer_bytes(
        503,
        &[("tehas-upstream-error", "not-served")],
        &mint_body(TOKEN, FUTURE, false),
    );
    let (up, f) = Loopback::start(vec![answer]);
    let rig = Rig::start(Some(up), Some(REPO));
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(UNTIL))
        .expect("the frame is answered");
    assert_eq!(
        end,
        End::Outcome(
            p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::Maybe,
            },
            Some("upstream does not serve it".to_string())
        ),
        "no token, and the cause named"
    );
    assert_eq!(
        rig.lines(),
        vec!["mint: upstream does not serve it".to_string()],
        "the cause is the line's whole news"
    );
    assert_eq!(f.accepts(), 1, "one crossing, refused");
}

/// An answer of the wrong shape mints nothing even at 200: no token for
/// core, the cause's words alone for the log, and the answer's bytes
/// held by neither.
#[test]
fn an_answer_of_the_wrong_shape_mints_nothing() {
    let body = mint_body(TOKEN, FUTURE, false).replacen("}", ",\"installation\":7}", 1);
    let (up, f) = Loopback::start(vec![answer_bytes(200, &[], &body)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(UNTIL))
        .expect("the frame is answered");
    assert_eq!(
        end,
        End::Outcome(
            p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::Maybe,
            },
            Some("mint failed".to_string())
        ),
        "a fifth key is no mint"
    );
    assert_eq!(
        rig.lines(),
        vec!["mint: mint failed".to_string()],
        "only the cause"
    );
    assert_eq!(f.accepts(), 1, "the answer came, and was refused");
}

/// Where core named no address, none is dialed: the frame ends with the
/// address's absence named, unsent, and the loopback hears nothing.
#[test]
fn a_frame_that_named_no_address_dials_nothing() {
    let (up, f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let mut args = vec![(
        "args".to_string(),
        encode(&(false,)).expect("a bool encodes"),
    )];
    args.push(("request".to_string(), Item::Bytes(REQ.to_vec())));
    let mut conn = Connection::connect(&rig.sock, Socket::Cycle).expect("the host is up");
    let end = conn
        .call(
            Port::Mint,
            "cycle",
            args,
            Some(p::At::new(UNTIL)),
            None,
            &mut |_| None,
        )
        .expect("the frame is answered");
    assert_eq!(
        end,
        End::Outcome(
            p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::No,
            },
            Some("upstream address missing".to_string())
        ),
        "core's resolved names are the only addresses"
    );
    settled(100);
    assert_eq!(f.accepts(), 0, "no name, no socket");
}

/// A frame whose deadline has gone ends by itself, before the stamp is
/// read or a socket opens: as every other port cuts its late frames, so
/// does the mint.
#[test]
fn a_frame_whose_deadline_is_gone_is_cut_before_the_dial() {
    let (up, f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let got = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(1));
    assert_eq!(
        got.err(),
        Some(p::Outcome::Unavailable {
            why: p::Passing::Timeout,
            sent: p::Sent::No,
        }),
        "a gone deadline ends the frame itself"
    );
    settled(100);
    assert_eq!(f.accepts(), 0, "a cut frame never dials");
}

/// A host with no repository of its own mints nothing: the answer's one
/// repository is compared against the factory's, and without one there
/// is nothing to compare it with.
#[test]
fn a_host_without_a_repository_mints_nothing() {
    let (up, _f) = Loopback::start(vec![good_answer(false)]);
    let rig = Rig::start(Some(up), None);
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(UNTIL))
        .expect("the frame is answered");
    assert_eq!(
        end,
        End::Outcome(
            p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::Maybe,
            },
            Some("mint failed".to_string())
        ),
        "no repository of ours, no mint of theirs"
    );
    let lines = rig.lines();
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("PLANTED") && !l.contains("ghs-")),
        "the refused answer's bytes are no line's: {lines:?}"
    );
}

// --- the direct path -------------------------------------------------------

/// Without an upstream the mint ends unavailable with nothing sent, the
/// refusal the port's own wire gives with no upstream, and the host is
/// otherwise the same host: no line is logged of a mint that never left,
/// and a handle still opens on the very socket.
#[test]
fn the_direct_path_refuses_the_mint_with_nothing_sent() {
    let rig = Rig::start(None, Some(REPO));
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(UNTIL))
        .expect("the frame is answered");
    assert_eq!(
        end,
        End::Outcome(
            p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::No,
            },
            None
        ),
        "the direct path's named refusal"
    );
    assert!(rig.lines().is_empty(), "a mint that left made no line");
    let mut conn = Connection::connect(&rig.sock, Socket::Cycle).expect("the host is up");
    let by = encode(&full()).expect("the actor encodes");
    let end = conn
        .call(
            Port::Tickets,
            "open",
            vec![
                ("by".to_string(), by),
                ("caller".to_string(), Item::Text(C.as_str().to_string())),
            ],
            None,
            None,
            &mut |_| None,
        )
        .expect("the frame is answered");
    assert!(
        matches!(end, End::Answer(Item::Int(_))),
        "every other frame is untouched: {end:?}"
    );
}

/// The mint needs no lent token and no open: the same frame with no
/// token handle and no handle answered is what the laws above all ran,
/// and a second mint on the very same frame answers again.
#[test]
fn the_mint_needs_no_lent_token() {
    let (up, f) = Loopback::start(vec![good_answer(false), good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    for _ in 0..2 {
        let end = mint_frame(&rig.sock, Socket::Console, false, Vec::new(), Some(UNTIL))
            .expect("the frame is answered");
        assert_eq!(
            token_of(&end),
            Some((TOKEN.to_string(), MINTED)),
            "no lender was asked"
        );
    }
    assert_eq!(f.accepts(), 2);
}

// --- the bound's ceiling, the frame's deadline, and the cap ----------

/// No frame on either socket can get a bound wider than the writable
/// cycle table: the table's words alone go upstream, whatever names and
/// levels the frame brings beside them, at either of the two asks.
#[test]
fn no_frame_asks_wider_than_the_writable_cycle_table() {
    let rank = |level: &str| match level {
        "read" => 1,
        "write" => 2,
        _ => 9,
    };
    for socket in [Socket::Cycle, Socket::Console] {
        for read_only in [false, true] {
            let (up, f) = Loopback::start(vec![good_answer(read_only)]);
            let rig = Rig::start(Some(up), Some(REPO));
            let extra = vec![(
                "permissions".to_string(),
                levels(&[
                    ("contents", "write"),
                    ("actions", "write"),
                    ("admin", "write"),
                    ("pull_requests", "write"),
                ]),
            )];
            let end = mint_frame(&rig.sock, socket, read_only, extra, Some(UNTIL))
                .expect("the frame is answered");
            assert!(
                token_of(&end).is_some(),
                "a wider ask in the frame is no refusal: {end:?}"
            );
            let saw = f.only_request();
            assert!(
                !saw.contains("admin") && !saw.contains("actions"),
                "the frame's own entries crossed nowhere: {saw}"
            );
            let line = saw
                .lines()
                .find(|l| l.starts_with("tehas-permissions: "))
                .expect("the mint names its bound");
            assert_eq!(
                line,
                format!("tehas-permissions: {}", bound_words(read_only)),
                "the asked table's words alone, {socket:?} read_only {read_only}: {saw}"
            );
            for pair in line["tehas-permissions: ".len()..].split_whitespace() {
                let (name, level) = pair.split_once(':').expect("a name and a level");
                assert!(
                    Caller::Cycle
                        .permissions(false)
                        .iter()
                        .any(|(n, a)| *n == name && rank(level) <= rank(a)),
                    "nothing crossed beyond the writable table: {pair}, {socket:?} read_only {read_only}"
                );
            }
        }
    }
}

/// A frame that names a deadline far past the host's own request limit
/// is bounded by the limit, as every other served call: the request
/// leaves with a deadline the host itself set, the frame answers, and
/// the host stands to serve again: a far number in a frame neither
/// overflows the clock nor holds the host.
#[test]
fn a_frame_deadline_far_ahead_is_capped_by_the_host() {
    let (up, f) = Loopback::start(vec![good_answer(false), good_answer(false)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(i64::MAX))
        .expect("a far deadline is no refusal");
    assert!(token_of(&end).is_some(), "the capped frame still mints");
    let saw = f.only_request();
    assert!(
        deadline_capped(&saw),
        "the host's own request limit bounds the deadline: {saw}"
    );
    let again = mint_frame(
        &rig.sock,
        Socket::Console,
        false,
        Vec::new(),
        Some(i64::MAX),
    )
    .expect("the host serves on after a far frame");
    assert!(token_of(&again).is_some(), "and mints again");
}

/// An answer past the cap leaves the mint's own named cause on the host
/// too: the end names it, the told line says only that, and no byte of
/// the body reaches the end or a line.
#[test]
fn an_answer_past_the_cap_tells_the_mints_own_cause() {
    let fat = mint_body(&format!("PLANTED{}", "a".repeat(17 << 20)), FUTURE, false);
    let (up, f) = Loopback::start(vec![answer_bytes(200, &[], &fat)]);
    let rig = Rig::start(Some(up), Some(REPO));
    let end = mint_frame(&rig.sock, Socket::Cycle, false, Vec::new(), Some(UNTIL))
        .expect("the frame is answered");
    assert_eq!(
        end,
        End::Outcome(
            p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::Maybe,
            },
            Some("mint failed".to_string())
        ),
        "a past-cap answer ends as the mint's own cause"
    );
    assert_eq!(
        rig.lines(),
        vec!["mint: mint failed".to_string()],
        "the told line names the cause alone"
    );
    let lines = rig.lines();
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("PLANTED") && !l.contains("ghs-")),
        "no byte of the body is a line's: {lines:?}"
    );
    assert_eq!(f.accepts(), 1, "the answer came, and was refused whole");
}
