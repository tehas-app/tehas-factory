//! The server side of the laws' own loopback upstream: the
//! `tests/fixtures/upstream` server on key a, which asks the factory's client
//! certificate.

use std::fs;
use std::sync::Arc;

use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{aws_lc_rs, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{CertificateError, DigitallySignedStruct, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};

/// A fixture of `tests/fixtures/upstream`.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/upstream")
        .join(name);
    fs::read(&path).unwrap_or_else(|_| panic!("the fixture {name} reads"))
}

/// A fixture's pin, as the setting writes it: 64 lower case hex.
pub fn spki(name: &str) -> String {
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
pub fn server() -> Arc<ServerConfig> {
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
