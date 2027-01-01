//! tehas-forge itself, the container's client of forge.sock, run in the
//! test's own process on the socket the supervisor of a cycle, a turn or a
//! session serves (console/tests/it/forge/mod.rs takes this module too).

use std::ffi::OsString;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Deserialize;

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
            stdin: Box::new(std::io::Cursor::new(stdin.to_string())),
            stdout: &mut out,
            stderr: &mut err,
            socket: sock,
            folder: Path::new(""),
            release: Path::new("/nonexistent/version.txt"),
            wait: tehas_forge::WAIT,
        },
    );
    let text = |b| String::from_utf8(b).expect("UTF-8");
    (status, text(out), text(err))
}

#[derive(Deserialize)]
struct Answer<T> {
    forge: String,
    ok: bool,
    data: T,
}

/// The `data` of a run that ended 0 and printed its one line, as the
/// port's own type.
#[track_caller]
pub fn data<T: DeserializeOwned>((status, out, err): (u8, String, String)) -> T {
    assert_eq!((status, err.as_str()), (0, ""), "{out}");
    let answer: Answer<T> = serde_json::from_str(&out).expect("the port's type");
    assert_eq!((answer.forge.as_str(), answer.ok), ("0.1", true));
    answer.data
}
