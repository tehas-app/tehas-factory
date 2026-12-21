//! The signed vetted list of tehas-app/tehas-plugins, and the one rule of
//! 4.1: what a host keeps, when a candidate is accepted, and which entry
//! runs (plugin spec 2.0.0 parts 4 and 4.1; tehas-app/tehas-factory#3302).
//!
//! The list is `plugins.json` beside its Sigstore bundle `plugins.json.sig`.
//! A host trusts it only through the signature, never through where it was
//! fetched from. The bytes go to the port below, which answers bytes in and
//! a typed verdict out; the rules beside it keep the accepted state. The
//! signature check itself is the adapter of `vetted/verify.rs`, behind the
//! crate's `vetted-list` feature, the only place the sigstore crates are
//! named. Nothing here reaches the network, the disk or the clock: the
//! caller supplies the bytes, the allowed identities from
//! `api/plugins-signers` and the moment.
//!
//! The release's own default entry of `api/plugins-default` rides this
//! same path (tehas-app/tehas-factory#4792): [`default_candidate`]
//! gives its bytes the list's shape and [`take_release_default`] puts
//! them to the same port and the same rules beside it, so the entry is
//! taken through the signed vetted list, not through the release
//! signature alone.
//!
//! The accepted state is one record, replaced in one transaction (4.1):
//! the accepted list's digest, serial and expiry, every revocation the host
//! has ever accepted, every binding it has seen (the release memory), and
//! for each plugin its active commit with the hashes and the serial it was
//! approved under. A candidate that fails any check is discarded: the
//! accepted state is unchanged.
//!
//! The release memory keeps these rules (tehas-app/tehas-factory#4145):
//!
//! - R1 Seen. Every vetted entry of every list the host accepts is seen,
//!   whatever its row's state: vetted, revoked, or refused by the release
//!   rules. Seeing records the binding: plugin, repository (ASCII case
//!   folded), version, commit, and the grants it asked.
//! - R2 One commit per version. The first commit seen for a (repository,
//!   version) is that version's commit for good. Any later entry of that
//!   repository and version at another commit is refused (`MovedTag`),
//!   whatever state the first one had. Within one list, a version bound to
//!   two commits binds neither: both are refused and both are remembered
//!   as seen.
//! - R3 One repository per plugin. The first repository seen for a plugin
//!   name, in any state, is that plugin's repository for good. A later
//!   entry of that plugin from another repository is refused
//!   (`RepoDiffers`). A rename is a new plugin name, never a continuation.
//! - R4 Taken. A binding is taken once an accepted list has it vetted, not
//!   revoked (its row's state, or a revocation the host knows after that
//!   list), and passing the release rules at that list. Taken never goes
//!   back. The grants recorded as taken are those it asked when it was
//!   first taken: a binding first seen refused and taken later is taken
//!   with the grants of the later list. A binding is measured against the
//!   line only when it is first taken, so a taken release stays runnable
//!   and a later list never measures it again. The freeze never outlives
//!   a revocation or a refused row: a revoked release stops running, and
//!   a row refused by R2, R3 or R5 does not run, whatever order the
//!   lists came in.
//! - R5 Same binding, no more grants. An entry whose plugin, repository,
//!   version and commit equal a taken binding may not ask a grant beyond
//!   that binding's taken grants (`BindingGrew`).
//! - R6 Minor bump. An entry may not ask a grant that the highest taken
//!   release of the same plugin below it on the same `<major>.<minor>`
//!   did not ask; the mirror holds too: an entry being taken may not ask
//!   a grant that the lowest taken release above it on that line did not
//!   ask, so no release gains a grant on the line until a minor bump. A
//!   version carrying a pre-release is measured against the highest and
//!   the lowest taken releases on its whole line. With no taken release
//!   to measure against on that line, there is no limit.
//!   `GrantNeedsMinor` names the highest release below and
//!   `GrantNeedsMinorAbove` the lowest release above. A grant dropped
//!   in a patch comes back only with a minor bump. Refused and only
//!   seen rows never count here.
//! - R7 Order. The memory after a list, and every answer after it, is the
//!   same for any order of that list's rows.
//! - R8 Approval. [`check_auto_approval`] knows which plugin the pin is
//!   for: an approved pin is one whose plugin's own entry at the pin
//!   passes the release rules against the memory as it will be after the
//!   list is merged, and is the commit [`which_entry`] would pick.
//!   Approval does not check the grants given or the policy world, so an
//!   approved pin whose entry asks a grant not given is held as
//!   `GrantsBeyond`. Rows of other plugins at the same commit never
//!   decide it.
//! - R9 Revocation. Revocations match the repository ASCII case folded,
//!   the same as the memory.
//! - R10 Hold reasons. [`which_entry`] names the refusal: `AllRevoked`
//!   when every candidate is revoked, `Release(..)` when a candidate is
//!   refused by the rules, `NoEntry` only when there is no candidate: the
//!   list names no entry for the plugin, or for a blessed plugin neither
//!   the pin nor the release defaults do. The blessed pin path names the
//!   release refusal the same way.

use crate::time;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(feature = "mask")]
pub mod embedded;
#[cfg(feature = "vetted-list")]
pub mod verify;

/// A candidate list is stale when the host has not refreshed and verified
/// one for this long (4.1: 4 hours). Age is measured from the host's last
/// successful fetch, never from the list's signing time.
pub const STALE_AFTER: i64 = 4 * 3600;

/// The serial of the signed list: increasing, and a candidate below the
/// accepted one is discarded (4.1). At the accepted serial the list may
/// only be the accepted list's own bytes.
pub type Serial = u64;

/// The moment a check runs at, seconds since the epoch. The rules take it
/// as a parameter so they stay pure; the edge reads the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Now(pub i64);

/// The run triggers that may sign a list (part 4): a closed set holding no
/// pull request trigger, so a list signed from a pull request run is
/// refused whatever the certificate says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Push,
    WorkflowDispatch,
}

impl Trigger {
    /// The word the certificate and the gate file carry.
    pub fn word(self) -> &'static str {
        match self {
            Trigger::Push => "push",
            Trigger::WorkflowDispatch => "workflow_dispatch",
        }
    }

    /// The word back, None for any other, `pull_request` and
    /// `pull_request_target` among them: unnameable here is the rule.
    pub fn of(word: &str) -> Option<Trigger> {
        match word {
            "push" => Some(Trigger::Push),
            "workflow_dispatch" => Some(Trigger::WorkflowDispatch),
            _ => None,
        }
    }
}

/// One signing identity the release allows, one entry of
/// `api/plugins-signers` read into types (part 4). The host checks the
/// signing certificate against these, field by field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllowedIdentity {
    /// The OIDC issuer the certificate must name.
    pub issuer: String,
    /// The web address the certificate writes before the repository: it is
    /// stripped from the certificate's repository and workflow answers
    /// before they are compared (tehas-app/tehas-factory#5087). A signer
    /// without it is refused by the reader, never read as a default.
    pub address: String,
    /// The producer repository, owner and name.
    pub repository: String,
    /// The numeric repository id. A renamed or recreated repository
    /// gains nothing.
    pub repository_id: String,
    /// The workflow ref, the Build Signer URI: `owner/repo/.github/
    /// workflows/vet.yml@refs/heads/main`.
    pub workflow: String,
    /// The source ref the run was bound to: `refs/heads/main`.
    pub source_ref: String,
    /// The triggers that may sign.
    pub triggers: Vec<Trigger>,
}

/// The claims a signing certificate actually makes, read by the adapter
/// from the bundle's certificate chain. The certificate may write the
/// whole web address before the repository and the workflow ref: the
/// matched row's [`AllowedIdentity::address`] bares them before they are
/// compared (tehas-app/tehas-factory#5087).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SigningIdentity {
    /// The OIDC issuer the certificate carries.
    pub issuer: String,
    /// The source repository, owner and name, from the certificate's claim.
    pub repository: String,
    /// The provider's immutable id for the repository, when the certificate
    /// carries one. A certificate without it answers nothing for a
    /// repository the gate names by id.
    pub repository_id: Option<String>,
    /// The Build Signer URI the certificate carries.
    pub workflow: String,
    /// The source ref the certificate carries, when it carries one.
    pub source_ref: Option<String>,
    /// The Build Trigger the certificate carries, when it carries one.
    pub trigger: Option<String>,
}

/// The field an identity check names, so `tehas status` can say which
/// check failed (4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityField {
    Issuer,
    Repository,
    RepositoryId,
    Workflow,
    SourceRef,
    Trigger,
}

/// Why a candidate was refused by the verification, each named so the
/// status can say which check failed (4.1: a candidate that fails names
/// its check).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyFailure {
    /// The signature over the list bytes does not verify.
    Signature,
    /// The certificate chain does not build to the pinned root.
    CertificateChain,
    /// The pinned trust root could not be read.
    TrustRoot,
    /// The Rekor inclusion proof does not verify.
    LogInclusion,
    /// The transparency log entry is not one that covers this bundle.
    LogEntry,
    /// One field of the certificate differs from every allowed identity.
    Identity {
        field: IdentityField,
        got: String,
        want: String,
    },
    /// The bytes do not parse under the list's schema.
    Schema(String),
    /// The bundle file does not parse.
    BundleFormat,
}

/// The verifier's answer when every check passes, sealed: the parsed
/// list, the serial read off it and the signer whose certificate passed
/// the identity check, in one token no code outside the verifier can
/// build. The three constructors are the only ones: `sealed`, the adapter
/// of `verify.rs` alone; `for_fixture`, the fixture verifier of the
/// tests alone; and `from_release`, the verifier of the release's own
/// compiled-in default bytes alone (tehas-app/tehas-factory#4792). This
/// module's rules read the parts through the accessors here, and no one
/// outside the three constructors makes or changes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    list: VettedList,
    serial: Serial,
    signer: SigningIdentity,
}

impl Verified {
    /// The one constructor on a release path, called only by the
    /// adapter: the answer for bytes whose signature, chain, log entry
    /// and identity passed. Private to the vetted module and its
    /// children, which is the adapter and no one else.
    #[cfg(feature = "vetted-list")]
    fn sealed(list: VettedList, serial: Serial, signer: SigningIdentity) -> Verified {
        Verified {
            list,
            serial,
            signer,
        }
    }

    /// The one constructor in tests, used only by the Fake verifier's
    /// fixtures: a verdict the rule can be exercised against without a
    /// signature. Tests are a child of this module, the one place
    /// besides the adapter a verdict is built.
    #[cfg(test)]
    fn for_fixture(list: VettedList, serial: Serial, signer: SigningIdentity) -> Verified {
        Verified {
            list,
            serial,
            signer,
        }
    }

    /// The one constructor of the verifier of the release's own default
    /// bytes, beside this module's rules: the answer for the bytes this
    /// module builds from the release's compiled-in entries, whose
    /// signature is the release's signature over the program
    /// (tehas-app/tehas-factory#4792). No certificate stands behind
    /// these bytes yet, so the token's signer is empty: the rules read
    /// the list and the serial, and the verifying adapter of
    /// `verify.rs` answers with a real signer when the signed list of
    /// the entry arrives. Private like the other two, and called by
    /// that verifier alone.
    fn from_release(list: VettedList, serial: Serial) -> Verified {
        Verified {
            list,
            serial,
            signer: SigningIdentity {
                issuer: String::new(),
                repository: String::new(),
                repository_id: None,
                workflow: String::new(),
                source_ref: None,
                trigger: None,
            },
        }
    }

    /// The parsed list the verdict carries. Read by the accept and
    /// auto-approval rules alone: no code outside this module holds the
    /// token's parts.
    fn list(&self) -> &VettedList {
        &self.list
    }

    /// The serial the verifier read off the list.
    fn serial(&self) -> Serial {
        self.serial
    }

    /// The certificate's claims the identity check accepted. Tests only
    /// for now: the rules read the list and the serial, and a production
    /// reader takes this accessor out of the gate when one arrives.
    #[cfg(test)]
    fn signer(&self) -> &SigningIdentity {
        &self.signer
    }
}

/// The verdict of the port: the list's bytes in, a typed answer out, with
/// no sigstore type and no document across it (the dependency ask's seam).
/// Only the verifier answers Accepted: the verdict rides in [`Verified`],
/// the sealed token above, so no outside crate builds one itself. A
/// struct literal does not compile, written from another crate:
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::{parse, SigningIdentity, Verified, VerifyOutcome};
/// const LIST: &[u8] =
///     br#"{"api":1,"about":null,"serial":1,"expires":"2030-01-01T00:00:00Z","plugins":[]}"#;
/// let list = parse(LIST).expect("the fixture parses");
/// let signer = SigningIdentity {
///     issuer: "https://token.actions.githubusercontent.com".to_string(),
///     repository: "tehas-app/tehas-plugins".to_string(),
///     repository_id: None,
///     workflow: "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main".to_string(),
///     source_ref: None,
///     trigger: None,
/// };
/// VerifyOutcome::Accepted(Verified { list, serial: 1, signer });
/// ```
///
/// `Verified::sealed` exists only with the vetted-list feature, so its
/// guard is written only in a build with the feature: there the call
/// fails because the constructor is private, not because it is absent.
/// Run the doctests with `--features vetted-list` to hold that law.
///
#[cfg_attr(
    feature = "vetted-list",
    doc = r##"```compile_fail
use tehas_core::plugin::vetted::{parse, SigningIdentity, Verified, VerifyOutcome};
const LIST: &[u8] =
    br#"{"api":1,"about":null,"serial":1,"expires":"2030-01-01T00:00:00Z","plugins":[]}"#;
let list = parse(LIST).expect("the fixture parses");
let signer = SigningIdentity {
    issuer: "https://token.actions.githubusercontent.com".to_string(),
    repository: "tehas-app/tehas-plugins".to_string(),
    repository_id: None,
    workflow: "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main".to_string(),
    source_ref: None,
    trigger: None,
};
VerifyOutcome::Accepted(Verified::sealed(list, 1, signer));
```"##
)]
///
/// The same setup, stopped short of the forbidden lines, does compile:
///
/// ```
/// use tehas_core::plugin::vetted::{parse, SigningIdentity};
/// const LIST: &[u8] =
///     br#"{"api":1,"about":null,"serial":1,"expires":"2030-01-01T00:00:00Z","plugins":[]}"#;
/// let list = parse(LIST).expect("the fixture parses");
/// let signer = SigningIdentity {
///     issuer: "https://token.actions.githubusercontent.com".to_string(),
///     repository: "tehas-app/tehas-plugins".to_string(),
///     repository_id: None,
///     workflow: "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main".to_string(),
///     source_ref: None,
///     trigger: None,
/// };
/// assert_eq!(list.serial, 1);
/// assert_eq!(signer.repository, "tehas-app/tehas-plugins");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyOutcome {
    /// The signature, the chain, the log entry and the identity pass, and
    /// the payload parsed under the list's schema. The sealed token: only
    /// the verifier builds it.
    Accepted(Verified),
    /// One named check failed.
    Rejected(VerifyFailure),
}

/// The port. The caller supplies the list bytes, the bundle bytes, the
/// allowed identities read from `api/plugins-signers` and the moment; the
/// verifier answers. It runs no network, no clock and no store.
pub trait VettedListVerifier {
    fn verify_candidate(
        &self,
        list: &[u8],
        bundle: &[u8],
        allowed: &[AllowedIdentity],
        now: Now,
    ) -> VerifyOutcome;
}

/// The state of one plugin's entry (part 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Word {
    /// Listed, with no commit through the pipeline yet.
    Building,
    /// The commit passed, and hosts may auto-approve it.
    Vetted,
    /// Kept off, with a reason.
    Refused,
    /// Was vetted, now withdrawn.
    Revoked,
}

/// What a vetted commit's entry binds: the exact manifest, artifact,
/// `routes.json`, policy and test result, as the signing job wrote them
/// (part 4). One shape, owned here: the release's default entries draw it
/// by reference (`api/plugins-default`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The repository the entry is of, owner and name.
    pub repo: String,
    /// The vetted commit: 40 hexadecimal characters.
    pub commit: String,
    /// The release the commit is: its tag without the `v`,
    /// `<major>.<minor>.<patch>`, with at most one pre-release suffix
    /// `-rc.N` or `-beta.N`, and, when it carries none, the manifest's
    /// own `version` at the commit. Named beside the commit, so a tag
    /// moved to another commit is refused (tehas-app/tehas-factory#4145).
    pub version: String,
    /// The sha256 of `dist/`, the hash an approval ties to:
    /// [`super::dist::sha256`] of its files, not the hash of a package's
    /// index, which lists the manifest too.
    pub dist_sha256: String,
    /// The sha256 of the manifest.
    pub manifest_sha256: String,
    /// The sha256 of `routes.json`: the adapter's entry has it, an
    /// ordinary plugin's has none.
    pub routes_sha256: Option<String>,
    /// Each vendor library, with what the audit answered of its upstream.
    pub vendor: BTreeMap<String, Vendor>,
    /// Each WebAssembly module, hashed and rebuilt.
    pub wasm: BTreeMap<String, Wasm>,
    /// The modules and the source of a package built outside tehas,
    /// whose build cannot be repeated byte for byte: its modules are
    /// hashed, never rebuilt, and an entry carrying it is never blessed
    /// (the decision of 2026-12-16). None: every module of the entry is
    /// rebuilt.
    #[serde(default)]
    pub external: Option<External>,
    /// The network origins, with their credential flags: an adapter's
    /// entry has them, an ordinary plugin's has none.
    pub origins: Option<Vec<Origin>>,
    /// What people see, copied from the manifest: an adapter's entry
    /// has it, an ordinary plugin's has none.
    pub label: Option<String>,
    /// Each persisted document by the name of its operation, with the
    /// sha256 of its text: held when the reach persists, by an adapter's
    /// entry alone.
    pub operations: Option<BTreeMap<String, String>>,
    /// The provider knowledge, copied from the manifest byte for byte:
    /// an adapter's entry has it, an ordinary plugin's has none.
    pub reach: Option<tehas_ports::Reach>,
    /// The address of the adapter's own manual page.
    pub docs: Option<String>,
    /// The one address git may reach, ending on a `/` a shell reads as
    /// the end of the line. Its host is one of the entry's origins.
    pub git_root: Option<String>,
    /// The hosts a container may reach, each a lowercase domain.
    pub container_hosts: Option<Vec<String>>,
    /// The sha256 of the kit the adapter was built with.
    pub kit_sha256: Option<String>,
    /// The kit's names, each a word.
    pub kit_names: Option<Vec<String>>,
    /// The shapes of the adapter's tokens: what a token begins with,
    /// what it goes on with, and how long it is at the least.
    pub token_shapes: Option<Vec<TokenShape>>,
    /// The grants the vetted commit asks.
    pub grants: Vec<String>,
    /// The policy world and version, the plugin's or the adapter's,
    /// at one version.
    pub policy: String,
    /// The tests' word: the entry only stands when they passed.
    pub tests: String,
    /// The blessed mark, which the host takes only for a repository
    /// `api/plugins-blessed` names by its numeric repository id.
    pub blessed: bool,
    /// The state, equal to the row's own state.
    pub state: Word,
    /// When the entry was made, an ISO 8601 moment.
    pub at: String,
    /// Who made it.
    pub by: String,
    /// The reason a refused or revoked row carries.
    #[serde(default)]
    pub refusal: Option<String>,
}

impl Entry {
    /// How the entry's modules came to be: `External` when the entry
    /// flags a package built outside tehas, `Rebuilt` otherwise.
    pub fn provenance(&self) -> Provenance {
        match &self.external {
            Some(_) => Provenance::External,
            None => Provenance::Rebuilt,
        }
    }

    /// The hash the entry holds for the module `name`: the rebuilt map
    /// first, the external map beside it. One lookup, so a module of
    /// either provenance is held to its hash the same way: whatever the
    /// bytes go, they answer to the entry's hash of them and no other.
    pub fn module_sha256(&self, name: &str) -> Option<&str> {
        if let Some(w) = self.wasm.get(name) {
            return Some(w.sha256.as_str());
        }
        self.external
            .as_ref()
            .and_then(|x| x.wasm.get(name))
            .map(|w| w.sha256.as_str())
    }
}

/// A vendor library as the audit answered of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vendor {
    pub version: String,
    pub upstream: String,
    /// Whether the fetched upstream matched. A vetted entry's libraries
    /// all matched.
    pub matches: bool,
}

/// One WebAssembly module of a vetted commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wasm {
    pub sha256: String,
    /// Whether the audit rebuilt it and it matched: a core plugin's
    /// module is never binary only.
    pub rebuilt: bool,
}

/// What a package built outside tehas binds in place of rebuilt
/// modules: the modules by name, hashed, and the source they were built
/// from. A rebuild cannot be asked of such a package (its Wizer
/// snapshot's heap data differs between builds), so its modules stand on
/// their sha256 alone, with the source named beside them (the decision
/// of 2026-12-16). An entry carrying one is never blessed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct External {
    /// Each WebAssembly module by name and hash: no module named here
    /// is also named in the entry's `wasm`.
    pub wasm: BTreeMap<String, ExternalWasm>,
    /// The source the package was built from: `<repo>@<commit>`, owner
    /// and name at the 40-hex commit the build was made at.
    pub source: String,
}

/// One WebAssembly module of an external package: hashed, never rebuilt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalWasm {
    pub sha256: String,
}

/// How the modules of an accepted entry came to be. The one word for
/// both provenances, carried wherever the accepted entry's data runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    /// Rebuilt from the entry's source and matched byte for byte.
    Rebuilt,
    /// Built outside tehas, not rebuilt: its modules stand on their
    /// sha256 alone.
    External,
}

/// One network origin an adapter's entry binds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub id: String,
    pub host: String,
    pub credential: bool,
}

/// One shape of the adapter's tokens: what a token begins with, what it
/// goes on with, and how long it is at the least. The gateway reads a
/// token's shape to tell the adapter's own from the host's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenShape {
    /// The token's first characters, three to sixteen of them.
    pub prefix: String,
    /// What follows the prefix.
    pub rest: TokenRest,
    /// The token's least length, the prefix among them.
    pub least: u8,
    /// True where the shape is a user token of an App that expires: the
    /// one kind a person may bring to a development session. The list of
    /// shapes tells tokens apart; this mark says what a person may bring.
    /// A plain bool: absent and false are one thing, no; a null is
    /// refused, as the schema says.
    #[serde(default, skip_serializing_if = "is_false")]
    pub person: bool,
}

/// A plain no is left out on the way back out: what read as absent
/// stays absent, and only a true is written.
fn is_false(v: &bool) -> bool {
    !*v
}

/// What follows a token's prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenRest {
    /// Letters and digits.
    Alnum,
    /// Letters, digits, hyphen and underscore.
    Word,
    /// Base64url: letters, digits, hyphen and underscore, in the
    /// alphabet a link may carry.
    Base64Url,
}

impl TokenRest {
    /// Whether `b` may stand after the prefix.
    pub fn holds(self, b: u8) -> bool {
        match self {
            TokenRest::Alnum => b.is_ascii_alphanumeric(),
            TokenRest::Word | TokenRest::Base64Url => {
                b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
            }
        }
    }
}

/// One row of the list: a plugin and its entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plugin {
    /// The plugin's name: a lower-case word.
    pub name: String,
    pub about: Option<String>,
    /// The repository's address for showing; the entry's `repo` is the
    /// one the host checks.
    pub repo: Option<String>,
    /// The grants the listed manifest asks.
    pub asks: Vec<String>,
    pub model: bool,
    pub needs: Needs,
    pub state: Word,
    /// The vetted entry: none while the plugin is building or refused.
    pub vetted: Option<Entry>,
}

/// What a listed plugin needs of the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// The tehas version line the plugin needs.
    pub tehas: String,
}

/// The signed list itself: `plugins.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VettedList {
    /// The file's api version, one.
    pub api: u8,
    pub about: Option<String>,
    /// Increasing with every signing.
    pub serial: Serial,
    /// When the list expires, an ISO 8601 moment. An expired list stays in
    /// force for what is approved and turns off auto-approval of new
    /// commits (4.1).
    pub expires: String,
    pub plugins: Vec<Plugin>,
}

/// The two policy worlds 4.1 admits. Written from `concat` so the host's
/// state labels keep their one owner in `host/labels.tsv`. Published so a
/// test that must shape an entry of a world asks this module for the word
/// instead of spelling it beside its owner.
pub const WORLD_PLUGIN: &str = concat!("tehas", ":plugin");
pub const WORLD_ADAPTER: &str = concat!("tehas", ":adapter");

/// True when an entry's policy words name the adapter's world. The word
/// keeps its one owner above: a reader asks, it does not spell.
pub fn policy_is_adapter(policy: &str) -> bool {
    Policy::parse(policy).is_some_and(|p| p.world == WORLD_ADAPTER)
}

/// Where a default entry names its reach, the reach keeps its own laws
/// and a persisted document names its operations: what taking the
/// adapter's entry always asked, kept whole for the reader that filters
/// by world and pin itself. An entry may name no reach while the table
/// still holds none: then there is nothing here to keep.
pub fn default_reach_is_kept(entry: &Entry) -> Result<(), String> {
    let Some(reach) = entry.reach.as_ref() else {
        return Ok(());
    };
    reach
        .check()
        .map_err(|why| format!("its reach is refused, {why}"))?;
    if reach.persisted.is_some() && !entry.operations.as_ref().is_some_and(|o| !o.is_empty()) {
        return Err("it persists a document with no operations named".to_string());
    }
    Ok(())
}

/// The policy world and version of an entry, one world at one version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// The plugin's world or the adapter's: one of the two consts above.
    pub world: String,
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Policy {
    /// The policy word back, None for any other shape.
    pub fn parse(word: &str) -> Option<Policy> {
        let (world, version) = word.split_once('@')?;
        if world != WORLD_PLUGIN && world != WORLD_ADAPTER {
            return None;
        }
        let mut parts = version.split('.');
        let mut whole = || parts.next()?.parse::<u64>().ok();
        let (Some(major), Some(minor), Some(patch), None) =
            (whole(), whole(), whole(), parts.next())
        else {
            return None;
        };
        Some(Policy {
            world: world.to_string(),
            major,
            minor,
            patch,
        })
    }

    /// The world and its minor, what a host says it supports.
    pub fn world_minor(&self) -> String {
        format!("{}@{}.{}", self.world, self.major, self.minor)
    }
}

/// A sha256: 64 lower-case hexadecimal characters.
fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// A git commit: 40 lower-case hexadecimal characters.
fn is_commit(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// The most digits of one number of a version: nine, as the manifest's
/// `version` holds it, so every number fits 32 bits.
const VERSION_DIGITS_MAX: usize = 9;

/// The pre-release kind of a version: the three words a version may carry.
/// The ordering key of [`Version`] puts alpha below beta, beta below rc, and
/// all three below a version that carries neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pre {
    Alpha(u32),
    Beta(u32),
    Rc(u32),
}

/// A release's version as [`version_parts`] reads it: three whole numbers
/// and at most one pre-release. Ordered: a pre-release sorts below its
/// release, alpha below beta, beta below rc, and within a kind the number
/// compares as a number, so rc.2 is below rc.10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Version {
    major: u32,
    minor: u32,
    patch: u32,
    pre: Option<Pre>,
}

impl Version {
    /// The ordering key: the three numbers, then the pre-release kind
    /// below the release, alpha below beta, beta below rc, and its number
    /// last.
    fn order(&self) -> (u32, u32, u32, u8, u32) {
        let (kind, n) = match self.pre {
            Some(Pre::Alpha(n)) => (0, n),
            Some(Pre::Beta(n)) => (1, n),
            Some(Pre::Rc(n)) => (2, n),
            None => (3, 0),
        };
        (self.major, self.minor, self.patch, kind, n)
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.order().cmp(&other.order())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// A release's version, `<major>.<minor>.<patch>`, with at most one
/// pre-release suffix, `-alpha.N`, `-beta.N` or `-rc.N`. Lower case only,
/// and N is a whole number written by the same rule as the other parts.
/// Nothing else is accepted: no other pre-release word, no second suffix,
/// no `+build` and no `v`, so a version is written one way only. The one
/// reader of a version here: the entry's check, the release memory and the
/// tag against the manifest all ask it.
fn version_parts(s: &str) -> Option<Version> {
    let (numbers, pre) = match s.split_once('-') {
        Some((v, p)) => (v, Some(p)),
        None => (s, None),
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    let [major, minor, patch] = parts.as_slice() else {
        return None;
    };
    let whole = |p: &str| -> Option<u32> {
        let ok = !p.is_empty()
            && p.len() <= VERSION_DIGITS_MAX
            && p.bytes().all(|b| b.is_ascii_digit())
            && (p.len() == 1 || !p.starts_with('0'));
        ok.then(|| p.parse().ok()).flatten()
    };
    let (Some(major), Some(minor), Some(patch)) = (whole(major), whole(minor), whole(patch)) else {
        return None;
    };
    let pre = match pre {
        None => None,
        Some(p) => {
            let (word, n) = p.split_once('.')?;
            let n = whole(n)?;
            match word {
                "alpha" => Some(Pre::Alpha(n)),
                "beta" => Some(Pre::Beta(n)),
                "rc" => Some(Pre::Rc(n)),
                _ => return None,
            }
        }
    };
    Some(Version {
        major,
        minor,
        patch,
        pre,
    })
}

/// A plugin name: a lower-case word, and the core's own limit.
fn is_plugin_name(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && s.len() <= super::NAME_MAX
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `owner/name`.
fn is_repo(s: &str) -> bool {
    let Some((owner, name)) = s.split_once('/') else {
        return false;
    };
    !owner.is_empty()
        && !name.is_empty()
        && !name.contains('/')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'/'))
}

fn is_hex_shape(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'/'))
}

/// The label a person sees: 1 to 24 characters, no control character
/// and no line break, no character a reader does not see
/// ([`crate::text::hidden`]) and none of `<`, `>`, `&`, `"` or the
/// backtick: the label goes into people's words and onto pages, so it
/// carries no markup a page would read and nothing a reader cannot see.
pub(crate) fn is_label(s: &str) -> bool {
    (1..=24).contains(&s.chars().count())
        && !s.chars().any(|c| {
            c.is_control() || crate::text::hidden(c) || matches!(c, '<' | '>' | '&' | '"' | '`')
        })
}

/// The name of a persisted operation: a letter, then word characters.
pub(crate) fn is_operation(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The address of a manual page: https, its host onward plain of any
/// query, fragment or user info, to 256 characters.
pub(crate) fn is_docs(s: &str) -> bool {
    s.strip_prefix("https://").is_some_and(|rest| {
        !rest.is_empty() && !rest.contains(['?', '#', '@']) && s.chars().count() <= 256
    })
}

/// The one address git may reach: an https host of lowercase letters,
/// digits, dots and hyphens, each end a letter or a digit, ending on a
/// `/` a shell reads as the end of the line. Nothing else a shell knows
/// may stand in it.
pub(crate) fn is_git_root(s: &str) -> bool {
    git_host(s).is_some_and(|body| {
        !body.is_empty()
            && s.chars().count() <= 128
            && body
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'))
            && body
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphanumeric())
            && body
                .as_bytes()
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric())
    })
}

/// The host of a git root, the `https://` and the trailing `/` apart.
pub(crate) fn git_host(s: &str) -> Option<&str> {
    s.strip_prefix("https://")?.strip_suffix('/')
}

/// A container's host: lowercase labels of letters, digits and hyphens,
/// each end a letter or a digit, and a last label that begins as a
/// letter and is at least two.
pub(crate) fn is_container_host(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    labels.len() >= 2
        && labels.iter().enumerate().all(|(n, label)| {
            let last = n + 1 == labels.len();
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && label
                    .as_bytes()
                    .first()
                    .is_some_and(|b| b.is_ascii_alphanumeric())
                && label
                    .as_bytes()
                    .last()
                    .is_some_and(|b| b.is_ascii_alphanumeric())
                && (!last || (label.len() >= 2 && label.as_bytes()[0].is_ascii_lowercase()))
        })
}

/// A kit's name: a lowercase word to 32 characters.
pub(crate) fn is_kit_name(s: &str) -> bool {
    (1..=32).contains(&s.chars().count())
        && s.as_bytes().first().is_some_and(|b| b.is_ascii_lowercase())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A token's prefix: 3 to 16 of letters, digits, hyphen and underscore.
pub(crate) fn is_token_prefix(s: &str) -> bool {
    (3..=16).contains(&s.chars().count())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// The most container hosts and kit names an entry may name, and the
/// most token shapes it may describe.
const HOSTS_MAX: usize = 8;
const TOKEN_SHAPES_MAX: usize = 16;
const TOKEN_LEAST: (u8, u8) = (10, 64);

/// Read the signed list's bytes, closed objects throughout: a key the
/// reader does not know is no list. The signature check runs before this
/// at the port; the serial rule runs beside it at `accept_candidate`.
pub fn parse(bytes: &[u8]) -> Result<VettedList, String> {
    let list: VettedList = serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "the list does not parse: {}",
            super::shown(&e.to_string(), false)
        )
    })?;
    validate_list(&list)?;
    Ok(list)
}

fn validate_list(list: &VettedList) -> Result<(), String> {
    if list.api != 1 {
        return Err(format!("the list's api is {}, not 1", list.api));
    }
    if list.serial < 1 {
        return Err("the list carries no serial".to_string());
    }
    if time::from_iso(&list.expires).is_none() {
        return Err(format!(
            "the list's expires is not an ISO 8601 moment: {}",
            super::shown(&list.expires, false)
        ));
    }
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for p in &list.plugins {
        if !is_plugin_name(&p.name) {
            return Err(format!(
                "the plugin name is not a word: {}",
                super::shown(&p.name, false)
            ));
        }
        let name = super::shown(&p.name, true);
        if !names.insert(&p.name) {
            return Err(format!("the plugin {name} is listed twice"));
        }
        match (p.state, &p.vetted) {
            (Word::Building | Word::Refused, None) => {}
            (Word::Vetted | Word::Revoked, Some(e)) => {
                if e.state != p.state {
                    return Err(format!(
                        "the plugin {name} says {} and its entry says {}",
                        word_str(p.state),
                        word_str(e.state)
                    ));
                }
                validate_entry(&p.name, e)?;
            }
            (state, other) => {
                return Err(if other.is_some() {
                    format!(
                        "the plugin {name} carries an entry while {}",
                        word_str(state)
                    )
                } else {
                    format!("the plugin {name} is {} with no entry", word_str(state))
                });
            }
        }
    }
    Ok(())
}

fn word_str(w: Word) -> &'static str {
    match w {
        Word::Building => "building",
        Word::Vetted => "vetted",
        Word::Refused => "refused",
        Word::Revoked => "revoked",
    }
}

fn validate_entry(plugin: &str, e: &Entry) -> Result<(), String> {
    let plugin = super::shown(plugin, true);
    let named = |what: &str, v: &str| {
        format!(
            "the plugin {plugin}'s entry names no {what}: {}",
            super::shown(v, false)
        )
    };
    if !is_repo(&e.repo) {
        return Err(format!(
            "the plugin {plugin}'s entry's repo is not owner and name: {}",
            super::shown(&e.repo, false)
        ));
    }
    if !is_commit(&e.commit) {
        return Err(named("commit", &e.commit));
    }
    if version_parts(&e.version).is_none() {
        return Err(format!(
            "the plugin {plugin}'s entry's version is not <major>.<minor>.<patch>: {}",
            super::shown(&e.version, false)
        ));
    }
    for (what, v) in [
        ("dist hash", &e.dist_sha256),
        ("manifest hash", &e.manifest_sha256),
    ] {
        if !is_sha256(v) {
            return Err(named(what, v));
        }
    }
    let policy = Policy::parse(&e.policy).ok_or_else(|| {
        format!(
            "the plugin {plugin}'s policy is not a world and version: {}",
            super::shown(&e.policy, false)
        )
    })?;
    let adapter = policy.world == WORLD_ADAPTER;
    if adapter != e.routes_sha256.is_some() {
        return Err(format!(
            "the plugin {plugin}'s routes hash {}",
            if adapter {
                "is missing"
            } else {
                "belongs to an adapter only"
            }
        ));
    }
    if let Some(h) = &e.routes_sha256 {
        if !is_sha256(h) {
            return Err(named("routes hash", h));
        }
    }
    if adapter != e.origins.is_some() {
        return Err(format!(
            "the plugin {plugin}'s origins {}",
            if adapter {
                "are missing"
            } else {
                "belong to an adapter only"
            }
        ));
    }
    if let Some(origins) = &e.origins {
        for o in origins {
            if o.id.is_empty() || !is_hex_shape(&o.host) {
                return Err(format!(
                    "the plugin {plugin}'s entry names an origin without an id or a host"
                ));
            }
        }
    }
    // The fields an adapter's entry declares beside its routes and
    // origins. An ordinary plugin's entry carries none of them.
    for (what, had) in [
        ("label", e.label.is_some()),
        ("operations", e.operations.is_some()),
        ("reach", e.reach.is_some()),
        ("docs", e.docs.is_some()),
        ("git root", e.git_root.is_some()),
        ("container hosts", e.container_hosts.is_some()),
        ("kit hash", e.kit_sha256.is_some()),
        ("kit names", e.kit_names.is_some()),
        ("token shapes", e.token_shapes.is_some()),
    ] {
        if had && !adapter {
            return Err(format!(
                "the plugin {plugin}'s entry names {what}, which belongs to an adapter only"
            ));
        }
    }
    if let Some(reach) = &e.reach {
        reach.check().map_err(|why| {
            format!("the plugin {plugin}'s entry is held: its reach is refused, {why}")
        })?;
    }
    if let Some(l) = &e.label {
        if !is_label(l) {
            return Err(named("label", l));
        }
    }
    if let Some(ops) = &e.operations {
        if ops.is_empty() {
            return Err(format!("the plugin {plugin}'s entry names no operation"));
        }
        for (name, hash) in ops {
            if !is_operation(name) || !is_sha256(hash) {
                return Err(format!(
                    "the plugin {plugin}'s entry names operation {} by no name and hash",
                    super::shown(name, false)
                ));
            }
        }
    }
    if let Some(d) = &e.docs {
        if !is_docs(d) {
            return Err(named("docs", d));
        }
    }
    if let Some(g) = &e.git_root {
        if !is_git_root(g) {
            return Err(named("git root", g));
        }
        let host = git_host(g).expect("a git root of a host");
        if !e
            .origins
            .iter()
            .flatten()
            .any(|o| o.host.eq_ignore_ascii_case(host))
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a git root off its origins: {}",
                super::shown(g, false)
            ));
        }
    }
    if let Some(hosts) = &e.container_hosts {
        if hosts.is_empty()
            || hosts.len() > HOSTS_MAX
            || hosts.iter().any(|h| !is_container_host(h))
            || hosts
                .iter()
                .enumerate()
                .any(|(a, h)| hosts[a + 1..].iter().any(|o| o.eq_ignore_ascii_case(h)))
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a container host it cannot hold"
            ));
        }
    }
    if let Some(h) = &e.kit_sha256 {
        if !is_sha256(h) {
            return Err(named("kit hash", h));
        }
    }
    if let Some(names) = &e.kit_names {
        if names.is_empty()
            || names.len() > HOSTS_MAX
            || names.iter().any(|n| !is_kit_name(n))
            || names
                .iter()
                .enumerate()
                .any(|(a, n)| names[a + 1..].contains(n))
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a kit name it cannot hold"
            ));
        }
    }
    if let Some(shapes) = &e.token_shapes {
        if shapes.is_empty()
            || shapes.len() > TOKEN_SHAPES_MAX
            || shapes.iter().any(|s| {
                !is_token_prefix(&s.prefix) || !(TOKEN_LEAST.0..=TOKEN_LEAST.1).contains(&s.least)
            })
        {
            return Err(format!(
                "the plugin {plugin}'s entry names a token shape it cannot hold"
            ));
        }
    }
    for (lib, v) in &e.vendor {
        if lib.is_empty() || v.version.is_empty() || !is_hex_shape(&v.upstream) || !v.matches {
            return Err(format!(
                "the plugin {plugin}'s library {} is not one the audit matched upstream",
                super::shown(lib, false)
            ));
        }
    }
    for (name, w) in &e.wasm {
        if name.is_empty() || !is_sha256(&w.sha256) || !w.rebuilt {
            return Err(format!(
                "the plugin {plugin}'s module {} is not hashed and rebuilt",
                super::shown(name, false)
            ));
        }
    }
    // The external package of a third-party entry (the decision of
    // 2026-12-16): its modules take the same name and hash checks as
    // the rebuilt ones, no module crosses the two maps, and the entry
    // is never blessed: the blessed mark speaks for a rebuild, which an
    // external package cannot show.
    if let Some(x) = &e.external {
        let pinned = x
            .source
            .split_once('@')
            .is_some_and(|(repo, commit)| is_repo(repo) && is_commit(commit));
        if !pinned {
            return Err(format!(
                "the plugin {plugin}'s external source is not a repository at a commit: {}",
                super::shown(&x.source, false)
            ));
        }
        if e.blessed {
            return Err(format!(
                "the plugin {plugin}'s entry is blessed and external at once: a package built outside tehas is never blessed"
            ));
        }
        for (name, w) in &x.wasm {
            if e.wasm.contains_key(name) {
                return Err(format!(
                    "the plugin {plugin}'s module {} is named rebuilt and external at once",
                    super::shown(name, false)
                ));
            }
            if name.is_empty() || !is_sha256(&w.sha256) {
                return Err(format!(
                    "the plugin {plugin}'s external module {} is not hashed",
                    super::shown(name, false)
                ));
            }
        }
    }
    if e.grants.iter().any(|g| g.is_empty()) {
        return Err(format!("the plugin {plugin}'s entry asks an empty grant"));
    }
    if e.tests != "passed" {
        return Err(format!(
            "the plugin {plugin}'s tests did not pass: {}",
            super::shown(&e.tests, false)
        ));
    }
    if time::from_iso(&e.at).is_none() {
        return Err(format!(
            "the plugin {plugin}'s entry has no time it was made at: {}",
            super::shown(&e.at, false)
        ));
    }
    if e.by.is_empty() {
        return Err(format!("the plugin {plugin}'s entry says nobody made it"));
    }
    Ok(())
}

/// One entry of `api/plugins-default`: the vetted entry of one blessed
/// plugin as this release ships it. It is taken through the signed
/// vetted list's own acceptance path, not through the release signature
/// alone (tehas-app/tehas-factory#4792): [`default_candidate`] gives
/// the entry a candidate list and [`take_release_default`] puts its
/// bytes to the port and holds the rules beside it. The serial is the
/// serial of the signed list the entry stands under: it starts at 1 and
/// rises with every change to the file, and the take honours the serial
/// floor with it. The entry's shape has one owner, this module; the
/// gate file draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefaultEntry {
    pub plugin: String,
    /// The serial of the signed list this entry stands under: 1 or up,
    /// rising with every change to the file. The take keeps it at or
    /// over the highest accepted serial, as any other candidate's.
    pub list_serial: Serial,
    /// When the list this entry stands under expires, an ISO 8601
    /// moment, when the file names one. None: the release ships the
    /// entry with no expiry, and the list it rides stands until
    /// [`NO_EXPIRY`], the module's farthest moment.
    #[serde(default)]
    pub expires: Option<String>,
    pub entry: Entry,
}

/// The moment the release's own default list stands until when its file
/// names no expiry: the farthest whole moment of the list's own ISO
/// shape. A release's entry stands while the release does, and a signed
/// list replaces it (tehas-app/tehas-factory#4792).
pub const NO_EXPIRY: &str = "9999-12-31T23:59:59Z";

/// The release's default entries, `api/plugins-default` read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub api: u8,
    pub entries: Vec<DefaultEntry>,
}

/// Read the release's default entries. They are gate material: closed
/// objects, every entry must stand as a list entry would, and no plugin
/// and commit stands twice: the row that would read it never takes the
/// first of two.
pub fn parse_defaults(bytes: &[u8]) -> Result<Defaults, String> {
    let d: Defaults = serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "the default entries do not parse: {}",
            super::shown(&e.to_string(), false)
        )
    })?;
    if d.api != 1 {
        return Err(format!("the default entries' api is {}, not 1", d.api));
    }
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    for d in &d.entries {
        if !is_plugin_name(&d.plugin) {
            return Err(format!(
                "a default entry names no plugin: {}",
                super::shown(&d.plugin, false)
            ));
        }
        if d.list_serial < 1 {
            return Err(format!(
                "the default entry of {} names no list serial",
                super::shown(&d.plugin, true)
            ));
        }
        if let Some(until) = &d.expires {
            if time::from_iso(until).is_none() {
                return Err(format!(
                    "the default entry of {} names no moment its list expires: {}",
                    super::shown(&d.plugin, true),
                    super::shown(until, false)
                ));
            }
        }
        if !seen.insert((d.plugin.as_str(), d.entry.commit.as_str())) {
            return Err(format!(
                "the default entry of {} at its commit is there twice",
                super::shown(&d.plugin, true)
            ));
        }
        validate_entry(&d.plugin, &d.entry)?;
    }
    Ok(d)
}

/// The release's one default adapter: the entry whose policy world is
/// the adapter's and whose commit is the pin's. The pin is the release's
/// [`crate::features::AdapterPin`], read from `api/adapter/component.pin`
/// and parsed there, so pin and entry are kept to one commit. None or two
/// is an error that holds the host. The entry must name its label and its
/// reach; the reach must keep its laws; and where it persists a document
/// the entry must name its operations. The reason is always named.
pub fn default_adapter<'a>(
    defaults: &'a Defaults,
    pin: &crate::features::AdapterPin,
) -> Result<&'a DefaultEntry, String> {
    let found: Vec<&DefaultEntry> = defaults
        .entries
        .iter()
        .filter(|d| policy_is_adapter(&d.entry.policy) && d.entry.commit == pin.commit)
        .collect();
    let of = match found.len() {
        1 => found[0],
        0 => {
            return Err("the default entries name no adapter entry at the pin's commit".to_string())
        }
        n => {
            return Err(format!(
                "the default entries name {n} adapter entries at the pin's commit"
            ))
        }
    };
    let e = &of.entry;
    if !e.label.as_deref().is_some_and(is_label) {
        return Err(format!(
            "the default adapter entry of {} names no label",
            super::shown(&of.plugin, true)
        ));
    }
    let reach = e.reach.as_ref().ok_or_else(|| {
        format!(
            "the default adapter entry of {} names no reach",
            super::shown(&of.plugin, true)
        )
    })?;
    reach.check().map_err(|why| {
        format!(
            "the default adapter entry of {} is held: its reach is refused, {why}",
            super::shown(&of.plugin, true)
        )
    })?;
    if reach.persisted.is_some() && !e.operations.as_ref().is_some_and(|o| !o.is_empty()) {
        return Err(format!(
            "the default adapter entry of {} persists with no operations",
            super::shown(&of.plugin, true)
        ));
    }
    Ok(of)
}

/// The label of the release's default adapter entry, the word people's
/// texts read: the bytes of `api/plugins-default` read through
/// [`parse_defaults`], the one adapter entry among them asked for the
/// label it copied from its manifest, held to [`is_label`]. Each
/// refusal is the reader's own and names its reason: no adapter entry,
/// more than one, and an entry that names no usable label. There is no
/// fallback word: the host's take and the vetting tool refuse an
/// adapter entry with no label, so a release whose entry names none
/// has no name to give people, and says so.
pub fn default_adapter_label(bytes: &[u8]) -> Result<String, String> {
    let read = parse_defaults(bytes)?;
    let found: Vec<&DefaultEntry> = read
        .entries
        .iter()
        .filter(|d| policy_is_adapter(&d.entry.policy))
        .collect();
    let of = match found.len() {
        1 => found[0],
        0 => return Err("the default entries name no adapter entry".to_string()),
        n => return Err(format!("the default entries name {n} adapter entries")),
    };
    of.entry
        .label
        .clone()
        .filter(|l| is_label(l))
        .ok_or_else(|| {
            format!(
                "the default adapter entry of {} names no label",
                super::shown(&of.plugin, true)
            )
        })
}

/// The bytes the release's default entry of `plugin` rides to the port:
/// the list's own shape, its serial the file's own, its expiry the
/// entry's or [`NO_EXPIRY`], its one row the standing entry — the
/// newest entry of the plugin that the entry's own state does not name
/// as revoked (tehas-app/tehas-factory#4792). The bytes stand as a list
/// would: they round-trip through [`parse`], and a candidate the rules
/// would discard is refused here, before the port is asked. Err names
/// why: no entry of the plugin, or an entry that is no list row.
pub fn default_candidate(defaults: &Defaults, plugin: &str) -> Result<Vec<u8>, String> {
    let chosen = standing(defaults, plugin, &|e| e.state == Word::Revoked).ok_or_else(|| {
        format!(
            "the default entries name no standing entry of {}",
            super::shown(plugin, true)
        )
    })?;
    candidate_bytes(chosen)
}

/// The newest entry of `plugin` that `is_revoked` does not name as
/// revoked, by the moment its entry was made at. Shared by the
/// candidate and the take, so the newest not revoked is one rule.
fn standing<'a>(
    defaults: &'a Defaults,
    plugin: &str,
    is_revoked: &dyn Fn(&Entry) -> bool,
) -> Option<&'a DefaultEntry> {
    defaults
        .entries
        .iter()
        .filter(|d| d.plugin == plugin && !is_revoked(&d.entry))
        .max_by(|a, b| a.entry.at.cmp(&b.entry.at))
}

/// The candidate list one default entry rides, as bytes.
fn candidate_bytes(of: &DefaultEntry) -> Result<Vec<u8>, String> {
    let list = VettedList {
        api: 1,
        about: None,
        serial: of.list_serial,
        expires: of.expires.clone().unwrap_or_else(|| NO_EXPIRY.to_string()),
        plugins: vec![Plugin {
            name: of.plugin.clone(),
            about: None,
            repo: None,
            asks: of.entry.grants.clone(),
            model: false,
            needs: Needs {
                tehas: format!(
                    "{}.0",
                    Policy::parse(&of.entry.policy).map_or(0, |p| p.major)
                ),
            },
            state: of.entry.state,
            vetted: Some(of.entry.clone()),
        }],
    };
    let bytes = serde_json::to_vec(&list)
        .map_err(|e| format!("the default entry's list does not write: {e}"))?;
    // The bytes the port sees must stand as a list before it is asked:
    // the same reader, the same rule, ahead of the verifier's own schema
    // answer, so no candidate reaches the accept rule that this module
    // knew could not stand.
    parse(&bytes)?;
    Ok(bytes)
}

/// The case of taking the release's default entry: the release's own
/// defaults as read by [`parse_defaults`], the plugin whose entry the
/// host runs, the bundle bytes beside the list (none today: the release
/// carries its entry in the signed program itself), the allowed
/// identities of `api/plugins-signers`, the accepted record the floor
/// reads, and the moment.
pub struct TakeCase<'a> {
    pub defaults: &'a Defaults,
    pub plugin: &'a str,
    pub bundle: &'a [u8],
    pub allowed: &'a [AllowedIdentity],
    pub accepted: &'a AcceptedRecord,
    pub now: Now,
}

/// What taking the release's default entry leaves: the record as it
/// stands after the accept, and the entry the host runs — the newest
/// entry of the plugin that is not revoked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub record: AcceptedRecord,
    pub entry: Entry,
}

/// Why the release's default entry was not taken, named so the host can
/// say it (4.1: a hold names the cause; the adapter holds the factory,
/// 10.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TakeRefusal {
    /// The file names no entry of the plugin.
    NoEntry,
    /// Every entry of the plugin is revoked, the list's own word or a
    /// revocation the accepted record knows: the newest entry that is
    /// not revoked would run, and none is left.
    AllRevoked,
    /// The port refused the list the entry rides, or the accept rule
    /// discarded it: the why it named.
    Discard(Discard),
}

/// The release's default entry taken through the acceptance path of 4.1
/// (tehas-app/tehas-factory#4792): the entry rides one candidate list
/// built by [`default_candidate`]'s rule — its serial the file's own,
/// its expiry the entry's or [`NO_EXPIRY`] — and the port must answer
/// for its bytes as for any other candidate's: an unsigned list is
/// refused and the accepted state is unchanged. The rules beside the
/// port are the accept rule's own: the serial floor, the equal serial
/// over one list's bytes, the revocation and release merges. The newest
/// entry of the plugin that is not revoked — the list's own word or a
/// revocation the accepted record knows — is the one taken; with none
/// left, [`TakeRefusal::AllRevoked`] names the cause. The candidate's
/// digest is taken over the bytes this call built, the only bytes the
/// verifier sees; it is core's own bytes, not the edge's, so core
/// computes it here.
pub fn take_release_default(
    verifier: &dyn VettedListVerifier,
    case: &TakeCase<'_>,
) -> Result<Taken, TakeRefusal> {
    let revoked =
        |e: &Entry| e.state == Word::Revoked || case.accepted.is_revoked(&e.repo, &e.commit);
    let of = standing(case.defaults, case.plugin, &revoked).ok_or_else(|| {
        let named: Vec<&DefaultEntry> = case
            .defaults
            .entries
            .iter()
            .filter(|d| d.plugin == case.plugin)
            .collect();
        if named.is_empty() {
            TakeRefusal::NoEntry
        } else {
            TakeRefusal::AllRevoked
        }
    })?;
    let bytes = candidate_bytes(of).map_err(|why| TakeRefusal::Discard(Discard::Schema(why)))?;
    let digest = crate::sum::sha256_hex(&bytes);
    let outcome = verifier.verify_candidate(&bytes, case.bundle, case.allowed, case.now);
    let record = accept_candidate(case.accepted, outcome, &digest, case.now)
        .map_err(TakeRefusal::Discard)?;
    Ok(Taken {
        record,
        entry: of.entry.clone(),
    })
}

/// The verifier of the release's own default entry (tehas-app/tehas-factory#4792):
/// until the signed list of the entry itself arrives, the release's own
/// signature over the program is the answer for these bytes, and this
/// is the host's verifier for them. It answers Accepted only for the
/// very bytes this module builds from the very defaults it holds, for
/// the very plugin — a tampered or unsigned list is refused as a
/// signature failure. It reads no key and reaches no network: when the
/// entry is signed, the host puts the verifying adapter of
/// `vetted/verify.rs` in its place, and the take is the same call.
pub struct ReleaseDefaultVerifier<'a> {
    defaults: &'a Defaults,
    plugin: &'a str,
}

impl<'a> ReleaseDefaultVerifier<'a> {
    /// The verifier of the entry of `plugin` in `defaults`, as the
    /// release compiled them in.
    pub fn new(defaults: &'a Defaults, plugin: &'a str) -> ReleaseDefaultVerifier<'a> {
        ReleaseDefaultVerifier { defaults, plugin }
    }
}

impl VettedListVerifier for ReleaseDefaultVerifier<'_> {
    fn verify_candidate(
        &self,
        list: &[u8],
        _bundle: &[u8],
        _allowed: &[AllowedIdentity],
        _now: Now,
    ) -> VerifyOutcome {
        let expected = match default_candidate(self.defaults, self.plugin) {
            Ok(bytes) => bytes,
            Err(why) => return VerifyOutcome::Rejected(VerifyFailure::Schema(why)),
        };
        if list != expected {
            return VerifyOutcome::Rejected(VerifyFailure::Signature);
        }
        match parse(list) {
            Ok(parsed) => {
                let serial = parsed.serial;
                VerifyOutcome::Accepted(Verified::from_release(parsed, serial))
            }
            Err(why) => VerifyOutcome::Rejected(VerifyFailure::Schema(why)),
        }
    }
}

/// One revocation the host has accepted: a repository and commit, with the
/// reason when the list carried one (4.1: revocations merge, never drop).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Revocation {
    pub repo: String,
    pub commit: String,
    pub reason: Option<String>,
}

/// One binding the host has seen (R1): the plugin and repository that
/// named it, the version its tag names, the commit the tag was bound to,
/// the grants it asked, whether this commit is the version's commit for
/// good (R2), and whether the host took it (R4). A taken binding's grants
/// are those it was first taken with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Release {
    pub plugin: String,
    pub repo: String,
    pub version: String,
    pub commit: String,
    pub grants: Vec<String>,
    pub binds: bool,
    pub taken: bool,
}

/// Why an entry is no release the host takes, each named so the status
/// can say it (tehas-app/tehas-factory#4145).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleaseRefusal {
    /// The repository's version was seen at another commit: the tag
    /// moved (R2). `was` is the version's commit, or for a version one
    /// list bound to two commits the lowest other commit seen.
    MovedTag {
        repo: String,
        version: String,
        was: String,
        now: String,
    },
    /// The entry asks grants that the highest release the host took of
    /// the plugin did not ask: the one before it on the same
    /// `<major>.<minor>`, or the highest on its whole line for a
    /// pre-release version: a new grant, or one a patch dropped, needs a
    /// minor bump (R6). `prior` is that highest release.
    GrantNeedsMinor {
        repo: String,
        version: String,
        prior: String,
        grants: Vec<String>,
    },
    /// The entry asks grants that the lowest release the host took above
    /// it on the same `<major>.<minor>` did not ask: the mirror of the
    /// minor bump rule, so no release a host takes gains a grant on the
    /// line until a minor bump (R6). A version carrying a pre-release is
    /// measured against the lowest taken release on its whole line.
    /// `higher` is that lowest taken release above.
    GrantNeedsMinorAbove {
        repo: String,
        version: String,
        higher: String,
        grants: Vec<String>,
    },
    /// The plugin was first seen from another repository: a respelled or
    /// renamed repository is no new history (R3).
    RepoDiffers {
        plugin: String,
        was: String,
        now: String,
    },
    /// The same plugin, repository, version and commit asks grants the
    /// binding was not taken with (R5).
    BindingGrew {
        repo: String,
        version: String,
        commit: String,
        grants: Vec<String>,
    },
}

/// Whether `plugin`'s `entry` is a release the host takes, against every
/// binding the record remembers (tehas-app/tehas-factory#4145). In this
/// order: a moved tag (R2), another repository (R3), a grown binding
/// (R5), a new grant without a minor bump (R6), and the mirror: a grant
/// the lowest taken release above did not ask (R6). A binding the
/// record holds taken is not measured against the line again: a release
/// is measured only when it is first taken (R4), so a taken release
/// stays runnable. A version carrying a pre-release is measured against
/// the highest and the lowest taken releases on its whole major.minor
/// line; a plain version against the highest taken below and the lowest
/// taken above.
/// Pure: the record and the entry in, the answer out. An entry whose
/// version does not read has no place among the releases and is refused,
/// naming every grant it asks.
pub fn release_check(
    record: &AcceptedRecord,
    plugin: &str,
    entry: &Entry,
) -> Result<(), ReleaseRefusal> {
    match release_refusal(&Memory::of(&record.releases), plugin, entry) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

fn same_repo(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// What was seen of one repository's version (R1, R2).
#[derive(Default)]
struct Tag<'a> {
    /// The version's commit for good; none when the first list that saw
    /// the version bound it to two commits.
    binds: Option<&'a str>,
    seen: BTreeSet<&'a str>,
}

impl<'a> Tag<'a> {
    /// The commit a tag at `commit` moved from, if it moved.
    fn moved(&self, commit: &str) -> Option<&'a str> {
        match self.binds {
            Some(c) => (c != commit).then_some(c),
            None => self.seen.iter().find(|c| **c != commit).copied(),
        }
    }
}

/// The release memory indexed for the rules, so one check costs a
/// logarithm of the memory and a row's grants once each.
#[derive(Default)]
struct Memory<'a> {
    /// By repository, folded, and version.
    tags: BTreeMap<(String, &'a str), Tag<'a>>,
    /// Each plugin's repository as first seen (R3).
    homes: BTreeMap<&'a str, &'a str>,
    /// Each taken binding's grants, by plugin, folded repository, version
    /// and commit (R4, R5).
    taken: BTreeMap<(&'a str, String, &'a str, &'a str), BTreeSet<&'a str>>,
    /// Each plugin's taken releases by line (R6).
    lines: BTreeMap<(&'a str, u32, u32), Line<'a>>,
}

/// One line's taken releases: each version to the grants it was taken
/// with, ordered by version.
type Line<'a> = BTreeMap<Version, (&'a str, BTreeSet<&'a str>)>;

impl<'a> Memory<'a> {
    fn of(releases: &'a [Release]) -> Memory<'a> {
        let mut m = Memory::default();
        for r in releases {
            m.homes.entry(&r.plugin).or_insert(&r.repo);
            let tag = m
                .tags
                .entry((r.repo.to_ascii_lowercase(), &r.version))
                .or_default();
            tag.seen.insert(&r.commit);
            if r.binds {
                tag.binds = Some(&r.commit);
            }
            if !r.taken {
                continue;
            }
            m.taken
                .entry((
                    &r.plugin,
                    r.repo.to_ascii_lowercase(),
                    &r.version,
                    &r.commit,
                ))
                .or_insert_with(|| r.grants.iter().map(String::as_str).collect());
            if let Some(v) = version_parts(&r.version) {
                m.lines
                    .entry((&r.plugin, v.major, v.minor))
                    .or_default()
                    .entry(v)
                    .or_insert_with(|| (&r.version, BTreeSet::new()))
                    .1
                    .extend(r.grants.iter().map(String::as_str));
            }
        }
        m
    }
}

fn release_refusal<'a>(
    memory: &Memory<'a>,
    plugin: &'a str,
    entry: &'a Entry,
) -> Option<ReleaseRefusal> {
    let folded = entry.repo.to_ascii_lowercase();
    let tag = memory.tags.get(&(folded.clone(), entry.version.as_str()));
    if let Some(was) = tag.and_then(|t| t.moved(&entry.commit)) {
        return Some(ReleaseRefusal::MovedTag {
            repo: entry.repo.clone(),
            version: entry.version.clone(),
            was: was.to_string(),
            now: entry.commit.clone(),
        });
    }
    if let Some(home) = memory
        .homes
        .get(plugin)
        .filter(|h| !same_repo(h, &entry.repo))
    {
        return Some(ReleaseRefusal::RepoDiffers {
            plugin: plugin.to_string(),
            was: home.to_string(),
            now: entry.repo.clone(),
        });
    }
    let key = (
        plugin,
        folded,
        entry.version.as_str(),
        entry.commit.as_str(),
    );
    if let Some(bound) = memory.taken.get(&key) {
        let more: Vec<String> = entry
            .grants
            .iter()
            .filter(|g| !bound.contains(g.as_str()))
            .cloned()
            .collect();
        if !more.is_empty() {
            return Some(ReleaseRefusal::BindingGrew {
                repo: entry.repo.clone(),
                version: entry.version.clone(),
                commit: entry.commit.clone(),
                grants: more,
            });
        }
    }
    // R4: a binding the memory holds taken was measured when it was
    // first taken, and the line never measures it again, so a taken
    // release stays runnable whatever order the lists came in. R2, R3
    // and R5 above still answer for it, and the freeze never outlives
    // a revocation or a refused row: the row's own state and the
    // revocations decide those at the merge and in `which_entry`.
    if memory.taken.contains_key(&key) {
        return None;
    }
    let Some(v) = version_parts(&entry.version) else {
        return Some(ReleaseRefusal::GrantNeedsMinor {
            repo: entry.repo.clone(),
            version: entry.version.clone(),
            prior: String::new(),
            grants: entry.grants.clone(),
        });
    };
    let line = memory.lines.get(&(plugin, v.major, v.minor))?;
    // A pre-release sorts below its release, so a release taken above it
    // sits on the same side of the line: the measure for it is the
    // highest taken release on the whole line, so a new commit cannot
    // arrive as a pre-release of a taken patch and widen grants through
    // the gap below that patch. A plain version keeps the highest taken
    // release below it.
    let highest = if v.pre.is_some() {
        line.last_key_value()
    } else {
        line.range(..&v).next_back()
    };
    if let Some((_, (prior, asked))) = highest {
        let more: Vec<String> = entry
            .grants
            .iter()
            .filter(|g| !asked.contains(g.as_str()))
            .cloned()
            .collect();
        if !more.is_empty() {
            return Some(ReleaseRefusal::GrantNeedsMinor {
                repo: entry.repo.clone(),
                version: entry.version.clone(),
                prior: prior.to_string(),
                grants: more,
            });
        }
    }
    // R6's mirror: an entry being taken may not ask a grant that the
    // lowest taken release above it on the same line did not ask, so no
    // release gains a grant on the line until a minor bump. A
    // pre-release keeps the whole-line treatment on this side too: the
    // lowest taken release on the whole line. Refused and only seen rows
    // are not in the line at all, and with no taken release above on the
    // line there is no mirror limit.
    let lowest = if v.pre.is_some() {
        line.first_key_value()
    } else {
        line.range(&v..).next()
    };
    if let Some((_, (higher, asked))) = lowest {
        let more: Vec<String> = entry
            .grants
            .iter()
            .filter(|g| !asked.contains(g.as_str()))
            .cloned()
            .collect();
        if !more.is_empty() {
            return Some(ReleaseRefusal::GrantNeedsMinorAbove {
                repo: entry.repo.clone(),
                version: entry.version.clone(),
                higher: higher.to_string(),
                grants: more,
            });
        }
    }
    None
}

/// The releases `kept` becomes when `list` is merged, `revoked` answering
/// for the revocations after the merge. Every entry of the list is seen
/// (R1); each is judged against `kept` alone, but for the versions the
/// list is the first to see, which bind the one commit the list names or,
/// if it names two, neither (R2). Each plugin has one row in a list, so
/// no row's answer depends on another's but by R2, and the order of the
/// rows changes nothing (R7). A binding seen before joins nothing; one
/// taken now for the first time is marked taken with its grants, and it
/// is measured only in that first list: a binding the kept memory holds
/// taken is not measured again, so a taken release stays runnable (R4).
/// The order in which whole lists are taken does now matter: each row
/// is measured against the releases taken before it, not against a
/// later list.
fn merged_releases(
    kept: &[Release],
    list: &VettedList,
    revoked: &dyn Fn(&str, &str) -> bool,
) -> Vec<Release> {
    let memory = Memory::of(kept);
    let rows: Vec<(&str, &Entry)> = list
        .plugins
        .iter()
        .filter_map(|p| p.vetted.as_ref().map(|e| (p.name.as_str(), e)))
        .collect();
    let mut fresh: BTreeMap<(String, &str), BTreeSet<&str>> = BTreeMap::new();
    for (_, e) in &rows {
        let key = (e.repo.to_ascii_lowercase(), e.version.as_str());
        if !memory.tags.contains_key(&key) {
            fresh.entry(key).or_default().insert(&e.commit);
        }
    }
    let mut judged: Vec<(&str, &Entry, String, bool, bool)> = rows
        .iter()
        .map(|&(plugin, e)| {
            let folded = e.repo.to_ascii_lowercase();
            // R4: only an entry being taken for the first time is
            // measured. A binding the kept memory holds taken runs on
            // its first answer; the state and revocation guards below
            // still decide the row, so the freeze never outlives a
            // revocation or a refused row.
            let already_taken = memory.taken.contains_key(&(
                plugin,
                folded.clone(),
                e.version.as_str(),
                e.commit.as_str(),
            ));
            let (passes, binds) = match fresh.get(&(folded.clone(), e.version.as_str())) {
                Some(commits) if commits.len() > 1 => (false, false),
                Some(_) => (
                    already_taken || release_refusal(&memory, plugin, e).is_none(),
                    true,
                ),
                None => (
                    already_taken || release_refusal(&memory, plugin, e).is_none(),
                    memory
                        .tags
                        .get(&(folded.clone(), e.version.as_str()))
                        .is_some_and(|t| t.binds == Some(e.commit.as_str())),
                ),
            };
            let taken = passes && e.state == Word::Vetted && !revoked(&e.repo, &e.commit);
            (plugin, e, folded, binds, taken)
        })
        .collect();
    judged.sort_by_cached_key(|(plugin, e, folded, _, _)| {
        (
            folded.clone(),
            version_parts(&e.version),
            e.commit.clone(),
            plugin.to_string(),
        )
    });
    let mut releases = kept.to_vec();
    let mut index: BTreeMap<(String, String, String, String), usize> = BTreeMap::new();
    for (i, r) in kept.iter().enumerate() {
        index
            .entry((
                r.plugin.clone(),
                r.repo.to_ascii_lowercase(),
                r.version.clone(),
                r.commit.clone(),
            ))
            .or_insert(i);
    }
    for (plugin, e, folded, binds, taken) in judged {
        let key = (
            plugin.to_string(),
            folded,
            e.version.clone(),
            e.commit.clone(),
        );
        match index.get(&key) {
            Some(&i) => {
                if taken && !releases[i].taken {
                    releases[i].taken = true;
                    releases[i].grants = e.grants.clone();
                }
            }
            None => {
                index.insert(key, releases.len());
                releases.push(Release {
                    plugin: plugin.to_string(),
                    repo: e.repo.clone(),
                    version: e.version.clone(),
                    commit: e.commit.clone(),
                    grants: e.grants.clone(),
                    binds,
                    taken,
                });
            }
        }
    }
    releases
}

/// What runs of one plugin, as the accepted record keeps it: the active
/// commit with its hashes and the serial it was approved under. The
/// approved bytes stay on disk beside it, so an offline restart needs no
/// fetch (4.1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Active {
    pub plugin: String,
    pub repo: String,
    pub commit: String,
    pub dist_sha256: String,
    pub routes_sha256: Option<String>,
    /// The serial of the list the approval was recorded under.
    pub approval_serial: Serial,
}

/// The accepted state: one record, written in one transaction (4.1).
/// Only the accept rule of [`accept_candidate`] merges a verified list
/// into the record, through `merged`. The two public constructors start
/// a record with no list accepted, the rebuilt one keeping the
/// revocations and releases its caller passes. A stored record is read back only
/// inside this module, and its reader refuses an unknown or a missing
/// key. The fields are private, read through the accessors here by this
/// module's rules alone. None of these compile, written from another
/// crate:
///
/// Each forbidden line below sits in a snippet that is otherwise the
/// same as the plain snippet that follows it, so a failure there is the
/// forbidden line and nothing else.
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::{parse, AcceptedRecord, Now};
/// const LIST: &[u8] =
///     br#"{"api":1,"about":null,"serial":1,"expires":"2030-01-01T00:00:00Z","plugins":[]}"#;
/// let list = parse(LIST).expect("the fixture parses");
/// AcceptedRecord::initial().merged(&list, "d", Now(0));
/// ```
///
/// ```
/// use tehas_core::plugin::vetted::{parse, AcceptedRecord, Now};
/// const LIST: &[u8] =
///     br#"{"api":1,"about":null,"serial":1,"expires":"2030-01-01T00:00:00Z","plugins":[]}"#;
/// let list = parse(LIST).expect("the fixture parses");
/// let record = AcceptedRecord::initial();
/// assert_eq!(list.serial, 1);
/// assert_eq!(record.age(Now(0)), 0);
/// ```
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let mut record = AcceptedRecord::initial();
/// record.serial = 9;
/// ```
///
/// ```
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let record = AcceptedRecord::initial();
/// assert!(!record.is_revoked("tehas-app/tehas-plugin-review", "d"));
/// ```
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let record = AcceptedRecord {
///     digest: "d".repeat(64),
///     serial: 9,
///     expires: 0,
///     last_fetch: 0,
///     revocations: Vec::new(),
///     releases: Vec::new(),
///     actives: Vec::new(),
/// };
/// ```
///
/// ```
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let record = AcceptedRecord::initial();
/// assert!(record.to_json().is_ok());
/// ```
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let mut record = AcceptedRecord::initial();
/// record.releases.clear();
/// ```
///
/// ```
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let mut record = AcceptedRecord::initial();
/// record = record.clone();
/// ```
///
/// A stored record is read inside this module alone: neither the reader
/// nor serde builds one from another crate.
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let text = AcceptedRecord::initial().to_json().expect("the record writes");
/// let record = AcceptedRecord::from_json(&text);
/// ```
///
/// ```compile_fail
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let text = AcceptedRecord::initial().to_json().expect("the record writes");
/// let record = serde_json::from_str::<AcceptedRecord>(&text);
/// ```
///
/// ```
/// use tehas_core::plugin::vetted::AcceptedRecord;
/// let text = AcceptedRecord::initial().to_json().expect("the record writes");
/// assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AcceptedRecord {
    /// The digest of the accepted list's bytes, as the edge computed it.
    digest: String,
    serial: Serial,
    /// The accepted list's expiry, seconds since the epoch.
    expires: i64,
    /// When the host last fetched and verified a list, seconds since the
    /// epoch. Zero when the record was rebuilt and none has been verified
    /// since: a rebuilt record is stale by age, as 4.1 asks.
    last_fetch: i64,
    /// Every revocation the host has ever accepted, by repository and
    /// commit, merged from every list it has ever accepted.
    revocations: Vec<Revocation>,
    /// Every release the host has seen vetted, by plugin, repository,
    /// version and commit, taken or refused, merged from every list it has
    /// ever accepted and never dropped, as revocations are not: the memory
    /// the moved tag and the minor bump rules read
    /// (tehas-app/tehas-factory#4145).
    releases: Vec<Release>,
    /// Each plugin the host runs: its active commit, hashes and the
    /// serial it was approved under.
    actives: Vec<Active>,
}

impl AcceptedRecord {
    /// The record a host rebuilds when its own is missing or corrupt
    /// (4.1): from the release's defaults, with no revocations of its
    /// own, until a list is fetched and verified. Nothing of a lost record
    /// is invented, but what the caller still holds is kept: a commit
    /// known as revoked only by the lost record could run again, and a
    /// version known only by the lost record could come back at another
    /// commit, so the rebuild keeps the revocations and the releases the
    /// caller passes. No store keeps a record yet: the edge that will
    /// keep one is to pass what it can still read of it. The serial starts
    /// at none: no new commit is auto-approved before a first verified
    /// list.
    pub fn rebuilt(revocations: Vec<Revocation>, releases: Vec<Release>) -> AcceptedRecord {
        AcceptedRecord {
            digest: String::new(),
            serial: 0,
            expires: 0,
            last_fetch: 0,
            revocations,
            releases,
            actives: Vec::new(),
        }
    }

    /// A record with no list accepted: the state before the host's first
    /// fetch, running only the release's defaults.
    pub fn initial() -> AcceptedRecord {
        AcceptedRecord::rebuilt(Vec::new(), Vec::new())
    }

    /// The record a candidate becomes: the list's digest, serial, expiry
    /// and fetch moment replace the old ones, the revocations merge (the
    /// host merges the revocations of every list it accepts, never drops
    /// one), the releases merge the same way (`merged_releases`), and what
    /// runs is untouched: an accept never moves a running plugin by itself.
    /// Private to the accept rule: `accept_candidate` is its only caller,
    /// so the merge is how a list is accepted and nothing else is.
    fn merged(&self, list: &VettedList, digest: &str, now: Now) -> AcceptedRecord {
        // Revocations fold the repository's case (R9), and join in one
        // order whatever the order of the rows (R7).
        let mut revocations = self.revocations.clone();
        let mut known: BTreeSet<(String, &str)> = self
            .revocations
            .iter()
            .map(|r| (r.repo.to_ascii_lowercase(), r.commit.as_str()))
            .collect();
        let mut fresh: Vec<&Entry> = list
            .plugins
            .iter()
            .filter(|p| p.state == Word::Revoked)
            .filter_map(|p| p.vetted.as_ref())
            .collect();
        fresh.sort_by_cached_key(|e| {
            (
                e.repo.to_ascii_lowercase(),
                e.commit.clone(),
                e.repo.clone(),
                e.refusal.clone(),
            )
        });
        for e in fresh {
            if known.insert((e.repo.to_ascii_lowercase(), &e.commit)) {
                revocations.push(Revocation {
                    repo: e.repo.clone(),
                    commit: e.commit.clone(),
                    reason: e.refusal.clone(),
                });
            }
        }
        let releases = merged_releases(&self.releases, list, &|repo, commit| {
            known.contains(&(repo.to_ascii_lowercase(), commit))
        });
        AcceptedRecord {
            digest: digest.to_string(),
            serial: list.serial,
            expires: time::from_iso(&list.expires).unwrap_or(0),
            last_fetch: now.0,
            revocations,
            releases,
            actives: self.actives.clone(),
        }
    }

    /// Whether the host knows this commit of this repository as revoked,
    /// the repository ASCII case folded as the release memory reads it
    /// (R9). Only a validly signed list ever put it here (4.1).
    pub fn is_revoked(&self, repo: &str, commit: &str) -> bool {
        self.revocations()
            .iter()
            .any(|r| same_repo(&r.repo, repo) && r.commit == commit)
    }

    /// Whether new commits may be auto-approved: an expired list turns
    /// that off and nothing else (4.1).
    pub fn auto_approvable(&self, now: Now) -> bool {
        now.0 < self.expires()
    }

    /// The list's age, from the host's last successful fetch and
    /// verification, never from the signing time.
    pub fn age(&self, now: Now) -> i64 {
        now.0.saturating_sub(self.last_fetch())
    }

    /// Some(age) when the list is stale: 4 hours without a refresh warns
    /// and holds nothing (4.1).
    pub fn stale(&self, now: Now) -> Option<i64> {
        let age = self.age(now);
        (age > STALE_AFTER).then_some(age)
    }

    /// What the record runs of one plugin, for an offline restart: the
    /// active commit with the hashes, read back with no list in reach.
    pub fn active(&self, plugin: &str) -> Option<&Active> {
        self.actives().iter().find(|a| a.plugin == plugin)
    }

    /// The digest of the accepted list's bytes, as the edge computed it.
    fn digest(&self) -> &str {
        &self.digest
    }

    /// The serial of the accepted list.
    fn serial(&self) -> Serial {
        self.serial
    }

    /// The accepted list's expiry, seconds since the epoch.
    fn expires(&self) -> i64 {
        self.expires
    }

    /// When the host last fetched and verified a list, seconds since the
    /// epoch. Zero when the record was rebuilt and none has been
    /// verified since.
    fn last_fetch(&self) -> i64 {
        self.last_fetch
    }

    /// Every revocation the host has ever accepted, by repository and
    /// commit.
    fn revocations(&self) -> &[Revocation] {
        &self.revocations
    }

    /// Each plugin the host runs: its active commit, hashes and the
    /// serial it was approved under.
    fn actives(&self) -> &[Active] {
        &self.actives
    }

    /// The record's own JSON, the one text a store will keep for the
    /// transaction and the checksum. The text is read back before it is
    /// handed over: a text the reader would refuse is never written.
    pub fn to_json(&self) -> Result<String, String> {
        let text =
            serde_json::to_string(self).map_err(|e| format!("the record does not write: {e}"))?;
        match AcceptedRecord::from_json(&text) {
            Ok(back) if back == *self => Ok(text),
            Ok(_) => Err("the record does not read back as written".to_string()),
            Err(e) => Err(format!("the record does not read back: {e}")),
        }
    }

    /// The record back from its JSON, Err when it is corrupt: an unknown
    /// or a missing key is corrupt as much as a malformed one, and the
    /// caller then rebuilds from the defaults (4.1). Private to this
    /// module: the text is read through the private wire type below, so
    /// no other crate builds a record from text.
    fn from_json(text: &str) -> Result<AcceptedRecord, String> {
        serde_json::from_str::<RecordWire>(text)
            .map(RecordWire::into_record)
            .map_err(|e| format!("the record is corrupt: {e}"))
    }
}

/// The stored record as its text holds it, read by
/// [`AcceptedRecord::from_json`] alone. The record and its rows derive no
/// Deserialize of their own: this type and its three row types are private
/// to the module, so serde builds a record nowhere else. The keys are
/// those the record writes, every one required: an unknown key is
/// refused, and so is a missing one, the optional ones included. The
/// writer writes each optional key, as null when it holds none, so a
/// record the host wrote always has them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordWire {
    digest: String,
    serial: Serial,
    expires: i64,
    last_fetch: i64,
    revocations: Vec<RevocationWire>,
    releases: Vec<ReleaseWire>,
    actives: Vec<ActiveWire>,
}

/// One revocations row of the stored record.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevocationWire {
    repo: String,
    commit: String,
    #[serde(deserialize_with = "Option::deserialize")]
    reason: Option<String>,
}

/// One releases row of the stored record.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReleaseWire {
    plugin: String,
    repo: String,
    version: String,
    commit: String,
    grants: Vec<String>,
    binds: bool,
    taken: bool,
}

/// One actives row of the stored record.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActiveWire {
    plugin: String,
    repo: String,
    commit: String,
    dist_sha256: String,
    #[serde(deserialize_with = "Option::deserialize")]
    routes_sha256: Option<String>,
    approval_serial: Serial,
}

impl RecordWire {
    fn into_record(self) -> AcceptedRecord {
        AcceptedRecord {
            digest: self.digest,
            serial: self.serial,
            expires: self.expires,
            last_fetch: self.last_fetch,
            revocations: self
                .revocations
                .into_iter()
                .map(|r| Revocation {
                    repo: r.repo,
                    commit: r.commit,
                    reason: r.reason,
                })
                .collect(),
            releases: self
                .releases
                .into_iter()
                .map(|r| Release {
                    plugin: r.plugin,
                    repo: r.repo,
                    version: r.version,
                    commit: r.commit,
                    grants: r.grants,
                    binds: r.binds,
                    taken: r.taken,
                })
                .collect(),
            actives: self
                .actives
                .into_iter()
                .map(|a| Active {
                    plugin: a.plugin,
                    repo: a.repo,
                    commit: a.commit,
                    dist_sha256: a.dist_sha256,
                    routes_sha256: a.routes_sha256,
                    approval_serial: a.approval_serial,
                })
                .collect(),
        }
    }
}

/// The pin the admin set for one plugin (`TEHAS_ADAPTER`, 10.1): the
/// repository and commit it runs, and the `dist/` hash the checkout
/// answers (part 4: the pin is approved when repo, commit and `dist/`
/// hash equal a vetted entry).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub repo: String,
    pub commit: String,
    pub dist_sha256: String,
}

/// Where the entry that runs came from (4.1's order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntrySource {
    AdminPin,
    ReleaseDefault,
    List,
}

/// The entry that runs, and its hashes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub commit: String,
    pub dist_sha256: String,
    pub routes_sha256: Option<String>,
    pub source: EntrySource,
    /// How the running entry's modules came to be: a surface shows
    /// "external" beside a plugin whose provenance is `External`.
    pub provenance: Provenance,
}

/// Why the plugin holds, named (4.1: a hold names the cause; the adapter
/// holds the factory, 10.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoldReason {
    /// No entry is left to run.
    NoEntry,
    /// Every entry the host has for the plugin is revoked.
    AllRevoked,
    /// The newest fitting entry asks grants beyond what the factory gave:
    /// growth waits for the admin (part 4).
    GrantsBeyond(Vec<String>),
    /// The newest entry's world is one the host does not support.
    UnsupportedWorld(String),
    /// No entry is left to run because the newest one that is not revoked
    /// is no release the host takes: its tag moved, its plugin's
    /// repository differs, its binding grew, or it asks a grant the
    /// taken releases below or above it on its line did not ask.
    Release(ReleaseRefusal),
}

/// An immutable repository id, as industry's vouched set names them:
/// the token a code host issues for a repository and never reissues. A
/// renamed or recreated repository keeps its id, which is why the set
/// names ids and no owner and name.
fn is_repository_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// One owner, one slash and one name, as a code host names a repository:
/// each part non empty, of ASCII letters, digits, `-`, `_` and `.` only,
/// and neither part `.` nor `..`.
fn is_owner_and_name(s: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    match s.split_once('/') {
        Some((owner, name)) => part(owner) && part(name),
        None => false,
    }
}

/// The code host's answer for one repository: the repository asked for,
/// owner and name as the caller asked it, which is also the code host's
/// own name for it, and the numeric repository id the code host answered
/// for it as `id`. [`RepositoryAnswer::from_code_host`] is the only way
/// to build one, and it ties the id to the repository asked and to the
/// code host's own name for it. The type does not prove where the text
/// came from: the gate call site carries the duty that the answer it
/// passes is its own read of the code host, for the repository the
/// vetted entry names. A field by field build does not compile:
///
/// ```compile_fail,E0451
/// use tehas_core::plugin::vetted::RepositoryAnswer;
///
/// let hand_built = RepositoryAnswer {
///     asked: "tehas-app/tehas-plugin-review".to_string(),
///     id: "1468331042".to_string(),
/// };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryAnswer {
    asked: String,
    id: String,
}

/// The code host's answer read only to refuse a key named twice in any
/// of its objects, at any depth, where serde_json keeps the last.
struct UniqueKeys;

impl<'de> Deserialize<'de> for UniqueKeys {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<UniqueKeys, D::Error> {
        d.deserialize_any(UniqueKeys)
    }
}

impl<'de> serde::de::Visitor<'de> for UniqueKeys {
    type Value = UniqueKeys;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_i64<E>(self, _: i64) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_u64<E>(self, _: u64) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_f64<E>(self, _: f64) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_str<E>(self, _: &str) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_unit<E>(self) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<UniqueKeys, A::Error> {
        while seq.next_element::<UniqueKeys>()?.is_some() {}
        Ok(UniqueKeys)
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<UniqueKeys, A::Error> {
        let mut seen = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if seen.contains(&key) {
                return Err(serde::de::Error::custom(format!("duplicate field `{key}`")));
            }
            map.next_value::<UniqueKeys>()?;
            seen.insert(key);
        }
        Ok(UniqueKeys)
    }
}

impl RepositoryAnswer {
    /// Reads the code host's answer to its repository read, a JSON
    /// object, for the repository `asked`, and takes its `id`, the
    /// numeric repository id: a JSON integer, not a string, not a float
    /// and not negative, rendered in decimal as the blessed list holds
    /// it. `asked` must be one owner, one slash and one name; the answer
    /// must be an object in which no object, at any depth, names a key
    /// twice, and whose `full_name`, the code host's own name for the
    /// repository, is `asked` byte for byte. An answer for another name
    /// is refused, naming both spellings: that is another repository, a
    /// renamed one the code host followed to its new name, or the same
    /// name in another case, and an entry names its repository as the
    /// code host answers it. An `id` that is no number, or a number that
    /// is no numeric repository id, is refused, the reason naming the
    /// field. A key named twice is refused, naming the key. An answer
    /// may carry a `node_id` or not: it is not read for the id. No other
    /// field of the answer gives the id.
    pub fn from_code_host(asked: &str, answer: &str) -> Result<RepositoryAnswer, String> {
        if !is_owner_and_name(asked) {
            return Err(format!(
                "the repository asked is not one owner and one name: {asked}"
            ));
        }
        let value: serde_json::Value = serde_json::from_str(answer)
            .map_err(|e| format!("the code host's answer does not parse: {e}"))?;
        let Some(fields) = value.as_object() else {
            return Err("the code host's answer is not an object".to_string());
        };
        // It parsed within the limits above, so only a key named twice fails here.
        serde_json::from_str::<UniqueKeys>(answer)
            .map_err(|e| format!("the code host's answer names a field twice: {e}"))?;
        let Some(id) = fields.get("id") else {
            return Err("the code host's answer has no id".to_string());
        };
        let Some(number) = id.as_u64() else {
            return Err(format!(
                "the code host's answer's id is no numeric repository id: {id}"
            ));
        };
        let id = number.to_string();
        if !is_numeric_repository_id(&id) {
            return Err(format!(
                "the code host's answer's id is no numeric repository id: {id}"
            ));
        }
        let Some(full_name) = fields.get("full_name") else {
            return Err("the code host's answer has no full_name".to_string());
        };
        match full_name.as_str() {
            Some(name) if name == asked => Ok(RepositoryAnswer {
                asked: asked.to_string(),
                id,
            }),
            Some(name) => Err(format!(
                "the code host's answer names the repository {name:?}, the entry {asked:?}: \
                 an entry names its repository as the code host answers it"
            )),
            None => Err(format!(
                "the code host's answer's full_name is no name: {full_name}"
            )),
        }
    }

    /// The repository the answer was asked for: owner and name as the
    /// caller asked it, which the code host's `full_name` confirmed byte
    /// for byte. Read-only, like the fields it reads.
    pub fn asked(&self) -> &str {
        &self.asked
    }

    /// The numeric repository id the code host answered for
    /// [`RepositoryAnswer::asked`], rendered in decimal as
    /// `api/plugins-blessed` holds it. Read-only: the pair the
    /// constructor tied stays the pair its caller reads.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// The numeric repository id, as `api/plugins-signers` and
/// `api/plugins-blessed` name a repository: 1 to 20 ASCII digits with no
/// leading zero, the id the code host answers for the repository and the
/// signing certificate carries.
fn is_numeric_repository_id(s: &str) -> bool {
    (1..=20).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

/// The most bytes of industry's vouched set answer read.
const VOUCHED_MAX: usize = 1 << 20;

/// One annex's entry of the vouched set (std4 §11, the agreed format of
/// tehas-app/tehas-industry#2527 as amended): the annex, the release tag
/// industry pinned, the sha256 of the release public key it verified the
/// package with (over the 42 decoded key bytes), and one record per
/// plugin root of the package. A field it does not know, a field given
/// twice or a field missing refuses the answer whole: the entry carries
/// no release of its own, which is always the tag's ([`release_of`]).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Vouched {
    annex: String,
    tag: String,
    key_sha256: String,
    plugins: Vec<VouchedPlugin>,
}

/// One plugin record of a vouched entry: the root's name, the
/// repository's immutable id, the commit and the package digest of the
/// whole root, prototype excluded.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct VouchedPlugin {
    name: String,
    repo_id: String,
    commit: String,
    package_sha256: String,
}

/// The answer's top, a map of annex name to entry kept in the order the
/// bytes give it, so a name given twice is seen and refused instead of
/// one entry quietly hiding the other.
struct Pairs(Vec<(String, Vouched)>);

impl<'de> Deserialize<'de> for Pairs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Pairs, D::Error> {
        struct Seen;
        impl<'de> serde::de::Visitor<'de> for Seen {
            type Value = Pairs;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map of annex name to its vouched entry")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Pairs, A::Error> {
                let mut pairs = Vec::new();
                while let Some(pair) = map.next_entry::<String, Vouched>()? {
                    pairs.push(pair);
                }
                Ok(Pairs(pairs))
            }
        }
        d.deserialize_map(Seen)
    }
}

/// Lowercase hexadecimal of exactly `len` digits.
fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The release an annex release tag stands for, `<major>.<minor>`, or
/// None for a tag of any other shape: the tag is `vX.Y.Z` with an
/// optional `-alpha.N`, `-beta.N` or `-rc.N`, every number written with
/// no leading zero. The same rule as industry's (decision 527,
/// tehas-app/tehas-industry#2549), so the two read one release from one
/// tag.
fn release_of(tag: &str) -> Option<String> {
    let number = |n: &str| {
        !n.is_empty()
            && n.len() <= 9
            && n.bytes().all(|b| b.is_ascii_digit())
            && (n == "0" || !n.starts_with('0'))
    };
    let rest = tag.strip_prefix('v')?;
    let (version, pre) = match rest.split_once('-') {
        Some((v, p)) => (v, Some(p)),
        None => (rest, None),
    };
    if let Some(pre) = pre {
        let (word, n) = pre.split_once('.')?;
        if !matches!(word, "alpha" | "beta" | "rc") || !number(n) {
            return None;
        }
    }
    let parts: Vec<&str> = version.split('.').collect();
    (parts.len() == 3 && parts.iter().all(|p| number(p)))
        .then(|| format!("{}.{}", parts[0], parts[1]))
}

/// Industry's vouched set read whole, or the first fault named (std4
/// §11). Every entry is held to the format: its key an annex name by the
/// grammar and equal to its `annex`, its tag a release tag
/// ([`release_of`]), whose major and minor is the release the plugins'
/// manifests claim,
/// its key digest a
/// sha256, and each plugin record a plugin name given once, an immutable
/// repository id, a commit of 40 lowercase hex digits and a package
/// digest. One entry is one package built from one repository at one
/// commit, so records that name two repositories or two commits refuse
/// the answer too. An entry with no records is an annex package without
/// plugins and vouches for nothing.
fn vouched_set(answer: &[u8]) -> Result<BTreeMap<String, Vouched>, String> {
    if answer.len() > VOUCHED_MAX {
        return Err(format!("the vouched set is over {VOUCHED_MAX} bytes"));
    }
    let Pairs(pairs) = serde_json::from_slice(answer).map_err(|e| {
        format!(
            "the vouched set does not read: {}",
            super::shown(&e.to_string(), false)
        )
    })?;
    let mut set = BTreeMap::new();
    for (key, entry) in pairs {
        let named = super::manifest::is_annex_name(&key);
        let at = |why: String| {
            format!(
                "the vouched set's entry {}: {why}",
                super::shown(&key, named)
            )
        };
        if !named {
            return Err(at("not an annex name".to_string()));
        }
        if super::manifest::PARTS.contains(&key.as_str()) {
            return Err(at("a fixed part, not an annex".to_string()));
        }
        if entry.annex != key {
            return Err(at(format!(
                "names the annex {}",
                super::shown(&entry.annex, super::manifest::is_annex_name(&entry.annex))
            )));
        }
        if release_of(&entry.tag).is_none() {
            return Err(at(format!(
                "the tag {} is no release tag: vX.Y.Z, with an optional -alpha.N, \
                 -beta.N or -rc.N",
                super::shown(&entry.tag, false)
            )));
        }
        if !is_hex(&entry.key_sha256, 64) {
            return Err(at("key_sha256 is not a sha256".to_string()));
        }
        let mut names = BTreeSet::new();
        for p in &entry.plugins {
            if !super::is_name(&p.name) || !names.insert(p.name.as_str()) {
                return Err(at(format!(
                    "the plugin {} is no name or is there twice",
                    super::shown(&p.name, super::is_name(&p.name))
                )));
            }
            if !is_repository_id(&p.repo_id) {
                return Err(at(format!(
                    "the plugin {}'s repo_id is no repository id",
                    super::shown(&p.name, true)
                )));
            }
            if !is_hex(&p.commit, 40) {
                return Err(at(format!(
                    "the plugin {}'s commit is not 40 hex digits",
                    super::shown(&p.name, true)
                )));
            }
            if !is_hex(&p.package_sha256, 64) {
                return Err(at(format!(
                    "the plugin {}'s package_sha256 is not a sha256",
                    super::shown(&p.name, true)
                )));
            }
        }
        if let Some(first) = entry.plugins.first() {
            if entry
                .plugins
                .iter()
                .any(|p| p.repo_id != first.repo_id || p.commit != first.commit)
            {
                return Err(at(
                    "its plugins name two repositories or two commits, and one package is \
                     built from one"
                        .to_string(),
                ));
            }
        }
        if set.insert(key.clone(), entry).is_some() {
            return Err(at("given twice".to_string()));
        }
    }
    Ok(set)
}

/// The one answer to "is this plugin blessed" (part 4: the host takes a
/// vetted entry's blessed mark only for a repository the release names
/// in `api/plugins-blessed`, by its numeric repository id; 2.2: an embedded annex
/// plugin is blessed with its annex). Two feeders fill it, each into its
/// own part, so neither widens what the other answers. The reader of
/// `api/plugins-blessed` fills the numeric ids, which [`Blessing::names`]
/// answers. Industry's vouched set fills the vouched annex releases
/// ([`Blessing::with_vouched`]), which only the embedded standing reads
/// (`embedded`): a vouched repository id is never a named one, so a
/// plugin that did not come in a delivered annex package gets nothing of
/// a vouch. An absent file blesses nobody and an absent set vouches for
/// nothing: `none` is what a host with neither holds, and no mark of the
/// list and no claim of a manifest is ever enough by itself. The seam
/// asks it only for the id of a [`RepositoryAnswer`], the code host's
/// answer for the repository every entry of the plugin names, so a
/// listed id under another repository's name blesses nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blessing {
    ids: BTreeSet<String>,
    /// The vouched set, by annex name, as industry last answered it.
    vouched: BTreeMap<String, Vouched>,
}

impl Blessing {
    /// Nobody blessed: the answer of a host whose `api/plugins-blessed`
    /// is absent. An absent file blesses nobody; an empty file says the
    /// same and parses.
    pub fn none() -> Blessing {
        Blessing {
            ids: BTreeSet::new(),
            vouched: BTreeMap::new(),
        }
    }

    /// The reader of `api/plugins-blessed`: one numeric repository id
    /// per line, `#` comments and blank lines allowed. A line is trimmed
    /// of ASCII whitespace and must then be an id whole: any other
    /// whitespace is content, and content that is no id refuses the file
    /// whole, naming the line. A repeated id is kept as one, so the list
    /// is append friendly. A byte order mark at the start of the text
    /// refuses the file, the refusal naming it. A host reads a file it
    /// cannot read whole as no file at all, blessing nobody. The bytes
    /// come from the edge; nothing here opens a file.
    pub fn from_list(text: &str) -> Result<Blessing, String> {
        if text.starts_with('\u{feff}') {
            return Err("the blessed list begins with a byte order mark".to_string());
        }
        let mut ids = BTreeSet::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_matches(|c: char| c.is_ascii_whitespace());
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if !is_numeric_repository_id(line) {
                return Err(format!(
                    "the blessed list's line {} is no numeric repository id: {}",
                    n + 1,
                    super::shown(line, false)
                ));
            }
            ids.insert(line.to_string());
        }
        Ok(Blessing {
            ids,
            vouched: BTreeMap::new(),
        })
    }

    /// The second feeder: the same named ids with industry's vouched set
    /// `answer` in place of the one held before (2.2, std4 §11). The
    /// answer is the one industry serves this host, read only from
    /// industry over the channel the host takes industry's files on,
    /// never from an annex and never from a manifest. It replaces the
    /// held set whole, so an annex industry no longer names, turned off
    /// or removed, and an annex whose tag or key changed, loses its vouch
    /// with this call. The answer fails closed: any fault refuses it
    /// whole, named, and the caller keeps a source that vouches for
    /// nothing rather than part of an answer.
    pub fn with_vouched(&self, answer: &[u8]) -> Result<Blessing, String> {
        Ok(Blessing {
            ids: self.ids.clone(),
            vouched: vouched_set(answer)?,
        })
    }

    /// Whether the source names this numeric repository id.
    pub fn names(&self, repository_id: &str) -> bool {
        self.ids.contains(repository_id)
    }

    /// The annexes the held vouched set names, by annex name: what the
    /// reader of the annex folders industry pushes needs to find each
    /// folder, read it under its tag's release and show each record.
    pub fn vouched_annexes(&self) -> Vec<VouchedAnnex<'_>> {
        self.vouched
            .values()
            .map(|v| VouchedAnnex {
                annex: &v.annex,
                tag: &v.tag,
                // The set holds no entry whose tag is no release tag; an
                // empty release would refuse every package read under it.
                release: release_of(&v.tag).unwrap_or_default(),
                plugins: v
                    .plugins
                    .iter()
                    .map(|p| (p.name.as_str(), p.commit.as_str()))
                    .collect(),
            })
            .collect()
    }
}

/// One annex of the held vouched set, as [`Blessing::vouched_annexes`]
/// lists it: its name, the release tag industry pinned, the release that
/// tag stands for ([`release_of`]), and each plugin record's name and
/// commit in the order the set gives them. It vouches for nothing by
/// itself: only [`Blessing`]'s embedded standing reads a vouch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VouchedAnnex<'a> {
    pub annex: &'a str,
    pub tag: &'a str,
    pub release: String,
    pub plugins: Vec<(&'a str, &'a str)>,
}

/// Which entry runs (4.1, the one rule, in this function alone): a commit
/// the host knows as revoked never runs; for a blessed plugin the admin's
/// pin if set, not revoked and of the vetted repository, else the newest
/// release default that is not revoked and whose world the host supports;
/// for others the newest vetted entry of the list that is not revoked,
/// fits the grants the factory gave and whose world the host supports.
/// `blessed` is what a [`Blessing`] answers for the numeric id the code
/// host gave for the repository every entry of the plugin names, as a
/// [`RepositoryAnswer`]; [`WhichCase::with_blessing`] is the type's only
/// constructor outside this module. `revoked` is the accepted record's
/// revocation answer. `accepted` is the accepted record: an entry that
/// fails [`release_check`] against it is no entry at all, so a moved tag
/// or a grant without a minor bump never runs. A revoked adapter falls
/// back to the newest non-revoked entry the host has, the release's
/// default included, and holds only when there is none. A hold names its
/// cause (R10): `AllRevoked` when every candidate entry is revoked,
/// `Release` when the newest candidate not revoked is refused by the
/// release rules, and `NoEntry` only when there is no candidate: the
/// list names no entry of the plugin, or for a blessed plugin neither the
/// pin nor the release defaults name one.
///
/// Every field is private, so no code outside this module can build a
/// case field by field or name one of them: a case built by hand does
/// not compile, so [`WhichCase::with_blessing`] is the only way in.
///
/// ```compile_fail,E0451
/// use std::collections::BTreeMap;
/// use tehas_core::plugin::vetted::{Defaults, Pin, VettedList, WhichCase};
///
/// fn hand_built<'a>(
///     list: &'a VettedList,
///     defaults: &'a Defaults,
///     pins: &'a BTreeMap<String, Option<Pin>>,
///     grants_given: &'a [String],
/// ) -> WhichCase<'a> {
///     WhichCase {
///         list,
///         defaults,
///         plugin: "review",
///         blessed: true,
///         pins,
///         grants_given,
///     }
/// }
/// ```
///
/// A case cannot be changed after it is built either: a case from
/// [`WhichCase::with_blessing`] whose `defaults` is assigned afterwards
/// does not compile.
///
/// ```compile_fail,E0616
/// use std::collections::BTreeMap;
/// use tehas_core::plugin::vetted::{Blessing, Defaults, Pin, VettedList, WhichCase};
///
/// fn swap_defaults<'a>(
///     list: &'a VettedList,
///     defaults: &'a Defaults,
///     other: &'a Defaults,
///     pins: &'a BTreeMap<String, Option<Pin>>,
///     grants_given: &'a [String],
///     blessing: &Blessing,
/// ) -> WhichCase<'a> {
///     let mut case = WhichCase::with_blessing(
///         list,
///         defaults,
///         "panel",
///         None,
///         pins,
///         grants_given,
///         blessing,
///     );
///     case.defaults = other;
///     case
/// }
/// ```
///
/// Nor does one whose `plugin` is assigned afterwards.
///
/// ```compile_fail,E0616
/// use std::collections::BTreeMap;
/// use tehas_core::plugin::vetted::{Blessing, Defaults, Pin, VettedList, WhichCase};
///
/// fn swap_plugin<'a>(
///     list: &'a VettedList,
///     defaults: &'a Defaults,
///     pins: &'a BTreeMap<String, Option<Pin>>,
///     grants_given: &'a [String],
///     blessing: &Blessing,
/// ) -> WhichCase<'a> {
///     let mut case = WhichCase::with_blessing(
///         list,
///         defaults,
///         "panel",
///         None,
///         pins,
///         grants_given,
///         blessing,
///     );
///     case.plugin = "guide";
///     case
/// }
/// ```
pub struct WhichCase<'a> {
    list: &'a VettedList,
    defaults: &'a Defaults,
    plugin: &'a str,
    /// What a [`Blessing`] answers for the plugin's repository, by the
    /// numeric id the code host gave for the repository the plugin's
    /// entries name. Private on purpose: [`WhichCase::with_blessing`]
    /// is the only thing that sets it, so the gate path's blessed
    /// answer has one source.
    blessed: bool,
    pins: &'a BTreeMap<String, Option<Pin>>,
    /// The grants the factory gave (part 4).
    grants_given: &'a [String],
}

impl<'a> WhichCase<'a> {
    /// The case the plugin gate path builds: the fields as given, and
    /// `blessed` answered by the source instead of set by hand.
    /// `repository` is a [`RepositoryAnswer`]; the gate call site
    /// carries the duty that it is the gate's own read of the code host
    /// for the repository the vetted entry names. The mark is taken only
    /// for a repository the source names by its numeric repository id: a
    /// plugin is blessed only when the host holds at least one entry of
    /// it, every entry it holds, its vetted entry of the list and its
    /// release defaults alike, carries the mark, every entry names byte
    /// for byte the repository the answer was asked for, and the source
    /// names the id the code host answered. Entries that disagree on the
    /// mark or on the repository bless nothing; an entry naming one
    /// repository with the id of another is not blessed; with no answer
    /// the plugin is not blessed, so a host that cannot ask the code
    /// host fails closed.
    pub fn with_blessing(
        list: &'a VettedList,
        defaults: &'a Defaults,
        plugin: &'a str,
        repository: Option<&RepositoryAnswer>,
        pins: &'a BTreeMap<String, Option<Pin>>,
        grants_given: &'a [String],
        blessing: &Blessing,
    ) -> WhichCase<'a> {
        let entries: Vec<&Entry> = list
            .plugins
            .iter()
            .filter(|p| p.name == plugin)
            .filter_map(|p| p.vetted.as_ref())
            .chain(
                defaults
                    .entries
                    .iter()
                    .filter(|d| d.plugin == plugin)
                    .map(|d| &d.entry),
            )
            .collect();
        let blessed = repository.is_some_and(|answer| {
            !entries.is_empty()
                && entries.iter().all(|e| e.blessed && e.repo == answer.asked)
                && blessing.names(&answer.id)
        });
        WhichCase {
            list,
            defaults,
            plugin,
            blessed,
            pins,
            grants_given,
        }
    }
}

pub fn which_entry(
    case: &WhichCase,
    revoked: &dyn Fn(&str, &str) -> bool,
    supports: &dyn Fn(&Policy) -> bool,
    accepted: &AcceptedRecord,
) -> Result<Running, HoldReason> {
    // Read only once an entry is judged: a plugin with none needs no
    // memory.
    let memory = std::cell::OnceCell::new();
    let list = case.list;
    let defaults = case.defaults;
    let plugin = case.plugin;
    let grants_given = case.grants_given;
    // An entry that is no release the host takes is no entry here: it
    // never runs, from the list, a pin or a default.
    let refusal = |e: &Entry| {
        release_refusal(
            memory.get_or_init(|| Memory::of(&accepted.releases)),
            plugin,
            e,
        )
    };
    let gone = |e: &Entry| e.state == Word::Revoked || revoked(&e.repo, &e.commit);
    let newest = |entries: Vec<(&Entry, EntrySource)>| -> Option<(Entry, EntrySource)> {
        entries
            .into_iter()
            .filter(|(e, _)| !gone(e) && refusal(e).is_none())
            .max_by(|(a, _), (b, _)| a.at.cmp(&b.at))
            .map(|(e, s)| ((*e).clone(), s))
    };
    // Why nothing of `candidates` runs, when none was found to run.
    let hold = |candidates: &[&Entry]| -> Option<HoldReason> {
        if candidates.is_empty() {
            return Some(HoldReason::NoEntry);
        }
        let live: Vec<&Entry> = candidates.iter().copied().filter(|e| !gone(e)).collect();
        if live.is_empty() {
            return Some(HoldReason::AllRevoked);
        }
        if live.iter().all(|e| refusal(e).is_some()) {
            let newest = live
                .into_iter()
                .max_by(|a, b| a.at.cmp(&b.at))
                .expect("live is not empty");
            return refusal(newest).map(HoldReason::Release);
        }
        None
    };
    let pin = case.pins.get(plugin).cloned().flatten();

    if case.blessed {
        // The pin if set, the pinned commit run by its vetted entry,
        // never by a free hand: an entry that names the pin's commit and
        // repository.
        let pinned: Vec<&Entry> = match &pin {
            Some(p) => list
                .plugins
                .iter()
                .filter(|pl| pl.name == plugin)
                .filter_map(|pl| pl.vetted.as_ref())
                .chain(
                    defaults
                        .entries
                        .iter()
                        .filter(|d| d.plugin == plugin)
                        .map(|d| &d.entry),
                )
                .filter(|e| e.repo == p.repo && e.commit == p.commit)
                .collect(),
            None => Vec::new(),
        };
        let pin_live = pin.as_ref().is_some_and(|p| !revoked(&p.repo, &p.commit));
        let from_pin = pinned.iter().filter(|_| pin_live);
        if let Some((e, source)) = newest(from_pin.map(|e| (*e, EntrySource::AdminPin)).collect()) {
            return Ok(running(&e, source));
        }
        // The pin is revoked, refused or names no entry: a blessed plugin
        // still runs a default, and 4.1 says the default is never
        // replaced by the pin's absence.
        let own: Vec<&Entry> = defaults
            .entries
            .iter()
            .filter(|d| d.plugin == plugin)
            .map(|d| &d.entry)
            .collect();
        let cands: Vec<(&Entry, EntrySource)> = own
            .iter()
            .filter(|e| Policy::parse(&e.policy).is_some_and(|p| supports(&p)))
            .map(|e| (*e, EntrySource::ReleaseDefault))
            .collect();
        if let Some((e, source)) = newest(cands) {
            return Ok(running(&e, source));
        }
        let all: Vec<&Entry> = pinned.iter().chain(own.iter()).copied().collect();
        if let Some(reason) = hold(&all) {
            return Err(reason);
        }
        let unsupported = own
            .iter()
            .find(|e| !gone(e) && refusal(e).is_none())
            .map_or_else(String::new, |e| e.policy.clone());
        return Err(HoldReason::UnsupportedWorld(unsupported));
    }

    // An ordinary plugin: the newest vetted entry of the list that is not
    // revoked, fits the grants the factory gave and whose world the host
    // supports, falling to older non-revoked entries when the newest is
    // revoked or asks more.
    let entries: Vec<&Entry> = list
        .plugins
        .iter()
        .filter(|pl| pl.name == plugin)
        .filter_map(|pl| pl.vetted.as_ref())
        .collect();
    if let Some(reason) = hold(&entries) {
        return Err(reason);
    }
    let rows: Vec<&Entry> = entries
        .into_iter()
        .filter(|e| !gone(e) && refusal(e).is_none())
        .collect();
    let fitting: Vec<&Entry> = rows
        .iter()
        .copied()
        .filter(|e| {
            Policy::parse(&e.policy).is_some_and(|p| supports(&p))
                && e.grants.iter().all(|g| grants_given.contains(g))
        })
        .collect();
    if let Some(e) = fitting.into_iter().max_by(|a, b| a.at.cmp(&b.at)) {
        return Ok(running(e, EntrySource::List));
    }
    // Nothing fits: name why, newest first, as 4.1 asks a hold to.
    let newest = rows
        .into_iter()
        .max_by(|a, b| a.at.cmp(&b.at))
        .expect("a candidate is neither revoked nor refused");
    if let Some(p) = Policy::parse(&newest.policy) {
        if !supports(&p) {
            return Err(HoldReason::UnsupportedWorld(newest.policy.clone()));
        }
    }
    Err(HoldReason::GrantsBeyond(
        newest
            .grants
            .iter()
            .filter(|g| !grants_given.contains(g))
            .cloned()
            .collect(),
    ))
}

/// Whether the turning-on click never gives `word`, of the narrowing of
/// decision 28 (operator spec part 4, "Except grants on a person's
/// path"). The held families are the gate grant `hook:before:<event>`,
/// whose policy the admin chooses; the phase grant `phase:<id>`, whose
/// policy is pass or hold; and the answer grant `answer:<kind>`. Each
/// needs the admin's own grant and is listed apart under "needs your
/// grant". A `hook:after:` grant is ordinary and not held. The shape of
/// each family is `grant::check`'s own arms: the word must read as that
/// family's grant there before its front and, for a hook, its when
/// decide. So the two read one grammar by that call. A word that
/// `grant::check` refuses is no grant: this holds nothing for it, and
/// [`grants_at_turn_on`] refuses it at its own edge, so it is neither
/// given by the click nor listed under "needs your grant". The load
/// keeps the entry whatever its grant words are; this edge is what
/// refuses them.
pub fn held(word: &str) -> bool {
    let Some((front, _)) = word.split_once(':') else {
        return false;
    };
    if super::grant::check(word).is_err() {
        return false;
    }
    match front {
        "phase" | "answer" => true,
        "hook" => word.starts_with("hook:before:"),
        _ => false,
    }
}

/// The grants the turning-on click gives of `entry`: its grant words
/// that `grant::check` accepts, except the held ones (part 4, decision
/// 28 as the plugins lead narrowed it). A word the checker refuses is no
/// grant, so the click gives it nothing: the admin's own forms of the
/// held families, `hook:before:<event>=<policy>` and
/// `phase:<id>=<policy>`, case variants and any other non-grant are
/// refused here, and `held` holds nothing for them either. This is the one
/// path by which a vetted entry widens what a plugin may do on the
/// factory, and it widens nothing past the entry itself: growth beyond
/// this list keeps holding for the admin, in the shape `which_entry`
/// already answers with `HoldReason::GrantsBeyond`.
pub fn grants_at_turn_on(entry: &Entry) -> Vec<String> {
    entry
        .grants
        .iter()
        .filter(|g| super::grant::check(g).is_ok() && !held(g))
        .cloned()
        .collect()
}

fn running(e: &Entry, source: EntrySource) -> Running {
    Running {
        commit: e.commit.clone(),
        dist_sha256: e.dist_sha256.clone(),
        routes_sha256: e.routes_sha256.clone(),
        source,
        provenance: e.provenance(),
    }
}

/// Why the candidate was discarded, each named so `tehas status` can say
/// which check failed and the accepted state stands unchanged (4.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Discard {
    /// The port refused it: signature, chain, log, identity, schema or
    /// bundle.
    Verify(VerifyFailure),
    /// Its serial is below the accepted one: a rollback is only a
    /// revocation, and a revocation travels in a newer list.
    SerialLower { got: Serial, want: Serial },
    /// Its serial equals the accepted one but its bytes differ from the
    /// accepted list's: one serial signed over two lists is the double
    /// signing the floor of 4.1 refuses, so the equal serial is refused
    /// unless the candidate is the accepted list again. The serial and
    /// both digests are named.
    SerialEqualBytesDiffer {
        serial: Serial,
        got: String,
        want: String,
    },
    /// It parsed at the port but not beside the accepted state.
    Schema(String),
}

impl std::fmt::Display for Discard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Discard::Verify(why) => write!(f, "the verifier refused it: {why:?}"),
            Discard::SerialLower { got, want } => {
                write!(f, "its serial {got} is below the accepted {want}")
            }
            Discard::SerialEqualBytesDiffer { serial, got, want } => write!(
                f,
                "its serial {serial} equals the accepted one but its bytes differ: {got} over {want}"
            ),
            Discard::Schema(why) => write!(f, "it does not parse beside the accepted state: {why}"),
        }
    }
}

/// The equal serial floor, one check shared by the accept rule and the
/// auto-approval gate so the two gates cannot drift apart: one serial
/// signs one list, so at the accepted serial the candidate must be the
/// accepted list's own bytes. Some with that refusal when it is not,
/// naming the serial and both digests.
fn equal_serial_refusal(
    serial: Serial,
    accepted: &AcceptedRecord,
    digest: &str,
) -> Option<Discard> {
    (serial == accepted.serial() && digest != accepted.digest()).then(|| {
        Discard::SerialEqualBytesDiffer {
            serial,
            got: digest.to_string(),
            want: accepted.digest().to_string(),
        }
    })
}

/// The one accept rule of 4.1, beside the port: a candidate is accepted
/// only when its signature and certificate pass, its serial is at least
/// the accepted one (and at an equal serial its digest is the accepted
/// list's, so one serial never signs two lists), and it parsed under the
/// schema. The digest is the sha256 of the list's bytes, which the edge
/// computed: core keeps bytes' digest, never computes one.
pub fn accept_candidate(
    accepted: &AcceptedRecord,
    outcome: VerifyOutcome,
    digest: &str,
    now: Now,
) -> Result<AcceptedRecord, Discard> {
    let verified = match outcome {
        VerifyOutcome::Accepted(v) => v,
        VerifyOutcome::Rejected(f) => return Err(Discard::Verify(f)),
    };
    let (list, serial) = (verified.list(), verified.serial());
    if serial != list.serial {
        return Err(Discard::Schema(format!(
            "the port answers serial {serial} for a list whose serial is {}",
            list.serial
        )));
    }
    if list.serial < accepted.serial() {
        return Err(Discard::SerialLower {
            got: list.serial,
            want: accepted.serial(),
        });
    }
    // The floor is at least over the accepted list's own bytes: at an
    // equal serial the candidate is the accepted list again, or it is
    // one serial signed over two lists. The check is shared with the
    // auto-approval gate.
    if let Some(discard) = equal_serial_refusal(list.serial, accepted, digest) {
        return Err(discard);
    }
    Ok(accepted.merged(list, digest, now))
}

/// What the host makes of a pin at `tehas update` (part 4: a pin whose
/// repo, commit and `dist/` hash equal a vetted entry is approved, and
/// the approval is recorded with the list's serial and signature, which
/// the caller keeps beside the record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoApproval {
    /// The pin matches a vetted entry of a list that passes: the entry's
    /// list serial is what the approval records.
    Approved {
        serial: Serial,
        commit: String,
        dist_sha256: String,
    },
    /// The pin is not approved, with the reason named.
    Refused(AutoApprovalRefusal),
}

/// Why a pin was not auto-approved, each named so the status can say it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoApprovalRefusal {
    /// The port refused the candidate: the why it named.
    Verify(VerifyFailure),
    /// The list's serial is below the accepted one, and its bytes are
    /// not the accepted list's.
    SerialLower { got: Serial, want: Serial },
    /// Its serial equals the accepted one but its bytes differ from the
    /// accepted list's: one serial signed over two lists, refused by the
    /// same shared check as the accept rule, so the two gates cannot
    /// drift apart. The serial and both digests are named.
    SerialEqualBytesDiffer {
        serial: Serial,
        got: String,
        want: String,
    },
    /// The list has expired: an expired list turns off auto-approval of
    /// new commits and holds nothing else (4.1).
    Expired,
    /// The host knows the pinned commit of that repository as revoked.
    Revoked,
    /// No vetted entry of the list names the pin: the entry must be the
    /// pin's repository, commit and `dist/` hash, all three.
    NoMatchingEntry { repo: String, commit: String },
    /// The matching entry is no release the host takes: its tag moved
    /// (R2), its plugin's repository differs (R3), its binding asks
    /// grants beyond those it was taken with (R5), or it asks a new
    /// grant without a minor bump, measured against the taken releases
    /// below it and, by the mirror, against the lowest taken release
    /// above it on the line (R6).
    Release(ReleaseRefusal),
    /// The matching entry's version is not the manifest's at the pin:
    /// both are named, the manifest's None when it names none.
    VersionDiffers {
        entry: String,
        manifest: Option<super::manifest::Version>,
    },
}

/// The auto-approval rule of part 4, pure as the port: the candidate's
/// bytes in, the pin, the accepted record (its serial, digest, revocations
/// and expiry) and the moment, a typed answer out. No network, no clock,
/// no store: the caller holds those. `verifier` is the port, injected so
/// the law runs on fixture verifiers; the digests are the sha256 of the
/// bytes, which the edge computed: core keeps digests, never computes
/// them. A candidate whose bytes are the accepted list's (same digest)
/// may re-verify at the accepted serial: the same list, again. At the
/// accepted serial no other bytes pass: the gate holds the accept rule's
/// refusal of one serial signed over two lists, through the same shared
/// check, so the two gates cannot drift apart. The pin
/// is the pinned plugin's, and only that plugin's row decides it (R8):
/// rows of other plugins at the same commit never do. It is judged
/// against the record as it will be once the list is merged: an approved
/// pin passes the release rules and is the commit `which_entry` would
/// pick. Approval does not check the grants given or the policy world,
/// so an approved pin whose entry asks a grant not given is held as
/// `HoldReason::GrantsBeyond`. The pin is refused, in this order, when
/// the host will know its commit as revoked, when
/// the list has expired, when the plugin's row does not name the pin,
/// when its entry is no release the host takes ([`release_check`]) and
/// when the entry's version is not the manifest's at the pin.
pub struct ApprovalCase<'a> {
    pub list: &'a [u8],
    pub bundle: &'a [u8],
    pub allowed: &'a [AllowedIdentity],
    pub pin: &'a Pin,
    /// The accepted record: its serial, digest, revocations and expiry
    /// answer the rules beside the port.
    pub accepted: &'a AcceptedRecord,
    /// The sha256 of the candidate bytes, which the edge computed.
    pub candidate_digest: &'a str,
    pub now: Now,
    /// The manifest's `version` at the pinned commit, as the edge reads it
    /// with the manifest reader: the tag the entry names must equal it
    /// (tehas-app/tehas-factory#4145). None when the manifest names no
    /// version, which no entry equals.
    pub manifest_version: Option<super::manifest::Version>,
    /// The plugin the pin is for: its row of the list alone is judged.
    pub plugin: &'a str,
}

pub fn check_auto_approval(verifier: &dyn VettedListVerifier, case: &ApprovalCase) -> AutoApproval {
    let (list, bundle, allowed, pin, accepted, candidate_digest, now) = (
        case.list,
        case.bundle,
        case.allowed,
        case.pin,
        case.accepted,
        case.candidate_digest,
        case.now,
    );
    let outcome = verifier.verify_candidate(list, bundle, allowed, now);
    let verified = match outcome {
        VerifyOutcome::Accepted(v) => v,
        VerifyOutcome::Rejected(f) => return AutoApproval::Refused(AutoApprovalRefusal::Verify(f)),
    };
    let (list, serial) = (verified.list(), verified.serial());
    let same_list = candidate_digest == accepted.digest();
    if list.serial < accepted.serial() && !same_list {
        return AutoApproval::Refused(AutoApprovalRefusal::SerialLower {
            got: list.serial,
            want: accepted.serial(),
        });
    }
    // The floor is at least over the accepted list's own bytes here too:
    // the equal serial is refused over other bytes by the same shared
    // check as the accept rule, so the gate never approves from bytes
    // the accept rule would discard.
    if let Some(Discard::SerialEqualBytesDiffer { serial, got, want }) =
        equal_serial_refusal(list.serial, accepted, candidate_digest)
    {
        return AutoApproval::Refused(AutoApprovalRefusal::SerialEqualBytesDiffer {
            serial,
            got,
            want,
        });
    }
    let after = accepted.merged(list, candidate_digest, now);
    if after.is_revoked(&pin.repo, &pin.commit) {
        return AutoApproval::Refused(AutoApprovalRefusal::Revoked);
    }
    let expired = time::from_iso(&list.expires).is_none_or(|until| until <= now.0);
    if expired {
        return AutoApproval::Refused(AutoApprovalRefusal::Expired);
    }
    let Some(e) = list
        .plugins
        .iter()
        .filter(|p| p.name == case.plugin)
        .filter_map(|p| p.vetted.as_ref())
        .find(|e| {
            e.state == Word::Vetted
                && e.repo == pin.repo
                && e.commit == pin.commit
                && e.dist_sha256 == pin.dist_sha256
        })
    else {
        return AutoApproval::Refused(AutoApprovalRefusal::NoMatchingEntry {
            repo: pin.repo.clone(),
            commit: pin.commit.clone(),
        });
    };
    if let Some(refusal) = release_refusal(&Memory::of(&after.releases), case.plugin, e) {
        return AutoApproval::Refused(AutoApprovalRefusal::Release(refusal));
    }
    let manifest = case.manifest_version;
    // A manifest's version line carries no pre-release, so a version
    // with one is never the manifest's.
    let equal = version_parts(&e.version).is_some_and(|v| {
        v.pre.is_none()
            && manifest.is_some_and(|m| (m.major, m.minor, m.patch) == (v.major, v.minor, v.patch))
    });
    if !equal {
        return AutoApproval::Refused(AutoApprovalRefusal::VersionDiffers {
            entry: e.version.clone(),
            manifest,
        });
    }
    AutoApproval::Approved {
        serial,
        commit: e.commit.clone(),
        dist_sha256: e.dist_sha256.clone(),
    }
}

/// The one issuer and source ref `api/plugins-signers` may name (part 4):
/// the schema holds each as a const, and the reader holds them too.
const SIGNER_ISSUER: &str = "https://token.actions.githubusercontent.com";
const SIGNER_SOURCE_REF: &str = "refs/heads/main";

/// `api/plugins-signers` as its bytes say it, closed at every level. The
/// types are this reader's own: what crosses the module is
/// [`AllowedIdentity`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignersFile {
    api: u8,
    signers: Vec<SignerRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignerRow {
    issuer: String,
    address: String,
    repository: SignerRepository,
    workflow: String,
    source_ref: String,
    triggers: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignerRepository {
    name: String,
    id: String,
}

/// Read `api/plugins-signers`, the signing identities the release allows
/// (part 4), into the allowed list [`match_identity`] checks a
/// certificate against. Every object is closed, and the file is refused
/// whole, the refusal naming why, for a byte order mark, an api other
/// than 1, an unknown key, an empty field, an issuer or source ref other
/// than the one part 4 names, a repository that is not owner and name, a
/// repository id that is not the numeric repository id, a workflow that
/// is not the repository's own `vet.yml` on `refs/heads/main`, the
/// spec's signing identity, and a trigger that is not `push` or
/// `workflow_dispatch`, the pull request ones among them, or one named
/// twice. An empty `signers` reads as an empty allowed list, which
/// accepts no list. At the edge an absent file reads as that empty list:
/// with no signer allowed, no list is ever accepted. The bytes come from
/// the edge; nothing here opens a file.
pub fn parse_signers(bytes: &[u8]) -> Result<Vec<AllowedIdentity>, String> {
    if bytes.starts_with("\u{feff}".as_bytes()) {
        return Err("the signers file begins with a byte order mark".to_string());
    }
    let file: SignersFile = serde_json::from_slice(bytes)
        .map_err(|e| format!("the signers file does not parse: {e}"))?;
    if file.api != 1 {
        return Err(format!("the signers file's api is {}, not 1", file.api));
    }
    file.signers
        .into_iter()
        .enumerate()
        .map(|(n, row)| signer_of(row).map_err(|e| format!("signer {}: {e}", n + 1)))
        .collect()
}

fn signer_of(row: SignerRow) -> Result<AllowedIdentity, String> {
    if row.issuer != SIGNER_ISSUER {
        return Err(format!("the issuer is not {SIGNER_ISSUER}: {}", row.issuer));
    }
    // One https address of one host, ending with a slash, the same host
    // rule as api/plugins-hosts: a plain domain whose last label begins
    // with a letter, so 127.0.0.1 stands no signer
    // (tehas-app/tehas-factory#5087).
    let host = row
        .address
        .strip_prefix("https:")
        .and_then(|a| a.strip_prefix("//"))
        .and_then(|a| a.strip_suffix('/'));
    let last_label_begins_with_a_letter = host.is_some_and(|h| {
        h.rsplit('.')
            .next()
            .is_some_and(|l| l.bytes().next().is_some_and(|b| b.is_ascii_alphabetic()))
    });
    if !host.is_some_and(crate::settings::rules::is_domain) || !last_label_begins_with_a_letter {
        return Err(format!(
            "the address is not one https address of one host ending with a slash: {}",
            row.address
        ));
    }
    let SignerRepository { name, id } = row.repository;
    if !is_repo(&name) {
        return Err(format!("the repository is not owner and name: {name}"));
    }
    if !is_numeric_repository_id(&id) {
        return Err(format!(
            "the repository id is no numeric repository id: {id}"
        ));
    }
    let on_main = row
        .workflow
        .strip_prefix(&name)
        .and_then(|w| w.strip_prefix("/.github/workflows/vet.yml@"))
        == Some(SIGNER_SOURCE_REF);
    if !on_main {
        return Err(format!(
            "the workflow is not {name}'s vet.yml at {SIGNER_SOURCE_REF}: {}",
            row.workflow
        ));
    }
    if row.source_ref != SIGNER_SOURCE_REF {
        return Err(format!(
            "the source ref is not {SIGNER_SOURCE_REF}: {}",
            row.source_ref
        ));
    }
    if row.triggers.is_empty() {
        return Err("no trigger may sign".to_string());
    }
    let mut triggers: Vec<Trigger> = Vec::with_capacity(row.triggers.len());
    for word in &row.triggers {
        let trigger = Trigger::of(word)
            .ok_or_else(|| format!("the trigger {word:?} may never sign a list"))?;
        if triggers.contains(&trigger) {
            return Err(format!("the trigger {word} is named twice"));
        }
        triggers.push(trigger);
    }
    Ok(AllowedIdentity {
        issuer: row.issuer,
        address: row.address,
        repository: name,
        repository_id: id,
        workflow: row.workflow,
        source_ref: row.source_ref,
        triggers,
    })
}

/// The field-by-field identity check of part 4, in core beside the port:
/// whatever the crate does not check itself, this does, and it refuses a
/// certificate whose trigger is not one of the allowed words, so a list
/// signed from a pull request run is refused whatever the certificate
/// says. The allowed list is `api/plugins-signers` read; any one entry
/// that matches whole accepts the certificate, and its own address bares
/// the certificate's repository and workflow answers before they are
/// compared, so a certificate under another address matches no entry. The
/// entry that matched whole answers.
pub fn match_identity<'a>(
    signer: &SigningIdentity,
    allowed: &'a [AllowedIdentity],
) -> Result<&'a AllowedIdentity, VerifyFailure> {
    let mut first: Option<VerifyFailure> = None;
    for a in allowed {
        match compare_one(signer, a) {
            Ok(()) => return Ok(a),
            Err(f) if first.is_none() => first = Some(f),
            Err(_) => {}
        }
    }
    Err(first.unwrap_or(VerifyFailure::Identity {
        field: IdentityField::Repository,
        got: signer.repository.clone(),
        want: String::new(),
    }))
}

fn bare<'v>(v: &'v str, address: &str) -> &'v str {
    v.strip_prefix(address).unwrap_or(v)
}

fn compare_one(signer: &SigningIdentity, a: &AllowedIdentity) -> Result<(), VerifyFailure> {
    let bad = |field: IdentityField, got: String, want: &str| {
        Err(VerifyFailure::Identity {
            field,
            got,
            want: want.to_string(),
        })
    };
    // The certificate writes the whole address before the repository: the
    // matched row's own address bares it, and only its own (tehas-app/tehas-factory#5087).
    let repository = bare(&signer.repository, a.address.as_str());
    let workflow = bare(&signer.workflow, a.address.as_str());
    if signer.issuer != a.issuer {
        return bad(IdentityField::Issuer, signer.issuer.clone(), &a.issuer);
    }
    if repository != a.repository {
        return bad(
            IdentityField::Repository,
            repository.to_string(),
            &a.repository,
        );
    }
    match &signer.repository_id {
        Some(id) if id == &a.repository_id => {}
        Some(id) => {
            return bad(IdentityField::RepositoryId, id.clone(), &a.repository_id);
        }
        None => {
            return Err(VerifyFailure::Identity {
                field: IdentityField::RepositoryId,
                got: String::new(),
                want: a.repository_id.clone(),
            });
        }
    }
    if workflow != a.workflow {
        return bad(IdentityField::Workflow, workflow.to_string(), &a.workflow);
    }
    match &signer.source_ref {
        Some(r) if r == &a.source_ref => {}
        Some(r) => return bad(IdentityField::SourceRef, r.clone(), &a.source_ref),
        None => {
            return Err(VerifyFailure::Identity {
                field: IdentityField::SourceRef,
                got: String::new(),
                want: a.source_ref.clone(),
            });
        }
    }
    match &signer.trigger {
        Some(t) => match Trigger::of(t) {
            Some(t) if a.triggers.contains(&t) => {}
            _ => {
                return Err(VerifyFailure::Identity {
                    field: IdentityField::Trigger,
                    got: t.clone(),
                    want: a
                        .triggers
                        .iter()
                        .map(|t| t.word())
                        .collect::<Vec<_>>()
                        .join(" "),
                });
            }
        },
        None => {
            return Err(VerifyFailure::Identity {
                field: IdentityField::Trigger,
                got: String::new(),
                want: a
                    .triggers
                    .iter()
                    .map(|t| t.word())
                    .collect::<Vec<_>>()
                    .join(" "),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
