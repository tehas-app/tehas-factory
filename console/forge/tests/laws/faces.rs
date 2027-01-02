//! The two faces, on the built program and in process.

use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};

use tehas_core::testdir::TestDir;

use crate::common::{read, release_here, release_said, run, run_at};

const PROGRAM: &str = env!("CARGO_BIN_EXE_tehas-forge");
const OLD: &str = "gh version 2.107.0 (tehas-forge 0.1)\n";

/// What the built program says of itself on this machine.
fn own() -> String {
    format!("tehas-forge {}\n", release_said())
}

fn ask(command: &mut Command, args: &[&str]) -> Output {
    command
        .args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .expect("the program runs")
}

fn built(args: &[&str]) -> Output {
    ask(&mut Command::new(PROGRAM), args)
}

fn text(b: &[u8]) -> &str {
    std::str::from_utf8(b).expect("UTF-8")
}

#[test]
fn the_face_is_the_file_name_the_program_is_run_as() {
    let d = TestDir::new("forge-face");
    let own = own();
    let own = own.as_str();
    for (name, says) in [
        ("gh", OLD),
        ("tehas-forge", own),
        ("tehas-forge-x", own),
        ("ghx", own),
        ("GH", own),
    ] {
        let link = d.join(name);
        symlink(PROGRAM, &link).unwrap();
        let out = ask(&mut Command::new(&link), &["--version"]);
        assert_eq!(text(&out.stdout), says, "{name}");
        assert_eq!(out.status.code(), Some(0), "{name}");
    }
    for (name, says) in [("gh", OLD), ("/usr/bin/gh", OLD), ("", own), ("gh/x", own)] {
        let out = ask(Command::new(PROGRAM).arg0(name), &["--version"]);
        assert_eq!(text(&out.stdout), says, "argv[0] {name:?}");
    }
    // No name at all is a line of the program's own face with no command.
    assert_eq!(run(&[]).0, 2);
}

#[test]
fn help_is_the_same_three_ways() {
    let help = built(&["--help"]);
    assert!(text(&help.stdout).starts_with("usage: tehas-forge"));
    for word in ["--help", "-h", "help"] {
        let out = built(&[word]);
        assert_eq!(out.status.code(), Some(0), "{word}");
        assert_eq!(out.stdout, help.stdout, "{word}");
        assert!(out.stderr.is_empty(), "{word}");
    }
    for (code, _) in tehas_forge::exit::NATIVE {
        assert!(text(&help.stdout).contains(&format!("\n  {code:>3}  ")));
    }
}

#[test]
fn version_is_one_line_under_its_one_name() {
    let out = built(&["--version"]);
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), &*own()));
    for word in ["-v", "-V", "version"] {
        let out = built(&[word]);
        assert_eq!(out.status.code(), Some(2), "{word}");
        assert!(out.stdout.is_empty(), "{word}");
    }
}

/// The release is the one line of the file an image has beside the program, in
/// both places that say it, and no word of the crate's own.
#[test]
fn the_release_is_the_one_the_image_names() {
    let d = TestDir::new("forge-release");
    let file = d.join("version.txt");
    let says = |args: &[&str]| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = tehas_forge::run(
            args.iter().map(std::ffi::OsString::from),
            &mut tehas_forge::Io {
                stdin: Box::new(std::io::empty()),
                stdout: &mut out,
                stderr: &mut err,
                socket: std::path::Path::new("/nonexistent/forge.sock"),
                folder: std::path::Path::new(""),
                release: &file,
                wait: tehas_forge::WAIT,
            },
        );
        assert_eq!((status, text(&err)), (0, ""), "{args:?}");
        text(&out).to_string()
    };
    for (held, named) in [
        ("v2.3.0-beta.1\n", Some("v2.3.0-beta.1")),
        ("v2.3.0 (cb6912a)\n", Some("v2.3.0 (cb6912a)")),
        ("v2.3.0\nmore\n", Some("v2.3.0")),
        ("", None),
        ("\n", None),
        ("v2\u{1b}[31m\n", None),
    ] {
        std::fs::write(&file, held).unwrap();
        let line = format!("tehas-forge {}\n", named.unwrap_or("release not known"));
        assert_eq!(says(&["tehas-forge", "--version"]), line, "{held:?}");
        assert!(says(&["tehas-forge", "site", "version"]).starts_with(&line));
        let json = says(&["tehas-forge", "site", "version", "--json"]);
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(json["data"]["tehas-forge"], serde_json::json!(named));
        // Programs read the compatible face's line: no release is in it.
        assert_eq!(says(&["gh", "--version"]), OLD);
    }
}

#[test]
fn wrong_usage_ends_2_and_says_what_first() {
    for (args, what) in [
        (&[][..], "no command"),
        (&["blueprint"], "unknown command 'blueprint'"),
        (
            &["blueprint", "close", "7"],
            "unknown command 'blueprint close'",
        ),
        (
            &["a\u{1b}[31m", "b\nc"],
            "unknown command 'a\\u{1b}[31m b\\nc'",
        ),
        (&["--help", "x"], "unknown command '--help x'"),
        (
            &["site", "version", "--jso"],
            "site version: unknown argument '--jso'",
        ),
        (
            &["site", "version", "json"],
            "site version: unknown argument 'json'",
        ),
        (
            &["blueprint", "edit", "7"],
            "blueprint edit: no --body-file",
        ),
    ] {
        let out = built(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let err = text(&out.stderr);
        let mut lines = err.lines();
        assert_eq!(lines.next(), Some(&*format!("tehas-forge: {what}")));
        assert!(lines.next().unwrap().starts_with("usage: tehas-forge "));
        assert_eq!(lines.next(), None);
    }
}

/// A word that is no text is refused and not mended: the mended one would
/// name another file or post another title.
#[test]
fn a_word_that_is_no_text_ends_2() {
    use std::os::unix::ffi::OsStrExt;
    let out = Command::new(PROGRAM)
        .args(["blueprint", "search"])
        .arg(std::ffi::OsStr::from_bytes(b"a\xff"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("tehas-forge: an argument is not UTF-8 text\n"));
}

/// The built program asks the container's own socket. Where this test runs
/// there is none, or there is one and nothing is asked of it.
#[test]
fn the_built_program_names_the_containers_socket() {
    if std::path::Path::new("/run/tehas/forge/forge.sock").exists() {
        return;
    }
    let out = built(&["blueprint", "view", "7"]);
    assert_eq!(out.status.code(), Some(11));
    assert_eq!(
        text(&out.stderr),
        "tehas-forge: blueprint view: no-forge missing: no socket at /run/tehas/forge/forge.sock\n"
    );
}

#[test]
fn site_version_says_the_three_versions() {
    let adapter = tehas_adapter_api::VERSION;
    let world = read("api/adapter/adapter.wit");
    assert!(world.contains(&format!(":adapter@{adapter};\n")));
    let out = built(&["site", "version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stdout),
        format!("{}forge 0.1\nadapter {adapter}\n", own())
    );
    let out = built(&["site", "version", "--json"]);
    let answer: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        answer,
        serde_json::json!({"forge": "0.1", "ok": true, "data": {
            "tehas-forge": release_here(), "forge": "0.1", "adapter": adapter}})
    );
    let (status, out, _) = run(&["tehas-forge", "site", "version", "--help"]);
    assert_eq!(status, 0);
    assert!(out.starts_with("usage: tehas-forge site version [--json]\n"));
}

/// The rows are the subset's, in both directions, and a row of a later phase
/// is not served.
#[test]
fn the_compatible_face_knows_the_rows_of_the_subset() {
    let subset = read("api/forge/subset.toml");
    let of = |name: &str| -> Vec<String> {
        let begin = format!("{name} = ");
        let values = subset.lines().filter_map(|l| l.strip_prefix(&begin));
        values.map(|v| v.trim_matches('"').to_string()).collect()
    };
    let (mut listed, phases) = (of("id"), of("phase"));
    assert!(listed.len() > 20 && listed.len() == phases.len());
    for row in tehas_forge::gh::rows().filter(|row| row.served()) {
        let at = listed.iter().position(|id| id == row.id).unwrap();
        assert_eq!(phases[at], "1", "{}", row.id);
    }
    let mut rows: Vec<&str> = tehas_forge::gh::rows().map(|row| row.id).collect();
    listed.sort();
    rows.sort();
    assert_eq!(rows, listed);
}

#[test]
fn the_compatible_face_says_what_it_serves() {
    let (status, out, _) = run(&["tehas-forge", "help", "gh"]);
    assert_eq!(status, 0);
    assert!(out.starts_with("usage: gh <line>\n"));
    for row in tehas_forge::gh::rows().filter(|row| row.served()) {
        let words = row.id.split('-').next().unwrap();
        assert!(out.contains(words), "{}", row.id);
    }
}

/// A word that is no text is not mended here either.
#[test]
fn a_word_that_is_no_text_is_no_line_of_the_compatible_face() {
    use std::os::unix::ffi::OsStrExt;
    let args = ["issue", "list", "--limit", "1", "--json", "url", "--search"];
    let out = Command::new(PROGRAM)
        .arg0("gh")
        .args(args)
        .arg(std::ffi::OsStr::from_bytes(b"a\xff"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(64));
    assert!(out.stdout.is_empty());
}

#[test]
fn a_closed_standard_output_ends_141_and_says_nothing() {
    for args in [&["--help"][..], &["site", "version"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = Command::new(PROGRAM)
            .args(args)
            .stdout(writer)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(141), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
    }
    let full = std::fs::File::options()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let out = Command::new(PROGRAM)
        .arg("--version")
        .stdout(full)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).starts_with("tehas-forge: cannot write standard output"));
}

/// A descriptor 1 that is closed at the start is not a closed pipe: the
/// program's start puts /dev/null in its place, so all is printed to nobody.
/// One that is open and not for writing is taken the same way.
#[test]
fn a_standard_output_that_is_none_ends_0_with_nothing_printed() {
    for to in [">&-", "1</dev/null"] {
        let out = Command::new("sh")
            .args(["-c", &format!("exec \"$0\" --version {to}"), PROGRAM])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{to}");
        assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    }
}

/// The built program reads the body it is given, from its own standard input
/// and from a file: one that cannot be sent is refused by what is in it, and
/// one that can be goes on to the socket.
#[test]
fn the_built_program_reads_its_body() {
    let d = TestDir::new("forge-built-body");
    let bytes = d.join("bytes");
    std::fs::write(&bytes, [0xff, 0xfe]).unwrap();
    let good = d.join("good");
    std::fs::write(&good, "A body.").unwrap();
    let run = |stdin: &std::path::Path, file: &str| {
        let out = Command::new(PROGRAM)
            .args(["change", "comment", "8", "--body-file", file])
            .stdin(std::fs::File::open(stdin).unwrap())
            .output()
            .unwrap();
        assert!(out.stdout.is_empty());
        (out.status.code(), text(&out.stderr).to_string())
    };
    let zero = std::path::Path::new("/dev/zero");
    let null = std::path::Path::new("/dev/null");
    let path = bytes.to_str().unwrap();
    for (stdin, file, what) in [
        (
            &*bytes,
            "-",
            "the body file '-' is not UTF-8 text".to_string(),
        ),
        (zero, "-", "the input is too large: ".to_string()),
        (
            null,
            path,
            format!("the body file '{path}' is not UTF-8 text"),
        ),
        (null, "/dev/zero", "the input is too large: ".to_string()),
    ] {
        let (status, err) = run(stdin, file);
        assert_eq!(status, Some(2), "{file}: {err}");
        let first = format!("tehas-forge: change comment: {what}");
        assert!(err.starts_with(&first), "{err}");
    }
    // One that can be sent goes on to the socket. The built program asks the
    // machine's, which a cycle's container has: here it is one that is not there.
    let sock = d.join("forge.sock");
    for (stdin, file) in [("A body.", "-"), ("", good.to_str().unwrap())] {
        let words = ["change", "comment", "8", "--body-file", file];
        let wait = std::time::Duration::from_secs(20);
        let (status, _, err) = run_at(&sock, wait, stdin, &words);
        assert_eq!(status, 11, "{file}: {err}");
        assert!(err.contains("no socket at"), "{file}: {err}");
    }
}

/// The help says how a value that begins with a dash is given.
#[test]
fn the_help_says_how_a_value_with_a_dash_is_given() {
    assert!(tehas_forge::native::help().contains("--title=--x"));
}

#[test]
fn nothing_printed_has_an_escape_byte() {
    for args in [
        &["--help"][..],
        &["help", "gh"],
        &["site", "version"],
        &["\u{1b}"],
    ] {
        let out = built(args);
        assert!(!out.stdout.contains(&0x1b), "{args:?}");
        assert!(!out.stderr.contains(&0x1b), "{args:?}");
    }
}
