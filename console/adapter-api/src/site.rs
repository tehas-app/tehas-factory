//! The caller's `tehas_ports::Site` over the adapter host's local socket
//! (10.6): the dispatcher, the cycle supervisor, the console, the MCP
//! server and the plugin gate take their ports here, from the operator's
//! adapter, and from nowhere else (tehas-factory #3325). The site opens its
//! handles with `open` calls on the caller's own socket, and every handle
//! method is one `call` frame naming its port and method: the socket's
//! table decides the port set, never the frame text (10.2, 10.5). What
//! the host does not answer yet answers as the ports' own refusals, never
//! as a fall-through to any other source (hard rule 2), and a view
//! made by `Site::until` stops its handles unsent at or past its time, as
//! the ports' deadline law says every handle of the view answers.

use std::num::{NonZeroU32, NonZeroU64};
use std::path::Path;
use std::sync::{Arc, Mutex};

use tehas_ports as p;

use crate::caller::{Connection, Down, End};
use crate::frame::Item as Wire;
use crate::sockets::{self, Port, Socket};

/// The shared half of one site: the connection the calls ride, the socket
/// whose table this caller is held to, the meter the site keeps, and the
/// realms the host gave at the start.
struct Inner {
    socket: Socket,
    conn: Mutex<Connection>,
    meter: Mutex<Vec<p::MeterRow>>,
    realms: Vec<p::Realm>,
}

/// One view: the shared connection and the deadline `Site::until` set.
struct SiteView {
    inner: Arc<Inner>,
    until: Option<p::At>,
}

impl SiteView {
    /// One `call` frame out and its `end` back, metered by caller, port
    /// and pool. The caller mints no tokens while the keyring stays
    /// core's (10.4): the host's renewal question is answered refused,
    /// and the call ends `SignedOut` (10.2), never with a request sent
    /// again behind a stale handle.
    fn call(
        &self,
        port: Port,
        method: &str,
        args: Vec<(String, Wire)>,
        caller: p::Caller,
        pool: p::Pool,
    ) -> p::Got<Wire> {
        self.count(caller, port, pool);
        let mut conn = self
            .inner
            .conn
            .lock()
            .expect("one lock per connection, never held across a wait it outlives");
        let mut refused = |_id: u64| None;
        match conn.call(port, method, args, self.until, self.until, &mut refused) {
            Ok(End::Answer(item)) => Ok(item),
            Ok(End::Outcome(outcome, _cause)) => Err(outcome),
            Err(outcome) => Err(outcome),
        }
    }

    /// The site's own meter: one line per caller, port and pool (10.5).
    fn count(&self, caller: p::Caller, port: Port, pool: p::Pool) {
        let name = port_name(port);
        let mut rows = self
            .inner
            .meter
            .lock()
            .expect("one lock, never across a wait");
        if let Some(row) = rows
            .iter_mut()
            .find(|r| r.caller == caller && r.port == name && r.pool == pool)
        {
            row.calls += 1;
            return;
        }
        rows.push(p::MeterRow::new(caller, name, pool));
    }
}

/// The meter's name of a port handle: the reads and their writes share
/// the ports' one name.
fn port_name(port: Port) -> p::PortName {
    match port {
        Port::Tickets | Port::TicketWrites => p::PortName::Tickets,
        Port::Blueprints | Port::BlueprintWrites => p::PortName::Blueprints,
        Port::CodeHost | Port::CodeHostWrites => p::PortName::CodeHost,
        Port::Identity => p::PortName::Identity,
        Port::Board => p::PortName::Board,
        Port::Site => p::PortName::Unknown,
    }
}

/// What an actor of the `open` frame is called: the one word, as the
/// world's crossing words it; the scope and keys cross with the world's
/// records.
fn actor_word(by: &p::Actor) -> &'static str {
    match by {
        p::Actor::Ours(_) => "ours",
        p::Actor::Person(_) => "person",
        p::Actor::Operator => "operator",
        p::Actor::Deploy(_) => "deploy",
        p::Actor::Given(_) => "given",
        p::Actor::Anonymous => "anonymous",
    }
}

/// One caller's site over the adapter host's socket: what the programs
/// take their ports from.
pub struct AdapterSite {
    view: Arc<SiteView>,
}

impl AdapterSite {
    /// Connect to `socket` in `sock_dir` and ask the site its realms
    /// (10.6): no listener, a silent host or a realm answer that does not
    /// read is the `Down` a caller answers with exit 78 before any write
    /// (hard rule 2). The realm question is the only call before the
    /// command's own work begins.
    pub fn connect(sock_dir: &Path, socket: Socket) -> Result<AdapterSite, Down> {
        // The realm question is the preflight, asked on the bare
        // connection before any handle opens and before the command
        // writes: a host that is down, silent or unreadable stops the
        // command with 78 (hard rule 2), and never leaves a half-built
        // site over a broken socket.
        let mut conn = Connection::connect(sock_dir, socket)?;
        let mut refused = |_id: u64| None;
        let realms = match conn.call(Port::Site, "realms", Vec::new(), None, None, &mut refused) {
            Ok(End::Answer(Wire::List(items))) => {
                let mut realms = Vec::new();
                for item in items {
                    let word = item.text().ok_or_else(|| Down {
                        why: "the adapter host's realm answer does not read".to_string(),
                    })?;
                    realms.push(realm_word(word).ok_or_else(|| Down {
                        why: format!(
                            "the adapter host named the realm {word:?}, which is no realm"
                        ),
                    })?);
                }
                if realms.is_empty() {
                    return Err(Down {
                        why: "the adapter host serves no realm".to_string(),
                    });
                }
                realms
            }
            Ok(End::Answer(_)) => {
                return Err(Down {
                    why: "the adapter host's realm answer does not read".to_string(),
                })
            }
            Ok(End::Outcome(outcome, _)) | Err(outcome) => {
                return Err(Down {
                    why: format!(
                        "the adapter host refused the realm question: {}",
                        outcome.line()
                    ),
                })
            }
        };
        Ok(AdapterSite {
            view: Arc::new(SiteView {
                inner: Arc::new(Inner {
                    socket,
                    conn: Mutex::new(conn),
                    meter: Mutex::new(Vec::new()),
                    realms,
                }),
                until: None,
            }),
        })
    }

    /// One `open` call for a handle: the table of 10.5 is mirrored here
    /// so a caller is never made to ask with another caller's ports, and
    /// the host decides it a second time from the socket alone.
    fn open(&self, port: Port, by: &p::Actor, caller: p::Caller, pool: p::Pool) -> p::Got<u64> {
        if !sockets::serves(self.view.inner.socket, port) {
            // The port exists and this socket does not serve it: the
            // honest word, with no request (10.5).
            return Err(p::Outcome::Forbidden);
        }
        let args = vec![
            ("by".to_string(), Wire::Text(actor_word(by).to_string())),
            (
                "caller".to_string(),
                Wire::Text(caller.as_str().to_string()),
            ),
        ];
        match self.view.call(port, "open", args, caller, pool) {
            Ok(Wire::Int(n)) if n >= 0 => Ok(n as u64),
            // The host answers an open with a handle number; any other
            // typed answer is no handle (10.2), read as unread.
            Ok(_) => Err(p::Outcome::Unread(p::Unread::Inconsistent)),
            Err(outcome) => Err(outcome),
        }
    }
}

/// The realm of the host's word, or nothing for a word that is no realm.
fn realm_word(word: &str) -> Option<p::Realm> {
    Some(match word {
        "code-host" => p::Realm::CodeHost,
        "issues" => p::Realm::Issues,
        "tickets" => p::Realm::Tickets,
        _ => return None,
    })
}

impl p::Site for AdapterSite {
    fn realms(&self) -> &[p::Realm] {
        &self.view.inner.realms
    }

    fn tickets(&self, by: &p::Actor, caller: p::Caller) -> p::Got<Box<dyn p::Tickets + Send>> {
        let handle = self.open(Port::Tickets, by, caller, p::Pool::Calls)?;
        Ok(Box::new(TicketsHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn ticket_writes(
        &self,
        by: &p::Actor,
        caller: p::Caller,
    ) -> p::Got<Box<dyn p::TicketWrites + Send>> {
        let handle = self.open(Port::TicketWrites, by, caller, p::Pool::Writes)?;
        Ok(Box::new(TicketWritesHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn blueprints(
        &self,
        by: &p::Actor,
        caller: p::Caller,
    ) -> p::Got<Box<dyn p::Blueprints + Send>> {
        let handle = self.open(Port::Blueprints, by, caller, p::Pool::Calls)?;
        Ok(Box::new(BlueprintsHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn blueprint_writes(
        &self,
        by: &p::Actor,
        caller: p::Caller,
    ) -> p::Got<Box<dyn p::BlueprintWrites + Send>> {
        let handle = self.open(Port::BlueprintWrites, by, caller, p::Pool::Writes)?;
        Ok(Box::new(BlueprintWritesHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn code_host(&self, by: &p::Actor, caller: p::Caller) -> p::Got<Box<dyn p::CodeHost + Send>> {
        let handle = self.open(Port::CodeHost, by, caller, p::Pool::Calls)?;
        Ok(Box::new(CodeHostHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn code_host_writes(
        &self,
        by: &p::Actor,
        caller: p::Caller,
    ) -> p::Got<Box<dyn p::CodeHostWrites + Send>> {
        let handle = self.open(Port::CodeHostWrites, by, caller, p::Pool::Writes)?;
        Ok(Box::new(CodeHostWritesHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn identity(&self, by: &p::Actor, caller: p::Caller) -> p::Got<Box<dyn p::Identity + Send>> {
        let handle = self.open(Port::Identity, by, caller, p::Pool::Calls)?;
        Ok(Box::new(IdentityHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn board(&self, by: &p::Actor, caller: p::Caller) -> p::Got<Box<dyn p::Board + Send>> {
        let handle = self.open(Port::Board, by, caller, p::Pool::Calls)?;
        Ok(Box::new(BoardHandle {
            view: self.view.clone(),
            caller,
            handle,
        }))
    }

    fn meter(&self) -> Vec<p::MeterRow> {
        self.inner()
            .meter
            .lock()
            .expect("one lock, never across a wait")
            .clone()
    }

    fn mark_name(&self, _mark: &p::Mark) -> String {
        // The site's word alone, asked of the host: a name this copy does
        // not know names as "", and is never written (10.2).
        match self.view.call(
            Port::Site,
            "mark-name",
            Vec::new(),
            p::Caller::new("site"),
            p::Pool::Calls,
        ) {
            Ok(Wire::Text(word)) => word,
            _ => String::new(),
        }
    }

    fn marker_text(&self, _marker: &p::Marker) -> String {
        match self.view.call(
            Port::Site,
            "marker-text",
            Vec::new(),
            p::Caller::new("site"),
            p::Pool::Calls,
        ) {
            Ok(Wire::Text(word)) => word,
            _ => String::new(),
        }
    }

    fn until(&self, until: p::At) -> Arc<dyn p::Site> {
        // A view of a view keeps the earlier of the two deadlines.
        let until = match self.view.until {
            Some(prev) if prev.secs() <= until.secs() => prev,
            _ => until,
        };
        Arc::new(AdapterSite {
            view: Arc::new(SiteView {
                inner: self.view.inner.clone(),
                until: Some(until),
            }),
        })
    }
}

impl AdapterSite {
    fn inner(&self) -> &Inner {
        &self.view.inner
    }
}

/// What every handle shares: the view its calls ride, the caller name
/// they are metered under, and the port words their frames name.
trait Shared {
    fn view(&self) -> &SiteView;
    fn caller(&self) -> p::Caller;
    fn port(&self) -> Port;
    fn handle(&self) -> u64;
    fn pool(&self) -> p::Pool;

    /// One call frame for `method` on this handle's port, naming the
    /// handle. The answer is the host's: typed answers cross with the
    /// world's records, and outcomes cross whole (5.4).
    fn call(&self, method: &str, args: Vec<(String, Wire)>) -> p::Got<Wire> {
        let mut args = args;
        args.push(("handle".to_string(), Wire::Int(self.handle() as i64)));
        self.view()
            .call(self.port(), method, args, self.caller(), self.pool())
    }

    /// The answer that does not cross yet is unread, never a value and
    /// never an allow (5.4, the ports' fail-closed rule).
    fn uncrossed(&self) -> p::Outcome {
        p::Outcome::Unread(p::Unread::Inconsistent)
    }
}

/// One `Tickets` handle of `Tickets` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct TicketsHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for TicketsHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::Tickets
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Calls
    }
}

impl p::Tickets for TicketsHandle {
    fn ticket(
        &mut self,
        _key: &p::TicketKey,
        _depth: p::Depth,
        _history: Option<p::Window>,
    ) -> p::Got<p::Ticket> {
        self.call("ticket", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn what_is(&mut self, _number: NonZeroU64) -> p::Got<p::Item> {
        self.call("what-is", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn what_are(&mut self, numbers: &[NonZeroU64]) -> Vec<(NonZeroU64, p::Got<p::Item>)> {
        numbers
            .iter()
            .map(|key| {
                (
                    *key,
                    self.call("what-are", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn list(&mut self, _filter: &p::Filter, _bound: p::Bound) -> p::Got<p::Whole<p::TicketDigest>> {
        self.call("list", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recent(
        &mut self,
        _filter: &p::Filter,
        _first: NonZeroU32,
    ) -> p::Got<p::Took<p::TicketDigest>> {
        self.call("recent", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recently_closed(&mut self, _first: NonZeroU32) -> p::Got<p::Took<p::ClosedTicket>> {
        self.call("recently-closed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn count(&mut self, _filter: &p::Filter) -> p::Got<u64> {
        self.call("count", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn several(&mut self, keys: &[p::TicketKey]) -> Vec<(p::TicketKey, p::Got<p::TicketDigest>)> {
        keys.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("several", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn several_with_closers(
        &mut self,
        keys: &[p::TicketKey],
    ) -> Vec<(p::TicketKey, p::Got<p::WithCloser>)> {
        keys.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("several-with-closers", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn history(
        &mut self,
        _key: &p::TicketKey,
        _window: p::Window,
        _only: Option<&[p::HappenedKind]>,
    ) -> p::Got<p::Took<p::TicketEvent>> {
        self.call("history", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn notes(&mut self, _key: &p::TicketKey, _window: p::Window) -> p::Got<p::Took<p::Comment>> {
        self.call("notes", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn note_edits(&mut self, _id: &p::CommentId, _bound: p::Bound) -> p::Got<p::Whole<p::Edit>> {
        self.call("note-edits", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn blockers(&mut self, _key: &p::TicketKey) -> p::Got<p::Whole<p::Blocker>> {
        self.call("blockers", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn parts(&mut self, _key: &p::TicketKey) -> p::Got<p::Whole<p::Part>> {
        self.call("parts", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn closed_since(
        &mut self,
        _filter: &p::Filter,
        _since: p::At,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ClosedTicket>> {
        self.call("closed-since", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn search(
        &mut self,
        _words: &str,
        _within: p::Within,
        _open: Option<bool>,
        _first: NonZeroU32,
    ) -> p::Got<p::Took<p::TicketDigest>> {
        self.call("search", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn filed_by(
        &mut self,
        _by: &p::AccountId,
        _since: p::At,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::Filed>> {
        self.call("filed-by", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn find_marked(
        &mut self,
        _mark: &p::Mark,
        _kind: &p::MarkerKind,
        _key: &p::MarkerKey,
        _open: Option<bool>,
    ) -> p::Got<p::Whole<p::TicketKey>> {
        self.call("find-marked", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn kinds(&mut self) -> p::Got<p::Whole<p::Kind>> {
        self.call("kinds", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn marks(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::MarkHeld>> {
        self.call("marks", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn targets(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::Target>> {
        self.call("targets", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn members(
        &mut self,
        _target: &p::TargetId,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::TicketDigest>> {
        self.call("members", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn changed(&mut self, _since: Option<&p::ChangeToken>) -> p::Got<(bool, p::ChangeToken)> {
        self.call("changed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn delta(&mut self, _from: Option<&p::Cursor>, _bound: p::Bound) -> p::Got<p::TicketDelta> {
        self.call("delta", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn new_ticket_link(&self, _title: &str, _text: &str) -> p::WebLink {
        // No request: the same held word as the built-in shim.
        p::WebLink::new(crate::shim::NO_LINK).expect("NO_LINK keeps the rule")
    }
}

impl p::Cites for TicketsHandle {
    fn cite(&self, _what: &p::Cite) -> String {
        match self.call("cite", Vec::new()) {
            Ok(Wire::Text(s)) => s,
            _ => String::new(),
        }
    }

    fn link(&self, _what: &p::Cite) -> Option<p::WebLink> {
        match self.call("link", Vec::new()) {
            Ok(Wire::Text(s)) => p::WebLink::new(s).ok(),
            _ => None,
        }
    }
}

impl p::Reports for TicketsHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `TicketWrites` handle of `TicketWrites` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct TicketWritesHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for TicketWritesHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::TicketWrites
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Writes
    }
}

impl p::TicketWrites for TicketWritesHandle {
    fn apply(
        &mut self,
        _key: &p::TicketKey,
        _step: &p::Step,
    ) -> (p::Applied<p::StepPart>, Option<p::Posted<p::CommentId>>) {
        self.call("apply", Vec::new()).ok();
        // Nothing went out and no part can be reported: the parts
        // are the world's records, crossing with the shim (10.6).
        (p::Applied::default(), None)
    }
    fn prepare(&mut self) -> Result<(), p::Unprepared> {
        match self.call("prepare", Vec::new()) {
            Err(outcome) => Err(p::Unprepared::from(outcome)),
            Ok(_) => Err(p::Unprepared::from(self.uncrossed())),
        }
    }
    fn prepare_one(&mut self, _mark: &p::Mark) -> p::Did {
        self.call("prepare-one", Vec::new()).map(|_| ())
    }
    fn ensure_mark(&mut self, _spec: &p::MarkSpec) -> p::Did {
        self.call("ensure-mark", Vec::new()).map(|_| ())
    }
    fn mark(&mut self, _key: &p::TicketKey, _mark: &p::Mark) -> p::Did {
        self.call("mark", Vec::new()).map(|_| ())
    }
    fn unmark(&mut self, _key: &p::TicketKey, _mark: &p::Mark) -> p::Did {
        self.call("unmark", Vec::new()).map(|_| ())
    }
    fn close(&mut self, _key: &p::TicketKey, _reason: &p::CloseReason) -> p::Did {
        self.call("close", Vec::new()).map(|_| ())
    }
    fn close_at(&mut self, _key: &p::TicketKey, _reason: &p::CloseReason) -> p::Closed {
        self.call("close-at", Vec::new()).map(|_| None)
    }
    fn note(
        &mut self,
        _key: &p::TicketKey,
        _body: &str,
        _markers: &[p::Marker],
    ) -> p::Got<p::Posted<p::CommentId>> {
        self.call("note", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn file(&mut self, _new: &p::NewTicket) -> p::Got<p::Posted<p::TicketKey>> {
        self.call("file", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn edit(
        &mut self,
        _key: &p::TicketKey,
        _title: Option<&str>,
        _text: Option<&str>,
        _markers: &p::MarkerEdit,
        _since: &p::Revision,
    ) -> p::Got<p::WebLink> {
        self.call("edit", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn reopen(&mut self, _key: &p::TicketKey) -> p::Did {
        self.call("reopen", Vec::new()).map(|_| ())
    }
    fn set_kind(&mut self, _key: &p::TicketKey, _kind: Option<&p::Kind>) -> p::Did {
        self.call("set-kind", Vec::new()).map(|_| ())
    }
    fn set_priority(&mut self, _key: &p::TicketKey, _p: p::Priority) -> p::Did {
        self.call("set-priority", Vec::new()).map(|_| ())
    }
    fn wait_on(&mut self, _key: &p::TicketKey, _on: &p::Item) -> p::Did {
        self.call("wait-on", Vec::new()).map(|_| ())
    }
    fn stop_waiting(&mut self, _key: &p::TicketKey, _on: &p::Item) -> p::Did {
        self.call("stop-waiting", Vec::new()).map(|_| ())
    }
    fn assign(&mut self, _key: &p::TicketKey, _who: &p::AccountId) -> p::Did {
        self.call("assign", Vec::new()).map(|_| ())
    }
    fn add_part(&mut self, _parent: &p::TicketKey, _child: &p::TicketKey) -> p::Did {
        self.call("add-part", Vec::new()).map(|_| ())
    }
    fn remove_part(&mut self, _parent: &p::TicketKey, _child: &p::TicketKey) -> p::Did {
        self.call("remove-part", Vec::new()).map(|_| ())
    }
    fn new_target(&mut self, _title: &str, _due: Option<p::At>) -> p::Got<p::TargetId> {
        self.call("new-target", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn edit_target(&mut self, _id: &p::TargetId, _edit: &p::TargetEdit) -> p::Did {
        self.call("edit-target", Vec::new()).map(|_| ())
    }
    fn set_target(&mut self, _key: &p::TicketKey, _target: Option<&p::TargetId>) -> p::Did {
        self.call("set-target", Vec::new()).map(|_| ())
    }
}

impl p::Tickets for TicketWritesHandle {
    fn ticket(
        &mut self,
        _key: &p::TicketKey,
        _depth: p::Depth,
        _history: Option<p::Window>,
    ) -> p::Got<p::Ticket> {
        self.call("ticket", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn what_is(&mut self, _number: NonZeroU64) -> p::Got<p::Item> {
        self.call("what-is", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn what_are(&mut self, numbers: &[NonZeroU64]) -> Vec<(NonZeroU64, p::Got<p::Item>)> {
        numbers
            .iter()
            .map(|key| {
                (
                    *key,
                    self.call("what-are", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn list(&mut self, _filter: &p::Filter, _bound: p::Bound) -> p::Got<p::Whole<p::TicketDigest>> {
        self.call("list", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recent(
        &mut self,
        _filter: &p::Filter,
        _first: NonZeroU32,
    ) -> p::Got<p::Took<p::TicketDigest>> {
        self.call("recent", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recently_closed(&mut self, _first: NonZeroU32) -> p::Got<p::Took<p::ClosedTicket>> {
        self.call("recently-closed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn count(&mut self, _filter: &p::Filter) -> p::Got<u64> {
        self.call("count", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn several(&mut self, keys: &[p::TicketKey]) -> Vec<(p::TicketKey, p::Got<p::TicketDigest>)> {
        keys.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("several", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn several_with_closers(
        &mut self,
        keys: &[p::TicketKey],
    ) -> Vec<(p::TicketKey, p::Got<p::WithCloser>)> {
        keys.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("several-with-closers", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn history(
        &mut self,
        _key: &p::TicketKey,
        _window: p::Window,
        _only: Option<&[p::HappenedKind]>,
    ) -> p::Got<p::Took<p::TicketEvent>> {
        self.call("history", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn notes(&mut self, _key: &p::TicketKey, _window: p::Window) -> p::Got<p::Took<p::Comment>> {
        self.call("notes", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn note_edits(&mut self, _id: &p::CommentId, _bound: p::Bound) -> p::Got<p::Whole<p::Edit>> {
        self.call("note-edits", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn blockers(&mut self, _key: &p::TicketKey) -> p::Got<p::Whole<p::Blocker>> {
        self.call("blockers", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn parts(&mut self, _key: &p::TicketKey) -> p::Got<p::Whole<p::Part>> {
        self.call("parts", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn closed_since(
        &mut self,
        _filter: &p::Filter,
        _since: p::At,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ClosedTicket>> {
        self.call("closed-since", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn search(
        &mut self,
        _words: &str,
        _within: p::Within,
        _open: Option<bool>,
        _first: NonZeroU32,
    ) -> p::Got<p::Took<p::TicketDigest>> {
        self.call("search", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn filed_by(
        &mut self,
        _by: &p::AccountId,
        _since: p::At,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::Filed>> {
        self.call("filed-by", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn find_marked(
        &mut self,
        _mark: &p::Mark,
        _kind: &p::MarkerKind,
        _key: &p::MarkerKey,
        _open: Option<bool>,
    ) -> p::Got<p::Whole<p::TicketKey>> {
        self.call("find-marked", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn kinds(&mut self) -> p::Got<p::Whole<p::Kind>> {
        self.call("kinds", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn marks(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::MarkHeld>> {
        self.call("marks", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn targets(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::Target>> {
        self.call("targets", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn members(
        &mut self,
        _target: &p::TargetId,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::TicketDigest>> {
        self.call("members", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn changed(&mut self, _since: Option<&p::ChangeToken>) -> p::Got<(bool, p::ChangeToken)> {
        self.call("changed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn delta(&mut self, _from: Option<&p::Cursor>, _bound: p::Bound) -> p::Got<p::TicketDelta> {
        self.call("delta", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn new_ticket_link(&self, _title: &str, _text: &str) -> p::WebLink {
        // No request: the same held word as the built-in shim.
        p::WebLink::new(crate::shim::NO_LINK).expect("NO_LINK keeps the rule")
    }
}

impl p::Cites for TicketWritesHandle {
    fn cite(&self, _what: &p::Cite) -> String {
        match self.call("cite", Vec::new()) {
            Ok(Wire::Text(s)) => s,
            _ => String::new(),
        }
    }

    fn link(&self, _what: &p::Cite) -> Option<p::WebLink> {
        match self.call("link", Vec::new()) {
            Ok(Wire::Text(s)) => p::WebLink::new(s).ok(),
            _ => None,
        }
    }
}

impl p::Reports for TicketWritesHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `Blueprints` handle of `Blueprints` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct BlueprintsHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for BlueprintsHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::Blueprints
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Calls
    }
}

impl p::Blueprints for BlueprintsHandle {
    fn blueprint(&mut self, _no: p::BlueprintNo, _depth: p::Depth) -> p::Got<p::Blueprint> {
        self.call("blueprint", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn several(
        &mut self,
        nos: &[p::BlueprintNo],
        _depth: p::Depth,
    ) -> Vec<(p::BlueprintNo, p::Got<p::Blueprint>)> {
        nos.iter()
            .map(|key| {
                (
                    *key,
                    self.call("several", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn comments(&mut self, _no: p::BlueprintNo, _bound: p::Bound) -> p::Got<p::Whole<p::Comment>> {
        self.call("comments", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comments_by_id(&mut self, ids: &[p::CommentId]) -> Vec<(p::CommentId, p::Got<p::Comment>)> {
        ids.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("comments-by-id", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn body_edits(&mut self, _no: p::BlueprintNo, _bound: p::Bound) -> p::Got<p::Whole<p::Edit>> {
        self.call("body-edits", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comment_edits(&mut self, _id: &p::CommentId, _bound: p::Bound) -> p::Got<p::Whole<p::Edit>> {
        self.call("comment-edits", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn body_edits_of(
        &mut self,
        nos: &[p::BlueprintNo],
        _bound: p::Bound,
    ) -> Vec<(p::BlueprintNo, p::Got<p::Whole<p::Edit>>)> {
        nos.iter()
            .map(|key| {
                (
                    *key,
                    self.call("body-edits-of", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn body_edits_together(
        &mut self,
        _nos: &[p::BlueprintNo],
        _bound: p::Bound,
    ) -> p::Got<Vec<(p::BlueprintNo, p::Got<p::Whole<p::Edit>>)>> {
        self.call("body-edits-together", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comment_edits_of(
        &mut self,
        ids: &[p::CommentId],
        _bound: p::Bound,
    ) -> Vec<(p::CommentId, p::Got<p::Whole<p::Edit>>)> {
        ids.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("comment-edits-of", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn search(
        &mut self,
        _words: &str,
        _within: p::Within,
        _open: Option<bool>,
        _first: NonZeroU32,
    ) -> p::Got<p::Took<p::BlueprintHit>> {
        self.call("search", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn attachments(&mut self, _no: p::BlueprintNo) -> p::Got<p::Whole<p::Attachment>> {
        self.call("attachments", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn attachments_in(&self, _text: &str) -> Vec<p::Attachment> {
        // No request, and no words to read the text by until the
        // site's table crosses: nothing here names an attachment.
        Vec::new()
    }
    fn fetch(
        &mut self,
        _a: &p::AttachmentId,
        _limit: u64,
        _into: &mut dyn std::io::Write,
    ) -> p::Did {
        self.call("fetch", Vec::new())?;
        // The bytes of a stream cross with the world's records (10.6).
        Err(self.uncrossed())
    }
    fn changed(&mut self, _since: Option<&p::ChangeToken>) -> p::Got<(bool, p::ChangeToken)> {
        self.call("changed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn delta(&mut self, _from: Option<&p::Cursor>, _bound: p::Bound) -> p::Got<p::BlueprintDelta> {
        self.call("delta", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
}

impl p::Cites for BlueprintsHandle {
    fn cite(&self, _what: &p::Cite) -> String {
        match self.call("cite", Vec::new()) {
            Ok(Wire::Text(s)) => s,
            _ => String::new(),
        }
    }

    fn link(&self, _what: &p::Cite) -> Option<p::WebLink> {
        match self.call("link", Vec::new()) {
            Ok(Wire::Text(s)) => p::WebLink::new(s).ok(),
            _ => None,
        }
    }
}

impl p::Reports for BlueprintsHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `BlueprintWrites` handle of `BlueprintWrites` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct BlueprintWritesHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for BlueprintWritesHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::BlueprintWrites
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Writes
    }
}

impl p::BlueprintWrites for BlueprintWritesHandle {
    fn open(&mut self, _new: &p::NewBlueprint) -> p::Got<p::Posted<p::BlueprintNo>> {
        self.call("open", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn edit(
        &mut self,
        _no: p::BlueprintNo,
        _title: Option<&str>,
        _body: Option<&str>,
        _markers: &p::MarkerEdit,
        _since: &p::Revision,
    ) -> p::Got<p::WebLink> {
        self.call("edit", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comment(
        &mut self,
        _no: p::BlueprintNo,
        _body: &str,
        _markers: &[p::Marker],
    ) -> p::Got<p::Posted<p::CommentId>> {
        self.call("comment", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn edit_comment(
        &mut self,
        _id: &p::CommentId,
        _body: &str,
        _markers: &p::MarkerEdit,
        _since: &p::Revision,
    ) -> p::Got<p::WebLink> {
        self.call("edit-comment", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn close(&mut self, _no: p::BlueprintNo, _done: bool) -> p::Did {
        self.call("close", Vec::new()).map(|_| ())
    }
}

impl p::Blueprints for BlueprintWritesHandle {
    fn blueprint(&mut self, _no: p::BlueprintNo, _depth: p::Depth) -> p::Got<p::Blueprint> {
        self.call("blueprint", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn several(
        &mut self,
        nos: &[p::BlueprintNo],
        _depth: p::Depth,
    ) -> Vec<(p::BlueprintNo, p::Got<p::Blueprint>)> {
        nos.iter()
            .map(|key| {
                (
                    *key,
                    self.call("several", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn comments(&mut self, _no: p::BlueprintNo, _bound: p::Bound) -> p::Got<p::Whole<p::Comment>> {
        self.call("comments", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comments_by_id(&mut self, ids: &[p::CommentId]) -> Vec<(p::CommentId, p::Got<p::Comment>)> {
        ids.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("comments-by-id", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn body_edits(&mut self, _no: p::BlueprintNo, _bound: p::Bound) -> p::Got<p::Whole<p::Edit>> {
        self.call("body-edits", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comment_edits(&mut self, _id: &p::CommentId, _bound: p::Bound) -> p::Got<p::Whole<p::Edit>> {
        self.call("comment-edits", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn body_edits_of(
        &mut self,
        nos: &[p::BlueprintNo],
        _bound: p::Bound,
    ) -> Vec<(p::BlueprintNo, p::Got<p::Whole<p::Edit>>)> {
        nos.iter()
            .map(|key| {
                (
                    *key,
                    self.call("body-edits-of", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn body_edits_together(
        &mut self,
        _nos: &[p::BlueprintNo],
        _bound: p::Bound,
    ) -> p::Got<Vec<(p::BlueprintNo, p::Got<p::Whole<p::Edit>>)>> {
        self.call("body-edits-together", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn comment_edits_of(
        &mut self,
        ids: &[p::CommentId],
        _bound: p::Bound,
    ) -> Vec<(p::CommentId, p::Got<p::Whole<p::Edit>>)> {
        ids.iter()
            .map(|key| {
                (
                    key.clone(),
                    self.call("comment-edits-of", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
    fn search(
        &mut self,
        _words: &str,
        _within: p::Within,
        _open: Option<bool>,
        _first: NonZeroU32,
    ) -> p::Got<p::Took<p::BlueprintHit>> {
        self.call("search", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn attachments(&mut self, _no: p::BlueprintNo) -> p::Got<p::Whole<p::Attachment>> {
        self.call("attachments", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn attachments_in(&self, _text: &str) -> Vec<p::Attachment> {
        // No request, and no words to read the text by until the
        // site's table crosses: nothing here names an attachment.
        Vec::new()
    }
    fn fetch(
        &mut self,
        _a: &p::AttachmentId,
        _limit: u64,
        _into: &mut dyn std::io::Write,
    ) -> p::Did {
        self.call("fetch", Vec::new()).map(|_| ())
    }
    fn changed(&mut self, _since: Option<&p::ChangeToken>) -> p::Got<(bool, p::ChangeToken)> {
        self.call("changed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn delta(&mut self, _from: Option<&p::Cursor>, _bound: p::Bound) -> p::Got<p::BlueprintDelta> {
        self.call("delta", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
}

impl p::Cites for BlueprintWritesHandle {
    fn cite(&self, _what: &p::Cite) -> String {
        match self.call("cite", Vec::new()) {
            Ok(Wire::Text(s)) => s,
            _ => String::new(),
        }
    }

    fn link(&self, _what: &p::Cite) -> Option<p::WebLink> {
        match self.call("link", Vec::new()) {
            Ok(Wire::Text(s)) => p::WebLink::new(s).ok(),
            _ => None,
        }
    }
}

impl p::Reports for BlueprintWritesHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `CodeHost` handle of `CodeHost` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct CodeHostHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for CodeHostHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::CodeHost
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Calls
    }
}

impl p::CodeHost for CodeHostHandle {
    fn facts(&mut self) -> p::Got<p::Facts> {
        self.call("facts", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn branch(&mut self, _name: &p::Branch) -> p::Got<Option<p::CommitId>> {
        self.call("branch", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn compare(&mut self, _base: &p::CommitId, _head: &p::CommitId) -> p::Got<p::Compared> {
        self.call("compare", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn file(&mut self, _path: &p::RepoPath, _at: &p::Rev, _limit: u64) -> p::Got<Vec<u8>> {
        self.call("file", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn changes(
        &mut self,
        _filter: &p::ChangeFilter,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ChangeDigest>> {
        self.call("changes", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn change(&mut self, _no: p::ChangeNo, _bound: p::Bound) -> p::Got<p::Change> {
        self.call("change", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn changed_files(
        &mut self,
        _no: p::ChangeNo,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ChangedFile>> {
        self.call("changed-files", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn activity(
        &mut self,
        _no: p::ChangeNo,
        _window: p::Window,
    ) -> p::Got<p::Took<p::ChangeEvent>> {
        self.call("activity", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn reviews(&mut self, _no: p::ChangeNo, _bound: p::Bound) -> p::Got<p::Whole<p::ChangeReview>> {
        self.call("reviews", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn review_comments(
        &mut self,
        _no: p::ChangeNo,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ReviewComment>> {
        self.call("review-comments", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn conversation(&mut self, _no: p::ChangeNo, _bound: p::Bound) -> p::Got<p::Whole<p::Comment>> {
        self.call("conversation", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn may_write(&mut self, _who: &p::Login) -> p::Got<bool> {
        self.call("may-write", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn checks(&mut self, _at: &p::CommitId, _name: Option<&str>) -> p::Got<p::Checks> {
        self.call("checks", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn branch_checks(
        &mut self,
        _branch: &p::Branch,
        _name: Option<&str>,
    ) -> p::Got<Option<(p::CommitId, p::Checks)>> {
        self.call("branch-checks", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn tags(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::Tag>> {
        self.call("tags", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recent_tags(&mut self, _first: NonZeroU32) -> p::Got<p::Took<p::Tag>> {
        self.call("recent-tags", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn resolve_tag(&mut self, _name: &p::TagName) -> p::Got<p::CommitId> {
        self.call("resolve-tag", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn releases(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::Release>> {
        self.call("releases", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recent_releases(&mut self, _first: NonZeroU32) -> p::Got<p::Took<p::Release>> {
        self.call("recent-releases", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn latest_release(&mut self) -> p::Got<Option<p::Release>> {
        self.call("latest-release", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn release(&mut self, _tag: &p::TagName) -> p::Got<p::Release> {
        self.call("release", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn download(
        &mut self,
        _tag: &p::TagName,
        _file: &p::FileName,
        _limit: u64,
        _into: &mut dyn std::io::Write,
    ) -> p::Did {
        self.call("download", Vec::new())?;
        // The bytes of a stream cross with the world's records (10.6).
        Err(self.uncrossed())
    }
    fn archive(
        &mut self,
        _at: &p::CommitId,
        _limit: u64,
        _into: &mut dyn std::io::Write,
    ) -> p::Did {
        self.call("archive", Vec::new())?;
        // The bytes of a stream cross with the world's records (10.6).
        Err(self.uncrossed())
    }
    fn changed(&mut self, _since: Option<&p::ChangeToken>) -> p::Got<(bool, p::ChangeToken)> {
        self.call("changed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn delta(&mut self, _from: Option<&p::Cursor>, _bound: p::Bound) -> p::Got<p::ChangeDelta> {
        self.call("delta", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn remote(&mut self, _access: p::Access) -> p::Got<p::Remote> {
        // The world does not hold it and core answers it: the word
        // the shim gives for a call that is no ask of the adapter.
        Err(p::Outcome::Refused(p::Refusal::Unsupported))
    }
}

impl p::Cites for CodeHostHandle {
    fn cite(&self, _what: &p::Cite) -> String {
        match self.call("cite", Vec::new()) {
            Ok(Wire::Text(s)) => s,
            _ => String::new(),
        }
    }

    fn link(&self, _what: &p::Cite) -> Option<p::WebLink> {
        match self.call("link", Vec::new()) {
            Ok(Wire::Text(s)) => p::WebLink::new(s).ok(),
            _ => None,
        }
    }
}

impl p::Reports for CodeHostHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `CodeHostWrites` handle of `CodeHostWrites` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct CodeHostWritesHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for CodeHostWritesHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::CodeHostWrites
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Writes
    }
}

impl p::CodeHostWrites for CodeHostWritesHandle {
    fn open_change(&mut self, _new: &p::NewChange) -> p::Got<p::Posted<p::ChangeNo>> {
        self.call("open-change", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn edit_change(
        &mut self,
        _no: p::ChangeNo,
        _title: Option<&str>,
        _body: Option<&str>,
        _markers: &p::MarkerEdit,
    ) -> p::Got<p::WebLink> {
        self.call("edit-change", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn mark_change(&mut self, _no: p::ChangeNo, _mark: &p::Mark) -> p::Did {
        self.call("mark-change", Vec::new()).map(|_| ())
    }
    fn unmark_change(&mut self, _no: p::ChangeNo, _mark: &p::Mark) -> p::Did {
        self.call("unmark-change", Vec::new()).map(|_| ())
    }
    fn comment_change(
        &mut self,
        _no: p::ChangeNo,
        _body: &str,
        _markers: &[p::Marker],
    ) -> p::Got<p::Posted<p::CommentId>> {
        self.call("comment-change", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn close_change(&mut self, _no: p::ChangeNo) -> p::Did {
        self.call("close-change", Vec::new()).map(|_| ())
    }
    fn merge(&mut self, _no: p::ChangeNo, _head: &p::CommitId, _how: p::MergeHow) -> p::Did {
        self.call("merge", Vec::new()).map(|_| ())
    }
    fn propose(
        &mut self,
        _p: &p::Proposal,
        _files: &dyn p::Blobs,
    ) -> Result<p::Proposed, p::Applied<p::ProposalPart>> {
        self.call("propose", Vec::new()).ok();
        // Nothing applied, nothing stopped: the parts cross with the
        // world's records, as `apply` says.
        Err(p::Applied::default())
    }
    fn tag(&mut self, _name: &p::TagName, _at: &p::CommitId) -> p::Did {
        self.call("tag", Vec::new()).map(|_| ())
    }
    fn set_status(&mut self, _at: &p::CommitId, _status: &p::Status) -> p::Did {
        self.call("set-status", Vec::new()).map(|_| ())
    }
    fn new_release(&mut self, _new: &p::NewRelease) -> p::Got<p::Posted<p::ReleaseId>> {
        self.call("new-release", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn upload(
        &mut self,
        _release: &p::ReleaseId,
        _name: &p::FileName,
        _file: &p::Sum,
        _files: &dyn p::Blobs,
    ) -> p::Did {
        self.call("upload", Vec::new())?;
        // The bytes of a stream cross with the world's records (10.6).
        Err(self.uncrossed())
    }
    fn publish_release(&mut self, _release: &p::ReleaseId) -> p::Did {
        self.call("publish-release", Vec::new()).map(|_| ())
    }
}

impl p::CodeHost for CodeHostWritesHandle {
    fn facts(&mut self) -> p::Got<p::Facts> {
        self.call("facts", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn branch(&mut self, _name: &p::Branch) -> p::Got<Option<p::CommitId>> {
        self.call("branch", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn compare(&mut self, _base: &p::CommitId, _head: &p::CommitId) -> p::Got<p::Compared> {
        self.call("compare", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn file(&mut self, _path: &p::RepoPath, _at: &p::Rev, _limit: u64) -> p::Got<Vec<u8>> {
        self.call("file", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn changes(
        &mut self,
        _filter: &p::ChangeFilter,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ChangeDigest>> {
        self.call("changes", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn change(&mut self, _no: p::ChangeNo, _bound: p::Bound) -> p::Got<p::Change> {
        self.call("change", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn changed_files(
        &mut self,
        _no: p::ChangeNo,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ChangedFile>> {
        self.call("changed-files", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn activity(
        &mut self,
        _no: p::ChangeNo,
        _window: p::Window,
    ) -> p::Got<p::Took<p::ChangeEvent>> {
        self.call("activity", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn reviews(&mut self, _no: p::ChangeNo, _bound: p::Bound) -> p::Got<p::Whole<p::ChangeReview>> {
        self.call("reviews", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn review_comments(
        &mut self,
        _no: p::ChangeNo,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ReviewComment>> {
        self.call("review-comments", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn conversation(&mut self, _no: p::ChangeNo, _bound: p::Bound) -> p::Got<p::Whole<p::Comment>> {
        self.call("conversation", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn may_write(&mut self, _who: &p::Login) -> p::Got<bool> {
        self.call("may-write", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn checks(&mut self, _at: &p::CommitId, _name: Option<&str>) -> p::Got<p::Checks> {
        self.call("checks", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn branch_checks(
        &mut self,
        _branch: &p::Branch,
        _name: Option<&str>,
    ) -> p::Got<Option<(p::CommitId, p::Checks)>> {
        self.call("branch-checks", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn tags(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::Tag>> {
        self.call("tags", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recent_tags(&mut self, _first: NonZeroU32) -> p::Got<p::Took<p::Tag>> {
        self.call("recent-tags", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn resolve_tag(&mut self, _name: &p::TagName) -> p::Got<p::CommitId> {
        self.call("resolve-tag", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn releases(&mut self, _bound: p::Bound) -> p::Got<p::Whole<p::Release>> {
        self.call("releases", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn recent_releases(&mut self, _first: NonZeroU32) -> p::Got<p::Took<p::Release>> {
        self.call("recent-releases", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn latest_release(&mut self) -> p::Got<Option<p::Release>> {
        self.call("latest-release", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn release(&mut self, _tag: &p::TagName) -> p::Got<p::Release> {
        self.call("release", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn download(
        &mut self,
        _tag: &p::TagName,
        _file: &p::FileName,
        _limit: u64,
        _into: &mut dyn std::io::Write,
    ) -> p::Did {
        self.call("download", Vec::new()).map(|_| ())
    }
    fn archive(
        &mut self,
        _at: &p::CommitId,
        _limit: u64,
        _into: &mut dyn std::io::Write,
    ) -> p::Did {
        self.call("archive", Vec::new()).map(|_| ())
    }
    fn changed(&mut self, _since: Option<&p::ChangeToken>) -> p::Got<(bool, p::ChangeToken)> {
        self.call("changed", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn delta(&mut self, _from: Option<&p::Cursor>, _bound: p::Bound) -> p::Got<p::ChangeDelta> {
        self.call("delta", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn remote(&mut self, _access: p::Access) -> p::Got<p::Remote> {
        self.call("remote", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
}

impl p::Cites for CodeHostWritesHandle {
    fn cite(&self, _what: &p::Cite) -> String {
        match self.call("cite", Vec::new()) {
            Ok(Wire::Text(s)) => s,
            _ => String::new(),
        }
    }

    fn link(&self, _what: &p::Cite) -> Option<p::WebLink> {
        match self.call("link", Vec::new()) {
            Ok(Wire::Text(s)) => p::WebLink::new(s).ok(),
            _ => None,
        }
    }
}

impl p::Reports for CodeHostWritesHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `Identity` handle of `Identity` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct IdentityHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for IdentityHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::Identity
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Calls
    }
}

impl p::Identity for IdentityHandle {
    fn me(&mut self) -> p::Got<p::Account> {
        self.call("me", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn standing(&mut self, _who: &p::AccountId) -> p::Got<p::Standing> {
        self.call("standing", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn account(&mut self, _who: &p::AccountId) -> p::Got<p::Account> {
        self.call("account", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn account_by_login(&mut self, _login: &p::Login) -> p::Got<p::Account> {
        self.call("account-by-login", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn is_organisation(&mut self, _name: &p::Login) -> p::Got<bool> {
        self.call("is-organisation", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn assignable(&mut self, _who: &p::AccountId) -> p::Got<bool> {
        self.call("assignable", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn token(&mut self, scope: p::Scope) -> p::Got<p::Token> {
        // The minted token is the adapter's to give: the ask crosses and
        // the typed answer waits for the records, as every typed answer
        // here does (10.6); a plugin without the export answers so.
        let _ = scope;
        self.call("token", Vec::new())?;
        Err(self.uncrossed())
    }
    fn token_over(&mut self, scope: p::Scope, projects: &[p::ProjectName]) -> p::Got<p::Token> {
        let _ = (scope, projects);
        self.call("token-over", Vec::new())?;
        Err(self.uncrossed())
    }
    fn sign_in_link(&self, state: &p::SignInState) -> p::Got<p::WebLink> {
        let _ = state;
        self.call("sign-in-link", Vec::new())?;
        Err(self.uncrossed())
    }
    fn signed_in(&mut self, code: &p::SignInCode) -> p::Got<(p::Account, p::Secret)> {
        let _ = code;
        self.call("signed-in", Vec::new())?;
        Err(self.uncrossed())
    }
}

impl p::Reports for IdentityHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}

/// One `Board` handle of `Board` (10.2): every method is one `call` frame
/// naming its port and method; the socket's table, not the frame text,
/// decides the port set (10.5), and what the world does not carry yet
/// answers as the ports themselves do, never as a guess.
pub struct BoardHandle {
    view: Arc<SiteView>,
    caller: p::Caller,
    handle: u64,
}

impl Shared for BoardHandle {
    fn view(&self) -> &SiteView {
        &self.view
    }

    fn caller(&self) -> p::Caller {
        self.caller
    }

    fn port(&self) -> Port {
        Port::Board
    }

    fn handle(&self) -> u64 {
        self.handle
    }

    fn pool(&self) -> p::Pool {
        p::Pool::Calls
    }
}

impl p::Board for BoardHandle {
    fn open_work(&mut self, _ask: &p::BoardAsk, _bound: p::Bound) -> p::Got<p::OpenWork> {
        self.call("open-work", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn work_item(&mut self, _key: &p::TicketKey, _ask: &p::BoardAsk) -> p::Got<p::WorkItem> {
        self.call("work-item", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn closed_work(
        &mut self,
        _ask: &p::BoardAsk,
        _since: p::At,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<(p::TicketKey, p::Got<p::WorkItem>)>> {
        self.call("closed-work", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn target_work(
        &mut self,
        _ask: &p::BoardAsk,
        _target: &p::TargetId,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<(p::TicketKey, p::Got<p::WorkItem>)>> {
        self.call("target-work", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn open_changes(
        &mut self,
        _ask: &p::ChangeAsk,
        _bound: p::Bound,
    ) -> p::Got<p::Whole<p::ChangeItem>> {
        self.call("open-changes", Vec::new())?;
        // The typed answer crosses with the world's records (10.6), the
        // shim's alone; until then no typed answer becomes a value.
        Err(self.uncrossed())
    }
    fn as_blockers(&mut self, numbers: &[NonZeroU64]) -> Vec<(NonZeroU64, p::Got<p::Blocker>)> {
        numbers
            .iter()
            .map(|key| {
                (
                    *key,
                    self.call("as-blockers", Vec::new())
                        .err()
                        .map_or_else(|| Err(self.uncrossed()), Err),
                )
            })
            .collect()
    }
}

impl p::Reports for BoardHandle {
    fn take_reports(&mut self) -> Vec<p::Report> {
        // A handle's reports ride the journal and the notices, whose
        // host imports land after this expand step (10.6): none yet.
        Vec::new()
    }
}
