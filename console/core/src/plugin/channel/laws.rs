//! The laws of the channel between the operator and core (the module
//! above): one version, every length, count and depth bounded, and every
//! frame, request or answer that is cut short, holds bytes past its
//! shape, claims more than a cap or is not of its call's shape refused
//! with its named `Bad`, never a panic. They sit inside the module, so
//! the caps and the readers only they reach stay private to it. The
//! hostile corpus that walks the same decoders is the module's `corpus`.

use std::cell::Cell;
use std::io::{self, Cursor, Read, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::home::Home;
use crate::plugin::day::DayBook;
use crate::testdir::TestDir;

use super::{
    next_key, read_frame, serve, serve_granted, serve_granted_on, Allowed, Answer, Bad, Broken,
    Call, Change, ChangeKind, Chat, ChatAnswer, Commit, Entry, ErrorName, Frame, Kind, Limits,
    Message, Reply, Request, Role, ServeDriver, Ticker, ANSWER_MAX, BODY_MAX, HEADER_LEN, LIST_MAX,
    LOG_MAX, MESSAGES_MAX, PROMPT_MAX, REASON_MAX, TEXT_MAX, VERSION,
};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

/// A request of each call, of the shapes it takes.
fn requests() -> Vec<Request> {
    vec![
        Request::Head,
        Request::Diff {
            base: "main".into(),
            head: "v1.2.3~2^".into(),
        },
        Request::Show {
            rev: "HEAD".into(),
            path: "docs/a b.md".into(),
        },
        Request::Tree {
            rev: "HEAD".into(),
            path: String::new(),
        },
        Request::Blob { sha: SHA.into() },
        Request::IsAncestor {
            ancestor: SHA.into(),
            rev: "HEAD".into(),
        },
        Request::DefaultBranch,
        Request::Status,
        Request::Log {
            rev: "HEAD".into(),
            path: Some("src/main.rs".into()),
            max: 10,
        },
        Request::Files { rev: "HEAD".into() },
        Request::Chat(chat(2, "hello")),
    ]
}

fn chat(messages: usize, content: &str) -> Chat {
    Chat {
        messages: (0..messages)
            .map(|at| Message {
                role: [Role::System, Role::User, Role::Assistant][at % 3],
                content: content.to_string(),
            })
            .collect(),
        max_tokens: 100,
    }
}

/// An answer of each call's shape.
fn answer(call: Call) -> Answer {
    match call {
        Call::Head => Answer::Text(SHA.into()),
        Call::DefaultBranch => Answer::Text("main".into()),
        Call::Diff => Answer::Text("diff --git a/x b/x\n".into()),
        Call::Show | Call::Blob => Answer::Bytes(vec![0, 1, 2, 255]),
        Call::IsAncestor => Answer::Yes(true),
        Call::Tree => Answer::Tree(vec![
            Entry {
                path: "README.md".into(),
                kind: Kind::Blob,
                sha: SHA.into(),
            },
            Entry {
                path: "src".into(),
                kind: Kind::Tree,
                sha: "b".repeat(64),
            },
            Entry {
                path: "vendor/lib".into(),
                kind: Kind::Commit,
                sha: SHA.into(),
            },
        ]),
        Call::Status => Answer::Changes(vec![
            Change {
                path: "a".into(),
                kind: ChangeKind::Added,
            },
            Change {
                path: "b c".into(),
                kind: ChangeKind::Other,
            },
        ]),
        Call::Log => Answer::Commits(vec![Commit {
            sha: SHA.into(),
            subject: "The subject".into(),
            author: "A B".into(),
            time: 1_765_000_000,
            paths: vec!["a".into(), "d/e".into()],
        }]),
        Call::Files => Answer::Paths(vec!["a".into(), "d/e".into()]),
        Call::Chat => Answer::Chat(ChatAnswer {
            text: "the text".into(),
            tokens: 7,
        }),
    }
}

/// Every whole frame the laws start from: a request and an answer of each
/// call, and one failure of each named error.
fn frames() -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    for request in requests() {
        let call = request.call();
        let body = request.encode().expect("a request of its shapes");
        frames.push(frame(call, body));
        let body = Reply::Answer(answer(call))
            .encode(call)
            .expect("an answer of its shape");
        frames.push(frame(call, body));
    }
    for error in ErrorName::ALL {
        let body = Reply::Failure(error, "why".into())
            .encode(Call::Head)
            .expect("a failure");
        frames.push(frame(Call::Head, body));
    }
    frames
}

fn frame(call: Call, body: Vec<u8>) -> Vec<u8> {
    Frame { call, id: 9, body }.encode().expect("a frame")
}

/// A head written by hand: version, call tag, id, body length.
fn head(version: u8, tag: u8, len: u32) -> Vec<u8> {
    let mut bytes = vec![version, tag];
    bytes.extend_from_slice(&7u32.to_le_bytes());
    bytes.extend_from_slice(&len.to_le_bytes());
    bytes
}

fn text(s: &[u8]) -> Vec<u8> {
    let mut bytes = (s.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(s);
    bytes
}

/// Law: each call's request and answer, and each named error, read back
/// as written, through the frame and its body.
#[test]
fn every_call_round_trips_its_request_its_answer_and_each_error() {
    for request in requests() {
        let call = request.call();
        let bytes = frame(call, request.encode().expect("encodes"));
        let read = Frame::decode(&bytes).expect("the frame reads");
        assert_eq!((read.call, read.id), (call, 9));
        assert_eq!(Request::decode(call, &read.body), Ok(request.clone()));
        let reply = Reply::Answer(answer(call));
        let body = reply.encode(call).expect("encodes");
        assert_eq!(Reply::decode(call, &body), Ok(reply));
        for error in ErrorName::ALL {
            let failure = Reply::Failure(error, format!("{} failed", call.name()));
            let body = failure.encode(call).expect("encodes");
            assert_eq!(Reply::decode(call, &body), Ok(failure));
        }
    }
}

/// Law: the channel has one version. A frame of any other is refused,
/// and nothing older is read.
#[test]
fn the_one_version_is_read_and_every_other_is_refused() {
    assert_eq!(VERSION, 1);
    let good = frame(Call::Head, Vec::new());
    assert!(Frame::decode(&good).is_ok());
    for version in (0..=u8::MAX).filter(|v| *v != VERSION) {
        let mut odd = good.clone();
        odd[0] = version;
        assert_eq!(Frame::decode(&odd), Err(Bad::Version), "version {version}");
        assert!(matches!(
            read_frame(&mut Cursor::new(odd)),
            Err(Broken::Bad(Bad::Version))
        ));
    }
}

/// Law: a call the channel does not carry is refused by its tag.
#[test]
fn a_call_the_channel_does_not_carry_is_refused() {
    for tag in Call::ALL.len() as u8..=u8::MAX {
        assert_eq!(
            Frame::decode(&head(VERSION, tag, 0)),
            Err(Bad::Call),
            "tag {tag}"
        );
    }
}

/// Law: every prefix of a whole frame is refused as truncated, by the
/// buffer's decoder and by the stream's reader; an empty stream is a
/// closed one.
#[test]
fn a_frame_cut_short_is_refused_at_every_length() {
    for whole in frames() {
        for cut in 0..whole.len() {
            assert_eq!(
                Frame::decode(&whole[..cut]),
                Err(Bad::Truncated),
                "cut at {cut} of {whole:?}"
            );
            let read = read_frame(&mut Cursor::new(whole[..cut].to_vec()));
            match (cut, read) {
                (0, Err(Broken::Closed)) => {}
                (_, Err(Broken::Bad(Bad::Truncated))) => {}
                (_, other) => panic!("cut at {cut}: {other:?}"),
            }
        }
        assert!(read_frame(&mut Cursor::new(whole.clone())).is_ok());
    }
}

/// Law: a byte past the shape of a frame, a request or an answer is
/// refused as trailing.
#[test]
fn bytes_past_the_shape_are_refused_as_trailing() {
    for whole in frames() {
        let mut long = whole.clone();
        long.push(0);
        assert_eq!(Frame::decode(&long), Err(Bad::Trailing));
    }
    for request in requests() {
        let call = request.call();
        let mut body = request.encode().expect("encodes");
        body.push(0);
        assert_eq!(Request::decode(call, &body), Err(Bad::Trailing), "{call:?}");
        let mut body = Reply::Answer(answer(call)).encode(call).expect("encodes");
        body.push(0);
        assert_eq!(Reply::decode(call, &body), Err(Bad::Trailing), "{call:?}");
    }
}

/// Law: a body length over the cap is refused from the head alone, and
/// the stream's reader reads not a byte of the body for it.
#[test]
fn a_body_over_the_cap_is_refused_before_a_byte_of_it() {
    let over = head(VERSION, 0, BODY_MAX as u32 + 1);
    assert_eq!(Frame::decode(&over), Err(Bad::TooLarge));
    let mut stream = Cursor::new(over.clone());
    assert!(matches!(
        read_frame(&mut stream),
        Err(Broken::Bad(Bad::TooLarge))
    ));
    assert_eq!(stream.position() as usize, HEADER_LEN);
    let huge = head(VERSION, 0, u32::MAX);
    assert_eq!(Frame::decode(&huge), Err(Bad::TooLarge));
    assert_eq!(
        Frame {
            call: Call::Show,
            id: 1,
            body: vec![0; BODY_MAX + 1],
        }
        .encode(),
        Err(Bad::TooLarge)
    );
}

/// A stream that answers a head claiming a large body and then a few
/// bytes, and counts what is read of it.
struct Trickle {
    bytes: Cursor<Vec<u8>>,
}

impl Read for Trickle {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let n = to.len().min(3);
        self.bytes.read(&mut to[..n])
    }
}

/// Law: the stream's reader takes a body as it comes, never holding a
/// buffer of the size its head claims: a head of the largest body with
/// three bytes behind it is truncated, not an allocation of the cap.
#[test]
fn a_stream_that_claims_the_cap_and_sends_little_is_truncated() {
    let mut bytes = head(VERSION, 2, BODY_MAX as u32);
    bytes.extend_from_slice(b"abc");
    let mut stream = Trickle {
        bytes: Cursor::new(bytes),
    };
    assert!(matches!(
        read_frame(&mut stream),
        Err(Broken::Bad(Bad::Truncated))
    ));
}

/// Law: a count or a length is checked against its cap and against the
/// bytes left before anything is taken or made for it.
#[test]
fn a_count_or_a_length_past_its_cap_or_the_bytes_left_is_refused() {
    // A tree of LIST_MAX entries in four bytes: more than the bytes hold.
    let mut body = vec![0u8];
    body.extend_from_slice(&(LIST_MAX as u32).to_le_bytes());
    assert_eq!(Reply::decode(Call::Tree, &body), Err(Bad::Truncated));
    // One past the cap of a listing, of the log, of the messages.
    for (call, count) in [
        (Call::Tree, LIST_MAX + 1),
        (Call::Status, LIST_MAX + 1),
        (Call::Files, LIST_MAX + 1),
        (Call::Log, LOG_MAX as usize + 1),
    ] {
        let mut body = vec![0u8];
        body.extend_from_slice(&(count as u32).to_le_bytes());
        assert_eq!(Reply::decode(call, &body), Err(Bad::TooLarge), "{call:?}");
    }
    let mut body = 100u32.to_le_bytes().to_vec();
    body.extend_from_slice(&(MESSAGES_MAX as u32 + 1).to_le_bytes());
    assert_eq!(Request::decode(Call::Chat, &body), Err(Bad::TooLarge));
    // A text over its cap, by its length alone.
    let mut body = vec![0u8];
    body.extend_from_slice(&(ANSWER_MAX as u32 + 1).to_le_bytes());
    assert_eq!(Reply::decode(Call::Show, &body), Err(Bad::TooLarge));
    let mut body = vec![0u8];
    body.extend_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(Reply::decode(Call::Diff, &body), Err(Bad::TooLarge));
    assert_eq!(
        Request::decode(Call::Show, &(4097u32).to_le_bytes()),
        Err(Bad::TooLarge)
    );
    // A length within its cap and past the bytes left.
    let mut body = vec![0u8];
    body.extend_from_slice(&1000u32.to_le_bytes());
    body.extend_from_slice(b"short");
    assert_eq!(Reply::decode(Call::Blob, &body), Err(Bad::Truncated));
    // A log entry's own list, past the bytes left.
    let mut body = vec![0u8];
    body.extend_from_slice(&1u32.to_le_bytes());
    body.extend_from_slice(&text(SHA.as_bytes()));
    body.extend_from_slice(&0u64.to_le_bytes());
    body.extend_from_slice(&text(b"a"));
    body.extend_from_slice(&text(b"s"));
    body.extend_from_slice(&(LIST_MAX as u32).to_le_bytes());
    body.extend_from_slice(&[0; 64]);
    assert_eq!(Reply::decode(Call::Log, &body), Err(Bad::Truncated));
}

/// Law: an argument a call does not take is refused at both ends: the
/// encoder will not write it, and a body written by hand that holds it
/// never reads. Options, ranges, reflogs, paths that leave the tree,
/// pathspec magic, control characters and hashes that are not hex.
#[test]
fn an_argument_of_no_shape_is_refused_at_both_ends() {
    let bad_revs = [
        "",
        "-x",
        "--output=/tmp/pwn",
        "a..b",
        "a...b",
        "HEAD@{1}",
        "HEAD:path",
        "a//b",
        "a b",
        "a\nb",
    ];
    for rev in bad_revs {
        let request = Request::Files { rev: rev.into() };
        assert_eq!(request.encode(), Err(Bad::Shape), "{rev:?}");
        assert_eq!(
            Request::decode(Call::Files, &text(rev.as_bytes())),
            Err(Bad::Shape),
            "{rev:?}"
        );
    }
    let long_rev = "a".repeat(256);
    assert_eq!(
        Request::Files { rev: long_rev }.encode(),
        Err(Bad::TooLarge)
    );
    let bad_paths = [
        "/etc/passwd",
        "../secret",
        "a/../b",
        "a/./b",
        "a//b",
        "a/",
        ":(exclude)src",
        ":(glob)**",
        ":!x",
        ":/x",
        "a\nb",
        "a\u{7f}b",
    ];
    for path in bad_paths {
        let request = Request::Show {
            rev: "HEAD".into(),
            path: path.into(),
        };
        assert_eq!(request.encode(), Err(Bad::Shape), "{path:?}");
        let mut body = text(b"HEAD");
        body.extend_from_slice(&text(path.as_bytes()));
        assert_eq!(
            Request::decode(Call::Show, &body),
            Err(Bad::Shape),
            "{path:?}"
        );
        let log = Request::Log {
            rev: "HEAD".into(),
            path: Some(path.into()),
            max: 1,
        };
        assert_eq!(log.encode(), Err(Bad::Shape), "{path:?}");
    }
    for sha in [
        "",
        "HEAD",
        &"A".repeat(40),
        &"a".repeat(39),
        &"a".repeat(41),
        &"g".repeat(40),
    ] {
        assert_eq!(
            Request::Blob { sha: sha.into() }.encode(),
            Err(Bad::Shape),
            "{sha:?}"
        );
        assert_eq!(
            Request::decode(Call::Blob, &text(sha.as_bytes())),
            Err(Bad::Shape)
        );
    }
    // A path that is not text, and a flag of the log's path that is
    // neither absent nor present.
    let mut body = text(b"HEAD");
    body.extend_from_slice(&text(&[0xff, 0xfe]));
    assert_eq!(Request::decode(Call::Show, &body), Err(Bad::Malformed));
    let mut body = text(b"HEAD");
    body.push(2);
    body.extend_from_slice(&1u32.to_le_bytes());
    assert_eq!(Request::decode(Call::Log, &body), Err(Bad::Malformed));
}

/// Law: `git.log` asks at most `LOG_MAX` commits: one more is refused at
/// both ends.
#[test]
fn a_log_over_its_cap_is_refused() {
    let at_cap = Request::Log {
        rev: "HEAD".into(),
        path: None,
        max: LOG_MAX,
    };
    assert!(at_cap.encode().is_ok());
    let over = Request::Log {
        rev: "HEAD".into(),
        path: None,
        max: LOG_MAX + 1,
    };
    assert_eq!(over.encode(), Err(Bad::TooLarge));
    let mut body = text(b"HEAD");
    body.push(0);
    body.extend_from_slice(&(LOG_MAX + 1).to_le_bytes());
    assert_eq!(Request::decode(Call::Log, &body), Err(Bad::TooLarge));
}

/// Law: the prompt is bounded: at most `MESSAGES_MAX` messages of at most
/// `PROMPT_MAX` bytes together, at least one message, and a token ask of
/// one to 16384.
#[test]
fn a_prompt_past_its_bounds_is_refused() {
    assert!(chat(MESSAGES_MAX, "x").check().is_ok());
    assert_eq!(chat(MESSAGES_MAX + 1, "x").check(), Err(Bad::TooLarge));
    assert_eq!(chat(0, "x").check(), Err(Bad::Shape));
    let mut none = chat(1, "x");
    none.max_tokens = 0;
    assert_eq!(none.check(), Err(Bad::Shape));
    // The token ask is bounded too: at the bound it reads, one over is
    // refused as a request of the wrong shape.
    let mut at_bound = chat(1, "x");
    at_bound.max_tokens = 16384;
    assert!(at_bound.check().is_ok());
    let mut over = chat(1, "x");
    over.max_tokens = 16385;
    assert_eq!(over.check(), Err(Bad::Shape));
    assert_eq!(Request::Chat(over).encode(), Err(Bad::Shape));
    // Each message under the cap, all of them over it.
    let half = "y".repeat(PROMPT_MAX / 2 + 1);
    let split = chat(2, &half);
    assert_eq!(split.check(), Err(Bad::TooLarge));
    assert_eq!(Request::Chat(split.clone()).encode(), Err(Bad::TooLarge));
    // The same, written by hand, never reads.
    let mut body = 10u32.to_le_bytes().to_vec();
    body.extend_from_slice(&2u32.to_le_bytes());
    for message in &split.messages {
        body.push(1);
        body.extend_from_slice(&text(message.content.as_bytes()));
    }
    assert_eq!(Request::decode(Call::Chat, &body), Err(Bad::TooLarge));
    let at_cap = chat(1, &"z".repeat(PROMPT_MAX));
    assert!(Request::Chat(at_cap).encode().is_ok());
    // A role the world does not name.
    let mut body = 10u32.to_le_bytes().to_vec();
    body.extend_from_slice(&1u32.to_le_bytes());
    body.push(3);
    body.extend_from_slice(&text(b"hi"));
    assert_eq!(Request::decode(Call::Chat, &body), Err(Bad::Malformed));
}

/// Law: an answer not of its call's shape is refused: the writer will not
/// write it, and bytes that hold it never read.
#[test]
fn an_answer_of_no_shape_is_refused() {
    assert_eq!(
        Reply::Answer(Answer::Bytes(vec![1])).encode(Call::Head),
        Err(Bad::Malformed)
    );
    assert_eq!(
        Reply::Answer(Answer::Text("not a hash".into())).encode(Call::Head),
        Err(Bad::Shape)
    );
    assert_eq!(
        Reply::Answer(Answer::Text("--orphan".into())).encode(Call::DefaultBranch),
        Err(Bad::Shape)
    );
    assert_eq!(
        Reply::Answer(Answer::Bytes(vec![0; ANSWER_MAX + 1])).encode(Call::Blob),
        Err(Bad::TooLarge)
    );
    for path in ["", "/abs", "../up", ":(top)x", "a\nb"] {
        let tree = Answer::Tree(vec![Entry {
            path: path.into(),
            kind: Kind::Blob,
            sha: SHA.into(),
        }]);
        assert_eq!(
            Reply::Answer(tree).encode(Call::Tree),
            Err(Bad::Shape),
            "{path:?}"
        );
        if !path.is_empty() {
            let mut body = vec![0u8];
            body.extend_from_slice(&1u32.to_le_bytes());
            body.extend_from_slice(&text(path.as_bytes()));
            assert_eq!(
                Reply::decode(Call::Files, &body),
                Err(Bad::Shape),
                "{path:?}"
            );
        }
    }
    let path = "p".repeat(TEXT_MAX + 1);
    assert_eq!(
        Reply::Answer(Answer::Paths(vec![path])).encode(Call::Files),
        Err(Bad::TooLarge)
    );
    // A yes that is neither, a kind past the three, an error tag past the
    // seven.
    assert_eq!(
        Reply::decode(Call::IsAncestor, &[0, 2]),
        Err(Bad::Malformed)
    );
    let mut body = vec![0u8];
    body.extend_from_slice(&1u32.to_le_bytes());
    body.push(3);
    body.extend_from_slice(&text(SHA.as_bytes()));
    body.extend_from_slice(&text(b"a"));
    assert_eq!(Reply::decode(Call::Tree, &body), Err(Bad::Malformed));
    let mut body = vec![8u8];
    body.extend_from_slice(&text(b"why"));
    assert_eq!(Reply::decode(Call::Head, &body), Err(Bad::Malformed));
    assert_eq!(Reply::decode(Call::Head, &[]), Err(Bad::Truncated));
}

/// Law: a reason over its cap is cut when it is written, on a character's
/// edge, and refused when bytes claim more.
#[test]
fn a_reason_over_its_cap_is_cut_when_written_and_refused_when_read() {
    let long = "é".repeat(REASON_MAX);
    let body = Reply::Failure(ErrorName::Refused, long)
        .encode(Call::Head)
        .expect("a cut reason encodes");
    match Reply::decode(Call::Head, &body) {
        Ok(Reply::Failure(ErrorName::Refused, reason)) => {
            assert!(reason.len() <= REASON_MAX && reason.len() > REASON_MAX - 2)
        }
        other => panic!("{other:?}"),
    }
    let mut body = vec![2u8];
    body.extend_from_slice(&(REASON_MAX as u32 + 1).to_le_bytes());
    assert_eq!(Reply::decode(Call::Head, &body), Err(Bad::TooLarge));
}

/// The two ends of a served stream: the requests to read, and what was
/// written back.
struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl Read for Duplex {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.input.read(to)
    }
}

impl Write for Duplex {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn served(
    input: Vec<u8>,
    respond: impl FnMut(&Request) -> Reply,
) -> (Result<(), Broken>, Vec<Frame>) {
    let mut duplex = Duplex {
        input: Cursor::new(input),
        output: Vec::new(),
    };
    let ended = serve(&mut duplex, respond);
    let mut answers = Vec::new();
    let mut out = Cursor::new(duplex.output);
    while let Ok(frame) = read_frame(&mut out) {
        answers.push(frame);
    }
    (ended, answers)
}

/// Law: core's end answers each request with its id, in order. A request
/// of no shape is answered `refused` and its responder never runs; an
/// answer over a cap is answered `too-large`, one not of the call's
/// shape `unavailable`; a frame that is not one ends the stream with
/// nothing written for it.
#[test]
fn the_core_end_answers_each_request_and_refuses_one_of_no_shape_unrun() {
    let mut input = Vec::new();
    input.extend(frame(Call::Head, Vec::new()));
    let mut planted = text(b"HEAD");
    planted.extend_from_slice(&text(b":(exclude)x"));
    input.extend(frame(Call::Show, planted));
    input.extend(frame(
        Call::Blob,
        Request::Blob { sha: SHA.into() }.encode().unwrap(),
    ));
    input.extend(frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    ));
    input.extend(head(VERSION + 1, 0, 0));
    input.extend(frame(Call::Head, Vec::new()));
    let mut ran = Vec::new();
    let (ended, answers) = served(input, |request| {
        ran.push(request.call());
        match request {
            Request::Head => Reply::Answer(Answer::Text(SHA.into())),
            Request::Blob { .. } => Reply::Answer(Answer::Bytes(vec![0; ANSWER_MAX + 1])),
            _ => Reply::Answer(Answer::Yes(true)),
        }
    });
    assert!(matches!(ended, Err(Broken::Bad(Bad::Version))), "{ended:?}");
    assert_eq!(
        ran,
        [Call::Head, Call::Blob, Call::Files],
        "the planted path ran"
    );
    let replies: Vec<Reply> = answers
        .iter()
        .map(|f| Reply::decode(f.call, &f.body).expect("an answer of the channel"))
        .collect();
    assert_eq!(answers.len(), 4, "a frame past the bad one was answered");
    assert!(answers.iter().all(|f| f.id == 9));
    assert_eq!(replies[0], Reply::Answer(Answer::Text(SHA.into())));
    let names: Vec<Option<ErrorName>> = replies
        .iter()
        .map(|r| match r {
            Reply::Failure(error, _) => Some(*error),
            Reply::Answer(_) => None,
        })
        .collect();
    assert_eq!(
        names,
        [
            None,
            Some(ErrorName::Refused),
            Some(ErrorName::TooLarge),
            Some(ErrorName::Unavailable)
        ]
    );
}

/// Law: the calls are the world's `git.*` and `model.chat` rows, and the
/// named errors are the world's seven, in its order
/// (`api/wit/functions.txt`, `api/wit/plugin.wit`).
#[test]
fn the_calls_and_the_errors_are_the_worlds() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/wit/");
    let functions = std::fs::read_to_string(format!("{root}functions.txt")).expect("the list");
    let rows: Vec<&str> = functions
        .lines()
        .filter(|l| l.starts_with("git.") || l.starts_with("model."))
        .collect();
    let names: Vec<&str> = Call::ALL.iter().map(|c| c.name()).collect();
    assert_eq!(names, rows);
    for row in rows {
        assert_eq!(Call::from_name(row).map(|c| c.name()), Some(row));
    }
    assert_eq!(Call::from_name("fs.read"), None);
    let wit = std::fs::read_to_string(format!("{root}plugin.wit")).expect("the world");
    let variant = wit
        .split("variant error {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .expect("the error variant");
    let cases: Vec<&str> = variant
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("///") && l.contains('('))
        .filter_map(|l| l.split('(').next())
        .collect();
    let errors: Vec<&str> = ErrorName::ALL.iter().map(|e| e.name()).collect();
    assert_eq!(errors, cases);
}

/// A clock the law steps: every read of the stream past it advances it
/// by `step`, as a peer that dribbles bytes over the socket does. The
/// loop asks it the time without moving it.
#[derive(Clone)]
struct Clock {
    base: Instant,
    nanos: Rc<Cell<u64>>,
    step: u64,
}

impl Clock {
    fn stepping(step: Duration) -> Clock {
        Clock {
            base: Instant::now(),
            nanos: Rc::new(Cell::new(0)),
            step: step.as_nanos() as u64,
        }
    }

    fn tick(&self) {
        self.nanos.set(self.nanos.get() + self.step);
    }

    fn now(&self) -> Instant {
        self.base + Duration::from_nanos(self.nanos.get())
    }
}

/// The granted end served over an in memory stream, on a clock that
/// never moves: the answers it wrote back, and the calls its responder
/// saw.
fn granted(
    input: Vec<u8>,
    allowed: &Allowed,
    day: &DayBook,
    limits: &Limits,
    mut respond: impl FnMut(&Request) -> Reply,
) -> (Result<(), Broken>, Vec<Reply>, Vec<Call>) {
    let mut duplex = Duplex {
        input: Cursor::new(input),
        output: Vec::new(),
    };
    let base = Instant::now();
    let mut ran = Vec::new();
    let ended = serve_granted_on(
        &mut duplex,
        allowed,
        "calc",
        day,
        limits,
        ServeDriver::new(Ticker::new(move || base, |_| {}), |_| None),
        |request| {
            ran.push(request.call());
            respond(request)
        },
    );
    (ended, replies_of(&duplex.output), ran)
}

/// The answers a served stream wrote back, in order.
fn replies_of(output: &[u8]) -> Vec<Reply> {
    let mut out = Cursor::new(output.to_vec());
    let mut replies = Vec::new();
    while let Ok(frame) = read_frame(&mut out) {
        replies.push(Reply::decode(frame.call, &frame.body).expect("an answer of the channel"));
    }
    replies
}

fn is_failure(reply: &Reply, want: ErrorName) -> bool {
    matches!(reply, Reply::Failure(error, _) if *error == want)
}

/// The day book of a law, on a home of its own, on the real clock as
/// the served loop keeps it.
fn book(name: &str) -> (TestDir, DayBook) {
    let d = TestDir::new(name);
    let h = Home::new(d.path());
    std::fs::create_dir_all(h.state_dir()).expect("the state dir");
    let day = DayBook::open(&h);
    (d, day)
}

fn chat_asking(max_tokens: u32) -> Chat {
    Chat {
        messages: vec![Message {
            role: Role::User,
            content: "hi".into(),
        }],
        max_tokens,
    }
}

fn chat_reply(tokens: u32) -> Reply {
    Reply::Answer(Answer::Chat(ChatAnswer {
        text: "the text".into(),
        tokens,
    }))
}

/// The limits of a run's socket, with room for the law's frames:
/// only the value a law stands at is cut down.
fn roomy() -> Limits {
    Limits {
        frame_deadline: Duration::from_secs(10),
        frames_per_sec: 1000,
        frames_max: 10000,
        read_max: 256 << 20,
    }
}

/// Law: core's served end re-checks the run's grants at every frame: a
/// `model.chat` of a run with no `model:` grant is refused not granted,
/// its responder never runs, and the refusal reaches the peer as
/// `not-granted`.
#[test]
fn the_core_side_refuses_a_chat_the_run_was_not_granted() {
    let (_d, day) = book("grant-chat");
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let input = frame(Call::Chat, Request::Chat(chat_asking(50)).encode().unwrap());
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |_| chat_reply(1));
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert!(ran.is_empty(), "the refused chat reached the responder");
    assert_eq!(replies.len(), 1);
    assert!(
        is_failure(&replies[0], ErrorName::NotGranted),
        "{:?}",
        replies[0]
    );
}

/// Law: a `git.*` call of a run with neither `product` nor `history` is
/// refused not granted at the frame: `not-granted`, and its responder
/// never runs.
#[test]
fn the_core_side_refuses_git_without_product_or_history() {
    let (_d, day) = book("grant-git");
    let allowed = Allowed {
        git: false,
        tokens: Some(100),
    };
    let mut input = Vec::new();
    input.extend(frame(Call::Head, Vec::new()));
    input.extend(frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    ));
    input.extend(frame(
        Call::Tree,
        Request::Tree {
            rev: "HEAD".into(),
            path: String::new(),
        }
        .encode()
        .unwrap(),
    ));
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |request| {
        Reply::Answer(answer(request.call()))
    });
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert!(ran.is_empty(), "a refused git call reached the responder");
    assert_eq!(replies.len(), 3);
    assert!(
        replies.iter().all(|r| is_failure(r, ErrorName::NotGranted)),
        "{replies:?}"
    );
}

/// Law: a `model.chat` whose token ask is past the run's `model:` grant
/// is refused `budget` before the responder sees it, and so is one past
/// what the run has left of core's own tally of that grant: two chats of
/// 60 of a grant of 100 answer once and refuse the second, while two
/// chats whose answers spend only 10 each both pass.
#[test]
fn the_core_side_refuses_max_tokens_past_the_run_grant() {
    let allowed = Allowed {
        git: true,
        tokens: Some(100),
    };
    let over = frame(
        Call::Chat,
        Request::Chat(chat_asking(101)).encode().unwrap(),
    );
    let (_d, day) = book("grant-ask");
    let (ended, replies, ran) = granted(over, &allowed, &day, &roomy(), |_| chat_reply(1));
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert!(ran.is_empty(), "the overspent ask reached the responder");
    assert_eq!(replies.len(), 1);
    assert!(
        is_failure(&replies[0], ErrorName::Budget),
        "{:?}",
        replies[0]
    );

    // Two chats in flight against core's own tally: the first spends its
    // answer whole, and the second ask no longer fits the grant.
    let two = {
        let mut input = Vec::new();
        for _ in 0..2 {
            input.extend(frame(
                Call::Chat,
                Request::Chat(chat_asking(60)).encode().unwrap(),
            ));
        }
        input
    };
    let (_d, day) = book("grant-tally");
    let (ended, replies, ran) = granted(two.clone(), &allowed, &day, &roomy(), |_| chat_reply(60));
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran, [Call::Chat], "the second chat ran");
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0], chat_reply(60));
    assert!(
        is_failure(&replies[1], ErrorName::Budget),
        "{:?}",
        replies[1]
    );

    // The same two chats when their answers only spend 10 tokens each
    // fit the tally together.
    let (_d, day) = book("grant-tally-twice");
    let (ended, replies, ran) = granted(two, &allowed, &day, &roomy(), |_| chat_reply(10));
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran, [Call::Chat, Call::Chat]);
    assert_eq!(replies, [chat_reply(10), chat_reply(10)]);
}

/// The chat of a law with a prompt of `bytes` plain bytes and an ask:
/// the prompt's tokens are its bytes over three, rounded up.
fn chat_holding(bytes: usize, max_tokens: u32) -> Chat {
    Chat {
        messages: vec![Message {
            role: Role::User,
            content: "x".repeat(bytes),
        }],
        max_tokens,
    }
}

/// Law: a chat is counted as the call holds it, not by its ask alone:
/// the prompt's tokens beside the ask. A chat whose `max_tokens` fits
/// the run's grant but whose prompt beside the ask does not is refused
/// `budget` before the responder sees it, and the refusal names the
/// held figure.
#[test]
fn a_chat_past_the_grant_on_its_prompt_is_refused_unrun() {
    let allowed = Allowed {
        git: true,
        tokens: Some(100),
    };
    // 90 asked fits a grant of 100; 33 bytes are 11 tokens of prompt, so
    // the call holds 101 and does not fit.
    let input = frame(
        Call::Chat,
        Request::Chat(chat_holding(33, 90)).encode().unwrap(),
    );
    let (_d, day) = book("grant-hold");
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |_| chat_reply(1));
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert!(
        ran.is_empty(),
        "a chat past the grant on its prompt reached the responder"
    );
    assert_eq!(replies.len(), 1);
    assert!(
        is_failure(&replies[0], ErrorName::Budget),
        "{:?}",
        replies[0]
    );
    match &replies[0] {
        Reply::Failure(_, why) => {
            assert!(why.contains("101"), "the refusal hides the figure: {why}")
        }
        other => panic!("{other:?}"),
    }
}

/// Law: a chat that fits is reserved on the plugin's day at the whole
/// held figure, the prompt's tokens beside the ask: while the call runs,
/// the day already holds the prompt and not the ask alone.
#[test]
fn a_chat_is_held_on_the_day_at_prompt_beside_ask() {
    let allowed = Allowed {
        git: true,
        tokens: Some(1000),
    };
    // 30 asked beside a prompt of 5 bytes: 2 tokens, so the day holds 32
    // while the call runs and would hold 30 on the ask alone.
    let input = frame(
        Call::Chat,
        Request::Chat(chat_holding(5, 30)).encode().unwrap(),
    );
    let held_while = Cell::new(u64::MAX);
    let (_d, day) = book("hold-day");
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |_| {
        held_while.set(day.spent_today("calc", crate::moment()));
        chat_reply(5)
    });
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran, [Call::Chat]);
    assert_eq!(replies, [chat_reply(5)]);
    assert_eq!(
        held_while.get(),
        32,
        "the day held the ask alone, not the prompt beside it"
    );
    assert_eq!(
        day.spent_today("calc", crate::moment()),
        5,
        "the settled hold left a charge of its own"
    );
}

/// Law: two chats whose holds together pass what the run has left of its
/// grant refuse the second: the tally counts the held figures, so two
/// chats whose asks fit together but whose prompts beside the asks do
/// not answer once and refuse the second.
#[test]
fn two_chats_whose_holds_pass_the_tally_refuse_the_second() {
    let allowed = Allowed {
        git: true,
        tokens: Some(200),
    };
    // 10 asked beside a prompt of 300 bytes: 100 tokens, so each chat
    // holds 110. The asks of 20 together fit 200; the holds of 220 do
    // not, so the second is refused once the first has spent 110.
    let one = frame(
        Call::Chat,
        Request::Chat(chat_holding(300, 10)).encode().unwrap(),
    );
    let mut input = Vec::new();
    input.extend(one.clone());
    input.extend(one);
    let (_d, day) = book("tally-holds");
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |_| chat_reply(110));
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran, [Call::Chat], "the second chat ran");
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0], chat_reply(110));
    assert!(
        is_failure(&replies[1], ErrorName::Budget),
        "{:?}",
        replies[1]
    );
}

/// Law: a chat whose call failed after it may have reached the model
/// keeps its whole hold: a responder that answers `timeout`, or
/// `unavailable` after the send, leaves the day and the run's tally
/// charged the figure the checks held, the prompt's tokens beside the
/// ask, as an answer with no usage figures already keeps all of it.
#[test]
fn a_failure_after_the_call_keeps_the_whole_hold() {
    for error in [ErrorName::Timeout, ErrorName::Unavailable] {
        let allowed = Allowed {
            git: true,
            tokens: Some(100),
        };
        // A prompt of 8 bytes: 3 tokens, beside the ask of 60: each chat
        // holds 63. The first keeps its 63 when it fails, so the second
        // of the same 63 no longer fits the tally of 100.
        let one = frame(
            Call::Chat,
            Request::Chat(chat_holding(8, 60)).encode().unwrap(),
        );
        let mut input = Vec::new();
        input.extend(one.clone());
        input.extend(one);
        let (_d, day) = book("hold-kept");
        let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |_| {
            Reply::Failure(error, "model.chat: the model did not answer".to_string())
        });
        assert!(matches!(ended, Ok(())), "{ended:?}");
        assert_eq!(
            ran,
            [Call::Chat],
            "{error:?}: the second chat ran after the first kept its hold"
        );
        assert!(is_failure(&replies[0], error), "{:?}", replies[0]);
        assert!(
            is_failure(&replies[1], ErrorName::Budget),
            "{:?}",
            replies[1]
        );
        assert_eq!(
            day.spent_today("calc", crate::moment()),
            63,
            "{error:?}: the failed call gave its hold back"
        );
    }
}

/// Law: a refusal the pre-send check answers, before anything of the
/// call may have reached the model, spends none of the run's tokens on
/// core's side: the responder never runs, the day keeps none of the
/// hold, and the tally gives the whole figure back.
#[test]
fn a_pre_send_refusal_spends_nothing_of_the_run() {
    let allowed = Allowed {
        git: true,
        tokens: Some(100),
    };
    // A prompt of 8 bytes: 3 tokens, beside the ask of 60: each chat
    // holds 63 of the 100. The second reaching the pre-send check at
    // all says the first gave its 63 back to the tally.
    let one = frame(
        Call::Chat,
        Request::Chat(chat_holding(8, 60)).encode().unwrap(),
    );
    let mut input = Vec::new();
    input.extend(one.clone());
    input.extend(one);
    let (_d, day) = book("pre-send");
    let mut duplex = Duplex {
        input: Cursor::new(input),
        output: Vec::new(),
    };
    let base = Instant::now();
    let ran = Cell::new(0usize);
    let ended = serve_granted_on(
        &mut duplex,
        &allowed,
        "calc",
        &day,
        &roomy(),
        ServeDriver::new(Ticker::new(move || base, |_| {}), |_| {
            Some(Reply::Failure(
                ErrorName::Unavailable,
                "model.chat: the instance's model endpoint is not its own".to_string(),
            ))
        }),
        |_| {
            ran.set(ran.get() + 1);
            chat_reply(1)
        },
    );
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran.get(), 0, "a chat the check refused ran");
    let replies = replies_of(&duplex.output);
    assert_eq!(replies.len(), 2);
    for reply in &replies {
        assert!(is_failure(reply, ErrorName::Unavailable), "{reply:?}");
    }
    assert_eq!(
        day.spent_today("calc", crate::moment()),
        0,
        "a refusal before the model spent the day"
    );
}

/// Law: the hold keys of one process never meet: each served chat takes
/// a fresh one, so two served sockets cannot reserve under one key.
#[test]
fn served_hold_keys_are_always_fresh() {
    let first = next_key();
    let second = next_key();
    assert_ne!(first, second, "one key stood twice in this process");
    assert_eq!(
        first >> 32,
        u64::from(std::process::id()),
        "the key does not name this process"
    );
}

/// Law: a frame's deadline runs from its first byte to its last, over a
/// real socket with the real arm: a peer that writes the first byte,
/// waits, writes more, waits again and writes the last byte is cut as
/// slow and its frame never reaches the responder, though no single
/// wait passes the deadline. The frame sent whole well inside the
/// deadline is answered. The timings are loose on purpose: the law
/// asserts the cut, never its instant. The peer first has a whole
/// frame answered and is then held open until the served end has
/// returned: the dribble starts while the served end stands waiting on
/// its read, and only the deadline can end the stream, never a close.
#[test]
fn the_frame_deadline_cuts_a_frame_dribbled_past_its_last_byte() {
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let limits = Limits {
        frame_deadline: Duration::from_millis(300),
        ..roomy()
    };
    let whole = frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    );
    // The dribbling peer: the first byte, a wait, the middle, a wait,
    // the last byte. Each wait stands inside the 300 ms deadline; the
    // frame does not.
    let (mut peer, served) = UnixStream::pair().expect("a socket pair");
    let dribbled = whole.clone();
    let (hold, keep) = mpsc::channel::<()>();
    let hand = frame(Call::Head, Vec::new());
    // The writer first has a whole frame answered: that answer says the
    // served end is back to waiting on the next frame, so the deadline
    // runs from the dribble's first byte however these threads are
    // scheduled. The writer then holds the peer open until the served
    // end has put its end down: only the deadline can end the stream.
    let writer = std::thread::spawn(move || {
        peer.set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a wait on the handshake answer");
        peer.write_all(&hand).expect("the handshake goes");
        match read_frame(&mut peer) {
            Ok(got) => assert_eq!((got.call, got.id), (Call::Head, 9)),
            Err(e) => panic!("the served end never answered the handshake: {e:?}"),
        }
        let (first, rest) = dribbled.split_at(1);
        let (middle, last) = rest.split_at(rest.len() - 1);
        let _ = peer.write_all(first);
        std::thread::sleep(Duration::from_millis(250));
        let _ = peer.write_all(middle);
        std::thread::sleep(Duration::from_millis(250));
        let _ = peer.write_all(last);
        let _ = keep.recv();
    });
    let (_d, day) = book("frame-deadline");
    let mut served = served;
    let ran = Cell::new(0usize);
    let ended = serve_granted(
        &mut served,
        &allowed,
        "calc",
        &day,
        &limits,
        |_| None,
        |request| {
            if matches!(request, Request::Files { .. }) {
                ran.set(ran.get() + 1);
            }
            match request {
                Request::Head => Reply::Answer(Answer::Text(SHA.into())),
                _ => Reply::Answer(Answer::Paths(vec!["a.md".into()])),
            }
        },
    );
    // The served end has returned: the writer may let the peer go.
    drop(hold);
    writer.join().expect("the writer ends");
    match ended {
        Err(Broken::Io(e)) => assert_eq!(
            (e.kind(), e.to_string().as_str()),
            (io::ErrorKind::TimedOut, "slow")
        ),
        other => panic!("the dribbling peer was not cut: {other:?}"),
    }
    assert_eq!(ran.get(), 0, "the slow frame reached the responder");

    // The frame sent whole, well inside the deadline, is answered.
    let (mut peer, served) = UnixStream::pair().expect("a socket pair");
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a wait on the answer");
    let answer = std::thread::spawn(move || {
        peer.write_all(&whole).expect("the whole frame goes");
        peer.shutdown(std::net::Shutdown::Write)
            .expect("the peer stops writing");
        match read_frame(&mut peer) {
            Ok(frame) => frame.body,
            Err(e) => panic!("the whole frame was not answered: {e:?}"),
        }
    });
    let (_d, day) = book("frame-whole");
    let mut served = served;
    let ended = serve_granted(
        &mut served,
        &allowed,
        "calc",
        &day,
        &limits,
        |_| None,
        |_| Reply::Answer(Answer::Paths(vec!["a.md".into()])),
    );
    let answer = answer.join().expect("the reader ends");
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(
        Reply::decode(Call::Files, &answer),
        Ok(Reply::Answer(Answer::Paths(vec!["a.md".into()])))
    );
}

/// Law: the reply to a frame that arrived inside its deadline is
/// written under the whole deadline, not under what the frame's last
/// read left: a peer that sends the first byte, waits most of a second
/// deadline, sends the rest, and starts reading 500 ms later receives
/// an answer of about 800 KB whole. An answer bigger than the socket
/// buffer cannot survive a write armed with the two hundred or so
/// milliseconds such a frame leaves, so this law stands red while the
/// write takes the frame's left time. Over a real socket with the real
/// arm; the timings are loose on purpose.
#[test]
fn the_answer_to_a_late_frame_is_written_under_the_whole_deadline() {
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let limits = Limits {
        frame_deadline: Duration::from_secs(1),
        ..roomy()
    };
    let whole = frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    );
    let paths: Vec<String> = (0..8000)
        .map(|at| format!("dir{at:05}/{}", "x".repeat(94)))
        .collect();
    let answer = Reply::Answer(Answer::Paths(paths));
    let want = answer.clone();
    let (mut peer, served) = UnixStream::pair().expect("a socket pair");
    let (_d, day) = book("late-answer");
    let (done, received) = mpsc::channel();
    let served = std::thread::spawn(move || {
        let mut served = served;
        let ended = serve_granted(
            &mut served,
            &allowed,
            "calc",
            &day,
            &limits,
            |_| None,
            |_| answer.clone(),
        );
        let _ = done.send(ended);
    });
    peer.write_all(&whole[..1]).expect("the first byte goes");
    std::thread::sleep(Duration::from_millis(800));
    peer.write_all(&whole[1..]).expect("the rest goes");
    std::thread::sleep(Duration::from_millis(500));
    peer.set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a wait on the answer");
    let got = read_frame(&mut peer);
    peer.shutdown(std::net::Shutdown::Write)
        .expect("the peer stops writing");
    let ended = received.recv().expect("the served end reports");
    let _ = served.join();
    let body = match got {
        Ok(frame) => frame.body,
        Err(e) => panic!("the late answer did not come back whole: {e:?}"),
    };
    assert_eq!(Reply::decode(Call::Files, &body), Ok(want));
    assert!(matches!(ended, Ok(())), "the served end failed: {ended:?}");
}

/// Law: the read of a frame is armed before it starts with only the
/// time the deadline has left, and that re-arm is what holds it: a peer
/// writes the first byte, one more byte sixty percent into the deadline,
/// and then says nothing, and the cut comes before the deadline plus a
/// grace of 150 ms. Without the re-arm every blocked read waits the
/// whole deadline afresh from its own start, the second byte lands
/// inside its first wait, and the silence past it is cut a further whole
/// deadline later: this law stands red then. The cut frame never reaches
/// the responder. Real socket, real arm; the law asserts the cut and its
/// neighbourhood, never the instant.
#[test]
fn a_peer_silent_after_the_first_byte_is_cut_at_the_deadline() {
    use std::os::unix::net::UnixStream;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc};
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let deadline = Duration::from_millis(500);
    let limits = Limits {
        frame_deadline: deadline,
        ..roomy()
    };
    let whole = frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    );
    let (peer, served) = UnixStream::pair().expect("a socket pair");
    let (_d, day) = book("first-byte-silent");
    let ran = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&ran);
    let (done, received) = mpsc::channel();
    let served = std::thread::spawn(move || {
        let mut served = served;
        let ended = serve_granted(
            &mut served,
            &allowed,
            "calc",
            &day,
            &limits,
            |_| None,
            |_| {
                counted.fetch_add(1, Ordering::Relaxed);
                Reply::Answer(Answer::Paths(vec!["a.md".into()]))
            },
        );
        let _ = done.send(ended);
    });
    let mut peer = peer;
    peer.write_all(b"\0").expect("the first byte goes");
    let since = Instant::now();
    std::thread::sleep(Duration::from_millis(300));
    peer.write_all(&whole[1..2]).expect("one more byte goes");
    let ended = match received.recv_timeout(deadline + Duration::from_secs(5)) {
        Ok(ended) => ended,
        Err(_) => {
            drop(peer);
            let _ = served.join();
            panic!("the silent peer was never cut: the frame outlived its deadline");
        }
    };
    let cut = since.elapsed();
    match &ended {
        Err(Broken::Io(e)) => assert_eq!(
            (e.kind(), e.to_string().as_str()),
            (io::ErrorKind::TimedOut, "slow")
        ),
        other => panic!("the silent peer was not cut as slow: {other:?}"),
    }
    assert!(
        cut > deadline / 2 && cut < deadline + Duration::from_millis(150),
        "the cut came at {cut:?}, not at about the deadline"
    );
    assert_eq!(
        ran.load(Ordering::Relaxed),
        0,
        "the cut frame reached the responder"
    );
    drop(peer);
    let _ = served.join();
}

/// A stream that hands out at most three bytes at a time and steps the
/// shared clock on its first `steps` reads, then holds the clock still:
/// the peer that dribbles the frame out and stops the clock beside its
/// last byte, so that read starts with the deadline spent whole.
struct LastByte {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
    clock: Clock,
    steps: usize,
}

impl Read for LastByte {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        if self.steps > 0 {
            self.clock.tick();
            self.steps -= 1;
        }
        let n = to.len().min(3);
        self.input.read(&mut to[..n])
    }
}

impl Write for LastByte {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Law: a left of nothing counts as past the deadline: the read that
/// starts with the clock standing at exactly the frame deadline since
/// the frame's first byte cuts the frame as slow before it touches the
/// stream, and the frame is never answered. The test ticker stands for
/// the socket: its clock steps by a fixed slice on every read but the
/// last, which stands still, so one read starts with the deadline spent
/// whole while the age check after that read, which only rules a passed
/// deadline, lets it stand. Deleting the zero-left cut lets that read
/// deliver its bytes, the frame comes whole, and this law stands red.
#[test]
fn a_frame_due_exactly_at_a_read_is_cut_before_that_read() {
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let whole = frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    );
    let step = Duration::from_millis(250);
    // The frame costs one read per slice of three: four for the head,
    // as many for the body. Every read but the last steps the clock, so
    // the last starts one step short of all of them and the first byte
    // was read after the first step: the deadline equals what is spent
    // at it, exactly.
    let reads = HEADER_LEN.div_ceil(3) + (whole.len() - HEADER_LEN).div_ceil(3);
    let deadline = step * (reads as u32 - 2);
    let limits = Limits {
        frame_deadline: deadline,
        ..roomy()
    };
    let clock = Clock::stepping(step);
    let mut dribbled = LastByte {
        input: Cursor::new(whole),
        output: Vec::new(),
        clock: clock.clone(),
        steps: reads - 1,
    };
    let (_d, day) = book("zero-left");
    let ran = Cell::new(0usize);
    let ended = serve_granted_on(
        &mut dribbled,
        &allowed,
        "calc",
        &day,
        &limits,
        ServeDriver::new(Ticker::new(move || clock.now(), |_| {}), |_| None),
        |_| {
            ran.set(ran.get() + 1);
            Reply::Answer(Answer::Paths(vec!["a.md".into()]))
        },
    );
    match ended {
        Err(Broken::Io(e)) => assert_eq!(
            (e.kind(), e.to_string().as_str()),
            (io::ErrorKind::TimedOut, "slow")
        ),
        other => panic!("the frame due at a read was not cut: {other:?}"),
    }
    assert_eq!(
        ran.get(),
        0,
        "a frame cut before its last read reached the responder"
    );
    assert!(dribbled.output.is_empty(), "the cut frame was answered");
}

/// Law: the age check after a read rules too: a frame whose last byte
/// lands with the deadline already passed is cut as slow and never
/// answered, so a frame is not let through by a read that returned
/// while the clock ran past the deadline beside it. The test clock
/// stands for the socket here: a real socket cannot make one read
/// return past its own armed timeout.
#[test]
fn a_frame_whose_last_byte_lands_past_the_deadline_is_cut_not_answered() {
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let limits = Limits {
        frame_deadline: Duration::from_millis(2200),
        ..roomy()
    };
    let whole = frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    );
    let clock = Clock::stepping(Duration::from_millis(400));
    let mut stalled = Stalled {
        input: Cursor::new(whole),
        output: Vec::new(),
        clock: clock.clone(),
    };
    let (_d, day) = book("last-byte-late");
    let ran = Cell::new(0usize);
    let ended = serve_granted_on(
        &mut stalled,
        &allowed,
        "calc",
        &day,
        &limits,
        ServeDriver::new(Ticker::new(move || clock.now(), |_| {}), |_| None),
        |_| {
            ran.set(ran.get() + 1);
            Reply::Answer(Answer::Paths(vec!["a.md".into()]))
        },
    );
    match ended {
        Err(Broken::Io(e)) => assert_eq!(
            (e.kind(), e.to_string().as_str()),
            (io::ErrorKind::TimedOut, "slow")
        ),
        other => panic!("the late frame was not cut: {other:?}"),
    }
    assert_eq!(
        ran.get(),
        0,
        "a frame past its deadline reached the responder"
    );
    assert!(stalled.output.is_empty(), "the late frame was answered");
}

/// Law: core keeps its own read pool for the run: git answers are
/// charged to it as they go, an answer past the pool is refused
/// `budget` and never reaches the peer, and a pool once spent answers
/// `budget` for every later answer.
#[test]
fn the_core_side_keeps_its_own_read_pool() {
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let limits = Limits {
        read_max: 10,
        ..roomy()
    };
    let mut input = Vec::new();
    let show = Request::Show {
        rev: "HEAD".into(),
        path: "a.md".into(),
    }
    .encode()
    .unwrap();
    for _ in 0..3 {
        input.extend(frame(Call::Show, show.clone()));
    }
    let (_d, day) = book("read-pool");
    let (ended, replies, ran) = granted(input, &allowed, &day, &limits, |_| {
        Reply::Answer(Answer::Bytes(vec![0; 6]))
    });
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran.len(), 3, "a refused answer skipped its responder");
    assert_eq!(replies[0], Reply::Answer(Answer::Bytes(vec![0; 6])));
    assert!(
        is_failure(&replies[1], ErrorName::Budget),
        "{:?}",
        replies[1]
    );
    assert!(
        is_failure(&replies[2], ErrorName::Budget),
        "the pool reopened"
    );
}

/// A stream that hands out at most three bytes at a time and steps the
/// shared clock on every read: the peer that stops talking.
struct Stalled {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
    clock: Clock,
}

impl Read for Stalled {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.clock.tick();
        let n = to.len().min(3);
        self.input.read(&mut to[..n])
    }
}

impl Write for Stalled {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Law: a peer is cut, and the cut ends the stream with a named refusal
/// the operator reads as an unavailable channel: a frame whose bytes
/// stop past the deadline of one frame, a burst past the frames a
/// second, and a socket past its frames in all. The cut frame is never
/// answered.
#[test]
fn a_slow_or_flooding_peer_is_cut() {
    // A frame whose bytes stop: the deadline runs from the first byte
    // to the last, and a stalled peer is cut part way through it.
    let allowed = Allowed {
        git: true,
        tokens: None,
    };
    let limits = Limits {
        frame_deadline: Duration::from_secs(1),
        ..roomy()
    };
    let whole = {
        let mut bytes = frame(
            Call::Show,
            Request::Show {
                rev: "HEAD".into(),
                path: "a.md".into(),
            }
            .encode()
            .unwrap(),
        );
        bytes.extend(frame(Call::Head, Vec::new()));
        bytes
    };
    let clock = Clock::stepping(Duration::from_millis(400));
    let mut stalled = Stalled {
        input: Cursor::new(whole),
        output: Vec::new(),
        clock: clock.clone(),
    };
    let (_d, day) = book("stalled");
    let ran = Cell::new(0usize);
    let ended = serve_granted_on(
        &mut stalled,
        &allowed,
        "calc",
        &day,
        &limits,
        ServeDriver::new(Ticker::new(move || clock.now(), |_| {}), |_| None),
        |_| {
            ran.set(ran.get() + 1);
            Reply::Answer(Answer::Yes(true))
        },
    );
    match ended {
        Err(Broken::Io(e)) => assert_eq!(
            (e.kind(), e.to_string().as_str()),
            (io::ErrorKind::TimedOut, "slow")
        ),
        other => panic!("a stalled peer was not cut: {other:?}"),
    }
    assert_eq!(ran.get(), 0, "the stalled frame reached the responder");
    assert!(stalled.output.is_empty(), "the stalled frame was answered");

    // A burst past the frames a second: the ones past the rate are cut,
    // unanswered, and the socket ends.
    let mut burst = Vec::new();
    for _ in 0..6 {
        burst.extend(frame(Call::Head, Vec::new()));
    }
    let limits = Limits {
        frames_per_sec: 3,
        ..roomy()
    };
    let (_d, day) = book("burst");
    let (ended, replies, ran) = granted(burst.clone(), &allowed, &day, &limits, |_| {
        Reply::Answer(Answer::Text(SHA.into()))
    });
    match ended {
        Err(Broken::Io(e)) => assert_eq!(
            (e.kind(), e.to_string().as_str()),
            (io::ErrorKind::QuotaExceeded, "flood")
        ),
        other => panic!("the burst was not cut: {other:?}"),
    }
    assert_eq!(replies.len(), 3, "{replies:?}");
    assert_eq!(ran.len(), 3, "the flood reached the responder");

    // Past the frames of the socket in all: same cut, same silence.
    let limits = Limits {
        frames_max: 2,
        ..roomy()
    };
    let (_d, day) = book("many");
    let (ended, replies, ran) = granted(burst, &allowed, &day, &limits, |_| {
        Reply::Answer(Answer::Text(SHA.into()))
    });
    match ended {
        Err(Broken::Io(e)) => assert_eq!(e.to_string(), "flood"),
        other => panic!("the many frames were not cut: {other:?}"),
    }
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(ran.len(), 2, "the frames past the total ran");
}

/// Law: a frame the served end refuses never reaches the responder:
/// the grant refusals and the overspent ask answer their named error
/// and the responder sees only the frames it lets through.
#[test]
fn a_refused_frame_never_reaches_the_responder() {
    let allowed = Allowed {
        git: false,
        tokens: Some(100),
    };
    let mut input = Vec::new();
    input.extend(frame(Call::Head, Vec::new()));
    input.extend(frame(
        Call::Chat,
        Request::Chat(chat_asking(50)).encode().unwrap(),
    ));
    input.extend(frame(
        Call::Chat,
        Request::Chat(chat_asking(151)).encode().unwrap(),
    ));
    input.extend(frame(
        Call::Files,
        Request::Files { rev: "HEAD".into() }.encode().unwrap(),
    ));
    let (_d, day) = book("unrun");
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |request| match request {
        Request::Chat(_) => chat_reply(5),
        _ => Reply::Answer(Answer::Text(SHA.into())),
    });
    assert!(matches!(ended, Ok(())), "{ended:?}");
    assert_eq!(ran, [Call::Chat], "a refused frame ran");
    assert_eq!(
        [replies[0].clone(), replies[2].clone(), replies[3].clone()]
            .iter()
            .map(|r| matches!(r, Reply::Failure(ErrorName::NotGranted, _)))
            .collect::<Vec<_>>(),
        [true, false, true],
        "{replies:?}"
    );
    assert!(
        is_failure(&replies[2], ErrorName::Budget),
        "{:?}",
        replies[2]
    );
    assert_eq!(replies[1], chat_reply(5));
}

/// Law: when the day is passed the chat answers `budget` before the
/// responder sees it, and the stream goes on for later frames: a day
/// refusal reads as budget, never as an answer and never as a grant.
#[test]
fn a_day_refusal_reads_as_budget() {
    let allowed = Allowed {
        git: true,
        tokens: Some(200),
    };
    let (_d, day) = book("day-full");
    // Fill the day of 50 times 200 with one whole reservation.
    assert!(day
        .reserve("calc", 200, 1, 50 * 200, crate::moment())
        .is_ok());
    let mut input = Vec::new();
    input.extend(frame(
        Call::Chat,
        Request::Chat(chat_asking(100)).encode().unwrap(),
    ));
    input.extend(frame(Call::Head, Vec::new()));
    let (ended, replies, ran) = granted(input, &allowed, &day, &roomy(), |request| match request {
        Request::Chat(_) => chat_reply(1),
        _ => Reply::Answer(Answer::Text(SHA.into())),
    });
    assert!(
        matches!(ended, Ok(())),
        "a day refusal ended the stream: {ended:?}"
    );
    assert_eq!(ran, [Call::Head], "the chat the day refused ran");
    assert!(
        is_failure(&replies[0], ErrorName::Budget),
        "{:?}",
        replies[0]
    );
    assert_eq!(replies[1], Reply::Answer(Answer::Text(SHA.into())));
}
