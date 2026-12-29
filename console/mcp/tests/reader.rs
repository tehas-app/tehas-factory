//! A reader of the read interface, for its tests: the certificate that it
//! pins, and TLS over a connection of its own. `src/read/serve/tests.rs` has
//! this file too.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls13_signature, CryptoProvider, SupportedKxGroup};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;

/// One element of DER.
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let len = body.len().to_be_bytes();
    let len = &len[len
        .iter()
        .take_while(|b| **b == 0)
        .count()
        .min(len.len() - 1)..];
    let mut out = vec![tag];
    if body.len() > 127 {
        out.push(0x80 | len.len() as u8);
    }
    out.extend(len);
    out.extend(body);
    out
}

fn pem(label: &str, der: &[u8]) -> String {
    use std::fmt::Write;
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for (at, three) in der.chunks(3).enumerate() {
        if at % 16 == 0 {
            text.push('\n');
        }
        let bits =
            three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for digit in 0..4 {
            let digit = (digit <= three.len()).then(|| bits >> (18 - 6 * digit) & 63);
            text.push(digit.map_or('=', |d| DIGITS[d as usize].into()));
        }
    }
    let mut out = String::new();
    write!(
        out,
        "-----BEGIN {label}-----{text}\n-----END {label}-----\n"
    )
    .unwrap();
    out
}

/// A certificate file as `tehas read-cert make` writes one, a private key and
/// the certificate that it signed, and the certificate as a client is shown
/// it. Each is made anew.
pub fn certificate() -> (String, Vec<u8>) {
    let rng = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, key.as_ref()).unwrap();
    let ecdsa_sha256 = der(0x30, &[&[6, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 2]]);
    let ec_p256 = der(
        0x30,
        &[
            &[6, 7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1],
            &[6, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7],
        ],
    );
    let no_name = der(0x30, &[]);
    let life = der(
        0x30,
        &[
            &der(0x17, &[b"260101000000Z"]),
            &der(0x17, &[b"490101000000Z"]),
        ],
    );
    let public = der(0x03, &[&[0], pair.public_key().as_ref()]);
    let signed = der(
        0x30,
        &[
            // Version 3, number 1.
            &[0xa0, 3, 2, 1, 2, 2, 1, 1],
            &ecdsa_sha256,
            &no_name,
            &life,
            &no_name,
            &der(0x30, &[&ec_p256, &public]),
        ],
    );
    let signature = pair.sign(&rng, &signed).unwrap();
    let signature = der(0x03, &[&[0], signature.as_ref()]);
    let certificate = der(0x30, &[&signed, &ecdsa_sha256, &signature]);
    let file = pem("PRIVATE KEY", key.as_ref()) + &pem("CERTIFICATE", &certificate);
    (file, certificate)
}

pub type Tls = StreamOwned<ClientConnection, UnixStream>;

/// A reader's check: this certificate, and that the server has its key.
#[derive(Debug)]
struct Pinned(Vec<u8>, CryptoProvider);

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        shown: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if shown.as_ref() != self.0 {
            return Err(rustls::Error::General("another certificate".into()));
        }
        Ok(ServerCertVerified::assertion())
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
        shown: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            shown,
            signed,
            &self.1.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.signature_verification_algorithms.supported_schemes()
    }
}

/// A client that takes the certificate `shown` alone, and has `groups` only
/// when they are given.
pub fn config(shown: &[u8], groups: Option<Vec<&'static dyn SupportedKxGroup>>) -> ClientConfig {
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = groups.unwrap_or(provider.kx_groups);
    let pinned = Pinned(shown.to_vec(), provider.clone());
    ClientConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(pinned))
        .with_no_client_auth()
}

pub fn tls(stream: UnixStream, config: ClientConfig, name: &str) -> Tls {
    let name = ServerName::try_from(name.to_string()).unwrap();
    StreamOwned::new(
        ClientConnection::new(Arc::new(config), name).unwrap(),
        stream,
    )
}

pub fn send(tls: &mut Tls, head: &str) -> io::Result<()> {
    tls.write_all(head.as_bytes())?;
    tls.write_all(b"\r\n\r\n")?;
    tls.flush()
}

/// What the server sends until it ends. An end without TLS's own is an error.
pub fn rest(tls: &mut Tls) -> io::Result<String> {
    let mut text = String::new();
    tls.read_to_string(&mut text)?;
    Ok(text)
}

pub fn status(answer: &str) -> &str {
    &answer[9..12]
}
