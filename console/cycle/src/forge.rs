//! A cycle's forge.sock: the supervisor its container asks port methods
//! through (tehas_forge_supervise), bound in the cycle's state at
//! `<state>/forge/forge.sock` and mounted read-only at /run/tehas/forge.
//!
//! It is served on the direct path alone. Where the host names an upstream
//! it is not started, and a line says so: the container's connect fails,
//! and the relay serves its issue writes. It is not started either where
//! the adapter host does not serve the cycle's ports, nor where its socket
//! cannot be bound (a path past a socket's bound among them); the cycle
//! runs without it, and the relay still serves.
//!
//! Its calls ride the cycles' socket as the cycle, `Ours(Cycle)`, by the
//! caller name `forge`. Its tokens are held in this process's memory for
//! the cycle's life and lent to each call alone: the App's own for a
//! blueprint or a ticket write, the row of the container's own mounted
//! token for every other port, so no call is given more than the container
//! already holds or the relay writes with. Its writes are held to the
//! cycle's one state of the relay's rules, shared with the relay, and to
//! the project pin as the relay's are: the project's id on record under
//! the home (#3437), confirmed on the host before the first write of each
//! of its connections, a project made again under its name refused.

use std::net::IpAddr;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use tehas_adapter_api::site;
use tehas_adapter_api::sockets::Socket;
use tehas_core::token_ask::{self, Program, Row};
use tehas_forge_supervise::edge::{Edge, Held, CALL_BOUND, RIDES};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_forge_supervise::rules::Rules;
use tehas_forge_supervise::start::{self, Running};
use tehas_ports::{Caller, Token};

/// The folder of the socket in a cycle's state.
pub const DIR: &str = "forge";

/// The holder of one row's whole token, asked of this host's token
/// command: kept in memory, asked again only when it must be.
pub fn held(row: Row, lookup: &dyn Fn(&str) -> Option<String>) -> Arc<dyn site::Lender> {
    let program = Program::of_this_host(lookup);
    let ask = token_ask::whole_token_ask(program, row, None, lookup);
    tehas_adapter_api::holder::lender(
        Box::new(ask),
        Box::new(|why| eprintln!("tehas-cycle: {why}, so this call carries no token")),
        Box::new(Instant::now),
    )
}

/// The lender of a cycle's supervisor on the direct path.
pub struct CycleLender {
    /// The App's own row, as the relay writes with.
    pub app: Arc<dyn site::Lender>,
    /// The cycle's row, the token mounted in its container.
    pub cycle: Arc<dyn site::Lender>,
    /// The entry's hosts, resolved for each call; none where the entry
    /// cannot be read, and then the host holds the call.
    pub names: Option<Arc<dyn site::Lender>>,
}

impl Lender for CycleLender {
    fn token(&self, from: Source) -> Option<Token> {
        match from {
            Source::App => self.app.lend(),
            Source::Lender => self.cycle.lend(),
            // A cycle serves no turn's and no person's session.
            Source::Turn | Source::Person => None,
        }
    }

    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        self.names
            .as_ref()
            .map_or_else(Vec::new, |names| names.resolved(None))
    }
}

/// The lender of the cycle's supervisor, from this host's settings.
pub fn lender(lookup: &dyn Fn(&str) -> Option<String>) -> CycleLender {
    CycleLender {
        app: held(Row::Host, lookup),
        cycle: held(Row::Cycle, lookup),
        names: tehas_adapter_api::direct::lender(
            tehas_core::features::release_entry_hosts(),
            None,
            &|why| eprintln!("tehas-cycle: {why}, so forge.sock's calls name no address"),
        ),
    }
}

/// Why no supervisor is started where the host names an upstream.
pub const UPSTREAM: &str = "tehas work: forge.sock is served on the direct path alone, and this host names an upstream: the cycle runs without it, and the relay serves its issue writes";

/// A cycle's supervisor, serving until ended.
pub struct Supervisor(Running);

impl Supervisor {
    /// Told to stop: it takes no connection from now on.
    pub fn stop(&self) {
        self.0.stop();
    }

    /// Ended by `by` at the latest, its socket unlinked.
    pub fn end(self, by: Instant) {
        if !self.0.end(by) {
            eprintln!("tehas work: forge.sock did not stop in time; its socket is gone");
        }
    }
}

/// The supervisor of the cycle of `rules`, its socket in the folder
/// `state/forge`, its calls on the adapter host's socket folder `lookup`
/// names, its writes held to the project's id on record under `home`, as
/// the relay's site holds them; None, said in one line, where it is not
/// served.
pub fn start(
    state: &Path,
    home: &Path,
    rules: Arc<Rules>,
    lender: Arc<dyn Lender>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<Supervisor> {
    if tehas_adapter_api::stamp::lender(Socket::Cycle, lookup).is_some() {
        eprintln!("{UPSTREAM}");
        return None;
    }
    let sock_dir = match tehas_adapter_api::operator::sock_dir(lookup) {
        Ok(dir) => dir,
        Err(down) => {
            eprintln!("tehas work: forge.sock is not served: {}", down.why);
            return None;
        }
    };
    let dir = state.join(DIR);
    let listener = match start::bind(&dir) {
        Ok(listener) => listener,
        Err(why) => {
            eprintln!(
                "tehas work: forge.sock is not served, the cycle runs without it and the relay serves its issue writes: {why}"
            );
            return None;
        }
    };
    let edge = Edge {
        sock_dir,
        socket: RIDES,
        who: Who::Cycle,
        lender,
        caller: Caller::new("forge"),
        bot: tehas_core::accounts::bot(home).1.and_then(NonZeroU64::new),
        bound: CALL_BOUND,
        held: Arc::new(Held::default()),
        rules: Some(rules),
        pin: tehas_core::call::project_pin(home),
    };
    Some(Supervisor(start::serve(
        listener,
        edge,
        dir.join(start::SOCKET),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use tehas_ports::{At, Secret};

    /// A row's lender of the tests: its secret names it.
    struct Kept(&'static str);

    impl site::Lender for Kept {
        fn lend(&self) -> Option<Token> {
            let until = At::new(tehas_core::time::now() + 900);
            Some(Token::new(Secret::new(self.0.to_string()), until))
        }
    }

    fn lender() -> CycleLender {
        CycleLender {
            app: Arc::new(Kept("app")),
            cycle: Arc::new(Kept("cycle")),
            names: None,
        }
    }

    fn secret(t: Option<Token>) -> Option<String> {
        t.map(|t| t.secret.expose().to_string())
    }

    /// The App's row for a blueprint or ticket write, the mounted token's
    /// row for every other port, and nothing for a turn's or a person's.
    #[test]
    fn the_cycles_lender_lends_the_apps_row_and_the_cycles_row_alone() {
        let l = lender();
        assert_eq!(secret(l.token(Source::App)).as_deref(), Some("app"));
        assert_eq!(secret(l.token(Source::Lender)).as_deref(), Some("cycle"));
        assert_eq!(secret(l.token(Source::Turn)), None);
        assert_eq!(secret(l.token(Source::Person)), None);
        assert!(l.resolved().is_empty());
    }

    fn state(name: &str) -> (tehas_core::testdir::TestDir, std::path::PathBuf) {
        let d = tehas_core::testdir::TestDir::new(name);
        let state = d.join("s");
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(state.join(DIR))
            .unwrap();
        (d, state)
    }

    fn rules() -> Arc<Rules> {
        Arc::new(Rules::new(3, false))
    }

    /// With an upstream named nothing is bound: forge.sock is served on the
    /// direct path alone.
    #[test]
    fn with_an_upstream_named_no_socket_is_bound() {
        let (d, state) = state("forge-upstream");
        let lookup = |name: &str| match name {
            "TEHAS_ADAPTER_UPSTREAM" => Some("https://up.example".to_string()),
            tehas_adapter_api::operator::SOCK_DIR => Some("/nowhere".to_string()),
            _ => None,
        };
        let got = start(&state, d.path(), rules(), Arc::new(lender()), &lookup);
        assert!(got.is_none());
        assert_eq!(std::fs::read_dir(state.join(DIR)).unwrap().count(), 0);
        assert!(UPSTREAM.contains("on the direct path alone"));
    }

    /// No socket folder of the adapter host, or a socket path past its
    /// bound: nothing is bound, and the cycle runs without it.
    #[test]
    fn with_no_host_folder_or_a_path_past_the_bound_no_socket_is_bound() {
        let (d, state) = state("forge-no-host");
        let got = start(&state, d.path(), rules(), Arc::new(lender()), &|_| None);
        assert!(got.is_none());
        assert_eq!(std::fs::read_dir(state.join(DIR)).unwrap().count(), 0);
        let long = state.join("x".repeat(120));
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(long.join(DIR))
            .unwrap();
        let lookup = |name: &str| {
            (name == tehas_adapter_api::operator::SOCK_DIR).then(|| "/nowhere".to_string())
        };
        let got = start(&long, d.path(), rules(), Arc::new(lender()), &lookup);
        assert!(got.is_none());
        assert_eq!(std::fs::read_dir(long.join(DIR)).unwrap().count(), 0);
    }
}
