// The nine text fixture suites of the dispatcher are what the generator
// renders from its spec, byte for byte: nobody edits them by hand. The
// test runs the task into a directory of its own and compares every
// byte with the committed file.

use std::path::{Path, PathBuf};

const SUITES: [&str; 9] = [
    "text_loader",
    "text_start",
    "text_approved",
    "text_rules",
    "text_park",
    "text_plan",
    "text_first",
    "text_kept",
    "text_waits",
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("dispatch/tests/fixtures")
}

#[test]
fn the_committed_text_fixtures_are_the_rendered_spec() {
    let out = std::env::temp_dir().join(format!("xtask-gen-text-fixtures-{}", std::process::id()));
    std::fs::create_dir_all(&out).expect("the run directory");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["gen-text-fixtures", "--out"])
        .arg(&out)
        .status()
        .expect("the generator runs");
    assert!(status.success(), "the generator failed to render");
    let dir = fixtures();
    for stem in SUITES {
        let name = format!("{stem}.json");
        let want =
            std::fs::read(dir.join(&name)).unwrap_or_else(|e| panic!("the committed {name}: {e}"));
        let got =
            std::fs::read(out.join(&name)).unwrap_or_else(|e| panic!("the rendered {name}: {e}"));
        if want != got {
            let (w, g) = (
                String::from_utf8_lossy(&want),
                String::from_utf8_lossy(&got),
            );
            let line = w
                .lines()
                .zip(g.lines())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| w.lines().count().min(g.lines().count()));
            panic!(
                "{name} is not the rendered spec: the first difference is at line {}.\n  committed: {}\n  rendered:  {}",
                line + 1,
                w.lines().nth(line).unwrap_or(""),
                g.lines().nth(line).unwrap_or(""),
            );
        }
        assert_eq!(want, got, "{name}");
    }
    std::fs::remove_dir_all(&out).ok();
}
