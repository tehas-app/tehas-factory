// tehas-adapter: the adapter host of one instance (plugin spec 10.5),
// run as tehas-ad-<id> by tehas-ad-<id>.service from ~/tehas/libexec.
// It runs the adapter's wasm instance and serves the caller sockets of
// the instance; it is never on PATH, and no person runs it.
//
// Usage:
//   tehas-adapter                serve the caller sockets (the unit's call)
//   tehas-adapter --fetch-only   the fetch-only one-shot of 10.8, the
//                                fetch unit's call: no port calls, no
//                                token, no component loaded
//   tehas-adapter --child --socket <console|mcp> --for <owner/name>..
//                                the child host of one caller (DS4 3.2):
//                                it serves until its caller's end of
//                                stdin ends, fenced against its own
//                                account alone
//   tehas-adapter --help         this text
//
// Exit statuses: 0 when a fetch-only run found nothing to fetch, or when
// a child ended with its caller; 64 for an argument that is none of
// these, for a child started by root, and for a child whose environment
// holds any setting of the service's names; 1 when an accept fails with
// an error that cannot pass, or when the service's sockets cannot be
// bound for an error a restart can clear. The unit starts the service
// again. A child takes its own folder away first after an accept error,
// which its caller reads out of the status (`child::ENDED_ITSELF`); 78
// when a setting, a record or a file the host reads is missing or
// malformed, before it binds a socket or reads a spool (hard rule 2), or
// when the service's sockets cannot be bound because of a lasting fault:
// a folder that is a link, has the wrong owner or mode, or may not be
// written, a live host answers, or a socket path is too long. A child
// keeps 78 for its own bind errors. A refused component is no failure for
// the service: the host keeps serving and every call answers
// as a host that cannot be reached (10.7), which no caller reads as an
// answer. A child holds on the same words, and then it prints nothing
// and stops with 78 (DS4 3.2). It stops with 78 as well when it cannot
// take its own folder away at its end.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use tehas_adapter::{config, confine, egress, fetch, host, peer};
use tehas_adapter_api::credential::CredentialHost;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::operator::Unreached;
use tehas_adapter_api::{serve, sockets::Socket};
use tehas_ports::{self as p, RepoName};

mod bind_laws;

const USAGE: &str = concat!(
    "tehas-adapter: the adapter host of one instance (plugin spec 10.5)\n",
    "  tehas-adapter                serve the caller sockets\n",
    "  tehas-adapter --fetch-only   the fetch-only one-shot of 10.8\n",
    "  tehas-adapter --child --socket <console|mcp> --for <owner/name>..\n",
    "                               the child host of one caller (DS4 3.2)\n",
    "  tehas-adapter --help         this text\n",
);

/// The seconds a child serves at most: it ends after them whatever its
/// caller does (DS4 3.2).
const CHILD_LIMIT: Duration = Duration::from_secs(30 * 60);

/// The token-renewal window of the child's desk, the same as the
/// service's `limits`: a token with less than this left is renewed
/// before it is sent (10.4).
const RENEW: Duration = Duration::from_secs(540);

/// The name a child's directory is given, under the runtime directory,
/// the temporary one or `/tmp` (DS4 3.2).
const CHILD_DIR: &str = "ta.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => serve(),
        ["--fetch-only"] => fetch_only(),
        ["--child", rest @ ..] => child(rest),
        ["--help"] | ["-h"] => {
            tehas_core::out!("{USAGE}");
            exit(0);
        }
        [arg, ..] => {
            eprintln!("tehas-adapter: unknown argument: {arg}");
            eprint!("{USAGE}");
            exit(64);
        }
    }
}

/// Read what the host must be, bind the sockets, and answer them until
/// the process ends.
fn serve() -> ! {
    let own = rustix::process::geteuid().as_raw();
    let cfg = match config::from_env(own) {
        Ok(cfg) => cfg,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    };
    // The site serves no named host yet: the adapter's site and its hosts
    // are to come with each call once the selector brings them, and until
    // then a remote crosses to no host at all. The upstream is the
    // config's, read at start: a setting or a credential of it that does
    // not read stopped the host above with 78, and a client certificate
    // outside its dates was told there and is served, each call held.
    // The release's own words ride the open: the pin, the default
    // entries, and the plugin name the one adapter entry at the pin's
    // commit gives. Where they or the files beside the component are not
    // the release's, the open still answers and the host serves held.
    let rt = match host::Runtime::open(
        &cfg.component,
        &cfg.id,
        &[],
        cfg.repo.as_deref(),
        &host::Release::SHIPPED,
    ) {
        Ok(rt) => rt,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    };
    if let Some(why) = rt.held() {
        eprintln!("tehas-adapter: the adapter is held: {why}; every call answers as a host that cannot be reached");
    }
    match host::bind_and_serve(&cfg, Arc::new(rt)) {
        Ok(threads) => {
            for thread in threads {
                let _ = thread.join();
            }
            exit(0);
        }
        Err(why) => {
            eprintln!(
                "tehas-adapter: the sockets of {} will not bind: {why}",
                cfg.sock_dir.display()
            );
            exit(bind_laws::exit_status(&why));
        }
    }
}

/// The one-shot of 10.8: the spool, and nothing else.
fn fetch_only() -> ! {
    let own = rustix::process::geteuid().as_raw();
    let cfg = match config::from_env(own) {
        Ok(cfg) => cfg,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    };
    match fetch::run(&cfg) {
        Ok(()) => exit(0),
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            exit(78);
        }
    }
}

// The child host (DS4 3.2): the same program and gate as the service,
// with another door. The child takes its words from its arguments alone,
// makes a directory of its own, binds the one socket named into the
// folder of each `--for`, raises the fence before any thread, opens the
// runtime under it, says ready, and serves until its caller's end of
// stdin ends or the half hour is gone.

/// Why the child must not start at all: the root account may not run it
/// (it would then fence nothing against its own key-reading caller), and
/// no setting of the service's names may stand in its environment, so
/// the child takes its words from its arguments alone (DS4 3.2). The
/// words are for the caller's stderr.
fn refusal(own: u32, env_holds_adapter_setting: bool) -> Option<&'static str> {
    if own == 0 {
        return Some("the child refuses to run as root");
    }
    if env_holds_adapter_setting {
        return Some(
            "the child takes its words from its arguments alone: its environment holds a TEHAS_ADAPTER_* name",
        );
    }
    None
}

/// The child's arguments, as its callers' starter sends them: the one
/// socket bound, console or mcp, and one or more repositories. Any other
/// word is 64, as the service's own argument rule.
fn parse_child(words: &[&str]) -> Result<(Socket, Vec<RepoName>), String> {
    let mut socket: Option<Socket> = None;
    let mut projects = Vec::new();
    let mut at = 0;
    while at < words.len() {
        match words[at] {
            "--socket" if at + 1 < words.len() => {
                let word = words[at + 1];
                let found = Socket::parse(word)
                    .or_else(|| Socket::parse(&format!("{word}.sock")))
                    .filter(|s| matches!(s, Socket::Console | Socket::Mcp))
                    .ok_or_else(|| format!("--socket {word} is no child socket: console or mcp"))?;
                socket = Some(found);
                at += 2;
            }
            "--for" if at + 1 < words.len() => {
                let word = words[at + 1];
                projects.push(
                    RepoName::new(word).map_err(|_| format!("--for {word} is not owner/name"))?,
                );
                at += 2;
            }
            other => return Err(format!("unknown child argument: {other}")),
        }
    }
    if projects.is_empty() {
        return Err("no --for was given: the child serves only what it is told".to_string());
    }
    let socket = socket.ok_or("no --socket was given: the child binds console or mcp")?;
    Ok((socket, projects))
}

/// The directory the child makes its own under: `$XDG_RUNTIME_DIR` when
/// that is a directory of this user's, else `$TMPDIR`, else `/tmp`
/// (DS4 3.2).
fn child_base(own: u32) -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let dir = PathBuf::from(dir);
        if dir.is_absolute()
            && std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && m.uid() == own)
        {
            return dir;
        }
    }
    if let Some(dir) = std::env::var_os("TMPDIR") {
        let dir = PathBuf::from(dir);
        if dir.is_absolute() {
            return dir;
        }
    }
    PathBuf::from("/tmp")
}

/// The child's own directory: a short name of its own under the base,
/// made 700 so only this account can reach the sockets in it. A name
/// that stands is tried again: the child never opens a door another
/// process made.
fn child_dir(own: u32) -> Result<PathBuf, String> {
    let base = child_base(own);
    for at in 0..1024u32 {
        let dir = base.join(format!("{CHILD_DIR}{:06x}", at));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return Ok(dir),
            Err(why) if why.kind() == ErrorKind::AlreadyExists => continue,
            Err(why) => {
                return Err(format!(
                    "{} takes no child directory: {why}",
                    base.display()
                ))
            }
        }
    }
    Err(format!("{} is full of child directories", base.display()))
}

/// One folder of the child's directory: the folder of one `--for`, with
/// the one socket the child was told to bind, standing in it.
struct Bound {
    folder: PathBuf,
    socket: Socket,
    listener: UnixListener,
}

/// One folder for each `--for` (DS2 3.2), and the one socket named bound
/// in it, 0600. The folder is the child's own inside its own directory:
/// the directory's 700 keeps every other account out, so the staging of
/// `sockets::bind` has nothing here to guard against; the same mode is
/// kept on the file, and the socket is never reachable before it is
/// whole.
fn bind_folders(dir: &Path, projects: &[RepoName], socket: Socket) -> std::io::Result<Vec<Bound>> {
    let mut bound = Vec::new();
    for project in projects {
        let rel =
            tehas_adapter_api::child::socket_folder_for(dir, project, socket).ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("{} is too deep a base for a socket", dir.display()),
                )
            })?;
        let folder = dir.join(rel);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&folder)?;
        let path = folder.join(socket.name());
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        bound.push(Bound {
            folder,
            socket,
            listener,
        });
    }
    Ok(bound)
}

/// What ends a child's serving: its caller's end of stdin closing, the
/// half hour (DS4 3.2), or a listener that cannot accept any more. The caller holds the pipe, so a caller that
/// dies takes its child with it.
#[derive(Debug, PartialEq, Eq)]
enum Over {
    /// The caller's end of the pipe is gone.
    Caller,
    /// The child's own bound is spent.
    Bound,
    /// An accept failed with an error that cannot pass: which, and why.
    Accept(String),
}

/// Wait for the child to end: `read_caller` returns when stdin is done,
/// and the bound is the child's own limit. Both wait on threads of
/// theirs, and the accepting threads tell their end over the same
/// channel: the child ends on the first of them and its process goes
/// with it.
fn wait_over(
    (tx, rx): (mpsc::Sender<Over>, mpsc::Receiver<Over>),
    read_caller: impl FnOnce() + Send + 'static,
    bound: Duration,
) -> Over {
    let caller = tx.clone();
    std::thread::spawn(move || {
        read_caller();
        let _ = caller.send(Over::Caller);
    });
    std::thread::spawn(move || {
        std::thread::sleep(bound);
        let _ = tx.send(Over::Bound);
    });
    rx.recv().unwrap_or(Over::Bound)
}

/// One of the [`host::MAX_LIVE`] places of a child, freed when the
/// connection's thread ends.
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The site one connection is answered from: the child makes one
/// instance per connection, as the service does.
type Make = dyn Fn(&Desk) -> Arc<dyn p::Site> + Send + Sync + 'static;

/// What a child answers its callers' ask and credential ports with: the
/// recorded mint and the child's own credential desk. The child makes
/// these once and every caller thread borrows them.
struct ChildServers {
    mint: Arc<host::CycleMint>,
    cred: Arc<dyn CredentialHost>,
}

/// One connection of a child, seen from the listener: refused on sight
/// if its peer is not the account that started the child (or root
/// beside it, as DS2's F-WIRE has it), answered on a thread of its own
/// else. Nothing of it is read before the peer check.
fn child_accept(
    stream: UnixStream,
    served: &Bound,
    want: &peer::Peer,
    group: &str,
    make: &Arc<Make>,
    servers: &Arc<ChildServers>,
    live: &Arc<AtomicUsize>,
) {
    if let Err(why) = peer::check(&stream, want, group) {
        eprintln!(
            "adapter: {} of {} closed a connection: {why}",
            served.socket.name(),
            served.folder.display()
        );
        return;
    }
    if live.fetch_add(1, Ordering::Relaxed) >= host::MAX_LIVE {
        live.fetch_sub(1, Ordering::Relaxed);
        eprintln!(
            "adapter: {} holds its {} instances; a connection was closed unread",
            served.socket.name(),
            host::MAX_LIVE
        );
        return;
    }
    let socket = served.socket;
    let make = make.clone();
    let live = live.clone();
    let servers = Arc::clone(servers);
    std::thread::spawn(move || {
        let _place = Place(live);
        let desk = Desk::new(RENEW);
        let site = make(&desk);
        // The child answers the credential port from its own desk: the
        // caller signs, the child holds no key (DS4 3.2).
        serve::answer_child(
            stream,
            socket,
            site.as_ref(),
            &desk,
            Some(servers.mint.as_ref()),
            Some(servers.cred.as_ref()),
        );
    });
}

/// Answer the bound sockets of a child, each from its own accepting
/// thread, until the process ends. A thread whose accept fails for good
/// tells `ends` and never ends the process itself: the child's folder has
/// to go first. The one live count is the child's, whatever folder a
/// connection came from (10.9).
fn child_threads(
    cfg: &config::Config,
    bound: Vec<Bound>,
    make: Arc<Make>,
    servers: Arc<ChildServers>,
    ends: &mpsc::Sender<Over>,
) -> Vec<JoinHandle<()>> {
    let live = Arc::new(AtomicUsize::new(0));
    bound
        .into_iter()
        .map(|b| {
            let want = cfg.peer.clone();
            let group = cfg.group_text.clone();
            let make = make.clone();
            let servers = Arc::clone(&servers);
            let live = live.clone();
            let ends = ends.clone();
            std::thread::spawn(move || {
                let result = host::accept_loop(
                    || b.listener.accept().map(|(stream, _)| stream),
                    |stream| child_accept(stream, &b, &want, &group, &make, &servers, &live),
                    host::accept_pause,
                );
                if let Err(e) = result {
                    let _ = ends.send(Over::Accept(format!("{} accept: {e}", b.socket.name())));
                }
            })
        })
        .collect()
}

/// The way out of a child, made from the release's own words as the
/// service's is (10.4): the direct wire of the vetted entry, built from
/// the very pin and entries the table was loaded against, so table and
/// wire can never come apart on two releases. A child names no upstream
/// (DS4 3.3), so this is the only way it has.
fn child_way() -> Result<egress::Way, String> {
    use tehas_core::features::AdapterPin;
    use tehas_core::plugin::vetted;
    let release = &host::Release::SHIPPED;
    let pin = AdapterPin::parse(release.pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = vetted::parse_defaults(release.defaults)
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    let one = vetted::default_adapter(&read, &pin)
        .map_err(|why| format!("the release's adapter entry is held: {why}"))?;
    vetted::default_reach_is_kept(&one.entry)
        .map_err(|why| format!("the default adapter entry of {} is held: {why}", one.plugin))?;
    egress::direct::Direct::from_release(&one.plugin, &pin.commit, release.defaults)
        .map(egress::Way::Direct)
}

/// The record of served calls opened, then the fence: the fence lets
/// the child open nothing by path outside its own folders, so the
/// record the live run names is held open before it, and the fence
/// gives it no rule of its own. A record that will not open is said
/// once and stays off; the child serves on.
fn held_then_fenced(read: &Path, write: &Path) -> Result<confine::Fenced, String> {
    if let Err(why) = tehas_adapter_api::record::hold() {
        eprintln!("live-calls: {why}");
    }
    confine::fence(read, write)
}

/// The child, from its arguments to its end: guards, directory,
/// folders, the one socket, the fence, the runtime under it, the ready
/// line, and the serving. Err is the reason the child stops with, and
/// its directory goes with it either way: the child leaves nothing of
/// itself behind.
fn child_run(words: &[&str]) -> Result<Over, String> {
    child_path(words, child_serving)
}

/// What a fenced child serves its sockets with: the site each
/// connection is answered by, and the ask and credential ports.
type Serving = (Arc<Make>, Arc<ChildServers>);

/// The child's path, its serving made by `serving` under the fence: the
/// arguments, the directory, the folders and the one socket, the record
/// held and the fence up, then `serving`, then the serving until the
/// caller or the bound ends it. `serving` says the ready line or stops
/// the child; the laws give one of fakes and run the rest as the child
/// runs it.
fn child_path(
    words: &[&str],
    serving: impl FnOnce(&config::Config, &Path, &confine::Fenced) -> Result<Serving, String>,
) -> Result<Over, String> {
    let own = rustix::process::geteuid().as_raw();
    // Unknowable words are the caller's mistake, as in the service's
    // own argument rule: usage and 64, before anything is made.
    let (socket, projects) = match parse_child(words) {
        Ok(read) => read,
        Err(why) => {
            eprintln!("tehas-adapter: {why}");
            eprint!("{USAGE}");
            exit(64);
        }
    };
    let dir = child_dir(own)?;
    let cfg = config::child(
        &config::ChildArgs {
            socket,
            projects: projects.clone(),
            dir: dir.clone(),
        },
        own,
    )
    .inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })?;
    let bound = bind_folders(&dir, &projects, socket).map_err(|why| {
        let _ = std::fs::remove_dir_all(&dir);
        format!("the sockets of {} will not bind: {why}", dir.display())
    })?;
    // The fence goes up before any thread, and the runtime opens under
    // it (DS4 3.2): the program's own folder for reading, the child's
    // directory for writing, and nothing else may open after this.
    let read_dir = cfg
        .component
        .parent()
        .ok_or_else(|| "the component sits where no folder can be fenced".to_string())?;
    let fenced = held_then_fenced(read_dir, &dir).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })?;
    let (make, servers) = serving(&cfg, &dir, &fenced).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })?;
    serve_out(&cfg, &dir, bound, (make, servers), || {
        let mut sink = [0u8; 256];
        let stdin = std::io::stdin();
        let mut read = stdin.lock();
        while matches!(read.read(&mut sink), Ok(1..)) {}
    })
}

/// The child's serving, from its bound sockets to its end. The child
/// leaves nothing of itself behind, whichever end came first (DS4 3.2):
/// the directory it made is taken away with it.
fn serve_out(
    cfg: &config::Config,
    dir: &Path,
    bound: Vec<Bound>,
    (make, servers): Serving,
    read_caller: impl FnOnce() + Send + 'static,
) -> Result<Over, String> {
    let ends = mpsc::channel();
    let _threads = child_threads(cfg, bound, make, servers, &ends.0);
    let over = wait_over(ends, read_caller, CHILD_LIMIT);
    take_away(dir)?;
    Ok(over)
}

/// The child's serving, under its fence: the runtime opened, a held
/// component or way refused, the ready line said, and the site, the
/// ask and the credential ports made.
fn child_serving(
    cfg: &config::Config,
    dir: &Path,
    fenced: &confine::Fenced,
) -> Result<Serving, String> {
    let rt = host::Runtime::open(
        &cfg.component,
        "child",
        &[],
        cfg.repo.as_deref(),
        &host::Release::SHIPPED,
    )?;
    // A component or a table of another release is held, and a held
    // child serves nothing: it prints no ready line and stops with the
    // reason (DS4 3.2). Its directory goes with it.
    if let Some(why) = rt.held() {
        return Err(format!("the adapter is held: {why}"));
    }
    let way = child_way().map_err(|why| format!("the adapter is held: {why}"))?;
    // The one line the caller waits on: compiling is done by now, so a
    // caller's bound runs only after it (DS4 3.2).
    let code = tehas_core::out::print(&confine::ready_line(dir, fenced));
    if code != 0 {
        let _ = std::fs::remove_dir_all(dir);
        std::process::exit(code as i32);
    }
    let rt = Arc::new(rt);
    // The child answers the credential port from a desk of its own, the
    // way the service makes one (10.5, tehas-app/tehas-factory#5179):
    // the desk rides the same runtime and the same way out as the site,
    // and takes no `for` (the child is no settings row's host). The
    // child holds no key: the caller's holder signs the host's
    // questions inside each call, and the connection closes when the
    // call ends (DS4 3.2).
    let cred: Arc<dyn CredentialHost> = Arc::new(host::CredentialDesk::new(
        Arc::clone(&rt),
        Some(way.clone()),
        cfg.settings_row,
    ));
    let make: Arc<Make> = Arc::new(move |desk: &Desk| -> Arc<dyn p::Site> {
        match host::instance(&rt, desk, Some(way.clone())) {
            Ok(adapter) => Arc::new(adapter) as Arc<dyn p::Site>,
            Err(why) => Arc::new(Unreached {
                why: format!("the adapter is held: {why}"),
            }) as Arc<dyn p::Site>,
        }
    });
    // The child has no upstream, so its mint port answers as a host with
    // none does (DS4 3.2, 3.3).
    let mint = Arc::new(host::CycleMint::new(None, cfg.repo.clone()));
    Ok((make, Arc::new(ChildServers { mint, cred })))
}

/// Takes the child's own directory away. One that is not there is gone
/// already; any other failure leaves it standing, and Err names it.
fn take_away(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(why) if why.kind() != ErrorKind::NotFound => {
            Err(format!("the child's folder {} stays: {why}", dir.display()))
        }
        _ => Ok(()),
    }
}

/// The child host, from its arguments to its exit (DS4 3.2).
fn child(words: &[&str]) -> ! {
    let own = rustix::process::geteuid().as_raw();
    let names = tehas_adapter_api::child::setting_names();
    if let Some(why) = refusal(own, !names.is_empty()) {
        let told = if names.is_empty() {
            String::new()
        } else {
            format!(": {}", names.join(", "))
        };
        eprintln!("tehas-adapter: {why}{told}");
        exit(64);
    }
    let (status, why) = ended(child_run(words));
    if let Some(why) = why {
        // Its caller reads out of the status whether the folder is gone, so
        // a reason that nobody can take must not end the child with another:
        // eprintln! panics there, which is 101.
        let _ = writeln!(std::io::stderr(), "tehas-adapter: {why}");
    }
    exit(status)
}

/// The exit status of a child that ended so, and what it says of it.
fn ended(ran: Result<Over, String>) -> (i32, Option<String>) {
    match ran {
        Ok(Over::Caller | Over::Bound) => (0, None),
        Ok(Over::Accept(why)) => (tehas_adapter_api::child::ENDED_ITSELF, Some(why)),
        Err(why) => (78, Some(why)),
    }
}

#[cfg(test)]
mod child_tests;
