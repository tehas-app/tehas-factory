//! The 4.1 law list against fixture signed lists (plugin spec 2.0.0 part
//! 4.1; tehas-app/tehas-factory#3302): a badly signed list changes nothing
//! and warns; a list with a lower serial is discarded; the law list
//! carries the refusal of an equal serial over other bytes, in the accept
//! rule and the auto-approval gate alike; a revoked commit
//! stops receiving new port calls within the tick; a list not refreshed
//! for 4 hours warns and holds nothing, even when its signing time is
//! weeks old; a revoked adapter commit falls back to the newest
//! non-revoked entry and holds only when there is none; a restored older
//! state keeps every revocation it had accepted; an offline restart runs
//! the approved bytes on disk; a release default naming a known revoked
//! commit is not run. The lists are fixtures and the verifier is a fake:
//! no real key, no network, no clock.

use super::*;
use crate::testing::processor_time;

/// The bare prefix of a third world that is neither of the two. The
/// policy-world words come from the reader's own constants, not a second
/// writing of them here.
const TEHAS: &str = "tehas";

fn plugin_world() -> String {
    format!("{WORLD_PLUGIN}@2.0.0")
}

fn adapter_world() -> String {
    format!("{WORLD_ADAPTER}@2.0.0")
}

const ISSUER: &str = "https://token.actions.githubusercontent.com";
const PRODUCER: &str = "tehas-app/tehas-plugins";
const WORKFLOW: &str = "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const LATER: i64 = 1_800_000_000;
/// The release every fixture entry names, unless a law bends it.
const VERSION: &str = "1.2.0";

/// The manifest's version at the fixture pin: the entries' own.
fn manifest_version() -> Option<crate::plugin::manifest::Version> {
    Some(crate::plugin::manifest::Version {
        major: 1,
        minor: 2,
        patch: 0,
    })
}

fn now() -> Now {
    Now(1_750_000_000)
}

/// A moment well past the fixture lists' expiry.
fn after_expiry() -> Now {
    Now(LATER)
}

/// The numeric repository id of the producer, as `api/plugins-signers`
/// names it.
const SIGNER_ID: &str = "1468331042";

/// The web address `api/plugins-signers` names beside the issuer: the
/// certificate writes it before the repository (tehas-app/tehas-factory#5087).
const SIGNER_ADDRESS: &str = concat!("https:", "//github.com/");

fn allowed() -> AllowedIdentity {
    AllowedIdentity {
        issuer: ISSUER.to_string(),
        address: SIGNER_ADDRESS.to_string(),
        repository: PRODUCER.to_string(),
        repository_id: SIGNER_ID.to_string(),
        workflow: WORKFLOW.to_string(),
        source_ref: "refs/heads/main".to_string(),
        triggers: vec![Trigger::Push, Trigger::WorkflowDispatch],
    }
}

fn signer() -> SigningIdentity {
    SigningIdentity {
        issuer: ISSUER.to_string(),
        repository: PRODUCER.to_string(),
        repository_id: Some(SIGNER_ID.to_string()),
        workflow: WORKFLOW.to_string(),
        source_ref: Some("refs/heads/main".to_string()),
        trigger: Some("push".to_string()),
    }
}

/// An entry as the signing job writes it. The newest fixture commit is
/// the one made later, so which-entry-runs has a deterministic order.
fn entry_json(commit: &str, grants: &[&str], policy: &str) -> String {
    entry_json_at(
        commit,
        grants,
        policy,
        if commit == COMMIT {
            "2026-12-02"
        } else {
            "2026-12-01"
        },
    )
}

fn entry_json_at(commit: &str, grants: &[&str], policy: &str, at: &str) -> String {
    let adapter = policy.starts_with(WORLD_ADAPTER);
    let routes = if adapter {
        format!(",\"routes_sha256\":\"{HASH}\"")
    } else {
        String::new()
    };
    let origins = if adapter {
        "\"origins\":[{\"id\":\"github\",\"host\":\"crates.io\",\"credential\":true}],"
    } else {
        ""
    };
    format!(
        "{{\"repo\":\"tehas-app/tehas-plugin-review\",\"commit\":\"{commit}\",\"version\":\"{VERSION}\",\
         \"dist_sha256\":\"{HASH}\",\"manifest_sha256\":\"{HASH}\"{routes},\
         \"vendor\":{{\"serde_json\":{{\"version\":\"1.0\",\"upstream\":\"github.com/serde-rs/json\",\"matches\":true}}}},\
         \"wasm\":{{\"review.wasm\":{{\"sha256\":\"{HASH}\",\"rebuilt\":true}}}},\
         {origins}\"grants\":{grants:?},\"policy\":\"{policy}\",\
         \"tests\":\"passed\",\"blessed\":false,\"state\":\"vetted\",\
         \"at\":\"{at}T00:00:00Z\",\"by\":\"vet.yml\"}}"
    )
}

fn row_json(name: &str, state: &str, vetted: Option<&str>) -> String {
    let vetted = match vetted {
        Some(v) => {
            let v = v.replace("\"state\":\"vetted\"", &format!("\"state\":\"{state}\""));
            if state == "revoked" {
                v.replace(
                    "\"by\":\"vet.yml\"}",
                    "\"by\":\"vet.yml\",\"refusal\":\"withdrawn\"}",
                )
            } else {
                v
            }
        }
        None => "null".to_string(),
    };
    format!(
        "{{\"name\":\"{name}\",\"about\":null,\"repo\":\"https://github.com/tehas-app/tehas-plugin-{name}\",\
         \"asks\":[\"view\"],\"model\":false,\"needs\":{{\"tehas\":\"2.1\"}},\
         \"state\":\"{state}\",\"vetted\":{vetted}}}"
    )
}

fn list_json(serial: u64, expires: &str, rows: &[String]) -> String {
    format!(
        "{{\"api\":1,\"about\":null,\"serial\":{serial},\"expires\":\"{expires}\",\
         \"plugins\":[{}]}}",
        rows.join(",")
    )
}

/// A one-plugin list with one vetted commit and one older vetted row of
/// the same plugin, the fixture the revocation laws ride. The older row
/// is an older release: one version is bound to one commit.
fn fixture_list(serial: u64) -> Vec<u8> {
    list_json(
        serial,
        "2026-12-31T00:00:00Z",
        &[
            row_json(
                "review",
                "vetted",
                Some(&entry_json(COMMIT, &["view", "menu"], &plugin_world())),
            ),
            row_json(
                "review-old",
                "vetted",
                Some(&release_entry(
                    "1.1.0",
                    "1111111111111111111111111111111111111111",
                    &["view"],
                    None,
                )),
            ),
        ],
    )
    .into_bytes()
}

/// A verifier that answers what the case prepared: the fixture verifier
/// of the brief, never reachable from the release path.
struct Fake(VerifyOutcome);

impl VettedListVerifier for Fake {
    fn verify_candidate(
        &self,
        _list: &[u8],
        _bundle: &[u8],
        _allowed: &[AllowedIdentity],
        _now: Now,
    ) -> VerifyOutcome {
        self.0.clone()
    }
}

fn accepted_outcome(bytes: &[u8]) -> VerifyOutcome {
    let list = parse(bytes).expect("the fixture parses");
    let serial = list.serial;
    VerifyOutcome::Accepted(Verified::for_fixture(list, serial, signer()))
}

fn record_with(revocations: Vec<Revocation>, actives: Vec<Active>) -> AcceptedRecord {
    AcceptedRecord {
        digest: "b".repeat(64),
        serial: 7,
        expires: LATER,
        last_fetch: now().0,
        revocations,
        releases: Vec::new(),
        actives,
    }
}

fn active(plugin: &str, commit: &str) -> Active {
    Active {
        plugin: plugin.to_string(),
        repo: "tehas-app/tehas-plugin-review".to_string(),
        commit: commit.to_string(),
        dist_sha256: HASH.to_string(),
        routes_sha256: None,
        approval_serial: 7,
    }
}

fn revoked(repo: &str, commit: &str) -> Revocation {
    Revocation {
        repo: repo.to_string(),
        commit: commit.to_string(),
        reason: Some("withdrawn".to_string()),
    }
}

fn no_revocations(_: &str, _: &str) -> bool {
    false
}

fn list_bytes_of(serial: u64) -> Vec<u8> {
    fixture_list(serial)
}

fn supports_all(_: &Policy) -> bool {
    true
}

fn pins_empty() -> BTreeMap<String, Option<Pin>> {
    BTreeMap::new()
}

fn defaults_none() -> Defaults {
    Defaults {
        api: 1,
        entries: Vec::new(),
    }
}

// ---- the reader ----

#[test]
fn a_valid_list_parses() {
    let list = parse(&fixture_list(7)).expect("the fixture is a list");
    assert_eq!(list.serial, 7);
    assert_eq!(list.plugins.len(), 2);
    let entry = list.plugins[0].vetted.as_ref().expect("vetted");
    assert_eq!(entry.commit, COMMIT);
    assert_eq!(entry.dist_sha256, HASH);
    assert!(entry.wasm.contains_key("review.wasm"));
}

#[test]
fn a_tampered_list_is_no_list() {
    // An extra key: the objects are closed, so a field the reader does
    // not know is refused, not carried.
    let s = String::from_utf8(fixture_list(7)).expect("utf8");
    let tampered = s.replace("\"api\":1", "\"api\":1,\"evil\":true");
    assert!(parse(tampered.as_bytes()).is_err());
    // A digest that is not a sha256.
    let s = String::from_utf8(fixture_list(7)).expect("utf8");
    let tampered = s.replace(
        &format!("\"dist_sha256\":\"{HASH}\""),
        "\"dist_sha256\":\"nope\"",
    );
    assert!(parse(tampered.as_bytes()).is_err());
    // Tests that did not pass.
    let s = String::from_utf8(fixture_list(7)).expect("utf8");
    let tampered = s.replace("\"tests\":\"passed\"", "\"tests\":\"skipped\"");
    assert!(parse(tampered.as_bytes()).is_err());
}

#[test]
fn a_missing_serial_or_api_is_no_list() {
    assert!(
        parse(b"{\"api\":2,\"serial\":1,\"expires\":\"2026-12-31T00:00:00Z\",\"plugins\":[]}")
            .is_err()
    );
    assert!(
        parse(b"{\"api\":1,\"serial\":0,\"expires\":\"2026-12-31T00:00:00Z\",\"plugins\":[]}")
            .is_err()
    );
}

#[test]
fn an_adapter_entry_needs_its_routes_and_origins() {
    // A plugin entry with no routes: fine. The same entry as an adapter's
    // must carry routes and origins.
    let ok = parse(&fixture_list(7)).expect("the fixture is a list");
    assert!(ok.plugins[0]
        .vetted
        .as_ref()
        .unwrap()
        .routes_sha256
        .is_none());
    let s = String::from_utf8(fixture_list(7)).expect("utf8");
    let no_routes = s.replace(&plugin_world(), &adapter_world());
    assert!(parse(no_routes.as_bytes()).is_err());
}

// ---- the accept rule of 4.1 ----

#[test]
fn a_badly_signed_list_changes_nothing() {
    let accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    let before = accepted.clone();
    let fake = Fake(VerifyOutcome::Rejected(VerifyFailure::Signature));
    let out = accept_candidate(
        &accepted,
        fake.verify_candidate(b"l", b"b", &[allowed()], now()),
        &"c".repeat(64),
        now(),
    );
    assert_eq!(out, Err(Discard::Verify(VerifyFailure::Signature)));
    assert_eq!(accepted, before, "the accepted state stands unchanged");
}

#[test]
fn a_wrong_signer_is_refused_naming_its_field() {
    let accepted = record_with(Vec::new(), Vec::new());
    let fake = Fake(VerifyOutcome::Rejected(VerifyFailure::Identity {
        field: IdentityField::Workflow,
        got: "evil/workflow".to_string(),
        want: WORKFLOW.to_string(),
    }));
    let out = accept_candidate(
        &accepted,
        fake.verify_candidate(b"l", b"b", &[allowed()], now()),
        &"c".repeat(64),
        now(),
    );
    match out {
        Err(Discard::Verify(VerifyFailure::Identity { field, .. })) => {
            assert_eq!(field, IdentityField::Workflow)
        }
        other => panic!("expected the named identity refusal, got {other:?}"),
    }
}

#[test]
fn the_sealed_token_answers_its_parts_to_the_module() {
    // The accessors are the only way in to the token's parts, and the
    // token answers exactly what the verifier put in.
    let bytes = list_bytes_of(7);
    let list = parse(&bytes).expect("the fixture parses");
    let token = Verified::for_fixture(list.clone(), 7, signer());
    assert_eq!(token.list(), &list);
    assert_eq!(token.serial(), 7);
    assert_eq!(token.signer(), &signer());
}

#[test]
fn a_lower_serial_is_discarded() {
    let accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    let out = accept_candidate(
        &accepted,
        accepted_outcome(&list_bytes_of(6)),
        &"c".repeat(64),
        now(),
    );
    assert_eq!(out, Err(Discard::SerialLower { got: 6, want: 7 }));
    // The same serial is allowed: a candidate is accepted when its serial
    // is at least the accepted one. Its bytes are the accepted list's:
    // the digest the edge computed for them is what the equal serial
    // answers with.
    let same = accept_candidate(
        &accepted,
        accepted_outcome(&list_bytes_of(7)),
        accepted.digest(),
        now(),
    );
    assert!(same.is_ok());
}

/// The companion of the lower serial law: the floor of 4.1 is "at
/// least", not "greater than". A candidate at exactly the accepted
/// serial, over the accepted list's own bytes, is accepted, and the
/// merged record keeps that serial. A candidate above the floor keeps
/// its own serial: the equal case alone cannot tell which serial is
/// kept, both answers are 7 there. The serial of the release's default
/// file rises with every change to the file by the discipline of the
/// file's maker: the reader alone sees one file at a time and cannot
/// hold a rise across two of them.
#[test]
fn an_equal_serial_at_the_same_bytes_is_accepted_at_least_not_greater() {
    let accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    // The accepted list's own digest: the same list, again, at its own
    // serial.
    let next = accept_candidate(
        &accepted,
        accepted_outcome(&list_bytes_of(7)),
        accepted.digest(),
        now(),
    )
    .expect("a candidate at the accepted serial is at least it");
    assert_eq!(next.serial, 7, "the accept keeps the serial it was given");
    // Above the floor the answer is not in doubt: the merge keeps the
    // candidate's serial, not the accepted one.
    let above = accept_candidate(
        &accepted,
        accepted_outcome(&list_bytes_of(9)),
        &"c".repeat(64),
        now(),
    )
    .expect("9 is above the floor of 7");
    assert_eq!(above.serial, 9, "the merge keeps the candidate serial");
}

/// The floor is "at least" over the accepted list's own bytes, not over
/// any bytes: a validly signed candidate at the accepted serial whose
/// bytes differ is one serial signed over two lists, and is refused.
/// The refusal names the equal serial and both digests. Bytes to digest
/// is the edge's contract, and core keys on the supplied digest: the law
/// supplies one the edge would compute for other bytes.
#[test]
fn an_equal_serial_with_other_bytes_is_refused() {
    let accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    // One plugin row renamed: different bytes at the same serial, the
    // port still signing it.
    let changed = String::from_utf8(fixture_list(7))
        .expect("utf8")
        .replace("review-old", "review-new");
    let out = accept_candidate(
        &accepted,
        accepted_outcome(changed.as_bytes()),
        &"c".repeat(64),
        now(),
    );
    match out {
        Err(Discard::SerialEqualBytesDiffer { serial, got, want }) => {
            assert_eq!(serial, 7, "the equal serial is named");
            assert_eq!(got, "c".repeat(64), "the candidate digest is named");
            assert_eq!(want, accepted.digest(), "the accepted digest is named");
        }
        other => panic!("expected the refusal of the equal serial, got {other:?}"),
    }
}

/// The twin of the accept law in the auto-approval gate: a validly
/// signed candidate at the accepted serial whose bytes differ is one
/// serial signed over two lists, and the gate must refuse it too. It
/// can never auto-approve a pin from bytes the accept rule would
/// discard.
#[test]
fn auto_approval_refuses_an_equal_serial_with_other_bytes() {
    let accepted = record_with(Vec::new(), Vec::new());
    // One plugin row renamed: different bytes at the same serial, the
    // port still signing them, and a digest the edge would compute for
    // bytes other than the accepted list's.
    let changed = String::from_utf8(fixture_list(7))
        .expect("utf8")
        .replace("review-old", "review-new");
    let fake = Fake(accepted_outcome(changed.as_bytes()));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: changed.as_bytes(),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &"c".repeat(64),
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(
        out,
        AutoApproval::Refused(AutoApprovalRefusal::SerialEqualBytesDiffer {
            serial: 7,
            got: "c".repeat(64),
            want: accepted.digest().to_string(),
        })
    );
}

/// The equal case with the identical list keeps answering as it does
/// today: the accepted list, again, at its own serial re-verifies and
/// approves its pin.
#[test]
fn auto_approval_re_verifies_the_accepted_list_at_its_own_serial() {
    let accepted = record_with(Vec::new(), Vec::new());
    let fake = Fake(accepted_outcome(&list_bytes_of(7)));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &list_bytes_of(7),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &accepted.digest,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(
        out,
        AutoApproval::Approved {
            serial: 7,
            commit: COMMIT.to_string(),
            dist_sha256: HASH.to_string(),
        }
    );
}

#[test]
fn an_accept_keeps_what_runs_and_merges_revocations() {
    let accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    // The candidate revokes the older row.
    let s = list_json(
        8,
        "2026-12-31T00:00:00Z",
        &[
            row_json(
                "review",
                "vetted",
                Some(&entry_json(COMMIT, &["view", "menu"], &plugin_world())),
            ),
            row_json(
                "review-old",
                "revoked",
                Some(&entry_json(
                    "1111111111111111111111111111111111111111",
                    &["view"],
                    &plugin_world(),
                )),
            ),
        ],
    );
    let outcome = VerifyOutcome::Accepted(Verified::for_fixture(
        parse(s.as_bytes()).expect("fixture"),
        8,
        signer(),
    ));
    let next = accept_candidate(&accepted, outcome, &"c".repeat(64), now())
        .expect("serial 8 is at least 7");
    assert_eq!(next.serial, 8);
    assert_eq!(next.digest, "c".repeat(64));
    assert_eq!(next.last_fetch, now().0);
    assert_eq!(next.actives, accepted.actives, "an accept moves nothing");
    assert!(next.is_revoked(
        "tehas-app/tehas-plugin-review",
        "1111111111111111111111111111111111111111"
    ));
    // A restore of an older state that dropped the row keeps it revoked:
    // revocations merge, never drop. The restored list sits above the
    // floor: an equal serial over other bytes is the refusal's own case.
    let again = accept_candidate(
        &next,
        accepted_outcome(&list_bytes_of(9)),
        &"d".repeat(64),
        now(),
    )
    .expect("9 is above the floor of 8");
    assert_eq!(again.revocations.len(), 1, "the revocation stays");
    assert_eq!(again.revocations[0].reason.as_deref(), Some("withdrawn"));
}

#[test]
fn an_expired_list_holds_nothing_and_turns_off_new_approvals() {
    let mut accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    accepted.expires = 1_000_000; // long past
    assert!(!accepted.auto_approvable(after_expiry()));
    // It never holds what runs: the active commit still answers.
    assert!(accepted.active("review").is_some());
    // The list itself is still in force for what is approved; its age is
    // its own and never a hold.
    let stale_free = accepted.clone();
    assert_eq!(stale_free.stale(Now(1_000_001)), None);
}

#[test]
fn a_stale_list_warns_and_holds_nothing() {
    let mut accepted = record_with(Vec::new(), vec![active("review", COMMIT)]);
    accepted.last_fetch = now().0 - (STALE_AFTER + 60);
    assert_eq!(accepted.stale(now()), Some(STALE_AFTER + 60));
    assert!(accepted.auto_approvable(now()));
    assert!(accepted.active("review").is_some());
    // Weeks of signing time are not the age: 4.1 measures from the host's
    // last fetch, which the record keeps.
    accepted.last_fetch = now().0;
    assert_eq!(accepted.stale(now()), None);
}

// ---- which entry runs, the one rule of 4.1 ----

#[test]
fn a_revoked_commit_stops_at_once_and_the_newest_survivor_runs() {
    let list = parse(&fixture_list(8)).expect("fixture");
    let revoked_commit = |_: &str, c: &str| c == COMMIT;
    // Within the tick, the read of the accepted state says it: the revoked
    // commit never comes back, and the newest non-revoked entry runs.
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string(), "menu".to_string()],
        },
        &revoked_commit,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    // The only vetted row of "review" is the revoked one: the plugin
    // holds, named. The list keeps one row per plugin; what ran before
    // lives in the accepted record, where the offline restart law reads
    // it.
    assert_eq!(out, Err(HoldReason::AllRevoked));
    // A different plugin of the same list is untouched by the revocation.
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review-old",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string()],
        },
        &revoked_commit,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    let run = out.expect("the other plugin still runs");
    assert_eq!(run.commit, "1111111111111111111111111111111111111111");
    assert_eq!(run.source, EntrySource::List);
}

#[test]
fn a_revoked_adapter_falls_back_to_the_default_and_holds_when_none() {
    let entry = |commit: &str| Entry {
        repo: "tehas-app/tehas-plugin-github".to_string(),
        commit: commit.to_string(),
        version: VERSION.to_string(),
        dist_sha256: HASH.to_string(),
        manifest_sha256: HASH.to_string(),
        routes_sha256: Some(HASH.to_string()),
        vendor: BTreeMap::new(),
        wasm: BTreeMap::new(),
        external: None,
        origins: Some(vec![Origin {
            id: "github".to_string(),
            host: "crates.io".to_string(),
            credential: true,
        }]),
        label: None,
        operations: None,
        reach: None,
        docs: None,
        git_root: None,
        container_hosts: None,
        kit_sha256: None,
        kit_names: None,
        token_shapes: None,
        settle_seconds: None,
        grants: vec![],
        policy: adapter_world(),
        tests: "passed".to_string(),
        blessed: true,
        state: Word::Vetted,
        at: "2026-12-01T00:00:00Z".to_string(),
        by: "vet.yml".to_string(),
        refusal: None,
    };
    let defaults = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: "github".to_string(),
            list_serial: 1,
            expires: None,
            entry: entry("3333333333333333333333333333333333333333"),
        }],
    };
    let list_s = list_json(
        8,
        "2026-12-31T00:00:00Z",
        &[row_json(
            "github",
            "vetted",
            Some(&entry_json_adapter(COMMIT)),
        )],
    );
    let list = parse(list_s.as_bytes()).expect("fixture");
    let revoked_pin = |_: &str, c: &str| c == COMMIT;
    // A blessed adapter runs its default; its list entry never replaces
    // it on its own (4.1 order, 10.8).
    let run = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults,
            plugin: "github",
            blessed: true,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    )
    .expect("the default runs");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
    // A revocation applies at once: the revoked adapter falls back to the
    // newest non-revoked entry the host has, the release's default
    // included.
    let run = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults,
            plugin: "github",
            blessed: true,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &revoked_pin,
        &supports_all,
        &AcceptedRecord::initial(),
    )
    .expect("the default still runs");
    assert_eq!(run.commit, "3333333333333333333333333333333333333333");
    // A default naming a known revoked commit is not run: with the
    // default revoked too, nothing is left and the hold names it.
    let revoked_default =
        |_: &str, c: &str| c == COMMIT || c == "3333333333333333333333333333333333333333";
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults,
            plugin: "github",
            blessed: true,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &revoked_default,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    assert_eq!(out, Err(HoldReason::AllRevoked));
    // The entry shape: an adapter's default entry parses under the same
    // rules as the list's own.
    assert_eq!(entry(COMMIT).policy, adapter_world());
}

/// The shipped `api/plugins-default`, as it is, runs the adapter it
/// names on the path that picks the entry to run: no manifest compare
/// and no auto approval check stands between the file and this call, so
/// its pre-release version is no reason to hold.
#[test]
fn the_shipped_default_entry_admits_the_adapter_it_runs_by() {
    let d = parse_defaults(api("plugins-default").to_string().as_bytes())
        .expect("the shipped default entries parse");
    assert_eq!(d.entries.len(), 1, "the release ships one entry");
    let text = std::fs::read_to_string(format!(
        "{}/../../api/plugins-blessed",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("the release carries api/plugins-blessed");
    let blessing = Blessing::from_list(&text).expect("the blessed list parses");
    let list: VettedList = serde_json::from_value(json!({
        "api": 1, "serial": 1, "expires": "2027-01-01T00:00:00Z", "plugins": []
    }))
    .expect("an empty list");
    let grants: Vec<String> = Vec::new();
    let pins = pins_empty();
    let answer = answer_for(&d.entries[0].entry.repo, "1473691140");
    let case = WhichCase::with_blessing(
        &list,
        &d,
        "github",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(
        case.blessed,
        "the shipped entry carries the mark the release names"
    );
    let run = which_entry(
        &case,
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    )
    .expect("the shipped entry admits the adapter, it does not refuse it");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
    assert_eq!(run.commit, d.entries[0].entry.commit);
}

/// A host that comes from 2.2 holds v2.0.2 of the adapter as taken, by the
/// entry 2.2 shipped, in the old form: no settle time and no grant of the
/// lend. The release's own entry runs there: it is a later release, so its
/// new fields and grants are no growth of the old one.
#[test]
fn a_host_from_2_2_runs_the_releases_entry_of_the_new_form() {
    const WAS: &str = "826f6ac0a6328b055e66ad7033f31087038d0e1e";
    let shipped = parse_defaults(api("plugins-default").to_string().as_bytes())
        .expect("the shipped default entries parse");
    let new = &shipped.entries[0].entry;
    assert_eq!(new.settle_seconds, Some(60), "the entry is of the new form");
    let mut old = new.clone();
    old.version = "2.0.2".to_string();
    old.commit = WAS.to_string();
    old.settle_seconds = None;
    for row in &mut old.reach.as_mut().expect("a reach").exact {
        if let Some(grants) = row.grants.as_mut() {
            grants.remove("cycle-lend");
        }
    }
    let empty: VettedList = serde_json::from_value(json!({
        "api": 1, "serial": 8, "expires": "2027-01-01T00:00:00Z", "plugins": []
    }))
    .expect("an empty list");
    let mut first = accept(&record_with(Vec::new(), Vec::new()), &empty);
    first.releases.push(Release {
        plugin: "github".to_string(),
        repo: old.repo.clone(),
        version: old.version.clone(),
        commit: old.commit.clone(),
        grants: old.grants.clone(),
        binds: true,
        taken: true,
    });
    let run = which_entry(
        &WhichCase {
            list: &empty,
            defaults: &shipped,
            plugin: "github",
            blessed: true,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &first,
    )
    .expect("the release's entry runs");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
    assert_eq!(run.commit, new.commit);
    assert_ne!(run.commit, WAS);
}

/// The shipped `api/plugins-default` names, for the adapter it runs,
/// the label a person sees: one to twenty four characters, no control or
/// hidden character, none of the markup characters. Nothing calls the
/// reader of the label on the path that picks the entry yet; this law is
/// what makes the compiled entry answer to it.
#[test]
fn the_shipped_default_entry_names_a_label_the_reader_accepts() {
    let d = parse_defaults(api("plugins-default").to_string().as_bytes())
        .expect("the shipped default entries parse");
    let label = d.entries[0]
        .entry
        .label
        .as_deref()
        .expect("the shipped entry names its label");
    assert!(
        is_label(label),
        "the shipped entry's label is refused: it must be one to twenty \
         four characters, no control or hidden character, none of the \
         markup characters"
    );
}

fn entry_json_adapter(commit: &str) -> String {
    let mut s = entry_json(commit, &[], &adapter_world());
    s = s.replace("\"blessed\":false", "\"blessed\":true");
    s
}

#[test]
fn the_admin_pin_runs_while_not_revoked_and_of_the_vetted_repository() {
    let list = parse(&fixture_list(8)).expect("fixture");
    let mut pins = pins_empty();
    pins.insert(
        "review".to_string(),
        Some(Pin {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            commit: COMMIT.to_string(),
            dist_sha256: HASH.to_string(),
        }),
    );
    let run = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: true,
            pins: &pins,
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    )
    .expect("the pin runs");
    assert_eq!(run.source, EntrySource::AdminPin);
    // A revoked pin is not run, and nothing else is left for a blessed
    // plugin without a default: hold, every candidate revoked (R10).
    let revoked_pin = |_: &str, c: &str| c == COMMIT;
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: true,
            pins: &pins,
            grants_given: &[],
        },
        &revoked_pin,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    assert_eq!(out, Err(HoldReason::AllRevoked));
    // A pin the vetted entries do not name is no pin: nothing of the pin
    // runs.
    let mut pins = pins_empty();
    pins.insert(
        "review".to_string(),
        Some(Pin {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            commit: "4444444444444444444444444444444444444444".to_string(),
            dist_sha256: HASH.to_string(),
        }),
    );
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: true,
            pins: &pins,
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    assert_eq!(out, Err(HoldReason::NoEntry));
}

#[test]
fn the_narrower_commit_runs_at_once_and_growth_waits_for_the_admin() {
    // A vetted entry whose grants fit what the factory gave runs at
    // once; one that asks beyond them waits, named (part 4: growth
    // waits for the admin, the last fitting commit keeps running from
    // the record).
    let narrow = list_json(
        8,
        "2026-12-31T00:00:00Z",
        &[row_json(
            "review",
            "vetted",
            Some(&entry_json(COMMIT, &["view"], &plugin_world())),
        )],
    );
    let list = parse(narrow.as_bytes()).expect("fixture");
    let run = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string(), "menu".to_string()],
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    )
    .expect("the narrower entry runs");
    assert_eq!(run.commit, COMMIT);
    // Nothing fits at all: the hold names the grants beyond.
    let list = parse(&fixture_list(8)).expect("fixture");
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    assert_eq!(
        out,
        Err(HoldReason::GrantsBeyond(vec![
            "view".to_string(),
            "menu".to_string()
        ]))
    );
    // An unsupported world holds, named.
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string(), "menu".to_string()],
        },
        &no_revocations,
        &|p: &Policy| p.minor > 5,
        &AcceptedRecord::initial(),
    );
    assert_eq!(out, Err(HoldReason::UnsupportedWorld(plugin_world())));
    // No entry at all.
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "nothing",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    );
    assert_eq!(out, Err(HoldReason::NoEntry));
}

// ---- the blessed source, and the seam that asks it ----

/// The numeric repository id of the plugin repository, as
/// `api/plugins-blessed` would name it.
const BLESSED_ID: &str = "987654321";

/// Another numeric repository id, named by no list.
const OTHER_ID: &str = "1122334455";

/// The repository the fixture entries name, owner and name.
const REVIEW_REPO: &str = "tehas-app/tehas-plugin-review";

/// The code host's answer to the gate's repository read, as the code
/// host writes it: the numeric id is `id`, beside fields the reader
/// never takes an id from, the `node_id` among them.
fn code_host_json(asked: &str, id: &str) -> String {
    format!("{{\"id\":{id},\"node_id\":\"R_kgDOAbCdEf\",\"name\":\"plugin\",\"full_name\":\"{asked}\"}}")
}

/// What the gate holds after asking the code host for `asked`: the
/// answer read through the one constructor.
fn answer_for(asked: &str, id: &str) -> RepositoryAnswer {
    RepositoryAnswer::from_code_host(asked, &code_host_json(asked, id)).expect("fixture answer")
}

/// The list of one plugin whose vetted entry carries the blessed mark,
/// with the release default of the same entry: what a first-party
/// blessed plugin looks like to the host.
fn blessed_fixture() -> (VettedList, Defaults) {
    let marked = entry_json(COMMIT, &["view", "menu"], &plugin_world())
        .replace("\"blessed\":false", "\"blessed\":true");
    let list = parse(
        list_json(
            8,
            "2026-12-31T00:00:00Z",
            &[row_json("review", "vetted", Some(&marked))],
        )
        .as_bytes(),
    )
    .expect("fixture");
    let defaults = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: "review".to_string(),
            list_serial: 8,
            expires: None,
            entry: list.plugins[0].vetted.clone().expect("vetted"),
        }],
    };
    (list, defaults)
}

fn grants_view_menu() -> Vec<String> {
    vec!["view".to_string(), "menu".to_string()]
}

/// The gate path's one call, through the seam: the case comes from the
/// source, never from a written `blessed`.
fn run_at_seam(
    list: &VettedList,
    defaults: &Defaults,
    plugin: &str,
    repository: Option<&RepositoryAnswer>,
    blessing: &Blessing,
) -> Result<Running, HoldReason> {
    let pins = pins_empty();
    let grants = grants_view_menu();
    let case =
        WhichCase::with_blessing(list, defaults, plugin, repository, &pins, &grants, blessing);
    which_entry(
        &case,
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    )
}

#[test]
fn blessed_only_for_a_listed_immutable_id() {
    let (list, defaults) = blessed_fixture();
    let blessing =
        Blessing::from_list(&format!("# the release's list\n\n{BLESSED_ID}\n")).expect("fixture");
    let answer = answer_for(REVIEW_REPO, BLESSED_ID);
    let pins = pins_empty();
    let grants = grants_view_menu();
    let case = WhichCase::with_blessing(
        &list,
        &defaults,
        "review",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(case.blessed, "the seam answers from the source");
    // The named repository runs the blessed path: the release default,
    // and its list entry never replaces it on its own.
    let run = run_at_seam(&list, &defaults, "review", Some(&answer), &blessing)
        .expect("the default runs");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
    // The id of another repository: the mark is taken for nobody, the
    // ordinary path answers and runs the list entry.
    let other = answer_for(REVIEW_REPO, OTHER_ID);
    let run = run_at_seam(&list, &defaults, "review", Some(&other), &blessing)
        .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    // No id known is the same answer: fail closed.
    let run =
        run_at_seam(&list, &defaults, "review", None, &blessing).expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
}

/// The seam's caller reads the answer's own words: the repository it was
/// asked for, and the numeric id the code host answered for that
/// repository. The accessors answer only what
/// [`RepositoryAnswer::from_code_host`] tied together: the asked name is
/// the one the caller asked and the code host confirmed, and the id is
/// the numeric answer, never the `node_id` the fixture's answer also
/// carries. A caller cannot point either at another repository or
/// another id: the fields stay private.
#[test]
fn the_answer_keeps_its_repository_and_its_answered_id_for_its_caller() {
    let answer = answer_for(REVIEW_REPO, BLESSED_ID);
    assert_eq!(answer.asked(), REVIEW_REPO);
    assert_eq!(answer.id(), BLESSED_ID);
    // Another repository, another answer: each keeps its own pair.
    let other_repo = "someone-else/plugin-review";
    let other = answer_for(other_repo, OTHER_ID);
    assert_eq!(other.asked(), other_repo);
    assert_eq!(other.id(), OTHER_ID);
    assert_ne!(answer.id(), other.id(), "the id answers its own repository");
}

#[test]
fn a_renamed_or_moved_repository_keeps_its_id_and_stays_blessed() {
    // The file names ids, never owner and name: the entry carries
    // the new owner and name, as the code host now answers them, under
    // the same id, and the answer does not move.
    let marked = entry_json(COMMIT, &["view", "menu"], &plugin_world())
        .replace("\"blessed\":false", "\"blessed\":true")
        .replace(
            "tehas-app/tehas-plugin-review",
            "someone-else/plugin-review",
        );
    let list = parse(
        list_json(
            8,
            "2026-12-31T00:00:00Z",
            &[row_json("review", "vetted", Some(&marked))],
        )
        .as_bytes(),
    )
    .expect("fixture");
    let defaults = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: "review".to_string(),
            list_serial: 8,
            expires: None,
            entry: list.plugins[0].vetted.clone().expect("vetted"),
        }],
    };
    let blessing = Blessing::from_list(BLESSED_ID).expect("fixture");
    // The gate asks the code host for the name the entry carries, and
    // the code host answers that name and the same id.
    let answer = answer_for("someone-else/plugin-review", BLESSED_ID);
    let run = run_at_seam(&list, &defaults, "review", Some(&answer), &blessing)
        .expect("the renamed repository still runs its default");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
}

#[test]
fn an_unmarked_entry_is_never_blessed_however_the_file_names_it() {
    let list = parse(&fixture_list(8)).expect("fixture");
    let blessing = Blessing::from_list(BLESSED_ID).expect("fixture");
    let answer = answer_for(REVIEW_REPO, BLESSED_ID);
    // review-old is unmarked; the file names an id all the same.
    let run = run_at_seam(
        &list,
        &defaults_none(),
        "review-old",
        Some(&answer),
        &blessing,
    )
    .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    let pins = pins_empty();
    let grants = vec!["view".to_string()];
    let no_defaults = defaults_none();
    let case = WhichCase::with_blessing(
        &list,
        &no_defaults,
        "review-old",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(!case.blessed);
}

#[test]
fn entries_that_disagree_on_the_mark_bless_nothing() {
    let (marked_list, marked_defaults) = blessed_fixture();
    let unmarked = parse(&fixture_list(8)).expect("fixture");
    let unmarked_entry = unmarked.plugins[0].vetted.clone().expect("vetted");
    let unmarked_defaults = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: "review".to_string(),
            list_serial: 8,
            expires: None,
            entry: unmarked_entry,
        }],
    };
    let blessing = Blessing::from_list(BLESSED_ID).expect("fixture");
    let answer = answer_for(REVIEW_REPO, BLESSED_ID);
    let pins = pins_empty();
    let grants = grants_view_menu();
    let case = WhichCase::with_blessing(
        &unmarked,
        &marked_defaults,
        "review",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(!case.blessed, "the list says no, the default says yes");
    let case = WhichCase::with_blessing(
        &marked_list,
        &unmarked_defaults,
        "review",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(!case.blessed, "the list says yes, the default says no");
}

#[test]
fn an_absent_file_blesses_nobody() {
    let (list, defaults) = blessed_fixture();
    // The host with no gate file holds none: the marked entry blesses
    // nothing on its own.
    let answer = answer_for(REVIEW_REPO, BLESSED_ID);
    let run = run_at_seam(&list, &defaults, "review", Some(&answer), &Blessing::none())
        .expect("the list entry runs, not blessed");
    assert_eq!(run.source, EntrySource::List);
    // An empty file says the same as an absent one, and parses.
    let empty = Blessing::from_list("").expect("an empty file parses");
    assert!(!empty.names(BLESSED_ID));
}

#[test]
fn a_malformed_file_refuses_the_file_whole() {
    // A bad line below good ids refuses the whole file, naming the
    // line, so the edge holds none and nothing above it blesses.
    let text = format!("{BLESSED_ID}\n# a comment\nR kg DO own ed\n");
    let err = Blessing::from_list(&text).expect_err("a space is no id");
    assert!(err.contains("line 3"), "{err}");
    for bad in ["owner/name", "R_kg/DO", "R_kg;DO", &"1".repeat(65)] {
        assert!(
            Blessing::from_list(bad).is_err(),
            "the file names {bad} as a blessed repository"
        );
    }
}

#[test]
fn a_byte_order_mark_at_the_start_refuses_the_file_by_name() {
    // A release file saved with a byte order mark blesses nobody, and
    // the refusal names the mark, so it does not fail in silence.
    let err = Blessing::from_list(&format!("\u{feff}{BLESSED_ID}\n"))
        .expect_err("a byte order mark refuses the file");
    assert!(err.contains("byte order mark"), "{err}");
}

#[test]
fn a_line_padded_with_other_whitespace_is_malformed() {
    // The reader trims ASCII whitespace only: any other whitespace is
    // content, and content that is no id refuses the file whole. A
    // padded id blesses nobody rather than blessing a near miss.
    for bad in [
        format!("{BLESSED_ID}\u{a0}"),
        format!("\u{2003}{BLESSED_ID}"),
        "1\u{a0}22".to_string(),
    ] {
        assert!(
            Blessing::from_list(&bad).is_err(),
            "the file names {bad:?} as a blessed repository"
        );
    }
}

#[test]
fn the_reader_keeps_one_id_per_line_and_skips_comments_and_blanks() {
    let text = format!("# the release's blessed list\n\n  \n# another comment\n{BLESSED_ID}\n{OTHER_ID}\n{BLESSED_ID}\n");
    let blessing = Blessing::from_list(&text).expect("the fixture file");
    assert!(blessing.names(BLESSED_ID));
    assert!(blessing.names(OTHER_ID));
    assert!(!blessing.names("5544332211"));
}

// ---- the code host's answer: the id of the repository the entry names ----

/// Another repository, and the numeric id the code host answers for it.
const OTHER_REPO: &str = "tehas-app/tehas-plugin-other";
const OTHER_REPO_ID: &str = "2233445566";

#[test]
fn an_entry_naming_one_repository_with_the_id_of_another_is_not_blessed() {
    // Every entry is marked and names the review repository; the list
    // names the id of another repository, and the gate holds the code
    // host's answer for that other one. The id is real and listed, but
    // it is not the id of the repository the entries name.
    let (list, defaults) = blessed_fixture();
    assert!(list.plugins[0].vetted.as_ref().expect("vetted").blessed);
    assert!(defaults.entries.iter().all(|d| d.entry.blessed));
    let blessing = Blessing::from_list(OTHER_REPO_ID).expect("fixture");
    let answer = answer_for(OTHER_REPO, OTHER_REPO_ID);
    let pins = pins_empty();
    let grants = grants_view_menu();
    let case = WhichCase::with_blessing(
        &list,
        &defaults,
        "review",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(
        !case.blessed,
        "the id of another repository blesses nothing"
    );
    let run = run_at_seam(&list, &defaults, "review", Some(&answer), &blessing)
        .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
}

#[test]
fn a_default_naming_another_repository_than_the_list_entry_blesses_nothing() {
    // The list entry names the review repository and the release
    // default names another; both carry the mark, and the list names
    // the review repository's id.
    let (list, mut defaults) = blessed_fixture();
    defaults.entries[0].entry.repo = OTHER_REPO.to_string();
    let blessing =
        Blessing::from_list(&format!("{BLESSED_ID}\n{OTHER_REPO_ID}\n")).expect("fixture");
    let pins = pins_empty();
    let grants = grants_view_menu();
    for answer in [
        answer_for(REVIEW_REPO, BLESSED_ID),
        answer_for(OTHER_REPO, OTHER_REPO_ID),
    ] {
        let case = WhichCase::with_blessing(
            &list,
            &defaults,
            "review",
            Some(&answer),
            &pins,
            &grants,
            &blessing,
        );
        assert!(
            !case.blessed,
            "entries naming two repositories bless nothing, asked for {}",
            answer.asked
        );
    }
    let answer = answer_for(REVIEW_REPO, BLESSED_ID);
    let run = run_at_seam(&list, &defaults, "review", Some(&answer), &blessing)
        .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
}

/// The refusal of an answer the code host gave for another spelling
/// than the one asked: both spellings, so an operator can write the
/// entry as the code host answers it.
fn another_name(host: &str, entry: &str) -> String {
    format!(
        "the code host's answer names the repository {host:?}, the entry {entry:?}: \
         an entry names its repository as the code host answers it"
    )
}

#[test]
fn the_matching_code_host_answer_is_taken() {
    // The code host's own full_name is the name asked, byte for byte:
    // the id is the number it answers as id.
    let answer =
        RepositoryAnswer::from_code_host(REVIEW_REPO, &code_host_json(REVIEW_REPO, BLESSED_ID))
            .expect("a whole answer");
    assert_eq!(answer.id, BLESSED_ID);
    assert_eq!(answer.asked, REVIEW_REPO);
}

#[test]
fn a_code_host_answer_for_another_repository_is_refused_naming_both() {
    // Another repository's answer, and a renamed repository's: the code
    // host follows the old name and answers with the new one, so an
    // entry still written with the old name blesses nothing.
    for host in ["someone-else/elsewhere", "tehas-app/tehas-plugin-review-2"] {
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &code_host_json(host, BLESSED_ID))
            .expect_err("an answer for another repository");
        assert_eq!(err, another_name(host, REVIEW_REPO));
    }
}

#[test]
fn a_code_host_answer_in_another_case_is_refused_naming_both() {
    // The code host matches names in any case and answers its own
    // spelling: the entry must be written as the code host answers it.
    for host in [
        "Tehas-App/tehas-plugin-review",
        "tehas-app/Tehas-Plugin-Review",
    ] {
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &code_host_json(host, BLESSED_ID))
            .expect_err("an answer in another case");
        assert_eq!(err, another_name(host, REVIEW_REPO));
    }
}

#[test]
fn a_code_host_answer_with_no_full_name_is_refused() {
    let err = RepositoryAnswer::from_code_host(
        REVIEW_REPO,
        &format!("{{\"id\":{BLESSED_ID},\"name\":\"plugin\"}}"),
    )
    .expect_err("an answer with no full_name");
    assert_eq!(err, "the code host's answer has no full_name");
    // A full_name that is no name at all is refused the same way, naming it.
    for (full_name, shown) in [
        ("null", "null"),
        ("1296269", "1296269"),
        (
            "[\"tehas-app/tehas-plugin-review\"]",
            "[\"tehas-app/tehas-plugin-review\"]",
        ),
    ] {
        let json = format!("{{\"id\":{BLESSED_ID},\"full_name\":{full_name}}}");
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &json)
            .expect_err("a full_name that is no name");
        assert_eq!(
            err,
            format!("the code host's answer's full_name is no name: {shown}")
        );
    }
}

#[test]
fn a_field_named_twice_in_the_code_host_answer_is_refused() {
    // Never the last one wins: an answer naming id or full_name twice
    // is refused, even when both say the same.
    for (json, field) in [
        (
            format!(
                "{{\"id\":1296269,\"id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\"}}"
            ),
            "id",
        ),
        (
            format!(
                "{{\"id\":{BLESSED_ID},\"id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\"}}"
            ),
            "id",
        ),
        (
            format!(
                "{{\"id\":{BLESSED_ID},\"full_name\":\"someone-else/elsewhere\",\"full_name\":\"{REVIEW_REPO}\"}}"
            ),
            "full_name",
        ),
        (
            format!(
                "{{\"id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\",\"full\\u005fname\":\"{REVIEW_REPO}\"}}"
            ),
            "full_name",
        ),
    ] {
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &json)
            .expect_err("a field named twice");
        assert!(
            err.starts_with(&format!(
                "the code host's answer names a field twice: duplicate field `{field}`"
            )),
            "{err}"
        );
    }
}

#[test]
fn any_key_named_twice_at_any_depth_is_refused_naming_it() {
    // Keys the reader passes over are held to it too: at the top, an
    // object named twice, and a key twice in an object nested in the
    // answer or in an array of it.
    let whole = format!("\"id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\"");
    for (json, key) in [
        (format!("{{\"id\":1,\"id\":2,{whole}}}"), "id"),
        (
            format!("{{\"owner\":{{}},{whole},\"owner\":{{}}}}"),
            "owner",
        ),
        (
            format!("{{{whole},\"owner\":{{\"login\":\"a\",\"login\":\"b\"}}}}"),
            "login",
        ),
        (
            format!("{{{whole},\"topics\":[1,{{\"k\":{{\"k\":1,\"k\":2}}}}]}}"),
            "k",
        ),
    ] {
        let err =
            RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect_err("a key named twice");
        assert!(
            err.starts_with(&format!(
                "the code host's answer names a field twice: duplicate field `{key}`"
            )),
            "{err}"
        );
    }
}

#[test]
fn one_key_in_two_objects_is_no_key_named_twice() {
    let json = format!(
        "{{\"id\":{BLESSED_ID},\"node_id\":\"R_kgDOAbCdEf\",\"full_name\":\"{REVIEW_REPO}\",\
         \"owner\":{{\"id\":2,\"node_id\":\"O_x\"}},\"parent\":{{\"owner\":{{\"id\":3}}}}}}"
    );
    let answer = RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect("a whole answer");
    assert_eq!(answer.id, BLESSED_ID);
}

#[test]
fn an_answer_nested_past_the_parse_limit_is_refused() {
    let deep = format!(
        "{{\"id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\",\"x\":{}{}}}",
        "[".repeat(200),
        "]".repeat(200)
    );
    let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &deep).expect_err("too deep");
    assert!(
        err.starts_with("the code host's answer does not parse: recursion limit exceeded"),
        "{err}"
    );
}

#[test]
fn an_id_that_is_no_numeric_repository_id_is_refused_naming_it() {
    // The id is the number the code host answers in `id`: a string, a
    // float, a negative number and zero are no id, the refusal showing
    // the answer's value. Zero-padded text is impossible in JSON.
    for (id, shown) in [
        ("\"987654321\"", "\"987654321\""),
        ("987654321.0", "987654321.0"),
        ("-1468331042", "-1468331042"),
        ("0", "0"),
        ("null", "null"),
        ("[987654321]", "[987654321]"),
        ("{\"id\":987654321}", "{\"id\":987654321}"),
    ] {
        let json = format!("{{\"id\":{id},\"full_name\":\"{REVIEW_REPO}\"}}");
        let err =
            RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect_err("an id that is no id");
        assert_eq!(
            err,
            format!("the code host's answer's id is no numeric repository id: {shown}")
        );
    }
    // Past twenty digits there is no integer to render: refused too.
    let json = format!(
        "{{\"id\":{},\"full_name\":\"{REVIEW_REPO}\"}}",
        "1".repeat(21)
    );
    let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect_err("21 digits");
    assert!(
        err.starts_with("the code host's answer's id is no numeric repository id:"),
        "{err}"
    );
}

#[test]
fn a_listed_node_id_is_never_read_as_the_id() {
    // The answer carries the listed number in `node_id` and another
    // number in `id`: the id is taken from `id`, so the plugin runs the
    // ordinary path, not the blessed one.
    let json = format!(
        "{{\"id\":{OTHER_ID},\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\"}}"
    );
    let answer = RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect("a whole answer");
    assert_eq!(answer.id, OTHER_ID);
    let (list, defaults) = blessed_fixture();
    let blessing = Blessing::from_list(BLESSED_ID).expect("fixture");
    let run = run_at_seam(&list, &defaults, "review", Some(&answer), &blessing)
        .expect("the list entry runs, not blessed");
    assert_eq!(run.source, EntrySource::List);
}

#[test]
fn the_code_host_answer_is_read_whole_or_refused() {
    // No id: a number under any other field is never taken.
    for json in [
        "{}".to_string(),
        format!("{{\"node_id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\"}}"),
        format!("{{\"repository_id\":{BLESSED_ID},\"full_name\":\"{REVIEW_REPO}\"}}"),
    ] {
        let err =
            RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect_err("an answer with no id");
        assert_eq!(err, "the code host's answer has no id");
    }
    // The answer not an object.
    for json in [
        format!("[{}]", code_host_json(REVIEW_REPO, BLESSED_ID)),
        format!("\"{BLESSED_ID}\""),
        "null".to_string(),
        "1296269".to_string(),
    ] {
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &json)
            .expect_err("an answer that is not an object");
        assert!(err.contains("not an object"), "{err}");
    }
    // An answer that is no JSON at all, or is cut short. A bare id is
    // text, not the code host's object, and is refused as not parsing.
    let whole = code_host_json(REVIEW_REPO, BLESSED_ID);
    for json in [
        "",
        "R_bare",
        &whole[..whole.len() - 1],
        &format!("{whole} {whole}"),
    ] {
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, json)
            .expect_err("an answer that does not parse");
        assert!(err.contains("answer does not parse"), "{err}");
    }
    // An asked name that is not one owner and one name.
    for asked in [
        "",
        "tehas-plugin-review",
        "/tehas-plugin-review",
        "tehas-app/",
        "tehas-app/tehas-plugin-review/extra",
        "tehas-app//tehas-plugin-review",
        "tehas app/tehas-plugin-review",
        "tehas-app/tehas-plugin-review\n",
        "tehas-app/tehas-plugin\u{a0}review",
        "./tehas-plugin-review",
        "tehas-app/..",
    ] {
        let err = RepositoryAnswer::from_code_host(asked, &code_host_json(REVIEW_REPO, BLESSED_ID))
            .expect_err("an asked name that is not owner and name");
        assert!(err.contains("repository asked"), "{err}");
    }
}

#[test]
fn no_code_host_answer_blesses_nobody() {
    // A host that cannot ask the code host holds no answer: the id is
    // listed and every entry is marked, and still nobody is blessed.
    let (list, defaults) = blessed_fixture();
    let blessing = Blessing::from_list(BLESSED_ID).expect("fixture");
    let pins = pins_empty();
    let grants = grants_view_menu();
    let case =
        WhichCase::with_blessing(&list, &defaults, "review", None, &pins, &grants, &blessing);
    assert!(!case.blessed, "no answer, no blessing");
    let run =
        run_at_seam(&list, &defaults, "review", None, &blessing).expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
}

// ---- turning one of our own plugins on gives its vetted grants ----

fn entry_of(grants: &[&str]) -> (VettedList, Entry) {
    let s = list_json(
        8,
        "2026-12-31T00:00:00Z",
        &[row_json(
            "review",
            "vetted",
            Some(&entry_json(COMMIT, grants, &plugin_world())),
        )],
    );
    let list = parse(s.as_bytes()).expect("fixture");
    let entry = list.plugins[0].vetted.as_ref().expect("vetted").clone();
    (list, entry)
}

fn run_of(list: &VettedList, plugin: &str, grants_given: &[String]) -> Result<Running, HoldReason> {
    which_entry(
        &WhichCase {
            list,
            defaults: &defaults_none(),
            plugin,
            blessed: false,
            pins: &pins_empty(),
            grants_given,
        },
        &no_revocations,
        &supports_all,
        &AcceptedRecord::initial(),
    )
}

#[test]
fn turning_on_gives_the_ordinary_grants_of_the_vetted_entry_and_it_runs() {
    let (list, entry) = entry_of(&["view", "menu", "action:run", "hook:after:change.offered"]);
    let given = grants_at_turn_on(&entry);
    assert_eq!(
        given,
        [
            "view".to_string(),
            "menu".to_string(),
            "action:run".to_string(),
            "hook:after:change.offered".to_string()
        ]
    );
    let run = run_of(&list, "review", &given).expect("the turn-on grants cover the entry");
    assert_eq!(run.commit, COMMIT);
    assert_eq!(run.source, EntrySource::List);
}

#[test]
fn a_before_hook_a_phase_and_an_answer_are_never_given_and_a_hook_after_is() {
    let (_, entry) = entry_of(&[
        "view",
        "hook:before:change.offered",
        "hook:after:change.offered",
        "phase:review",
        "answer:review",
    ]);
    let given = grants_at_turn_on(&entry);
    assert_eq!(
        given,
        ["view".to_string(), "hook:after:change.offered".to_string()],
        "the click gives the ordinary words only"
    );
    // The held families, and the words that hold for nothing. A near
    // miss like `phase:1` is no grant: grants_at_turn_on refuses it at
    // its own edge, so it needs no hold here. `issue:advisory` is
    // guard's own question, and `device:` stays reserved: neither is
    // this predicate's.
    assert!(held("hook:before:change.offered"));
    assert!(held("phase:review"));
    assert!(held("answer:review"));
    assert!(!held("hook:after:change.offered"));
    assert!(!held("view"));
    assert!(!held("model:2000"));
    assert!(!held("phase:1"));
    assert!(!held("hook:before"));
    assert!(!held("issue:advisory"));
    assert!(!held("device:camera"));
}

/// The admin's own forms of the held families, case variants and words
/// that are no grant at all ride neither the turn-on nor the held block:
/// `grant::check` refuses them, `held` holds nothing for them, and
/// `grants_at_turn_on` refuses them at its own edge. The ordinary words
/// and the well-formed held families keep behaving as tested.
#[test]
fn the_turn_on_refuses_words_that_are_no_grant_at_all() {
    let (_, entry) = entry_of(&[
        "view",
        "hook:after:change.offered",
        "answer:review",
        "hook:before:change.offered=policy",
        "phase:review=pass",
        "HOOK:after:change.offered",
        "hook:after:Change.offered",
        "not-a-grant-at-all",
    ]);
    let given = grants_at_turn_on(&entry);
    assert_eq!(
        given,
        ["view".to_string(), "hook:after:change.offered".to_string()],
        "the click gives the words the checker accepts, minus the held ones"
    );
    // Refused words are not held either, so no review lists them under
    // "needs your grant".
    assert!(!held("hook:before:change.offered=policy"));
    assert!(!held("phase:review=pass"));
    assert!(!held("HOOK:after:change.offered"));
    assert!(!held("hook:after:Change.offered"));
    assert!(!held("not-a-grant-at-all"));
    // The families keep their hold when the words read as grants, and
    // an answer grant is held as its own family says.
    assert!(held("hook:before:change.offered"));
    assert!(held("phase:review"));
    assert!(held("answer:review"));
    assert!(!held("hook:after:change.offered"));
    assert!(!held("view"));
}

#[test]
fn growth_beyond_the_vetted_entry_still_waits_for_the_admin() {
    // The turn-on recorded the older commit's grants; a newer vetted
    // commit asks one more, and that one waits for the admin (part 4:
    // growth waits for the admin, the last commit that fits keeps
    // running).
    let (list, _) = entry_of(&["view", "menu"]);
    let out = run_of(&list, "review", &["view".to_string()]);
    assert_eq!(out, Err(HoldReason::GrantsBeyond(vec!["menu".to_string()])));
    // The admin's grant moves it.
    let run = run_of(&list, "review", &["view".to_string(), "menu".to_string()])
        .expect("the wider line covers the entry");
    assert_eq!(run.commit, COMMIT);
}

#[test]
fn a_plugin_with_no_vetted_entry_gains_nothing_and_its_admin_line_still_decides() {
    let list = parse(&fixture_list(8)).expect("fixture");
    // A plugin the list does not hold has no entry, so nothing to give
    // at a turn-on: the hold names that, whatever the line gave.
    let out = run_of(&list, "outside", &["view".to_string()]);
    assert_eq!(out, Err(HoldReason::NoEntry));
    // An ordinary plugin still runs on its line alone: the entry's
    // words reach the factory through no path but the turn-on's.
    let run =
        run_of(&list, "review-old", &["view".to_string()]).expect("the line covers the entry");
    assert_eq!(run.commit, "1111111111111111111111111111111111111111");
    let out = run_of(&list, "review-old", &[]);
    assert_eq!(out, Err(HoldReason::GrantsBeyond(vec!["view".to_string()])));
}

#[test]
fn the_held_words_never_satisfy_a_run_on_their_own() {
    // Every other grant given, and the run that needs a held word still
    // holds: the entry's held words count as given by nothing but the
    // admin's own grant, and the hold is the shape growth already wears.
    let (list, entry) = entry_of(&["view", "menu", "phase:review"]);
    let mut given = grants_at_turn_on(&entry);
    assert_eq!(
        given,
        ["view".to_string(), "menu".to_string()],
        "the phase never rides the turn-on"
    );
    let out = run_of(&list, "review", &given);
    assert_eq!(
        out,
        Err(HoldReason::GrantsBeyond(vec!["phase:review".to_string()]))
    );
    given.push("phase:review".to_string());
    let run = run_of(&list, "review", &given).expect("the admin's grant runs it");
    assert_eq!(run.commit, COMMIT);
}

// ---- the record, offline restart and rebuild ----

#[test]
fn an_offline_restart_runs_the_record_on_disk() {
    let accepted = record_with(
        vec![revoked("tehas-app/tehas-plugin-review", "deadbeef")],
        vec![active("review", COMMIT)],
    );
    let text = accepted.to_json().expect("the record writes");
    let back = AcceptedRecord::from_json(&text).expect("the record reads");
    assert_eq!(back, accepted);
    let run = back.active("review").expect("the approved bytes run");
    assert_eq!(run.commit, COMMIT);
    assert!(back.is_revoked("tehas-app/tehas-plugin-review", "deadbeef"));
}

#[test]
fn a_corrupt_record_is_rebuilt_and_approves_nothing_until_a_list_lands() {
    assert!(AcceptedRecord::from_json("{\"nope\":1}").is_err());
    let rebuilt = AcceptedRecord::rebuilt(
        vec![revoked("tehas-app/tehas-plugin-review", COMMIT)],
        Vec::new(),
    );
    // No list has been verified since: nothing new is auto-approved.
    assert!(!rebuilt.auto_approvable(now()));
    // And a commit known revoked by the revocations kept through the
    // rebuild still never runs.
    assert!(rebuilt.is_revoked("tehas-app/tehas-plugin-review", COMMIT));
    // The rebuilt record has no fetch to age: measured from zero it is
    // stale, and stale warns and holds nothing.
    assert!(rebuilt.stale(Now(4 * 3600 + 1)).is_some());
    assert!(AcceptedRecord::initial().actives.is_empty());
}

#[test]
fn a_record_with_an_unknown_key_is_corrupt() {
    let record = record_with(
        vec![revoked("tehas-app/tehas-plugin-review", COMMIT)],
        vec![active("review", COMMIT)],
    );
    let text = record.to_json().expect("the record writes");
    // The writer's own text reads back whole: the added key is the only
    // difference in each of the three refusals below.
    assert_eq!(
        AcceptedRecord::from_json(&text).expect("the clean record reads"),
        record
    );
    let mut top: serde_json::Value = serde_json::from_str(&text).expect("the text is json");
    top["surprise"] = serde_json::json!(true);
    assert!(
        AcceptedRecord::from_json(&top.to_string()).is_err(),
        "a record with an unknown top-level key is corrupt"
    );
    let mut actives: serde_json::Value = serde_json::from_str(&text).expect("the text is json");
    actives["actives"][0]["surprise"] = serde_json::json!(true);
    assert!(
        AcceptedRecord::from_json(&actives.to_string()).is_err(),
        "an actives row with an unknown key is corrupt"
    );
    let mut revocations: serde_json::Value = serde_json::from_str(&text).expect("the text is json");
    revocations["revocations"][0]["surprise"] = serde_json::json!(true);
    assert!(
        AcceptedRecord::from_json(&revocations.to_string()).is_err(),
        "a revocations row with an unknown key is corrupt"
    );
}

/// The record's text with one key taken out: at the top when `row` is
/// None, else in the first row of that list.
fn without_key(text: &str, row: Option<&str>, key: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text).expect("the text is json");
    let at = match row {
        None => &mut v,
        Some(list) => &mut v[list][0],
    };
    assert!(
        at.as_object_mut()
            .expect("the record and its rows are objects")
            .remove(key)
            .is_some(),
        "the record writes {key}"
    );
    v.to_string()
}

fn missing_key_text() -> (AcceptedRecord, String) {
    let record = record_with(
        vec![revoked("tehas-app/tehas-plugin-review", COMMIT)],
        vec![active("review", COMMIT)],
    );
    let text = record.to_json().expect("the record writes");
    // The writer's own text reads back whole: the missing key is the only
    // difference in each refusal below.
    assert_eq!(
        AcceptedRecord::from_json(&text).expect("the clean record reads"),
        record
    );
    (record, text)
}

#[test]
fn a_record_missing_a_top_level_key_is_corrupt() {
    let (_, text) = missing_key_text();
    for key in [
        "digest",
        "serial",
        "expires",
        "last_fetch",
        "revocations",
        "actives",
    ] {
        assert!(
            AcceptedRecord::from_json(&without_key(&text, None, key)).is_err(),
            "a record without {key} is corrupt"
        );
    }
}

#[test]
fn a_revocations_row_missing_a_key_is_corrupt() {
    let (_, text) = missing_key_text();
    for key in ["repo", "commit", "reason"] {
        assert!(
            AcceptedRecord::from_json(&without_key(&text, Some("revocations"), key)).is_err(),
            "a revocations row without {key} is corrupt"
        );
    }
}

#[test]
fn an_actives_row_missing_a_key_is_corrupt() {
    let (_, text) = missing_key_text();
    for key in [
        "plugin",
        "repo",
        "commit",
        "dist_sha256",
        "routes_sha256",
        "approval_serial",
    ] {
        assert!(
            AcceptedRecord::from_json(&without_key(&text, Some("actives"), key)).is_err(),
            "an actives row without {key} is corrupt"
        );
    }
}

#[test]
fn a_null_optional_key_still_reads() {
    let (record, text) = missing_key_text();
    let mut v: serde_json::Value = serde_json::from_str(&text).expect("the text is json");
    v["revocations"][0]["reason"] = serde_json::Value::Null;
    let back = AcceptedRecord::from_json(&v.to_string()).expect("a null reason reads");
    assert_eq!(back.revocations()[0].reason, None);
    assert_eq!(back.actives(), record.actives());
    assert_eq!(back.actives()[0].routes_sha256, None);
}

#[test]
fn restore_keeps_every_accepted_revocation_across_lists() {
    let accepted = record_with(
        vec![revoked("tehas-app/tehas-plugin-review", COMMIT)],
        Vec::new(),
    );
    // A later list that no longer carries the revoked row: the
    // revocation is remembered (4.1: the host merges, never drops).
    let next = accept_candidate(
        &accepted,
        accepted_outcome(&list_bytes_of(9)),
        &"c".repeat(64),
        now(),
    )
    .expect("9 is at least 7");
    assert_eq!(next.revocations, accepted.revocations);
    // And a newer list adding one joins the kept set, without losing the
    // old one.
    let s = list_json(
        10,
        "2026-12-31T00:00:00Z",
        &[row_json(
            "review",
            "revoked",
            Some(&entry_json(
                "5555555555555555555555555555555555555555",
                &["view"],
                &plugin_world(),
            )),
        )],
    );
    let outcome = VerifyOutcome::Accepted(Verified::for_fixture(
        parse(s.as_bytes()).expect("fixture"),
        10,
        signer(),
    ));
    let next = accept_candidate(&next, outcome, &"c".repeat(64), now()).expect("10 is at least 9");
    assert_eq!(next.revocations.len(), 2);
    assert!(next.is_revoked("tehas-app/tehas-plugin-review", COMMIT));
    assert!(next.is_revoked(
        "tehas-app/tehas-plugin-review",
        "5555555555555555555555555555555555555555"
    ));
}

// ---- the auto-approval of part 4 ----

fn pin_ok() -> Pin {
    Pin {
        repo: "tehas-app/tehas-plugin-review".to_string(),
        commit: COMMIT.to_string(),
        dist_sha256: HASH.to_string(),
    }
}

#[test]
fn a_pin_equal_to_a_vetted_entry_is_approved_with_the_serial() {
    let accepted = record_with(Vec::new(), Vec::new());
    let fake = Fake(accepted_outcome(&list_bytes_of(8)));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &list_bytes_of(8),
            bundle: b"bundle",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &"c".repeat(64),
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(
        out,
        AutoApproval::Approved {
            serial: 8,
            commit: COMMIT.to_string(),
            dist_sha256: HASH.to_string(),
        }
    );
}

#[test]
fn auto_approval_refuses_what_4_1_names() {
    let accepted = record_with(Vec::new(), Vec::new());
    let bytes = list_bytes_of(8);
    let dig = "c".repeat(64);

    // A bad signature changes nothing.
    let fake = Fake(VerifyOutcome::Rejected(VerifyFailure::Signature));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &bytes,
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &dig,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert!(matches!(
        out,
        AutoApproval::Refused(AutoApprovalRefusal::Verify(VerifyFailure::Signature))
    ));

    // A lower serial is discarded, unless the bytes are the accepted
    // list's own.
    let fake = Fake(accepted_outcome(&list_bytes_of(6)));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &list_bytes_of(6),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &dig,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(
        out,
        AutoApproval::Refused(AutoApprovalRefusal::SerialLower { got: 6, want: 7 })
    );
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &list_bytes_of(6),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &accepted.digest,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert!(matches!(out, AutoApproval::Approved { .. }));

    // An expired list turns auto-approval of new commits off.
    let s = list_json(
        9,
        "2025-01-01T00:00:00Z",
        &[row_json(
            "review",
            "vetted",
            Some(&entry_json(COMMIT, &["view", "menu"], &plugin_world())),
        )],
    );
    let fake = Fake(VerifyOutcome::Accepted(Verified::for_fixture(
        parse(s.as_bytes()).expect("fixture"),
        9,
        signer(),
    )));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: s.as_bytes(),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &dig,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(out, AutoApproval::Refused(AutoApprovalRefusal::Expired));

    // A commit the host knows as revoked is never approved, even by a
    // list that forgot the row.
    let accepted = record_with(vec![revoked(&pin_ok().repo, COMMIT)], Vec::new());
    let fake = Fake(accepted_outcome(&list_bytes_of(9)));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &list_bytes_of(9),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin_ok(),
            accepted: &accepted,
            candidate_digest: &dig,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(out, AutoApproval::Refused(AutoApprovalRefusal::Revoked));

    // A pin whose dist hash differs from the entry is no match: the
    // approval ties to the exact bytes.
    let accepted = record_with(Vec::new(), Vec::new());
    let pin = Pin {
        dist_sha256: "b".repeat(64),
        ..pin_ok()
    };
    let fake = Fake(accepted_outcome(&list_bytes_of(9)));
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: &list_bytes_of(9),
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin,
            accepted: &accepted,
            candidate_digest: &dig,
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert_eq!(
        out,
        AutoApproval::Refused(AutoApprovalRefusal::NoMatchingEntry {
            repo: pin.repo.clone(),
            commit: pin.commit.clone(),
        })
    );
}

// ---- the identity rule of part 4 ----

fn full_match_is_taken() {
    assert!(match_identity(&signer(), &[allowed()]).is_ok());
}

#[test]
fn every_field_of_the_identity_is_checked() {
    full_match_is_taken();
    let cases: Vec<(SigningIdentity, IdentityField)> = vec![
        (
            SigningIdentity {
                issuer: "https://evil.example".to_string(),
                ..signer()
            },
            IdentityField::Issuer,
        ),
        (
            SigningIdentity {
                repository: "evil/evil".to_string(),
                ..signer()
            },
            IdentityField::Repository,
        ),
        (
            SigningIdentity {
                repository_id: Some(OTHER_ID.to_string()),
                ..signer()
            },
            IdentityField::RepositoryId,
        ),
        (
            SigningIdentity {
                repository_id: None,
                ..signer()
            },
            IdentityField::RepositoryId,
        ),
        (
            SigningIdentity {
                workflow: "tehas-app/tehas-plugins/.github/workflows/other.yml@refs/heads/main"
                    .to_string(),
                ..signer()
            },
            IdentityField::Workflow,
        ),
        (
            SigningIdentity {
                source_ref: Some("refs/heads/topic".to_string()),
                ..signer()
            },
            IdentityField::SourceRef,
        ),
        (
            SigningIdentity {
                source_ref: None,
                ..signer()
            },
            IdentityField::SourceRef,
        ),
        (
            SigningIdentity {
                trigger: Some("schedule".to_string()),
                ..signer()
            },
            IdentityField::Trigger,
        ),
        (
            SigningIdentity {
                trigger: None,
                ..signer()
            },
            IdentityField::Trigger,
        ),
    ];
    for (s, field) in cases {
        match match_identity(&s, &[allowed()]) {
            Err(VerifyFailure::Identity { field: got, .. }) => assert_eq!(got, field),
            other => panic!("expected a refusal of {field:?}, got {other:?}"),
        }
    }
}

#[test]
fn no_pull_request_trigger_is_nameable() {
    for word in ["pull_request", "pull_request_target"] {
        assert_eq!(Trigger::of(word), None);
        let s = SigningIdentity {
            trigger: Some(word.to_string()),
            ..signer()
        };
        assert!(matches!(
            match_identity(&s, &[allowed()]),
            Err(VerifyFailure::Identity {
                field: IdentityField::Trigger,
                ..
            })
        ));
    }
    assert_eq!(
        Trigger::of("workflow_dispatch"),
        Some(Trigger::WorkflowDispatch)
    );
}

#[test]
fn any_one_allowed_identity_accepts() {
    let other = AllowedIdentity {
        repository: "someone/else".to_string(),
        ..allowed()
    };
    assert!(matches!(
        match_identity(&signer(), &[other.clone(), allowed()]),
        Ok(a) if a.repository == PRODUCER
    ));
    assert!(match_identity(&signer(), &[other]).is_err());
}

#[test]
fn a_certificate_under_another_address_matches_no_entry() {
    // The certificate writes the whole address before the repository, and
    // only the address of its own row bares it: the answers under another
    // address match no entry, and an entry whose address is only the
    // prefix of the true host, or has the true host as its prefix, strips
    // nothing and so matches nothing (tehas-app/tehas-factory#5087).
    let certificate = |host: &str| SigningIdentity {
        repository: format!("{host}{PRODUCER}"),
        workflow: format!("{host}{WORKFLOW}"),
        ..signer()
    };
    let true_host = certificate("https://github.com/");
    assert!(match_identity(&true_host, &[allowed()]).is_ok());
    assert!(match_identity(&certificate("https://gitlab.com/"), &[allowed()]).is_err());
    let beyond = AllowedIdentity {
        address: "https://github.com.evil/".to_string(),
        ..allowed()
    };
    assert!(match_identity(&true_host, &[beyond]).is_err());
    let cut_short = AllowedIdentity {
        address: "https://github.co/".to_string(),
        ..allowed()
    };
    assert!(match_identity(&true_host, &[cut_short]).is_err());
}

/// The released list of today verifies with the shipped file, byte for
/// byte as the shipped file has always answered it
/// (tehas-app/tehas-factory#5087): the file parses and answers exactly
/// the identity the hand-built rows hold, and the certificate that
/// verifies today verifies with it.
#[test]
fn the_released_list_verifies_with_the_shipped_file_byte_for_byte() {
    let shipped = parse_signers(api("plugins-signers").to_string().as_bytes())
        .expect("the shipped file parses");
    assert_eq!(
        shipped,
        vec![allowed()],
        "the shipped file answers the released identity"
    );
    assert!(
        match_identity(&signer(), &shipped).is_ok(),
        "the released list of today verifies with the shipped file"
    );
}

/// The SHIPPED file fits its schema and gives the address
/// (tehas-app/tehas-factory#5087): no rule of schema or reader leaves the
/// release's own file outside.
#[test]
fn the_shipped_signers_file_fits_its_schema_and_gives_the_address() {
    let shipped = api("plugins-signers");
    assert!(
        fits(&shipped, &api("plugins-signers.schema.json")),
        "the shipped file fits its schema"
    );
    let rows = parse_signers(shipped.to_string().as_bytes()).expect("the shipped file parses");
    assert_eq!(
        rows[0].address, SIGNER_ADDRESS,
        "the shipped row gives the address"
    );
}

/// Two rows with their addresses swapped match nothing: the certificate
/// stands on one host and its repository on another's rows, where each
/// row's own address bares only its own certificate
/// (tehas-app/tehas-factory#5087).
#[test]
fn two_rows_with_their_addresses_swapped_match_nothing() {
    let other = AllowedIdentity {
        address: "https://git.example/".to_string(),
        repository: "someone/else".to_string(),
        workflow: "someone/else/.github/workflows/vet.yml@refs/heads/main".to_string(),
        repository_id: "99".to_string(),
        ..allowed()
    };
    let certificate = SigningIdentity {
        repository: format!("https://github.com/{PRODUCER}"),
        workflow: format!("https://github.com/{WORKFLOW}"),
        ..signer()
    };
    assert!(
        match_identity(&certificate, &[allowed(), other.clone()]).is_ok(),
        "the certificate matches its own row"
    );
    let first_swap = AllowedIdentity {
        address: other.address.clone(),
        ..allowed()
    };
    let second_swap = AllowedIdentity {
        address: SIGNER_ADDRESS.to_string(),
        ..other.clone()
    };
    assert!(
        match_identity(&certificate, &[first_swap, second_swap]).is_err(),
        "rows with their addresses swapped match no certificate"
    );
}

// ---- the release's default entries ----

#[test]
fn default_entries_parse_under_the_same_entry_rule() {
    let entry = entry_json(COMMIT, &["view"], &plugin_world());
    let text = format!(
        "{{\"api\":1,\"entries\":[{{\"plugin\":\"review\",\"list_serial\":3,\"entry\":{entry}}}]}}"
    );
    let d = parse_defaults(text.as_bytes()).expect("the fixture defaults");
    assert_eq!(d.entries.len(), 1);
    assert_eq!(d.entries[0].list_serial, 3);
    // An unknown key is refused, and a serial of none is refused.
    let bad = text.replace("\"api\":1", "\"api\":1,\"x\":1");
    assert!(parse_defaults(bad.as_bytes()).is_err());
    let bad = text.replace("\"list_serial\":3", "\"list_serial\":0");
    assert!(parse_defaults(bad.as_bytes()).is_err());
}

/// Two default entries of the same plugin at the same commit are refused
/// as a malformed file: the row that would read them never takes the
/// first of the two.
#[test]
fn two_default_entries_at_one_plugin_and_commit_are_refused() {
    let one = |commit: &str| {
        format!(
            "{{\"plugin\":\"board\",\"list_serial\":3,\"entry\":{}}}",
            entry_json(commit, &["view"], &plugin_world())
        )
    };
    let file = |entries: &str| format!("{{\"api\":1,\"entries\":[{entries}]}}");
    assert!(parse_defaults(file(&one(COMMIT)).as_bytes()).is_ok());
    assert!(
        parse_defaults(file(&format!("{},{}", one(COMMIT), one(COMMIT))).as_bytes()).is_err(),
        "the same plugin and commit twice is refused"
    );
    // Two entries of one plugin at two commits stand: the rule is per
    // plugin and commit.
    assert!(parse_defaults(file(&format!("{},{}", one(COMMIT), one(OTHER))).as_bytes()).is_ok());
}

/// A key the list or the defaults do not know and a state none of the
/// list's words are copied into the reason: quoted, every character that
/// does not print escaped, and cut.
#[test]
fn a_parse_error_shows_the_file_s_text_escaped_and_cut() {
    let k = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
    let key = serde_json::to_string(&k).unwrap();
    let list = String::from_utf8(fixture_list(7)).unwrap();
    let entry = entry_json(COMMIT, &["view"], &plugin_world());
    let defaults = format!(
        "{{\"api\":1,\"entries\":[{{\"plugin\":\"review\",\"list_serial\":3,\"entry\":{entry}}}]}}"
    );
    let mut got = Vec::new();
    for (what, why) in [
        (
            "the list, an unknown key",
            parse(
                list.replacen("\"api\":1", &format!("\"api\":1,{key}:1"), 1)
                    .as_bytes(),
            )
            .err(),
        ),
        (
            "the list, an unknown state",
            parse(
                list.replacen("\"state\":\"vetted\"", &format!("\"state\":{key}"), 1)
                    .as_bytes(),
            )
            .err(),
        ),
        (
            "the list, an entry's version",
            parse(
                list.replacen(
                    &format!("\"version\":\"{VERSION}\""),
                    &format!("\"version\":{key}"),
                    1,
                )
                .as_bytes(),
            )
            .err(),
        ),
        (
            "the defaults, an unknown key",
            parse_defaults(
                defaults
                    .replacen("\"api\":1", &format!("\"api\":1,{key}:1"), 1)
                    .as_bytes(),
            )
            .err(),
        ),
    ] {
        match why {
            None => got.push(format!("{what}: read")),
            Some(why) => got.extend(super::super::unruly(&why).map(|e| format!("{what}: {e}"))),
        }
    }
    assert!(got.is_empty(), "{got:#?}");
}

#[test]
fn policy_words_parse() {
    let p = Policy::parse(&plugin_world()).expect("a world and version");
    assert_eq!(p.world, WORLD_PLUGIN);
    assert_eq!((p.major, p.minor, p.patch), (2, 0, 0));
    assert!(Policy::parse(&format!("{TEHAS}:other@2.0.0")).is_none());
    assert!(Policy::parse(&format!("{WORLD_PLUGIN}@2.0")).is_none());
    assert!(Policy::parse(&format!("{WORLD_PLUGIN}@2.0.0.0")).is_none());
    assert!(Policy::parse(&format!("{WORLD_PLUGIN}@x.0.0")).is_none());
}

// ---- the version a vetted entry names (tehas-app/tehas-factory#4145) ----

fn list_with_version(version: &str) -> String {
    String::from_utf8(fixture_list(7)).expect("utf8").replace(
        &format!("\"version\":\"{VERSION}\""),
        &format!("\"version\":\"{version}\""),
    )
}

#[test]
fn the_entry_names_its_version_one_way() {
    let none = String::from_utf8(fixture_list(7))
        .expect("utf8")
        .replace(&format!("\"version\":\"{VERSION}\","), "");
    assert!(
        !none.contains(&format!("\"version\":\"{VERSION}\"")),
        "the fixture lost it"
    );
    let err = parse(none.as_bytes()).expect_err("an entry with no version");
    assert!(err.contains("version"), "{err}");
    for bad in [
        "1.2",
        "v1.2.0",
        "1.2.0-rc.1-rc.2",
        "01.2.0",
        "1.02.0",
        "1.2.0.0",
        "",
    ] {
        assert!(
            parse(list_with_version(bad).as_bytes()).is_err(),
            "the entry names {bad:?}"
        );
    }
    for good in ["1.2.0", "0.1.0", "0.0.0", "10.20.30", "1.2.0-rc.1"] {
        let list = parse(list_with_version(good).as_bytes()).expect(good);
        assert_eq!(
            list.plugins[0].vetted.as_ref().expect("vetted").version,
            good
        );
    }
}

#[test]
fn a_version_may_carry_one_pre_release() {
    for good in [
        "1.0.0",
        "1.0.0-rc.6",
        "2.1.0-beta.4",
        "1.0.0-rc.0",
        "1.0.0-alpha.1",
        "2.0.0-alpha.4",
    ] {
        assert!(version_parts(good).is_some(), "{good}");
    }
    for bad in [
        "1.0.0-rc",
        "1.0.0-rc.",
        "1.0.0-rc.06",
        "1.0.0-RC.1",
        "1.0.0-alpha",
        "1.0.0-alpha.01",
        "1.0.0-ALPHA.1",
        "1.0.0-alpine.1",
        "1.0.0-rc.1.2",
        "1.0.0-rc.1-x",
        "1.0.0-rc.1+b",
        "1.0.0+b",
        "v1.0.0-rc.1",
        "1.0.0-rc.-1",
        "1.0.0-rc.1234567890",
        "1.0.0--rc.1",
        "",
    ] {
        assert!(version_parts(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_pre_release_sorts_below_its_release() {
    let want = [
        "0.9.9",
        "1.0.0-alpha.1",
        "1.0.0-alpha.9",
        "1.0.0-alpha.10",
        "1.0.0-beta.1",
        "1.0.0-beta.9",
        "1.0.0-rc.1",
        "1.0.0-rc.2",
        "1.0.0-rc.10",
        "1.0.0",
        "1.0.1-beta.1",
    ];
    let at = |w: &str| version_parts(w).expect(w);
    for pair in want.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{} < {}", pair[0], pair[1]);
    }
    let mut got: Vec<_> = want.iter().rev().map(|w| at(w)).collect();
    got.sort();
    assert_eq!(got, want.iter().map(|w| at(w)).collect::<Vec<_>>());
}

#[test]
fn an_entry_version_may_carry_a_pre_release() {
    let list = parse(list_with_version("1.0.0-rc.6").as_bytes()).expect("a pre-release entry");
    assert_eq!(
        list.plugins[0].vetted.as_ref().expect("vetted").version,
        "1.0.0-rc.6"
    );
    let alpha = parse(list_with_version("1.0.0-alpha.1").as_bytes()).expect("an alpha entry");
    assert_eq!(
        alpha.plugins[0].vetted.as_ref().expect("vetted").version,
        "1.0.0-alpha.1"
    );
    let err =
        parse(list_with_version("1.0.0-zeta.1").as_bytes()).expect_err("no other pre-release word");
    assert!(err.contains("is not <major>.<minor>.<patch>"), "{err}");
}

#[test]
fn parse_defaults_refuses_a_default_entry_with_no_version() {
    let entry = entry_json(COMMIT, &["view"], &plugin_world());
    let text = format!(
        "{{\"api\":1,\"entries\":[{{\"plugin\":\"review\",\"list_serial\":3,\"entry\":{entry}}}]}}"
    );
    assert!(parse_defaults(text.as_bytes()).is_ok());
    let none = text.replace(&format!("\"version\":\"{VERSION}\","), "");
    assert!(parse_defaults(none.as_bytes()).is_err());
    let bad = text.replace(
        &format!("\"version\":\"{VERSION}\""),
        "\"version\":\"v1.2.0\"",
    );
    assert!(parse_defaults(bad.as_bytes()).is_err());
}

// ---- the schemas of api/ held to their readers ----

use crate::plugin::schema::{api, closed, fits};
use serde_json::{json, Value};

/// What a node of a document is to its schema.
enum Shape {
    /// An object the schema closes: a key of no reader's may be added.
    Closed,
    /// A map: its keys are data, so the walk enters its values only.
    Map,
    List,
}

/// Every object and list of `doc` with the place of `schema` that holds
/// it, each by its JSON pointer: (shape, schema pointer, document
/// pointer). The two come as text, so the walk holds its documents.
fn shapes(schema: &str, doc: &str) -> Vec<(Shape, String, String)> {
    let s: Value = serde_json::from_str(schema).expect("the schema reads");
    let v: Value = serde_json::from_str(doc).expect("the document reads");
    let mut out = Vec::new();
    let mut todo = vec![(String::new(), String::new())];
    while let Some((sp, at)) = todo.pop() {
        let here = s.pointer(&sp).unwrap_or(&Value::Null);
        match v.pointer(&at) {
            Some(Value::Object(m)) => {
                let map = here
                    .get("additionalProperties")
                    .is_some_and(Value::is_object);
                for k in m.keys() {
                    let under = if map {
                        format!("{sp}/additionalProperties")
                    } else {
                        format!("{sp}/properties/{k}")
                    };
                    todo.push((under, format!("{at}/{k}")));
                }
                out.push((if map { Shape::Map } else { Shape::Closed }, sp, at));
            }
            Some(Value::Array(a)) => {
                for i in 0..a.len() {
                    todo.push((format!("{sp}/items"), format!("{at}/{i}")));
                }
                out.push((Shape::List, sp, at));
            }
            _ => {}
        }
    }
    out
}

/// Every object of `doc` that the schema closes, by its JSON pointer.
fn closed_objects(schema: &str, doc: &str) -> Vec<String> {
    shapes(schema, doc)
        .into_iter()
        .filter(|(shape, _, _)| matches!(shape, Shape::Closed))
        .map(|(_, _, at)| at)
        .collect()
}

/// The schema names the reader's fields at every level of `full`, a value
/// with every field the reader has: the same property names, the same
/// required set (a field is required when the reader's types refuse the
/// value without it) and every object closed. `reads` is the reader's
/// types alone, with no check of the values.
fn agrees(schema: &str, full: &str, reads: &dyn Fn(&str) -> bool) {
    assert!(reads(full), "the reader takes the full value");
    let s: Value = serde_json::from_str(schema).expect("the schema reads");
    let v: Value = serde_json::from_str(full).expect("the value reads");
    assert!(fits(&v, &s), "the full value fits the schema");
    for (shape, sp, at) in shapes(schema, full) {
        let here = s.pointer(&sp).unwrap_or(&Value::Null);
        let node = v.pointer(&at).expect("the node is there");
        match shape {
            Shape::List => assert!(
                node.as_array().is_some_and(|a| !a.is_empty()),
                "{at}: the full value fills the list"
            ),
            Shape::Map => {
                assert!(here.get("properties").is_none(), "{at} is a map");
                assert!(
                    node.as_object().is_some_and(|m| !m.is_empty()),
                    "{at}: the full value fills the map"
                );
            }
            Shape::Closed => {
                assert_eq!(here["additionalProperties"], json!(false), "{at} is closed");
                let mut names: Vec<&str> = here["properties"]
                    .as_object()
                    .unwrap_or_else(|| panic!("{at} names no properties"))
                    .keys()
                    .map(String::as_str)
                    .collect();
                names.sort();
                let m = node.as_object().expect("an object");
                let mut keys: Vec<&str> = m.keys().map(String::as_str).collect();
                keys.sort();
                assert_eq!(names, keys, "the fields of {at}");
                let mut required: Vec<&str> = here["required"]
                    .as_array()
                    .map(|r| r.iter().map(|k| k.as_str().unwrap()).collect())
                    .unwrap_or_default();
                required.sort();
                let needed: Vec<&str> = keys
                    .iter()
                    .copied()
                    .filter(|k| {
                        let mut less = v.clone();
                        less.pointer_mut(&at)
                            .and_then(Value::as_object_mut)
                            .expect("the object is there")
                            .remove(*k);
                        !reads(&less.to_string())
                    })
                    .collect();
                assert_eq!(required, needed, "the required fields of {at}");
            }
        }
    }
}

/// A list with every field the reader has, each filled: an adapter's
/// vetted entry with its routes, origins, libraries and modules, and a
/// refusal.
fn full_list() -> VettedList {
    VettedList {
        api: 1,
        about: Some("the vetted list".to_string()),
        serial: 3,
        expires: "2027-06-30T00:00:00Z".to_string(),
        plugins: vec![Plugin {
            name: "github".to_string(),
            about: Some("the code host".to_string()),
            repo: Some("https://example.com/tehas-plugin-github".to_string()),
            asks: vec!["view".to_string()],
            model: false,
            needs: Needs {
                tehas: "2.1".to_string(),
            },
            state: Word::Vetted,
            vetted: Some(Entry {
                repo: "tehas-app/tehas-plugin-github".to_string(),
                commit: COMMIT.to_string(),
                version: VERSION.to_string(),
                dist_sha256: HASH.to_string(),
                manifest_sha256: HASH.to_string(),
                routes_sha256: Some(HASH.to_string()),
                vendor: BTreeMap::from([(
                    "serde_json".to_string(),
                    Vendor {
                        version: "1.0".to_string(),
                        upstream: "example.com/serde-rs/json".to_string(),
                        matches: true,
                    },
                )]),
                wasm: BTreeMap::from([(
                    "github.wasm".to_string(),
                    Wasm {
                        sha256: HASH.to_string(),
                        rebuilt: true,
                    },
                )]),
                external: Some(External {
                    wasm: BTreeMap::from([(
                        "whiteboard.wasm".to_string(),
                        ExternalWasm {
                            sha256: HASH.to_string(),
                        },
                    )]),
                    source: format!("tehas-app/tehas-plugin-whiteboard@{COMMIT}"),
                }),
                origins: Some(vec![Origin {
                    id: "api".to_string(),
                    host: "api.example.com".to_string(),
                    credential: true,
                }]),
                label: Some("Fixture".to_string()),
                operations: Some(BTreeMap::from([(
                    "open_shed".to_string(),
                    HASH.to_string(),
                )])),
                reach: Some(fixture_reach()),
                docs: Some("https://docs.example/adapter".to_string()),
                git_root: Some("https://api.example.com/".to_string()),
                container_hosts: Some(vec!["depot.example".to_string()]),
                kit_sha256: Some(HASH.to_string()),
                kit_names: Some(vec!["fixture-kit".to_string()]),
                token_shapes: Some(vec![TokenShape {
                    prefix: "fix_".to_string(),
                    rest: TokenRest::Base64Url,
                    least: 20,
                    // The mark of the kind a person may bring: the field
                    // the reader has, so the full value must carry it and
                    // a no would drop it on the way back out.
                    person: true,
                }]),
                settle_seconds: Some(60),
                grants: vec!["view".to_string()],
                policy: adapter_world(),
                tests: "passed".to_string(),
                // An entry carrying an external package is never blessed,
                // so this one, filled through its external field, says not.
                blessed: false,
                state: Word::Vetted,
                at: "2026-12-02T00:00:00Z".to_string(),
                by: "vet.yml".to_string(),
                refusal: Some("kept for the record".to_string()),
            }),
        }],
    }
}

/// The fixture reach: one depot origin, the root of its yards and
/// sheds, the row a search reads, the document it keeps and the words
/// that read it. The same shape the ports' laws hold, as the entry
/// holds it.
fn fixture_reach() -> tehas_ports::Reach {
    use tehas_ports::{
        Answer, AnswerIdentity, AnswerRoot, Answers, AppSpec, Authored, Carrier, Chosen, Class,
        Exact, Form, Headers, Member, Page, Pages, Persisted, Reach, Root, Search, Shape, Source,
        StandingLevel, Var,
    };
    let w = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    let text = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let take = |pairs: &[(&str, &[&str])]| -> BTreeMap<String, Vec<Member>> {
        pairs
            .iter()
            .map(|(k, p)| {
                (
                    k.to_string(),
                    p.iter().map(|m| Member::Word(m.to_string())).collect(),
                )
            })
            .collect()
    };
    let mut roots_map = BTreeMap::new();
    roots_map.insert("note".to_string(), AnswerRoot::Own);
    let mut order = BTreeMap::new();
    order.insert("order".to_string(), w(&["asc", "desc"]));
    order.insert("sort".to_string(), w(&["created-asc", "updated-desc"]));
    let mut vars = BTreeMap::new();
    vars.insert(
        "term".to_string(),
        Var {
            ty: "text(200)".to_string(),
            source: Source::Argument,
            after: Some("[bot]".to_string()),
        },
    );
    let mut keys = BTreeMap::new();
    keys.insert("q".to_string(), "text(2000)".to_string());
    keys.insert("sort".to_string(), "text(16)".to_string());
    // The row that reads an answer is one of the credential ports, and
    // it carries the App's shape, its grant tables and the entry's
    // pages: every field the reader has, so the schema names them all.
    let page = |path: &str, query: &[(&str, &str)]| Page {
        origin: "depot.example".to_string(),
        path: path.to_string(),
        query: text(query),
    };
    Reach {
        roots: vec![Root {
            origin: "depot".to_string(),
            path: "/v9/yards/{owner}/sheds/{name}".to_string(),
            barred: w(&["yards"]),
        }],
        locators: w(&["shedName"]),
        exact: vec![Exact {
            origin: "depot".to_string(),
            method: "GET".to_string(),
            path: "/v9/seek".to_string(),
            vars,
            keys,
            body: None,
            credential: Class::Person,
            search: Some(true),
            methods: w(&["credentials.seek"]),
            at: Some(vec![Member::Word("note".to_string())]),
            answer: Some(Answer {
                take: take(&[
                    ("granted", &["permissions"]),
                    ("level", &["role"]),
                    ("account-id", &["id"]),
                    ("account-login", &["login"]),
                ]),
                equal: text(&[("kind", "seeking")]),
                standings: {
                    let mut s = BTreeMap::new();
                    s.insert("member".to_string(), StandingLevel::Read);
                    s.insert("admin".to_string(), StandingLevel::Admin);
                    s
                },
                show: Some(w(&["kind"])),
            }),
            app: Some(AppSpec {
                assertion: "jwt-rs256".to_string(),
                levels: w(&["read", "write", "admin"]),
                beside: text(&[("metadata", "read")]),
            }),
            grants: {
                let mut g = BTreeMap::new();
                g.insert(
                    "full".to_string(),
                    text(&[
                        ("contents", "write"),
                        ("issues", "write"),
                        ("metadata", "read"),
                    ]),
                );
                g.insert(
                    "session".to_string(),
                    text(&[("contents", "read"), ("issues", "read")]),
                );
                g.insert("read".to_string(), text(&[("contents", "read")]));
                Some(g)
            },
            needs: Some(text(&[("contents", "write"), ("issues", "write")])),
            pages: Some(Pages {
                sign_in: Some(page(
                    "/login/oauth/authorize",
                    &[("client_id", "{client-id}"), ("state", "{state}")],
                )),
                new_app: Some(page("/settings/apps/new", &[("manifest", "config")])),
                new_app_group: Some(page(
                    "/organizations/{owner}/settings/apps/new",
                    &[("manifest", "config")],
                )),
                install: Some(page(
                    "/apps/{login}/installations/new",
                    &[("client_id", "{client-id}")],
                )),
                app: Some(page(
                    "/settings/apps/depot",
                    &[("client_id", "{client-id}")],
                )),
                app_group: Some(page(
                    "/organizations/{owner}/settings/apps/depot",
                    &[("client_id", "{client-id}")],
                )),
                home: Some(page("/", &[("tab", "apps")])),
            }),
            form: Some(Form {
                field: "config".to_string(),
                state: "state".to_string(),
                body: Shape::Map(
                    [("name", "depot")]
                        .into_iter()
                        .map(|(k, v)| (k.to_string(), Shape::Text(v.to_string())))
                        .collect(),
                ),
            }),
        }],
        chosen: vec![Chosen {
            method: "POST".to_string(),
            path: "/v9/comment".to_string(),
            // The schema names the carrier of the chosen write, so the
            // fixture fills it: the figure of the write's path variable
            // comes from the answer of the read, under its own field.
            carried: Some(Carrier {
                variable: "note-id".to_string(),
                read: "credentials.seek".to_string(),
                field: "account-id".to_string(),
                read_arg: "term".to_string(),
                write_arg: "note".to_string(),
            }),
        }],
        persisted: Some(Persisted {
            origin: "depot".to_string(),
            path: "/v9/ask".to_string(),
        }),
        search: Some(Search {
            scope: "shed".to_string(),
            plain: w(&["is", "label", "in"]),
            dated: w(&["closed", "created", "updated"]),
            refused: w(&["org", "account"]),
            field: Some("seek".to_string()),
            argument: Some("query".to_string()),
            key: Some("q".to_string()),
            order: Some(order),
        }),
        authored: Some(Authored {
            path: "/v9/note/self".to_string(),
            write: "PUT".to_string(),
            id: w(&["path"]),
            author: w(&["by"]),
            kind: Some(w(&["kind"])),
            own: Some("ours".to_string()),
        }),
        answers: Some(Answers {
            data: "note".to_string(),
            roots: roots_map,
            identity: AnswerIdentity {
                at: w(&["at"]),
                number: "no".to_string(),
                name: "who".to_string(),
            },
            references: w(&["ref"]),
            accounts: w(&["account"]),
            account_keys: w(&["accountId"]),
            self_keys: w(&["mine"]),
            stub_keys: w(&["stub"]),
            bare_keys: w(&["bare"]),
            connection: w(&["page"]),
            items: "nodes".to_string(),
            linked: w(&["links"]),
            cut: Some("cursor".to_string()),
        }),
        headers: Headers {
            send: Some(w(&["accept"])),
            read: Some(w(&["x-total"])),
            request_id: Some("request_id".to_string()),
        },
    }
}

#[test]
fn the_list_schema_names_the_readers_fields() {
    let s = api("vetted-list.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/vetted-list.schema.json"
    );
    closed(&s);
    let full = serde_json::to_value(full_list()).expect("the list writes");
    agrees(&s.to_string(), &full.to_string(), &|t| {
        serde_json::from_str::<VettedList>(t).is_ok()
    });
    // The bounds the reader holds and the schema states.
    let entry = &s["properties"]["plugins"]["items"]["properties"]["vetted"];
    let manifest = api("plugin-manifest.schema.json");
    // The manifest's version line stays plain, so the entry's pattern is
    // the manifest's with the pre-release appended: the same three
    // numbers, and one optional suffix before the end.
    let entry_pattern = entry["properties"]["version"]["pattern"]
        .as_str()
        .expect("the entry's version pattern");
    let manifest_pattern = manifest["properties"]["version"]["pattern"]
        .as_str()
        .expect("the manifest's version pattern");
    assert!(
        entry_pattern
            .strip_suffix('$')
            .is_some_and(|p| manifest_pattern
                .strip_suffix('$')
                .is_some_and(|m| p.starts_with(m))),
        "the entry's version extends the manifest's with a pre-release"
    );
    assert_eq!(
        s["properties"]["plugins"]["items"]["properties"]["name"]["maxLength"],
        json!(super::super::NAME_MAX)
    );
    assert_eq!(s["properties"]["api"]["const"], json!(1));
    assert_eq!(s["properties"]["serial"]["minimum"], json!(1));
    assert_eq!(
        entry["properties"]["state"]["enum"],
        json!(["building", "vetted", "refused", "revoked"])
    );
    assert_eq!(entry["properties"]["tests"]["const"], json!("passed"));
    let description = s["description"].as_str().expect("a description");
    assert!(description.contains("frozen at 2.1"), "{description}");
    // The version pattern takes what the reader takes, and refuses what
    // it refuses.
    let pattern = &entry["properties"]["version"];
    for good in [
        "1.2.0",
        "0.1.0",
        "999999999.0.0",
        "1.2.0-rc.1",
        "1.2.0-beta.4",
    ] {
        assert!(fits(&json!(good), pattern), "{good}");
        assert!(parse(list_with_version(good).as_bytes()).is_ok(), "{good}");
    }
    for bad in [
        "1.2",
        "v1.2.0",
        "01.2.0",
        "1000000000.0.0",
        "1.2.0-rc",
        "1.2.0-RC.1",
    ] {
        assert!(!fits(&json!(bad), pattern), "{bad}");
        assert!(parse(list_with_version(bad).as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn every_list_sample_parses() {
    let s = api("vetted-list.schema.json");
    for name in ["sample", "revoked"] {
        let sample = api(&format!("vetted-list.{name}.json"));
        assert!(fits(&sample, &s), "{name} fits the schema");
        let list =
            parse(sample.to_string().as_bytes()).unwrap_or_else(|e| panic!("{name} parses: {e}"));
        assert!(!list.plugins.is_empty(), "{name}");
        let at = closed_objects(&s.to_string(), &sample.to_string());
        assert!(at.len() > 2, "{name}: {at:?}");
        for pointer in at {
            let mut more = sample.clone();
            more.pointer_mut(&pointer)
                .and_then(Value::as_object_mut)
                .expect("an object")
                .insert("unknown".to_string(), json!(true));
            assert!(
                parse(more.to_string().as_bytes()).is_err(),
                "{name}: a key at {pointer:?} is refused"
            );
            assert!(!fits(&more, &s), "{name}: the schema refuses {pointer:?}");
        }
    }
    // What each sample holds, as the brief of the shape says.
    let sample = parse(api("vetted-list.sample.json").to_string().as_bytes()).expect("sample");
    let states: Vec<Word> = sample.plugins.iter().map(|p| p.state).collect();
    assert_eq!(
        states,
        [Word::Vetted, Word::Building, Word::Refused, Word::Vetted]
    );
    let vetted = sample.plugins[0].vetted.as_ref().expect("vetted");
    assert!(vetted.routes_sha256.is_none() && vetted.origins.is_none());
    // The fourth row is the external package: hashed, never rebuilt,
    // and never blessed.
    let whiteboard = sample.plugins[3].vetted.as_ref().expect("external row");
    assert!(!whiteboard.blessed && whiteboard.wasm.is_empty());
    assert_eq!(whiteboard.provenance(), Provenance::External);
    let names: Vec<&str> = whiteboard
        .external
        .as_ref()
        .expect("external")
        .wasm
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(names, ["dist/wasm/whiteboard.wasm"]);
    assert_eq!(
        whiteboard.module_sha256("dist/wasm/whiteboard.wasm"),
        Some("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee")
    );
    assert_eq!(whiteboard.module_sha256("review.wasm"), None);
    let revoked = parse(api("vetted-list.revoked.json").to_string().as_bytes()).expect("revoked");
    assert!(revoked.plugins.iter().any(
        |p| p.state == Word::Revoked && p.vetted.as_ref().is_some_and(|e| e.refusal.is_some())
    ));
    assert!(revoked.plugins.iter().any(|p| p
        .vetted
        .as_ref()
        .is_some_and(|e| e.routes_sha256.is_some() && e.origins.is_some())));
}

// ---- external packages (the decision of 2026-12-16) ----

/// The `external` field of a package built outside tehas: its hashed
/// modules and its pinned source, as the signing job writes them.
fn external_field(module: &str, sha: &str, source: &str) -> String {
    format!("{{\"wasm\":{{\"{module}\":{{\"sha256\":\"{sha}\"}}}},\"source\":\"{source}\"}}")
}

/// `entry` with the `external` field added.
fn entry_with_external(entry: &str, external: &str) -> String {
    entry.replace(
        "\"wasm\":{",
        &format!("\"external\":{external},\"wasm\":{{"),
    )
}

const EXTERNAL_SHA: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";

fn external_source() -> String {
    format!("example/tehas-plugin-whiteboard@{COMMIT}")
}

fn external_row(serial: u64) -> Vec<u8> {
    let entry = entry_with_external(
        &entry_json(COMMIT, &["view"], &plugin_world()),
        &external_field("board.wasm", EXTERNAL_SHA, &external_source()),
    );
    list_json(
        serial,
        "2026-12-31T00:00:00Z",
        &[row_json("whiteboard", "vetted", Some(&entry))],
    )
    .into_bytes()
}

#[test]
fn an_external_entry_is_accepted_and_the_plugin_carries_the_external_provenance() {
    // A third-party package the signing job hashed but never rebuilt:
    // the list with it stands, the accept rule merges it, and the
    // plugin that runs answers with the `External` provenance.
    let bytes = external_row(3);
    let record = accept_candidate(
        &AcceptedRecord::initial(),
        accepted_outcome(&bytes),
        &"d".repeat(64),
        now(),
    )
    .expect("the external list is accepted");
    let parsed = parse(&bytes).expect("an external list is a list");
    let out = which_entry(
        &WhichCase {
            list: &parsed,
            defaults: &defaults_none(),
            plugin: "whiteboard",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string()],
        },
        &no_revocations,
        &supports_all,
        &record,
    );
    let run = out.expect("the external entry runs");
    assert_eq!(run.provenance, Provenance::External);
    assert_eq!(run.commit, COMMIT);
    // The entry holds either provenance's module by one lookup: the
    // hash a module is held to comes from the entry alone, and an
    // external module answers to its hash the same way a rebuilt one
    // does, with no weaker path of its own.
    let e = parsed.plugins[0].vetted.as_ref().expect("entry");
    assert_eq!(e.module_sha256("review.wasm"), Some(HASH));
    assert_eq!(e.module_sha256("board.wasm"), Some(EXTERNAL_SHA));
    assert_eq!(e.module_sha256("nope.wasm"), None);
    assert_eq!(e.provenance(), Provenance::External);
}

#[test]
fn external_together_with_blessed_is_refused() {
    // The blessed mark speaks for a rebuild, which a package built
    // outside tehas cannot show: the two fields never stand together.
    let entry = entry_with_external(
        &entry_json(COMMIT, &["view"], &plugin_world())
            .replace("\"blessed\":false", "\"blessed\":true"),
        &external_field("board.wasm", EXTERNAL_SHA, &external_source()),
    );
    let list = list_json(
        4,
        "2026-12-31T00:00:00Z",
        &[row_json("whiteboard", "vetted", Some(&entry))],
    );
    let why = parse(list.as_bytes()).expect_err("blessed and external is no entry");
    assert!(why.contains("blessed"), "{why}");
}

#[test]
fn a_module_named_rebuilt_and_external_is_refused() {
    // The same module in both maps would stand rebuilt by its `wasm`
    // row and unrebutted by its `external` row at once: refused.
    let entry = entry_with_external(
        &entry_json(COMMIT, &["view"], &plugin_world()),
        &external_field("review.wasm", EXTERNAL_SHA, &external_source()),
    );
    let list = list_json(
        5,
        "2026-12-31T00:00:00Z",
        &[row_json("whiteboard", "vetted", Some(&entry))],
    );
    let why = parse(list.as_bytes()).expect_err("one module in both maps is no entry");
    assert!(why.contains("rebuilt and external"), "{why}");
}

#[test]
fn the_older_reader_refuses_a_list_that_carries_external() {
    // A reader of the older shape refuses a list that carries
    // `external`: closed objects are the schema's own fail-closed rule
    // for additions. Held with the check the schema tests share, on
    // the schema as it stood at 8269fa29f, before the field was added.
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let old = crate::testing::git()
        .current_dir(&root)
        .args(["show", "8269fa29f:api/vetted-list.schema.json"])
        .output()
        .expect("git reads the schema as it stood at 8269fa29f");
    assert!(old.status.success(), "the schema of 8269fa29f reads");
    let old: Value = serde_json::from_slice(&old.stdout).expect("the schema of 8269fa29f is JSON");
    let sample = api("vetted-list.sample.json");
    assert!(
        !fits(&sample, &old),
        "a list that carries external is no list to the older reader"
    );
    // The refusal is the new field and nothing else: the same sample
    // with the field taken away still fits the older schema.
    let mut without = sample.clone();
    without["plugins"][3]["vetted"]
        .as_object_mut()
        .expect("the external row")
        .remove("external");
    assert!(
        fits(&without, &old),
        "the sample fits the older schema without the new field"
    );
}

// ---- the signers file, api/plugins-signers ----

macro_rules! signers_json {
    () => {
        json!({
            "api": 1,
            "signers": [{
                "issuer": ISSUER,
                "address": SIGNER_ADDRESS,
                "repository": {"name": PRODUCER, "id": SIGNER_ID},
                "workflow": WORKFLOW,
                "source_ref": "refs/heads/main",
                "triggers": ["push", "workflow_dispatch"],
            }]
        })
    };
}

fn signers_of(doc: &impl std::fmt::Display) -> Result<Vec<AllowedIdentity>, String> {
    parse_signers(doc.to_string().as_bytes())
}

#[test]
fn the_signers_schema_names_the_readers_fields() {
    let s = api("plugins-signers.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugins-signers.schema.json"
    );
    closed(&s);
    agrees(&s.to_string(), &signers_json!().to_string(), &|t| {
        serde_json::from_str::<SignersFile>(t).is_ok()
    });
    let signer = &s["properties"]["signers"]["items"]["properties"];
    assert_eq!(signer["issuer"]["const"], json!(SIGNER_ISSUER));
    assert_eq!(signer["source_ref"]["const"], json!(SIGNER_SOURCE_REF));
    assert_eq!(
        signer["triggers"]["items"]["enum"],
        json!([Trigger::Push.word(), Trigger::WorkflowDispatch.word()])
    );
    for id in [SIGNER_ID, "1", "12345678901234567890"] {
        assert!(
            fits(&json!(id), &signer["repository"]["properties"]["id"]),
            "{id}"
        );
    }
    for id in [
        "",
        "owner/name",
        "R kg",
        "R_kgDOV4T0Ig",
        "01468331042",
        "+1468331042",
        "123456789012345678901",
    ] {
        assert!(
            !fits(&json!(id), &signer["repository"]["properties"]["id"]),
            "{id}"
        );
    }
    assert!(!fits(&json!(["pull_request"]), &signer["triggers"]));
    // One https address of one host, ending with a slash.
    for address in ["https://github.com/", "https://actions.example.org/"] {
        assert!(fits(&json!(address), &signer["address"]), "{address}");
    }
    for address in [
        "https://github.com",
        "http://github.com/",
        "https://GitHub.com/",
        "https://github.com/x/",
        "https://127.0.0.1/",
    ] {
        assert!(!fits(&json!(address), &signer["address"]), "{address}");
    }
    let description = s["description"].as_str().expect("a description");
    assert!(!description.contains("PLACEHOLDER"), "{description}");
    assert!(description.contains("frozen at 2.1"), "{description}");
    assert!(
        description.contains("prefix of the true host"),
        "{description}"
    );
}

#[test]
fn parse_signers_reads_the_sample() {
    let sample = api("plugins-signers.sample.json");
    assert!(fits(&sample, &api("plugins-signers.schema.json")));
    assert_eq!(sample, signers_json!(), "the sample is the fixture here");
    assert_eq!(
        signers_of(&sample),
        Ok(vec![AllowedIdentity {
            issuer: ISSUER.to_string(),
            address: SIGNER_ADDRESS.to_string(),
            repository: PRODUCER.to_string(),
            repository_id: SIGNER_ID.to_string(),
            workflow: WORKFLOW.to_string(),
            source_ref: "refs/heads/main".to_string(),
            triggers: vec![Trigger::Push, Trigger::WorkflowDispatch],
        }])
    );
}

#[test]
fn parse_signers_refuses_what_names_no_signer() {
    let set = |pointer: &str, v: Value| {
        let mut doc = signers_json!();
        *doc.pointer_mut(pointer).expect(pointer) = v;
        doc
    };
    // An unknown key at each level.
    for pointer in ["", "/signers/0", "/signers/0/repository"] {
        let mut doc = signers_json!();
        doc.pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .expect("an object")
            .insert("unknown".to_string(), json!(true));
        assert!(signers_of(&doc).is_err(), "a key at {pointer:?}");
    }
    // The pull request triggers, and any other word.
    for word in ["pull_request", "pull_request_target", "schedule", ""] {
        let doc = set("/signers/0/triggers", json!(["push", word]));
        assert!(signers_of(&doc).is_err(), "{word}");
    }
    assert!(signers_of(&set("/signers/0/triggers", json!([]))).is_err());
    assert!(signers_of(&set("/signers/0/triggers", json!(["push", "push"]))).is_err());
    // Each field empty.
    for pointer in [
        "/signers/0/issuer",
        "/signers/0/address",
        "/signers/0/repository/name",
        "/signers/0/repository/id",
        "/signers/0/workflow",
        "/signers/0/source_ref",
    ] {
        assert!(signers_of(&set(pointer, json!(""))).is_err(), "{pointer}");
    }
    // A repository id that is none.
    for id in ["owner/name", "R kg", "R;kg", &"a".repeat(65)] {
        let doc = set("/signers/0/repository/id", json!(id));
        assert!(signers_of(&doc).is_err(), "{id}");
    }
    // A workflow that is not the producer's vet.yml at a branch.
    for workflow in [
        "tehas-app/tehas-plugins/.github/workflows/other.yml@refs/heads/main",
        "tehas-app/tehas-plugins/.github/workflows/vet.yml",
        "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/pull/1/merge",
        "someone/else/.github/workflows/vet.yml@refs/heads/main",
        "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/",
    ] {
        let doc = set("/signers/0/workflow", json!(workflow));
        assert!(signers_of(&doc).is_err(), "{workflow}");
    }
    // The address: no signer is read as one without the key, never as a
    // default, and only the file's shape stands (tehas-app/tehas-factory#5087).
    {
        let mut doc = signers_json!();
        doc["signers"][0]
            .as_object_mut()
            .expect("a signer")
            .remove("address");
        assert!(signers_of(&doc).is_err(), "a signer with no address key");
    }
    for address in [
        "https://github.com",
        "http://github.com/",
        "https://GitHub.com/",
        "https://github.com/x/",
        "https://user@github.com/",
        "https://github.com./",
        "https:///x/",
        "https://-github.com/",
    ] {
        let doc = set("/signers/0/address", json!(address));
        assert!(signers_of(&doc).is_err(), "{address}");
    }
    // Another issuer, another source ref, another api.
    assert!(signers_of(&set("/signers/0/issuer", json!("https://evil.example"))).is_err());
    assert!(signers_of(&set("/signers/0/source_ref", json!("refs/heads/topic"))).is_err());
    assert!(signers_of(&set("/api", json!(2))).is_err());
    // A byte order mark, named.
    let mut bytes = "\u{feff}".as_bytes().to_vec();
    bytes.extend(signers_json!().to_string().as_bytes());
    let err = parse_signers(&bytes).expect_err("a byte order mark");
    assert!(err.contains("byte order mark"), "{err}");
}

#[test]
fn an_empty_signers_list_allows_nobody() {
    let allowed = parse_signers(b"{\"api\":1,\"signers\":[]}").expect("an empty list parses");
    assert!(allowed.is_empty());
    assert!(match_identity(&signer(), &allowed).is_err());
    for trigger in ["push", "workflow_dispatch"] {
        let s = SigningIdentity {
            trigger: Some(trigger.to_string()),
            ..signer()
        };
        assert!(match_identity(&s, &allowed).is_err());
    }
}

/// Ids that are no numeric repository id: a node id, a leading zero, a
/// sign, 21 digits, and an empty value.
const NOT_NUMERIC_IDS: [&str; 7] = [
    "R_kgDOV4T0Ig",
    "01468331042",
    "0",
    "+1468331042",
    "-1468331042",
    "123456789012345678901",
    "",
];

#[test]
fn parse_signers_takes_the_numeric_repository_id_only() {
    for id in NOT_NUMERIC_IDS {
        let mut doc = signers_json!();
        doc["signers"][0]["repository"]["id"] = json!(id);
        let err = signers_of(&doc).expect_err(id);
        assert!(err.contains("repository id"), "{id}: {err}");
    }
    for id in [SIGNER_ID, "1", "12345678901234567890"] {
        let mut doc = signers_json!();
        doc["signers"][0]["repository"]["id"] = json!(id);
        let allowed = signers_of(&doc).expect(id);
        assert_eq!(allowed[0].repository_id, id);
    }
}

#[test]
fn the_blessed_list_takes_the_numeric_repository_id_only() {
    for id in NOT_NUMERIC_IDS.into_iter().filter(|id| !id.is_empty()) {
        let err = Blessing::from_list(&format!("# blessed\n{SIGNER_ID}\n{id}\n")).expect_err(id);
        assert!(err.contains("line 3"), "{id}: {err}");
        assert!(err.contains("numeric repository id"), "{id}: {err}");
    }
    // An empty line is a blank line, skipped; it names nobody.
    let blessing = Blessing::from_list("\n\n").expect("blank lines");
    assert!(!blessing.names(""));
    for id in [SIGNER_ID, "1", "12345678901234567890"] {
        assert!(Blessing::from_list(id).expect(id).names(id));
    }
}

// ---- the release memory (tehas-app/tehas-factory#4145) ----

/// A list of one vetted plugin whose entry names `version` at `commit`
/// with `grants`, and a revoked row of another commit beside it. The
/// revoked row is of another version, so it binds no version of the
/// vetted one; it is seen as any row is (R1), never taken.
fn release_list(serial: u64, version: &str, commit: &str, grants: &[&str]) -> VettedList {
    let entry = entry_json(commit, grants, &plugin_world()).replace(
        &format!("\"version\":\"{VERSION}\""),
        &format!("\"version\":\"{version}\""),
    );
    let s = list_json(
        serial,
        "2026-12-31T00:00:00Z",
        &[
            row_json("review", "vetted", Some(&entry)),
            row_json(
                "review-old",
                "revoked",
                Some(&release_entry(
                    "9.9.9",
                    "9999999999999999999999999999999999999999",
                    &["view"],
                    None,
                )),
            ),
        ],
    );
    parse(s.as_bytes()).expect("the release fixture parses")
}

fn accept(record: &AcceptedRecord, list: &VettedList) -> AcceptedRecord {
    let outcome =
        VerifyOutcome::Accepted(Verified::for_fixture(list.clone(), list.serial, signer()));
    accept_candidate(record, outcome, &"c".repeat(64), now()).expect("the list is accepted")
}

const OTHER: &str = "2222222222222222222222222222222222222222";

#[test]
fn moved_tag_is_refused() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    assert_eq!(first.releases.len(), 2, "the release and the revoked row");
    // The same version at another commit: the tag moved.
    let moved = release_list(9, "1.2.0", OTHER, &["view"]);
    let entry = moved.plugins[0].vetted.clone().expect("vetted");
    assert_eq!(
        release_check(&first, "review", &entry),
        Err(ReleaseRefusal::MovedTag {
            repo: entry.repo.clone(),
            version: "1.2.0".to_string(),
            was: COMMIT.to_string(),
            now: OTHER.to_string(),
        })
    );
    // The list is still accepted whole, its revocations with it.
    let next = accept(&first, &moved);
    assert_eq!(next.serial, 9);
    assert!(next.is_revoked(&entry.repo, "9999999999999999999999999999999999999999"));
    // The first binding is kept; the moved one is seen, binds nothing
    // and is not taken (R1, R2).
    assert_eq!(next.releases[..2], first.releases[..]);
    assert_eq!(next.releases[0].commit, COMMIT);
    assert_eq!(next.releases.len(), 3);
    assert!(!next.releases[2].binds && !next.releases[2].taken);
    // which_entry never returns the moved entry.
    let out = which_entry(
        &WhichCase {
            list: &moved,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string()],
        },
        &no_revocations,
        &supports_all,
        &next,
    );
    assert_eq!(
        out,
        Err(HoldReason::Release(ReleaseRefusal::MovedTag {
            repo: entry.repo.clone(),
            version: "1.2.0".to_string(),
            was: COMMIT.to_string(),
            now: OTHER.to_string(),
        }))
    );
    // And it is not auto-approved.
    let bytes = b"moved";
    let fake = Fake(VerifyOutcome::Accepted(Verified::for_fixture(
        moved.clone(),
        9,
        signer(),
    )));
    let pin = Pin {
        commit: OTHER.to_string(),
        ..pin_ok()
    };
    let out = check_auto_approval(
        &fake,
        &ApprovalCase {
            list: bytes,
            bundle: b"b",
            allowed: &[allowed()],
            pin: &pin,
            accepted: &next,
            candidate_digest: &"c".repeat(64),
            now: now(),
            manifest_version: manifest_version(),
            plugin: "review",
        },
    );
    assert!(
        matches!(
            out,
            AutoApproval::Refused(AutoApprovalRefusal::Release(
                ReleaseRefusal::MovedTag { .. }
            ))
        ),
        "{out:?}"
    );
}

#[test]
fn same_version_same_commit_again_is_no_move() {
    let list = release_list(8, "1.2.0", COMMIT, &["view"]);
    let first = accept(&record_with(Vec::new(), Vec::new()), &list);
    assert_eq!(first.releases.len(), 2, "the release is remembered");
    let again = accept(&first, &release_list(9, "1.2.0", COMMIT, &["view"]));
    assert_eq!(again.releases, first.releases, "kept once");
    let entry = list.plugins[0].vetted.clone().expect("vetted");
    assert_eq!(release_check(&again, "review", &entry), Ok(()));
    let run = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string()],
        },
        &no_revocations,
        &supports_all,
        &again,
    )
    .expect("the same release runs");
    assert_eq!(run.commit, COMMIT);
}

#[test]
fn a_new_grant_needs_a_minor_bump() {
    let base = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view", "menu"]),
    );
    let check = |version: &str, grants: &[&str]| {
        let list = release_list(9, version, OTHER, grants);
        release_check(
            &base,
            "review",
            list.plugins[0].vetted.as_ref().expect("vetted"),
        )
    };
    // A patch that asks a new grant.
    assert_eq!(
        check("1.2.1", &["view", "menu", "record"]),
        Err(ReleaseRefusal::GrantNeedsMinor {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.1".to_string(),
            prior: "1.2.0".to_string(),
            grants: vec!["record".to_string()],
        })
    );
    // A minor, or a major, that asks it; a patch that asks less.
    assert_eq!(check("1.3.0", &["view", "menu", "record"]), Ok(()));
    assert_eq!(check("2.0.0", &["view", "menu", "record"]), Ok(()));
    assert_eq!(check("1.2.1", &["view"]), Ok(()));
    assert_eq!(check("1.2.1", &["view", "menu"]), Ok(()));
    // The refused patch is remembered as refused, and the list still
    // lands.
    let grown = release_list(9, "1.2.1", OTHER, &["view", "menu", "record"]);
    let next = accept(&base, &grown);
    assert_eq!(next.releases.len(), 3);
    assert_eq!(next.releases[0], base.releases[0]);
    assert!(!next.releases[2].taken, "{:?}", next.releases[2]);
    // It never runs, and is not approved.
    let out = which_entry(
        &WhichCase {
            list: &grown,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string(), "menu".to_string(), "record".to_string()],
        },
        &no_revocations,
        &supports_all,
        &next,
    );
    assert_eq!(
        out,
        Err(HoldReason::Release(ReleaseRefusal::GrantNeedsMinor {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.1".to_string(),
            prior: "1.2.0".to_string(),
            grants: vec!["record".to_string()],
        }))
    );
    // The highest release before it on the minor is the one compared: a
    // narrower 1.2.1 taken, then a 1.2.2 asking menu back.
    let narrow = accept(&base, &release_list(9, "1.2.1", OTHER, &["view"]));
    assert_eq!(narrow.releases.len(), 3);
    let back = release_list(10, "1.2.2", THIRD, &["view", "menu"]);
    assert!(matches!(
        release_check(&narrow, "review", back.plugins[0].vetted.as_ref().expect("vetted")),
        Err(ReleaseRefusal::GrantNeedsMinor { ref prior, .. }) if prior == "1.2.1"
    ));
}

/// R6: a grant a patch dropped comes back only with a minor bump. The
/// highest taken release below on the line is the measure, not every one.
#[test]
fn a_grant_dropped_in_a_patch_comes_back_only_with_a_minor() {
    let wide = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view", "menu"]),
    );
    let narrow = accept(&wide, &release_list(9, "1.2.1", OTHER, &["view"]));
    assert!(
        narrow.releases.iter().filter(|r| r.taken).count() == 2,
        "both taken: {:?}",
        narrow.releases
    );
    let check = |version: &str| {
        let list = release_list(10, version, THIRD, &["view", "menu"]);
        release_check(&narrow, "review", &named_entry(&list, "review"))
    };
    assert_eq!(
        check("1.2.2"),
        Err(ReleaseRefusal::GrantNeedsMinor {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.2".to_string(),
            prior: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        })
    );
    assert_eq!(check("1.3.0"), Ok(()));
}

/// R6: a version carrying a pre-release is measured against the highest
/// and, by the mirror, the lowest taken release on its whole major.minor
/// line, above or below its own version, so a new commit cannot arrive
/// as a pre-release of a taken patch and widen grants through the gap
/// below that patch, nor through the gap above it. A plain version keeps
/// the highest taken release below and the lowest above.
#[test]
fn a_pre_release_is_measured_against_the_highest_taken_on_its_line() {
    // A wide 1.2.0, then a 1.2.1 taken narrow: the rc of that patch asks
    // the grant the patch dropped, and the taken patch is the measure,
    // though it sorts above the rc.
    let wide = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view", "menu"]),
    );
    let narrow = accept(&wide, &release_list(9, "1.2.1", OTHER, &["view"]));
    let rc = release_list(10, "1.2.1-rc.1", THIRD, &["view", "menu"]);
    let rc_entry = rc.plugins[0].vetted.clone().expect("vetted");
    assert_eq!(
        release_check(&narrow, rc.plugins[0].name.as_str(), &rc_entry),
        Err(ReleaseRefusal::GrantNeedsMinor {
            repo: rc_entry.repo.clone(),
            version: "1.2.1-rc.1".to_string(),
            prior: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        })
    );
    // A pre-release below the only taken release of its line: that
    // release is still the measure, and which_entry never runs the entry.
    let taken = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    let rc = release_list(9, "1.2.0-rc.1", OTHER, &["view", "record"]);
    let rc_entry = rc.plugins[0].vetted.clone().expect("vetted");
    let name = rc.plugins[0].name.as_str();
    assert_eq!(
        release_check(&taken, name, &rc_entry),
        Err(ReleaseRefusal::GrantNeedsMinor {
            repo: rc_entry.repo.clone(),
            version: "1.2.0-rc.1".to_string(),
            prior: "1.2.0".to_string(),
            grants: vec!["record".to_string()],
        })
    );
    let merged = accept(&taken, &rc);
    assert_eq!(
        which_of(&rc, name, &merged),
        Err(HoldReason::Release(ReleaseRefusal::GrantNeedsMinor {
            repo: rc_entry.repo.clone(),
            version: "1.2.0-rc.1".to_string(),
            prior: "1.2.0".to_string(),
            grants: vec!["record".to_string()],
        }))
    );
    // A pre-release before its release still passes: with nothing taken
    // on its line, and with only a lower release taken, asking the same.
    let early = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.1.0", COMMIT, &["view"]),
    );
    let rc = release_list(9, "1.2.0-rc.1", OTHER, &["view", "record"]);
    assert_eq!(
        release_check(&early, rc.plugins[0].name.as_str(), &named_vetted(&rc)),
        Ok(())
    );
    let lower = accept(&early, &release_list(9, "1.2.0", OTHER, &["view"]));
    let rc = release_list(10, "1.2.1-rc.1", THIRD, &["view"]);
    assert_eq!(
        release_check(&lower, rc.plugins[0].name.as_str(), &named_vetted(&rc)),
        Ok(())
    );
    // The mirror side: 1.2.2 taken wide and 1.2.0 taken narrow, the rc
    // of the middle patch asks menu. The highest taken on the line asked
    // it, so the rule below passes; the lowest taken did not, so the
    // mirror refuses.
    let high = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.2", THIRD, &["view", "menu"]),
    );
    let line = accept(&high, &release_list(9, "1.2.0", COMMIT, &["view"]));
    let rc = release_list(10, "1.2.1-rc.1", OTHER, &["view", "menu"]);
    let rc_entry = rc.plugins[0].vetted.clone().expect("vetted");
    assert_eq!(
        release_check(&line, rc.plugins[0].name.as_str(), &rc_entry),
        Err(ReleaseRefusal::GrantNeedsMinorAbove {
            repo: rc_entry.repo.clone(),
            version: "1.2.1-rc.1".to_string(),
            higher: "1.2.0".to_string(),
            grants: vec!["menu".to_string()],
        }),
        "the lowest taken release on the line measures the rc too"
    );
}

/// The vetted entry of the first row of a release fixture list.
fn named_vetted(list: &VettedList) -> Entry {
    list.plugins[0].vetted.clone().expect("the row is vetted")
}

#[test]
fn the_entry_version_is_the_manifest_version() {
    let accepted = record_with(Vec::new(), Vec::new());
    let bytes = list_bytes_of(8);
    let fake = Fake(accepted_outcome(&bytes));
    let pin = pin_ok();
    let case = |manifest_version| ApprovalCase {
        list: &bytes,
        bundle: b"b",
        allowed: &[],
        pin: &pin,
        accepted: &accepted,
        candidate_digest: "c",
        now: now(),
        manifest_version,
        plugin: "review",
    };
    let other = crate::plugin::manifest::Version {
        major: 1,
        minor: 2,
        patch: 1,
    };
    assert_eq!(
        check_auto_approval(&fake, &case(Some(other))),
        AutoApproval::Refused(AutoApprovalRefusal::VersionDiffers {
            entry: VERSION.to_string(),
            manifest: Some(other),
        })
    );
    assert_eq!(
        check_auto_approval(&fake, &case(None)),
        AutoApproval::Refused(AutoApprovalRefusal::VersionDiffers {
            entry: VERSION.to_string(),
            manifest: None,
        })
    );
    assert!(matches!(
        check_auto_approval(&fake, &case(manifest_version())),
        AutoApproval::Approved { serial: 8, .. }
    ));
}

#[test]
fn releases_are_never_dropped() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    assert_eq!(
        first.releases[0],
        Release {
            plugin: "review".to_string(),
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.0".to_string(),
            commit: COMMIT.to_string(),
            grants: vec!["view".to_string()],
            binds: true,
            taken: true,
        }
    );
    // A later list that drops the row keeps the release remembered.
    let empty = parse(list_json(9, "2026-12-31T00:00:00Z", &[]).as_bytes()).expect("empty");
    let next = accept(&first, &empty);
    assert_eq!(next.releases, first.releases);
    // A revoked row is seen, and never taken.
    assert!(next
        .releases
        .iter()
        .any(|r| r.commit.starts_with('9') && r.binds && !r.taken));
    // The record's JSON keeps them, and a record without them is corrupt:
    // the field has no default.
    let text = next.to_json().expect("writes");
    let back = AcceptedRecord::from_json(&text).expect("reads");
    assert_eq!(back.releases, first.releases);
    let mut extra: Value = serde_json::from_str(&text).expect("json");
    extra["releases"][0]["tag"] = json!("v1.2.0");
    assert!(AcceptedRecord::from_json(&extra.to_string()).is_err());
    let mut old: Value = serde_json::from_str(&text).expect("json");
    old.as_object_mut().expect("object").remove("releases");
    assert!(AcceptedRecord::from_json(&old.to_string()).is_err());
    // A rebuilt or initial record starts with none.
    assert!(AcceptedRecord::rebuilt(Vec::new(), Vec::new())
        .releases
        .is_empty());
    assert!(AcceptedRecord::initial().releases.is_empty());
}

// ---- the release memory against a list chosen to move a tag ----

const THIRD: &str = "3333333333333333333333333333333333333333";

/// The release check of `plugin`'s entry.
fn check(record: &AcceptedRecord, plugin: &str, entry: &Entry) -> Result<(), ReleaseRefusal> {
    release_check(record, plugin, entry)
}

/// Whether `out` is the refusal the variant `word` names.
fn named(out: &Result<(), ReleaseRefusal>, word: &str) -> bool {
    format!("{out:?}").starts_with(&format!("Err({word} "))
}

/// An entry of the review repository, or of `repo`, at `version` and
/// `commit` asking `grants`.
fn release_entry(version: &str, commit: &str, grants: &[&str], repo: Option<&str>) -> String {
    let e = entry_json(commit, grants, &plugin_world()).replace(
        &format!("\"version\":\"{VERSION}\""),
        &format!("\"version\":\"{version}\""),
    );
    match repo {
        Some(r) => e.replace("tehas-app/tehas-plugin-review", r),
        None => e,
    }
}

/// A list whose rows are each a vetted plugin of that name and entry.
fn rows_list(serial: u64, rows: &[(&str, String)]) -> VettedList {
    let rows: Vec<String> = rows
        .iter()
        .map(|(name, e)| row_json(name, "vetted", Some(e)))
        .collect();
    parse(list_json(serial, "2026-12-31T00:00:00Z", &rows).as_bytes()).expect("the list parses")
}

fn named_entry(list: &VettedList, plugin: &str) -> Entry {
    list.plugins
        .iter()
        .find(|p| p.name == plugin)
        .and_then(|p| p.vetted.clone())
        .expect("the plugin has an entry")
}

fn which_of(
    list: &VettedList,
    plugin: &str,
    record: &AcceptedRecord,
) -> Result<Running, HoldReason> {
    let given: Vec<String> = ["view", "menu", "record", "net:fetch"]
        .iter()
        .map(|g| g.to_string())
        .collect();
    which_entry(
        &WhichCase {
            list,
            defaults: &defaults_none(),
            plugin,
            blessed: false,
            pins: &pins_empty(),
            grants_given: &given,
        },
        &no_revocations,
        &supports_all,
        record,
    )
}

/// R7: the order of the rows within one list changes nothing. The order
/// of whole lists does matter since tehas-app/tehas-factory#4712: a
/// binding is measured when it is first taken, so which list takes a
/// release first decides what it is measured against. The law holds the
/// row order and names the list-order contrast.
#[test]
fn release_memory_does_not_depend_on_row_order() {
    // The lenses' lists: a 1.2.1 that grows a grant over the 1.2.0 of the
    // same repository, listed before it, then after it.
    let cases: [(&str, &str, &str); 3] = [
        ("aaa", "bbb", "aaa"),
        ("aaa", "review", "review"),
        ("review", "review-b", "review"),
    ];
    for (grown, base, later_name) in cases {
        let grown_row = (
            grown,
            release_entry("1.2.1", OTHER, &["view", "menu"], None),
        );
        let base_row = (base, release_entry("1.2.0", COMMIT, &["view"], None));
        let grown_first = rows_list(8, &[grown_row.clone(), base_row.clone()]);
        let base_first = rows_list(8, &[base_row, grown_row]);
        let empty = record_with(Vec::new(), Vec::new());
        let a = accept(&empty, &grown_first);
        let b = accept(&empty, &base_first);
        assert_eq!(a.releases, b.releases, "{grown} before {base}");
        let later = rows_list(
            9,
            &[(
                later_name,
                release_entry("1.2.2", THIRD, &["view", "menu"], None),
            )],
        );
        for (list, name) in [
            (&grown_first, grown),
            (&grown_first, base),
            (&later, later_name),
        ] {
            let e = named_entry(list, name);
            assert_eq!(
                check(&a, name, &e),
                check(&b, name, &e),
                "{name} {}",
                e.version
            );
        }
        // R6 measures a plugin against its own taken releases: the grown
        // 1.2.1 of another plugin than the 1.2.0 is taken in either order.
        let grown_entry = named_entry(&grown_first, grown);
        assert_eq!(check(&a, grown, &grown_entry), Ok(()), "{grown}");
    }
    // The contrast, by name: the order of whole lists matters. Taken
    // wide first, the higher narrow release runs against it; taken
    // narrow first, it bounds the line and the mirror refuses the wide
    // lower one.
    let empty = record_with(Vec::new(), Vec::new());
    let wide_row = (
        "review",
        release_entry("1.2.0", COMMIT, &["view", "menu"], None),
    );
    let narrow_row = ("review", release_entry("1.2.1", OTHER, &["view"], None));
    let wide_low = rows_list(8, std::slice::from_ref(&wide_row));
    let narrow_high = rows_list(9, std::slice::from_ref(&narrow_row));
    let both = accept(&accept(&empty, &wide_low), &narrow_high);
    assert!(
        both.releases
            .iter()
            .any(|r| r.version == "1.2.0" && r.taken && r.grants.len() == 2)
            && both
                .releases
                .iter()
                .any(|r| r.version == "1.2.1" && r.taken),
        "taken wide first, both run: {:?}",
        both.releases
    );
    let narrow_high = rows_list(8, &[narrow_row]);
    let wide_low = rows_list(9, &[wide_row]);
    let tried = accept(&accept(&empty, &narrow_high), &wide_low);
    assert_eq!(
        check(&tried, "review", &named_entry(&wide_low, "review")),
        Err(ReleaseRefusal::GrantNeedsMinorAbove {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.0".to_string(),
            higher: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        }),
        "taken narrow first, the mirror refuses the wide lower one"
    );
}

#[test]
fn a_refused_release_keeps_its_tag() {
    let base = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    // 1.2.1 at OTHER asks a new grant: refused, and remembered.
    let next = accept(&base, &release_list(9, "1.2.1", OTHER, &["view", "record"]));
    assert_eq!(next.releases.len(), 3, "the refused binding is remembered");
    // 1.2.1 at a third commit later: the tag moved.
    let moved = release_list(10, "1.2.1", THIRD, &["view"]);
    assert_eq!(
        check(&next, "review", &named_entry(&moved, "review")),
        Err(ReleaseRefusal::MovedTag {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.1".to_string(),
            was: OTHER.to_string(),
            now: THIRD.to_string(),
        })
    );
    assert!(which_of(&moved, "review", &accept(&next, &moved)).is_err());
    // Grants are compared with the releases the host took only: a 1.2.2
    // asking the refused grant is measured against 1.2.0.
    let again = release_list(10, "1.2.2", THIRD, &["view", "record"]);
    assert_eq!(
        check(&next, "review", &named_entry(&again, "review")),
        Err(ReleaseRefusal::GrantNeedsMinor {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.2".to_string(),
            prior: "1.2.0".to_string(),
            grants: vec!["record".to_string()],
        })
    );
}

#[test]
fn the_release_memory_reads_a_repository_in_any_case() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    for repo in [
        "Tehas-App/Tehas-Plugin-Review",
        "TEHAS-APP/TEHAS-PLUGIN-REVIEW",
    ] {
        let moved = rows_list(
            9,
            &[(
                "review",
                release_entry("1.2.0", OTHER, &["view"], Some(repo)),
            )],
        );
        let e = named_entry(&moved, "review");
        assert_eq!(
            check(&first, "review", &e),
            Err(ReleaseRefusal::MovedTag {
                repo: repo.to_string(),
                version: "1.2.0".to_string(),
                was: COMMIT.to_string(),
                now: OTHER.to_string(),
            }),
            "{repo}"
        );
        let next = accept(&first, &moved);
        assert_eq!(
            next.releases[..2],
            first.releases[..],
            "{repo}: the first binding is kept"
        );
        assert!(
            !next.releases[2].binds,
            "{repo}: the moved one binds nothing"
        );
        assert!(which_of(&moved, "review", &next).is_err(), "{repo}");
    }
}

#[test]
fn a_known_plugin_from_another_repository_is_refused() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    let renamed = "tehas-app/tehas-plugin-review-renamed";
    for (version, manifest) in [
        ("1.2.0", (1, 2, 0)),
        ("1.2.1", (1, 2, 1)),
        ("2.0.0", (2, 0, 0)),
    ] {
        let moved = rows_list(
            9,
            &[(
                "review",
                release_entry(version, OTHER, &["view"], Some(renamed)),
            )],
        );
        let e = named_entry(&moved, "review");
        let out = check(&first, "review", &e);
        assert!(named(&out, "RepoDiffers"), "{version}: {out:?}");
        let next = accept(&first, &moved);
        assert!(
            named(&check(&next, "review", &e), "RepoDiffers"),
            "{version}"
        );
        assert!(which_of(&moved, "review", &next).is_err(), "{version}");
        let pin = Pin {
            repo: renamed.to_string(),
            commit: OTHER.to_string(),
            dist_sha256: HASH.to_string(),
        };
        assert!(
            matches!(
                approval_for(&moved, &first, "review", &pin, manifest),
                AutoApproval::Refused(AutoApprovalRefusal::Release(_))
            ),
            "{version}"
        );
    }
}

#[test]
fn the_same_binding_may_not_ask_more() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    let grown = release_list(9, "1.2.0", COMMIT, &["view", "net:fetch"]);
    let e = named_entry(&grown, "review");
    let out = check(&first, "review", &e);
    assert!(out.is_err(), "{out:?}");
    let next = accept(&first, &grown);
    assert_eq!(
        next.releases, first.releases,
        "the binding keeps its grants"
    );
    assert_eq!(check(&next, "review", &e), out);
    assert!(which_of(&grown, "review", &next).is_err());
    // The same binding asking what it asked, or less, is the release.
    let same = release_list(9, "1.2.0", COMMIT, &["view"]);
    assert_eq!(
        check(&next, "review", &named_entry(&same, "review")),
        Ok(())
    );
}

#[test]
fn auto_approval_judges_against_the_memory_after_the_merge() {
    let empty = record_with(Vec::new(), Vec::new());
    // A 1.2.1 that grows a grant over the plugin's taken 1.2.0.
    let base = accept(
        &empty,
        &rows_list(
            8,
            &[("review", release_entry("1.2.0", COMMIT, &["view"], None))],
        ),
    );
    let list = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.1", OTHER, &["view", "record"], None),
        )],
    );
    let pin = Pin {
        commit: OTHER.to_string(),
        ..pin_ok()
    };
    let out = approval_for(&list, &base, "review", &pin, (1, 2, 1));
    let after = accept(&base, &list);
    let e = named_entry(&list, "review");
    assert!(check(&after, "review", &e).is_err());
    assert_eq!(
        out,
        AutoApproval::Refused(AutoApprovalRefusal::Release(
            check(&after, "review", &e).expect_err("refused")
        ))
    );
    // One list binding 1.2.0 to two commits: neither is approved, and
    // neither runs after the accept, in either order.
    let x = ("x", release_entry("1.2.0", COMMIT, &["view"], None));
    let y = ("y", release_entry("1.2.0", OTHER, &["view"], None));
    let xy = rows_list(8, &[x.clone(), y.clone()]);
    let yx = rows_list(8, &[y, x]);
    assert_eq!(accept(&empty, &xy).releases, accept(&empty, &yx).releases);
    for (name, commit) in [("x", COMMIT), ("y", OTHER)] {
        let pin = Pin {
            commit: commit.to_string(),
            ..pin_ok()
        };
        let out = approval_for(&xy, &empty, name, &pin, (1, 2, 0));
        assert!(
            matches!(
                out,
                AutoApproval::Refused(AutoApprovalRefusal::Release(
                    ReleaseRefusal::MovedTag { .. }
                ))
            ),
            "{name}: {out:?}"
        );
        let after = accept(&empty, &xy);
        assert!(which_of(&xy, name, &after).is_err(), "{name}");
    }
}

/// The record a host rebuilds, keeping the revocations and the releases
/// its caller still holds.
fn rebuild(revocations: Vec<Revocation>, releases: Vec<Release>) -> AcceptedRecord {
    AcceptedRecord::rebuilt(revocations, releases)
}

#[test]
fn a_rebuilt_record_keeps_the_releases_its_caller_holds() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    let rebuilt = rebuild(first.revocations.clone(), first.releases.clone());
    assert_eq!(rebuilt.releases, first.releases);
    assert_eq!(rebuilt.serial, 0, "nothing else of the lost record is kept");
    let moved = release_list(9, "1.2.0", OTHER, &["view"]);
    assert!(matches!(
        check(&rebuilt, "review", &named_entry(&moved, "review")),
        Err(ReleaseRefusal::MovedTag { .. })
    ));
}

#[test]
fn a_signer_workflow_is_vet_yml_on_main_only() {
    let file = |workflow: &str| {
        format!(
            "{{\"api\":1,\"signers\":[{{\"issuer\":\"{ISSUER}\",\"address\":\"{SIGNER_ADDRESS}\",\"repository\":{{\"name\":\"{PRODUCER}\",\"id\":\"{SIGNER_ID}\"}},\
             \"workflow\":\"{workflow}\",\"source_ref\":\"refs/heads/main\",\"triggers\":[\"push\"]}}]}}"
        )
    };
    assert!(parse_signers(file(WORKFLOW).as_bytes()).is_ok());
    for branch in ["attacker-branch", "Main", "main2", "release", "main/x"] {
        let workflow = format!("{PRODUCER}/.github/workflows/vet.yml@refs/heads/{branch}");
        let out = parse_signers(file(&workflow).as_bytes());
        assert!(
            out.as_ref().is_err_and(|e| e.contains("refs/heads/main")),
            "{branch}: {out:?}"
        );
    }
}

#[test]
fn which_entry_names_the_release_refusal() {
    let first = accept(
        &record_with(Vec::new(), Vec::new()),
        &release_list(8, "1.2.0", COMMIT, &["view"]),
    );
    let moved = release_list(9, "1.2.0", OTHER, &["view"]);
    let next = accept(&first, &moved);
    let out = which_of(&moved, "review", &next);
    assert!(
        format!("{out:?}").starts_with("Err(Release(MovedTag "),
        "{out:?}"
    );
    // A blessed plugin whose only default is no release names it too.
    let defaults = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: "review".to_string(),
            list_serial: 9,
            expires: None,
            entry: named_entry(&moved, "review"),
        }],
    };
    let out = which_entry(
        &WhichCase {
            list: &moved,
            defaults: &defaults,
            plugin: "review",
            blessed: true,
            pins: &pins_empty(),
            grants_given: &["view".to_string()],
        },
        &no_revocations,
        &supports_all,
        &next,
    );
    assert!(
        format!("{out:?}").starts_with("Err(Release(MovedTag "),
        "{out:?}"
    );
}

// ---- round five: the rules of the release memory, each held by a law ----

/// A list whose rows are each a plugin of that name, state and entry.
fn state_list(serial: u64, rows: &[(&str, &str, String)]) -> VettedList {
    let rows: Vec<String> = rows
        .iter()
        .map(|(name, state, e)| row_json(name, state, Some(e)))
        .collect();
    parse(list_json(serial, "2026-12-31T00:00:00Z", &rows).as_bytes()).expect("the list parses")
}

/// which_entry of `plugin` with the record's own revocations.
fn which_kept(
    list: &VettedList,
    plugin: &str,
    record: &AcceptedRecord,
) -> Result<Running, HoldReason> {
    let given: Vec<String> = ["view", "menu", "record", "net:fetch"]
        .iter()
        .map(|g| g.to_string())
        .collect();
    which_entry(
        &WhichCase {
            list,
            defaults: &defaults_none(),
            plugin,
            blessed: false,
            pins: &pins_empty(),
            grants_given: &given,
        },
        &|repo: &str, commit: &str| record.is_revoked(repo, commit),
        &supports_all,
        record,
    )
}

/// The approval of `plugin`'s pin.
fn approval_for(
    list: &VettedList,
    record: &AcceptedRecord,
    plugin: &str,
    pin: &Pin,
    version: (u32, u32, u32),
) -> AutoApproval {
    let fake = Fake(VerifyOutcome::Accepted(Verified::for_fixture(
        list.clone(),
        list.serial,
        signer(),
    )));
    check_auto_approval(
        &fake,
        &ApprovalCase {
            list: b"candidate",
            bundle: b"b",
            allowed: &[allowed()],
            pin,
            accepted: record,
            candidate_digest: &"d".repeat(64),
            now: now(),
            manifest_version: Some(crate::plugin::manifest::Version {
                major: version.0,
                minor: version.1,
                patch: version.2,
            }),
            plugin,
        },
    )
}

/// The memory after the review plugin took 1.2.0 at COMMIT with `grants`.
fn took_review(grants: &[&str]) -> AcceptedRecord {
    accept(
        &record_with(Vec::new(), Vec::new()),
        &rows_list(
            8,
            &[("review", release_entry("1.2.0", COMMIT, grants, None))],
        ),
    )
}

const RENAMED: &str = "tehas-app/tehas-plugin-review-renamed";

/// R1 and R2: a version seen only on a revoked row is seen, and its
/// commit is the version's commit for good (Correctness medium).
#[test]
fn a_version_seen_only_revoked_keeps_its_tag() {
    let base = took_review(&["view"]);
    let revoked_row = state_list(
        8,
        &[(
            "review",
            "revoked",
            release_entry("1.2.1", OTHER, &["view"], None),
        )],
    );
    let seen = accept(&base, &revoked_row);
    let moved = rows_list(
        9,
        &[("review", release_entry("1.2.1", THIRD, &["view"], None))],
    );
    let e = named_entry(&moved, "review");
    assert_eq!(
        check(&seen, "review", &e),
        Err(ReleaseRefusal::MovedTag {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.1".to_string(),
            was: OTHER.to_string(),
            now: THIRD.to_string(),
        })
    );
    let after = accept(&seen, &moved);
    assert!(which_kept(&moved, "review", &after).is_err());
}

/// R4 and R5: a binding first seen refused and later taken is taken with
/// the later grants, and may not grow past them (SecondCorrectness medium).
#[test]
fn a_binding_refused_then_taken_is_taken_with_its_grants() {
    let base = took_review(&["view", "menu"]);
    let wide = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.1", OTHER, &["view", "menu", "record"], None),
        )],
    );
    let refused = accept(&base, &wide);
    assert!(named(
        &check(&refused, "review", &named_entry(&wide, "review")),
        "GrantNeedsMinor"
    ));
    let narrow = rows_list(
        10,
        &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
    );
    let taken = accept(&refused, &narrow);
    assert_eq!(
        check(&taken, "review", &named_entry(&narrow, "review")),
        Ok(())
    );
    assert_eq!(
        which_kept(&narrow, "review", &taken).map(|r| r.commit),
        Ok(OTHER.to_string())
    );
    let row = taken
        .releases
        .iter()
        .find(|r| r.version == "1.2.1")
        .expect("the binding is remembered");
    assert!(row.taken, "{row:?}");
    assert_eq!(row.grants, vec!["view".to_string()]);
    let grown = rows_list(
        11,
        &[(
            "review",
            release_entry("1.2.1", OTHER, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&taken, "review", &named_entry(&grown, "review")),
        Err(ReleaseRefusal::BindingGrew {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.1".to_string(),
            commit: OTHER.to_string(),
            grants: vec!["menu".to_string()],
        })
    );
    assert!(which_kept(&grown, "review", &accept(&taken, &grown)).is_err());
}

/// R3: a plugin known only by refused rows keeps its first repository
/// (Security medium, both of its inputs).
#[test]
fn a_plugin_known_only_by_refused_rows_keeps_its_repository() {
    let empty = record_with(Vec::new(), Vec::new());
    // The plugin's first rows are refused: a split version.
    let split = rows_list(
        8,
        &[
            ("review", release_entry("1.2.0", COMMIT, &["view"], None)),
            ("helper", release_entry("1.2.0", OTHER, &["view"], None)),
        ],
    );
    let seen = accept(&empty, &split);
    assert!(named(
        &check(&seen, "review", &named_entry(&split, "review")),
        "MovedTag"
    ));
    for version in ["1.2.0", "1.2.1"] {
        let renamed = rows_list(
            9,
            &[(
                "review",
                release_entry(version, THIRD, &["view", "menu"], Some(RENAMED)),
            )],
        );
        let e = named_entry(&renamed, "review");
        assert_eq!(
            check(&seen, "review", &e),
            Err(ReleaseRefusal::RepoDiffers {
                plugin: "review".to_string(),
                was: "tehas-app/tehas-plugin-review".to_string(),
                now: RENAMED.to_string(),
            }),
            "{version}"
        );
        assert!(which_kept(&renamed, "review", &accept(&seen, &renamed)).is_err());
    }
    // The plugin's first row is revoked: it is seen all the same.
    let revoked_first = state_list(
        8,
        &[(
            "review",
            "revoked",
            release_entry("1.2.1", OTHER, &["view", "menu"], None),
        )],
    );
    let seen = accept(&empty, &revoked_first);
    let renamed = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.1", THIRD, &["view", "menu"], Some(RENAMED)),
        )],
    );
    assert!(named(
        &check(&seen, "review", &named_entry(&renamed, "review")),
        "RepoDiffers"
    ));
}

/// R5 is per plugin: two plugins of one binding with other grants are two
/// bindings, whatever their names (SecondCorrectness low).
#[test]
fn binding_grew_is_per_plugin() {
    let empty = record_with(Vec::new(), Vec::new());
    for (a, b) in [("aaa", "bbb"), ("bbb", "aaa")] {
        let list = rows_list(
            8,
            &[
                (a, release_entry("1.2.0", COMMIT, &["view"], None)),
                (b, release_entry("1.2.0", COMMIT, &["view", "menu"], None)),
            ],
        );
        let after = accept(&empty, &list);
        for name in [a, b] {
            assert_eq!(
                check(&after, name, &named_entry(&list, name)),
                Ok(()),
                "{name}"
            );
            assert!(which_kept(&list, name, &after).is_ok(), "{name}");
        }
    }
}

/// The order of taking, one side: a taken release is measured only when
/// it is first taken. With 1.2.0 and 1.2.2 taken wide, a 1.2.1 taken
/// late narrow keeps the taken 1.2.2 running (tehas-app/tehas-factory#4712).
#[test]
fn a_taken_higher_patch_keeps_running_when_a_lower_patch_arrives_late() {
    let empty = record_with(Vec::new(), Vec::new());
    let first = accept(
        &empty,
        &rows_list(
            8,
            &[(
                "review",
                release_entry("1.2.0", COMMIT, &["view", "menu"], None),
            )],
        ),
    );
    let second = accept(
        &first,
        &rows_list(
            9,
            &[(
                "review",
                release_entry("1.2.2", THIRD, &["view", "menu"], None),
            )],
        ),
    );
    let third = accept(
        &second,
        &rows_list(
            10,
            &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
        ),
    );
    let grants = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<String>>();
    for (version, words) in [
        ("1.2.0", ["view", "menu"].as_slice()),
        ("1.2.2", ["view", "menu"].as_slice()),
        ("1.2.1", ["view"].as_slice()),
    ] {
        assert!(
            third
                .releases
                .iter()
                .any(|r| r.taken && r.version == version && r.grants == grants(words)),
            "{version} is taken: {:?}",
            third.releases
        );
    }
    // The taken 1.2.2 answers to its first measure, and it runs: the
    // lower patch taken late never measures it again.
    let high = rows_list(
        11,
        &[(
            "review",
            release_entry("1.2.2", THIRD, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&third, "review", &named_entry(&high, "review")),
        Ok(()),
        "the taken 1.2.2 is not measured against the late 1.2.1"
    );
    let out = which_kept(&high, "review", &accept(&third, &high));
    assert_eq!(
        out.map(|r| r.commit),
        Ok(THIRD.to_string()),
        "the taken 1.2.2 keeps running"
    );
}

/// The order of taking, the issue's second case: the release that
/// bounds the next patch is a taken, running one. With 1.2.2 taken wide
/// and 1.2.0 taken late narrow, 1.2.2 never becomes a refused release,
/// so a 1.2.3 asking what 1.2.2 asked is taken (tehas-app/tehas-factory#4712).
#[test]
fn a_refused_release_does_not_bound_the_next_patch() {
    let empty = record_with(Vec::new(), Vec::new());
    let first = accept(
        &empty,
        &rows_list(
            8,
            &[(
                "review",
                release_entry("1.2.2", THIRD, &["view", "menu"], None),
            )],
        ),
    );
    let second = accept(
        &first,
        &rows_list(
            9,
            &[("review", release_entry("1.2.0", COMMIT, &["view"], None))],
        ),
    );
    // The late 1.2.0 asks no grant the taken 1.2.2 did not ask, so both
    // stand taken and 1.2.2 still runs: no refused release bounds from
    // the memory.
    let high = rows_list(
        10,
        &[(
            "review",
            release_entry("1.2.2", THIRD, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&second, "review", &named_entry(&high, "review")),
        Ok(()),
        "1.2.2 stays a release the host takes"
    );
    let out = which_kept(&high, "review", &second);
    assert_eq!(
        out.map(|r| r.commit),
        Ok(THIRD.to_string()),
        "1.2.2 runs while the 1.2.0 sits below it"
    );
    let third = accept(
        &second,
        &rows_list(
            11,
            &[(
                "review",
                release_entry("1.2.3", OTHER, &["view", "menu"], None),
            )],
        ),
    );
    assert!(
        third.releases.iter().any(|r| r.taken
            && r.version == "1.2.3"
            && r.grants == vec!["view".to_string(), "menu".to_string()]),
        "1.2.3 is taken against the running 1.2.2: {:?}",
        third.releases
    );
}

/// The mirror: a downgrade within a line gains no grant. With 1.2.1
/// taken narrow, a later list naming only 1.2.0 wide is refused: menu
/// is a grant the lowest taken release above, 1.2.1, did not ask
/// (tehas-app/tehas-factory#4712).
#[test]
fn a_release_below_a_taken_one_gains_no_grant() {
    let empty = record_with(Vec::new(), Vec::new());
    let high = accept(
        &empty,
        &rows_list(
            8,
            &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
        ),
    );
    let low = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.0", COMMIT, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&high, "review", &named_entry(&low, "review")),
        Err(ReleaseRefusal::GrantNeedsMinorAbove {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.0".to_string(),
            higher: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        }),
        "menu is a gain the lowest taken above did not ask"
    );
    // The refused row is seen, never taken, and it never runs.
    let after = accept(&high, &low);
    assert!(
        after
            .releases
            .iter()
            .any(|r| r.version == "1.2.0" && !r.taken),
        "the refused row is seen and not taken: {:?}",
        after.releases
    );
    assert!(
        which_kept(&low, "review", &after).is_err(),
        "it does not run"
    );
}

/// The freeze never outlives a revocation: a revoked release stops
/// running whatever order the lists came in, with the lower patch
/// arriving before the revocation or after it, and no later vetted row
/// of the same binding brings it back (tehas-app/tehas-factory#4712).
#[test]
fn a_revoked_release_stops_running_whatever_order_the_lists_came_in() {
    let empty = record_with(Vec::new(), Vec::new());
    let taken_high = accept(
        &empty,
        &rows_list(
            8,
            &[(
                "review",
                release_entry("1.2.2", THIRD, &["view", "menu"], None),
            )],
        ),
    );
    let late_low = rows_list(
        9,
        &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
    );
    // Order one: the lower patch is taken first, then the revocation.
    let with_low = accept(&taken_high, &late_low);
    let revoked_row = state_list(
        10,
        &[(
            "review",
            "revoked",
            release_entry("1.2.2", THIRD, &["view", "menu"], None),
        )],
    );
    let after = accept(&with_low, &revoked_row);
    assert_eq!(
        which_kept(&revoked_row, "review", &after),
        Err(HoldReason::AllRevoked),
        "the revoked 1.2.2 stops after the late lower patch"
    );
    // Order two: the revocation first, the lower patch after.
    let revoked_first = accept(&taken_high, &revoked_row);
    let later_low = rows_list(
        11,
        &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
    );
    let after = accept(&revoked_first, &later_low);
    assert_eq!(
        which_kept(&revoked_row, "review", &after),
        Err(HoldReason::AllRevoked),
        "the revoked 1.2.2 stops with the lower patch taken after"
    );
    // The freeze brings it back in neither order: a later vetted row of
    // the same binding is gone all the same, the revocation never drops.
    let again = rows_list(
        12,
        &[(
            "review",
            release_entry("1.2.2", THIRD, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        which_kept(&again, "review", &accept(&after, &again)),
        Err(HoldReason::AllRevoked),
        "the frozen taken row does not run once revoked"
    );
}

/// The mirror counts taken rows alone: a row above that was refused or
/// is only seen never bounds the entry below it, whatever grants it
/// asked; the control is the same row taken, which bounds and is named
/// (tehas-app/tehas-factory#4712).
#[test]
fn a_refused_or_only_seen_row_above_never_counts() {
    let empty = record_with(Vec::new(), Vec::new());
    // Refused above: another plugin binds 1.2.1 at COMMIT, so the row of
    // 1.2.1 at another commit is refused by the moved tag and only seen.
    let bound = accept(
        &empty,
        &rows_list(
            8,
            &[("aaa", release_entry("1.2.1", COMMIT, &["view"], None))],
        ),
    );
    let moved = rows_list(
        9,
        &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
    );
    let refused = accept(&bound, &moved);
    assert!(
        refused
            .releases
            .iter()
            .any(|r| r.plugin == "review" && r.version == "1.2.1" && !r.taken),
        "the moved row is seen and not taken: {:?}",
        refused.releases
    );
    // The entry below asks menu, which no taken row of its own asked.
    let low = rows_list(
        10,
        &[(
            "review",
            release_entry("1.2.0", THIRD, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&refused, "review", &named_entry(&low, "review")),
        Ok(()),
        "a refused row above never counts"
    );
    let after = accept(&refused, &low);
    assert!(
        after
            .releases
            .iter()
            .any(|r| r.plugin == "review" && r.version == "1.2.0" && r.taken),
        "the entry below is taken: {:?}",
        after.releases
    );
    // Only seen above: the row is revoked, so it is seen and never taken.
    let revoked_above = state_list(
        8,
        &[(
            "review",
            "revoked",
            release_entry("1.2.1", OTHER, &["view"], None),
        )],
    );
    let seen = accept(&empty, &revoked_above);
    let low = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.0", COMMIT, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&seen, "review", &named_entry(&low, "review")),
        Ok(()),
        "a revoked row above never counts"
    );
    let after = accept(&seen, &low);
    assert!(
        after
            .releases
            .iter()
            .any(|r| r.version == "1.2.0" && r.taken),
        "the entry below is taken: {:?}",
        after.releases
    );
    // The control: the same row taken bounds, and the refusal names it.
    let taken_above = accept(
        &empty,
        &rows_list(
            8,
            &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
        ),
    );
    assert_eq!(
        check(&taken_above, "review", &named_entry(&low, "review")),
        Err(ReleaseRefusal::GrantNeedsMinorAbove {
            repo: "tehas-app/tehas-plugin-review".to_string(),
            version: "1.2.0".to_string(),
            higher: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        }),
        "a taken row above counts"
    );
}

/// The freeze covers taken rows alone: a row refused first is not
/// frozen, it is measured again when a later list presents it, and it
/// still never runs (tehas-app/tehas-factory#4712).
#[test]
fn a_refused_row_is_measured_when_it_is_taken() {
    let empty = record_with(Vec::new(), Vec::new());
    let narrow = accept(
        &empty,
        &rows_list(
            8,
            &[("review", release_entry("1.2.1", OTHER, &["view"], None))],
        ),
    );
    let want = Err(ReleaseRefusal::GrantNeedsMinor {
        repo: "tehas-app/tehas-plugin-review".to_string(),
        version: "1.2.2".to_string(),
        prior: "1.2.1".to_string(),
        grants: vec!["menu".to_string()],
    });
    let wide = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.2", THIRD, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&narrow, "review", &named_entry(&wide, "review")),
        want,
        "the wide row is refused by the highest taken below"
    );
    let refused = accept(&narrow, &wide);
    assert!(
        refused
            .releases
            .iter()
            .any(|r| r.version == "1.2.2" && r.commit == THIRD && !r.taken),
        "the refused row is seen and not taken: {:?}",
        refused.releases
    );
    // Presenting it again measures it once more: the same refusal, not a
    // frozen answer.
    let again = rows_list(
        10,
        &[(
            "review",
            release_entry("1.2.2", THIRD, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&refused, "review", &named_entry(&again, "review")),
        want,
        "the never-taken row is measured again"
    );
    assert!(
        which_kept(&again, "review", &accept(&refused, &again)).is_err(),
        "it never runs"
    );
}

/// R4: a binding taken once is not measured again. The freeze keeps a
/// taken release runnable when a lower patch is taken late after it and
/// it is presented again, whatever the lower one asked
/// (tehas-app/tehas-factory#4712).
#[test]
fn a_taken_release_is_not_measured_again() {
    let empty = record_with(Vec::new(), Vec::new());
    let high = rows_list(
        8,
        &[(
            "review",
            release_entry("1.2.1", OTHER, &["view", "menu"], None),
        )],
    );
    let first = accept(&empty, &high);
    assert_eq!(
        check(&first, "review", &named_entry(&high, "review")),
        Ok(())
    );
    let low = rows_list(
        9,
        &[("review", release_entry("1.2.0", COMMIT, &["view"], None))],
    );
    let both = accept(&first, &low);
    assert_eq!(check(&both, "review", &named_entry(&low, "review")), Ok(()));
    // The taken 1.2.1 asked menu and the late 1.2.0 did not: without the
    // freeze the rule against the taken releases below would measure the
    // 1.2.1 again and refuse it here.
    let again = rows_list(
        10,
        &[(
            "review",
            release_entry("1.2.1", OTHER, &["view", "menu"], None),
        )],
    );
    assert_eq!(
        check(&both, "review", &named_entry(&again, "review")),
        Ok(()),
        "the taken release is not measured again"
    );
    assert_eq!(
        which_kept(&again, "review", &accept(&both, &again)).map(|r| r.commit),
        Ok(OTHER.to_string()),
        "it keeps running"
    );
}

/// R1, R2 and R7: a version one list revokes at one commit and vets at
/// another binds neither, in either order (Adversarial low).
#[test]
fn a_version_revoked_and_vetted_in_one_list_binds_neither() {
    let empty = record_with(Vec::new(), Vec::new());
    let a = (
        "a",
        "revoked",
        release_entry("1.2.0", COMMIT, &["view"], None),
    );
    let b = (
        "b",
        "vetted",
        release_entry("1.2.0", OTHER, &["view", "net:fetch"], None),
    );
    let ab = state_list(8, &[a.clone(), b.clone()]);
    let ba = state_list(8, &[b, a]);
    let after = accept(&empty, &ab);
    assert_eq!(after, accept(&empty, &ba));
    assert_eq!(after.releases.len(), 2, "both are seen");
    assert!(after.releases.iter().all(|r| !r.taken));
    assert!(named(
        &check(&after, "b", &named_entry(&ab, "b")),
        "MovedTag"
    ));
    assert!(which_kept(&ab, "b", &after).is_err());
}

/// R8: the approval reads the pinned plugin's row alone, a decoy row of
/// another plugin at the same commit first or last (Adversarial medium).
#[test]
fn approval_reads_the_pinned_plugins_row_with_a_decoy_first_and_last() {
    let base = took_review(&["view"]);
    let decoy = (
        "aaa",
        release_entry("1.2.0", OTHER, &["view", "net:fetch"], Some(RENAMED)),
    );
    let review = (
        "review",
        release_entry("1.2.0", OTHER, &["view", "net:fetch"], Some(RENAMED)),
    );
    let pin = Pin {
        repo: RENAMED.to_string(),
        commit: OTHER.to_string(),
        dist_sha256: HASH.to_string(),
    };
    for list in [
        rows_list(9, &[decoy.clone(), review.clone()]),
        rows_list(9, &[review.clone(), decoy.clone()]),
    ] {
        let after = accept(&base, &list);
        let out = approval_for(&list, &base, "review", &pin, (1, 2, 0));
        assert!(
            matches!(
                out,
                AutoApproval::Refused(AutoApprovalRefusal::Release(
                    ReleaseRefusal::RepoDiffers { .. }
                ))
            ),
            "{out:?}"
        );
        assert!(which_kept(&list, "review", &after).is_err());
        // The decoy is a plugin of its own: its pin is approved, and it
        // runs that commit.
        let out = approval_for(&list, &base, "aaa", &pin, (1, 2, 0));
        assert!(matches!(out, AutoApproval::Approved { .. }), "{out:?}");
        assert_eq!(
            which_kept(&list, "aaa", &after).map(|r| r.commit),
            Ok(OTHER.to_string())
        );
    }
}

/// R8: two plugins of one repository at one commit and one dist hash are
/// each judged as themselves (Correctness low, Security low).
#[test]
fn approval_of_two_plugins_of_one_repository_at_one_commit() {
    let empty = record_with(Vec::new(), Vec::new());
    let base = accept(
        &empty,
        &rows_list(
            8,
            &[("aa", release_entry("1.2.0", COMMIT, &["view"], None))],
        ),
    );
    let aa = ("aa", release_entry("1.2.1", OTHER, &["view", "menu"], None));
    let bb = ("bb", release_entry("1.2.1", OTHER, &["view"], None));
    let pin = Pin {
        commit: OTHER.to_string(),
        ..pin_ok()
    };
    for list in [
        rows_list(9, &[aa.clone(), bb.clone()]),
        rows_list(9, &[bb.clone(), aa.clone()]),
    ] {
        let after = accept(&base, &list);
        let refusal = check(&after, "aa", &named_entry(&list, "aa")).expect_err("aa grows");
        assert_eq!(
            approval_for(&list, &base, "aa", &pin, (1, 2, 1)),
            AutoApproval::Refused(AutoApprovalRefusal::Release(refusal.clone()))
        );
        assert_eq!(
            which_kept(&list, "aa", &after),
            Err(HoldReason::Release(refusal))
        );
        assert!(matches!(
            approval_for(&list, &base, "bb", &pin, (1, 2, 1)),
            AutoApproval::Approved { .. }
        ));
        assert_eq!(
            which_kept(&list, "bb", &after).map(|r| r.commit),
            Ok(OTHER.to_string())
        );
    }
    // A plugin taken from another repository, listed beside one of the
    // same commit: its pin names its own refusal.
    let other = accept(
        &empty,
        &rows_list(
            8,
            &[(
                "reviewb",
                release_entry("1.1.0", THIRD, &["view"], Some("tehas-app/other-repo")),
            )],
        ),
    );
    let list = rows_list(
        9,
        &[
            ("review", release_entry("1.2.0", COMMIT, &["view"], None)),
            ("reviewb", release_entry("1.2.0", COMMIT, &["view"], None)),
        ],
    );
    let out = approval_for(&list, &other, "reviewb", &pin_ok(), (1, 2, 0));
    assert!(
        matches!(
            out,
            AutoApproval::Refused(AutoApprovalRefusal::Release(
                ReleaseRefusal::RepoDiffers { .. }
            ))
        ),
        "{out:?}"
    );
    assert!(matches!(
        which_kept(&list, "reviewb", &accept(&other, &list)),
        Err(HoldReason::Release(ReleaseRefusal::RepoDiffers { .. }))
    ));
}

/// R9: a revocation reads its repository ASCII case folded, as the memory
/// does (SecondCorrectness low, Adversarial low).
#[test]
fn revocations_read_a_repository_in_any_case() {
    let empty = record_with(Vec::new(), Vec::new());
    let revoking = state_list(
        8,
        &[(
            "review",
            "revoked",
            release_entry("1.2.1", OTHER, &["view"], None),
        )],
    );
    let record = accept(&empty, &revoking);
    let variant = "Tehas-App/Tehas-Plugin-Review";
    assert!(record.is_revoked(variant, OTHER));
    let list = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.1", OTHER, &["view"], Some(variant)),
        )],
    );
    let pin = Pin {
        repo: variant.to_string(),
        commit: OTHER.to_string(),
        dist_sha256: HASH.to_string(),
    };
    assert_eq!(
        approval_for(&list, &record, "review", &pin, (1, 2, 1)),
        AutoApproval::Refused(AutoApprovalRefusal::Revoked)
    );
    let after = accept(&record, &list);
    assert_eq!(
        which_kept(&list, "review", &after),
        Err(HoldReason::AllRevoked)
    );
    // The merge keeps one revocation for both spellings.
    let again = state_list(
        10,
        &[(
            "review",
            "revoked",
            release_entry("1.2.1", OTHER, &["view"], Some(variant)),
        )],
    );
    assert_eq!(accept(&after, &again).revocations.len(), 1);
}

/// R10: every candidate revoked is AllRevoked, whatever the release rules
/// say of it (Correctness low).
#[test]
fn which_entry_names_all_revoked_before_a_release_refusal() {
    let base = took_review(&["view"]);
    let moved = rows_list(
        9,
        &[("review", release_entry("1.2.0", OTHER, &["view"], None))],
    );
    let after = accept(&base, &moved);
    let out = which_entry(
        &WhichCase {
            list: &moved,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: false,
            pins: &pins_empty(),
            grants_given: &["view".to_string()],
        },
        &|_: &str, c: &str| c == OTHER,
        &supports_all,
        &after,
    );
    assert_eq!(out, Err(HoldReason::AllRevoked));
}

/// R10: the blessed pin path names the release refusal of the pinned
/// entry (Adversarial low).
#[test]
fn the_blessed_pin_names_its_release_refusal() {
    let base = took_review(&["view"]);
    let list = rows_list(
        9,
        &[(
            "review",
            release_entry("1.2.0", OTHER, &["view"], Some(RENAMED)),
        )],
    );
    let after = accept(&base, &list);
    let mut pins = pins_empty();
    pins.insert(
        "review".to_string(),
        Some(Pin {
            repo: RENAMED.to_string(),
            commit: OTHER.to_string(),
            dist_sha256: HASH.to_string(),
        }),
    );
    let out = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults_none(),
            plugin: "review",
            blessed: true,
            pins: &pins,
            grants_given: &["view".to_string()],
        },
        &no_revocations,
        &supports_all,
        &after,
    );
    assert!(
        matches!(
            out,
            Err(HoldReason::Release(ReleaseRefusal::RepoDiffers { .. }))
        ),
        "{out:?}"
    );
}

/// The work a signed list can make: the merge of many rows and the check
/// of a row with many grants stay near n log n (Security low), by the
/// processor time they take. The sizes
/// are those at which the quadratic merge took minutes.
#[test]
fn a_large_list_merges_and_checks_in_n_log_n() {
    const ROWS: usize = 8000;
    const GRANTS: usize = 80_000;
    let rows: Vec<String> = (0..ROWS)
        .map(|i| {
            row_json(
                &format!("p{i}"),
                "vetted",
                Some(&release_entry(
                    &format!("1.2.{i}"),
                    &format!("{i:040x}"),
                    &["view"],
                    None,
                )),
            )
        })
        .collect();
    let started = processor_time();
    let list = parse(list_json(8, "2026-12-31T00:00:00Z", &rows).as_bytes()).expect("parses");
    let after = accept(&record_with(Vec::new(), Vec::new()), &list);
    let again = accept(&after, &list);
    assert_eq!(again.releases.len(), ROWS);
    let merge = processor_time() - started;
    let words: Vec<String> = (0..GRANTS).map(|i| format!("g{i}")).collect();
    let refs: Vec<&str> = words.iter().map(String::as_str).collect();
    let wide = rows_list(9, &[("wide", release_entry("2.0.0", COMMIT, &refs, None))]);
    let taken = accept(&record_with(Vec::new(), Vec::new()), &wide);
    let started = processor_time();
    assert_eq!(check(&taken, "wide", &named_entry(&wide, "wide")), Ok(()));
    let grants = processor_time() - started;
    eprintln!(
        "{ROWS} rows parsed and merged twice in {merge:?}; {GRANTS} grants checked in {grants:?}"
    );
    // About thirty times what each takes in the dev profile, which has
    // tehas-core optimised; ten and more with it unoptimised.
    assert!(merge.as_secs() < 10, "{ROWS} rows took {merge:?}");
    assert!(grants.as_millis() < 1500, "{GRANTS} grants took {grants:?}");
}

// ---- the model law: R1 to R7 as plain data, against the code ----

const M_PLUGINS: [&str; 2] = ["aa", "bb"];
/// Two repositories and a case variant of the first.
const M_REPOS: [&str; 3] = ["tehas-app/one", "tehas-app/two", "Tehas-App/One"];
/// Each repository folded: the variant is the first.
const M_FOLD: [usize; 3] = [0, 1, 0];
/// The versions of the domain. The walks of the laws below take the
/// first four; the fifth, `1.2.3`, joins the line for the named order
/// cases that measure a next patch.
const M_VERSIONS: [&str; 5] = ["1.2.0", "1.2.1", "1.2.2", "1.3.0", "1.2.3"];
const M_PARTS: [(u32, u32, u32); 5] = [(1, 2, 0), (1, 2, 1), (1, 2, 2), (1, 3, 0), (1, 2, 3)];
const M_COMMITS: [&str; 3] = [
    "1111111111111111111111111111111111111111",
    "2222222222222222222222222222222222222222",
    "3333333333333333333333333333333333333333",
];
const M_GRANTS: [&[&str]; 2] = [&["view"], &["view", "menu"]];

/// One row of the domain: a repository, version, commit and grant set by
/// index, and whether the row is revoked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MRow {
    repo: usize,
    version: usize,
    commit: usize,
    grants: usize,
    revoked: bool,
}

/// Every row of the domain: 144, the first four versions of `M_VERSIONS`.
fn m_rows() -> Vec<MRow> {
    m_rows_of_versions(&(0..4).collect::<Vec<usize>>())
}

/// Every row of the domain over `versions` only.
fn m_rows_of_versions(versions: &[usize]) -> Vec<MRow> {
    let mut rows = Vec::new();
    for repo in 0..3 {
        for &version in versions {
            for commit in 0..3 {
                for grants in 0..2 {
                    for revoked in [false, true] {
                        rows.push(MRow {
                            repo,
                            version,
                            commit,
                            grants,
                            revoked,
                        });
                    }
                }
            }
        }
    }
    rows
}

fn m_strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// The number of row `want` in `rows`.
fn m_index(rows: &[MRow], want: MRow) -> usize {
    rows.iter().position(|&r| r == want).expect("a domain row")
}

/// What was seen of one repository's version (R1, R2).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct MTag {
    seen: [bool; 3],
    /// The version's commit for good; none when the first list that saw
    /// the version bound it to two commits.
    bound: Option<usize>,
    present: bool,
}

/// The rules R1 to R7 written plainly, from the module doc, not from the
/// code.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Model {
    /// By folded repository and version (R1, R2).
    tags: [[MTag; 5]; 2],
    /// Each plugin's repository as first seen (R3).
    homes: [Option<usize>; 2],
    /// The grants each binding was taken with, by plugin, folded
    /// repository, version and commit (R4). Only taken bindings are
    /// here: a refused or only seen row never counts in R6.
    taken: [[[[Option<usize>; 3]; 5]; 2]; 2],
    /// The revoked commits, by folded repository (R9).
    revoked: [[bool; 3]; 2],
}

impl Model {
    /// What release_check must answer for plugin `p`'s entry `row`.
    fn check(&self, p: usize, row: MRow) -> Result<(), ReleaseRefusal> {
        let (rf, v, c) = (M_FOLD[row.repo], row.version, row.commit);
        let repo = M_REPOS[row.repo].to_string();
        let version = M_VERSIONS[v].to_string();
        // R2: the version's commit for good, or none at all after a split.
        let tag = self.tags[rf][v];
        if tag.present {
            let was = match tag.bound {
                Some(b) => (b != c).then_some(b),
                None => (0..3).find(|&o| tag.seen[o] && o != c),
            };
            if let Some(was) = was {
                return Err(ReleaseRefusal::MovedTag {
                    repo,
                    version,
                    was: M_COMMITS[was].to_string(),
                    now: M_COMMITS[c].to_string(),
                });
            }
        }
        // R3: the plugin's first repository.
        if let Some(home) = self.homes[p] {
            if M_FOLD[home] != rf {
                return Err(ReleaseRefusal::RepoDiffers {
                    plugin: M_PLUGINS[p].to_string(),
                    was: M_REPOS[home].to_string(),
                    now: repo,
                });
            }
        }
        let asks = M_GRANTS[row.grants];
        // R5: the same binding asks no more than it was taken with.
        if let Some(g) = self.taken[p][rf][v][c] {
            let more: Vec<String> = m_strings(asks)
                .into_iter()
                .filter(|a| !M_GRANTS[g].contains(&a.as_str()))
                .collect();
            if !more.is_empty() {
                return Err(ReleaseRefusal::BindingGrew {
                    repo,
                    version,
                    commit: M_COMMITS[c].to_string(),
                    grants: more,
                });
            }
        }
        // R4, mirrored from the code: a binding the memory holds taken
        // was measured when it was first taken, and the line never
        // measures it again, so a taken release stays runnable. R5
        // above still answers for it, and the freeze never outlives a
        // revocation or a refused row: `step` and `which` decide those
        // by the row's state and the revocations, before any measure.
        if self.taken[p][rf][v][c].is_some() {
            return Ok(());
        }
        // R6, mirrored from the code as it measures: the measure is the
        // highest taken release of the plugin below the entry on the
        // line, and a pre-release version is measured against the
        // highest taken release on its whole line (the domain holds no
        // pre-release version, so the plain reading is all it can
        // reach). Refused and only seen rows never count: the taken map
        // holds taken bindings alone. With no taken release to measure
        // against, there is no limit.
        let (major, minor, patch) = M_PARTS[v];
        let mut prior: Option<usize> = None;
        for taken in self.taken[p] {
            for (v2, commits) in taken.iter().enumerate() {
                let (a, b, q) = M_PARTS[v2];
                if (a, b) == (major, minor)
                    && q < patch
                    && commits.iter().any(Option::is_some)
                    && prior.is_none_or(|old| M_PARTS[old].2 < q)
                {
                    prior = Some(v2);
                }
            }
        }
        if let Some(prior) = prior {
            let mut allowed: Vec<&str> = Vec::new();
            for taken in self.taken[p] {
                for g in taken[prior].iter().flatten() {
                    allowed.extend(M_GRANTS[*g]);
                }
            }
            let more: Vec<String> = m_strings(asks)
                .into_iter()
                .filter(|a| !allowed.contains(&a.as_str()))
                .collect();
            if !more.is_empty() {
                return Err(ReleaseRefusal::GrantNeedsMinor {
                    repo: repo.clone(),
                    version: version.clone(),
                    prior: M_VERSIONS[prior].to_string(),
                    grants: more,
                });
            }
        }
        // The mirror, mirrored from the code as it measures: the lowest
        // taken release of the plugin above the entry on the line, and
        // a pre-release version is measured against the lowest taken
        // release on its whole line (the domain holds no pre-release
        // version, so the plain reading is all it can reach). Refused
        // and only seen rows never count, and with no taken release
        // above on the line there is no mirror limit.
        let mut upper: Option<usize> = None;
        for taken in self.taken[p] {
            for (v2, commits) in taken.iter().enumerate() {
                let (a, b, q) = M_PARTS[v2];
                if (a, b) == (major, minor)
                    && q > patch
                    && commits.iter().any(Option::is_some)
                    && upper.is_none_or(|old| M_PARTS[old].2 > q)
                {
                    upper = Some(v2);
                }
            }
        }
        if let Some(higher) = upper {
            let mut allowed: Vec<&str> = Vec::new();
            for taken in self.taken[p] {
                for g in taken[higher].iter().flatten() {
                    allowed.extend(M_GRANTS[*g]);
                }
            }
            let more: Vec<String> = m_strings(asks)
                .into_iter()
                .filter(|a| !allowed.contains(&a.as_str()))
                .collect();
            if !more.is_empty() {
                return Err(ReleaseRefusal::GrantNeedsMinorAbove {
                    repo,
                    version,
                    higher: M_VERSIONS[higher].to_string(),
                    grants: more,
                });
            }
        }
        Ok(())
    }

    /// The model after a list whose row of plugin p is `list[p]`.
    fn step(&mut self, list: &[Option<MRow>; 2]) {
        let rows: Vec<(usize, MRow)> = (0..2).filter_map(|p| list[p].map(|r| (p, r))).collect();
        for (_, r) in &rows {
            if r.revoked {
                self.revoked[M_FOLD[r.repo]][r.commit] = true;
            }
        }
        // R2: the commits a list gives a version it is the first to see.
        let mut fresh = [[[false; 3]; 5]; 2];
        for (_, r) in &rows {
            if !self.tags[M_FOLD[r.repo]][r.version].present {
                fresh[M_FOLD[r.repo]][r.version][r.commit] = true;
            }
        }
        for (rf, versions) in fresh.iter().enumerate() {
            for (v, commits) in versions.iter().enumerate() {
                let named: Vec<usize> = (0..3).filter(|&c| commits[c]).collect();
                if !named.is_empty() {
                    self.tags[rf][v] = MTag {
                        seen: *commits,
                        bound: (named.len() == 1).then_some(named[0]),
                        present: true,
                    };
                }
            }
        }
        // R1 and R3: every row is seen.
        for (p, r) in &rows {
            self.tags[M_FOLD[r.repo]][r.version].seen[r.commit] = true;
            self.homes[*p].get_or_insert(r.repo);
        }
        // R4: taken when vetted, not revoked and passing at this list.
        let passing: Vec<bool> = rows
            .iter()
            .map(|(p, r)| self.check(*p, *r).is_ok())
            .collect();
        for ((p, r), ok) in rows.iter().zip(passing) {
            let slot = &mut self.taken[*p][M_FOLD[r.repo]][r.version][r.commit];
            if ok && !r.revoked && !self.revoked[M_FOLD[r.repo]][r.commit] && slot.is_none() {
                *slot = Some(r.grants);
            }
        }
    }

    /// What which_entry must answer for plugin p of the list just merged,
    /// every grant given and every world supported (R10).
    fn which(&self, list: &[Option<MRow>; 2], p: usize) -> Result<String, HoldReason> {
        let Some(r) = list[p] else {
            return Err(HoldReason::NoEntry);
        };
        if r.revoked || self.revoked[M_FOLD[r.repo]][r.commit] {
            return Err(HoldReason::AllRevoked);
        }
        self.check(p, r).map_err(HoldReason::Release)?;
        Ok(M_COMMITS[r.commit].to_string())
    }
}

/// The parsed pieces the walk reuses: each row as plugin p's list row,
/// and the lists `prebuilt` keeps, in both row orders, built once.
struct MDomain {
    rows: Vec<MRow>,
    plugins: [Vec<Plugin>; 2],
    built: BTreeMap<usize, [VettedList; 2]>,
}

impl MDomain {
    /// The whole domain, each list of at most one row built once.
    fn new() -> MDomain {
        MDomain::of(m_rows(), &|rows| rows <= 1)
    }

    /// The domain of `rows`, the lists of as many rows as `prebuilt`
    /// keeps built once.
    fn of(rows: Vec<MRow>, prebuilt: &dyn Fn(usize) -> bool) -> MDomain {
        let plugin = |p: usize, r: &MRow| {
            let state = if r.revoked {
                Word::Revoked
            } else {
                Word::Vetted
            };
            Plugin {
                name: M_PLUGINS[p].to_string(),
                about: None,
                repo: None,
                asks: Vec::new(),
                model: false,
                needs: Needs {
                    tehas: "2.1".to_string(),
                },
                state,
                vetted: Some(Entry {
                    repo: M_REPOS[r.repo].to_string(),
                    commit: M_COMMITS[r.commit].to_string(),
                    version: M_VERSIONS[r.version].to_string(),
                    dist_sha256: HASH.to_string(),
                    manifest_sha256: HASH.to_string(),
                    routes_sha256: None,
                    vendor: BTreeMap::new(),
                    wasm: BTreeMap::new(),
                    external: None,
                    origins: None,
                    label: None,
                    operations: None,
                    reach: None,
                    docs: None,
                    git_root: None,
                    container_hosts: None,
                    kit_sha256: None,
                    kit_names: None,
                    token_shapes: None,
                    settle_seconds: None,
                    grants: m_strings(M_GRANTS[r.grants]),
                    policy: plugin_world(),
                    tests: "passed".to_string(),
                    blessed: false,
                    state,
                    at: "2026-12-01T00:00:00Z".to_string(),
                    by: "vet.yml".to_string(),
                    refusal: r.revoked.then(|| "withdrawn".to_string()),
                }),
            }
        };
        let plugins = [0, 1].map(|p| rows.iter().map(|r| plugin(p, r)).collect());
        let mut d = MDomain {
            rows,
            plugins,
            built: BTreeMap::new(),
        };
        let built: BTreeMap<usize, [VettedList; 2]> = (0..d.lists())
            .filter(|&i| prebuilt(d.list(i).iter().flatten().count()))
            .map(|i| (i, [false, true].map(|r| d.vetted_list(d.list(i), r))))
            .collect();
        d.built = built;
        d
    }

    /// The list of list number `n`: each plugin absent or one of the rows.
    fn list(&self, n: usize) -> [Option<usize>; 2] {
        let k = self.rows.len() + 1;
        [n / k, n % k].map(|i| i.checked_sub(1))
    }

    /// The number of the list whose rows are `list`.
    fn number(&self, list: [Option<usize>; 2]) -> usize {
        let k = self.rows.len() + 1;
        list[0].map_or(0, |i| i + 1) * k + list[1].map_or(0, |i| i + 1)
    }

    fn lists(&self) -> usize {
        (self.rows.len() + 1) * (self.rows.len() + 1)
    }

    /// The list's rows in plugin order, or the other way round.
    fn vetted_list(&self, list: [Option<usize>; 2], reversed: bool) -> VettedList {
        let mut plugins: Vec<Plugin> = (0..2)
            .filter_map(|p| list[p].map(|i| self.plugins[p][i].clone()))
            .collect();
        if reversed {
            plugins.reverse();
        }
        VettedList {
            api: 1,
            about: None,
            serial: 1,
            expires: "2026-12-31T00:00:00Z".to_string(),
            plugins,
        }
    }

    fn mrows(&self, list: [Option<usize>; 2]) -> [Option<MRow>; 2] {
        list.map(|i| i.map(|i| self.rows[i]))
    }
}

/// The code's answers after the list `list` was merged into `record`, and
/// the model's, compared; the record after it returned.
fn m_node(
    d: &MDomain,
    record: &AcceptedRecord,
    model: &Model,
    list: [Option<usize>; 2],
    trail: &dyn Fn() -> String,
) -> (AcceptedRecord, Model) {
    let rows = d.mrows(list);
    let built;
    let [vetted, reversed] = match d.built.get(&d.number(list)) {
        Some([v, r]) => [v, r],
        None => {
            built = [false, true].map(|r| d.vetted_list(list, r));
            [&built[0], &built[1]]
        }
    };
    let entry = |p: usize| vetted.plugins.iter().find(|x| x.name == M_PLUGINS[p]);
    // Every row of the list against the memory before it.
    for p in 0..2 {
        if let (Some(r), Some(pl)) = (rows[p], entry(p)) {
            let e = pl.vetted.as_ref().expect("an entry");
            let got = release_check(record, M_PLUGINS[p], e);
            assert_eq!(
                got,
                model.check(p, r),
                "before, {}: {}",
                M_PLUGINS[p],
                trail()
            );
        }
    }
    let after = record.merged(vetted, "d", now());
    // R7: the other order gives the same record.
    if rows.iter().all(Option::is_some) {
        let other = record.merged(reversed, "d", now());
        assert_eq!(after, other, "row order: {}", trail());
    }
    let mut next = *model;
    next.step(&rows);
    for p in 0..2 {
        if let (Some(r), Some(pl)) = (rows[p], entry(p)) {
            let e = pl.vetted.as_ref().expect("an entry");
            let got = release_check(&after, M_PLUGINS[p], e);
            assert_eq!(
                got,
                next.check(p, r),
                "after, {}: {}",
                M_PLUGINS[p],
                trail()
            );
        }
        let given = m_strings(M_GRANTS[1]);
        let got = which_entry(
            &WhichCase {
                list: vetted,
                defaults: &defaults_none(),
                plugin: M_PLUGINS[p],
                blessed: false,
                pins: &pins_empty(),
                grants_given: &given,
            },
            &|repo: &str, commit: &str| after.is_revoked(repo, commit),
            &supports_all,
            &after,
        )
        .map(|r| r.commit);
        assert_eq!(
            got,
            next.which(&rows, p),
            "which, {}: {}",
            M_PLUGINS[p],
            trail()
        );
    }
    // R4: the memory takes what the model takes, with its grants.
    let index = |names: &[&str], s: &str| names.iter().position(|n| *n == s).expect("domain");
    let mut taken = 0;
    for r in &after.releases {
        let (p, rf) = (
            index(&M_PLUGINS, &r.plugin),
            M_FOLD[index(&M_REPOS, &r.repo)],
        );
        let slot = next.taken[p][rf][index(&M_VERSIONS, &r.version)][index(&M_COMMITS, &r.commit)];
        assert_eq!(r.taken, slot.is_some(), "taken {r:?}: {}", trail());
        if let Some(g) = slot.filter(|_| r.taken) {
            assert_eq!(
                r.grants,
                m_strings(M_GRANTS[g]),
                "grants {r:?}: {}",
                trail()
            );
            taken += 1;
        }
    }
    let modelled = next
        .taken
        .iter()
        .flatten()
        .flatten()
        .flatten()
        .flatten()
        .count();
    assert_eq!(taken, modelled, "taken count: {}", trail());
    (after, next)
}

/// Every entry of the domain against a memory: release_check as the model.
fn m_every_entry(d: &MDomain, record: &AcceptedRecord, model: &Model, trail: &dyn Fn() -> String) {
    for (i, r) in d.rows.iter().enumerate().filter(|(_, r)| !r.revoked) {
        for p in 0..2 {
            let e = d.plugins[p][i].vetted.as_ref().expect("an entry");
            assert_eq!(
                release_check(record, M_PLUGINS[p], e),
                model.check(p, *r),
                "every entry, {} {r:?}: {}",
                M_PLUGINS[p],
                trail()
            );
        }
    }
}

/// A fixed generator for the sample: sequence `i` is the same on every
/// run, whatever the number of threads.
struct MRandom(u64);

impl MRandom {
    fn of(i: usize) -> MRandom {
        MRandom(0x9e37_79b9_7f4a_7c15 ^ (i as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Stops the other threads of the walk once one has failed.
struct MStop<'a>(&'a std::sync::atomic::AtomicBool);

impl Drop for MStop<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Runs `work` on every number below `items`, spread over threads; one
/// failing stops the others.
fn m_spread(items: usize, work: &(dyn Fn(usize) + Sync)) {
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get().min(16));
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        for t in 0..threads {
            let stop = &stop;
            s.spawn(move || {
                let _stop = MStop(stop);
                for i in (t..items).step_by(threads) {
                    if stop.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    work(i);
                }
            });
        }
    });
}

/// The model law, over the domain of `MDomain`: two plugins; two
/// repositories and a case variant of the first; versions 1.2.0, 1.2.1,
/// 1.2.2 and 1.3.0; three commits; two grant sets; rows vetted or
/// revoked. A list holds each plugin's row or not: 144 rows a plugin,
/// 21025 lists. After each list of a sequence, release_check of every
/// row of the list answers as the model before the merge and after it,
/// which_entry of each plugin answers as the model, the memory takes
/// what the model takes, and the other row order gives the same record
/// (R1 to R7, R10).
///
/// Exhaustive: every list, with every entry of the domain checked against
/// the memory it makes; every sequence of up to three lists of at most one
/// row each; every pair of lists one of which has at most one row. A fixed
/// seeded sample of 200000 sequences of three lists of up to two rows,
/// every entry checked against the memory after the second. Every pair of
/// two-row lists, 430 million, is past the time a debug build has; the
/// three patches of one line are walked in full by
/// `the_release_memory_is_the_model_on_every_sequence_of_the_three_patch_line`.
#[test]
fn the_release_memory_is_the_model() {
    let d = MDomain::new();
    let n = d.lists();
    let singles: Vec<usize> = (0..n)
        .filter(|&i| d.list(i).iter().flatten().count() <= 1)
        .collect();
    let empty = AcceptedRecord::initial();
    let model = Model::default();
    let show = |ls: &[[Option<usize>; 2]]| {
        format!("{:?}", ls.iter().map(|l| d.mrows(*l)).collect::<Vec<_>>())
    };
    let mut times = Vec::new();
    let started = std::time::Instant::now();
    m_spread(n, &|a| {
        let la = d.list(a);
        let trail = || show(&[la]);
        let (r, m) = m_node(&d, &empty, &model, la, &trail);
        m_every_entry(&d, &r, &m, &trail);
    });
    times.push(("every list", n, started.elapsed()));
    let started = std::time::Instant::now();
    m_spread(singles.len(), &|a| {
        let la = d.list(singles[a]);
        let (r1, m1) = m_node(&d, &empty, &model, la, &|| show(&[la]));
        for &b in &singles {
            let lb = d.list(b);
            let (r2, m2) = m_node(&d, &r1, &m1, lb, &|| show(&[la, lb]));
            for &c in &singles {
                let lc = d.list(c);
                m_node(&d, &r2, &m2, lc, &|| show(&[la, lb, lc]));
            }
        }
    });
    let k = singles.len();
    times.push(("one-row triples", k * k * k, started.elapsed()));
    let started = std::time::Instant::now();
    m_spread(n, &|a| {
        let la = d.list(a);
        let (r1, m1) = m_node(&d, &empty, &model, la, &|| show(&[la]));
        for &b in &singles {
            let lb = d.list(b);
            m_node(&d, &r1, &m1, lb, &|| show(&[la, lb]));
        }
    });
    m_spread(k, &|a| {
        let la = d.list(singles[a]);
        let (r1, m1) = m_node(&d, &empty, &model, la, &|| show(&[la]));
        for b in 0..n {
            let lb = d.list(b);
            m_node(&d, &r1, &m1, lb, &|| show(&[la, lb]));
        }
    });
    times.push(("pairs with a one-row list", 2 * n * k, started.elapsed()));
    const SAMPLE: usize = 200_000;
    let started = std::time::Instant::now();
    m_spread(SAMPLE, &|i| {
        let mut random = MRandom::of(i);
        let ls = [0; 3].map(|_| d.list(random.below(n)));
        let trail = || show(&ls);
        let (r1, m1) = m_node(&d, &empty, &model, ls[0], &trail);
        let (r2, m2) = m_node(&d, &r1, &m1, ls[1], &trail);
        m_every_entry(&d, &r2, &m2, &trail);
        m_node(&d, &r2, &m2, ls[2], &trail);
    });
    times.push(("sampled triples", SAMPLE, started.elapsed()));
    for (what, count, took) in times {
        eprintln!("model law: {count} {what} in {took:?}");
    }
}

/// The model law, exhaustive on the three patches of one line: plugin
/// `aa`; all three repositories and the case variant of the first; the
/// versions 1.2.0, 1.2.1 and 1.2.2, the one line with three patches; all
/// three commits; grant sets [view] and [view, menu]; rows vetted and
/// revoked. A list holds no row or one row: 108 rows, 109 lists. Every
/// sequence of up to three lists, 109 + 109^2 + 109^3, gets the checks
/// of `the_release_memory_is_the_model` at each list, and after the
/// first and the second list every entry of the domain is checked
/// against the memory. Taken, refused and revoked rows are among the
/// rows the walk reaches.
///
/// The line keeps three patches on purpose: the strict R6 (measure the
/// entry against the highest taken release below it) and the readings
/// that measure against every taken release below or their union answer
/// alike while a line holds at most two patches. Three patches are where
/// they part, and the sequences that tell them apart are inside this
/// walk; `the_minor_bump_rule_measures_the_highest_taken_release_below`
/// names the two that tell.
///
/// A list's checks read only the record and the model before it and the
/// list, so the third lists are walked once from each distinct record and
/// model the first two leave: every sequence is still checked, and a
/// failure names one sequence that reaches it.
#[test]
fn the_release_memory_is_the_model_on_every_sequence_of_the_three_patch_line() {
    let rows: Vec<MRow> = m_rows().into_iter().filter(|r| r.version < 3).collect();
    let d = MDomain::of(rows, &|rows| rows <= 1);
    assert_eq!(d.rows.len(), 108);
    // One plugin: each list is empty or holds one row of the domain.
    let n = d.rows.len() + 1;
    let single = |i: usize| [i.checked_sub(1), None];
    let empty = AcceptedRecord::initial();
    let model = Model::default();
    let show = |ls: &[[Option<usize>; 2]]| {
        format!("{:?}", ls.iter().map(|l| d.mrows(*l)).collect::<Vec<_>>())
    };
    type Reached = (AcceptedRecord, Model, [[Option<usize>; 2]; 2]);
    let reached: std::sync::Mutex<std::collections::HashMap<(String, Model), Reached>> =
        std::sync::Mutex::new(std::collections::HashMap::new());
    let started = std::time::Instant::now();
    m_spread(n, &|a| {
        let la = single(a);
        let trail = || show(&[la]);
        let (r1, m1) = m_node(&d, &empty, &model, la, &trail);
        m_every_entry(&d, &r1, &m1, &trail);
        for b in 0..n {
            let lb = single(b);
            let trail = || show(&[la, lb]);
            let (r2, m2) = m_node(&d, &r1, &m1, lb, &trail);
            m_every_entry(&d, &r2, &m2, &trail);
            reached
                .lock()
                .expect("the map")
                .entry((format!("{r2:?}"), m2))
                .or_insert((r2, m2, [la, lb]));
        }
    });
    let reached: Vec<Reached> = reached
        .into_inner()
        .expect("the map")
        .into_values()
        .collect();
    m_spread(reached.len(), &|i| {
        let (r2, m2, [la, lb]) = &reached[i];
        for c in 0..n {
            let lc = single(c);
            m_node(&d, r2, m2, lc, &|| show(&[*la, *lb, lc]));
        }
    });
    eprintln!(
        "model law, three patches on one line: {} sequences, {} distinct after two lists, in {:?}",
        n + n * n + n * n * n,
        reached.len(),
        started.elapsed()
    );
}

/// R6 measured as written, with the two order rules beside it: an
/// entry being taken is measured against the highest taken release of
/// the plugin below it on the line and against the lowest above, and
/// against no other, and a binding taken already is not measured again
/// (R4 and R6, tehas-app/tehas-factory#4712). Two weaker readings pass
/// every other law of this module, and both part from the code only
/// where a line holds three patches:
///
/// - the union reading measures a grant against every taken release
///   below, that is against the union of all their grants: it takes an
///   entry the strict rule refuses.
/// - the every-below reading needs a grant asked by every taken release
///   below: it refuses an entry the strict rule takes.
///
/// The law walks every sequence of up to three lists of the three-patch
/// line of one plugin (the domain of the law above) and requires the
/// code to agree with the strict reading at each list. The telling
/// sequences, both inside the walked domain:
///
/// - 1.2.1 [view, menu] taken, then 1.2.0 [view] taken late, then
///   1.2.2 [view, menu]: the strict rule takes 1.2.2, the every-below
///   reading refuses it (1.2.0 never asked menu).
/// - 1.2.0 [view, menu] taken, then 1.2.1 [view] taken, then 1.2.2
///   [view, menu]: the strict rule refuses 1.2.2 (1.2.1 did not ask
///   menu), the union reading takes it.
///
/// The four order cases of the ruling are named here too, against the
/// code and the model: a taken lower patch arriving late leaves the
/// taken higher patch running; a next patch after such a late arrival
/// is measured against the running release; a wide release below a
/// taken narrow one is refused by the mirror, naming the higher
/// release; and a revoked release stops running whatever order the
/// lists came in.
///
/// The wider sweep, the two-plugin lists of the three patches, is walked
/// by a fixed seeded sample of 200000 sequences of three lists, the
/// pattern of `the_release_memory_is_the_model`: the same sequences on
/// every run.
#[test]
fn the_minor_bump_rule_measures_the_highest_taken_release_below() {
    let d = MDomain::of(
        m_rows().into_iter().filter(|r| r.version < 3).collect(),
        &|rows| rows <= 1,
    );
    assert_eq!(d.rows.len(), 108);
    let empty = AcceptedRecord::initial();
    let model = Model::default();
    let show = |ls: &[[Option<usize>; 2]]| {
        format!("{:?}", ls.iter().map(|l| d.mrows(*l)).collect::<Vec<_>>())
    };
    // The strict reading is the one the law holds the code to.
    let strict = |m: &Model, p: usize, r: MRow| m.check(p, r);
    // Exhaustive: every sequence of up to three one-row lists of the
    // single-plugin line, the third list's rows judged against the
    // memory the first two leave.
    let n = d.rows.len() + 1;
    let single = |i: usize| [i.checked_sub(1), None];
    let started = std::time::Instant::now();
    m_spread(n * n * n, &|i| {
        let ls = [i / (n * n), (i / n) % n, i % n].map(single);
        let trail = || show(&ls);
        let (r1, m1) = m_node(&d, &empty, &model, ls[0], &trail);
        let (r2, m2) = m_node(&d, &r1, &m1, ls[1], &trail);
        for p in 0..2 {
            if let Some(r) = ls[2][p] {
                let e = d.plugins[p][r].vetted.as_ref().expect("an entry");
                assert_eq!(
                    release_check(&r2, M_PLUGINS[p], e),
                    strict(&m2, p, d.rows[r]),
                    "highest below, {}: {}",
                    M_PLUGINS[p],
                    trail()
                );
            }
        }
        m_node(&d, &r2, &m2, ls[2], &trail);
    });
    eprintln!(
        "model law, strict R6: {} one-row triples in {:?}",
        n * n * n,
        started.elapsed()
    );
    // The telling sequences, by name, against the code and the model.
    let row = |version: usize, commit: usize, grants: usize| MRow {
        repo: 0,
        version,
        commit,
        grants,
        revoked: false,
    };
    // Direct slots, unlike the walk's numbered lists above.
    let aa = |i: usize| [Some(i), None];
    let took = |record: &AcceptedRecord, version: usize, grants: usize| {
        record.releases.iter().any(|r| {
            r.taken && r.version == M_VERSIONS[version] && r.grants == m_strings(M_GRANTS[grants])
        })
    };
    let e122 = d.plugins[0][m_index(&d.rows, row(2, 2, 1))]
        .vetted
        .as_ref()
        .expect("an entry");
    // 1.2.1 [view, menu] taken, then 1.2.0 [view] taken late, then
    // 1.2.2 [view, menu]: strict R6 takes 1.2.2. The every-below
    // reading refuses it, for 1.2.0 never asked menu.
    let l1 = d.vetted_list(aa(m_index(&d.rows, row(1, 0, 1))), false);
    let l2 = d.vetted_list(aa(m_index(&d.rows, row(0, 1, 0))), false);
    let after = empty.merged(&l1, "d", now()).merged(&l2, "d", now());
    assert!(took(&after, 1, 1) && took(&after, 0, 0), "both taken first");
    assert_eq!(
        release_check(&after, "aa", e122),
        Ok(()),
        "strict takes 1.2.2 after a lower patch taken late"
    );
    let mut m = model;
    m.step(&d.mrows(aa(m_index(&d.rows, row(1, 0, 1)))));
    m.step(&d.mrows(aa(m_index(&d.rows, row(0, 1, 0)))));
    assert_eq!(m.check(0, row(2, 2, 1)), Ok(()), "the model agrees");
    // 1.2.0 [view, menu] taken, then 1.2.1 [view] taken, then 1.2.2
    // [view, menu]: strict R6 refuses 1.2.2, naming 1.2.1. The union
    // reading takes it, for 1.2.0 asked menu.
    let l1 = d.vetted_list(aa(m_index(&d.rows, row(0, 0, 1))), false);
    let l2 = d.vetted_list(aa(m_index(&d.rows, row(1, 1, 0))), false);
    let after = empty.merged(&l1, "d", now()).merged(&l2, "d", now());
    assert!(took(&after, 0, 1) && took(&after, 1, 0), "both taken first");
    let want = || {
        Err(ReleaseRefusal::GrantNeedsMinor {
            repo: M_REPOS[0].to_string(),
            version: "1.2.2".to_string(),
            prior: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        })
    };
    assert_eq!(
        release_check(&after, "aa", e122),
        want(),
        "strict refuses 1.2.2 against 1.2.1"
    );
    let mut m = model;
    m.step(&d.mrows(aa(m_index(&d.rows, row(0, 0, 1)))));
    m.step(&d.mrows(aa(m_index(&d.rows, row(1, 1, 0)))));
    assert_eq!(m.check(0, row(2, 2, 1)), want(), "the model agrees");
    // The four order cases, by name, against the code and the model.
    // Case one, the late lower patch: 1.2.0 wide and 1.2.2 wide taken,
    // then 1.2.1 narrow taken: the taken 1.2.2 is not measured again.
    let wide = |version: usize, commit: usize| row(version, commit, 1);
    let l1 = d.vetted_list(aa(m_index(&d.rows, wide(0, 0))), false);
    let l2 = d.vetted_list(aa(m_index(&d.rows, wide(2, 2))), false);
    let after = empty.merged(&l1, "d", now()).merged(&l2, "d", now());
    let l3 = d.vetted_list(aa(m_index(&d.rows, row(1, 1, 0))), false);
    let after = after.merged(&l3, "d", now());
    assert!(
        took(&after, 0, 1) && took(&after, 2, 1) && took(&after, 1, 0),
        "all three taken"
    );
    assert_eq!(
        release_check(&after, "aa", e122),
        Ok(()),
        "the taken 1.2.2 keeps running"
    );
    let mut m = model;
    m.step(&d.mrows(aa(m_index(&d.rows, wide(0, 0)))));
    m.step(&d.mrows(aa(m_index(&d.rows, wide(2, 2)))));
    m.step(&d.mrows(aa(m_index(&d.rows, row(1, 1, 0)))));
    assert_eq!(m.check(0, row(2, 2, 1)), Ok(()), "the model agrees");
    // Case two, the next patch after a lower one taken late: 1.2.2 wide
    // taken, 1.2.0 narrow taken, then 1.2.3 wide: it is taken against
    // the running 1.2.2, so no refused release bounds it.
    let d4 = MDomain::of(m_rows_of_versions(&[0, 1, 2, 4]), &|rows| rows <= 1);
    let row4 = |version: usize, commit: usize, grants: usize| MRow {
        repo: 0,
        version,
        commit,
        grants,
        revoked: false,
    };
    let l1 = d4.vetted_list(aa(m_index(&d4.rows, row4(2, 2, 1))), false);
    let l2 = d4.vetted_list(aa(m_index(&d4.rows, row4(0, 1, 0))), false);
    let l3 = d4.vetted_list(aa(m_index(&d4.rows, row4(4, 0, 1))), false);
    let after = empty
        .merged(&l1, "d", now())
        .merged(&l2, "d", now())
        .merged(&l3, "d", now());
    assert!(
        took(&after, 2, 1) && took(&after, 0, 0) && took(&after, 4, 1),
        "1.2.2, 1.2.0 and 1.2.3 are taken"
    );
    let e123 = d4.plugins[0][m_index(&d4.rows, row4(4, 0, 1))]
        .vetted
        .as_ref()
        .expect("an entry");
    assert_eq!(
        release_check(&after, "aa", e123),
        Ok(()),
        "1.2.3 is measured against the running 1.2.2, which asked menu"
    );
    let mut m = model;
    m.step(&d4.mrows(aa(m_index(&d4.rows, row4(2, 2, 1)))));
    m.step(&d4.mrows(aa(m_index(&d4.rows, row4(0, 1, 0)))));
    m.step(&d4.mrows(aa(m_index(&d4.rows, row4(4, 0, 1)))));
    assert_eq!(m.check(0, row4(4, 0, 1)), Ok(()), "the model agrees");
    // Case three, the downgrade gain: 1.2.1 narrow taken, then 1.2.0
    // wide: the mirror refuses it, naming 1.2.1.
    let l1 = d.vetted_list(aa(m_index(&d.rows, row(1, 0, 0))), false);
    let after = empty.merged(&l1, "d", now());
    let e120 = d.plugins[0][m_index(&d.rows, wide(0, 1))]
        .vetted
        .as_ref()
        .expect("an entry");
    assert_eq!(
        release_check(&after, "aa", e120),
        Err(ReleaseRefusal::GrantNeedsMinorAbove {
            repo: M_REPOS[0].to_string(),
            version: "1.2.0".to_string(),
            higher: "1.2.1".to_string(),
            grants: vec!["menu".to_string()],
        }),
        "the mirror refuses the downgrade gain"
    );
    let mut m = model;
    m.step(&d.mrows(aa(m_index(&d.rows, row(1, 0, 0)))));
    assert!(m.check(0, wide(0, 1)).is_err(), "the model agrees");
    // Case four, the revocation: the taken 1.2.2 stops running when a
    // list revokes it, whether the late lower patch arrived before the
    // revocation or after it. Which is `which_entry` against the
    // revoked row alone: the frozen measure never brings it back.
    let revoked = MRow {
        repo: 0,
        version: 2,
        commit: 2,
        grants: 1,
        revoked: true,
    };
    let rlist = d.vetted_list(aa(m_index(&d.rows, revoked)), false);
    let given = m_strings(M_GRANTS[1]);
    let which = |record: &AcceptedRecord| {
        which_entry(
            &WhichCase {
                list: &rlist,
                defaults: &defaults_none(),
                plugin: "aa",
                blessed: false,
                pins: &pins_empty(),
                grants_given: &given,
            },
            &|repo: &str, commit: &str| record.is_revoked(repo, commit),
            &supports_all,
            record,
        )
    };
    let taken_low_then_revoked = after.merged(&rlist, "d", now());
    assert_eq!(
        which(&taken_low_then_revoked),
        Err(HoldReason::AllRevoked),
        "the lower patch before the revocation"
    );
    let low_late = d.vetted_list(aa(m_index(&d.rows, row(1, 1, 0))), false);
    let taken_revoked_then_low = empty
        .merged(
            &d.vetted_list(aa(m_index(&d.rows, wide(0, 0))), false),
            "d",
            now(),
        )
        .merged(
            &d.vetted_list(aa(m_index(&d.rows, wide(2, 2))), false),
            "d",
            now(),
        )
        .merged(&rlist, "d", now())
        .merged(&low_late, "d", now());
    assert_eq!(
        which(&taken_revoked_then_low),
        Err(HoldReason::AllRevoked),
        "the lower patch after the revocation"
    );
    let mut m = model;
    m.step(&d.mrows(aa(m_index(&d.rows, wide(0, 0)))));
    m.step(&d.mrows(aa(m_index(&d.rows, wide(2, 2)))));
    m.step(&d.mrows(aa(m_index(&d.rows, revoked))));
    m.step(&d.mrows(aa(m_index(&d.rows, row(1, 1, 0)))));
    assert_eq!(
        m.which(&d.mrows(aa(m_index(&d.rows, revoked))), 0),
        Err(HoldReason::AllRevoked),
        "the model does not run the revoked release either"
    );
    // The wider sweep: two plugins, the three patches, fixed seed.
    let two = d.lists();
    const SAMPLE: usize = 200_000;
    let started = std::time::Instant::now();
    m_spread(SAMPLE, &|i| {
        let mut random = MRandom::of(i);
        let ls = [0; 3].map(|_| d.list(random.below(two)));
        let trail = || show(&ls);
        let (r1, m1) = m_node(&d, &empty, &model, ls[0], &trail);
        let (r2, m2) = m_node(&d, &r1, &m1, ls[1], &trail);
        m_every_entry(&d, &r2, &m2, &trail);
        for p in 0..2 {
            if let Some(r) = ls[2][p] {
                let e = d.plugins[p][r].vetted.as_ref().expect("an entry");
                assert_eq!(
                    release_check(&r2, M_PLUGINS[p], e),
                    strict(&m2, p, d.rows[r]),
                    "highest below, {}: {}",
                    M_PLUGINS[p],
                    trail()
                );
            }
        }
        m_node(&d, &r2, &m2, ls[2], &trail);
    });
    eprintln!(
        "model law, strict R6: {SAMPLE} sampled two-plugin triples in {:?}",
        started.elapsed()
    );
}

/// R6's measure counts taken releases alone: a row that was refused or
/// is only seen never bounds an entry, whatever grants it asked. The
/// law runs the three states of one row below an entry on the
/// three-patch line, against the code and the model on the same domain:
/// refused (its tag moved), only seen (its commit revoked), and taken
/// as the control, where the same entry is refused.
#[test]
fn a_refused_or_only_seen_row_below_never_counts() {
    let below_revoked = MRow {
        repo: 0,
        version: 0,
        commit: 0,
        grants: 0,
        revoked: true,
    };
    let below_seen = MRow {
        repo: 0,
        version: 0,
        commit: 0,
        grants: 0,
        revoked: false,
    };
    let below_refused = MRow {
        repo: 0,
        version: 0,
        commit: 1,
        grants: 0,
        revoked: false,
    };
    let entry = MRow {
        repo: 0,
        version: 2,
        commit: 2,
        grants: 1,
        revoked: false,
    };
    let rows = vec![below_revoked, below_seen, below_refused, entry];
    let d = MDomain::of(rows.clone(), &|_| true);
    // Direct slots by row number.
    let single = |i: usize| [Some(i), None];
    let other = |i: usize| [None, Some(i)];
    let empty = AcceptedRecord::initial();
    let model = Model::default();
    let show = |ls: &[[Option<usize>; 2]]| {
        format!("{:?}", ls.iter().map(|l| d.mrows(*l)).collect::<Vec<_>>())
    };
    let e122 = d.plugins[0][m_index(&rows, entry)]
        .vetted
        .as_ref()
        .expect("an entry");
    // The entry asks menu, which the row below asks not.
    // Refused: the version is bound elsewhere, so the row of 1.2.0 at
    // another commit is refused and only seen.
    let (r, m) = m_node(
        &d,
        &empty,
        &model,
        other(m_index(&rows, below_seen)),
        &|| show(&[other(1)]),
    );
    let (r, m) = m_node(&d, &r, &m, single(m_index(&rows, below_refused)), &|| {
        show(&[single(2)])
    });
    assert_eq!(
        release_check(&r, "aa", e122),
        m.check(0, entry),
        "refused row below"
    );
    assert_eq!(
        release_check(&r, "aa", e122),
        Ok(()),
        "a refused row below never counts"
    );
    assert!(
        r.releases.iter().any(|x| x.plugin == "aa"
            && x.version == "1.2.0"
            && x.commit == M_COMMITS[1]
            && !x.taken),
        "the refused row is seen and not taken: {:?}",
        r.releases
    );
    // Only seen: the row is revoked, so it is seen and never taken.
    let (r, m) = m_node(
        &d,
        &empty,
        &model,
        single(m_index(&rows, below_revoked)),
        &|| show(&[single(0)]),
    );
    assert_eq!(
        release_check(&r, "aa", e122),
        m.check(0, entry),
        "revoked row below"
    );
    assert_eq!(
        release_check(&r, "aa", e122),
        Ok(()),
        "a revoked row below never counts"
    );
    assert!(
        r.releases.iter().any(|x| x.plugin == "aa"
            && x.version == "1.2.0"
            && x.commit == M_COMMITS[0]
            && !x.taken),
        "the revoked row is seen and not taken: {:?}",
        r.releases
    );
    // The control: the same row taken is the measure, and the entry is
    // refused for the grant the taken row did not ask.
    let (r, m) = m_node(
        &d,
        &empty,
        &model,
        single(m_index(&rows, below_seen)),
        &|| show(&[single(1)]),
    );
    let want = Err(ReleaseRefusal::GrantNeedsMinor {
        repo: M_REPOS[0].to_string(),
        version: "1.2.2".to_string(),
        prior: "1.2.0".to_string(),
        grants: vec!["menu".to_string()],
    });
    assert_eq!(
        release_check(&r, "aa", e122),
        m.check(0, entry),
        "taken row below"
    );
    assert_eq!(
        release_check(&r, "aa", e122),
        want,
        "a taken row below counts"
    );
    assert!(
        r.releases.iter().any(|x| x.plugin == "aa"
            && x.version == "1.2.0"
            && x.commit == M_COMMITS[0]
            && x.taken),
        "the taken row is taken: {:?}",
        r.releases
    );
}

// ---- the release's default entry through the acceptance path of 4.1
// (tehas-app/tehas-factory#4792): the release's own entry rides the
// signed list's own acceptance path. The bytes it rides go to the port
// like any other candidate's, the port must answer for them, the serial
// floor holds them against the accepted list, and an unsigned list is
// refused. No key is here: the verifier is the fixture's, as in the
// other laws of this module. ----

/// A defaults file of one entry of the adapter's plugin: standing under
/// the file's `serial`, until `expires` when the file names one, made at
/// `at`, in the list word `state`.
fn default_adapter_text(
    serial: u64,
    expires: Option<&str>,
    commit: &str,
    at: &str,
    state: &str,
) -> String {
    let e = entry_json_at(commit, &[], &adapter_world(), at)
        .replace("\"blessed\":false", "\"blessed\":true")
        .replace("\"state\":\"vetted\"", &format!("\"state\":\"{state}\""));
    let exp = match expires {
        Some(x) => format!(",\"expires\":\"{x}\""),
        None => String::new(),
    };
    format!("{{\"api\":1,\"entries\":[{{\"plugin\":\"github\",\"list_serial\":{serial}{exp},\"entry\":{e}}}]}}")
}

fn default_adapter(
    serial: u64,
    expires: Option<&str>,
    commit: &str,
    at: &str,
    state: &str,
) -> Defaults {
    parse_defaults(default_adapter_text(serial, expires, commit, at, state).as_bytes())
        .expect("the fixture defaults")
}

/// A default entry object of the adapter's plugin at `commit`, its own
/// serial and list word, for files with more than one entry.
fn default_entry_object(serial: u64, commit: &str, at: &str, state: &str) -> String {
    let e = entry_json_at(commit, &[], &adapter_world(), at)
        .replace("\"blessed\":false", "\"blessed\":true")
        .replace("\"state\":\"vetted\"", &format!("\"state\":\"{state}\""));
    format!("{{\"plugin\":\"github\",\"list_serial\":{serial},\"entry\":{e}}}")
}

/// The case of taking the release's default entry: the release's own
/// defaults, nothing fetched, no bundle beside them.
fn take_case<'a>(defaults: &'a Defaults, accepted: &'a AcceptedRecord) -> TakeCase<'a> {
    TakeCase {
        defaults,
        plugin: "github",
        bundle: b"",
        allowed: &[],
        accepted,
        now: now(),
    }
}

fn taken_by(
    verifier: &dyn VettedListVerifier,
    defaults: &Defaults,
    accepted: &AcceptedRecord,
) -> Result<Taken, TakeRefusal> {
    take_release_default(verifier, &take_case(defaults, accepted))
}

/// Outcome one, at the port: the release's default entry is taken only
/// when the verifier answers for the list it rides, and an unsigned list
/// is refused with the port's own named failure while the accepted state
/// stands unchanged.
#[test]
fn the_release_default_entry_is_taken_only_when_the_port_answers() {
    let defaults = default_adapter(1, None, COMMIT, "2026-12-01", "vetted");
    let bytes = default_candidate(&defaults, "github").expect("the entry rides a candidate list");
    assert_eq!(
        parse(&bytes)
            .expect("the candidate stands as a list")
            .serial,
        1,
        "the candidate carries the file's own serial"
    );
    let fake = Fake(accepted_outcome(&bytes));
    let taken = taken_by(&fake, &defaults, &AcceptedRecord::initial())
        .expect("the port answers for the release's entry");
    assert_eq!(taken.record.serial(), 1);
    assert_eq!(taken.entry.commit, COMMIT);
    for f in [VerifyFailure::Signature, VerifyFailure::BundleFormat] {
        let unsigned = Fake(VerifyOutcome::Rejected(f.clone()));
        assert_eq!(
            taken_by(&unsigned, &defaults, &AcceptedRecord::initial()),
            Err(TakeRefusal::Discard(Discard::Verify(f))),
            "an unsigned list is refused by the port's own word",
        );
    }
    // A file of no entry of the plugin takes nothing, named.
    let none = Defaults {
        api: 1,
        entries: Vec::new(),
    };
    assert_eq!(
        taken_by(&fake, &none, &AcceptedRecord::initial()),
        Err(TakeRefusal::NoEntry),
    );
    assert!(
        default_candidate(&none, "github").is_err(),
        "no entry, no candidate"
    );
}

/// Outcome two: the release's default list is taken only at or over the
/// highest accepted serial — below it the floor discards it, at it over
/// other bytes the shared equal-serial rule refuses it, over it the take
/// stands and the record carries the higher serial.
#[test]
fn the_default_entry_honours_the_serial_floor() {
    let defaults = default_adapter(1, None, COMMIT, "2026-12-01", "vetted");
    let bytes = default_candidate(&defaults, "github").expect("candidate");
    let fake = Fake(accepted_outcome(&bytes));
    let held = record_with(Vec::new(), Vec::new()); // the fixture's accepted serial 7
    assert_eq!(
        taken_by(&fake, &defaults, &held),
        Err(TakeRefusal::Discard(Discard::SerialLower {
            got: 1,
            want: 7
        })),
        "a candidate below the accepted serial is discarded",
    );
    let same = default_adapter(7, None, COMMIT, "2026-12-01", "vetted");
    let same_bytes = default_candidate(&same, "github").expect("candidate");
    let same_fake = Fake(accepted_outcome(&same_bytes));
    let out = taken_by(&same_fake, &same, &held);
    assert!(
        matches!(
            out,
            Err(TakeRefusal::Discard(Discard::SerialEqualBytesDiffer {
                serial: 7,
                ..
            }))
        ),
        "one serial over two lists is refused by the shared floor: {out:?}",
    );
    let higher = default_adapter(8, None, COMMIT, "2026-12-01", "vetted");
    let higher_bytes = default_candidate(&higher, "github").expect("candidate");
    let higher_fake = Fake(accepted_outcome(&higher_bytes));
    let taken =
        taken_by(&higher_fake, &higher, &held).expect("a serial over the accepted one is taken");
    assert_eq!(taken.record.serial(), 8);
}

/// The list the release's entry rides carries the entry's serial and
/// expiry: the file's word when it names one, and the module's farthest
/// moment when the release ships the entry with none. An entry naming
/// no readable moment is no defaults file.
#[test]
fn the_default_list_carries_the_entry_s_serial_and_expiry() {
    let with = default_adapter(
        4,
        Some("2026-12-31T00:00:00Z"),
        COMMIT,
        "2026-12-01",
        "vetted",
    );
    let bytes = default_candidate(&with, "github").expect("candidate");
    let list = parse(&bytes).expect("the candidate stands as a list");
    assert_eq!(list.serial, 4);
    assert_eq!(list.expires, "2026-12-31T00:00:00Z");
    assert_eq!(list.plugins.len(), 1);
    assert_eq!(list.plugins[0].name, "github");
    assert_eq!(
        list.plugins[0]
            .vetted
            .as_ref()
            .expect("the row carries the entry")
            .commit,
        COMMIT,
    );
    let without = default_adapter(4, None, COMMIT, "2026-12-01", "vetted");
    let list = parse(&default_candidate(&without, "github").expect("candidate"))
        .expect("stands as a list");
    assert_eq!(
        list.expires, NO_EXPIRY,
        "a release with no expiry gives the list its farthest moment",
    );
    assert!(
        parse_defaults(
            default_adapter_text(4, Some("noon"), COMMIT, "2026-12-01", "vetted").as_bytes()
        )
        .is_err(),
        "an entry naming no moment is refused the file's way",
    );
}

/// Outcome three at the release's own entry: a taken list whose expiry
/// has passed turns off what the module already turns off — no new
/// commit is auto-approved — and turns off nothing else: the last
/// approved entry keeps running.
#[test]
fn an_expired_default_list_still_runs_the_taken_entry_and_turns_off_approval() {
    let defaults = default_adapter(
        1,
        Some("2025-01-01T00:00:00Z"),
        COMMIT,
        "2026-12-01",
        "vetted",
    );
    let bytes = default_candidate(&defaults, "github").expect("candidate");
    let fake = Fake(accepted_outcome(&bytes));
    let taken = taken_by(&fake, &defaults, &AcceptedRecord::initial())
        .expect("an expired release entry is still the release's own");
    assert!(
        !taken.record.auto_approvable(now()),
        "an expired list turns off the auto-approval of new commits",
    );
    assert!(
        taken.record.auto_approvable(Now(1_700_000_000)),
        "before the expiry the same record approves, so it is the expiry that answers",
    );
    let list = parse(&bytes).expect("the taken list stands");
    let run = which_entry(
        &WhichCase {
            list: &list,
            defaults: &defaults,
            plugin: "github",
            blessed: true,
            pins: &pins_empty(),
            grants_given: &[],
        },
        &no_revocations,
        &supports_all,
        &taken.record,
    )
    .expect("the last approved adapter keeps running");
    assert_eq!(run.commit, COMMIT);
    assert_eq!(run.source, EntrySource::ReleaseDefault);
}

/// Outcome four at the release's own entries: on a revoked commit the
/// take falls to the newest entry that is not revoked, and with none
/// left it names the cause. A revocation the accepted record knows
/// counts as the list's own word does.
#[test]
fn a_revoked_default_entry_falls_back_and_names_the_cause_when_none_is_left() {
    let file = format!(
        "{{\"api\":1,\"entries\":[{},{}]}}",
        default_entry_object(2, OTHER, "2026-12-02", "revoked"),
        default_entry_object(1, COMMIT, "2026-12-01", "vetted"),
    );
    let defaults = parse_defaults(file.as_bytes()).expect("the fixture defaults");
    let bytes = default_candidate(&defaults, "github").expect("the standing entry rides the list");
    let fake = Fake(accepted_outcome(&bytes));
    let taken = taken_by(&fake, &defaults, &AcceptedRecord::initial())
        .expect("the newest not revoked runs");
    assert_eq!(
        taken.entry.commit, COMMIT,
        "the revoked newer entry is skipped, the older standing one is taken",
    );
    assert_eq!(taken.record.serial(), 1);
    let both = format!(
        "{{\"api\":1,\"entries\":[{},{}]}}",
        default_entry_object(2, OTHER, "2026-12-02", "revoked"),
        default_entry_object(1, COMMIT, "2026-12-01", "revoked"),
    );
    let dead = parse_defaults(both.as_bytes()).expect("the fixture defaults");
    assert_eq!(
        taken_by(&fake, &dead, &AcceptedRecord::initial()),
        Err(TakeRefusal::AllRevoked),
        "with none left the take names the cause",
    );
    let lone = default_adapter(1, None, COMMIT, "2026-12-01", "revoked");
    assert_eq!(
        taken_by(&fake, &lone, &AcceptedRecord::initial()),
        Err(TakeRefusal::AllRevoked),
        "a lone revoked entry holds, named",
    );
    // A revocation the accepted record knows stands for the list's word.
    let single = default_adapter(1, None, COMMIT, "2026-12-01", "vetted");
    let held = record_with(
        vec![revoked("tehas-app/tehas-plugin-review", COMMIT)],
        Vec::new(),
    );
    assert_eq!(
        taken_by(&fake, &single, &held),
        Err(TakeRefusal::AllRevoked),
        "a commit the host knows as revoked is not taken",
    );
}

/// The verifier of the release's own bytes: it answers Accepted for the
/// candidate this module built from the release's own file and nothing
/// else, and the host's take runs on it — no key, no network.
#[test]
fn the_release_verifier_takes_the_release_bytes_and_refuses_other_bytes() {
    let defaults = default_adapter(1, None, COMMIT, "2026-12-01", "vetted");
    let bytes = default_candidate(&defaults, "github").expect("candidate");
    let port = ReleaseDefaultVerifier::new(&defaults, "github");
    match port.verify_candidate(&bytes, b"", &[], now()) {
        VerifyOutcome::Accepted(v) => {
            assert_eq!(v.serial(), 1);
            assert_eq!(v.list().plugins[0].name, "github");
        }
        VerifyOutcome::Rejected(f) => panic!("the release's own bytes must answer: {f:?}"),
    }
    assert_eq!(
        port.verify_candidate(b"not the release's list", b"", &[], now()),
        VerifyOutcome::Rejected(VerifyFailure::Signature),
        "an unsigned list is refused by the release's own verifier",
    );
    let taken = taken_by(&port, &defaults, &AcceptedRecord::initial())
        .expect("the release answers for its own entry");
    assert_eq!(taken.entry.commit, COMMIT);
}

// ---- the declared fields of an adapter's entry, and the one default ----

/// The entry of the full list: an adapter's, with every field.
fn adapter_entry() -> Entry {
    full_list()
        .plugins
        .remove(0)
        .vetted
        .expect("the fixture entry")
}

fn defaults_of(entries: Vec<DefaultEntry>) -> Defaults {
    Defaults { api: 1, entries }
}

fn default_of(plugin: &str, entry: Entry) -> DefaultEntry {
    DefaultEntry {
        plugin: plugin.to_string(),
        list_serial: 1,
        expires: None,
        entry,
    }
}

fn pin_at(commit: &str) -> crate::features::AdapterPin {
    crate::features::AdapterPin {
        tag: "v1.2.0".to_string(),
        commit: commit.to_string(),
        asset: HASH.to_string(),
        component: HASH.to_string(),
    }
}

#[test]
fn the_default_adapter_is_the_pins_entry_and_one() {
    let e = adapter_entry();
    let d = defaults_of(vec![default_of("fixture", e.clone())]);
    let got = super::default_adapter(&d, &pin_at(COMMIT)).expect("the pinned entry");
    assert_eq!(got.entry, e, "the entry whose commit is the pin's");
    // None at the pin's commit is an error that holds the host.
    assert!(super::default_adapter(&d, &pin_at(&"1".repeat(40)))
        .expect_err("no entry at another commit")
        .contains("no adapter entry"));
    // The plugin's world is no adapter's.
    let mut ordinary = e.clone();
    ordinary.policy = plugin_world();
    assert!(super::default_adapter(
        &defaults_of(vec![default_of("fixture", ordinary)]),
        &pin_at(COMMIT)
    )
    .expect_err("a plugin's entry is no adapter")
    .contains("no adapter entry"));
    // Two adapter entries at one commit are none either.
    let two = defaults_of(vec![
        default_of("fixture", e.clone()),
        default_of("fixture-two", e.clone()),
    ]);
    let why = super::default_adapter(&two, &pin_at(COMMIT)).expect_err("two are none");
    assert!(why.contains("2 adapter entries"), "{why}");
    // The fields the host requires, each refused by name.
    let mut mute = e.clone();
    mute.label = None;
    let why = super::default_adapter(
        &defaults_of(vec![default_of("fixture", mute)]),
        &pin_at(COMMIT),
    )
    .expect_err("no label");
    assert!(why.contains("no label"), "{why}");
    let mut mute = e.clone();
    mute.reach = None;
    let why = super::default_adapter(
        &defaults_of(vec![default_of("fixture", mute)]),
        &pin_at(COMMIT),
    )
    .expect_err("no reach");
    assert!(why.contains("no reach"), "{why}");
    // The reach's laws are the host's too.
    let mut broken = e.clone();
    broken.reach.as_mut().expect("the reach").roots = vec![];
    let why = super::default_adapter(
        &defaults_of(vec![default_of("fixture", broken)]),
        &pin_at(COMMIT),
    )
    .expect_err("a refused reach holds the host");
    assert!(why.contains("reach is refused"), "{why}");
    // Persisting names its operations; without a document none are asked.
    let mut mute = e.clone();
    mute.operations = None;
    let why = super::default_adapter(
        &defaults_of(vec![default_of("fixture", mute)]),
        &pin_at(COMMIT),
    )
    .expect_err("a document with no operation");
    assert!(why.contains("persists with no operations"), "{why}");
    let mut lean = e.clone();
    lean.reach.as_mut().expect("the reach").persisted = None;
    lean.operations = None;
    lean.label = Some("Lean".to_string());
    lean.kit_sha256 = None;
    lean.kit_names = None;
    lean.docs = None;
    lean.git_root = None;
    lean.container_hosts = None;
    lean.token_shapes = None;
    lean.settle_seconds = None;
    // Neither key stands as a null: a 2.2 host refuses a list that has one.
    let bare = super::Entry {
        external: None,
        ..lean.clone()
    };
    let wrote = serde_json::to_string(&bare).expect("an entry writes");
    for key in ["settle_seconds", "external"] {
        assert!(!wrote.contains(&format!("\"{key}\":")), "{key} in {wrote}");
    }
    assert!(
        super::default_adapter(
            &defaults_of(vec![default_of("fixture", lean)]),
            &pin_at(COMMIT)
        )
        .is_ok(),
        "the fields the entry may drop, it may drop"
    );
}

#[test]
fn an_ordinary_plugins_entry_has_no_reach() {
    let reach_json =
        r#""reach":{"roots":[{"origin":"depot","path":"/v9/yards/{owner}/{repo}","barred":[]}]}"#;
    for extra in [
        reach_json.to_string(),
        r#""label":"Fixture""#.to_string(),
        r#""operations":{"open_shed":"aa"}"#.to_string(),
        r#""docs":"https://docs.example/adapter""#.to_string(),
        r#""git_root":"https://crates.io/""#.to_string(),
        r#""container_hosts":["depot.example"]"#.to_string(),
        format!(r#""kit_sha256":"{HASH}""#),
        r#""kit_names":["fixture-kit"]"#.to_string(),
        r#""token_shapes":[{"prefix":"fix_","rest":"base64url","least":20}]"#.to_string(),
        r#""settle_seconds":60"#.to_string(),
    ] {
        let entry = with_fields(
            &entry_json(COMMIT, &["view"], &plugin_world()),
            &extra.replace("\"open_shed\":\"aa\"", &format!("\"open_shed\":\"{HASH}\"")),
        );
        let why = parsed_with(&entry).expect_err("an ordinary plugin carries none of them");
        assert!(
            why.contains("belongs to an adapter only"),
            "{why} for {extra}"
        );
    }
    // The same fields read on an adapter's entry.
    let entry = with_fields(&entry_json(COMMIT, &["view"], &adapter_world()), reach_json);
    parsed_with(&entry).expect("an adapter's entry carries its reach");
}

#[test]
fn a_list_of_before_the_reach_still_reads() {
    let list = parse(&fixture_list(3)).expect("a list before the reach");
    assert!(list.plugins.iter().all(|p| p
        .vetted
        .as_ref()
        .is_none_or(|e| e.reach.is_none() && e.label.is_none())));
    // An adapter's entry reads with none of the new fields: the reader
    // takes them, and the host asks them when it runs the adapter.
    let entry = entry_json(COMMIT, &["view"], &adapter_world());
    parsed_with(&entry).expect("an adapter entry before the reach still reads");
}

#[test]
fn the_manifest_and_the_entry_have_one_reach_schema() {
    let list = api("vetted-list.schema.json");
    let manifest = api("plugin-manifest.schema.json");
    let at_list =
        &list["properties"]["plugins"]["items"]["properties"]["vetted"]["properties"]["reach"];
    let at_manifest = &manifest["properties"]["adapter"]["properties"]["reach"];
    assert!(
        at_list.get("properties").is_some() && at_manifest.get("properties").is_some(),
        "both schemas hold the reach, not a bare reference"
    );
    assert_eq!(
        serde_json::to_string(at_list).expect("the list's bytes"),
        serde_json::to_string(at_manifest).expect("the manifest's bytes"),
        "one reach, one shape, one spelling"
    );
}

#[test]
fn a_git_root_with_a_shell_word_is_refused() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    let with = |root: &str| with_fields(&good, &format!("\"git_root\":{root}"));
    parsed_with(&with(r#""https://crates.io/""#)).expect("the origins' own host, plainly");
    for bad in [
        r#""https://crates.io/; rm -rf /tmp""#,
        r#""https://crates.io/$(id)""#,
        r#""https://crates.io/`id`""#,
        r#""https://crates.io""#,
        r#""https://CRATES.IO/""#,
        r#""http://crates.io/""#,
        r#""https:///""#,
    ] {
        assert!(parsed_with(&with(bad)).is_err(), "{bad}");
    }
    let why = parsed_with(&with(r#""https://crates.io/; rm -rf /tmp""#))
        .expect_err("a line a shell reads");
    assert!(why.contains("git root"), "{why}");
}

#[test]
fn a_git_root_off_the_origins_is_refused() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    let with = |root: &str| with_fields(&good, &format!("\"git_root\":{root}"));
    let why = parsed_with(&with(r#""https://evil.example/""#)).expect_err("a host no origin names");
    assert!(why.contains("off its origins"), "{why}");
}

#[test]
fn the_declared_shapes_are_held_to_their_words() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    for bad in [
        // The label: 1 to 24, no control character.
        r#""label":"""#,
        r#""label":"LLLLLLLLLLLLLLLLLLLLLLLLL""#,
        r#""label":"a\u0007b""#,
        // The operations: a name and its hash, at least one.
        r#""operations":{}"#,
        r#""operations":{"1bad":"aa"}"#,
        r#""operations":{"open_shed":"nothash"}"#,
        // The document's address: https alone.
        r#""docs":"http://docs.example/""#,
        r#""docs":"https://docs.example/?q=1""#,
        // The container hosts: lowercase domains, at most eight.
        r#""container_hosts":[]"#,
        r#""container_hosts":["localhost"]"#,
        r#""container_hosts":["Depot.example"]"#,
        r#""container_hosts":["depot.example","depot.example"]"#,
        // The kit: a hash, and words for names.
        &format!(r#""kit_sha256":"{HASH}","kit_names":["Bad Kit"]"#) as &str,
        // The token shapes: a prefix, a rest, a least.
        r#""token_shapes":[{"prefix":"fi","rest":"base64url","least":20}]"#,
        r#""token_shapes":[{"prefix":"fix_","rest":"hex","least":20}]"#,
        r#""token_shapes":[{"prefix":"fix_","rest":"base64url","least":9}]"#,
        r#""token_shapes":[{"prefix":"fix_","rest":"base64url","least":65}]"#,
        // The settle time: 1 to 600 whole seconds.
        r#""settle_seconds":0"#,
        r#""settle_seconds":601"#,
        r#""settle_seconds":1.5"#,
        r#""settle_seconds":"60""#,
    ] {
        let entry = with_fields(&good, bad);
        assert!(parsed_with(&entry).is_err(), "{bad}");
    }
    // And the same fields, well-formed, read.
    let entry = with_fields(
        &good,
        &format!(
            "\"label\":\"Fixture\",\"operations\":{{\"open_shed\":\"{HASH}\"}},\
             \"docs\":\"https://docs.example/adapter\",\"git_root\":\"https://crates.io/\",\
             \"container_hosts\":[\"depot.example\",\"kit.example\"],\"kit_sha256\":\"{HASH}\",\
             \"kit_names\":[\"fixture-kit\"],\
             \"token_shapes\":[{{\"prefix\":\"fix_\",\"rest\":\"base64url\",\"least\":20}}],\
             \"settle_seconds\":60"
        ),
    );
    let list = parsed_with(&entry).expect("the fields well-formed");
    let e = list.plugins[0].vetted.as_ref().expect("the entry");
    assert_eq!(e.label.as_deref(), Some("Fixture"));
    assert_eq!(e.container_hosts.as_ref().expect("hosts").len(), 2);
    assert_eq!(e.settle_seconds, Some(60));
    assert_eq!(
        e.token_shapes,
        Some(vec![TokenShape {
            prefix: "fix_".to_string(),
            rest: TokenRest::Base64Url,
            least: 20,
            person: false,
        }])
    );
}

/// The mark of a person's kind is a plain yes or no in the entry too:
/// a null is refused, as the schema has it.
#[test]
fn a_person_mark_of_null_is_refused() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    let entry = with_fields(
        &good,
        &format!(
            "\"label\":\"Fixture\",\"operations\":{{\"open_shed\":\"{HASH}\"}},\
             \"docs\":\"https://docs.example/adapter\",\"git_root\":\"https://crates.io/\",\
             \"container_hosts\":[\"depot.example\",\"kit.example\"],\"kit_sha256\":\"{HASH}\",\
             \"kit_names\":[\"fixture-kit\"],\
             \"token_shapes\":[{{\"prefix\":\"fix_\",\"rest\":\"base64url\",\"least\":20,\"person\":null}}]"
        ),
    );
    assert!(parsed_with(&entry).is_err(), "a null mark is refused");
}

/// An absent mark and a false mark are one thing, no: both read the
/// same, and what read as no is not written out again.
#[test]
fn an_absent_person_mark_and_a_false_one_are_one_thing() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    let fields = |mark: &str| {
        format!(
            "\"label\":\"Fixture\",\"operations\":{{\"open_shed\":\"{HASH}\"}},\
             \"docs\":\"https://docs.example/adapter\",\"git_root\":\"https://crates.io/\",\
             \"container_hosts\":[\"depot.example\",\"kit.example\"],\"kit_sha256\":\"{HASH}\",\
             \"kit_names\":[\"fixture-kit\"],\
             \"token_shapes\":[{{\"prefix\":\"fix_\",\"rest\":\"base64url\",\"least\":20{mark}}}]"
        )
    };
    let absent = parsed_with(&with_fields(&good, &fields(""))).expect("no mark reads");
    let no = parsed_with(&with_fields(&good, &fields(",\"person\":false")))
        .expect("a false mark reads as the absent one");
    let of = |l: &VettedList| {
        l.plugins[0]
            .vetted
            .as_ref()
            .expect("the entry")
            .token_shapes
            .clone()
    };
    assert_eq!(
        of(&absent),
        of(&no),
        "absent and false are one thing for the derive"
    );
    let back = serde_json::to_value(of(&absent)).expect("the shapes write back");
    assert!(
        back[0].get("person").is_none(),
        "a no is left out, not written"
    );
}

/// A shape the entry marks keeps its true through the derive: in as a
/// true, and out again as one.
#[test]
fn the_derive_carries_a_person_mark_of_true() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    let entry = with_fields(
        &good,
        &format!(
            "\"label\":\"Fixture\",\"operations\":{{\"open_shed\":\"{HASH}\"}},\
             \"docs\":\"https://docs.example/adapter\",\"git_root\":\"https://crates.io/\",\
             \"container_hosts\":[\"depot.example\",\"kit.example\"],\"kit_sha256\":\"{HASH}\",\
             \"kit_names\":[\"fixture-kit\"],\
             \"token_shapes\":[{{\"prefix\":\"fix_\",\"rest\":\"base64url\",\"least\":20,\"person\":true}}]"
        ),
    );
    let list = parsed_with(&entry).expect("a true mark reads");
    let shapes = list.plugins[0]
        .vetted
        .as_ref()
        .expect("the entry")
        .token_shapes
        .clone();
    assert_eq!(
        shapes,
        Some(vec![TokenShape {
            prefix: "fix_".to_string(),
            rest: TokenRest::Base64Url,
            least: 20,
            person: true,
        }]),
        "the mark of a person's kind is carried in"
    );
    let back = serde_json::to_value(&shapes).expect("the shapes write back");
    assert_eq!(
        back[0]["person"],
        json!(true),
        "the mark of a person's kind is carried out"
    );
}

/// The label is shown on pages and in people's words: markup a page
/// would read and a character a reader does not see are no name. A
/// plain name of a person's words, spaces kept, reads.
#[test]
fn a_label_with_markup_or_a_hidden_character_is_refused() {
    let good = entry_json(COMMIT, &["view"], &adapter_world());
    for bad in [
        r#""label":"Forge & Co""#,
        r#""label":"a<b>""#,
        r#""label":"a>b""#,
        r#""label":"a\u0022b""#,
        r#""label":"a`b""#,
        r#""label":"a\u202eb""#,
        r#""label":"a\u2060b""#,
        r#""label":"a\u00adb""#,
    ] {
        let why = parsed_with(&with_fields(&good, bad))
            .expect_err("a page would misread this as more than a name");
        assert!(why.contains("label"), "{why} for {bad}");
    }
    for ok in [r#""label":"Forge""#, r#""label":"Forge Pro""#] {
        parsed_with(&with_fields(&good, ok)).expect("a plain label reads");
    }
}

/// The default adapter's label answers from the entries' bytes, and a
/// refusal keeps the reader's reason words: the missing label names the
/// entry, a malformed label is refused by the parse under the label's
/// name, and none or two adapter entries say how many they found.
#[test]
fn the_default_adapter_label_answers_or_names_its_refusal() {
    let e = adapter_entry(); // the fixture entry, labelled "Fixture"
    let bytes = serde_json::to_vec(&defaults_of(vec![default_of("fixture", e.clone())]))
        .expect("the fixture bytes");
    assert_eq!(
        default_adapter_label(&bytes).expect("the entry's own label"),
        "Fixture",
        "the answer is the entry's label"
    );
    let mut mute = e.clone();
    mute.label = None;
    let bytes =
        serde_json::to_vec(&defaults_of(vec![default_of("fixture", mute)])).expect("fixture bytes");
    let why = default_adapter_label(&bytes).expect_err("no label, no answer");
    assert!(why.contains("names no label"), "{why}");
    assert!(
        why.contains("fixture"),
        "the refusal names the entry: {why}"
    );
    let mut hidden = e.clone();
    hidden.label = Some("a\u{202e}b".to_string());
    let bytes = serde_json::to_vec(&defaults_of(vec![default_of("fixture", hidden)]))
        .expect("the fixture bytes");
    let why = default_adapter_label(&bytes).expect_err("a hidden character is no label");
    assert!(
        why.contains("label"),
        "the parse keeps the label's name: {why}"
    );
    let mut ordinary = e.clone();
    ordinary.policy = plugin_world();
    // A plugin's entry carries none of the adapter's fields, so the
    // reader reads it and finds no adapter among the entries.
    ordinary.routes_sha256 = None;
    ordinary.origins = None;
    ordinary.label = None;
    ordinary.operations = None;
    ordinary.reach = None;
    ordinary.docs = None;
    ordinary.git_root = None;
    ordinary.container_hosts = None;
    ordinary.kit_sha256 = None;
    ordinary.kit_names = None;
    ordinary.token_shapes = None;
    ordinary.settle_seconds = None;
    let bytes = serde_json::to_vec(&defaults_of(vec![default_of("fixture", ordinary)]))
        .expect("the fixture bytes");
    let why = default_adapter_label(&bytes).expect_err("a plugin's entry is no adapter's");
    assert!(why.contains("no adapter entry"), "{why}");
    let bytes = serde_json::to_vec(&defaults_of(vec![
        default_of("fixture", e.clone()),
        default_of("fixture-two", e),
    ]))
    .expect("the fixture bytes");
    let why = default_adapter_label(&bytes).expect_err("two are none");
    assert!(why.contains("2 adapter entries"), "{why}");
}

/// The entry's bytes with `extra` added to the entry's object.
fn with_fields(entry: &str, extra: &str) -> String {
    let at = entry.rfind('}').expect("an object");
    format!("{},{extra}}}", &entry[..at])
}

fn parsed_with(entry: &str) -> Result<VettedList, String> {
    parse(
        list_json(
            3,
            "2026-12-31T00:00:00Z",
            &[row_json("fixture", "vetted", Some(entry))],
        )
        .as_bytes(),
    )
}
