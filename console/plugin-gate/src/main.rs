//! tehas-plugin-gate: the plugins' gate (../plugin/src/gate.rs,
//! docs/specs/2026-11-21-plugins-web.md).
//!
//!   tehas-plugin-gate
//!
//! The settings are read as tehas_load leaves them in the environment:
//! TEHAS_HOME, TEHAS_DOMAIN, TEHAS_EDGE_ONE_LEVEL, TEHAS_REPO, TEHAS_PLUGINS,
//! TEHAS_PLUGINS_MAX, TEHAS_PLUGINS_OFF, each TEHAS_PLUGIN_GRANTS_<NAME>,
//! TEHAS_PLUGIN_ACCESS, TEHAS_PLUGIN_GATE_ADDR and TEHAS_ADAPTER. The GitHub App's client
//! id and secret are read from ~/.config/tehas/github-app.client-id and
//! github-app.client-secret,
//! which no one but the host's user may read. It is off unless the feature
//! `plugins` is on: off, it says so and ends 0, and no port is opened.
//! GitHub is asked through the ports' `Site`, the adapter's site of
//! TEHAS_REPO, which this wiring alone makes (tehas_plugin::gate::ports):
//! the access questions through its identity and code host read handles,
//! each call run by the instance's gh shim, which takes the factory's
//! token from `tehasbot github-token`; and the sign-in through its identity
//! handle of the factory's own account at read scope, which trades the
//! code, names the person and runs no gh. The gate keeps no token.
//!
//! With TEHAS_ADAPTER on, the questions go instead to the operator's
//! adapter over the gate's own socket (console/adapter-api, 10.6): its
//! realm preflight is asked before the gate listens, and a host that is
//! down, silent or unreadable stops the command there. The App's client
//! and the instance's gh shim belong to the built-in branch alone. The
//! adapter is still being built, so a release refuses the setting and the
//! built-in branch answers every host today.
//!
//! A press is not asked of a runner yet: it answers 503 until the runner
//! implements [`Refresh`].
//!
//! Exit: 0 the feature is off; 78 a setting, the App's client or the
//! instance's gh shim is missing or malformed, or the operator's adapter
//! cannot be reached with the adapter setting on; 1 it cannot listen.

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

/// Whether the instance put the callers on the operator's adapter: on only
/// at exactly 1, as the load leaves a switch. The adapter is still being
/// built, so a release refuses the setting.
fn adapter_on(lookup: &dyn Fn(&str) -> Option<String>) -> bool {
    lookup("TEHAS_ADAPTER").is_some_and(|v| v == "1")
}

/// The gate's ports from the operator's adapter, over the socket directory
/// the operator gives in the environment (10.6). The realm preflight is
/// asked on the bare connection, before any handle opens: `Err` names a
/// host that is down, silent or unreadable, which the caller stops on
/// before it listens, so no byte reaches any host and no gh runs.
fn adapter_ports(lookup: &dyn Fn(&str) -> Option<String>) -> Result<Ports, String> {
    tehas_adapter_api::operator::connect_with(
        lookup,
        tehas_adapter_api::sockets::Socket::PluginGate,
    )
    .map(|site| Ports::new(Arc::new(site)))
    .map_err(|down| down.why)
}

/// The ports of the branch the setting picks: the operator's adapter when
/// TEHAS_ADAPTER is on, and the built-in site otherwise. With the setting
/// on, `built_in` never runs: no gh shim is asked, the App's client is not
/// opened, and no site of the repository is made.
fn gate_ports(
    lookup: &dyn Fn(&str) -> Option<String>,
    built_in: impl FnOnce() -> Ports,
) -> Result<Ports, String> {
    if adapter_on(lookup) {
        adapter_ports(lookup)
    } else {
        Ok(built_in())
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
    // The ports come from the branch the adapter setting picks, the
    // built-in site by default. That site's gh runs as the instance's
    // shim, each call in the forge's bound, and the site knows the
    // factory's account by what the home records of its bot. The sign-in
    // is the adapter's own, through the same site: its identity handle of
    // the factory's account at read scope answers the link and the person,
    // and runs no gh. The client's secret goes only to curl's standard
    // input. With the setting on the operator's adapter answers instead,
    // and its realm preflight has failed or passed before this line ends.
    let ports = match gate_ports(&|name| std::env::var(name).ok(), || {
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
            Ok(Box::new(Bounded::new(&shim, tehas_ops::forge::CALL_BOUND)) as Box<dyn GhRunner>)
        });
        let callback = match tehas_ports::WebLink::new(gate::signin_callback(&domain, one_level)) {
            Ok(link) => link,
            Err(_) => stop("the sign-in's callback address is not a web link"),
        };
        let (bot, bot_id) = tehas_core::accounts::bot(&home);
        let site = tehas_github::GitHubSite::new(repo.clone(), &bot, bot_id, make)
            .with_people_client(tehas_github::PeopleClient {
                id: client_id,
                secret: tehas_ports::Secret::new(client_secret),
                callback,
            });
        Ports::new(Arc::new(site))
    }) {
        Ok(ports) => ports,
        Err(why) => stop(&format!("the adapter is not reachable: {why}")),
    };
    // Each request makes its own sign-in handle, so one slow or hostile
    // flow cannot stall the other sign-ins. The first handle is tried
    // here, so a broken wiring stops the gate before it listens.
    if let Err(why) = ports.handle() {
        stop(&format!("the sign-in is not available: {}", why.line()));
    }
    let catalog = Installed::new(home, pins, grants);
    let gate = Arc::new(Gate::new(
        settings,
        Box::new(ports.clone()),
        Box::new(ports),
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
    use super::{fallback, gate_ports, Ports};
    use std::cell::Cell;
    use std::io::Read as _;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::{serves, Port, Socket};
    use tehas_core::access::{GitHub as _, Permission};
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{AccountKind, Actor, Caller, Scope, Standing};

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

    /// A directory holding a `plugin-gate.sock` that takes the bytes sent
    /// and closes without answering: a host that is up and broken.
    fn broken_host() -> PathBuf {
        let dir = temp("broken");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        let listener =
            UnixListener::bind(dir.join(Socket::PluginGate.name())).expect("the socket binds");
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
            }
        });
        dir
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
    fn the_default_is_the_built_in_site_and_asks_no_socket_directory() {
        let asked = Mutex::new(Vec::new());
        let found = |name: &str| -> Option<String> {
            asked.lock().unwrap().push(name.to_string());
            None
        };
        let made = Cell::new(0);
        let w = world();
        let ports = gate_ports(&found, || {
            made.set(made.get() + 1);
            Ports::new(Arc::new(FakeSite::new(&w)))
        })
        .expect("the built-in branch answers");
        assert_eq!(made.get(), 1);
        // The only question asked was the setting: no socket directory was
        // named, so the built-in branch never looks for the operator.
        assert_eq!(*asked.lock().unwrap(), vec!["TEHAS_ADAPTER".to_string()]);
        assert_eq!(ports.public(), Ok(true));
    }

    #[test]
    fn the_gate_reads_the_served_operator_over_its_own_socket() {
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&[("TEHAS_ADAPTER", "1"), (name, dir.to_str().unwrap())]);
        let ports = gate_ports(&found, || unreachable!("the adapter branch builds no site"))
            .expect("the operator answers");
        assert_eq!(ports.public(), Ok(true));
        assert!(matches!(ports.permission("alice"), Ok(Permission::Of(..))));
        // Reads crossed the socket, and the gate wrote nothing.
        assert!(w.sent() > 0);
        assert!(w.wrote().is_empty());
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
            };
            assert_eq!(opened, serves(Socket::PluginGate, port), "{word}");
        }
    }

    #[test]
    fn a_down_or_broken_adapter_is_a_stop_before_any_read_or_write() {
        let w = world();
        // A live host sits in another directory: none of the paths below
        // reaches it, so nothing is sent and nothing is written anywhere.
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let no_site = || unreachable!("the adapter branch builds no site, gh included");

        // The setting is on and the operator gave no directory.
        let found = lookup(&[("TEHAS_ADAPTER", "1")]);
        assert!(gate_ports(&found, no_site).is_err());

        // A directory given that holds no sockets.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&[("TEHAS_ADAPTER", "1"), (SOCK_DIR, empty.to_str().unwrap())]);
        assert!(gate_ports(&found, no_site).is_err());

        // A host bound that takes the bytes and answers nothing.
        let broken = broken_host();
        let found = lookup(&[("TEHAS_ADAPTER", "1"), (SOCK_DIR, broken.to_str().unwrap())]);
        let Err(why) = gate_ports(&found, no_site) else {
            panic!("a silent host answered");
        };
        // The realm preflight refused it, before any handle of the gate.
        assert!(why.contains("adapter"), "{why}");

        assert_eq!(w.sent(), 0);
        assert!(w.wrote().is_empty());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        drop(served);
    }
}
