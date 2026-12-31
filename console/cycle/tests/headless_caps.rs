//! What tehas reads of pi-rukas's headless runner's --capabilities answer:
//! the caps verbs of tehas-cycle, run as the built program.

mod headless;

use headless::*;
use std::fs;
use std::path::PathBuf;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, PIRUKAS_JSON};

/// The result schema tehas-cycle takes.
const RESULT: u64 = 5;

/// What tehas work gives a cycle's container, of PI_ENSEMBLE_* names.
const GIVEN: &str = "PI_ENSEMBLE_SANDBOX_MODE PI_ENSEMBLE_WORKSPACE_ROOT PI_ENSEMBLE_MAX_WORKSTREAMS PI_ENSEMBLE_VERIFY_TIMEOUT_MS
  PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS PI_ENSEMBLE_SUBAGENT_MODEL PI_ENSEMBLE_SUBAGENT_PROVIDER";

/// The --capabilities answers of the three runners.
fn caps() -> String {
    read(fx().join("capabilities.json"))
}
fn ncaps() -> String {
    read(nx().join("capabilities.json"))
}
fn scaps() -> String {
    read(sx().join("capabilities.json"))
}

/// The --capabilities answer of the v2.2.0 release (6ac1b23), made by its
/// buildCapabilities: lean is the one driver there, under `work` and
/// `work-lean`.
fn rcaps() -> String {
    read(fixture("headless-2.2.0").join("capabilities.json"))
}

/// The --capabilities answer of the v3.0.0 release (35f2bc4), as its
/// bin/pi-rukas-headless prints it, laid out as the one of v2.2.0 is.
fn rcaps_3_0() -> String {
    read(fixture("headless-3.0.0").join("capabilities.json"))
}

/// The --capabilities answer of the v3.2.0 release (c11b434), as its
/// bin/pi-rukas-headless prints it in a base image built from that commit.
fn rcaps_3_2() -> String {
    read(fixture("headless-3.2.0").join("capabilities.json"))
}

/// `caps unsupported <flags> <names> <features>` of an answer.
fn unsupported(answer: &str, flags: &str, names: &str, features: &str) -> Out {
    exec(
        &["caps", "unsupported", flags, names, features],
        Some(answer),
    )
}

fn reads_images(answer: &str) -> String {
    exec(&["caps", "reads-images"], Some(answer)).out
}

fn mode(answer: &str, feature: &str) -> Out {
    exec(&["caps", "mode", feature], Some(answer))
}

fn expired(answer: &str, workarounds: &str) -> String {
    exec(&["caps", "expired", workarounds], Some(answer)).out
}

/// The pointer of the input of that name in a --capabilities answer.
fn input_at(answer: &str, name: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(answer).unwrap();
    let i = v["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["name"] == name)
        .unwrap();
    format!("/inputs/{i}")
}

/// A tehas-cycle in libexec/ of a scratch tree, beside the lib/ whose
/// polyfills it reads, and lib/polyfill-someFeature.sh there.
fn beside(t: &TestDir) -> PathBuf {
    fs::create_dir_all(t.join("lib")).unwrap();
    fs::create_dir_all(t.join("libexec")).unwrap();
    let program = t.join("libexec/tehas-cycle");
    copy_exe(CYCLE, &program).unwrap();
    fs::write(t.join("lib/polyfill-someFeature.sh"), "").unwrap();
    program
}

#[test]
fn the_runner_of_v205_supports_what_the_build_asks_of_a_lean_turn() {
    // The verb asked here is the lean one: the build roots ask work-lean, and
    // the answer of v2.2.0 takes these flags.
    let given = format!("{GIVEN} PI_ENSEMBLE_EXTRA_IMAGE_DIRS");
    let flags = "--timeout 360 --json".to_string();
    assert_eq!(unsupported(&rcaps(), &flags, &given, "").out, "");
}

/// What a cycle gives a runner of 2.2 one of 3.0 takes too. Four settings that
/// 2.2 had are gone there, and an instance that still sets one is refused with
/// its name.
#[test]
fn the_runner_of_v300_takes_a_cycle_and_names_the_settings_it_dropped() {
    let given = format!(
        "{GIVEN} PI_ENSEMBLE_EXTRA_IMAGE_DIRS PI_ENSEMBLE_HANDOFF_CHANNEL PI_ENSEMBLE_HANDOFF_TIMEOUT_MS PI_ENSEMBLE_CYCLE_DEADLINE
  PI_ENSEMBLE_VERIFY_CONCURRENCY PI_ENSEMBLE_SPAWN_TIMEOUT_MS PI_ENSEMBLE_LEAN_DIRECT_LAND PI_ENSEMBLE_LEAN_MERGE"
    );
    let flags = "--timeout 360 --json --continue-pr";
    let features = "leanHandoffHost leanDeadline";
    let dropped = "PI_ENSEMBLE_LEAN_DETECT_VERIFY PI_ENSEMBLE_LEAN_DIRECT_COMPLETE_FIX PI_ENSEMBLE_LEAN_DIRECT_LENGTH_REBUY PI_ENSEMBLE_LEAN_DIRECT_PROOF_FIX";
    let (old, new) = (rcaps(), rcaps_3_0());
    for answer in [&old, &new] {
        assert_eq!(unsupported(answer, flags, &given, features).out, "");
        assert_eq!(reads_images(answer), "1");
    }
    assert_eq!(unsupported(&old, flags, dropped, "").out, "");
    assert_eq!(
        unsupported(&new, flags, dropped, "").out,
        format!("the input {}", dropped.replace(' ', "\nthe input "))
    );
}

/// The runner of 3.2 publishes the exit codes as version 3, which adds the code
/// of its verb merge-audit alone, and takes what a cycle gives one of 3.0.
#[test]
fn the_runner_of_v320_takes_a_cycle_as_the_one_of_v300_does() {
    let given = format!(
        "{GIVEN} PI_ENSEMBLE_EXTRA_IMAGE_DIRS PI_ENSEMBLE_HANDOFF_CHANNEL PI_ENSEMBLE_HANDOFF_TIMEOUT_MS PI_ENSEMBLE_CYCLE_DEADLINE
  PI_ENSEMBLE_VERIFY_CONCURRENCY PI_ENSEMBLE_SPAWN_TIMEOUT_MS PI_ENSEMBLE_LEAN_DIRECT_LAND PI_ENSEMBLE_LEAN_MERGE"
    );
    let features = "leanHandoffHost leanDeadline";
    let answer = rcaps_3_2();
    assert!(answer.contains("\"unchecked\": 20"), "{answer}");
    for flags in [
        "--timeout 360 --json --continue-pr",
        "--timeout 360 --json --base main",
    ] {
        assert_eq!(
            unsupported(&answer, flags, &given, features).out,
            "",
            "{flags}"
        );
    }
    assert_eq!(reads_images(&answer), "1");
}

/// The inputs a host may set in the --capabilities answer of the v1.0.0
/// release (a4e3a72), a family as each of its members and an open one as a
/// name of its own. The fixture keeps the names, scopes and members alone.
fn settable_in_1_0() -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct Answer {
        inputs: Vec<Input>,
    }
    #[derive(serde::Deserialize)]
    struct Input {
        name: String,
        scope: String,
        #[serde(default)]
        members: Vec<String>,
    }
    let text = read(fixture("headless-1.0.0").join("capabilities.json"));
    let answer: Answer = serde_json::from_str(&text).unwrap();
    let mut all = Vec::new();
    for i in answer.inputs {
        if !matches!(i.scope.as_str(), "cycle" | "sandbox") {
            continue;
        }
        let Some((front, _)) = i.name.split_once('<') else {
            all.push(i.name);
            continue;
        };
        assert!(i.name.ends_with('>'), "{}", i.name);
        if i.members.is_empty() {
            all.push(format!("{front}ANY"));
        }
        all.extend(i.members.iter().map(|m| format!("{front}{m}")));
    }
    all
}

/// The page of the update lists the settings that pi-rukas 1.0 took and 3.0
/// refuses, all of them and no other.
#[test]
fn the_update_page_lists_every_setting_of_1_0_the_runner_of_v300_refuses() {
    let page = read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/docs/tools-update.md"
    ));
    let (_, step) = page
        .split_once("Take out the pi-rukas settings that 3.0 does not have")
        .unwrap();
    let (step, _) = step.split_once("\n\n").unwrap();
    let listed: Vec<&str> = step
        .split('`')
        .filter(|w| w.starts_with("PI_ENSEMBLE_"))
        .collect();
    let said = unsupported(&rcaps_3_0(), "", &settable_in_1_0().join(" "), "").out;
    let mut refused: Vec<&str> = said
        .lines()
        .map(|l| l.strip_prefix("the input ").unwrap())
        .collect();
    refused.sort_unstable();
    assert_eq!(listed, refused);
}

#[test]
fn a_runner_before_worklean_is_refused_every_flag_and_the_lean_checks() {
    let flags = "--timeout 360 --json --restart".to_string();
    assert_eq!(
        unsupported(&scaps(), &flags, "", "").out,
        "exit codes version 1, not 2 or 3
the feature workLeanResultSchema 5
pi-rukas 0.14.0, older than 2.2.0
the flag --timeout
the flag --json
the flag --restart"
    );
}

#[test]
fn the_result_schema_the_bash_reads_is_the_one_tehascycle_takes() {
    let answer = edit(
        &rcaps(),
        "/contracts/resultSchema/version",
        Some(&RESULT.to_string()),
    );
    assert_eq!(unsupported(&answer, PIRUKAS_JSON, "", "").out, "");
}

#[test]
fn a_runner_on_result_schema_3_is_refused_for_its_contracts() {
    // These runners came before the suite tier and its bound.
    let old_given = GIVEN.replacen(" PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS", "", 1);
    let names = format!("{old_given} PI_ENSEMBLE_EXTRA_IMAGE_DIRS");
    let refused = "exit codes version 1, not 2 or 3
result schema version 3, not 5
the feature workLeanResultSchema 5
pi-rukas 0.12.80, older than 2.2.0";
    assert_eq!(unsupported(&caps(), "", &names, "").out, refused);
    assert_eq!(unsupported(&ncaps(), "", &names, "").out, refused);
}

#[test]
fn a_roles_model_and_provider_are_inputs_of_their_family() {
    let names = "PI_ENSEMBLE_MODEL_DEVELOPER PI_ENSEMBLE_PROVIDER_CODE_REVIEW_SPECIALIST";
    assert_eq!(unsupported(&rcaps(), PIRUKAS_JSON, names, "").out, "");
}

#[test]
fn a_name_the_build_does_not_read_one_it_sets_on_its_own_children_and_one_of_its_wrapper_are_each_named(
) {
    let names = "PI_ENSEMBLE_NOT_A_LEVER PI_ENSEMBLE_SUBAGENT_MODE PI_ENSEMBLE_NO_SSH";
    assert_eq!(
        unsupported(&rcaps(), PIRUKAS_JSON, names, "").out,
        "the input PI_ENSEMBLE_NOT_A_LEVER
the input PI_ENSEMBLE_SUBAGENT_MODE
the input PI_ENSEMBLE_NO_SSH"
    );
}

#[test]
fn only_the_flags_are_checked_not_their_values() {
    let flags = "--timeout 360 --json --bogus".to_string();
    assert_eq!(
        unsupported(&rcaps(), &flags, "", "").out,
        "the flag --bogus"
    );
}

#[test]
fn each_contract_version_is_checked() {
    let mut answer = edit(&scaps(), "/contracts/exitCodes/version", Some("4"));
    answer = edit(&answer, "/contracts/resultSchema/version", Some("6"));
    answer = edit(&answer, "/contracts/ndjson/stable/version", Some("9"));
    assert_eq!(
        unsupported(&answer, "", "", "").out,
        "exit codes version 4, not 2 or 3
result schema version 6, not 5
stable NDJSON version 9, not 1
the feature workLeanResultSchema 5
pi-rukas 0.14.0, older than 2.2.0"
    );
    let out = unsupported("{}", "", "", "").out;
    assert!(out.contains("exit codes version null"), "{out}");
}

#[test]
fn an_answer_that_is_not_an_object_is_no_answer() {
    for bad in ["", "not json", "[]", "7", "null"] {
        assert_eq!(unsupported(bad, "", "", "").code, 1, "{bad}");
    }
}

#[test]
fn a_name_in_the_answer_is_a_pattern_only_of_name_characters() {
    let answer = r#"{"contracts":{"exitCodes":{"version":2},"resultSchema":{"version":5},"ndjson":{"stable":{"version":1}}},
  "inputs":[{"name":"PI_ENSEMBLE_.*","scope":"cycle"},{"name":"PI_ENSEMBLE_A|PI_ENSEMBLE_B","scope":"cycle"}]}"#;
    assert_eq!(
        unsupported(answer, "", "PI_ENSEMBLE_A", "").out,
        "the feature workLeanResultSchema 5
a pi-rukas version that cannot be read, not known to be 2.2.0 or later
the input PI_ENSEMBLE_A"
    );
}

#[test]
fn what_is_said_of_the_answer_is_plain_characters() {
    let answer = r#"{"contracts":{"exitCodes":{"version":"1\u001b[31m;x|y"}}}"#;
    let out = unsupported(answer, "", "", "").out;
    assert_eq!(
        out.lines().next().unwrap_or(""),
        "exit codes version 131mxy, not 2 or 3"
    );
}

#[test]
fn a_family_that_lists_its_members_takes_only_those() {
    let names = "PI_ENSEMBLE_MODEL_DEVELOPER PI_ENSEMBLE_PROVIDER_CODE_REVIEW_SPECIALIST PI_ENSEMBLE_MODEL_LENS_SECURITY PI_ENSEMBLE_TOKEN_BUDGET_OPS";
    assert_eq!(unsupported(&rcaps(), PIRUKAS_JSON, names, "").out, "");
    let names =
        "PI_ENSEMBLE_MODEL_REVIEWER PI_ENSEMBLE_MODEL_LENS_STYLE PI_ENSEMBLE_MODEL_DEVELOPERX";
    assert_eq!(
        unsupported(&rcaps(), PIRUKAS_JSON, names, "").out,
        "the input PI_ENSEMBLE_MODEL_REVIEWER
the input PI_ENSEMBLE_MODEL_LENS_STYLE
the input PI_ENSEMBLE_MODEL_DEVELOPERX"
    );
    // A family that lists no members, as v0.12.80's did: any name characters.
    let s = rcaps();
    let at = input_at(&s, "PI_ENSEMBLE_MODEL_<ROLE>");
    let answer = edit(&s, &format!("{at}/members"), None);
    assert_eq!(
        unsupported(&answer, PIRUKAS_JSON, "PI_ENSEMBLE_MODEL_REVIEWER", "").out,
        ""
    );
}

#[test]
fn a_member_is_only_of_name_characters() {
    let answer = r#"{"contracts":{"exitCodes":{"version":2},"resultSchema":{"version":5},"ndjson":{"stable":{"version":1}}},
  "inputs":[{"name":"PI_ENSEMBLE_MODEL_<ROLE>","scope":"cycle","members":["A|.*","OPS"]}]}"#;
    let names = "PI_ENSEMBLE_MODEL_A PI_ENSEMBLE_MODEL_X PI_ENSEMBLE_MODEL_OPS";
    assert_eq!(
        unsupported(answer, "", names, "").out,
        "the feature workLeanResultSchema 5
a pi-rukas version that cannot be read, not known to be 2.2.0 or later
the input PI_ENSEMBLE_MODEL_A
the input PI_ENSEMBLE_MODEL_X"
    );
}

#[test]
fn an_image_reads_issue_images_when_it_lists_piensembleissueimages_for_manifest_format_1() {
    let s = scaps();
    assert_eq!(reads_images(&s), "1");
    let at = input_at(&s, "PI_ENSEMBLE_ISSUE_IMAGES");
    let v2 = edit(&s, &format!("{at}/manifestVersion"), Some("2"));
    assert_eq!(reads_images(&v2), "0");
    let without = edit(&s, &at, None);
    assert_eq!(reads_images(&without), "0");
    for bad in ["", "not json", "[]"] {
        assert_eq!(reads_images(bad), "0", "{bad}");
    }
}

#[test]
fn a_feature_is_native_where_the_answer_sets_it_to_true_planturns_in_v0140_not_in_01280() {
    assert_eq!(mode(&scaps(), "planTurns").out, "native");
    assert_eq!(mode(&caps(), "planTurns").out, "off");
    assert_eq!(
        mode(r#"{"features":{"planTurns":false}}"#, "planTurns").out,
        "off"
    );
    assert_eq!(
        mode(r#"{"features":{"planTurns":"true"}}"#, "planTurns").out,
        "off"
    );
    for bad in ["", "not json", "[]", r#"{"features":[]}"#] {
        // t_run compared output and error as one.
        let o = mode(bad, "planTurns");
        assert_eq!(o.merged(), "error", "{bad}");
        assert_eq!(o.err, "", "{bad}");
        assert_eq!(o.code, 1, "{bad}");
    }
}

#[test]
fn a_feature_the_answer_lacks_is_a_polyfill_where_tehas_carries_one_and_native_wins_over_it() {
    // The polyfills are the ones beside the program's libexec/.
    let t = scratch();
    let program = beside(&t);
    let said: Vec<String> = [
        ("someFeature", r#"{"features":{}}"#),
        ("someFeature", r#"{"features":{"someFeature":true}}"#),
        ("otherFeature", "{}"),
    ]
    .iter()
    .map(|(f, a)| {
        let o = exec_at(&program, &["caps", "mode", f], Some(a));
        assert_eq!(o.err, "", "{f}");
        format!("{}{}", o.raw, o.err)
    })
    .collect();
    // One t_run of the three: their output and error as one.
    assert_eq!(
        said.concat().trim_end_matches('\n'),
        "polyfill\nnative\noff"
    );
}

#[test]
fn an_answer_that_cannot_be_read_is_error_where_tehas_carries_a_polyfill_not_polyfill() {
    let t = scratch();
    let program = beside(&t);
    for bad in ["", "not json", "[]", r#"{"features":[]}"#] {
        let o = exec_at(&program, &["caps", "mode", "someFeature"], Some(bad));
        assert_eq!(o.merged(), "error", "{bad}");
        assert_eq!(o.err, "", "{bad}");
        assert_eq!(o.code, 1, "{bad}");
    }
}

#[test]
fn a_name_that_is_no_feature_name_is_off_with_status_1_and_names_no_file() {
    let t = scratch();
    let program = beside(&t);
    fs::write(t.join("lib/polyfill-.sh"), "").unwrap();
    for bad in ["", "../x", "Plan", "a-b", "a b"] {
        let o = exec_at(&program, &["caps", "mode", bad], Some("{}"));
        assert_eq!(o.merged(), "off", "{bad}");
        assert_eq!(o.err, "", "{bad}");
        assert_eq!(o.code, 1, "{bad}");
    }
}

#[test]
fn the_features_this_command_relies_on_are_checked_and_only_those_asked_for() {
    let asked = "handoffChannel cycleDeadline restartClearsAttention";
    let s = rcaps();
    assert_eq!(unsupported(&s, PIRUKAS_JSON, "", asked).out, "");
    let mut answer = edit(&s, "/features/handoffChannel", None);
    answer = edit(&answer, "/features/cycleDeadline", Some(r#""yes""#));
    assert_eq!(
        unsupported(&answer, PIRUKAS_JSON, "", asked).out,
        "the feature handoffChannel
the feature cycleDeadline"
    );
    // Without the features map the lean ask names its own check: the answer
    // no longer sets workLeanResultSchema, which a lean turn needs.
    let none = edit(&s, "/features", None);
    assert_eq!(
        unsupported(&none, PIRUKAS_JSON, "", "").out,
        "the feature workLeanResultSchema 5"
    );
    let list = edit(&s, "/features", Some("[1]"));
    assert_eq!(
        unsupported(&list, PIRUKAS_JSON, "", "handoffChannel").out,
        "the feature workLeanResultSchema 5
the feature handoffChannel"
    );
}

#[test]
fn a_workaround_expires_at_the_release_that_fixes_it() {
    let s = scaps();
    assert_eq!(expired(&s, ""), "");
    assert_eq!(
        expired(
            &s,
            "PI_ENSEMBLE_COMMENT_RETENTION@0.12.80 TEHAS_WORK_IMAGES@0.12.81 PI_ENSEMBLE_X@0.9.100"
        ),
        "PI_ENSEMBLE_COMMENT_RETENTION works around a pi-rukas defect fixed in 0.12.80, and the image's pi-rukas is 0.14.0
TEHAS_WORK_IMAGES works around a pi-rukas defect fixed in 0.12.81, and the image's pi-rukas is 0.14.0
PI_ENSEMBLE_X works around a pi-rukas defect fixed in 0.9.100, and the image's pi-rukas is 0.14.0"
    );
    let older = edit(&s, "/version", Some(r#""0.13.1""#));
    assert_eq!(
        expired(&older, "TEHAS_WORK_IMAGES@0.12.81"),
        "TEHAS_WORK_IMAGES works around a pi-rukas defect fixed in 0.12.81, and the image's pi-rukas is 0.13.1"
    );
    for bad in [
        edit(&s, "/version", Some("null")),
        edit(&s, "/version", Some(r#""0.12.80; rm""#)),
        edit(&s, "/version", None),
    ] {
        let out = expired(&bad, "TEHAS_WORK_IMAGES@0.12.81");
        assert!(out.contains("version could not be read"), "{out}");
    }
}
