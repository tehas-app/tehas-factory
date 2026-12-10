//! The laws of the client toward an upstream: its settings and
//! credentials, read at start and failing closed, and the client it
//! builds, read back.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;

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

/// Two pins, each 64 lower case hex digits, for the tables.
const PIN_A: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
const PIN_B: &str = "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

/// The examples of the two settings the host and the installer both read
/// (the installer's own reader of them is to come): each setting, a
/// value, and whether it is taken. One list, so one law can later run
/// both readers over it and keep them equal.
const EXAMPLES: &[(&str, &str, bool)] = &[
    (UPSTREAM, "https://upstream.test", true),
    (UPSTREAM, "https://upstream.test:8443", true),
    (UPSTREAM, "https://upstream.test:1", true),
    (UPSTREAM, "https://upstream.test:65535", true),
    (UPSTREAM, "https://upstream", true),
    (UPSTREAM, "https://a-b.c-d.example", true),
    (UPSTREAM, " https://upstream.test ", true),
    (UPSTREAM, "http://upstream.test", false),
    (UPSTREAM, "HTTPS://upstream.test", false),
    (UPSTREAM, "https://Upstream.test", false),
    (UPSTREAM, "https://user@upstream.test", false),
    (UPSTREAM, "https://user:pass@upstream.test", false),
    (UPSTREAM, "https://upstream.test/", false),
    (UPSTREAM, "https://upstream.test/v1", false),
    (UPSTREAM, "https://upstream.test?q", false),
    (UPSTREAM, "https://upstream.test#f", false),
    (UPSTREAM, "https://[::1]", false),
    (UPSTREAM, "https://[::1]:443", false),
    (UPSTREAM, "https://192.0.2.4", false),
    (UPSTREAM, "https://127.0.0.1:8443", false),
    (UPSTREAM, "https://upstream.test:0", false),
    (UPSTREAM, "https://upstream.test:65536", false),
    (UPSTREAM, "https://upstream.test:+1", false),
    (UPSTREAM, "https://upstream.test:0443", false),
    (UPSTREAM, "https://upstream.test:", false),
    (UPSTREAM, "https://upstream.test:443:1", false),
    (UPSTREAM, "https://", false),
    (UPSTREAM, "https://up stream.test", false),
    (UPSTREAM, "https://upstream_test", false),
    (UPSTREAM, "upstream.test", false),
    (UPSTREAM_SPKI, PIN_A, true),
    (UPSTREAM_SPKI, concat!(
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        " ",
        "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
    ), true),
    (UPSTREAM_SPKI, "", false),
    (UPSTREAM_SPKI, concat!(
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        " ",
        "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100",
        " ",
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    ), false),
    (UPSTREAM_SPKI, "00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF", false),
    (UPSTREAM_SPKI, "00112233445566778899aabbccddeeff00112233445566778899aabbccddeef", false),
    (UPSTREAM_SPKI, "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff0", false),
    (UPSTREAM_SPKI, concat!(
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        "  ",
        "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
    ), false),
    (UPSTREAM_SPKI, concat!(
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        "\t",
        "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100"
    ), false),
    (UPSTREAM_SPKI, concat!(
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        " ",
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
    ), false),
    (UPSTREAM_SPKI, concat!(
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        " "
    ), false),
    (UPSTREAM_SPKI, concat!(
        " ",
        "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
    ), false),
    (UPSTREAM_SPKI, "sha256/ABEiM0RVZneImaq7zN3u/wARIjNEVWZ3iJmqu8zd7v8=", false),
];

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
            assert!(why.contains(name), "{value:?}: the refusal names {name}: {why}");
            let value = value.trim();
            if value.len() > 8 {
                assert!(!why.contains(value), "{value:?}: the refusal echoes it: {why}");
            }
        }
    }
}

/// Unset, empty or `direct`: the direct path, and nothing more is read,
/// so neither the pins nor the credentials, here both garbage, stop it.
#[test]
fn an_unset_empty_or_direct_upstream_reads_nothing_more() {
    for value in [None, Some(""), Some("   "), Some("direct"), Some(" direct ")] {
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
        ("https://upstream.test", "upstream.test", 443, "upstream.test"),
        ("https://upstream.test:443", "upstream.test", 443, "upstream.test"),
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
    let planted_cert = format!("-----BEGIN CERTIFICATE-----\n{PLANTED}\n-----END CERTIFICATE-----\n");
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
    let bad = credentials(&fixture("client-long.pem"), &fixture("client-short-key.pem"));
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
        text.contains("versions: [TLSv1_2, TLSv1_3]") || text.contains("versions: [TLSv1_3, TLSv1_2]"),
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
    let short = credentials(&fixture("client-short.pem"), &fixture("client-short-key.pem"));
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
