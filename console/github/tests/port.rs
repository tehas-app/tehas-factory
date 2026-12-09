//! The tickets port as the adapter answers it: the digest of a ticket, the
//! factory's labels made, a project's own label, a mark put on and taken
//! off, and what it does not answer yet. Each case runs the adapter against
//! a runner that answers from fixtures and writes down every call.

mod killed;
mod slots;

use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::Mutex;
use tehas_core::forge::{Failed, GhRunner};
use tehas_github::{table, GitHub};
use tehas_ports::{
    Account, AccountId, AccountKind, Act, At, Cite, Cites, CloseReason, Colour, Kind, Login, Mark,
    MarkName, MarkSpec, Outcome, Passing, Pool, Realm, Ref, Refusal, Sent, TicketKey, TicketState,
    TicketWrites, Tickets, Unprepared, Unread,
};

type Asked = Arc<Mutex<Vec<String>>>;

/// GitHub's answer to the question of the name for the fixture project:
/// its database id and the name it has.
const HERE: &str = r#"{"data":{"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}}"#;

/// The numbers a call's slots ask, a call's words as gh is given them.
fn numbers_of(call: &str) -> Vec<u64> {
    slots::asked(&call.split(' ').collect::<Vec<_>>())
}

/// Whether a call is the question of the repository's name.
fn is_name_question(call: &str) -> bool {
    call.starts_with("api graphql ") && call.ends_with("{ databaseId nameWithOwner } }")
}

/// Answers each call from the list in turn; a call past it fails. With a
/// `site`, the question of the repository's name is answered from it, as
/// GitHub answers it for the fixture project, and the list is kept for the
/// other calls.
struct Stub {
    answers: std::collections::VecDeque<Result<String, String>>,
    asked: Asked,
    site: Option<&'static str>,
}

impl GhRunner for Stub {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        let call = args.join(" ");
        self.asked.lock().unwrap().push(call.clone());
        if let Some(site) = self.site.filter(|_| is_name_question(&call)) {
            return Ok(site.to_string());
        }
        self.answers
            .pop_front()
            .unwrap_or_else(|| Err("no fixture".to_string()))
    }
}

/// Answers each call in turn as gh exits: `Ok` its output, `Err((why,
/// printed))` an exit that failed with what gh printed beside it. A call
/// past them panics.
struct Exits {
    answers: Vec<Result<String, (String, Option<String>)>>,
    asked: Asked,
}

impl GhRunner for Exits {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.run_answer(args).map_err(|f| f.why)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        let mut asked = self.asked.lock().unwrap();
        asked.push(args.join(" "));
        match self.answers.get(asked.len() - 1).cloned() {
            Some(Ok(out)) => Ok(out),
            Some(Err((why, answer))) => Err(Failed { why, answer }),
            None => panic!("no answer for {args:?}"),
        }
    }
}

fn exits(answers: Vec<Result<String, (String, Option<String>)>>) -> (GitHub, Asked) {
    let asked = Asked::default();
    let runner = Exits {
        answers,
        asked: Arc::clone(&asked),
    };
    (GitHub::new("acme/widget", Box::new(runner)), asked)
}

fn adapter(answers: Vec<Result<&str, &str>>) -> (GitHub, Asked) {
    stub_of("acme/widget", Some(HERE), answers)
}

/// The adapter of `repo` over a stub that answers every call from the
/// list, the question of the name too.
fn adapter_in(repo: &str, answers: Vec<Result<&str, &str>>) -> (GitHub, Asked) {
    stub_of(repo, None, answers)
}

fn stub_of(
    repo: &str,
    site: Option<&'static str>,
    answers: Vec<Result<&str, &str>>,
) -> (GitHub, Asked) {
    let asked = Asked::default();
    let stub = Stub {
        answers: answers
            .into_iter()
            .map(|a| a.map(str::to_string).map_err(str::to_string))
            .collect(),
        asked: Arc::clone(&asked),
        site,
    };
    (GitHub::new(repo, Box::new(stub)), asked)
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

fn at(iso: &str) -> At {
    At::new(tehas_core::time::from_iso(iso).unwrap())
}

const ISSUE: &str = r#"{"number":7,"title":"Make it so","state":"open","state_reason":null,
"labels":[{"name":"bug"},{"name":"tehas:pause"}],"type":{"name":"Bug"},
"milestone":{"number":3,"title":"v2"},"user":{"login":"Alice","id":5,"type":"User"},
"created_at":"2026-01-02T03:04:05Z","updated_at":"2026-01-03T00:00:00Z",
"html_url":"https://github.com/acme/widget/issues/7"}"#;

/// The answer of the question of the ticket #7 is a part of, asked in its
/// first slot: #3.
const PARENT: &str = r#"{"data":{"repository":{"databaseId":7001,"s0":{"number":7,"parent":{"number":3,"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}}}}}"#;

/// The same, of a ticket that is a part of none.
const NO_PARENT: &str =
    r#"{"data":{"repository":{"databaseId":7001,"s0":{"number":7,"parent":null}}}}"#;

#[test]
fn a_tickets_digest_is_the_issues_rest_read_and_its_parent() {
    let (mut gh, asked) = adapter(vec![Ok(ISSUE), Ok(PARENT)]);
    let got = gh.several(&[key(7)]);
    let asked = asked.lock().unwrap();
    assert_eq!(asked[0], "api repos/acme/widget/issues/7");
    assert!(
        asked[1].contains(" s0: issue(number: $n0) @include(if: $use0) { number parent "),
        "{}",
        asked[1]
    );
    assert_eq!(numbers_of(&asked[1]), [7]);
    assert!(
        asked[1].contains("parent { number repository { databaseId nameWithOwner } }"),
        "{}",
        asked[1]
    );
    assert_eq!(asked.len(), 2);
    let (k, d) = &got[0];
    assert_eq!(*k, key(7));
    let d = d.as_ref().unwrap();
    assert_eq!(d.title, "Make it so");
    assert_eq!(d.state, TicketState::Open);
    assert_eq!(d.kind, Some(Kind::Bug));
    assert_eq!(
        d.marks,
        [
            Mark::Project(MarkName::new("bug").unwrap()),
            Mark::Act(Act::Pause)
        ]
    );
    assert_eq!(d.target.as_ref().unwrap().title, "v2");
    assert_eq!(
        d.author,
        Some({
            let mut a = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
            a.id = Some(AccountId::new("5"));
            a
        })
    );
    assert_eq!(d.created, at("2026-01-02T03:04:05Z"));
    assert_eq!(d.updated, at("2026-01-03T00:00:00Z"));
    assert_eq!(d.link.as_str(), "https://github.com/acme/widget/issues/7");
    assert_eq!(d.parent, Some(Ref::Here(key(3))));
}

#[test]
fn a_parent_is_named_where_it_is_and_one_that_cannot_be_read_fails_the_digest() {
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Ok(NO_PARENT)]);
    assert_eq!(gh.several(&[key(7)]).remove(0).1.unwrap().parent, None);
    let elsewhere = PARENT.replace(
        r#""databaseId":7001,"nameWithOwner":"acme/widget""#,
        r#""databaseId":7100,"nameWithOwner":"other/lib""#,
    );
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Ok(&elsewhere)]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1.unwrap().parent,
        Some(Ref::Elsewhere {
            project: tehas_ports::ProjectName::new("other/lib"),
            item: tehas_ports::ItemName::new("3"),
        })
    );
    // An answer that leaves the parent out does not say there is none.
    let left_out = r#"{"data":{"repository":{"databaseId":7001,"s0":{"number":7}}}}"#;
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Ok(left_out)]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1,
        Err(Outcome::Unread(Unread::Malformed))
    );
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Err("HTTP 502")]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1,
        Err(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe
        })
    );
}

/// The REST read of issue #n, as `ISSUE` is of #7.
fn rest(n: u64) -> String {
    ISSUE
        .replace(r#""number":7"#, &format!(r#""number":{n}"#))
        .replace("issues/7", &format!("issues/{n}"))
}

/// The parents of more than ten tickets: a question ten distinct numbers,
/// none for a ticket whose read failed, a repeated one asked once.
#[test]
fn the_parents_of_many_tickets_are_asked_ten_at_a_time() {
    let mut keys: Vec<TicketKey> = (1..=150).map(key).collect();
    keys.push(key(5));
    let parents = |numbers: &[u64]| {
        let nodes: Vec<String> = numbers
            .iter()
            .enumerate()
            .map(|(k, n)| {
                let parent = match n {
                    150 => "null".to_string(),
                    _ => format!(
                        r#"{{"number":{},"repository":{{"databaseId":7001,"nameWithOwner":"acme/widget"}}}}"#,
                        n + 1000
                    ),
                };
                format!(r#""s{k}":{{"number":{n},"parent":{parent}}}"#)
            })
            .collect();
        format!(
            r#"{{"data":{{"repository":{{"databaseId":7001,{}}}}}}}"#,
            nodes.join(",")
        )
    };
    let asked_numbers: Vec<u64> = (1..=150).filter(|n| *n != 9).collect();
    let mut answers: Vec<Result<String, String>> = keys
        .iter()
        .map(|k| match k {
            TicketKey::Number(n) if n.get() == 9 => Err("HTTP 404".to_string()),
            TicketKey::Number(n) => Ok(rest(n.get())),
            _ => unreachable!(),
        })
        .collect();
    // The 404 of #9 asks the repository once, after its own read and
    // before the questions (#4083).
    answers.insert(
        9,
        Ok(r#"{"id":7001,"name":"widget","private":false}"#.to_string()),
    );
    for chunk in asked_numbers.chunks(10) {
        answers.push(Ok(parents(chunk)));
    }
    let (mut gh, asked) = adapter(
        answers
            .iter()
            .map(|a| a.as_deref().map_err(String::as_str))
            .collect(),
    );
    let got = gh.several(&keys);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), keys.len() + 1 + 15);
    let questions: Vec<Vec<u64>> = asked[keys.len() + 1..]
        .iter()
        .map(|q| numbers_of(q))
        .collect();
    let chunks: Vec<Vec<u64>> = asked_numbers.chunks(10).map(<[u64]>::to_vec).collect();
    assert_eq!(questions, chunks);
    assert_eq!(questions[14].len(), 9);
    assert_eq!(questions[14].last(), Some(&150));
    assert!(!questions.iter().flatten().any(|n| *n == 9));
    assert_eq!(got.len(), keys.len());
    for ((k, d), want) in got.iter().zip(&keys) {
        assert_eq!(k, want);
        let TicketKey::Number(n) = k else {
            unreachable!()
        };
        match n.get() {
            9 => assert_eq!(*d, Err(Outcome::NotFound)),
            150 => assert_eq!(d.as_ref().unwrap().parent, None),
            n => assert_eq!(
                d.as_ref().unwrap().parent,
                Some(Ref::Here(key(n + 1000))),
                "#{n}"
            ),
        }
    }
}

/// A parents' answer that leaves an issue out, or says GitHub no longer
/// knows it, fails that ticket alone; the others keep their parents.
#[test]
fn a_partial_parents_answer_fails_only_the_tickets_it_leaves_unanswered() {
    let partial = r#"{"data":{"repository":{"databaseId":7001,
"s0":{"number":7,"parent":{"number":3,"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}},
"s1":null}},
"errors":[{"type":"NOT_FOUND","path":["repository","s1"],"message":"Could not resolve to an Issue with the number of 8."}]}"#;
    // gh exits 1 on an answer with errors, and prints the answer.
    let (mut gh, asked) = exits(vec![
        Ok(rest(7)),
        Ok(rest(8)),
        Ok(rest(9)),
        Err((": gh exited 1".to_string(), Some(partial.to_string()))),
    ]);
    let got = gh.several(&[key(7), key(8), key(9)]);
    assert_eq!(asked.lock().unwrap().len(), 4);
    assert_eq!(got[0].1.as_ref().unwrap().parent, Some(Ref::Here(key(3))));
    assert_eq!(got[1].1, Err(Outcome::NotFound));
    assert_eq!(got[2].1, Err(Outcome::Unread(Unread::Malformed)));
}

/// The same answer from a call killed after gh printed it is no answer:
/// every ticket of the question fails, none takes its parent from it.
#[test]
fn a_partial_parents_answer_of_a_killed_call_answers_no_ticket() {
    let partial = r#"{"data":{"repository":{"databaseId":7001,
"s0":{"number":7,"parent":{"number":3,"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}},
"s1":null}},
"errors":[{"type":"NOT_FOUND","path":["repository","s1"],"message":"Could not resolve to an Issue with the number of 8."}]}"#;
    let asked = Asked::default();
    let runner = Exits {
        answers: vec![
            Ok(rest(7)),
            Ok(rest(8)),
            Err((": gh exited 1".to_string(), Some(partial.to_string()))),
        ],
        asked: Arc::clone(&asked),
    };
    let killed = killed::killed(Box::new(runner), |args| args.get(1) == Some(&"graphql"));
    let mut gh = GitHub::new("acme/widget", Box::new(killed));
    let got = gh.several(&[key(7), key(8)]);
    assert_eq!(asked.lock().unwrap().len(), 3);
    let failed = Outcome::Unavailable {
        why: Passing::Server,
        sent: Sent::Maybe,
    };
    assert_eq!(got[0].1.as_ref().map(|_| ()), Err(&failed));
    assert_eq!(got[1].1.as_ref().map(|_| ()), Err(&failed));
}

/// A killed call teaches the handle no repository id: a write after it
/// learns the id from the question of the name, and is sent.
#[test]
fn a_killed_call_teaches_the_handle_no_repository_id() {
    let other_id = PARENT.replace("7001", "7002");
    let asked = Asked::default();
    let stub = Stub {
        answers: [ISSUE, &other_id, HERE, ""]
            .into_iter()
            .map(|a| Ok(a.to_string()))
            .collect(),
        asked: Arc::clone(&asked),
        site: None,
    };
    let killed = killed::killed(Box::new(stub), |args| {
        args.last().is_some_and(|q| q.contains(" parent "))
    });
    let mut gh = GitHub::new("acme/widget", Box::new(killed));
    assert!(gh.several(&[key(7)]).remove(0).1.is_err());
    assert_eq!(gh.mark(&key(7), &Mark::Act(Act::Pause)), Ok(()));
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 4, "{asked:?}");
    assert!(is_name_question(&asked[2]));
}

/// The parents of no parent of each of `numbers`, a slot each.
fn no_parents(numbers: std::ops::RangeInclusive<u64>) -> String {
    let nodes: Vec<String> = numbers
        .enumerate()
        .map(|(k, n)| format!(r#""s{k}":{{"number":{n},"parent":null}}"#))
        .collect();
    format!(
        r#"{{"data":{{"repository":{{"databaseId":7001,{}}}}}}}"#,
        nodes.join(",")
    )
}

/// The parents of exactly ten tickets are one question; of eleven, two.
#[test]
fn ten_tickets_are_one_parents_question() {
    let mut answers: Vec<String> = (1..=10).map(rest).collect();
    answers.push(no_parents(1..=10));
    let (mut gh, asked) = adapter(answers.iter().map(|a| Ok(a.as_str())).collect());
    let got = gh.several(&(1..=10).map(key).collect::<Vec<_>>());
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 11, "one question");
    assert_eq!(numbers_of(&asked[10]), (1..=10).collect::<Vec<_>>());
    assert!(got
        .iter()
        .all(|(_, d)| d.as_ref().unwrap().parent.is_none()));

    let mut answers: Vec<String> = (1..=11).map(rest).collect();
    answers.push(no_parents(1..=10));
    answers.push(no_parents(11..=11));
    let (mut gh, asked) = adapter(answers.iter().map(|a| Ok(a.as_str())).collect());
    let got = gh.several(&(1..=11).map(key).collect::<Vec<_>>());
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 13, "two questions");
    assert_eq!(numbers_of(&asked[12]), [11]);
    assert!(got
        .iter()
        .all(|(_, d)| d.as_ref().unwrap().parent.is_none()));
}

/// The alias of one number answered with the node of another: the answer
/// is no answer for the number asked.
#[test]
fn a_parents_answer_of_another_number_is_inconsistent() {
    let wrong = r#"{"data":{"repository":{"databaseId":7001,"s0":{"number":8,"parent":null}}}}"#;
    let (mut gh, asked) = adapter(vec![Ok(ISSUE), Ok(wrong)]);
    let got = gh.several(&[key(7)]);
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(got[0].1, Err(Outcome::Unread(Unread::Inconsistent)));
}

/// A rate limit on the first parents' question spends every ticket, and
/// the second question is not asked.
#[test]
fn a_rate_limit_on_the_first_parents_question_asks_no_second() {
    let keys: Vec<TicketKey> = (1..=101).map(key).collect();
    let mut answers: Vec<Result<String, (String, Option<String>)>> =
        (1..=101).map(|n| Ok(rest(n))).collect();
    answers.push(Err((": rate limit".to_string(), None)));
    let (gh, asked) = exits(answers);
    let mut gh = gh.on_clock(|| 1_767_225_600);
    let got = gh.several(&keys);
    assert_eq!(asked.lock().unwrap().len(), 102, "no second question");
    let spent = Err(Outcome::Spent {
        pool: Pool::Priced,
        until: At::new(1_767_225_600 + 60),
    });
    assert!(got.iter().all(|(_, d)| *d == spent), "{got:?}");
}

/// A rate limit on the second question of parents fails the tickets it
/// asks as `Spent`; those of the first keep their parents.
#[test]
fn a_rate_limit_on_the_second_parents_question_spends_only_its_tickets() {
    let keys: Vec<TicketKey> = (1..=11).map(key).collect();
    let mut answers: Vec<String> = (1..=11).map(rest).collect();
    answers.push(no_parents(1..=10));
    let mut answers: Vec<Result<&str, &str>> = answers.iter().map(|a| Ok(a.as_str())).collect();
    answers.push(Err(": rate limit"));
    let (gh, asked) = adapter(answers);
    let mut gh = gh.on_clock(|| 1_767_225_600);
    let got = gh.several(&keys);
    assert_eq!(asked.lock().unwrap().len(), 13, "no question asked again");
    assert!(got[..10]
        .iter()
        .all(|(_, d)| d.as_ref().unwrap().parent.is_none()));
    assert_eq!(
        got[10],
        (
            key(11),
            Err(Outcome::Spent {
                pool: Pool::Priced,
                until: At::new(1_767_225_600 + 60),
            })
        )
    );
}

/// The calls kit run #1 made of tehas-app/tehas-factory, as
/// `out/calls.log` holds them, each with the recording of its answer: the
/// REST reads by their words, the parents' questions by the numbers they
/// asked, each under an alias of its own, renamed to the slots (`slots`).
const LIVE_CALLS: &[(&str, &str)] = &[
    ("parents 2824", "parent-2824.json"),
    ("parents 2597", "parent-2597.json"),
    ("parents 2597 2824", "parents-2597-2824.json"),
    (
        "api repos/tehas-app/tehas-factory/issues/2824",
        "rest-2824.json",
    ),
    (
        "api repos/tehas-app/tehas-factory/issues/2597",
        "rest-2597.json",
    ),
];

/// A replay of `LIVE_CALLS`: a call answered from the recording of that
/// very call; any other call panics. A parents' question is written down
/// by the numbers it asks.
struct Live {
    asked: Asked,
}

impl GhRunner for Live {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        let mut call = args.join(" ");
        let mut asked = Vec::new();
        if slots::field(args, "query") == Some(&slots::document("IssueParents")) {
            assert_eq!(slots::field(args, "owner"), Some("tehas-app"));
            assert_eq!(slots::field(args, "name"), Some("tehas-factory"));
            asked = slots::asked(args);
            let words: Vec<String> = asked.iter().map(u64::to_string).collect();
            call = format!("parents {}", words.join(" "));
        }
        self.asked.lock().unwrap().push(call.clone());
        match LIVE_CALLS.iter().find(|(c, _)| *c == call) {
            Some((_, file)) => Ok(slots::reslot(&live(file), &asked, |n| format!("n{n}"))),
            None => panic!("no recording of {call}"),
        }
    }
}

fn live_adapter() -> (GitHub, Asked) {
    let asked = Asked::default();
    let live = Live {
        asked: Arc::clone(&asked),
    };
    (
        GitHub::new("tehas-app/tehas-factory", Box::new(live)),
        asked,
    )
}

fn live(name: &str) -> String {
    let at = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/recorded/live-parent")
        .join(name);
    std::fs::read_to_string(at).unwrap()
}

/// Read live from tehas-app/tehas-factory, kit run #1, 2026-11-26: #2824 is
/// a part of #2597, and #2597 a part of none. GitHub's REST read of an issue
/// leaves `parent_issue_url` out where the issue is a part of none, so the
/// adapter cannot tell none from an answer cut short there, and asks
/// GraphQL, whose `parent` is null for none. `rest-*.json` are the REST
/// reads, `parent-*.json` the adapter's parents' question of each ticket
/// alone, `parents-2597-2824.json` of both in one question, each replayed as
/// GitHub answered.
#[test]
fn the_parent_is_graphqls_since_rest_leaves_out_the_field_of_none() {
    let rest = |n: u32| -> serde_json::Value {
        serde_json::from_str(&live(&format!("rest-{n}.json"))).unwrap()
    };
    assert!(rest(2597).get("parent_issue_url").is_none());
    assert_eq!(
        rest(2824)["parent_issue_url"],
        "https://api.github.com/repos/tehas-app/tehas-factory/issues/2597"
    );
    for (n, title, want, question) in [
        (
            2824_u64,
            "Trim the shell tests that stay in shell",
            Some(Ref::Here(key(2597))),
            0,
        ),
        (2597, "Epic: less shell in the tests", None, 1),
    ] {
        let (mut gh, asked) = live_adapter();
        let digest = gh.several(&[key(n)]).remove(0).1.unwrap();
        assert_eq!(digest.title, title, "#{n}");
        assert_eq!(digest.parent, want, "#{n}");
        assert_eq!(
            *asked.lock().unwrap(),
            [
                format!("api repos/tehas-app/tehas-factory/issues/{n}"),
                LIVE_CALLS[question].0.to_string()
            ]
        );
    }
    // Two tickets: one question, its numbers sorted, as recorded.
    let (mut gh, asked) = live_adapter();
    let got = gh.several(&[key(2824), key(2597)]);
    assert_eq!(
        got[0].1.as_ref().unwrap().parent,
        Some(Ref::Here(key(2597)))
    );
    assert_eq!(got[1].1.as_ref().unwrap().parent, None);
    assert_eq!(
        *asked.lock().unwrap(),
        [LIVE_CALLS[3].0, LIVE_CALLS[4].0, LIVE_CALLS[2].0]
    );
}

/// The project is told by its repository's database id, never by its
/// name. The live recordings were read from a repository renamed before:
/// a handle set to a name it no longer bears reads #2824's parent as this
/// project's, as one set to its name does.
#[test]
fn a_renamed_project_is_still_here_by_its_repository_id() {
    let issue = live("rest-2824.json");
    let answer = slots::reslot(&live("parent-2824.json"), &[2824], |n| format!("n{n}"));
    for configured in [
        "tehas-app/factory-before",
        "tehas-app/tehas-factory",
        "someone/else",
    ] {
        let (mut gh, _) = adapter_in(configured, vec![Ok(&issue), Ok(&answer)]);
        assert_eq!(
            gh.several(&[key(2824)]).remove(0).1.unwrap().parent,
            Some(Ref::Here(key(2597))),
            "{configured}"
        );
    }
}

/// A repository that bears this project's configured name and another id
/// is another project, and one named with no id is unread.
#[test]
fn another_repositorys_id_is_elsewhere_whatever_its_name() {
    let impostor = PARENT.replace(
        r#""databaseId":7001,"nameWithOwner""#,
        r#""databaseId":7999,"nameWithOwner""#,
    );
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Ok(&impostor)]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1.unwrap().parent,
        Some(Ref::Elsewhere {
            project: tehas_ports::ProjectName::new("acme/widget"),
            item: tehas_ports::ItemName::new("3"),
        })
    );
    let no_id = PARENT.replace(r#""databaseId":7001,"nameWithOwner""#, r#""nameWithOwner""#);
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Ok(&no_id)]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1,
        Err(Outcome::Unread(Unread::Malformed))
    );
    // An answer that names no id of this project's repository leaves the
    // handle nothing to tell here from elsewhere by.
    let unlearned = PARENT.replace(
        r#"{"repository":{"databaseId":7001,"s0""#,
        r#"{"repository":{"s0""#,
    );
    let (mut gh, _) = adapter(vec![Ok(ISSUE), Ok(&unlearned)]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1,
        Err(Outcome::Unread(Unread::Inconsistent))
    );
}

#[test]
fn a_closed_issue_says_why() {
    for (reason, want) in [
        ("null", CloseReason::Done),
        (r#""completed""#, CloseReason::Done),
        (r#""not_planned""#, CloseReason::NotPlanned),
    ] {
        let closed = ISSUE
            .replace(r#""state":"open""#, r#""state":"closed""#)
            .replace(
                r#""state_reason":null"#,
                &format!(r#""state_reason":{reason}"#),
            );
        let (mut gh, _) = adapter(vec![Ok(&closed), Ok(NO_PARENT)]);
        let d = gh.several(&[key(7)]).remove(0).1.unwrap();
        assert_eq!(d.state, TicketState::Closed(want), "{reason}");
    }
}

#[test]
fn an_answer_that_is_no_whole_issue_is_unread_and_a_failure_is_its_outcome() {
    for out in [r#"{"labels":[]}"#, "{}", "not json"] {
        let (mut gh, _) = adapter(vec![Ok(out)]);
        assert_eq!(
            gh.several(&[key(7)]).remove(0).1,
            Err(Outcome::Unread(Unread::Malformed)),
            "{out}"
        );
    }
    let (mut gh, _) = adapter(vec![Err("HTTP 502")]);
    assert_eq!(
        gh.several(&[key(7)]).remove(0).1,
        Err(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe
        })
    );
    // The repository's own read answers beside the 404: a visible
    // repository makes the 404 the issue's own (#4083).
    let (mut gh, _) = adapter(vec![
        Err("HTTP 404"),
        Ok(r#"{"id":7001,"name":"widget","private":false}"#),
    ]);
    assert_eq!(gh.several(&[key(7)]).remove(0).1, Err(Outcome::NotFound));
}

/// The repository's labels, one page: none.
const NO_LABELS: &str = r#"{"data":{"repository":{"labels":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}}}}"#;

#[test]
fn prepare_makes_every_label_of_the_table_and_one_that_fails_stops_none() {
    let specs = table::specs();
    let mut answers = vec![Ok(NO_LABELS)];
    answers.extend(vec![Ok(""); specs.len()]);
    answers[3] = Err("HTTP 502");
    answers[6] = Err("HTTP 403");
    let (mut gh, asked) = adapter(answers);
    assert_eq!(
        gh.prepare(),
        Err({
            let mut u = Unprepared::new(Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe,
            });
            u.mark = Some(specs[2].name.clone());
            u
        })
    );
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), specs.len() + 2);
    assert!(asked[0].starts_with("api graphql "), "{}", asked[0]);
    assert!(is_name_question(&asked[1]), "asked once: {}", asked[1]);
    assert_eq!(
        asked[2],
        "label create tehas:ready --repo acme/widget --color=0e8a16 --description=Tehas: eligible for dispatch (apply by hand to authorize a cycle) --force"
    );
    for (call, spec) in asked[2..].iter().zip(&specs) {
        assert!(
            call.starts_with(&format!(
                "label create {} --repo acme/widget --color=",
                spec.name.as_str()
            )),
            "{call}"
        );
        assert!(call.ends_with(" --force"), "{call}");
    }
    let mut answers = vec![Ok(NO_LABELS)];
    answers.extend(vec![Ok(""); specs.len()]);
    let (mut gh, _) = adapter(answers);
    assert_eq!(gh.prepare(), Ok(()));
}

#[test]
fn prepare_whose_read_fails_still_makes_every_label_and_answers_the_read() {
    let specs = table::specs();
    let mut answers = vec![Err("HTTP 502")];
    answers.extend(vec![Ok(""); specs.len()]);
    let (mut gh, asked) = adapter(answers);
    let read = Outcome::Unavailable {
        why: Passing::Server,
        sent: Sent::Maybe,
    };
    assert_eq!(gh.prepare(), Err(Unprepared::new(read)));
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), specs.len() + 2);
    assert!(is_name_question(&asked[1]), "asked once: {}", asked[1]);
    assert!(asked[2..].iter().all(|c| c.starts_with("label create ")));
}

#[test]
fn ensure_mark_makes_a_projects_label_with_what_its_spec_gives() {
    let (mut gh, asked) = adapter(vec![Ok(""), Ok("")]);
    let bare = MarkSpec {
        name: MarkName::new("area-ui").unwrap(),
        colour: None,
        about: None,
    };
    assert_eq!(gh.ensure_mark(&bare), Ok(()));
    let full = MarkSpec {
        colour: Some(Colour::new("00ff00").unwrap()),
        about: Some("The UI".to_string()),
        ..bare
    };
    assert_eq!(gh.ensure_mark(&full), Ok(()));
    let asked = asked.lock().unwrap();
    assert!(is_name_question(&asked[0]), "{}", asked[0]);
    assert_eq!(
        asked[1..],
        [
            "label create area-ui --repo acme/widget --force",
            "label create area-ui --repo acme/widget --color=00ff00 --description=The UI --force"
        ]
    );
    // A name no label of tehas can have is refused with no call.
    let (mut gh, asked) = adapter(vec![]);
    let spaced = MarkSpec {
        name: MarkName::new("two words").unwrap(),
        colour: None,
        about: None,
    };
    assert_eq!(
        gh.ensure_mark(&spaced),
        Err(Outcome::Refused(Refusal::Invalid))
    );
    assert!(asked.lock().unwrap().is_empty());
}

/// Answers the question of the name as GitHub does for the fixture
/// project and every other call with nothing, and writes down the words of
/// each call that reaches it as gh is given them.
struct Words(Arc<Mutex<Vec<Vec<String>>>>);

impl GhRunner for Words {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.0
            .lock()
            .unwrap()
            .push(args.iter().map(|w| w.to_string()).collect());
        Ok(if is_name_question(&args.join(" ")) {
            HERE.to_string()
        } else {
            String::new()
        })
    }
}

/// The words of each label `ensure_mark` sends for `specs`, one handle,
/// past the question of the name.
fn label_words(specs: &[MarkSpec]) -> Vec<Vec<String>> {
    let words = Arc::default();
    let mut gh = GitHub::new("acme/widget", Box::new(Words(Arc::clone(&words))));
    for spec in specs {
        assert_eq!(gh.ensure_mark(spec), Ok(()), "{}", spec.name.as_str());
    }
    let sent = words.lock().unwrap().split_off(1);
    sent
}

/// Each label of the table passes the check of gh's words and reaches gh,
/// its colour and text each joined to its flag.
#[test]
fn every_label_of_the_table_reaches_gh_as_ensure_mark_builds_it() {
    let specs = table::specs();
    let sent = label_words(&specs);
    assert_eq!(sent.len(), specs.len());
    for (spec, words) in specs.iter().zip(&sent) {
        let mut want = vec![
            "label".to_string(),
            "create".to_string(),
            spec.name.as_str().to_string(),
            "--repo".to_string(),
            "acme/widget".to_string(),
        ];
        want.extend(
            spec.colour
                .iter()
                .map(|c| format!("--color={}", c.as_str())),
        );
        want.extend(spec.about.iter().map(|a| format!("--description={a}")));
        want.push("--force".to_string());
        assert_eq!(words, &want);
    }
}

/// A text that starts with a dash is sent: gh is given it joined to its
/// flag, so no word of it reads as a flag of its own.
#[test]
fn a_label_text_that_starts_with_a_dash_is_sent_joined_to_its_flag() {
    let spec = MarkSpec {
        name: MarkName::new("area-test").unwrap(),
        colour: Some(Colour::new("00ff00").unwrap()),
        about: Some("-x marks a test".to_string()),
    };
    let sent = label_words(&[spec]);
    assert_eq!(
        sent,
        [[
            "label",
            "create",
            "area-test",
            "--repo",
            "acme/widget",
            "--color=00ff00",
            "--description=-x marks a test",
            "--force",
        ]]
    );
}

#[test]
fn a_mark_goes_on_and_comes_off_as_its_label() {
    let (mut gh, asked) = adapter(vec![Ok(""), Err("HTTP 404"), Err("HTTP 502")]);
    let pause = Mark::Act(Act::Pause);
    assert_eq!(gh.mark(&key(7), &pause), Ok(()));
    // Not there is the state wanted.
    assert_eq!(gh.unmark(&key(7), &pause), Ok(()));
    assert!(gh.unmark(&key(7), &pause).is_err());
    let asked = asked.lock().unwrap();
    assert!(is_name_question(&asked[0]), "{}", asked[0]);
    assert_eq!(
        asked[1..],
        [
            "api -X POST repos/acme/widget/issues/7/labels -f labels[]=tehas:pause",
            "api -X DELETE repos/acme/widget/issues/7/labels/tehas%3Apause",
            "api -X DELETE repos/acme/widget/issues/7/labels/tehas%3Apause",
        ]
    );
    let (mut gh, asked) = adapter(vec![]);
    assert_eq!(
        gh.mark(&key(7), &Mark::Unknown),
        Err(Outcome::Refused(Refusal::Invalid))
    );
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn a_cite_is_githubs_reference_and_a_new_ticket_link_its_page() {
    let (gh, _) = adapter(vec![]);
    assert_eq!(gh.cite(&Cite::Ticket(Ref::Here(key(7)))), "#7");
    assert_eq!(gh.cite(&Cite::Account(Login::new("alice"))), "@alice");
    assert_eq!(
        gh.cite(&Cite::Mark(Mark::Act(Act::Approve))),
        format!("`{}`", table::APPROVAL_LABEL)
    );
    assert_eq!(gh.cite(&Cite::Mark(Mark::Unknown)), "");
    let finish = tehas_ports::Marker::Millwright(tehas_ports::MillwrightMarker::new(
        tehas_ports::BlueprintNo::new(12).unwrap(),
        tehas_ports::MillwrightAction::Finish,
    ));
    assert_eq!(
        gh.cite(&Cite::Marker(finish.clone())),
        table::cite_marker(&finish)
    );
    assert_eq!(
        gh.cite(&Cite::Marker(finish)),
        "`<!-- tehas:millwright issue=12 action=finish -->`"
    );
    assert_eq!(gh.cite(&Cite::Marker(tehas_ports::Marker::Unknown)), "");
    assert_eq!(
        gh.new_ticket_link("A b", "c&d").as_str(),
        "https://github.com/acme/widget/issues/new?title=A%20b&body=c%26d"
    );
    let fits = "x".repeat(3000);
    assert!(gh.new_ticket_link("A", &fits).as_str().ends_with(&fits));
    let long = "x".repeat(9000);
    assert_eq!(
        gh.new_ticket_link("A", &long).as_str(),
        "https://github.com/acme/widget/issues/new?title=A"
    );
}

/// A mark, an unmark and a label made confirm the repository: the first
/// write of a handle asks, and the writes after it ask nothing.
#[test]
fn a_handles_first_mark_confirms_the_repository_and_the_next_writes_ask_nothing() {
    let (mut gh, asked) = adapter_in("acme/widget", vec![Ok(HERE), Ok(""), Ok(""), Ok("")]);
    let pause = Mark::Act(Act::Pause);
    assert_eq!(gh.mark(&key(7), &pause), Ok(()));
    assert_eq!(gh.unmark(&key(7), &pause), Ok(()));
    let spec = MarkSpec {
        name: MarkName::new("area-ui").unwrap(),
        colour: None,
        about: None,
    };
    assert_eq!(gh.ensure_mark(&spec), Ok(()));
    let asked = asked.lock().unwrap();
    assert!(is_name_question(&asked[0]), "{}", asked[0]);
    assert_eq!(
        asked[1..],
        [
            "api -X POST repos/acme/widget/issues/7/labels -f labels[]=tehas:pause",
            "api -X DELETE repos/acme/widget/issues/7/labels/tehas%3Apause",
            "label create area-ui --repo acme/widget --force",
        ]
    );
}

/// A repository under another owner, or an id unlike the one the handle
/// read earlier, gets no mark, no unmark and no label.
#[test]
fn a_mark_unmark_or_label_on_a_repository_that_is_not_this_projects_is_refused() {
    let moved = HERE.replace("acme/widget", "mallory/widget");
    let other_id = HERE.replace("7001", "7002");
    let pause = Mark::Act(Act::Pause);
    let spec = MarkSpec {
        name: MarkName::new("area-ui").unwrap(),
        colour: None,
        about: None,
    };
    let refused = Err(Outcome::Unread(Unread::Inconsistent));
    type Write = fn(&mut GitHub, &Mark, &MarkSpec) -> tehas_ports::Did;
    let writes: [(&str, Write); 3] = [
        ("mark", |gh, m, _| gh.mark(&key(7), m)),
        ("unmark", |gh, m, _| gh.unmark(&key(7), m)),
        ("label", |gh, _, s| gh.ensure_mark(s)),
    ];
    for (what, write) in writes {
        let (mut gh, asked) = adapter_in("acme/widget", vec![Ok(&moved), Ok("")]);
        assert_eq!(write(&mut gh, &pause, &spec), refused, "{what} moved");
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "{what} moved: nothing written");
        assert!(is_name_question(&asked[0]));
        // The handle learned 7001 from a read of the ticket's parent.
        let (mut gh, asked) = adapter_in(
            "acme/widget",
            vec![Ok(ISSUE), Ok(PARENT), Ok(&other_id), Ok("")],
        );
        assert!(gh.several(&[key(7)]).remove(0).1.is_ok());
        assert_eq!(write(&mut gh, &pause, &spec), refused, "{what} other id");
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 3, "{what} other id: nothing written");
        assert!(is_name_question(&asked[2]));
    }
}
