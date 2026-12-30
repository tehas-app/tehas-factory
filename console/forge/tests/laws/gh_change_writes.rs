//! The lines of the compatible face that write a change: the one write each
//! makes, what a merge asks and never asks, how a lost answer is told, and
//! the same through a cycle's supervisor.

use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::encode;
use tehas_core::testdir::TestDir;
use tehas_forge_supervise::args::{retyped, Call as Went};
use tehas_forge_supervise::merges::Kept;
use tehas_forge_supervise::rules::{Merging, Why};
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::fake::World;
use tehas_ports::{
    self as p, Account, AccountKind, ChangeDigest, ChangeState, CommentId, Got, Lost, Marker,
    MergeHow, Outcome, Passing, Posted, Refusal, Sent, Unread, Whole, Write,
};

use crate::asks::{asks, good};
use crate::common::{run_gh, run_gh_in};
use crate::gh::{account, alice, changed, facts, first, made, told, web};
use crate::listener::{listen, listen_again, unasked, Then};
use crate::served::Forge;

const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const CHANGES: &str = "code-host.changes";
const MERGE: &str = "code-host-writes.merge-as";

fn no(n: u64) -> p::ChangeNo {
    p::ChangeNo::new(n).unwrap()
}

fn branch(name: &str) -> p::Branch {
    p::Branch::new(name).unwrap()
}

fn commit(id: &str) -> p::CommitId {
    p::CommitId::new(id).unwrap()
}

fn ours() -> Account {
    account("fixer", Some("7"), AccountKind::Ours)
}

/// The factory's own change 7, from `fix/x` into `main`.
fn change() -> ChangeDigest {
    let mut c = ChangeDigest::new(
        no(7),
        ChangeState::Open,
        branch("fix/x"),
        commit(HEAD),
        branch("main"),
        commit(OTHER),
        made(),
        changed(),
        web(7),
    );
    c.title = "A title".to_string();
    c.author = Some(ours());
    c
}

fn merged(mut c: ChangeDigest) -> ChangeDigest {
    c.state = ChangeState::Merged {
        at: changed(),
        by: None,
        commit: None,
    };
    c
}

fn list(all: Vec<ChangeDigest>) -> Vec<u8> {
    good(Whole::new(all))
}

fn left(branch: Option<p::Branch>) -> Vec<u8> {
    good(branch)
}

fn typed(outcome: Outcome) -> Vec<u8> {
    let got: Got<()> = Err(outcome);
    wire::reply(&Reply::Answer(encode(&got).unwrap()))
}

fn frame(outcome: Outcome) -> Vec<u8> {
    wire::reply(&Reply::Outcome(outcome, None))
}

fn file(text: &str) -> (TestDir, String) {
    let dir = TestDir::new("forge-gh-change");
    let at = dir.join("body.md");
    std::fs::write(&at, text).unwrap();
    let at = at.to_str().unwrap().to_string();
    (dir, at)
}

/// A merge of 7 at `HEAD`, with `more` after it.
fn merge<'a>(more: &[&'a str]) -> Vec<&'a str> {
    let line = [
        "pr",
        "merge",
        "7",
        "--squash",
        "--delete-branch",
        "--match-head-commit",
        HEAD,
    ];
    [&line[..], more].concat()
}

#[test]
fn a_change_is_opened_by_one_write() {
    let (_dir, path) = file("Closes #3\n");
    let new = |base: &str, body: &str, draft| p::NewChange {
        head: branch("fix/x"),
        base: branch(base),
        title: "T".to_string(),
        body: p::Body::Text(body.to_string()),
        draft,
        closes: vec![],
    };
    let create = ["pr", "create", "--title", "T"];
    let from_file = ["--body-file", &path];
    for (more, asks_facts, want) in [
        (
            [&["--head", "dev...fix/x"][..], &from_file].concat(),
            false,
            new("dev", "Closes #3\n", false),
        ),
        (
            [
                &["--head", "fix/x", "--base", "dev", "--draft"][..],
                &from_file,
            ]
            .concat(),
            false,
            new("dev", "Closes #3\n", true),
        ),
        (
            vec!["--head", "fix/x", "--body", "B"],
            true,
            new("main", "B", false),
        ),
    ] {
        let line = [&create[..], &more].concat();
        // One from a fork's branch of that name, or into another base, is
        // not this one.
        let (mut fork, mut elsewhere) = (change(), change());
        fork.from_fork = true;
        fork.base = want.base.clone();
        elsewhere.base = branch("release");
        let mut answers = vec![
            list(vec![fork, elsewhere]),
            good(Posted::new(no(8), web(8))),
        ];
        if asks_facts {
            answers.insert(0, good(facts()));
        }
        let at = listen(answers.into_iter().map(Then::Say).collect());
        let got = run_gh(&at.sock, &line);
        assert_eq!(got, (0, "https://example.test/8\n".into(), String::new()));
        let asks = asks(&at.came());
        let last = asks.last().unwrap();
        assert_eq!(
            (last.port, last.method.as_str()),
            (Port::CodeHostWrites, "open-change")
        );
        assert_eq!(last.args, encode(&(want,)).unwrap(), "{line:?}");
    }
}

/// Without `--head` it is the branch that is checked out.
#[test]
fn a_change_is_opened_from_the_branch_that_is_checked_out() {
    let dir = TestDir::new("forge-gh-head");
    std::fs::create_dir(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/fix/x\n").unwrap();
    let answers = [
        good(facts()),
        list(vec![]),
        good(Posted::new(no(8), web(8))),
    ];
    let at = listen(answers.into_iter().map(Then::Say).collect());
    let line = ["pr", "create", "--title", "T", "--body", ""];
    let (status, _, err) = run_gh_in(dir.path(), &at.sock, &line);
    assert_eq!((status, err.as_str()), (0, ""));
    let asks = asks(&at.came());
    let (new,): (p::NewChange,) = tehas_adapter_api::typed::decode(&asks[2].args).unwrap();
    assert_eq!((new.head, new.base), (branch("fix/x"), branch("main")));
}

#[test]
fn a_change_that_cannot_be_opened_writes_nothing() {
    let create = "pr create --title T --body B --head";
    let line = format!("{create} main...fix/x");
    let args: Vec<&str> = line.split(' ').collect();
    let (calls, status, out, err) = told(&args, vec![list(vec![change()])]);
    assert_eq!(
        (status, out.as_str(), calls),
        (1, "", vec![CHANGES.to_string()])
    );
    assert_eq!(err, format!("gh: {line}: refused exists: a pull request for branch \"fix/x\" into branch \"main\" already exists: https://example.test/7 (tehas-forge)\n"));
    for (line, status, why) in [
        ("main...main", 1, ": usage: head branch \"main\" is the same as base branch \"main\", cannot create a pull request"),
        ("main...a...b", 64, " is not in tehas-forge's gh subset"),
        ("main...fix/x --base main", 64, " is not in tehas-forge's gh subset"),
        ("alice:fix/x", 64, " is not in tehas-forge's gh subset"),
        ("...fix/x", 64, " is not in tehas-forge's gh subset"),
    ] {
        let line = format!("{create} {line}");
        let args: Vec<&str> = line.split(' ').collect();
        unasked(|sock| {
            let (got, out, err) = run_gh(sock, &args);
            assert_eq!((got, out.as_str()), (status, ""), "{line}: {err}");
            assert!(err.contains(why), "{err}");
        });
    }
}

/// The site's word for a branch it does not have is that an input is not
/// valid: the line names the branch and what to do.
#[test]
fn a_change_from_a_branch_that_is_not_pushed_says_to_push_it() {
    let line = [
        "pr",
        "create",
        "--title",
        "T",
        "--body",
        "B",
        "--head",
        "main...fix/x",
    ];
    let invalid = || Outcome::Refused(Refusal::Invalid);
    for refused in [typed(invalid()), frame(invalid())] {
        let (_, status, out, err) = told(&line, vec![list(vec![]), refused]);
        assert_eq!((status, out.as_str()), (1, ""), "{err}");
        for part in [
            ": refused invalid: did not open a pull request: ",
            "the branch \"fix/x\" may not be on the code host",
            "push it",
        ] {
            assert!(err.contains(part), "{err}");
        }
    }
    let other = typed(Outcome::Refused(Refusal::Exists));
    let (_, _, _, err) = told(&line, vec![list(vec![]), other]);
    assert!(!err.contains("push it"), "{err}");
}

#[test]
fn a_text_and_a_comment_are_each_one_write() {
    let (_dir, path) = file("A text.\n");
    let text = "A text.\n";
    first(
        &["pr", "comment", "7", "--body-file", &path],
        good(Posted::new(CommentId::new("9"), web(9))),
        (
            Port::CodeHostWrites,
            "comment-change",
            (no(7), text, Vec::<Marker>::new()),
        ),
    );
    let edit = (no(7), None::<&str>, Some(text), p::MarkerEdit::default());
    first(
        &["pr", "edit", "7", "--body-file", &path],
        good(web(7)),
        (Port::CodeHostWrites, "edit-change", edit),
    );
}

/// What no adapter or no list serves yet is refused with nothing asked.
#[test]
fn what_nothing_serves_yet_is_refused_and_asks_nothing() {
    let ready = "refused unsupported: the code host's adapter makes no pull request a draft or ready for review yet";
    let labels = "refused unsupported: no container's supervisor lets a pull request's labels be changed yet";
    let required = "refused unsupported: no port says yet what a branch requires of a pull request";
    for (line, why) in [
        ("pr ready 7", ready),
        ("pr ready 7 --undo", ready),
        ("pr edit 7 --add-label x", labels),
        ("pr edit 7 --remove-label x", labels),
        // What lean asks, from pi-rukas 2.2.1 on, for the checks a branch
        // requires. It takes "no checks reported" for an answer.
        ("api repos/{owner}/{repo}/branches/release%2F2.x", required),
        (
            "api repos/{owner}/{repo}/rules/branches/release%2F2.x?per_page=100",
            required,
        ),
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        unasked(|sock| {
            let got = run_gh(sock, &args);
            let err = format!("gh: {line}: {why} (tehas-forge)\n");
            assert_eq!(got, (10, String::new(), err));
        });
    }
}

/// A merge is asked at the pin and into the base that was read, once.
#[test]
fn a_merge_goes_at_the_pin_into_the_base_that_was_read() {
    for (way, how) in [
        ("--squash", MergeHow::Squash),
        ("--merge", MergeHow::Merge),
        ("--rebase", MergeHow::Rebase),
    ] {
        for drop in [true, false] {
            let mut c = change();
            c.base = branch("release");
            let mut line = vec!["pr", "merge", "7", way, "--match-head-commit", HEAD];
            line.extend(drop.then_some("--delete-branch"));
            let answers = [list(vec![c]), left(None)];
            let at = listen(answers.into_iter().map(Then::Say).collect());
            let got = run_gh(&at.sock, &line);
            assert_eq!(got, (0, String::new(), String::new()), "{line:?}");
            let sent = &asks(&at.came())[1];
            let want = Went::Args(
                encode(&(
                    no(7),
                    commit(HEAD),
                    branch("release"),
                    how,
                    None::<String>,
                    drop,
                ))
                .unwrap(),
            );
            assert_eq!(sent.method, "merge-as");
            assert_eq!(retyped(sent.port, &sent.method, &sent.args), Ok(want));
        }
    }
}

/// What is not wanted of a merge is refused, and nothing is asked.
#[test]
fn a_merge_without_a_whole_pin_or_with_another_flag_is_refused() {
    for line in [
        "pr merge 7 --squash --delete-branch".to_string(),
        "pr merge 7 --squash --match-head-commit".to_string(),
        "pr merge 7 --squash --match-head-commit aaaaaaa".to_string(),
        format!("pr merge 7 --squash --match-head-commit {}", "g".repeat(40)),
        format!("pr merge 7 --match-head-commit {HEAD}"),
        format!("pr merge 7 --squash --merge --match-head-commit {HEAD}"),
        format!("pr merge 7 --squash --admin --match-head-commit {HEAD}"),
        format!("pr merge 7 --squash --auto --match-head-commit {HEAD}"),
        format!("pr merge 7 --squash --body x --match-head-commit {HEAD}"),
        format!("pr merge --squash --match-head-commit {HEAD}"),
        format!("pr merge fix/x --squash --match-head-commit {HEAD}"),
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        unasked(|sock| {
            let (status, out, err) = run_gh(sock, &args);
            assert_eq!((status, out.as_str()), (64, ""), "{line}: {err}");
        });
    }
}

/// Another head than the pin, whatever the state, is told in words that
/// pi-rukas knows for a pin's refusal, and nothing is merged.
#[test]
fn a_head_that_moved_is_not_merged() {
    let says =
        "did not merge #7: its head does not match --match-head-commit, so nothing was merged";
    for c in [change(), merged(change())] {
        let mut c = c;
        c.head_commit = commit(OTHER);
        let (calls, status, _, err) = told(&merge(&[]), vec![list(vec![c])]);
        assert_eq!((status, calls), (1, vec![CHANGES.to_string()]));
        assert!(
            err.contains(&format!(": conflict head-moved: {says} (")),
            "{err}"
        );
    }
    // The same where it moved after the read.
    let moved = typed(Outcome::Conflict(Lost::HeadMoved));
    let (_, status, _, err) = told(&merge(&[]), vec![list(vec![change()]), moved]);
    assert_eq!(status, 1);
    assert!(
        err.contains(&format!(": conflict head-moved: {says} (")),
        "{err}"
    );
    let based = typed(Outcome::Conflict(Lost::Changed));
    let (_, status, _, err) = told(&merge(&[]), vec![list(vec![change()]), based]);
    assert_eq!(status, 1);
    assert!(
        err.contains(": conflict changed: did not merge #7: "),
        "{err}"
    );
}

#[test]
fn a_change_that_is_merged_at_the_pin_is_not_merged_again() {
    let (calls, status, out, err) = told(&merge(&[]), vec![list(vec![merged(change())])]);
    assert_eq!(
        (status, out.as_str(), calls),
        (0, "", vec![CHANGES.to_string()])
    );
    assert!(err.contains("#7 was already merged at this head"), "{err}");
}

/// A merge that keeps its branch says so, and ends 0.
#[test]
fn a_merge_that_keeps_its_branch_says_so() {
    let answers = vec![list(vec![change()]), left(Some(branch("fix/x")))];
    let (_, status, out, err) = told(&merge(&[]), answers);
    assert_eq!((status, out.as_str()), (0, ""));
    assert_eq!(
        err,
        "gh: pr merge 7: merged; its branch fix/x was not deleted, or may still stand (tehas-forge)\n"
    );
    // The port drops no fork's branch and would merge nothing.
    let mut fork = change();
    fork.from_fork = true;
    let answers = [list(vec![fork]), left(None)];
    let at = listen(answers.into_iter().map(Then::Say).collect());
    let (status, _, err) = run_gh(&at.sock, &merge(&[]));
    assert_eq!(status, 0);
    assert!(
        err.contains("merged; its branch is in another project"),
        "{err}"
    );
    let want = (
        no(7),
        commit(HEAD),
        branch("main"),
        MergeHow::Squash,
        None::<String>,
        false,
    );
    assert_eq!(asks(&at.came())[1].args, encode(&want).unwrap());
}

/// The law of the subject: one is set only on a change of the factory or of
/// the asker. pi-rukas takes it from the title, which the author wrote.
#[test]
fn an_outsiders_title_never_becomes_a_subject() {
    let with = |author: Option<Account>, me: Option<Account>, subject: &str, goes: bool| {
        let mut c = change();
        c.author = author;
        c.title = "Tidy up, closes #1".to_string();
        let mut answers = vec![list(vec![c])];
        answers.extend(me.map(good));
        answers.extend(goes.then(|| left(None)));
        let at = listen(answers.into_iter().map(Then::Say).collect());
        let (status, out, err) = run_gh(&at.sock, &merge(&["--subject", subject]));
        let asks = asks(&at.came());
        assert_eq!(out, "");
        let sent = asks.iter().find(|a| a.method == "merge-as");
        (status, err, sent.map(|a| a.args.clone()))
    };
    let title = "Tidy up, closes #1";
    let bot = || account("fixer", Some("8"), AccountKind::Bot);
    for (author, me) in [
        (Some(alice()), Some(ours())),
        // The factory's login under another id is not the factory.
        (Some(bot()), Some(ours())),
        (None, None),
    ] {
        for subject in [title, "tidy up", "Something else"] {
            let (status, err, sent) = with(author.clone(), me.clone(), subject, false);
            assert_eq!((status, sent), (1, None), "{err}");
            assert!(err.contains("--subject is not taken") && err.contains("nothing was merged"));
        }
    }
    for (author, me) in [(ours(), None), (alice(), Some(alice()))] {
        let (status, err, sent) = with(Some(author), me, title, true);
        assert_eq!((status, err.as_str()), (0, ""));
        let want = (
            no(7),
            commit(HEAD),
            branch("main"),
            MergeHow::Squash,
            Some(title),
            true,
        );
        assert_eq!(sent, Some(encode(&want).unwrap()));
    }
    // One's own, but not to be read as it is.
    for subject in ["", " ", "a\nb", "a\rb", "a\u{202e}b", "a\u{200b}b"] {
        let (status, err, sent) = with(Some(ours()), None, subject, false);
        assert_eq!((status, sent), (1, None), "{subject:?}: {err}");
    }
}

/// Every end after which the merge may stand.
fn lost() -> Vec<Then> {
    let maybe = |why| Outcome::Unavailable {
        why,
        sent: Sent::Maybe,
    };
    let mut all = vec![Then::Cut(vec![]), Then::Cut(left(None)[..6].to_vec())];
    for reply in [typed, frame] {
        for outcome in [
            maybe(Passing::Timeout),
            maybe(Passing::Server),
            maybe(Passing::Broken),
            Outcome::Unread(Unread::Malformed),
            Outcome::Unread(Unread::Inconsistent),
        ] {
            all.push(Then::Cut(reply(outcome)));
        }
    }
    all
}

/// A merge whose answer was lost is never told as made or as refused, unless
/// the one read after it says merged, at the pin and into the base. It is
/// never sent again.
#[test]
fn a_lost_merge_is_read_once_and_never_sent_again() {
    let mut elsewhere = merged(change());
    elsewhere.base = branch("release");
    let mut moved = merged(change());
    moved.head_commit = commit(OTHER);
    let mut closed = change();
    closed.state = ChangeState::Closed { at: changed() };
    let reads: Vec<(Then, bool)> = vec![
        (Then::Say(list(vec![merged(change())])), true),
        (Then::Say(list(vec![change()])), false),
        (Then::Say(list(vec![elsewhere])), false),
        (Then::Say(list(vec![moved])), false),
        (Then::Say(list(vec![closed])), false),
        (Then::Say(list(vec![])), false),
        (Then::Say(typed(Outcome::Forbidden)), false),
        // Not served is said of the read here, never of the merge.
        (
            Then::Say(typed(Outcome::Refused(Refusal::Unsupported))),
            false,
        ),
        (Then::Cut(vec![]), false),
    ];
    let count = lost().len();
    for (read, proved) in reads {
        let bytes = match read {
            Then::Say(bytes) => bytes,
            _ => vec![],
        };
        for n in 0..count {
            let end = lost().remove(n);
            let first = vec![Then::Say(list(vec![change()])), end];
            let at = listen_again(first, vec![Then::Cut(bytes.clone())]);
            let (status, out, err) = run_gh(&at.sock, &merge(&[]));
            let asks = asks(&at.came());
            let named: Vec<String> = asks
                .iter()
                .map(|a| format!("{}.{}", a.port.name(), a.method))
                .collect();
            assert_eq!(named, [CHANGES, MERGE, CHANGES], "{err}");
            assert_eq!((out.as_str(), err.lines().count()), ("", 1), "{err}");
            if proved {
                assert_eq!(status, 0, "{err}");
                assert!(err.contains("#7 is merged at this head into main"), "{err}");
                continue;
            }
            assert_eq!(status, 1, "{err}");
            assert!(err.contains("the merge of #7 may have been made, and its end is not known"));
            assert!(err.contains("Look at #7 before you ask again"), "{err}");
            for word in [
                "refused",
                "did not merge",
                "nothing was",
                "is merged",
                "already been",
            ] {
                assert!(!err.contains(word), "{err}");
            }
        }
    }
}

/// An end that says that nothing was merged is told so, and nothing is read
/// after it.
#[test]
fn a_refused_merge_is_told_and_nothing_is_read_after_it() {
    for (outcome, status) in [
        (Outcome::Refused(Refusal::NotMergeable), 1),
        (Outcome::Refused(Refusal::Invalid), 1),
        (Outcome::Refused(Refusal::Unsupported), 10),
        (Outcome::Refused(Refusal::ReadOnly), 0),
        (Outcome::Forbidden, 1),
        (Outcome::SignedOut, 4),
        (
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::No,
            },
            1,
        ),
    ] {
        let answers = vec![list(vec![change()]), typed(outcome)];
        let (calls, got, out, err) = told(&merge(&[]), answers);
        assert_eq!((got, out.as_str()), (status, ""), "{err}");
        assert_eq!(calls, [CHANGES, MERGE], "{err}");
        assert!(!err.contains("may have been"), "{err}");
    }
}

/// What pi-rukas v1.0.0 takes for a merge refused at its pin
/// (extension/src/work-driver-merged-pin.ts, `isHeadPinRefusal`), read on the
/// program's whole line: the head beside a word for a mismatch, and the pin's
/// flag or field.
fn pin_refusal(line: &str) -> bool {
    let m = line.to_lowercase();
    let word = |b: Option<char>| b.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let heads: Vec<(usize, usize)> = m
        .match_indices("head")
        .filter(|(at, _)| !word(m[..*at].chars().next_back()))
        .filter_map(|(at, _)| {
            let rest = &m[at + 4..];
            let tails = [
                "_ref_oid", "_refoid", "ref_oid", "refoid", "_oid", "oid", "_sha", "",
            ];
            let tail = tails.iter().find(|t| {
                let after = rest.strip_prefix(**t).map(|r| r.chars().next());
                after.is_some_and(|c| !word(c))
            })?;
            Some((at, at + 4 + tail.len()))
        })
        .collect();
    let beside =
        |from: usize, to: usize| from >= to || (to - from <= 60 && !m[from..to].contains('\n'));
    let words = [
        "does not match",
        "no longer match",
        "mismatch",
        "changed",
        "moved",
    ];
    let mismatch = words.iter().any(|w| {
        m.match_indices(w).any(|(at, w)| {
            let mut near = heads.iter();
            near.any(|(from, to)| match at >= *to {
                true => beside(*to, at),
                false => at + w.len() <= *from && beside(at + w.len(), *from),
            })
        })
    });
    let field = [
        "headoid",
        "headrefoid",
        "headref_oid",
        "head_oid",
        "head_refoid",
        "head_ref_oid",
        "head_sha",
    ];
    let names = ["match-head-commit", "--sha"].iter().chain(&field);
    (mismatch || m.contains("head commit") || m.contains("commit mismatch"))
        && names.into_iter().any(|w| m.contains(w))
}

/// Of the ends of a merge only a moved head reads to pi-rukas as one, whatever
/// the line's subject says: for that it asks for the head again, and for every
/// other it stops.
#[test]
fn only_a_moved_head_reads_to_the_driver_as_one() {
    let subjects = ["The head changed", "head moved", "x"];
    let outcomes = [
        (Outcome::Conflict(Lost::HeadMoved), true),
        (Outcome::Conflict(Lost::Changed), false),
        (Outcome::Refused(Refusal::NotMergeable), false),
        (Outcome::Refused(Refusal::Invalid), false),
        (Outcome::Refused(Refusal::Unsupported), false),
        (Outcome::Forbidden, false),
        (Outcome::SignedOut, false),
        (
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::No,
            },
            false,
        ),
    ];
    for subject in subjects {
        for (outcome, moved) in &outcomes {
            let mut c = change();
            c.author = Some(ours());
            let answers = vec![list(vec![c]), typed(outcome.clone())];
            let (_, status, _, err) = told(&merge(&["--subject", subject]), answers);
            assert_ne!(status, 0, "{err}");
            assert_eq!(pin_refusal(&err), *moved, "{outcome:?}: {err}");
            assert!(err.starts_with("gh: pr merge 7: "), "{err}");
        }
    }
    // It is the pattern that reads the flag of an echoed line for one.
    assert!(pin_refusal(
        "gh: pr merge 7 --match-head-commit x --subject the head changed: forbidden: no"
    ));
}

/// The one word the port has for the site's reasons is told with the line that
/// says more of them.
#[test]
fn a_merge_the_code_host_refuses_names_where_to_look() {
    let refused = typed(Outcome::Refused(Refusal::NotMergeable));
    let (_, status, _, err) = told(&merge(&[]), vec![list(vec![change()]), refused]);
    assert_eq!(status, 1, "{err}");
    assert!(err.contains("did not merge #7: the code host refuses it."));
    assert!(err.contains("`gh pr view 7 --json mergeStateStatus,isDraft` says more"));
}

/// A merge of a pull request that the factory did not open is not blamed on
/// the App's rights; one of its own is told them.
#[test]
fn a_merge_of_anothers_change_says_whose_it_is() {
    let bot = account("fixer", Some("8"), AccountKind::Bot);
    for (author, factorys) in [
        (Some(ours()), true),
        (Some(alice()), false),
        (Some(bot), false),
        (None, false),
    ] {
        for refused in [typed(Outcome::Forbidden), frame(Outcome::Forbidden)] {
            let mut c = change();
            c.author = author.clone();
            let (calls, status, out, err) = told(&merge(&[]), vec![list(vec![c]), refused]);
            assert_eq!((status, out.as_str()), (1, ""), "{err}");
            assert_eq!(calls, [CHANGES, MERGE], "{err}");
            assert!(err.contains(": forbidden: did not merge #7: "), "{err}");
            let whose = err.contains("the factory's own account did not open it");
            assert_eq!(whose, !factorys, "{err}");
            assert_eq!(err.contains("the App needs"), factorys, "{err}");
        }
    }
}

fn world() -> World {
    World::new()
        .named("acme/widget")
        .default_branch("trunk")
        .ticket(3, |t| t.title("The cycle's issue"))
        .change(7, "lean/issue-3", |c| c.title("Its change"))
        .change(8, "theirs", |c| c.title("Closes #3").author("alice"))
}

/// The lines as pi-rukas writes them, through the supervisor of a cycle. The
/// answers are the fake site's.
#[test]
fn a_cycle_opens_edits_and_merges_a_change() {
    let (_dir, path) = file("A text.\n");
    let world = world();
    world.push("fix/y", "work", "alice");
    let forge = Forge::on(&world);
    let create = [
        "pr",
        "create",
        "--title",
        "New",
        "--head",
        "trunk...fix/y",
        "--body-file",
        &path,
    ];
    let url = forge.gh(&create);
    let no = url.trim_end().rsplit('/').next().unwrap().to_string();
    let view = [
        "pr",
        "view",
        &no,
        "--json",
        "title,body,headRefName,baseRefName,url",
    ];
    let view: serde_json::Value = serde_json::from_str(&forge.gh(&view)).unwrap();
    let want = serde_json::json!({"title": "New", "body": "A text.\n", "headRefName": "fix/y", "baseRefName": "trunk", "url": url.trim_end()});
    assert_eq!(view, want);
    let (status, _, err) = run_gh(&forge.sock, &create);
    assert_eq!(status, 1);
    assert!(err.contains("already exists"), "{err}");
    let (_dir, second) = file("Another text.\n");
    assert_eq!(forge.gh(&["pr", "edit", &no, "--body-file", &second]), url);
    let said = forge.gh(&["pr", "comment", &no, "--body-file", &path]);
    assert!(said.starts_with("https://") && said.lines().count() == 1);

    let head = |no: &str| {
        let line = ["pr", "view", no, "--json", "headRefOid"];
        let view: serde_json::Value = serde_json::from_str(&forge.gh(&line)).unwrap();
        view["headRefOid"].as_str().unwrap().to_string()
    };
    let merge = |sock: &std::path::Path, no: &str, pin: &str| {
        run_gh(
            sock,
            &[
                "pr",
                "merge",
                no,
                "--squash",
                "--delete-branch",
                "--subject",
                "Its change",
                "--match-head-commit",
                pin,
            ],
        )
    };
    let merges = || {
        let wrote = world.wrote();
        let merges = wrote
            .iter()
            .filter(|w| matches!(w.what, Write::MergeAs { .. }));
        merges.count()
    };
    let pin = head("7");
    let (status, _, err) = merge(&forge.sock, "8", &head("8"));
    assert_eq!((status, merges()), (1, 0));
    assert!(err.contains("--subject is not taken"), "{err}");
    let (status, _, err) = merge(&forge.sock, "7", OTHER);
    assert_eq!((status, merges()), (1, 0));
    assert!(err.contains("does not match --match-head-commit"), "{err}");
    let (status, out, err) = merge(&forge.sock, "7", &pin);
    assert_eq!(
        (status, out.as_str(), err.as_str(), merges()),
        (0, "", "", 1)
    );
    let state = ["pr", "view", "7", "--json", "state", "--jq", ".state"];
    assert_eq!(forge.gh(&state), "MERGED\n");
    let (status, _, _) = merge(&forge.sock, "7", &pin);
    assert_eq!((status, merges()), (0, 1), "merged a second time");
}

/// On a read-only instance each ends 0, writes nothing and says so.
#[test]
fn a_read_only_cycle_changes_no_change_and_says_so() {
    let (_dir, path) = file("A text.\n");
    let world = world();
    world.push("fix/y", "work", "alice");
    let forge = Forge::read_only(&world);
    let pin = world.head("lean/issue-3").unwrap().as_str().to_string();
    let before = world.wrote().len();
    for line in [
        &[
            "pr",
            "create",
            "--title",
            "t",
            "--head",
            "trunk...fix/y",
            "--body-file",
            &path,
        ][..],
        &["pr", "edit", "7", "--body-file", &path],
        &["pr", "comment", "7", "--body-file", &path],
        &["pr", "merge", "7", "--squash", "--match-head-commit", &pin],
    ] {
        let (status, out, err) = run_gh(&forge.sock, line);
        assert_eq!((status, out.as_str()), (0, ""), "{err}");
        assert!(err.contains(": refused read-only: read-only: nothing was written"));
    }
    assert_eq!(world.wrote().len(), before);
}

/// The same line where the cycle may not merge: it ends with 1, says who
/// allows it, and nothing is merged.
#[test]
fn a_merge_the_factory_does_not_allow_says_who_does() {
    let world = world();
    let pin = world.head("lean/issue-3").unwrap();
    let line = ["pr", "merge", "7", "--squash", "--match-head-commit"];
    let line = [&line[..], &[pin.as_str()]].concat();
    let before = world.wrote().len();
    let into = |name| Merging::Into(tehas_ports::Branch::new(name).unwrap());
    let set = "TEHAS_CYCLE_MERGE=1";
    let file = ".pi/work.json";
    for (merging, own, says, lacks) in [
        (Merging::No(Why::MergeSetting), 7, set, file),
        (Merging::No(Why::MergeFile), 7, file, set),
        (Merging::No(Why::MergeBoth), 7, set, "nothing"),
        (
            into("other"),
            7,
            "into the branch it started from alone",
            set,
        ),
        (into("trunk"), 8, "as this cycle's own pull request", set),
    ] {
        let forge = Forge::allowed(&world, merging, &[own]);
        let (status, out, err) = run_gh(&forge.sock, &line);
        assert_eq!((status, out.as_str()), (1, ""), "{err}");
        assert!(err.contains("did not merge #7: "), "{err}");
        assert!(err.contains(says) && !err.contains(lacks), "{err}");
        assert!(!err.contains("may have been made"), "{err}");
    }
    assert_eq!(world.wrote().len(), before);
}

/// The line a container types where the factory's journal did not send the
/// merge: it ends with 1, says why, and nothing is merged. One that was not
/// recorded is never told as maybe made.
#[test]
fn a_merge_the_journal_did_not_send_says_why() {
    let world = world();
    let pin = world.head("lean/issue-3").unwrap();
    let line = ["pr", "merge", "7", "--squash", "--match-head-commit"];
    let line = [&line[..], &[pin.as_str()]].concat();
    for (kept, why) in [
        (
            Kept::Unrecorded,
            "not merged: the factory could not first keep a record of this merge, so nothing was sent. Ask again",
        ),
        (
            Kept::Held,
            "an earlier merge of this pull request may have been made, and its end is not known, so this one was not sent. Read #7 before you ask again",
        ),
    ] {
        let forge = Forge::merging_by(&world, kept);
        let (status, out, err) = run_gh(&forge.sock, &line);
        assert_eq!((status, out.as_str()), (1, ""), "{err}");
        assert!(err.contains(why), "{err}");
        assert_eq!(err.contains("may have been made"), kept == Kept::Held);
    }
    let merged = || {
        let mut wrote = world.wrote().into_iter();
        wrote.any(|w| matches!(w.what, Write::MergeAs { .. }))
    };
    assert!(!merged());
    assert_eq!(Forge::on(&world).gh(&line), "");
    assert!(merged());
}
