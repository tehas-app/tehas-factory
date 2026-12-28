//! One certificate file of the read interface: the private key and the
//! certificate the factory signs with it, both as PEM. Made and read here
//! alone. A [`Cert`] is what may be shown of a file: it has no field for the
//! private key.

use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING as P256};
use std::time::Duration;
use tehas_core::sum::sha256_hex;
use x509_cert::certificate::{TbsCertificate, Version};
use x509_cert::der::asn1::{BitString, GeneralizedTime, Ia5String, OctetString, UtcTime};
use x509_cert::der::oid::{AssociatedOid, ObjectIdentifier};
use x509_cert::der::pem::{self, LineEnding};
use x509_cert::der::{DateTime, Decode, Encode};
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::ext::pkix::{
    BasicConstraints, ExtendedKeyUsage, KeyUsage, KeyUsages, SubjectAltName,
};
use x509_cert::ext::Extension;
use x509_cert::name::Name;
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
use x509_cert::time::{Time, Validity};
use x509_cert::Certificate;

/// The name in every certificate: a proxy in front expects it.
pub const NAME: &str = "tehas-read";
const KEY_LABEL: &str = "PRIVATE KEY";
const CERT_LABEL: &str = "CERTIFICATE";
const DAY: i64 = 86_400;

const EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
const CURVE_P256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");
const ECDSA_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
const SERVER_AUTH: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.1");

/// What may be shown of a certificate file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cert {
    /// The sha256 of the public key, as readers pin it.
    pub pin: String,
    /// Unix seconds.
    pub made: i64,
    pub ends: i64,
    /// The certificate as PEM.
    pub text: String,
}

impl Cert {
    pub fn ended(&self, now: i64) -> bool {
        now >= self.ends
    }

    /// Whether no more than one part in `parts` of the life is left.
    pub fn at_most(&self, parts: i64, now: i64) -> bool {
        (self.ends - now).saturating_mul(parts) <= self.ends - self.made
    }

    /// Whether at least half of the life is left.
    pub fn young(&self, now: i64) -> bool {
        (self.ends - now).saturating_mul(2) >= self.ends - self.made
    }
}

/// Up to 2049 in the short form, as RFC 5280 (4.1.2.5) asks.
fn time(at: i64) -> Result<Time, String> {
    let no = |_| "the clock gives no date a certificate can hold".to_string();
    let seconds = u64::try_from(at).map_err(|_| no(()))?;
    let date = DateTime::from_unix_duration(Duration::from_secs(seconds)).map_err(|_| no(()))?;
    if date.year() <= UtcTime::MAX_YEAR {
        return Ok(UtcTime::from_date_time(date).map_err(|_| no(()))?.into());
    }
    Ok(GeneralizedTime::from_date_time(date).into())
}

fn extension<T: AssociatedOid + Encode>(
    value: &T,
    critical: bool,
) -> x509_cert::der::Result<Extension> {
    Ok(Extension {
        extn_id: T::OID,
        critical,
        extn_value: OctetString::new(value.to_der()?)?,
    })
}

/// Everything that is signed. It signs no other certificate.
fn signed_part(
    public: &[u8],
    serial: &[u8],
    validity: Validity,
) -> x509_cert::der::Result<TbsCertificate> {
    let name: Name = format!("CN={NAME}").parse()?;
    let extensions = vec![
        extension(
            &BasicConstraints {
                ca: false,
                path_len_constraint: None,
            },
            true,
        )?,
        extension(&KeyUsage(KeyUsages::DigitalSignature.into()), true)?,
        extension(&ExtendedKeyUsage(vec![SERVER_AUTH]), false)?,
        extension(
            &SubjectAltName(vec![GeneralName::DnsName(Ia5String::new(NAME)?)]),
            false,
        )?,
    ];
    Ok(TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::new(serial)?,
        signature: signature_algorithm(),
        issuer: name.clone(),
        validity,
        subject: name,
        subject_public_key_info: SubjectPublicKeyInfoOwned {
            algorithm: AlgorithmIdentifierOwned {
                oid: EC_PUBLIC_KEY,
                parameters: Some((&CURVE_P256).into()),
            },
            subject_public_key: BitString::from_bytes(public)?,
        },
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions: Some(extensions),
    })
}

fn signature_algorithm() -> AlgorithmIdentifierOwned {
    AlgorithmIdentifierOwned {
        oid: ECDSA_SHA256,
        parameters: None,
    }
}

/// A new key and its certificate from `now` for `days`, as the bytes of one
/// file. They hold the private key: they go into the file and nowhere else.
pub fn make(now: i64, days: i64) -> Result<Vec<u8>, String> {
    let failed = |what: &str| format!("could not make the certificate: {what}");
    let encoding = |_| failed("its fields do not encode");
    let rng = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&P256, &rng).map_err(|_| failed("no key was made"))?;
    let pair = EcdsaKeyPair::from_pkcs8(&P256, key.as_ref(), &rng)
        .map_err(|_| failed("the key does not read"))?;
    let mut serial = [0u8; 16];
    rng.fill(&mut serial)
        .map_err(|_| failed("no random number"))?;
    let validity = Validity {
        not_before: time(now)?,
        not_after: time(now + days * DAY)?,
    };
    let signed = signed_part(pair.public_key().as_ref(), &serial, validity).map_err(encoding)?;
    let signature = pair
        .sign(&rng, &signed.to_der().map_err(encoding)?)
        .map_err(|_| failed("it was not signed"))?;
    let cert = Certificate {
        tbs_certificate: signed,
        signature_algorithm: signature_algorithm(),
        signature: BitString::from_bytes(signature.as_ref()).map_err(encoding)?,
    };
    let block = |label, der: &[u8]| {
        pem::encode_string(label, LineEnding::LF, der).map_err(|_| failed("it does not encode"))
    };
    let mut file = block(KEY_LABEL, key.as_ref())?;
    file.push_str(&block(CERT_LABEL, &cert.to_der().map_err(encoding)?)?);
    Ok(file.into_bytes())
}

/// The pin of a certificate, as readers compute it: the sha256 of its public
/// key with the algorithm (the SubjectPublicKeyInfo), in lower-case hex.
pub fn pin(der: &[u8]) -> Option<String> {
    let cert = Certificate::from_der(der).ok()?;
    let public = cert.tbs_certificate.subject_public_key_info.to_der().ok()?;
    Some(sha256_hex(&public))
}

/// What a file holds, or None when a server could not use it: anything but
/// one private key and the certificate of that key, both whole.
pub fn read(file: &[u8]) -> Option<Cert> {
    const BEGIN: &str = "-----BEGIN ";
    let text = std::str::from_utf8(file).ok()?;
    let second = text.get(1..)?.find(BEGIN)? + 1;
    let (key, cert) = text.split_at(second);
    let block = |label: &str, text: &str| {
        let (found, der) = pem::decode_vec(text.as_bytes()).ok()?;
        (found == label).then_some(der)
    };
    let key = block(KEY_LABEL, key)?;
    let der = block(CERT_LABEL, cert)?;
    let pair = EcdsaKeyPair::from_pkcs8(&P256, &key, &SystemRandom::new()).ok()?;
    let cert = Certificate::from_der(&der).ok()?;
    let fields = &cert.tbs_certificate;
    let public = &fields.subject_public_key_info;
    if public.subject_public_key.as_bytes() != Some(pair.public_key().as_ref()) {
        return None;
    }
    let at = |t: &Time| i64::try_from(t.to_unix_duration().as_secs()).ok();
    Some(Cert {
        pin: pin(&der)?,
        made: at(&fields.validity.not_before)?,
        ends: at(&fields.validity.not_after)?,
        text: pem::encode_string(CERT_LABEL, LineEnding::LF, &der).ok()?,
    })
}
