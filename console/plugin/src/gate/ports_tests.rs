//! The gate's questions through the ports, on the ports' fake site: what
//! each answer of the site reads as, which handles the gate asks for and
//! as whom, and that a failure stays a failure.

use super::*;
use std::sync::Mutex;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Socket;
use tehas_core::access::{check, AccountId, Level};
use tehas_ports::fake::{FakeSite, Fault, Faulty, IdentityOp, Op, World};
use tehas_ports::{
    Account, AccountKind, Actor, At, BlueprintWrites, Blueprints, Board, Caller, CodeHost,
    CodeHostWrites, Login, Mark, MeterRow, PortName, ProjectName, Realm, Report, Reports, Scope,
    Secret, SignInCode, SignInState, Standing, TicketWrites, Tickets, Token, Unread, WebLink,
};

/// A handle asked of the site: as whom, of which port, and whether a write
/// handle.
type Asked = (Actor, PortName, bool);

/// A site that records every handle asked of it and hands the inner
/// site's. With `gone`, its identity handles answer `NotFound` for every
/// standing, as a site does for an account that went between two reads.
#[derive(Clone)]
struct Spy {
    inner: Arc<dyn Site>,
    seen: Arc<Mutex<Vec<Asked>>>,
    gone: bool,
}

impl Spy {
    fn of(inner: impl Site + 'static) -> Spy {
        Spy {
            inner: Arc::new(inner),
            seen: Arc::new(Mutex::new(Vec::new())),
            gone: false,
        }
    }

    fn note(&self, by: &Actor, port: PortName, write: bool) {
        self.seen.lock().unwrap().push((by.clone(), port, write));
    }

    fn seen(&self) -> Vec<Asked> {
        self.seen.lock().unwrap().clone()
    }
}

impl Site for Spy {
    fn realms(&self) -> &[Realm] {
        self.inner.realms()
    }
    fn tickets(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Tickets + Send>> {
        self.note(by, PortName::Tickets, false);
        self.inner.tickets(by, caller)
    }
    fn ticket_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn TicketWrites + Send>> {
        self.note(by, PortName::Tickets, true);
        self.inner.ticket_writes(by, caller)
    }
    fn blueprints(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Blueprints + Send>> {
        self.note(by, PortName::Blueprints, false);
        self.inner.blueprints(by, caller)
    }
    fn blueprint_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn BlueprintWrites + Send>> {
        self.note(by, PortName::Blueprints, true);
        self.inner.blueprint_writes(by, caller)
    }
    fn code_host(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHost + Send>> {
        self.note(by, PortName::CodeHost, false);
        self.inner.code_host(by, caller)
    }
    fn code_host_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHostWrites + Send>> {
        self.note(by, PortName::CodeHost, true);
        self.inner.code_host_writes(by, caller)
    }
    fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>> {
        self.note(by, PortName::Identity, false);
        let handle = self.inner.identity(by, caller)?;
        if self.gone {
            return Ok(Box::new(Gone(handle)));
        }
        Ok(handle)
    }
    fn board(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Board + Send>> {
        self.note(by, PortName::Board, false);
        self.inner.board(by, caller)
    }
    fn meter(&self) -> Vec<MeterRow> {
        self.inner.meter()
    }
    fn mark_name(&self, mark: &Mark) -> String {
        self.inner.mark_name(mark)
    }
    fn until(&self, until: At) -> Arc<dyn Site> {
        self.inner.until(until)
    }
}

/// An identity handle whose every standing is `NotFound`.
struct Gone(Box<dyn Identity + Send>);

impl Reports for Gone {
    fn take_reports(&mut self) -> Vec<Report> {
        self.0.take_reports()
    }
}

impl Identity for Gone {
    fn me(&mut self) -> Got<Account> {
        self.0.me()
    }
    fn standing(&mut self, _: &AccountId) -> Got<Standing> {
        Err(Outcome::NotFound)
    }
    fn account(&mut self, who: &AccountId) -> Got<Account> {
        self.0.account(who)
    }
    fn account_by_login(&mut self, login: &Login) -> Got<Account> {
        self.0.account_by_login(login)
    }
    fn is_organisation(&mut self, name: &Login) -> Got<bool> {
        self.0.is_organisation(name)
    }
    fn assignable(&mut self, who: &AccountId) -> Got<bool> {
        self.0.assignable(who)
    }
    fn token(&mut self, scope: Scope) -> Got<Token> {
        self.0.token(scope)
    }
    fn token_over(&mut self, scope: Scope, projects: &[ProjectName]) -> Got<Token> {
        self.0.token_over(scope, projects)
    }
    fn sign_in_link(&self, state: &SignInState) -> Got<WebLink> {
        self.0.sign_in_link(state)
    }
    fn signed_in(&mut self, code: &SignInCode) -> Got<(Account, Secret)> {
        self.0.signed_in(code)
    }
    fn public(&mut self) -> Got<bool> {
        self.0.public()
    }
}

/// The world of the tests: alice writes, rob reads, bob is a bot, acme is
/// an organisation, and the code `good` signs alice in.
fn world() -> World {
    World::new()
        .with_account("alice", AccountKind::Person, Standing::Write)
        .with_account("rob", AccountKind::Person, Standing::Read)
        .with_account("bob", AccountKind::Bot, Standing::Write)
        .organisation("acme")
        .sign_in("good", "alice")
}

fn ports(spy: &Spy) -> Ports {
    Ports::new(Arc::new(spy.clone()))
}

fn id_of(w: &World, login: &str) -> AccountId {
    w.account(login, Realm::CodeHost).id.unwrap()
}

const AS_FACTORY: Asked = (Actor::Ours(Scope::Full), PortName::Identity, false);
const SIGN_IN: Asked = (Actor::Ours(Scope::Read), PortName::Identity, false);
const PUBLIC: Asked = (Actor::Ours(Scope::Read), PortName::Identity, false);

#[test]
fn a_logins_permission_is_its_account_and_that_accounts_standing() {
    let w = world();
    let spy = Spy::of(FakeSite::new(&w));
    let p = ports(&spy);
    assert_eq!(
        p.permission("alice"),
        Ok(Permission::Of(
            id_of(&w, "alice"),
            Standing::Write,
            "write".into()
        ))
    );
    assert_eq!(
        p.permission("rob"),
        Ok(Permission::Of(
            id_of(&w, "rob"),
            Standing::Read,
            "read".into()
        ))
    );
    // Two reads of identity for each login: the account, then its standing.
    assert_eq!(spy.seen(), vec![AS_FACTORY, AS_FACTORY]);
    assert_eq!(w.sent_by(&Actor::Ours(Scope::Full)), 4);
    assert_eq!(w.sent(), 4);
}

#[test]
fn each_standing_is_named_by_its_own_word() {
    for (standing, word) in [
        (Standing::None, "none"),
        (Standing::Read, "read"),
        (Standing::Triage, "triage"),
        (Standing::Write, "write"),
        (Standing::Maintain, "maintain"),
        (Standing::Admin, "admin"),
    ] {
        let w = World::new().with_account("carol", AccountKind::Person, standing);
        let p = Ports::new(Arc::new(FakeSite::new(&w)));
        assert_eq!(
            p.permission("carol"),
            Ok(Permission::Of(id_of(&w, "carol"), standing, word.into())),
            "{standing:?}"
        );
    }
}

#[test]
fn a_login_no_account_has_and_an_organisation_have_no_access() {
    let w = world();
    let p = Ports::new(Arc::new(FakeSite::new(&w)));
    assert_eq!(p.permission("nobody"), Ok(Permission::None));
    assert_eq!(p.permission("acme"), Ok(Permission::None));
}

#[test]
fn an_account_gone_before_its_standing_has_no_access() {
    let w = world();
    let mut spy = Spy::of(FakeSite::new(&w));
    spy.gone = true;
    assert_eq!(ports(&spy).permission("alice"), Ok(Permission::None));
}

#[test]
fn a_bot_holds_the_standing_the_site_gives_it() {
    let w = world();
    let p = Ports::new(Arc::new(FakeSite::new(&w)));
    assert_eq!(
        p.permission("bob"),
        Ok(Permission::Of(
            id_of(&w, "bob"),
            Standing::Write,
            "write".into()
        ))
    );
}

#[test]
fn a_login_github_never_gives_is_refused_before_any_handle() {
    let w = world();
    let spy = Spy::of(FakeSite::new(&w));
    let p = ports(&spy);
    for bad in ["", "-alice", "al ice", "alice/x", "../x", "a\nb"] {
        assert_eq!(
            p.permission(bad),
            Err(Outcome::Refused(Refusal::Invalid)),
            "{bad:?}"
        );
    }
    assert_eq!(spy.seen(), Vec::<Asked>::new());
    assert_eq!(w.sent(), 0);
}

#[test]
fn an_account_without_an_id_is_an_answer_that_does_not_read() {
    // A site that names the account but gives no id: never compared, never
    // let in.
    assert_eq!(
        read_id(Account::new(
            Realm::CodeHost,
            Login::new("alice"),
            AccountKind::Person
        )),
        Err(Outcome::Unread(Unread::Malformed))
    );
    let mut a = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
    a.id = Some(AccountId::new("7"));
    assert_eq!(read_id(a), Ok(AccountId::new("7")));
}

#[test]
fn whether_the_project_is_public_is_the_code_hosts_fact_read_through_identity_at_read_scope() {
    let w = world();
    let spy = Spy::of(FakeSite::new(&w));
    assert_eq!(ports(&spy).public(), Ok(true));
    assert_eq!(spy.seen(), vec![PUBLIC]);
    assert_eq!(w.sent_by(&Actor::Ours(Scope::Read)), 1);

    let w = world().private();
    let p = Ports::new(Arc::new(FakeSite::new(&w)));
    assert_eq!(p.public(), Ok(false));
}

#[test]
fn the_gate_reads_whether_the_project_is_public_over_its_own_socket() {
    // The plugin gate's socket serves the site and identity alone (10.5):
    // the public fact crosses as identity's, so the gate reads it there.
    for (w, public) in [(world(), true), (world().private(), false)] {
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let p = Ports::new(served.site(Socket::PluginGate));
        assert_eq!(p.public(), Ok(public));
        // Its permission questions ride the same socket.
        assert!(matches!(p.permission("alice"), Ok(Permission::Of(..))));
    }
}

#[test]
fn a_sign_in_is_the_identity_of_the_factory_at_read_scope() {
    let w = world();
    let spy = Spy::of(FakeSite::new(&w));
    let p = ports(&spy);
    let mut handle = p.handle().unwrap();
    let link = handle.sign_in_link(&SignInState::new("st8")).unwrap();
    assert!(link.as_str().contains("st8"), "{}", link.as_str());
    let (who, _) = handle.signed_in(&SignInCode::new("good")).unwrap();
    assert_eq!(who.login.as_str(), "alice");
    assert_eq!(who.id, Some(id_of(&w, "alice")));
    // Each request makes its own handle.
    let _again = p.handle().unwrap();
    assert_eq!(spy.seen(), vec![SIGN_IN, SIGN_IN]);
}

#[test]
fn the_gate_asks_for_no_write_handle_and_no_other_port() {
    let w = world();
    let spy = Spy::of(FakeSite::new(&w));
    let p = ports(&spy);
    let _ = p.permission("alice");
    let _ = p.permission("nobody");
    let _ = p.public();
    let _ = p.handle();
    for (by, port, write) in spy.seen() {
        assert!(!write, "{by:?} {port:?}");
        // Identity alone: the plugin gate's socket serves no other port.
        assert_eq!(port, PortName::Identity, "{by:?}");
    }
    assert!(w.wrote().is_empty());
}

#[test]
fn a_site_that_cannot_answer_is_a_failure_never_a_no() {
    let cases = [
        Op::Identity(IdentityOp::AccountByLogin),
        Op::Identity(IdentityOp::Standing),
        Op::Identity(IdentityOp::Public),
    ];
    for op in cases {
        let w = world();
        let site = Faulty::new(FakeSite::new(&w)).on(op, Fault::Unreachable);
        let p = Ports::new(Arc::new(site));
        let got = if op == Op::Identity(IdentityOp::Public) {
            p.public().map(|_| ())
        } else {
            p.permission("alice").map(|_| ())
        };
        let Err(o) = got else {
            panic!("{op:?} answered");
        };
        assert!(matches!(o, Outcome::Unavailable { .. }), "{op:?}: {o:?}");
    }
    let w = world();
    let site =
        Faulty::new(FakeSite::new(&w)).on(Op::Identity(IdentityOp::Standing), Fault::Forbidden);
    let p = Ports::new(Arc::new(site));
    assert_eq!(p.permission("alice"), Err(Outcome::Forbidden));
}

#[test]
fn a_site_that_makes_no_handle_is_a_failure() {
    // A site that serves no identity and no code host for the factory.
    let w = world().without_sign_in();
    let p = Ports::new(Arc::new(FakeSite::realm(&w, Realm::Tickets)));
    assert_eq!(p.public(), Err(Outcome::Refused(Refusal::Unsupported)));
    let h = p.handle().unwrap();
    assert_eq!(
        h.sign_in_link(&SignInState::new("s")),
        Err(Outcome::Refused(Refusal::Unsupported))
    );
}

#[test]
fn the_access_check_reads_the_ports_answers_as_it_read_githubs() {
    let w = world();
    let p = Ports::new(Arc::new(FakeSite::new(&w)));
    let alice = id_of(&w, "alice");
    // Write lets alice in, by her own id, and lets no other account in.
    let v = check(&p, Level::Write, "alice", Some(&alice)).unwrap();
    assert_eq!(v.user, Some(alice.clone()));
    assert_eq!(v.said, "alice has the role \"write\"");
    let v = check(&p, Level::Write, "alice", Some(&id_of(&w, "rob"))).unwrap();
    assert_eq!(v.user, None);
    // Maintain is more than she has; rob reads only.
    assert_eq!(
        check(&p, Level::Maintain, "alice", Some(&alice))
            .unwrap()
            .user,
        None
    );
    assert_eq!(check(&p, Level::Write, "rob", None).unwrap().user, None);
    // A public project lets no one in at read or triage, with no permission
    // asked.
    let before = w.sent_by(&Actor::Ours(Scope::Full));
    let v = check(&p, Level::Read, "rob", None).unwrap();
    assert_eq!(v.user, None);
    assert_eq!(w.sent_by(&Actor::Ours(Scope::Full)), before);
    // A private one lets rob in at read.
    let w = world().private();
    let p = Ports::new(Arc::new(FakeSite::new(&w)));
    let v = check(&p, Level::Read, "rob", None).unwrap();
    assert_eq!(v.user, Some(id_of(&w, "rob")));
    // Nobody has no access, said.
    let v = check(&p, Level::Read, "nobody", None).unwrap();
    assert_eq!(v.user, None);
    assert_eq!(v.said, "nobody has no access");
}
