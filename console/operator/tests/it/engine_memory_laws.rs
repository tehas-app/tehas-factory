//! The operator's own stepped clock, held to the memory laws (operator
//! spec, part 1: the engine's collector paces itself by
//! `wasi:clocks/monotonic-clock`, so the operator answers that port with
//! a counter, `STEP` in `src/engine.rs`). `tools/engine/laws.mjs` holds
//! its harness's own copy of that clock to the step and the cap (L25's
//! `MEMORY_CAP`, L43 and L44); nothing here proved the operator's wiring
//! holds the same peak, so a wasmtime or engine upgrade, or a change of
//! the clock's wiring, could pass unseen.
//!
//! This law loads five sources through the operator's own wiring: the
//! door's service, the pinned engine opened as `engine_laws.rs` opens it,
//! and the run's own memory limiter counting the engine's linear memory.
//! The sources are the shapes of the five L34 sources of
//! `tools/engine/laws.mjs`, the sources whose loads peak highest there
//! (93.1, 95.1, 55.1 and 59.1 MiB on the node harness), run as the ONLY
//! export, `run`. They are the shapes and not the same bytes: the L34
//! export list cannot pass the door, because the joiner
//! (`console/core/src/plugin/dist/link.rs`) rewrites each exported name
//! as a property of the exports object, some 95 code units a name, so a
//! source exporting 4095 names goes past the engine's cap of 1,048,576
//! code units before it loads. The counts below fill the engine's caps
//! instead, as round 28 measured them against the engine's own refusals.
//! The peaks of the two array-keys sources sit some 25 MiB under the
//! harness's: what the export list holds and the caps cannot win back.
//!
//! The law, per source: the load ends well; the peak at the production
//! step of 10 ms and the peak at the fine step of 100 us are each under
//! the cap and under its seven-eighths (the limiter itself stops growth
//! past the cap, so only room under it can fail for a drifting
//! collector); the peak at 100 us is not above the peak at 10 ms (the
//! margin law L44 asks equal peaks; measured through the door, two
//! sources peak 2 MiB LOWER at the fine step, so equality is not
//! asserted). The peak at a step of 1 ms is measured, not asserted:
//! nobody has measured it before.
//!
//! The teeth stand in the law, not only in its proofs: at a step of
//! 50 us every source's peak rises above its 10 ms peak (measured:
//! 94.184, 64.184, 67.184, 102.184 and 80.184 MiB), so a wiring that
//! ignored the step could not pass with equal peaks. The traps the
//! round before saw stood at 50 ns, not 50 us. The step is lowered
//! through `Service::set_steady_step`, a hook of the `testing` feature;
//! production keeps its constant.
//!
//! The engine's bytes are a release's, as in `engine_laws.rs`: the law
//! runs where `TEHAS_ENGINE` names the file, and says that it was
//! skipped where it is unset, said loudly, and where
//! `TEHAS_ENGINE_REQUIRED` is set the run stops instead.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::json;
use tehas_core::plugin::door::{self, Answer, Ask, Code};
use tehas_operator::service::{cred_of, Peer, Service};
use tehas_operator::{Operator, MEMORY};

/// The step of the steady clock as the operator answers it, and as the
/// node harness answers its law face (`STEP` in `src/engine.rs`,
/// `CLOCK_STEP_NS` in `tools/engine/laws.mjs`).
const STEP_NS: u64 = 10_000_000;
/// The fine step of the law: a hundredth of the step, as the harness's
/// margin law (L44) asks.
const FINE_NS: u64 = 100_000;
/// The step whose peak is only measured: no law holds the 1 ms step.
const MEASURE_NS: u64 = 1_000_000;
/// The step that gives the law its teeth: past the knee every source's
/// peak rises, so a wiring that ignored the step could not pass with
/// equal peaks. Measured at this step: 94.184, 64.184, 67.184, 102.184
/// and 80.184 MiB.
const TEETH_NS: u64 = 50_000;
/// The cap of a run, as the node harness names it (L25: `MEMORY_CAP`).
const MEMORY_CAP: usize = 128 * 1024 * 1024;
/// Seven eighths of the cap. The run's own limiter stops any growth past
/// the cap, so a plain under-cap assert can never fire for a live load;
/// the law fails when a peak creeps into the last eighth, before the
/// limiter itself kills the run.
const HEADROOM: usize = 112 * 1024 * 1024;

const ENTRY: &str = "dist/driver/main.js";

/// The caps the engine reads on a source, on the joined bytes (the cap
/// block of L25 in `tools/engine/laws.mjs`, which the parse of
/// `build.mjs` holds). The tokens cap binds the zeros of blocked-var
/// alone; the codes-units cap binds the keys, and each source's comment
/// names what binds the rest.
const NAMES: usize = 8_192;
const IDENTIFIERS: usize = 18_432;
const STATEMENTS: usize = 8_192;
/// What the joiner reads of its own around the module, as round 28
/// measured against the engine's refusals.
const JOIN_IDENTIFIERS: usize = 56;
const JOIN_NAMES: usize = 12;
const JOIN_STATEMENTS: usize = 28;

/// The names the let declares: the cap minus what the joiner declares
/// and the two of `f` and `run`.
const DECL_NAMES: usize = NAMES - JOIN_NAMES - 2;
/// The uses in the array: the identifier-token cap minus what the
/// joiner reads, the let and the three of `f`, `run` and the export.
const ARRAY_USES: usize = IDENTIFIERS - JOIN_IDENTIFIERS - DECL_NAMES - 3;
/// The statements of one use each: the statement cap minus the
/// joiner's and the eight the shape holds.
const USE_STATEMENTS: usize = STATEMENTS - JOIN_STATEMENTS - 8;
/// The statements of `true`: the cap minus the joiner's and the eleven
/// the shape holds (the let, the array, the object and their empty
/// statements, the two functions and the export).
const TRUE_STATEMENTS: usize = STATEMENTS - JOIN_STATEMENTS - 11;
/// The statements of a name pair each: identifier-tight, as the array
/// is, and one short of even.
const PAIR_STATEMENTS: usize = ARRAY_USES / 2;
/// The keys of 50 characters: what the cap of 1,048,576 code units
/// leaves at some 55 units a key, once the let, the array and the
/// trues have taken theirs; the engine refused one key more.
const KEYS_50: usize = 4_606;
/// The keys of 45 characters, the same rule at the cheaper key.
const KEYS_45: usize = 5_067;
/// The blocks of the blocked var: the depth of 64 statements, minus the
/// two statement levels the joiner writes around the module and the
/// var's own statement.
const BLOCKS: usize = 64 - 2 - 1;
/// The names of the var: one for each of the 62 scopes it enters, of
/// the names cap left after the joiner and `f` and `run`.
const VAR_NAMES: usize = (NAMES - JOIN_NAMES - 2) / (BLOCKS + 1);
/// The uses of the var's names: the identifier cap minus the joiner's,
/// the var's and the three of `f`, `run` and the export.
const VAR_USES: usize = IDENTIFIERS - JOIN_IDENTIFIERS - VAR_NAMES - 3;
/// The zeros: what the cap of 65,536 tokens leaves.
const ZEROS: usize = 14_160;

/// The five L34 shapes, each at the largest counts that load through
/// the door, and a `run` of its own to drive. Each name is the source's
/// file in `tools/engine/laws.mjs`, without the folder and the ending,
/// since the name is the plugin's and names a run directory.
fn sources() -> Vec<(&'static str, String)> {
    vec![
        ("l34-names-array-keys", names_array_keys(50, KEYS_50)),
        ("l34-names-statements", names_statements()),
        ("l34-names-statements-pairs", names_statements_pairs()),
        ("l34-names-array-keys-full", names_array_keys(45, KEYS_45)),
        ("l34-blocked-var", blocked_var()),
    ]
}

/// A name of `length` characters for `i`, of the letter `c` and a base 36
/// tail (`tools/engine/laws.mjs`, `paddedName`).
fn padded_name(i: usize, length: usize, c: char) -> String {
    let tail = base36(i);
    format!("{}_{tail}", c.to_string().repeat(length - 1 - tail.len()))
}

/// `i` in base 36, lowercase, as JavaScript's `Number.toString(36)`.
fn base36(mut i: usize) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[i % 36]);
        i /= 36;
        if i == 0 {
            out.reverse();
            return String::from_utf8(out).expect("base 36 digits are ascii");
        }
    }
}

/// The `DECL_NAMES` names of 40 characters the shapes share, in turn
/// (`tools/engine/laws.mjs`, `USED_NAMES` and `uses`, grown from 4095 to
/// what the names cap leaves).
fn uses(n: usize) -> Vec<String> {
    let names: Vec<String> = (0..DECL_NAMES).map(|i| padded_name(i, 40, 'b')).collect();
    (0..n).map(|i| names[i % names.len()].clone()).collect()
}

/// The shape of `namesUsedIn`: a let of the used names and a function f
/// whose body holds the lines, but with `run` as the only export: the
/// L34 export list cannot pass the door, and the room its names leave
/// is filled with more of the shape.
fn names_used_in(body: &[String]) -> String {
    let names = (0..DECL_NAMES)
        .map(|i| padded_name(i, 40, 'b'))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "let {names};\nfunction f(){{\n{}\n}}\nfunction run(){{return \"ok\";}}\nexport{{run}}",
        body.join("\n")
    )
}

/// L34's `names-array-keys` shape: the let, f reading an array of the
/// uses, the statements of `true`, and an object of `keys` keys of
/// `key_length` characters.
fn names_array_keys(key_length: usize, keys: usize) -> String {
    names_used_in(&[
        format!(";[{}]", uses(ARRAY_USES).join(",")),
        vec!["true"; TRUE_STATEMENTS].join("\n"),
        format!(
            ";({{{}}})",
            (0..keys)
                .map(|i| format!("\"{}\":0", padded_name(i, key_length, 'k')))
                .collect::<Vec<_>>()
                .join(",")
        ),
    ])
}

/// L34's `names-statements` shape: the let and f holding
/// `USE_STATEMENTS` statements of one use each.
fn names_statements() -> String {
    names_used_in(&[format!(";{}", uses(USE_STATEMENTS).join("\n"))])
}

/// The statements source with pairs instead: f holds `PAIR_STATEMENTS`
/// statements that each read a pair of names, identifier-tight as the
/// array source is.
fn names_statements_pairs() -> String {
    let names: Vec<String> = (0..DECL_NAMES).map(|i| padded_name(i, 40, 'b')).collect();
    let pairs = (0..PAIR_STATEMENTS)
        .map(|i| {
            format!(
                "{},{}",
                names[2 * i % names.len()],
                names[(2 * i + 1) % names.len()]
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    names_used_in(&[format!(";{pairs}")])
}

/// L34's `blocked-var` shape: `BLOCKS` blocks around a var of
/// `VAR_NAMES` names of 44 characters, a function of `VAR_USES` uses of
/// them and an array of `ZEROS` zeros (`tools/engine/laws.mjs`,
/// `blockedVar`), the run outside the blocks.
fn blocked_var() -> String {
    let names: Vec<String> = (0..VAR_NAMES).map(|i| padded_name(i, 44, 'b')).collect();
    let use_of = (0..VAR_USES)
        .map(|i| names[i % names.len()].clone())
        .collect::<Vec<_>>()
        .join(",");
    let zeros = vec!["0"; ZEROS].join(",");
    format!(
        "{}var {};\nfunction f(){{[{use_of}]}}\n;[{zeros}]{}\nfunction run(){{return \"ok\";}}\nexport{{run}}\n",
        "{".repeat(BLOCKS),
        names.join(","),
        "}".repeat(BLOCKS),
    )
}

/// One door for every ask, since the engine takes long to compile.
fn door() -> Option<&'static (Service, PathBuf)> {
    static DOOR: OnceLock<Option<(Service, PathBuf)>> = OnceLock::new();
    DOOR.get_or_init(|| {
        let Some(engine) = std::env::var_os("TEHAS_ENGINE") else {
            if std::env::var_os("TEHAS_ENGINE_REQUIRED").is_some_and(|v| v != "0") {
                panic!(
                    "TEHAS_ENGINE names no engine while TEHAS_ENGINE_REQUIRED demands one: \
                     the stepped-clock laws would answer nothing and be read as green"
                );
            }
            eprintln!(
                "SKIPPED: TEHAS_ENGINE names no engine: the stepped-clock laws of the memory \
                 laws ran NOT, this suite says nothing of the operator's own clock wiring"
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
        service
            .open_engine(&PathBuf::from(&engine))
            .expect("the pinned engine opens");
        Some((service, op))
    })
    .as_ref()
}

/// One ask of the door: `source` as the plugin's whole driver, answering
/// its `run`. The node harness bounds the face of the biggest of the
/// sources at a minute of the law engine; the run bound stands at two
/// minutes so a loaded host cannot trap a load that is only slow, and
/// the connection bound stays above it.
fn ask(service: &Service, plugin: &str, source: &str) -> Answer {
    let ask = Ask::new(
        plugin.to_string(),
        Vec::new(),
        120_000,
        json!({"trigger": "memory law"}).to_string(),
        Code::Script {
            entry: ENTRY.to_string(),
            files: vec![(ENTRY.to_string(), source.to_string())],
        },
    );
    let (mut ours, mut theirs) = UnixStream::pair().expect("the ask's connection");
    let (gift, _calls) = UnixStream::pair().expect("the run's channel");
    std::thread::scope(|scope| {
        scope.spawn(|| service.handle(&mut theirs));
        match door::ask(&mut ours, &ask, &gift, Duration::from_secs(300)) {
            Ok(bytes) => Answer::Returned(bytes),
            Err(stopped) => Answer::of(&stopped),
        }
    })
}

/// What one load through the door's own wiring peaked, as its limiter
/// saw it. A load that does not end well fails the law.
fn peak(service: &Service, plugin: &str, source: &str, step: u64) -> usize {
    service.set_steady_step(step);
    let at = Instant::now();
    let answer = ask(service, plugin, source);
    let took = at.elapsed();
    match answer {
        Answer::Returned(answer)
        | Answer::Stored {
            returned: answer, ..
        } => {
            assert_eq!(answer, b"ok", "the driver's answer for {plugin}");
        }
        other => panic!("the load of {plugin} did not end well at step {step}: {other:?}"),
    }
    let peak = service.run_memory_peak();
    eprintln!(
        "LAW {plugin}: step {step} ns, peak {} MiB, wall {took:?}",
        peak as f64 / 1048576.0
    );
    peak
}

/// The peak of one load at a step no law holds: measured and said, and
/// a load that ends badly is said too, not failed.
fn measure(service: &Service, plugin: &str, source: &str, step: u64) {
    service.set_steady_step(step);
    let at = Instant::now();
    let answer = ask(service, plugin, source);
    let took = at.elapsed();
    let end = match answer {
        Answer::Returned(answer)
        | Answer::Stored {
            returned: answer, ..
        } if answer == b"ok" => "returned".to_string(),
        other => format!("did not end well: {other:?}"),
    };
    eprintln!(
        "MEASURE {plugin}: step {step} ns, peak {} MiB, {end}, wall {took:?}",
        service.run_memory_peak() as f64 / 1048576.0
    );
}

#[test]
fn the_memory_laws_hold_their_peak_at_both_clock_steps() {
    let Some((service, _)) = door() else {
        return;
    };
    for (name, source) in sources() {
        let full = peak(service, name, &source, STEP_NS);
        let fine = peak(service, name, &source, FINE_NS);
        let past = peak(service, name, &source, TEETH_NS);
        measure(service, name, &source, MEASURE_NS);
        // Under the headroom the limiter leaves, at both steps: the
        // limiter stops growth at the cap itself, so only room under it
        // can fail for a drifting collector.
        assert!(
            full < HEADROOM && fine < HEADROOM,
            "{name}: the peak is {} MiB at the step and {} MiB at the fine step, \
             into the last eighth of the cap of {} MiB",
            full as f64 / 1048576.0,
            fine as f64 / 1048576.0,
            MEMORY_CAP as f64 / 1048576.0,
        );
        assert!(
            full <= MEMORY && fine <= MEMORY,
            "{name}: the peak is past the run's own limits::MEMORY",
        );
        // The fine step must not see a higher peak than the step: the
        // collector paces itself by the operator's clock, and past the
        // knee its work grows. Two sources peak 2 MiB LOWER at the fine
        // step (measured), so the law holds not-above, not equal.
        assert!(
            fine <= full,
            "{name}: the peak is {} MiB at the fine step and {} MiB at the step: \
             the operator's clock is no longer answered past the knee, the step must be \
             measured again",
            fine as f64 / 1048576.0,
            full as f64 / 1048576.0,
        );
        // The teeth: at 50 us, past the knee, every source's peak rises
        // above its 10 ms peak. A wiring that ignored the step, a clock
        // answered with a constant say, holds equal peaks and cannot get
        // past this assert while passing the three above.
        assert!(
            past > full,
            "{name}: the peak is {} MiB at the 50 us step and {} MiB at the step: \
             the peaks do not move with the clock, so the step is not being answered",
            past as f64 / 1048576.0,
            full as f64 / 1048576.0,
        );
    }
}
