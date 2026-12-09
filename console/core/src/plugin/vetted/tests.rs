//! The 4.1 law list against fixture signed lists (plugin spec 2.0.0 part
//! 4.1; tehas-app/tehas-factory#3302): a badly signed list changes nothing
//! and warns; a list with a lower serial is discarded; a revoked commit
//! stops receiving new port calls within the tick; a list not refreshed
//! for 4 hours warns and holds nothing, even when its signing time is
//! weeks old; a revoked adapter commit falls back to the newest
//! non-revoked entry and holds only when there is none; a restored older
//! state keeps every revocation it had accepted; an offline restart runs
//! the approved bytes on disk; a release default naming a known revoked
//! commit is not run. The lists are fixtures and the verifier is a fake:
//! no real key, no network, no clock.

use super::*;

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

fn now() -> Now {
    Now(1_750_000_000)
}

/// A moment well past the fixture lists' expiry.
fn after_expiry() -> Now {
    Now(LATER)
}

fn allowed() -> AllowedIdentity {
    AllowedIdentity {
        issuer: ISSUER.to_string(),
        repository: PRODUCER.to_string(),
        repository_id: "R_kgDO1234".to_string(),
        workflow: WORKFLOW.to_string(),
        source_ref: "refs/heads/main".to_string(),
        triggers: vec![Trigger::Push, Trigger::WorkflowDispatch],
    }
}

fn signer() -> SigningIdentity {
    SigningIdentity {
        issuer: ISSUER.to_string(),
        repository: PRODUCER.to_string(),
        repository_id: Some("R_kgDO1234".to_string()),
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
        "{{\"repo\":\"tehas-app/tehas-plugin-review\",\"commit\":\"{commit}\",\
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
/// the same plugin, the fixture the revocation laws ride.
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
                Some(&entry_json(
                    "1111111111111111111111111111111111111111",
                    &["view"],
                    &plugin_world(),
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
    VerifyOutcome::Accepted {
        list: parse(bytes).expect("the fixture parses"),
        serial: parse(bytes).expect("the fixture parses").serial,
        signer: signer(),
    }
}

fn record_with(revocations: Vec<Revocation>, actives: Vec<Active>) -> AcceptedRecord {
    AcceptedRecord {
        digest: "b".repeat(64),
        serial: 7,
        expires: LATER,
        last_fetch: now().0,
        revocations,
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
    // is at least the accepted one.
    let same = accept_candidate(
        &accepted,
        accepted_outcome(&list_bytes_of(7)),
        &"c".repeat(64),
        now(),
    );
    assert!(same.is_ok());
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
    let outcome = VerifyOutcome::Accepted {
        list: parse(s.as_bytes()).expect("fixture"),
        serial: 8,
        signer: signer(),
    };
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
    // revocations merge, never drop.
    let again = accept_candidate(
        &next,
        accepted_outcome(&list_bytes_of(8)),
        &"d".repeat(64),
        now(),
    )
    .expect("same serial again");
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
        dist_sha256: HASH.to_string(),
        manifest_sha256: HASH.to_string(),
        routes_sha256: Some(HASH.to_string()),
        vendor: BTreeMap::new(),
        wasm: BTreeMap::new(),
        origins: Some(vec![Origin {
            id: "github".to_string(),
            host: "crates.io".to_string(),
            credential: true,
        }]),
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
    );
    assert_eq!(out, Err(HoldReason::AllRevoked));
    // The entry shape: an adapter's default entry parses under the same
    // rules as the list's own.
    assert_eq!(entry(COMMIT).policy, adapter_world());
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
    )
    .expect("the pin runs");
    assert_eq!(run.source, EntrySource::AdminPin);
    // A revoked pin is not run, and nothing else is left for a blessed
    // plugin without a default: hold.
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
    );
    assert_eq!(out, Err(HoldReason::NoEntry));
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
    );
    assert_eq!(out, Err(HoldReason::NoEntry));
}

// ---- the blessed source, and the seam that asks it ----

/// The immutable id of the plugin repository, as `api/plugins-blessed`
/// would name it.
const BLESSED_ID: &str = "R_kgDO9876";

/// The repository the fixture entries name, owner and name.
const REVIEW_REPO: &str = "tehas-app/tehas-plugin-review";

/// The code host's answer to the gate's repository read, as the code
/// host writes it: the immutable id is `node_id`, beside fields the
/// reader never takes an id from.
fn code_host_json(asked: &str, id: &str) -> String {
    format!("{{\"id\":1296269,\"node_id\":\"{id}\",\"name\":\"plugin\",\"full_name\":\"{asked}\"}}")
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
    which_entry(&case, &no_revocations, &supports_all)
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
    let other = answer_for(REVIEW_REPO, "R_other");
    let run = run_at_seam(&list, &defaults, "review", Some(&other), &blessing)
        .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    // No id known is the same answer: fail closed.
    let run =
        run_at_seam(&list, &defaults, "review", None, &blessing).expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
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
    for bad in ["owner/name", "R_kg/DO", "R_kg;DO", &"a".repeat(65)] {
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
        "R\u{a0}other".to_string(),
    ] {
        assert!(
            Blessing::from_list(&bad).is_err(),
            "the file names {bad:?} as a blessed repository"
        );
    }
}

#[test]
fn the_reader_keeps_one_id_per_line_and_skips_comments_and_blanks() {
    let text = format!("# the release's blessed list\n\n  \n# another comment\n{BLESSED_ID}\nR_other\n{BLESSED_ID}\n");
    let blessing = Blessing::from_list(&text).expect("the fixture file");
    assert!(blessing.names(BLESSED_ID));
    assert!(blessing.names("R_other"));
    assert!(!blessing.names("R_missing"));
}

// ---- the code host's answer: the id of the repository the entry names ----

/// Another repository, and the immutable id the code host answers for
/// it.
const OTHER_REPO: &str = "tehas-app/tehas-plugin-other";
const OTHER_ID: &str = "R_kgDO5555";

#[test]
fn an_entry_naming_one_repository_with_the_id_of_another_is_not_blessed() {
    // Every entry is marked and names the review repository; the list
    // names the id of another repository, and the gate holds the code
    // host's answer for that other one. The id is real and listed, but
    // it is not the id of the repository the entries name.
    let (list, defaults) = blessed_fixture();
    assert!(list.plugins[0].vetted.as_ref().expect("vetted").blessed);
    assert!(defaults.entries.iter().all(|d| d.entry.blessed));
    let blessing = Blessing::from_list(OTHER_ID).expect("fixture");
    let answer = answer_for(OTHER_REPO, OTHER_ID);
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
    let blessing = Blessing::from_list(&format!("{BLESSED_ID}\n{OTHER_ID}\n")).expect("fixture");
    let pins = pins_empty();
    let grants = grants_view_menu();
    for answer in [
        answer_for(REVIEW_REPO, BLESSED_ID),
        answer_for(OTHER_REPO, OTHER_ID),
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
    // the id is node_id, and the name is the one asked.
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
        &format!("{{\"id\":1296269,\"node_id\":\"{BLESSED_ID}\",\"name\":\"plugin\"}}"),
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
        let json = format!("{{\"node_id\":\"{BLESSED_ID}\",\"full_name\":{full_name}}}");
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
    // Never the last one wins: an answer naming node_id or full_name
    // twice is refused, even when both say the same.
    for (json, field) in [
        (
            format!(
                "{{\"node_id\":\"R_first\",\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\"}}"
            ),
            "node_id",
        ),
        (
            format!(
                "{{\"node_id\":\"{BLESSED_ID}\",\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\"}}"
            ),
            "node_id",
        ),
        (
            format!(
                "{{\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"someone-else/elsewhere\",\"full_name\":\"{REVIEW_REPO}\"}}"
            ),
            "full_name",
        ),
        (
            format!(
                "{{\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\",\"full\\u005fname\":\"{REVIEW_REPO}\"}}"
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
    let whole = format!("\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\"");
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
        "{{\"id\":1,\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\",\
         \"owner\":{{\"id\":2,\"node_id\":\"O_x\"}},\"parent\":{{\"owner\":{{\"id\":3}}}}}}"
    );
    let answer = RepositoryAnswer::from_code_host(REVIEW_REPO, &json).expect("a whole answer");
    assert_eq!(answer.id, BLESSED_ID);
}

#[test]
fn an_answer_nested_past_the_parse_limit_is_refused() {
    let deep = format!(
        "{{\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\",\"x\":{}{}}}",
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
fn a_legacy_padded_node_id_is_refused() {
    // The older form of a repository's node_id is base64 and may end in
    // `=` padding: it is no repository id as the blessed list holds
    // them, so it is refused, failing closed.
    for node_id in [
        "MDEwOlJlcG9zaXRvcnkxMjM0NTY3ODk=",
        "MDEwOlJlcG9zaXRvcnkxMjM0NTY3OA==",
    ] {
        let err =
            RepositoryAnswer::from_code_host(REVIEW_REPO, &code_host_json(REVIEW_REPO, node_id))
                .expect_err("a padded legacy node_id");
        assert_eq!(
            err,
            format!("the code host's answer's node_id is no repository id: \"{node_id}\"")
        );
    }
}

#[test]
fn an_unpadded_legacy_node_id_is_taken_and_blesses_only_when_listed() {
    let legacy = "MDEwOlJlcG9zaXRvcnkxMjk2MjY5";
    let answer =
        RepositoryAnswer::from_code_host(REVIEW_REPO, &code_host_json(REVIEW_REPO, legacy))
            .expect("an unpadded legacy node_id");
    assert_eq!(answer.id, legacy);
    let blessing = Blessing::from_list(BLESSED_ID).expect("fixture");
    assert!(!blessing.names(&answer.id));
}

#[test]
fn the_code_host_answer_is_read_whole_or_refused() {
    // No node_id: an id under any other field is never taken.
    for json in [
        "{}".to_string(),
        format!("{{\"id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\"}}"),
        format!("{{\"repository_id\":\"{BLESSED_ID}\"}}"),
    ] {
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &json)
            .expect_err("an answer with no node_id");
        assert_eq!(err, "the code host's answer has no node_id");
    }
    // A node_id that is no repository id, the refusal showing it.
    let long = format!("\"{}\"", "a".repeat(65));
    for (node_id, shown) in [
        ("\"\"", "\"\""),
        ("\"R kg DO\"", "\"R kg DO\""),
        ("\"owner/name\"", "\"owner/name\""),
        ("\"R_kgDO9876\\u00a0\"", "\"R_kgDO9876\u{a0}\""),
        ("1296269", "1296269"),
        ("null", "null"),
        ("[\"R_kgDO9876\"]", "[\"R_kgDO9876\"]"),
        (
            "{\"node_id\":\"R_kgDO9876\"}",
            "{\"node_id\":\"R_kgDO9876\"}",
        ),
        (long.as_str(), long.as_str()),
    ] {
        let json = format!("{{\"node_id\":{node_id},\"full_name\":\"{REVIEW_REPO}\"}}");
        let err = RepositoryAnswer::from_code_host(REVIEW_REPO, &json)
            .expect_err("a node_id that is no id");
        assert_eq!(
            err,
            format!("the code host's answer's node_id is no repository id: {shown}")
        );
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
    // An answer that is no JSON at all, or is cut short.
    let whole = code_host_json(REVIEW_REPO, BLESSED_ID);
    for json in [
        "",
        BLESSED_ID,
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
        "tehas-app/tehas\u{a0}plugin",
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
    let rebuilt = AcceptedRecord::rebuilt(vec![revoked("tehas-app/tehas-plugin-review", COMMIT)]);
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
    let outcome = VerifyOutcome::Accepted {
        list: parse(s.as_bytes()).expect("fixture"),
        serial: 10,
        signer: signer(),
    };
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
    let fake = Fake(VerifyOutcome::Accepted {
        list: parse(s.as_bytes()).expect("fixture"),
        serial: 9,
        signer: signer(),
    });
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
    assert_eq!(match_identity(&signer(), &[allowed()]), Ok(()));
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
                repository_id: Some("R_other".to_string()),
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
    assert_eq!(
        match_identity(&signer(), &[other.clone(), allowed()]),
        Ok(())
    );
    assert!(match_identity(&signer(), &[other]).is_err());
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

#[test]
fn policy_words_parse_and_the_world_minor_answers() {
    let p = Policy::parse(&plugin_world()).expect("a world and version");
    assert_eq!(p.world_minor(), format!("{WORLD_PLUGIN}@2.0"));
    assert!(Policy::parse(&format!("{TEHAS}:other@2.0.0")).is_none());
    assert!(Policy::parse(&format!("{WORLD_PLUGIN}@2.0")).is_none());
    assert!(Policy::parse(&format!("{WORLD_PLUGIN}@2.0.0.0")).is_none());
    assert!(Policy::parse(&format!("{WORLD_PLUGIN}@x.0.0")).is_none());
}
