use crate::given::*;
use crate::link::{is_link, links as text_links};
use serde_json::{json, Value};
use std::fs;
use tehas_core::testdir::TestDir;

const LINK: &str = "https://github.com/user-attachments/assets/1";

fn record() -> Value {
    json!({"links": [LINK], "at": "2026-01-01T00:00:00Z", "by": "alice", "how": "approved"})
}

fn compose(rec: &Value) -> (Value, String) {
    let record: Record = serde_json::from_value(rec.clone()).unwrap();
    let (manifest, gap) = left_out_manifest(&json!(7), &record, "why", "GIVEN", None)
        .unwrap()
        .unwrap();
    (serde_json::from_str(&manifest).unwrap(), gap)
}

fn said_of_doc(m: Value) -> Result<Option<String>, String> {
    serde_json::from_value::<Said>(m)
        .map_err(|e| e.to_string())?
        .text("cycle", "1", "B")
        .map_err(String::from)
}

#[test]
fn a_link_ends_before_a_part_that_would_leave_the_folder() {
    let cases = [
        ("https://github.com/o/r/files/1/../../raw/main/a.json", None),
        ("https://github.com/o/r/files/1/./a.json", None),
        ("https://github.com/o/r/files/1/%2e%2e/raw/a.json", None),
        ("https://github.com/o/r/files/1/.%2E/raw/a.json", None),
        ("https://github.com/o/r/files/1/..?x=1", None),
        ("https://github.com/o/../files/1/a.json", None),
        ("https://github.com/./r/files/1/a.json", None),
        (
            "https://github.com/user-attachments/files/../../o/r/raw/a.json",
            None,
        ),
        (
            "https://github.com/user-attachments/files/1/../../o/r/raw/a.json",
            Some("https://github.com/user-attachments/files/1"),
        ),
        (
            "https://github.com/o/r/files/1/a/../../../raw/a.json",
            Some("https://github.com/o/r/files/1/a"),
        ),
        (
            "https://github.com/o/r/files/1/a%2f..%2fb.json",
            Some("https://github.com/o/r/files/1/a"),
        ),
        (
            "https://github.com/o/r/files/1/a%5c..%5cb.json",
            Some("https://github.com/o/r/files/1/a"),
        ),
        ("https://user-images.githubusercontent.com/../x.png", None),
    ];
    for (text, found) in cases {
        assert!(!is_link(text), "{text}");
        let want: Vec<String> = found.into_iter().map(String::from).collect();
        assert_eq!(text_links(text), want, "{text}");
    }
    for link in [
        "https://github.com/o/r/files/1/.hidden.json",
        "https://github.com/o/r/files/1/a..b/...c.json",
        "https://github.com/o.r/r.s/files/1/a%20b.json?x=../y",
        "https://github.com/user-attachments/assets/1",
    ] {
        assert!(is_link(link), "{link}");
        assert_eq!(text_links(link), [link]);
    }
}

#[test]
fn a_list_of_more_than_a_hundred_keeps_a_hundred_and_counts_the_rest() {
    let mut rec = record();
    rec["links"] = (0..103)
        .map(|i| format!("{LINK}{i}"))
        .collect::<Vec<_>>()
        .into();
    let (manifest, gap) = compose(&rec);
    assert_eq!(manifest["leftOut"].as_array().unwrap().len(), 100);
    assert_eq!(manifest["leftOutMore"], 3);
    assert!(gap.contains("lists 103 attachments"));
    assert!(gap.ends_with("; its manifest lists the first 100 of them"));
}

#[test]
fn a_hundred_are_all_listed_and_more_is_zero() {
    let mut rec = record();
    rec["links"] = (0..100)
        .map(|i| format!("{LINK}{i}"))
        .collect::<Vec<_>>()
        .into();
    let (manifest, gap) = compose(&rec);
    assert_eq!(manifest["leftOutMore"], 0);
    assert!(!gap.contains("first"));
    assert_eq!(
        manifest["linksUnavailable"],
        "This instance gives a cycle none (GIVEN): no directory is mounted and PI_ENSEMBLE_EXTRA_IMAGE_DIRS is not set."
    );
}

#[test]
fn a_link_is_cut_at_512_and_counted_once() {
    let long = format!("{LINK}{}", "a".repeat(600));
    let mut rec = record();
    rec["links"] = json!([long, long, "https://example.test/a", 7]);
    let (manifest, gap) = compose(&rec);
    assert_eq!(manifest["leftOut"].as_array().unwrap().len(), 1);
    assert_eq!(manifest["leftOut"][0]["link"].as_str().unwrap().len(), 512);
    assert!(gap.contains("lists 1 attachment and"));
}

#[test]
fn a_record_s_comment_links_are_ignored_whatever_they_hold() {
    for held in [
        json!([{"link": LINK, "source": "comment:5", "by": "bob"}]),
        json!("x"),
    ] {
        let mut rec = record();
        rec["links"] = json!([]);
        rec["comment_links"] = held;
        let record: Record = serde_json::from_value(rec.clone()).unwrap();
        assert_eq!(
            left_out_manifest(&json!(7), &record, "r", "g", None).unwrap(),
            None
        );
    }
}

#[test]
fn a_record_of_another_shape_is_an_error_and_no_link_is_nothing() {
    let mut rec = record();
    rec["how"] = json!("rumour");
    assert!(serde_json::from_value::<Record>(rec).is_err());
    let mut rec = record();
    rec["links"] = json!([]);
    let record: Record = serde_json::from_value(rec).unwrap();
    assert_eq!(
        left_out_manifest(&json!(7), &record, "r", "g", None).unwrap(),
        None
    );
}

#[test]
fn the_readers_answer_with_the_words_the_jq_answered_with() {
    // A boolean has no length, and that is said before the lists are read.
    assert!(serde_json::from_value::<Said>(json!({"images": true}))
        .is_err_and(|e| { e.to_string() == "a boolean has no length" }));
    // Lists of the manifest, and only lists, once anything is listed.
    assert!(
        serde_json::from_value::<Said>(json!({"images": "x", "files": []}))
            .is_err_and(|e| e.to_string() == "images and files are not lists")
    );
    // Nothing listed is no manifest to say, whatever its shape.
    assert_eq!(said_of_doc(json!({"images": []})).unwrap(), None);
    // `.[]` of the left-out reads a list or an object, nothing else.
    assert!(
        serde_json::from_value::<Said>(json!({"images": [], "files": [{}], "leftOut": 7}))
            .is_err_and(|e| e.to_string() == "not a list")
    );
    // An entry that is no object is the `.[]` refusal of the jq.
    assert!(
        serde_json::from_value::<Said>(json!({"images": [7], "files": []}))
            .is_err_and(|e| { e.to_string() == "not an object" })
    );
    // A source of another shape refuses only when its line is printed.
    let m = json!({"images": [{"link": "L", "source": 7}], "files": []});
    assert!(said_of_doc(m).is_err_and(|e| e.as_str() == "a source is not text"));
    // A null entry prints as the interpolation printed it.
    assert_eq!(
        said_of_doc(json!({"images": [null], "files": []}))
            .unwrap()
            .unwrap(),
        "Tehas gave this cycle 1 image from the issue text.\n\n- null: null, sha256 null"
    );
    // The files of a manifest that fetches no files are not there at all:
    // tehas work writes images-only manifests, and `// []` read them empty.
    let entry = json!({"link": "L", "file": "f", "sha256": "s"});
    for m in [
        json!({"images": [entry.clone()]}),
        json!({"images": [entry], "files": false}),
    ] {
        assert_eq!(
            said_of_doc(m).unwrap().unwrap(),
            "Tehas gave this cycle 1 image from the issue text.\n\n- L: f, sha256 s"
        );
    }
    // The left-out entries wait for their block, as the jq read them when it
    // printed: a printed image line refuses first.
    assert!(said_of_doc(
        json!({"images": [{"link": "L", "source": 7}], "files": [], "leftOut": [7]})
    )
    .is_err_and(|e| e.as_str() == "a source is not text"));
    // A left-out entry that is no object refuses when its block prints.
    assert!(
        said_of_doc(json!({"images": [], "files": [], "leftOut": [7]}))
            .is_err_and(|e| e.as_str() == "not an object")
    );
}

#[test]
fn a_classic_start_after_lean_declined_is_a_record_of_the_shape() {
    let mut rec = record();
    rec["how"] = json!(tehas_core::driver::LEAN_FALLBACK);
    rec["links"] = json!([]);
    let record: Record = serde_json::from_value(rec).unwrap();
    assert_eq!(
        left_out_manifest(&json!(7), &record, "r", "g", None).unwrap(),
        None
    );
}

#[test]
fn an_earlier_manifest_of_the_approval_keeps_its_entries_in_its_order() {
    let dir = TestDir::new("attach-given");
    let file = dir.join("7.manifest.json");
    let rec = dir.join("record.json");
    fs::write(&rec, record().to_string()).unwrap();
    fs::write(
        &file,
        r#"{"images":[{"zeta":1,"file":"image-1.png","alpha":"\u007f"}],"files":[],"approval":{"how":"approved","by":"alice","at":"2026-01-01T00:00:00Z"}}"#,
    )
    .unwrap();
    let path = file.to_str().unwrap();
    let gap = left_out("7", path, rec.to_str().unwrap(), "0", "0").unwrap();
    assert!(gap.unwrap().starts_with("the approval record of issue 7 "));
    let written = fs::read_to_string(&file).unwrap();
    assert!(written.starts_with(
        r#"{"version":1,"issue":7,"images":[{"zeta":1,"file":"image-1.png","alpha":"\u007f"}],"approval":{"at":"#
    ));
    assert!(written
        .contains(",\"leftOutMore\":0,\"files\":[],\"linksUnavailable\":\"This instance gives"));
    assert!(!dir.join("7.manifest.json.new").exists());
}

#[test]
fn with_no_files_word_the_gap_names_the_images_alone() {
    let dir = TestDir::new("attach-given");
    let file = dir.join("7.manifest.json");
    let rec = dir.join("record.json");
    fs::write(&rec, record().to_string()).unwrap();
    let path = file.to_str().unwrap();
    let gap = left_out("7", path, rec.to_str().unwrap(), "0", "").unwrap();
    assert!(gap.unwrap().contains("(TEHAS_WORK_IMAGES=0)"));
    let written = fs::read_to_string(&file).unwrap();
    assert!(!written.contains("TEHAS_WORK_FILES"), "{written}");
    assert!(written.contains("gives a cycle none (TEHAS_WORK_IMAGES=0)"));
    assert_eq!(
        left_out("7", path, rec.to_str().unwrap(), "1", "").unwrap(),
        None
    );
}

#[test]
fn a_kept_manifest_that_is_no_json_is_a_refusal_and_stays() {
    let dir = TestDir::new("attach-given");
    let file = dir.join("7.manifest.json");
    let rec = dir.join("record.json");
    fs::write(&rec, record().to_string()).unwrap();
    fs::write(&file, "{").unwrap();
    let out = left_out("7", file.to_str().unwrap(), rec.to_str().unwrap(), "0", "1");
    assert_eq!(out.unwrap_err().0, "unreadable");
    assert_eq!(fs::read_to_string(&file).unwrap(), "{");
}

#[test]
fn a_link_a_directory_or_a_cycle_given_attachments_writes_nothing() {
    let dir = TestDir::new("attach-given");
    let rec = dir.join("record.json");
    fs::write(&rec, record().to_string()).unwrap();
    let rec = rec.to_str().unwrap();
    let file = dir.join("m.json");
    let path = file.to_str().unwrap();
    assert_eq!(left_out("7", path, rec, "1", "1").unwrap(), None);
    assert!(!file.exists());
    let inner = dir.join("d");
    fs::create_dir(&inner).unwrap();
    assert_eq!(
        left_out("7", inner.to_str().unwrap(), rec, "0", "0").unwrap(),
        None
    );
}

#[test]
fn a_manifest_that_cannot_be_written_leaves_no_new_file_and_refuses() {
    let dir = TestDir::new("attach-given");
    let rec = dir.join("record.json");
    fs::write(&rec, record().to_string()).unwrap();
    let file = dir.join("missing/m.json");
    let out = left_out("7", file.to_str().unwrap(), rec.to_str().unwrap(), "0", "0");
    assert_eq!(out.unwrap_err().0, "unwritable");
}

#[test]
fn an_earlier_manifest_that_lists_no_files_keeps_its_images() {
    // `// []` read a missing or false files of an earlier manifest empty,
    // and a null length is nought: the images alone keep the manifest, and
    // the files of the answer are what the kept manifest gave.
    let image = json!({"link": LINK, "file": "image-1.png", "sha256": "S"});
    let approval = json!({"at": "2026-01-01T00:00:00Z", "by": "alice", "how": "approved"});
    for (name, kept_files) in [
        ("no files key", None),
        ("files null", Some(Value::Null)),
        ("files false", Some(Value::Bool(false))),
    ] {
        let mut kept = json!({"images": [image.clone()], "approval": approval});
        if let Some(f) = kept_files.clone() {
            kept["files"] = f;
        }
        let dir = TestDir::new("attach-given");
        let file = dir.join("7.manifest.json");
        let rec = dir.join("record.json");
        fs::write(&rec, record().to_string()).unwrap();
        fs::write(&file, kept.to_string()).unwrap();
        let gap = left_out("7", file.to_str().unwrap(), rec.to_str().unwrap(), "0", "1");
        assert!(gap.unwrap().is_some(), "{name}");
        let written: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(written["images"], json!([image.clone()]), "{name}");
        assert_eq!(written.get("files"), kept_files.as_ref(), "{name}");
    }
}

#[test]
fn the_same_link_of_the_same_approval_must_keep_its_bytes() {
    let approval = json!({"at": "1", "by": "a", "how": "approved"});
    let m = |sum: &str, a: &Value| {
        json!({"images": [{"link": LINK, "sha256": sum}], "approval": a}).to_string()
    };
    assert_eq!(changed(&m("a", &approval), &m("a", &approval)), None);
    assert_eq!(
        changed(&m("a", &approval), &m("b", &approval)).as_deref(),
        Some(LINK)
    );
    assert_eq!(changed(&m("a", &json!(null)), &m("b", &json!(null))), None);
    assert_eq!(
        changed(&m("a", &approval), &m("b", &json!({"at": "2"}))),
        None
    );
    assert_eq!(changed("{", &m("b", &approval)), None);
}

#[test]
fn a_new_entry_the_readers_refuse_holds_the_comparison_only_where_it_stands() {
    // The comparison read the new entries in order and answered on the
    // first that changed, before it read the entries behind it: an entry
    // it would refuse cannot hide a change that stands before it, and it
    // says none only where the loop reaches it.
    let approval = json!({"at": "1", "by": "a", "how": "approved"});
    let good = |sum: &str| json!({"link": LINK, "sha256": sum});
    let kept = json!({"images": [good("a"), good("b")], "approval": approval}).to_string();
    let behind = |bad: Value| json!({"images": [good("x"), bad], "approval": approval}).to_string();
    assert_eq!(
        changed(&kept, &behind(json!(5))).as_deref(),
        Some(LINK),
        "an entry that is no object"
    );
    assert_eq!(
        changed(&kept, &behind(json!({"link": 5, "sha256": "b"}))).as_deref(),
        Some(LINK),
        "a link that is not text"
    );
    let before = |bad: Value| json!({"images": [bad, good("x")], "approval": approval}).to_string();
    assert_eq!(changed(&kept, &before(json!(5))), None);
    assert_eq!(
        changed(&kept, &before(json!({"link": 5, "sha256": "b"}))),
        None
    );
    // An earlier manifest with such an entry holds nothing to compare,
    // whole: the comparison read it first, refused it, and read no more.
    let bad_kept = json!({"images": [{"link": 5, "sha256": "a"}, good("b")],
        "approval": approval})
    .to_string();
    let new = json!({"images": [good("x"), good("y")], "approval": approval}).to_string();
    assert_eq!(changed(&bad_kept, &new), None);
}

#[test]
fn each_file_of_an_archive_must_keep_its_bytes() {
    let approval = json!({"at": "1", "by": "a", "how": "approved"});
    let m = |a: &str, b: &str| {
        json!({"files": [
            {"link": LINK, "path": "a.md", "sha256": a},
            {"link": LINK, "path": "b.md", "sha256": b},
        ], "approval": approval})
        .to_string()
    };
    assert_eq!(changed(&m("a", "b"), &m("a", "b")), None);
    // The first file swapped, the last the same.
    assert_eq!(changed(&m("a", "b"), &m("x", "b")).as_deref(), Some(LINK));
    assert_eq!(changed(&m("a", "b"), &m("a", "x")).as_deref(), Some(LINK));
}

#[test]
fn an_archive_must_keep_its_set_of_files() {
    let approval = json!({"at": "1", "by": "a", "how": "approved"});
    let m = |paths: &[&str]| {
        let files: Vec<Value> = paths
            .iter()
            .map(|p| json!({"link": LINK, "zip": LINK, "path": p, "sha256": "s"}))
            .collect();
        json!({"files": files, "approval": approval}).to_string()
    };
    assert_eq!(changed(&m(&["a.md"]), &m(&["a.md"])), None);
    // A file added to the archive, or one approved and now gone.
    assert_eq!(
        changed(&m(&["a.md"]), &m(&["a.md", "build.sh"])).as_deref(),
        Some(LINK)
    );
    assert_eq!(
        changed(&m(&["a.md", "b.md"]), &m(&["a.md"])).as_deref(),
        Some(LINK)
    );
    // An archive the retry does not give at all is left out, not changed.
    let none = json!({"files": [], "approval": approval}).to_string();
    assert_eq!(changed(&m(&["a.md"]), &none), None);
    // Another approval holds no one to the old set.
    let other = json!({"files": [{"link": LINK, "zip": LINK, "path": "x.md", "sha256": "s"}],
        "approval": {"at": "2", "by": "a", "how": "approved"}})
    .to_string();
    assert_eq!(changed(&m(&["a.md"]), &other), None);
}

#[test]
fn said_names_what_was_given_and_what_was_left_out() {
    let m = json!({"images": [{"link": "L", "file": "image-1.png", "sha256": "S", "source": "comment:3"}],
        "files": [], "leftOut": [{"link": "M", "reason": "Too big.", "source": "body"}], "leftOutMore": 2});
    assert_eq!(
        said_of_doc(m).unwrap().unwrap(),
        "Tehas gave this cycle 1 image from the issue and its comments.\n\n- L (comment 3): image-1.png, sha256 S\n\nLeft out:\n- M: Too big.\nand 2 more, in the manifest"
    );
    let none = json!({"images": [], "leftOut": []});
    assert_eq!(said_of_doc(none).unwrap(), None);
    // A field of another shape prints as the interpolation printed it.
    let odd = json!({"images": [], "files": [{"link": {"b": [1, "x"], "a": null}, "file": 7.5,
        "sha256": true, "source": "comment:9:2"}], "leftOut": [{"link": "M", "reason": ["r"]}]});
    assert_eq!(said_of_doc(odd).unwrap().unwrap(), "Tehas fetched 1 file from the issue and its comments for this cycle and lists them in its manifest. The pi-rukas in the sandbox image does not read them yet: its agents are not shown them.\n\n- {\"a\":null,\"b\":[1,\"x\"]} (comment 9:2): 7.5, sha256 true\n\nLeft out:\n- M: [\"r\"]");
}

#[test]
fn the_ordered_leaves_print_as_jq_printed_their_values() {
    for (json, printed) in [
        ("null", "null"),
        ("true", "true"),
        ("3", "3"),
        ("-2.5", "-2.5"),
        ("\"hi\"", "\"hi\""),
        ("\"a\u{7f}b\"", "\"a\\u007fb\""),
    ] {
        let leaf: Ordered = serde_json::from_str(json).unwrap();
        assert_eq!(leaf.to_string(), printed, "{json}");
    }
}

#[test]
fn shown_gives_a_string_unquoted_and_the_rest_as_json() {
    let doc: Ordered =
        serde_json::from_str(r#"{"s":"hi","n":3,"b":true,"u":null,"t":[1,{"k":2}]}"#).unwrap();
    assert_eq!(doc.shown("s"), "hi");
    assert_eq!(doc.shown("n"), "3");
    assert_eq!(doc.shown("b"), "true");
    assert_eq!(doc.shown("u"), "null");
    assert_eq!(doc.shown("t"), "[1,{\"k\":2}]");
    assert_eq!(doc.shown("absent"), "null");
}

#[test]
fn an_entry_reads_each_field_as_the_interpolation_did() {
    let one = |e: Value| said_of_doc(json!({"images": [e], "files": []})).map(|s| s.unwrap());
    let nulls = "Tehas gave this cycle 1 image from the issue text.\n\n- null: null, sha256 null";
    // A field that is not there, or null, prints as null.
    assert_eq!(one(json!({})).unwrap(), nulls);
    assert_eq!(
        one(json!({"link": null, "file": null, "sha256": null, "source": null})).unwrap(),
        nulls
    );
    // Keys it does not print are passed over, and false or "body" is the body.
    for source in [json!(false), json!("body")] {
        assert_eq!(
            one(json!({"zeta": 1, "link": "L", "file": "f", "sha256": "s", "source": source}))
                .unwrap(),
            "Tehas gave this cycle 1 image from the issue text.\n\n- L: f, sha256 s"
        );
    }
    // Only an object or null is an entry: a list, text or a boolean is the
    // refusal of `.key`, in the images, in the files and in the left-out.
    for e in [json!(["L", "f", "s"]), json!([]), json!("L"), json!(true)] {
        assert_eq!(one(e.clone()).unwrap_err(), "not an object");
        assert_eq!(
            said_of_doc(json!({"images": [], "files": [e.clone()]})).unwrap_err(),
            "not an object"
        );
        assert_eq!(
            said_of_doc(json!({"images": [], "files": [], "leftOut": [e]})).unwrap_err(),
            "not an object"
        );
    }
    // A left-out entry reads its link, its source and its reason the same way.
    assert_eq!(
        said_of_doc(json!({"images": [], "files": [], "leftOut": [null]}))
            .unwrap()
            .unwrap(),
        "Left out:\n- null: null"
    );
    assert_eq!(
        said_of_doc(
            json!({"images": [], "files": [], "leftOut": {"a": {"zeta": 1,
            "link": "M", "reason": "r", "source": "comment:4"}, "b": {"source": false}}})
        )
        .unwrap()
        .unwrap(),
        "Left out:\n- M (comment 4): r\n- null: null"
    );
}
