//! The proof that a componentize-js component answers the world through
//! the door (plugin spec 2.0.0, part 1, the JavaScript line at the
//! component edge): the bytes are a real `componentize-js` build, the
//! imports are the ones that build carries, and the door's answer is the
//! driver's own.
//!
//! The probes are builds of a release's toolchain, 12 MB that no checkout
//! holds. The law runs where `TEHAS_JS_PROBE` names the file, and says
//! that it was skipped where it is unset — said loudly, and where
//! `TEHAS_JS_PROBE_REQUIRED` is set the run stops instead: a green suite
//! whose proof never ran is an oracle that answered nothing, and a host
//! that must run it says so. The law asks twice and prints the two
//! timings: the first is the compile, the second the deserialization
//! from the operator's own cache.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::json;
use tehas_core::plugin::door::{self, Answer, Ask, Code};
use tehas_operator::service::{cred_of, Peer, Service};
use tehas_operator::Operator;

/// One door for every law, since the probes' compile is long.
fn door() -> Option<&'static (Service, PathBuf)> {
    static DOOR: OnceLock<Option<(Service, PathBuf)>> = OnceLock::new();
    DOOR.get_or_init(|| {
        let Some(probe) = std::env::var_os("TEHAS_JS_PROBE") else {
            if std::env::var_os("TEHAS_JS_PROBE_REQUIRED").is_some_and(|v| v != "0") {
                panic!(
                    "TEHAS_JS_PROBE names no probe while TEHAS_JS_PROBE_REQUIRED demands one: \
                     the componentize-js proof would answer nothing and be read as green"
                );
            }
            eprintln!(
                "SKIPPED: TEHAS_JS_PROBE names no probe: the componentize-js proof of part 1 \
                 ran NOT, this suite says nothing of the JavaScript line at the component edge"
            );
            return None;
        };
        // Kept until the tests end: a static is never dropped.
        let op = tempfile::tempdir().expect("the operator's place").keep();
        fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("0700");
        let (_ours, theirs) = UnixStream::pair().expect("a connection");
        let me = cred_of(&theirs).expect("the kernel reads its peer");
        let service = Service::new(
            Operator::new(8).expect("an operator"),
            Peer::new(me.uid, "law".into(), "lawgrp".into(), me.gid),
            String::new(),
            op.clone(),
        );
        // The probe's bytes stand where the env names them; the law
        // reads them itself, the door is ready either way.
        let _ = probe;
        Some((service, op))
    })
    .as_ref()
}

fn probe_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let probe = std::env::var_os("TEHAS_JS_PROBE").expect("the law asked without a probe");
        fs::read(&probe).unwrap_or_else(|e| panic!("{} does not read: {e}", probe.display()))
    })
}

/// The door's answer to one run of `bytes` under `plugin`, its timing,
/// and the record of the entry the door stored for them, if any: the
/// next ask of the same bytes must carry it, or the entry is dropped
/// and compiled again (H5).
fn ask(
    service: &Service,
    plugin: &str,
    bytes: &[u8],
    record: Option<door::CacheEntry>,
) -> (Answer, Duration, Option<door::CacheEntry>) {
    let mut ask = Ask::new(
        plugin.to_string(),
        Vec::new(),
        30_000,
        json!({"trigger": "proof"}).to_string(),
        Code::Component(bytes.to_vec()),
    );
    ask.cache = record.into_iter().collect();
    let (mut ours, mut theirs) = UnixStream::pair().expect("the ask's connection");
    let (gift, _calls) = UnixStream::pair().expect("the run's channel");
    let at = Instant::now();
    let answer = std::thread::scope(|scope| {
        scope.spawn(|| service.handle(&mut theirs));
        // The bound carries the cold compile of the probe, which on a
        // loaded dev build of this size runs past ten minutes; the
        // proof asks twice and the second ask is the cache's own.
        match door::ask_receipt_at(
            &mut ours,
            &ask,
            &gift,
            Duration::from_secs(900),
            door::COMPONENT_MAX,
        ) {
            Ok(receipt) => match receipt.entry {
                Some(entry) => Answer::Stored {
                    returned: receipt.bytes,
                    entry,
                },
                None => Answer::Returned(receipt.bytes),
            },
            Err(stopped) => Answer::of(&stopped),
        }
    });
    let stored = match &answer {
        Answer::Stored { entry, .. } => Some(entry.clone()),
        _ => None,
    };
    (answer, at.elapsed(), stored)
}

#[test]
fn the_componentize_js_probe_answers_through_the_door() {
    let Some((service, _)) = door() else {
        return;
    };
    let bytes = probe_bytes();
    let name = std::env::var_os("TEHAS_JS_PROBE")
        .map(PathBuf::from)
        .map(|p| {
            p.file_name()
                .expect("the probe has a name")
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_default();
    let before = service.compiles();
    let (first, t_first, record) = ask(service, "js-proof", bytes, None);
    let (second, t_second, _) = ask(service, "js-proof", bytes, record.clone());
    let after = service.compiles();
    assert!(
        record.is_some(),
        "the storing ask reported no entry to carry"
    );
    eprintln!(
        "PROOF {name}: first ask {t_first:?} answer {first:?}\n\
         PROOF {name}: second ask {t_second:?} answer {second:?}, compiles {before}->{after}"
    );
    // The first ask stores: its answer is `Stored`, the driver's bytes
    // and the record of the entry it kept. The second ask carries that
    // record and answers `Returned` from the deserialized entry.
    match &first {
        Answer::Returned(value)
        | Answer::Stored {
            returned: value, ..
        } => {
            let text = String::from_utf8_lossy(value);
            assert!(
                serde_json::from_str::<serde_json::Value>(&text).is_ok(),
                "the driver's answer is not JSON: {text}"
            );
        }
        Answer::Failed(words) => panic!("the componentize-js probe failed: {words}"),
        other => panic!("the probe did not answer: {other:?}"),
    }
    assert!(
        matches!(second, Answer::Returned(_)),
        "the second ask answers too"
    );
    // The cache holds the compile: one compile for the two asks, the
    // second deserialized.
    assert_eq!(after - before, 1, "only the first ask compiled");
}
