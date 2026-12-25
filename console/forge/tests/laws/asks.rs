//! The commands that ask forge.sock: the exact frames of each, on one
//! connection, what is printed for an answer, and how each other end of a
//! call is told.

use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tehas_adapter_api::frame::{Item, MAX_FRAME};
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::encode;
use tehas_core::testdir::TestDir;
use tehas_forge::exit::{native, End, Form, Kind};
use tehas_forge::native::line;
use tehas_forge::words::Call;
use tehas_forge_supervise::allow::row_of;
use tehas_forge_supervise::args::{retyped, Call as Sent};
use tehas_forge_supervise::wire::{self, Ask, Reply, FORGE_MAX};
use tehas_ports::{
    self as p, Account, AccountId, AccountKind, At, Blueprint, BlueprintNo, ChangeNo, Comment,
    CommentId, Depth, Got, Login, Marker, Outcome, Passing, Posted, Realm, Refusal, Revision, Took,
    Unread, WebLink, Whole, Within,
};

use crate::common::{answered, run_at, run_on};
use crate::listener::{full, listen, unasked, Came, Then};

const WAIT: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(200);

fn bp(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).unwrap()
}

fn web() -> WebLink {
    WebLink::new("https://example.test/7").unwrap()
}

fn blueprint() -> p::Blueprint {
    let mut b = p::Blueprint::new(bp(7), At::new(1), Revision::new("r"), web());
    b.title = "The title".to_string();
    b.body = "The body.".to_string();
    b
}

fn account(login: &str, id: Option<&str>) -> Account {
    let mut a = Account::new(Realm::CodeHost, Login::new(login), AccountKind::Person);
    a.id = id.map(AccountId::new);
    a
}

fn comment(id: &str, by: Option<Account>) -> Comment {
    let mut c = Comment::new(CommentId::new(id), At::new(1), Revision::new("r"), web());
    c.author = by;
    c
}

/// The frame of an answer, as the host types it.
pub fn good<T: Serialize>(answer: T) -> Vec<u8> {
    wire::reply(&Reply::Answer(encode(&Got::Ok(answer)).unwrap()))
}

/// The frame of an answer that is none, as the host types it.
pub fn bad(why: Outcome) -> Vec<u8> {
    wire::reply(&Reply::Answer(encode(&Got::<()>::Err(why)).unwrap()))
}

/// The frame of an answer of a method that has no outcome of its own.
pub fn bare<T: Serialize>(answer: T) -> Vec<u8> {
    wire::reply(&Reply::Answer(encode(&answer).unwrap()))
}

/// What the one line of standard output says.
fn json<T: DeserializeOwned>(text: &str) -> T {
    assert!(text.ends_with('\n') && text.lines().count() == 1, "{text}");
    serde_json::from_str(text).unwrap()
}

#[derive(Deserialize)]
struct Said<T> {
    data: T,
}

/// A run of the program on a listener that gives `answers`: its frames read
/// as the supervisor reads them, and what it printed.
fn asked(args: &[&str], stdin: &str, answers: Vec<Vec<u8>>) -> (Vec<Ask>, String) {
    let at = listen(answers.into_iter().map(Then::Say).collect());
    let (status, out, err) = run_at(&at.sock, WAIT, stdin, args);
    assert_eq!((status, err.as_str()), (0, ""), "{args:?}");
    let came = at.came();
    (asks(&came), out)
}

/// The calls that came, each read as the supervisor reads it.
pub fn asks(came: &Came) -> Vec<Ask> {
    assert!(came.after.is_empty(), "wrote on after its frames");
    let asks = came.frames.iter().map(|bytes| {
        let ask = wire::decode(bytes).expect("a frame");
        assert_eq!(&wire::encode(&ask), bytes);
        assert!(row_of(ask.port, &ask.method).is_some(), "{ask:?}");
        ask
    });
    asks.collect()
}

/// One call with exactly these arguments, which the supervisor sends on as
/// they stand, and its answer printed whole.
fn one<A: Serialize, T: Serialize + Clone>(
    args: &[&str],
    (port, method, sent): (Port, &str, A),
    answer: T,
) {
    let (asks, printed) = asked(args, "From stdin.", vec![good(answer.clone())]);
    let sent = encode(&sent).unwrap();
    assert_eq!(
        asks,
        [Ask {
            port,
            method: method.to_string(),
            args: sent.clone()
        }],
        "{args:?}"
    );
    assert_eq!(retyped(port, method, &sent), Ok(Sent::Args(sent)));
    assert_eq!(
        json::<serde_json::Value>(&printed),
        serde_json::json!({"forge": "0.1", "port": port.name(), "method": method, "ok": true,
            "data": serde_json::to_value(answer).unwrap()})
    );
}

#[test]
fn each_read_sends_its_one_frame_and_prints_its_answer() {
    let view = (
        Port::Blueprints,
        "blueprint",
        (bp(7), Depth::Cut { notes: 0 }),
    );
    one(&["blueprint", "view", "7"], view, blueprint());
    one(&["blueprint", "view", "7", "--json"], view, blueprint());

    let bound = |n| p::Bound::new(n).unwrap();
    let all = Whole::new(vec![comment("1", None)]);
    let of = |n| (Port::Blueprints, "comments", (bp(7), bound(n)));
    one(&["blueprint", "comments", "7"], of(100), all.clone());
    one(&["blueprint", "comments", "--limit", "3", "7"], of(3), all);

    // A word with a dash is no flag where a space stands before it.
    let first = std::num::NonZeroU32::new(100).unwrap();
    let sent = (" -draft", Within::Everything, Some(true), first);
    let none = Took::<p::BlueprintHit>::default();
    one(
        &["blueprint", "search", " -draft"],
        (Port::Blueprints, "search", sent),
        none,
    );

    let mut hits = Took::default();
    hits.items = vec![p::BlueprintHit::new(bp(7))];
    hits.more = true;
    let first = |n| std::num::NonZeroU32::new(n).unwrap();
    for (flags, open, n) in [
        (&[][..], Some(true), 100),
        (&["--state", "open"], Some(true), 100),
        (&["--state", "closed", "--limit", "2"], Some(false), 2),
        (&["--state", "all"], None, 100),
    ] {
        let mut args = vec!["blueprint", "search", "two words"];
        args.extend(flags);
        let sent = ("two words", Within::Everything, open, first(n));
        one(&args, (Port::Blueprints, "search", sent), hits.clone());
    }
}

#[test]
fn each_read_of_a_ticket_and_of_the_project_sends_its_one_frame() {
    let n = |n| std::num::NonZeroU32::new(n).unwrap();
    let digest = |key: p::TicketKey| {
        p::TicketDigest::new(
            key,
            p::TicketState::Open,
            At::new(1),
            At::new(2),
            Revision::new("r"),
            web(),
        )
    };
    let seven = p::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    let word = p::TicketKey::Key(p::KeyText::new("PROJ-7").unwrap());
    for (said, key) in [("7", seven.clone()), ("PROJ-7", word)] {
        let sent = (key.clone(), Depth::Cut { notes: 0 }, None::<p::Window>);
        one(
            &["ticket", "view", said],
            (Port::Tickets, "ticket", sent),
            p::Ticket::new(digest(key)),
        );
    }
    let mut took = Took::default();
    took.items = vec![digest(seven)];
    for (flags, open, first) in [
        (&[][..], Some(true), 100),
        (&["--state", "all", "--limit", "2"], None, 2),
    ] {
        let filter = p::Filter {
            open,
            ..p::Filter::default()
        };
        let sent = (filter, n(first));
        one(
            &[&["ticket", "recent"], flags].concat(),
            (Port::Tickets, "recent", sent),
            took.clone(),
        );
    }
    let name = p::Mark::Project(p::MarkName::new("bug").unwrap());
    let marks = Whole::new(vec![p::MarkHeld::new(name, p::MarkId::new("1"))]);
    let bound = p::Bound::new(3).unwrap();
    one(
        &["ticket", "marks", "--limit", "3"],
        (Port::Tickets, "marks", (bound,)),
        marks,
    );
    one(
        &["code", "facts"],
        (Port::CodeHost, "facts", ()),
        p::Facts::new(p::ProjectName::new("a/b"), p::Branch::new("main").unwrap()),
    );
    one(
        &["code", "merge-ways", "--json"],
        (Port::CodeHost, "merge-ways", ()),
        p::MergeWays::new(),
    );
    for args in [
        &["ticket", "view", "0"][..],
        &["ticket", "view", ""],
        &["ticket", "marks", "--limit", "0"],
        &["code", "facts", "a/b"],
    ] {
        unasked(|sock| {
            let (status, out, err) = run_at(sock, WAIT, "", args);
            assert_eq!((status, out.as_str()), (2, ""), "{args:?}: {err}");
        });
    }
}

#[test]
fn each_write_sends_its_one_frame_and_prints_its_answer() {
    let dir = TestDir::new("forge-body");
    let file = dir.join("body.md");
    std::fs::write(&file, "From a file.\n").unwrap();
    let file = file.to_str().unwrap();
    for (path, text) in [(file, "From a file.\n"), ("-", "From stdin.")] {
        let new = p::NewBlueprint {
            title: "--a=title".to_string(),
            body: p::Body::Text(text.to_string()),
            markers: vec![],
        };
        one(
            &[
                "blueprint",
                "create",
                "--title=--a=title",
                "--body-file",
                path,
            ],
            (Port::BlueprintWrites, "open-blueprint", (new,)),
            Posted::new(bp(8), web()),
        );
        let none: Vec<Marker> = vec![];
        one(
            &["blueprint", "comment", "7", "--body-file", path],
            (
                Port::BlueprintWrites,
                "comment",
                (bp(7), text, none.clone()),
            ),
            Posted::new(CommentId::new("9"), web()),
        );
        one(
            &["change", "comment", "8", "--body-file", path],
            (
                Port::CodeHostWrites,
                "comment-change",
                (ChangeNo::new(8).unwrap(), text, none),
            ),
            Posted::new(CommentId::new("9"), web()),
        );
        // An edit names a revision that the supervisor drops for its own.
        let (asks, printed) = asked(
            &["blueprint", "edit", "7", "--body-file", path],
            "From stdin.",
            vec![good(web())],
        );
        let [ask] = &asks[..] else { panic!("{asks:?}") };
        assert_eq!(
            (ask.port, ask.method.as_str()),
            (Port::BlueprintWrites, "edit")
        );
        assert_eq!(
            retyped(ask.port, &ask.method, &ask.args),
            Ok(Sent::EditAt {
                no: bp(7),
                title: None,
                body: Some(text.to_string())
            })
        );
        assert_eq!(json::<Said<WebLink>>(&printed).data, web());
    }
}

/// `mine` is two calls: who the container is, and then the comments.
#[test]
fn mine_asks_who_the_container_is_and_keeps_its_own_comments() {
    let me = account("bot", Some("1"));
    let comments = Whole::new(vec![
        comment("a", Some(account("renamed", Some("1")))),
        comment("b", Some(account("bot", Some("2")))),
        comment("c", None),
        comment("d", Some(account("bot", None))),
        comment("e", Some(account("alice", None))),
    ]);
    let (asks, printed) = asked(
        &["blueprint", "comments", "7", "--mine"],
        "",
        vec![good(me), good(comments)],
    );
    let named: Vec<_> = asks.iter().map(|a| (a.port, a.method.as_str())).collect();
    assert_eq!(
        named,
        [(Port::Identity, "me"), (Port::Blueprints, "comments")]
    );
    assert_eq!(asks[0].args, encode(&()).unwrap());
    let printed: Said<Vec<Comment>> = json(&printed);
    let ids: Vec<&str> = printed.data.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["a", "d"]);

    // Who it is does not come: the comments are not asked for.
    let no = wire::reply(&Reply::Outcome(Outcome::Forbidden, None));
    let at = listen(vec![Then::Say(no)]);
    let got = run_at(
        &at.sock,
        WAIT,
        "",
        &["blueprint", "comments", "7", "--mine"],
    );
    assert_eq!((got.0, got.1.as_str()), (9, ""));
    let came = at.came();
    assert_eq!((came.frames.len(), came.after.len()), (1, 0));
}

/// The commands with one call each: their words, the call, and its number.
fn commands() -> Vec<(Vec<&'static str>, Call)> {
    let of = |line: &'static str, port, method, no| {
        let words = line.split(' ').collect();
        (words, Call { port, method, no })
    };
    vec![
        of("blueprint view 7", Port::Blueprints, "blueprint", Some(7)),
        of(
            "blueprint comments 7",
            Port::Blueprints,
            "comments",
            Some(7),
        ),
        of("blueprint search x", Port::Blueprints, "search", None),
        of(
            "blueprint create --title x --body-file -",
            Port::BlueprintWrites,
            "open-blueprint",
            None,
        ),
        of(
            "blueprint edit 7 --body-file -",
            Port::BlueprintWrites,
            "edit",
            Some(7),
        ),
        of(
            "blueprint comment 7 --body-file -",
            Port::BlueprintWrites,
            "comment",
            Some(7),
        ),
        of(
            "change comment 7 --body-file -",
            Port::CodeHostWrites,
            "comment-change",
            Some(7),
        ),
    ]
}

/// Every end the supervisor can answer with, in both its forms: nothing on
/// standard output, the one line of the words table, and its status.
#[test]
fn every_failure_is_one_line_and_its_status() {
    for (args, call) in commands() {
        for end in answered() {
            let End::Outcome {
                outcome,
                cause,
                form,
            } = &end
            else {
                unreachable!()
            };
            // Two things no supervisor writes: a cause beside a typed
            // outcome, and one beside any but a refusal of its rules.
            if cause.is_some() && (*form == Form::Typed || *outcome != Outcome::Forbidden) {
                continue;
            }
            // Asked again: full.rs has its laws.
            let unsent = Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: p::Sent::No,
            };
            if *outcome == unsent && *form == Form::Frame && call.kind() == Kind::Read {
                continue;
            }
            let reply = match form {
                Form::Frame => Reply::Outcome(outcome.clone(), *cause),
                Form::Typed => {
                    let got: Got<()> = Err(outcome.clone());
                    Reply::Answer(encode(&got).unwrap())
                }
            };
            // A refusal or a reason with no word of its own does not come
            // as one in a frame: the reader fails closed.
            let unknown = matches!(
                outcome,
                Outcome::Refused(Refusal::Unknown) | Outcome::Unread(Unread::Unknown)
            );
            let end = if *form == Form::Frame && unknown {
                End::Outcome {
                    outcome: Outcome::Unread(Unread::Inconsistent),
                    cause: None,
                    form: Form::Frame,
                }
            } else {
                end
            };
            let at = listen(vec![Then::Say(wire::reply(&reply))]);
            let (status, out, err) = run_at(&at.sock, WAIT, "x", &args);
            let said = args[..2].join(" ");
            assert_eq!(err, line(&said, &call, &end), "{args:?}");
            assert_eq!(
                (status, out.as_str()),
                (native(&end, call.kind()), ""),
                "{err}"
            );
            assert_ne!(status, 0);
            at.came();
        }
    }
}

/// A listener that closes, cuts a frame, lies about its length, answers
/// another command's type or sends a stream has given no answer: a read
/// ends 5 and a write 7, and nothing of it is printed.
#[test]
fn a_reply_that_is_no_answer_ends_a_read_5_and_a_write_7() {
    let huge = u32::try_from(MAX_FRAME + 1).unwrap().to_be_bytes().to_vec();
    let whole = good(account("a", None));
    let half = whole[..whole.len() / 2].to_vec();
    let lies = [&100u32.to_be_bytes()[..], &whole[4..]].concat();
    let short = [&2u32.to_be_bytes()[..], &whole[4..]].concat();
    let item = |item| wire::reply(&Reply::Answer(item));
    for (what, bytes) in [
        ("closes", vec![]),
        ("half a head", vec![0, 0]),
        ("half a frame", half),
        ("a length past the bytes", lies),
        ("a length short of the bytes", short),
        ("no length", vec![0; 4]),
        ("a length past the bound", huge),
        ("another type", whole),
        ("no type", item(Item::Null)),
        ("an outcome of no name", {
            item(encode(&serde_json::json!({"Err": "Fine"})).unwrap())
        }),
        ("a write done in part", {
            let part = serde_json::json!({"Err": {"done": ["Branch"], "stopped": null}});
            item(encode(&part).unwrap())
        }),
        ("a stream", wire::reply(&Reply::Chunk(b"{}".to_vec()))),
    ] {
        for (args, call) in commands() {
            let at = listen(vec![Then::Cut(bytes.clone())]);
            let (status, out, err) = run_at(&at.sock, WAIT, "x", &args);
            let end = End::NoReply;
            assert_eq!(err, line(&args[..2].join(" "), &call, &end), "{what}");
            let want = if args.contains(&"-") { 7 } else { 5 };
            assert_eq!((status, out.as_str()), (want, ""), "{what}: {args:?}");
            assert_eq!(at.came().frames.len(), 1, "{what}: asked once");
        }
    }
}

/// A write whose own frame does not go out whole, for it is larger than what
/// the socket holds: a part of it left, so it is told as one that may be made,
/// and never as one that was not sent.
#[test]
fn a_write_whose_frame_goes_out_in_part_ends_7() {
    let body = "x".repeat(900_000);
    for (args, call) in commands().into_iter().filter(|(a, _)| a.contains(&"-")) {
        let late = End::Outcome {
            outcome: Outcome::Unavailable {
                why: Passing::Timeout,
                sent: p::Sent::Maybe,
            },
            cause: None,
            form: Form::Frame,
        };
        for (then, wait, end) in [(Then::Part, WAIT, End::NoReply), (Then::Stall, SHORT, late)] {
            let at = listen(vec![then]);
            let (status, out, err) = run_at(&at.sock, wait, &body, &args);
            assert_eq!(err, line(&args[..2].join(" "), &call, &end), "{args:?}");
            assert_eq!((status, out.as_str()), (7, ""), "{args:?}");
            at.came();
        }
    }
}

/// The program's own wait: a read may be asked again, and a write may be
/// made. It bounds a whole frame, so bytes that drip in do not stretch it.
#[test]
fn a_wait_that_runs_out_ends_a_read_6_and_a_write_7() {
    let slow = good(blueprint());
    for (args, call) in commands() {
        for then in [Then::Hang, Then::Drip(slow.clone())] {
            let at = listen(vec![then]);
            let since = Instant::now();
            let (status, out, err) = run_at(&at.sock, SHORT, "x", &args);
            assert!(since.elapsed() < Duration::from_secs(2), "{args:?}");
            let write = args.contains(&"-");
            let end = End::Outcome {
                outcome: Outcome::Unavailable {
                    why: Passing::Timeout,
                    sent: if write { p::Sent::Maybe } else { p::Sent::No },
                },
                cause: None,
                form: Form::Frame,
            };
            assert_eq!(err, line(&args[..2].join(" "), &call, &end));
            let want = if write { 7 } else { 6 };
            assert_eq!((status, out.as_str()), (want, ""), "{args:?}");
            at.came();
        }
    }
}

#[test]
fn no_forge_ends_11_and_names_the_socket() {
    let dir = TestDir::short();
    let missing = dir.join("none.sock");
    let silent = dir.join("silent.sock");
    drop(UnixListener::bind(&silent).unwrap());
    let shut = dir.join("shut.sock");
    let _held = UnixListener::bind(&shut).unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    for (sock, name, words) in [
        (&missing, "missing", "no socket at"),
        (&silent, "silent", "nothing listens at"),
        (&shut, "no-right", "no right to open"),
    ] {
        for (args, _) in commands() {
            let (status, out, err) = run_at(sock, WAIT, "x", &args);
            assert_eq!((status, out.as_str()), (11, ""), "{name}");
            assert_eq!(
                err,
                format!(
                    "tehas-forge: {}: no-forge {name}: {words} {}\n",
                    args[..2].join(" "),
                    sock.display()
                )
            );
        }
    }
}

/// A wrong line, and an input that cannot be read or sent, end 2 before a
/// connection is made.
#[test]
fn a_wrong_line_or_input_ends_2_and_nothing_is_asked() {
    let dir = TestDir::new("forge-input");
    let (no_text, none) = (dir.join("bytes"), dir.join("none"));
    std::fs::write(&no_text, [0xff, 0xfe]).unwrap();
    let (no_text, none) = (no_text.to_str().unwrap(), none.to_str().unwrap());
    let folder = dir.path().to_str().unwrap();
    let comment = ["blueprint", "comment", "7", "--body-file"];
    let with = |file| [&comment[..], &[file]].concat();
    let unread = |file| format!("cannot read the body file '{file}': ");
    for (args, what) in [
        (vec!["blueprint", "view"], "no N".to_string()),
        (vec!["blueprint", "view", "0"], "'0' is no number".into()),
        (vec!["blueprint", "view", "x"], "'x' is no number".into()),
        (vec!["blueprint", "view", "18446744073709551615"], "".into()),
        (
            vec!["blueprint", "view", "7", "8"],
            "unknown argument '8'".into(),
        ),
        (
            vec!["blueprint", "view", "7", "--mine"],
            "unknown argument '--mine'".into(),
        ),
        (
            vec!["blueprint", "comments", "7", "--limit"],
            "--limit needs its COUNT".into(),
        ),
        (
            vec!["blueprint", "comments", "7", "--limit", "0"],
            "'0' is no limit".into(),
        ),
        (
            vec!["blueprint", "comments", "7", "--mine", "--mine"],
            "--mine is given twice".into(),
        ),
        (
            vec!["blueprint", "search", "x", "--state", "merged"],
            "'merged' is no state".into(),
        ),
        (
            vec!["blueprint", "create", "--title", "x"],
            "no --body-file".into(),
        ),
        (
            vec!["blueprint", "create", "--body-file", "-"],
            "no --title".into(),
        ),
        (vec!["blueprint", "edit", "7"], "no --body-file".into()),
        (vec!["change", "comment", "--body-file", "-"], "no N".into()),
        (
            vec![
                "blueprint",
                "create",
                "--title",
                "--json",
                "--body-file",
                "-",
            ],
            "--title needs its TITLE; one that begins with a dash is given as --title=TITLE".into(),
        ),
        (with("--json"), "--body-file needs its FILE".into()),
        (
            vec!["blueprint", "comments", "7", "--limit", "-1"],
            "--limit needs its COUNT".into(),
        ),
        (
            vec!["blueprint", "comments", "7", "--limit=-1"],
            "'-1' is no limit".into(),
        ),
        (
            vec!["blueprint", "comments", "7", "--limit=1", "--limit", "2"],
            "--limit is given twice".into(),
        ),
        (
            vec!["blueprint", "view", "7", "--json=yes"],
            "--json takes no value".into(),
        ),
        (with(none), unread(none)),
        (with(folder), unread(folder)),
        (
            with(no_text),
            format!("the body file '{no_text}' is not UTF-8 text"),
        ),
        (with("/dev/zero"), "the input is too large: ".into()),
    ] {
        unasked(|sock| {
            let (status, out, err) = run_at(sock, WAIT, "", &args);
            assert_eq!((status, out.as_str()), (2, ""), "{args:?}: {err}");
            let first = format!("tehas-forge: {} {}: {what}", args[0], args[1]);
            assert!(err.starts_with(&first), "{err}");
            let usage = format!("usage: tehas-forge {} {}", args[0], args[1]);
            assert!(err.lines().nth(1).unwrap().starts_with(&usage), "{err}");
            assert_eq!(err.lines().count(), 2, "{err}");
        });
    }
}

/// The bound is the whole frame's: the longest text it holds is sent, and a
/// byte more is refused before a connection, in the title as in the body.
#[test]
fn a_frame_at_the_bound_is_sent_and_a_byte_more_is_not() {
    let args = ["blueprint", "comment", "7", "--body-file", "-"];
    let empty = wire::encode(&Ask {
        port: Port::BlueprintWrites,
        method: "comment".to_string(),
        args: encode(&(bp(7), "", Vec::<Marker>::new())).unwrap(),
    });
    // A text of this size has a head of 5 bytes, an empty one of 1.
    let most = FORGE_MAX - (empty.len() - 4) - 4;
    let at = listen(vec![Then::Say(good(Posted::new(
        CommentId::new("9"),
        web(),
    )))]);
    let (status, _, err) = run_at(&at.sock, WAIT, &"x".repeat(most), &args);
    assert_eq!((status, err.as_str()), (0, ""));
    assert_eq!(at.came().frames[0].len(), 4 + FORGE_MAX);
    unasked(|sock| {
        let (status, _, err) = run_at(sock, WAIT, &"x".repeat(most + 1), &args);
        assert_eq!(status, 2);
        assert!(err.contains("the input is too large"), "{err}");
        let title = "x".repeat(FORGE_MAX);
        let args = ["blueprint", "create", "--title", &title, "--body-file", "-"];
        assert_eq!(run_at(sock, WAIT, "", &args).0, 2);
    });
}

/// The body is whole before the program connects: the supervisor gives a
/// frame five seconds, and a writer may take longer.
#[test]
fn a_body_from_a_pipe_is_read_whole_before_the_connection() {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let path = format!("/proc/self/fd/{}", {
        use std::os::fd::AsRawFd;
        reader.as_raw_fd()
    });
    let dir = TestDir::short();
    let sock = dir.join("late.sock");
    let at = sock.clone();
    // The socket stands only once the last byte is written.
    let slow = std::thread::spawn(move || {
        writer.write_all(b"one ").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let listener = UnixListener::bind(at).unwrap();
        writer.write_all(b"two").unwrap();
        drop(writer);
        let (mut stream, _) = listener.accept().unwrap();
        let ask = wire::read_ask(&mut stream).unwrap();
        stream
            .write_all(&good(Posted::new(CommentId::new("9"), web())))
            .unwrap();
        ask
    });
    let args = ["change", "comment", "8", "--body-file", &path];
    let (status, _, err) = run_at(&sock, WAIT, "", &args);
    assert_eq!((status, err.as_str()), (0, ""));
    let none: Vec<Marker> = vec![];
    let sent = encode(&(ChangeNo::new(8).unwrap(), "one two", none)).unwrap();
    assert_eq!(slow.join().unwrap().args, sent);
}

/// A made write whose answer could not be printed is told as made, and never
/// as refused: 7 where standard output takes nothing, 141 where its reader is
/// gone. A read ends as it did.
#[test]
fn a_write_whose_answer_cannot_be_printed_is_said_to_be_made() {
    for (args, call) in commands() {
        let answer = match call.method {
            "blueprint" => good(blueprint()),
            "comments" => good(Whole::<Comment>::new(vec![])),
            "search" => good(Took::<p::BlueprintHit>::default()),
            "open-blueprint" => good(Posted::new(bp(8), web())),
            "edit" => good(web()),
            _ => good(Posted::new(CommentId::new("9"), web())),
        };
        let write = args.contains(&"-");
        let it = call.no.map_or(String::new(), |n| format!(" #{n}"));
        for (closed, why) in [
            (false, "No space left on device (os error 28)"),
            (true, "Broken pipe (os error 32)"),
        ] {
            let mut stdout: Box<dyn Write> = if closed {
                Box::new(std::io::pipe().unwrap().1)
            } else {
                Box::new(File::options().write(true).open("/dev/full").unwrap())
            };
            let at = listen(vec![Then::Say(answer.clone())]);
            let words = [&["tehas-forge"], &args[..]].concat();
            let (status, err) = run_on(&at.sock, WAIT, Box::new(&b"x"[..]), &mut stdout, &words);
            let (code, line) = match (write, closed) {
                (true, _) => (
                    if closed { 141 } else { 7 },
                    format!(
                        "tehas-forge: {}: answered, and the write is made, but its answer could not be printed: {why}. Read{it} before you ask again\n",
                        args[..2].join(" ")
                    ),
                ),
                (false, true) => (141, String::new()),
                (false, false) => (
                    1,
                    format!("tehas-forge: cannot write standard output: {why}\n"),
                ),
            };
            assert_eq!((status, err), (code, line), "{args:?} closed: {closed}");
            assert_eq!(at.came().frames.len(), 1, "asked once");
        }
    }
}

/// A body that does not end: a FIFO nobody writes to, a pipe and a standard
/// input that stay open and silent, and one that never stops.
#[test]
fn a_body_that_does_not_end_ends_2_and_nothing_is_asked() {
    use std::os::fd::AsRawFd;
    struct Endless;
    impl Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_millis(20));
            buf[0] = b'x';
            Ok(1)
        }
    }
    let dir = TestDir::new("forge-fifo");
    let fifo = dir.join("fifo");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status();
    assert!(made.unwrap().success());
    let (open, _open) = std::io::pipe().unwrap();
    let (silent, _silent) = std::io::pipe().unwrap();
    let open = format!("/proc/self/fd/{}", open.as_raw_fd());
    let cases: [(&str, Box<dyn Read + Send>); 4] = [
        (fifo.to_str().unwrap(), Box::new(std::io::empty())),
        (&open, Box::new(std::io::empty())),
        ("-", Box::new(silent)),
        ("-", Box::new(Endless)),
    ];
    for (path, stdin) in cases {
        unasked(|sock| {
            let args = ["tehas-forge", "change", "comment", "8", "--body-file", path];
            let since = Instant::now();
            let mut out = Vec::new();
            let (status, err) = run_on(sock, SHORT, stdin, &mut out, &args);
            assert!(since.elapsed() < Duration::from_secs(10), "{path}");
            assert_eq!((status, out.len()), (2, 0), "{path}: {err}");
            let first = format!("tehas-forge: change comment: the body file '{path}' did not end within 200ms; nothing was sent");
            assert_eq!(err.lines().next(), Some(&*first));
        });
    }
    // Lets the reader of the FIFO go.
    drop(File::options().write(true).open(&fifo).unwrap());
}

/// A connect waits where the supervisor takes nobody and its queue is full.
/// The connection that comes later still carries no byte.
#[test]
fn a_connect_that_waits_ends_6_and_sends_nothing() {
    let at = full();
    let mut late = 0;
    for (args, _) in commands() {
        let since = Instant::now();
        let (status, out, err) = run_at(&at.sock, SHORT, "x", &args);
        assert!(since.elapsed() < Duration::from_secs(10), "{args:?}");
        assert_eq!((status, out.as_str()), (6, ""), "{args:?}");
        assert_eq!(
            err,
            format!(
                "tehas-forge: {}: not-connected: nothing was sent: {} took no connection in time. Ask again later\n",
                args[..2].join(" "),
                at.sock.display()
            )
        );
        late += 1;
    }
    assert!(at.came(late).is_empty());
}

/// A site's text holds what a person wrote, and none of it moves a
/// terminal or turns the order of a line.
#[test]
fn no_control_character_of_an_answer_is_printed() {
    let mut b = blueprint();
    let hidden = "\u{ad}\u{61c}\u{180e}\u{200b}\u{200d}\u{200f}\u{2028}\u{2029}\u{202e}\u{2060}\u{2066}\u{2069}\u{feff}\u{fff9}\u{13430}\u{1d173}\u{e0001}\u{e0041}";
    b.body = format!("a\u{1b}[31m\u{9b}31m\u{7f}\r\nb{hidden}é\u{1f600}\u{645}");
    let at = listen(vec![Then::Say(good(b.clone()))]);
    let (_, out, _) = run_at(&at.sock, WAIT, "", &["blueprint", "view", "7"]);
    let line = out.strip_suffix('\n').unwrap();
    assert!(!line.contains(|c: char| c.is_control()), "{line:?}");
    assert!(!line.contains(|c| hidden.contains(c)), "{line:?}");
    assert!(line.contains(r"\u202e") && line.contains(r"\udb40\udc01"));
    assert!(line.contains("é\u{1f600}\u{645}"), "{line:?}");
    assert_eq!(json::<Said<Blueprint>>(&out).data, b);
}

#[test]
fn site_version_opens_no_socket() {
    unasked(|sock| {
        assert_eq!(run_at(sock, WAIT, "", &["site", "version"]).0, 0);
    });
}
