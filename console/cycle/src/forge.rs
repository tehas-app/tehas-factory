//! A cycle's forge.sock: the supervisor its container asks port methods
//! through (tehas_forge_supervise), bound in the cycle's state at
//! `<state>/forge/forge.sock` and mounted read-only at /run/tehas/forge.
//! The pieces a planning turn's and a dev session's supervisors share with
//! it, the held row, the entry's addresses, the upstream's lender and the
//! edge served on the host's socket ([`serve`]), are the ones here.
//!
//! It is not started where the adapter host does not serve the cycle's
//! ports, nor where its socket cannot be bound (a path past a socket's
//! bound among them); the cycle runs without it, and the relay still
//! serves.
//!
//! Its calls ride the cycles' socket as the cycle, `Ours(Cycle)`, by the
//! caller name `forge`. Where the host names an upstream no token is held
//! and none is lent ([`upstream`]): each call carries a scope word and the
//! upstream's addresses, and the adapter host bounds it by the word and the
//! port. On the direct path its tokens are held in this process's memory for
//! the cycle's life and lent to each call alone: the App's own for a
//! blueprint or a ticket write, and for every other port the lend's row:
//! what the container's own mounted token may do, with the reads of
//! actions, checks and statuses beside it. That token is in no reply and
//! no folder of a container. A merge goes by it as `Ours(CycleMerge)`, that
//! one call alone. Where the installation does not grant those
//! reads the row of the mounted token is lent, and a line says so. Its writes are held to the
//! cycle's one state of the relay's rules, shared with the relay, and to
//! the project pin as the relay's are: the project's id on record under
//! the home (#3437), confirmed on the host before the first write of each
//! of its connections, a project made again under its name refused.

use std::io;
use std::net::IpAddr;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use tehas_adapter_api::site;
use tehas_adapter_api::sockets::Socket;
use tehas_core::token_ask::{self, Program, Row};
use tehas_forge_supervise::edge::{self, Edge, Held, CALL_BOUND};
use tehas_forge_supervise::lend::{Lender, Source, Upstream, Who};
use tehas_forge_supervise::merges::Merges;
use tehas_forge_supervise::person::Own;
use tehas_forge_supervise::rules::Rules;
use tehas_forge_supervise::start::{self, Running};
use tehas_ports::{Caller, Token};

/// The folder of the socket in a cycle's state.
pub const DIR: &str = "forge";

/// The holder of one row's whole token, asked of this host's token
/// command: kept in memory, asked again only when it must be.
pub fn held(row: Row, lookup: &dyn Fn(&str) -> Option<String>) -> Arc<dyn site::Lender> {
    held_by("tehas-cycle", row, lookup)
}

/// [`held`], its line of a failed ask said as the program `by`.
pub fn held_by(
    by: &'static str,
    row: Row,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Arc<dyn site::Lender> {
    let program = Program::of_this_host(lookup);
    holder(by, token_ask::whole_token_ask(program, row, None, lookup))
}

/// The holder of the token a supervisor of the program `by` lends its own
/// calls for a container: the lend's row, or the container's row `own`
/// where the installation does not grant the lend's, said in one line.
pub fn held_lend(
    by: &'static str,
    own: Row,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Arc<dyn site::Lender> {
    let program = Program::of_this_host(lookup);
    let say = Box::new(move |line: &str| eprintln!("{by}: {line}"));
    holder(by, token_ask::lent_token_ask(program, own, lookup, say))
}

/// The holder of what `ask` answers, a failed ask said as the program `by`.
fn holder(
    by: &'static str,
    ask: impl Fn() -> Result<Token, String> + Send + Sync + 'static,
) -> Arc<dyn site::Lender> {
    tehas_adapter_api::holder::lender(
        Box::new(ask),
        Box::new(move |why| eprintln!("{by}: {why}, so this call carries no token")),
        Box::new(Instant::now),
    )
}

/// The release entry's hosts, resolved for each call on the direct path,
/// said as the program `by` where the entry cannot be read; None then, and
/// the host holds the call.
pub fn names(by: &'static str) -> Option<Arc<dyn site::Lender>> {
    tehas_adapter_api::direct::lender(tehas_core::features::release_entry_hosts(), None, &|why| {
        eprintln!("{by}: {why}, so forge.sock's calls name no address")
    })
}

/// The lender of a cycle's supervisor on the direct path.
pub struct CycleLender {
    /// The App's own row, as the relay writes with.
    pub app: Arc<dyn site::Lender>,
    /// The lend's row for a cycle, mounted in no container.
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

/// The lender of the cycle's supervisor, from this host's settings: the
/// upstream's where the host names one, and no token is asked.
pub fn lender(lookup: &dyn Fn(&str) -> Option<String>) -> Arc<dyn Lender> {
    upstream(lookup).unwrap_or_else(|| {
        Arc::new(CycleLender {
            app: held(Row::Host, lookup),
            cycle: held_lend("tehas-cycle", Row::Cycle, lookup),
            names: names("tehas-cycle"),
        })
    })
}

/// The lender of a supervisor on the upstream path, a cycle's, a turn's and
/// a session's alike; None where the host names no upstream.
pub fn upstream(lookup: &dyn Fn(&str) -> Option<String>) -> Option<Arc<dyn Lender>> {
    let names = tehas_adapter_api::stamp::lender(Socket::Cycle, lookup)?;
    Some(Arc::new(Upstream {
        names,
        read_only: tehas_core::read_only::on_in(lookup),
    }))
}

/// A cycle's supervisor, serving until ended.
pub struct Supervisor(Running);

impl Supervisor {
    /// Where its socket stands on this host.
    pub fn sock(&self) -> &Path {
        self.0.path()
    }

    /// Told to stop: it takes no connection from now on.
    pub fn stop(&self) {
        self.0.stop();
    }

    /// Ended by `by` at the latest, its socket unlinked. False where its
    /// accept loop had not stopped by then.
    pub fn end(self, by: Instant) -> bool {
        self.0.end(by)
    }
}

/// forge.sock bound in the folder [`DIR`] of `state`, the session's own state
/// folder, and served for `who`: its calls ride the
/// socket of that session ([`edge::rides`]) in the adapter host's folder
/// `sock_dir` by the caller name `forge`, its tokens lent by `lender`, its
/// writes held to `rules` where it has some and to the project's id on
/// record under `home`, where a person's session keeps its logs too, and
/// its merges sent through `merges`, and not at all where it has none.
/// Err is why the socket could not be bound.
pub fn serve(
    state: &Path,
    sock_dir: PathBuf,
    home: &Path,
    who: Who,
    rules: Option<Arc<Rules>>,
    merges: Option<Arc<dyn Merges>>,
    lender: Arc<dyn Lender>,
) -> io::Result<Supervisor> {
    let dir = state.join(DIR);
    let listener = start::bind(&dir)?;
    let own = match who {
        Who::Person(_) | Who::Cycle => Own::new(home.to_path_buf()),
        _ => Own::default(),
    };
    let edge = Edge {
        sock_dir,
        socket: edge::rides(&who),
        who,
        lender,
        caller: Caller::new(tehas_adapter_api::lend::SESSION_CALLER),
        bot: tehas_core::accounts::bot(home).1.and_then(NonZeroU64::new),
        bound: CALL_BOUND,
        held: Arc::new(Held::default()),
        rules,
        merges,
        pin: tehas_core::call::project_pin(home),
        own: Arc::new(own),
        read_only: tehas_core::read_only::on(),
    };
    Ok(Supervisor(start::serve(
        listener,
        edge,
        dir.join(start::SOCKET),
    )))
}

/// The supervisor of the cycle of `rules`, its socket in the folder
/// `state/forge`, its calls on the adapter host's socket folder `lookup`
/// names, its writes held to the project's id on record under `home`, as
/// the relay's site holds them, its merges sent through `merges`; None, said
/// in one line, where it is not served.
pub fn start(
    state: &Path,
    home: &Path,
    rules: Arc<Rules>,
    merges: Option<Arc<dyn Merges>>,
    lender: Arc<dyn Lender>,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<Supervisor> {
    let sock_dir = match tehas_adapter_api::operator::sock_dir(lookup) {
        Ok(dir) => dir,
        Err(down) => {
            eprintln!("tehas work: forge.sock is not served: {}", down.why);
            return None;
        }
    };
    match serve(
        state,
        sock_dir,
        home,
        Who::Cycle,
        Some(rules),
        merges,
        lender,
    ) {
        Ok(supervisor) => Some(supervisor),
        Err(why) => {
            eprintln!(
                "tehas work: forge.sock is not served, the cycle runs without it and the relay serves its issue writes: {why}"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;
    use tehas_ports::{At, Scope, Secret};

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

    /// The App's row for a blueprint or ticket write, the lend's row for
    /// every other port, and nothing for a turn's or a person's.
    #[test]
    fn the_cycles_lender_lends_the_apps_row_and_the_lends_row_alone() {
        let l = lender();
        assert_eq!(secret(l.token(Source::App)).as_deref(), Some("app"));
        assert_eq!(secret(l.token(Source::Lender)).as_deref(), Some("cycle"));
        assert_eq!(secret(l.token(Source::Turn)), None);
        assert_eq!(secret(l.token(Source::Person)), None);
        assert!(l.resolved().is_empty());
    }

    /// A home whose console answers each row of the token command with its
    /// kept token, the lend's with `lend`, a piece of shell: the lookup of
    /// a host that finds it, and the asks it got.
    fn home(d: &std::path::Path, lend: &str) -> (impl Fn(&str) -> Option<String>, PathBuf) {
        let rows = [Row::Host, Row::Cycle, Row::Session, Row::Lend];
        for (row, token) in rows.iter().zip(["host", "cycle", "session", "lend"]) {
            let dir = tehas_core::home::Home::new(d).token_dir(row.kept_dir());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("token"), format!("{token}\n")).unwrap();
            let until = tehas_core::time::now() + 3600;
            std::fs::write(dir.join("token.expires"), format!("{until}\n")).unwrap();
        }
        let (console, asked) = (d.join("console"), d.join("asked"));
        let body = format!(
            "#!/bin/sh\necho \"$*\" >>'{}'\ncase \"$*\" in\n*--lend) {lend} ;;\n\
             *--cycle) echo cycle ;;\n*--session) echo session ;;\n*) echo host ;;\nesac\n",
            asked.display()
        );
        tehas_core::testing::write_exe(&console, body).unwrap();
        let home = d.to_string_lossy().into_owned();
        let console = console.to_string_lossy().into_owned();
        let lookup = move |name: &str| match name {
            "TEHAS_CONSOLE_CMD" => Some(console.clone()),
            "TEHAS_HOME" => Some(home.clone()),
            _ => None,
        };
        (lookup, asked)
    }

    /// From this host's settings: a cycle's own calls carry the lend's
    /// token, its issue writes the App's, and the row of the mounted token
    /// is not asked.
    #[test]
    fn a_cycles_supervisor_asks_the_lends_row() {
        let d = tehas_core::testdir::TestDir::new("forge-lend");
        let (lookup, asked) = home(d.path(), "echo lend");
        let l = super::lender(&lookup);
        assert_eq!(secret(l.token(Source::Lender)).as_deref(), Some("lend"));
        assert_eq!(secret(l.token(Source::App)).as_deref(), Some("host"));
        assert_eq!(
            std::fs::read_to_string(asked).unwrap(),
            "tehasbot adapter-token --lend\ntehasbot adapter-token\n"
        );
    }

    /// Where the installation does not grant the lend's permissions the
    /// container's own row is lent, a cycle's and a session's alike; after
    /// any other failure no row is asked and nothing is lent.
    #[test]
    fn a_lend_not_granted_lends_the_containers_row_and_no_other_failure_does() {
        for (own, want) in [(Row::Cycle, "cycle"), (Row::Session, "session")] {
            let d = tehas_core::testdir::TestDir::new("forge-lend-back");
            let (lookup, _) = home(d.path(), "exit 4");
            let held = held_lend("tehas-cycle", own, &lookup);
            assert_eq!(secret(held.lend()).as_deref(), Some(want));
        }
        let d = tehas_core::testdir::TestDir::new("forge-lend-fails");
        let (lookup, asked) = home(d.path(), "exit 1");
        let held = held_lend("tehas-cycle", Row::Cycle, &lookup);
        assert_eq!(secret(held.lend()), None);
        assert_eq!(
            std::fs::read_to_string(asked).unwrap(),
            "tehasbot adapter-token --lend\n"
        );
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

    /// With an upstream named the socket is bound as on the direct path, and
    /// its lender asks the token command nothing: each call carries its
    /// session's own scope word, or the read one on a read-only instance.
    /// The word `direct` names no upstream.
    #[test]
    fn with_an_upstream_named_the_socket_is_bound_and_no_token_is_asked() {
        let (d, state) = state("forge-upstream");
        let (host, asked) = home(d.path(), "echo lend");
        for (read_only, cycle, turn) in [
            ("0", Scope::Cycle, Scope::Session),
            ("1", Scope::Read, Scope::Read),
        ] {
            let lookup = |name: &str| match name {
                "TEHAS_ADAPTER_UPSTREAM" => Some("https://up.example".to_string()),
                "TEHAS_READ_ONLY" => Some(read_only.to_string()),
                tehas_adapter_api::operator::SOCK_DIR => Some("/nowhere".to_string()),
                _ => host(name),
            };
            let l = super::lender(&lookup);
            for from in [Source::App, Source::Lender, Source::Turn, Source::Person] {
                assert!(l.token(from).is_none(), "{from:?}");
            }
            assert_eq!(l.stamped(&Who::Cycle.actor()), Some(cycle));
            assert_eq!(l.stamped(&Who::Turn.actor()), Some(turn));
            let got = start(&state, d.path(), rules(), None, l, &lookup).expect("served");
            assert!(state.join(DIR).join(start::SOCKET).exists());
            assert!(got.end(Instant::now() + std::time::Duration::from_secs(5)));
        }
        assert!(!asked.exists(), "the token command was asked");
        let direct = |name: &str| (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "direct".to_string());
        assert!(upstream(&direct).is_none());
        assert!(upstream(&|_| None).is_none());
    }

    /// No socket folder of the adapter host, or a socket path past its
    /// bound: nothing is bound, and the cycle runs without it.
    #[test]
    fn with_no_host_folder_or_a_path_past_the_bound_no_socket_is_bound() {
        let (d, state) = state("forge-no-host");
        let got = start(&state, d.path(), rules(), None, Arc::new(lender()), &|_| {
            None
        });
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
        let got = start(&long, d.path(), rules(), None, Arc::new(lender()), &lookup);
        assert!(got.is_none());
        assert_eq!(std::fs::read_dir(long.join(DIR)).unwrap().count(), 0);
    }
}
