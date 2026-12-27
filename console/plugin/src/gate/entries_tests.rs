//! The laws of the gate's which-entry path: every case that reaches the
//! decision is built at the seam, and the immutable id the gate passes
//! is the code host's own answer for the repository the plugin's entries
//! name, derived at the code host by the gate itself, never taken from
//! the plugin, the manifest or the vetted list's text. No program calls
//! `which` yet: the switch's caller of it arrives with the rest of the
//! plugin line (tehas-app/tehas-factory#4479); these laws hold the path
//! that caller will run.

use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use tehas_core::plugin::vetted::{
    AcceptedRecord, Blessing, DefaultEntry, Defaults, Entry, EntrySource, HoldReason, Needs,
    Plugin, Running, VettedList, Word,
};

/// One commit, as an entry holds it.
const COMMIT: &str = "0123456789012345678901234567890123456789";

/// The repository the fixture entries name.
const REVIEW_REPO: &str = "tehas-app/tehas-plugin-review";

/// The immutable id the release's blessed list names for it.
const BLESSED_ID: &str = "987654321";

/// Another numeric id, named by no list.
const OTHER_ID: &str = "1122334455";

/// The code host's answer to its repository read, as the code host
/// writes it: the numeric id is `id`, beside fields the reader never
/// takes an id from, the `node_id` among them.
fn code_host_json(asked: &str, id: &str) -> String {
    format!("{{\"id\":{id},\"node_id\":\"R_kgDOAbCdEf\",\"name\":\"plugin\",\"full_name\":\"{asked}\"}}")
}

/// One entry of the fixture plugin, marked blessed or not.
fn entry(blessed: bool) -> Entry {
    Entry {
        repo: REVIEW_REPO.to_string(),
        version: "1.0.0".to_string(),
        commit: COMMIT.to_string(),
        dist_sha256: "0".repeat(64),
        manifest_sha256: "0".repeat(64),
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
        grants: ["view", "menu"].iter().map(|w| w.to_string()).collect(),
        // The world word as the vetted module writes its own.
        policy: concat!("tehas", ":plugin@2.0.0").to_string(),
        tests: "passed".to_string(),
        blessed,
        state: Word::Vetted,
        at: "2026-12-01T00:00:00Z".to_string(),
        by: "vet.yml".to_string(),
        refusal: None,
    }
}

/// The host's world for one plugin: its list row and its release
/// default, the same entry in both, as a first-party plugin stands to
/// the host, marked blessed or not.
fn world(blessed: bool) -> (VettedList, Defaults) {
    let e = entry(blessed);
    let list = VettedList {
        api: 1,
        about: None,
        serial: 8,
        expires: "2026-12-31T00:00:00Z".to_string(),
        plugins: vec![Plugin {
            name: "review".to_string(),
            about: None,
            repo: None,
            asks: vec![],
            model: false,
            needs: Needs {
                tehas: "2.1".to_string(),
            },
            state: Word::Vetted,
            vetted: Some(e.clone()),
        }],
    };
    let defaults = Defaults {
        api: 1,
        entries: vec![DefaultEntry {
            plugin: "review".to_string(),
            list_serial: 8,
            expires: None,
            entry: e,
        }],
    };
    (list, defaults)
}

/// The release's blessed list, naming one repository.
fn blessing() -> Blessing {
    Blessing::from_list(&format!("# the release's list\n{BLESSED_ID}\n")).expect("fixture")
}

fn grants() -> Vec<String> {
    ["view", "menu"].iter().map(|w| w.to_string()).collect()
}

/// What the host holds of the fixture plugin: list, defaults, no pins,
/// the grants the factory gave and the release's source.
fn held(list: VettedList, defaults: Defaults, blessing: Blessing) -> Held {
    Held {
        list,
        defaults,
        pins: BTreeMap::new(),
        grants_given: grants(),
        blessing,
    }
}

/// The decision at the gate path for the fixture plugin: no revocations,
/// a host that supports every world.
fn run_at_gate(held: &Held, host: &Host<'_>) -> Result<Running, HoldReason> {
    which(
        held,
        "review",
        host,
        &|_, _| false,
        &|_| true,
        &AcceptedRecord::initial(),
    )
}

/// The gate's decision is reached through the seam alone. The case's
/// blessed answer is what the source answers at the seam: the marked
/// entries bless their repository only with the code host's answer for
/// it, so the release default runs when the host's read answers an id
/// the release names. A case built by hand is not a way in at all:
/// `WhichCase`'s fields are private, its one constructor is the seam,
/// and the hand-built literal of this module's compile_fail law above
/// `which` does not compile.
#[test]
fn no_hand_built_case_reaches_the_gate_decision() {
    let (list, defaults) = world(true);
    let h = held(list, defaults, blessing());
    // The one way in: the gate asks the code host, the seam answers,
    // and the blessed path runs the release default.
    let run = run_at_gate(&h, &|asked| Some(code_host_json(asked, BLESSED_ID)))
        .expect("the default runs");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
    // The written marks decide nothing on their own: with the same
    // world and no code host answer the ordinary list entry runs.
    let run = run_at_gate(&h, &|_| None).expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    // An unmarked plugin reaches the same decision through the same
    // seam and is never blessed however the host reads the code host.
    let (plain, plain_defaults) = world(false);
    let plain_held = held(plain, plain_defaults, blessing());
    let run = run_at_gate(&plain_held, &|asked| {
        Some(code_host_json(asked, BLESSED_ID))
    })
    .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
}

/// The immutable id the gate passes is the code host's answer for the
/// repository the entries name, derived at the code host by the gate
/// itself: the gate asks its own read once, for the repository the
/// entries carry, and the id it hands the seam is the number the code
/// host answered — a number the entries' and the list's own text never
/// spells, and one no field of the answer other than `id` could give.
#[test]
fn the_gate_passes_the_id_the_code_host_answers_for_the_repository_the_entries_name() {
    let (list, defaults) = world(true);
    let asked: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let host = |name: &str| -> Option<String> {
        asked.borrow_mut().push(name.to_string());
        Some(code_host_json(name, "777777777"))
    };
    let h = held(
        list,
        defaults,
        Blessing::from_list("777777777").expect("fixture"),
    );
    let answer = answer(&h, "review", &host).expect("the answer reads");
    assert_eq!(answer.asked(), REVIEW_REPO);
    assert_eq!(
        answer.id(),
        "777777777",
        "the code host's own number, as answered"
    );
    assert_eq!(
        &*asked.borrow(),
        &[REVIEW_REPO.to_string()],
        "one read, for the repository the entries name"
    );
    // The decision on the same world runs the blessed path: the release
    // default, which no ordinary path would prefer. The release's list
    // names this id; no entry text does.
    let run = run_at_gate(&h, &host).expect("the default runs");
    assert_eq!(run.source, EntrySource::ReleaseDefault);
    assert_eq!(
        &*asked.borrow(),
        &[REVIEW_REPO.to_string(), REVIEW_REPO.to_string()],
        "each question asked the entries' repository, none another"
    );
}

/// An entry naming one repository with the id of another is not blessed:
/// the mark is taken only for the repository the answer is asked for.
/// The code host answering a number the release names for nobody, and
/// the code host answering the named number for another repository,
/// both bless nobody: the ordinary path answers both times, and no
/// claim of the plugin or of the list text moves it.
#[test]
fn an_entry_naming_one_repository_with_the_id_of_another_is_not_blessed() {
    let (list, defaults) = world(true);
    let h = held(list, defaults, blessing());
    // A number the release names for no repository: the mark is taken
    // for nobody, and the ordinary list entry runs.
    let run = run_at_gate(&h, &|asked| Some(code_host_json(asked, OTHER_ID)))
        .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    // The blessed number answered for another repository: the answer is
    // no answer for this one, and the same ordinary path runs.
    let run = run_at_gate(&h, &|_| {
        Some(code_host_json("someone-else/plugin-review", BLESSED_ID))
    })
    .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    // The node_id carrying the blessed id is no id: only the numeric
    // answer, beside the code host's own name for the asked repository,
    // reaches the seam.
    let run = run_at_gate(&h, &|asked| {
        Some(format!(
            "{{\"id\":1,\"node_id\":\"{BLESSED_ID}\",\"full_name\":\"{asked}\"}}"
        ))
    })
    .expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
}

/// The host that cannot ask the code host passes none, and the seam
/// says not blessed: with every entry marked and the release naming the
/// id, an unanswered read runs the ordinary list entry. An answer that
/// does not read is the same no-answer: a guess is never an answer, and
/// a field of the answer shaped wrong blesses nobody.
#[test]
fn a_host_that_cannot_ask_the_code_host_passes_none_and_the_seam_says_not_blessed() {
    let (list, defaults) = world(true);
    let h = held(list, defaults, blessing());
    let run = run_at_gate(&h, &|_| None).expect("the list entry runs");
    assert_eq!(run.source, EntrySource::List);
    for broken in [
        "",
        "not json",
        &format!("{{\"id\":\"{BLESSED_ID}\",\"full_name\":\"{REVIEW_REPO}\"}}"),
        &format!("{{\"id\":{BLESSED_ID}}}"),
    ] {
        let text = broken.to_string();
        let run = run_at_gate(&h, &|_| Some(text.clone()))
            .unwrap_or_else(|_| panic!("{broken:?}: the host holds an entry"));
        assert_eq!(run.source, EntrySource::List, "{broken:?} is no answer");
    }
}

/// With no entry of the plugin the host holds, there is no repository
/// to ask for: the code host is asked nothing at all, and the seam's
/// answer is the hold it always gives an absent plugin.
#[test]
fn with_no_entry_there_is_no_repository_to_ask_for() {
    let (list, defaults) = world(true);
    let asked = RefCell::new(0);
    let host = |_name: &str| -> Option<String> {
        *asked.borrow_mut() += 1;
        Some("{}".to_string())
    };
    let h = held(list, defaults, blessing());
    let out = which(
        &h,
        "other",
        &host,
        &|_, _| false,
        &|_| true,
        &AcceptedRecord::initial(),
    );
    assert_eq!(out, Err(HoldReason::NoEntry));
    assert_eq!(
        *asked.borrow(),
        0,
        "no entry names no repository to ask for"
    );
}
