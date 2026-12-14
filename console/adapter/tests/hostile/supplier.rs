//! The fake supplier and fake upstream the hostile laws attack with: a
//! loopback TLS listener in the upstream's shape (the egress laws' own
//! fake, seeded into the kit), which takes the factory's client
//! certificate on the pinned keys, answers each connection as the law
//! tells it, and records every byte it reads: the raw ones off the
//! socket and the plain ones of the request. A law hands it a script of
//! [`Act`]s, one per connection, or a matcher that reads the request and
//! writes the answer.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::crypto::{aws_lc_rs, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::{
    CertificateError, DigitallySignedStruct, Error, ServerConfig, ServerConnection,
    SignatureScheme, StreamOwned,
};
use sha2::{Digest, Sha256};

/// A fixture of `tests/fixtures/upstream`, made by its `make.sh`.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/upstream")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|_| panic!("the fixture {name} reads"))
}

/// A fixture's pin, as the setting writes it: 64 lower case hex digits.
pub fn spki(name: &str) -> String {
    String::from_utf8(fixture(&format!("{name}.spki")))
        .expect("a pin is text")
        .trim()
        .to_string()
}

/// The sha256 of the certificate's subject public key, as the pins are
/// kept.
fn sha_of(end_entity: &[u8]) -> Option<[u8; 32]> {
    use x509_cert::der::{Decode, Encode};
    let cert = x509_cert::Certificate::from_der(end_entity).ok()?;
    let der = cert.tbs_certificate.subject_public_key_info.to_der().ok()?;
    Some(Sha256::digest(der).into())
}

/// A fixture's pin, as the verifier keeps it.
pub fn pin(name: &str) -> [u8; 32] {
    let text = spki(name);
    let mut pin = [0u8; 32];
    for (at, pair) in pin.iter_mut().zip(text.as_bytes().chunks(2)) {
        *at = u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("hex");
    }
    pin
}

/// The verifier of the factory's client certificate, in the upstream's
/// own shape: one of the pinned keys, or the handshake fails.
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
    ) -> Result<ClientCertVerified, Error> {
        match sha_of(end_entity.as_ref()) {
            Some(pin) if self.0.contains(&pin) => Ok(ClientCertVerified::assertion()),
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
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.1)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.1)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.supported_schemes()
    }
}

/// How the fake's TLS is set.
#[derive(Clone, Copy)]
pub struct Side {
    /// The fixture of its certificate and key.
    pub cert: &'static str,
    /// TLS 1.2 alone, or 1.3 and 1.2.
    pub tls12_only: bool,
    /// Whether it picks `http/1.1`.
    pub alpn: bool,
    /// Whether it issues tickets and takes early data.
    pub tickets: bool,
    /// The fixture whose key signs its handshake, where that is not the
    /// key of its certificate: a server that copied a certificate.
    pub signer: Option<&'static str>,
}

/// The upstream on key a, as it is set.
pub const A: Side = Side {
    cert: "upstream-a",
    tls12_only: false,
    alpn: true,
    tickets: false,
    signer: None,
};

/// A server's certificate and a key that is not its own, given as they
/// are: no check that the two are a pair.
#[derive(Debug)]
struct Copied(Arc<rustls::sign::CertifiedKey>);

impl ResolvesServerCert for Copied {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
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
            builder.with_cert_resolver(Arc::new(Copied(Arc::new(rustls::sign::CertifiedKey::new(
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

/// A law's matcher: the bytes of the whole request in, the bytes of
/// the answer out.
pub type Matcher = Arc<dyn Fn(&[u8]) -> Vec<u8> + Send + Sync>;

/// What the fake does once it has read a request.
#[derive(Clone)]
pub enum Act {
    /// Answers these bytes and closes.
    Answer(Vec<u8>),
    /// Answers these bytes one at a time, this far apart.
    Slow(Vec<u8>, Duration),
    /// Resets the connection.
    Reset,
    /// Answers these bytes, lets them reach the client, then resets the
    /// connection without closing its record neatly.
    AnswerThenReset(Vec<u8>),
    /// Answers these bytes again and again, until the client lets go.
    Flood(Vec<u8>),
    /// Reads the request, and answers what the law's matcher writes for
    /// it. The matcher runs once per connection, on the whole request.
    Match(Matcher),
}

/// One connection the fake took: the bytes it read off the socket, the
/// ClientHello first, and the request it decrypted.
#[derive(Clone, Default)]
pub struct Conn {
    pub raw: Vec<u8>,
    pub plain: Vec<u8>,
}

/// The fake supplier: a loopback listener, and what it saw.
#[derive(Clone)]
pub struct Supplier {
    pub port: u16,
    accepts: Arc<AtomicU32>,
    conns: Arc<Mutex<Vec<Arc<Mutex<Conn>>>>>,
}

impl Supplier {
    /// Connections it took.
    pub fn accepts(&self) -> u32 {
        self.accepts.load(Ordering::SeqCst)
    }

    /// The connections it took, as each stands now.
    pub fn conns(&self) -> Vec<Conn> {
        // A connection's thread may still be closing: wait for it a
        // little, as the egress fake does.
        std::thread::sleep(Duration::from_millis(100));
        self.conns
            .lock()
            .expect("one lock")
            .iter()
            .map(|c| c.lock().expect("one lock").clone())
            .collect()
    }

    /// The application bytes it read, over every connection.
    pub fn plain(&self) -> Vec<u8> {
        self.conns().into_iter().flat_map(|c| c.plain).collect()
    }

    /// The plain bytes of each connection, as lower case text: what a
    /// law reads its request headers out of.
    pub fn requests(&self) -> Vec<String> {
        self.conns()
            .into_iter()
            .map(|c| String::from_utf8_lossy(&c.plain).to_lowercase())
            .collect()
    }

    /// Whether any byte read off any connection holds `needle`,
    /// case aside.
    pub fn saw(&self, needle: &str) -> bool {
        self.conns().iter().any(|c| {
            String::from_utf8_lossy(&c.raw)
                .to_lowercase()
                .contains(needle)
        })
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

/// The fake on loopback and a port of its own, set as `side`, that takes
/// one connection per act and answers each by it.
pub fn attack(side: Side, acts: Vec<Act>) -> Supplier {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback port");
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
    Supplier {
        port,
        accepts,
        conns,
    }
}

/// A decoy on a port of its own: it takes connections, counts them,
/// and answers nothing. The proxy law sets one on the port its
/// environment names: a client that meant to go through it would be
/// seen there.
pub fn decoy() -> Supplier {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a loopback port");
    let port = listener.local_addr().expect("an address").port();
    let accepts = Arc::new(AtomicU32::new(0));
    let conns: Arc<Mutex<Vec<Arc<Mutex<Conn>>>>> = Arc::new(Mutex::new(Vec::new()));
    let (counted, kept) = (accepts.clone(), conns.clone());
    std::thread::spawn(move || {
        for taken in listener.incoming() {
            let Ok(tcp) = taken else { return };
            counted.fetch_add(1, Ordering::SeqCst);
            let conn = Arc::new(Mutex::new(Conn::default()));
            kept.lock().expect("one lock").push(conn.clone());
            // It answers nothing: a decoy, not a proxy.
            let _ = tcp;
        }
    });
    Supplier {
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
    let act = match act {
        Act::Match(of) => Act::Answer(of(&plain)),
        act => act,
    };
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
        Act::Match(_) => unreachable!("the matcher answered above"),
    }
}

/// An answer of `status` with `headers` and `body`, framed by its length.
pub fn answer_bytes(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status} x\r\n").into_bytes();
    for (k, v) in headers {
        out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    out.extend_from_slice(format!("content-length: {}\r\n\r\n", body.len()).as_bytes());
    out.extend_from_slice(body);
    out
}

/// A plain answer of `FINE`.
pub fn fine() -> Act {
    Act::Answer(answer_bytes(
        FINE,
        &[("content-type", "text/plain")],
        b"fine",
    ))
}

/// A plain answer of `FINE` whose body is `text`.
pub fn fine_with(body: &[u8]) -> Act {
    Act::Answer(answer_bytes(
        FINE,
        &[("content-type", "application/json")],
        body,
    ))
}

/// The bytes of one gzip member of `bytes`.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    let mut z = GzEncoder::new(Vec::new(), Compression::best());
    z.write_all(bytes).expect("compressed");
    z.finish().expect("compressed")
}

/// The status of a good answer: a status is never written as a number
/// in a law.
pub const FINE: u16 = 200;
/// A redirect's status.
pub const FOUND: u16 = 302;
/// An interim answer's status.
pub const GOING: u16 = 100;
