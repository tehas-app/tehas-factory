//! tehas-plugin-gate: the plugins' gate (../plugin/src/gate.rs,
//! docs/specs/2026-11-21-plugins-web.md).
//!
//!   tehas-plugin-gate
//!
//! The settings are read as tehas_load leaves them in the environment:
//! TEHAS_HOME, TEHAS_DOMAIN, TEHAS_EDGE_ONE_LEVEL, TEHAS_REPO, TEHAS_PLUGINS,
//! TEHAS_PLUGINS_MAX, TEHAS_PLUGINS_OFF, each TEHAS_PLUGIN_GRANTS_<NAME>,
//! TEHAS_PLUGIN_ACCESS and TEHAS_PLUGIN_GATE_ADDR. The GitHub App's client
//! id and secret are read from ~/.config/tehas/github-app.client-id and
//! github-app.client-secret,
//! which no one but the host's user may read. It is off unless the feature
//! `plugins` is on: off, it says so and ends 0, and no port is opened.
//! Where the adapter host is not installed or the host's own units give it
//! no socket directory, and in a test or lab build that
//! keeps the gh stub, GitHub is asked on the direct path: through the ports'
//! `Site`, the GitHub adapter's site of TEHAS_REPO, which this wiring alone
//! makes (tehas_plugin::gate::ports):
//! the access questions through its identity and code host read handles,
//! each call run by the instance's gh shim, which takes the factory's
//! token from `tehasbot github-token`; and the sign-in through its identity
//! handle of the factory's own account at read scope, which trades the
//! code, names the person and runs no gh. The gate keeps no token.
//!
//! Where the adapter host is installed and the host's own units give the
//! gate its socket directory (the adapter is on and the home's libexec
//! directory holds `tehas-adapter`, where install.sh puts it), the
//! questions go to the operator's adapter over the gate's own socket
//! (console/adapter-api, 10.6): its realm preflight is asked before the
//! gate listens, and a host that is down, silent or unreadable stops the
//! command there. The units give the directory where the plugin part is
//! installed (`bootstrap.sh plugins <user>` writes the drop in); elsewhere
//! they give none and it reads GitHub directly, as in 2.0. The instance's
//! gh shim belongs to the direct path
//! alone. The sign-in's code exchange
//! stays the gate's own on both branches (10.1): the App's client and the
//! callback are read here whatever the branch, and the session's secret
//! never crosses the socket, so the adapter's answer to `signed_in` is a
//! refusal by design and the gate completes the exchange itself.
//!
//! A press is not asked of a runner yet: it answers 503 until the runner
//! implements [`Refresh`].
//!
//! Exit: 0 the feature is off; 78 a setting, the App's client or the
//! instance's gh shim is missing or malformed, or the operator's adapter
//! host is installed, its socket directory is given, and it is empty, not
//! readable as text, or cannot be reached; 1 it cannot listen.

use std::collections::HashMap;
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use tehas_core::forge::{Bounded, GhRunner};
use tehas_core::settings::rules;
use tehas_plugin::gate::catalog::Installed;
use tehas_plugin::gate::github::Level;
use tehas_plugin::gate::ports::Ports;
use tehas_plugin::gate::{self, Gate, Press, Refresh, Settings, Signins};
use tehas_ports::{
    Account, AccountId, Actor, Caller, Got, Identity, Login, Outcome, ProjectName, Refusal, Report,
    Reports, Scope, Secret, SignInCode, SignInState, Site, Standing, Token, WebLink,
};

/// Connections served at once; one more is 503.
const MOST: usize = 64;
/// Of those, the ones reading a body at once: a press or a sign-out past it
/// is 503, and the rest stay for the other routes.
const BODIES: usize = 16;

struct Unwired;

impl Refresh for Unwired {
    fn ask(&self, _: &str, _: &str, _: &str) -> Press {
        Press::Failed("the runner is not built yet".to_string())
    }
}

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

fn stop(why: &str) -> ! {
    eprintln!("tehas-plugin-gate: {why}");
    std::process::exit(78);
}

/// A file of the App's client: one line, readable by the host's user only.
fn client(home: &std::path::Path, name: &str) -> String {
    let at = home.join(".config/tehas").join(name);
    let Ok(meta) = std::fs::metadata(&at) else {
        stop(&format!(
            "{} is not there: the sign-in needs the GitHub App's client id and secret",
            at.display()
        ));
    };
    if meta.permissions().mode() & 0o077 != 0 {
        stop(&format!(
            "{} may be read by others: make it mode 600",
            at.display()
        ));
    }
    let text = std::fs::read_to_string(&at).unwrap_or_default();
    let value = text.trim_end_matches('\n');
    if !tehas_core::plugin::is_client_value(value) {
        stop(&format!(
            "{} is not one line of the App's client",
            at.display()
        ));
    }
    value.to_string()
}

/// The line said at the start when the load fell back to the loopback because
/// `host`, TEHAS_HOST_ADDR, is no address the gate may listen on
/// (rules::gate_default): the edge router cannot reach the gate there.
fn fallback(host: &str, addr: &str) -> Option<String> {
    let loopback = format!("127.0.0.1:{}", rules::GATE_PORT);
    (addr == loopback && host != "127.0.0.1" && rules::gate_default(host) == loopback).then(|| {
        format!(
            "TEHAS_HOST_ADDR is {host}, which the gate cannot listen on; listening on {loopback}, so the edge cannot reach the plugins' views (503)"
        )
    })
}

/// The name the gate's sign-in questions are metered under, as the gate's
/// ports module meters its other calls.
const CALLER: Caller = Caller::new("plugin-gate");

/// Who signs a person in: the factory's account at read scope, as the
/// gate's ports module asks it.
const READER: Actor = Actor::Ours(Scope::Read);

/// Whether the gate takes the operator's adapter host: only where it is
/// installed and the host's own units give the gate its socket directory,
/// and otherwise it reads GitHub directly
/// (`tehas_core::features::adapter_host_in`).
fn adapter_on(lookup: &dyn Fn(&str) -> Option<String>, home: &std::path::Path) -> bool {
    tehas_core::features::adapter_host_in(lookup, Some(home), true)
}

/// The gate's ports from the operator's adapter, over the socket directory
/// the operator gives in the environment (10.6). The realm preflight is
/// asked on the bare connection, before any handle opens: `Err` names a
/// host that is down, silent or unreadable, which the caller stops on
/// before it listens, so no byte reaches any host and no gh runs. The site
/// is pinned by the id on record under `home`, as the direct one is
/// (#3437).
fn adapter_ports(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: &std::path::Path,
) -> Result<Ports, String> {
    tehas_adapter_api::operator::connect_with(
        lookup,
        tehas_adapter_api::sockets::Socket::PluginGate,
        tehas_github::project_pin(home),
        // The bot id on record, as the in tree site reads it: the host
        // reads the factory's own account by it.
        tehas_core::accounts::bot(home).1,
        // The gate's lender, the one composition of ops (10.4): on the
        // upstream path the stamping lender, which stamps the gate's
        // read bound and the upstream's addresses, lends no token and
        // asks no mint; on the direct path the adapter's reads, minted
        // by ops with their own narrowing; none where the settings name
        // no app, so nothing needs one. Both halves read this `lookup`,
        // and the law in ops holds this one function.
        tehas_ops::github::lender(lookup),
    )
    .map(|site| Ports::new(Arc::new(site)))
    .map_err(|down| down.why)
}

/// The gate's own code exchange: the site of the App's client for people,
/// whose sign-in handle trades a code for the person and runs no gh. The
/// adapter's socket keeps refusing `signed_in` (the session's secret is
/// core's, 10.1 and 10.2), so the exchange lives here on both branches;
/// only this site's sign-in handle is ever asked, and its runner factory
/// answers unsupported so a call that must not happen is refused.
struct Exchange {
    site: Arc<tehas_github::GitHubSite>,
}

impl Signins for Exchange {
    fn handle(&self) -> Got<Box<dyn Identity + Send>> {
        self.site.identity(&READER, CALLER)
    }
}

/// One request's sign-in handle of the adapter branch: the adapter's
/// identity of the factory's account answers every identity question,
/// and the code exchange alone is answered by the gate's own client for
/// people.
struct Completed {
    remote: Box<dyn Identity + Send>,
    exchange: Box<dyn Identity + Send>,
}

impl Reports for Completed {
    fn take_reports(&mut self) -> Vec<Report> {
        let mut reports = self.remote.take_reports();
        reports.extend(self.exchange.take_reports());
        reports
    }
}

impl Identity for Completed {
    fn me(&mut self) -> Got<Account> {
        self.remote.me()
    }
    fn standing(&mut self, who: &AccountId) -> Got<Standing> {
        self.remote.standing(who)
    }
    fn account(&mut self, who: &AccountId) -> Got<Account> {
        self.remote.account(who)
    }
    fn account_by_login(&mut self, login: &Login) -> Got<Account> {
        self.remote.account_by_login(login)
    }
    fn is_organisation(&mut self, name: &Login) -> Got<bool> {
        self.remote.is_organisation(name)
    }
    fn assignable(&mut self, who: &AccountId) -> Got<bool> {
        self.remote.assignable(who)
    }
    fn token(&mut self, scope: Scope) -> Got<Token> {
        self.remote.token(scope)
    }
    fn token_over(&mut self, scope: Scope, projects: &[ProjectName]) -> Got<Token> {
        self.remote.token_over(scope, projects)
    }
    fn sign_in_link(&self, state: &SignInState) -> Got<WebLink> {
        self.remote.sign_in_link(state)
    }
    fn signed_in(&mut self, code: &SignInCode) -> Got<(Account, Secret)> {
        self.exchange.signed_in(code)
    }
    fn public(&mut self) -> Got<bool> {
        self.remote.public()
    }
}

/// The sign-in handles of the adapter branch: the adapter's identity,
/// with the code exchange completed by the gate's own client for people.
/// Each request asks for its own handle, as the built-in branch does.
struct AdapterSignins {
    ports: Ports,
    exchange: Arc<dyn Signins>,
}

impl Signins for AdapterSignins {
    fn handle(&self) -> Got<Box<dyn Identity + Send>> {
        let remote = self.ports.handle()?;
        let exchange = self.exchange.handle()?;
        Ok(Box::new(Completed { remote, exchange }))
    }
}

/// The ports of the branch [`adapter_on`] picks, with the sign-in handles
/// that go with them: the operator's adapter where its host is installed in
/// `home` and its socket directory given, and the direct site otherwise. On
/// the adapter branch `built_in` never runs: no gh shim
/// is asked and no site of the repository is made. The code exchange is
/// the gate's own on both branches, so `exchange` opens the App's client
/// only after the adapter has answered its preflight: a host that is down
/// stops before any file of the App's client is read.
fn gate_wiring(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: &std::path::Path,
    built_in: impl FnOnce() -> Ports,
    exchange: impl FnOnce() -> Arc<dyn Signins>,
) -> Result<(Ports, Box<dyn Signins>), String> {
    if adapter_on(lookup, home) {
        let ports = adapter_ports(lookup, home)?;
        let signins: Box<dyn Signins> = Box::new(AdapterSignins {
            ports: ports.clone(),
            exchange: exchange(),
        });
        Ok((ports, signins))
    } else {
        let ports = built_in();
        Ok((ports.clone(), Box::new(ports)))
    }
}

fn main() {
    if std::env::args().len() > 1 {
        eprintln!("usage: tehas-plugin-gate");
        std::process::exit(64);
    }
    if !tehas_core::features::on("plugins") {
        tehas_core::outln!("off");
        return;
    }
    let home = PathBuf::from(env("TEHAS_HOME"));
    if !home.is_absolute() {
        stop("TEHAS_HOME is not set");
    }
    let domain = env("TEHAS_DOMAIN");
    if domain.is_empty() {
        stop("TEHAS_DOMAIN is not set: a plugin's view is served only at a name of the domain");
    }
    let repo = env("TEHAS_REPO");
    if !rules::is_repo(&repo) {
        stop("TEHAS_REPO is not set");
    }
    let Some(access) = Level::of_setting(&env("TEHAS_PLUGIN_ACCESS")) else {
        stop("TEHAS_PLUGIN_ACCESS is not set: name the least permission on TEHAS_REPO that lets a person in");
    };
    let addr = env("TEHAS_PLUGIN_GATE_ADDR");
    if rules::check("TEHAS_PLUGIN_GATE_ADDR", &addr).is_err() {
        stop("TEHAS_PLUGIN_GATE_ADDR is not a private address and port");
    }
    let max = env("TEHAS_PLUGINS_MAX")
        .parse()
        .unwrap_or(tehas_core::plugin::MAX_DEFAULT);
    let pins = tehas_core::plugin::pins_of(&env("TEHAS_PLUGINS"), max)
        .unwrap_or_else(|why| stop(&format!("TEHAS_PLUGINS is not valid: {why}")));
    // A plugin the instance turned off is kept and not served: the gate
    // takes no name of TEHAS_PLUGINS_OFF, and its catalog holds the
    // rest by enablement.json.
    let off = tehas_core::plugin::off_list(&env("TEHAS_PLUGINS_OFF"))
        .unwrap_or_else(|why| stop(&format!("TEHAS_PLUGINS_OFF is not valid: {why}")));
    let pins: Vec<_> = pins
        .into_iter()
        .filter(|p| !off.iter().any(|n| n == &p.name))
        .collect();
    let mut grants = HashMap::new();
    for pin in &pins {
        let line = env(&tehas_core::plugin::grants_setting(&pin.name));
        if line.is_empty() {
            continue;
        }
        let g = tehas_core::plugin::grants(&line).unwrap_or_else(|why| {
            stop(&format!("the grants of {} are not valid: {why}", pin.name))
        });
        grants.insert(pin.name.clone(), g);
    }
    let one_level = env("TEHAS_EDGE_ONE_LEVEL") == "1";
    let settings = Settings {
        domain: domain.clone(),
        one_level,
        plugins: pins.iter().map(|p| p.name.clone()).collect(),
        access,
        home: home.clone(),
    };
    // The ports come from the operator's adapter where its host is
    // installed, and otherwise, or under a test's gh stub, from the direct
    // site. That site's gh runs as the instance's shim, each call
    // in the forge's bound, and the site knows the factory's account by
    // what the home records of its bot. The sign-in is the adapter's own,
    // through the same site: its identity handle of the factory's account
    // at read scope answers the link and the person, and runs no gh. The
    // client's secret goes only to curl's standard input. On the adapter
    // branch the operator's adapter answers the questions, and its realm
    // preflight has failed or passed before the App's client is opened;
    // the code exchange stays the gate's own there too, on a site that
    // trades nothing else.
    let (ports, signins) = match gate_wiring(
        &tehas_core::features::env_lookup,
        &home,
        || {
            let user_home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let client_id = client(&user_home, tehas_core::plugin::CLIENT_ID_FILE);
            let client_secret = client(&user_home, tehas_core::plugin::CLIENT_SECRET_FILE);
            let shim = tehas_ops::forge::gh_program(
                Some(&home.display().to_string()),
                &env("PATH"),
                tehas_github::host_gh(),
            )
            .unwrap_or_else(|missing| stop(&missing.to_string()));
            let Some(shim) = shim else {
                stop("the instance's gh shim is not there");
            };
            let make: tehas_github::MakeRunner = Arc::new(move |_| {
                Ok(Box::new(Bounded::new(&shim, tehas_ops::forge::CALL_BOUND))
                    as Box<dyn GhRunner>)
            });
            let callback =
                match tehas_ports::WebLink::new(gate::signin_callback(&domain, one_level)) {
                    Ok(link) => link,
                    Err(_) => stop("the sign-in's callback address is not a web link"),
                };
            let (bot, bot_id) = tehas_core::accounts::bot(&home);
            let site = tehas_github::GitHubSite::new(repo.clone(), &bot, bot_id, make)
                .with_people_client(tehas_github::PeopleClient {
                    id: client_id,
                    secret: tehas_ports::Secret::new(client_secret),
                    callback,
                })
                .with_pin(tehas_github::project_pin(&home));
            Ports::new(Arc::new(site))
        },
        || {
            let user_home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let client_id = client(&user_home, tehas_core::plugin::CLIENT_ID_FILE);
            let client_secret = client(&user_home, tehas_core::plugin::CLIENT_SECRET_FILE);
            let callback =
                match tehas_ports::WebLink::new(gate::signin_callback(&domain, one_level)) {
                    Ok(link) => link,
                    Err(_) => stop("the sign-in's callback address is not a web link"),
                };
            let (bot, bot_id) = tehas_core::accounts::bot(&home);
            let make: tehas_github::MakeRunner =
                Arc::new(|_| Err(Outcome::Refused(Refusal::Unsupported)));
            let site = tehas_github::GitHubSite::new(repo.clone(), &bot, bot_id, make)
                .with_people_client(tehas_github::PeopleClient {
                    id: client_id,
                    secret: tehas_ports::Secret::new(client_secret),
                    callback,
                })
                .with_pin(tehas_github::project_pin(&home));
            Arc::new(Exchange {
                site: Arc::new(site),
            })
        },
    ) {
        Ok(wiring) => wiring,
        Err(why) => stop(&format!("the adapter cannot be used: {why}")),
    };
    // Each request makes its own sign-in handle, so one slow or hostile
    // flow cannot stall the other sign-ins. The first handle is tried
    // here, so a broken wiring stops the gate before it listens.
    if let Err(why) = signins.handle() {
        stop(&format!("the sign-in is not available: {}", why.line()));
    }
    let catalog = Installed::new(home, pins, grants);
    let gate = Arc::new(Gate::new(
        settings,
        Box::new(ports.clone()),
        signins,
        Box::new(catalog),
        Box::new(Unwired),
    ));
    let listener = TcpListener::bind(&addr).unwrap_or_else(|e| {
        eprintln!("tehas-plugin-gate: cannot listen on {addr}: {e}");
        std::process::exit(1);
    });
    if let Some(why) = fallback(&env("TEHAS_HOST_ADDR"), &addr) {
        eprintln!("tehas-plugin-gate: {why}");
    }
    eprintln!("tehas-plugin-gate: listening on {addr}");
    gate::serve(listener, gate, MOST, BODIES);
}

#[cfg(test)]
mod tests {
    use super::{adapter_on, adapter_ports, fallback, gate_wiring, Exchange, Ports, Signins};
    use std::cell::Cell;
    use std::io::Read as _;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use tehas_adapter_api::caller::{Connection, End};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::{serves, Port, Socket};
    use tehas_adapter_api::typed::encode;
    use tehas_core::access::{GitHub as _, Permission};
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        AccountKind, Actor, Caller, Outcome, Refusal, Scope, SignInCode, SignInState, Standing,
    };

    /// The test variable naming the adapter, so that it is on.
    const NAMED: (&str, &str) = (tehas_core::features::TEST_VAR, "adapter");

    /// G1: the connect site's lender is the one composition of ops: on
    /// the upstream path it stamps the gate's read bound and lends no
    /// token, and a wrong socket at the site reads a different bound
    /// here.
    #[test]
    fn the_connect_site_lender_stamps_the_gate_bound() {
        let lookup = |name: &str| {
            (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "https://adapter.example.org".to_string())
        };
        let keys = tehas_ops::github::lender(&lookup).expect("an upstream named makes the lender");
        assert!(keys.lend().is_none(), "the upstream path lends no token");
        let bound = keys.bound().expect("the gate stamps its bound");
        assert_eq!(
            bound,
            vec![
                ("contents".to_string(), "read".to_string()),
                ("issues".to_string(), "read".to_string()),
                ("pull_requests".to_string(), "read".to_string()),
            ],
            "the read bound, not the writer's"
        );
    }

    /// The environment of an adapter run: the pairs the case adds, the
    /// adapter named so that it is on, and no gh stub.
    fn adapter_pairs<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        let mut all = vec![NAMED];
        all.extend_from_slice(pairs);
        all
    }

    /// A home where install.sh put the adapter host's program.
    fn installed() -> PathBuf {
        let home = temp("home");
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        home
    }

    /// A lookup over fixed pairs: what tehas_load and the operator leave
    /// in the environment for a test.
    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let owned: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| {
            owned
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    /// The world of the tests: alice writes on the project, which is
    /// public.
    fn world() -> World {
        World::new().with_account("alice", AccountKind::Person, Standing::Write)
    }

    fn temp(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "pg-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ))
    }

    /// A directory holding a `plugin-gate.sock` that records the bytes of
    /// each connection and closes without answering: a host that is up and
    /// broken. The bytes it took name what the caller asked before it gave
    /// up, which is what the stop test reads.
    fn broken_host() -> (PathBuf, Arc<Mutex<Vec<u8>>>) {
        let dir = temp("broken");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        let listener =
            UnixListener::bind(dir.join(Socket::PluginGate.name())).expect("the socket binds");
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&got);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                if let Ok(n) = stream.read(&mut buf) {
                    sink.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            }
        });
        (dir, got)
    }

    #[test]
    fn the_fallback_to_the_loopback_is_said_with_why() {
        let line = fallback("0.0.0.0", "127.0.0.1:8095").unwrap();
        assert_eq!(
            line,
            "TEHAS_HOST_ADDR is 0.0.0.0, which the gate cannot listen on; listening on 127.0.0.1:8095, so the edge cannot reach the plugins' views (503)"
        );
        assert!(fallback("tehas.example", "127.0.0.1:8095").is_some());
        // The loopback asked for, or an address the host has: nothing to say.
        assert_eq!(fallback("127.0.0.1", "127.0.0.1:8095"), None);
        let private = std::net::Ipv4Addr::new(10, 0, 0, 7);
        assert_eq!(
            fallback(&private.to_string(), &format!("{private}:8095")),
            None
        );
        // An address the instance named is its own choice.
        assert_eq!(fallback("0.0.0.0", &format!("{private}:8095")), None);
    }

    #[test]
    fn the_gh_stub_is_the_built_in_site_and_asks_no_socket_directory() {
        let asked = Mutex::new(Vec::new());
        // A test keeps the gh stub, so the direct path answers.
        let found = |name: &str| -> Option<String> {
            asked.lock().unwrap().push(name.to_string());
            (name == tehas_core::features::GH_STUB_VAR).then(|| "1".to_string())
        };
        let made = Cell::new(0);
        let w = world();
        let home = installed();
        let (ports, signins) = gate_wiring(
            &found,
            &home,
            || {
                made.set(made.get() + 1);
                Ports::new(Arc::new(FakeSite::new(&w)))
            },
            || unreachable!("the built-in branch asks no exchange of its own"),
        )
        .expect("the built-in branch answers");
        assert_eq!(made.get(), 1);
        // The only question was the stub's. Neither the selector nor a
        // socket directory was named, so the direct path never looks
        // for the operator.
        assert_eq!(
            *asked.lock().unwrap(),
            vec![tehas_core::features::GH_STUB_VAR.to_string()]
        );
        assert_eq!(ports.public(), Ok(true));
        assert!(signins.handle().is_ok(), "the built-in handles stand");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A client for people trading through a test's fake: what the
    /// adapter branch's exchange stands on.
    fn exchange_of(world: &World) -> Arc<dyn Signins> {
        Arc::new(Ports::new(Arc::new(FakeSite::new(world))))
    }

    #[test]
    fn the_gate_reads_the_served_operator_over_its_own_socket() {
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&adapter_pairs(&[(name, dir.to_str().unwrap())]));
        let home = installed();
        let (ports, _) = gate_wiring(
            &found,
            &home,
            || unreachable!("the adapter branch builds no site, gh shim included"),
            || exchange_of(&w),
        )
        .expect("the operator answers");
        assert_eq!(ports.public(), Ok(true));
        assert!(matches!(ports.permission("alice"), Ok(Permission::Of(..))));
        // Reads crossed the socket, and the gate wrote nothing.
        assert!(w.sent() > 0);
        assert!(w.wrote().is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_gate_socket_serves_the_site_and_identity_alone() {
        // Every port the world exports, opened as the gate's caller over
        // its own socket, answers exactly as the table of 10.5 says.
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let site = served.site(Socket::PluginGate);
        let by = Actor::Ours(Scope::Read);
        let caller = Caller::new("plugin-gate");
        for word in [
            "site",
            "tickets",
            "ticket-writes",
            "blueprints",
            "blueprint-writes",
            "code-host",
            "code-host-writes",
            "identity",
            "board",
            "mint",
        ] {
            let port = Port::parse(word).expect(word);
            let opened = match port {
                Port::Site => !site.realms().is_empty(),
                Port::Tickets => site.tickets(&by, caller).is_ok(),
                Port::TicketWrites => site.ticket_writes(&by, caller).is_ok(),
                Port::Blueprints => site.blueprints(&by, caller).is_ok(),
                Port::BlueprintWrites => site.blueprint_writes(&by, caller).is_ok(),
                Port::CodeHost => site.code_host(&by, caller).is_ok(),
                Port::CodeHostWrites => site.code_host_writes(&by, caller).is_ok(),
                Port::Identity => site.identity(&by, caller).is_ok(),
                Port::Board => site.board(&by, caller).is_ok(),
                // The mint is the host's own port, asked by a cycle of
                // its host alone: this socket does not serve it, and
                // the caller is refused before anything is asked of
                // the upstream. Opened reads that refusal, not the
                // absence of an answer: only the Forbidden end is not
                // opened, so a socket that served the mint, or ended
                // it any other way, reads as opened here and fails
                // against the table below.
                Port::Mint => {
                    let mut conn = Connection::connect(served.dir(), Socket::PluginGate)
                        .expect("the host is up");
                    !matches!(
                        conn.call(
                            Port::Mint,
                            "cycle",
                            vec![(
                                "args".to_string(),
                                encode(&(false,)).expect("a bool encodes")
                            )],
                            None,
                            None,
                            &mut |_| None,
                        ),
                        Ok(End::Outcome(Outcome::Forbidden, None))
                    )
                }
            };
            assert_eq!(opened, serves(Socket::PluginGate, port), "{word}");
        }
    }

    #[test]
    fn a_down_or_broken_adapter_is_a_stop_before_any_read_or_write() {
        // On every path below the built-in wiring must not run: no gh
        // shim is asked and no site of the repository is made.
        let no_site = || unreachable!("the adapter branch builds no site, gh included");
        // The App's client must not be opened either: only the realm
        // preflight may cross before the stop.
        let no_exchange = || unreachable!("no App's client is read before the stop");

        // Installed, and the operator named the directory empty.
        let home = installed();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, "")]));
        assert!(gate_wiring(&found, &home, no_site, no_exchange).is_err());

        // Installed and set to bytes that are no text: a stop with the
        // named reason, never direct, whatever the read of the variable.
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::ffi::OsStr::from_bytes(b"/run/\xff")
            .to_string_lossy()
            .into_owned();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, odd.as_str())]));
        let Err(why) = gate_wiring(&found, &home, no_site, no_exchange) else {
            panic!("an installed adapter set to bytes that are no text ran direct");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is not readable as text")),
            "{why}"
        );

        // A directory given that holds no sockets.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, empty.to_str().unwrap())]));
        assert!(gate_wiring(&found, &home, no_site, no_exchange).is_err());

        // A host bound that takes the bytes and answers nothing. It
        // records what reached it: only the realm preflight may arrive,
        // and no handle question after it.
        let (broken, got) = broken_host();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, broken.to_str().unwrap())]));
        let Err(why) = gate_wiring(&found, &home, no_site, no_exchange) else {
            panic!("a silent host answered");
        };
        // The realm preflight refused it, before any handle of the gate.
        assert!(why.contains("adapter"), "{why}");
        let asked = String::from_utf8_lossy(&got.lock().unwrap()).to_string();
        assert!(asked.contains("realms"), "the preflight asked it: {asked}");
        // An identity handle is the only question the gate would ask
        // next over the adapter: none of its calls may have gone out.
        assert!(
            !asked.contains("identity"),
            "no handle was opened over a host that answers nothing: {asked}"
        );

        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The variables of a case, the home, and whether the adapter is taken.
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a PathBuf, bool);

    #[test]
    fn the_adapter_is_taken_only_where_its_host_is_installed() {
        // The truth table in this (test) build. The adapter is taken only
        // when it is on, so install.sh installs its program, the program
        // is in the home, and the host's own units give it its socket
        // directory; never under the gh stub. The adapter is on by
        // default; a checkout installs no program for it, and so takes
        // the direct path, as does an install whose units give it none,
        // one without the plugin part.
        let stub = tehas_core::features::GH_STUB_VAR;
        let named = tehas_core::features::TEST_VAR;
        let sock = (SOCK_DIR, "/run/tehas-adapter");
        let (home, bare) = (installed(), temp("bare"));
        let cases: &[Case] = &[
            // On by default, its program in the home and its directory
            // given: installed.
            (&[sock], &home, true),
            (&[("TEHAS_ADAPTER", ""), sock], &home, true),
            (&[(named, "adapter-upstream"), sock], &home, true),
            // Installed, but the units give no directory: direct.
            (&[], &home, false),
            (&[("TEHAS_ADAPTER", "")], &home, false),
            (&[(named, "adapter-upstream")], &home, false),
            (&[NAMED], &home, false),
            // Given but empty: taken, and the preflight stops on it.
            (&[(SOCK_DIR, "")], &home, true),
            (&[NAMED, (SOCK_DIR, "")], &home, true),
            // On by default, but its program is not in the home.
            (&[], &bare, false),
            (&[sock], &bare, false),
            // On, but its program is not in the home.
            (&[NAMED], &bare, false),
            (&[NAMED, sock], &bare, false),
            // Installed.
            (&[NAMED, sock], &home, true),
            (&[NAMED, ("TEHAS_ADAPTER", ""), sock], &home, true),
            (&[NAMED, (stub, ""), sock], &home, true),
            (&[NAMED, (stub, " "), sock], &home, true),
            // The selector given a value turns it off.
            (&[NAMED, ("TEHAS_ADAPTER", "on"), sock], &home, false),
            // The gh stub keeps the direct path.
            (&[NAMED, (stub, "1"), sock], &home, false),
            (&[(stub, "1"), sock], &home, false),
            (&[(stub, "1")], &home, false),
        ];
        for (pairs, at, want) in cases {
            assert_eq!(
                adapter_on(&lookup(pairs), at),
                *want,
                "for {pairs:?} at {at:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn an_adapter_not_installed_or_not_named_is_direct_and_one_not_ready_stops() {
        let home = installed();
        let w = world();
        let direct = || Ports::new(Arc::new(FakeSite::new(&w)));
        let no_site = || unreachable!("the adapter branch builds no site, gh included");
        let no_exchange = || unreachable!("no App's client is read before the stop");
        // The gh stub: direct, whatever else is named.
        let stub = (tehas_core::features::GH_STUB_VAR, "1");
        let found = lookup(&[NAMED, stub, (SOCK_DIR, "")]);
        let (ports, _) = gate_wiring(&found, &home, direct, no_exchange).expect("the gh stub");
        assert_eq!(ports.public(), Ok(true));
        // Installed, and the host's own units give no socket directory:
        // direct, as an install without the plugin part is.
        for pairs in [&[][..], &[NAMED][..]] {
            let (ports, _) = gate_wiring(&lookup(pairs), &home, direct, no_exchange)
                .expect("installed, unset, the direct path");
            assert_eq!(ports.public(), Ok(true));
        }
        // Installed, named and reachable: the adapter's ports.
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&[NAMED, (name, dir.to_str().unwrap())]);
        let (ports, _) = gate_wiring(&found, &home, no_site, || exchange_of(&w))
            .expect("installed, named and reachable");
        assert_eq!(ports.public(), Ok(true));
        drop(served);
        // Installed and named empty: a stop with its own reason.
        let found = lookup(&[NAMED, (SOCK_DIR, "")]);
        let Err(why) = gate_wiring(&found, &home, no_site, no_exchange) else {
            panic!("an installed adapter named empty ran direct");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
        // Not installed: its program not in the home, by default too.
        // The direct path answers and needs no socket directory.
        let (ports, _) = gate_wiring(&lookup(&[]), &temp("bare"), direct, no_exchange)
            .expect("by default, no program, the direct path");
        assert_eq!(ports.public(), Ok(true));
        let (ports, _) = gate_wiring(&lookup(&[NAMED]), &temp("bare"), direct, no_exchange)
            .expect("no program, the direct path");
        assert_eq!(ports.public(), Ok(true));
        // Installed and not ready: a directory where nothing listens. The
        // gate stops with the reason, never direct.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&[NAMED, (SOCK_DIR, empty.to_str().unwrap())]);
        let Err(why) = gate_wiring(&found, &home, no_site, no_exchange) else {
            panic!("an installed adapter that serves nothing ran direct");
        };
        assert!(why.contains(Socket::PluginGate.name()), "{why}");
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_sign_in_completes_over_the_adapter_branch() {
        // The medium of the counted read: over the adapter branch a
        // person signs in. The access questions and the sign-in link stay
        // the adapter's; the code exchange alone is answered by the
        // gate's own client for people.
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&adapter_pairs(&[(name, dir.to_str().unwrap())]));
        // The gate's own served fake: a finished sign-in hands back
        // c0de for alice, good once.
        let exchange = World::new()
            .with_account("alice", AccountKind::Person, Standing::Write)
            .sign_in("c0de", "alice");
        let home = installed();
        let (ports, signins) = gate_wiring(
            &found,
            &home,
            || unreachable!("the adapter branch builds no site, gh included"),
            || exchange_of(&exchange),
        )
        .expect("the operator answers");
        // The other questions still ride the adapter's site.
        assert_eq!(ports.public(), Ok(true));
        assert!(matches!(ports.permission("alice"), Ok(Permission::Of(..))));
        let mut handle = signins.handle().expect("a sign-in handle");
        // The link is the adapter's answer: it stays a wire method.
        let link = handle
            .sign_in_link(&SignInState::new("st1"))
            .expect("the adapter links the person in");
        assert!(link.as_str().starts_with("https://fake.test/sign-in"));
        // The code is traded by the gate's own client: the served fake's
        // account and secret come back.
        let (person, secret) = handle
            .signed_in(&SignInCode::new("c0de"))
            .expect("the gate completes the exchange");
        assert_eq!(person.login.as_str(), "alice");
        assert_eq!(person.kind, AccountKind::Person);
        assert_eq!(secret.expose(), "secret-alice");
        // A sign-in asks reads of both sides and writes on neither.
        assert!(exchange.sent() > 0, "the exchange traded the code");
        assert!(w.wrote().is_empty() && exchange.wrote().is_empty());
        // The code is good once: used again, it is no sign-in.
        let mut again = signins.handle().expect("a fresh handle");
        assert!(matches!(
            again.signed_in(&SignInCode::new("c0de")),
            Err(Outcome::Refused(Refusal::Invalid))
        ));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_socket_refuses_the_exchange_and_an_unwired_exchange_is_a_stop() {
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&adapter_pairs(&[(name, dir.to_str().unwrap())]));
        let no_site = || unreachable!("the adapter branch builds no site, gh included");

        // The adapter's own handle still refuses the code exchange: the
        // session's secret is core's (10.1, 10.2), never the host's.
        let mut remote = adapter_ports(&found, &temp("pin"))
            .expect("the operator answers")
            .handle()
            .expect("the adapter opens an identity handle");
        let Err(why) = remote.signed_in(&SignInCode::new("c0de")) else {
            panic!("the socket answered a code exchange");
        };
        assert!(matches!(why, Outcome::Refused(Refusal::Unsupported)));
        assert_eq!(w.sent(), 0, "the refusal crosses no wire");

        // An adapter-branch wiring whose exchange holds no client for
        // people makes no handle: the sign-in preflight stops the gate
        // with 78 before it listens, and never half signs anyone in.
        let home = installed();
        let (_, signins) = gate_wiring(&found, &home, no_site, || {
            let make: tehas_github::MakeRunner =
                Arc::new(|_| Err(Outcome::Refused(Refusal::Unsupported)));
            let site =
                tehas_github::GitHubSite::new("acme/widget", "tehas-bot[bot]", Some(900), make);
            Arc::new(Exchange {
                site: Arc::new(site),
            })
        })
        .expect("the operator answers");
        assert!(
            signins.handle().is_err(),
            "no client for people is no sign-in"
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
