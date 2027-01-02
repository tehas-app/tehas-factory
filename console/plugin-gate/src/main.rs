//! tehas-plugin-gate: the plugins' gate (../plugin/src/gate.rs,
//! docs/specs/2026-11-21-plugins-web.md).
//!
//!   tehas-plugin-gate
//!
//! The settings are read as tehas_load leaves them in the environment:
//! TEHAS_HOME, TEHAS_DOMAIN, TEHAS_EDGE_ONE_LEVEL, TEHAS_REPO, TEHAS_PLUGINS,
//! TEHAS_PLUGINS_MAX, TEHAS_PLUGINS_OFF, each TEHAS_PLUGIN_GRANTS_<NAME>,
//! TEHAS_PLUGIN_ACCESS and TEHAS_PLUGIN_GATE_ADDR. The GitHub App's client
//! id, and on the direct path its secret too, are read from
//! ~/.config/tehas/adapter-app.client-id and adapter-app.client-secret,
//! which no one but the host's user may read. It is off unless the feature
//! `plugins` is on: off, it says so and ends 0, and no port is opened.
//! The access questions and the sign-in go to the operator's adapter over
//! the gate's own socket (console/adapter-api, 10.6): through the ports'
//! `Site` (tehas_plugin::gate::ports), the identity handle of the
//! factory's own account answers the access questions, and runs no gh.
//! The gate keeps no token. The host's own
//! units give the gate its socket directory (the adapter is on, the
//! home's libexec directory holds `tehas-adapter`, where install.sh puts
//! it, and `bootstrap.sh plugins <user>` writes the drop in): its realm
//! preflight is asked before the gate listens, and a host that is down,
//! silent or unreadable stops the command there, as does a home whose
//! units give it no socket directory: the gate makes no site of its own,
//! and the stop carries the adapter's own words. The sign-in's code
//! exchange rides the credential port (10.1, 3.12): the gate asks the
//! port's one `signed_in` on its own socket, answers the host's `client`
//! question from the App's client it holds, and drops the token the call
//! hands back at the seam; it opens no connection of its own to any
//! provider. The link of the entry's sign-in page is rendered by core
//! from the reach the release's entry ships (3.13): the release's entry
//! ships its reach, so the exchange is wired; an entry that names none
//! keeps the sign-in steps at the answer of the exchange cut.
//!
//! A press is not asked of a runner yet: it answers 503 until the runner
//! implements [`Refresh`].
//!
//! Exit: 0 the feature is off; 78 a setting or the App's client is missing
//! or malformed, or the operator's adapter host is not there for the
//! gate: its socket directory is not given, empty, not readable as text,
//! or holds no reachable host; 1 it cannot listen.

use std::collections::HashMap;
use std::net::TcpListener;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::Arc;
use tehas_adapter_api::credential::AdapterCredentials;
use tehas_core::kept::{self, Folder, Kept};
use tehas_core::plugin::{Grants, Pin, Pinned};
use tehas_core::settings::rules;
use tehas_plugin::gate::catalog::Installed;
use tehas_plugin::gate::github::Level;
use tehas_plugin::gate::ports::Ports;
use tehas_plugin::gate::{self, Exchange, Gate, Press, Refresh, Settings};
use tehas_ports::{
    Account, Client, CredentialHolder, Credentials, Got, Outcome, Reach, Refusal, Secret,
    SignInCode, Token, WebLink,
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

/// The line said at the start when the load fell back to the loopback because
/// `host`, TEHAS_HOST_ADDR, is no address the gate may listen on
/// (rules::gate_default): the edge router cannot reach the gate there.
fn fallback(host: &str, addr: &str) -> Option<String> {
    let loopback = format!("127.0.0.1:{}", rules::GATE_PORT);
    (addr == loopback && host != "127.0.0.1" && rules::gate_default(host) == loopback).then(|| {
        format!(
            "the gate cannot listen on {}; listening on {loopback}, so the edge cannot reach the plugins' views (503)",
            tehas_core::settings::named("TEHAS_HOST_ADDR", host)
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
        // The gate's lender, the one composition of ops (10.4, 10.3): on
        // the upstream path the stamping lender, which stamps the gate's
        // read scope word and the upstream's addresses, lends no token
        // and asks no mint; on the direct path the token command asked
        // with --read, its answer kept in the access folder, wrapped to
        // name the entry's hosts; none where the settings name no app,
        // so nothing needs one. Both halves read this `lookup`, the law
        // in ops holds this one function, and the law below reads the ask
        // from the command's record.
        gate_lender(lookup),
    )
    .map(|site| Ports::new(Arc::new(site)))
    .map_err(|down| down.why)
}

/// The gate's lender (10.4, 10.3): the one composition of ops, its direct
/// half wrapped to name the entry's hosts.
fn gate_lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::PluginGate, lookup)
        .or_else(|| {
            tehas_adapter_api::direct::lender(
                tehas_core::features::release_entry_hosts(),
                tehas_ops::github::lender(lookup),
                &|why| eprintln!("tehas-plugin-gate: {why}, so the gate dials no host"),
            )
        })
}

/// A file of the App's client: one line, a file of the host's user alone
/// under a folder of the host's user alone (console/adapter/src/config.rs).
/// What cannot be read and what is of no client shape are said apart, and
/// no message names any content.
fn client_value(home: &std::path::Path, file: Kept) -> Result<String, String> {
    let dir = Folder::of_home(home);
    let at = dir.file(file);
    // A host that comes from 2.1 has the file under the carried old name
    // alone: the family's carry opens it, its notice said once. Where
    // neither name stands the new path is opened, so the message of a
    // missing file names the new name; the new name wins where both
    // stand. What is opened is what every check below is made over.
    let at = tehas_core::carry::readable(&at).unwrap_or(at);
    let (shown, folder) = (at.display(), dir.bare_path().display());
    let tight = |m: &std::fs::Metadata| m.permissions().mode() & 0o077 == 0;
    let cannot = || format!("{shown} cannot be read");
    let not_there = || {
        format!(
            "{shown} is not there: the sign-in needs the client id and secret of the adapter's app"
        )
    };
    let not_file = || {
        format!("{shown} is no regular file of the host's user alone: make it your own, mode 600")
    };
    let not_shape = || format!("{shown} is not one line of the client of the adapter's app");
    // The family's own read, the one the adapter's credential read uses:
    // what is looked at is what is opened, the same file answered by its
    // descriptor (dev and ino compared), never a file behind a link, and
    // held to the family's bound so no flood rides the read.
    let (bytes, meta) = match tehas_core::file::read_regular(&at, tehas_core::file::READ_BOUND) {
        Ok(got) => got,
        Err(tehas_core::file::ReadError::Io(why)) if why.kind() == std::io::ErrorKind::NotFound => {
            return Err(not_there())
        }
        Err(tehas_core::file::ReadError::Io(_)) => return Err(cannot()),
        Err(tehas_core::file::ReadError::NotRegular)
        | Err(tehas_core::file::ReadError::Replaced) => return Err(not_file()),
        Err(tehas_core::file::ReadError::TooLarge) => return Err(not_shape()),
    };
    let own = rustix::process::geteuid().as_raw();
    if meta.uid() != own || !tight(&meta) {
        return Err(not_file());
    }
    // The folder too is of the host's user alone, as the adapter's own
    // folder rule asks: its own, mode 700, and this uid.
    if !std::fs::symlink_metadata(dir.bare_path())
        .is_ok_and(|f| f.is_dir() && f.uid() == own && tight(&f))
    {
        return Err(format!(
            "{folder} is no folder of the host's user alone: make it mode 700"
        ));
    }
    let text = String::from_utf8(bytes).map_err(|_| not_shape())?;
    let value = text.trim_end_matches('\n');
    if !tehas_core::plugin::is_client_value(value) {
        return Err(not_shape());
    }
    Ok(value.to_string())
}

/// The lender of a caller that lends nothing: a credential call is answered
/// by the host from its own desk and waits on no mint of this end.
struct NoLend;

impl tehas_adapter_api::site::Lender for NoLend {
    fn lend(&self) -> Option<Token> {
        None
    }
}

/// The App's client as the gate keeps it: the id always, for the entry's
/// sign-in link, and the secret only where the host does not hold it
/// itself. Under an upstream the host trades the code, so the gate opens
/// no secret there. It answers the host's one `client` question inside
/// the gate's own exchange call and signs nothing: a question it cannot
/// answer is refused, and a refused question sends nothing (3.12).
struct Files {
    id: String,
    secret: Option<Secret>,
}

impl CredentialHolder for Files {
    fn assertion(&self) -> Option<Token> {
        None
    }
    fn client(&self) -> Option<Client> {
        Some(Client::new(self.id.clone(), self.secret.as_ref()?.clone()))
    }
}

/// The gate's sign-in exchange on the credential port: one call,
/// `signed_in`, on the gate's own socket, its holder questions answered
/// from this program's own `Files`. The link is the entry's own page,
/// rendered by core from the reach the entry ships (3.13). Every call
/// rides a connection of its own, and the token the call hands back is
/// dropped here, at the seam: the gate keeps no token (10.1).
struct Trading {
    dir: PathBuf,
    keys: Arc<dyn tehas_adapter_api::site::Lender>,
    holder: Arc<Files>,
    reach: Reach,
    client_id: String,
}

impl Exchange for Trading {
    fn link(&self, state: &str, back: &str) -> Got<WebLink> {
        tehas_ports::reach::pages::sign_in(&self.reach, &self.client_id, back, state)
            .ok()
            .and_then(|link| WebLink::new(link).ok())
            .ok_or(Outcome::Refused(Refusal::Invalid))
    }

    fn person(&self, code: &SignInCode, back: &WebLink) -> Got<Account> {
        let mut creds = AdapterCredentials::new(
            &self.dir,
            tehas_adapter_api::sockets::Socket::PluginGate,
            self.keys.clone(),
            Some(self.holder.clone()),
        );
        creds.signed_in(code, back).map(|signed| signed.account)
    }
}

/// The reach the release's default entry of the adapter holds, read from
/// this program's own copies of the release's `api/plugins-default` and
/// `api/adapter/component.pin`. `Ok(None)`: the entry names no reach or
/// no label, so the exchange wires nothing and the sign-in steps keep
/// the answer of the cut: the law of the unwired gate, for an entry
/// without a reach. `Err`: a release that does not read at all, which
/// the caller stops on.
fn entry_reach() -> Result<Option<Reach>, String> {
    let pin =
        tehas_core::features::AdapterPin::parse(include_str!("../../../api/adapter/component.pin"))
            .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read =
        tehas_core::plugin::vetted::parse_defaults(include_bytes!("../../../api/plugins-default"))
            .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    match tehas_core::plugin::vetted::default_adapter(&read, &pin) {
        Ok(entry) => Ok(entry.entry.reach.clone()),
        // An entry that singles out no adapter, or holds a reach the
        // rule refuses, is a release that does not read. One that names
        // no label or no reach is an entry of no page, a shape this
        // release no longer ships (tehas-app/tehas-factory#5230).
        Err(why) if why.contains("names no label") || why.contains("names no reach") => Ok(None),
        Err(why) => Err(why),
    }
}

/// The gate's exchange, opened only after the adapter's preflight has
/// answered: a host that is down stops before any file of the App's
/// client is read. Under an upstream the host holds the secret and the
/// gate opens only the id file; on the direct path it reads both, and the
/// secret goes only into the holder that answers the host's `client`
/// question inside the gate's own call (3.12). The lender is the one
/// composition of ops (10.4); the credential calls themselves lend
/// nothing.
fn make_exchange(
    lookup: &dyn Fn(&str) -> Option<String>,
    user_home: &std::path::Path,
    reach: Reach,
) -> Result<Trading, String> {
    let upstream =
        tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::PluginGate, lookup)
            .is_some();
    let id = client_value(user_home, kept::CLIENT_ID)?;
    let secret = if upstream {
        None
    } else {
        Some(Secret::new(client_value(user_home, kept::CLIENT_SECRET)?))
    };
    let dir = tehas_adapter_api::operator::sock_dir(lookup).map_err(|down| down.why)?;
    let keys = gate_lender(lookup).unwrap_or_else(|| Arc::new(NoLend));
    Ok(Trading {
        dir,
        keys,
        holder: Arc::new(Files {
            id: id.clone(),
            secret,
        }),
        reach,
        client_id: id,
    })
}

/// The gate's ports of the operator's adapter, with the sign-in exchange
/// that goes with them: every question crosses the gate's own socket, and
/// where the adapter is not there for the gate its own refusal is the
/// stop: the gate makes no site of its own and asks no gh. `exchange` is
/// opened here, after the preflight, and only where the release's entry
/// ships a reach: a host that is down stops before any file of the App's
/// client is read.
fn gate_wiring(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: &std::path::Path,
    exchange: impl FnOnce() -> Option<Box<dyn Exchange>>,
) -> Result<(Ports, Option<Box<dyn Exchange>>), String> {
    let ports = adapter_ports(lookup, home)?;
    Ok((ports, exchange()))
}

/// The pins the gate serves, with the grants of each that has a line. A
/// version nobody has granted yet names no commit to serve. Err: a grants
/// line that does not read, of whatever plugin.
fn served(
    pinned: Vec<Pinned>,
    env: &dyn Fn(&str) -> String,
) -> Result<(Vec<Pin>, HashMap<String, Grants>), String> {
    let mut grants = HashMap::new();
    for name in pinned.iter().map(|p| &p.entry.name) {
        let setting = tehas_core::plugin::grants_setting(name);
        let line = env(&setting);
        if line.is_empty() {
            continue;
        }
        let g = tehas_core::plugin::grants(&line)
            .map_err(|why| tehas_core::settings::invalid(&setting, &why))?;
        grants.insert(name.clone(), g);
    }
    Ok((pinned.into_iter().filter_map(|p| p.pin).collect(), grants))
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
    let pinned = tehas_core::plugin::pinned_of(&env, max)
        .unwrap_or_else(|why| stop(&tehas_core::settings::invalid("TEHAS_PLUGINS", &why)));
    // A plugin the instance turned off is kept and not served: the gate
    // takes no name of TEHAS_PLUGINS_OFF, and its catalog holds the
    // rest by enablement.json.
    let off = tehas_core::plugin::off_list(&env("TEHAS_PLUGINS_OFF"))
        .unwrap_or_else(|why| stop(&tehas_core::settings::invalid("TEHAS_PLUGINS_OFF", &why)));
    let pinned: Vec<_> = pinned
        .into_iter()
        .filter(|p| !off.iter().any(|n| n == &p.entry.name))
        .collect();
    let (pins, grants) = served(pinned, &env).unwrap_or_else(|why| stop(&why));
    let one_level = env("TEHAS_EDGE_ONE_LEVEL") == "1";
    let settings = Settings {
        domain: domain.clone(),
        one_level,
        plugins: pins.iter().map(|p| p.name.clone()).collect(),
        access,
        home: home.clone(),
    };
    // The ports come from the operator's adapter, whose realm preflight
    // has failed or passed before the gate listens or the App's client is
    // opened: every question crosses the gate's own socket, the gate makes
    // no site of its own and asks no gh, and where the adapter is not
    // there for the gate its own refusal is the stop. The sign-in's code
    // exchange rides the credential port with them, on the gate's own
    // socket; the secret goes only to the holder that answers the host's
    // one `client` question inside the gate's own call.
    let user_home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let (ports, exchange) =
        match gate_wiring(
            &tehas_core::features::env_lookup,
            &home,
            || match entry_reach() {
                Ok(Some(reach)) => Some(
                    match make_exchange(&tehas_core::features::env_lookup, &user_home, reach) {
                        Ok(trading) => Box::new(trading) as Box<dyn Exchange>,
                        Err(why) => stop(&why),
                    },
                ),
                Ok(None) => None,
                Err(why) => stop(&format!("the release's entry does not read: {why}")),
            },
        ) {
            Ok(wiring) => wiring,
            Err(why) => stop(&format!("the adapter cannot be used: {why}")),
        };
    if let Some(exchange) = &exchange {
        // The first link is made here, so a broken wiring stops the gate
        // before it listens: the entry's page, the gate's own callback.
        let back = match WebLink::new(gate::signin_callback(&domain, one_level)) {
            Ok(link) => link,
            Err(_) => stop("the sign-in's callback address is not a web link"),
        };
        if let Err(why) = exchange.link("preflight", back.as_str()) {
            stop(&format!("the sign-in is not available: {}", why.line()));
        }
    }
    let catalog = Installed::new(home, pins, grants);
    let gate = match exchange {
        Some(exchange) => Arc::new(Gate::wired(
            settings,
            Box::new(ports),
            Box::new(catalog),
            Box::new(Unwired),
            exchange,
        )),
        None => Arc::new(Gate::new(
            settings,
            Box::new(ports),
            Box::new(catalog),
            Box::new(Unwired),
        )),
    };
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
    use super::{
        adapter_ports, client_value, entry_reach, fallback, gate_lender, gate_wiring,
        make_exchange, Files, NoLend, Trading,
    };
    use std::collections::BTreeMap;
    use std::io::Read as _;
    use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tehas_adapter_api::credential::{
        end_signed_in, AdapterCredentials, Args, CredentialHost, Method,
    };
    use tehas_adapter_api::frame::Item;
    use tehas_adapter_api::lend::{Desk, RENEW};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::{answer_credentials, Served};
    use tehas_adapter_api::sockets::{bind, opened_port, serves, Port, Socket, WORLD_PORTS};
    use tehas_adapter_api::words::Keys;
    use tehas_core::access::{AccessSource as _, Permission};
    use tehas_core::kept::{self, Kept};
    use tehas_core::plugin::{CLIENT_ID_FILE, CLIENT_SECRET_FILE};
    use tehas_plugin::gate::Exchange;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        AccountKind, Actor, Caller, Class, CredentialHolder, Credentials, Exact, Login, Outcome,
        Page, Pages, Passing, Reach, Refusal, Root, Scope, Secret, Sent, SignInCode, Standing,
        WebLink,
    };

    /// The test variable naming the adapter, so that it is on.
    const NAMED: (&str, &str) = (tehas_core::features::TEST_VAR, "adapter");

    #[test]
    fn the_gate_serves_a_version_at_its_granted_commit_and_not_without_one() {
        let c = "a".repeat(40);
        let of = |line: &str| {
            let line = line.to_string();
            let env = move |k: &str| match k {
                "TEHAS_PLUGINS" => "stats=https://h.example/s@v2.0.0".to_string(),
                "TEHAS_PLUGIN_GRANTS_STATS" => line.clone(),
                _ => String::new(),
            };
            let pinned = tehas_core::plugin::pinned_of(&env, 4).expect("the setting reads");
            super::served(pinned, &env)
        };
        let (pins, grants) = of(&format!("{c} view")).expect("a good line");
        assert_eq!((pins[0].commit.as_str(), grants.len()), (c.as_str(), 1));
        let (pins, grants) = of("").expect("no line");
        assert!(pins.is_empty() && grants.is_empty());
        // The line that does not read says no secret that stands in it.
        let why = of(&format!("{c} hunter2hunter")).unwrap_err();
        assert!(
            why.starts_with("TEHAS_PLUGIN_GRANTS_STATS is not valid: grant 1"),
            "{why}"
        );
        let looks = ["ghp", "_kV7qm2Zr9tLw4xB8nC3dF6gH1jK5pQ0sT7uY"].concat();
        assert!(!of(&looks).unwrap_err().contains(&looks));
        assert!(
            of("v2.0.0 view").is_err(),
            "a line that does not read stops"
        );
    }

    /// G1: the connect site's lender is the one composition of ops: on
    /// the upstream path it stamps the gate's read scope and lends no
    /// token, and a wrong socket at the site reads a different scope
    /// here.
    #[test]
    fn the_connect_site_lender_stamps_the_gate_scope() {
        let lookup = |name: &str| {
            (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "https://adapter.example.org".to_string())
        };
        let keys = gate_lender(&lookup).expect("an upstream named makes the lender");
        assert!(keys.lend().is_none(), "the upstream path lends no token");
        assert_eq!(
            keys.scope(),
            Some(Scope::Read),
            "the reader's scope, not the writer's"
        );
    }

    /// The plugin gate is the named caller of the token command's read
    /// row: the lender the gate composes for its reads asks the
    /// command with --read, and the command's own record is the
    /// witness. Nothing of the ask is minted in this process: a road
    /// that minted here would answer with no record at all.
    #[test]
    fn the_gate_calls_the_read_row_of_the_token_command() {
        let home = temp("gate-read-caller");
        let asked = home.join("asked");
        let access =
            tehas_core::home::Home::new(home.clone()).token_dir(tehas_core::home::TokenDir::Access);
        std::fs::create_dir_all(home.join("bin")).unwrap();
        tehas_core::testing::write_exe(
            home.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\necho \"$*\" >>{}\nmkdir -p {}\nprintf '%s\\n' $(( $(date +%s) + 3600 )) >{}/token.expires\necho ghs_law_read_token\n",
                asked.display(),
                access.display(),
                access.display()
            ),
        )
        .expect("the command of the law's home stands");
        let home_at = home.to_str().expect("a home of the law");
        let keys = gate_lender(&lookup(&[
            ("TEHAS_HOME", home_at),
            ("TEHAS_REPO", "acme/widget"),
            ("TEHAS_ADAPTER_APP_ID", "77"),
            ("TEHAS_ADAPTER_APP_KEY", home_at),
        ]))
        .expect("the settings make the gate's lender");
        assert!(keys.lend().is_some(), "the read row answers the gate's ask");
        assert_eq!(
            std::fs::read_to_string(&asked).unwrap_or_default(),
            "adapter-token --read\n",
            "the gate asked the token command, and its read row alone"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The direct path's lender is the one of the checked entry (10.3):
    /// it stands so the host dials by name, wrapping what ops lends
    /// today, and it stamps no scope of its own.
    #[test]
    fn the_direct_lender_names_the_entrys_hosts() {
        let keys = gate_lender(&lookup(&[])).expect("the direct path lends the entry's hosts");
        assert!(
            keys.lend().is_none(),
            "with no app named the gate lends no token"
        );
        assert_eq!(keys.scope(), None, "and stamps no scope");
    }

    /// The environment of an adapter run: the pairs the case adds, the
    /// adapter named so that it is on, and no gh stub.
    fn adapter_pairs<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        let mut all = vec![NAMED];
        all.extend_from_slice(pairs);
        all
    }

    /// A home where install.sh put the adapter host's program. This
    /// process asks the direct path's names itself, so it takes the tests'
    /// resolver and never asks the machine's.
    fn installed() -> PathBuf {
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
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
            "the gate cannot listen on TEHAS_HOST_ADDR=0.0.0.0; listening on 127.0.0.1:8095, so the edge cannot reach the plugins' views (503)"
        );
        let line = fallback("tehas.example", "127.0.0.1:8095").unwrap();
        assert!(line.contains(" on TEHAS_HOST_ADDR; "), "{line}");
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

    /// The host's answer to the credential port of these tests: the
    /// gate's one `signed_in`, traded by the ports' fake, and the reading
    /// `is-group` the port's probe asks. Nothing else it knows. It records
    /// every call, its code and its back, and counts the holder question
    /// the exchange's row takes: the App's client, once a call. It never
    /// asks the assertion: a row that signs nothing asks nothing to sign
    /// with.
    /// One credential call as the desk read it: the method's word, the
    /// code and the back, each read from the frame.
    type Call = (String, Option<String>, Option<String>);

    struct CredHost {
        world: World,
        seen: Mutex<Vec<Call>>,
        client_asks: AtomicU32,
    }

    impl CredHost {
        fn new(world: &World) -> CredHost {
            CredHost {
                world: world.clone(),
                seen: Mutex::new(Vec::new()),
                client_asks: AtomicU32::new(0),
            }
        }
        fn asked(&self) -> Vec<Call> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl CredentialHost for CredHost {
        fn credential(
            &self,
            socket: Socket,
            method: Method,
            args: &Args,
            for_project: Option<&str>,
            _at: Option<tehas_ports::At>,
            desk: &Desk,
        ) -> Result<Item, Outcome> {
            assert_eq!(socket, Socket::PluginGate, "only the gate opens it");
            assert!(for_project.is_none(), "the exchange names no project");
            self.seen.lock().unwrap().push((
                method.word().to_string(),
                args.code.as_ref().map(|c| c.expose().to_string()),
                args.back.clone(),
            ));
            match method {
                Method::IsGroup => {
                    let mut site = FakeSite::new(&self.world);
                    site.is_group(&Login::new(args.name.as_deref().unwrap_or_default()))
                        .map(Item::Bool)
                }
                Method::SignedIn => {
                    // The row takes the App's client alone, inside this
                    // call, on the caller's own connection.
                    let by = Instant::now() + Duration::from_secs(10);
                    self.client_asks.fetch_add(1, Ordering::SeqCst);
                    let mut keys = desk.clone();
                    let client = keys.client(by).ok_or(Outcome::Forbidden)?;
                    assert_eq!(
                        client.id, "Iv1.client",
                        "the holder answered with the App's client"
                    );
                    let code = args
                        .code
                        .as_ref()
                        .ok_or(Outcome::Refused(Refusal::Invalid))?
                        .expose()
                        .to_string();
                    let back = WebLink::new(
                        args.back
                            .as_deref()
                            .ok_or(Outcome::Refused(Refusal::Invalid))?,
                    )
                    .map_err(|_| Outcome::Refused(Refusal::Invalid))?;
                    let mut site = FakeSite::new(&self.world);
                    site.signed_in(&SignInCode::new(code), &back)
                        .map(|signed| end_signed_in(&signed))
                }
                _ => Err(Outcome::Refused(Refusal::Unsupported)),
            }
        }
    }

    /// The gate's socket answered from the fake site and the credential
    /// desk, a counted number of connections on a scoped thread: the loop
    /// returns only when every connection has closed, which is the host's
    /// own witness that a credential connection closed with its call
    /// (#5179).
    fn answered_by(cred: &CredHost, w: &World, calls: usize, ask: impl FnOnce(&Path)) -> bool {
        let dir = temp("cred-host");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("the socket directory");
        let listener = bind(&dir)
            .expect("the sockets bind")
            .into_bound()
            .into_iter()
            .find(|(socket, _)| *socket == Socket::PluginGate)
            .map(|(_, listener)| listener)
            .expect("the gate's socket");
        let closed = std::thread::scope(|s| {
            let host = s.spawn(|| {
                for _ in 0..calls {
                    let (stream, _) = listener.accept().expect("a connection");
                    let desk = Desk::new(RENEW);
                    let site = FakeSite::new(w);
                    answer_credentials(stream, Socket::PluginGate, &site, &desk, None, Some(cred));
                }
            });
            ask(&dir);
            host.join().is_ok()
        });
        let _ = std::fs::remove_dir_all(&dir);
        closed
    }

    /// The entry's reach of the laws: one row of the depot, holding the
    /// sign-in page as the live one has always been worded.
    fn test_reach() -> Reach {
        let mut query = BTreeMap::new();
        query.insert("allow_signup".to_string(), "false".to_string());
        query.insert("client_id".to_string(), "{client-id}".to_string());
        query.insert("redirect_uri".to_string(), "{back}".to_string());
        query.insert("state".to_string(), "{state}".to_string());
        Reach {
            roots: vec![Root {
                origin: "depot.test".to_string(),
                path: "/widgets/{owner}/{repo}".to_string(),
                barred: vec![],
            }],
            locators: vec![],
            exact: vec![Exact {
                origin: "depot.test".to_string(),
                method: "GET".to_string(),
                path: "/widgets/{owner}/{repo}".to_string(),
                vars: BTreeMap::new(),
                keys: BTreeMap::new(),
                body: None,
                credential: Class::None,
                search: None,
                methods: vec![],
                at: None,
                answer: None,
                app: None,
                grants: None,
                needs: None,
                pages: Some(Pages {
                    sign_in: Some(Page {
                        origin: "depot.test".to_string(),
                        path: "/login/oauth/authorize".to_string(),
                        query,
                    }),
                    new_app: None,
                    new_app_group: None,
                    install: None,
                    app: None,
                    app_group: None,
                    home: None,
                }),
                form: None,
            }],
            chosen: vec![],
            persisted: None,
            search: None,
            authored: None,
            answers: None,
            headers: Default::default(),
        }
    }

    /// The gate's exchange of the laws, on the served directory.
    fn trading(dir: &Path, secret: Option<&str>) -> Trading {
        Trading {
            dir: dir.to_path_buf(),
            keys: Arc::new(NoLend),
            holder: Arc::new(Files {
                id: "Iv1.client".to_string(),
                secret: secret.map(Secret::new),
            }),
            reach: test_reach(),
            client_id: "Iv1.client".to_string(),
        }
    }

    const BACK: &str = "https://plugins.example.org/_auth/callback";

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
    fn the_socket_refuses_the_group_read() {
        // The desk answers the sign-in alone on the gate's socket and
        // turns the other credential calls away whole, in the host's own
        // words, and crosses no wire: the person's sign-in is the one
        // call the table rules answered there (10.1, 10.2), and the
        // group reading stays the desk's on the sockets that serve it.
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let dir = served.dir();
        let mut creds = AdapterCredentials::new(dir, Socket::PluginGate, Arc::new(NoLend), None);
        let Err(why) = creds.is_group(&Login::new("tehas-probe")) else {
            panic!("the socket answered a group read");
        };
        assert!(matches!(why, Outcome::Forbidden), "{why:?}");
        assert_eq!(w.sent(), 0, "the refusal crosses no wire");
    }

    #[test]
    fn a_host_with_no_credential_answer_refuses_the_exchange() {
        // The shape of a host that keeps no answer to the credential
        // port at all: the sign-in is refused whole, in the host's own
        // words, and crosses no wire: the session's secret stays core's
        // (10.1, 10.2), never the host's and never the gate's. Where an
        // answer is kept, the socket refuses the group reading alone;
        // where none is kept, the exchange itself is the refusal.
        let w = world().with_code("c0de", "alice");
        let dir = temp("no-answer");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("the socket directory");
        let listener = bind(&dir)
            .expect("the sockets bind")
            .into_bound()
            .into_iter()
            .find(|(socket, _)| *socket == Socket::PluginGate)
            .map(|(_, listener)| listener)
            .expect("the gate's socket");
        let closed = std::thread::scope(|s| {
            let host = s.spawn(|| {
                let (stream, _) = listener.accept().expect("a connection");
                let desk = Desk::new(RENEW);
                let site = FakeSite::new(&w);
                answer_credentials(stream, Socket::PluginGate, &site, &desk, None, None);
            });
            let mut creds =
                AdapterCredentials::new(&dir, Socket::PluginGate, Arc::new(NoLend), None);
            let back = WebLink::new(BACK).expect("a web link");
            let Err(why) = creds.signed_in(&SignInCode::new("c0de"), &back) else {
                panic!("a host with no answer traded a code");
            };
            assert!(matches!(why, Outcome::Forbidden), "{why:?}");
            host.join().is_ok()
        });
        assert!(closed, "the connection closed with the refusal");
        assert_eq!(w.sent(), 0, "the refusal crosses no wire");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sign_in_completes_over_the_credential_port() {
        // The medium of the counted read: the gate's one call, `signed-in`
        // of the credential port, on the gate's own socket, its holder
        // question the App's client alone, answered once a call inside the
        // call itself, and the connection closed with the call it served.
        let w = world().with_code("c0de", "alice");
        let cred = CredHost::new(&w);
        let back = WebLink::new(BACK).expect("a web link");
        let closed = answered_by(&cred, &w, 2, |dir| {
            let t = trading(dir, Some("s3cret"));
            let person = t
                .person(&SignInCode::new("c0de"), &back)
                .expect("the host trades the code");
            assert_eq!(person.login.as_str(), "alice");
            assert_eq!(person.kind, AccountKind::Person);
            // The code is good once: spent, the call answers as one that
            // may have reached the provider, and lets no one in.
            let again = t.person(&SignInCode::new("c0de"), &back);
            assert!(
                matches!(
                    again,
                    Err(Outcome::Unavailable {
                        why: Passing::Timeout,
                        sent: Sent::Maybe
                    })
                ),
                "{again:?}"
            );
        });
        assert!(closed, "the host closed each connection with its call");
        // One call a trade, its code and the gate's own back whole.
        let asked = cred.asked();
        assert_eq!(
            asked,
            vec![
                (
                    "signed-in".to_string(),
                    Some("c0de".to_string()),
                    Some(BACK.to_string())
                ),
                (
                    "signed-in".to_string(),
                    Some("c0de".to_string()),
                    Some(BACK.to_string())
                )
            ],
            "the exchange asks its one method alone"
        );
        assert_eq!(
            cred.client_asks.load(Ordering::SeqCst),
            2,
            "the client is asked once a call, inside it"
        );
        // Reads crossed the socket, and the gate wrote nothing.
        assert!(w.sent() > 0, "the exchange traded the code");
        assert!(w.wrote().is_empty());
    }

    #[test]
    fn a_code_never_handed_out_is_refused() {
        let w = world();
        let cred = CredHost::new(&w);
        let back = WebLink::new(BACK).expect("a web link");
        let closed = answered_by(&cred, &w, 1, |dir| {
            let t = trading(dir, Some("s3cret"));
            let Err(why) = t.person(&SignInCode::new("nope"), &back) else {
                panic!("a code never handed out traded");
            };
            assert!(matches!(why, Outcome::Forbidden), "{why:?}");
        });
        assert!(closed);
        assert_eq!(cred.asked().len(), 1);
    }

    #[test]
    fn the_holder_holds_the_client_and_signs_nothing() {
        // The gate answers the host's `client` question and refuses every
        // question of signing: it holds no key, and a refused question
        // sends nothing.
        let with = Files {
            id: "Iv1.client".to_string(),
            secret: Some(Secret::new("s3cret")),
        };
        assert!(with.assertion().is_none(), "the gate signs nothing");
        let client = with.client().expect("the holder answers with the client");
        assert_eq!(client.id, "Iv1.client");
        assert_eq!(client.secret.expose(), "s3cret");
        let upstream = Files {
            id: "Iv1.client".to_string(),
            secret: None,
        };
        assert!(upstream.assertion().is_none());
        assert!(
            upstream.client().is_none(),
            "under an upstream the gate holds no secret to give"
        );
    }

    #[test]
    fn the_link_is_the_entrys_own_page() {
        // The link core renders from the reach the entry ships: the App's
        // client id, the caller's own back escaped whole, this flow's
        // state, and sign-up not offered.
        let t = trading(Path::new("/nowhere"), None);
        let link = t
            .link("st1", BACK)
            .expect("the entry holds the sign-in page");
        assert_eq!(
            link.as_str(),
            "https://depot.test/login/oauth/authorize?allow_signup=false\
             &client_id=Iv1.client&redirect_uri=https%3A%2F%2Fplugins.example.org%2F_auth%2Fcallback\
             &state=st1"
        );
        // No state is no link: the flow's state is what the callback
        // returns it by.
        assert!(t.link("", BACK).is_err());
    }

    #[test]
    fn the_app_client_files_are_read_by_their_own_laws() {
        let home = temp("client-home");
        let dir = home.join(".config/tehas");
        let id = dir.join(tehas_core::plugin::CLIENT_ID_FILE);
        let secret = dir.join(tehas_core::plugin::CLIENT_SECRET_FILE);

        // A file that is not there stops the sign-in.
        let Err(why) = client_value(&home, kept::CLIENT_ID) else {
            panic!("no file, and no stop");
        };
        assert!(why.contains("is not there"), "{why}");
        assert!(
            why.contains(tehas_core::plugin::CLIENT_ID_FILE),
            "the file is named: {why}"
        );

        std::fs::create_dir_all(&dir).expect("the directory is made");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("tight");
        // Readable by others: a stop that says what to make of it.
        std::fs::write(&id, "Iv1.client\n").expect("the file is put");
        std::fs::set_permissions(&id, std::fs::Permissions::from_mode(0o644))
            .expect("the mode is loosened");
        let Err(why) = client_value(&home, kept::CLIENT_ID) else {
            panic!("a world-readable client answered");
        };
        assert!(why.contains("mode 600"), "{why}");

        // The right mode, and bytes that are no client value.
        std::fs::set_permissions(&id, std::fs::Permissions::from_mode(0o600))
            .expect("the mode is set");
        std::fs::write(&id, "two\nlines\n").expect("the bytes are no line");
        let Err(why) = client_value(&home, kept::CLIENT_ID) else {
            panic!("bytes of no client value answered");
        };
        assert!(why.contains("is not one line"), "{why}");

        // One line of the App's client, the host's user alone.
        std::fs::write(&id, "Iv1.client\n").expect("the line is put");
        assert_eq!(
            client_value(&home, kept::CLIENT_ID).as_deref(),
            Ok("Iv1.client")
        );
        std::fs::write(&secret, "s3cret\n").expect("the secret is put");
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600))
            .expect("the mode is set");
        assert_eq!(
            client_value(&home, kept::CLIENT_SECRET).as_deref(),
            Ok("s3cret")
        );
        // Loose folder, unreadable file, planted link: each says its own.
        let refused = |file: Kept, want: &str| match client_value(&home, file) {
            Ok(_) => panic!("{} answered as the App's client", file.name()),
            Err(why) => assert!(why.contains(want), "{why}"),
        };
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("loose");
        refused(kept::CLIENT_ID, "mode 700");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o600)).expect("nosearch");
        refused(kept::CLIENT_ID, "cannot be read");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("tight");
        std::fs::remove_file(&secret).expect("the secret is taken away");
        std::os::unix::fs::symlink(&id, &secret).expect("a strict-mode link is planted");
        refused(kept::CLIENT_SECRET, "no regular file");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn an_upstream_keeps_the_secret_unopened() {
        // Under an upstream the host trades the code and holds the secret:
        // the gate reads only the id file, and a missing secret is no stop
        // there. On the direct path the gate reads both.
        let home = temp("upstream-home");
        let dir = home.join(".config/tehas");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("tight");
        std::fs::write(dir.join(tehas_core::plugin::CLIENT_ID_FILE), "Iv1.client\n")
            .expect("the id is put");
        std::fs::set_permissions(
            dir.join(tehas_core::plugin::CLIENT_ID_FILE),
            std::fs::Permissions::from_mode(0o600),
        )
        .expect("the mode is set");
        let sock = temp("upstream-sock");
        std::fs::create_dir_all(&sock).expect("the directory is made");

        let upstream = lookup(&[
            ("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org"),
            (SOCK_DIR, sock.to_str().unwrap()),
        ]);
        let t = make_exchange(&upstream, &home, test_reach()).expect("the id alone is enough");
        assert!(
            t.holder.secret.is_none(),
            "the secret file is not opened under an upstream"
        );
        assert_eq!(t.client_id, "Iv1.client");
        assert_eq!(t.dir, sock);

        // The direct path needs the secret too: missing, its own words
        // name the file.
        let direct = lookup(&[(SOCK_DIR, sock.to_str().unwrap())]);
        let Err(why) = make_exchange(&direct, &home, test_reach()) else {
            panic!("the direct path traded a code with no secret");
        };
        assert!(
            why.contains(tehas_core::plugin::CLIENT_SECRET_FILE),
            "{why}"
        );
        std::fs::write(dir.join(tehas_core::plugin::CLIENT_SECRET_FILE), "s3cret\n")
            .expect("the secret is put");
        std::fs::set_permissions(
            dir.join(tehas_core::plugin::CLIENT_SECRET_FILE),
            std::fs::Permissions::from_mode(0o600),
        )
        .expect("the mode is set");
        let t = make_exchange(&direct, &home, test_reach()).expect("both files read");
        assert_eq!(t.holder.secret.as_ref().map(|s| s.expose()), Some("s3cret"));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&sock);
    }

    #[test]
    fn the_wiring_opens_the_exchange_only_after_the_preflight() {
        // A host that is down stops the gate before any file of the App's
        // client is read: the exchange is opened after the preflight.
        let home = installed();
        let (broken, got) = broken_host();
        let found = lookup(&adapter_pairs(&[(SOCK_DIR, broken.to_str().unwrap())]));
        let Err(why) = gate_wiring(&found, &home, || {
            unreachable!("no App's client is opened before the stop")
        }) else {
            panic!("a silent host answered");
        };
        assert!(why.contains("adapter"), "{why}");
        let asked = String::from_utf8_lossy(&got.lock().unwrap()).to_string();
        assert!(asked.contains("realms"), "the preflight asked it: {asked}");

        // Reachable, and an entry of no reach (the closure holds none):
        // the ports stand and no exchange is wired: the law of the
        // unwired gate, for an entry without a reach.
        let w = world();
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&adapter_pairs(&[(name, dir.to_str().unwrap())]));
        let (ports, exchange) = gate_wiring(&found, &home, || None).expect("the operator answers");
        assert!(exchange.is_none(), "an entry of no reach wires no exchange");
        assert_eq!(ports.public(), Ok(true));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&broken);
    }

    /// The old name the carry table keeps for a file of the App's client.
    fn old_client(name: &str) -> String {
        tehas_core::carry::carried_new(name)
            .expect("the family carries this file's name")
            .old
            .to_string()
    }

    /// The folder of a law: it removes the folder when the value drops, as
    /// `TestDir` of tehas-core does, so a law that stops early takes it too.
    struct Folder(PathBuf);

    impl std::ops::Deref for Folder {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for Folder {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A home with the config folder of the host's user alone, and a
    /// socket directory beside it, each held by a value that removes it.
    fn client_homes(tag: &str) -> (Folder, Folder) {
        let home = Folder(temp(tag));
        let dir = home.join(".config/tehas");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("tight");
        let sock = Folder(temp(&format!("{tag}-sock")));
        std::fs::create_dir_all(&sock).expect("the directory is made");
        (home, sock)
    }

    /// One file of the App's client, the host's user alone at mode 600.
    fn put_client(dir: &Path, name: &str, value: &str) {
        let at = dir.join(name);
        std::fs::write(&at, format!("{value}\n")).expect("the file is put");
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o600)).expect("tight");
    }

    #[test]
    fn the_two_old_client_files_alone_make_the_exchange() {
        // A host that comes from 2.1 has the App's client under the old
        // names alone and nothing renames them: the page promises every
        // old name is still read, so the exchange opens.
        let (home, sock) = client_homes("old-client-home");
        let dir = home.join(".config/tehas");
        put_client(&dir, &old_client(CLIENT_ID_FILE), "Iv1.client");
        put_client(&dir, &old_client(CLIENT_SECRET_FILE), "s3cret");
        let direct = lookup(&[(SOCK_DIR, sock.to_str().unwrap())]);
        let t = make_exchange(&direct, &home, test_reach())
            .expect("the two old files alone make the exchange");
        assert_eq!(t.client_id, "Iv1.client");
        assert_eq!(t.holder.secret.as_ref().map(|s| s.expose()), Some("s3cret"));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&sock);
    }

    #[test]
    fn where_both_client_names_stand_the_new_is_read() {
        // The new name wins where both stand: the old files hold stale
        // bytes and the exchange carries only the new ones.
        let (home, sock) = client_homes("both-client-home");
        let dir = home.join(".config/tehas");
        put_client(&dir, &old_client(CLIENT_ID_FILE), "stale");
        put_client(&dir, CLIENT_ID_FILE, "Iv1.client");
        put_client(&dir, &old_client(CLIENT_SECRET_FILE), "stale");
        put_client(&dir, CLIENT_SECRET_FILE, "s3cret");
        let direct = lookup(&[(SOCK_DIR, sock.to_str().unwrap())]);
        let t = make_exchange(&direct, &home, test_reach())
            .expect("both names stand and the new one reads");
        assert_eq!(t.client_id, "Iv1.client");
        assert_eq!(t.holder.secret.as_ref().map(|s| s.expose()), Some("s3cret"));
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&sock);
    }

    #[test]
    fn an_old_client_file_is_refused_as_a_new_one() {
        // What is opened is what is held: a wide mode, a planted link and
        // bytes of no client shape are refused over the old name exactly
        // as they are over the new one.
        let (home, _sock) = client_homes("old-refuse-home");
        let dir = home.join(".config/tehas");
        let old_id = dir.join(old_client(CLIENT_ID_FILE));
        let refused = |want: &str| match client_value(&home, kept::CLIENT_ID) {
            Ok(_) => panic!("a refused old file answered as the App's client"),
            Err(why) => assert!(why.contains(want), "{why}"),
        };
        put_client(&dir, &old_client(CLIENT_ID_FILE), "Iv1.client");
        std::fs::set_permissions(&old_id, std::fs::Permissions::from_mode(0o644)).expect("loose");
        refused("mode 600");
        std::fs::set_permissions(&old_id, std::fs::Permissions::from_mode(0o600)).expect("tight");
        std::fs::write(&old_id, "two\nlines\n").expect("the bytes are no line");
        refused("is not one line");
        std::fs::remove_file(&old_id).expect("the file is taken away");
        let target = dir.join("other-line");
        put_client(&dir, "other-line", "Iv1.client");
        std::os::unix::fs::symlink(&target, &old_id).expect("a link is planted at the old name");
        refused("no regular file");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_shipped_release_reads_and_ships_its_page() {
        // The release's own files read whole, and the shipped entry
        // ships its reach: from it and a client id the link of the
        // sign-in page is made as main makes it at its start, through
        // Trading::link, so a broken page stops here and not on a host.
        let reach = entry_reach()
            .expect("the release's files read")
            .expect("the shipped entry ships its page");
        let back = tehas_plugin::gate::signin_callback("plugins.example.org", false);
        let t = Trading {
            dir: PathBuf::from("/nowhere"),
            keys: Arc::new(NoLend),
            holder: Arc::new(Files {
                id: "Iv1.client".to_string(),
                secret: None,
            }),
            reach,
            client_id: "Iv1.client".to_string(),
        };
        let link = t
            .link("st1", &back)
            .expect("the shipped page makes its link");
        let link = link.as_str();
        assert!(
            link.starts_with("https://github.com/login/oauth/authorize?"),
            "{link}"
        );
        assert!(link.contains("client_id=Iv1.client"), "{link}");
        assert!(link.contains("state=st1"), "{link}");
        assert!(
            link.contains("redirect_uri=https%3A%2F%2F"),
            "the gate's own callback rides it escaped: {link}"
        );
        // No state is no link, as the law of the test entry holds.
        assert!(t.link("", &back).is_err());
    }
}
