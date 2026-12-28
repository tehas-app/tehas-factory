//! tehas-mcp: the binary of the read-only MCP server (lib.rs).
//!
//!   tehas-mcp --live <dir> --sessions <dir> --logs <dir> --listen <addr:port>
//!             --server-version <v> [--io-timeout <seconds>] [--private <name>]...
//!             [--checkout <dir> [--checkout-fetch <socket>]]
//!             [--adapter-dir <dir>]
//!
//! --checkout serves, to full keys, the history of the shared checkout of
//! the product at <dir> (mcp::git). A directory that is not a git repository
//! with a commit, or is a shallow clone, stops the server with 78.
//! --checkout-fetch names the socket of tehas-mcp-fetch.socket: a client's
//! handshake connects to it, which asks the host to fetch the checkout, and
//! the git tools give the report the fetch leaves beside the snapshot.
//!
//! A log is masked as the console masks it, the names given with --private
//! included. A name is not a secret. The host's secret values come as salted
//! sums in TEHAS_MCP_MASK (mask::sums_line), so a value printed bare is masked
//! by a server that never holds it.
//! The keys come from TEHAS_MCP_KEYS and TEHAS_MCP_DASHBOARD_KEYS in the
//! environment, never from an argument: the second list holds the keys that
//! are served only the three tools of `mcp::tools::DASHBOARD`. One of the two
//! must hold a key, and no key may be in both. One line per request on stderr
//! names the key by fingerprint and the key's scope.
//!
//! The links of a repository come from the operator's adapter where the
//! adapter host is installed and the host's own units give the server
//! its socket directory: the adapter is on and the home's libexec directory
//! holds `tehas-adapter`, where install.sh puts it. The units give it where
//! the plugin part is installed (`bootstrap.sh plugins <user>` writes the
//! drop in). The links come over the server's own caller socket
//! (console/adapter-api, 10.5): the realm question is asked on the bare
//! connection before the server listens, and a host that is down, silent or
//! unreadable stops the command there. Where the units give no socket
//! directory, the server links nothing.
//! --adapter-dir is the container's shape of the same reading: the folder
//! of the server's own socket, mounted read only, is named as a word, and
//! the links are read at the one socket inside it, with no token and no
//! home. Where that host stands installed and cannot be answered, the
//! server says so once in its log and leaves the links out, as it does
//! with no adapter host.
//!
//! Exit 78 when the keys or the arguments are wrong, or when the adapter
//! host is installed, its socket directory is given, and it is empty, not
//! readable as text, or cannot be reached; 1 when it cannot listen.
//!
//!   tehas-mcp egress --listen <addr:port> [--allow <host:port>]...
//!
//! The egress proxy of the sandbox containers instead (mcp::egress), with the
//! same exit statuses.
//!
//!   tehas-mcp model-pipe --socket <path> -- <program> [<argument>]...
//!
//! What leads a container's Pi to the host's end of its model instead
//! (mcp::model_pipe). It ends with the program's status; 78 when the arguments
//! are wrong, 1 when it cannot listen or start the program.

use mcp::keys::{parse_keys, Keys, Setting};
use mcp::tools::{Dirs, Links};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Connections served at once; one more is answered 503 and closed. Each is a
/// thread, and the container allows 64 processes.
const MAX_CONNECTIONS: usize = 32;

/// The raw value of a setting's list: nothing where the environment has it
/// not. The name it is read under is the setting's own. The two values live
/// as long as the process: the keys are read once, at start-up.
fn of(setting: Setting) -> (&'static Setting, &'static str) {
    let setting = Box::leak(Box::new(setting));
    let list = std::env::var(setting.name()).unwrap_or_default();
    (setting, &*Box::leak(list.into_boxed_str()))
}

fn usage(why: &str) -> ! {
    eprintln!("tehas-mcp: {why}");
    eprintln!(
        "usage: tehas-mcp --live <dir> --sessions <dir> --logs <dir> --listen <addr:port> --server-version <v> [--io-timeout <seconds>] [--private <name>]... [--checkout <dir> [--checkout-fetch <socket>]] [--adapter-dir <dir>]"
    );
    std::process::exit(78);
}

/// The command's 78 where the usage line is no help: the operator's adapter,
/// which the server was told to read its ports from and cannot reach.
fn stop(why: &str) -> ! {
    eprintln!("tehas-mcp: {why}");
    std::process::exit(78);
}

// A place among the connections, given back when its thread ends, a panic
// included.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// `tehas-mcp egress`: the proxy of mcp::egress, for good.
fn egress(args: &[String]) -> ! {
    let fail = |why: String| -> ! {
        eprintln!("tehas-mcp egress: {why}");
        eprintln!("usage: tehas-mcp egress --listen <addr:port> [--allow <host:port>]...");
        std::process::exit(78);
    };
    let (mut listen, mut allow) = (None, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = it
            .next()
            .unwrap_or_else(|| fail(format!("{a} needs a value")))
            .clone();
        match a.as_str() {
            "--listen" => listen = Some(v),
            "--allow" => allow.push(v),
            other => fail(format!("unknown argument {other}")),
        }
    }
    let listen = listen.unwrap_or_else(|| fail("--listen is missing".to_string()));
    let allowed = mcp::egress::Allowed::parse(&allow).unwrap_or_else(|why| fail(why));
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| {
        eprintln!("tehas-mcp egress: cannot listen on {listen}: {e}");
        std::process::exit(1);
    });
    eprintln!(
        "tehas-mcp egress: listening on {listen}, {} hosts allowed",
        allowed.len()
    );
    mcp::egress::serve(listener, allowed);
    std::process::exit(1);
}

/// `tehas-mcp model-pipe`: mcp::model_pipe, until its program ends.
fn model_pipe(args: &[String]) -> ! {
    let fail = |rc: i32, why: String| -> ! {
        eprintln!("tehas-mcp model-pipe: {why}");
        std::process::exit(rc);
    };
    let Some((socket, program)) = mcp::model_pipe::parse(args) else {
        fail(
            78,
            "usage: tehas-mcp model-pipe --socket <path> -- <program> [<argument>]...".into(),
        );
    };
    let at = tehas_core::sandbox::MODEL_AT;
    let listener =
        TcpListener::bind(at).unwrap_or_else(|e| fail(1, format!("cannot listen on {at}: {e}")));
    match mcp::model_pipe::run(listener, &socket, program) {
        Ok(rc) => std::process::exit(rc),
        Err(e) => fail(1, format!("cannot start {}: {e}", program[0])),
    }
}

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    if all.first().map(String::as_str) == Some("egress") {
        egress(&all[1..]);
    }
    if all.first().map(String::as_str) == Some("model-pipe") {
        model_pipe(&all[1..]);
    }
    let mut args = all.into_iter();
    let (mut live, mut sessions, mut logs) = (None, None, None);
    let (mut listen, mut version) = (None, None);
    let mut io_timeout: Option<String> = None;
    let mut private = Vec::new();
    let mut fetch: Option<PathBuf> = None;
    let mut adapter: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        if a == "--adapter-dir" {
            adapter = Some(PathBuf::from(
                args.next()
                    .unwrap_or_else(|| usage("--adapter-dir needs a directory")),
            ));
            continue;
        }
        if a == "--checkout" {
            let dir = args
                .next()
                .unwrap_or_else(|| usage("--checkout needs a directory"));
            if let Err(why) = mcp::git::serve_from(std::path::Path::new(&dir)) {
                usage(&why);
            }
            continue;
        }
        if a == "--checkout-fetch" {
            fetch = Some(PathBuf::from(
                args.next()
                    .unwrap_or_else(|| usage("--checkout-fetch needs a socket")),
            ));
            continue;
        }
        if a == "--private" {
            private.push(
                args.next()
                    .unwrap_or_else(|| usage("--private needs a name")),
            );
            continue;
        }
        let slot = match a.as_str() {
            "--live" => &mut live,
            // The sessions directory holds both files the private reads are
            // made from: the snapshot and the outcomes counts.
            "--sessions" => &mut sessions,
            "--logs" => &mut logs,
            "--listen" => &mut listen,
            "--server-version" => &mut version,
            "--io-timeout" => &mut io_timeout,
            other => usage(&format!("unknown argument {other}")),
        };
        *slot = Some(
            args.next()
                .unwrap_or_else(|| usage(&format!("{a} needs a value"))),
        );
    }
    // The deadline for the whole of a request, an argument so that a test cuts
    // a trickling client off in a second. `tehasbot mcp serve` never passes the flag,
    // so the installed server keeps mcp::http::IO_TIMEOUT, which a test of
    // serve.rs asserts. The bound keeps a 0 from meaning no deadline.
    let io_timeout = match io_timeout {
        None => mcp::http::IO_TIMEOUT,
        Some(secs) => match secs.parse::<u64>() {
            Ok(secs) if (1..=3600).contains(&secs) => Duration::from_secs(secs),
            _ => usage("--io-timeout is a whole number of seconds from 1 to 3600"),
        },
    };
    let dir = |v: Option<String>, name: &str| {
        PathBuf::from(v.unwrap_or_else(|| usage(&format!("{name} is missing"))))
    };
    // The host keeps the outcomes counts beside the snapshot and gives the
    // container that one directory, so it is asked for no second one.
    let sessions_dir = dir(sessions, "--sessions");
    // The links' maker is settled before anything is served: where the
    // adapter host is installed and its socket directory given, the
    // operator's realms are asked on the bare connection here, and a host
    // that is down, silent or unreadable stops the server before the fetch
    // socket is served and before it listens.
    let home = tehas_core::home::Home::from_env();
    let home = home.as_ref().map(|h| h.root());
    let links = match adapter {
        // The container's shape: the folder of the server's own socket
        // comes as a word, so the links are read at the one socket
        // inside it, with no token and no home. A host that stands
        // installed there and cannot be answered is said once, and the
        // links stay out as they do with no adapter host.
        Some(dir) => given_links(&dir),
        None => match links_of(&tehas_core::features::env_lookup, home) {
            Ok(links) => links,
            Err(why) => stop(&format!("the adapter is not reachable: {why}")),
        },
    };
    if let Some(socket) = fetch {
        if !mcp::git::serving() {
            usage("--checkout-fetch needs --checkout");
        }
        mcp::git::serve_fetch(socket, sessions_dir.clone());
    }
    let dirs = Dirs {
        live: dir(live, "--live"),
        sessions: sessions_dir,
        logs: dir(logs, "--logs"),
        links,
    };
    let listen = listen.unwrap_or_else(|| usage("--listen is missing"));
    let version = version.unwrap_or_else(|| usage("--server-version is missing"));
    if let Err(why) = tehas_core::mask::set_private(&private) {
        usage(&why);
    }
    // The sums of the host's secret values, which the host gives by name. A
    // server run without it masks by the patterns and its own settings alone.
    if let Some(line) = std::env::var_os("TEHAS_MCP_MASK") {
        let set = line
            .to_str()
            .ok_or("is not text".to_string())
            .and_then(tehas_core::mask::set_sums);
        if let Err(why) = set {
            usage(&format!("TEHAS_MCP_MASK: {why}"));
        }
    }
    let keys = match parse_keys(Setting::ALL.map(of)) {
        Ok(k) => k,
        Err(why) => usage(&why),
    };

    let listener = match TcpListener::bind(&listen) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("tehas-mcp: cannot listen on {listen}: {e}");
            std::process::exit(1);
        }
    };
    let bound = listener
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or(listen);
    eprintln!(
        "tehas-mcp: {version} listening on {bound}, {} keys",
        keys.len()
    );
    let shared: Arc<(Keys, Dirs, String, Duration)> = Arc::new((keys, dirs, version, io_timeout));
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            mcp::http::refuse(stream, 503);
            continue;
        }
        let slot = Slot(Arc::clone(&active));
        let shared = Arc::clone(&shared);
        // A thread that cannot start drops its closure, and the slot with it.
        let _ = std::thread::Builder::new().spawn(move || {
            let _slot = slot;
            let line = mcp::http::serve(stream, &shared.0, &shared.1, &shared.2, shared.3);
            eprintln!("{line}");
        });
    }
}

/// Whether the server takes the operator's adapter host: only where it is
/// installed and the host's own units give the server its socket directory,
/// and otherwise the server links nothing
/// (`tehas_core::features::adapter_host_in`).
fn adapter_on(lookup: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> bool {
    tehas_core::features::adapter_host_in(lookup, home)
}

/// The site the operator's adapter gave at start-up, kept on the adapter
/// branch. The links' maker below runs for every session it answers, so the
/// answer of the one preflight serves them all rather than a connection and
/// a realm question per session. It is set once, before the server listens,
/// as the mask's sums and the served checkout are.
static OPERATOR: OnceLock<Arc<dyn tehas_ports::Site>> = OnceLock::new();

/// The links of the operator's realm, from the site the preflight kept. The
/// server reads the code host's links alone, and the server's socket serves
/// no write port (10.5), so nothing here asks for one.
fn operator_links(_: &str) -> Option<Arc<dyn tehas_ports::Site>> {
    OPERATOR.get().cloned()
}

/// The server's site from the operator's adapter, over the server's own
/// socket (10.6). The realm question is the preflight, asked on the bare
/// connection before any handle opens: `Err` names a host that is down,
/// silent or unreadable, and the server stops on it before it listens, with
/// no request of its own sent and no write handle asked anywhere. The site
/// stands pinned by the id on record under `home` (#3437).
fn adapter_site(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&Path>,
) -> Result<Arc<dyn tehas_ports::Site>, String> {
    let pin = match home {
        Some(home) => tehas_core::call::project_pin(home),
        None => Ok(None),
    };
    // The MCP server mints nothing: see mcp_lender.
    tehas_adapter_api::operator::connect_with(
        lookup,
        tehas_adapter_api::sockets::Socket::Mcp,
        pin,
        // The in tree site of the MCP server names no bot either.
        None,
        mcp_lender(lookup),
    )
    .map(|site| Arc::new(site) as Arc<dyn tehas_ports::Site>)
    .map_err(|down| down.why)
}

/// The MCP server's lender (10.4): the server mints nothing, so on the
/// upstream path the stamping lender stamps its socket's read scope word
/// and the addresses the factory resolved for the upstream's host, and
/// lends no token; on the direct path the entry's lender names hosts. The law
/// in the tests below reads the scope this one function gives, so a wrong
/// socket at the connect site goes red.
fn mcp_lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::Mcp, lookup).or_else(
        || {
            tehas_adapter_api::direct::lender(
                tehas_core::features::release_entry_hosts(),
                None,
                &|why| eprintln!("tehas-mcp: {why}, so the server dials no host"),
            )
        },
    )
}

/// The links' maker the server is served with: the operator's site over the
/// server's own socket where the adapter host is installed in `home` and
/// its socket directory given, and nothing to link elsewhere. On the
/// adapter branch the operator's site is preflighted and kept for the maker
/// above, so no site of a repository and no runner of gh is made anywhere.
/// `lookup` and `home` are parameters so that a test hands the maker the
/// directory of a host it serves itself.
fn links_of(lookup: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> Result<Links, String> {
    if !adapter_on(lookup, home) {
        return Ok(operator_links);
    }
    let site = adapter_site(lookup, home)?;
    let _ = OPERATOR.set(site);
    Ok(operator_links)
}

/// The links over the one socket inside the folder named as a word of
/// the container's arguments: the same caller path as the host's reading,
/// with no home to pin and no token to lend. The host was installed when
/// the folder was mounted; where it cannot be answered, the server says
/// so once in its log and leaves the links out, as it does with no
/// adapter host.
fn given_links(dir: &Path) -> Links {
    let at = dir.join(tehas_adapter_api::sockets::Socket::Mcp.name());
    let given = dir.display().to_string();
    let lookup =
        |name: &str| (name == tehas_adapter_api::operator::SOCK_DIR).then_some(given.clone());
    match adapter_site(&lookup, None) {
        Ok(site) => {
            let _ = OPERATOR.set(site);
            operator_links
        }
        Err(why) => {
            eprintln!(
                "tehas-mcp: the adapter host stands installed at {} and cannot be answered: {why}, so the answers carry no links to issues and pull requests",
                at.display()
            );
            mcp::tools::no_links
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{adapter_on, links_of, mcp_lender};
    use mcp::sessions::Linker;
    use mcp::tools::Links;
    use std::io::Read as _;
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::{opened_port, serves, Port, Socket, WORLD_PORTS};
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        Actor, At, BlueprintWrites, Blueprints, Board, Caller, CodeHost, CodeHostWrites, Got,
        Identity, Mark, MeterRow, Realm, Scope, Site, TicketWrites, Tickets,
    };

    /// The repository the tests link.
    const REPO: &str = "acme/widget";

    /// G1: the connect site's lender gives the Mcp socket the reader's
    /// scope on a real setting, and lends no token: the server stamps
    /// read scopes alone, and a wrong socket at the site reads a
    /// different scope here.
    #[test]
    fn the_connect_site_lender_stamps_the_mcp_scope() {
        let lookup = |name: &str| {
            (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "https://adapter.example.org".to_string())
        };
        let keys = mcp_lender(&lookup).expect("an upstream named makes the lender");
        assert!(keys.lend().is_none(), "the upstream path lends no token");
        assert_eq!(
            keys.scope(),
            Some(Scope::Read),
            "the reader's scope, not the writer's"
        );
    }

    /// The direct path's lender is the one of the checked entry (10.3):
    /// it stands so the host dials by name, and it lends no token and
    /// stamps no scope, as the server minted nothing before the wrap.
    #[test]
    fn the_direct_lender_names_the_entrys_hosts() {
        let keys = mcp_lender(&lookup(&[])).expect("the direct path lends the entry's hosts");
        assert!(keys.lend().is_none(), "the server lends no token");
        assert_eq!(keys.scope(), None, "and stamps no scope");
    }

    /// A lookup over fixed pairs: what tehas_load and the operator leave in
    /// the environment for a test.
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

    fn temp(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "mc-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ))
    }

    /// The test variable naming the adapter, so that it is on.
    const NAMED: (&str, &str) = (tehas_core::features::TEST_VAR, "adapter");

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

    /// A directory holding an `mcp.sock` that takes the bytes sent and
    /// answers nothing: a host that is up and broken.
    fn broken_host() -> PathBuf {
        let dir = temp("broken");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        let listener = UnixListener::bind(dir.join(Socket::Mcp.name())).expect("the socket binds");
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
            }
        });
        dir
    }

    /// The site the tests' maker hands out. The server's own maker keeps the
    /// preflighted site for the process; a test keeps its own here, so the
    /// server's path is what runs over a served host.
    static HELD: OnceLock<Arc<dyn Site>> = OnceLock::new();

    fn held(_: &str) -> Option<Arc<dyn Site>> {
        HELD.get().cloned()
    }

    /// The handles the site of a repository was asked for, by port.
    static HANDLES: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());

    fn handles(repo: &str) -> Vec<&'static str> {
        HANDLES
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, r)| r == repo)
            .map(|(port, _)| *port)
            .collect()
    }

    /// A site that writes down the handle it was asked for, so a test can
    /// name the ports the server's own path opened.
    struct Recorded {
        repo: String,
        inner: Arc<dyn Site>,
    }

    impl Recorded {
        fn note(&self, port: &'static str) {
            HANDLES.lock().unwrap().push((port, self.repo.clone()));
        }
    }

    impl Site for Recorded {
        fn realms(&self) -> &[Realm] {
            self.inner.realms()
        }
        fn tickets(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Tickets + Send>> {
            self.note("tickets");
            self.inner.tickets(by, caller)
        }
        fn ticket_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn TicketWrites + Send>> {
            self.note("ticket-writes");
            self.inner.ticket_writes(by, caller)
        }
        fn blueprints(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Blueprints + Send>> {
            self.note("blueprints");
            self.inner.blueprints(by, caller)
        }
        fn blueprint_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> Got<Box<dyn BlueprintWrites + Send>> {
            self.note("blueprint-writes");
            self.inner.blueprint_writes(by, caller)
        }
        fn code_host(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHost + Send>> {
            self.note("code-host");
            self.inner.code_host(by, caller)
        }
        fn code_host_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> Got<Box<dyn CodeHostWrites + Send>> {
            self.note("code-host-writes");
            self.inner.code_host_writes(by, caller)
        }
        fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>> {
            self.note("identity");
            self.inner.identity(by, caller)
        }
        fn board(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Board + Send>> {
            self.note("board");
            self.inner.board(by, caller)
        }
        fn meter(&self) -> Vec<MeterRow> {
            self.inner.meter()
        }
        fn mark_name(&self, mark: &Mark) -> String {
            self.inner.mark_name(mark)
        }
        fn read_names(&self, text: &str) -> Got<Vec<tehas_ports::Named>> {
            self.inner.read_names(text)
        }
        fn read_page(&self, page: &tehas_ports::SitePage) -> Got<Option<tehas_ports::WebLink>> {
            self.inner.read_page(page)
        }
        fn until(&self, until: At) -> Arc<dyn Site> {
            self.inner.until(until)
        }
    }

    /// The variables of a case, the home, and whether the adapter is taken.
    type Case<'a> = (&'a [(&'a str, &'a str)], Option<&'a Path>, bool);

    #[test]
    fn the_adapter_is_taken_only_where_its_host_is_installed() {
        // The truth table in this (test) build. The adapter is taken only
        // when it is on, so install.sh installs its program, the program
        // is in the home, and the host's own units give it its socket
        // directory; never under the gh stub. The adapter is on by
        // default; a checkout installs no program for it, and so takes
        // no adapter, as does an install whose units give it none, one
        // without the plugin part.
        let stub = tehas_core::features::GH_STUB_VAR;
        let named = tehas_core::features::TEST_VAR;
        let sock = (SOCK_DIR, "/run/tehas-adapter");
        let (home, bare) = (installed(), temp("bare"));
        let (home, bare) = (Some(home.as_path()), Some(bare.as_path()));
        let cases: &[Case] = &[
            // On by default, its program in the home and its directory
            // given: installed.
            (&[sock], home, true),
            (&[("TEHAS_ADAPTER", ""), sock], home, true),
            (&[(named, "adapter-upstream"), sock], home, true),
            // Installed, but the units give no directory: direct.
            (&[], home, false),
            (&[("TEHAS_ADAPTER", "")], home, false),
            (&[(named, "adapter-upstream")], home, false),
            (&[NAMED], home, false),
            // Given but empty: taken, and the preflight stops on it.
            (&[(SOCK_DIR, "")], home, true),
            (&[NAMED, (SOCK_DIR, "")], home, true),
            // On by default, but its program is not in the home.
            (&[], bare, false),
            (&[sock], bare, false),
            // On, but its program is not in the home, or there is no home.
            (&[NAMED], bare, false),
            (&[NAMED, sock], bare, false),
            (&[NAMED], None, false),
            (&[NAMED, sock], None, false),
            // Installed.
            (&[NAMED, sock], home, true),
            (&[NAMED, ("TEHAS_ADAPTER", ""), sock], home, true),
            (&[NAMED, (stub, ""), sock], home, true),
            (&[NAMED, (stub, " "), sock], home, true),
            // The selector given a value turns it off.
            (&[NAMED, ("TEHAS_ADAPTER", "1"), sock], home, false),
            // The gh stub takes no adapter.
            (&[NAMED, (stub, "1"), sock], home, false),
            (&[(stub, "1"), sock], home, false),
            (&[(stub, "1")], home, false),
        ];
        for (pairs, at, want) in cases {
            assert_eq!(
                adapter_on(&lookup(pairs), *at),
                *want,
                "for {pairs:?} at {at:?}"
            );
        }
        let _ = std::fs::remove_dir_all(home.unwrap());
    }

    #[test]
    fn an_adapter_not_installed_or_not_named_never_stops_and_one_not_ready_stops() {
        // The rows of the links' maker. Installed, named and reachable is
        // `the_server_takes_its_links_from_the_served_operator`, which
        // alone keeps a site for the process. Where no adapter is taken
        // the maker answers with nothing to link and never stops: only an
        // installed adapter can stop it.
        let home = installed();
        // The gh stub: no adapter, whatever else is named.
        let stub = (tehas_core::features::GH_STUB_VAR, "1");
        let found = lookup(&[NAMED, stub, (SOCK_DIR, "")]);
        links_of(&found, Some(&home)).expect("the gh stub");
        // Installed, and the host's own units give no socket directory:
        // no adapter, as an install without the plugin part is.
        links_of(&lookup(&[]), Some(&home)).expect("installed, unset");
        links_of(&lookup(&[NAMED]), Some(&home)).expect("unset");
        // Not installed: its program not in the home, by default too, or
        // no home. The path needs no socket directory.
        links_of(&lookup(&[]), Some(&temp("bare"))).expect("by default");
        let bare = temp("bare");
        links_of(&lookup(&[NAMED]), Some(&bare)).expect("no program");
        links_of(&lookup(&[NAMED]), None).expect("no home");
        // Installed and named empty: a stop with its own reason.
        let found = lookup(&[NAMED, (SOCK_DIR, "")]);
        let Err(why) = links_of(&found, Some(&home)) else {
            panic!("an installed adapter named empty ran without an adapter");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
        // Installed and set to bytes that are no text: a stop with the
        // named reason, never an unmade answer, whatever the read of the
        // variable.
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::ffi::OsStr::from_bytes(b"/run/\xff")
            .to_string_lossy()
            .into_owned();
        let found = lookup(&[NAMED, (SOCK_DIR, odd.as_str())]);
        let Err(why) = links_of(&found, Some(&home)) else {
            panic!("an installed adapter set to bytes that are no text ran without an adapter");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is not readable as text")),
            "{why}"
        );
        // Installed and not ready: a directory where nothing listens. The
        // server stops with the reason, never an unmade answer.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&[NAMED, (SOCK_DIR, empty.to_str().unwrap())]);
        let Err(why) = links_of(&found, Some(&home)) else {
            panic!("an installed adapter that serves nothing ran without an adapter");
        };
        assert!(why.contains(Socket::Mcp.name()), "{why}");
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_server_takes_its_links_from_the_served_operator() {
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&[NAMED, (name, dir.to_str().unwrap())]);
        let home = installed();
        let links = links_of(&found, Some(&home)).expect("the operator answers");
        let site = links(REPO).expect("the operator gives a site of its realm");
        // The realms came from the preflight on the bare connection.
        assert!(!site.realms().is_empty());
        let site = Arc::new(Recorded {
            repo: REPO.to_string(),
            inner: site,
        });
        assert!(HELD.set(site).is_ok(), "one test holds the site");
        let links: Links = held;
        let linker = Linker::of(links, Some(REPO));
        // The links are the served site's own, so what the answer carries
        // can only have come over the socket.
        assert_eq!(
            (linker.issue(7), linker.pr(8)),
            (
                Some("https://fake.test/acme/widget/b/7".to_string()),
                Some("https://fake.test/acme/widget/c/8".to_string())
            )
        );
        // The server's path opened the code host's read handle alone, and the
        // served host recorded no write.
        assert_eq!(handles(REPO), vec!["code-host"]);
        assert!(w.wrote().is_empty());
        drop(served);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_mcp_socket_serves_every_port_but_the_three_writes() {
        // Every port the world exports, opened as the server's caller over
        // its own socket, answers exactly as the table of 10.5 says.
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let site = served.site(Socket::Mcp);
        let by = Actor::Ours(Scope::Read);
        let caller = Caller::new("test.mcp");
        for word in WORLD_PORTS {
            let port = Port::parse(word).expect(word);
            let opened = opened_port(&site, &by, caller, served.dir(), Socket::Mcp, port);
            assert_eq!(opened, serves(Socket::Mcp, port), "{word}");
        }
        // A write handle is refused before it opens, so the three that the
        // server's socket does not serve cannot be asked at all.
        assert!(w.wrote().is_empty());
    }

    #[test]
    fn a_down_or_broken_adapter_is_a_stop_before_any_write() {
        // A live host sits in another directory: none of the paths below
        // reaches it, so nothing is sent to it and nothing is written.
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");

        // Installed, and the operator named the directory empty.
        let home = installed();
        let at = Some(home.as_path());
        let found = lookup(&[NAMED, (SOCK_DIR, "")]);
        assert!(links_of(&found, at).is_err());

        // A directory given that holds no sockets.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let found = lookup(&[NAMED, (SOCK_DIR, empty.to_str().unwrap())]);
        assert!(links_of(&found, at).is_err());

        // A host bound that takes the bytes and answers nothing.
        let broken = broken_host();
        let found = lookup(&[NAMED, (SOCK_DIR, broken.to_str().unwrap())]);
        let Err(why) = links_of(&found, at) else {
            panic!("a silent host answered");
        };
        // The realm preflight refused it, before any handle of the server.
        assert!(why.contains("adapter"), "{why}");

        assert_eq!(w.sent(), 0);
        assert!(w.wrote().is_empty());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        let _ = std::fs::remove_dir_all(&home);
        drop(served);
    }
}
