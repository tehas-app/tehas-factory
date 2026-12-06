//! The glue of `tehas epics [--json]` (console/src/epics.rs): the choice
//! between the document and the text lines, the exits when gh fails, when the
//! repository setting is absent and when it is not owner/name, and the
//! samples' fit to what the writer prints. The command's read rides the
//! harness's gh stub (`epics_page`, `epics-down`).
//!
//! To write the sample again after a change to the document:
//!   TEHAS_SAMPLES_WRITE=1 cargo test --locked -p console --test epics

mod common;

use common::*;
use std::fs;
use std::sync::Once;

/// The page the sample is written from: two epics and one issue labelled
/// epic with no links of its own. The sub-issues are named by the page, the
/// counts are GitHub's, so every epic shows completed no more than it lists.
fn page(w: &World) {
    let epic = |n: u64, total: u64, completed: u64, subs: &str| {
        format!(
            r#"{{"number":{n},"title":"Issue {n}","url":"u{n}","subIssuesSummary":{{"total":{total},"completed":{completed}}},"subIssues":{{"nodes":[{subs}]}}}}"#
        )
    };
    let sub = |n: u64, state: &str| {
        format!(
            r#"{{"number":{n},"title":"Sub {n}","url":"u{n}","state":"{state}","repository":{{"nameWithOwner":"acme/widget"}}}}"#
        )
    };
    let epic_label = label_of("Mark::Epic");
    w.epics_page(&[
        epic(
            20,
            3,
            2,
            &[sub(21, "CLOSED"), sub(22, "OPEN")].join(","),
        ),
        epic(9, 1, 0, &sub(10, "OPEN")),
        format!(
            r#"{{"number":13,"title":"Issue 13","url":"u13","labels":{{"nodes":[{{"name":"{epic_label}"}}]}},"subIssuesSummary":{{"total":0,"completed":0}},"subIssues":{{"nodes":[]}}}}"#
        ),
    ]);
}

/// The object as the writer prints it, with the sample's own clock, as the
/// api samples keep theirs (tests/api.rs).
const STEADY: &str = r#".generatedAt = "2026-11-05T09:00:00Z""#;

/// Writes api/epics.sample.json from the command once per run when
/// TEHAS_SAMPLES_WRITE asks.
fn maybe_write(w: &World) {
    static WRITE: Once = Once::new();
    WRITE.call_once(|| {
        if std::env::var_os("TEHAS_SAMPLES_WRITE").is_some_and(|v| !v.is_empty()) {
            let r = w.tehas("epics", &["--json"]);
            ok(&r);
            let doc = jq(STEADY, &r.out);
            fs::write(
                root().join("api/epics.sample.json"),
                format!("{}\n", pretty(&doc)),
            )
            .unwrap();
        }
    });
}

/// The indented form the samples are committed in.
fn pretty(compact: &str) -> String {
    jq_checked(&["."], compact)
}

#[track_caller]
fn ok(r: &Run) {
    assert_eq!(r.rc, 0, "{}", r.out);
}

fn sample_text(name: &str) -> String {
    fs::read_to_string(root().join(format!("api/{name}.json"))).unwrap()
}

#[test]
fn json_mode_prints_what_the_writer_builds_and_the_sample_holds_it() {
    let w = World::new("epics-json");
    page(&w);
    maybe_write(&w);
    let r = w.tehas("epics", &["--json"]);
    ok(&r);
    assert_eq!(
        jq("[.repo, (.epics | map(.number)), .unlinked]", &r.out),
        r#"["acme/widget",[20,9],[13]]"#
    );
    assert_eq!(
        jq(
            "[(.epics[0] | [.total, .completed, .more]), (.epics[1] | [.total, .completed, .more])]",
            &r.out
        ),
        "[[3,2,1],[1,0,0]]"
    );
    // The sample is the command's own object, beside the clock and the
    // key order (the writer is serde_json, the sample a committed file).
    assert_eq!(
        jq_checked(&["-S", "del(.generatedAt)"], &sample_text("epics.sample")),
        jq_checked(&["-S", "del(.generatedAt)"], &r.out),
        "api/epics.sample.json is not what the writer prints for this page"
    );
}

#[test]
fn text_mode_gives_one_line_per_epic_and_the_unlinked_numbers() {
    let w = World::new("epics-text");
    page(&w);
    let r = w.tehas("epics", &[]);
    ok(&r);
    assert_eq!(
        r.out,
        "#20 Issue 20 (2/3, 1 elsewhere) u20\n#9 Issue 9 (0/1) u9\nunlinked: 13"
    );
}

#[test]
fn no_epics_prints_nothing_in_text_mode_and_the_empty_sample_in_json() {
    let w = World::new("epics-none");
    w.epics_page(&[]);
    let r = w.tehas("epics", &[]);
    ok(&r);
    assert_eq!(r.out, "");
    let r = w.tehas("epics", &["--json"]);
    ok(&r);
    assert_eq!(
        jq_checked(&["-S", "del(.generatedAt)"], &sample_text("epics.empty")),
        jq_checked(&["-S", "del(.generatedAt)"], &r.out),
        "api/epics.empty.json is not what the writer prints for no epics"
    );
}

#[test]
fn a_failing_gh_exits_1_and_names_the_answer() {
    let w = World::new("epics-down");
    page(&w);
    fs::write(w.t().join("epics-down"), "").unwrap();
    let r = w.tehas("epics", &["--json"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "GitHub did not answer");
}

#[test]
fn a_word_that_is_not_the_flag_gives_64_and_the_usage() {
    let w = World::new("epics-usage");
    let r = w.tehas("epics", &["--what"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas epics [--json]");
}

#[test]
fn a_direct_call_without_the_setting_names_it_and_exits_78() {
    let w = World::new("epics-norepo");
    let r = w.sh(&format!(
        "env -u TEHAS_REPO {} tehas epics",
        w.t().join("tree/libexec/console").display()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_REPO is not set");
    assert_eq!(w.gh(), "");
}

#[test]
fn a_flat_repository_name_gives_64_and_names_the_setting_s_value() {
    let w = World::new("epics-flat");
    let r = w.sh(&format!(
        "env TEHAS_REPO=flat {} tehas epics",
        w.t().join("tree/libexec/console").display()
    ));
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "flat is not owner/name");
}
