//! tehas-plugin-gate: the plugins' gate (../plugin/src/gate.rs,
//! docs/specs/2026-11-21-plugins-web.md).
//!
//!   tehas-plugin-gate
//!
//! The settings are read as tehas_load leaves them in the environment:
//! TEHAS_HOME, TEHAS_DOMAIN, TEHAS_EDGE_ONE_LEVEL, TEHAS_REPO, TEHAS_PLUGINS,
//! TEHAS_PLUGINS_MAX, TEHAS_PLUGINS_OFF, each TEHAS_PLUGIN_GRANTS_<NAME>,
//! TEHAS_PLUGIN_ACCESS and TEHAS_PLUGIN_GATE_ADDR. It is off unless the
//! feature `plugins` is on: off, it says so and ends 0, and no port is
//! opened. The access questions go to the operator's adapter over the
//! gate's own socket (console/adapter-api, 10.6): through the
//! ports' `Site` (tehas_plugin::gate::ports), the identity handle of the
//! factory's own account answers the access questions, and runs no gh.
//! The gate keeps no token. The host's own
//! units give the gate its socket directory (the adapter is on, the
//! home's libexec directory holds `tehas-adapter`, where install.sh puts
//! it, and `bootstrap.sh plugins <user>` writes the drop in): its realm
//! preflight is asked before the gate listens, and a host that is down,
//! silent or unreadable stops the command there, as does a home whose
//! units give it no socket directory: the gate makes no site of its own,
//! and the stop carries the adapter's own words. The sign-in's code
//! exchange is cut (10.1): the gate opens no App's client and trades no
//! code of its own, and the answer to `signed_in` over the socket is the
//! refusal it has always been.
//!
//! A press is not asked of a runner yet: it answers 503 until the runner
//! implements [`Refresh`].
//!
//! Exit: 0 the feature is off; 78 a setting is missing or malformed, or
//! the operator's adapter host is not there for the
//! gate: its socket directory is not given, empty, not readable as text,
//! or holds no reachable host; 1 it cannot listen.

use std::collections::HashMap;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use tehas_core::settings::rules;
use tehas_plugin::gate::catalog::Installed;
use tehas_plugin::gate::github::Level;
use tehas_plugin::gate::ports::Ports;
use tehas_plugin::gate::{self, Gate, Press, Refresh, Settings};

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

/// The gate's ports from the operator's adapter, over the socket directory
/// the operator gives in the environment (10.6). The realm preflight is
/// asked on the bare connection, before any handle opens: `Err` names a
/// host that is down, silent or unreadable, which the caller stops on
/// before it listens, so no byte reaches any host and no gh runs. The site
/// is pinned by the id on record under `home` (#3437).
fn adapter_ports(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: &std::path::Path,
) -> Result<Ports, String> {
    tehas_adapter_api::operator::connect_with(
        lookup,
        tehas_adapter_api::sockets::Socket::PluginGate,
        tehas_ops::operator::project_pin(home),
        // The bot id on record: the host reads the factory's own account
        // by it.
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
    // The ports come from the operator's adapter, whose realm preflight
    // has failed or passed before the gate listens: every question
    // crosses the gate's own socket, the gate makes no site of its own
    // and asks no gh, and where the adapter is not there for the gate
    // its own refusal is the stop.
    let ports = match adapter_ports(&tehas_core::features::env_lookup, &home) {
        Ok(ports) => ports,
        Err(why) => stop(&format!("the adapter cannot be used: {why}")),
    };
    let catalog = Installed::new(home, pins, grants);
    let gate = Arc::new(Gate::new(
        settings,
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
    use super::{adapter_ports, fallback};
    use std::io::Read as _;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::{opened_port, serves, Port, Socket, WORLD_PORTS};
    use tehas_core::access::{GitHub as _, Permission};
    use tehas_plugin::gate::Signins;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{AccountKind, Actor, Caller, Outcome, Refusal, Scope, SignInCode, Standing};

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
    fn the_gate_reads_the_served_operator_over_its_own_socket() {
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&adapter_pairs(&[(name, dir.to_str().unwrap())]));
        let home = installed();
        let ports = adapter_ports(&found, &home).expect("the operator answers");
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
        for word in WORLD_PORTS {
            let port = Port::parse(word).expect(word);
            let opened = opened_port(&site, &by, caller, served.dir(), Socket::PluginGate, port);
            assert_eq!(opened, serves(Socket::PluginGate, port), "{word}");
        }
    }

    #[test]
    fn a_down_or_broken_adapter_is_a_stop_before_any_read_or_write() {
        // Only the realm preflight may cross before the stop.

        // Installed, and the operator named the directory empty.
        let home = installed();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, "")]));
        assert!(adapter_ports(&found, &home).is_err());

        // Installed and set to bytes that are no text: a stop with the
        // named reason, whatever the read of the variable.
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::ffi::OsStr::from_bytes(b"/run/\xff")
            .to_string_lossy()
            .into_owned();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, odd.as_str())]));
        let Err(why) = adapter_ports(&found, &home) else {
            panic!("an installed adapter set to bytes that are no text answered");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is not readable as text")),
            "{why}"
        );

        // A directory given that holds no sockets.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, empty.to_str().unwrap())]));
        assert!(adapter_ports(&found, &home).is_err());

        // A host bound that takes the bytes and answers nothing. It
        // records what reached it: only the realm preflight may arrive,
        // and no question after it.
        let (broken, got) = broken_host();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, broken.to_str().unwrap())]));
        let Err(why) = adapter_ports(&found, &home) else {
            panic!("a silent host answered");
        };
        // The realm preflight refused it, before any handle of the gate.
        assert!(why.contains("adapter"), "{why}");
        let asked = String::from_utf8_lossy(&got.lock().unwrap()).to_string();
        assert!(asked.contains("realms"), "the preflight asked it: {asked}");
        // The gate opens no identity handle before it listens: none of
        // its calls may have gone out.
        assert!(
            !asked.contains("identity"),
            "no handle was opened over a host that answers nothing: {asked}"
        );

        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn an_adapter_not_there_for_the_gate_stops_it_with_its_own_words() {
        let home = installed();
        let w = world();
        // The gh stub is no path of its own: the gate asks its adapter
        // and stops on its refusal.
        let stub = (tehas_core::features::GH_STUB_VAR, "1");
        let found = lookup(&[NAMED, stub, (SOCK_DIR, "")]);
        let Err(why) = adapter_ports(&found, &home) else {
            panic!("the gh stub ran on a site of its own");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
        // The host's own units give the gate no socket directory: the
        // adapter's own refusal is the stop, whatever the home holds.
        for pairs in [&[][..], &[NAMED][..]] {
            for at in [&home, &temp("bare")] {
                let Err(why) = adapter_ports(&lookup(pairs), at) else {
                    panic!("no socket directory, and no stop");
                };
                assert!(
                    why.contains(&format!(
                        "the operator gave no adapter socket directory ({SOCK_DIR})"
                    )),
                    "{why}"
                );
            }
        }
        // Installed, named and reachable: the adapter's ports.
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&[NAMED, (name, dir.to_str().unwrap())]);
        let ports = adapter_ports(&found, &home).expect("installed, named and reachable");
        assert_eq!(ports.public(), Ok(true));
        drop(served);
        // Installed and named empty: a stop with its own reason.
        let found = lookup(&[NAMED, (SOCK_DIR, "")]);
        let Err(why) = adapter_ports(&found, &home) else {
            panic!("an installed adapter named empty answered");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
        // Installed and not ready: a directory where nothing listens. The
        // gate stops with the reason.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&[NAMED, (SOCK_DIR, empty.to_str().unwrap())]);
        let Err(why) = adapter_ports(&found, &home) else {
            panic!("an installed adapter that serves nothing answered");
        };
        assert!(why.contains(Socket::PluginGate.name()), "{why}");
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_socket_refuses_the_exchange() {
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&adapter_pairs(&[(name, dir.to_str().unwrap())]));

        // The adapter's own handle refuses the code exchange: the
        // session's secret is core's (10.1, 10.2), never the host's. The
        // gate trades no code of its own, so this refusal is the answer.
        let mut remote = adapter_ports(&found, &temp("pin"))
            .expect("the operator answers")
            .handle()
            .expect("the adapter opens an identity handle");
        let Err(why) = remote.signed_in(&SignInCode::new("c0de")) else {
            panic!("the socket answered a code exchange");
        };
        assert!(matches!(why, Outcome::Refused(Refusal::Unsupported)));
        assert_eq!(w.sent(), 0, "the refusal crosses no wire");
    }
}
