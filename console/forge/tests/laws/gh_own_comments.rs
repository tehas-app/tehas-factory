//! The two questions of `api graphql` that are served, on composed answers
//! and through a cycle's supervisor, asked as pi-rukas v1.0.0 asks them.

use serde_json::{json, Value};
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::encode;
use tehas_ports::fake::World;
use tehas_ports::{
    self as p, Account, AccountKind, BlueprintNo, Comment, CommentId, Outcome, Revision, Unread,
    Whole,
};

use crate::asks::{asks, good};
use crate::common::run_gh;
use crate::gh::{account, alice, facts, first, made, told, web};
use crate::listener::{listen, unasked, Then};
use crate::served::Forge;

/// The texts of forge-own-comments.ts at the tag, its page of 100 filled in.
const IDS: &str = "query($owner:String!,$repo:String!,$number:Int!,$before:String){repository(owner:$owner,name:$repo){issue(number:$number){comments(last:100,before:$before){nodes{id viewerDidAuthor} pageInfo{hasPreviousPage startCursor}}}}}";
const TEXTS: &str = "query($ids:[ID!]!){nodes(ids:$ids){... on IssueComment{body}}}";

/// The first question as pi-rukas writes it, its cursor among it.
fn ids(host: &[&str], number: &str, before: Option<&str>) -> Vec<String> {
    let mut line: Vec<String> = ["api", "graphql"].iter().map(|s| s.to_string()).collect();
    line.extend(host.iter().map(|s| s.to_string()));
    for (flag, field) in [
        ("-f", "owner=acme".to_string()),
        ("-f", "repo=widget".to_string()),
        ("-F", format!("number={number}")),
    ] {
        line.extend([flag.to_string(), field]);
    }
    if let Some(before) = before {
        line.extend(["-f".to_string(), format!("before={before}")]);
    }
    line.extend(["-f".to_string(), format!("query={IDS}")]);
    line
}

fn texts(ids: &[&str]) -> Vec<String> {
    let mut line = vec!["api".to_string(), "graphql".to_string()];
    for id in ids {
        line.extend(["-f".to_string(), format!("ids[]={id}")]);
    }
    line.extend(["-f".to_string(), format!("query={TEXTS}")]);
    line
}

fn words(line: &[String]) -> Vec<&str> {
    line.iter().map(String::as_str).collect()
}

fn ours() -> Account {
    account("fixer", Some("7"), AccountKind::Ours)
}

fn comment(id: &str, by: Option<Account>, body: &str) -> Comment {
    let mut c = Comment::new(CommentId::new(id), made(), Revision::new("r"), web(9));
    c.author = by;
    c.body = body.to_string();
    c
}

const CALLS: &[&str] = &["code-host.facts", "identity.me", "blueprints.comments"];

/// One page: each comment's id and whether it is one's own, whether there are
/// older ones, and where the page starts.
#[derive(Debug, PartialEq)]
struct Page {
    nodes: Vec<(String, bool)>,
    more: bool,
    start: Option<String>,
}

/// The answer of the first question over `all`.
fn page(line: &[String], all: Vec<Comment>) -> Page {
    let answers = vec![good(facts()), good(ours()), good(Whole::new(all))];
    let (calls, status, out, err) = told(&words(line), answers);
    assert_eq!((status, err.as_str()), (0, ""));
    assert_eq!(calls, CALLS);
    let read: Value = serde_json::from_str(&out).unwrap();
    let read = &read["data"]["repository"]["issue"]["comments"];
    let nodes = read["nodes"].as_array().unwrap().iter();
    let row = |n: &Value| {
        assert_eq!(n.as_object().unwrap().len(), 2);
        let id = n["id"].as_str().unwrap().to_string();
        (id, n["viewerDidAuthor"].as_bool().unwrap())
    };
    let info = &read["pageInfo"];
    assert!(info["startCursor"].is_null() || info["startCursor"].is_string());
    Page {
        nodes: nodes.map(row).collect(),
        more: info["hasPreviousPage"].as_bool().unwrap(),
        start: info["startCursor"].as_str().map(str::to_string),
    }
}

#[test]
fn the_first_question_says_which_comments_are_ones_own() {
    let all = || {
        vec![
            comment("11", Some(ours()), "one"),
            comment("12", Some(alice()), "two"),
            // The name of ours with another id is somebody else.
            comment(
                "13",
                Some(account("fixer", Some("8"), AccountKind::Bot)),
                "",
            ),
            comment("14", None, "four"),
        ]
    };
    let nodes = [("11", true), ("12", false), ("13", false), ("14", false)];
    let want = Page {
        nodes: nodes
            .map(|(id, own)| (format!("tehas-forge:7:{id}"), own))
            .to_vec(),
        more: false,
        start: Some("0".to_string()),
    };
    assert_eq!(page(&ids(&[], "7", None), all()), want);
    let host = ["--hostname", "code.example.test"];
    assert_eq!(page(&ids(&host, "7", None), all()), want);
    let none = Page {
        nodes: vec![],
        more: false,
        start: None,
    };
    assert_eq!(page(&ids(&[], "7", None), vec![]), none);
}

/// Pages go from the newest comment back, a hundred each, and every comment
/// is on one of them. One deleted between two of them fails nothing and
/// hides nothing.
#[test]
fn the_pages_go_back_to_the_first_comment() {
    let all: Vec<Comment> = (0..250)
        .map(|n| comment(&n.to_string(), Some(ours()), "x"))
        .collect();
    let listed = |page: &Page| -> Vec<u64> {
        let ids = page.nodes.iter().map(|(id, _)| id.rsplit(':').next());
        ids.map(|id| id.unwrap().parse().unwrap()).collect()
    };
    let one = page(&ids(&[], "7", None), all.clone());
    assert_eq!((listed(&one), one.more), ((150..250).collect(), true));
    let two = page(&ids(&[], "7", one.start.as_deref()), all.clone());
    assert_eq!((listed(&two), two.more), ((50..150).collect(), true));
    let three = page(&ids(&[], "7", two.start.as_deref()), all.clone());
    assert_eq!((listed(&three), three.more), ((0..50).collect(), false));

    let mut fewer = all;
    fewer.remove(3);
    let two = page(&ids(&[], "7", one.start.as_deref()), fewer.clone());
    assert_eq!(listed(&two), (51..151).collect::<Vec<_>>());
    fewer.truncate(20);
    let two = page(&ids(&[], "7", one.start.as_deref()), fewer);
    assert_eq!(listed(&two).len(), 20);
}

/// The second question asks for the comments of the issue that the ids name,
/// and gives the texts in the order of the ids.
#[test]
fn the_second_question_gives_the_texts_of_the_ids() {
    let mut raw = comment("12", Some(ours()), "Without.");
    raw.raw = Some("Raw \u{1b} text.\n".to_string());
    let all = Whole::new(vec![comment("11", Some(ours()), "one"), raw]);
    let line = texts(&["tehas-forge:7:12", "tehas-forge:7:11"]);
    let (calls, status, out, err) = told(&words(&line), vec![good(all.clone())]);
    assert_eq!((status, err.as_str()), (0, ""));
    assert_eq!(calls, &CALLS[2..]);
    assert_eq!(
        out,
        "{\"data\":{\"nodes\":[{\"body\":\"Raw \\u001b text.\\n\"},{\"body\":\"one\"}]}}\n"
    );
    first(
        &words(&line),
        good(all.clone()),
        (
            Port::Blueprints,
            "comments",
            (BlueprintNo::new(7).unwrap(), p::ALL_MAX),
        ),
    );
    // One that is gone is no empty text.
    let line = texts(&["tehas-forge:7:11", "tehas-forge:7:99"]);
    let (_, status, out, err) = told(&words(&line), vec![good(all)]);
    assert_eq!((status, out.as_str()), (1, ""));
    assert!(err.contains(": not-found: "), "{err}");
}

/// A read that fails, a list that is cut and another project are errors, and
/// never "said nothing".
#[test]
fn what_is_not_known_is_no_empty_answer() {
    let cut = || {
        let got = p::Got::<()>::Err(Outcome::Unread(Unread::Cut));
        tehas_forge_supervise::wire::reply(&tehas_forge_supervise::wire::Reply::Answer(
            encode(&got).unwrap(),
        ))
    };
    let mut other = facts();
    other.name = p::ProjectName::new("acme/other");
    for (line, answers, why) in [
        (
            ids(&[], "7", None),
            vec![good(facts()), good(ours()), cut()],
            ": unread cut: ",
        ),
        (
            ids(&[], "7", None),
            vec![good(facts()), cut()],
            ": unread cut: ",
        ),
        (
            ids(&[], "7", None),
            vec![good(other)],
            ": refused: it is not this container's project",
        ),
        (texts(&["tehas-forge:7:1"]), vec![cut()], ": unread cut: "),
    ] {
        let (_, status, out, err) = told(&words(&line), answers);
        assert_eq!((status, out.as_str()), (1, ""), "{err}");
        assert!(err.contains(why) && err.lines().count() == 1, "{err}");
    }
}

/// Any other question, and any other field beside these, is of no row: one
/// character more, less or changed anywhere in a text is enough.
#[test]
fn a_question_that_differs_is_refused_and_asks_nothing() {
    let refused = |line: &[String]| {
        unasked(|sock| {
            let (status, out, err) = run_gh(sock, &words(line));
            assert_eq!((status, out.as_str()), (64, ""), "{line:?}: {err}");
        });
    };
    let good_ids = texts(&["tehas-forge:7:11"]);
    for (line, text) in [(ids(&[], "7", None), IDS), (good_ids.clone(), TEXTS)] {
        let with = |text: String| {
            let mut line = line.clone();
            *line.last_mut().unwrap() = format!("query={text}");
            refused(&line);
        };
        for at in 0..text.len() {
            with(format!("{}{}", &text[..at], &text[at + 1..]));
            let other = if &text[at..=at] == "x" { "y" } else { "x" };
            with(format!("{}{other}{}", &text[..at], &text[at + 1..]));
        }
        for text in [
            format!(" {text}"),
            format!("{text}\n"),
            text.to_uppercase(),
            format!("{text}{text}"),
            String::new(),
        ] {
            with(text);
        }
    }

    let more = |line: &[String], more: &[&str]| -> Vec<String> {
        let more = more.iter().map(|s| s.to_string());
        line.iter().cloned().chain(more).collect()
    };
    let line = ids(&[], "7", None);
    for extra in [
        &["-f", "owner=acme"][..],
        &["-f", "after=1"],
        &["-f", "before"],
        &["-f", "before=x"],
        &["-f", "before="],
        &["-F", "number=8"],
        &["-F", "first=8"],
        &["-f", "query=x"],
        &["--hostname", ""],
        &["--hostname", "a/b"],
        &["--hostname", "a", "--hostname", "b"],
        &["--jq", ".data"],
        &["--paginate"],
        &["--input", "f"],
        &["-H", "a: b"],
        &["-X", "GET"],
        &["graphql"],
    ] {
        refused(&more(&line, extra));
    }
    for number in ["", "0", "-1", "x", "7 ", "@/etc/passwd"] {
        refused(&ids(&[], number, None));
    }
    // A field is a string where pi-rukas gives a string, and a number where
    // it gives a number.
    let swapped = |from: &str, to: &str| -> Vec<String> {
        let line = line.iter();
        line.map(|w| if w == from { to } else { w }.to_string())
            .collect()
    };
    refused(&swapped("-F", "-f"));
    refused(&swapped("owner=acme", "owner=acme/x"));
    refused(&swapped("owner=acme", "owner="));
    refused(&swapped("repo=widget", "repo=a?b"));
    let mut short = line.clone();
    short.drain(2..4);
    refused(&short);

    refused(&texts(&[]));
    refused(&more(&good_ids, &["-F", "number=7"]));
    refused(&more(&good_ids, &["-f", "id=tehas-forge:7:1"]));
    for id in [
        "",
        "IC_kwDOA",
        "7:11",
        "tehas-forge",
        "tehas-forge:7",
        "tehas-forge:7:",
        "tehas-forge:0:11",
        "tehas-forge:x:11",
        "tehas-forge::11",
        "Tehas-forge:7:11",
    ] {
        refused(&texts(&[id]));
    }
    // The comments of one issue in one question, and no more than a page.
    refused(&texts(&["tehas-forge:7:11", "tehas-forge:8:12"]));
    refused(&texts(&["tehas-forge:7:11"; 101]));

    // `--hostname` is a flag of these alone.
    for line in [
        "api repos/acme/widget --jq .private --hostname example.test",
        "issue view 7 --json body --hostname example.test",
        "repo view --json url --hostname example.test",
    ] {
        refused(&line.split(' ').map(str::to_string).collect::<Vec<_>>());
    }
}

/// Both questions as pi-rukas asks them, one after the other, in a cycle: its
/// own comment is found among a stranger's.
#[test]
fn a_cycle_finds_its_own_comment() {
    let world = World::new().named("acme/widget").ticket(3, |t| {
        t.title("The cycle's issue").comment("alice", "First.")
    });
    let forge = Forge::on(&world);
    let dir = tehas_core::testdir::TestDir::new("forge-own");
    let file = dir.join("body.md");
    std::fs::write(&file, "What the cycle said.\n").unwrap();
    let file = file.to_str().unwrap();
    forge.gh(&["issue", "comment", "3", "--body-file", file]);
    world.add_comment(3, "alice", "What the cycle said, says alice.");

    let line = ids(&[], "3", None);
    let one: Value = serde_json::from_str(&forge.gh(&words(&line))).unwrap();
    let nodes = &one["data"]["repository"]["issue"]["comments"]["nodes"];
    let nodes = nodes.as_array().unwrap();
    assert_eq!(nodes.len(), 3);
    let own: Vec<&str> = nodes
        .iter()
        .filter(|n| n["viewerDidAuthor"] == true)
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(own.len(), 1, "{nodes:?}");
    let two: Value = serde_json::from_str(&forge.gh(&words(&texts(&own)))).unwrap();
    assert_eq!(
        two["data"]["nodes"],
        json!([{"body": "What the cycle said.\n"}])
    );
}

/// The first question's calls carry the issue's number and the bound.
#[test]
fn the_first_question_asks_for_the_issue_it_names() {
    let line = ids(&[], "7", None);
    let none = Whole::<Comment>::default();
    let answers = [good(facts()), good(ours()), good(none)];
    let at = listen(answers.into_iter().map(Then::Say).collect());
    assert_eq!(run_gh(&at.sock, &words(&line)).0, 0);
    let sent = &asks(&at.came())[2];
    let want = (BlueprintNo::new(7).unwrap(), p::ALL_MAX);
    assert_eq!(sent.args, encode(&want).unwrap());
}
