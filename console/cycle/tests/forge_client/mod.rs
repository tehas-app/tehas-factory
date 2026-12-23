//! tehas-forge itself, the container's client of forge.sock, run in the
//! test's own process on the socket the supervisor of a cycle, a turn or a
//! session serves (console/tests/forge/mod.rs takes this module too).

use std::ffi::OsString;
use std::path::Path;

/// A run of `tehas-forge <line>`, its last word `last` as it stands and
/// `stdin` on its standard input: its status, standard output and standard
/// error.
pub fn forge(sock: &Path, line: &str, last: &[&str], stdin: &str) -> (u8, String, String) {
    let words = std::iter::once("tehas-forge")
        .chain(line.split(' '))
        .chain(last.iter().copied());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = tehas_forge::run(
        words.map(OsString::from),
        &mut tehas_forge::Io {
            stdin: &mut stdin.as_bytes(),
            stdout: &mut out,
            stderr: &mut err,
            socket: sock,
            wait: tehas_forge::WAIT,
        },
    )
    .expect("a vector takes every write");
    let text = |b| String::from_utf8(b).expect("UTF-8");
    (status, text(out), text(err))
}

/// The `data` of a run that ended 0 and printed its one line.
#[track_caller]
pub fn data((status, out, err): (u8, String, String)) -> serde_json::Value {
    assert_eq!((status, err.as_str()), (0, ""), "{out}");
    let mut answer: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(answer["forge"], "0.1");
    assert_eq!(answer["ok"], true);
    answer["data"].take()
}
