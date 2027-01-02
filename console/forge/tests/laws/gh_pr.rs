//! The lists, the diff, the comments and the reviews of the compatible face,
//! on composed answers of the ports and over the ports' fake site.

use std::path::Path;
use std::time::Duration;

use tehas_adapter_api::sockets::Port;
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::fake::World;
use tehas_ports::{self as p, ChangeState, Outcome, Unread, Verdict, Whole};

use crate::asks::{asks, bad, good};
use crate::common::{run_gh, run_on};
use crate::gh::{alice, facts, first, prints, stops, told, web};
use crate::gh_change::{branch, change, list, merged, no};
use crate::listener::{listen, unasked, Then};
use crate::served::Forge;

const CHANGES: &str = "code-host.changes";
const FACTS: &str = "code-host.facts";
const INCONSISTENT: &str = "unread inconsistent: the answer does not agree with itself";

fn made(n: u64, at: i64) -> p::ChangeDigest {
    let mut c = change(n);
    c.created = p::At::new(at);
    c
}

#[test]
fn a_list_has_the_newest_first_and_no_more_than_its_limit() {
    let all = || list(vec![made(5, 10), made(7, 30), made(6, 30), made(8, 20)]);
    prints(
        "pr list --limit 3 --json number",
        vec![all()],
        &[CHANGES],
        "[{\"number\":7},{\"number\":6},{\"number\":8}]\n",
    );
    prints(
        "pr list --limit 5 --json number",
        vec![list(vec![])],
        &[CHANGES],
        "[]\n",
    );
}

#[test]
fn a_list_is_asked_by_its_state_and_head() {
    use p::ChangeStates as S;
    for (line, states, head, bodies) in [
        ("--limit 5 --json number", S::Open, None, false),
        (
            "--state open --limit 5 --json number,body",
            S::Open,
            None,
            true,
        ),
        (
            "--state merged --limit 5 --json number",
            S::Merged,
            None,
            false,
        ),
        (
            "--state closed --limit 5 --json number",
            S::All,
            None,
            false,
        ),
        (
            "--state all --head fix/x --limit 5 --json number",
            S::All,
            Some("fix/x"),
            false,
        ),
    ] {
        let mut args = vec!["pr", "list"];
        args.extend(line.split(' '));
        let filter = p::ChangeFilter {
            states,
            head: head.map(branch),
            bodies,
            ..p::ChangeFilter::default()
        };
        first(
            &args,
            list(vec![]),
            (Port::CodeHost, "changes", (filter, p::ALL_MAX)),
        );
    }
}

#[test]
fn a_closed_list_has_the_merged_ones_and_no_open_one() {
    let mut done = made(6, 20);
    done.state = merged();
    let mut shut = made(7, 30);
    shut.state = ChangeState::Closed { at: p::At::new(40) };
    prints(
        "pr list --state closed --limit 9 --json number,state",
        vec![list(vec![made(5, 10), done.clone(), shut])],
        &[CHANGES],
        "[{\"number\":7,\"state\":\"CLOSED\"},{\"number\":6,\"state\":\"MERGED\"}]\n",
    );
    // An answer with what was not asked for is not told as one.
    stops(
        "pr list --state open --limit 9 --json number",
        vec![list(vec![done])],
        INCONSISTENT,
    );
    stops(
        "pr list --head other --limit 9 --json number",
        vec![list(vec![change(7)])],
        INCONSISTENT,
    );
    stops(
        "pr list --limit 9 --json number",
        vec![bad(Outcome::Unread(Unread::TooLarge))],
        "unread too-large: an item is too large to read whole",
    );
}

#[test]
fn a_forks_repository_is_left_out_and_said() {
    let mut fork = made(8, 40);
    fork.from_fork = true;
    let line = "pr list --limit 9 --json number,isCrossRepository,headRepository";
    let args: Vec<&str> = line.split(' ').collect();
    let answers = vec![list(vec![fork, made(7, 30)]), good(facts())];
    let (calls, status, out, err) = told(&args, answers);
    assert_eq!(
        (status, calls),
        (0, vec![CHANGES.to_string(), FACTS.to_string()])
    );
    let own = r#""headRepository":{"name":"widget","nameWithOwner":"Acme/widget"}"#;
    assert_eq!(
        out,
        format!(
            "[{{\"isCrossRepository\":true,\"number\":8}},{{{own},\"isCrossRepository\":false,\"number\":7}}]\n"
        )
    );
    let why = "headRepository of a pull request from a fork, for the adapter does not name it";
    assert_eq!(err, format!("gh: {line}: left out: {why} (tehas-forge)\n"));
}

fn part(bytes: &[u8]) -> Vec<u8> {
    wire::reply(&Reply::Chunk(bytes.to_vec()))
}

/// A run whose output need not be text.
fn bytes_of(sock: &Path, args: &[&str]) -> (u8, Vec<u8>, String) {
    let mut out = Vec::new();
    let stdin = Box::new(std::io::empty());
    let (status, err) = run_on(sock, Duration::from_secs(20), stdin, &mut out, args);
    (status, out, err)
}

fn diffed(answer: Vec<u8>) -> (u8, Vec<u8>, String) {
    let on = listen(vec![Then::Say(answer)]);
    let end = bytes_of(&on.sock, &["gh", "pr", "diff", "7"]);
    let sent = &asks(&on.came())[0];
    assert_eq!((sent.port, sent.method.as_str()), (Port::CodeHost, "diff"));
    let args: (p::ChangeNo, u64) = tehas_adapter_api::typed::decode(&sent.args).unwrap();
    assert_eq!(args, (no(7), 64 << 20));
    end
}

#[test]
fn a_diff_is_printed_byte_for_byte_once_it_is_whole() {
    let text = b"+a\r\n\xff\xc3\xa9\x07\xc2";
    let whole = [part(&text[..5]), part(&text[5..]), good(())].concat();
    assert_eq!(diffed(whole), (0, text.to_vec(), String::new()));
    assert_eq!(diffed(good(())), (0, Vec::new(), String::new()));
}

#[test]
fn a_diff_that_was_cut_prints_nothing() {
    let large = bad(Outcome::Unread(Unread::TooLarge));
    for end in [
        large,
        wire::reply(&Reply::Outcome(Outcome::Forbidden, None)),
    ] {
        let (status, out, err) = diffed([part(b"+a\n"), end].concat());
        assert_eq!((status, out), (1, Vec::new()));
        assert_eq!(err.lines().count(), 1);
    }
    let on = listen(vec![Then::Cut(part(b"+a\n"))]);
    let (status, out, _) = bytes_of(&on.sock, &["gh", "pr", "diff", "7"]);
    assert_eq!((status, out), (1, Vec::new()));
    // More than was asked for, though it ended well.
    let mut long = part(&vec![b'a'; 1 << 19]).repeat(128);
    long.extend(part(b"a"));
    long.extend(good(()));
    let on = listen(vec![Then::Cut(long)]);
    let (status, out, _) = bytes_of(&on.sock, &["gh", "pr", "diff", "7"]);
    assert_eq!((status, out.len()), (1, 0));
    // A stream in the answer of a call that has none.
    let line = ["pr", "view", "7", "--json", "number"];
    let on = listen(vec![Then::Say(
        [part(b"x"), list(vec![change(7)])].concat(),
    )]);
    let (status, out, _) = run_gh(&on.sock, &line);
    assert_eq!((status, out.as_str()), (1, ""));
}

#[test]
fn a_diff_too_large_is_told_in_both_forms_and_after_a_part() {
    let large = Outcome::Unread(Unread::TooLarge);
    let ends = [
        bad(large.clone()),
        wire::reply(&Reply::Outcome(large, None)),
    ];
    for end in ends {
        for prefix in [Vec::new(), part(b"+a\n")] {
            let (status, out, err) = diffed([prefix, end.clone()].concat());
            assert_eq!((status, out), (1, Vec::new()));
            assert_eq!(
                err,
                "gh: pr diff 7: unread too-large: #7 is too large to show as a diff: the code host gives no diff of a change this size, or the diff is longer than 64 MiB. Read it with git (tehas-forge)\n"
            );
        }
    }
}

#[test]
fn a_diff_malformed_keeps_its_own_line() {
    let malformed = Outcome::Unread(Unread::Malformed);
    for end in [
        bad(malformed.clone()),
        wire::reply(&Reply::Outcome(malformed, None)),
    ] {
        let (status, out, err) = diffed(end);
        assert_eq!((status, out), (1, Vec::new()));
        assert!(err.contains("unread malformed"), "{err}");
        assert!(!err.contains("too large to show as a diff"), "{err}");
    }
}

#[test]
fn a_diff_that_could_steer_a_terminal_is_refused_as_gh_does() {
    for text in [&b"+\x1b[2J\n"[..], b"+\xc2\x9b2J\n", b"\xc2\x80"] {
        let (status, out, err) = diffed([part(text), good(())].concat());
        assert_eq!((status, out), (1, Vec::new()));
        assert!(err.contains(": the diff contains terminal escape sequences "));
    }
    // Two parts that meet in the middle of one.
    let (status, ..) = diffed([part(b"+\xc2"), part(b"\x9b"), good(())].concat());
    assert_eq!(status, 1);
}

fn review(at: i64, by: Option<p::Account>, verdict: Verdict) -> (p::Review, p::ChangeReview) {
    let mut said = p::Review::new(verdict, p::At::new(at));
    said.by = by.clone();
    let id = u64::try_from(at).unwrap();
    let mut text = p::ChangeReview::new(id, p::At::new(at), format!("text {at}"), web(id));
    text.by = by;
    (said, text)
}

fn reviewed(all: Vec<(p::Review, p::ChangeReview)>) -> (p::Change, Vec<p::ChangeReview>) {
    let (said, texts) = all.into_iter().unzip();
    let mut whole = p::Change::new(change(7));
    whole.reviews = said;
    (whole, texts)
}

const REVIEWS: &str = "pr view 7 --json reviews";

#[test]
fn a_review_has_its_own_verdict_and_an_unknown_one_none() {
    let args: Vec<&str> = REVIEWS.split(' ').collect();
    let (whole, texts) = reviewed(vec![
        review(1, Some(alice()), Verdict::Approved),
        review(2, None, Verdict::ChangesAsked),
        review(3, Some(alice()), Verdict::Commented),
        review(4, Some(alice()), Verdict::Unknown),
    ]);
    let answers = vec![good(whole), good(Whole::new(texts))];
    let (_, status, out, err) = told(&args, answers);
    assert_eq!(status, 0);
    let read: serde_json::Value = serde_json::from_str(&out).unwrap();
    let row = |n: i64, login: &str| {
        serde_json::json!({
            "author": { "login": login }, "body": format!("text {n}"),
            "submittedAt": format!("1970-01-01T00:00:0{n}Z"),
            "url": format!("https://example.test/{n}"),
        })
    };
    let mut want = vec![
        row(1, "alice"),
        row(2, ""),
        row(3, "alice"),
        row(4, "alice"),
    ];
    want[0]["state"] = "APPROVED".into();
    want[1]["state"] = "CHANGES_REQUESTED".into();
    want[2]["state"] = "COMMENTED".into();
    assert_eq!(read, serde_json::json!({ "reviews": want }));
    assert!(err.contains(": left out: the state of a review "), "{err}");
}

/// Two reads, and a review came, went or changed places between them.
#[test]
fn a_verdict_is_never_put_to_another_review() {
    let one = || review(1, Some(alice()), Verdict::Approved);
    let two = || review(2, Some(alice()), Verdict::ChangesAsked);
    let nobody = || review(1, None, Verdict::Approved);
    for (said, texts) in [
        (vec![one()], vec![one(), two()]),
        (vec![one(), two()], vec![one()]),
        (vec![one(), two()], vec![two(), one()]),
        (vec![one()], vec![nobody()]),
    ] {
        let (whole, _) = reviewed(said);
        let (_, texts) = reviewed(texts);
        stops(
            REVIEWS,
            vec![good(whole), good(Whole::new(texts))],
            INCONSISTENT,
        );
    }
}

#[test]
fn a_line_beside_the_lists_and_the_diff_is_refused() {
    for line in [
        "pr list",
        "pr list --json number",
        "pr list --limit 0 --json number",
        "pr list --limit 5 --json number,author",
        "pr list --state draft --limit 5 --json number",
        "pr list --head alice:fix/x --limit 5 --json number",
        "pr list --head  --limit 5 --json number",
        "pr list --base main --limit 5 --json number",
        "pr diff",
        "pr diff 7 --patch",
        "pr diff 7 --name-only",
        "pr diff fix/x",
        "pr view 7 --json comments,number",
        "pr view 7 --json reviews --jq .state",
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        unasked(|sock| {
            let (status, out, _) = run_gh(sock, &args);
            assert_eq!((status, out.as_str()), (64, ""), "{line}");
        });
    }
}

#[test]
fn lists_talk_and_a_diff_through_a_supervisor() {
    let at = p::At::new(5);
    let world = World::new()
        .named("acme/widget")
        .change(7, "fix/x", |c| c.title("A").talk(1, "alice", at, "Said."))
        .change(8, "fork/x", |c| c.title("B").fork(true));
    let forge = Forge::on(&world);
    let json = |line: &str| -> serde_json::Value {
        let args: Vec<&str> = line.split(' ').collect();
        serde_json::from_str(&forge.gh(&args)).expect("JSON")
    };
    let rows =
        json("pr list --head fix/x --limit 5 --json number,headRepository,isCrossRepository");
    let from = serde_json::json!({ "name": "widget", "nameWithOwner": "acme/widget" });
    assert_eq!(
        rows,
        serde_json::json!([{ "number": 7, "isCrossRepository": false, "headRepository": from }])
    );
    let said = json("pr view 7 --json comments");
    assert_eq!(said["comments"][0]["body"], "Said.");
    assert_eq!(said["comments"][0]["author"]["login"], "alice");
    assert_eq!(json(REVIEWS), serde_json::json!({ "reviews": [] }));
    assert_eq!(forge.gh(&["pr", "diff", "7"]), "");
    let (status, _, err) = run_gh(&forge.sock, &["pr", "diff", "99"]);
    assert_eq!(status, 1);
    assert!(err.contains(": not-found: "), "{err}");
    assert!(world.wrote().is_empty(), "a read wrote");
}
