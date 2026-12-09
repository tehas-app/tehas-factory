//! The gate's edges: the wire a built request goes out on, the keys it
//! takes a credential from, and the record of each request. The adapter
//! host (spec 10.5) implements the wire over its egress connection and the
//! keys over core's socket; the tests implement both in memory.

use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime};

use tehas_ports::{Sent, Token};
use url::Url;

use crate::bindings::tehas::adapter::http::Rule;

/// A request the gate built, ready for the wire. Its `Debug` names no
/// credential, and the URL holds the query, so neither is ever logged.
pub struct Outgoing<'a> {
    /// The granted origin's id.
    pub origin: &'a str,
    pub method: &'a str,
    pub url: &'a Url,
    /// The adapter's headers, each on the allow-list.
    pub headers: &'a [(String, String)],
    /// Attached by the wire as `Authorization: Bearer`, never logged.
    pub credential: Option<&'a Token>,
    pub body: Option<&'a [u8]>,
    /// When the wire stops waiting.
    pub deadline: Instant,
    /// The most bytes of the answer's body the wire reads.
    pub answer: u32,
}

/// What came back on the wire.
pub struct Incoming {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address the wire connected to.
    pub peer: Option<IpAddr>,
}

/// Why the wire has no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The deadline passed.
    Timeout(Sent),
    /// No connection, or it broke.
    Unavailable(Sent),
    /// The body passed `Outgoing::answer`.
    TooLarge,
}

/// The way out: the egress connection of the adapter host.
pub trait Wire {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault>;
}

/// Where the gate takes the factory's credential from: core, over the
/// caller's socket, for the port call in flight.
pub trait Keys {
    /// The factory's token for the port call `call`, minted for it; None
    /// when core has none to give. `by` is when the request it goes with
    /// must leave: a renewal waits no longer than that.
    fn factory(&mut self, call: &str, by: Instant) -> Option<Token>;
    /// Whether `bytes` hold a secret the host keeps, other than the tokens
    /// the gate holds itself.
    fn secret_in(&self, bytes: &[u8]) -> bool;
    /// Whether the keys keep the call's token themselves and watch for
    /// it: the gate then asks them at each hop and holds no copy, so no
    /// token outlives its call in the gate.
    fn keeps(&self) -> bool {
        false
    }
}

/// What became of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// It went out, and an answer came.
    Answered,
    /// The gate refused it before its first byte.
    Refused(Rule),
    /// It went out, and the gate refused its answer or the next hop: the
    /// adapter was told `refused-after-send`.
    RefusedAfterSend(Rule),
    /// The gate let it go and the wire failed.
    Failed(Fault),
    /// It was not sent: the deadline, the credential, the paging limit,
    /// the budget, or the first request past the pass's unsent requests
    /// (`Limits::unsent`).
    Held,
}

/// The record of one request (spec 10.3): never its query, a header value,
/// a body or a credential.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub at: SystemTime,
    pub plugin: String,
    pub instance: String,
    /// The port method it served; empty with no call in flight.
    pub call: String,
    /// The destination id the adapter named.
    pub origin: String,
    pub method: String,
    /// The path, encoded, without its query; the template where the path
    /// was not built.
    pub path: String,
    pub peer: Option<IpAddr>,
    pub decision: Decision,
    pub status: Option<u16>,
    pub sent: u64,
    pub got: u64,
    pub took: Duration,
}
