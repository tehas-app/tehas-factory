//! The lender of the upstream path (plugin spec 10.4, tehas-factory
//! #4421 G1). With `TEHAS_ADAPTER_UPSTREAM` naming an https upstream,
//! every port call of the socket carries that socket's permission bound
//! and the addresses the factory resolved for the upstream's name, and
//! lends no token: on that path no token is minted and none crosses the
//! socket, and a call the host cannot address is held, never sent. The
//! mint's narrowing and this bound read one table: `Caller::permissions`
//! lives here, beside the stamp, because the MCP server and the plugin
//! gate may take this crate and may not take the mint's own (ops).
//! The resolver is the factory's own: it is asked per call, never
//! cached, and its answer is kept to the host's reader's caps before it
//! leaves ([`crate::serve`]'s own rules), so an answer past them caps
//! rather than refuses. A resolver that fails, or answers nothing,
//! leaves the call no address, which the host holds as
//! `upstream address missing`: there is no fallback to the direct path.

use std::fmt;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tehas_ports as p;

use crate::http::wire::unservable;
use crate::site::Lender;
use crate::sockets::Socket;

/// Who asks: the narrowing a token is minted with, and the permission
/// bound the caller's socket stamps on every port call (#3338, 10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// The dispatcher, the cycle supervisor and the console: the host's own
    /// token, the one the gh shim hands on. TEHAS_REPO with the app manifest's
    /// permissions (`setup::manifest`), written and read.
    Writer,
    /// A cycle's container, a planning turn's and a dev session's: TEHAS_REPO
    /// with what a cycle writes. It reads issues and never writes them or
    /// their labels. On a read-only instance it writes nothing: the
    /// container's gh and git configuration stop the writes a cycle means to
    /// make, and the token stops any other request made with it.
    Cycle,
    /// The plugin gate's access questions, identity and access only (spec
    /// 10.5): whether the repository is public and a collaborator's
    /// permission, which GitHub answers under Metadata read.
    Access,
    /// The update's read of tehas's own releases: TEHAS_RELEASE_REPO, its
    /// contents read and nothing written.
    Release,
    /// The adapter's reads for the plugin gate alone, lent to the adapter
    /// host with each port call (spec 10.4): TEHAS_REPO's contents, issues
    /// and pull requests read, nothing written. The MCP server and the
    /// other callers lend none.
    AdapterRead,
}

/// The host's own token's permissions, and so the app's: its manifest asks
/// for these (`setup::manifest`), and the token for no more.
const WRITER: &[(&str, &str)] = &[
    ("contents", "write"),
    ("issues", "write"),
    ("pull_requests", "write"),
    ("metadata", "read"),
    ("actions", "read"),
    ("checks", "read"),
    ("statuses", "write"),
];
const CYCLE: &[(&str, &str)] = &[
    ("contents", "write"),
    ("pull_requests", "write"),
    ("issues", "read"),
];
const CYCLE_READ_ONLY: &[(&str, &str)] = &[
    ("contents", "read"),
    ("pull_requests", "read"),
    ("issues", "read"),
];
const ACCESS: &[(&str, &str)] = &[("metadata", "read")];
const RELEASE: &[(&str, &str)] = &[("contents", "read")];
const ADAPTER_READ: &[(&str, &str)] = &[
    ("contents", "read"),
    ("issues", "read"),
    ("pull_requests", "read"),
];

impl Caller {
    /// The caller's permissions; `read_only` is the instance's setting, which
    /// only the cycle's token follows.
    pub fn permissions(self, read_only: bool) -> &'static [(&'static str, &'static str)] {
        match self {
            Caller::Writer => WRITER,
            Caller::Cycle if read_only => CYCLE_READ_ONLY,
            Caller::Cycle => CYCLE,
            Caller::Access => ACCESS,
            Caller::Release => RELEASE,
            Caller::AdapterRead => ADAPTER_READ,
        }
    }
}

/// The caller whose bound the socket's port calls carry: writes for the
/// three writer sockets, reads for the two that serve none (10.5). The
/// table is the mint's own: a socket can never stamp more than its
/// caller may be minted.
fn caller_of(socket: Socket) -> Caller {
    match socket {
        Socket::Dispatch | Socket::Cycle | Socket::Console => Caller::Writer,
        Socket::Mcp | Socket::PluginGate => Caller::AdapterRead,
    }
}

/// The bound `socket` stamps: its caller's permissions, as the pairs the
/// host reads them in. The bound never follows the instance's read-only
/// setting: the stamping callers are the writers and the readers, whose
/// tables it does not touch.
pub fn bound(socket: Socket) -> Vec<(String, String)> {
    caller_of(socket)
        .permissions(false)
        .iter()
        .map(|(name, level)| (name.to_string(), level.to_string()))
        .collect()
}

/// The setting naming the upstream, as the host's own client reads it.
const UPSTREAM: &str = "TEHAS_ADAPTER_UPSTREAM";
/// The setting's word for no upstream.
const DIRECT: &str = "direct";
/// The port of an upstream whose setting names none.
const HTTPS_PORT: u16 = 443;
/// The most addresses of one name: the host's own reader's cap, kept
/// here so an answer is capped and never refused as unreadable.
const ADDRESSES: usize = 16;
/// The longest a call waits on its resolver: past it the answer is
/// none, and the host holds the call for want of an address.
const RESOLVE_WAIT: Duration = Duration::from_secs(5);

/// Where the upstream's addresses come from: the system resolver on a
/// host, and a law's own fake in the laws. Asked per call, kept by no
/// one: the next call asks again.
type Resolve = Arc<dyn Fn(&str) -> Vec<IpAddr> + Send + Sync>;

/// The lender of the upstream path: it lends no token (10.4: the
/// upstream mints what it mints, and until that port lands, nothing),
/// stamps the socket's bound, and gives the upstream's resolved
/// addresses under the name the host's client dials them by. Its
/// `Debug` names the socket and the host: there is no token to name.
pub struct Stamped {
    socket: Socket,
    /// The upstream's host name, None where the setting names an
    /// upstream whose name does not read: the path stays the upstream
    /// path, and every call is held for want of an address.
    host: Option<String>,
    resolve: Resolve,
}

impl Stamped {
    /// The lender for `socket` on the upstream path, over the settings
    /// `lookup` gives: None on the direct path, where the caller lends
    /// as it does today. The name is read once here; the resolver is
    /// asked at every call.
    pub fn of(socket: Socket, lookup: &dyn Fn(&str) -> Option<String>) -> Option<Stamped> {
        let url = lookup(UPSTREAM).unwrap_or_default();
        if !names_upstream(&url) {
            return None;
        }
        let (host, port) = authority(&url);
        let resolve: Resolve = Arc::new(move |name| resolve_all(name, port));
        Some(Stamped {
            socket,
            host,
            resolve,
        })
    }

    /// As [`Stamped::of`] over a given name and resolver: what the laws
    /// stamp, with no system resolver and no settings behind it.
    pub fn upstream(
        socket: Socket,
        host: &str,
        resolve: impl Fn(&str) -> Vec<IpAddr> + Send + Sync + 'static,
    ) -> Stamped {
        Stamped {
            socket,
            host: Some(host.to_string()),
            resolve: Arc::new(resolve),
        }
    }

    /// The upstream's host name, as the setting gives it: None where no
    /// name reads.
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// One resolver's answer, kept to the host's reader's caps: each
    /// address in its canonical form, none unspecified, multicast or
    /// broadcast, at most [`ADDRESSES`] in the resolver's own order. A
    /// resolver that outlives the wait is left to its own end: the call
    /// does not wait on it, and answers with no address.
    fn answer(&self) -> Vec<IpAddr> {
        let host = match &self.host {
            Some(host) => host.clone(),
            None => return Vec::new(),
        };
        let resolve = self.resolve.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(resolve(&host));
        });
        match rx.recv_timeout(RESOLVE_WAIT) {
            Ok(answer) => answer
                .into_iter()
                .map(|a| a.to_canonical())
                .filter(|a| !unservable(*a))
                .take(ADDRESSES)
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

impl fmt::Debug for Stamped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stamped")
            .field("socket", &self.socket)
            .field("host", &self.host)
            .finish()
    }
}

impl Lender for Stamped {
    fn lend(&self) -> Option<p::Token> {
        None
    }

    fn bound(&self) -> Option<Vec<(String, String)>> {
        Some(bound(self.socket))
    }

    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        let host = match self.host() {
            Some(host) => host.to_string(),
            None => return Vec::new(),
        };
        let answer = self.answer();
        if answer.is_empty() {
            return Vec::new();
        }
        vec![(host, answer)]
    }
}

/// The stamping lender of `socket` on the upstream path, as the
/// settings `lookup` name it: None on the direct path, where the
/// program keeps the lender it keeps today.
pub fn lender(socket: Socket, lookup: &dyn Fn(&str) -> Option<String>) -> Option<Arc<dyn Lender>> {
    Stamped::of(socket, lookup).map(|keys| Arc::new(keys) as Arc<dyn Lender>)
}

/// Whether `url` names an upstream: set, not empty and not the word
/// its rule holds for none. A name that will not read is still an
/// upstream named: the path is the upstream path, and its calls are
/// held, never taken direct.
pub fn names_upstream(url: &str) -> bool {
    !url.is_empty() && url != DIRECT
}

/// The host and port of an upstream setting: `https://`, a name the
/// shared rule takes and no address, and a port of 1 to 65535, 443
/// where none is named. No path, not even `/`, no query, fragment or
/// user. None is no name: the setting was taken by the load's rule, and
/// a unit that carries a different word from it still speaks the
/// upstream path, with nothing resolved.
fn authority(url: &str) -> (Option<String>, u16) {
    let rest = match url.strip_prefix("https://") {
        Some(rest) => rest,
        None => return (None, HTTPS_PORT),
    };
    if rest
        .bytes()
        .any(|b| matches!(b, b'/' | b'?' | b'#' | b'@' | b'[' | b']'))
    {
        return (None, HTTPS_PORT);
    }
    let (name, port) = match rest.split_once(':') {
        Some((name, text)) => match port_of(text) {
            Some(port) => (name, port),
            None => return (None, HTTPS_PORT),
        },
        None => (rest, HTTPS_PORT),
    };
    if !crate::http::wire::dns_name(name) {
        return (None, HTTPS_PORT);
    }
    (Some(name.to_string()), port)
}

/// A port as the setting writes it: digits only, 1 to 65535, no sign
/// and no leading zero. None is no port: a name with a port that does
/// not read names no upstream to resolve.
fn port_of(text: &str) -> Option<u16> {
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    let single_or_plain = text.len() == 1 || !text.starts_with('0');
    if text.is_empty() || !digits || !single_or_plain {
        return None;
    }
    text.parse().ok().filter(|p: &u16| *p >= 1)
}

/// The system's resolver, as the call asks it: every address it gives
/// for `host`, in its order; no address at all when it fails or answers
/// nothing. The name was taken by [`authority`] alone.
fn resolve_all(host: &str, port: u16) -> Vec<IpAddr> {
    (host.to_string(), port)
        .to_socket_addrs()
        .map(|addrs| addrs.map(|a| a.ip()).collect())
        .unwrap_or_default()
}
