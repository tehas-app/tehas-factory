//! Every way a call can end, the calls the laws ask it of, and a run of the
//! library on streams of the test's own.

use std::ffi::OsString;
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
    run_with(nowhere, Duration::from_millis(1), "", args)
}

/// The program's own face run on `args`, its first word left out.
pub fn run_at(sock: &Path, wait: Duration, stdin: &str, args: &[&str]) -> (u8, String, String) {
    run_with(sock, wait, stdin, &[&["tehas-forge"], args].concat())
}

fn run_with(sock: &Path, wait: Duration, stdin: &str, args: &[&str]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = tehas_forge::run(
        args.iter().map(OsString::from),
        &mut Io {
            stdin: &mut stdin.as_bytes(),
            stdout: &mut out,
            stderr: &mut err,
            socket: sock,
            wait,
        },
    )
    .expect("a vector takes every write");
    let text = |b| String::from_utf8(b).expect("UTF-8");
    (status, text(out), text(err))
}

/// A file of the repository.
pub fn read(path: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{path}: {e}"))
}
