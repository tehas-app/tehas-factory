use super::*;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::crypto::aws_lc_rs;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, ServerConfig,
    ServerConnection, SignatureScheme,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tehas_core::read_folder;
use tehas_core::sum::sha256_hex;
use tehas_core::testdir::TestDir;

const NOW: i64 = 1_792_245_620; // 2026-10-17T14:00:20Z
const DAY: i64 = 86_400;
/// A reader takes no certificate that ends sooner than this.
const TOO_SOON: i64 = 7 * DAY;

fn folder(d: &TestDir) -> ReadFolder {
    ReadFolder::of(&Home::new(d.path()))
}

/// The command as a program runs it, its words and its answer.
fn say<T: DeserializeOwned>(f: &ReadFolder, now: i64, words: &[&str]) -> Result<T, Fail> {
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let ask = parse(&words).unwrap();
    assert!(ask.json, "{words:?}");
    run(f, &ask, now, || true).map(|text| serde_json::from_str(&text).unwrap())
}

#[derive(Debug, Deserialize)]
struct Of {
    pin: String,
    made: String,
    ends: String,
    certificate: String,
}

#[derive(Debug, Deserialize)]
struct Shown {
    current: Option<Of>,
    next: Option<Of>,
}

#[derive(Debug, Deserialize)]
struct Stands {
    state: Word,
}

#[derive(Debug, Deserialize)]
struct Word {
    word: String,
    written: Option<String>,
}

#[derive(Debug, Deserialize)]
struct New {
    r#as: String,
    new: bool,
    #[serde(flatten)]
    cert: Of,
}

#[derive(Debug, Deserialize)]
struct Switched {
    switched: bool,
}

impl Shown {
    /// The pins of the current one and the next.
    fn pins(&self) -> [Option<&str>; 2] {
        [&self.current, &self.next].map(|c| c.as_ref().map(|c| c.pin.as_str()))
    }
}

fn show(f: &ReadFolder, now: i64) -> Shown {
    say(f, now, &["show", "--json"]).unwrap()
}

fn make_with(f: &ReadFolder, now: i64, words: &[&str]) -> New {
    say(f, now, &[&["make", "--json"], words].concat()).unwrap()
}

fn made(f: &ReadFolder, now: i64) -> String {
    make_with(f, now, &[]).cert.pin
}

fn switch_to(f: &ReadFolder, now: i64, to: &str) -> Result<bool, Fail> {
    say(f, now, &["switch", "--to", to, "--json"]).map(|s: Switched| s.switched)
}

fn file(f: &ReadFolder, file: ReadFile) -> Vec<u8> {
    f.read(file, FILE_BOUND).unwrap().unwrap()
}

fn put(f: &ReadFolder, file: ReadFile, bytes: &[u8]) {
    lock(f).unwrap().write(file, bytes).unwrap();
}

/// A reader as the specification has it: its pins, and a check of the whole
/// certificate at its own time by the TLS library, which knows nothing of
/// how the certificate was made.
#[derive(Debug, Clone)]
struct Reader {
    pins: Vec<String>,
    now: i64,
}

impl ServerCertVerifier for Reader {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let key = ParsedCertificate::try_from(leaf)?.subject_public_key_info();
        if !self.pins.contains(&sha256_hex(&key)) {
            return Err(rustls::Error::General("a pin that is not trusted".into()));
        }
        // As a proxy in front has it: the certificate as the one root, the
        // name, the use and the dates.
        let mut roots = RootCertStore::empty();
        roots.add(leaf.clone().into_owned())?;
        WebPkiServerVerifier::builder_with_provider(
            Arc::new(roots),
            Arc::new(aws_lc_rs::default_provider()),
        )
        .build()
        .unwrap()
        .verify_server_cert(
            leaf,
            chain,
            name,
            ocsp,
            UnixTime::since_unix_epoch(Duration::from_secs(self.now as u64)),
        )
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 only".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &aws_lc_rs::default_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

/// The server as the specification has it: it reads `current.pem` for each
/// new connection.
fn server(f: &ReadFolder) -> Result<ServerConnection, String> {
    let bytes = fs::read(f.path(ReadFile::Current)).map_err(|e| e.to_string())?;
    let chain = CertificateDer::pem_slice_iter(&bytes)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let key = PrivateKeyDer::from_pem_slice(&bytes).map_err(|e| e.to_string())?;
    let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| e.to_string())?;
    ServerConnection::new(Arc::new(config)).map_err(|e| e.to_string())
}

impl Reader {
    fn new(pins: &[&str], now: i64) -> Reader {
        Reader {
            pins: pins.iter().map(|p| p.to_string()).collect(),
            now,
        }
    }

    /// One read: a whole TLS handshake with the served certificate.
    fn read(&self, f: &ReadFolder) -> Result<(), String> {
        let mut server = server(f)?;
        let config = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(self.clone()))
            .with_no_client_auth();
        let name = ServerName::try_from(cert::NAME).unwrap();
        let mut client =
            ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
        while client.is_handshaking() || server.is_handshaking() {
            let mut wire = Vec::new();
            client.write_tls(&mut wire).unwrap();
            server.read_tls(&mut wire.as_slice()).unwrap();
            server.process_new_packets().map_err(|e| e.to_string())?;
            let mut wire = Vec::new();
            server.write_tls(&mut wire).unwrap();
            client.read_tls(&mut wire.as_slice()).unwrap();
            client.process_new_packets().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Step 2: the waiting certificate's pin beside the ones it has.
    fn learn_next(&mut self, f: &ReadFolder) {
        let next = show(f, self.now).next.expect("one waits");
        let ends = time::from_iso(&next.ends).unwrap();
        assert!(ends - self.now > TOO_SOON, "a reader refuses it");
        if !self.pins.contains(&next.pin) {
            self.pins.push(next.pin);
        }
    }

    /// The renewal of the specification's table, begun anew as after any
    /// cut, and cut off again after `steps` of its steps. `watch` is called
    /// after each.
    fn renew(&mut self, f: &ReadFolder, steps: usize, watch: &mut dyn FnMut(&Reader)) {
        // The current one was learned at step 2: go on at step 4.
        let shown = show(f, self.now);
        let current = shown.pins()[0].unwrap();
        let begin = if self.pins.len() == 2 && self.pins[1] == current {
            4
        } else {
            1
        };
        for step in (begin..=5).take(steps) {
            match step {
                1 => drop(made(f, self.now)),
                2 => self.learn_next(f),
                3 => {
                    let next = show(f, self.now).next.unwrap().pin;
                    switch_to(f, self.now, &next).unwrap();
                }
                4 => self.read(f).unwrap(),
                _ => {
                    let shown = show(f, self.now);
                    self.pins
                        .retain(|p| shown.pins().contains(&Some(p.as_str())));
                }
            }
            watch(self);
        }
    }
}

/// The harm: a cut locks the readers out. The second reader learned the
/// waiting pin once, before the cut, and is not told again.
#[test]
fn a_renewal_cut_after_each_step_goes_on_and_every_reader_reads_throughout() {
    for cut in 0..5 {
        let d = TestDir::new(&format!("read-cert-cut-{cut}"));
        let f = folder(&d);
        let old = made(&f, NOW);
        let now = NOW + 60 * DAY;
        let mut one = Reader::new(&[&old], now);
        let mut two = one.clone();
        let mut reads = 0;
        let mut both = |one: &Reader| {
            if two.pins.len() == 1 && one.pins.len() == 2 {
                two.learn_next(&f);
            }
            for (name, reader) in [("first", one), ("second", &two)] {
                reader.read(&f).unwrap_or_else(|e| {
                    panic!("cut after step {cut}: the {name} reader is locked out: {e}")
                });
                reads += 1;
            }
        };
        both(&one);
        one.renew(&f, cut, &mut both);
        // What a cut inside a command leaves: half of the file in progress.
        fs::write(f.dir().join("next.pem.new"), "-----BEGIN PRIV").unwrap();
        one.renew(&f, 5, &mut both);
        assert!(reads >= 10, "{reads}");

        let shown = show(&f, now);
        let [new, next] = shown.pins();
        let new = new.unwrap();
        assert_ne!(new, old, "cut after step {cut}: nothing was renewed");
        assert_eq!(one.pins, [new], "cut after step {cut}");
        assert_eq!(next, None, "cut after step {cut}");
        let refused = Reader::new(&[&old], now).read(&f).unwrap_err();
        assert!(refused.contains("not trusted"), "{refused}");
    }
}

#[test]
fn each_command_is_safe_to_run_again() {
    let d = TestDir::new("read-cert-again");
    let f = folder(&d);
    let first = make_with(&f, NOW, &[]);
    assert_eq!((first.r#as.as_str(), first.new), ("current", true));
    let next = make_with(&f, NOW, &[]);
    let bytes = file(&f, ReadFile::Next);
    let again = make_with(&f, NOW + 1, &[]);
    assert_eq!((next.r#as.as_str(), next.new), ("next", true));
    assert_eq!((again.r#as.as_str(), again.new), ("next", false));
    assert_eq!(next.cert.pin, again.cert.pin);
    assert_eq!(bytes, file(&f, ReadFile::Next));

    let next = next.cert.pin;
    assert_eq!(switch_to(&f, NOW, &next), Ok(true));
    assert_eq!(switch_to(&f, NOW, &next), Ok(false));
    // Any other pin, the old one too, changes nothing.
    for other in [&first.cert.pin, &"0".repeat(64)] {
        assert_eq!(switch_to(&f, NOW, other).unwrap_err().0, 1);
    }
    assert_eq!(file(&f, ReadFile::Current), bytes);
}

/// The harm: the switch goes to a certificate that no reader has learned.
#[test]
fn a_wrong_pin_while_one_waits_locks_nobody_out() {
    let d = TestDir::new("read-cert-wrong-pin");
    let f = folder(&d);
    let reader = Reader::new(&[&made(&f, NOW)], NOW);
    made(&f, NOW);
    let _ = switch_to(&f, NOW, &"0".repeat(64));
    reader.read(&f).unwrap();
}

/// `show` in the words for a person, with a clock that is trusted or not.
fn told(f: &ReadFolder, now: i64, synchronised: fn() -> bool) -> String {
    let ask = parse(&["show".to_string()]).unwrap();
    run(f, &ask, now, synchronised).unwrap()
}

fn state(f: &ReadFolder, now: i64) -> (String, Option<String>) {
    let shown: Stands = say(f, now, &["show", "--json"]).unwrap();
    (shown.state.word, shown.state.written)
}

/// The harm: a restored machine looks well, or `show` itself writes the fresh
/// time that opens the port on old keys.
#[test]
fn show_says_when_an_old_state_keeps_the_port_shut_and_writes_nothing() {
    let d = TestDir::new("read-cert-state");
    let f = folder(&d);
    let word = |now| state(&f, now).0;
    assert_eq!(state(&f, NOW), ("new".into(), None));
    assert!(!told(&f, NOW, || true).contains("port"));
    assert!(!f.dir().exists() && !f.log_dir().exists());

    made(&f, NOW);
    let written = Some(time::iso(NOW));
    assert_eq!(state(&f, NOW + 3600), ("good".into(), written.clone()));
    assert!(!told(&f, NOW + 3600, || true).contains("port"));
    let old = NOW + 3601;
    assert_eq!(state(&f, old), ("old".into(), written.clone()));
    let said = told(&f, old, || true);
    let line = said.lines().find(|l| l.starts_with("port")).unwrap();
    assert!(line.contains(&time::iso(NOW)), "{line}");
    assert!(line.contains("tehas read confirm"), "{line}");
    assert_eq!(state(&f, NOW - 301), ("ahead".into(), written));
    assert!(told(&f, NOW, || false).contains("clock is synchronised"));
    // It wrote no time, however often it was asked.
    assert_eq!(
        file(&f, ReadFile::Alive),
        read_folder::alive_text(NOW).as_bytes()
    );
    assert_eq!(word(old), "old");

    put(&f, ReadFile::Alive, b"soon");
    assert_eq!(state(&f, NOW), ("missing".into(), None));
    fs::remove_file(f.path(ReadFile::Alive)).unwrap();
    assert_eq!(state(&f, NOW), ("missing".into(), None));
    assert!(told(&f, NOW, || true).contains("no written time"));
    assert!(!f.path(ReadFile::Alive).exists());
}

/// The harm: every try to renew gives one that readers refuse.
#[test]
fn a_waiting_certificate_past_half_its_life_is_replaced() {
    let d = TestDir::new("read-cert-old");
    let f = folder(&d);
    made(&f, NOW);
    let left_over = made(&f, NOW);
    assert_eq!(made(&f, NOW + 45 * DAY), left_over, "half its life is left");
    let now = NOW + 85 * DAY;
    let mut reader = Reader::new(&[], now);
    let next = made(&f, now);
    reader.learn_next(&f);
    switch_to(&f, now, &next).unwrap();
    reader.read(&f).unwrap();
    assert_ne!(next, left_over);
}

#[test]
fn replace_makes_a_new_waiting_one_whatever_the_age_and_leaves_the_served_one() {
    let d = TestDir::new("read-cert-replace");
    let f = folder(&d);
    let current = made(&f, NOW);
    let next = made(&f, NOW);
    let made = make_with(&f, NOW, &["--replace", "--days", "365"]);
    assert_ne!(made.cert.pin, next);
    assert_eq!((made.r#as.as_str(), made.new), ("next", true));
    assert_eq!(made.cert.ends, time::iso(NOW + 365 * DAY));
    assert_eq!(
        show(&f, NOW).pins(),
        [Some(current.as_str()), Some(made.cert.pin.as_str())]
    );
}

/// The harm: the served file is taken away because its key was lost, and
/// readers are still given the lost pin that waited.
#[test]
fn replace_without_a_served_one_leaves_no_waiting_one() {
    for broken in [false, true] {
        let d = TestDir::new("read-cert-replace-none");
        let f = folder(&d);
        made(&f, NOW);
        let lost = made(&f, NOW);
        if broken {
            put(&f, ReadFile::Next, b"half");
        }
        fs::remove_file(f.path(ReadFile::Current)).unwrap();
        let made = make_with(&f, NOW, &["--replace"]);
        assert_eq!((made.r#as.as_str(), made.new), ("current", true));
        assert_ne!(made.cert.pin, lost);
        assert_eq!(show(&f, NOW).pins(), [Some(made.cert.pin.as_str()), None]);
        assert!(!f.path(ReadFile::Next).exists());
    }
}

/// `show` reads the two files one after the other. A switch between the two
/// must not hide the pin that is served.
#[test]
fn a_switch_while_the_files_are_read_hides_no_served_pin() {
    let d = TestDir::new("read-cert-between");
    let f = folder(&d);
    made(&f, NOW);
    let next = made(&f, NOW);
    let mut reads = 0;
    let seen = files_by(|file| {
        reads += 1;
        if reads == 2 {
            switch(&lock(&f).unwrap(), &next).unwrap();
        }
        slot(&f, file)
    })
    .unwrap();
    let pins = [&seen.current, &seen.next].map(|s| s.cert().map(|c| c.pin.clone()));
    assert!(pins.contains(&Some(next)), "{pins:?}");
}

#[test]
fn a_broken_served_file_is_said_and_left_and_a_switch_mends_it() {
    let d = TestDir::new("read-cert-broken");
    let f = folder(&d);
    made(&f, NOW);
    made(&f, NOW);
    let parts = |of: ReadFile| {
        let whole = String::from_utf8(file(&f, of)).unwrap();
        let (key, cert) = whole.split_at(whole.find("-----BEGIN CERT").unwrap());
        (key.to_string(), cert.to_string())
    };
    let (key, cert) = parts(ReadFile::Current);
    let (_, other) = parts(ReadFile::Next);
    for bad in [
        String::new(),
        key.clone(),
        cert.clone(),
        format!("{key}{other}"),
        format!("{key}{cert}{cert}"),
        format!("{key}{}", &cert[..cert.len() / 2]),
    ] {
        put(&f, ReadFile::Current, bad.as_bytes());
        let (rc, why) = say::<Shown>(&f, NOW, &["show", "--json"]).unwrap_err();
        assert_eq!(rc, 1, "{why}");
        assert!(!why.contains("BEGIN"), "{why}");
        assert!(health(d.path(), NOW).reason.is_some());
        let next = made(&f, NOW);
        assert_eq!(file(&f, ReadFile::Current), bad.as_bytes());
        switch_to(&f, NOW, &next).unwrap();
        assert_eq!(show(&f, NOW).pins()[0], Some(next.as_str()));
    }
}

/// A broken waiting file never served anyone: `make` puts a whole one there.
#[test]
fn a_broken_waiting_file_is_replaced() {
    let d = TestDir::new("read-cert-broken-next");
    let f = folder(&d);
    let current = made(&f, NOW);
    put(&f, ReadFile::Next, b"half");
    let shown = show(&f, NOW);
    assert_eq!(shown.pins(), [Some(current.as_str()), None]);
    let next = made(&f, NOW);
    assert_eq!(show(&f, NOW).pins()[1], Some(next.as_str()));
}

/// The adapter's fixtures were made by another program, their pins with
/// them: the pin here is that same sum.
#[test]
fn the_pin_is_the_one_the_upstream_pins_use() {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../adapter/tests/fixtures/upstream");
    for name in ["upstream-a", "upstream-b"] {
        let pem = fs::read(at.join(format!("{name}.pem"))).unwrap();
        let want = fs::read_to_string(at.join(format!("{name}.spki"))).unwrap();
        let der = CertificateDer::from_pem_slice(&pem).unwrap();
        assert_eq!(cert::pin(&der).as_deref(), Some(want.trim()), "{name}");
    }
}

/// `openssl` with these words on a file; its standard output. Only a test
/// runs it: the factory makes its certificate itself.
fn openssl(words: &[&str], on: &Path) -> Result<Vec<u8>, String> {
    let out = Command::new("openssl")
        .args(words)
        .arg(on)
        .output()
        .expect("this test needs the program openssl");
    if out.status.success() {
        return Ok(out.stdout);
    }
    Err(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// A second judge beside the TLS library of the other tests: the program
/// `openssl` checks the signature, the name, the use and the key.
#[test]
fn openssl_reads_and_verifies_it() {
    let d = TestDir::new("read-cert-openssl");
    let f = folder(&d);
    let made = make_with(&f, NOW, &[]).cert;
    let current = f.path(ReadFile::Current);
    let cert = d.join("cert.pem");
    fs::write(&cert, &made.certificate).unwrap();
    let verify = |now: i64| {
        let now = now.to_string();
        let mut words = vec!["verify", "-x509_strict", "-check_ss_sig"];
        words.extend(["-CAfile", cert.to_str().unwrap()]);
        words.extend(["-purpose", "sslserver", "-verify_hostname", cert::NAME]);
        words.extend(["-attime", &now]);
        openssl(&words, &cert)
    };
    verify(NOW).unwrap();
    let late = verify(NOW + 90 * DAY + 1).unwrap_err();
    assert!(late.contains("expired"), "{late}");

    let shown = openssl(&["x509", "-noout", "-text", "-in"], &cert).unwrap();
    let shown = String::from_utf8(shown).unwrap();
    for has in [
        "Version: 3",
        "Signature Algorithm: ecdsa-with-SHA256",
        "ASN1 OID: prime256v1",
        "CA:FALSE",
        "DNS:tehas-read",
    ] {
        assert!(shown.contains(has), "{has}\n{shown}");
    }
    // The public half of the private key in the file is the one that is pinned.
    openssl(&["pkey", "-noout", "-check", "-in"], &current).unwrap();
    let public = openssl(&["pkey", "-pubout", "-outform", "DER", "-in"], &current).unwrap();
    assert_eq!(sha256_hex(&public), made.pin);
}

/// Readers pin the key, so one pin must name one certificate: each that is
/// made has a key of its own, and a serial number too.
#[test]
fn no_key_is_signed_twice() {
    let d = TestDir::new("read-cert-new-key");
    let f = folder(&d);
    let (mut pins, mut keys, mut serials) = (HashSet::new(), HashSet::new(), HashSet::new());
    for round in 0..8 {
        let now = NOW + round * DAY;
        let made = make_with(&f, now, &["--replace"]);
        assert!(made.new);
        let slot = if round == 0 {
            ReadFile::Current
        } else {
            ReadFile::Next
        };
        let on = f.path(slot);
        assert!(pins.insert(made.cert.pin.clone()), "a pin came back");
        assert!(keys.insert(openssl(&["pkey", "-in"], &on).unwrap()));
        let serial = openssl(&["x509", "-noout", "-serial", "-in"], &on).unwrap();
        // 16 random bytes in hex, but for zeros in front.
        assert!(serial.len() > "serial=".len() + 24, "{serial:?}");
        assert!(serials.insert(serial));
        if round % 2 == 1 {
            switch_to(&f, now, &made.cert.pin).unwrap();
        }
    }
}

/// The dates of a certificate are the reader's to check, by the TLS library.
#[test]
fn a_reader_takes_it_until_its_end_and_not_after() {
    let late = time::from_iso("2049-12-01T00:00:00Z").unwrap();
    for (now, days) in [(NOW, 14), (NOW, 90), (late, 365)] {
        let d = TestDir::new("read-cert-dates");
        let f = folder(&d);
        let made = make_with(&f, now, &["--days", &days.to_string()]).cert;
        let ends = now + days * DAY;
        assert_eq!(made.made, time::iso(now));
        assert_eq!(made.ends, time::iso(ends));
        let pin = made.pin;
        for good in [now, ends] {
            Reader::new(&[&pin], good).read(&f).unwrap();
        }
        let refused = Reader::new(&[&pin], ends + 1).read(&f).unwrap_err();
        assert!(refused.contains("xpired"), "{refused}");
    }
}

#[test]
fn the_life_is_whole_days_within_bounds_and_a_pin_is_a_whole_pin() {
    let p = |words: &[&str]| parse(&words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    let pin = "ab".repeat(32);
    let good = |verb, json| Ok(Ask { verb, json });
    assert_eq!(p(&["show"]), good(Verb::Show, false));
    let make = |days, replace| Verb::Make { days, replace };
    assert_eq!(p(&["make"]), good(make(90, false), false));
    assert_eq!(
        p(&["make", "--json", "--replace", "--days", "14"]),
        good(make(14, true), true)
    );
    assert_eq!(p(&["make", "--days", "365"]), good(make(365, false), false));
    assert_eq!(
        p(&["switch", "--to", &pin]),
        good(Verb::Switch { to: pin.clone() }, false)
    );
    for bad in [
        &[][..],
        &["drop"],
        &["show", "--replace"],
        &["show", "--json", "--json"],
        &["make", "--days"],
        &["make", "--days", "13"],
        &["make", "--days", "366"],
        &["make", "--days", "+90"],
        &["make", "--days", ""],
        &["make", "--days", "20", "--days", "20"],
        &["switch"],
        &["switch", &pin],
        &["switch", "--to"],
        &["switch", "--to", &pin.to_uppercase()],
        &["switch", "--to", &pin[1..]],
    ] {
        assert!(p(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_start_makes_the_first_certificate_once_with_its_time() {
    let d = TestDir::new("cert-first");
    let f = folder(&d);
    let pin = first(&f, NOW).unwrap().unwrap();
    assert_eq!(show(&f, NOW).pins(), [Some(&*pin), None]);
    assert_eq!(f.written(), Written::At(NOW));
    let bytes = file(&f, ReadFile::Current);
    assert_eq!(first(&f, NOW + 80 * DAY), Ok(None));
    assert_eq!(file(&f, ReadFile::Current), bytes);
}

/// The harm: the readers are locked out without a word.
#[test]
fn the_start_replaces_no_certificate_that_it_cannot_use() {
    let d = TestDir::new("cert-first-not");
    let f = folder(&d);
    made(&f, NOW);
    let good = file(&f, ReadFile::Current);
    let shut = |words: &str| {
        let before = f.read(ReadFile::Next, FILE_BOUND).unwrap();
        let (rc, why) = first(&f, NOW).unwrap_err();
        assert_eq!(rc, 78, "{why}");
        assert!(why.contains(words), "{why}");
        assert_eq!(f.read(ReadFile::Next, FILE_BOUND).unwrap(), before);
    };
    put(&f, ReadFile::Current, &good[..good.len() / 2]);
    shut("Put it back, or make a new one");
    assert_eq!(file(&f, ReadFile::Current), &good[..good.len() / 2]);

    // One that others can open.
    put(&f, ReadFile::Current, &good);
    let path = f.path(ReadFile::Current);
    let open = std::os::unix::fs::PermissionsExt::from_mode(0o644);
    fs::set_permissions(&path, open).unwrap();
    shut("could not read");
    assert_eq!(fs::read(&path).unwrap(), good);

    // One that waits, with the served one gone.
    fs::remove_file(&path).unwrap();
    put(&f, ReadFile::Next, &good);
    shut("a certificate waits");
    put(&f, ReadFile::Next, b"x");
    shut("next.pem is no private key");
    assert!(!path.exists());
}

/// The harm: the unit ends with a status that its page does not have.
#[test]
fn a_lock_that_is_held_ends_the_start_with_1() {
    let d = TestDir::new("cert-first-busy");
    let f = folder(&d);
    let _held = lock(&f).unwrap();
    assert_eq!(first(&f, NOW).unwrap_err().0, 1);
}
