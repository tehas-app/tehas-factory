//! A gate's run on the operator (docs/specs/2026-11-25-plugins-operator-floating.md,
//! part 1.2): every way a run can end with no answer holds the gate, on
//! real components, and only a run that answers `allow` allows.

use std::thread;
use std::time::Duration;

use tehas_core::plugin::gate::{gated, Gated, NoAnswer, Reply};
use tehas_operator::{Ended, Imports, Limits, Operator, MEMORY};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use wasmtime::component::Component;

const STUB: &str = include_str!("../limits/stub.wat");
const SPIN: &str = include_str!("../limits/spin.wat");
const MEMORY_WAT: &str = include_str!("../limits/memory.wat");
const BOOM: &str = r#"(component
  (core module $M (func (export "boom") unreachable))
  (core instance $m (instantiate $M))
  (func (export "boom") (canon lift (core func $m "boom"))))"#;
/// A component that imports an instance outside the world.
const UNLINKED: &str = r#"(component
  (import "other:plugin/nothing@1.0.0" (instance
    (export "nothing" (func)))))"#;

fn limits() -> Limits {
    Limits::for_timeout(Duration::from_secs(30))
}

/// The plugin's answer, as its host call gives it, and how long the call
/// takes.
#[derive(Clone)]
struct Answer {
    text: String,
    sleep: Duration,
}

fn answering(text: &str) -> Answer {
    Answer {
        text: text.to_string(),
        sleep: Duration::ZERO,
    }
}

fn imports(operator: &Operator) -> Imports<Answer> {
    let mut imports = Imports::new(operator);
    imports
        .func("git.head", |answer: &mut Answer, (): ()| {
            let answer = answer.clone();
            Ok((
                move || {
                    thread::sleep(answer.sleep);
                    Ok(answer.text)
                },
                || (),
            ))
        })
        .expect("git.head links");
    imports
        .func("git.default-branch", |_: &mut Answer, (): ()| {
            Ok((|| Ok(String::from("main")), || ()))
        })
        .expect("git.default-branch links");
    imports
        .quiet("log.log", |_: &mut Answer, (_line,): (String,)| {
            Ok(|| Ok(()))
        })
        .expect("log.log links");
    imports
}

/// What a gate makes of a run's end: the bytes it returned, or the way it
/// gave none. An error the run answers with is its own failure.
fn gate_of(ended: Result<Result<String, Error>, Ended>) -> Gated {
    match ended {
        Ok(Ok(text)) => gated(Reply::Returned(text.as_bytes())),
        Ok(Err(_)) => gated(Reply::NoAnswer(NoAnswer::Failed)),
        Err(ended) => gated(Reply::NoAnswer(ended.no_answer())),
    }
}

/// A run of the stub that answers what `answer` gives.
fn asked(operator: &Operator, answer: Answer, limits: Limits) -> Gated {
    let component = Component::new(operator.engine(), STUB).expect("it compiles");
    let ended = operator.run(&component, &imports(operator), limits, answer, |exports| {
        Ok(exports.call::<(), (Result<String, Error>,)>("wait", ())?.0)
    });
    gate_of(ended)
}

/// A run of `wat`'s export `name`, which answers nothing a gate reads.
fn ran(wat: &str, name: &str, arg: Option<u32>, limits: Limits) -> Gated {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), wat).expect("it compiles");
    let ended = operator.run(
        &component,
        &imports(&operator),
        limits,
        answering(""),
        |exports| {
            match arg {
                Some(arg) => {
                    exports.call::<(u32,), (i32,)>(name, (arg,))?;
                }
                None => exports.call::<(), ()>(name, ())?,
            }
            Ok(Ok(String::new()))
        },
    );
    gate_of(ended)
}

#[test]
fn a_run_that_answers_allow_allows_and_a_refusal_holds() {
    let operator = Operator::new(1).expect("an operator");
    let allow = asked(
        &operator,
        answering(r#"{"api":1,"answer":"allow"}"#),
        limits(),
    );
    assert_eq!(allow, Gated::Allow);
    let refuse = asked(
        &operator,
        answering(r#"{"api":1,"answer":"refuse","why":"not yet"}"#),
        limits(),
    );
    assert!(matches!(refuse, Gated::Refused(_)), "{refuse:?}");
    assert_eq!(
        refuse.text("guard").as_deref(),
        Some("plugin guard refused: not yet")
    );
}

/// The law: each way a run ends with no answer, on the operator, holds
/// the gate, and says which way.
#[test]
fn every_run_with_no_answer_holds_the_gate() {
    let operator = Operator::new(1).expect("an operator");
    let short = Limits {
        time: Duration::from_millis(300),
        ..limits()
    };
    let slow = Answer {
        sleep: Duration::from_secs(3),
        ..answering(r#"{"api":1,"answer":"allow"}"#)
    };
    let full = {
        let component = Component::new(operator.engine(), STUB).expect("it compiles");
        let outer = operator.run(
            &component,
            &imports(&operator),
            limits(),
            answering(""),
            |_| {
                Ok(asked(
                    &operator,
                    answering(r#"{"api":1,"answer":"allow"}"#),
                    limits(),
                ))
            },
        );
        outer.expect("the outer run ends well")
    };
    let cases = [
        (
            "garbage",
            asked(&operator, answering("yes"), limits()),
            NoAnswer::Garbage,
        ),
        (
            "an open object",
            asked(
                &operator,
                answering(r#"{"api":1,"answer":"allow","later":1}"#),
                limits(),
            ),
            NoAnswer::Garbage,
        ),
        (
            "a slow host call",
            asked(&operator, slow, short),
            NoAnswer::Failed,
        ),
        ("every slot taken", full, NoAnswer::Busy),
        (
            "past its time",
            ran(
                SPIN,
                "spin",
                None,
                Limits {
                    fuel: u64::MAX,
                    ..short
                },
            ),
            NoAnswer::Trapped,
        ),
        (
            "past its fuel",
            ran(
                SPIN,
                "spin",
                None,
                Limits {
                    fuel: 100_000,
                    ..limits()
                },
            ),
            NoAnswer::Trapped,
        ),
        (
            "past its memory",
            ran(MEMORY_WAT, "grow", Some((MEMORY / 65536) as u32), limits()),
            NoAnswer::Trapped,
        ),
        (
            "its own trap",
            ran(BOOM, "boom", None, limits()),
            NoAnswer::Failed,
        ),
        (
            "unlinked",
            ran(UNLINKED, "nothing", None, limits()),
            NoAnswer::Failed,
        ),
    ];
    for (case, gate, no) in cases {
        // The slow call is given up at the run's own end. On a busy host the
        // run is trapped on its time before the plugin hears of that.
        let late = case == "a slow host call" && gate == Gated::Unavailable(NoAnswer::Trapped);
        assert!(
            late || gate == Gated::Unavailable(no),
            "{case}: {gate:?}, not {no:?}"
        );
        assert!(gate.holds(), "{case}");
        let text = gate.text("guard").expect("held");
        assert!(
            text.starts_with("plugin guard unavailable: "),
            "{case}: {text}"
        );
    }
}
