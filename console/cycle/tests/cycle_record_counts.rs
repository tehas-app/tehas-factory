//! The counts a cycle reads from the files of its container, the memory kills
//! and the refused starts, and what it says of them.

mod common;

use common::{has, lacks, twin};
use std::fs;
use std::path::Path;

fn gone(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err()
}

#[test]
fn a_count_file_that_is_a_link_is_not_read() {
    let (w, _, said) = twin("rc-linkoom", |w| {
        w.fx("elsewhere", "4\n");
        w.work(r#"ln -s "$T/fx/elsewhere" "$T_CYCLES/7.oom""#);
    });
    has(&said, "Tehas cycle stopped");
    lacks(&said, "killed for memory");
    assert_eq!(
        fs::read_to_string(w.fx.join("elsewhere")).unwrap().trim(),
        "4"
    );
    assert!(gone(&w.state().join("7.oom")));
}
