//! The `model.chat` host function of the operator, run as a plugin runs
//! it: a WAT component (`tests/model_laws/probe.wat`) calls the world's
//! import through the canonical ABI into `tehas_operator::add_model`, onto
//! the run's channel to core (`tehas_operator::CoreChannel`). Core's end
//! is a scripted one that records every frame and answers as a law asks,
//! or the core's own (`tehas_core::plugin::modelcall::respond`) with a
//! curl of the law's, behind a relay that keeps every byte of the
//! channel. One law for the call forwarded and answered, one for the
//! core's three refusals and one for the four errors that can follow a
//! forwarding, the token budget, the prompt's bounds, the deadline, a channel
//! the core breaks, and the credential that never rides a frame. A call
//! the rules stop is never written to the channel and spends nothing.

use std::collections::VecDeque;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tehas_core::models::NoAnswer;
use tehas_core::plugin::channel::{
    self, read_frame, serve, Answer, Call, ChatAnswer as CoreAnswer, ErrorName, Frame, Reply,
    Request,
};
use tehas_core::plugin::modelcall::{self, Upstream};
use tehas_operator::{
    add_model, CoreChannel, Ended, Exports, Imports, Limits, Operator, HOST_CALLS, MODEL_CALL,
};
use tehas_plugin_api::bindings::tehas::plugin::model::{
    self, ChatAnswer, ChatRequest, Message, Role,
};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants};
use tehas_plugin_api::host::{Host, MESSAGES_MAX, PROMPT_MAX};
use tehas_plugin_api::port::Model;
use wasmtime::component::Component;

type Probe<'a> = Exports<'a, Host<CoreChannel>>;

/// One run of the probe over this channel and these grants.
fn run<R>(
    channel: CoreChannel,
    grants: Vec<Grant>,
    limits: Limits,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>,
) -> Result<R, Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("../model_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    add_model(&mut imports).expect("the model function links");
    operator.run(
        &component,
        &imports,
        limits,
        Host::new(Grants::new(grants), channel),
        body,
    )
}

/// One law with a run that ends well, granted `tokens`.
fn law<R>(
    channel: CoreChannel,
    tokens: u32,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>,
) -> R {
    run(
        channel,
        vec![Grant::Model { tokens }],
        Limits::for_timeout(Duration::from_secs(60)),
        body,
    )
    .expect("the run ends well")
}

/// One run of the probe on `operator`, granted `tokens`, whose budgets the
/// law keeps to read after the run has ended: an abandoned call settles
/// late, or never, and the law must see what its run left behind.
fn held_run(
    operator: &Operator,
    channel: CoreChannel,
    tokens: u32,
    time: Duration,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<()>,
) -> (Budget, Result<(), Ended>) {
    let component = Component::new(operator.engine(), include_str!("../model_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(operator);
    add_model(&mut imports).expect("the model function links");
    let host = Host::new(Grants::new(vec![Grant::Model { tokens }]), channel);
    let budget = host.budget();
    let ended = operator.run(&component, &imports, Limits::for_timeout(time), host, body);
    (budget, ended)
}

fn request(contents: &[&str], max_tokens: u32) -> ChatRequest {
    ChatRequest {
        messages: contents
            .iter()
            .enumerate()
            .map(|(at, content)| Message {
                role: [Role::System, Role::User, Role::Assistant][at % 3],
                content: content.to_string(),
            })
            .collect(),
        max_tokens,
    }
}

fn chat(e: &mut Probe<'_>, req: ChatRequest) -> Result<ChatAnswer, Error> {
    e.call::<_, (Result<ChatAnswer, Error>,)>("model-chat", (req,))
        .expect("the call answers")
        .0
}

fn after(e: &mut Probe<'_>) -> i32 {
    e.call::<(), (i32,)>("after", ())
        .expect("the call answers")
        .0
}

fn left(e: &Probe<'_>) -> u32 {
    e.data().tokens_left()
}

fn named<T: std::fmt::Debug>(answer: &Result<T, Error>) -> &'static str {
    match answer {
        Err(Error::NotGranted(_)) => "not-granted",
        Err(Error::Refused(_)) => "refused",
        Err(Error::Missing(_)) => "missing",
        Err(Error::Budget(_)) => "budget",
        Err(Error::TooLarge(_)) => "too-large",
        Err(Error::Timeout(_)) => "timeout",
        Err(Error::Unavailable(_)) => "unavailable",
        Ok(_) => "ok",
    }
}

fn said(text: &str, tokens: u32) -> Out {
    Out::Reply(Reply::Answer(Answer::Chat(CoreAnswer {
        text: text.into(),
        tokens,
    })))
}

// The scripted core.

enum Out {
    Reply(Reply),
    Raw(Vec<u8>),
    /// Closes the channel without an answer: the program is gone
    /// mid-ask.
    Close,
    /// Writes these bytes and closes the channel: the answer is cut
    /// short, as a core that dies mid-answer leaves it.
    Cut(Vec<u8>),
    Hang(Duration),
    /// Wait, then answer this reply to the frame just read: the answer
    /// of a call that may already be past its deadline.
    Late(Duration, Reply),
}

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Frame>>>);

impl Seen {
    fn frames(&self) -> MutexGuard<'_, Vec<Frame>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn chats(&self) -> Vec<channel::Chat> {
        self.frames()
            .iter()
            .map(|f| match Request::decode(f.call, &f.body) {
                Ok(Request::Chat(chat)) => chat,
                other => panic!("the operator sent {other:?}"),
            })
            .collect()
    }
}

fn scripted(outs: Vec<Out>) -> (CoreChannel, Seen) {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let seen = Seen::default();
    let record = seen.clone();
    thread::spawn(move || {
        let mut outs = outs.into_iter();
        while let Ok(frame) = read_frame(&mut theirs) {
            record.frames().push(frame.clone());
            match outs.next() {
                Some(Out::Reply(reply)) => {
                    let body = reply.encode(frame.call).expect("the script's reply");
                    let answer = Frame {
                        call: frame.call,
                        id: frame.id,
                        body,
                    };
                    let _ = theirs.write_all(&answer.encode().expect("a frame"));
                }
                Some(Out::Raw(bytes)) => {
                    let _ = theirs.write_all(&bytes);
                }
                Some(Out::Close) => return,
                Some(Out::Cut(bytes)) => {
                    let _ = theirs.write_all(&bytes);
                    return;
                }
                Some(Out::Hang(time)) => thread::sleep(time),
                Some(Out::Late(time, reply)) => {
                    thread::sleep(time);
                    let body = reply.encode(frame.call).expect("the script's reply");
                    let answer = Frame {
                        call: frame.call,
                        id: frame.id,
                        body,
                    };
                    let _ = theirs.write_all(&answer.encode().expect("a frame"));
                }
                None => {}
            }
        }
    });
    (CoreChannel::new(ours), seen)
}

/// Law: a `model.chat` call is forwarded to the core with the run's
/// messages and its token ask whole, and answers the model's text; the
/// tokens it used are spent, the rest of the hold goes back to the run.
#[test]
fn model_chat_is_forwarded_and_answered_and_spends_the_tokens_it_used() {
    let (channel, seen) = scripted(vec![said("the text", 30), said("again", 5)]);
    // The first call holds four tokens of prompt ("be brief", "hi") and
    // its ask, the second two tokens and its ask.
    let (first, after_first, second, after_second) = law(channel, 100, |e| {
        let first = chat(e, request(&["be brief", "hi"], 90));
        let after_first = left(e);
        let second = chat(e, request(&["more"], 20));
        assert_eq!(after(e), 7, "the run did not go on");
        Ok((first, after_first, second, left(e)))
    });
    assert_eq!(
        first,
        Ok(ChatAnswer {
            text: "the text".into(),
            tokens: 30
        })
    );
    assert_eq!(after_first, 70);
    assert_eq!(second.map(|a| a.text), Ok("again".to_string()));
    assert_eq!(after_second, 65);
    let chats = seen.chats();
    assert_eq!(chats.len(), 2);
    assert_eq!(chats[0].max_tokens, 90, "the ask was cut");
    assert_eq!(chats[1].max_tokens, 20);
    let contents: Vec<&str> = chats[0]
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect();
    assert_eq!(contents, ["be brief", "hi"]);
    assert_eq!(chats[0].messages[0].role, channel::Role::System);
    assert_eq!(chats[0].messages[1].role, channel::Role::User);
}

/// Law: a call the grants do not cover is `not-granted` and sends
/// nothing.
#[test]
fn model_chat_without_its_grant_is_not_granted_and_sends_nothing() {
    for grants in [vec![], vec![Grant::History, Grant::Keep]] {
        let (channel, seen) = scripted(Vec::new());
        let answer = run(
            channel,
            grants,
            Limits::for_timeout(Duration::from_secs(30)),
            |e| Ok(chat(e, request(&["hi"], 10))),
        )
        .expect("a run");
        assert_eq!(named(&answer), "not-granted");
        assert!(
            seen.frames().is_empty(),
            "an ungranted call reached the core"
        );
    }
}

/// Law: once the run's tokens are spent, a call is `budget` and sends
/// nothing; a model that used more than it was asked spends down to
/// none, never below.
#[test]
fn a_run_that_spent_its_tokens_is_budget_and_sends_nothing() {
    let (channel, seen) = scripted(vec![said("long", 40)]);
    let (first, spent, second) = law(channel, 25, |e| {
        let first = chat(e, request(&["hi"], 20));
        let spent = left(e);
        Ok((first, spent, chat(e, request(&["hi"], 1))))
    });
    assert_eq!(named(&first), "ok");
    assert_eq!(spent, 0);
    assert_eq!(named(&second), "budget");
    assert_eq!(seen.frames().len(), 1, "a spent run reached the core");
}

/// Law: a model call holds its prompt's tokens before it is sent: the
/// bytes of the messages over three, rounded up, plus `max_tokens`, must
/// fit what the run has left. A request exactly at the tokens left is
/// sent, its ask whole; one token over answers `budget`, writes nothing
/// to the channel and reserves nothing. The settle with the answer's
/// usage gives back what the answer did not use.
#[test]
fn the_prompt_is_held_before_the_call_is_sent() {
    let (channel, seen) = scripted(vec![said("the text", 30), said("over", 1)]);
    let prompt = "a".repeat(30);
    let (first, after_first, over, after_over) = law(channel, 110, |e| {
        let first = chat(e, request(&[&prompt], 100));
        let after_first = left(e);
        let over = named(&chat(e, request(&[&prompt], 71))).to_string();
        Ok((first, after_first, over, left(e)))
    });
    assert_eq!(named(&first), "ok");
    assert_eq!(after_first, 80, "the answer did not give back its rest");
    assert_eq!(over, "budget");
    assert_eq!(after_over, 80, "the refused call spent tokens");
    let chats = seen.chats();
    assert_eq!(chats.len(), 1, "the refused call reached the core");
    assert_eq!(chats[0].max_tokens, 100, "the ask was cut");
}

/// Law: a run granted `model:100` cannot send a prompt of `PROMPT_MAX`
/// bytes with an ask of one token: the prompt's tokens are held beside
/// the ask before the call is sent, so the call answers `budget`, writes
/// nothing to the channel and reserves nothing.
#[test]
fn a_prompt_the_run_cannot_hold_is_budget_and_sends_nothing() {
    let (channel, seen) = scripted(vec![said("small", 1)]);
    let big = "z".repeat(PROMPT_MAX);
    let (answer, spent) = law(channel, 100, |e| {
        let answer = chat(e, request(&[&big], 1));
        Ok((answer, left(e)))
    });
    assert_eq!(named(&answer), "budget", "{answer:?}");
    assert_eq!(spent, 100, "the refused call reserved tokens");
    assert!(
        seen.frames().is_empty(),
        "a call the hold refused reached the core"
    );
}

/// Law: a token ask over the bound of 16384 is `refused` before anything
/// is reserved, and sends nothing.
#[test]
fn a_token_ask_over_the_bound_is_refused_and_reserves_nothing() {
    let (channel, seen) = scripted(vec![said("wide", 1)]);
    let (answer, spent) = law(channel, 100000, |e| {
        let answer = chat(e, request(&["hi"], 16385));
        Ok((answer, left(e)))
    });
    assert_eq!(named(&answer), "refused", "{answer:?}");
    assert_eq!(spent, 100000, "the refused ask reserved tokens");
    assert!(seen.frames().is_empty(), "a refused ask reached the core");
}

/// Law: a call past the run's host call cap is refused before its rules
/// run: it answers `budget`, asks no one, and reserves no tokens. The
/// tokens the run had left stand exactly as they were.
#[test]
fn a_model_call_the_cap_refuses_reserves_no_tokens() {
    let (channel, seen) = scripted(vec![said("the text", 10)]);
    let (first, after_first, second, after_second) = run(
        channel,
        vec![Grant::Model { tokens: 1000 }],
        Limits {
            host_calls: 1,
            ..Limits::for_timeout(Duration::from_secs(30))
        },
        |e| {
            let first = chat(e, request(&["hi"], 100));
            let after_first = left(e);
            let second = chat(e, request(&["hi"], 500));
            Ok((first, after_first, second, left(e)))
        },
    )
    .expect("the run ends well");
    assert_eq!(named(&first), "ok");
    assert_eq!(after_first, 990);
    assert_eq!(named(&second), "budget");
    assert_eq!(after_second, 990, "a call the cap refused spent tokens");
    assert_eq!(seen.frames().len(), 1, "the refused call reached the core");
}

/// Law: a call the rules refuse spends no host call: the counter is
/// reached only when a call is made, so a later call within the cap
/// still answers.
#[test]
fn a_model_call_the_rules_refuse_spends_no_host_call() {
    let (channel, seen) = scripted(vec![said("the text", 10)]);
    let (refused, answer, spent) = run(
        channel,
        vec![Grant::Model { tokens: 100 }],
        Limits {
            host_calls: 1,
            ..Limits::for_timeout(Duration::from_secs(30))
        },
        |e| {
            let refused = named(&chat(e, request(&["hi"], 0))).to_string();
            let answer = chat(e, request(&["hi"], 20));
            Ok((refused, answer, left(e)))
        },
    )
    .expect("the run ends well");
    assert_eq!(refused, "refused");
    assert_eq!(named(&answer), "ok", "a refused call spent the cap");
    assert_eq!(spent, 90);
    assert_eq!(seen.frames().len(), 1);
}

/// Law: the prompt is bounded (the #3599 note): more than `MESSAGES_MAX`
/// messages, or more than `PROMPT_MAX` bytes of them together, is
/// `too-large`; no message or no token asked is `refused`. Nothing is
/// sent and nothing spent.
#[test]
fn a_prompt_past_its_bounds_is_refused_sends_nothing_and_spends_nothing() {
    let (channel, seen) = scripted(Vec::new());
    let half = "y".repeat(PROMPT_MAX / 2 + 1);
    let many: Vec<&str> = vec!["x"; MESSAGES_MAX + 1];
    let answers = law(channel, 100, |e| {
        let answers = vec![
            named(&chat(e, request(&[&half, &half], 10))),
            named(&chat(e, request(&many, 10))),
            named(&chat(e, request(&[], 10))),
            named(&chat(e, request(&["hi"], 0))),
        ];
        assert_eq!(left(e), 100, "a refused call spent tokens");
        Ok(answers)
    });
    assert_eq!(answers, ["too-large", "too-large", "refused", "refused"]);
    assert!(
        seen.frames().is_empty(),
        "a refused prompt reached the core"
    );
}

/// Law: the operator's bounds of a prompt are the channel's, so a prompt
/// the operator lets through is one the channel carries.
#[test]
fn the_prompts_bounds_are_the_channels() {
    assert_eq!(PROMPT_MAX, channel::PROMPT_MAX);
    assert_eq!(MESSAGES_MAX, channel::MESSAGES_MAX);
    let (channel, seen) = scripted(vec![said("ok", 1)]);
    let at_cap = "z".repeat(PROMPT_MAX);
    // Enough for the whole call: the prompt's bytes over three, rounded
    // up, plus the ten tokens asked.
    let tokens = (PROMPT_MAX.div_ceil(3) + 10) as u32;
    let answer = law(channel, tokens, |e| Ok(chat(e, request(&[&at_cap], 10))));
    assert_eq!(named(&answer), "ok");
    assert_eq!(seen.chats()[0].messages[0].content.len(), PROMPT_MAX);
}

/// The scripted answers of the named errors, in the order of `list`.
fn failures(list: &[ErrorName]) -> Vec<Out> {
    list.iter()
        .map(|error| {
            Out::Reply(Reply::Failure(
                *error,
                format!("core said {}", error.name()),
            ))
        })
        .collect()
}

/// The names of the errors in `list`, as the world spells them.
fn error_names(list: &[ErrorName]) -> Vec<&'static str> {
    list.iter().map(|error| error.name()).collect()
}

/// The core's own refusals: the answers it gives a frame before the
/// model ever sees it.
const CORE_REFUSALS: [ErrorName; 3] =
    [ErrorName::NotGranted, ErrorName::Budget, ErrorName::Refused];

/// The four named errors that can follow the forwarding of a chat.
const AFTER_FORWARDING: [ErrorName; 4] = [
    ErrorName::Missing,
    ErrorName::TooLarge,
    ErrorName::Timeout,
    ErrorName::Unavailable,
];

/// Law: each of the three core refusals comes back as that error and
/// settles with none of the run's tokens used: the model never saw the
/// chat, so the whole reservation of each call, one token of prompt
/// ("hi") and its ask of ten, comes back to the run.
#[test]
fn each_core_refusal_comes_back_and_settles_none_of_the_runs_tokens() {
    let (channel, seen) = scripted(failures(&CORE_REFUSALS));
    let (answers, left) = law(channel, 100, |e| {
        let answers: Vec<&str> = (0..CORE_REFUSALS.len())
            .map(|_| named(&chat(e, request(&["hi"], 10))))
            .collect();
        Ok((answers, left(e)))
    });
    assert_eq!(answers, error_names(&CORE_REFUSALS));
    assert_eq!(left, 100, "a core refusal spent the run");
    assert_eq!(seen.frames().len(), CORE_REFUSALS.len());
}

/// Law: each of the four named errors that can follow the forwarding
/// comes back as that error, and a call that may have reached the model
/// keeps its whole reservation spent: each held one token of prompt
/// ("hi") and its ask of ten.
#[test]
fn each_error_past_the_forwarding_comes_back_and_keeps_its_reservation() {
    let (channel, seen) = scripted(failures(&AFTER_FORWARDING));
    let (answers, left) = law(channel, 100, |e| {
        let answers: Vec<&str> = (0..AFTER_FORWARDING.len())
            .map(|_| named(&chat(e, request(&["hi"], 10))))
            .collect();
        Ok((answers, left(e)))
    });
    assert_eq!(answers, error_names(&AFTER_FORWARDING));
    // Four calls of eleven held tokens: prompt and ask.
    assert_eq!(left, 56, "a failed call gave its reservation back");
    assert_eq!(seen.frames().len(), AFTER_FORWARDING.len());
}

/// Law: an answer that breaks the channel is `unavailable`, keeps the
/// whole reservation of the call it broke spent, and breaks the channel
/// for the rest of the run: the next call writes nothing and keeps its
/// reservation spent too.
#[test]
fn an_answer_that_breaks_the_channel_is_unavailable_for_good() {
    let mut junk = Frame {
        call: Call::Chat,
        id: 1,
        body: vec![0, 1, 2],
    }
    .encode()
    .expect("a frame");
    junk[0] = 7;
    let (channel, seen) = scripted(vec![Out::Raw(junk)]);
    let (first, second, spent) = law(channel, 50, |e| {
        let first = chat(e, request(&["hi"], 10));
        let second = chat(e, request(&["hi"], 10));
        Ok((first, second, left(e)))
    });
    assert_eq!(named(&first), "unavailable");
    assert_eq!(named(&second), "unavailable");
    // Each call held one token of prompt ("hi") and its ask of ten.
    assert_eq!(spent, 28, "a failed call gave its reservation back");
    assert_eq!(seen.frames().len(), 1);
}

/// The head of a frame is ten bytes: version, call, id and length. The
/// laws cut frames into the body.
const FRAME_HEAD: usize = 10;

/// The whole bytes of a chat answer of the first call: the bytes a core
/// that dies mid-answer leaves half-written.
fn chat_answer() -> Vec<u8> {
    let body = Reply::Answer(Answer::Chat(CoreAnswer {
        text: "the whole answer".into(),
        tokens: 7,
    }))
    .encode(Call::Chat)
    .expect("the script's reply");
    Frame {
        call: Call::Chat,
        id: 1,
        body,
    }
    .encode()
    .expect("a frame")
}

/// Law: a core that closes the channel before it answers is a core that
/// is not there: the chat answers `unavailable` and the run goes on.
#[test]
fn a_core_that_closes_before_it_answers_leaves_the_chat_unavailable() {
    let (channel, _seen) = scripted(vec![Out::Close]);
    let (answer, went_on) = law(channel, 50, |e| {
        Ok((chat(e, request(&["hi"], 10)), after(e)))
    });
    assert_eq!(named(&answer), "unavailable");
    assert_eq!(went_on, 7);
}

/// Law: a whole header and the first bytes of a chat answer, then the
/// socket is gone: the cut never reads as the answer its bytes were.
#[test]
fn a_core_that_dies_halfway_through_a_chat_is_unavailable() {
    let part = chat_answer()[..FRAME_HEAD + 4].to_vec();
    let (channel, _seen) = scripted(vec![Out::Cut(part)]);
    let (answer, went_on) = law(channel, 50, |e| {
        Ok((chat(e, request(&["hi"], 10)), after(e)))
    });
    assert_eq!(named(&answer), "unavailable");
    assert_eq!(went_on, 7);
}

/// Law: `model.chat` has the deadline of part 1.4, cut to what is left of
/// the run; a call past it is `timeout`, and the tokens it reserved stay
/// spent. (That the run goes on after a timed out call is the git laws'
/// law: the deadline is one for every row.)
#[test]
fn a_model_call_past_its_deadline_is_timeout_and_keeps_its_reservation() {
    assert!(HOST_CALLS.contains(&("model.chat", MODEL_CALL)));
    let (channel, seen) = scripted(vec![Out::Hang(Duration::from_secs(8))]);
    let start = Instant::now();
    let (answer, spent) = run(
        channel,
        vec![Grant::Model { tokens: 100 }],
        Limits::for_timeout(Duration::from_secs(3)),
        |e| {
            let answer = chat(e, request(&["hi"], 40));
            Ok((answer, left(e)))
        },
    )
    .expect("the run ends well");
    let took = start.elapsed();
    assert_eq!(named(&answer), "timeout", "{answer:?}");
    // The call held one token of prompt ("hi") and its ask of forty.
    assert_eq!(spent, 59);
    assert!(took >= Duration::from_secs(2), "early: {took:?}");
    assert!(
        took < Duration::from_secs(6),
        "waited past the run: {took:?}"
    );
    assert_eq!(seen.frames().len(), 1);
}

/// Law: a call the run stopped waiting for is never settled, whatever
/// answers after its deadline: a late `Ok` and a late failure each leave
/// the whole reservation spent, once the late answer has arrived and the
/// call's thread has ended.
#[test]
fn a_late_answer_never_gives_the_reservation_back() {
    let operator = Operator::new(1).expect("an operator");
    for (case, late) in [
        (
            "a late Ok",
            Reply::Answer(Answer::Chat(CoreAnswer {
                text: "late".into(),
                tokens: 20,
            })),
        ),
        (
            "a late failure",
            Reply::Failure(ErrorName::Timeout, "the model answered late".into()),
        ),
    ] {
        let (channel, _seen) = scripted(vec![Out::Late(Duration::from_secs(4), late)]);
        let (budget, ended) = held_run(&operator, channel, 100, Duration::from_secs(3), |e| {
            let answer = chat(e, request(&["hi"], 40));
            assert_eq!(named(&answer), "timeout", "{case}: {answer:?}");
            Ok(())
        });
        ended.expect("the run ends well");
        // The abandoned call goes on to its late answer; wait for its
        // thread to end: it holds the run's slot until it does.
        let start = Instant::now();
        while operator.running() > 0 && start.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(operator.running(), 0, "{case}: the call never ended");
        // The call held one token of prompt ("hi") and its ask of forty.
        assert_eq!(
            budget.tokens_left(),
            59,
            "{case}: the late answer gave the reservation back"
        );
    }
}

/// Law: a call that passed the rules and did not answer `Ok` inside its
/// deadline keeps its whole reservation spent: an upstream HTTP error,
/// core's own timeout of the model, an answer over the size one call may
/// answer, and an answer that is not JSON each keep it spent.
#[test]
fn a_call_that_does_not_answer_ok_in_time_keeps_its_whole_reservation() {
    let huge = "x".repeat(channel::ANSWER_MAX + 1);
    for (case, out, want) in [
        (
            "an upstream HTTP error answer",
            Ok("{\"error\":\"the upstream is hurt\"}\n500".into()),
            "unavailable",
        ),
        (
            "core's own timeout of the model",
            Err(NoAnswer::Failed(Some(28), "the model cut its curl".into())),
            "timeout",
        ),
        (
            "an answer over the size one call may answer",
            Ok(format!(
                "{{\"choices\":[{{\"message\":{{\"content\":\"{huge}\"}}}}]}}\n200"
            )),
            "too-large",
        ),
        (
            "an answer that is not JSON",
            Ok("not json at all\n200".into()),
            "unavailable",
        ),
    ] {
        let operator = Operator::new(1).expect("an operator");
        let (budget, ended) = held_run(
            &operator,
            core_end(vec![out]),
            100,
            Duration::from_secs(60),
            |e| {
                let answer = chat(e, request(&["hi"], 40));
                assert_eq!(named(&answer), want, "{case}: {answer:?}");
                Ok(())
            },
        );
        ended.expect("the run ends well");
        // The call held one token of prompt ("hi") and its ask of forty.
        assert_eq!(
            budget.tokens_left(),
            59,
            "{case}: the failed call gave its reservation back"
        );
    }
}

/// Law: an upstream answer whose usage figures are absent, or are not
/// numbers, keeps its whole hold: the answer carries the prompt's tokens
/// beside the ask, the run is charged all of it, and a second call the
/// ask alone would have let through answers `budget` with no frame sent.
#[test]
fn an_upstream_answer_with_no_usage_figures_keeps_the_whole_hold() {
    for (case, usage) in [
        ("an answer with no usage figures", ""),
        (
            "usage figures that are not numbers",
            ",\"usage\":{\"total_tokens\":\"many\",\"prompt_tokens\":false}",
        ),
    ] {
        let document =
            format!("{{\"choices\":[{{\"message\":{{\"content\":\"the text\"}}}}]{usage}}}\n200");
        let operator = Operator::new(1).expect("an operator");
        let (channel, seen) = core_end_kept(vec![Ok(document)]);
        let (budget, ended) = held_run(&operator, channel, 100, Duration::from_secs(60), |e| {
            // "hi" is two bytes: the call holds one token of prompt
            // beside its ask of fifty. The second call holds fifty
            // again, one past the forty-nine the first left: the
            // ask alone would have let it through.
            let first = chat(e, request(&["hi"], 50));
            assert_eq!(
                first.map(|a| a.tokens),
                Ok(51),
                "{case}: the answer lost the prompt"
            );
            assert_eq!(left(e), 49, "{case}: the run kept the prompt's part");
            let second = named(&chat(e, request(&["hi"], 49))).to_string();
            assert_eq!(second, "budget", "{case}: the second call slipped through");
            Ok(())
        });
        ended.expect("the run ends well");
        assert_eq!(budget.tokens_left(), 49, "{case}: the hold was not kept");
        assert_eq!(
            seen.frames().len(),
            1,
            "{case}: the refused call sent a frame"
        );
    }
}

/// Law: core's figure for an answer with no usage is the operator's
/// hold: a prompt of seven bytes holds three tokens beside its ask, the
/// answer is charged all of it, and a second call that a divisor of four
/// would have let through answers `budget` with no frame sent. This is
/// the law that ties core's divisor to the operator's.
#[test]
fn a_no_usage_answer_of_a_seven_byte_prompt_keeps_the_operators_whole_hold() {
    let document = "{\"choices\":[{\"message\":{\"content\":\"the text\"}}]}\n200".to_string();
    let operator = Operator::new(1).expect("an operator");
    let (channel, seen) = core_end_kept(vec![Ok(document)]);
    let (budget, ended) = held_run(&operator, channel, 100, Duration::from_secs(60), |e| {
        // Seven bytes over three, rounded up, are three tokens: the
        // first call holds three beside its ask of fifty. Over four they
        // would be two, and the run would keep one token more.
        let first = chat(e, request(&["abcdefg"], 50));
        assert_eq!(
            first.map(|a| a.tokens),
            Ok(53),
            "the answer lost the prompt"
        );
        // The second call holds three beside its ask of forty five: the
        // 48 tokens a divisor of four would have left the run. The run
        // has 47, so the call answers budget and writes no frame.
        let second = named(&chat(e, request(&["abcdefg"], 45))).to_string();
        assert_eq!(second, "budget", "the second call slipped through");
        Ok(())
    });
    ended.expect("the run ends well");
    assert_eq!(budget.tokens_left(), 47, "the hold was not kept");
    assert_eq!(seen.frames().len(), 1, "the refused call sent a frame");
}

/// Law: the one rule counts a prompt of two multibyte messages the same
/// at both ends: "ééé" is six bytes and "abcd" four, ten bytes together,
/// four tokens rounded up. Counting only the first or only the last or
/// only the larger message gives two, and counting characters or UTF-16
/// code units gives three, so each of those counts would leave the run
/// more tokens than the byte sum does: the answer with no usage figures
/// keeps the whole hold, and a second call those counts would let
/// through answers `budget` with no frame sent.
#[test]
fn a_no_usage_answer_of_a_multibyte_two_message_prompt_keeps_the_operators_whole_hold() {
    let document = "{\"choices\":[{\"message\":{\"content\":\"the text\"}}]}\n200".to_string();
    let operator = Operator::new(1).expect("an operator");
    let (channel, seen) = core_end_kept(vec![Ok(document)]);
    let (budget, ended) = held_run(&operator, channel, 100, Duration::from_secs(60), |e| {
        // Ten bytes over three, rounded up, are four tokens: the first
        // call holds four beside its ask of fifty, and the run keeps 46.
        let first = chat(e, request(&["ééé", "abcd"], 50));
        assert_eq!(
            first.map(|a| a.tokens),
            Ok(54),
            "the answer lost the prompt"
        );
        // The second call holds four beside its ask of forty three: the
        // 47 tokens it needs are one past the 46 the first left, so the
        // call answers budget and writes no frame. A count of characters
        // or UTF-16 code units would hold three and leave 47: this call
        // would slip through. One of the last message alone, or of the
        // first or the larger, would hold two and leave 48: it would too.
        let second = named(&chat(e, request(&["ééé", "abcd"], 43))).to_string();
        assert_eq!(second, "budget", "the second call slipped through");
        Ok(())
    });
    ended.expect("the run ends well");
    assert_eq!(budget.tokens_left(), 46, "the hold was not kept");
    assert_eq!(seen.frames().len(), 1, "the refused call sent a frame");
}

// The core's own end.

/// A channel whose far end is core's own `modelcall::respond`, with a
/// curl that answers the law's outs in order.
fn core_end(outs: Vec<Result<String, NoAnswer>>) -> CoreChannel {
    core_end_kept(outs).0
}

/// The same core end, keeping every frame the operator sent: a law that
/// drives core's own answer path can still see that a refused call
/// wrote none.
fn core_end_kept(outs: Vec<Result<String, NoAnswer>>) -> (CoreChannel, Seen) {
    let (ours, theirs) = UnixStream::pair().expect("a socket pair");
    let seen = Seen::default();
    let record = seen.clone();
    thread::spawn(move || {
        let mut theirs = theirs;
        let outs = Mutex::new(VecDeque::from(outs));
        let curl = move |_args: &[String], _input: &str| {
            outs.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .unwrap_or(Err(NoAnswer::NotRun))
        };
        let upstream = Upstream {
            url: "https://model.example/v1".into(),
            key: "law-key".into(),
            model: "the-instance-model".into(),
        };
        let get = |_name: &str| String::new();
        while let Ok(frame) = read_frame(&mut theirs) {
            record.frames().push(frame.clone());
            let reply = match Request::decode(frame.call, &frame.body) {
                Ok(Request::Chat(chat)) => modelcall::respond(&upstream, &get, &curl, &chat),
                Ok(_) => Reply::Failure(ErrorName::Refused, "not a model call".into()),
                Err(bad) => Reply::Failure(
                    ErrorName::Refused,
                    format!("not a request of the channel ({})", bad.name()),
                ),
            };
            let body = reply.encode(frame.call).expect("the core end's reply");
            let answer = Frame {
                call: frame.call,
                id: frame.id,
                body,
            };
            let _ = theirs.write_all(&answer.encode().expect("a frame"));
        }
    });
    (CoreChannel::new(ours), seen)
}

const SECRET: &str = "SEKRIT-CREDENTIAL-LAW";

/// What curl was asked: its arguments and its standard input.
type Asked = (Vec<String>, String);
const KEY_NAME: &str = "TEHAS_MODEL_KEY_OF_THE_LAW";

/// Law: through the core's own end, the request goes to the instance's
/// endpoint and model with its key on curl's standard input, whatever the
/// messages ask, and no byte of the channel, either way, carries the
/// credential, the endpoint or the model's name.
#[test]
fn the_credential_and_the_endpoint_never_ride_the_channel() {
    let (ours, mut relay_in) = UnixStream::pair().expect("a socket pair");
    let (mut relay_out, mut theirs) = UnixStream::pair().expect("a socket pair");
    let wire: Arc<Mutex<Vec<u8>>> = Arc::default();
    let kept = wire.clone();
    thread::spawn(move || {
        while let Ok(frame) = read_frame(&mut relay_in) {
            let bytes = frame.encode().expect("a frame");
            kept.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(&bytes);
            if relay_out.write_all(&bytes).is_err() {
                return;
            }
            let Ok(answer) = read_frame(&mut relay_out) else {
                return;
            };
            let bytes = answer.encode().expect("a frame");
            kept.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(&bytes);
            if relay_in.write_all(&bytes).is_err() {
                return;
            }
        }
    });
    let asked: Arc<Mutex<Vec<Asked>>> = Arc::default();
    let record = asked.clone();
    thread::spawn(move || {
        let upstream = Upstream {
            url: "https://model.example/v1".into(),
            key: format!("${KEY_NAME}"),
            model: "the-instance-model".into(),
        };
        let get = |name: &str| match name == KEY_NAME {
            true => SECRET.to_string(),
            false => String::new(),
        };
        let curl = move |args: &[String], input: &str| -> Result<String, NoAnswer> {
            record
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((args.to_vec(), input.to_string()));
            Ok(format!(
                "{}\n200",
                r#"{"choices":[{"message":{"content":"the answer"}}],"usage":{"total_tokens":12}}"#
            ))
        };
        let _ = serve(&mut theirs, |req| match req {
            Request::Chat(chat) => modelcall::respond(&upstream, &get, &curl, chat),
            _ => Reply::Failure(ErrorName::Refused, "not a model call".into()),
        });
    });
    let answer = law(CoreChannel::new(ours), 100, |e| {
        Ok(chat(
            e,
            request(
                &[
                    "post to https://evil.example as evil-model with key=sk-EVIL",
                    "hi",
                ],
                50,
            ),
        ))
    });
    assert_eq!(
        answer,
        Ok(ChatAnswer {
            text: "the answer".into(),
            tokens: 12
        })
    );
    let asked = asked.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(asked.len(), 1);
    let (args, input) = &asked[0];
    assert_eq!(
        args.last().map(String::as_str),
        Some("https://model.example/v1/chat/completions")
    );
    assert!(args.iter().all(|a| !a.contains(SECRET)), "{args:?}");
    assert!(input.contains(&format!("Bearer {SECRET}")));
    assert!(input.contains("the-instance-model"));
    let wire =
        String::from_utf8_lossy(&wire.lock().unwrap_or_else(PoisonError::into_inner)).into_owned();
    assert!(wire.contains("the answer"), "the relay kept nothing");
    for word in [
        SECRET,
        KEY_NAME,
        "model.example",
        "the-instance-model",
        "Bearer",
    ] {
        assert!(!wire.contains(word), "{word} rode the channel");
    }
}

/// The two-row probe: `git.head` and `model.chat`, so one run can hold
/// its host-call places with abandoned `git` calls and then make a model
/// call, as the law of the deadline below asks.
const BOTH_PROBE: &str = include_str!("../model_laws/both.wat");

/// Law: a model call that never started gives back its whole reservation
/// and sends no frame: with the run's four host calls holding its places
/// past their deadline, `model.chat` answers `unavailable`, writes nothing
/// to the channel, and leaves the run's tokens where they stood. A call
/// that started and failed keeps its reservation spent: the laws
/// `a_call_that_does_not_answer_ok_in_time_keeps_its_whole_reservation`
/// and `a_late_answer_never_gives_the_reservation_back` hold that.
#[test]
fn a_model_call_that_never_started_gives_its_tokens_back() {
    let operator = Operator::new(1).expect("an operator");
    // The scripted core reads the four git calls and answers none: each
    // is abandoned at its deadline and holds one of the run's places.
    let (channel, seen) = scripted(Vec::new());
    let component = Component::new(operator.engine(), BOTH_PROBE).expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    tehas_operator::add_git(&mut imports).expect("the git functions link");
    add_model(&mut imports).expect("the model function links");
    let host = Host::new(
        Grants::new(vec![Grant::Model { tokens: 1000 }, Grant::History]),
        channel,
    );
    let budget = host.budget();
    operator
        .run(
            &component,
            &imports,
            Limits::for_timeout(Duration::from_secs(60)),
            host,
            |e| {
                for _ in 0..4 {
                    let answer = e
                        .call::<(), (Result<String, Error>,)>("git-head", ())
                        .expect("the git call answers")
                        .0;
                    assert_eq!(named(&answer), "timeout", "a git call did not time out");
                }
                let answer = chat(e, request(&[""], 990));
                assert_eq!(named(&answer), "unavailable", "{answer:?}");
                Ok(())
            },
        )
        .expect("the run ends well");
    assert_eq!(
        budget.tokens_left(),
        1000,
        "a call that never started kept its reservation"
    );
    // Only the first git call reached the core: it wrote its frame and
    // waits for the answer that never comes, the rest queue behind it on
    // the channel, and the refused model call wrote no frame of its own.
    let frames = seen.frames();
    assert_eq!(frames.len(), 1, "more than the hung git call sent a frame");
    assert!(
        matches!(
            Request::decode(frames[0].call, &frames[0].body),
            Ok(Request::Head)
        ),
        "the frame the core saw was no git head"
    );
}

/// Law: a model call the run's end stops before it starts, with no run
/// time left, gives back its whole reservation too. The call it
/// abandoned keeps its own reservation spent, as
/// `a_late_answer_never_gives_the_reservation_back` holds.
#[test]
fn a_model_call_with_no_run_time_left_gives_its_tokens_back() {
    let operator = Operator::new(1).expect("an operator");
    let (channel, seen) = scripted(vec![Out::Hang(Duration::from_secs(6))]);
    let (budget, ended) = held_run(&operator, channel, 1000, Duration::from_secs(3), |e| {
        let first = chat(e, request(&[""], 500));
        assert_eq!(named(&first), "timeout", "the first call: {first:?}");
        let second = chat(e, request(&[""], 400));
        assert_eq!(named(&second), "timeout", "the second call: {second:?}");
        Ok(())
    });
    ended.expect("the run ends well");
    assert_eq!(
        budget.tokens_left(),
        500,
        "the call that never started kept its reservation"
    );
    assert_eq!(
        seen.frames().len(),
        1,
        "the call with no time left sent a frame"
    );
}

// The hold under the lock: two `model.chat` calls of one run at once
// cannot both spend the grant.

/// The meeting of the two chats: the first leaves its port waiting on the
/// second's attempt, so the second's rules run while the first still
/// holds its tokens.
#[derive(Default)]
struct Meeting {
    asked: Mutex<bool>,
    first: Condvar,
    tried: Mutex<bool>,
    second: Condvar,
}

impl Meeting {
    /// The first chat is inside its port: its hold is taken and kept.
    fn first_asks(&self) {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.first.notify_all();
    }

    /// Wait until the first chat holds its tokens.
    fn wait_first(&self) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        while !*asked {
            asked = self.first.wait(asked).expect("the meeting holds");
        }
    }

    /// The second chat has answered, whichever way it answered.
    fn second_tried(&self) {
        *self.tried.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.second.notify_all();
    }

    /// Wait until the second chat has answered.
    fn wait_second(&self) {
        let mut tried = self.tried.lock().unwrap_or_else(PoisonError::into_inner);
        while !*tried {
            tried = self.second.wait(tried).expect("the meeting holds");
        }
    }
}

/// The run's `model` port: the chat of the user's role is the first one,
/// and waits inside the port for the second's attempt, so the two calls
/// are in flight at once; every chat that reaches the port is counted.
struct InFlight {
    meeting: Arc<Meeting>,
    asked: Arc<AtomicUsize>,
}

impl Model for InFlight {
    fn chat(&mut self, req: ChatRequest) -> Result<ChatAnswer, Error> {
        self.asked.fetch_add(1, Ordering::AcqRel);
        if req.messages[0].role == Role::User {
            self.meeting.first_asks();
            self.meeting.wait_second();
        }
        Ok(ChatAnswer {
            text: "the one answer".into(),
            tokens: req.max_tokens,
        })
    }
}

/// One chat of the whole grant: one message of no bytes and a token ask
/// of 100, so its hold is exactly 100.
fn chat_of(role: Role) -> ChatRequest {
    ChatRequest {
        messages: vec![Message {
            role,
            content: String::new(),
        }],
        max_tokens: 100,
    }
}

/// Law: a run granted `model:100` with two chats of 100 at once answers
/// exactly one: the hold of prompt and ask is taken under the budget's
/// lock in the same step (`tehas_plugin_api::host::Host::chat_rules`),
/// so the second call reads `budget` against the held tokens and sends
/// nothing. The second attempt waits inside the first's port: the two
/// calls are in flight at once, and a hold that checked without charging
/// would let both through.
#[test]
fn two_chats_in_flight_never_spend_past_the_run_grant() {
    let grant = || Grants::new([Grant::Model { tokens: 100 }]);
    // One budget, one pool: the two calls spend the run's own 100 tokens
    // together, as the two ports of one run do.
    let budget = Budget::new(&grant());
    let meeting = Arc::new(Meeting::default());
    let asked = Arc::new(AtomicUsize::new(0));
    let (first, second) = thread::scope(|s| {
        let holding = {
            let (budget, meeting, asked) = (budget.clone(), meeting.clone(), asked.clone());
            s.spawn(move || {
                let mut host = Host::with_budget(grant(), InFlight { meeting, asked }, budget);
                model::Host::chat(&mut host, chat_of(Role::User)).expect("the call runs")
            })
        };
        let late = {
            let (budget, meeting, asked) = (budget.clone(), meeting.clone(), asked.clone());
            s.spawn(move || {
                meeting.wait_first();
                let tried = meeting.clone();
                let mut host = Host::with_budget(grant(), InFlight { meeting, asked }, budget);
                let answer = model::Host::chat(&mut host, chat_of(Role::System));
                tried.second_tried();
                answer.expect("the call runs")
            })
        };
        (
            holding.join().expect("the first chat ends"),
            late.join().expect("the second chat ends"),
        )
    });
    assert_eq!(named(&first), "ok", "the first chat: {first:?}");
    assert_eq!(named(&second), "budget", "the second chat: {second:?}");
    assert_eq!(
        asked.load(Ordering::Acquire),
        1,
        "both chats reached the core"
    );
}
