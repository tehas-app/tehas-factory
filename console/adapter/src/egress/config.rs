//! The client toward an upstream, and every setting it holds (plugin spec
//! 5.2): the one module that builds the client, read once at start and
//! failing closed, whose built settings a law reads back.
//!
//! The upstream is named by `TEHAS_ADAPTER_UPSTREAM`, `https://<host>` or
//! `https://<host>:<port>` and nothing else, and verified by the pinned
//! keys of `TEHAS_ADAPTER_UPSTREAM_SPKI`, one or two lower case sha256 of
//! a subject public key, and by its name: no public root, no chain. The
//! factory's client certificate and its key come by systemd credential,
//! `upstream-cert` and `upstream-key` in `$CREDENTIALS_DIRECTORY`. A
//! setting or a credential that is missing or malformed stops the host
//! with 78; a client certificate outside its dates does not: the host
//! serves, and every upstream call holds unsent with that cause.
//!
//! The client speaks TLS 1.3, or 1.2 with the AEAD suites alone, offers
//! `http/1.1` alone, resumes no session and sends no early data. Each
//! request is one connection of its own, to an address core resolved for
//! the upstream's name and to the setting's port, never another: the host
//! looks up no name and falls back to no direct path (`send`).

use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::Resumption;
use rustls::crypto::{aws_lc_rs, CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::ParsedCertificate;
use rustls::sign::CertifiedKey;
use rustls::time_provider::TimeProvider;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, SignatureScheme,
    SupportedCipherSuite,
};
use sha2::{Digest, Sha256};
use tehas_adapter_api::http::wire::dns_name;
use tehas_core::file::read_regular;
use x509_cert::der::{Decode, Encode};
use x509_cert::Certificate;

pub(crate) mod app;
pub(crate) mod mint;
mod narrow;
pub mod requests;
pub(crate) mod send;
pub(crate) mod signin;

#[cfg(test)]
mod dates_laws;
#[cfg(test)]
pub(crate) mod tests;

/// The upstream every request leaves through: `direct`, or empty, or
/// unset, for none.
const UPSTREAM: &str = "TEHAS_ADAPTER_UPSTREAM";
/// The upstream's pinned keys.
const UPSTREAM_SPKI: &str = "TEHAS_ADAPTER_UPSTREAM_SPKI";
/// Where systemd puts the unit's credentials (`LoadCredential=`).
const CREDENTIALS: &str = "CREDENTIALS_DIRECTORY";
/// The upstream setting's word for no upstream.
const DIRECT: &str = "direct";
/// The credential of the factory's client certificate, PEM, leaf first.
const CERT: &str = "upstream-cert";
/// The credential of its key, PEM: PKCS#8, SEC1 or PKCS#1.
const KEY: &str = "upstream-key";
/// The most bytes of the certificate credential read.
const CERT_MAX: u64 = 64 << 10;
/// The most bytes of the key credential read.
const KEY_MAX: u64 = 16 << 10;
/// The port of an upstream whose setting names none.
const HTTPS_PORT: u16 = 443;
/// The one application protocol offered, and the one taken. The direct
/// wire offers the same one (`egress::direct`).
pub(crate) const ALPN: &[u8] = b"http/1.1";
/// The most bytes of an answer's head.
const HEAD_MAX: usize = 64 << 10;
/// The most headers of an answer.
const HEADERS_MAX: usize = 100;
/// The longest wait for one address to take the connection.
const CONNECT_MAX: Duration = Duration::from_secs(5);
/// The largest request body sent, the upstream's own cap. The direct
/// wire holds the same one.
pub(crate) const REQUEST_MAX: usize = 4 << 20;

/// The upstream the host sends through, as its settings name it: the
/// client built once, and shared by every pass. Its `Debug` names the
/// host, the port and the pinned keys, never a key or a certificate.
#[derive(Clone)]
pub struct Upstream(Arc<Inner>);

impl Upstream {
    /// The start line when the client certificate is outside its dates,
    /// read by the upstream's own clock; none when it is within them.
    pub fn dates_line(&self) -> Option<&'static str> {
        (!self.0.in_dates()).then_some(
            "tehas-adapter: the upstream client certificate is outside its dates; every upstream call holds",
        )
    }
}

struct Inner {
    /// The upstream's name, as the handshake must show it.
    name: ServerName<'static>,
    /// The same name, as core keys its resolved addresses.
    host: String,
    port: u16,
    /// The `Host` of each request: the name, and the port where it is not
    /// 443.
    authority: String,
    tls: Arc<ClientConfig>,
    /// The client certificate's dates, not before and not after.
    own: (SystemTime, SystemTime),
    pins: Vec<[u8; 32]>,
    /// The wall clock the dates are read by, in the handshake too: the
    /// system's, and a law's own in the laws.
    clock: fn() -> SystemTime,
    /// Whether the upstream refused the supervisor's lend, as every pass of
    /// this process knows it.
    narrow: narrow::Narrow,
}

impl Inner {
    /// Whether the client certificate is within its dates now.
    fn in_dates(&self) -> bool {
        let now = (self.clock)();
        self.own.0 <= now && now <= self.own.1
    }
}

impl fmt::Debug for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pins: Vec<String> = self.0.pins.iter().map(|p| hex(p)).collect();
        f.debug_struct("Upstream")
            .field("host", &self.0.host)
            .field("port", &self.0.port)
            .field("pins", &pins)
            .finish()
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The upstream `lookup` names, or None on the direct path: the setting
/// unset, empty or exactly `direct`, when nothing else is read. The
/// setting is read as it is, never trimmed: a space anywhere refuses it.
/// Otherwise the setting, its pinned keys and both credentials must read,
/// or the host stops: each refusal names the setting or the credential,
/// never its value. A client certificate outside its dates is served; the
/// host tells it at start.
pub fn load(lookup: &dyn Fn(&str) -> Option<String>) -> Result<Option<Upstream>, String> {
    let url = lookup(UPSTREAM).unwrap_or_default();
    let url = url.as_str();
    if url.is_empty() || url == DIRECT {
        return Ok(None);
    }
    let (host, port) = authority(url).ok_or_else(|| {
        format!("{UPSTREAM} is not https://<host> or https://<host>:<port>, a lower case name and no address")
    })?;
    let pins = lookup(UPSTREAM_SPKI)
        .as_deref()
        .and_then(pins)
        .ok_or_else(|| {
            format!("{UPSTREAM_SPKI} is not one or two lower case hex sha256 split by one space")
        })?;
    let dir = lookup(CREDENTIALS)
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_absolute())
        .ok_or_else(|| {
            format!(
                "{CREDENTIALS} names no absolute directory of the upstream credentials in UTF-8"
            )
        })?;
    // The key first: a unit that loaded neither lacks its key above all.
    let key = credential(&dir, KEY, KEY_MAX)?;
    let cert = credential(&dir, CERT, CERT_MAX)?;
    let up = build(host, port, pins, &cert, &key, SystemTime::now)?;
    Ok(Some(up))
}

/// The host and port of an upstream setting: `https://`, a name the
/// shared rule takes and no address, and a port of 1 to 65535 with no
/// sign and no leading zero, 443 where none is named. No path, not even
/// `/`, no query, fragment or user.
fn authority(url: &str) -> Option<(String, u16)> {
    let rest = url.strip_prefix("https://")?;
    if rest
        .bytes()
        .any(|b| matches!(b, b'/' | b'?' | b'#' | b'@' | b'[' | b']'))
    {
        return None;
    }
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, port_of(port)?),
        None => (rest, HTTPS_PORT),
    };
    let literal = host.parse::<std::net::IpAddr>().is_ok();
    (dns_name(host) && !literal).then(|| (host.to_string(), port))
}

/// A port as the setting writes one: digits alone, no leading zero, 1 to
/// 65535.
fn port_of(text: &str) -> Option<u16> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !digits || text.starts_with('0') {
        return None;
    }
    text.parse::<u16>().ok().filter(|p| *p > 0)
}

/// The pinned keys of the setting: one or two sha256, each 64 lower case
/// hex digits, split by one space, no two equal.
fn pins(text: &str) -> Option<Vec<[u8; 32]>> {
    let mut out: Vec<[u8; 32]> = Vec::new();
    for word in text.split(' ') {
        let hexed = word.len() == 64
            && word
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !hexed {
            return None;
        }
        let mut pin = [0u8; 32];
        for (at, pair) in pin.iter_mut().zip(word.as_bytes().chunks(2)) {
            *at = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        if out.contains(&pin) {
            return None;
        }
        out.push(pin);
    }
    (1..=2).contains(&out.len()).then_some(out)
}

/// The bytes of the credential `id` in `dir`: a regular file, never
/// through a link, not empty and within `cap`. The refusal names the
/// credential alone.
fn credential(dir: &Path, id: &str, cap: u64) -> Result<Vec<u8>, String> {
    match read_regular(&dir.join(id), cap) {
        Ok((bytes, _)) if !bytes.is_empty() => Ok(bytes),
        _ => Err(format!(
            "the upstream credential {id} is missing, empty, unreadable, not a regular file or past {cap} bytes"
        )),
    }
}

/// The upstream of a host and port, its pins, and the PEM of the client
/// certificate and its key, its dates read by `clock`. The key is read
/// into the provider's signing key once and is kept as no text. A
/// library's error is never formatted: a PEM parser's can quote the
/// file.
fn build(
    host: String,
    port: u16,
    pins: Vec<[u8; 32]>,
    cert: &[u8],
    key: &[u8],
    clock: fn() -> SystemTime,
) -> Result<Upstream, String> {
    let bad_cert =
        || format!("the upstream credential {CERT} holds no PEM certificate whose dates read");
    let bad_key =
        || format!("the upstream credential {KEY} holds no PEM private key the client can use");
    let chain = CertificateDer::pem_slice_iter(cert)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| bad_cert())?;
    let (_, own) = chain
        .first()
        .and_then(|leaf| leaf_of(leaf))
        .ok_or_else(bad_cert)?;
    let key = PrivateKeyDer::from_pem_slice(key).map_err(|_| bad_key())?;
    let provider = Arc::new(provider());
    let signing = provider
        .key_provider
        .load_private_key(key.clone_key())
        .map_err(|_| bad_key())?;
    CertifiedKey::new(chain.clone(), signing)
        .keys_match()
        .map_err(|_| format!("the upstream credentials {CERT} and {KEY} are no pair"))?;
    let name = ServerName::try_from(host.clone())
        .map_err(|_| format!("{UPSTREAM} names no host the handshake can show"))?;
    let tls = client(provider, name.clone(), pins.clone(), chain, key, clock)
        .map_err(|_| format!("the upstream client does not build from {CERT} and {KEY}"))?;
    let authority = if port == HTTPS_PORT {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    Ok(Upstream(Arc::new(Inner {
        name,
        host,
        port,
        authority,
        tls: Arc::new(tls),
        own,
        pins,
        clock,
        narrow: narrow::Narrow::default(),
    })))
}

/// The sha256 of a certificate's subject public key, as openssl's
/// `-pubkey | pkey -outform DER | dgst -sha256` computes it, and its dates.
fn leaf_of(der: &[u8]) -> Option<([u8; 32], (SystemTime, SystemTime))> {
    let cert = Certificate::from_der(der).ok()?;
    let spki = cert.tbs_certificate.subject_public_key_info.to_der().ok()?;
    let pin: [u8; 32] = Sha256::digest(&spki).into();
    let v = &cert.tbs_certificate.validity;
    Some((
        pin,
        (v.not_before.to_system_time(), v.not_after.to_system_time()),
    ))
}

/// The suites the client offers, the upstream's own: TLS 1.3, and TLS 1.2
/// with ECDHE and an AEAD alone, named so that a later default adds none.
fn suites() -> Vec<SupportedCipherSuite> {
    use aws_lc_rs::cipher_suite as s;
    vec![
        s::TLS13_AES_256_GCM_SHA384,
        s::TLS13_AES_128_GCM_SHA256,
        s::TLS13_CHACHA20_POLY1305_SHA256,
        s::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
        s::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
        s::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
        s::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
        s::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
        s::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
    ]
}

/// aws-lc's provider with the suites narrowed: the client's own, never
/// installed as the process's default. The direct wire builds its
/// config over the same provider and suites (`egress::direct`).
pub(crate) fn provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: suites(),
        ..aws_lc_rs::default_provider()
    }
}

/// The client's TLS: 1.3 and 1.2, the pinned verifier and no roots, the
/// client certificate, ALPN `http/1.1`, no resumption, no early data, the
/// extended master secret required, no key log and no secret extraction.
fn client(
    provider: Arc<CryptoProvider>,
    name: ServerName<'static>,
    pins: Vec<[u8; 32]>,
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
    clock: fn() -> SystemTime,
) -> Result<ClientConfig, Error> {
    let algorithms = provider.signature_verification_algorithms;
    let mut tls = ClientConfig::builder_with_details(provider, Arc::new(Clock(clock)))
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned {
            name,
            pins,
            algorithms,
        }))
        .with_client_auth_cert(chain, key)?;
    tls.alpn_protocols = vec![ALPN.to_vec()];
    tls.resumption = Resumption::disabled();
    tls.enable_early_data = false;
    tls.enable_sni = true;
    tls.require_ems = true;
    tls.enable_secret_extraction = false;
    Ok(tls)
}

/// The wall clock the handshake reads the upstream's dates by: the
/// upstream's own clock.
#[derive(Debug)]
struct Clock(fn() -> SystemTime);

impl TimeProvider for Clock {
    fn current_time(&self) -> Option<UnixTime> {
        (self.0)()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(UnixTime::since_unix_epoch)
    }
}

/// The upstream's verifier: its name, one of the pinned keys, a
/// certificate that names it, and within its dates. Intermediates are
/// ignored and no root is asked; the handshake's signature is still
/// checked against the pinned key, so a server that only copied the
/// certificate fails.
#[derive(Debug)]
struct Pinned {
    name: ServerName<'static>,
    pins: Vec<[u8; 32]>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        _ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let refused =
            || Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure);
        if *server_name != self.name {
            return Err(refused());
        }
        let (pin, (from, to)) = leaf_of(end_entity).ok_or_else(refused)?;
        if !self.pins.contains(&pin) {
            return Err(refused());
        }
        let parsed = ParsedCertificate::try_from(end_entity).map_err(|_| refused())?;
        rustls::client::verify_server_name(&parsed, &self.name).map_err(|_| refused())?;
        let now = UNIX_EPOCH + Duration::from_secs(now.as_secs());
        if now < from || now > to {
            return Err(refused());
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}
