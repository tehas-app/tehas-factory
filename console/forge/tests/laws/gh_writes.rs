//! The lines of the compatible face that write an issue or a label: the one
//! write each makes, what it prints, how each other end is told, and the
//! same through a cycle's supervisor.

use std::io::{Cursor, Error, ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::encode;
use tehas_core::testdir::TestDir;
use tehas_forge::exit::{gh, End, Form};
use tehas_forge::words::Call;
use tehas_forge_supervise::args::{retyped, Call as Went};
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::fake::World;
use tehas_ports::{
    self as p, BlueprintNo, CommentId, Got, Mark, MarkName, Marker, Outcome, Posted, Refusal, Sent,
    TicketKey, Unread, WebLink,
};

use crate::asks::{asks, bare, good};
use crate::common::{answered, run_gh, run_on};
use crate::gh::{first, web};
use crate::listener::{listen, unasked, Then};
use crate::served::Forge;

fn bp(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).unwrap()
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(n.try_into().unwrap())
}

fn mark(name: &str) -> Mark {
    Mark::Project(MarkName::new(name).unwrap())
}

/// A body file with `text`, and its folder.
fn file(text: &str) -> (TestDir, String) {
    let dir = TestDir::new("forge-gh-body");
    let at = dir.join("body.md");
    std::fs::write(&at, text).unwrap();
    let at = at.to_str().unwrap().to_string();
    (dir, at)
}

/// The compatible face on `stdin`.
fn piped(sock: &Path, stdin: &str, args: &[&str]) -> (u8, String, String) {
    let mut out = Vec::new();
    let stdin = Box::new(Cursor::new(stdin.to_string()));
    let args = [&["gh"], args].concat();
    let (status, err) = run_on(sock, Duration::from_secs(20), stdin, &mut out, &args);
    (status, String::from_utf8(out).unwrap(), err)
}

#[test]
fn an_issue_a_text_and_a_comment_are_each_one_write() {
    let (_dir, path) = file("From a file.\n");
    let text = "From a file.\n".to_string();
    let new = p::NewBlueprint {
        title: "--a, \"title\"".to_string(),
        body: p::Body::Text(text.clone()),
        markers: vec![],
    };
    first(
        &[
            "issue",
            "create",
            "--title",
            "--a, \"title\"",
            "--body-file",
            &path,
        ],
        good(Posted::new(bp(8), web(8))),
        (Port::BlueprintWrites, "open-blueprint", (new,)),
    );
    first(
        &["issue", "comment", "7", "--body-file", &path],
        good(Posted::new(CommentId::new("9"), web(9))),
        (
            Port::BlueprintWrites,
            "comment",
            (bp(7), &text, Vec::<Marker>::new()),
        ),
    );
    // An edit names a revision that the supervisor drops for its own.
    let at = listen(vec![Then::Say(good(web(7)))]);
    let line = ["issue", "edit", "7", "--body-file", &path];
    let got = run_gh(&at.sock, &line);
    assert_eq!(got, (0, "https://example.test/7\n".into(), String::new()));
    let [ask] = &asks(&at.came())[..] else {
        panic!("not one call")
    };
    let edit = Went::EditAt {
        no: bp(7),
        title: None,
        body: Some(text),
    };
    assert_eq!(retyped(ask.port, &ask.method, &ask.args), Ok(edit));
}

/// What each prints is the address of what it made, on one line.
#[test]
fn a_write_prints_the_address_of_what_it_made() {
    let (_dir, path) = file("x");
    let link = || WebLink::new("https://example.test/7#issuecomment-9").unwrap();
    for (line, answer) in [
        ("issue create --title t", good(Posted::new(bp(7), link()))),
        (
            "issue comment 7",
            good(Posted::new(CommentId::new("9"), link())),
        ),
        ("issue edit 7", good(link())),
    ] {
        let at = listen(vec![Then::Say(answer)]);
        let args: Vec<&str> = line.split(' ').chain(["--body-file", &path]).collect();
        let (status, out, err) = run_gh(&at.sock, &args);
        assert_eq!((status, err.as_str()), (0, ""), "{line}");
        assert_eq!(out, "https://example.test/7#issuecomment-9\n", "{line}");
        at.came();
    }
}

/// A label is one write. The address that gh prints is asked for before it,
/// for which nothing goes to the code host.
#[test]
fn a_label_is_put_on_or_taken_off_by_one_write() {
    for (flag, method) in [("--add-label", "mark"), ("--remove-label", "unmark")] {
        let line = ["issue", "edit", "7", flag, "needs review"];
        for (link, out, err) in [
            (Some(web(7)), "https://example.test/7\n", String::new()),
            (
                None,
                "",
                format!("gh: issue edit 7 {flag} needs review: left out: the address, where the adapter gives none of an issue (tehas-forge)\n"),
            ),
        ] {
            let at = listen(vec![Then::Say(bare(link)), Then::Say(good(()))]);
            assert_eq!(run_gh(&at.sock, &line), (0, out.to_string(), err));
            let asks = asks(&at.came());
            let named: Vec<_> = asks.iter().map(|a| (a.port, a.method.as_str())).collect();
            assert_eq!(named, [(Port::Tickets, "link"), (Port::TicketWrites, method)]);
            assert_eq!(asks[1].args, encode(&(key(7), mark("needs review"))).unwrap());
        }
    }
}

#[test]
fn a_label_is_made_by_one_write_and_prints_nothing() {
    let spec = |about: Option<&str>| p::MarkSpec {
        name: MarkName::new("needs-human").unwrap(),
        colour: Some(p::Colour::new("FFAA00").unwrap()),
        about: about.map(str::to_string),
    };
    let line = [
        "label",
        "create",
        "needs-human",
        "--force",
        "--color",
        "FFAA00",
    ];
    for (more, about) in [
        (&[][..], None),
        (&["--description", ""], None),
        (&["--description", "Two words"], Some("Two words")),
    ] {
        first(
            &[&line[..], more].concat(),
            good(()),
            (Port::TicketWrites, "ensure-mark", (spec(about),)),
        );
    }
    let at = listen(vec![Then::Say(good(()))]);
    let line = ["label", "create", "x", "--color", "#ededed", "--force"];
    assert_eq!(run_gh(&at.sock, &line), (0, String::new(), String::new()));
    at.came();
}

/// What the port cannot do is refused before anything is asked, with 10; what
/// gh refuses itself, and an input that cannot be sent, with 1.
#[test]
fn a_line_that_cannot_be_made_asks_nothing() {
    let (dir, path) = file("x");
    let bytes = dir.join("bytes");
    std::fs::write(&bytes, [0xff]).unwrap();
    let bytes = bytes.to_str().unwrap();
    let missing = dir.join("none");
    let missing = missing.to_str().unwrap();
    let labels = "refused unsupported: the adapter's interface opens an issue without labels";
    let name = "refused unsupported: the adapter's interface takes a label's name of letters";
    let long = "x".repeat(51);
    let create = ["issue", "create", "--title", "t", "--body-file", &path];
    for (line, status, why) in [
        ([&create[..], &["--label", "bug"]].concat(), 10, labels),
        (
            [&create[..], &["--label", "a", "--label", "b"]].concat(),
            10,
            labels,
        ),
        (vec!["issue", "edit", "7", "--add-label", "a,b"], 10, name),
        (vec!["issue", "edit", "7", "--add-label", ""], 10, name),
        (
            vec!["issue", "edit", "7", "--remove-label", &long],
            10,
            name,
        ),
        (
            vec!["label", "create", "a!", "--color", "ededed", "--force"],
            10,
            name,
        ),
        (
            vec!["label", "create", "a", "--color", "ededed"],
            10,
            "refused unsupported: without --force a label that is there stays as it is",
        ),
        (
            vec!["label", "create", "a", "--color", "red", "--force"],
            1,
            "refused invalid: the color is not six hex digits",
        ),
        (
            vec!["issue", "create", "--title", "", "--body-file", &path],
            1,
            "usage: title can't be blank",
        ),
        (
            vec!["issue", "comment", "7", "--body-file", bytes],
            1,
            "usage: the body file",
        ),
        (
            vec!["issue", "edit", "7", "--body-file", missing],
            1,
            "usage: cannot read the body file",
        ),
        (
            vec!["issue", "comment", "7", "--body-file", "/dev/zero"],
            1,
            "usage: the input is too large",
        ),
    ] {
        unasked(|sock| {
            let (got, out, err) = run_gh(sock, &line);
            assert_eq!((got, out.as_str()), (status, ""), "{line:?}: {err}");
            let said = format!("gh: {}: {why}", line.join(" "));
            assert!(err.starts_with(&said) && err.lines().count() == 1, "{err}");
        });
    }
}

/// The write lines, each with its answers before the write, and the write.
fn writes() -> Vec<(&'static str, Vec<Vec<u8>>, Call)> {
    let of = |line, before, port, method, no| (line, before, Call { port, method, no });
    let (blueprint, ticket) = (Port::BlueprintWrites, Port::TicketWrites);
    let link = || vec![bare(Some(web(7)))];
    vec![
        of(
            "issue create --title t --body-file -",
            vec![],
            blueprint,
            "open-blueprint",
            None,
        ),
        of(
            "issue edit 7 --body-file -",
            vec![],
            blueprint,
            "edit",
            Some(7),
        ),
        of(
            "issue comment 7 --body-file -",
            vec![],
            blueprint,
            "comment",
            Some(7),
        ),
        of(
            "issue edit 7 --add-label x",
            link(),
            ticket,
            "mark",
            Some(7),
        ),
        of(
            "issue edit 7 --remove-label x",
            link(),
            ticket,
            "unmark",
            Some(7),
        ),
        of(
            "label create x --color ededed --force",
            vec![],
            ticket,
            "ensure-mark",
            None,
        ),
    ]
}

/// However a write ends, it went out once and nothing is asked after it. Only
/// a read-only host's refusal ends 0; one that may have been made is never
/// told as made or as refused.
#[test]
fn a_write_is_sent_once_however_it_ends() {
    for (line, before, call) in writes() {
        let args: Vec<&str> = line.split(' ').collect();
        let asked = |last: Then| {
            let mut script: Vec<Then> = before.iter().cloned().map(Then::Say).collect();
            script.push(last);
            let at = listen(script);
            let got = piped(&at.sock, "A text.", &args);
            let asks = asks(&at.came());
            assert_eq!(asks.len(), before.len() + 1, "{line}");
            assert_eq!(asks[before.len()].method, call.method, "{line}");
            got
        };
        for end in answered() {
            let End::Outcome {
                outcome,
                cause,
                form,
            } = &end
            else {
                unreachable!()
            };
            let unknown = matches!(
                outcome,
                Outcome::Refused(Refusal::Unknown) | Outcome::Unread(Unread::Unknown)
            );
            if (cause.is_some() && (*form == Form::Typed || *outcome != Outcome::Forbidden))
                || (*form == Form::Frame && unknown)
            {
                continue;
            }
            let reply = match form {
                Form::Frame => Reply::Outcome(outcome.clone(), *cause),
                Form::Typed => {
                    let got: Got<()> = Err(outcome.clone());
                    Reply::Answer(encode(&got).unwrap())
                }
            };
            let (status, out, err) = asked(Then::Say(wire::reply(&reply)));
            assert_eq!(err, tehas_forge::gh::line(line, &call, &end));
            assert_eq!((status, out.as_str()), (gh(&end, call.kind()), ""), "{err}");
            let read_only = *outcome == Outcome::Refused(Refusal::ReadOnly);
            assert_eq!(status == 0, read_only, "{err}");
            let unserved = *outcome == Outcome::Refused(Refusal::Unsupported);
            assert_eq!(status == 10, unserved, "{err}");
            assert!(!unserved || err.contains("nothing was changed"), "{err}");
            assert!(!read_only || err.contains("nothing was written"), "{err}");
            let lost = matches!(
                outcome,
                Outcome::Unread(_)
                    | Outcome::Unavailable {
                        sent: Sent::Maybe,
                        ..
                    }
            );
            if lost {
                told_as_lost(&err);
            }
        }
        for last in [Then::Cut(vec![]), Then::Cut(good("no such answer"))] {
            let (status, out, err) = asked(last);
            assert_eq!((status, out.as_str()), (1, ""), "{err}");
            told_as_lost(&err);
        }
    }
}

/// The line of a write whose end is not known: that, and what to do.
#[track_caller]
fn told_as_lost(err: &str) {
    assert!(err.contains("ay have ") && err.contains("its end is not known"));
    assert!(err.contains("before you ask again"), "{err}");
    for word in [": refused", "did not run", "is made"] {
        assert!(!err.contains(word), "{err}");
    }
}

struct Shut(ErrorKind);

impl Write for Shut {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(Error::from(self.0))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(Error::from(self.0))
    }
}

/// A made write whose address cannot be printed: gh's status, and a line that
/// says that it is made. A read says no such thing.
#[test]
fn a_made_write_that_cannot_be_printed_says_so() {
    for (kind, status) in [(ErrorKind::BrokenPipe, 141), (ErrorKind::StorageFull, 1)] {
        let shut = |line: &str, answer| {
            let at = listen(vec![Then::Say(answer)]);
            let args: Vec<&str> = ["gh"].into_iter().chain(line.split(' ')).collect();
            let stdin = Box::new(Cursor::new("A text."));
            let wait = Duration::from_secs(20);
            let got = run_on(&at.sock, wait, stdin, &mut Shut(kind), &args);
            at.came();
            got
        };
        let line = "issue comment 7 --body-file -";
        let answer = good(Posted::new(CommentId::new("9"), web(9)));
        let (got, err) = shut(line, answer);
        assert_eq!(got, status, "{err}");
        let why = Error::from(kind);
        assert_eq!(err, format!("gh: {line}: answered, and the write is made, but its answer could not be printed: {why}. Read #7 before you ask again (tehas-forge)\n"));
        let read = "issue view 7 --json comments";
        let (got, err) = shut(read, good(p::Whole::<p::Comment>::default()));
        assert_eq!(got, status);
        assert!(!err.contains("is made"), "{err}");
    }
}

fn world() -> World {
    World::new()
        .named("acme/widget")
        .ticket(3, |t| t.title("The cycle's issue").text("Its text.\n"))
        .ticket(4, |t| t.title("Another one").text("Its own.\n"))
}

/// A cycle writes issues of its own and comments on its own, and neither
/// another's text nor any label. The answers are the fake site's.
#[test]
fn a_cycle_writes_its_issues_and_no_label() {
    let (_dir, path) = file("A new text.\n");
    let world = world();
    let forge = Forge::on(&world);
    let create = ["issue", "create", "--title", "Found", "--body-file", &path];
    let url = forge.gh(&create);
    let no = url.trim_end().rsplit('/').next().unwrap().to_string();
    let view = forge.gh(&["issue", "view", &no, "--json", "title,body,url"]);
    let view: serde_json::Value = serde_json::from_str(&view).unwrap();
    let want =
        serde_json::json!({"title": "Found", "body": "A new text.\n", "url": url.trim_end()});
    assert_eq!(view, want);

    let (_dir, second) = file("A second text.\n");
    let edited = forge.gh(&["issue", "edit", &no, "--body-file", &second]);
    assert_eq!(edited, url);
    let view = forge.gh(&["issue", "view", &no, "--json", "body"]);
    assert_eq!(view, "{\"body\":\"A second text.\\n\"}\n");
    let said = forge.gh(&["issue", "comment", "3", "--body-file", &path]);
    assert!(said.starts_with("https://") && said.lines().count() == 1);

    let made = world.wrote().len();
    assert_eq!(made, 3);
    for (line, why) in [
        (
            &["issue", "edit", "4", "--body-file", &path][..],
            "forbidden edit-scope: edits only issues this cycle created",
        ),
        (
            &["issue", "comment", "4", "--body-file", &path],
            "forbidden comment-scope: comments only on this cycle's own issue",
        ),
        (
            &["issue", "edit", "3", "--add-label", "docs"],
            "forbidden: this container may not ask this",
        ),
        (
            &["issue", "edit", "3", "--remove-label", "bug"],
            "forbidden: this container may not ask this",
        ),
        (
            &["label", "create", "bug", "--color", "ededed", "--force"],
            "forbidden: this container may not ask this",
        ),
    ] {
        let (status, out, err) = run_gh(&forge.sock, line);
        assert_eq!((status, out.as_str()), (1, ""), "{line:?}");
        assert!(err.contains(&format!(": {why}")), "{err}");
    }
    assert_eq!(world.wrote().len(), made, "a refused line wrote");
}

/// On a read-only instance a write ends 0, prints nothing on standard output
/// and says on standard error that nothing was written.
#[test]
fn a_read_only_cycle_writes_nothing_and_says_so() {
    let (_dir, path) = file("A text.\n");
    let world = world();
    let forge = Forge::read_only(&world);
    for line in [
        &["issue", "create", "--title", "t", "--body-file", &path][..],
        &["issue", "comment", "3", "--body-file", &path],
    ] {
        let (status, out, err) = run_gh(&forge.sock, line);
        assert_eq!((status, out.as_str()), (0, ""), "{err}");
        let said = line.join(" ");
        assert_eq!(
            err,
            format!(
                "gh: {said}: refused read-only: read-only: nothing was written (tehas-forge)\n"
            )
        );
    }
    assert!(world.wrote().is_empty());
}
