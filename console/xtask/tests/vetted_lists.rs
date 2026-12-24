//! `xtask vetted-lists`: its exit statuses and where its lines go.

use std::path::Path;
use std::process::Command;
use tehas_core::testdir::TestDir;

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("vetted-lists")
        .args(args)
        .output()
        .expect("xtask runs");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// The two files of a release with no plugin, at `serial`.
fn release(under: &Path, name: &str, serial: u64) -> String {
    let dir = under.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let list = format!(
        r#"{{"api":1,"about":null,"serial":{serial},"expires":"2030-01-01T00:00:00Z","plugins":[]}}"#
    );
    for file in ["plugins-v2.json", "plugins.json"] {
        std::fs::write(dir.join(file), &list).unwrap();
    }
    dir.to_string_lossy().into_owned()
}

#[test]
fn the_check_answers_the_signing_job_by_its_status() {
    let d = TestDir::new("xtask-vetted-lists");
    let (was, now) = (release(&d, "was", 1), release(&d, "now", 2));
    let good = "plugins-v2.json and plugins.json agree at serial 2\n";
    for args in [
        vec!["--lists", &now, "--last", &was],
        vec!["--lists", &now, "--first"],
    ] {
        assert_eq!(run(&args), (Some(0), good.to_string(), String::new()));
    }
    let (rc, out, err) = run(&["--lists", &was, "--last", &now]);
    assert_eq!((rc, out.as_str()), (Some(2), ""));
    assert_eq!(
        err,
        "vetted-lists: the serial 1 is not above 2, the last release's\n"
    );
    for args in [
        vec!["--lists", &now],
        vec!["--lists", &now, "--last"],
        vec!["--help"],
        vec![],
    ] {
        let (rc, out, err) = run(&args);
        assert_eq!((rc, out.as_str()), (Some(64), ""), "{args:?}");
        assert!(err.contains("usage: xtask vetted-lists"), "{err}");
    }
    let gone = d.join("gone").to_string_lossy().into_owned();
    let (rc, out, err) = run(&["--lists", &now, "--last", &gone]);
    assert_eq!((rc, out.as_str()), (Some(78), ""));
    assert!(err.contains("gone/plugins-v2.json"), "{err}");
}
