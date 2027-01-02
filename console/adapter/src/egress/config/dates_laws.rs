//! The start line of a client certificate outside its dates.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;

const LINE: &str = "tehas-adapter: the upstream client certificate is outside its dates; every upstream call holds";

// A test certificate expired in 2021, paired with client-short-key.pem.
const EXPIRED: &str = r#"-----BEGIN CERTIFICATE-----
MIIBejCCAR+gAwIBAgICEAAwCgYIKoZIzj0EAwIwGzEZMBcGA1UEAwwQYWRhcHRl
ci1kYXRlLWxhdzAeFw0yMDAxMDEwMDAwMDBaFw0yMTAxMDEwMDAwMDBaMBsxGTAX
BgNVBAMMEGFkYXB0ZXItZGF0ZS1sYXcwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC
AAR/5izvk9q2V0ExfXHFD00LOX2tJ8wk0W5/N+DLMY+YxYdmw1NFSFINAAGWMVam
5iVeSTpxmUZKFbornMnF3foio1MwUTAPBgNVHRMBAf8EBTADAQH/MB0GA1UdDgQW
BBTOHqMrL9iKtJBYIQw6o1bgTp+vTDAfBgNVHSMEGDAWgBTOHqMrL9iKtJBYIQw6
o1bgTp+vTDAKBggqhkjOPQQDAgNJADBGAiEAvRxPBnarafxADBHH8LdU3PmkiRYD
03DhQ4UyhrEGC/0CIQCe8al+KadA2FmcN8eQBShFJKXFcKrOAPLiPJP7249DpA==
-----END CERTIFICATE-----
"#;

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/upstream")
        .join(name);
    fs::read(&path).unwrap_or_else(|_| panic!("the fixture {name} reads"))
}

fn credentials() -> Temp {
    let dir = std::env::temp_dir().join(format!(
        "adapter-dates-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("a temporary directory");
    fs::write(dir.join(CERT), EXPIRED.as_bytes()).expect("the certificate is written");
    fs::write(dir.join(KEY), fixture("client-short-key.pem")).expect("the key is written");
    Temp(dir)
}

fn loaded() -> Upstream {
    let dir = credentials();
    let pin = String::from_utf8(fixture("upstream-a.spki"))
        .expect("a pin is text")
        .trim()
        .to_string();
    let url = "https://upstream.test".to_string();
    let credentials = dir.0.display().to_string();
    let lookup = |name: &str| match name {
        UPSTREAM => Some(url.clone()),
        UPSTREAM_SPKI => Some(pin.clone()),
        CREDENTIALS => Some(credentials.clone()),
        _ => None,
    };
    load(&lookup)
        .expect("the certificate loads")
        .expect("an upstream")
}

fn before() -> SystemTime {
    UNIX_EPOCH
}

fn within() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_590_969_600)
}

fn after() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(7_258_118_400)
}

fn set_clock(up: &mut Upstream, clock: fn() -> SystemTime) {
    // `load` uses the system clock. The law gives its own copy a test clock.
    std::sync::Arc::get_mut(&mut up.0)
        .expect("the loaded upstream is not shared")
        .clock = clock;
}

#[test]
fn the_dates_line_follows_the_loaded_upstreams_clock() {
    let mut up = loaded();
    assert_eq!(
        up.dates_line(),
        Some(LINE),
        "an expired certificate still loads"
    );
    for (clock, expected) in [
        (within as fn() -> SystemTime, None),
        (after as fn() -> SystemTime, Some(LINE)),
        (before as fn() -> SystemTime, Some(LINE)),
    ] {
        set_clock(&mut up, clock);
        assert_eq!(up.dates_line(), expected);
    }
}
