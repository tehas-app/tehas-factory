//! The accepted record's laws, beside the reader that keeps its stored text.

use super::*;

#[test]
fn a_record_refusal_escapes_the_json_libraries_message() {
    let record = AcceptedRecord::initial();
    let text = record.to_json().expect("the record writes");
    assert_eq!(
        AcceptedRecord::from_json(&text).expect("the written record reads"),
        record
    );

    let mut stored: serde_json::Value =
        serde_json::from_str(&text).expect("the written record is JSON");
    stored
        .as_object_mut()
        .expect("the record is an object")
        .insert(
            "surprise\u{1b}\u{202e}".to_string(),
            serde_json::json!(true),
        );
    let refusal = AcceptedRecord::from_json(&stored.to_string())
        .expect_err("an unknown key makes the record corrupt");

    assert!(
        refusal.starts_with("the record is corrupt: "),
        "{refusal:?}"
    );
    assert!(!refusal.contains('\u{1b}'), "{refusal:?}");
    assert!(!refusal.contains('\u{202e}'), "{refusal:?}");
    assert!(super::super::unruly(&refusal).is_none(), "{refusal:?}");
}
