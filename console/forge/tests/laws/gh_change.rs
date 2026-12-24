//! The lines of the compatible face that read a change, on composed answers
//! of the ports, and through a cycle's supervisor over the ports' fake site.

use std::path::Path;

use tehas_adapter_api::sockets::Port;
use tehas_core::testdir::TestDir;
use tehas_ports::fake::World;
use tehas_ports::{self as p, ChangeState, Mergeable, NotMergeable, Whole};

use crate::asks::{asks, good};
use crate::common::{run_gh, run_gh_in};
use crate::gh::{account, alice, changed, facts, first, made, prints, stops, told, web};
use crate::listener::{listen, unasked, Then};
use crate::served::Forge;

const CHANGES: &str = "code-host.changes";
const FACTS: &str = "code-host.facts";
const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const ALL: &str = "number,title,body,state,url,headRefName,headRefOid,baseRefName,author,mergeable,isDraft,labels,createdAt,updatedAt,isCrossRepository";

pub fn no(n: u64) -> p::ChangeNo {
    p::ChangeNo::new(n).unwrap()
}

pub fn branch(name: &str) -> p::Branch {
    p::Branch::new(name).unwrap()
}

pub fn commit(id: &str) -> p::CommitId {
    p::CommitId::new(id).unwrap()
}

pub fn change(n: u64) -> p::ChangeDigest {
    let base = commit("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    let mut c = p::ChangeDigest::new(
        no(n),
        ChangeState::Open,
        branch("fix/x"),
        commit(HEAD),
        branch("main"),
        base,
        made(),
        changed(),
        web(n),
    );
    c.title = format!("Change {n}");
    c.author = Some(alice());
    c.merge_state = Mergeable::Yes;
    c.body = Some("Closes #3 & more\n".to_string());
    c
}

pub fn merged() -> ChangeState {
    ChangeState::Merged {
        at: changed(),
        by: None,
        commit: None,
    }
}

pub fn list(all: Vec<p::ChangeDigest>) -> Vec<u8> {
    good(Whole::new(all))
}

#[test]
fn a_change_prints_its_fields_and_says_what_is_left_out() {
    let line = format!("pr view 7 --json {ALL}");
    let args: Vec<&str> = line.split(' ').collect();
    let (calls, status, out, err) = told(&args, vec![list(vec![change(7)])]);
    assert_eq!((status, calls), (0, vec![CHANGES.to_string()]));
    let text = concat!(
        r#"{"author":{"is_bot":false,"login":"alice"},"baseRefName":"main","#,
        r#""body":"Closes #3 & more\n","createdAt":"2026-12-23T13:48:44Z","#,
        r#""headRefName":"fix/x","headRefOid":"HEAD","isCrossRepository":false,"#,
        r#""isDraft":false,"mergeable":"MERGEABLE","number":7,"state":"OPEN","#,
        r#""title":"Change 7","updatedAt":"2026-12-23T13:49:44Z","#,
        r#""url":"https://example.test/7"}"#,
        "\n"
    );
    assert_eq!(out, text.replace("HEAD", HEAD));
    let why = "labels, which were not asked for, since the adapter does not give them by name: there may be some";
    assert_eq!(err, format!("gh: {line}: left out: {why} (tehas-forge)\n"));
}

/// An empty list would say that there are none.
#[test]
fn labels_are_missing_and_never_an_empty_list() {
    for line in [
        "pr view 7 --json labels,number",
        "pr list --limit 5 --json labels,number",
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        let (_, status, out, err) = told(&args, vec![list(vec![change(7)])]);
        let row = "{\"number\":7}";
        let want = if args[1] == "list" {
            format!("[{row}]\n")
        } else {
            format!("{row}\n")
        };
        assert_eq!((status, out), (0, want));
        assert!(
            err.contains(": left out: labels, which were not asked for"),
            "{err}"
        );
    }
}

#[test]
fn a_change_is_asked_by_its_number_and_its_text_where_it_is_printed() {
    for (fields, bodies) in [("state", false), ("title,body", true)] {
        let filter = p::ChangeFilter {
            states: p::ChangeStates::All,
            numbers: vec![no(7)],
            bodies,
            ..p::ChangeFilter::default()
        };
        first(
            &["pr", "view", "7", "--json", fields],
            list(vec![change(7)]),
            (Port::CodeHost, "changes", (filter, p::ALL_MAX)),
        );
    }
}

#[test]
fn the_words_of_a_change_are_ghs() {
    let closed = ChangeState::Closed { at: changed() };
    for (state, said) in [
        (ChangeState::Open, "OPEN"),
        (merged(), "MERGED"),
        (closed, "CLOSED"),
    ] {
        let mut c = change(7);
        c.state = state;
        prints(
            "pr view 7 --json state",
            vec![list(vec![c.clone()])],
            &[CHANGES],
            &format!("{{\"state\":\"{said}\"}}\n"),
        );
        prints(
            "pr view 7 --json state --jq .state",
            vec![list(vec![c])],
            &[CHANGES],
            &format!("{said}\n"),
        );
    }
    for (state, said) in [
        (Mergeable::Yes, "MERGEABLE"),
        (Mergeable::Unknown, "UNKNOWN"),
        (Mergeable::No(NotMergeable::Conflict), "CONFLICTING"),
        (Mergeable::No(NotMergeable::Behind), "MERGEABLE"),
        (Mergeable::No(NotMergeable::Blocked), "MERGEABLE"),
        (Mergeable::No(NotMergeable::ChecksFailing), "MERGEABLE"),
        (Mergeable::No(NotMergeable::ReviewWanted), "MERGEABLE"),
        (Mergeable::No(NotMergeable::Draft), "MERGEABLE"),
        (Mergeable::No(NotMergeable::Unknown), "UNKNOWN"),
    ] {
        let mut c = change(7);
        c.merge_state = state;
        prints(
            "pr view 7 --json mergeable",
            vec![list(vec![c])],
            &[CHANGES],
            &format!("{{\"mergeable\":\"{said}\"}}\n"),
        );
    }
}

/// An outsider writes a title, a branch's name and a text.
#[test]
fn a_hostile_change_is_printed_harmless() {
    let title = "a\u{1b}[2J\nb\u{202e}";
    let mut c = change(7);
    c.title = title.to_string();
    c.head = branch("x\u{202e}\u{200b}y");
    c.body = Some("\u{9b}31m".to_string());
    prints(
        "pr view 7 --json title --jq .title",
        vec![list(vec![c.clone()])],
        &[CHANGES],
        "a\\u{1b}[2J\\nb\\u{202e}\n",
    );
    let args = ["pr", "view", "7", "--json", "title,headRefName,body"];
    let (_, status, out, _) = told(&args, vec![list(vec![c])]);
    assert_eq!(status, 0);
    assert!(out.bytes().all(|b| b == b'\n' || (0x20..0x7f).contains(&b)));
    let read: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(read["title"], title);
    assert_eq!(read["headRefName"], "x\u{202e}\u{200b}y");
    assert_eq!(read["body"], "\u{9b}31m");
}

#[test]
fn a_change_that_is_not_the_one_asked_is_not_printed() {
    let line = "pr view 7 --json number";
    stops(
        line,
        vec![list(vec![])],
        "not-found: not found, or not visible to this actor",
    );
    let not = "unread inconsistent: the answer does not agree with itself";
    stops(line, vec![list(vec![change(8)])], not);
    stops(line, vec![list(vec![change(7), change(7)])], not);
    let mut bare = change(7);
    bare.body = None;
    stops(
        "pr view 7 --json body",
        vec![list(vec![bare])],
        "unread: the pull request came without its text",
    );
}

#[test]
fn a_named_project_is_the_containers_own_or_refused() {
    let calls = &[FACTS, CHANGES];
    for repo in ["-R acme/widget", "--repo Acme/widget", "--repo=acme/widget"] {
        prints(
            &format!("pr view 7 {repo} --json number"),
            vec![good(facts()), list(vec![change(7)])],
            calls,
            "{\"number\":7}\n",
        );
    }
    stops(
        "pr view 7 -R acme/other --json number",
        vec![good(facts())],
        "refused: it is not this container's project, and no other is served",
    );
    // gh's own end of such a line.
    unasked(|sock| {
        let args = ["pr", "view", "--json", "number", "-R", "acme/widget"];
        let (status, out, err) = run_gh(sock, &args);
        assert_eq!((status, out.as_str()), (1, ""));
        assert!(err.contains(": argument required when using the --repo flag "));
    });
}

/// A folder with a repository on `head`, HEAD's text.
fn repository(head: &str) -> TestDir {
    let dir = TestDir::new("forge-head");
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("a/b")).unwrap();
    std::fs::write(dir.join(".git/HEAD"), head).unwrap();
    dir
}

const CURRENT: [&str; 4] = ["pr", "view", "--json", "number"];

/// The number that the line for the current branch prints in `folder`, the
/// filter it asked with, and its standard error.
fn current(folder: &Path, answers: Vec<Vec<u8>>) -> (Option<u64>, p::ChangeFilter, String) {
    let at = listen(answers.into_iter().map(Then::Say).collect());
    let (status, out, err) = run_gh_in(folder, &at.sock, &CURRENT);
    let sent = &asks(&at.came())[0];
    let (filter, bound): (p::ChangeFilter, p::Bound) =
        tehas_adapter_api::typed::decode(&sent.args).unwrap();
    assert_eq!(bound, p::ALL_MAX);
    let said = serde_json::from_str::<serde_json::Value>(&out).ok();
    assert_eq!(status == 0, said.is_some(), "{err}");
    (said.map(|v| v["number"].as_u64().unwrap()), filter, err)
}

#[test]
fn the_current_branch_is_the_one_of_the_nearest_repository() {
    let main = repository("ref: refs/heads/other\n");
    let worktree = TestDir::new("forge-worktree");
    let of = main.join(".git/worktrees/w");
    std::fs::create_dir_all(&of).unwrap();
    std::fs::write(of.join("HEAD"), "ref: refs/heads/fix/x\n").unwrap();
    let names = format!("gitdir: {}\n", of.to_str().unwrap());
    std::fs::write(worktree.join(".git"), names).unwrap();
    // One inside the other, by a relative path.
    std::fs::write(main.join("a/.git"), "gitdir: ../.git/worktrees/w\n").unwrap();
    for (folder, name) in [
        (main.join(""), "other"),
        (main.join("a/b"), "fix/x"),
        (worktree.join(""), "fix/x"),
    ] {
        let mut c = change(7);
        c.head = branch(name);
        let (number, filter, err) = current(&folder, vec![list(vec![c])]);
        assert_eq!((number, err.as_str()), (Some(7), ""), "{folder:?}");
        assert_eq!(filter.head, Some(branch(name)), "{folder:?}");
        assert_eq!(filter.states, p::ChangeStates::All);
    }
}

#[test]
fn a_folder_on_no_branch_asks_nothing() {
    let broken = TestDir::new("forge-git-file");
    std::fs::write(broken.join(".git"), "elsewhere\n").unwrap();
    let gone = TestDir::new("forge-git-gone");
    std::fs::write(gone.join(".git"), "gitdir: nowhere\n").unwrap();
    let no_name = "git's HEAD names no branch";
    for (dir, why) in [
        (TestDir::new("forge-no-git"), "not a git repository"),
        (repository(&format!("{HEAD}\n")), "not on any branch"),
        (repository("ref: refs/heads/.invalid\n"), no_name),
        (repository("ref: refs/remotes/a/b\n"), no_name),
        (broken, "the file .git names no repository"),
        (gone, "cannot read git's HEAD: "),
    ] {
        unasked(|sock| {
            let (status, out, err) = run_gh_in(&dir.join(""), sock, &CURRENT);
            assert_eq!((status, out.as_str()), (1, ""), "{why}");
            let begin = format!("gh: pr view --json number: no-branch: {why}");
            assert!(err.starts_with(&begin), "{err}");
        });
    }
}

/// An open one before the others, then the newest; never one from a fork,
/// whose owner chose the name of its branch.
#[test]
fn the_current_branchs_change_is_the_one_gh_picks() {
    let dir = repository("ref: refs/heads/fix/x\n");
    let folder = dir.join("");
    let of = |n: u64, state: ChangeState, made: i64| {
        let mut c = change(n);
        (c.state, c.created) = (state, p::At::new(made));
        c
    };
    let mut fork = of(9, ChangeState::Open, 900);
    fork.from_fork = true;
    let old = of(5, ChangeState::Open, 100);
    let new = of(6, ChangeState::Open, 200);
    let done = of(7, merged(), 300);
    let all = vec![new, done.clone(), fork.clone(), old];
    assert_eq!(current(&folder, vec![list(all)]).0, Some(6));
    let ended = || list(vec![of(4, merged(), 250), done.clone(), fork.clone()]);
    assert_eq!(current(&folder, vec![ended(), good(facts())]).0, Some(7));
    // One that ended, of the default branch, is nobody's.
    let mut on_it = facts();
    on_it.default_branch = branch("fix/x");
    let none = "no pull requests found for branch \"fix/x\"";
    for answers in [
        vec![ended(), good(on_it)],
        vec![list(vec![fork.clone()])],
        vec![list(vec![])],
    ] {
        let (number, _, err) = current(&folder, answers);
        assert_eq!(number, None);
        assert!(err.contains(&format!(": not-found: {none} ")), "{err}");
    }
    let mut other = change(7);
    other.head = branch("other");
    let (number, _, err) = current(&folder, vec![list(vec![other])]);
    assert_eq!(number, None);
    assert!(err.contains(": unread inconsistent: "), "{err}");
}

#[test]
fn an_authors_kind_is_told_as_an_issues_is() {
    let mut c = change(7);
    c.author = Some(account("fixer[bot]", None, p::AccountKind::Bot));
    prints(
        "pr view 7 --json author",
        vec![list(vec![c])],
        &[CHANGES],
        "{\"author\":{\"is_bot\":true,\"login\":\"app/fixer\"}}\n",
    );
}

/// Lines beside the served ones: nothing is asked.
#[test]
fn a_line_beside_the_reads_of_a_change_is_refused() {
    for line in [
        "pr view",
        "pr view 7",
        "pr view 0 --json state",
        "pr view #7 --json state",
        "pr view fix/x --json state",
        "pr view 7 --json id",
        "pr view 7 --json state --jq .",
        "pr view 7 --json number --jq .state",
        "pr view 7 --json state --jq .title",
        "pr view 7 --json state --comments",
        "pr view 7 --json state -R",
        "pr view 7 --json state -R acme",
        "pr view 7 --json state -R example.test/acme/widget",
        "pr view 7 --json state -Racme/widget",
        "pr view 7 --json state -R acme/widget --repo acme/widget",
        "pr view --json number,title",
        "pr view --json number --jq .number",
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        unasked(|sock| {
            let (status, out, err) = run_gh(sock, &args);
            assert_eq!((status, out.as_str()), (64, ""), "{line}");
            assert_eq!(err.lines().count(), 1, "{line}");
        });
    }
}

fn world() -> World {
    World::new()
        .named("acme/widget")
        .change(7, "fix/x", |c| {
            c.title("A change")
                .body("Its text.\n")
                .author("alice")
                .merge_state(Mergeable::Yes)
        })
        .change(8, "fork/x", |c| c.title("From a fork").fork(true))
}

#[test]
fn a_change_is_read_through_a_supervisor() {
    let world = world();
    let forge = Forge::on(&world);
    let json = |line: &str| -> serde_json::Value {
        let args: Vec<&str> = line.split(' ').collect();
        serde_json::from_str(&forge.gh(&args)).expect("JSON")
    };
    let fields = "number,title,body,state,headRefName,headRefOid,mergeable,isDraft,author";
    let view = json(&format!("pr view 7 -R acme/widget --json {fields}"));
    let head = world.head("fix/x").unwrap();
    assert_eq!(
        view,
        serde_json::json!({
            "number": 7, "title": "A change", "body": "Its text.\n", "state": "OPEN",
            "headRefName": "fix/x", "headRefOid": head.as_str(), "mergeable": "MERGEABLE",
            "isDraft": false, "author": view["author"],
        })
    );
    assert_eq!(view["author"]["login"], "alice");
    let (status, _, err) = run_gh(&forge.sock, &["pr", "view", "99", "--json", "state"]);
    assert_eq!(status, 1);
    assert!(err.contains(": not-found: "), "{err}");
    let dir = repository("ref: refs/heads/fix/x\n");
    let said = run_gh_in(&dir.join(""), &forge.sock, &CURRENT);
    assert_eq!(said, (0, "{\"number\":7}\n".to_string(), String::new()));
    assert!(world.wrote().is_empty(), "a read wrote");
}
