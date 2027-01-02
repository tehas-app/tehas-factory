//! The laws of the client toward an upstream: its settings and
//! credentials, read at start and failing closed, the client it builds,
//! read back, and the wire against a fake upstream on loopback.

use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::{DistinguishedName, HandshakeKind, ServerConfig, ServerConnection, StreamOwned};
use tehas_adapter_api::bindings::tehas::adapter::http::{
    Error as WError, Host as _, Outbound, Rule,
};
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Grant, Limits, Origin, Route};
use tehas_adapter_api::http::wire::{
    Cause, Decision, Fault, Incoming, Keys, Outgoing, Stamp, Wire,
};
use tehas_adapter_api::http::Gate;
use tehas_core::testing::processor_time;
use tehas_ports::{At, Secret, Sent, Token};

use crate::egress::direct::Direct;

use super::*;

mod narrow_laws;

/// A fixture of `tests/fixtures/upstream`, made by its `make.sh`.
fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/upstream")
        .join(name);
    fs::read(&path).unwrap_or_else(|_| panic!("the fixture {name} reads"))
}

/// A fixture's pin, as the setting writes it.
fn spki(name: &str) -> String {
    String::from_utf8(fixture(&format!("{name}.spki")))
        .expect("a pin is text")
        .trim()
        .to_string()
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A directory of a law, removed when the law lets go of it.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp() -> Temp {
    let dir = std::env::temp_dir().join(format!(
        "egress-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("a temporary directory");
    Temp(dir)
}

/// A credentials directory holding `cert` and `key` under the ids the
/// unit loads them by.
fn credentials(cert: &[u8], key: &[u8]) -> Temp {
    let dir = temp();
    fs::write(dir.0.join(CERT), cert).expect("the certificate is written");
    fs::write(dir.0.join(KEY), key).expect("the key is written");
    dir
}

/// The settings of a host sending through `url`, pinning `pins`, with
/// its credentials in `dir`.
fn settings(url: &str, pins: &str, dir: &Path) -> impl Fn(&str) -> Option<String> {
    let (url, pins, dir) = (url.to_string(), pins.to_string(), dir.display().to_string());
    move |name: &str| match name {
        UPSTREAM => Some(url.clone()),
        UPSTREAM_SPKI => Some(pins.clone()),
        CREDENTIALS => Some(dir.clone()),
        _ => None,
    }
}

/// The client's own credentials: the long lived certificate and its key.
fn long() -> Temp {
    credentials(&fixture("client-long.pem"), &fixture("client-long-key.pem"))
}

/// A second pin, 64 lower case hex digits, for the tables.
const PIN_B: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

include!("examples.rs");

/// Every example of `setting` through the host's load, the other setting
/// at a value it takes and the credentials whole: taken or refused as the
/// table says, and a refusal names the setting and never echoes the
/// value.
fn examples_of(setting: &str) {
    let dir = long();
    for (name, value, taken) in EXAMPLES.iter().filter(|(n, _, _)| *n == setting) {
        let (url, pins) = if *name == UPSTREAM {
            (*value, PIN_A)
        } else {
            ("https://upstream.test", *value)
        };
        let got = load(&settings(url, pins, &dir.0));
        if *taken {
            let up = got
                .unwrap_or_else(|why| panic!("{name} {value:?} is taken, not refused: {why}"))
                .unwrap_or_else(|| panic!("{name} {value:?} names an upstream"));
            assert!(!up.0.host.is_empty(), "{value:?}");
        } else {
            let why = got.expect_err(&format!("{name} {value:?} is refused"));
            assert!(
                why.contains(name),
                "{value:?}: the refusal names {name}: {why}"
            );
            // The pins and the credentials are whole, so a refused upstream
            // is refused by its form, and by nothing the client does later.
            if *name == UPSTREAM {
                assert_eq!(authority(value), None, "{value:?}: its form is refused");
            }
            let value = value.trim();
            if value.len() > 8 {
                assert!(
                    !why.contains(value),
                    "{value:?}: the refusal echoes it: {why}"
                );
            }
        }
    }
}

/// Unset, empty or `direct` exactly: the direct path, and nothing more
/// is read, so neither the pins nor the credentials, here both garbage,
/// stop it. A value with spaces is no direct path: the examples refuse it.
#[test]
fn an_unset_empty_or_direct_upstream_reads_nothing_more() {
    for value in [None, Some(""), Some("direct")] {
        let asked = std::cell::RefCell::new(Vec::new());
        let lookup = |name: &str| {
            asked.borrow_mut().push(name.to_string());
            match name {
                UPSTREAM => value.map(str::to_string),
                UPSTREAM_SPKI => Some("not a pin".to_string()),
                CREDENTIALS => Some("relative/nowhere".to_string()),
                _ => None,
            }
        };
        let got = load(&lookup).expect("the direct path loads");
        assert!(got.is_none(), "{value:?} is the direct path");
        assert_eq!(*asked.borrow(), vec![UPSTREAM.to_string()], "{value:?}");
    }
}

/// The upstream setting is `https://`, a lower case name and an optional
/// port: no path, not even `/`, no query, fragment, user, address
/// literal, sign or leading zero.
#[test]
fn the_upstream_url_takes_host_and_port_alone() {
    examples_of(UPSTREAM);
    let dir = long();
    for (url, host, port, authority) in [
        (
            "https://upstream.test",
            "upstream.test",
            443,
            "upstream.test",
        ),
        (
            "https://upstream.test:443",
            "upstream.test",
            443,
            "upstream.test",
        ),
        (
            "https://upstream.test:8443",
            "upstream.test",
            8443,
            "upstream.test:8443",
        ),
    ] {
        let up = load(&settings(url, PIN_A, &dir.0))
            .expect("taken")
            .expect("an upstream");
        assert_eq!(
            (up.0.host.as_str(), up.0.port, up.0.authority.as_str()),
            (host, port, authority),
            "{url}"
        );
    }
}

/// The stamp and the host read the upstream setting as one: the yardstick
/// is the host's own reading, [`load`], the function that decides whether
/// this host is direct or dials an upstream, and on what host. Every form
/// the setting can take: where the host reads no upstream the stamp
/// stands aside; where it reads one the stamp takes the upstream path
/// and resolves the very name the client dials (its authority, not a
/// second copy of the setting); where the host stops on a form the stamp
/// still holds its calls upstream, never direct. The two readings never
/// part towards the wire.
#[test]
fn the_stamp_and_the_host_read_the_upstream_setting_as_one() {
    use tehas_adapter_api::site::Lender as _;
    use tehas_adapter_api::sockets::Socket;
    use tehas_adapter_api::stamp;
    let held = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7));
    let forms: Vec<(&str, Option<&str>)> = vec![
        ("unset", None),
        ("empty", Some("")),
        ("direct", Some("direct")),
        ("capitals", Some("Direct")),
        ("padded", Some(" direct")),
        ("https host", Some("https://h.example")),
        ("trailing slash", Some("https://h.example/")),
        ("with port", Some("https://h.example:8443")),
        ("port 0", Some("https://h.example:0")),
        ("leading zero port", Some("https://h.example:0443")),
        ("port over all", Some("https://h.example:65536")),
        ("last port", Some("https://h.example:65535")),
        ("plain http", Some("http://h.example")),
        ("surrounded", Some("  https://h.example  ")),
        ("address literal", Some("https://192.0.2.1")),
    ];
    for (what, form) in forms {
        let creds = long();
        let inner = settings("https://unused.example", PIN_A, &creds.0);
        let lookup = |name: &str| match name {
            UPSTREAM => form.map(str::to_string),
            _ => inner(name),
        };
        let stamping = || {
            stamp::Stamped::of(
                Socket::PluginGate,
                &lookup,
                Some(std::sync::Arc::new(move |_| vec![held])),
            )
        };
        match load(&lookup) {
            Ok(None) => assert!(
                stamp::lender(Socket::PluginGate, &lookup).is_none(),
                "{what}: the host reads no upstream, so the stamp stands aside"
            ),
            Ok(Some(up)) => {
                let keys = stamping()
                    .unwrap_or_else(|| panic!("{what}: the stamp takes the upstream path"));
                assert_eq!(
                    keys.resolved(None),
                    vec![(up.0.host.clone(), vec![held])],
                    "{what}: the stamp dials the host the client dials"
                );
            }
            Err(why) => assert!(
                stamping().is_some(),
                "{what}: the host stops on this form ({why}), so the stamp must hold its calls upstream, never take them direct"
            ),
        }
    }
}

/// The pinned keys are one or two sha256 in lower case hex, split by one
/// space, no two equal.
#[test]
fn the_spki_set_is_one_or_two_lower_hex_pins() {
    examples_of(UPSTREAM_SPKI);
    let dir = long();
    let both = format!("{PIN_A} {PIN_B}");
    let up = load(&settings("https://upstream.test", &both, &dir.0))
        .expect("taken")
        .expect("an upstream");
    assert_eq!(up.0.pins.len(), 2);
    assert_eq!(hex(&up.0.pins[0]), PIN_A);
    assert_eq!(hex(&up.0.pins[1]), PIN_B);
}

/// An upstream needs its pinned keys: without them the host stops.
#[test]
fn an_upstream_without_its_spki_stops() {
    let dir = long();
    let inner = settings("https://upstream.test", PIN_A, &dir.0);
    let lookup = |name: &str| (name != UPSTREAM_SPKI).then(|| inner(name)).flatten();
    let why = load(&lookup).expect_err("no pins, no upstream");
    assert!(why.contains(UPSTREAM_SPKI), "{why}");
}

/// The text a planted key carries, which no refusal may hold.
const PLANTED: &str = "PLANTED-KEY-BYTES";

/// A missing or malformed client certificate or key stops the host at
/// start: no directory, no certificate, no key, an empty one, a pair
/// that does not match, a link, a file past its cap, and text that is no
/// PEM. Each refusal names the credential, and none holds its bytes.
#[test]
fn a_missing_or_malformed_client_credential_stops_at_start() {
    let cert = fixture("client-long.pem");
    let key = fixture("client-long-key.pem");
    let planted = format!("-----BEGIN PRIVATE KEY-----\n{PLANTED}\n-----END PRIVATE KEY-----\n");
    let planted_cert =
        format!("-----BEGIN CERTIFICATE-----\n{PLANTED}\n-----END CERTIFICATE-----\n");
    let mut cases: Vec<(&str, Temp, &str)> = Vec::new();
    let only_key = temp();
    fs::write(only_key.0.join(KEY), &key).expect("written");
    cases.push(("no certificate", only_key, CERT));
    let only_cert = temp();
    fs::write(only_cert.0.join(CERT), &cert).expect("written");
    cases.push(("no key", only_cert, KEY));
    cases.push(("an empty certificate", credentials(b"", &key), CERT));
    cases.push(("an empty key", credentials(&cert, b""), KEY));
    cases.push((
        "a key of another certificate",
        credentials(&cert, &fixture("client-mismatch-key.pem")),
        KEY,
    ));
    cases.push((
        "a key that is no PEM",
        credentials(&cert, planted.as_bytes()),
        KEY,
    ));
    cases.push((
        "a certificate that is no PEM",
        credentials(planted_cert.as_bytes(), &key),
        CERT,
    ));
    cases.push((
        "a certificate with no certificate in it",
        credentials(&key, &key),
        CERT,
    ));
    let mut big = key.clone();
    big.resize((KEY_MAX + 1) as usize, b'\n');
    cases.push(("a key past its cap", credentials(&cert, &big), KEY));
    let linked = temp();
    let real = linked.0.join("real.key");
    fs::write(&real, &key).expect("written");
    fs::write(linked.0.join(CERT), &cert).expect("written");
    std::os::unix::fs::symlink(&real, linked.0.join(KEY)).expect("linked");
    cases.push(("a key through a link", linked, KEY));
    let dir_key = temp();
    fs::write(dir_key.0.join(CERT), &cert).expect("written");
    fs::create_dir(dir_key.0.join(KEY)).expect("a directory");
    cases.push(("a key that is a directory", dir_key, KEY));
    for (what, dir, id) in &cases {
        let why = load(&settings("https://upstream.test", PIN_A, &dir.0))
            .expect_err(&format!("{what} stops the host"));
        assert!(why.contains(id), "{what}: the refusal names {id}: {why}");
        assert!(!why.contains(PLANTED), "{what}: {why}");
        assert!(!why.contains("BEGIN"), "{what}: {why}");
    }
    // No directory at all, or one that is no absolute path.
    let dir = long();
    let inner = settings("https://upstream.test", PIN_A, &dir.0);
    let none = |name: &str| (name != CREDENTIALS).then(|| inner(name)).flatten();
    let why = load(&none).expect_err("no credentials, no upstream");
    assert!(why.contains(CREDENTIALS), "{why}");
    let relative = settings("https://upstream.test", PIN_A, Path::new("creds"));
    let why = load(&relative).expect_err("a relative directory is none");
    assert!(why.contains(CREDENTIALS), "{why}");
    // And the whole credentials, at last, are taken.
    let up = load(&settings("https://upstream.test", PIN_A, &dir.0)).expect("taken");
    assert!(up.is_some());
}

/// The key reaches no refusal and no `Debug`: the upstream's `Debug`
/// names its host, port and pins alone, and so does the host's config.
#[test]
fn no_error_and_no_debug_holds_the_key() {
    let dir = long();
    let both = format!("{PIN_A} {PIN_B}");
    let up = load(&settings("https://upstream.test:8443", &both, &dir.0))
        .expect("taken")
        .expect("an upstream");
    let text = format!("{up:?} {up:#?}");
    assert!(text.contains("upstream.test"), "{text}");
    assert!(text.contains("8443"), "{text}");
    assert!(text.contains(PIN_A) && text.contains(PIN_B), "{text}");
    let key = String::from_utf8(fixture("client-long-key.pem")).expect("PEM is text");
    let cert = String::from_utf8(fixture("client-long.pem")).expect("PEM is text");
    for line in key.lines().chain(cert.lines()).filter(|l| l.len() > 8) {
        assert!(!text.contains(line), "the Debug holds a credential's line");
    }
    assert!(!text.contains("PRIVATE"), "{text}");
    // A pair that does not match names both credentials, and neither's
    // bytes.
    let bad = credentials(
        &fixture("client-long.pem"),
        &fixture("client-short-key.pem"),
    );
    let why = load(&settings("https://upstream.test", PIN_A, &bad.0)).expect_err("no pair");
    assert!(why.contains(CERT) && why.contains(KEY), "{why}");
    for line in key.lines().filter(|l| l.len() > 8) {
        assert!(!why.contains(line), "{why}");
    }
}

/// The client the module builds, read back: TLS 1.3 and 1.2 alone, the
/// upstream's nine AEAD suites in order, ALPN `http/1.1` alone, no early
/// data, no resumption, SNI on, the extended master secret required, no
/// key log and no secret extraction, the client certificate present, and
/// the limits of a request and its answer.
#[test]
fn the_built_client_reads_back_its_settings() {
    let dir = long();
    let up = load(&settings("https://upstream.test", PIN_A, &dir.0))
        .expect("taken")
        .expect("an upstream");
    let tls = &up.0.tls;
    let text = format!("{tls:?}");
    assert!(
        text.contains("versions: [TLSv1_2, TLSv1_3]")
            || text.contains("versions: [TLSv1_3, TLSv1_2]"),
        "the versions are 1.3 and 1.2 alone: {text}"
    );
    let suites: Vec<String> = tls
        .crypto_provider()
        .cipher_suites
        .iter()
        .map(|s| format!("{:?}", s.suite()))
        .collect();
    assert_eq!(
        suites,
        [
            "TLS13_AES_256_GCM_SHA384",
            "TLS13_AES_128_GCM_SHA256",
            "TLS13_CHACHA20_POLY1305_SHA256",
            "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
            "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
            "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256",
            "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
            "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
            "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256",
        ]
    );
    assert_eq!(tls.alpn_protocols, vec![b"http/1.1".to_vec()]);
    assert!(!tls.enable_early_data);
    let resumption = format!("{:?}", tls.resumption);
    assert!(
        resumption.contains("NoClientSessionStorage") && resumption.contains("Disabled"),
        "no session is kept or resumed: {resumption}"
    );
    assert!(tls.enable_sni);
    assert!(tls.require_ems);
    assert!(!tls.key_log.will_log("CLIENT_RANDOM"));
    assert!(!tls.enable_secret_extraction);
    assert!(tls.client_auth_cert_resolver.has_certs());
    assert_eq!(HEAD_MAX, 64 << 10);
    assert_eq!(HEADERS_MAX, 100);
    assert_eq!(CONNECT_MAX, Duration::from_secs(5));
    assert_eq!(REQUEST_MAX, 4 << 20);
    assert_eq!(ALPN, b"http/1.1");
}

/// A client certificate outside its dates at start does not stop the
/// host: the upstream loads and every call holds (the laws of the wire).
#[test]
fn a_client_certificate_outside_its_dates_loads() {
    let short = credentials(
        &fixture("client-short.pem"),
        &fixture("client-short-key.pem"),
    );
    let up = load(&settings("https://upstream.test", PIN_A, &short.0))
        .expect("an expired certificate is no stop")
        .expect("an upstream");
    assert!(up.0.in_dates(), "today it is within its dates");
    let late = build(
        "upstream.test".to_string(),
        HTTPS_PORT,
        vec![[0; 32]],
        &fixture("client-short.pem"),
        &fixture("client-short-key.pem"),
        year_2200,
    )
    .expect("it builds");
    assert!(!late.0.in_dates(), "in 2200 it is past its dates");
}

/// A clock that reads the year 2200: the short lived certificates are
/// past their dates and the long lived ones within them.
fn year_2200() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(7_258_118_400)
}

/// The upstream's name in the laws, as the setting and core both write it.
pub(crate) const NAME: &str = "upstream.test";

/// The answers the laws' upstream gives, by name: a status is never
/// written as a number in a law.
const FINE: u16 = 200;
const EMPTY: u16 = 204;
const FOUND: u16 = 302;
const UNCHANGED: u16 = 304;
const FORM: u16 = 400;
const DESTINATION: u16 = 403;
const GATEWAY: u16 = 502;
pub(crate) const UNSERVED: u16 = 503;
const LATE: u16 = 504;
const GOING: u16 = 100;
const SWITCH: u16 = 101;

/// The loopback address the fake upstream listens on.
pub(crate) const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// A fixture's pin, as the verifier keeps it.
fn pin(name: &str) -> [u8; 32] {
    pins(&spki(name)).expect("a fixture's pin reads")[0]
}

/// A clock that reads today.
pub(crate) fn today() -> SystemTime {
    SystemTime::now()
}

/// The upstream of the laws: `NAME` on `port`, pinning the keys of the
/// fixtures `pinned`, the factory's client certificate the fixture
/// `client`, its dates read by `clock`.
pub(crate) fn upstream_on(
    port: u16,
    pinned: &[&str],
    client: &str,
    clock: fn() -> SystemTime,
) -> Upstream {
    build(
        NAME.to_string(),
        port,
        pinned.iter().map(|p| pin(p)).collect(),
        &fixture(&format!("{client}.pem")),
        &fixture(&format!("{client}-key.pem")),
        clock,
    )
    .expect("the laws' upstream builds")
}

/// A test only verifier of the factory's client certificate, in the
/// upstream's own shape: one of the pinned keys, or the handshake fails.
#[derive(Debug)]
struct ClientPins(Vec<[u8; 32]>, WebPkiSupportedAlgorithms);

impl ClientCertVerifier for ClientPins {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        match leaf_of(end_entity) {
            Some((pin, _)) if self.0.contains(&pin) => Ok(ClientCertVerified::assertion()),
            _ => Err(Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.1)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.1)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.supported_schemes()
    }
}

/// How the fake upstream's TLS is set.
#[derive(Clone, Copy)]
pub(crate) struct Side {
    /// The fixture of its certificate and key.
    cert: &'static str,
    /// TLS 1.2 alone, or 1.3 and 1.2.
    tls12_only: bool,
    /// Whether it picks `http/1.1`.
    alpn: bool,
    /// Whether it issues tickets and takes early data.
    tickets: bool,
    /// The fixture whose key signs its handshake, where that is not the
    /// key of its certificate: a server that copied a certificate.
    signer: Option<&'static str>,
}

/// The upstream on key a, as it is set.
pub(crate) const A: Side = Side {
    cert: "upstream-a",
    tls12_only: false,
    alpn: true,
    tickets: false,
    signer: None,
};

/// A server's certificate and a key that is not its own, given as they
/// are: no check that the two are a pair.
#[derive(Debug)]
struct Copied(Arc<CertifiedKey>);

impl ResolvesServerCert for Copied {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

fn server_tls(side: Side) -> Arc<ServerConfig> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let versions: &[&'static rustls::SupportedProtocolVersion] = if side.tls12_only {
        &[&rustls::version::TLS12]
    } else {
        &[&rustls::version::TLS13, &rustls::version::TLS12]
    };
    let chain = CertificateDer::pem_slice_iter(&fixture(&format!("{}.pem", side.cert)))
        .collect::<Result<Vec<_>, _>>()
        .expect("a certificate");
    let key =
        PrivateKeyDer::from_pem_slice(&fixture(&format!("{}-key.pem", side.cert))).expect("a key");
    let clients = Arc::new(ClientPins(
        vec![pin("client-long"), pin("client-short")],
        provider.signature_verification_algorithms,
    ));
    let builder = ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(versions)
        .expect("the versions")
        .with_client_cert_verifier(clients);
    let mut tls = match side.signer {
        None => builder
            .with_single_cert(chain, key)
            .expect("the server's certificate"),
        Some(signer) => {
            let other = PrivateKeyDer::from_pem_slice(&fixture(&format!("{signer}-key.pem")))
                .expect("a key");
            let signing = provider
                .key_provider
                .load_private_key(other)
                .expect("a signing key");
            builder.with_cert_resolver(Arc::new(Copied(Arc::new(CertifiedKey::new(
                chain, signing,
            )))))
        }
    };
    if side.alpn {
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    }
    if side.tickets {
        tls.ticketer = aws_lc_rs::Ticketer::new().expect("a ticketer");
        tls.send_tls13_tickets = 2;
        tls.max_early_data_size = 16 << 10;
    }
    Arc::new(tls)
}

/// What the fake upstream does once it has read a request.
#[derive(Clone)]
pub(crate) enum Act {
    /// Answers these bytes and closes.
    Answer(Vec<u8>),
    /// Answers these bytes one at a time, this far apart.
    Slow(Vec<u8>, Duration),
    /// Resets the connection.
    Reset,
    /// Answers these bytes, lets them reach the client, then resets the
    /// connection without closing its record neatly: the head and the
    /// bytes it sent came, the answer did not end.
    AnswerThenReset(Vec<u8>),
    /// Answers these bytes again and again, until the client lets go.
    Flood(Vec<u8>),
    /// Answers `permissions` on this status to a request of the scope word
    /// `cycle-lend`, and `FINE` to any other.
    ByWord(u16),
}

/// One connection the fake upstream took: the bytes it read off the
/// socket, the ClientHello first; the request it decrypted; and the kind
/// of its handshake, where one finished.
#[derive(Clone, Default)]
struct Conn {
    raw: Vec<u8>,
    plain: Vec<u8>,
    kind: Option<HandshakeKind>,
}

/// The fake upstream: a loopback listener, and what it saw.
pub(crate) struct Fake {
    pub(crate) port: u16,
    accepts: Arc<AtomicU32>,
    conns: Arc<Mutex<Vec<Arc<Mutex<Conn>>>>>,
}

impl Fake {
    pub(crate) fn accepts(&self) -> u32 {
        self.accepts.load(Ordering::SeqCst)
    }

    /// The connections it took, as each stands now.
    fn conns(&self) -> Vec<Conn> {
        // A connection's thread may still be closing: wait for it a little.
        std::thread::sleep(Duration::from_millis(100));
        self.conns
            .lock()
            .expect("one lock")
            .iter()
            .map(|c| c.lock().expect("one lock").clone())
            .collect()
    }

    /// The application bytes it read, over every connection.
    pub(crate) fn plain(&self) -> Vec<u8> {
        self.conns().into_iter().flat_map(|c| c.plain).collect()
    }
}

/// A socket that keeps every byte read off it.
struct Tap {
    tcp: TcpStream,
    conn: Arc<Mutex<Conn>>,
}

impl Read for Tap {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.tcp.read(buf)?;
        self.conn
            .lock()
            .expect("one lock")
            .raw
            .extend_from_slice(&buf[..n]);
        Ok(n)
    }
}

impl Write for Tap {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.tcp.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.tcp.flush()
    }
}

/// The end of a request's head in `bytes`, and the length of its body.
fn request_end(bytes: &[u8]) -> Option<usize> {
    let end = bytes.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "))
        .and_then(|n| n.trim().parse::<usize>().ok())
        .unwrap_or(0);
    Some(end + length)
}

/// A fake upstream on `HERE` and a port of its own, set as `side`, that
/// takes one connection per act and answers each by it.
pub(crate) fn fake(side: Side, acts: Vec<Act>) -> Fake {
    let listener = TcpListener::bind((HERE, 0)).expect("a loopback port");
    fake_on(listener, side, acts)
}

fn fake_on(listener: TcpListener, side: Side, acts: Vec<Act>) -> Fake {
    let port = listener.local_addr().expect("an address").port();
    let tls = server_tls(side);
    let accepts = Arc::new(AtomicU32::new(0));
    let conns: Arc<Mutex<Vec<Arc<Mutex<Conn>>>>> = Arc::new(Mutex::new(Vec::new()));
    let (counted, kept) = (accepts.clone(), conns.clone());
    std::thread::spawn(move || {
        for act in acts {
            let Ok((tcp, _)) = listener.accept() else {
                return;
            };
            counted.fetch_add(1, Ordering::SeqCst);
            let conn = Arc::new(Mutex::new(Conn::default()));
            kept.lock().expect("one lock").push(conn.clone());
            let tls = tls.clone();
            std::thread::spawn(move || serve(tcp, tls, act, conn));
        }
    });
    Fake {
        port,
        accepts,
        conns,
    }
}

fn serve(tcp: TcpStream, tls: Arc<ServerConfig>, act: Act, conn: Arc<Mutex<Conn>>) {
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(server) = ServerConnection::new(tls) else {
        return;
    };
    let mut stream = StreamOwned::new(
        server,
        Tap {
            tcp,
            conn: conn.clone(),
        },
    );
    let mut plain: Vec<u8> = Vec::new();
    let mut buf = [0u8; 16 << 10];
    loop {
        if request_end(&plain).is_some_and(|end| plain.len() >= end) {
            break;
        }
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                plain.extend_from_slice(&buf[..n]);
                conn.lock().expect("one lock").plain = plain.clone();
            }
        }
    }
    conn.lock().expect("one lock").kind = stream.conn.handshake_kind();
    match act {
        Act::Answer(bytes) => {
            let _ = stream.write_all(&bytes);
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
        Act::Slow(bytes, gap) => {
            for b in bytes {
                if stream
                    .write_all(&[b])
                    .and_then(|()| stream.flush())
                    .is_err()
                {
                    return;
                }
                std::thread::sleep(gap);
            }
        }
        Act::Flood(bytes) => {
            while stream
                .write_all(&bytes)
                .and_then(|()| stream.flush())
                .is_ok()
            {}
        }
        Act::ByWord(status) => {
            let asked = String::from_utf8_lossy(&plain).to_lowercase();
            let bytes = if asked.contains("tehas-scope: cycle-lend\r\n") {
                answer_bytes(status, &[("tehas-upstream-error", "permissions")], b"")
            } else {
                answer_bytes(FINE, &[], b"")
            };
            let _ = stream.write_all(&bytes);
            stream.conn.send_close_notify();
            let _ = stream.flush();
        }
        Act::Reset => {
            let _ = rustix::net::sockopt::set_socket_linger(&stream.sock.tcp, Some(Duration::ZERO));
        }
        Act::AnswerThenReset(bytes) => {
            let _ = stream.write_all(&bytes);
            let _ = stream.flush();
            // The reset waits for the bytes to reach the client: an
            // answer that broke mid body, not one that never came.
            std::thread::sleep(Duration::from_millis(200));
            let _ = rustix::net::sockopt::set_socket_linger(&stream.sock.tcp, Some(Duration::ZERO));
        }
    }
}

/// An answer of `status` with `headers` and `body`, framed by its length.
pub(crate) fn answer_bytes(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} x\r\n").into_bytes();
    for (k, v) in headers {
        out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    out.extend_from_slice(format!("content-length: {}\r\n\r\n", body.len()).as_bytes());
    out.extend_from_slice(body);
    out
}

/// A plain answer of `FINE`.
fn fine() -> Act {
    Act::Answer(answer_bytes(
        FINE,
        &[("content-type", "text/plain")],
        b"fine",
    ))
}

/// One request as a law writes it; the wire's `Outgoing` is made of it.
#[derive(Clone)]
struct Spec {
    method: &'static str,
    url: String,
    headers: Vec<(String, String)>,
    /// The person's token, in the class `Person`.
    token: Option<String>,
    body: Option<Vec<u8>>,
    /// How long the wire may take.
    wait: Duration,
    answer: u32,
    class: Credential,
    call: String,
    /// The wall clock deadline; `wait` from now where None.
    until: Option<SystemTime>,
    request: Option<[u8; 16]>,
    bound: Option<Vec<(String, String)>>,
    narrower: Option<Vec<(String, String)>>,
    resolved: Vec<(String, Vec<IpAddr>)>,
}

/// A GET of no credential, resolved to the fake upstream on `HERE`.
fn spec() -> Spec {
    Spec {
        method: "GET",
        url: "https://api.example.com/items".to_string(),
        headers: Vec::new(),
        token: None,
        body: None,
        wait: Duration::from_secs(10),
        answer: 1 << 20,
        class: Credential::None,
        call: "tickets.list".to_string(),
        until: None,
        request: Some(std::array::from_fn(|i| i as u8)),
        bound: None,
        narrower: None,
        resolved: vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])],
    }
}

/// `spec` sent through `up`.
fn send(up: &mut Upstream, spec: &Spec) -> Result<Incoming, Fault> {
    let url = spec.url.parse().expect("the law's URL parses");
    let token = spec
        .token
        .as_ref()
        .map(|t| Token::new(Secret::new(t.as_str()), At::new(i64::MAX / 2)));
    let out = Outgoing {
        origin: "api",
        method: spec.method,
        url: &url,
        headers: &spec.headers,
        credential: token.as_ref(),
        body: spec.body.as_deref(),
        deadline: Instant::now() + spec.wait,
        answer: spec.answer,
        class: spec.class,
        call: &spec.call,
        until: spec.until.unwrap_or_else(|| SystemTime::now() + spec.wait),
        request: spec.request.as_ref(),
        bound: spec.bound.as_deref(),
        narrower: spec.narrower.as_deref(),
        resolved: &spec.resolved,
    };
    up.send(&out)
}

/// What came back, its body as text.
fn body_of(got: &Incoming) -> String {
    String::from_utf8_lossy(&got.body).into_owned()
}

/// Keys that give the call a stamp, and keep every cause they are told.
struct FakeKeys {
    stamp: Stamp,
    failed: Vec<Cause>,
}

impl Keys for FakeKeys {
    fn factory(&mut self, _call: &str, _by: Instant) -> Option<Token> {
        None
    }
    fn secret_in(&self, _bytes: &[u8]) -> bool {
        false
    }
    fn longest_secret(&self) -> usize {
        0
    }
    fn stamp(&self) -> Stamp {
        self.stamp.clone()
    }
    fn failed(&mut self, cause: Cause) {
        self.failed.push(cause);
    }
}

/// A gate on `up`, with a call of no credential begun whose stamp
/// resolves the upstream's name to `HERE`: a GET of `/items` and a write
/// of `/items` on `https://api.example.com`.
fn gate_on(up: Upstream) -> Gate<Upstream, FakeKeys> {
    let grant = Grant::new(
        vec![Origin::new(
            "api",
            "https://api.example.com",
            false,
            &["GET", "POST"],
            Body::Bounded(4096),
        )
        .expect("an exact origin")],
        &[],
        &[],
    )
    .expect("the grant is kept");
    let route = |method: &str, write: bool| Route {
        origin: "api".to_string(),
        method: method.to_string(),
        path: "/items".to_string(),
        vars: Vec::new(),
        query: Vec::new(),
        body: write.then_some(1024),
        write,
        idempotent: !write,
        persisted: None,
    };
    let keys = FakeKeys {
        stamp: Stamp {
            request: Some([7; 16]),
            port: None,
            scope: None,
            resolved: vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])],
        },
        failed: Vec::new(),
    };
    let mut g = Gate::new(
        "adapter",
        "tehas-test",
        None,
        grant,
        Limits::default(),
        up,
        keys,
    );
    g.begin(
        Call {
            method: "tickets.list".to_string(),
            credential: Credential::None,
            routes: vec![route("GET", false), route("POST", true)],
            writes: 2,
        },
        Instant::now() + Duration::from_secs(30),
        None,
    )
    .expect("the call begins");
    g
}

fn outbound(method: &str) -> Outbound {
    Outbound {
        origin: "api".to_string(),
        method: method.to_string(),
        path: "/items".to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: (method == "POST").then(|| b"{}".to_vec()),
    }
}

fn last(g: &Gate<Upstream, FakeKeys>) -> Decision {
    g.records().last().expect("a record").decision
}

/// 5.2: either pin of a rotation's set is taken: the upstream on its
/// current key answers, and on its next key answers too.
#[test]
fn either_pin_of_the_set_is_taken() {
    for cert in ["upstream-a", "upstream-b"] {
        let f = fake(Side { cert, ..A }, vec![fine()]);
        let mut up = upstream_on(f.port, &["upstream-a", "upstream-b"], "client-long", today);
        let got = send(&mut up, &spec()).unwrap_or_else(|e| panic!("{cert} answers: {e:?}"));
        assert_eq!(got.status, FINE, "{cert}");
        assert_eq!(body_of(&got), "fine");
        assert_eq!(got.peer, Some(IpAddr::V4(HERE)));
    }
}

/// 5.2: an upstream that moved to its next key before the set named it
/// is held: the step came out of order.
#[test]
fn a_step_out_of_rotation_order_holds() {
    let f = fake(
        Side {
            cert: "upstream-b",
            ..A
        },
        vec![fine()],
    );
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)));
    assert!(f.plain().is_empty(), "no byte of the request left");
}

/// 5.2: a key in no pinned set holds the call before its first byte,
/// and through the gate the adapter is told unavailable, sent no, the
/// record says why and core is told the cause.
#[test]
fn a_wrong_pin_is_key_mismatch_sent_no() {
    let f = fake(
        Side {
            cert: "upstream-c",
            ..A
        },
        vec![fine(), fine()],
    );
    let mut up = upstream_on(f.port, &["upstream-a", "upstream-b"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)));
    let mut g = gate_on(up);
    let got = g.request(outbound("GET")).map(|_| ());
    assert_eq!(got, Err(WError::Unavailable(WSent::No)));
    assert_eq!(
        last(&g),
        Decision::Failed(Fault::Upstream(Sent::No, Cause::KeyMismatch))
    );
    assert_eq!(g.keys().failed, vec![Cause::KeyMismatch]);
    assert!(f.plain().is_empty(), "no application byte left");
}

/// 5.2: the pinned certificate is no secret, every handshake shows it; a
/// server that shows it and signs with a key not its own fails the
/// handshake's signature, on TLS 1.3 and on a server of TLS 1.2 alone,
/// and nothing of the request leaves.
#[test]
fn a_copied_certificate_without_its_key_is_key_mismatch_sent_no() {
    for tls12_only in [false, true] {
        let f = fake(
            Side {
                tls12_only,
                signer: Some("upstream-c"),
                ..A
            },
            vec![fine()],
        );
        let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
        let got = send(&mut up, &spec()).map(|_| ());
        assert_eq!(
            got,
            Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)),
            "TLS 1.2 alone: {tls12_only}"
        );
        assert_eq!(f.accepts(), 1, "the handshake was tried");
        assert!(f.plain().is_empty(), "no application byte left");
    }
}

/// A pinned key on a certificate for another name is refused: the pin
/// and the name are both the upstream's.
#[test]
fn a_pinned_key_for_another_name_is_refused() {
    let f = fake(
        Side {
            cert: "upstream-elsewhere",
            ..A
        },
        vec![fine()],
    );
    let mut up = upstream_on(f.port, &["upstream-elsewhere"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)));
    assert!(f.plain().is_empty());
}

/// The upstream's certificate past its dates is refused, though its key
/// is pinned.
#[test]
fn an_upstream_certificate_out_of_its_dates_is_refused() {
    let f = fake(
        Side {
            cert: "upstream-short",
            ..A
        },
        vec![fine()],
    );
    let mut up = upstream_on(f.port, &["upstream-short"], "client-long", year_2200);
    // The deadline on the same clock: an hour past 2200.
    let s = Spec {
        until: Some(year_2200() + Duration::from_secs(3600)),
        ..spec()
    };
    let got = send(&mut up, &s).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::KeyMismatch)));
    assert!(f.plain().is_empty());
}

/// 10.7: the factory's client certificate past its dates holds every
/// call before a connection is opened.
#[test]
fn an_expired_client_certificate_holds_before_connect() {
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-short", year_2200);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(
        got,
        Err(Fault::Upstream(Sent::No, Cause::CertificateExpired))
    );
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.accepts(), 0, "no connection was opened");
}

/// A client certificate the upstream does not pin is refused: under TLS
/// 1.3 the upstream says so after the client's last handshake message,
/// when the request may have left, and under TLS 1.2 before it.
#[test]
fn a_client_the_upstream_does_not_pin_is_refused() {
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-other", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(
        got,
        Err(Fault::Upstream(Sent::Maybe, Cause::CertificateRefused))
    );
    let f = fake(
        Side {
            tls12_only: true,
            ..A
        },
        vec![fine()],
    );
    let mut up = upstream_on(f.port, &["upstream-a"], "client-other", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(
        got,
        Err(Fault::Upstream(Sent::No, Cause::CertificateRefused))
    );
}

/// The extensions of a ClientHello, by type, from the first record of a
/// connection.
fn hello_of(raw: &[u8]) -> (Vec<u16>, Vec<(u16, Vec<u8>)>) {
    let take = |at: &mut usize, n: usize| {
        let out = raw[*at..*at + n].to_vec();
        *at += n;
        out
    };
    let u16_at = |b: &[u8]| u16::from_be_bytes([b[0], b[1]]);
    assert_eq!(raw[0], 0x16, "a handshake record");
    let mut at = 5 + 4 + 2 + 32;
    let session = take(&mut at, 1)[0] as usize;
    at += session;
    let n = u16_at(&take(&mut at, 2)) as usize;
    let suites = take(&mut at, n).chunks(2).map(u16_at).collect();
    let n = take(&mut at, 1)[0] as usize;
    at += n;
    let end = u16_at(&take(&mut at, 2)) as usize + at;
    let mut extensions = Vec::new();
    while at < end {
        let kind = u16_at(&take(&mut at, 2));
        let n = u16_at(&take(&mut at, 2)) as usize;
        extensions.push((kind, take(&mut at, n)));
    }
    (suites, extensions)
}

/// The client offers TLS 1.3 and 1.2 with the AEAD suites alone,
/// `http/1.1` alone, and the upstream's name; no early data and no key
/// of a session to resume.
#[test]
fn the_client_hello_offers_tls13_and_12_aead_and_http11_alone() {
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    send(&mut up, &spec()).expect("answered");
    let conns = f.conns();
    let (suites, extensions) = hello_of(&conns[0].raw);
    let offered: [u16; 10] = [
        0x1302, 0x1301, 0x1303, 0xc02c, 0xc02b, 0xcca9, 0xc030, 0xc02f, 0xcca8, 0x00ff,
    ];
    assert!(
        suites.iter().all(|s| offered.contains(s)),
        "only the nine AEAD suites: {suites:04x?}"
    );
    let ext = |kind: u16| {
        extensions
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, d)| d.clone())
    };
    assert_eq!(ext(43), Some(vec![4, 3, 4, 3, 3]), "TLS 1.3 and 1.2 alone");
    let mut alpn = vec![0, 9, 8];
    alpn.extend_from_slice(b"http/1.1");
    assert_eq!(ext(16), Some(alpn), "http/1.1 alone");
    let sni = ext(0).expect("the upstream's name");
    assert!(sni.ends_with(NAME.as_bytes()), "{sni:?}");
    assert_eq!(ext(42), None, "no early data");
    assert_eq!(ext(41), None, "no session's key");
}

/// No session is resumed, though the upstream issues tickets and takes
/// early data: the second handshake is as full as the first, and its
/// ClientHello offers no key of the first.
#[test]
fn no_session_is_resumed_and_no_early_data_is_sent() {
    let f = fake(Side { tickets: true, ..A }, vec![fine(), fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    send(&mut up, &spec()).expect("the first is answered");
    send(&mut up, &spec()).expect("the second is answered");
    let conns = f.conns();
    assert_eq!(conns.len(), 2);
    for conn in &conns {
        assert_eq!(conn.kind, Some(HandshakeKind::Full));
        let (_, extensions) = hello_of(&conn.raw);
        assert!(extensions.iter().all(|(k, _)| *k != 41 && *k != 42));
    }
}

/// A raw TCP upstream that reads the ClientHello and answers `reply`.
fn raw_upstream(reply: Vec<u8>) -> u16 {
    let listener = TcpListener::bind((HERE, 0)).expect("a loopback port");
    let port = listener.local_addr().expect("an address").port();
    std::thread::spawn(move || {
        if let Ok((mut tcp, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = tcp.read(&mut buf);
            let _ = tcp.write_all(&reply);
            let _ = tcp.read(&mut buf);
        }
    });
    port
}

/// A ServerHello record of `version` choosing `suite`.
fn server_hello(version: u16, suite: u16) -> Vec<u8> {
    let mut body = version.to_be_bytes().to_vec();
    body.extend_from_slice(&[0x42; 32]);
    body.push(0);
    body.extend_from_slice(&suite.to_be_bytes());
    body.push(0);
    let mut hs = vec![2, 0, 0, body.len() as u8];
    hs.extend_from_slice(&body);
    let mut record = vec![0x16];
    record.extend_from_slice(&version.to_be_bytes());
    record.extend_from_slice(&(hs.len() as u16).to_be_bytes());
    record.extend_from_slice(&hs);
    record
}

/// An upstream that speaks TLS 1.1 is refused, the upstream down.
#[test]
fn a_tls11_server_is_refused() {
    let port = raw_upstream(server_hello(0x0302, 0xc013));
    let mut up = upstream_on(port, &["upstream-a"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::Down)));
}

/// An upstream that picks a CBC suite of TLS 1.2 is refused: it is none
/// the client offered.
#[test]
fn a_tls12_cbc_suite_is_refused() {
    let port = raw_upstream(server_hello(0x0303, 0xc013));
    let mut up = upstream_on(port, &["upstream-a"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::Down)));
}

/// An upstream that picks no application protocol is refused before a
/// byte of the request leaves.
#[test]
fn a_server_that_picks_no_alpn_is_refused_before_a_byte() {
    let f = fake(Side { alpn: false, ..A }, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::Down)));
    assert!(f.plain().is_empty(), "no byte of the request left");
}

/// A listener that counts the connections it is offered and closes each.
fn counter(listener: TcpListener) -> Arc<AtomicU32> {
    let count = Arc::new(AtomicU32::new(0));
    let counted = count.clone();
    std::thread::spawn(move || {
        for tcp in listener.incoming() {
            drop(tcp);
            counted.fetch_add(1, Ordering::SeqCst);
        }
    });
    count
}

/// 5.2: the wire dials an address core resolved for the upstream's own
/// name, on the setting's port, in core's order: never the URL's host,
/// never another name's address, never another port.
#[test]
fn no_fallback_to_direct_or_another_address() {
    let f = fake(A, vec![fine()]);
    let other: IpAddr = "127.0.0.3".parse().expect("an address");
    let elsewhere = counter(TcpListener::bind((other, f.port)).expect("the same port"));
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let s = Spec {
        resolved: vec![
            ("api.example.com".to_string(), vec![other]),
            (
                NAME.to_string(),
                vec!["127.0.0.2".parse().expect("an address"), IpAddr::V4(HERE)],
            ),
            ("other.test".to_string(), vec![other]),
        ],
        ..spec()
    };
    let got = send(&mut up, &s).expect("answered");
    assert_eq!(got.peer, Some(IpAddr::V4(HERE)));
    assert_eq!(f.accepts(), 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        elsewhere.load(Ordering::SeqCst),
        0,
        "no other name was dialled"
    );
}

/// No entry for the upstream's name, or one of no address the wire can
/// dial, holds the call: no address.
#[test]
fn no_entry_for_the_upstreams_name_is_no_address() {
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let here = IpAddr::V4(HERE);
    for resolved in [
        vec![],
        vec![("api.example.com".to_string(), vec![here])],
        vec![("Upstream.test".to_string(), vec![here])],
        vec![(NAME.to_string(), vec![])],
        vec![(
            NAME.to_string(),
            vec![
                "0.0.0.0".parse().expect("an address"),
                "224.0.0.1".parse().expect("an address"),
                "255.255.255.255".parse().expect("an address"),
                "::ffff:0.0.0.0".parse().expect("an address"),
                "::".parse().expect("an address"),
            ],
        )],
    ] {
        let s = Spec {
            resolved: resolved.clone(),
            ..spec()
        };
        let got = send(&mut up, &s).map(|_| ());
        assert_eq!(
            got,
            Err(Fault::Upstream(Sent::No, Cause::NoAddress)),
            "{resolved:?}"
        );
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.accepts(), 0);
}

/// An upstream that takes no connection is down, and nothing was sent.
#[test]
fn a_down_upstream_is_down_unsent() {
    let port = TcpListener::bind((HERE, 0))
        .expect("a loopback port")
        .local_addr()
        .expect("an address")
        .port();
    let mut up = upstream_on(port, &["upstream-a"], "client-long", today);
    let got = send(&mut up, &spec()).map(|_| ());
    assert_eq!(got, Err(Fault::Upstream(Sent::No, Cause::Down)));
}

/// An upstream that takes the connection and never speaks ends at the
/// deadline, and nothing was sent.
#[test]
fn a_silent_upstream_times_out_unsent() {
    let listener = TcpListener::bind((HERE, 0)).expect("a loopback port");
    let port = listener.local_addr().expect("an address").port();
    std::thread::spawn(move || {
        let held = listener.accept();
        std::thread::sleep(Duration::from_secs(5));
        drop(held);
    });
    let mut up = upstream_on(port, &["upstream-a"], "client-long", today);
    // The wire's own wait is half a second; the deadline the upstream is
    // told stays a minute ahead, so no second of it floors away and the
    // wire dials.
    let s = Spec {
        wait: Duration::from_millis(500),
        until: Some(SystemTime::now() + Duration::from_secs(60)),
        ..spec()
    };
    let began = Instant::now();
    let got = send(&mut up, &s).map(|_| ());
    assert_eq!(got, Err(Fault::Timeout(Sent::No)));
    assert!(
        began.elapsed() >= Duration::from_millis(400),
        "the wire waited for the upstream: {:?}",
        began.elapsed()
    );
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
}

/// The host looks up no name: core resolves the upstream's, and the
/// egress source holds no resolver.
#[test]
fn the_egress_source_resolves_no_name() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for file in ["egress.rs", "egress/config.rs", "egress/config/send.rs"] {
        let text = fs::read_to_string(src.join(file)).expect("the source reads");
        for word in [
            ["lookup", "_host"].concat(),
            ["ToSocket", "Addrs"].concat(),
            ["to_socket", "_addrs"].concat(),
        ] {
            assert!(!text.contains(&word), "{file} names {word}");
        }
    }
}

/// What the fake upstream read of one request: its bytes, as text.
fn read_by(f: &Fake) -> String {
    String::from_utf8_lossy(&f.plain()).into_owned()
}

/// 10.4: the request leaves byte for byte in the upstream's form: the
/// version two line of its class and the supplier's URL, the upstream's
/// own name and port as its host, the call's id, deadline and port
/// method, the table's one scope word on an adapter's request alone,
/// the person's token on a person's alone, the adapter's headers in
/// order, a user agent where the adapter named none, and the framing.
#[test]
fn the_request_is_byte_exact_in_each_class() {
    let until = UNIX_EPOCH + Duration::from_secs(2_000_000_000);
    let adapter = Spec {
        url: "https://api.example.com/repos/items?state=open&page=2".to_string(),
        class: Credential::Factory,
        until: Some(until),
        headers: vec![("Accept".to_string(), "application/json".to_string())],
        bound: Some(
            [
                ("contents", "write"),
                ("issues", "write"),
                ("pull_requests", "write"),
                ("metadata", "read"),
                ("actions", "read"),
                ("checks", "read"),
                ("statuses", "read"),
            ]
            .into_iter()
            .map(|(n, l)| (n.to_string(), l.to_string()))
            .collect(),
        ),
        ..spec()
    };
    let person = Spec {
        method: "POST",
        class: Credential::Person,
        token: Some("person-token-bytes".to_string()),
        body: Some(b"{\"a\":1}".to_vec()),
        until: Some(until),
        headers: vec![
            ("User-Agent".to_string(), "own-agent/1".to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ],
        ..spec()
    };
    let none = Spec {
        method: "HEAD",
        until: Some(until),
        ..spec()
    };
    // The id is the bytes 0 to 15, written two lower case hex digits each.
    let id: String = (0..16u8).map(|b| format!("{b:02x}")).collect();
    let shared = |port: u16| {
        format!(
            "host: {NAME}:{port}\r\n\
             tehas-request-id: {id}\r\n\
             tehas-deadline: 2033-05-18T03:33:20Z\r\n\
             tehas-port-method: tickets.list\r\n"
        )
    };
    let cases = [
        (
            adapter,
            "GET /v2/adapter/api.example.com/repos/items?state=open&page=2 HTTP/1.1\r\n",
            "tehas-scope: full\r\n\
             accept: application/json\r\n\
             user-agent: tehas-adapter\r\n\
             accept-encoding: gzip\r\n\
             connection: close\r\n\
             \r\n",
        ),
        (
            person,
            "POST /v2/person/api.example.com/items HTTP/1.1\r\n",
            "authorization: Bearer person-token-bytes\r\n\
             user-agent: own-agent/1\r\n\
             content-type: application/json\r\n\
             accept-encoding: gzip\r\n\
             connection: close\r\n\
             content-length: 7\r\n\
             \r\n\
             {\"a\":1}",
        ),
        (
            none,
            "HEAD /v2/none/api.example.com/items HTTP/1.1\r\n",
            "user-agent: tehas-adapter\r\n\
             accept-encoding: gzip\r\n\
             connection: close\r\n\
             \r\n",
        ),
    ];
    for (s, line, rest) in cases {
        let f = fake(A, vec![fine()]);
        let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
        send(&mut up, &s).expect("answered");
        let want = format!("{line}{}{rest}", shared(f.port));
        assert_eq!(read_by(&f), want);
    }
}

/// 10.4: a rest write body goes out through the production wire: a
/// DELETE carrying a body at the 512 KiB rest write cap leaves with its
/// `Content-Length` named once and byte equal to the body, and its body
/// byte equal; the request bound still admits the cap. The rest write
/// laws of `host` send on a test wire that keeps the body alone; this
/// one sends on the wire the host builds.
#[test]
fn a_delete_body_at_the_write_cap_goes_out_byte_equal() {
    // The cap of the host's rest write bodies, as this law writes it:
    // the largest body a rest write can carry to the wire.
    const WRITE_CAP: usize = 512 << 10;
    let body: Vec<u8> = (0..WRITE_CAP).map(|i| (i % 251) as u8).collect();
    assert!(
        REQUEST_MAX > body.len(),
        "the request bound admits the write cap: {REQUEST_MAX} for {WRITE_CAP}"
    );
    // The request goes out through the wire the host builds: the same
    // `send` the host's calls take, to the fake upstream on loopback.
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let s = Spec {
        method: "DELETE",
        body: Some(body.clone()),
        ..spec()
    };
    send(&mut up, &s).expect("a DELETE body at the write cap is sent");
    let saw = f.plain();
    let head = saw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a request head")
        + 4;
    let text = String::from_utf8_lossy(&saw[..head]).to_ascii_lowercase();
    assert!(
        text.starts_with("delete /v1/none/api.example.com/items http/1.1\r\n"),
        "the DELETE leaves on the upstream's route: {text}"
    );
    assert_eq!(
        text.matches("content-length: ").count(),
        1,
        "the length is named once: {text}"
    );
    assert!(
        text.contains(&format!("content-length: {WRITE_CAP}\r\n")),
        "the length is the body's, byte equal"
    );
    assert_eq!(&saw[head..], &body[..], "the body leaves byte equal");
}

/// 10.4: a deadline that floors to a second already gone is told as a
/// timeout, nothing sent and no connection opened: the upstream would
/// refuse it.
#[test]
fn a_deadline_already_floored_away_is_timeout_sent_no() {
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs();
    let s = Spec {
        until: Some(UNIX_EPOCH + Duration::from_secs(now) + Duration::from_millis(999)),
        ..spec()
    };
    let got = send(&mut up, &s).map(|_| ());
    assert_eq!(got, Err(Fault::Timeout(Sent::No)));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.accepts(), 0);
}

/// A request the adapter or the gate could have formed wrong is the
/// request unformed before a connection opens: a header that smuggles a
/// line or names what the wire keeps for itself, a URL with a port, an
/// address, a user or a fragment, a method the upstream does not take, a
/// body past its cap, a credential off its class, and a bound that does
/// not read.
#[test]
fn each_hostile_header_or_url_is_unformed_before_connect() {
    let f = fake(A, vec![fine()]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let header = |name: &str, value: &str| Spec {
        headers: vec![(name.to_string(), value.to_string())],
        ..spec()
    };
    let url = |url: &str| Spec {
        url: url.to_string(),
        ..spec()
    };
    let adapter = |bound: Option<Vec<(&str, &str)>>| Spec {
        class: Credential::Factory,
        bound: bound.map(|b| {
            b.into_iter()
                .map(|(n, l)| (n.to_string(), l.to_string()))
                .collect()
        }),
        ..spec()
    };
    let mut cases: Vec<(String, Spec)> = vec![
        (
            "a line in a value".into(),
            header("x-a", "a\r\nX-Smuggled: y"),
        ),
        ("a line feed".into(), header("x-a", "a\nb")),
        ("a NUL".into(), header("x-a", "a\0b")),
        ("a DEL".into(), header("x-a", "a\u{7f}b")),
        ("no ASCII".into(), header("x-a", "caf\u{e9}")),
        ("a name of a space".into(), header("x a", "b")),
        ("a name of a colon".into(), header("x:a", "b")),
        ("no name".into(), header("", "b")),
        (
            "a URL with a port".into(),
            url("https://api.example.com:8443/items"),
        ),
        ("an address".into(), url("https://192.0.2.1/items")),
        (
            "an address of six".into(),
            url("https://[2001:db8::1]/items"),
        ),
        ("a user".into(), url("https://user@api.example.com/items")),
        (
            "a password".into(),
            url("https://user:pw@api.example.com/items"),
        ),
        ("a fragment".into(), url("https://api.example.com/items#f")),
        ("plain http".into(), url("http://api.example.com/items")),
        ("one label".into(), url("https://localhost/items")),
        (
            "TRACE".into(),
            Spec {
                method: "TRACE",
                ..spec()
            },
        ),
        (
            "CONNECT".into(),
            Spec {
                method: "CONNECT",
                ..spec()
            },
        ),
        (
            "a body past 4 MiB".into(),
            Spec {
                method: "POST",
                body: Some(vec![b'x'; (4 << 20) + 1]),
                ..spec()
            },
        ),
        (
            "a token in no person's class".into(),
            Spec {
                token: Some("t".to_string()),
                ..spec()
            },
        ),
        (
            "a token in the adapter's class".into(),
            Spec {
                token: Some("t".to_string()),
                ..adapter(Some(vec![("contents", "read")]))
            },
        ),
        (
            "a person with no token".into(),
            Spec {
                class: Credential::Person,
                ..spec()
            },
        ),
        (
            "a token that is no visible text".into(),
            Spec {
                class: Credential::Person,
                token: Some("a b".to_string()),
                ..spec()
            },
        ),
        ("an adapter with no bound".into(), adapter(None)),
        ("an empty bound".into(), adapter(Some(vec![]))),
        (
            "a bound naming one twice".into(),
            adapter(Some(vec![("contents", "read"), ("contents", "write")])),
        ),
        (
            "a level of neither".into(),
            adapter(Some(vec![("contents", "admin")])),
        ),
        (
            "a name in capitals".into(),
            adapter(Some(vec![("Contents", "read")])),
        ),
        (
            "no request id".into(),
            Spec {
                request: None,
                ..spec()
            },
        ),
        (
            "no port method".into(),
            Spec {
                call: String::new(),
                ..spec()
            },
        ),
        (
            "a port method past its length".into(),
            Spec {
                call: "m".repeat(129),
                ..spec()
            },
        ),
        (
            "a scope no header of a port call may name".into(),
            header("tehas-scope", "full"),
        ),
        (
            "a bound that only covers the writer's list".into(),
            adapter(Some(vec![
                ("contents", "write"),
                ("issues", "write"),
                ("pull_requests", "write"),
                ("metadata", "read"),
                ("actions", "read"),
                ("checks", "read"),
            ])),
        ),
        (
            "a bound wider than the cycle's list".into(),
            adapter(Some(vec![
                ("contents", "write"),
                ("pull_requests", "write"),
                ("issues", "read"),
                ("metadata", "read"),
            ])),
        ),
        (
            "the reads of the cycle out of their order".into(),
            adapter(Some(vec![
                ("pull_requests", "read"),
                ("contents", "read"),
                ("issues", "read"),
            ])),
        ),
        (
            "the agent's list with a level lowered".into(),
            adapter(Some(vec![
                ("contents", "read"),
                ("issues", "read"),
                ("pull_requests", "write"),
                ("metadata", "read"),
                ("actions", "read"),
                ("checks", "read"),
                ("statuses", "read"),
            ])),
        ),
    ];
    for name in [
        "host",
        "Connection",
        "keep-alive",
        "proxy-authorization",
        "Proxy-Connection",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
        "http2-settings",
        "expect",
        "content-length",
        "accept-encoding",
        "authorization",
        "cookie",
        "tehas-deadline",
        "Tehas-Scope",
        "tehas-anything",
        "idempotency-key",
        "forwarded",
        "x-forwarded-for",
    ] {
        cases.push((format!("the header {name}"), header(name, "v")));
    }
    for (what, s) in &cases {
        let got = send(&mut up, s).map(|_| ());
        assert_eq!(
            got,
            Err(Fault::Upstream(Sent::No, Cause::Unformed)),
            "{what}"
        );
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.accepts(), 0, "no connection was opened");
}

/// An answer's bytes, gzip'd.
fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(bytes).expect("compressed");
    z.finish().expect("compressed")
}

/// One answer of the fake upstream, through the wire, with `answer` as
/// the cap of its body and `wait` as its deadline.
fn answered_by(act: Act, answer: u32, wait: Duration) -> (Result<Incoming, Fault>, Fake) {
    let f = fake(A, vec![act]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let s = Spec {
        answer,
        wait,
        ..spec()
    };
    (send(&mut up, &s), f)
}

/// The fake upstream that will answer by `act`, and the upstream on it,
/// both ready before a law starts its clock.
fn ready(act: Act) -> (Upstream, Fake) {
    let f = fake(A, vec![act]);
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    (up, f)
}

/// The call of `act`'s upstream with `wait` as its deadline, and how
/// long the call alone took. The deadline the upstream is told stays a
/// minute ahead: told in whole seconds, one a second ahead is gone as
/// soon as the wall clock turns a second, and the wire would not dial.
fn timed(act: Act, wait: Duration) -> (Result<Incoming, Fault>, Duration) {
    let (mut up, _f) = ready(act);
    let s = Spec {
        wait,
        until: Some(SystemTime::now() + Duration::from_secs(60)),
        ..spec()
    };
    let began = Instant::now();
    let got = send(&mut up, &s);
    (got, began.elapsed())
}

/// The answer returns as it came: its status, whatever it is, and its
/// headers in order by name, a name that came again grouped with its
/// first, names in lower case, a value that is no text read as near as
/// it can be; the wire reads none of it for meaning.
#[test]
fn an_answer_returns_with_its_headers_as_it_came() {
    let mut bytes = format!("HTTP/1.1 {UNSERVED} x\r\n").into_bytes();
    bytes.extend_from_slice(b"X-First: 1\r\nTehas-Upstream-Error: zzz-word\r\nX-Word: caf");
    bytes.push(0xe9);
    bytes.extend_from_slice(b"\r\nx-first: 2\r\ncontent-length: 4\r\n\r\nbody");
    let (got, _) = answered_by(Act::Answer(bytes), 1 << 20, Duration::from_secs(10));
    let got = got.expect("the answer returns");
    assert_eq!(got.status, UNSERVED);
    assert_eq!(
        got.headers,
        vec![
            ("x-first".to_string(), "1".to_string()),
            ("x-first".to_string(), "2".to_string()),
            ("tehas-upstream-error".to_string(), "zzz-word".to_string()),
            ("x-word".to_string(), "caf\u{fffd}".to_string()),
            ("content-length".to_string(), "4".to_string()),
        ]
    );
    assert_eq!(body_of(&got), "body");
}

/// 10.4: every word the upstream names its own error by folds through
/// the gate to the cause the host tells, whatever the status it came on;
/// `protocol` is the upstream refusing the request's form; the same
/// status with no word is the supplier's answer.
#[test]
fn each_gateway_word_folds_through_the_gate() {
    let supplier = [
        "connect", "tls", "answer", "encoding", "body-cap", "resolve", "address",
    ];
    let mut rows: Vec<(u16, &str, Cause)> = supplier
        .iter()
        .map(|w| (GATEWAY, *w, Cause::Supplier))
        .collect();
    rows.extend([
        (LATE, "timeout", Cause::Supplier),
        (UNSERVED, "not-served", Cause::NotServed),
        (UNSERVED, "busy", Cause::Busy),
        (DESTINATION, "destination", Cause::Destination),
        (FORM, "protocol", Cause::Unformed),
        (FINE, "protocol", Cause::Unformed),
        (UNSERVED, "zzz", Cause::Other),
    ]);
    for (status, word, cause) in rows {
        let act = Act::Answer(answer_bytes(
            status,
            &[("tehas-upstream-error", word)],
            b"{}",
        ));
        let f = fake(A, vec![act]);
        let mut g = gate_on(upstream_on(f.port, &["upstream-a"], "client-long", today));
        let got = g.request(outbound("GET")).map(|_| ());
        assert_eq!(
            got,
            Err(WError::Unavailable(WSent::Maybe)),
            "{status} {word}"
        );
        assert_eq!(
            last(&g),
            Decision::Failed(Fault::Upstream(Sent::Maybe, cause)),
            "{status} {word}"
        );
        assert_eq!(g.keys().failed, vec![cause], "{status} {word}");
    }
    for status in [UNSERVED, LATE] {
        let act = Act::Answer(answer_bytes(
            status,
            &[("tehas-upstream-error", "deadline")],
            b"",
        ));
        let f = fake(A, vec![act]);
        let mut g = gate_on(upstream_on(f.port, &["upstream-a"], "client-long", today));
        let got = g.request(outbound("GET")).map(|_| ());
        assert_eq!(got, Err(WError::Timeout(WSent::Maybe)), "{status} deadline");
    }
    let f = fake(A, vec![Act::Answer(answer_bytes(FORM, &[], b"{}"))]);
    let mut g = gate_on(upstream_on(f.port, &["upstream-a"], "client-long", today));
    let a = g.request(outbound("GET")).expect("the supplier's answer");
    assert_eq!(a.status, FORM);
    assert!(g.keys().failed.is_empty());
}

/// A gzip answer is inflated, and the framing that named its compressed
/// bytes is dropped.
#[test]
fn a_gzip_answer_is_inflated_and_its_framing_dropped() {
    let body = gzip(b"hello, inflated world");
    let act = Act::Answer(answer_bytes(
        FINE,
        &[("content-type", "text/plain"), ("content-encoding", "gzip")],
        &body,
    ));
    let (got, _) = answered_by(act, 1 << 20, Duration::from_secs(10));
    let got = got.expect("answered");
    assert_eq!(body_of(&got), "hello, inflated world");
    assert_eq!(
        got.headers,
        vec![("content-type".to_string(), "text/plain".to_string())]
    );
}

/// `spec` sent through `up` as a sink: the bytes of a 200 answer go
/// into `into`, and the caller's own bound is `limit`.
fn sink_into(
    up: &mut Upstream,
    spec: &Spec,
    limit: u64,
    into: &mut Vec<u8>,
) -> Result<Incoming, Fault> {
    let url = spec.url.parse().expect("the law's URL parses");
    let token = spec
        .token
        .as_ref()
        .map(|t| Token::new(Secret::new(t.as_str()), At::new(i64::MAX / 2)));
    let out = Outgoing {
        origin: "api",
        method: spec.method,
        url: &url,
        headers: &spec.headers,
        credential: token.as_ref(),
        body: spec.body.as_deref(),
        deadline: Instant::now() + spec.wait,
        answer: spec.answer,
        class: spec.class,
        call: &spec.call,
        until: spec.until.unwrap_or_else(|| SystemTime::now() + spec.wait),
        request: spec.request.as_ref(),
        bound: spec.bound.as_deref(),
        narrower: spec.narrower.as_deref(),
        resolved: &spec.resolved,
    };
    up.send_into(&out, limit, into)
}

/// The direct wire of the package law: the entry's one host of no
/// credential, the shared client's own pinned client (the local TLS
/// server holds its certificate by pinned keys, which no compiled-in
/// root store carries), and the port of that server, so `Direct`
/// itself runs the streamed road end to end.
fn direct_road(port: u16) -> Direct {
    let name = ServerName::try_from(NAME).expect("the law's host is a name");
    let chain = CertificateDer::pem_slice_iter(&fixture("client-long.pem"))
        .collect::<Result<Vec<_>, _>>()
        .expect("the law's client certificate reads");
    let key = PrivateKeyDer::from_pem_slice(&fixture("client-long-key.pem"))
        .expect("the law's client key reads");
    let tls = client(
        Arc::new(provider()),
        name,
        vec![pin("upstream-a")],
        chain,
        key,
        today,
    )
    .expect("the law's direct client builds");
    Direct::for_laws(&[(NAME, false)], tls, port)
}

/// The streamed read the direct road runs brings a whole package into
/// the writer, and the law judges it on the direct road itself: the
/// request goes to `Direct` as the Wire it is, whose own locks, whose
/// plain-encoding request and whose streamed read all stand tried
/// against the local TLS server. An answer of sixty MiB, far past the
/// sixteen the plain read holds itself to, arrives whole under the
/// size the row expects; the request asks its bytes plain; and one
/// byte over that size is refused with the bytes already written left
/// written, never to be taken for the file
/// (tehas-app/tehas-factory#5526).
#[test]
fn the_direct_road_streams_a_whole_package_past_the_answer_cap() {
    const PACKAGE: usize = 60 << 20;
    const ANSWER_CAP: u32 = 16 << 20;
    let body = vec![b'p'; PACKAGE];
    let answer = answer_bytes(FINE, &[("content-type", "application/octet-stream")], &body);
    let url = "https://upstream.test/package.bin"
        .parse()
        .expect("the law's URL parses");
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let out = Outgoing {
        origin: "api",
        method: "GET",
        url: &url,
        headers: &[],
        credential: None,
        body: None,
        deadline: Instant::now() + Duration::from_secs(120),
        answer: ANSWER_CAP,
        class: Credential::None,
        call: "adapter.download",
        until: SystemTime::now() + Duration::from_secs(120),
        request: None,
        bound: None,
        narrower: None,
        resolved: &resolved,
    };
    // The whole package, under a row's size that holds it: it arrives
    // entire through the direct wire, though the plain read would
    // have refused it at the cap.
    let f = fake(A, vec![Act::Answer(answer.clone())]);
    let mut wire = direct_road(f.port);
    let mut written: Vec<u8> = Vec::new();
    match wire.send_into(&out, PACKAGE as u64 + (1 << 20), &mut written) {
        Ok(answered) => assert_eq!(answered.status, FINE, "the package streams through"),
        Err(why) => panic!("the package streams through: {why:?}"),
    }
    assert_eq!(written.len(), PACKAGE, "the whole of it reaches the writer");
    assert!(
        written.iter().all(|&b| b == b'p'),
        "the bytes that came are the bytes written"
    );
    // The direct road asks its bytes plain, as the upstream's sink
    // request does: the stream that reached the writer is the file's
    // own, not a peer's compression of it.
    let asked = String::from_utf8_lossy(&f.plain()).to_ascii_lowercase();
    assert!(
        asked.contains("accept-encoding: identity"),
        "the request asked its bytes plain"
    );
    drop(f);
    // One byte over the size the row expects is refused, and what the
    // stream had already written stays written: the answer never said
    // it was whole, and those bytes are the caller's to throw away.
    let f = fake(A, vec![Act::Answer(answer)]);
    let mut wire = direct_road(f.port);
    let mut partial: Vec<u8> = Vec::new();
    assert_eq!(
        wire.send_into(&out, PACKAGE as u64 - 1, &mut partial)
            .map(|_| ()),
        Err(Fault::TooLarge),
        "one byte over the row's size is refused"
    );
    assert!(
        !partial.is_empty() && (partial.len() as u64) < PACKAGE as u64,
        "the bytes the stream wrote stay written: {}",
        partial.len()
    );
    drop(f);
}

/// A sink's gzipped 200 inflates under the gate's own answer cap, never
/// under the caller's limit: a supplier that compresses a bomb bigger
/// than the cap is refused there however wide the caller's bound is, and
/// the host holds no more than a cap's worth before the refusal.
#[test]
fn a_gzip_sink_answer_is_inflated_under_the_answer_cap_not_the_callers_limit() {
    let big = vec![b'a'; (1 << 16) + 7];
    let body = gzip(&big);
    let act = Act::Answer(answer_bytes(
        FINE,
        &[
            ("content-type", "application/octet-stream"),
            ("content-encoding", "gzip"),
        ],
        &body,
    ));
    let f = fake(A, vec![act]);
    let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let s = Spec {
        answer: 1 << 12,
        ..spec()
    };
    let mut written: Vec<u8> = Vec::new();
    let got = sink_into(&mut up, &s, 1 << 30, &mut written);
    assert_eq!(
        got.map(|_| ()),
        Err(Fault::TooLarge),
        "an inflate past the gate's answer cap is refused, however wide the caller's bound"
    );
    assert!(
        written.len() <= (1 << 12) + 1,
        "the host held no more than a cap's worth before refusing: {}",
        written.len()
    );
    drop(f);
}

/// An answer marked gzip with no body returns as it came, with its empty
/// body: a HEAD, a 204, a 304 and an empty 200 have no bytes to inflate,
/// and none of them is the upstream's fault.
#[test]
fn a_gzip_answer_with_no_body_returns_empty() {
    let head =
        format!("HTTP/1.1 {FINE} x\r\ncontent-encoding: gzip\r\ncontent-length: 1234\r\n\r\n");
    let empty = format!("HTTP/1.1 {EMPTY} x\r\ncontent-encoding: gzip\r\n\r\n");
    let unchanged = format!("HTTP/1.1 {UNCHANGED} x\r\ncontent-encoding: gzip\r\n\r\n");
    let nothing = answer_bytes(FINE, &[("content-encoding", "gzip")], b"");
    for (method, bytes, status) in [
        ("HEAD", head.into_bytes(), FINE),
        ("GET", empty.into_bytes(), EMPTY),
        ("GET", unchanged.into_bytes(), UNCHANGED),
        ("GET", nothing, FINE),
    ] {
        let f = fake(A, vec![Act::Answer(bytes)]);
        let mut up = upstream_on(f.port, &["upstream-a"], "client-long", today);
        let got = send(&mut up, &Spec { method, ..spec() })
            .unwrap_or_else(|e| panic!("{method} {status} answers: {e:?}"));
        assert_eq!(got.status, status, "{method}");
        assert!(got.body.is_empty(), "{method} {status}");
    }
    // A body that is there and is no gzip is still the upstream's fault.
    let act = Act::Answer(answer_bytes(
        FINE,
        &[("content-encoding", "gzip")],
        b"no gzip",
    ));
    let (got, _) = answered_by(act, 1 << 20, Duration::from_secs(10));
    assert_eq!(
        got.map(|_| ()),
        Err(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
}

/// A gzip bomb is cut at the answer's cap, and soon: the inflated bytes
/// are counted as they come, so the wire inflates no more than the cap,
/// never the GiB the bomb holds. The call uses the processor for no more
/// than a second.
#[test]
fn a_gzip_bomb_is_cut_at_the_cap() {
    // Members of a MiB of zeros each, 1024 of them: a GiB inflated, under
    // the cap of 2 MiB compressed.
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&vec![0u8; 1 << 20]).expect("compressed");
    let bomb = z.finish().expect("compressed").repeat(1024);
    assert!(bomb.len() < 2 << 20, "{}", bomb.len());
    let act = Act::Answer(answer_bytes(FINE, &[("content-encoding", "gzip")], &bomb));
    let began = processor_time();
    let (got, _) = answered_by(act, 2 << 20, Duration::from_secs(10));
    let used = processor_time() - began;
    assert_eq!(got.map(|_| ()), Err(Fault::TooLarge));
    // A kernel that keeps no such count says 0, and the bound would hold
    // nothing.
    assert!(
        used > Duration::ZERO,
        "this kernel counts no processor time"
    );
    assert!(used < Duration::from_secs(1), "{used:?}");
}

/// Only gzip, or identity, is taken, once, in one header.
#[test]
fn an_encoding_other_than_gzip_or_identity_is_refused() {
    let body = gzip(b"x");
    for headers in [
        vec![("content-encoding", "br")],
        vec![("content-encoding", "deflate")],
        vec![("content-encoding", "gzip, gzip")],
        vec![("content-encoding", "gzip"), ("content-encoding", "gzip")],
    ] {
        let act = Act::Answer(answer_bytes(FINE, &headers, &body));
        let (got, _) = answered_by(act, 1 << 20, Duration::from_secs(10));
        assert_eq!(
            got.map(|_| ()),
            Err(Fault::Upstream(Sent::Maybe, Cause::Other)),
            "{headers:?}"
        );
    }
    let act = Act::Answer(answer_bytes(
        FINE,
        &[("content-encoding", "identity")],
        b"as is",
    ));
    let (got, _) = answered_by(act, 1 << 20, Duration::from_secs(10));
    assert_eq!(body_of(&got.expect("identity is as is")), "as is");
    let mut bytes = format!("HTTP/1.1 {FINE} x\r\n").into_bytes();
    bytes.extend_from_slice(b"transfer-encoding: gzip, chunked\r\n\r\n1\r\nx\r\n0\r\n\r\n");
    let (got, _) = answered_by(Act::Answer(bytes), 1 << 20, Duration::from_secs(10));
    assert_eq!(
        got.map(|_| ()),
        Err(Fault::Upstream(Sent::Maybe, Cause::Other)),
        "a transfer coding other than chunked"
    );
}

/// RFC 9112 6.3: an answer framed both by its length and as chunked is
/// one the host cannot read, sent maybe, whichever header came first and
/// after an interim answer too; each framing alone is read. Empty lines
/// before a status line are let go, as the HTTP library lets them go
/// before each head, an interim head's included.
#[test]
fn an_answer_framed_both_ways_is_refused() {
    let interim = format!("HTTP/1.1 {GOING} x\r\ncontent-length: 0\r\n\r\n");
    let framed =
        format!("HTTP/1.1 {GOING} x\r\ncontent-length: 0\r\ntransfer-encoding: chunked\r\n\r\n");
    let fin = format!("HTTP/1.1 {FINE} x\r\n");
    let chunks = "\r\n5\r\nhello\r\n0\r\n\r\n";
    let both_of = |lead: &str| {
        format!("{lead}{fin}content-length: 3\r\ntransfer-encoding: chunked\r\n{chunks}")
    };
    for both in [
        both_of(""),
        format!("{fin}Transfer-Encoding: chunked\r\nContent-Length: 5\r\n{chunks}"),
        both_of(&interim),
        both_of(&format!("\r\n{interim}")),
        both_of(&format!("\n{interim}")),
        both_of(&format!("{interim}\r\n{interim}")),
    ] {
        let (got, _) = answered_by(
            Act::Answer(both.clone().into_bytes()),
            1 << 20,
            Duration::from_secs(10),
        );
        assert_eq!(
            got.map(|_| ()),
            Err(Fault::Upstream(Sent::Maybe, Cause::Other)),
            "{both:?}"
        );
    }
    for one in [
        format!("{fin}transfer-encoding: chunked\r\n{chunks}"),
        format!("{interim}{fin}transfer-encoding: chunked\r\n{chunks}"),
        format!("\r\n{interim}{fin}transfer-encoding: chunked\r\n{chunks}"),
        format!("\r\n{framed}{fin}transfer-encoding: chunked\r\n{chunks}"),
        format!("{fin}content-length: 5\r\n\r\nhello"),
    ] {
        let (got, _) = answered_by(
            Act::Answer(one.clone().into_bytes()),
            1 << 20,
            Duration::from_secs(10),
        );
        let got = got.unwrap_or_else(|e| panic!("{one:?}: {e:?}"));
        assert_eq!(body_of(&got), "hello", "{one:?}");
    }
}

/// RFC 9112 7: a transfer coding's name is read in any case, as the HTTP
/// library reads it, so `Chunked` is the chunked coding.
#[test]
fn a_chunked_coding_is_read_in_any_case() {
    for name in ["Chunked", "CHUNKED", "chunked"] {
        let answer = format!(
            "HTTP/1.1 {FINE} x\r\ntransfer-encoding: {name}\r\n\r\n5\r\nhello\r\n0\r\n\r\n"
        );
        let (got, _) = answered_by(
            Act::Answer(answer.into_bytes()),
            1 << 20,
            Duration::from_secs(10),
        );
        let got = got.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(body_of(&got), "hello", "{name}");
    }
}

/// The cap of the answer's body holds its compressed bytes too: many
/// members that inflate to nothing are cut as they come.
#[test]
fn the_body_cap_counts_the_compressed_bytes_too() {
    let empty = gzip(b"");
    let members: Vec<u8> = empty.repeat(4000 / empty.len() + 1);
    let act = Act::Answer(answer_bytes(
        FINE,
        &[("content-encoding", "gzip")],
        &members,
    ));
    let (got, _) = answered_by(act, 1000, Duration::from_secs(10));
    assert_eq!(got.map(|_| ()), Err(Fault::TooLarge));
    let act = Act::Answer(answer_bytes(FINE, &[], &[b'x'; 1001]));
    let (got, _) = answered_by(act, 1000, Duration::from_secs(10));
    assert_eq!(got.map(|_| ()), Err(Fault::TooLarge));
    let act = Act::Answer(answer_bytes(FINE, &[], &[b'x'; 1000]));
    let (got, _) = answered_by(act, 1000, Duration::from_secs(10));
    assert_eq!(got.expect("at the cap").body.len(), 1000);
}

/// A head past 64 KiB, or past 100 headers, is an answer the host
/// cannot read, sent maybe.
#[test]
fn an_oversized_head_is_refused() {
    let long = "x".repeat(70 << 10);
    let act = Act::Answer(answer_bytes(FINE, &[("x-long", &long)], b""));
    let (got, _) = answered_by(act, 1 << 20, Duration::from_secs(10));
    assert_eq!(
        got.map(|_| ()),
        Err(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
    let names: Vec<String> = (0..101).map(|i| format!("x-h{i}")).collect();
    let many: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "v")).collect();
    let act = Act::Answer(answer_bytes(FINE, &many, b""));
    let (got, _) = answered_by(act, 1 << 20, Duration::from_secs(10));
    assert_eq!(
        got.map(|_| ()),
        Err(Fault::Upstream(Sent::Maybe, Cause::Other))
    );
}

/// An upstream that answers a byte at a time is ended by the call's
/// deadline, sent maybe.
#[test]
fn a_slow_loris_ends_at_the_deadline() {
    let act = Act::Slow(answer_bytes(FINE, &[], b"slow"), Duration::from_millis(100));
    let wait = Duration::from_secs(1);
    let (got, took) = timed(act, wait);
    assert_eq!(got.map(|_| ()), Err(Fault::Timeout(Sent::Maybe)));
    // The timer never ends before the deadline the call set after `began`.
    assert!(took >= wait, "{took:?}");
    // Margin for a loaded runner and the fake's own thread.
    assert!(took < wait + Duration::from_millis(1500), "{took:?}");
}

/// An upstream that answers interim answers without end is ended by the
/// call's deadline, sent maybe.
#[test]
fn a_1xx_flood_ends_at_the_deadline() {
    let act = Act::Flood(format!("HTTP/1.1 {GOING} x\r\n\r\n").into_bytes());
    let wait = Duration::from_secs(1);
    let (got, took) = timed(act, wait);
    assert_eq!(got.map(|_| ()), Err(Fault::Timeout(Sent::Maybe)));
    // The timer never ends before the deadline the call set after `began`.
    assert!(took >= wait, "{took:?}");
    // Margin for a loaded runner and the fake's own thread.
    assert!(took < wait + Duration::from_millis(1500), "{took:?}");
}

/// A switch of protocols, an upgrade, or an answer of HTTP/1.0 is an
/// answer the host cannot read, sent maybe.
#[test]
fn an_upgrade_or_http10_answer_is_refused() {
    let switch =
        format!("HTTP/1.1 {SWITCH} x\r\nupgrade: websocket\r\nconnection: upgrade\r\n\r\n");
    let upgrade = format!("HTTP/1.1 {FINE} x\r\nupgrade: h2c\r\ncontent-length: 0\r\n\r\n");
    let old = format!("HTTP/1.0 {FINE} x\r\ncontent-length: 2\r\n\r\nok");
    for bytes in [switch, upgrade, old] {
        let (got, _) = answered_by(
            Act::Answer(bytes.clone().into_bytes()),
            1 << 20,
            Duration::from_secs(10),
        );
        assert_eq!(
            got.map(|_| ()),
            Err(Fault::Upstream(Sent::Maybe, Cause::Other)),
            "{bytes:?}"
        );
    }
}

/// A connection reset after the request left is the upstream down, sent
/// maybe; through the gate the write may have gone, so it is not made
/// again.
#[test]
fn a_reset_after_the_first_byte_is_maybe() {
    let (got, f) = answered_by(Act::Reset, 1 << 20, Duration::from_secs(10));
    assert_eq!(
        got.map(|_| ()),
        Err(Fault::Upstream(Sent::Maybe, Cause::Down))
    );
    assert!(!f.plain().is_empty(), "the request left");
    let f = fake(A, vec![Act::Reset, fine()]);
    let mut g = gate_on(upstream_on(f.port, &["upstream-a"], "client-long", today));
    let got = g.request(outbound("POST")).map(|_| ());
    assert_eq!(got, Err(WError::Unavailable(WSent::Maybe)));
    let got = g.request(outbound("POST")).map(|_| ());
    assert_eq!(got, Err(WError::Refused(Rule::Writes)));
    assert_eq!(f.accepts(), 1, "the write was not made again");
}

/// A redirect is returned as it came and never followed by the wire: the
/// gate decides it.
#[test]
fn a_redirect_is_returned_not_followed() {
    let act = Act::Answer(answer_bytes(
        FOUND,
        &[("location", "https://elsewhere.test/items")],
        b"",
    ));
    let (got, f) = answered_by(act, 1 << 20, Duration::from_secs(10));
    let got = got.expect("the redirect returns");
    assert_eq!(got.status, FOUND);
    assert!(got.headers.contains(&(
        "location".to_string(),
        "https://elsewhere.test/items".to_string()
    )));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.accepts(), 1, "nothing followed it");
}

// ---------------------------------------------------------------------------
// The cycle mint out through the upstream (tehas-factory #4421 G2a): the
// one request the host makes of its own. Its route and headers, and the
// strict reading of its answer, one law per input class the contract
// names; a body that fails any check gives no token and reaches no
// fault, line or `Debug`.

use super::mint;

/// The factory's own repository: the one the answer may name.
const REPO: &str = "acme/web";

/// The token a good answer carries, and the marker no fault, line or
/// `Debug` of the mint may hold.
const TOKEN: &str = "ghs-PLANTED-ANSWER-BYTES";

/// An expiry far ahead of every law's clock, and its seconds.
const FUTURE: &str = "2999-12-31T23:59:59Z";
const FUTURE_SECS: i64 = 32_503_679_999;

/// The mint's deadline as the laws write it, so its header is one text.
const UNTIL: u64 = 2_000_000_000;

/// The cycle's bound as its scope's table gives it, the one source the
/// request's permissions and the answer's ceiling read from.
fn cycle_bound(read_only: bool) -> Vec<(String, String)> {
    tehas_adapter_api::stamp::permissions(tehas_ports::Scope::Cycle, read_only)
        .iter()
        .map(|(name, level)| (name.to_string(), level.to_string()))
        .collect()
}

/// The scope word the fixed table gives the cycle's bound at each of
/// its two asks: the one the mint's route carries and the one its
/// answer must name.
fn scope_word(read_only: bool) -> &'static str {
    if read_only {
        "read"
    } else {
        "session"
    }
}

/// The factory's own project, as the contract writes it: the id is
/// text, and a JSON number is no id.
fn project(id: &str, name: &str) -> String {
    format!("{{\"id\": {id}, \"name\": {name}}}")
}

/// One answer's body: the four keys of the contract, written as they came.
fn mint_body(token: &str, expires: &str, scope: &str, project: &str) -> String {
    format!("{{\"token\": {token}, \"expires_at\": {expires}, \"scope\": {scope}, \"project\": {project}}}")
}

/// The body of an answer that is the contract's whole.
fn good_body(read_only: bool) -> String {
    mint_body(
        &format!("\"{TOKEN}\""),
        &format!("\"{FUTURE}\""),
        &format!("\"{}\"", scope_word(read_only)),
        &project("\"123456789\"", &format!("\"{REPO}\"")),
    )
}

/// The contract's four keys, with one more added before the last brace:
/// the fifth key a whole answer does not have.
fn with_fifth(body: &str, key: &str, value: &str) -> String {
    let mut whole = body.to_string();
    whole.pop();
    whole.push_str(&format!(", \"{key}\": {value}}}"));
    whole
}

/// The mint of a law, through the laws' upstream, on `bound`, the
/// factory's own repository and the contract's whole answer cap.
fn mint_of(f: &Fake, bound: &[(String, String)]) -> Result<Token, Fault> {
    mint_at(f, bound, 1 << 20)
}

fn mint_at(f: &Fake, bound: &[(String, String)], answer: u32) -> Result<Token, Fault> {
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    mint_with(f, bound, &resolved, answer)
}

fn mint_with(
    f: &Fake,
    bound: &[(String, String)],
    resolved: &[(String, Vec<IpAddr>)],
    answer: u32,
) -> Result<Token, Fault> {
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound,
        resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer,
        repository: Some(REPO),
    };
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    up.mint(&ask).map(|given| given.token)
}

/// The mint's failure alone: a token has no equality, by design, so the
/// laws say what came failed and read a minted token's parts beside it.
fn mint_fault(f: &Fake, bound: &[(String, String)]) -> Fault {
    match mint_of(f, bound) {
        Err(why) => why,
        Ok(token) => panic!("minted {:#?}", token.secret.expose()),
    }
}

/// The mint's request, byte for byte: the contract's route with the
/// asked scope on the path, the POST of no body, the client's own header
/// order with no scope header beside the path, and none of the names
/// the mint is not: no credential, no idempotency key, no port method.
/// A request of the host's own still says whose host it is, in the
/// order every other request of this client keeps.
#[test]
fn the_mint_request_is_the_core_route_with_the_bound_alone() {
    for read_only in [false, true] {
        let bound = cycle_bound(read_only);
        let f = fake(
            A,
            vec![Act::Answer(answer_bytes(
                FINE,
                &[],
                good_body(read_only).as_bytes(),
            ))],
        );
        let got = mint_of(&f, &bound).expect("the contract's answer mints");
        assert_eq!(got.secret.expose(), TOKEN);
        assert_eq!(got.until.secs(), FUTURE_SECS);
        let id = "09".repeat(16);
        let want = format!(
            "POST /v2/mint/{} HTTP/1.1\r\n\
             host: {NAME}:{}\r\n\
             tehas-request-id: {id}\r\n\
             tehas-deadline: {}\r\n\
             user-agent: tehas-adapter\r\n\
             accept-encoding: gzip\r\n\
             connection: close\r\n\
             content-length: 0\r\n\
             \r\n",
            scope_word(read_only),
            f.port,
            tehas_core::time::iso(UNTIL as i64)
        );
        assert_eq!(read_by(&f), want, "read_only {read_only}");
        assert_eq!(f.accepts(), 1, "the mint asked the upstream once");
    }
}

/// The mint asks the one word the fixed table gives its bound, on the
/// path alone, at each of the two asks; no bound text crosses and none
/// of the names a mint has no part in.
#[test]
fn the_mint_asks_its_bound_as_the_caller_table_writes_it() {
    for (read_only, want) in [(false, "session"), (true, "read")] {
        let f = fake(
            A,
            vec![Act::Answer(answer_bytes(
                FINE,
                &[],
                good_body(read_only).as_bytes(),
            ))],
        );
        mint_of(&f, &cycle_bound(read_only)).expect("minted");
        let saw = read_by(&f);
        assert!(
            saw.starts_with(&format!("POST /v2/mint/{want} HTTP/1.1\r\n")),
            "{want}: {saw}"
        );
        assert!(
            !saw.contains("tehas-permissions"),
            "the bound crosses as no words: {saw}"
        );
        assert!(
            !saw.contains("tehas-scope"),
            "the scope rides the path alone: {saw}"
        );
        assert!(!saw.contains("contents"), "no bound name crosses: {saw}");
        assert!(!saw.contains("authorization"), "no credential: {saw}");
        assert!(
            !saw.contains("idempotency-key"),
            "no idempotency key: {saw}"
        );
        assert!(
            !saw.contains("tehas-port-method"),
            "the mint is no port call: {saw}"
        );
        assert!(!saw.contains("cookie"), "no hop name crosses: {saw}");
    }
}

/// Every answer that is not the contract's exact four keys mints
/// nothing, and no bytes of it reach the fault. Each row is one input
/// class the contract names, and each says the same: `MintFailed`, and
/// nothing of what came.
#[test]
fn every_answer_that_is_not_the_contracts_own_mints_nothing() {
    let s = || "\"session\"".to_string();
    let own = project("\"123456789\"", &format!("\"{REPO}\""));
    let q = |x: &str| format!("\"{x}\"");
    let t = || q(TOKEN);
    let answer = |body: String| answer_bytes(FINE, &[], body.as_bytes());
    let whole = |token: &str, expires: &str, scope: &str, proj: &str| {
        answer(mint_body(token, expires, scope, proj))
    };
    let id_of = |what: &str| format!("{{\"id\": {what}, \"name\": \"{REPO}\"}}");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "a token of a number",
            whole("12345", &q(FUTURE), &s(), &own),
        ),
        ("a token null", whole("null", &q(FUTURE), &s(), &own)),
        ("a token true", whole("true", &q(FUTURE), &s(), &own)),
        ("an empty token", whole("\"\"", &q(FUTURE), &s(), &own)),
        (
            "a token of a space",
            whole("\"ghs tok\"", &q(FUTURE), &s(), &own),
        ),
        (
            "a token of a CR",
            whole("\"ghs\\rtok\"", &q(FUTURE), &s(), &own),
        ),
        (
            "a token of an LF",
            whole("\"ghs\\ntok\"", &q(FUTURE), &s(), &own),
        ),
        (
            "a token of a tab",
            whole("\"ghs\\ttok\"", &q(FUTURE), &s(), &own),
        ),
        (
            "a token not ASCII",
            whole("\"ghsé\"", &q(FUTURE), &s(), &own),
        ),
        (
            "a key that came twice",
            answer(mint_body(&t(), &q(FUTURE), &s(), &own).replacen(
                "{\"token\"",
                "{\"token\": \"first\", \"token\"",
                1,
            )),
        ),
        (
            "a fifth key",
            answer(with_fifth(
                &good_body(false),
                "repository_selection",
                "\"all\"",
            )),
        ),
        (
            "an installation beside it",
            answer(with_fifth(&good_body(false), "installation", "7")),
        ),
        (
            "no token at all",
            answer(format!(
                "{{\"expires_at\": {}, \"scope\": {}, \"project\": {own}}}",
                q(FUTURE),
                s()
            )),
        ),
        (
            "no expiry",
            answer(format!(
                "{{\"token\": {}, \"scope\": {}, \"project\": {own}}}",
                t(),
                s()
            )),
        ),
        (
            "no scope",
            answer(format!(
                "{{\"token\": {}, \"expires_at\": {}, \"project\": {own}}}",
                t(),
                q(FUTURE)
            )),
        ),
        (
            "no project",
            answer(format!(
                "{{\"token\": {}, \"expires_at\": {}, \"scope\": {}}}",
                t(),
                q(FUTURE),
                s()
            )),
        ),
        (
            "an expiry of a number",
            whole(&t(), "99999999999", &s(), &own),
        ),
        ("an expiry null", whole(&t(), "null", &s(), &own)),
        (
            "an expiry already past",
            whole(&t(), &q("2000-01-01T00:00:00Z"), &s(), &own),
        ),
        (
            "a month thirteen",
            whole(&t(), &q("2999-13-01T00:00:00Z"), &s(), &own),
        ),
        (
            "a February thirtieth",
            whole(&t(), &q("2999-02-30T00:00:00Z"), &s(), &own),
        ),
        (
            "a space for the T",
            whole(&t(), &q("2999-12-31 23:59:59Z"), &s(), &own),
        ),
        (
            "an offset for the Z",
            whole(&t(), &q("2999-12-31T23:59:59+00:00"), &s(), &own),
        ),
        (
            "an hour twenty four",
            whole(&t(), &q("2999-12-31T24:00:00Z"), &s(), &own),
        ),
        (
            "a second sixty",
            whole(&t(), &q("2999-12-31T23:59:60Z"), &s(), &own),
        ),
        (
            "a Z left out",
            whole(&t(), &q("2999-12-31T23:59:59"), &s(), &own),
        ),
        ("an expiry of nothing", whole(&t(), &q(""), &s(), &own)),
        (
            "an expiry of a year alone",
            whole(&t(), &q("2026"), &s(), &own),
        ),
        (
            "an expiry of a date alone",
            whole(&t(), &q("2026-12-11"), &s(), &own),
        ),
        (
            "an expiry one byte short",
            whole(&t(), &q("2999-12-31T23:59:5Z"), &s(), &own),
        ),
        (
            "a scope of the writer's word",
            whole(&t(), &q(FUTURE), &q("full"), &own),
        ),
        (
            "a scope of the other ask's word",
            whole(&t(), &q(FUTURE), &q("read"), &own),
        ),
        (
            "a scope in another case",
            whole(&t(), &q(FUTURE), &q("Session"), &own),
        ),
        (
            "a scope of no table",
            whole(&t(), &q(FUTURE), &q("everything"), &own),
        ),
        ("a scope of nothing", whole(&t(), &q(FUTURE), &q(""), &own)),
        ("a scope of a number", whole(&t(), &q(FUTURE), "7", &own)),
        ("a scope null", whole(&t(), &q(FUTURE), "null", &own)),
        (
            "a scope of an object",
            whole(&t(), &q(FUTURE), "{\"x\": \"read\"}", &own),
        ),
        (
            "an id of a number",
            whole(&t(), &q(FUTURE), &s(), &id_of("123456789")),
        ),
        ("an id of zero", whole(&t(), &q(FUTURE), &s(), &id_of("0"))),
        (
            "an id of minus five",
            whole(&t(), &q(FUTURE), &s(), &id_of("-5")),
        ),
        (
            "an id of a fraction",
            whole(&t(), &q(FUTURE), &s(), &id_of("1.5")),
        ),
        (
            "an id with a point and no digit",
            whole(&t(), &q(FUTURE), &s(), &id_of("1.")),
        ),
        (
            "an id with an exponent and no digit",
            whole(&t(), &q(FUTURE), &s(), &id_of("1e")),
        ),
        (
            "an id with a signed exponent and no digit",
            whole(&t(), &q(FUTURE), &s(), &id_of("1e+")),
        ),
        (
            "an id of a fraction with an exponent",
            whole(&t(), &q(FUTURE), &s(), &id_of("1.5e3")),
        ),
        (
            "an id of nothing",
            whole(&t(), &q(FUTURE), &s(), &id_of("\"\"")),
        ),
        (
            "an id of a space",
            whole(&t(), &q(FUTURE), &s(), &id_of("\"7 7\"")),
        ),
        (
            "an id not ASCII",
            whole(&t(), &q(FUTURE), &s(), &id_of("\"s\u{e9}\"")),
        ),
        (
            "no id",
            whole(&t(), &q(FUTURE), &s(), &format!("{{\"name\": \"{REPO}\"}}")),
        ),
        (
            "no name",
            whole(&t(), &q(FUTURE), &s(), r#"{"id": "123456789"}"#),
        ),
        (
            "a third key of a project",
            whole(
                &t(),
                &q(FUTURE),
                &s(),
                &format!("{{\"id\": \"123456789\", \"name\": \"{REPO}\", \"private\": true}}"),
            ),
        ),
        (
            "an id twice",
            whole(
                &t(),
                &q(FUTURE),
                &s(),
                &format!("{{\"id\": \"1\", \"id\": \"123456789\", \"name\": \"{REPO}\"}}"),
            ),
        ),
        (
            "a name of another repository",
            whole(
                &t(),
                &q(FUTURE),
                &s(),
                &project("\"1\"", "\"someone/else\""),
            ),
        ),
        (
            "a name that is the tail alone",
            whole(&t(), &q(FUTURE), &s(), &project("\"1\"", "\"web\"")),
        ),
        (
            "a name of nothing",
            whole(&t(), &q(FUTURE), &s(), &project("\"1\"", "\"\"")),
        ),
        (
            "a project of no object",
            whole(&t(), &q(FUTURE), &s(), "\"read\""),
        ),
        ("a project null", whole(&t(), &q(FUTURE), &s(), "null")),
        (
            "a project of an array",
            whole(&t(), &q(FUTURE), &s(), &format!("[{own}]")),
        ),
        ("a body that is no JSON", answer_bytes(FINE, &[], b"no")),
        ("a body of nothing", answer_bytes(FINE, &[], b"")),
        (
            "a body of an array",
            answer_bytes(FINE, &[], format!("[{}]", good_body(false)).as_bytes()),
        ),
        (
            "a body that trails",
            answer_bytes(FINE, &[], format!("{}x", good_body(false)).as_bytes()),
        ),
    ];
    let bound = cycle_bound(false);
    for (what, body) in cases {
        let f = fake(A, vec![Act::Answer(body)]);
        let got = mint_of(&f, &bound);
        let why = match got {
            Err(why) => why,
            Ok(token) => panic!("{what}: minted {:#?}", token.secret.expose()),
        };
        assert_eq!(
            why,
            Fault::Upstream(Sent::Maybe, Cause::MintFailed),
            "{what}"
        );
        let text = format!("{why:?}");
        assert!(
            !text.contains("ghs") && !text.contains("PLANTED") && !text.contains("expires_at"),
            "{what}: the fault holds the answer: {text}"
        );
    }
}

/// The answer may name only the scope the asked bound stands for in
/// the fixed table: the writer's word and the other ask's word each
/// refuse, wider or narrower or of no table at all, at either ask.
#[test]
fn an_answer_that_names_another_scope_mints_nothing() {
    for (read_only, other) in [
        (false, "read"),
        (false, "full"),
        (false, "cycle"),
        (true, "session"),
        (true, "full"),
        (true, "admin"),
    ] {
        let body = mint_body(
            &format!("\"{TOKEN}\""),
            &format!("\"{FUTURE}\""),
            &format!("\"{other}\""),
            &project("\"1\"", &format!("\"{REPO}\"")),
        );
        let f = fake(
            A,
            vec![Act::Answer(answer_bytes(FINE, &[], body.as_bytes()))],
        );
        assert_eq!(
            mint_fault(&f, &cycle_bound(read_only)),
            Fault::Upstream(Sent::Maybe, Cause::MintFailed),
            "read_only {read_only} answered {other}"
        );
    }
}

/// The upstream's own word names the cause on any status, a whole 200
/// answer beside it: the header decides before the status and the body,
/// and the token it would have carried crosses no socket. `mint` stays
/// the mint's own cause here, the route's four refusal words each name
/// their own true cause, the two the shared table names for them, and a
/// word the table does not know folds as its catch-all.
#[test]
fn the_error_header_names_its_cause_on_any_status() {
    let cases = [
        ("busy", FINE, Cause::Busy),
        ("not-served", UNSERVED, Cause::NotServed),
        ("destination", FOUND, Cause::Destination),
        ("protocol", FORM, Cause::Unformed),
        ("timeout", GATEWAY, Cause::Supplier),
        ("a word no one knows", FINE, Cause::Other),
        ("mint", GATEWAY, Cause::MintFailed),
        ("permissions", DESTINATION, Cause::NotAllowed),
        ("scope", DESTINATION, Cause::NotAllowed),
        ("code", DESTINATION, Cause::NotAllowed),
        ("absent", FOUND, Cause::NotInstalled),
        ("signin", FINE, Cause::Other),
        ("own-app", FINE, Cause::Other),
    ];
    for (word, status, want) in cases {
        let f = fake(
            A,
            vec![Act::Answer(answer_bytes(
                status,
                &[("tehas-upstream-error", word)],
                good_body(false).as_bytes(),
            ))],
        );
        let got = mint_of(&f, &cycle_bound(false));
        let why = match got {
            Err(why) => why,
            Ok(token) => panic!("{word} on {status} minted {:#?}", token.secret.expose()),
        };
        assert_eq!(
            why,
            Fault::Upstream(Sent::Maybe, want),
            "{word} on {status}"
        );
        assert!(!format!("{why:?}").contains("PLANTED"), "{why:?}");
    }
}

/// Anything but a 200 is no mint of its own, not even a whole answer
/// carried under it: the mint's own cause, and never the answer. A
/// redirect is no answer to follow either: the place it names is never
/// dialled.
#[test]
fn a_status_that_is_not_a_mint_of_its_own_mints_nothing() {
    for (status, headers) in [
        (EMPTY, Vec::new()),
        (FOUND, vec![("location", "https://elsewhere.test/next")]),
        (UNCHANGED, Vec::new()),
        (FORM, Vec::new()),
        (GATEWAY, Vec::new()),
        (UNSERVED, Vec::new()),
    ] {
        for body in [String::new(), good_body(false)] {
            let f = fake(
                A,
                vec![Act::Answer(answer_bytes(
                    status,
                    &headers.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>(),
                    body.as_bytes(),
                ))],
            );
            assert_eq!(
                mint_fault(&f, &cycle_bound(false)),
                Fault::Upstream(Sent::Maybe, Cause::MintFailed),
                "{status} with a body of {} bytes",
                body.len()
            );
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(f.accepts(), 1, "{status}: nothing was followed or retried");
        }
    }
}

/// An answer past the host's cap is no answer at all: it leaves the
/// mint's own named cause, as any refused answer does, and its bytes
/// never reached the reading or leave the fault.
#[test]
fn an_answer_past_the_cap_mints_nothing() {
    let f = fake(
        A,
        vec![Act::Answer(answer_bytes(
            FINE,
            &[],
            good_body(false).as_bytes(),
        ))],
    );
    let why =
        mint_at(&f, &cycle_bound(false), 64).expect_err("a body past the cap leaves no token");
    assert_eq!(why, Fault::Upstream(Sent::Maybe, Cause::MintFailed));
    assert!(
        !format!("{why:?}").contains("PLANTED"),
        "the fault holds no answer: {why:?}"
    );
}

/// A 200 whose gzip body does not inflate is an answer that cannot be
/// read, and so the mint's own refused answer: the mint's own named
/// cause, no token, and nothing of the body in the fault.
#[test]
fn a_gzip_body_that_does_not_inflate_mints_nothing() {
    let junk = format!("PLANTED-not-gzip-{}", "x".repeat(64));
    let f = fake(
        A,
        vec![Act::Answer(answer_bytes(
            FINE,
            &[("content-encoding", "gzip")],
            junk.as_bytes(),
        ))],
    );
    let why = mint_fault(&f, &cycle_bound(false));
    assert_eq!(
        why,
        Fault::Upstream(Sent::Maybe, Cause::MintFailed),
        "a body that will not inflate is the mint's own cause, not the host's"
    );
    assert!(
        !format!("{why:?}").contains("PLANTED"),
        "the fault holds no answer: {why:?}"
    );
    assert_eq!(f.accepts(), 1, "the answer came, and was refused whole");
}

/// A 200 in an encoding the host does not know is no answer to read:
/// the mint's own named cause, no token, and nothing of the body in
/// the fault. The request asked `gzip` alone: what came in another
/// coding is refused as the mint's own failure to answer.
#[test]
fn an_answer_in_an_unknown_encoding_mints_nothing() {
    let f = fake(
        A,
        vec![Act::Answer(answer_bytes(
            FINE,
            &[("content-encoding", "br")],
            good_body(false).as_bytes(),
        ))],
    );
    let why = mint_fault(&f, &cycle_bound(false));
    assert_eq!(
        why,
        Fault::Upstream(Sent::Maybe, Cause::MintFailed),
        "an unreadable coding is the mint's own cause, not the host's"
    );
    assert!(
        !format!("{why:?}").contains("PLANTED"),
        "the fault holds no answer: {why:?}"
    );
    assert_eq!(f.accepts(), 1, "the answer came, and was refused whole");
}

/// A 200 whose body ends short of the length its head promised is an
/// answer that cannot be read, not a connection lost: the mint's own
/// named cause, no token, and nothing of the body in the fault.
#[test]
fn a_two_hundred_whose_body_ends_early_mints_nothing() {
    let short = format!(
        "HTTP/1.1 {FINE} x\r\ncontent-length: 400\r\n\r\n\"token\": \"{TOKEN}\", \"expires_at\":"
    );
    let f = fake(A, vec![Act::Answer(short.into_bytes())]);
    let why = mint_fault(&f, &cycle_bound(false));
    assert_eq!(
        why,
        Fault::Upstream(Sent::Maybe, Cause::MintFailed),
        "a body that ends short of its length is the mint's own cause, not the host's"
    );
    assert!(
        !format!("{why:?}").contains("PLANTED"),
        "the fault holds no answer: {why:?}"
    );
    assert_eq!(f.accepts(), 1, "the answer came, and was refused whole");
}

/// A connection that breaks in the middle of an answer is an answer
/// that cannot be read, not a connection that never was: the mint's
/// own named cause, no token, and nothing of the body in the fault.
#[test]
fn a_reset_in_the_middle_of_an_answer_mints_nothing() {
    let mut bytes = format!("HTTP/1.1 {FINE} x\r\ncontent-length: 400\r\n\r\n").into_bytes();
    bytes.extend_from_slice(format!("\"token\": \"{TOKEN}\"").as_bytes());
    let f = fake(A, vec![Act::AnswerThenReset(bytes)]);
    let why = mint_fault(&f, &cycle_bound(false));
    assert_eq!(
        why,
        Fault::Upstream(Sent::Maybe, Cause::MintFailed),
        "an answer broken mid body is the mint's own cause, not a lost connection"
    );
    assert!(
        !format!("{why:?}").contains("PLANTED"),
        "the fault holds no answer: {why:?}"
    );
    assert_eq!(f.accepts(), 1, "the answer came, and was refused whole");
}

/// The answer's error header names the cause on any status, and it is
/// read before the body fails: an answer the host cannot read that
/// carried a named cause leaves that cause, neither the mint's own nor
/// the host's catch-all. A body that does not inflate, and an encoding
/// the host does not know, each under its named word.
#[test]
fn the_error_header_names_its_cause_over_an_answer_that_cannot_be_read() {
    let junk = format!("PLANTED-not-gzip-{}", "x".repeat(64));
    let refused = |word: &str, encoding: &str, body: &[u8], want: Cause| {
        let f = fake(
            A,
            vec![Act::Answer(answer_bytes(
                UNSERVED,
                &[
                    ("tehas-upstream-error", word),
                    ("content-encoding", encoding),
                ],
                body,
            ))],
        );
        let why = mint_fault(&f, &cycle_bound(false));
        assert_eq!(
            why,
            Fault::Upstream(Sent::Maybe, want),
            "{word} in an answer of {encoding}"
        );
        assert!(
            !format!("{why:?}").contains("PLANTED"),
            "the fault holds no answer: {why:?}"
        );
    };
    refused(
        "not-served",
        "br",
        good_body(false).as_bytes(),
        Cause::NotServed,
    );
    refused("busy", "gzip", junk.as_bytes(), Cause::Busy);
}

/// The contract's word for a mint that did not happen names the mint's
/// own cause on the mint's route alone: an adapter call of another
/// class answered with `mint`, or a word of the route the table does
/// not know, leaves the host's catch-all, and not a mint failure of a
/// call that mints nothing. The four refusal words are proved beside.
#[test]
fn the_mint_words_name_only_the_mint_route() {
    for word in ["mint", "signin", "own-app"] {
        let act = Act::Answer(answer_bytes(
            UNSERVED,
            &[("tehas-upstream-error", word)],
            b"{}",
        ));
        let f = fake(A, vec![act]);
        let mut g = gate_on(upstream_on(f.port, &["upstream-a"], "client-long", today));
        let got = g.request(outbound("GET")).map(|_| ());
        assert_eq!(got, Err(WError::Unavailable(WSent::Maybe)), "{word}");
        assert_eq!(
            last(&g),
            Decision::Failed(Fault::Upstream(Sent::Maybe, Cause::Other)),
            "{word}"
        );
        assert_eq!(
            g.keys().failed,
            vec![Cause::Other],
            "{word} names no mint of this call"
        );
    }
}

/// The mint dials what core resolved and nothing else: no name of the
/// URL, no second address, no fallback. Where core named none, no
/// socket opens at all.
#[test]
fn the_mint_dials_only_what_core_resolved() {
    let f = fake(A, vec![fine(); 2]);
    let none: Vec<(String, Vec<IpAddr>)> = Vec::new();
    assert_eq!(
        mint_with(&f, &cycle_bound(false), &none, 1 << 20).expect_err("no name, no dial"),
        Fault::Upstream(Sent::No, Cause::NoAddress)
    );
    let other = vec![("elsewhere.test".to_string(), vec![IpAddr::V4(HERE)])];
    assert_eq!(
        mint_with(&f, &cycle_bound(false), &other, 1 << 20)
            .expect_err("another name's address is no address of the upstream"),
        Fault::Upstream(Sent::No, Cause::NoAddress)
    );
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.accepts(), 0, "neither asked a connection");
}

/// A bound the fixed table does not name is refused before a socket
/// opens, so no text of anyone's can ever stand a request up: a name
/// with a comma, a space, a CR, a capital, forty one bytes or twice; a
/// level that is neither word; a bound of nothing; a list that only
/// covers one of the whole lists, one wider than another, the same
/// pairs out of their order. Each: unformed, sent no, no connection,
/// no request made from it.
#[test]
fn a_bound_the_table_does_not_name_is_refused_before_the_socket_opens() {
    for (what, bound) in [
        (
            "a name of a comma and a space",
            vec![("contents, x".to_string(), "read".to_string())],
        ),
        (
            "a name with a CR and a second header",
            vec![(
                "contents\r\nx-idempotency-key".to_string(),
                "read".to_string(),
            )],
        ),
        (
            "a name of capitals",
            vec![("Contents".to_string(), "read".to_string())],
        ),
        (
            "a name of forty one",
            vec![("a".repeat(41), "read".to_string())],
        ),
        (
            "a level that is no word",
            vec![("contents".to_string(), "admin".to_string())],
        ),
        (
            "a name twice",
            vec![
                ("contents".to_string(), "read".to_string()),
                ("contents".to_string(), "write".to_string()),
            ],
        ),
        ("a bound of nothing", Vec::new()),
        (
            "a bound that only covers the cycle's list",
            vec![
                ("contents".to_string(), "write".to_string()),
                ("pull_requests".to_string(), "write".to_string()),
            ],
        ),
        (
            "a bound wider than the cycle's list",
            vec![
                ("contents".to_string(), "write".to_string()),
                ("pull_requests".to_string(), "write".to_string()),
                ("issues".to_string(), "read".to_string()),
                ("metadata".to_string(), "read".to_string()),
            ],
        ),
        (
            "the reads of the cycle out of their order",
            vec![
                ("pull_requests".to_string(), "read".to_string()),
                ("contents".to_string(), "read".to_string()),
                ("issues".to_string(), "read".to_string()),
            ],
        ),
        (
            "the writer's list without its last name",
            vec![
                ("contents".to_string(), "write".to_string()),
                ("issues".to_string(), "write".to_string()),
                ("pull_requests".to_string(), "write".to_string()),
                ("metadata".to_string(), "read".to_string()),
                ("actions".to_string(), "read".to_string()),
                ("checks".to_string(), "read".to_string()),
            ],
        ),
    ] {
        let f = fake(A, vec![fine()]);
        assert_eq!(
            mint_fault(&f, &bound),
            Fault::Upstream(Sent::No, Cause::Unformed),
            "{what}"
        );
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            f.accepts(),
            0,
            "{what}: no socket opened, so no header was made"
        );
    }
}

/// A deadline already gone is a timeout sent no: the mint that would
/// leave too late to be taken never leaves and opens no socket.
#[test]
fn a_mint_whose_deadline_is_gone_never_leaves() {
    let f = fake(A, vec![fine()]);
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: SystemTime::now() - Duration::from_secs(1),
        deadline: Instant::now() + Duration::from_secs(10),
        answer: 1 << 20,
        repository: Some(REPO),
    };
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    assert_eq!(
        up.mint(&ask).expect_err("no token"),
        Fault::Timeout(Sent::No)
    );
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(f.accepts(), 0, "nothing was sent");
}

/// The upstream on a key none of the pins is mints nothing, and the
/// request's first byte never left: the pin is read before the dial.
#[test]
fn a_mint_to_a_wrong_key_is_key_mismatch_sent_no() {
    let f = fake(
        Side {
            cert: "upstream-c",
            ..A
        },
        vec![Act::Answer(answer_bytes(
            FINE,
            &[],
            good_body(false).as_bytes(),
        ))],
    );
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer: 1 << 20,
        repository: Some(REPO),
    };
    assert_eq!(
        up.mint(&ask).expect_err("no token"),
        Fault::Upstream(Sent::No, Cause::KeyMismatch)
    );
    assert!(f.plain().is_empty(), "no application byte left");
}

/// The upstream that will not take the factory's client certificate
/// mints nothing: the handshake is what ends the pass, and no answer
/// was ever read.
#[test]
fn a_client_the_upstream_will_not_take_mints_nothing() {
    let f = fake(A, vec![fine()]);
    let up = upstream_on(f.port, &["upstream-a"], "client-other", today);
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer: 1 << 20,
        repository: Some(REPO),
    };
    let got = up.mint(&ask);
    assert!(
        matches!(got, Err(Fault::Upstream(_, Cause::CertificateRefused))),
        "{got:?}"
    );
}

/// An upstream that is down mints nothing, unsent: the mint asks its
/// one thing of the one address, and it is not there.
#[test]
fn a_down_upstream_mints_nothing_unsent() {
    let closed = TcpListener::bind((HERE, 0)).expect("a port to leave closed");
    let port = closed.local_addr().expect("an address").port();
    drop(closed);
    let up = upstream_on(port, &["upstream-a"], "client-long", today);
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer: 1 << 20,
        repository: Some(REPO),
    };
    assert_eq!(
        up.mint(&ask).expect_err("no token"),
        Fault::Upstream(Sent::No, Cause::Down)
    );
}

/// An upstream that answers too slowly is ended at the deadline: the
/// request had left, the half answer mints nothing, and its bytes reach
/// no fault.
#[test]
fn a_slow_mint_answer_ends_at_the_deadline() {
    let answer = answer_bytes(FINE, &[], good_body(false).as_bytes());
    let gap = Duration::from_millis(50);
    let whole = gap * answer.len() as u32;
    let f = fake(A, vec![Act::Slow(answer, gap)]);
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let began = Instant::now();
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        // Room for a loaded machine to connect and ask; the answer takes far
        // longer than this.
        deadline: began + Duration::from_secs(3),
        answer: 1 << 20,
        repository: Some(REPO),
    };
    let got = up.mint(&ask);
    let took = began.elapsed();
    assert!(
        matches!(got, Err(Fault::Timeout(Sent::Maybe))),
        "{got:?}: the half answer mints nothing"
    );
    assert!(
        took >= Duration::from_secs(3) && took < whole,
        "the call ended after {took:?}, the whole answer takes {whole:?}"
    );
    assert!(!format!("{got:?}").contains("PLANTED"), "{got:?}");
}

/// The factory with no repository on record mints nothing: the answer
/// may name only the factory's own repository, and a host that knows no
/// repository can never be told one.
#[test]
fn a_host_with_no_repository_mints_nothing() {
    let f = fake(
        A,
        vec![Act::Answer(answer_bytes(
            FINE,
            &[],
            good_body(false).as_bytes(),
        ))],
    );
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer: 1 << 20,
        repository: None,
    };
    assert_eq!(
        up.mint(&ask).expect_err("no token"),
        Fault::Upstream(Sent::Maybe, Cause::MintFailed)
    );
}

/// The answer check on its own bytes: the contract's whole answer cut
/// at every length, and the whole answer with one byte turned into a
/// quote, a backslash and a non-ASCII byte, at every position. Each
/// body ends as a refusal or the token, never a panic: no byte of an
/// answer, however broken, takes the check's index past what it holds.
#[test]
fn the_answer_check_never_panics_on_a_malformed_answer() {
    let bytes = good_body(false).into_bytes();
    let bound = cycle_bound(false);
    let mut bodies: Vec<Vec<u8>> = (0..=bytes.len()).map(|at| bytes[..at].to_vec()).collect();
    for at in 0..bytes.len() {
        for mark in [b'"', b'\\', 0xe9] {
            let mut one = bytes.clone();
            one[at] = mark;
            bodies.push(one);
        }
    }
    // An expiry of any other length, inside a body that still reads:
    // short, empty and one byte long are what a loose check indexes.
    for cut in 0..=FUTURE.len() {
        let expiry = if cut == FUTURE.len() {
            format!("{FUTURE}x")
        } else {
            FUTURE[..cut].to_string()
        };
        let body = mint_body(
            &format!("\"{TOKEN}\""),
            &format!("\"{expiry}\""),
            &format!("\"{}\"", scope_word(false)),
            &project("\"123456789\"", &format!("\"{REPO}\"")),
        );
        bodies.push(body.into_bytes());
    }
    for body in bodies {
        let f = fake(A, vec![Act::Answer(answer_bytes(FINE, &[], &body))]);
        match mint_of(&f, &bound) {
            Ok(token) => {
                assert_eq!(token.secret.expose(), TOKEN, "only the whole answer mints")
            }
            Err(why) => {
                assert!(
                    matches!(why, Fault::Upstream(Sent::Maybe, _)),
                    "a body that came is refused by the upstream's own cause: {why:?}"
                );
                assert!(
                    !format!("{why:?}").contains("PLANTED"),
                    "the fault holds no answer: {why:?}"
                );
            }
        }
    }
}

/// A clock standing the day the contract's example answer was written,
/// inside the fixtures' dates and before the example's expiry: the one
/// time that example is an answer still in the future.
fn before_the_example() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_796_947_200)
}

/// The contract's own example answer, as its words write it, is the
/// mint's whole: taken, with that token and that expiry, for a cycle's
/// writable bound.
#[test]
fn the_contract_example_answer_is_accepted() {
    let example = r#"{"token": "ghs_example", "expires_at": "2026-12-11T13:00:00Z", "scope": "session", "project": {"id": "123456789", "name": "acme/web"}}"#;
    let f = fake(
        A,
        vec![Act::Answer(answer_bytes(FINE, &[], example.as_bytes()))],
    );
    let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
    let ask = mint::Mint {
        request: Some([9; 16]),
        bound: &cycle_bound(false),
        resolved: &resolved,
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer: 1 << 20,
        repository: Some(REPO),
    };
    let up = upstream_on(f.port, &["upstream-a"], "client-long", before_the_example);
    let got = up.mint(&ask).expect("the contract's example mints").token;
    assert_eq!(got.secret.expose(), "ghs_example");
    assert_eq!(got.until.secs(), 1_796_994_000);
}

/// The answer's project is the factory's own, case apart: the name
/// written in another case is the same repository, and the answer is
/// whole.
#[test]
fn an_answer_naming_the_repository_in_another_case_is_accepted() {
    let body = mint_body(
        &format!("\"{TOKEN}\""),
        &format!("\"{FUTURE}\""),
        &format!("\"{}\"", scope_word(false)),
        &project("\"123456789\"", "\"ACME/web\""),
    );
    let f = fake(
        A,
        vec![Act::Answer(answer_bytes(FINE, &[], body.as_bytes()))],
    );
    let got = mint_of(&f, &cycle_bound(false)).expect("case is not difference");
    assert_eq!(got.secret.expose(), TOKEN);
}

// The host's own question of the upstream (tehas-app/tehas-industry
// #3100): its answer read by the ports' reader of the form.

use super::app::{self, Reply};
use tehas_ports::APP_ANSWER;

/// The App question of a law, through the laws' upstream on `HERE`,
/// held to the laws' own repository, capped at `answer` bytes.
fn ask(f: &Fake, answer: u32) -> Reply {
    let ask = app::App {
        request: Some([9; 16]),
        resolved: &[(NAME.to_string(), vec![IpAddr::V4(HERE)])],
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer,
        repository: Some(REPO),
    };
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    up.app(&ask)
}

fn answer(body: &str) -> Act {
    Act::Answer(answer_bytes(FINE, &[], body.as_bytes()))
}

fn refusal(status: u16, word: &str) -> Act {
    Act::Answer(answer_bytes(status, &[("tehas-upstream-error", word)], b""))
}

fn facts_of(got: Reply, what: &str) -> tehas_ports::AppFacts {
    match got {
        Reply::Facts(facts) => facts,
        other => panic!("{what}: came {other:?}, not facts"),
    }
}

/// The ports' sample answer reads to its fields through the host's own
/// question, byte for byte, and nothing of it is lost on the way.
#[test]
fn the_sample_answer_reads_to_its_fields_through_the_host() {
    let f = fake(A, vec![answer(APP_ANSWER)]);
    let facts = facts_of(ask(&f, 1 << 20), "the sample answer");
    assert_eq!(facts.account.login.as_str(), "tehas-factory[bot]");
    assert_eq!(facts.account.id.as_ref().map(|i| i.as_str()), Some("9001"));
    assert_eq!(facts.grants.len(), 4, "all four permissions of the sample");
    assert!(facts.here);
}

/// Not installed is the answer of its own word: facts with their here
/// of none, never a refusal of any kind.
#[test]
fn not_installed_answers_not_installed_through_the_host() {
    let body = APP_ANSWER.replacen(r#""installed""#, r#""not-installed""#, 1);
    let f = fake(A, vec![answer(&body)]);
    let facts = facts_of(ask(&f, 1 << 20), "not installed");
    assert!(!facts.here);
    assert_eq!(facts.account.login.as_str(), "tehas-factory[bot]");
}

/// The refusals stand apart, and the not-served word of a gateway of
/// the release before is its own kind, never a site that is down.
#[test]
fn the_refusals_stand_apart() {
    let older = fake(A, vec![refusal(UNSERVED, "not-served")]);
    let got = ask(&older, 1 << 20);
    assert!(
        matches!(got, Reply::NotYet),
        "the not-yet word is its own kind, came {got:?}"
    );
    assert!(
        !matches!(got, Reply::Unreachable(..)),
        "a gateway of the release before is never a site that is down"
    );
}

/// An answer that does not read whole is unread, and nothing of its
/// bytes is kept: a name that came twice is no answer, and neither is
/// an answer past the cap.
#[test]
fn an_answer_that_does_not_read_whole_is_unread() {
    let twice = APP_ANSWER.replacen(
        r#"{"repository""#,
        r#"{"state":"installed","repository""#,
        1,
    );
    let f = fake(A, vec![answer(&twice)]);
    assert!(
        matches!(ask(&f, 1 << 20), Reply::Unread),
        "a name that came twice is no answer"
    );
    let f = fake(A, vec![answer(APP_ANSWER)]);
    assert!(
        matches!(ask(&f, 16), Reply::Unread),
        "an answer past the cap is no answer"
    );
}

// The sign-in's exchange: its one request, and its answer read as
// strictly as the mint's.

use tehas_ports::Scope;

/// The code and the back of the laws; neither may be told by anything.
const CODE: &str = "planted-code";
const BACK: &str = "https://plugins.example/_auth/callback";

fn exchange_of(f: &Fake, code: &str, back: &str, answer: u32) -> Result<signin::Answer, Fault> {
    let up = upstream_on(f.port, &["upstream-a"], "client-long", today);
    up.sign_in(&signin::SignIn {
        request: Some([9; 16]),
        code: &Secret::new(code),
        back,
        resolved: &[(NAME.to_string(), vec![IpAddr::V4(HERE)])],
        until: UNIX_EPOCH + Duration::from_secs(UNTIL),
        deadline: Instant::now() + Duration::from_secs(10),
        answer,
    })
}

/// The contract's answer, with each value as JSON.
fn person_body(token: &str, end: &str, account: &str) -> String {
    format!("{{\"token\": {token}, \"expires_at\": {end}, \"account\": {account}}}")
}

const ACCOUNT: &str = r#"{"id": 583231, "login": "ann-lee"}"#;

fn good_person() -> String {
    person_body(&format!("\"{TOKEN}\""), &format!("\"{FUTURE}\""), ACCOUNT)
}

/// The exchange leaves as one request of the client's own head, its
/// JSON the code and the back and nothing else, and its answer is the
/// person: the id as the direct path carries it, a person's account,
/// and the token with its end.
#[test]
fn the_sign_in_request_is_the_exchange_and_its_answer_the_person() {
    let f = fake(A, vec![answer(&good_person())]);
    let got = exchange_of(&f, CODE, BACK, 1 << 20).expect("a whole answer signs in");
    let told = format!("{got:?}");
    assert!(!told.contains(TOKEN), "the token is told: {told}");
    let signin::Answer::Person(signed) = got else {
        panic!("a whole answer is the person, came {told}");
    };
    assert_eq!(signed.token.secret.expose(), TOKEN);
    assert_eq!(signed.token.until.secs(), FUTURE_SECS);
    assert_eq!(signed.account.login.as_str(), "ann-lee");
    assert_eq!(signed.account.kind, tehas_ports::AccountKind::Person);
    let id = signed.account.id.as_ref().map(|id| id.as_str());
    assert_eq!(id, Some("583231"));
    let body = format!("{{\"code\":\"{CODE}\",\"back\":\"{BACK}\"}}");
    let want = format!(
        "POST /v2/signin/exchange HTTP/1.1\r\n\
         host: {NAME}:{}\r\n\
         tehas-request-id: {}\r\n\
         tehas-deadline: {}\r\n\
         content-type: application/json\r\n\
         user-agent: tehas-adapter\r\n\
         accept-encoding: gzip\r\n\
         connection: close\r\n\
         content-length: {}\r\n\
         \r\n{body}",
        f.port,
        "09".repeat(16),
        tehas_core::time::iso(UNTIL as i64),
        body.len()
    );
    assert_eq!(read_by(&f), want);
    assert_eq!(f.accepts(), 1, "one exchange, one crossing");
}

/// A code or a back that would break out of its string stays in it: the
/// body reads back as the two keys alone, with the very values given.
#[test]
fn a_code_never_leaves_its_string() {
    let (code, back) = ("c\",\"back\":\"x\\", "https://a.example/\"}\r\n{");
    let f = fake(A, vec![answer(&good_person())]);
    exchange_of(&f, code, back, 1 << 20).expect("the fake answers whole");
    let saw = read_by(&f);
    let (_, body) = saw.split_once("\r\n\r\n").expect("a body follows the head");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body).expect("the body reads"),
        serde_json::json!({"code": code, "back": back}),
    );
}

/// Every answer that is not the contract's own signs no one in: each is
/// a failure of the way after the request left, and none of its bytes
/// and no part of the request reach the fault.
#[test]
fn every_answer_that_is_not_the_exchanges_own_signs_no_one_in() {
    let t = format!("\"{TOKEN}\"");
    let end = format!("\"{FUTURE}\"");
    let of = |account: &str| person_body(&t, &end, account);
    let token = |token: &str| person_body(token, &end, ACCOUNT);
    let ends = |end: &str| person_body(&t, end, ACCOUNT);
    let long = format!(r#"{{"id": 7, "login": "{}"}}"#, "a".repeat(40));
    let cases: Vec<(&str, String)> = vec![
        ("no body", String::new()),
        ("no JSON", "planted".to_string()),
        ("a list", format!("[{}]", good_person())),
        ("a trailing byte", format!("{}x", good_person())),
        (
            "a fourth key",
            with_fifth(&good_person(), "scope", "\"read\""),
        ),
        (
            "a token twice",
            with_fifth(&good_person(), "token", "\"planted\""),
        ),
        (
            "an account twice",
            with_fifth(&good_person(), "account", ACCOUNT),
        ),
        (
            "no token",
            format!(r#"{{"expires_at": {end}, "account": {ACCOUNT}}}"#),
        ),
        (
            "no end",
            format!(r#"{{"token": {t}, "account": {ACCOUNT}}}"#),
        ),
        (
            "no account",
            format!(r#"{{"token": {t}, "expires_at": {end}}}"#),
        ),
        ("an empty token", token("\"\"")),
        ("a token of a number", token("7")),
        ("a token with a space", token("\"planted token\"")),
        ("a token with a line end", token("\"planted\\ntoken\"")),
        ("a token not ASCII", token("\"planted\u{e9}\"")),
        ("an end gone by", ends("\"2000-01-01T00:00:00Z\"")),
        ("an end of a number", ends("32503679999")),
        (
            "an end with an offset",
            ends("\"2999-12-31T23:59:59+00:00\""),
        ),
        ("an end null", ends("null")),
        ("an account of text", of("\"ann-lee\"")),
        ("an account null", of("null")),
        ("an id of text", of(r#"{"id": "7", "login": "ann-lee"}"#)),
        ("an id of zero", of(r#"{"id": 0, "login": "ann-lee"}"#)),
        ("an id below zero", of(r#"{"id": -7, "login": "ann-lee"}"#)),
        (
            "an id of a fraction",
            of(r#"{"id": 7.5, "login": "ann-lee"}"#),
        ),
        (
            "an id past its bits",
            of(r#"{"id": 18446744073709551616, "login": "ann-lee"}"#),
        ),
        (
            "an id twice",
            of(r#"{"id": 7, "id": 8, "login": "ann-lee"}"#),
        ),
        (
            "a login twice",
            of(r#"{"id": 7, "login": "ann", "login": "lee"}"#),
        ),
        ("no id", of(r#"{"login": "ann-lee"}"#)),
        ("no login", of(r#"{"id": 7}"#)),
        (
            "a third key of the account",
            of(r#"{"id": 7, "login": "ann-lee", "type": "User"}"#),
        ),
        ("an empty login", of(r#"{"id": 7, "login": ""}"#)),
        (
            "a login with a slash",
            of(r#"{"id": 7, "login": "ann/lee"}"#),
        ),
        (
            "a login with a space",
            of(r#"{"id": 7, "login": "ann lee"}"#),
        ),
        ("a login too long", of(&long)),
        ("a bot's login", of(r#"{"id": 7, "login": "ann-lee[bot]"}"#)),
    ];
    for (what, body) in cases {
        let f = fake(A, vec![answer(&body)]);
        assert_unread(exchange_of(&f, CODE, BACK, 1 << 20), what);
    }
    for status in [201, 204, 302, 400, 500] {
        let act = Act::Answer(answer_bytes(status, &[], good_person().as_bytes()));
        let f = fake(A, vec![act]);
        assert_unread(exchange_of(&f, CODE, BACK, 1 << 20), "no 200");
    }
    let f = fake(A, vec![answer(&good_person())]);
    assert_unread(exchange_of(&f, CODE, BACK, 16), "an answer past the cap");
}

/// One refused answer: the fault of an answer that cannot be read, sent
/// maybe, and nothing of the answer or the request in its text.
fn assert_unread(got: Result<signin::Answer, Fault>, what: &str) {
    let told = format!("{got:?}");
    assert!(
        matches!(got, Err(Fault::Upstream(Sent::Maybe, Cause::Other))),
        "{what}: came {told}"
    );
    for secret in [TOKEN, CODE, BACK, "planted", "ann"] {
        assert!(!told.contains(secret), "{what}: {told} tells {secret}");
    }
}

/// The table of scope words and the mint's own permissions agree: the
/// bound of a scope the gateway mints for is named by that scope's word,
/// files as the contents read alone, the merge grant's by the lend's
/// word, whose table it is, and no other scope has a word.
#[test]
fn the_scope_words_are_the_mints_own_permissions() {
    let word = |scope| {
        let bound: Vec<(String, String)> = tehas_adapter_api::stamp::permissions(scope, false)
            .iter()
            .map(|(name, level)| (name.to_string(), level.to_string()))
            .collect();
        send::scope_of(Some(&bound))
    };
    assert_eq!(word(Scope::Full), Some("full"));
    assert_eq!(word(Scope::Session), Some("session"));
    assert_eq!(word(Scope::Read), Some("read"));
    assert_eq!(word(Scope::Files), Some("files"));
    assert_eq!(word(Scope::Agent), Some("agent"));
    assert_eq!(word(Scope::CycleMerge), Some("cycle-lend"));
    assert_eq!(
        word(Scope::Unknown),
        None,
        "Unknown has no word of the gateway's"
    );
    let contents = |level: &str| vec![("contents".to_string(), level.to_string())];
    assert_eq!(send::scope_of(Some(&contents("read"))), Some("files"));
    assert_eq!(send::scope_of(Some(&contents("write"))), None);
}

/// Every scope word with its list, spelled out: the gateway's own test spells
/// its lists too, so neither side changes a word or a list alone. They are the
/// same but for `agent`, for which the gateway lends less: Pull requests read.
/// The reads stand in their two orders, one word for both.
#[test]
fn every_scope_word_and_its_list_is_spelled_here() {
    let want: [(&str, &[(&str, &str)]); 8] = [
        (
            "full",
            &[
                ("contents", "write"),
                ("issues", "write"),
                ("pull_requests", "write"),
                ("metadata", "read"),
                ("actions", "read"),
                ("checks", "read"),
                ("statuses", "read"),
            ],
        ),
        (
            "agent",
            &[
                ("contents", "read"),
                ("issues", "write"),
                ("pull_requests", "write"),
                ("metadata", "read"),
                ("actions", "read"),
                ("checks", "read"),
                ("statuses", "read"),
            ],
        ),
        (
            "session",
            &[
                ("contents", "write"),
                ("pull_requests", "write"),
                ("issues", "read"),
            ],
        ),
        (
            "cycle-lend",
            &[
                ("contents", "write"),
                ("pull_requests", "write"),
                ("issues", "read"),
                ("actions", "read"),
                ("checks", "read"),
                ("statuses", "read"),
            ],
        ),
        ("cycle-issues", &[("issues", "write"), ("metadata", "read")]),
        (
            "read",
            &[
                ("contents", "read"),
                ("pull_requests", "read"),
                ("issues", "read"),
            ],
        ),
        (
            "read",
            &[
                ("contents", "read"),
                ("issues", "read"),
                ("pull_requests", "read"),
            ],
        ),
        ("files", &[("contents", "read")]),
    ];
    assert_eq!(send::SCOPES, want);
}

/// The word of a container's port call, by its scope and port: a cycle's
/// issue writes under `cycle-issues`, every other under `cycle-lend`.
#[test]
fn a_containers_calls_leave_under_the_words_of_their_ports() {
    use tehas_adapter_api::sockets::Port;
    let word = |scope, port| {
        let bound: Vec<(String, String)> = tehas_adapter_api::stamp::bound(scope, Some(port))
            .iter()
            .map(|(name, level)| (name.to_string(), level.to_string()))
            .collect();
        send::scope_of(Some(&bound))
    };
    for scope in [Scope::Cycle, Scope::CycleMerge] {
        for port in [Port::BlueprintWrites, Port::TicketWrites] {
            assert_eq!(
                word(scope, port),
                Some("cycle-issues"),
                "{scope:?} {port:?}"
            );
        }
        for port in [Port::CodeHost, Port::CodeHostWrites, Port::Runs] {
            assert_eq!(word(scope, port), Some("cycle-lend"), "{scope:?} {port:?}");
        }
    }
    for port in [Port::CodeHostWrites, Port::Runs, Port::Blueprints] {
        assert_eq!(word(Scope::Session, port), Some("cycle-lend"), "{port:?}");
        assert_eq!(word(Scope::Read, port), Some("read"), "{port:?}");
    }
}

/// The agent's permissions are the writer's, pair for pair and in order,
/// but for the contents, which it reads alone.
#[test]
fn the_agents_permissions_are_the_writers_with_contents_read_alone() {
    use tehas_adapter_api::stamp::permissions;
    let want: Vec<(&str, &str)> = permissions(Scope::Full, false)
        .iter()
        .map(|&(name, level)| match name {
            "contents" => (name, "read"),
            _ => (name, level),
        })
        .collect();
    for read_only in [false, true] {
        assert_eq!(permissions(Scope::Agent, read_only), want);
    }
}

/// The supervisor's lend has the gateway's word of its own, its table
/// pair for pair as the stamp keeps it, and the read-only lend is the
/// cycle's read-only bound under the reads' word. The cycle's mounted
/// bound keeps the session's word: the lend is not the mounted token.
#[test]
fn the_lend_word_is_the_stamps_own_table() {
    use tehas_adapter_api::stamp::{lent, permissions};
    let owned = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, level)| (name.to_string(), level.to_string()))
            .collect()
    };
    assert_eq!(
        send::scope_of(Some(&owned(lent(false)))),
        Some("cycle-lend")
    );
    assert_eq!(send::scope_of(Some(&owned(lent(true)))), Some("read"));
    assert_eq!(
        send::scope_of(Some(&owned(permissions(Scope::Cycle, false)))),
        Some("session")
    );
    // A bound that holds only part of the lend, or the lend with one
    // more read, is no word: the table is taken whole or not at all.
    let mut part = owned(lent(false));
    part.pop();
    assert_eq!(send::scope_of(Some(&part)), None);
    let mut more = owned(lent(false));
    more.push(("metadata".to_string(), "read".to_string()));
    assert_eq!(send::scope_of(Some(&more)), None);
}

/// The shipped entry's lend grant is the stamp's lend table, name for
/// name and level for level, on every row that holds grants; the
/// session's grant is still the cycle's mounted table. Keep this law: the
/// vetting tool takes a manifest with a wider lend and says `wider`, so
/// this alone is red for it.
#[test]
fn the_shipped_lend_grant_is_the_stamps_lend_table() {
    use std::collections::BTreeMap;
    use tehas_adapter_api::stamp::{lent, permissions};
    let shipped: serde_json::Value =
        serde_json::from_slice(include_bytes!("../../../../../api/plugins-default"))
            .expect("the shipped entries read");
    let as_map = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(n, l)| (n.to_string(), l.to_string()))
            .collect()
    };
    let grant = |g: &serde_json::Value| -> BTreeMap<String, String> {
        g.as_object()
            .expect("a grant is an object")
            .iter()
            .map(|(n, l)| (n.clone(), l.as_str().expect("a level").to_string()))
            .collect()
    };
    let mut rows = 0;
    for entry in shipped["entries"].as_array().expect("entries") {
        for row in entry["entry"]["reach"]["exact"]
            .as_array()
            .expect("exact rows")
        {
            let Some(grants) = row.get("grants") else {
                continue;
            };
            rows += 1;
            assert_eq!(grant(&grants["cycle-lend"]), as_map(lent(false)));
            assert_eq!(
                grant(&grants["session"]),
                as_map(permissions(Scope::Cycle, false))
            );
        }
    }
    assert!(rows > 0, "the shipped entry holds the mint's grants");
}
