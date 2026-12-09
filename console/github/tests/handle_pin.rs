//! The pin of a direct handle (#3437): a handle given the id setup
//! recorded with [`tehas_github::GitHub::with_pin`] reads the repository
//! behind its name once, before its first write, and refuses the write
//! with nothing sent where GitHub answers another id or where the read
//! fails. An unpinned handle writes as it did before the pin. The check
//! is the site's own (`GitHub::confirm_here`): a pinned handle is held to
//! the id as a write handle of a pinned site is.

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use tehas_core::forge::{Failed, GhRunner};
use tehas_github::GitHub;
use tehas_ports::{Mark, Outcome, ProjectId, TicketKey, TicketWrites, Unread};

const PROJECT: &str = "acme/widget";
const HERE: u64 = 7001;

fn key(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

/// The question of the name, as the adapter asks it: the read of the pin.
fn is_name(args: &[&str]) -> bool {
    args.get(1) == Some(&"graphql")
        && args
            .last()
            .is_some_and(|q| q.ends_with("{ databaseId nameWithOwner } }"))
}

/// The same question, as a recorded call holds its words.
fn is_name_of(words: &[String]) -> bool {
    is_name(&words.iter().map(String::as_str).collect::<Vec<_>>())
}

/// What a runner saw: every call's words, in the order they came.
type Calls = Arc<Mutex<Vec<Vec<String>>>>;

/// A runner that writes every call down and answers the question of the
/// name as `answer` says: with the given id, with no id at all, or with a
/// failure. Every other call answers `{}`, the way a made write does.
struct Answers {
    /// The id the question of the name answers, None for an answer that
    /// holds none, and `failed` makes the read answer nothing at all.
    id: Option<u64>,
    failed: bool,
    calls: Calls,
}

impl Answers {
    fn name_answer(&self) -> Result<String, String> {
        if self.failed {
            return Err("the site did not answer".to_string());
        }
        Ok(match self.id {
            Some(id) => format!(
                r#"{{"data":{{"repository":{{"databaseId":{id},"nameWithOwner":"{PROJECT}"}}}}}}"#
            ),
            None => format!(r#"{{"data":{{"repository":{{"nameWithOwner":"{PROJECT}"}}}}}}"#),
        })
    }

    fn noted(&mut self, args: &[&str]) {
        self.calls
            .lock()
            .unwrap()
            .push(args.iter().map(|a| a.to_string()).collect());
    }
}

impl GhRunner for Answers {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.noted(args);
        if is_name(args) {
            return self.name_answer();
        }
        Ok("{}".to_string())
    }

    fn run_input(&mut self, args: &[&str], _: &str) -> Result<String, String> {
        self.noted(args);
        Ok("{}".to_string())
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        self.run(args).map_err(|why| Failed { why, answer: None })
    }
}

/// The direct handle of the fixture project, as the console's wiring makes
/// it, pinned to `pin` as setup recorded it (None leaves it unpinned), its
/// runner answering the question of the name as `id` and `failed` say, and
/// writing every call down.
fn handle(pin: Option<&str>, id: Option<u64>, failed: bool) -> (GitHub, Calls) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let gh = GitHub::new(
        PROJECT,
        Box::new(Answers {
            id,
            failed,
            calls: Arc::clone(&calls),
        }),
    );
    (gh.with_pin(pin.map(ProjectId::new)), calls)
}

/// The calls a refused write may have left: the one read of the pin, and
/// nothing else, so no write crossed.
fn assert_only_the_pin_read(calls: &Calls) {
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1, "beyond the read of the pin: {calls:?}");
    assert!(
        is_name_of(&calls[0]),
        "the one call is not the read of the pin: {}",
        calls[0].join(" ")
    );
}

#[test]
fn a_pinned_handle_refuses_a_write_whose_id_differs_and_sends_nothing() {
    // The name stands and the id does not: the write answers
    // `Unread(Inconsistent)` and the handle asked only the read of the
    // pin, before it.
    let (mut gh, calls) = handle(Some("999"), Some(HERE), false);
    assert_eq!(
        gh.mark(&key(7), &Mark::Epic),
        Err(Outcome::Unread(Unread::Inconsistent))
    );
    assert_only_the_pin_read(&calls);
}

#[test]
fn a_pinned_handle_writes_where_the_id_stands() {
    let (mut gh, calls) = handle(Some("7001"), Some(HERE), false);
    assert_eq!(gh.mark(&key(7), &Mark::Epic), Ok(()));
    let calls = calls.lock().unwrap();
    assert!(is_name_of(&calls[0]), "the pin read first: {calls:?}");
    assert!(
        calls[1..].iter().any(|c| !is_name_of(c)),
        "the write went after the read: {calls:?}"
    );
}

#[test]
fn a_pinned_handle_whose_read_fails_refuses_the_write_and_sends_nothing() {
    // Fail closed: a pin whose read of the repository answers nothing is
    // the write refused, and nothing but the failed read crossed.
    let (mut gh, calls) = handle(Some("7001"), None, true);
    assert!(gh.mark(&key(7), &Mark::Epic).is_err());
    assert_only_the_pin_read(&calls);
}

#[test]
fn an_unpinned_handle_writes_as_it_did_before_the_pin() {
    // With no id given the handle asks nothing of the pin: its write goes
    // as it always did.
    let (mut gh, calls) = handle(None, Some(HERE), false);
    assert_eq!(gh.mark(&key(7), &Mark::Epic), Ok(()));
    let calls = calls.lock().unwrap();
    assert!(
        calls.iter().any(|c| !is_name_of(c)),
        "the write went: {calls:?}"
    );
}
