//! The TLS of the server: 1.3 alone, one way to do each thing, and the
//! certificate that `tehas read-cert` put in its place.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{aws_lc_rs, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::NoServerSessionStorage;
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex, PoisonError};
use tehas_core::read_folder::{ReadFile, ReadFolder};

/// The most bytes of the file with the key and its certificate.
const BOUND: u64 = 64 << 10;

/// The certificate that is shown, read anew for each connection, so a switch
/// needs no restart. When the file cannot be used, the last good one stays.
pub struct Certificate {
    folder: ReadFolder,
    held: Mutex<Held>,
}

struct Held {
    /// The SHA-256 of the file it was made from.
    sum: [u8; 32],
    config: Arc<ServerConfig>,
    /// The file has something else now that cannot be used, and that is said.
    is_old: bool,
}

impl Certificate {
    /// None when the file is missing or is not one private key and the
    /// certificate of that key.
    pub fn open(folder: ReadFolder) -> Option<Certificate> {
        let bytes = folder.read(ReadFile::Current, BOUND).ok()??;
        let held = Mutex::new(Held {
            sum: Sha256::digest(&bytes).into(),
            config: config(&bytes)?,
            is_old: false,
        });
        Some(Certificate { folder, held })
    }

    /// What the next connection is served with.
    pub(super) fn now(&self) -> Arc<ServerConfig> {
        let found = self.folder.read(ReadFile::Current, BOUND).ok().flatten();
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let was_old = held.is_old;
        held.is_old = !found.is_some_and(|bytes| {
            let sum: [u8; 32] = Sha256::digest(&bytes).into();
            if sum == held.sum {
                return true;
            }
            let made = config(&bytes);
            if let Some(config) = &made {
                (held.sum, held.config) = (sum, Arc::clone(config));
            }
            made.is_some()
        });
        if held.is_old && !was_old {
            super::say("current.pem cannot be used, so the certificate of before it is shown");
        }
        Arc::clone(&held.config)
    }
}

/// What the health run's own question is asked with: a client that takes the
/// certificate of `folder` alone, from who has its private key. None when there is
/// none that can be used.
pub(super) fn pinned(folder: &ReadFolder) -> Option<Arc<ClientConfig>> {
    let file = folder.read(ReadFile::Current, BOUND).ok()??;
    let shown = CertificateDer::from_pem_slice(&file).ok()?;
    let provider = Arc::new(aws_lc_rs::default_provider());
    let own = Own {
        shown,
        provider: Arc::clone(&provider),
    };
    let config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .ok()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(own))
        .with_no_client_auth();
    Some(Arc::new(config))
}

/// The check of a client that knows the certificate: its bytes, and the signature.
/// Its dates are the health file's own warning.
#[derive(Debug)]
struct Own {
    shown: CertificateDer<'static>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Own {
    fn verify_server_cert(
        &self,
        shown: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if *shown != self.shown {
            let why = "who answers shows another certificate than read/current.pem";
            return Err(rustls::Error::General(why.into()));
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
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, shown, signed, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        (self.provider.signature_verification_algorithms).supported_schemes()
    }
}

/// The name that a client asks for is not looked at: a forwarder may use it to
/// pick a factory.
fn config(file: &[u8]) -> Option<Arc<ServerConfig>> {
    let mut certificates = CertificateDer::pem_slice_iter(file);
    let (certificate, None) = (certificates.next()?.ok()?, certificates.next()) else {
        return None;
    };
    let key = PrivatePkcs8KeyDer::from_pem_slice(file).ok()?;
    // By name and in this order. The library's own list changes with it.
    let provider = CryptoProvider {
        kx_groups: vec![
            aws_lc_rs::kx_group::X25519MLKEM768,
            aws_lc_rs::kx_group::X25519,
            aws_lc_rs::kx_group::SECP256R1,
        ],
        ..aws_lc_rs::default_provider()
    };
    let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .ok()?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key.into())
        .ok()?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    config.session_storage = Arc::new(NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    config.max_early_data_size = 0;
    Some(Arc::new(config))
}
