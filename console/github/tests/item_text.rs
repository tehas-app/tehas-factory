//! The texts of the dispatcher's `text_*` fixtures, as the adapter reads them.

use tehas_github::markers::read;
use tehas_ports::{BlueprintNo, Marker, MarkerKind};

const WORDS: &str = "Read the old export.";

#[test]
fn read_keeps_the_block_marker() {
    let text = format!("{WORDS}\n\n<!-- tehas:blocked by=3 -->");
    let got = read(&text, BlueprintNo::new(7));
    assert_eq!(got.text, WORDS);
    let read = matches!(got.markers[..], [Marker::Blocked { .. }]);
    assert!(read, "{got:?}");
}

#[test]
fn read_marks_a_later_block_unreadable() {
    let text = format!("{WORDS}\n\n<!-- tehas:blocked by=later -->");
    let got = read(&text, BlueprintNo::new(7));
    assert_eq!(got.text, WORDS);
    let kind = MarkerKind::Blocked;
    assert_eq!(got.markers, [Marker::Unreadable { kind }]);
}

#[test]
fn read_keeps_a_plain_text_as_it_is() {
    for text in ["One.\r\nTwo.\r\n", "One.\nTwo.\n", ""] {
        let got = read(text, BlueprintNo::new(7));
        assert_eq!(got.text, text);
        assert_eq!(got.markers, []);
    }
}

#[test]
fn read_reads_a_park_question_but_not_another() {
    for (kind, reads) in [("park", true), ("other", false)] {
        let marker = tehas_core::question::question_marker(kind, 7, 1);
        let got = read(&format!("{WORDS}\n\n{marker}"), BlueprintNo::new(7));
        assert_eq!(got.text, WORDS, "{kind}");
        assert_eq!(got.markers.len(), 1, "{kind}");
        let kind = MarkerKind::Question;
        let unread = got.markers == [Marker::Unreadable { kind }];
        assert_eq!(!unread, reads, "{got:?}");
    }
}

/// Each pair of texts in the dispatcher's `text_*` fixtures is one the
/// adapter reads, or its case's `note` names its record. It is here because
/// only the adapter's own tests may name the adapter, and it only reads.
#[test]
fn every_pair_is_read_by_the_adapter_or_named_by_the_case() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../dispatch/tests/fixtures");
    let mut checked = 0;
    let mut found = Vec::new();
    for f in std::fs::read_dir(dir).unwrap().flatten() {
        let name = f.file_name().into_string().unwrap();
        if !name.starts_with("text_") || name == "text_loader.json" {
            continue;
        }
        let text = std::fs::read_to_string(f.path()).unwrap();
        let suite: serde_json::Value = serde_json::from_str(&text).unwrap();
        for c in suite["cases"].as_array().unwrap() {
            let listed = c["note"]["records"].as_array().into_iter().flatten();
            let noted: Vec<&str> = listed.map(|r| r.as_str().unwrap()).collect();
            let mut met = Vec::new();
            let issues = ["snapshot", "after"].map(|k| c[k]["issues"].as_object());
            for (n, i) in issues.into_iter().flatten().flatten() {
                for r in ["edit", "work", "view"] {
                    let texts = (i[r]["rawBody"].as_str(), i[r]["body"].as_str());
                    let (Some(raw), Some(body)) = texts else {
                        continue;
                    };
                    let record = format!("{n}.{r}");
                    let no = BlueprintNo::new(n.parse().unwrap());
                    let pair = read(raw, no).text == body;
                    let in_note = noted.contains(&record.as_str());
                    if pair == in_note {
                        found.push(format!("{}: {record}", c["case"]));
                    }
                    met.push(record);
                    checked += 1;
                }
            }
            for r in noted {
                if !met.iter().any(|m| m == r) {
                    found.push(format!("{}: {r} holds no pair", c["case"]));
                }
            }
        }
    }
    assert!(checked > 0);
    assert!(found.is_empty(), "{}", found.join("\n"));
}
