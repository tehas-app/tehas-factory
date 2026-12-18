//! The verification adapter of the signed vetted list: the only place the
//! sigstore crates are named, behind the crate's `vetted-list` feature
//! (tehas-app/tehas-factory#3302, per the named dependency ask the
//! release carries). Bytes in, the
//! typed verdict out: the artifact signature, the certificate chain
//! against the pinned root and the Rekor entry are the crate's; the
//! identity of part 4, field by field against `api/plugins-signers`, is
//! core's own rule in `match_identity` beside it, so what the crate does
//! not check the crate cannot quietly skip. No network, no clock, no
//! store: the trust root arrives as bytes the release carries, read the
//! way `release.rs` carries its minisign key, never fetched (the crate's
//! TUF and log clients stay off, featurewise).

use super::{
    match_identity, parse, AllowedIdentity, Now, SigningIdentity, Verified, VerifyFailure,
    VerifyOutcome, VettedListVerifier,
};
use sigstore_trust_root::TrustedRoot;
use sigstore_types::Bundle;
use sigstore_verify::{verify, VerificationPolicy};

/// The verifier of the release: the pinned trust root as the bytes the
/// release carries beside the binary, and nothing else.
pub struct SigstoreVerifier {
    root: TrustedRoot,
}

impl SigstoreVerifier {
    /// Read the pinned root. Err names why, so the host can say which
    /// check failed. The root is reviewed release material: it is parsed
    /// once, here, and never fetched.
    pub fn new(root_json: &[u8]) -> Result<SigstoreVerifier, VerifyFailure> {
        let text = std::str::from_utf8(root_json).map_err(|_| VerifyFailure::TrustRoot)?;
        let root = TrustedRoot::from_json(text).map_err(|_| VerifyFailure::TrustRoot)?;
        Ok(SigstoreVerifier { root })
    }
}

impl VettedListVerifier for SigstoreVerifier {
    fn verify_candidate(
        &self,
        list: &[u8],
        bundle: &[u8],
        allowed: &[AllowedIdentity],
        _now: Now,
    ) -> VerifyOutcome {
        let bundle = match std::str::from_utf8(bundle)
            .map_err(|_| VerifyFailure::BundleFormat)
            .and_then(|text| Bundle::from_json(text).map_err(|_| VerifyFailure::BundleFormat))
        {
            Ok(b) => b,
            Err(f) => return VerifyOutcome::Rejected(f),
        };
        // The crate checks the signature over the artifact, the chain to
        // the pinned root and the log entry. The signer is authorized
        // beside it, not by it: the crate answers the certificate's
        // claims and core matches them field by field against the
        // release's allowed identities.
        let outcome = verify(
            list,
            &bundle,
            &VerificationPolicy::any_identity(),
            &self.root,
        );
        let result = match outcome {
            Ok(r) => r,
            Err(e) => return VerifyOutcome::Rejected(map_failure(&e)),
        };
        let Some(info) = result.certificate() else {
            return VerifyOutcome::Rejected(VerifyFailure::CertificateChain);
        };
        let claims = &info.ci_claims;
        let repository = claims.source_repository_uri.clone().unwrap_or_default();
        let workflow = claims
            .build_signer_uri
            .clone()
            .or_else(|| result.identity().map(|i| i.as_str().to_string()))
            .unwrap_or_default();
        let signer = SigningIdentity {
            issuer: info.issuer.clone().unwrap_or_default(),
            repository: repository.clone(),
            repository_id: claims.source_repository_identifier.clone(),
            workflow: workflow.clone(),
            source_ref: claims.source_repository_ref.clone(),
            trigger: claims
                .build_trigger
                .clone()
                .or_else(|| claims.deprecated_github.workflow_trigger.clone()),
        };
        // The row that matched whole owns the address the certificate's
        // answers are bared with (tehas-app/tehas-factory#5087).
        let matched = match match_identity(&signer, allowed) {
            Ok(a) => a,
            Err(f) => return VerifyOutcome::Rejected(f),
        };
        let signer = SigningIdentity {
            repository: bare(&repository, &matched.address),
            workflow: bare(&workflow, &matched.address),
            ..signer
        };
        match parse(list) {
            Ok(parsed) => {
                let serial = parsed.serial;
                VerifyOutcome::Accepted(Verified::sealed(parsed, serial, signer))
            }
            Err(why) => VerifyOutcome::Rejected(VerifyFailure::Schema(why)),
        }
    }
}

/// A provider's URI answer and the gate file's bare answer name the same
/// thing: the gate file spells `owner/name` and the workflow ref, the
/// certificate carries the https address. The address of the matched
/// signer's row bares it: no file of the reader writes that address
/// whole, the release's named file holds it (tehas-app/tehas-factory#5087).
fn bare(value: &str, address: &str) -> String {
    value.strip_prefix(address).unwrap_or(value).to_string()
}

/// The crate's named failures become the port's named verdicts, so the
/// status can say which check failed (4.1).
fn map_failure(e: &sigstore_verify::Error) -> VerifyFailure {
    use sigstore_verify::error::{Error as E, TransparencyLogError as T};
    match e {
        E::SignatureInvalid { .. } | E::ArtifactMismatch { .. } => VerifyFailure::Signature,
        E::IdentityMismatch { .. }
        | E::IssuerMismatch { .. }
        | E::Certificate(_)
        | E::TrustedCertificate { .. }
        | E::Timestamp(_) => VerifyFailure::CertificateChain,
        E::TransparencyLog(T::InclusionProof { .. })
        | E::TransparencyLog(T::InclusionPromise { .. })
        | E::TransparencyLog(T::Checkpoint { .. })
        | E::TransparencyLog(T::CheckpointRootMismatch { .. }) => VerifyFailure::LogInclusion,
        E::TransparencyLog(_) => VerifyFailure::LogEntry,
        E::InvalidBundle { .. } | E::UnsupportedBundle { .. } | E::Bundle(_) => {
            VerifyFailure::BundleFormat
        }
        E::InvalidTrustRoot { .. } | E::TrustRoot(_) => VerifyFailure::TrustRoot,
        // A failure the pinned crate adds later is still a refusal that
        // changes nothing: the port never answers Accepted from here.
        _ => VerifyFailure::Signature,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sigstore_trust_root::SIGSTORE_PRODUCTION_TRUSTED_ROOT;

    fn allowed() -> AllowedIdentity {
        AllowedIdentity {
            issuer: "https://token.actions.githubusercontent.com".to_string(),
            address: "https://github.com/".to_string(),
            repository: "tehas-app/tehas-plugins".to_string(),
            repository_id: "R_kgDO1234".to_string(),
            workflow: "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main"
                .to_string(),
            source_ref: "refs/heads/main".to_string(),
            triggers: vec![super::super::Trigger::Push],
        }
    }

    #[test]
    fn a_pinned_root_is_read_and_garbage_is_named() {
        assert!(SigstoreVerifier::new(SIGSTORE_PRODUCTION_TRUSTED_ROOT.as_bytes()).is_ok());
        assert_eq!(
            SigstoreVerifier::new(b"not a root").err(),
            Some(VerifyFailure::TrustRoot)
        );
    }

    #[test]
    fn a_bundle_that_is_not_one_refuses_and_changes_nothing() {
        let v = SigstoreVerifier::new(SIGSTORE_PRODUCTION_TRUSTED_ROOT.as_bytes())
            .expect("the production root parses");
        let list = br#"{"api":1}"#;
        for bundle in [b"garbage".as_slice(), b"{}".as_slice(), b"[]".as_slice()] {
            let out = v.verify_candidate(list, bundle, &[allowed()], Now(1_900_000_000));
            assert_eq!(out, VerifyOutcome::Rejected(VerifyFailure::BundleFormat));
        }
    }

    #[test]
    fn bare_answers_the_gate_file_spelling() {
<<<<<<< HEAD
        let at = "https://github.com/";
||||||| 1186c2779
=======
        let at = concat!("https:", "//github.com/");
>>>>>>> 26425dc4720a55227defc1c94be01fa2849c7a24
        assert_eq!(
            bare("https://github.com/tehas-app/tehas-plugins", at),
            "tehas-app/tehas-plugins"
        );
        assert_eq!(
            bare("tehas-app/tehas-plugins", at),
            "tehas-app/tehas-plugins"
        );
        assert_eq!(bare("", at), "");
        // An address that is not the row's own bares nothing: neither the
        // host that has the true host as its prefix, nor its lookalike.
        assert_eq!(
            bare("https://github.com.evil/tehas-app/tehas-plugins", at),
            "https://github.com.evil/tehas-app/tehas-plugins"
        );
        assert_eq!(
            bare("https://github.co/tehas-app/tehas-plugins", at),
            "https://github.co/tehas-app/tehas-plugins"
        );
    }

    // The laws of part 4 over a real signed bundle. The fixture is the
    // cosign v3 blob bundle of the sigstore project's own test data
    // (Apache-2.0, like the crates it tests): a real cosign signature
    // over the artifact bytes beside it, with its Rekor entry and its
    // RFC 3161 timestamp embedded and verified offline against the
    // pinned production root. Without an installed crypto provider these
    // very calls unwound: the defect the laws keep out is a panic on a
    // well formed bundle, so each one catches the unwind and demands an
    // answer.

    /// The signed bundle: `cosign-v3-blob.sigstore.json` from the
    /// sigstore project's test data, byte for byte.
    const REAL_BUNDLE: &str = include_str!("./fixtures/cosign-v3-blob.sigstore.json");

    /// The artifact the bundle signs.
    const REAL_ARTIFACT: &[u8] = include_bytes!("./fixtures/cosign-v3-blob.txt");

    fn real_verifier() -> SigstoreVerifier {
        SigstoreVerifier::new(SIGSTORE_PRODUCTION_TRUSTED_ROOT.as_bytes())
            .expect("the production root parses")
    }

    /// The verdict of a run, caught rather than unwound: the call must
    /// answer, as it does for any other refusal.
    fn verdict(verifier: &SigstoreVerifier, list: &[u8], bundle: &[u8]) -> VerifyOutcome {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            verifier.verify_candidate(list, bundle, &[allowed()], Now(1_900_000_000))
        }))
        .expect("the verifier answers instead of unwinding")
    }

    #[test]
    fn a_well_formed_bundle_from_an_identity_off_the_allowed_list_is_refused() {
        // The whole crypto path runs here: the chain, the log entry and
        // the timestamp pass against the production root, and core's own
        // rule refuses. The cosign certificate names the OAuth address
        // as its issuer, and the release's allowed list names the
        // Actions token address.
        assert_eq!(
            verdict(&real_verifier(), REAL_ARTIFACT, REAL_BUNDLE.as_bytes()),
            VerifyOutcome::Rejected(VerifyFailure::Identity {
                field: super::super::IdentityField::Issuer,
                got: "https://github.com/login/oauth".to_string(),
                want: "https://token.actions.githubusercontent.com".to_string(),
            })
        );
    }

    #[test]
    fn a_well_formed_bundle_over_other_bytes_is_refused() {
        // The same bundle, asked about bytes it never signed: the digest
        // of the served artifact differs from the digest the bundle
        // carries.
        let served =
            b"{\"api\":1,\"serial\":2,\"expires\":\"2030-01-01T00:00:00Z\",\"plugins\":[]}\n";
        assert_eq!(
            verdict(&real_verifier(), served, REAL_BUNDLE.as_bytes()),
            VerifyOutcome::Rejected(VerifyFailure::Signature)
        );
    }

    #[test]
    fn a_tampered_well_formed_bundle_is_refused() {
        let tampered = tampered_bundle(REAL_BUNDLE);
        assert!(
            Bundle::from_json(&tampered).is_ok(),
            "the tampered fixture is still a bundle the parser takes"
        );
        assert_eq!(
            verdict(&real_verifier(), REAL_ARTIFACT, tampered.as_bytes()),
            VerifyOutcome::Rejected(VerifyFailure::CertificateChain)
        );
    }

    /// The real bundle with one byte of its certificate changed deep in
    /// the signature at the DER's tail: the chain no longer builds, and
    /// the JSON stays well formed.
    fn tampered_bundle(bundle: &str) -> String {
        const KEY: &str = "\"rawBytes\":\"";
        let start = bundle.find(KEY).expect("the fixture carries a certificate") + KEY.len();
        let end = bundle[start..].find('"').expect("the certificate closes") + start;
        let mut bytes = bundle.as_bytes().to_vec();
        // The whole file is ASCII and the byte sits in the signature, so
        // the text stays valid and the DER keeps its shape.
        bytes[end - 12] = if bytes[end - 12] == b'A' { b'B' } else { b'A' };
        String::from_utf8(bytes).expect("the tampered fixture is text")
    }
}
