//! The five sockets, one per caller, and their fixed port sets (plugin
//! spec 10.5: "One socket per caller, no confused deputy"). Callers are
//! separated by socket path; each socket serves a fixed set of port
//! methods, so a program that uses only its own socket, such as the MCP
//! server or the plugin gate, can't be made to act with another caller's
//! ports. The caller's text inside a frame names only the ledger pool: it
//! never decides a port set. The socket does.
//!
//! The sockets live in `/var/lib/tehas/<id>/sock`, a directory the
//! instance's bootstrap made for the adapter's user with the instance's
//! group and mode 2750. Each socket file is created 0660, so only the
//! login user, the holder of that group, can connect; the operator's user
//! holds no such group and reaches none of them. A stale socket from a
//! run that did not clean up is unlinked at start.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The five socket files, by name, in the order the host binds them.
pub const NAMES: [&str; 5] = [
    "dispatch.sock",
    "cycle.sock",
    "console.sock",
    "mcp.sock",
    "plugin-gate.sock",
];

/// One caller's socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Socket {
    /// The dispatcher: reads and writes.
    Dispatch,
    /// The cycle supervisor: reads and writes.
    Cycle,
    /// The console, which serves the commands and the plugins' code host:
    /// reads and writes.
    Console,
    /// The MCP server: reads only.
    Mcp,
    /// The plugin gate: identity and access only.
    PluginGate,
}

/// A handle the world exports, named by the handle it makes (10.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// The site itself: `realms`, `meter`, `mark-name`, `marker-text`,
    /// `until`.
    Site,
    /// The tickets read handle.
    Tickets,
    /// The tickets write handle.
    TicketWrites,
    /// The blueprints read handle.
    Blueprints,
    /// The blueprints write handle.
    BlueprintWrites,
    /// The code host read handle.
    CodeHost,
    /// The code host write handle.
    CodeHostWrites,
    /// Identity of the realm.
    Identity,
    /// The joined reads.
    Board,
}

impl Port {
    /// The port a call frame's word names, or nothing when no port is that
    /// name: a port that does not exist answers `Refused(Unsupported)`,
    /// while one the socket does not serve answers `Forbidden`.
    pub fn parse(word: &str) -> Option<Port> {
        Some(match word {
            "site" => Port::Site,
            "tickets" => Port::Tickets,
            "ticket-writes" => Port::TicketWrites,
            "blueprints" => Port::Blueprints,
            "blueprint-writes" => Port::BlueprintWrites,
            "code-host" => Port::CodeHost,
            "code-host-writes" => Port::CodeHostWrites,
            "identity" => Port::Identity,
            "board" => Port::Board,
            _ => return None,
        })
    }

    /// The port's word, as the table's rows name it.
    pub fn name(self) -> &'static str {
        match self {
            Port::Site => "site",
            Port::Tickets => "tickets",
            Port::TicketWrites => "ticket-writes",
            Port::Blueprints => "blueprints",
            Port::BlueprintWrites => "blueprint-writes",
            Port::CodeHost => "code-host",
            Port::CodeHostWrites => "code-host-writes",
            Port::Identity => "identity",
            Port::Board => "board",
        }
    }
}

impl Socket {
    /// The socket the file `name` is, or nothing.
    pub fn parse(name: &str) -> Option<Socket> {
        Some(match name {
            "dispatch.sock" => Socket::Dispatch,
            "cycle.sock" => Socket::Cycle,
            "console.sock" => Socket::Console,
            "mcp.sock" => Socket::Mcp,
            "plugin-gate.sock" => Socket::PluginGate,
            _ => return None,
        })
    }

    /// The socket's file name.
    pub fn name(self) -> &'static str {
        match self {
            Socket::Dispatch => "dispatch.sock",
            Socket::Cycle => "cycle.sock",
            Socket::Console => "console.sock",
            Socket::Mcp => "mcp.sock",
            Socket::PluginGate => "plugin-gate.sock",
        }
    }
}

/// The port set of one socket, the table of 10.5 as code. `dispatch`,
/// `cycle` and `console` take every handle the world exports. `mcp` is
/// reads only: no ticket-writes, no blueprint-writes, no code-host-writes.
/// `plugin-gate` is identity and access only: `identity` plus the pure
/// site methods. `board` stays off the gate's set until a call needs it
/// (the host answers `board` by the ports' default join over handles the
/// gate holds none of).
pub fn serves(socket: Socket, port: Port) -> bool {
    match socket {
        Socket::Dispatch | Socket::Cycle | Socket::Console => true,
        Socket::Mcp => !matches!(
            port,
            Port::TicketWrites | Port::BlueprintWrites | Port::CodeHostWrites
        ),
        Socket::PluginGate => matches!(port, Port::Site | Port::Identity),
    }
}

/// The listeners of the five sockets, in [`NAMES`]' order.
pub struct Listeners {
    bound: Vec<(Socket, std::os::unix::net::UnixListener)>,
}

impl Listeners {
    /// The socket the listener at this index is.
    pub fn socket(&self, at: usize) -> Socket {
        self.bound[at].0
    }

    /// The listener to accept on.
    pub fn listener(&self, at: usize) -> &std::os::unix::net::UnixListener {
        &self.bound[at].1
    }

    /// Each socket with its listener, for a host that accepts on each
    /// from a thread of its own.
    pub fn into_bound(self) -> Vec<(Socket, std::os::unix::net::UnixListener)> {
        self.bound
    }
}

/// Binds the five sockets in `dir`, unlinking a stale one first. Each file
/// is made 0660, owner the adapter's user and, through the setgid bit of
/// the directory bootstrap made (2750), the instance's group.
pub fn bind(dir: &Path) -> io::Result<Listeners> {
    let mut bound = Vec::with_capacity(NAMES.len());
    for socket in [
        Socket::Dispatch,
        Socket::Cycle,
        Socket::Console,
        Socket::Mcp,
        Socket::PluginGate,
    ] {
        let path: PathBuf = dir.join(socket.name());
        if path.exists() {
            // A socket another live host answers is not ours to unlink:
            // only a file whose process is gone is stale.
            if std::os::unix::net::UnixStream::connect(&path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("a live host answers {}", path.display()),
                ));
            }
            std::fs::remove_file(&path)?;
        }
        let listener = std::os::unix::net::UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o660))?;
        bound.push((socket, listener));
    }
    Ok(Listeners { bound })
}
