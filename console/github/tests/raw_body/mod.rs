//! Issue bodies for the tests of the raw text a read keeps.

/// `answer` with the `body` of the object at `at` set to the JSON text
/// `body`, or taken out, and nothing else changed.
pub fn with_body(answer: &str, at: &str, body: Option<&str>) -> String {
    let before: serde_json::Value = serde_json::from_str(answer).unwrap();
    let mut after = before.clone();
    let held = after.pointer_mut(at).unwrap().as_object_mut().unwrap();
    assert!(held.contains_key("body"), "{at}");
    match body {
        Some(body) => held.insert("body".into(), serde_json::from_str(body).unwrap()),
        None => held.remove("body"),
    };
    let rest = |mut v: serde_json::Value| {
        let held = v.pointer_mut(at).unwrap().as_object_mut().unwrap();
        held.remove("body");
        v
    };
    assert_eq!(rest(after.clone()), rest(before));
    after.to_string()
}

/// A body past the cut, with line ends and a marker of its own.
pub fn marked() -> String {
    let long = "word ".repeat(60);
    format!("One page.\r\n<!-- tehas:hold-cleared -->\r\n{long}\r\n")
}
