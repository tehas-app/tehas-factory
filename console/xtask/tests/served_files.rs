//! The files of `live/` that anyone is served, and that each passes through
//! `tehas_core::served`, which lets no home of the account out.

use std::fs;
use std::path::Path;

/// Each served file, and the source that writes it.
const WRITERS: [(&str, &str); 8] = [
    ("status.json", "console/src/queue.rs"),
    ("running.json", "console/store/src/live.rs"),
    ("endings.json", "console/store/src/live.rs"),
    ("epics.json", "console/src/epics.rs"),
    ("health.json", "console/store/src/live.rs"),
    ("previews.json", "console/src/preview/list.rs"),
    ("plugins.json", "console/ops/src/plugin/update.rs"),
    // Served only where the instance asks for it.
    ("console-*.txt", "console/src/render.rs"),
];

#[test]
fn each_file_that_anyone_is_served_goes_through_the_guard() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    let rules = read("host/edge/docs.Caddyfile");
    let list = rules.lines().map(str::trim);
    let mut lists = list.filter_map(|line| line.strip_prefix("@unnamed not path "));
    let served: Vec<&str> = lists.next().unwrap().split(' ').collect();
    assert_eq!(lists.next(), None, "one list says what is served");
    let known: Vec<String> = WRITERS.iter().map(|(name, _)| format!("/{name}")).collect();
    assert_eq!(served, known, "a served file wants its writer here");
    for (name, writer) in WRITERS {
        let code = tehas_core::testing::product_code(&read(writer));
        let guarded = code.contains("Folders::of_this_run(") || code.contains("Folders::of_file(");
        assert!(
            guarded && (code.contains(".hidden(") || code.contains(".in_shape(")),
            "{name}: {writer}"
        );
    }
}
