//! Every way a call can end, the calls the laws ask it of, and a run of the
//! library on streams of the test's own.

use std::ffi::OsString;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tehas_adapter_api::sockets::Port;
use tehas_forge::exit::{End, Form, NoForge};
use tehas_forge::words::Call;
use tehas_forge::Io;
use tehas_forge_supervise::wire::Cause;
use tehas_ports::{At, Lost, Outcome, Passing, Pool, Refusal, Sent, Unread};

pub fn outcomes() -> Vec<Outcome> {
    let mut all = vec![Outcome::NotFound, Outcome::Forbidden, Outcome::SignedOut];
    all.extend(
        [Lost::Changed, Lost::Gone, Lost::HeadMoved, Lost::Elsewhere].map(Outcome::Conflict),
    );
    all.extend(
        [
            Refusal::Invalid,
            Refusal::Cycle,
            Refusal::NotMergeable,
            Refusal::Exists,
            Refusal::Unsupported,
            Refusal::ReadOnly,
            Refusal::Unknown,
        ]
        .map(Outcome::Refused),
    );
    let pools = [
        Pool::Calls,
        Pool::Priced,
        Pool::Search,
        Pool::Writes,
        Pool::Unknown,
    ];
    all.extend(pools.map(|pool| Outcome::Spent {
        pool,
        until: At::new(1_800_000_000),
    }));
    for why in [
        Passing::Timeout,
        Passing::Unreachable,
        Passing::Server,
        Passing::Broken,
    ] {
        all.extend([Sent::No, Sent::Maybe].map(|sent| Outcome::Unavailable { why, sent }));
    }
    all.extend(
        [
            Unread::Cut,
            Unread::Inconsistent,
            Unread::TooLarge,
            Unread::Malformed,
            Unread::Unknown,
        ]
        .map(Outcome::Unread),
    );
    all
}

/// Every outcome in both forms, with each cause and with none.
pub fn answered() -> Vec<End> {
    let causes = || std::iter::once(None).chain(Cause::ALL.map(Some));
    let mut all = Vec::new();
    for outcome in outcomes() {
        for form in [Form::Frame, Form::Typed] {
            all.extend(causes().map(|cause| End::Outcome {
                outcome: outcome.clone(),
                cause,
                form,
            }));
        }
    }
    all
}

/// Every end but the answer.
pub fn failures() -> Vec<End> {
    let mut all = answered();
    all.push(End::NoReply);
    all.push(End::NotConnected {
        socket: PathBuf::from("/run/x.sock"),
    });
    all.extend(
        [NoForge::Missing, NoForge::Silent, NoForge::NoRight].map(|why| End::NoForge {
            why,
            socket: PathBuf::from("/run/x.sock"),
        }),
    );
    all
}

pub fn call(port: Port, method: &'static str) -> Call {
    Call {
        port,
        method,
        no: Some(7),
    }
}

/// Reads and writes, the calls with words of their own among them.
pub fn calls() -> Vec<Call> {
    vec![
        call(Port::Blueprints, "blueprint"),
        call(Port::CodeHost, "change"),
        call(Port::CodeHost, "diff"),
        Call {
            no: None,
            ..call(Port::BlueprintWrites, "open-blueprint")
        },
        call(Port::BlueprintWrites, "edit"),
        call(Port::BlueprintWrites, "comment"),
        call(Port::CodeHostWrites, "merge-as"),
    ]
}

/// The library run on `args`, where no socket is: its status, standard
/// output and standard error.
pub fn run(args: &[&str]) -> (u8, String, String) {
    let nowhere = Path::new("/nowhere/forge.sock");
    run_with(nowhere, Duration::from_secs(20), "", args)
}

/// The program's own face run on `args`, its first word left out.
pub fn run_at(sock: &Path, wait: Duration, stdin: &str, args: &[&str]) -> (u8, String, String) {
    run_with(sock, wait, stdin, &[&["tehas-forge"], args].concat())
}

/// The compatible face run on `args`, its first word left out.
pub fn run_gh(sock: &Path, args: &[&str]) -> (u8, String, String) {
    run_gh_in(Path::new(""), sock, args)
}

/// The same in `folder`.
pub fn run_gh_in(folder: &Path, sock: &Path, args: &[&str]) -> (u8, String, String) {
    let mut out = Vec::new();
    let stdin = Box::new(std::io::empty());
    let args = [&["gh"], args].concat();
    let wait = Duration::from_secs(20);
    let (status, err) = run_in(folder, sock, wait, stdin, &mut out, &args);
    (status, String::from_utf8(out).expect("UTF-8"), err)
}

fn run_with(sock: &Path, wait: Duration, stdin: &str, args: &[&str]) -> (u8, String, String) {
    let mut out = Vec::new();
    let stdin = Box::new(Cursor::new(stdin.to_string()));
    let (status, err) = run_on(sock, wait, stdin, &mut out, args);
    (status, String::from_utf8(out).expect("UTF-8"), err)
}

/// The library run on `args`, the program's name first, and on these
/// streams: its status and standard error.
pub fn run_on(
    sock: &Path,
    wait: Duration,
    stdin: Box<dyn Read + Send>,
    stdout: &mut dyn Write,
    args: &[&str],
) -> (u8, String) {
    run_in(Path::new(""), sock, wait, stdin, stdout, args)
}

fn run_in(
    folder: &Path,
    sock: &Path,
    wait: Duration,
    stdin: Box<dyn Read + Send>,
    stdout: &mut dyn Write,
    args: &[&str],
) -> (u8, String) {
    let mut err = Vec::new();
    let status = tehas_forge::run(
        args.iter().map(OsString::from),
        &mut Io {
            stdin,
            stdout,
            stderr: &mut err,
            socket: sock,
            folder,
            release: Path::new("/nonexistent/version.txt"),
            wait,
        },
    );
    (status, String::from_utf8(err).expect("UTF-8"))
}

/// The release the built program names on this machine. It reads the one place
/// of the image's file, which no test makes: the work image of a cycle has it,
/// another machine has not. What is said of each text of that file is held by
/// `the_release_is_the_one_the_image_names`.
pub fn release_here() -> Option<String> {
    let file = std::fs::read_to_string(tehas_core::sandbox::FORGE_RELEASE).ok()?;
    let line = file.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// The same in the words for people.
pub fn release_said() -> String {
    release_here().unwrap_or_else(|| "release not known".into())
}

/// A file of the repository.
pub fn read(path: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{path}: {e}"))
}
