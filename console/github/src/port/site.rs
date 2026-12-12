//! The handle factory, `Site`: [`GitHubSite`] makes the handles of one
//! repository, each a [`GitHub`] over a runner the wiring makes for the
//! actor, and carrying the factory's own account, so an account that is
//! the factory's answers `Ours`. The adapter never obtains a token: the
//! runner it is given is how it reaches gh.

use std::sync::{Arc, Mutex};

use super::anonymous::{Anonymous, Public};
use super::people::{People, PeopleClient, Trade};
use super::unsupported;
use crate::tickets::{Bot, NOT_STARTED};
use crate::{table, AuthorisedCurl, Curl, GitHub};
use tehas_core::accounts::Accounts;
use tehas_core::forge::{Failed, GhRunner};
use tehas_ports::{
    Actor, At, BlueprintWrites, Blueprints, Board, Caller, CodeHost, CodeHostWrites, Got, Identity,
    Ledger, Mark, Marker, MeterRow, Notices, Outcome, Pool, PortName, ProjectId, Realm, Scope,
    Site, TicketWrites, Tickets,
};

/// What makes a runner of gh for an actor: the wiring's, so the adapter
/// never holds a token or a credential. It is asked only for an actor the
/// site hands handles to, `Actor::Ours(Scope::Full)` and `Actor::Operator`,
/// and `Actor::Ours(Scope::Read)` for a code host, tickets, blueprints or
/// board read handle.
pub type MakeRunner = Arc<dyn Fn(&Actor) -> Got<Box<dyn GhRunner>> + Send + Sync>;

/// GitHub as a `Site`: the code host and its own tracker, all three realms.
#[derive(Clone)]
pub struct GitHubSite {
    repo: String,
    bot: Bot,
    make: MakeRunner,
    meter: Arc<Mutex<Vec<MeterRow>>>,
    /// The time its handles stop at, if a view of `Site::until`.
    deadline: Option<At>,
    now: fn() -> i64,
    /// The client a person signs in through, if the wiring gave one.
    people: Option<Arc<People>>,
    /// curl, the ledger and the notice sink of anonymous reads, if the
    /// wiring asked for them.
    public: Option<Public>,
    /// The accounts its handles vouch the list of pull requests by, if the
    /// wiring gave them.
    accounts: Option<Arc<Accounts>>,
    /// The project's id on record of setup's record (#3437, `store
    /// project-pin`), if the wiring gave one: every write handle of a
    /// pinned site, and every code host handle it is asked a push remote
    /// for, is held to it (`GitHub::confirm_here`). None, where none is
    /// on record, pins nothing.
    pin: Option<ProjectId>,
    /// The id on record could not be read from the store
    /// (`project_pin`'s Err): the write handles carry the refusal, as the
    /// pin fails closed on its own read.
    pin_refused: bool,
}

impl GitHubSite {
    /// The site of `repo` (`owner/name`), whose runners `make` gives.
    ///
    /// The factory's account is its App's bot account: `bot_login` as the
    /// factory keeps it (`<slug>[bot]`, a trailing newline trimmed) and
    /// `bot_user_id`, GitHub's numeric user id of that bot account. That is
    /// not the GitHub App's id: given the App's id, no account is `Ours`.
    /// The factory records the bot's user id beside its login in
    /// `state/account-ids`, and `Identity::me` through a handle made for
    /// `Actor::Ours` answers it too. An account is `Ours` only when GitHub
    /// types it a bot and it carries that id; with no id given, none is.
    /// The caller reads both; the adapter reads no file and no variable.
    pub fn new(
        repo: impl Into<String>,
        bot_login: &str,
        bot_user_id: Option<u64>,
        make: MakeRunner,
    ) -> GitHubSite {
        GitHubSite {
            repo: repo.into(),
            bot: Bot::new(bot_login, bot_user_id),
            make,
            meter: Arc::new(Mutex::new(Vec::new())),
            deadline: None,
            now: tehas_core::time::now,
            people: None,
            public: None,
            accounts: None,
            pin: None,
            pin_refused: false,
        }
    }

    /// The same site pinning its write handles by what [`project_pin`]
    /// read of the project's id setup recorded (#3437): each write handle
    /// reads the repository behind its name once, before its first write,
    /// and refuses the write with nothing sent where GitHub answers
    /// another id, or the read fails or answers none
    /// (`GitHub::confirm_here`). A code host handle asked for a push
    /// remote is held to the id too, as a push is a write. Ok(None),
    /// where no id is on record, leaves the site unpinned, and every
    /// handle of an unpinned site behaves as it did before the pin. Err,
    /// where the store of the record could not be read at all, refuses
    /// every write of the site's write handles before anything is asked:
    /// the pin fails closed on its own read as it does on GitHub's.
    pub fn with_pin(self, pin: Result<Option<ProjectId>, String>) -> GitHubSite {
        let (id, refused) = match pin {
            Ok(id) => (id, false),
            Err(_) => (None, true),
        };
        GitHubSite {
            pin: id,
            pin_refused: refused,
            ..self
        }
    }

    /// The same site vouching the logins of its list of pull requests by
    /// `accounts`, the ones its caller counts, and not by the process's
    /// settings: one source of the recorded ids for a caller and its reads.
    pub fn with_accounts(self, accounts: Accounts) -> GitHubSite {
        GitHubSite {
            accounts: Some(Arc::new(accounts)),
            ..self
        }
    }

    /// The same site with the factory's client for people: its identity
    /// handles sign a person in (`Identity::sign_in_link`, `signed_in`),
    /// trading the code through the adapter's authorised curl. The wiring
    /// reads the client; the adapter reads no file and no variable. A site
    /// whose project is not `owner/name` signs no one in.
    pub fn with_people_client(self, client: PeopleClient) -> GitHubSite {
        let people = People::new(client, &self.repo, AuthorisedCurl::default()).map(Arc::new);
        GitHubSite { people, ..self }
    }

    /// The same site with the client for people trading through `trade`, a
    /// test's GitHub in place of curl.
    pub fn with_people_trading(self, client: PeopleClient, trade: Arc<dyn Trade>) -> GitHubSite {
        GitHubSite {
            people: Some(Arc::new(People::trading(client, trade))),
            ..self
        }
    }

    /// The same site answering `Actor::Anonymous`'s code host reads of a
    /// public project (Decided 76) through curl, with no credential, its
    /// budget kept in `ledger` as the anonymous holder's, and each change
    /// of that health told to `notices`.
    pub fn with_anonymous_reads(
        self,
        ledger: Arc<dyn Ledger>,
        notices: Arc<dyn Notices>,
    ) -> GitHubSite {
        self.with_anonymous_curl(Curl::new(), ledger, notices)
    }

    /// The same, through `curl`: a test's stub in curl's place.
    pub fn with_anonymous_curl(
        self,
        curl: Curl,
        ledger: Arc<dyn Ledger>,
        notices: Arc<dyn Notices>,
    ) -> GitHubSite {
        GitHubSite {
            public: Some(Public {
                curl,
                ledger,
                notices,
            }),
            ..self
        }
    }

    /// The same site reading the time from `now`: its handles' deadline
    /// and a spent budget's time, so a test answers a fixed time.
    pub fn on_clock(self, now: fn() -> i64) -> GitHubSite {
        GitHubSite { now, ..self }
    }

    /// A handle of `port` acting as `by`, or the outcome that stops its
    /// making before any request. The factory's account at full scope and
    /// the operator's own gh are run; every other actor is
    /// `Refused(Unsupported)`: a narrower scope, a given token, a person's
    /// or a deploy credential each need a token this adapter does not mint
    /// or keep yet, and handing them the full runner would widen them. The
    /// exception is the factory's account at read scope. Its code host,
    /// tickets, blueprints and board read handles run the runner the wiring
    /// makes for it: those ports have no write, and its remote fetches
    /// alone, so the scope is the handle's. Its identity handle, on a site
    /// given a client for people, signs a person in and runs no gh. A write
    /// handle asked at read scope or as Anonymous is `Forbidden`, as the
    /// trait says; Anonymous's code host reads are `code_host`'s, through
    /// curl.
    fn handle(&self, by: &Actor, caller: Caller, port: PortName, write: bool) -> Got<GitHub> {
        match by {
            Actor::Ours(Scope::Full) | Actor::Operator => {}
            Actor::Ours(Scope::Read)
                if !write
                    && matches!(
                        port,
                        PortName::CodeHost
                            | PortName::Tickets
                            | PortName::Blueprints
                            | PortName::Board
                    ) => {}
            // A sign-in, the factory's account at read scope (Decided 76):
            // the client for people alone, and no runner of gh, so the
            // handle asks GitHub nothing as the factory.
            Actor::Ours(Scope::Read) if port == PortName::Identity && !write => {
                let Some(people) = &self.people else {
                    return unsupported();
                };
                let mut gh = GitHub::new(self.repo.clone(), Box::new(NoCalls)).on_clock(self.now);
                gh.bot = Some(self.bot.clone());
                gh.people = Some(Arc::clone(people));
                return Ok(gh);
            }
            Actor::Ours(Scope::Read) | Actor::Anonymous if write => return Err(Outcome::Forbidden),
            _ => return unsupported(),
        }
        let runner = Metered {
            inner: (self.make)(by)?,
            meter: Arc::clone(&self.meter),
            caller,
            port,
            write,
            deadline: self.deadline,
            now: self.now,
        };
        let mut gh = GitHub::new(self.repo.clone(), Box::new(runner)).on_clock(self.now);
        gh.bot = Some(self.bot.clone());
        gh.as_bot = matches!(by, Actor::Ours(_));
        gh.fetch_only = *by == Actor::Ours(Scope::Read);
        gh.people = self.people.clone();
        gh.accounts = self.accounts.clone();
        // The pin guards writes alone: a read handle of a pinned site
        // asks nothing of the id (#3437). The code host handle is the
        // exception, because the remote it gives for a push is handed to
        // git to send a branch with: `git_remote` confirms the repository
        // before a push remote, and the pin rides the handle that check
        // is made on.
        let guarded = write || port == PortName::CodeHost;
        gh.pin = self.pin.clone().filter(|_| guarded);
        gh.pin_refused = self.pin_refused && guarded;
        Ok(gh)
    }
}

/// The runner of a sign-in's handle: it runs no gh, so the handle asks
/// nothing as the factory. A call is refused with this reason.
struct NoCalls;

impl GhRunner for NoCalls {
    fn run(&mut self, _: &[&str]) -> Result<String, String> {
        Err("a sign-in's handle asks GitHub nothing as the factory".into())
    }
}

/// The project's id on record of setup's record (#3437, `store
/// project-pin --show`), read from the state store of `home` for
/// [`GitHubSite::with_pin`]. It tells the three states apart, so a run
/// cannot write unpinned on a store it merely failed to read:
/// `Ok(Some(id))` where an id stands on record, `Ok(None)` where none
/// pins (an instance set up before the record, or one whose store is not
/// there at all, as an unpinned read has always answered), and Err where
/// a store that is there could not be read: busy or timed out past its
/// three tries, refusing, or answering something that does not read. Err
/// is told on stderr once, where the runs of the factory report, and
/// leaves a site's write handles refused: the pin fails closed on its own
/// read as it does on GitHub's. A store that is there can be asked and
/// can answer no id; a run that cannot see it can do no more, which is
/// why its absence unpins rather than refuses. The one read of the pin:
/// a wiring that gives a site its id calls this and never a copy of it.
pub fn project_pin(home: &std::path::Path) -> Result<Option<ProjectId>, String> {
    use tehas_core::verb::Verb;
    let program = home.join("libexec").join("store");
    let program = program.to_string_lossy();
    if !tehas_core::call::store_executable(&program) {
        return Ok(None);
    }
    let Some(given) = home.to_str() else {
        return Err(told_pin_unreadable(
            "the home names no directory the store can be asked in",
        ));
    };
    let words = Verb::ProjectPinShow.args();
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    let ask = || {
        tehas_core::call::store(
            &program,
            &args,
            std::time::Duration::from_secs(20),
            std::time::Duration::from_secs(2),
            &[("TEHAS_HOME", given)],
        )
    };
    // busy or timeout: asked again, a second apart, as every other read
    // of the store is.
    match tehas_core::call::store_try(3, std::time::Duration::from_secs(1), ask) {
        Ok(answer) => match &answer["id"] {
            serde_json::Value::Null => Ok(None),
            serde_json::Value::String(id) => Ok(Some(ProjectId::new(id))),
            _ => Err(told_pin_unreadable("the store's answer held no id to read")),
        },
        Err(no) => Err(told_pin_unreadable(
            no.get("line")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("the store did not answer"),
        )),
    }
}

/// The reason the record could not be read, told on stderr once a process
/// and returned for the caller's words (#3437).
fn told_pin_unreadable(why: &str) -> String {
    use std::sync::Once;
    static TOLD: Once = Once::new();
    TOLD.call_once(|| {
        eprintln!("tehas: the id on record could not be read ({why}); writes are refused until the store answers (#3437)")
    });
    why.to_string()
}

/// The realms GitHub serves: its own issues are the blueprints and the
/// tickets.
const REALMS: [Realm; 3] = [Realm::CodeHost, Realm::Issues, Realm::Tickets];

impl Site for GitHubSite {
    fn realms(&self) -> &[Realm] {
        &REALMS
    }

    fn tickets(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Tickets + Send>> {
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::Tickets,
            false,
        )?))
    }

    fn ticket_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn TicketWrites + Send>> {
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::Tickets,
            true,
        )?))
    }

    fn blueprints(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Blueprints + Send>> {
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::Blueprints,
            false,
        )?))
    }

    fn blueprint_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn BlueprintWrites + Send>> {
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::Blueprints,
            true,
        )?))
    }

    /// `Actor::Anonymous` reads through curl, on a site given it, and
    /// never through a runner of gh. A site given no curl refuses the
    /// anonymous handle: the console's update is the one program that
    /// reads anonymously, and its wiring always gives one, so this
    /// refusal is the wiring's guard, held by the test. The factory's
    /// account path answers on every site.
    fn code_host(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHost + Send>> {
        if *by == Actor::Anonymous {
            let Some(public) = &self.public else {
                return super::unsupported();
            };
            return Ok(Box::new(Anonymous::new(
                &self.repo,
                public,
                Arc::clone(&self.meter),
                caller,
                self.deadline,
                self.now,
            )));
        }
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::CodeHost,
            false,
        )?))
    }

    fn code_host_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHostWrites + Send>> {
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::CodeHost,
            true,
        )?))
    }

    fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>> {
        Ok(Box::new(self.handle(
            by,
            caller,
            PortName::Identity,
            false,
        )?))
    }

    /// GitHub answers the joined read itself, with one question a page.
    fn board(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Board + Send>> {
        Ok(Box::new(self.handle(by, caller, PortName::Board, false)?))
    }

    fn meter(&self) -> Vec<MeterRow> {
        lock(&self.meter).clone()
    }

    fn mark_name(&self, mark: &Mark) -> String {
        table::mark_name(mark)
    }

    /// The marker's text from the table, as a person types it in an issue.
    /// `""` for one that is not writable.
    fn marker_text(&self, marker: &Marker) -> String {
        table::marker_text(marker).unwrap_or_default()
    }

    /// A clone sharing the meter and the runner maker. A view of a view
    /// keeps the earlier deadline.
    fn until(&self, until: At) -> Arc<dyn Site> {
        let mut view = self.clone();
        view.deadline = Some(self.deadline.map_or(until, |d| d.min(until)));
        Arc::new(view)
    }
}

/// The meter, whole even after a handle panicked while it held the lock:
/// a count is never left half made.
fn lock(meter: &Mutex<Vec<MeterRow>>) -> std::sync::MutexGuard<'_, Vec<MeterRow>> {
    meter
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A runner that counts each call it sends in the site's meter: one call
/// and one point a request. A write handle's calls are `Writes`; a read
/// handle's GraphQL questions are `Priced` and its searches `Search`, the
/// pools the adapter reads their spent budget in, and its other REST reads
/// `Calls`.
struct Metered {
    inner: Box<dyn GhRunner>,
    meter: Arc<Mutex<Vec<MeterRow>>>,
    caller: Caller,
    port: PortName,
    write: bool,
    deadline: Option<At>,
    now: fn() -> i64,
}

impl Metered {
    /// Whether the handle's deadline has passed: a call then is not sent
    /// and not counted.
    fn past(&self) -> bool {
        self.deadline.is_some_and(|d| (self.now)() >= d.secs())
    }

    fn count(&self, args: &[&str]) {
        let pool = match (self.write, args) {
            (true, _) => Pool::Writes,
            (false, ["api", "graphql", ..]) => Pool::Priced,
            (false, args) if args.contains(&"search/issues") => Pool::Search,
            (false, _) => Pool::Calls,
        };
        count(&self.meter, self.caller, self.port, pool);
    }
}

/// One call and one point of `pool` in the meter, for `caller`'s `port`.
pub(super) fn count(meter: &Mutex<Vec<MeterRow>>, caller: Caller, port: PortName, pool: Pool) {
    let mut meter = lock(meter);
    let row = meter
        .iter_mut()
        .find(|r| r.caller == caller && r.port == port && r.pool == pool);
    match row {
        Some(row) => {
            row.calls = row.calls.saturating_add(1);
            row.points = row.points.saturating_add(1);
        }
        None => {
            let mut row = MeterRow::new(caller, port, pool);
            row.calls = 1;
            row.points = 1;
            meter.push(row);
        }
    }
}

impl GhRunner for Metered {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        if self.past() {
            return Err(NOT_STARTED.to_string());
        }
        self.count(args);
        self.inner.run(args)
    }

    fn run_input(&mut self, args: &[&str], input: &str) -> Result<String, String> {
        if self.past() {
            return Err(NOT_STARTED.to_string());
        }
        self.count(args);
        self.inner.run_input(args, input)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        if self.past() {
            return Err(Failed {
                why: NOT_STARTED.to_string(),
                answer: None,
            });
        }
        self.count(args);
        self.inner.run_answer(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Counts what reached gh, by any of the three ways.
    struct Sends(Arc<AtomicUsize>);

    impl GhRunner for Sends {
        fn run(&mut self, args: &[&str]) -> Result<String, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            // A push remote confirms the repository first, as every write
            // does: answer its question as the replays do, from the
            // synthetic name.
            if args
                .last()
                .is_some_and(|q| q.ends_with("{ databaseId nameWithOwner } }"))
            {
                let at = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/synthetic/repository/here/name.json");
                return std::fs::read_to_string(at).map_err(|e| e.to_string());
            }
            Ok("{}".into())
        }
        fn run_input(&mut self, _: &[&str], _: &str) -> Result<String, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok("{}".into())
        }
        fn run_answer(&mut self, _: &[&str]) -> Result<String, Failed> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok("{}".into())
        }
    }

    fn metered(write: bool, until: i64) -> (Metered, Arc<AtomicUsize>, Arc<Mutex<Vec<MeterRow>>>) {
        let sent = Arc::new(AtomicUsize::new(0));
        let meter = Arc::new(Mutex::new(Vec::new()));
        let m = Metered {
            inner: Box::new(Sends(Arc::clone(&sent))),
            meter: Arc::clone(&meter),
            caller: Caller::new("test.deadline"),
            port: PortName::Blueprints,
            write,
            deadline: Some(At::new(until)),
            now: || 1_000,
        };
        (m, sent, meter)
    }

    const ARGS: [&str; 2] = ["api", "repos/acme/widget/issues/7/comments"];

    /// A site whose wiring makes a runner that counts what reached it, and
    /// keeps each actor it was asked a runner for.
    fn recording_site() -> (GitHubSite, Arc<AtomicUsize>, Arc<Mutex<Vec<Actor>>>) {
        let sent = Arc::new(AtomicUsize::new(0));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (s, a) = (Arc::clone(&sent), Arc::clone(&asked));
        let make: MakeRunner = Arc::new(move |by: &Actor| {
            a.lock().unwrap().push(by.clone());
            Ok(Box::new(Sends(Arc::clone(&s))) as Box<dyn GhRunner>)
        });
        (GitHubSite::new("acme/widget", "", None, make), sent, asked)
    }

    const READ: Actor = Actor::Ours(Scope::Read);

    #[test]
    fn the_factory_s_read_scope_reads_the_code_host_through_its_own_runner() {
        let (site, sent, asked) = recording_site();
        let mut h = site.code_host(&READ, Caller::new("update")).unwrap();
        let _ = h.releases(tehas_ports::ALL_MAX);
        assert!(sent.load(Ordering::SeqCst) > 0);
        assert_eq!(*asked.lock().unwrap(), [READ]);
        assert!(h.remote(tehas_ports::Access::Fetch).is_ok());
        assert_eq!(
            h.remote(tehas_ports::Access::Push).unwrap_err(),
            Outcome::Forbidden
        );
        // The full scope's handle still pushes.
        let mut full = site
            .code_host(&Actor::Ours(Scope::Full), Caller::new("update"))
            .unwrap();
        assert!(full.remote(tehas_ports::Access::Push).is_ok());
    }

    #[test]
    fn the_factory_s_read_scope_writes_nothing_and_reads_through_its_own_runner() {
        let (site, sent, asked) = recording_site();
        let c = Caller::new("update");
        assert_eq!(
            site.code_host_writes(&READ, c).err(),
            Some(Outcome::Forbidden)
        );
        assert_eq!(site.ticket_writes(&READ, c).err(), Some(Outcome::Forbidden));
        assert_eq!(
            site.blueprint_writes(&READ, c).err(),
            Some(Outcome::Forbidden)
        );
        assert!(asked.lock().unwrap().is_empty());
        assert!(site.tickets(&READ, c).is_ok());
        assert!(site.blueprints(&READ, c).is_ok());
        assert!(site.board(&READ, c).is_ok());
        assert_eq!(*asked.lock().unwrap(), [READ, READ, READ]);
        // With no client for people, identity is no sign-in and no runner.
        let unsupported = Some(Outcome::Refused(tehas_ports::Refusal::Unsupported));
        assert_eq!(site.identity(&READ, c).err(), unsupported);
        assert_eq!(asked.lock().unwrap().len(), 3);
        assert_eq!(sent.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_write_with_input_past_the_deadline_is_not_sent_nor_counted() {
        for until in [1_000, 999] {
            let (mut m, sent, meter) = metered(true, until);
            let why = m.run_input(&ARGS, "{\"body\":\"x\"}").unwrap_err();
            assert_eq!(why, NOT_STARTED);
            assert_eq!(sent.load(Ordering::SeqCst), 0);
            assert!(lock(&meter).is_empty());
            let mut gh = GitHub::new("acme/widget", Box::new(m));
            let e = gh.call_input("the write", &ARGS, "{}").unwrap_err();
            assert_eq!(
                gh.outcome(&e),
                Outcome::Unavailable {
                    why: tehas_ports::Passing::Timeout,
                    sent: tehas_ports::Sent::No,
                }
            );
            assert_eq!(sent.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn a_call_keeping_gh_s_answer_past_the_deadline_is_not_sent_nor_counted() {
        for until in [1_000, 999] {
            let (mut m, sent, meter) = metered(false, until);
            let failed = m.run_answer(&ARGS).unwrap_err();
            assert_eq!((failed.why.as_str(), failed.answer), (NOT_STARTED, None));
            assert_eq!(sent.load(Ordering::SeqCst), 0);
            assert!(lock(&meter).is_empty());
            let e = crate::ForgeError::new("the read", failed.why);
            let gh = GitHub::new("acme/widget", Box::new(m));
            assert_eq!(
                gh.outcome(&e),
                Outcome::Unavailable {
                    why: tehas_ports::Passing::Timeout,
                    sent: tehas_ports::Sent::No,
                }
            );
        }
    }

    /// The home of a `project_pin` read: its `libexec/store` answers the
    /// call of the record as `body` says.
    fn pin_home(name: &str, body: &str) -> tehas_core::testdir::TestDir {
        let home = tehas_core::testdir::TestDir::new(name);
        let libexec = home.path().join("libexec");
        std::fs::create_dir_all(&libexec).unwrap();
        tehas_core::testing::write_exe(libexec.join("store"), body).unwrap();
        home
    }

    /// The store's own answer of the read, with `id` as it holds it.
    fn pin_answer(id: &str) -> String {
        format!("#!/bin/sh\nprintf '%s\\n' '{{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":{id}}}'\n")
    }

    #[test]
    fn the_pin_reads_the_id_the_store_holds() {
        let home = pin_home("pin-id", &pin_answer("\"7001\""));
        match project_pin(home.path()) {
            Ok(Some(id)) => assert_eq!(id.as_str(), "7001"),
            other => panic!("the id on record reads as an id: {other:?}"),
        }
    }

    #[test]
    fn the_pin_of_a_store_that_answers_with_no_id_is_none() {
        // An instance set up before the record: the store answers, and
        // holds no id. This is the unpinned state, not a refused read.
        let home = pin_home("pin-none", &pin_answer("null"));
        assert!(project_pin(home.path()).unwrap().is_none());
    }

    #[test]
    fn the_pin_of_a_store_that_cannot_be_asked_is_the_read_refused() {
        let home = pin_home("pin-refused", "#!/bin/sh\nexit 3\n");
        assert!(
            project_pin(home.path()).is_err(),
            "a refusing store is no answer"
        );
    }

    #[test]
    fn the_pin_of_an_answer_that_does_not_read_is_the_read_refused() {
        let home = pin_home("pin-noid", &pin_answer("7001"));
        assert!(
            project_pin(home.path()).is_err(),
            "an id that is no text is no answer of the record either"
        );
    }

    #[test]
    fn the_pin_of_a_home_with_no_store_pins_nothing() {
        // A store that is not there is not a store that failed: the read
        // answers none, unpinned, as every unpinned read has. The refused
        // state is a store that is there and could not be read.
        let home = tehas_core::testdir::TestDir::new("pin-absent");
        assert!(
            project_pin(home.path()).unwrap().is_none(),
            "no store to ask is no refusal"
        );
    }

    #[test]
    fn before_the_deadline_each_way_sends_and_counts() {
        let (mut m, sent, meter) = metered(true, 1_001);
        assert!(m.run_input(&ARGS, "{}").is_ok());
        assert!(m.run_answer(&ARGS).is_ok());
        assert!(m.run(&ARGS).is_ok());
        assert_eq!(sent.load(Ordering::SeqCst), 3);
        assert_eq!(lock(&meter)[0].calls, 3);
    }
}
