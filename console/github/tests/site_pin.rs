//! The site's pin (#3437): a site given the id setup recorded reads the
//! repository behind its name once, before its write handle's first
//! write, and refuses the write with nothing sent where GitHub answers
//! another id, where the read fails, where its answer holds no id to
//! compare, or where the store of the record could not be read at all:
//! the pin fails closed. The push remote of a pinned site's code host is
//! a write too, and is refused the same way; a fetch remote asks nothing
//! of the id. An unpinned site, and every other read handle of a pinned
//! site, behave as they did before the pin.

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use tehas_core::forge::{Failed, GhRunner};
use tehas_github::{GitHubSite, MakeRunner};
use tehas_ports::{
    Access, Actor, Caller, CodeHost, Mark, Outcome, ProjectId, Scope, Site, TicketKey, Unread,
};

const PROJECT: &str = "acme/widget";
const BOT: &str = "tehas-bot[bot]";
const CALLER: Caller = Caller::new("test.site-pin");

/// The id GitHub holds of the fixture project.
const HERE: u64 = 7001;

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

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
/// name as `answer` says: with the given id, with no id at all, or with
/// a failure. Every other call answers `{}`, the way a made write does.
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
}

impl Answers {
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

/// The site of the fixture project, pinned as the read of the record came
/// back (`pin`: Ok(Some(id)) where an id stands on record, Ok(None) where
/// the store answered none, Err where it could not be read at all), its
/// one runner answering as `id` and `failed` say, and writing every call
/// down.
fn site(pin: Result<Option<&str>, &str>, id: Option<u64>, failed: bool) -> (GitHubSite, Calls) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&calls);
    let make: MakeRunner = Arc::new(move |_: &Actor| {
        Ok(Box::new(Answers {
            id,
            failed,
            calls: Arc::clone(&seen),
        }) as Box<dyn GhRunner>)
    });
    let site = GitHubSite::new(PROJECT, BOT, Some(900), make)
        .with_pin(pin.map(|id| id.map(ProjectId::new)).map_err(str::to_string));
    (site, calls)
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
fn a_pinned_site_refuses_a_write_whose_id_differs_and_sends_nothing() {
    // The name stands and the id does not: the write answers
    // `Unread(Inconsistent)` and the handle asked only the read of the
    // pin, before it.
    let (site, calls) = site(Ok(Some("999")), Some(HERE), false);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert_eq!(
        h.mark(&key(7), &Mark::Epic),
        Err(Outcome::Unread(Unread::Inconsistent))
    );
    assert_only_the_pin_read(&calls);
}

#[test]
fn a_pinned_site_writes_where_the_id_stands() {
    let (site, calls) = site(Ok(Some("7001")), Some(HERE), false);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert_eq!(h.mark(&key(7), &Mark::Epic), Ok(()));
    let calls = calls.lock().unwrap();
    assert!(is_name_of(&calls[0]), "the pin read first: {calls:?}");
    assert!(
        calls[1..].iter().any(|c| !is_name_of(c)),
        "the write went after the read: {calls:?}"
    );
}

#[test]
fn an_unpinned_site_writes_as_it_did_before_the_pin() {
    // With no id on record the site asks nothing of the pin: its write
    // goes as it always did.
    let (site, calls) = site(Ok(None), Some(HERE), false);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert_eq!(h.mark(&key(7), &Mark::Epic), Ok(()));
    let calls = calls.lock().unwrap();
    assert!(
        calls.iter().any(|c| !is_name_of(c)),
        "the write went: {calls:?}"
    );
}

#[test]
fn a_pinned_site_whose_read_fails_refuses_the_write_and_sends_nothing() {
    // Fail closed: a pin whose read of the repository answers nothing is
    // the write refused, and nothing but the failed read crossed.
    let (site, calls) = site(Ok(Some("7001")), None, true);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert!(h.mark(&key(7), &Mark::Epic).is_err());
    assert_only_the_pin_read(&calls);
}

#[test]
fn a_pinned_site_whose_answer_holds_no_id_refuses_the_write() {
    // An answer without an id to compare is no answer of the pin: the
    // write is refused too, with nothing sent.
    let (site, calls) = site(Ok(Some("7001")), None, false);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert!(h.mark(&key(7), &Mark::Epic).is_err());
    assert_only_the_pin_read(&calls);
}

#[test]
fn a_read_handle_of_a_pinned_site_asks_nothing_of_the_id() {
    // The pin guards writes alone: the read handle of a pinned site
    // never asks the question of the name.
    let (site, calls) = site(Ok(Some("7001")), Some(HERE), false);
    let mut h = site.tickets(&full(), CALLER).unwrap();
    let _ = h.several(&[key(7)]);
    let calls = calls.lock().unwrap();
    assert!(
        !calls.iter().any(|c| is_name_of(c)),
        "a read handle asked the pin: {calls:?}"
    );
}

#[test]
fn a_second_write_of_a_confirmed_handle_asks_the_pin_once() {
    // One read per handle: the handle that wrote once asks nothing for
    // its next write either.
    let (site, calls) = site(Ok(Some("7001")), Some(HERE), false);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert_eq!(h.mark(&key(7), &Mark::Epic), Ok(()));
    assert_eq!(h.unmark(&key(7), &Mark::Epic), Ok(()));
    let asked = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| is_name_of(c))
        .count();
    assert_eq!(asked, 1, "the pin asked twice: {calls:?}");
}

/// The code host handle of `pin`, as the site makes it for the factory.
fn code_host(pin: Result<Option<&str>, &str>, id: Option<u64>) -> (Box<dyn CodeHost>, Calls) {
    let (site, calls) = site(pin, id, false);
    (site.code_host(&full(), CALLER).unwrap(), calls)
}

#[test]
fn a_pinned_site_refuses_a_push_remote_whose_id_differs_and_sends_nothing() {
    // A push remote is a write of the branch to that repository: the id
    // that differs from the record is no remote given, and the only call
    // is the read of the pin.
    let (mut h, calls) = code_host(Ok(Some("999")), Some(HERE));
    assert!(
        matches!(
            h.remote(Access::Push),
            Err(Outcome::Unread(Unread::Inconsistent))
        ),
        "a push remote where the pin says otherwise"
    );
    assert_only_the_pin_read(&calls);
}

#[test]
fn a_pinned_site_gives_a_push_remote_where_the_id_stands() {
    let (mut h, calls) = code_host(Ok(Some("7001")), Some(HERE));
    assert!(
        h.remote(Access::Push).is_ok(),
        "the remote goes with the id"
    );
    let calls = calls.lock().unwrap();
    assert!(
        calls.iter().any(|c| is_name_of(c)),
        "the remote confirmed the repository first: {calls:?}"
    );
}

#[test]
fn an_unpinned_site_gives_a_push_remote_as_it_did_before_the_pin() {
    // No id on record compares against nothing: the confirm of the remote
    // reads the name as it did before the pin, the repository is its own,
    // and the remote stands.
    let (mut h, calls) = code_host(Ok(None), Some(HERE));
    assert!(h.remote(Access::Push).is_ok());
    let calls = calls.lock().unwrap();
    assert!(
        calls.iter().any(|c| is_name_of(c)),
        "the confirm ran as it did before the pin: {calls:?}"
    );
}

#[test]
fn a_fetch_remote_asks_nothing_of_the_id_even_where_it_differs() {
    // A fetch remote carries nothing out: it confirms no repository and
    // asks nothing, as every read handle of a pinned site does. The push
    // alone is held to the id.
    let (mut h, calls) = code_host(Ok(Some("999")), Some(HERE));
    assert!(
        h.remote(Access::Fetch).is_ok(),
        "the fetch remote is unaffected by the pin"
    );
    assert!(
        calls.lock().unwrap().is_empty(),
        "a fetch asked something: {calls:?}"
    );
}

#[test]
fn a_site_whose_store_could_not_be_read_refuses_writes_and_sends_nothing() {
    // Fail closed on the record's own read: with the store unreadable the
    // write is refused with the pin's outcome, and nothing at all is
    // asked, neither of GitHub nor of the store again.
    let (site, calls) = site(Err("the store did not answer"), Some(HERE), false);
    let mut h = site.ticket_writes(&full(), CALLER).unwrap();
    assert_eq!(
        h.mark(&key(7), &Mark::Epic),
        Err(Outcome::Unread(Unread::Inconsistent))
    );
    assert!(
        calls.lock().unwrap().is_empty(),
        "a write crossed on an unreadable record: {calls:?}"
    );
}

#[test]
fn a_site_whose_store_could_not_be_read_refuses_a_push_remote_too() {
    let (mut h, calls) = code_host(Err("the store did not answer"), Some(HERE));
    assert!(
        matches!(
            h.remote(Access::Push),
            Err(Outcome::Unread(Unread::Inconsistent))
        ),
        "a push remote where the pin says otherwise"
    );
    assert!(
        calls.lock().unwrap().is_empty(),
        "a remote was built on an unreadable record: {calls:?}"
    );
}

#[test]
fn the_ports_push_remote_law_of_the_pin_holds_on_the_site() {
    // The law every site is held to (`laws::pin`): the site pinned to an
    // id GitHub does not give offers no push remote through either code
    // host handle, and a fetch remote still goes.
    let (site, calls) = site(Ok(Some("999")), Some(HERE), false);
    if let Err(e) = tehas_ports::laws::pin::another_projects_id_gives_no_push_remote(&site, CALLER)
    {
        panic!("{}: {}", e.law, e.what);
    }
    let calls = calls.lock().unwrap();
    assert!(
        calls.iter().all(|c| is_name_of(c)),
        "beyond the reads of the pin: {calls:?}"
    );
}
