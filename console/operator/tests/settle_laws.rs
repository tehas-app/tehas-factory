//! The settle of a `model.chat` the core refused before it forwarded it:
//! a chat that never reached the model settles with none of the run's
//! tokens used, so a `not-granted`, `budget` or `refused` answer of the
//! core's brings the whole reservation back to the run. An error that
//! can follow a forwarding keeps the whole reservation spent, as the
//! model laws hold. The probe of the model laws drives the call.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use tehas_core::plugin::channel::{read_frame, ErrorName, Frame, Reply};
use tehas_operator::{add_model, CoreChannel, Ended, Exports, Imports, Limits, Operator};
use tehas_plugin_api::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest, Message, Role};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants};
use tehas_plugin_api::host::Host;
use wasmtime::component::Component;

type Probe<'a> = Exports<'a, Host<CoreChannel>>;

/// The core's end of a channel that answers every request with one
/// named failure, as the served end does when it refuses a frame.
fn refused_by_core(error: ErrorName) -> CoreChannel {
    let (ours, mut theirs) = UnixStream::pair().expect("a pair");
    thread::spawn(move || {
        while let Ok(frame) = read_frame(&mut theirs) {
            let body = Reply::Failure(error, format!("core: {}", error.name()))
                .encode(frame.call)
                .expect("a failure");
            let bytes = Frame {
                call: frame.call,
                id: frame.id,
                body,
            }
            .encode()
            .expect("a frame");
            if theirs
                .write_all(&bytes)
                .and_then(|()| theirs.flush())
                .is_err()
            {
                return;
            }
        }
    });
    CoreChannel::new(ours)
}

/// One run of the probe, granted `model:tokens`, whose budgets the law
/// reads after the run has ended.
fn run<R>(
    operator: &Operator,
    channel: CoreChannel,
    tokens: u32,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>,
) -> (Budget, Result<R, Ended>) {
    let component = Component::new(operator.engine(), include_str!("model_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(operator);
    add_model(&mut imports).expect("the model function links");
    let host = Host::new(Grants::new(vec![Grant::Model { tokens }]), channel);
    let budget = host.budget();
    let ended = operator.run(
        &component,
        &imports,
        Limits::for_timeout(Duration::from_secs(60)),
        host,
        body,
    );
    (budget, ended)
}

fn chat(e: &mut Probe<'_>, max_tokens: u32) -> Result<ChatAnswer, Error> {
    let request = ChatRequest {
        messages: vec![Message {
            role: Role::User,
            content: "hi".into(),
        }],
        max_tokens,
    };
    e.call::<_, (Result<ChatAnswer, Error>,)>("model-chat", (request,))
        .expect("the call answers")
        .0
}

/// Law: a chat the core refused before forwarding it settles with none
/// of the run's tokens used: `not-granted`, `budget` and `refused` each
/// bring the whole reservation back, while an error that can follow the
/// forwarding, `missing` among them, keeps it spent. The call held one
/// token of prompt and its ask of ten: 11 of a grant of 100.
#[test]
fn a_core_refusal_settles_none_of_the_runs_tokens() {
    for error in [ErrorName::NotGranted, ErrorName::Budget, ErrorName::Refused] {
        let operator = Operator::new(1).expect("an operator");
        let (budget, ended) = run(&operator, refused_by_core(error), 100, |e| {
            let answer = chat(e, 10);
            assert!(matches!(answer, Err(_)), "{error:?}: the refusal came back");
            Ok(())
        });
        assert!(ended.is_ok(), "{error:?}: {ended:?}");
        assert_eq!(
            budget.tokens_left(),
            100,
            "{error:?}: a core refusal spent the run"
        );
    }
    for error in [
        ErrorName::Missing,
        ErrorName::TooLarge,
        ErrorName::Timeout,
        ErrorName::Unavailable,
    ] {
        let operator = Operator::new(1).expect("an operator");
        let (budget, ended) = run(&operator, refused_by_core(error), 100, |e| {
            let _ = chat(e, 10);
            Ok(())
        });
        assert!(ended.is_ok(), "{error:?}: {ended:?}");
        assert_eq!(
            budget.tokens_left(),
            89,
            "{error:?}: a call that may have reached the model gave its reservation back"
        );
    }
}
